/**
 * The rules of the languages an administrator adds (Issue #1266, ADR-0044
 * "段階 4"), for the management screen
 * (`routes/(app)/message-overrides/languages`): what the server refuses,
 * checked before anything is sent so the reason shows in the display language.
 *
 * Pure: no UI, no network, no Paraglide. Mirrors
 * `crates/banto-admin-services/src/message_overrides/languages.rs`
 * (`canonical_language_code`, `clean_name`, `MessageLanguageProblem`) - change
 * both together. The server checks again and has the last word.
 *
 * One difference, on purpose: whether a code without a script is written
 * right to left is asked from the browser (`Intl.Locale(code).maximize()`,
 * the answer the server's table was made from) instead of copying that table.
 * A browser that cannot say leaves it to the server.
 */

/** The most languages an administrator can add (`MAX_MESSAGE_LANGUAGES`). */
export const MAX_MESSAGE_LANGUAGES = 20;
/** The most characters of a language's name, after trimming (`MAX_LANGUAGE_NAME_CHARS`). */
export const MAX_LANGUAGE_NAME_CHARS = 60;

/** The server's `MessageLanguageProblem::code()`. */
export type MessageLanguageProblemCode =
	| 'malformed_code'
	| 'standard_language'
	| 'right_to_left'
	| 'already_exists'
	| 'too_many'
	| 'empty_name'
	| 'name_too_long'
	| 'invalid_name_character'
	| 'unknown_fallback';

/** The field a problem belongs to (the wire name of the `validation` error). */
export type MessageLanguageField = 'code' | 'name' | 'fallbackLocale';

export interface MessageLanguageProblem {
	readonly field: MessageLanguageField;
	readonly code: MessageLanguageProblemCode;
}

/** ISO 639-2 codes that name no single language. */
const NOT_A_LANGUAGE = ['mis', 'mul', 'und', 'zxx'];

/** ISO 15924 scripts written right to left (the server's `RTL_SCRIPTS`). */
// prettier-ignore
const RTL_SCRIPTS: readonly string[] = [
	'Adlm', 'Arab', 'Aran', 'Armi', 'Avst', 'Chrs', 'Cprt', 'Elym', 'Gara', 'Hatr', 'Hebr', 'Hung',
	'Khar', 'Lydi', 'Mand', 'Mani', 'Mend', 'Merc', 'Mero', 'Narb', 'Nbat', 'Nkoo', 'Orkh', 'Ougr',
	'Palm', 'Phli', 'Phlp', 'Phlv', 'Phnx', 'Prti', 'Rohg', 'Samr', 'Sarb', 'Sidt', 'Sogd', 'Sogo',
	'Syrc', 'Syre', 'Syrj', 'Syrn', 'Thaa', 'Yezi'
];

const LETTERS = /^[A-Za-z]+$/;
const DIGITS = /^[0-9]+$/;

const titleCase = (subtag: string): string =>
	subtag.charAt(0).toUpperCase() + subtag.slice(1).toLowerCase();

/** The script the browser expects for `code`, or `null` when it cannot say. */
function likelyScript(code: string): string | null {
	try {
		return new Intl.Locale(code).maximize().script ?? null;
	} catch {
		return null;
	}
}

/**
 * `code` in its canonical case (`zh-Hans`, `pt-BR`), or why it cannot be a
 * language's code: a language (2 or 3 letters), then an optional script (4
 * letters), then an optional region (2 letters or 3 digits) - nothing else.
 * Whether it is a standard language or already there is
 * {@link checkNewLanguage}'s to say.
 */
export function canonicalLanguageCode(
	code: string
): { code: string; problem: null } | { code: null; problem: MessageLanguageProblemCode } {
	const malformed = { code: null, problem: 'malformed_code' } as const;
	const [first, ...rest] = code.split('-');
	if (first.length < 2 || first.length > 3 || !LETTERS.test(first)) return malformed;
	const language = first.toLowerCase();
	if (NOT_A_LANGUAGE.includes(language)) return malformed;
	let script: string | null = null;
	let region: string | null = null;
	for (const subtag of rest) {
		if (subtag.length === 4 && LETTERS.test(subtag) && script === null && region === null) {
			script = titleCase(subtag);
		} else if (
			((subtag.length === 2 && LETTERS.test(subtag)) ||
				(subtag.length === 3 && DIGITS.test(subtag))) &&
			region === null
		) {
			region = subtag.toUpperCase();
		} else {
			return malformed;
		}
	}
	const canonical = [language, script, region].filter((part) => part !== null).join('-');
	const written = script ?? likelyScript(canonical);
	if (written !== null && RTL_SCRIPTS.includes(written)) {
		return { code: null, problem: 'right_to_left' };
	}
	return { code: canonical, problem: null };
}

/** Why `name` cannot be a language's name, as the server's `clean_name` decides; `null` when it can. */
export function languageNameProblem(name: string): MessageLanguageProblemCode | null {
	const trimmed = name.trim();
	if (trimmed === '') return 'empty_name';
	if ([...trimmed].length > MAX_LANGUAGE_NAME_CHARS) return 'name_too_long';
	// Control characters (Unicode Cc), and the two that break a line without being one.
	if (/[\p{Cc}\u2028\u2029]/u.test(trimmed)) return 'invalid_name_character';
	return null;
}

/** What the checks are made against. */
export interface MessageLanguageContext {
	/** The standard languages (Paraglide's locales). */
	readonly standardLocales: readonly string[];
	/** The codes of the languages that are already added. */
	readonly existingCodes: readonly string[];
}

function settingsProblems(
	name: string,
	fallbackLocale: string,
	context: MessageLanguageContext
): MessageLanguageProblem[] {
	const problems: MessageLanguageProblem[] = [];
	const nameProblem = languageNameProblem(name);
	if (nameProblem !== null) problems.push({ field: 'name', code: nameProblem });
	if (!context.standardLocales.includes(fallbackLocale)) {
		problems.push({ field: 'fallbackLocale', code: 'unknown_fallback' });
	}
	return problems;
}

/**
 * Everything the server would refuse an addition for, at most one problem
 * per field (the code's first, as the server reports it).
 */
export function checkNewLanguage(
	input: { code: string; name: string; fallbackLocale: string },
	context: MessageLanguageContext
): MessageLanguageProblem[] {
	const problems: MessageLanguageProblem[] = [];
	const code = (problem: MessageLanguageProblemCode): void => {
		problems.push({ field: 'code', code: problem });
	};
	const canonical = canonicalLanguageCode(input.code);
	if (canonical.problem !== null) {
		code(canonical.problem);
	} else if (
		// The catalog's `pt-br` and an added `pt-BR` would be one language to the browser.
		context.standardLocales.some((locale) => locale.toLowerCase() === canonical.code.toLowerCase())
	) {
		code('standard_language');
	} else if (context.existingCodes.includes(canonical.code)) {
		code('already_exists');
	} else if (context.existingCodes.length >= MAX_MESSAGE_LANGUAGES) {
		code('too_many');
	}
	return [...problems, ...settingsProblems(input.name, input.fallbackLocale, context)];
}

/** Everything the server would refuse a change of the name or the fallback language for. */
export function checkLanguageSettings(
	input: { name: string; fallbackLocale: string },
	context: Pick<MessageLanguageContext, 'standardLocales'>
): MessageLanguageProblem[] {
	return settingsProblems(input.name, input.fallbackLocale, { ...context, existingCodes: [] });
}

/** The keys of a language that still show the fallback language (never below 0). */
export function untranslatedCount(row: { translated: number; translatable: number }): number {
	return Math.max(0, row.translatable - row.translated);
}

/**
 * Whether `value` (a `?locale=` of the edit screen) is one of `codes`,
 * compared without regard to case; the code as the list has it, else `null`.
 */
export function matchLanguageCode(value: string | null, codes: readonly string[]): string | null {
	if (value === null) return null;
	const wanted = value.toLowerCase();
	return codes.find((code) => code.toLowerCase() === wanted) ?? null;
}
