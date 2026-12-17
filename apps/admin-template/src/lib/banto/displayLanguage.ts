/**
 * The display language of this page load (ADR-0005; Issue #1266, ADR-0044
 * decision 3). **App layer only**, like `locale.ts`, which builds the
 * switching, saving and syncing on top of this module.
 *
 * Two things are kept apart here:
 *
 * - **The chosen code** ({@link chosenLanguage}): what the user picked. One of
 *   Paraglide's locales (`en`, `ja`) or the code of a language an
 *   administrator added (`fr`, `pt-BR`). It is what `localStorage['banto.locale']`,
 *   the account's `ui.locale` and the not-yet-saved record hold.
 * - **Paraglide's locale** ({@link paraglideLocale}): what Paraglide's
 *   `getLocale()` answers. Paraglide's locales are fixed when the app is built,
 *   so for an added language it is that language's **fallback locale**; the
 *   added language itself is known only to the override hook
 *   (`messageOverrides.ts`, told through `useAddedLanguage`).
 *
 * The added languages arrive with the message overrides while the app starts
 * ({@link setAddedLanguages}, called by `messageOverridesLoader.ts` inside
 * `bantoReady`, before any route renders). Until then - and when the chosen
 * language is not among them (not published, removed, no connection and no
 * stored copy, the standard-texts tab, the demo) - its fallback locale is not
 * known, so the last known one is kept as a **hint** in
 * `localStorage['banto.locale.fallback']`: written when an added language is
 * chosen or found in the list, read once per page load. The list wins over
 * the hint as soon as it is there. A chosen language that cannot be used is
 * shown in the hint's locale (else `ja`) and nothing stored is changed - it
 * comes back once it is published again.
 *
 * **Trying a language out** (`messageTrial.ts`, ADR-0044 "試し表示"): an
 * administrator can look at an added language - published or not - on one tab.
 * {@link setTrialLanguage} makes this page show it INSTEAD of the chosen
 * language, exactly as a published language that was chosen would be shown
 * (Paraglide's locale, `<html lang>`, {@link formatLocale}). The chosen code
 * stays what it was and nothing is stored: not the code, not the hint.
 * A screen text that leaves the page meanwhile (stored, sent, handed to
 * another window) is read through {@link withUsualLanguage}.
 *
 * Kept free of the app's providers on purpose: the loader and the formatting
 * helpers (`i18n.ts`) import it.
 */
import { baseLocale, getLocale, isLocale, type Locale } from '#lib/paraglide/runtime.js';
import {
	setMessageOverrides,
	useAddedLanguage,
	type AddedLanguage,
	type MessageOverrideDelivery
} from './messageOverrides';

/**
 * Effective default display locale when nothing is stored. Japanese keeps the
 * current UI byte-identical for single-language installs (zero visual
 * regression), even though the base/source locale is English (conventions §13).
 */
const DEFAULT_LOCALE: Locale = 'ja';

/** localStorage FOUC cache key of the chosen code — MUST match the restore snippet in app.html. */
export const LOCALE_KEY = 'banto.locale';
/** localStorage key of the hint (a Paraglide locale) — MUST match the restore snippet in app.html. */
export const FALLBACK_KEY = 'banto.locale.fallback';

/**
 * The canonical form the server stores an added language's code in (ADR-0044
 * "段階 4 で決めたこと"): language, optional script, optional region.
 */
const LANGUAGE_CODE = /^[a-z]{2,3}(-[A-Z][a-z]{3})?(-([A-Z]{2}|[0-9]{3}))?$/;

/** An added language this build can show. */
interface Usable {
	readonly code: string;
	readonly name: string;
	readonly fallback: Locale;
	/** `code` when `Intl` formats dates and numbers for it, else `null` (the fallback locale formats). */
	readonly format: string | null;
}

/** The chosen code of THIS page load: read from localStorage once, then changed only by {@link setChosenLanguage}. */
let pageCode: string | undefined;
/** The hint of this page load (read once, so another tab cannot change the language mid-page). */
let pageHint: Locale | undefined;
/** The published added languages, once the start-up read decided them. */
let published: readonly Usable[] = [];
/** The language this tab tries out ({@link setTrialLanguage}), or `null`. */
let trial: Usable | null = null;
/** The added language this page shows: the one tried out, else the chosen one when it is in `published`. */
let shown: Usable | null = null;
/** Whether a language was shown through {@link setTrialLanguage} since the page was loaded ({@link languageWasTried}). */
let tried = false;
/** The texts with and without the language that is tried out ({@link TrialTexts}), or `null`. */
let trialTexts: TrialTexts | null = null;

/**
 * The texts of a page that tries a language out, for {@link withUsualLanguage}:
 * what `setMessageOverrides` holds while it is shown (`shown`) and what it
 * held before (`usual`; `null` = the standard texts).
 */
export interface TrialTexts {
	readonly usual: MessageOverrideDelivery['overrides'] | null;
	readonly shown: MessageOverrideDelivery['overrides'];
}

function readStored(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null; // No storage (server, blocked): as if nothing is stored.
	}
}

function hint(): Locale {
	if (pageHint === undefined) {
		const stored = readStored(FALLBACK_KEY);
		pageHint = isLocale(stored) ? stored : DEFAULT_LOCALE;
	}
	return pageHint;
}

function intlSupports(code: string): boolean {
	try {
		return (
			Intl.DateTimeFormat.supportedLocalesOf([code]).length > 0 &&
			Intl.NumberFormat.supportedLocalesOf([code]).length > 0
		);
	} catch {
		return false;
	}
}

function find(code: string): Usable | null {
	return published.find((language) => language.code === code) ?? null;
}

/** Works out {@link shown} from the chosen code and the list, and tells the override hook. */
function resolveShown(): void {
	shown = trial ?? (pageCode === undefined ? null : find(pageCode));
	useAddedLanguage(shown?.code ?? null);
	// A language that is only tried out leaves nothing behind.
	if (trial !== null) return;
	// Keep the hint current: the next start shows this locale until the list arrives.
	if (shown !== null && readStored(FALLBACK_KEY) !== shown.fallback) storeFallbackHint(shown.code);
}

/** Whether `value` is shaped like the code of an added language (and is not one of Paraglide's locales). */
export function isAddedLanguageCode(value: unknown): value is string {
	return typeof value === 'string' && LANGUAGE_CODE.test(value) && !isLocale(value);
}

/** Whether `value` can be a chosen code: one of Paraglide's locales, or shaped like an added language's code. */
export function isLanguageCode(value: unknown): value is string {
	return isLocale(value) || (typeof value === 'string' && LANGUAGE_CODE.test(value));
}

/** The code the user chose (this page load's; see the module doc). */
export function chosenLanguage(): string {
	if (pageCode === undefined) {
		const stored = readStored(LOCALE_KEY);
		// Anything else stored is treated as app.html's first script treats it.
		pageCode = isLanguageCode(stored) ? stored : hint();
		resolveShown();
	}
	return pageCode;
}

/** Makes `code` this page's chosen language (an actual switch; `locale.ts` stores it). */
export function setChosenLanguage(code: string): void {
	pageCode = code;
	resolveShown();
}

/**
 * Paraglide's locale for the CHOSEN language, whatever is tried out: the
 * chosen locale, or the fallback locale of the chosen added language. The
 * band of a trial reads in it (`MessageTrialBand.svelte`), so the way out is
 * in the language the administrator had before.
 */
export function chosenLocale(): Locale {
	const code = chosenLanguage();
	if (isLocale(code)) return code;
	return find(code)?.fallback ?? hint();
}

/**
 * What Paraglide's `getLocale()` answers: {@link chosenLocale}, or the
 * fallback locale of the language that is tried out.
 */
export function paraglideLocale(): Locale {
	return trial?.fallback ?? chosenLocale();
}

/** The language `code` would be shown in: itself when it can be used, else the hint's locale. */
export function shownLanguageOf(code: string): string {
	return isSelectableLanguage(code) ? code : hint();
}

/** The language this page is shown in: the chosen one when it can be used, else Paraglide's locale. */
export function shownLanguage(): string {
	chosenLanguage();
	return shown?.code ?? paraglideLocale();
}

/** Whether `code` can be chosen now: one of Paraglide's locales, or a published added language. */
export function isSelectableLanguage(code: string): boolean {
	return isLocale(code) || find(code) !== null;
}

/** The published added languages for the language picker, with the administrator's name (plain text). */
export function addedLanguageChoices(): { code: string; name: string }[] {
	return published.map(({ code, name }) => ({ code, name: name.trim() === '' ? code : name }));
}

/**
 * The locale for `Intl` and `toLocaleString` (dates, numbers, language names)
 * and for the date inputs' `locale` prop. **Use this, not Paraglide's
 * `getLocale()`**: for an added language `getLocale()` is only the fallback
 * locale. The added language's code when `Intl` supports it, else what
 * `getLocale()` answers.
 */
export function formatLocale(): string {
	chosenLanguage();
	return shown?.format ?? getLocale();
}

/** Reflects the shown language onto `<html lang>` (client only). */
export function applyHtmlLang(): void {
	if (typeof document !== 'undefined') document.documentElement.lang = shownLanguage();
}

/**
 * Keeps the hint in step with a code that is being stored as the chosen one:
 * an added language's fallback locale is remembered, a standard language
 * needs no hint, and for a code that is not in the list the last hint stays.
 * Best-effort.
 */
export function storeFallbackHint(code: string): void {
	try {
		const language = find(code);
		if (language !== null) localStorage.setItem(FALLBACK_KEY, language.fallback);
		else if (isLocale(code)) localStorage.removeItem(FALLBACK_KEY);
	} catch {
		// Storage unavailable / full: the next start falls back to the default.
	}
}

/**
 * Shows `language` on this page instead of the chosen one (`null` = back to
 * the chosen one). For `messageTrial.ts` only: the language need not be
 * published, and nothing is stored. A fallback locale this build does not
 * have counts as the base locale, as the server serves a published language.
 * `texts` are the texts it is shown with and the ones before it, which
 * {@link withUsualLanguage} needs when the chosen language has the same code.
 * Returns whether the language can be shown (its code has the canonical form).
 */
export function setTrialLanguage(language: AddedLanguage | null, texts?: TrialTexts): boolean {
	const usable = language !== null && isAddedLanguageCode(language.code);
	trialTexts = usable ? (texts ?? null) : null;
	if (usable) tried = true;
	trial = usable
		? {
				code: language.code,
				name: language.name,
				fallback: isLocale(language.fallbackLocale) ? language.fallbackLocale : baseLocale,
				format: intlSupports(language.code) ? language.code : null
			}
		: null;
	chosenLanguage();
	resolveShown();
	applyHtmlLang();
	return usable;
}

/** The language this tab tries out, with the administrator's name (plain text), or `null`. */
export function trialLanguage(): { code: string; name: string } | null {
	if (trial === null) return null;
	return { code: trial.code, name: trial.name.trim() === '' ? trial.code : trial.name };
}

/**
 * Whether this page has shown a language that was tried out, now or earlier.
 * It stays `true` after the trial ended: until the page is loaded again, what
 * was read while it lasted (a dock's panel titles, ...) can still hold its
 * texts. Whoever hands texts on to somewhere that outlives the page asks this
 * to know whether they must be read again ({@link withUsualLanguage}).
 */
export function languageWasTried(): boolean {
	return tried;
}

/**
 * Runs `read` with the language and the texts this page would show WITHOUT
 * the language that is tried out, and returns what it returns (ADR-0044
 * "試し表示": the texts of a trial stay in the memory of the page).
 *
 * **Use it for every screen text that leaves the page** - written to
 * `localStorage` / `sessionStorage` or a UI setting, sent in a request, handed
 * to another window or to the OS (a window title, a notification): read the
 * text again inside `read` (`withUsualLanguage(() => m['panels.memo']())`),
 * do not pass on one that was read before. Together with
 * {@link languageWasTried} when the text at hand is only replaced on such a
 * page.
 *
 * Without a trial it only calls `read`. With one, Paraglide's locale, the
 * added language whose texts come first and {@link formatLocale} are those of
 * the chosen language while `read` runs (a published added language that was
 * chosen included - not just its fallback locale), and the trial is back when
 * it returns or throws. `<html lang>`, what is stored and the hint are not
 * touched.
 *
 * `read` must be **synchronous**, and must produce the text itself: an `async`
 * function runs only up to its first `await` here (the rest sees the trial
 * again), and a `$derived` first read inside it would keep the usual text on
 * screen.
 */
export function withUsualLanguage<T>(read: () => T): T {
	const held = trial;
	if (held === null) return read();
	const texts = trialTexts;
	chosenLanguage();
	const usual = pageCode === undefined ? null : find(pageCode);
	// The trial's texts are held under its code. They are only reached when the
	// chosen language has that code: then the usual texts are put back as well.
	const swap = texts !== null && usual?.code === held.code;
	trial = null;
	trialTexts = null;
	shown = usual;
	try {
		if (swap) setMessageOverrides(texts.usual);
		useAddedLanguage(usual?.code ?? null);
		return read();
	} finally {
		trial = held;
		trialTexts = texts;
		shown = held;
		if (swap) setMessageOverrides(texts.shown);
		useAddedLanguage(held.code);
	}
}

/**
 * The start-up read decided the list (`messageOverridesLoader.ts`; empty when
 * the server has none, or its answer is not for this build). From here on the
 * list, not the hint, says what the chosen language's fallback locale is.
 * Entries this build cannot show are left out: a code that is one of
 * Paraglide's locales or not in the canonical form, or a fallback locale
 * Paraglide does not have.
 */
export function setAddedLanguages(languages: readonly AddedLanguage[]): void {
	const usable = new Map<string, Usable>();
	for (const { code, name, fallbackLocale } of languages) {
		if (!LANGUAGE_CODE.test(code) || isLocale(code) || !isLocale(fallbackLocale)) continue;
		usable.set(code, {
			code,
			name,
			fallback: fallbackLocale,
			format: intlSupports(code) ? code : null
		});
	}
	published = [...usable.values()];
	chosenLanguage();
	resolveShown();
	applyHtmlLang();
}
