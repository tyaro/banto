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
 * **Languages an administrator added** (Issue #1266, ADR-0044 decision 3) are
 * not Paraglide locales. `displayLanguage.ts` keeps the code the user chose
 * (`fr`) apart from what Paraglide gets (that language's fallback locale);
 * everything stored here - localStorage, the account's `ui.locale`, the
 * not-yet-saved record - holds the chosen code. "locale" below means that
 * code unless Paraglide is named.
 *
 * Persistence rides on the mode-matched `UiSettingsProvider` (M12,
 * `getUiSettings()`) like theme: localStorage is the FOUC cache + demo
 * fallback, and the provider holds the account's choice. The provider is
 * written ONLY when the user actually switches the language
 * ({@link switchLanguage}, or the strategy's `setLocale` with a value
 * different from this page's) - never by merely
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
 * The page's language is fixed for the whole page load (`chosenLanguage()`):
 * localStorage is read only once, so another tab or the sync writing
 * localStorage never mixes two languages inside one page.
 *
 * **Switching goes through {@link switchLanguage}**, not Paraglide's
 * `setLocale()`: Paraglide does nothing when its own locale stays the same
 * (`fr` with the fallback `en` -> `en`), and it only knows its own locales.
 * `setLocale('en' | 'ja')` keeps working as before for code that calls it.
 */
import { getSessionController, uiSettingConflict } from '@banto/admin-core';
import { hasUnsavedChanges } from '@banto/forms';
import { defineCustomClientStrategy } from '#lib/paraglide/runtime.js';
import {
	LOCALE_KEY,
	applyHtmlLang,
	chosenLanguage,
	isLanguageCode,
	isSelectableLanguage,
	paraglideLocale,
	setChosenLanguage,
	shownLanguage,
	shownLanguageOf,
	storeFallbackHint,
	trialLanguage
} from './displayLanguage';
import { isNavigationSettled } from './navigationSettled.svelte';
import { getUiSettings } from './setup';

/** sessionStorage key of the not-yet-saved choice: `{ locale, owner, choice }` (this tab only, survives a reload). */
const PENDING_KEY = 'banto.locale.pending';
/**
 * localStorage key prefix (+ owner) of that user's last actual switch in any
 * tab: the choice id. One key per user, so another user's switch cannot hide
 * that this user chose again. The sync never writes it, so a tab can tell "another tab's user chose again"
 * from "another tab merely adopted the saved value" (both change LOCALE_KEY).
 */
const CHOICE_KEY_PREFIX = 'banto.locale.choice.';
/** `UiSettingsProvider` key (wire contract, M12), namespaced under `ui.`. */
const LOCALE_SETTING = 'ui.locale';

/** Upper bound for waiting on the provider write of a language switch. */
const SAVE_TIMEOUT_MS = 2000;
/** A saved value arriving later than this is left for the next page load. */
const SYNC_READ_TIMEOUT_MS = 3000;
/** How often / how long the sync waits for a running navigation to finish. */
const SETTLE_POLL_MS = 50;
const SETTLE_MAX_MS = 10_000;

/** Counts real switches, so an in-flight sync can tell the user changed it. */
let switchCount = 0;
/** Session generations whose sync has already run in this page load. */
const syncedGenerations = new Set<number>();
/** The credential held when a load confirmed `generation` (see `captureSession`). */
let confirmedSession: { generation: number; sameCredential: () => boolean } | undefined;
/** Tail of the provider write queue (never rejects): writes happen in switch order. */
let writeChain: Promise<unknown> = Promise.resolve();
/** The newest switch's save: what every returned `setLocale` promise waits for. */
let latestSave: { done: Promise<unknown>; deadline: ReturnType<typeof timeout> } | undefined;

// Register the custom Paraglide client strategy at module load (this module is
// imported for its side effect from the root layout, before any route/component
// renders), so getLocale()/setLocale() are wired before the first message call.
// The guards keep it inert on the server/prerender: getLocale returns undefined
// there, so Paraglide's strategy loop falls through to `baseLocale` (en) for the
// empty shell.
defineCustomClientStrategy('custom-banto', {
	getLocale: () => {
		if (typeof localStorage === 'undefined') return undefined; // server → baseLocale
		return paraglideLocale();
	},
	setLocale: (locale) => {
		// Paraglide's first getLocale() calls setLocale(<what it just read>):
		// not a switch, so nothing is written anywhere. With an added language
		// that value is its fallback locale - which is why choosing that very
		// locale has to go through switchLanguage().
		if (locale === paraglideLocale()) return;
		// A language that is tried out is never switched away from, or saved, here.
		if (trialLanguage() !== null) return;
		// Returned so Paraglide waits for the save before it reloads the page.
		return choose(locale);
	}
});

/**
 * An actual switch to `code`: this page's language, localStorage, the record
 * of the unsaved choice and the queued save. The one place a switch is made,
 * for Paraglide's `setLocale` and {@link switchLanguage} alike; the caller
 * reloads the page when the returned promise resolves.
 */
function choose(code: string): Promise<void> {
	setChosenLanguage(code);
	switchCount++;
	if (typeof localStorage !== 'undefined') {
		localStorage.setItem(LOCALE_KEY, code);
		storeFallbackHint(code);
	}
	applyHtmlLang();
	// Remember the choice until the provider confirmed it, so a failed or
	// slow save is retried by the next page load (never lost to the stale
	// saved value). Failures are swallowed (best-effort, e.g. unauthenticated).
	const owner = currentOwner();
	const choice = owner === null ? null : recordChoice(code, owner);
	const done = enqueueSave(async () => {
		const result = await getUiSettings().set(LOCALE_SETTING, code);
		// Superseded = never sent: the later write may still fail.
		if (choice !== null && !result.superseded) clearPendingIf(choice);
	});
	const deadline = timeout(SAVE_TIMEOUT_MS);
	void done.then(deadline.cancel);
	latestSave = { done, deadline };
	// An in-flight request would be cancelled by the reload, so the caller
	// waits. Every returned promise waits for the NEWEST switch (never an
	// earlier save's end), and that wait is capped at about 2 s from that switch.
	return waitForLatestSave();
}

/**
 * Switches the display language to `code` - one of Paraglide's locales or a
 * published added language - and reloads the page so every screen renders in
 * it. **The language picker calls this**, not Paraglide's `setLocale()` (see
 * the module doc). Does nothing for the language already chosen or a code that
 * cannot be chosen now - and while this tab tries a language out
 * (`messageTrial.ts`: the trial is ended first). The save to the account is
 * waited for, at most about 2 s.
 */
export async function switchLanguage(code: string): Promise<void> {
	if (typeof localStorage === 'undefined' || trialLanguage() !== null) return;
	if (!isSelectableLanguage(code) || code === chosenLanguage()) return;
	await choose(code);
	location.reload();
}

/**
 * The language to show as selected in the language picker: the one this page
 * is shown in. That is the chosen one, or - while the chosen added language
 * cannot be used - the standard language shown instead. While this tab tries a
 * language out, it is what the stored choice would show: never the tried one.
 */
export function selectedLanguage(): string {
	return trialLanguage() === null ? shownLanguage() : shownLanguageOf(chosenLanguage());
}

/**
 * Apply the page's language to `<html lang>` on mount. Called once from the root
 * layout (next to `settings.init()`); no provider write since nothing changed.
 * app.html already sets `lang` before first paint (to the Paraglide locale -
 * an added language's code follows once the list of languages is there, see
 * `displayLanguage.ts`), so this only keeps the DOM in sync after hydration.
 */
export function initLocale(): void {
	applyHtmlLang();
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

/** `locale` is a chosen code: well-formed, not necessarily usable now (kept and retried all the same). */
type Pending = { locale: string; owner: string; choice: string };

function readPending(): Pending | null {
	try {
		const raw = sessionStorage.getItem(PENDING_KEY);
		if (!raw) return null;
		const value = JSON.parse(raw) as Partial<Record<keyof Pending, unknown>> | null;
		if (
			value &&
			isLanguageCode(value.locale) &&
			typeof value.owner === 'string' &&
			typeof value.choice === 'string'
		) {
			return { locale: value.locale, owner: value.owner, choice: value.choice };
		}
	} catch {
		// sessionStorage unavailable or unreadable: behave as if nothing is pending.
	}
	return null;
}
/** Records an actual switch (this tab's pending record + the cross-tab mark); returns its id. */
function recordChoice(locale: string, owner: string): string {
	// Not crypto.randomUUID(): it does not exist on a plain-http LAN origin.
	const choice = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
	try {
		localStorage.setItem(CHOICE_KEY_PREFIX + owner, choice);
		sessionStorage.setItem(PENDING_KEY, JSON.stringify({ locale, owner, choice }));
	} catch {
		// Best-effort (storage unavailable / full).
	}
	return choice;
}
/** True when the same user switched again in another tab after `pending` was recorded. */
function isReplacedByAnotherTab(pending: Pending): boolean {
	const last = localStorage.getItem(CHOICE_KEY_PREFIX + pending.owner);
	return last !== null && last !== pending.choice;
}
function removePending(): void {
	try {
		sessionStorage.removeItem(PENDING_KEY);
	} catch {
		// Best-effort.
	}
}
/** Removes the record only if it is still this very switch (a newer one stays, even for the same language). */
function clearPendingIf(choice: string): void {
	if (readPending()?.choice === choice) removePending();
}

/** What the provider holds now (its auth token), as a "still the same?" check. */
function captureCredential(): () => boolean {
	return getUiSettings().sessionGuard?.() ?? (() => true);
}

/**
 * The session a write is meant for; the returned function answers "is it still
 * that session?". The generation alone is not enough: another tab can replace
 * the auth token before this tab's snapshot notices. So the credential is the
 * one captured when the load confirmed this generation, not the one found now.
 */
function captureSession(): () => boolean {
	const generation = getSessionController().snapshot.generation;
	const sameCredential =
		confirmedSession?.generation === generation
			? confirmedSession.sameCredential
			: captureCredential();
	return () => getSessionController().snapshot.generation === generation && sameCredential();
}

/**
 * Queues `save` (a provider write) behind the earlier ones. The returned
 * promise never rejects. `save` is not started when the session changed while
 * it was queued, and gets `live()`: false once the session changed or the turn
 * is over (a `save` that reads first must check it before writing). A turn
 * ends after `SAVE_TIMEOUT_MS`, so one unresponsive write cannot block the
 * queue; a write already sent may still succeed later.
 */
function enqueueSave(save: (live: () => boolean) => Promise<void>): Promise<void> {
	let sameSession: () => boolean;
	try {
		sameSession = captureSession();
	} catch {
		return Promise.resolve();
	}
	const step = writeChain.then(async () => {
		if (!sameSession()) return;
		let over = false;
		const limit = timeout(SAVE_TIMEOUT_MS);
		try {
			await Promise.race([save(() => !over && sameSession()), limit.promise]);
		} catch {
			// Best-effort: the pending record (if any) stays for the next page load.
		} finally {
			over = true;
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
 * failed or was cut off by the reload), that choice wins over the saved value:
 * the save is retried (the record stays on failure) and the choice, not the
 * saved value, is what the rest below applies - another tab may have put the
 * stale saved value into the shared localStorage meanwhile. The record is
 * dropped without writing it when it is another user's, or when this user
 * switched again in another tab; the retry never overwrites a value stored
 * while it runs.
 *
 * Otherwise it does something only when the saved value can be chosen now (one
 * of Paraglide's locales, or an added language that is published - any other
 * value is ignored and left as it is, e.g. a language that was unpublished)
 * and differs from this page's: it waits for any running navigation to end (a
 * reload during login -> /dashboard would reload /login), re-checks, writes
 * localStorage (only then, so a session change never leaves the previous
 * user's language there), checks it reads back (otherwise the reload would
 * loop), and reloads. When the saved value equals the page's but localStorage
 * says otherwise, it only corrects localStorage. It gives up silently - the
 * next page load picks the value up - when the user switched the language
 * meanwhile (in any tab), the session generation moved, the read took longer than a few
 * seconds, or something is unsaved or was edited when the reload is due:
 * `hasUnsavedChanges()` (the window-close guard's check) plus any `input` /
 * `change` event since the sync began (screens not registered with that guard).
 * It never writes the provider except for the retry above, and callers need
 * not await it. While this tab tries a language out (`messageTrial.ts`) the
 * saved value is not applied at all: no write to localStorage, no reload.
 */
export async function syncLocaleFromProvider(generation: number): Promise<void> {
	if (typeof localStorage === 'undefined') return;
	try {
		confirmedSession = { generation, sameCredential: captureCredential() };
	} catch {
		return; // No provider to read from or write to.
	}
	if (syncedGenerations.has(generation)) return;
	syncedGenerations.add(generation);
	const pageAtStart = chosenLanguage();
	const switchesAtStart = switchCount;
	const { sameCredential } = confirmedSession;
	const owner = ownerOf(generation);
	const lastChoice = () =>
		owner === null ? null : localStorage.getItem(CHOICE_KEY_PREFIX + owner);
	const choiceAtStart = lastChoice();
	// False once the user switched in this tab or (the mark) in another one:
	// whatever this sync holds is then older than that choice.
	const stillCurrent = () =>
		switchCount === switchesAtStart &&
		lastChoice() === choiceAtStart &&
		getSessionController().snapshot.generation === generation &&
		sameCredential();
	const editing = watchEditing();
	const limit = timeout(SYNC_READ_TIMEOUT_MS);
	try {
		const pending = readPending();
		if (pending) {
			if (owner === pending.owner && !isReplacedByAnotherTab(pending)) {
				if (await retrySave(pending)) {
					await apply(pending.locale);
					return;
				}
			} else if (owner !== null) {
				removePending();
			}
		}
		const result = await Promise.race([getUiSettings().get(LOCALE_SETTING), limit.promise]);
		if (result === 'timeout') return;
		if (typeof result.value === 'string' && isSelectableLanguage(result.value)) {
			await apply(result.value);
		}
	} catch {
		// Best-effort: offline/unauthenticated reads keep the current page.
	} finally {
		limit.cancel();
		editing.stop();
	}

	/**
	 * Saves the pending choice, but never over a value stored meanwhile (the
	 * write is conditional on the revision just read). False when such a newer
	 * value won - the record is dropped and the caller adopts that value; true
	 * otherwise, also when the save failed (the record then stays).
	 */
	async function retrySave(pending: Pending): Promise<boolean> {
		let won = true;
		await enqueueSave(async (live) => {
			// The record names a user, the write goes out with a credential: make
			// sure they match. The snapshot may lag behind a token another tab just
			// replaced, so ask again ('signal': only a check started from now on may
			// answer) and compare; `live()` then tells the credential did not change.
			const confirmed = await getSessionController().resolve({ cause: 'signal' });
			if (confirmed.outcome !== 'confirmed' || confirmed.snapshot.owner !== pending.owner) return;
			if (!live() || !stillCurrent()) return;
			const { value, revision } = await getUiSettings().get(LOCALE_SETTING);
			if (!live() || !stillCurrent()) return;
			try {
				if (value !== pending.locale) {
					await getUiSettings().set(LOCALE_SETTING, pending.locale, { ifRevision: revision });
				}
			} catch (error) {
				if (uiSettingConflict(error) === null) throw error;
				won = false;
			}
			clearPendingIf(pending.choice);
		});
		return won;
	}

	/** Makes `locale` the cached one and reloads if this page shows another. */
	async function apply(locale: string): Promise<void> {
		// This tab tries a language out: it keeps showing that one, and its next
		// ordinary page load picks the saved value up.
		if (trialLanguage() !== null) return;
		if (locale === pageAtStart && localStorage.getItem(LOCALE_KEY) === locale) return;
		if (!stillCurrent()) return;
		if (!(await waitForNavigationSettled())) return;
		if (!stillCurrent()) return;
		localStorage.setItem(LOCALE_KEY, locale);
		if (localStorage.getItem(LOCALE_KEY) !== locale) return;
		storeFallbackHint(locale);
		if (locale === pageAtStart) return; // only the cache was corrected
		// Nothing would look different (an unsaved choice that cannot be used now).
		if (shownLanguageOf(locale) === shownLanguage()) return;
		// Last, right before the reload: localStorage already holds the new
		// value, so the next page load shows it without another reload.
		if (hasUnsavedChanges() || editing.touched()) return;
		location.reload();
	}
}
