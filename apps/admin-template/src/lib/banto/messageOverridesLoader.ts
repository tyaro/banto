/**
 * Reads the runtime message overrides while the app starts (Issue #1266,
 * ADR-0044 decision 4) and keeps a copy for the next start without a
 * connection. `setup.ts` awaits {@link startMessageOverrides} inside
 * `bantoReady`, i.e. before the root layout renders any route.
 *
 * The rules ({@link loadMessageOverrides}):
 *
 * - One read per page load, with a limit of about 2 s
 *   ({@link MESSAGE_OVERRIDES_TIMEOUT_MS}). The REST read is aborted at the
 *   limit; a Tauri `invoke` cannot be aborted, so its late answer is not used
 *   on this page but may still replace the stored copy.
 * - **A read that succeeded decides**, whatever it says. Its overrides are
 *   used when its fingerprint equals this build's, the standard texts
 *   otherwise - and the stored copy is replaced by it either way, also when
 *   it is empty or carries another fingerprint. So a reset on the server can
 *   never be undone by an older copy, and a copy written for another set of
 *   keys/placeholders is simply not used (a newer
 *   build of the screen that starts offline later finds the server's last
 *   answer for it).
 * - **The stored copy is used only when the read failed or ran out of time**
 *   (no connection, an old server without the route, a malformed answer), and
 *   only when its fingerprint equals this build's.
 * - **An answer replaces the copy only if nobody else stored one since its
 *   read started** (two tabs, or a late Tauri answer). Otherwise, unless both
 *   say the same, the copy is discarded: which one is newer is unknown, and
 *   the standard texts are the safe side. No clock is involved.
 * - Nothing here throws: storage that is missing, full or holds broken JSON
 *   only means "no copy".
 *
 * The copy lives in `localStorage` under a key per way of running (Tauri /
 * server) and base path, so two deployments on one origin do not share it.
 * The demo never reads or stores anything.
 *
 * **Standard texts for this tab** (decision 9): opening any URL of the app
 * with `?banto-messages=standard` makes this tab use the standard texts - no
 * read, no stored copy - until `?banto-messages=custom` is opened or the tab
 * is closed. The choice is kept in `sessionStorage`, so reloads and moving
 * between screens keep it (see {@link standardMessagesRequested}).
 */
import { invoke } from '@tauri-apps/api/core';
import { CSRF_HEADER } from './environment';
import {
	BUILD_FINGERPRINT,
	parseDelivery,
	setMessageOverrides,
	type MessageOverrideDelivery
} from './messageOverrides';

/** How long the start of the app waits for the overrides (ADR-0044 decision 4: about 2 s). */
export const MESSAGE_OVERRIDES_TIMEOUT_MS = 2000;

/** URL query parameter: `standard` = this tab shows the standard texts, `custom` = back to normal. */
export const STANDARD_MESSAGES_PARAM = 'banto-messages';
/** sessionStorage key of that choice (this tab only; survives a reload). */
export const STANDARD_MESSAGES_KEY = 'banto.messageOverrides.standard';
/** localStorage key prefix of the stored copy. */
const COPY_KEY_PREFIX = 'banto.messageOverrides.';

const PATH = '/api/message-overrides';

type KeyValueStore = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

/** What {@link loadMessageOverrides} ended up using. */
export type MessageOverridesSource = 'off' | 'server' | 'copy' | 'standard';

export interface LoadMessageOverridesOptions {
	/** This build's fingerprint; `null` = the build has no override hook (nothing is read). */
	readonly fingerprint: string | null;
	/** Reads the delivery. May reject; should stop when `signal` aborts if it can. */
	readonly read: (signal: AbortSignal) => Promise<unknown>;
	/** Where the copy is kept, or `null` when there is no usable storage. */
	readonly storage: KeyValueStore | null;
	/** The copy's key in `storage`. */
	readonly copyKey: string;
	readonly timeoutMs?: number;
	/** Receives the texts to use (`null` = standard). Default: the app's runtime. */
	readonly apply?: (overrides: MessageOverrideDelivery['overrides'] | null) => void;
}

/** The stored text as it is (`null` = none, or unreadable storage). */
function readRaw(storage: KeyValueStore | null, key: string): string | null {
	try {
		return storage?.getItem(key) ?? null;
	} catch {
		return null;
	}
}

/** The delivery in a stored text; `null` for no copy, a discarded one or broken JSON. */
function parseCopy(raw: string | null): MessageOverrideDelivery | null {
	if (raw === null) return null;
	try {
		return parseDelivery(JSON.parse(raw));
	} catch {
		return null;
	}
}

/**
 * The text to store. `id` makes every write different, so "unchanged since my
 * read started" can be told from "replaced by the same content". Without a
 * delivery it is a discarded copy: no texts, but still a visible change.
 * (Not `crypto.randomUUID`: that needs HTTPS, and LAN sharing is plain HTTP.)
 */
function copyText(delivery: MessageOverrideDelivery | null): string {
	const id = `${Date.now()}-${Math.random()}`;
	return JSON.stringify(
		delivery === null
			? { id }
			: { id, fingerprint: delivery.fingerprint, overrides: delivery.overrides }
	);
}

const sameDelivery = (a: MessageOverrideDelivery | null, b: MessageOverrideDelivery) =>
	a !== null &&
	a.fingerprint === b.fingerprint &&
	JSON.stringify(a.overrides) === JSON.stringify(b.overrides);

/**
 * Stores the answer of a read. `before` is the stored text when that read
 * started. If another read has stored something since, there is no telling
 * which answer is newer (clocks can be set back), so a different content
 * discards the copy: the next start without a connection then shows the
 * standard texts, never texts that were reset.
 */
function storeCopy(
	storage: KeyValueStore | null,
	key: string,
	delivery: MessageOverrideDelivery,
	before: string | null
): void {
	if (storage === null) return;
	const current = readRaw(storage, key);
	const unchanged = current === before;
	if (!unchanged && sameDelivery(parseCopy(current), delivery)) return;
	// If it cannot be written (full / unavailable), the old copy must still go.
	const attempts = [
		...(unchanged ? [() => storage.setItem(key, copyText(delivery))] : []),
		() => storage.setItem(key, copyText(null)),
		() => storage.removeItem(key)
	];
	for (const attempt of attempts) {
		try {
			attempt();
			return;
		} catch {
			// Try the next one.
		}
	}
}

/** One start-up read with its fallback to the stored copy. Never rejects. */
export async function loadMessageOverrides(
	options: LoadMessageOverridesOptions
): Promise<MessageOverridesSource> {
	const { fingerprint, storage, copyKey } = options;
	const apply = options.apply ?? setMessageOverrides;
	if (fingerprint === null) return 'off';

	const use = (delivery: MessageOverrideDelivery | null, source: 'server' | 'copy') => {
		if (delivery === null || delivery.fingerprint !== fingerprint) {
			apply(null);
			return 'standard' as const;
		}
		apply(delivery.overrides);
		return source;
	};

	const before = readRaw(storage, copyKey);
	const controller = new AbortController();
	let timer: ReturnType<typeof setTimeout> | undefined;
	const limit = new Promise<'late'>((done) => {
		timer = setTimeout(() => done('late'), options.timeoutMs ?? MESSAGE_OVERRIDES_TIMEOUT_MS);
	});
	// Not tied to the limit: an answer after it may still replace the stored copy.
	const answer = (async () => options.read(controller.signal))().then(
		(value) => {
			const delivery = parseDelivery(value);
			if (delivery !== null) storeCopy(storage, copyKey, delivery, before);
			return delivery;
		},
		() => null
	);
	try {
		const first = await Promise.race([answer, limit]);
		if (first === 'late') controller.abort();
		else if (first !== null) return use(first, 'server');
		return use(parseCopy(readRaw(storage, copyKey)), 'copy');
	} catch {
		// Only `apply` can throw here; fall back to the standard texts.
		return 'standard';
	} finally {
		clearTimeout(timer);
	}
}

function storageOrNull(name: 'localStorage' | 'sessionStorage'): Storage | null {
	try {
		// The getter itself throws where storage is blocked.
		return (globalThis as Partial<Record<typeof name, Storage>>)[name] ?? null;
	} catch {
		return null;
	}
}

/**
 * Whether this tab was asked to show the standard texts. `search` is the
 * page's query string: `banto-messages=standard` turns it on and
 * `banto-messages=custom` off, for this tab (`session`); without the
 * parameter the tab's earlier choice holds. Without usable sessionStorage the
 * parameter still works for the page it is on.
 */
export function standardMessagesRequested(search: string, session: KeyValueStore | null): boolean {
	let choice: string | null = null;
	try {
		choice = new URLSearchParams(search).get(STANDARD_MESSAGES_PARAM);
	} catch {
		// Unreadable query: as if absent.
	}
	try {
		if (choice === 'standard') session?.setItem(STANDARD_MESSAGES_KEY, '1');
		else if (choice === 'custom') session?.removeItem(STANDARD_MESSAGES_KEY);
		else return session?.getItem(STANDARD_MESSAGES_KEY) === '1';
	} catch {
		// Best-effort.
	}
	return choice === 'standard';
}

/**
 * Turns "standard texts for this tab" on or off; takes effect at the next
 * page load (the caller reloads). For the search-box command of the edit
 * screen (ADR-0044 decision 9) - a Tauri window has no URL bar.
 */
export function setStandardMessagesForTab(on: boolean): void {
	try {
		const session = storageOrNull('sessionStorage');
		if (on) session?.setItem(STANDARD_MESSAGES_KEY, '1');
		else session?.removeItem(STANDARD_MESSAGES_KEY);
	} catch {
		// Best-effort.
	}
}

/** The stored copy's key: one per way of running and base path (`resolve('/')`, e.g. `/` or `/banto/`). */
export function messageOverridesCopyKey(mode: 'tauri' | 'server', basePath: string): string {
	return `${COPY_KEY_PREFIX}${mode}:${basePath === '' ? '/' : basePath}`;
}

async function readFromServer(signal: AbortSignal): Promise<unknown> {
	const response = await fetch(PATH, { headers: CSRF_HEADER, cache: 'no-store', signal });
	// An older server has no such route (404): a failed read like any other.
	if (!response.ok) throw new Error(`${response.status}`);
	return response.json();
}

/**
 * The choice of this page load. Read when this module is evaluated (the root
 * layout imports it through `setup.ts`), not in {@link startMessageOverrides}:
 * that runs after the server has been probed, and by then the redirect of `/`
 * may have replaced the URL and dropped the query.
 */
const standardForThisPage =
	BUILD_FINGERPRINT !== null &&
	standardMessagesRequested(
		typeof location === 'undefined' ? '' : location.search,
		storageOrNull('sessionStorage')
	);

/**
 * The app's start-up step: called by `setup.ts` once the way of running is
 * known (never for the demo, conventions §10). Resolves within about 2 s and
 * never rejects - the app starts with the standard texts when anything fails.
 */
export async function startMessageOverrides(mode: 'tauri' | 'server'): Promise<void> {
	try {
		if (BUILD_FINGERPRINT === null) return;
		if (standardForThisPage) return;
		// Loaded here, not at the top: only a build that has the hook needs it, and
		// the unit tests of setup.ts stay free of SvelteKit's runtime.
		const { resolve } = await import('$app/paths');
		await loadMessageOverrides({
			fingerprint: BUILD_FINGERPRINT,
			read: mode === 'tauri' ? () => invoke<unknown>('message_overrides_get') : readFromServer,
			storage: storageOrNull('localStorage'),
			copyKey: messageOverridesCopyKey(mode, resolve('/'))
		});
	} catch {
		// The standard texts are always there.
	}
}
