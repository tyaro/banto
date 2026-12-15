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
 * load). `syncLocaleFromProvider()` pulls the saved value the other way: at
 * most once per page load and confirmed session generation, and by reloading
 * the page once (never mid-edit, see its doc comment).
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
		switchCount++;
		if (typeof localStorage !== 'undefined') localStorage.setItem(LOCALE_KEY, next);
		applyHtmlLang(next);
		// Returned so Paraglide waits for the save before it reloads the page
		// (an in-flight request would be cancelled by the reload). Failures are
		// swallowed (best-effort, e.g. unauthenticated) and the wait is capped.
		return new Promise<void>((resolve) => {
			const timer = setTimeout(resolve, SAVE_TIMEOUT_MS);
			const done = () => {
				clearTimeout(timer);
				resolve();
			};
			try {
				getUiSettings().set(LOCALE_SETTING, next).then(done, done);
			} catch {
				done();
			}
		});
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
 * It does something only when the saved value is a valid locale that differs
 * from this page's: it writes localStorage, checks it reads back (otherwise
 * the reload would loop), waits for any running navigation to end (a reload
 * during login -> /dashboard would reload /login), and reloads. It gives up
 * silently - the next page load picks the value up - when the user switched
 * the language meanwhile, the session generation moved, the read took
 * longer than a few seconds, or something on the page is unsaved or being
 * saved when the reload is due (`hasUnsavedChanges()`, the same check as the
 * window-close guard: the user may have started typing while the read was in
 * flight). It never writes to the provider and callers
 * need not await it.
 */
export async function syncLocaleFromProvider(generation: number): Promise<void> {
	if (typeof localStorage === 'undefined' || syncedGenerations.has(generation)) return;
	syncedGenerations.add(generation);
	const pageAtStart = currentPageLocale();
	const switchesAtStart = switchCount;
	const limit = timeout(SYNC_READ_TIMEOUT_MS);
	try {
		const result = await Promise.race([getUiSettings().get(LOCALE_SETTING), limit.promise]);
		if (result === 'timeout') return;
		const saved = result.value;
		if (!isLocale(saved) || saved === pageAtStart) return;
		if (switchCount !== switchesAtStart) return;
		if (getSessionController().snapshot.generation !== generation) return;
		localStorage.setItem(LOCALE_KEY, saved);
		if (localStorage.getItem(LOCALE_KEY) !== saved) return;
		if (!(await waitForNavigationSettled())) return;
		if (switchCount !== switchesAtStart) return;
		if (getSessionController().snapshot.generation !== generation) return;
		// Last, right before the reload: localStorage already holds the saved
		// value, so the next page load shows it without another reload.
		if (hasUnsavedChanges()) return;
		location.reload();
	} catch {
		// Best-effort: offline/unauthenticated reads keep the current page.
	} finally {
		limit.cancel();
	}
}
