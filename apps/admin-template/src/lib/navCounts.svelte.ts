/**
 * Counts on navigation entries ("3 overdue", "2 waiting for approval";
 * Issue #1366; Svelte 5 runes). The author's `read` says how many; this
 * store decides WHEN to ask and what to keep. Same "module singleton the
 * app shell populates" pattern as `#lib/navBadges.svelte.ts`: the shell
 * hands over the visible entries (`start(entries)`), the navigation reads
 * `count(path)`.
 *
 * The rules, fixed by `navCounts.svelte.test.ts` (the same thinking as
 * admin-core's `identityLinkMonitor`):
 *
 * - **When it reads.** On `start`, every entry once, one after another.
 *   A change of one of the entry's `resources` on the invalidate bus (a
 *   reconnect `resync` too - changes were missed while it was down) reads
 *   that entry once, 1 s after the first notice. Then a read is DUE
 *   `intervalMs` after the previous one settled; a due read runs only while
 *   the page is visible AND the user did something (a key, a pointer press,
 *   coming back to the tab) since that entry's previous read began,
 *   otherwise at the next such thing. Every read slides the session's idle
 *   window, and a timer alone must not keep a session alive.
 * - **Hidden tab.** Nothing is sent. What became wanted is remembered and
 *   read once when the tab is looked at again.
 * - **One at a time.** One read is in flight for the whole store. A trigger
 *   for the entry being read gives one more read after it, not a second
 *   request.
 * - **A read has a deadline.** `read` takes no abort signal, so one that
 *   has not settled after `timeoutMs` is given up as a failed read and the
 *   next entry goes on; its answer - if it still arrives - is dropped.
 *   Giving up does not end the author's request, so while an entry has
 *   such a read still unsettled, notices no longer read it (they would
 *   stack one stuck request on another, as fast as changes arrive): only
 *   the interval does, with its visibility and activity rule - at most one
 *   more per interval, and never more than `MAX_UNSETTLED_NAV_COUNT_READS`
 *   of one path. Reads dropped by a session change, an ended registration
 *   or `stop()` count too: they are still running. Once they settle, what
 *   was wanted meanwhile is read, once.
 * - **Answers.** A safe integer >= 0 is the count (0 shows nothing).
 *   Anything else is a failed read. `forbidden` / `unauthorized` removes
 *   the entry's count. Every other failure (a synchronous throw too) keeps
 *   what is shown - an empty badge would read as "nothing to do" - says
 *   nothing to the user, and does not bring the next read forward.
 * - **Sessions.** When the session's generation changes (logout, another
 *   user) every count is removed at once and the read in flight is dropped.
 *   Nothing is asked until the shell calls `start` again: the entries the
 *   store holds are the ended session's, and the change is reported before
 *   the shell has worked out what the new session sees (an admin's count
 *   must not be asked for by the viewer who comes next). That `start` reads
 *   every entry of its list, also the ones that stay. Without an
 *   established session nothing is sent, whatever asks.
 * - **Registrations.** `start(entries)` on a running store takes the new
 *   list. A path that stays is not read again (its definition is replaced
 *   in place). A path that is gone ends its registration: the count goes,
 *   a waiting read is cancelled, the answer of one in flight is dropped. A
 *   path that comes back is a NEW registration and is read afresh; an
 *   answer asked for the earlier one is never applied. A change of role
 *   need not move the session's generation, so the two are checked apart -
 *   both before a request is sent and before an answer is applied.
 * - **`stop()`** removes every timer, subscription and listener and every
 *   count; nothing is applied after it.
 *
 * Timers only measure "how long since": the wall clock is never read, so a
 * clock that jumps (sleep, a time sync) neither stalls nor bursts reads.
 *
 * Deliberately NOT persisted (no storage of any kind): a count is asked
 * again each time the screen opens.
 */
import { untrack } from 'svelte';
import {
	currentSessionScope,
	getSessionController,
	isCurrentSessionScope,
	isProviderError,
	isSessionEstablished,
	onInvalidate,
	type InvalidateReason,
	type SessionScope
} from '@banto/admin-core';
import type { AppPath } from '#lib/appPath.js';

/** What a navigation entry declares to show a count. */
export interface NavCount {
	/** How many. Called again for every read: build "today" inside it. */
	read: () => Promise<number>;
	/** The sentence for the accessible name and the tooltip ("3 overdue"): a bare number says nothing. */
	label: (count: number) => string;
	/** Where pressing the count leads. Omitted: it cannot be pressed. */
	href?: () => string;
	/** Resources whose change reads the count again. Omitted: only the interval does. */
	resources?: readonly string[];
	/** Time between reads. Default `DEFAULT_NAV_COUNT_INTERVAL_MS`, at least `MIN_NAV_COUNT_INTERVAL_MS`. */
	intervalMs?: number;
}

/** One visible navigation entry that has a count. */
export interface NavCountEntry {
	path: AppPath;
	count: NavCount;
}

/** Changes arrive on the invalidate bus; the interval covers a date rolling over and a missed notice. */
export const DEFAULT_NAV_COUNT_INTERVAL_MS = 5 * 60_000;

/** A shorter `intervalMs` is raised to this. */
export const MIN_NAV_COUNT_INTERVAL_MS = 60_000;

/** Notices within this long of the first one give one read. */
export const NAV_COUNT_NOTICE_DELAY_MS = 1_000;

/**
 * How long one read may take. The HTTP provider gives up a request after
 * 20 s by itself (`DEFAULT_REQUEST_TIMEOUT_MS`); this is that plus slack,
 * for a `read` that never settles (a Tauri command, an author's own promise).
 */
export const DEFAULT_NAV_COUNT_TIMEOUT_MS = 30_000;

/**
 * How many reads of one path may be left behind unsettled. At this many the
 * path is not read until one settles: a `read` that never answers would
 * otherwise add one request per interval for as long as the screen is open.
 */
export const MAX_UNSETTLED_NAV_COUNT_READS = 3;

/** `setTimeout` fires at once for a longer delay. */
const MAX_TIMER_MS = 2_147_483_647;

/** The `document` part the store uses: visibility, and the events that count as activity. */
export interface NavCountPage {
	readonly visibilityState: string;
	addEventListener(type: string, listener: () => void, options?: AddEventListenerOptions): void;
	removeEventListener(type: string, listener: () => void, options?: EventListenerOptions): void;
}

type TimerHandle = ReturnType<typeof setTimeout>;

/** Injection points; the app uses none of them. */
export interface NavCountStoreOptions {
	/** Deadline of one read. Default `DEFAULT_NAV_COUNT_TIMEOUT_MS`; clamped to at least 1 s. */
	timeoutMs?: number;
	/** Default `document` when it exists; `null` hears nothing and counts as visible. */
	page?: NavCountPage | null;
	scheduler?: {
		setTimeout: (fn: () => void, ms: number) => TimerHandle;
		clearTimeout: (handle: TimerHandle) => void;
	};
	/** Default: admin-core's default session controller. */
	session?: {
		scope: () => SessionScope;
		isCurrent: (scope: SessionScope) => boolean;
		established: () => boolean;
		subscribe: (listener: () => void) => () => void;
	};
	/** Default: admin-core's `onInvalidate`. */
	onInvalidate?: (
		resource: string,
		listener: (resource: string, reason: InvalidateReason) => void
	) => () => void;
	/** Default `import.meta.env.DEV`: the first failed read is written to the console. */
	dev?: boolean;
}

export interface NavCountStore {
	/** Reactive. 0: nothing to show (zero, not read yet, or not allowed). */
	count(path: AppPath): number;
	/**
	 * Begin with these entries, or - when already running - take them as the new list. Call it again
	 * after every change of the session, with the same entries too: until then nothing is read.
	 */
	start(entries: readonly NavCountEntry[]): void;
	/** Stop: no timer, no subscription, no listener and no count left; later answers are dropped. */
	stop(): void;
}

/**
 * One registration of a path. A path that leaves the list and comes back
 * gets a new object: identity IS the registration's generation.
 */
interface Entry {
	readonly path: string;
	def: NavCount;
	/** A read is wanted: `forced` needs visibility only, `due` (the interval) needs activity too. */
	pending: 'none' | 'forced' | 'due';
	/** The user did something since this entry's last read began. */
	active: boolean;
	/** The interval ended since this entry's last read began. */
	overdue: boolean;
	/** The interval. */
	timer: TimerHandle | null;
	/** Collecting notices. */
	notice: TimerHandle | null;
	resourcesKey: string;
	unsubscribes: (() => void)[];
}

/** The read in flight. Compared by identity: a given-up or dropped one never applies. */
interface Flight {
	readonly entry: Entry;
	readonly scope: SessionScope;
	/** The author's promise settled (or `read` threw). */
	settled: boolean;
	/** No longer waited for, but not settled: counted in `unsettled` until it is. */
	left: boolean;
}

type Outcome = { value: unknown } | { error: unknown };

const ACTIVITY_EVENTS = ['pointerdown', 'keydown'] as const;

function defaultPage(): NavCountPage | null {
	if (typeof document === 'undefined' || typeof document.addEventListener !== 'function') {
		return null;
	}
	return document;
}

const defaultSession: NonNullable<NavCountStoreOptions['session']> = {
	scope: currentSessionScope,
	isCurrent: isCurrentSessionScope,
	established: isSessionEstablished,
	subscribe: (listener) => getSessionController().subscribe(() => listener())
};

/** Not a positive finite number: the default (a typo must not mean "as often as allowed"). */
function intervalOf(def: NavCount): number {
	const requested = def.intervalMs;
	if (typeof requested !== 'number' || !Number.isFinite(requested) || requested <= 0) {
		return DEFAULT_NAV_COUNT_INTERVAL_MS;
	}
	return Math.min(MAX_TIMER_MS, Math.max(MIN_NAV_COUNT_INTERVAL_MS, requested));
}

const resourcesOf = (def: NavCount): string[] => [...new Set(def.resources ?? [])];

function isDenied(error: unknown): boolean {
	return (
		isProviderError(error) &&
		(error.body.kind === 'forbidden' || error.body.kind === 'unauthorized')
	);
}

export function createNavCountStore(options: NavCountStoreOptions = {}): NavCountStore {
	const page = options.page === undefined ? defaultPage() : options.page;
	const scheduler = options.scheduler ?? {
		setTimeout: (fn: () => void, ms: number) => setTimeout(fn, ms),
		clearTimeout: (handle: TimerHandle) => clearTimeout(handle)
	};
	const session = options.session ?? defaultSession;
	const subscribe = options.onInvalidate ?? onInvalidate;
	const requestedTimeout = options.timeoutMs ?? DEFAULT_NAV_COUNT_TIMEOUT_MS;
	const timeoutMs = Number.isFinite(requestedTimeout)
		? Math.min(MAX_TIMER_MS, Math.max(1_000, requestedTimeout))
		: DEFAULT_NAV_COUNT_TIMEOUT_MS;
	const dev = options.dev ?? import.meta.env.DEV;

	/** Keyed by the entry's path. Missing key = 0 = nothing rendered. */
	let counts = $state<Record<string, number>>({});

	let running = false;
	const entries = new Map<string, Entry>();
	/** Entries that want a read, in the order they asked. */
	let queue: Entry[] = [];
	let inflight: Flight | null = null;
	/** The deadline of the read in flight. */
	let deadline: TimerHandle | null = null;
	/** The session the counts belong to. */
	let scope: SessionScope | null = null;
	/**
	 * The session changed and `start` has not been called since: the entries are
	 * the previous session's list (an admin's, say), so nothing is read.
	 */
	let awaitingList = false;
	let unsubscribeSession: (() => void) | null = null;
	let warned = false;
	/**
	 * Reads no longer waited for whose promise has not settled, by path. Kept
	 * across registrations, sessions and `stop()`: the requests still run.
	 */
	const unsettled = new Map<string, number>();

	const visible = (): boolean => page === null || page.visibilityState !== 'hidden';

	/** Is `entry` still the live registration of its path? */
	const registered = (entry: Entry): boolean => entries.get(entry.path) === entry;

	function clearDeadline(): void {
		if (deadline !== null) scheduler.clearTimeout(deadline);
		deadline = null;
	}

	function clearTimers(entry: Entry): void {
		if (entry.timer !== null) scheduler.clearTimeout(entry.timer);
		entry.timer = null;
		if (entry.notice !== null) scheduler.clearTimeout(entry.notice);
		entry.notice = null;
	}

	/** Stop waiting for a read that has not settled. */
	function leave(flight: Flight): void {
		if (flight.settled || flight.left) return;
		flight.left = true;
		const { path } = flight.entry;
		unsettled.set(path, (unsettled.get(path) ?? 0) + 1);
	}

	function dropInflight(): void {
		if (inflight !== null) leave(inflight);
		inflight = null;
		clearDeadline();
	}

	function show(path: string, count: number): void {
		if (count > 0) counts[path] = count;
		else if (path in counts) delete counts[path];
	}

	function failed(entry: Entry, error: unknown): void {
		if (!dev || warned) return;
		warned = true;
		console.warn(`[navCounts] the count of ${entry.path} could not be read`, error);
	}

	/** One flag per entry: however many triggers arrive, one read is wanted. */
	function want(entry: Entry, kind: 'forced' | 'due'): void {
		if (!registered(entry)) return;
		if (entry.pending === 'none') queue.push(entry);
		if (entry.pending !== 'forced') entry.pending = kind;
	}

	/** May this wanted read go out now (the page being visible)? */
	function allowed(entry: Entry): boolean {
		const behind = unsettled.get(entry.path) ?? 0;
		if (behind >= MAX_UNSETTLED_NAV_COUNT_READS) return false;
		// Earlier reads are still running somewhere: only the interval adds one more.
		if (behind > 0) return entry.overdue && entry.active;
		return entry.pending === 'forced' || entry.active;
	}

	/** Start the first wanted read that is allowed now, if none is in flight. */
	function pump(): void {
		if (!running || inflight !== null || !visible()) return;
		// Before a request goes out: still the session the queue was built for?
		if (scope === null || !session.isCurrent(scope)) {
			sessionChanged();
			return;
		}
		// Whose entries are these? Wait for this session's list.
		if (awaitingList) return;
		// Logged out: what is wanted waits. The next session is a change with a list of its own.
		if (!session.established()) return;
		// ...and only for live registrations.
		queue = queue.filter(registered);
		const index = queue.findIndex(allowed);
		if (index === -1) return;
		const [entry] = queue.splice(index, 1);
		read(entry);
	}

	function read(entry: Entry): void {
		if (entry.timer !== null) scheduler.clearTimeout(entry.timer);
		entry.timer = null;
		entry.pending = 'none';
		entry.active = false;
		entry.overdue = false;
		const flight: Flight = { entry, scope: session.scope(), settled: false, left: false };
		inflight = flight;
		deadline = scheduler.setTimeout(() => {
			deadline = null;
			if (inflight !== flight) return;
			leave(flight);
			settle(flight, { error: new Error(`no answer after ${timeoutMs} ms`) });
		}, timeoutMs);
		let pending: Promise<number>;
		try {
			pending = entry.def.read();
		} catch (error) {
			flight.settled = true;
			settle(flight, { error });
			return;
		}
		// `Promise.resolve`: an author's `read` that returns a bare number still settles.
		Promise.resolve(pending).then(
			(value) => arrived(flight, { value }),
			(error: unknown) => arrived(flight, { error })
		);
	}

	function arrived(flight: Flight, outcome: Outcome): void {
		flight.settled = true;
		if (!flight.left) {
			settle(flight, outcome);
			return;
		}
		// Too late to apply, but the request is over: notices may read again.
		const { path } = flight.entry;
		const rest = (unsettled.get(path) ?? 1) - 1;
		if (rest > 0) unsettled.set(path, rest);
		else unsettled.delete(path);
		pump();
	}

	function settle(flight: Flight, outcome: Outcome): void {
		// Given up at its deadline, its registration ended, the session changed, or stopped.
		if (!running || inflight !== flight) return;
		const { entry } = flight;
		if (!session.isCurrent(flight.scope)) {
			// The session's listener normally got here first.
			sessionChanged();
			return;
		}
		dropInflight();
		if (!registered(entry)) {
			// `remove` normally got here first.
			pump();
			return;
		}
		if ('value' in outcome) {
			const { value } = outcome;
			if (typeof value === 'number' && Number.isSafeInteger(value) && value >= 0) {
				show(entry.path, value);
			} else {
				failed(entry, new TypeError(`read() answered ${String(value)}, not a count`));
			}
		} else if (isDenied(outcome.error)) {
			show(entry.path, 0);
		} else {
			failed(entry, outcome.error);
		}
		// The same interval after a failure: retrying sooner would only add load.
		entry.timer = scheduler.setTimeout(() => {
			entry.timer = null;
			entry.overdue = true;
			want(entry, 'due');
			pump();
		}, intervalOf(entry.def));
		pump();
	}

	function onNotice(entry: Entry): void {
		if (entry.notice !== null || !registered(entry)) return;
		entry.notice = scheduler.setTimeout(() => {
			entry.notice = null;
			// A change is not the timer's doing: visibility is enough.
			want(entry, 'forced');
			pump();
		}, NAV_COUNT_NOTICE_DELAY_MS);
	}

	function watch(entry: Entry): void {
		for (const unsubscribe of entry.unsubscribes) unsubscribe();
		const resources = resourcesOf(entry.def);
		entry.resourcesKey = JSON.stringify(resources);
		entry.unsubscribes = resources.map((resource) => subscribe(resource, () => onNotice(entry)));
	}

	/** End a registration: nothing of it is left to fire, wait or apply. */
	function remove(entry: Entry): void {
		clearTimers(entry);
		for (const unsubscribe of entry.unsubscribes) unsubscribe();
		entry.unsubscribes = [];
		entry.pending = 'none';
		entries.delete(entry.path);
		queue = queue.filter((queued) => queued !== entry);
		if (inflight?.entry === entry) dropInflight();
		show(entry.path, 0);
	}

	function take(list: readonly NavCountEntry[]): void {
		const next = new Map<string, NavCount>();
		// The first of two entries with one path wins.
		for (const { path, count } of list) if (!next.has(path)) next.set(path, count);
		for (const entry of [...entries.values()]) if (!next.has(entry.path)) remove(entry);
		for (const [path, def] of next) {
			const known = entries.get(path);
			if (known) {
				known.def = def;
				if (known.resourcesKey !== JSON.stringify(resourcesOf(def))) watch(known);
				continue;
			}
			const entry: Entry = {
				path,
				def,
				pending: 'none',
				// As after a session change: a read left behind by an earlier
				// registration of this path does not hold up the first one.
				active: true,
				overdue: true,
				timer: null,
				notice: null,
				resourcesKey: '',
				unsubscribes: []
			};
			entries.set(path, entry);
			watch(entry);
			// Opening the screen (or gaining an entry) is the user's doing.
			want(entry, 'forced');
		}
	}

	/**
	 * Nothing of the ended session is kept, and nothing is asked yet: the
	 * controller tells its listeners synchronously, before the shell can work out
	 * which entries the new session sees. The next `start` brings that list.
	 */
	function sessionChanged(): void {
		scope = session.scope();
		awaitingList = true;
		counts = {};
		dropInflight();
		queue = [];
		for (const entry of entries.values()) {
			clearTimers(entry);
			entry.pending = 'none';
		}
	}

	function onSession(): void {
		// The controller reports every snapshot change; only a new generation or owner counts.
		if (!running || scope === null || session.isCurrent(scope)) return;
		sessionChanged();
	}

	function onActivity(): void {
		for (const entry of entries.values()) entry.active = true;
		pump();
	}

	function onVisibility(): void {
		// Coming back to the tab is something the user did.
		if (visible()) onActivity();
	}

	function begin(list: readonly NavCountEntry[]): void {
		if (!running) {
			running = true;
			scope = session.scope();
			if (page !== null) {
				for (const type of ACTIVITY_EVENTS) {
					page.addEventListener(type, onActivity, { capture: true, passive: true });
				}
				page.addEventListener('visibilitychange', onVisibility);
			}
			unsubscribeSession = session.subscribe(onSession);
		} else if (scope === null || !session.isCurrent(scope)) {
			// The session's listener normally got here first.
			sessionChanged();
		}
		take(list);
		if (awaitingList) {
			awaitingList = false;
			for (const entry of entries.values()) {
				// A new session is the user's doing: an entry with a stuck read is asked too.
				entry.overdue = true;
				entry.active = true;
				want(entry, 'forced');
			}
		}
		pump();
	}

	function end(): void {
		if (!running) return;
		running = false;
		for (const entry of [...entries.values()]) remove(entry);
		dropInflight();
		queue = [];
		if (page !== null) {
			for (const type of ACTIVITY_EVENTS) {
				page.removeEventListener(type, onActivity, { capture: true });
			}
			page.removeEventListener('visibilitychange', onVisibility);
		}
		unsubscribeSession?.();
		unsubscribeSession = null;
		scope = null;
		awaitingList = false;
		warned = false;
		counts = {};
	}

	return {
		count(path) {
			return counts[path] ?? 0;
		},
		// Untracked: the shell calls these from an `$effect`, which must depend on
		// the entries it passes - not on the counts, the session or whatever state
		// an author's `read` looks at before its first `await`.
		start: (list) => untrack(() => begin(list)),
		stop: () => untrack(end)
	};
}

export const navCounts = createNavCountStore();
