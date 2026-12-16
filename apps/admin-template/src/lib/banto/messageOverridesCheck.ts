/**
 * The rules a message override must meet (Issue #1266, ADR-0044 decision 7),
 * checked on the screen BEFORE a save is sent: the server refuses the same
 * things (`MessageOverridesService::check` in
 * `crates/banto-admin-services/src/message_overrides.rs`), but its reasons are
 * Japanese sentences. This module answers with the server's stable words
 * (`MessageOverrideProblem::code()`), and the screen shows its own text for
 * each in the display language.
 *
 * Pure: no UI, no network, no Paraglide. It takes many entries at once, so an
 * import (CSV, a later stage) can check a whole file with it.
 *
 * Keep it in step with the server: one problem per entry, the first that
 * applies, in the order of {@link MessageOverrideProblemCode}.
 */

/** The most characters (Unicode code points) of one override text (`MAX_OVERRIDE_TEXT_CHARS`). */
export const MAX_OVERRIDE_TEXT_CHARS = 2000;
/** The most entries of one save (`MAX_OVERRIDES_PER_SAVE`). */
export const MAX_OVERRIDES_PER_SAVE = 5000;
/** The most bytes of a locale code (`MAX_LOCALE_LEN`). */
const MAX_LOCALE_LEN = 35;

/** The server's `MessageOverrideProblem::code()`, in the order the rules are tried. */
export type MessageOverrideProblemCode =
	| 'malformed_locale'
	| 'locale_not_accepted'
	| 'unknown_key'
	| 'excluded_key'
	| 'empty_text'
	| 'text_too_long'
	| 'invalid_character'
	| 'placeholder_mismatch'
	| 'duplicate';

export type MessageOverrideProblem =
	| { readonly code: Exclude<MessageOverrideProblemCode, 'placeholder_mismatch'> }
	| {
			readonly code: 'placeholder_mismatch';
			/** Names the standard text has and the override lacks. */
			readonly missing: readonly string[];
			/** Names the override has and the standard text lacks. */
			readonly extra: readonly string[];
	  };

/** One text to save (the body of `PUT /api/message-overrides` is `{ entries }`). */
export interface MessageOverrideEntry {
	readonly locale: string;
	readonly key: string;
	readonly text: string;
}

/** A refused entry: `index` is its place in the list that was checked. */
export interface MessageOverrideIssue {
	readonly index: number;
	readonly locale: string;
	readonly key: string;
	readonly problem: MessageOverrideProblem;
}

/** What the entries are checked against. */
export interface MessageOverrideRules {
	/**
	 * Every key of the base locale with the placeholder names of its standard
	 * text ({@link placeholderNames}). A key that is not here is unknown.
	 */
	readonly placeholders: ReadonlyMap<string, readonly string[]>;
	/** The locales a save accepts (compared exactly); `null` = any well-formed one. */
	readonly acceptedLocales: readonly string[] | null;
	/** Keys that start with one of these cannot be overridden. */
	readonly excludedPrefixes: readonly string[];
}

const PLACEHOLDER = /\{([A-Za-z_][A-Za-z0-9_]*)\}/g;
const LOCALE = /^[A-Za-z]{2,8}(?:-[A-Za-z0-9]{1,8})*$/;
/** Unicode `White_Space`, which is what Rust's `str::trim` removes (not the same set as JS `trim`). */
const ONLY_WHITE_SPACE = /^[\t-\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]*$/;

/**
 * The placeholder names of `text`, without duplicates, sorted: `{name}` with
 * an ASCII name that does not start with a digit. The same reading as the
 * server's `placeholder_names` and the screen's `fillPlaceholders`.
 */
export function placeholderNames(text: string): string[] {
	const names = new Set<string>();
	for (const match of text.matchAll(PLACEHOLDER)) names.add(match[1]);
	// ASCII only, so the default order is the server's (by code point).
	return [...names].sort();
}

/** Is `locale` shaped like a BCP 47 tag (the server's `is_well_formed_locale`)? */
export function isWellFormedLocale(locale: string): boolean {
	return locale.length <= MAX_LOCALE_LEN && LOCALE.test(locale);
}

/** The length the limit counts: code points, so an emoji outside the BMP is one. */
export function countChars(text: string): number {
	return [...text].length;
}

function isExcluded(key: string, rules: MessageOverrideRules): boolean {
	return rules.excludedPrefixes.some((prefix) => key.startsWith(prefix));
}

/** The problem of one entry on its own (everything but `duplicate`), or `null`. */
export function problemOf(
	entry: MessageOverrideEntry,
	rules: MessageOverrideRules
): MessageOverrideProblem | null {
	if (!isWellFormedLocale(entry.locale)) return { code: 'malformed_locale' };
	if (rules.acceptedLocales !== null && !rules.acceptedLocales.includes(entry.locale)) {
		return { code: 'locale_not_accepted' };
	}
	const expected = rules.placeholders.get(entry.key);
	if (expected === undefined) return { code: 'unknown_key' };
	if (isExcluded(entry.key, rules)) return { code: 'excluded_key' };
	if (ONLY_WHITE_SPACE.test(entry.text)) return { code: 'empty_text' };
	if (countChars(entry.text) > MAX_OVERRIDE_TEXT_CHARS) return { code: 'text_too_long' };
	if (entry.text.includes('\0')) return { code: 'invalid_character' };
	const found = placeholderNames(entry.text);
	const missing = expected.filter((name) => !found.includes(name));
	const extra = found.filter((name) => !expected.includes(name));
	if (missing.length > 0 || extra.length > 0) {
		return { code: 'placeholder_mismatch', missing, extra };
	}
	return null;
}

/**
 * The entries a save would refuse, in the order given. One problem per entry;
 * the second of two entries with the same locale and key is a `duplicate`
 * (only when it has no problem of its own, like the server).
 */
export function checkOverrides(
	entries: readonly MessageOverrideEntry[],
	rules: MessageOverrideRules
): MessageOverrideIssue[] {
	const seen = new Set<string>();
	const issues: MessageOverrideIssue[] = [];
	entries.forEach((entry, index) => {
		let problem = problemOf(entry, rules);
		if (problem === null) {
			// A well-formed locale has no line break, so the pair is unambiguous.
			const pair = `${entry.locale}\n${entry.key}`;
			if (seen.has(pair)) problem = { code: 'duplicate' };
			else seen.add(pair);
		}
		if (problem !== null) {
			issues.push({ index, locale: entry.locale, key: entry.key, problem });
		}
	});
	return issues;
}
