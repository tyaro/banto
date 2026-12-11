/**
 * Is this session's link to the issuer healthy (Issue #1195 段 B5c, ADR-0042
 * "段 B5c で決めたこと")? A joining app's logged-in screen shows a band while
 * the issuer is not reached (permission changes have not arrived) or its
 * answer cannot be verified. Nothing pushes that state, so the monitor reads
 * it (`AuthProvider.identityLink`, or any reader of the same shape).
 *
 * The rules, fixed by `tests/identityLinkMonitor.test.ts`:
 *
 * - **When it reads.** Once on `start()` (if the page is visible), then one
 *   read is DUE `intervalMs` after the previous one settled (default 60 s -
 *   the joiner's default review interval; reading more often cannot show
 *   anything new). A due read runs only while the page is visible AND the
 *   user did something (a key, a pointer press, coming back to the tab) since
 *   the previous read began; otherwise it waits for the next such thing and
 *   runs then. So a hidden or unattended tab sends nothing - the HTTP reader
 *   is `GET /api/auth/identity`, which slides the session's idle window, and
 *   a timer alone must not keep a session alive.
 * - **One at a time.** A read in flight is never doubled; `refresh()` asks
 *   for one more right after it.
 * - **A read has a deadline.** One that has not settled after `timeoutMs`
 *   (default 50 s) is aborted (the `signal` handed to `read`) and counts as
 *   a failed read, whether or not the reader honours the signal: what is
 *   shown stays, the next read is due one interval later, and a `refresh()`
 *   that arrived meanwhile reads right then. Its answer - if it still
 *   arrives - is dropped. The deadline is not something the user did: after
 *   it, an unattended tab still sends nothing.
 * - **A failed read changes nothing.** A rejection (unreachable server, a
 *   `500`, a stale answer) keeps what is shown and the next read is due as
 *   usual: "the server is unreachable" is the connection monitor's to say.
 * - **Generations.** `reset()` (logout, another user - wire the provider's
 *   `onCredentialChanged` through `sessionChanged`) starts a new generation:
 *   what is shown clears at once, the read in flight is aborted, and its
 *   answer - if it still arrives - is dropped. `stop()` does the same and
 *   removes every timer and listener; nothing is applied after it.
 * - **The time.** `verifiedAt` is this browser's clock minus the server's
 *   `verifiedSecondsAgo`. While the link stays unverified/unreachable it is
 *   kept unless it moves by `VERIFIED_AT_TOLERANCE_MS` or more, so request
 *   latency does not make the shown minute flicker.
 *
 * Without `document` (SSR, tests) the page counts as visible and no activity
 * is heard: pass `page` to drive it.
 */
import type { IdentityLinkReading } from './provider';

/** What the band shows: `null` is "nothing to say" (no session, no link, or not read yet). */
export type IdentityLinkStatus = 'verified' | 'unreachable' | 'unverified';

/** Time between reads. The joiner reviews a session every 60 s by default (ADR-0042 §6). */
export const DEFAULT_IDENTITY_LINK_INTERVAL_MS = 60_000;

/**
 * How long one read may take. Longer than the longest a healthy server
 * waits, shorter than the interval. `GET /api/auth/identity` is not only a
 * value the server holds: for a session that is due for review it waits for
 * the issuer's re-check. The server cuts each round trip at
 * `JoinerConfig::request_timeout` (default 10 s) and waits for at most four
 * of them (`VERDICT_WAIT_ROUND_TRIPS`; a key refresh is three) - 40 s by
 * default. A shorter deadline here would drop a verdict the server is still
 * about to give and leave the band on its previous state. 50 s is that
 * limit plus 10 s of slack, and 10 s under the interval (60 s), so a stalled
 * read still ends before the next one is due. If the app changed the
 * server's `request_timeout`, set `timeoutMs` to `request_timeout` x 4 plus
 * some slack (and keep it under `intervalMs`).
 */
export const DEFAULT_IDENTITY_LINK_TIMEOUT_MS = 50_000;

/** A `verifiedAt` closer than this to the one shown is the same moment. */
export const VERIFIED_AT_TOLERANCE_MS = 5_000;

/** The `document` part the monitor uses: visibility, and the events that count as activity. */
export interface IdentityLinkPage {
	readonly visibilityState: string;
	addEventListener(type: string, listener: () => void, options?: AddEventListenerOptions): void;
	removeEventListener(type: string, listener: () => void, options?: EventListenerOptions): void;
}

type TimerHandle = ReturnType<typeof setTimeout>;

export interface IdentityLinkMonitorOptions {
	/**
	 * Reads the link once; rejects when it could not be read.
	 * `authProvider.identityLink` fits. `signal` aborts on `reset()`, `stop()`
	 * and when the read's deadline (`timeoutMs`) expires: hand it on to the
	 * request (`fetch`, or whatever a Tauri reader can cancel).
	 */
	read: (options: { signal: AbortSignal }) => Promise<IdentityLinkReading>;
	/** Default `DEFAULT_IDENTITY_LINK_INTERVAL_MS`; clamped to at least 1 s. */
	intervalMs?: number;
	/**
	 * Deadline of one read. Default `DEFAULT_IDENTITY_LINK_TIMEOUT_MS`;
	 * clamped to at least 1 s (it cannot be turned off: a read that never
	 * settles would stop the monitor for good).
	 */
	timeoutMs?: number;
	/**
	 * Told when the session changed (logout, login, another tab's): the
	 * monitor `reset()`s. `authProvider.onCredentialChanged` fits. Subscribed
	 * on `start()`, unsubscribed on `stop()`.
	 */
	sessionChanged?: (listener: () => void) => () => void;
	/** Default `document` when it exists; `null` hears nothing and counts as visible. */
	page?: IdentityLinkPage | null;
	/** Injection point for tests. */
	now?: () => number;
	scheduler?: {
		setTimeout: (fn: () => void, ms: number) => TimerHandle;
		clearTimeout: (handle: TimerHandle) => void;
	};
}

export interface IdentityLinkMonitor {
	/** Reactive. `null`: nothing to say. */
	readonly status: IdentityLinkStatus | null;
	/** Reactive. When the issuer last vouched for the session (epoch ms, this browser's clock), if known. */
	readonly verifiedAt: number | null;
	/** Begin reading. Idempotent. */
	start(): void;
	/** Stop: no timer, no listener, no request left; later answers are dropped. `start()` begins again. */
	stop(): void;
	/** The session changed: clear what is shown, drop the read in flight, read again. */
	reset(): void;
	/** Read now (a navigation, a "retry" button), whatever the interval says. Still one at a time, and not while hidden. */
	refresh(): void;
}

const ACTIVITY_EVENTS = ['pointerdown', 'keydown'] as const;

function defaultPage(): IdentityLinkPage | null {
	if (typeof document === 'undefined' || typeof document.addEventListener !== 'function') {
		return null;
	}
	return document;
}

export function createIdentityLinkMonitor(
	options: IdentityLinkMonitorOptions
): IdentityLinkMonitor {
	const page = options.page === undefined ? defaultPage() : options.page;
	const now = options.now ?? (() => Date.now());
	const scheduler = options.scheduler ?? {
		setTimeout: (fn: () => void, ms: number) => setTimeout(fn, ms),
		clearTimeout: (handle: TimerHandle) => clearTimeout(handle)
	};
	const requested = options.intervalMs ?? DEFAULT_IDENTITY_LINK_INTERVAL_MS;
	const intervalMs = Number.isFinite(requested)
		? Math.max(1_000, requested)
		: DEFAULT_IDENTITY_LINK_INTERVAL_MS;
	const requestedTimeout = options.timeoutMs ?? DEFAULT_IDENTITY_LINK_TIMEOUT_MS;
	const timeoutMs = Number.isFinite(requestedTimeout)
		? Math.max(1_000, requestedTimeout)
		: DEFAULT_IDENTITY_LINK_TIMEOUT_MS;

	let status = $state<IdentityLinkStatus | null>(null);
	let verifiedAt = $state<number | null>(null);

	let running = false;
	/** Bumped by `reset()` / `stop()`: an answer of an older generation is dropped. */
	let generation = 0;
	let inflight: AbortController | null = null;
	let timer: TimerHandle | null = null;
	/** The deadline of the read in flight. */
	let deadline: TimerHandle | null = null;
	/** A read is wanted and waits for visibility + activity. */
	let due = false;
	/** The user did something since the last read began. */
	let active = false;
	/** `refresh()` arrived during a read: read once more after it. */
	let again = false;
	let unsubscribe: (() => void) | null = null;

	const visible = (): boolean => page === null || page.visibilityState !== 'hidden';

	function clearTimer(): void {
		if (timer !== null) scheduler.clearTimeout(timer);
		timer = null;
	}

	function clearDeadline(): void {
		if (deadline !== null) scheduler.clearTimeout(deadline);
		deadline = null;
	}

	function apply(reading: IdentityLinkReading): void {
		if (reading.status === 'none') {
			status = null;
			verifiedAt = null;
			return;
		}
		if (reading.status === 'unverified') {
			// The refusal carries no time: what an earlier reading of this
			// generation gave stays.
			status = 'unverified';
			return;
		}
		const at = now() - reading.verifiedSecondsAgo * 1_000;
		const keep =
			reading.status === 'unreachable' &&
			status !== 'verified' &&
			verifiedAt !== null &&
			Math.abs(at - verifiedAt) < VERIFIED_AT_TOLERANCE_MS;
		if (!keep) verifiedAt = at;
		status = reading.status;
	}

	function read(): void {
		if (!running || inflight !== null) return;
		clearTimer();
		due = false;
		active = false;
		again = false;
		const mine = generation;
		const controller = new AbortController();
		inflight = controller;
		const settle = (reading: IdentityLinkReading | null): void => {
			// `inflight !== controller` also drops the late answer of a read
			// its deadline already gave up on.
			if (mine !== generation || inflight !== controller) return;
			inflight = null;
			clearDeadline();
			if (reading !== null) apply(reading);
			if (again) {
				attempt(true);
				return;
			}
			timer = scheduler.setTimeout(() => {
				timer = null;
				attempt(false);
			}, intervalMs);
		};
		deadline = scheduler.setTimeout(() => {
			deadline = null;
			if (mine !== generation || inflight !== controller) return;
			// Settle first: the reader's rejection on abort must find the
			// read already given up.
			settle(null);
			controller.abort();
		}, timeoutMs);
		let pending: Promise<IdentityLinkReading>;
		try {
			pending = options.read({ signal: controller.signal });
		} catch {
			settle(null);
			return;
		}
		pending.then(settle, () => settle(null));
	}

	/** Read if allowed now; otherwise leave it due. `forced` skips the activity rule (never the visibility one). */
	function attempt(forced: boolean): void {
		if (!running) return;
		if (inflight !== null) {
			if (forced) again = true;
			return;
		}
		if (visible() && (forced || active)) read();
		else due = true;
	}

	function onActivity(): void {
		active = true;
		if (due) attempt(false);
	}

	function onVisibility(): void {
		// Coming back to the tab is something the user did.
		if (visible()) onActivity();
	}

	function dropInflight(): void {
		generation += 1;
		inflight?.abort();
		inflight = null;
		again = false;
		clearTimer();
		clearDeadline();
	}

	function reset(): void {
		status = null;
		verifiedAt = null;
		if (!running) return;
		dropInflight();
		// A new session is the user's doing (here or in another tab); a
		// hidden tab reads when it is looked at again.
		attempt(true);
	}

	return {
		get status() {
			return status;
		},
		get verifiedAt() {
			return verifiedAt;
		},
		start() {
			if (running) return;
			running = true;
			if (page !== null) {
				for (const type of ACTIVITY_EVENTS) {
					page.addEventListener(type, onActivity, { capture: true, passive: true });
				}
				page.addEventListener('visibilitychange', onVisibility);
			}
			unsubscribe = options.sessionChanged?.(reset) ?? null;
			// Opening the screen is the user's doing.
			attempt(true);
		},
		stop() {
			if (!running) return;
			running = false;
			dropInflight();
			due = false;
			active = false;
			if (page !== null) {
				for (const type of ACTIVITY_EVENTS) {
					page.removeEventListener(type, onActivity, { capture: true });
				}
				page.removeEventListener('visibilitychange', onVisibility);
			}
			unsubscribe?.();
			unsubscribe = null;
			status = null;
			verifiedAt = null;
		},
		reset,
		refresh() {
			attempt(true);
		}
	};
}
