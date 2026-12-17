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
 * - **Every answer is stored under a key of its own** and removes only the
 *   copies that were there when its read started. Two tabs, or a late Tauri
 *   answer, can therefore leave several copies; if they differ, which one is
 *   newer is unknown and none is used - the standard texts are the safe side -
 *   until the next successful read. No clock or lock is involved.
 * - **The languages an administrator added** (`languages`, decision 3) travel
 *   with the texts and follow the same rules: they are part of the stored
 *   copy and of the comparison between copies, and there are none whenever
 *   the overrides are not used (another fingerprint, no answer and no copy).
 *   `displayLanguage.ts` is told the list together with the texts.
 * - Nothing here throws: storage that is missing, full or holds broken JSON
 *   only means "no copy".
 *
 * The copies live in `localStorage` under a key prefix per way of running (Tauri /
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
import { setAddedLanguages } from './displayLanguage';
import { CSRF_HEADER } from './environment';
import {
	BUILD_FINGERPRINT,
	parseDelivery,
	setMessageOverrides,
	type AddedLanguage,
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
/** Storage that can also list its keys. */
type CopyStore = KeyValueStore & Pick<Storage, 'key' | 'length'>;

/** What {@link loadMessageOverrides} ended up using. */
export type MessageOverridesSource = 'off' | 'server' | 'copy' | 'standard';

export interface LoadMessageOverridesOptions {
	/** This build's fingerprint; `null` = the build has no override hook (nothing is read). */
	readonly fingerprint: string | null;
	/** Reads the delivery. May reject; should stop when `signal` aborts if it can. */
	readonly read: (signal: AbortSignal) => Promise<unknown>;
	/** Where the copy is kept, or `null` when there is no usable storage. */
	readonly storage: CopyStore | null;
	/** What the keys of the copies in `storage` start with (`<copyKey>#<id>`). */
	readonly copyKey: string;
	readonly timeoutMs?: number;
	/**
	 * Receives the texts to use (`null` = standard) and the added languages
	 * (none with the standard texts). Default: the app's runtime.
	 */
	readonly apply?: (
		overrides: MessageOverrideDelivery['overrides'] | null,
		languages: readonly AddedLanguage[]
	) => void;
}

/** The app's runtime: the texts first, so the language that is then resolved finds them. */
function applyToRuntime(
	overrides: MessageOverrideDelivery['overrides'] | null,
	languages: readonly AddedLanguage[]
): void {
	setMessageOverrides(overrides);
	setAddedLanguages(languages);
}

/** The storage keys of all copies under `copyKey` (one per read that stored something). */
function copyKeys(storage: CopyStore | null, copyKey: string): string[] {
	const keys: string[] = [];
	try {
		for (let i = 0; storage !== null && i < storage.length; i++) {
			const key = storage.key(i);
			if (key?.startsWith(`${copyKey}#`)) keys.push(key);
		}
	} catch {
		return []; // Unavailable storage: no copy.
	}
	return keys;
}

/**
 * The stored copy, or `null` when there is none, one is unreadable, or
 * several differ: then it is unknown which answer is the newest.
 */
function readCopy(storage: CopyStore | null, copyKey: string): MessageOverrideDelivery | null {
	const found = new Map<string, MessageOverrideDelivery>();
	try {
		for (const key of copyKeys(storage, copyKey)) {
			const delivery = parseDelivery(JSON.parse(storage?.getItem(key) ?? 'null'));
			if (delivery === null) return null;
			found.set(
				JSON.stringify([delivery.fingerprint, delivery.overrides, delivery.languages]),
				delivery
			);
		}
	} catch {
		return null; // Unavailable storage or broken JSON.
	}
	return found.size === 1 ? [...found.values()][0] : null;
}

/**
 * Stores the answer of a read under a key of its own, then removes the copies
 * that were there when that read started (`before`): those are older for sure.
 *
 * Nothing is ever overwritten or decided from what is there NOW, so it does
 * not matter how the writes of two tabs interleave (localStorage has no lock,
 * and Web Locks need HTTPS while LAN sharing is plain HTTP): both answers stay
 * until the next successful read, and {@link readCopy} uses them only if they
 * agree.
 */
function storeCopy(
	storage: CopyStore | null,
	copyKey: string,
	delivery: MessageOverrideDelivery,
	before: readonly string[]
): void {
	if (storage === null) return;
	const key = `${copyKey}#${Date.now()}-${Math.random()}`;
	const { fingerprint, overrides, languages } = delivery;
	const write = (text: string): boolean => {
		try {
			storage.setItem(key, text);
			return true;
		} catch {
			return false;
		}
	};
	const copy = JSON.stringify({ fingerprint, overrides, languages });
	// Full: a small unreadable copy still keeps an older answer from being used.
	const marker = 'null';
	const complete = write(copy);
	if (!complete) write(marker);
	for (const old of before) {
		try {
			storage.removeItem(old);
		} catch {
			// Nothing left to try.
		}
	}
	// Removing them may have made room.
	if (!complete && !write(copy)) write(marker);
}

/** One start-up read with its fallback to the stored copy. Never rejects. */
export async function loadMessageOverrides(
	options: LoadMessageOverridesOptions
): Promise<MessageOverridesSource> {
	const { fingerprint, storage, copyKey } = options;
	const apply = options.apply ?? applyToRuntime;
	if (fingerprint === null) return 'off';

	const use = (delivery: MessageOverrideDelivery | null, source: 'server' | 'copy') => {
		if (delivery === null || delivery.fingerprint !== fingerprint) {
			apply(null, []);
			return 'standard' as const;
		}
		apply(delivery.overrides, delivery.languages);
		return source;
	};

	const before = copyKeys(storage, copyKey);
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
 * The URL without the choice, once the tab remembers it ({@link standardMessagesRequested});
 * `null` when there is nothing to take out. Left in, the choice would be made again by
 * every full load of that URL: the Back button, a bookmark, a link sent to someone. Where
 * sessionStorage does not work the parameter is the only memory there is, so it stays.
 */
export function urlWithoutMessagesChoice(href: string, session: KeyValueStore | null): URL | null {
	try {
		const url = new URL(href);
		const choice = url.searchParams.get(STANDARD_MESSAGES_PARAM);
		if (session === null || (choice !== 'standard' && choice !== 'custom')) return null;
		if ((session.getItem(STANDARD_MESSAGES_KEY) === '1') !== (choice === 'standard')) return null;
		url.searchParams.delete(STANDARD_MESSAGES_PARAM);
		return url;
	} catch {
		return null;
	}
}

/**
 * Opens the current page again with the standard texts, or with the
 * administrator's, for this tab only (the search-box commands, `commands.ts`;
 * ADR-0044 decision 9 - a Tauri window has no URL bar). The choice travels in
 * the URL instead of being stored here: with unsaved input the browser asks
 * before leaving, and staying must not leave a choice behind that a later
 * reload would apply.
 */
export function reopenWithMessages(choice: 'standard' | 'custom'): void {
	const url = new URL(location.href);
	url.searchParams.set(STANDARD_MESSAGES_PARAM, choice);
	location.replace(url);
}

/** What the keys of the stored copies start with: one per way of running and base path (`resolve('/')`, e.g. `/` or `/banto/`). */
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
takeChoiceOutOfUrl();
if (BUILD_FINGERPRINT !== null && typeof addEventListener === 'function') {
	addEventListener('pageshow', (event) => {
		if (event.persisted) reloadIfChoiceChanged();
	});
}

/**
 * Going back can bring a page back as it was left (the browser's back/forward
 * cache): nothing above runs again, so a page left before the tab's choice
 * changed would still show the other texts. Without usable sessionStorage
 * there is no choice to compare with.
 */
function reloadIfChoiceChanged(): void {
	try {
		const session = storageOrNull('sessionStorage');
		if (session === null) return;
		const standard = session.getItem(STANDARD_MESSAGES_KEY) === '1';
		if (standard !== standardForThisPage) location.reload();
	} catch {
		// The page stays as it was left.
	}
}

/**
 * Runs with the module. The root layout imports it, and SvelteKit loads that
 * layout before it reads the URL, so neither the router nor a screen that
 * writes its own query back ever sees the parameter.
 */
function takeChoiceOutOfUrl(): void {
	if (BUILD_FINGERPRINT === null || typeof history === 'undefined') return;
	try {
		const url = urlWithoutMessagesChoice(location.href, storageOrNull('sessionStorage'));
		if (url !== null) history.replaceState(history.state, '', url);
	} catch {
		// Best-effort: the choice itself has been made.
	}
}

/** Set by {@link startMessageOverrides}: this page runs against a backend that stores overrides. */
let started = false;

/**
 * Whether the texts can be edited on this page (the edit screen and its
 * navigation entry, ADR-0044 decision 9): the build has the override hook and
 * the app runs against a backend (Tauri or a server) - never the demo, which
 * has no stored overrides. `false` until the app has started.
 */
export function messageOverridesEditable(): boolean {
	return started;
}

/** Whether this tab was opened with the standard texts ({@link standardMessagesRequested}), so overrides do not show on it. */
export function standardMessagesTab(): boolean {
	return standardForThisPage;
}

/**
 * The app's start-up step: called by `setup.ts` once the way of running is
 * known (never for the demo, conventions §10). Resolves within about 2 s and
 * never rejects - the app starts with the standard texts when anything fails.
 */
export async function startMessageOverrides(mode: 'tauri' | 'server'): Promise<void> {
	try {
		if (BUILD_FINGERPRINT === null) return;
		started = true;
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
