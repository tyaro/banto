/**
 * i18n locale runtime for the admin-template app (ADR-0005). **App layer
 * ONLY** — the `@banto/*` packages never import
 * this (conventions §5); they receive already-resolved strings via `messages`
 * props (i18n layer ①). This module bridges Paraglide's compiled runtime
 * (`#lib/paraglide`) to Banto's existing provider/settings plumbing so locale
 * resolution + persistence stay in the provider/setup layer (conventions §10),
 * exactly like theme/vibrancy in settings.svelte.ts.
 *
 * base/source locale is English (the message source of truth, conventions §13),
 * but the effective **default display locale is Japanese** so single-language
 * installs see zero visual change. That split is implemented by a custom
 * Paraglide client strategy `"custom-banto"` (registered below; compiled into
 * the `strategy` array in vite.config.ts and the `paraglide:compile` script),
 * which resolves the locale from:
 *   1. this tab's `localStorage['banto.locale']` — the FOUC cache, same role
 *      as `banto.theme` (app.html restores `<html lang>` from it before first
 *      paint); else
 *   2. `DEFAULT_LOCALE` (`'ja'`).
 * Because the custom strategy always returns a value in the browser, the
 * `'baseLocale'` fallback in the strategy array only fires on the
 * server/prerender (the empty SPA shell), keeping `en` as the compile-time
 * base without ever showing English by default in a real tab. adapter-static
 * has no server runtime, so locale is resolved entirely client-side — no URL
 * prefixes, cookies parsed on a server, or SvelteKit hooks (ADR-0005).
 *
 * Persistence rides on the mode-matched `UiSettingsProvider` (M12,
 * `getUiSettings()`) like theme: localStorage is the FOUC cache + demo
 * fallback, and the provider holds the account's choice. The provider is
 * written ONLY when the user actually switches the language (the strategy's
 * `setLocale` with a value different from this page's) - never by merely
 * opening a page (Paraglide's first `getLocale()` calls `setLocale(resolved)`
 * with the value it just read; that must stay a no-op, otherwise two devices
 * with different languages overwrite each other's account setting on every
 * load). Provider writes are queued in order, and a switch whose save did not
 * succeed is remembered in this tab's `sessionStorage` (language + user) so
 * the next page load retries it instead of adopting the stale saved value.
 * `syncLocaleFromProvider()` pulls the saved value the other way: at most once
 * per page load and confirmed session generation, and by reloading the page
 * once (never mid-edit, see its doc comment).
 *
 * The page's language is fixed for the whole page load (`pageLocale`): the
 * strategy's `getLocale` reads localStorage only once, so another tab or the
 * sync writing localStorage never mixes two languages inside one page.
 */
import { getSessionController } from '@banto/admin-core';
import { hasUnsavedChanges } from '@banto/forms';
import { defineCustomClientStrategy, isLocale, type Locale } from '#lib/paraglide/runtime.js';
import { isNavigationSettled } from './navigationSettled.svelte';
import { getUiSettings } from './setup';

/**
 * Effective default display locale when nothing is stored. Japanese keeps the
 * current UI byte-identical for single-language installs (zero visual
 * regression), even though the base/source locale is English (conventions §13).
 */
const DEFAULT_LOCALE: Locale = 'ja';

/** localStorage FOUC cache key — MUST match the restore snippet in app.html. */
const LOCALE_KEY = 'banto.locale';
/** sessionStorage key of the not-yet-saved choice: `{ locale, owner }` (this tab only, survives a reload). */
const PENDING_KEY = 'banto.locale.pending';
/** `UiSettingsProvider` key (wire contract, M12), namespaced under `ui.`. */
const LOCALE_SETTING = 'ui.locale';

/** Upper bound for waiting on the provider write of a language switch. */
const SAVE_TIMEOUT_MS = 2000;
/** A saved value arriving later than this is left for the next page load. */
const SYNC_READ_TIMEOUT_MS = 3000;
/** How often / how long the sync waits for a running navigation to finish. */
const SETTLE_POLL_MS = 50;
const SETTLE_MAX_MS = 10_000;

/**
 * The language of THIS page load. Set on the first `getLocale()` (from
 * localStorage) and only changed by an actual switch (`setLocale`). Module
 * state, so a reload (a new module instance) starts over.
 */
let pageLocale: Locale | undefined;
/** Counts real switches, so an in-flight sync can tell the user changed it. */
let switchCount = 0;
/** Session generations whose sync has already run in this page load. */
const syncedGenerations = new Set<number>();
/** Tail of the provider write queue (never rejects): writes happen in switch order. */
let writeChain: Promise<unknown> = Promise.resolve();
/** The newest switch's save: what every returned `setLocale` promise waits for. */
let latestSave: { done: Promise<unknown>; deadline: ReturnType<typeof timeout> } | undefined;

/** Read + validate the cached locale; falls back to DEFAULT_LOCALE (ja). */
function readCachedLocale(): Locale {
	if (typeof localStorage === 'undefined') return DEFAULT_LOCALE;
	const stored = localStorage.getItem(LOCALE_KEY);
	return isLocale(stored) ? stored : DEFAULT_LOCALE;
}

/** Reflect the active locale onto `<html lang>` (client only). */
function applyHtmlLang(locale: Locale): void {
	if (typeof document !== 'undefined') {
		document.documentElement.lang = locale;
	}
}

// Register the custom Paraglide client strategy at module load (this module is
// imported for its side effect from the root layout, before any route/component
// renders), so getLocale()/setLocale() are wired before the first message call.
// The guards keep it inert on the server/prerender: getLocale returns undefined
// there, so Paraglide's strategy loop falls through to `baseLocale` (en) for the
// empty shell.
defineCustomClientStrategy('custom-banto', {
	getLocale: () => {
		if (typeof localStorage === 'undefined') return undefined; // server → baseLocale
		return currentPageLocale();
	},
	setLocale: (locale) => {
		// Paraglide only ever passes a valid Locale here.
		const next = locale as Locale;
		// Paraglide's first getLocale() calls setLocale(<what it just read>):
		// not a switch, so nothing is written anywhere.
		if (next === currentPageLocale()) return;
		pageLocale = next;
		const id = ++switchCount;
		if (typeof localStorage !== 'undefined') localStorage.setItem(LOCALE_KEY, next);
		applyHtmlLang(next);
		// Remember the choice until the provider confirmed it, so a failed or
		// slow save is retried by the next page load (never lost to the stale
		// saved value). Failures are swallowed (best-effort, e.g. unauthenticated).
		const owner = currentOwner();
		if (owner !== null) writePending({ locale: next, owner });
		// A queued write may start after the session changed: never write one
		// user's choice into another user's settings.
		const sameOwner = () => currentOwner() === owner;
		const done = enqueueWrite(next, sameOwner, () => {
			if (id === switchCount && owner !== null) clearPendingIf(next, owner);
		});
		const deadline = timeout(SAVE_TIMEOUT_MS);
		void done.then(deadline.cancel);
		latestSave = { done, deadline };
		// Returned so Paraglide waits for the save before it reloads the page
		// (an in-flight request would be cancelled by the reload). Every returned
		// promise waits for the NEWEST switch (never an earlier save's end), and
		// that wait is capped at about 2 s from that switch.
		return waitForLatestSave();
	}
});

/** This page load's language: read from localStorage once, then fixed. */
function currentPageLocale(): Locale {
	pageLocale ??= readCachedLocale();
	return pageLocale;
}

/**
 * Apply the page's locale to `<html lang>` on mount. Called once from the root
 * layout (next to `settings.init()`); no provider write since nothing changed.
 * app.html already sets `lang` before first paint, so this only keeps the DOM
 * in sync after hydration and centralizes the "lang follows locale" rule here.
 */
export function initLocale(): void {
	applyHtmlLang(currentPageLocale());
}

/** Resolves after `ms`; `cancel()` clears the timer. */
function timeout(ms: number): { promise: Promise<'timeout'>; cancel: () => void } {
	let timer: ReturnType<typeof setTimeout> | undefined;
	const promise = new Promise<'timeout'>((resolve) => {
		timer = setTimeout(() => resolve('timeout'), ms);
	});
	return { promise, cancel: () => clearTimeout(timer) };
}

/** The current user's key (`snapshot.owner`), or null when unknown (then nothing is remembered). */
function ownerOf(generation?: number): string | null {
	try {
		const snap = getSessionController().snapshot;
		if (generation !== undefined && snap.generation !== generation) return null;
		return typeof snap.owner === 'string' ? snap.owner : null;
	} catch {
		return null;
	}
}
function currentOwner(): string | null {
	return ownerOf();
}

type Pending = { locale: Locale; owner: string };

function readPending(): Pending | null {
	try {
		const raw = sessionStorage.getItem(PENDING_KEY);
		if (!raw) return null;
		const value = JSON.parse(raw) as { locale?: unknown; owner?: unknown } | null;
		if (value && isLocale(value.locale) && typeof value.owner === 'string') {
			return { locale: value.locale, owner: value.owner };
		}
	} catch {
		// sessionStorage unavailable or unreadable: behave as if nothing is pending.
	}
	return null;
}
function writePending(pending: Pending): void {
	try {
		sessionStorage.setItem(PENDING_KEY, JSON.stringify(pending));
	} catch {
		// Best-effort (storage unavailable / full).
	}
}
function removePending(): void {
	try {
		sessionStorage.removeItem(PENDING_KEY);
	} catch {
		// Best-effort.
	}
}
/** Removes the record only if it is still this choice (a newer one stays). */
function clearPendingIf(locale: Locale, owner: string): void {
	const now = readPending();
	if (now && now.locale === locale && now.owner === owner) removePending();
}

/**
 * Queues a provider write behind the earlier ones. The returned promise never
 * rejects: true on success, false on failure, a skipped write (`guard`) or no
 * answer within `SAVE_TIMEOUT_MS` (so one unresponsive write cannot block the
 * queue; its late success still runs `onSuccess`).
 */
function enqueueWrite(
	value: Locale,
	guard: () => boolean,
	onSuccess: () => void
): Promise<boolean> {
	const step = writeChain.then(async (): Promise<boolean> => {
		if (!guard()) return false;
		const limit = timeout(SAVE_TIMEOUT_MS);
		try {
			const write = getUiSettings()
				.set(LOCALE_SETTING, value)
				.then(
					() => {
						onSuccess();
						return true;
					},
					() => false
				);
			return await Promise.race([write, limit.promise.then(() => false)]);
		} catch {
			return false;
		} finally {
			limit.cancel();
		}
	});
	writeChain = step;
	return step;
}

/** Resolves when the newest switch's save is over (or its 2 s cap passed). */
function waitForLatestSave(): Promise<void> {
	const current = latestSave;
	if (!current) return Promise.resolve();
	return Promise.race([current.done, current.deadline.promise]).then(() =>
		latestSave === current ? undefined : waitForLatestSave()
	);
}

/** Notes any `input`/`change` anywhere (capture) until `stop()`: typing on a screen the unsaved check does not know. */
function watchEditing(): { touched: () => boolean; stop: () => void } {
	let touched = false;
	const mark = () => {
		touched = true;
	};
	const target = typeof document === 'undefined' ? undefined : document;
	target?.addEventListener?.('input', mark, true);
	target?.addEventListener?.('change', mark, true);
	return {
		touched: () => touched,
		stop: () => {
			target?.removeEventListener?.('input', mark, true);
			target?.removeEventListener?.('change', mark, true);
		}
	};
}

/** Waits until no navigation is running; false if it never settled in time. */
async function waitForNavigationSettled(): Promise<boolean> {
	for (let waited = 0; waited <= SETTLE_MAX_MS; waited += SETTLE_POLL_MS) {
		if (isNavigationSettled()) return true;
		await new Promise((resolve) => setTimeout(resolve, SETTLE_POLL_MS));
	}
	return false;
}

/**
 * Adopt the account's saved locale, by reloading the page once. Called from
 * `routes/(app)/+layout.ts` with the session generation that load confirmed,
 * right after `settings.syncFromProvider()` - and that load runs on EVERY
 * navigation, so this acts only on the first call per page load and
 * generation (a language saved from another device is picked up at the
 * start of a page, never in the middle of the user's work).
 *
 * If this tab holds an unsaved choice of the current user (a switch whose save
 * failed or was cut off by the reload), it does not adopt the saved value: it
 * retries the save, keeps the record on failure and stays on the page's
 * language. A record of another user is dropped without writing it.
 *
 * Otherwise it does something only when the saved value is a valid locale that
 * differs from this page's: it waits for any running navigation to end (a
 * reload during login -> /dashboard would reload /login), re-checks, writes
 * localStorage (only then, so a session change never leaves the previous
 * user's language there), checks it reads back (otherwise the reload would
 * loop), and reloads. When the saved value equals the page's but localStorage
 * says otherwise, it only corrects localStorage. It gives up silently - the
 * next page load picks the value up - when the user switched the language
 * meanwhile, the session generation moved, the read took longer than a few
 * seconds, or something is unsaved or was edited when the reload is due:
 * `hasUnsavedChanges()` (the window-close guard's check) plus any `input` /
 * `change` event since the sync began (screens not registered with that guard).
 * It never writes the provider except for the retry above, and callers need
 * not await it.
 */
export async function syncLocaleFromProvider(generation: number): Promise<void> {
	if (typeof localStorage === 'undefined' || syncedGenerations.has(generation)) return;
	syncedGenerations.add(generation);
	const pageAtStart = currentPageLocale();
	const switchesAtStart = switchCount;
	const stillCurrent = () =>
		switchCount === switchesAtStart && getSessionController().snapshot.generation === generation;
	const editing = watchEditing();
	const limit = timeout(SYNC_READ_TIMEOUT_MS);
	try {
		const pending = readPending();
		if (pending) {
			const owner = ownerOf(generation);
			if (owner !== null && pending.owner === owner && pending.locale === pageAtStart) {
				await enqueueWrite(pending.locale, stillCurrent, () =>
					clearPendingIf(pending.locale, pending.owner)
				);
				return;
			}
			// Another user's choice, or one another tab has since replaced.
			if (owner !== null) removePending();
		}
		const result = await Promise.race([getUiSettings().get(LOCALE_SETTING), limit.promise]);
		if (result === 'timeout') return;
		const saved = result.value;
		if (!isLocale(saved)) return;
		if (saved === pageAtStart && localStorage.getItem(LOCALE_KEY) === saved) return;
		if (!stillCurrent()) return;
		if (!(await waitForNavigationSettled())) return;
		if (!stillCurrent()) return;
		localStorage.setItem(LOCALE_KEY, saved);
		if (localStorage.getItem(LOCALE_KEY) !== saved) return;
		if (saved === pageAtStart) return; // only the cache was corrected
		// Last, right before the reload: localStorage already holds the saved
		// value, so the next page load shows it without another reload.
		if (hasUnsavedChanges() || editing.touched()) return;
		location.reload();
	} catch {
		// Best-effort: offline/unauthenticated reads keep the current page.
	} finally {
		limit.cancel();
		editing.stop();
	}
}
