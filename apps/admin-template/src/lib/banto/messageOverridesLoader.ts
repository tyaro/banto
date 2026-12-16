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
 *   on this page but still replaces the stored copy.
 * - **A read that succeeded decides**, whatever it says. Its overrides are
 *   used when its fingerprint equals this build's, the standard texts
 *   otherwise - and the stored copy is replaced by it either way, also when
 *   it is empty or carries another fingerprint. So a reset on the server can
 *   never be undone by an older copy, and a copy written for another set of
 *   keys/placeholders is simply ignored by {@link useStoredCopy} (a newer
 *   build of the screen that starts offline later finds the server's last
 *   answer for it).
 * - **The stored copy is used only when the read failed or ran out of time**
 *   (no connection, an old server without the route, a malformed answer), and
 *   only when its fingerprint equals this build's.
 * - A stored copy records when its read STARTED. An answer whose read started
 *   earlier than the stored one's never replaces it (two tabs, or a late
 *   Tauri answer).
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

/** The stored copy: a delivery plus when its read started (`Date.now()`). */
interface StoredCopy extends MessageOverrideDelivery {
	readonly requestedAt: number;
}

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
	readonly now?: () => number;
	readonly timeoutMs?: number;
	/** Receives the texts to use (`null` = standard). Default: the app's runtime. */
	readonly apply?: (overrides: MessageOverrideDelivery['overrides'] | null) => void;
}

function readCopy(storage: KeyValueStore | null, key: string): StoredCopy | null {
	if (storage === null) return null;
	try {
		const raw = storage.getItem(key);
		if (raw === null) return null;
		const value: unknown = JSON.parse(raw);
		const delivery = parseDelivery(value);
		const requestedAt = (value as { requestedAt?: unknown } | null)?.requestedAt;
		if (delivery === null || typeof requestedAt !== 'number' || !Number.isFinite(requestedAt)) {
			return null;
		}
		return { ...delivery, requestedAt };
	} catch {
		return null; // Unavailable storage or broken JSON: no copy.
	}
}

/**
 * Replaces the stored copy with `delivery`, unless the stored one comes from
 * a read that started later. If it cannot be written (full / unavailable),
 * the old copy is removed instead: an outdated copy must not survive a
 * successful read.
 */
function storeCopy(
	storage: KeyValueStore | null,
	key: string,
	delivery: MessageOverrideDelivery,
	requestedAt: number,
	now: number
): void {
	if (storage === null) return;
	const existing = readCopy(storage, key);
	// A stamp from the future (the clock was set back) is not trusted, otherwise
	// that copy could not be replaced until the clock catches up.
	if (existing !== null && existing.requestedAt > requestedAt && existing.requestedAt <= now) {
		return;
	}
	try {
		const copy: StoredCopy = {
			fingerprint: delivery.fingerprint,
			overrides: delivery.overrides,
			requestedAt
		};
		storage.setItem(key, JSON.stringify(copy));
	} catch {
		try {
			storage.removeItem(key);
		} catch {
			// Nothing left to try.
		}
	}
}

/** One start-up read with its fallback to the stored copy. Never rejects. */
export async function loadMessageOverrides(
	options: LoadMessageOverridesOptions
): Promise<MessageOverridesSource> {
	const { fingerprint, storage, copyKey } = options;
	const apply = options.apply ?? setMessageOverrides;
	const now = options.now ?? Date.now;
	if (fingerprint === null) return 'off';

	const use = (delivery: MessageOverrideDelivery | null, source: 'server' | 'copy') => {
		if (delivery === null || delivery.fingerprint !== fingerprint) {
			apply(null);
			return 'standard' as const;
		}
		apply(delivery.overrides);
		return source;
	};

	const requestedAt = now();
	const controller = new AbortController();
	let timer: ReturnType<typeof setTimeout> | undefined;
	const limit = new Promise<'late'>((done) => {
		timer = setTimeout(() => done('late'), options.timeoutMs ?? MESSAGE_OVERRIDES_TIMEOUT_MS);
	});
	// Not tied to the limit: an answer after it still replaces the stored copy.
	const answer = (async () => options.read(controller.signal))().then(
		(value) => {
			const delivery = parseDelivery(value);
			if (delivery !== null) storeCopy(storage, copyKey, delivery, requestedAt, now());
			return delivery;
		},
		() => null
	);
	try {
		const first = await Promise.race([answer, limit]);
		if (first === 'late') controller.abort();
		else if (first !== null) return use(first, 'server');
		return use(readCopy(storage, copyKey), 'copy');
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
 * The app's start-up step: called by `setup.ts` once the way of running is
 * known (never for the demo, conventions §10). Resolves within about 2 s and
 * never rejects - the app starts with the standard texts when anything fails.
 */
export async function startMessageOverrides(mode: 'tauri' | 'server'): Promise<void> {
	try {
		if (BUILD_FINGERPRINT === null) return;
		const search = typeof location === 'undefined' ? '' : location.search;
		if (standardMessagesRequested(search, storageOrNull('sessionStorage'))) return;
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
