/**
 * How the message-overrides screens name a language (Issue #1266, ADR-0044).
 * A standard language is named by the browser, in the display language; an
 * added one by the name its administrator gave it (plain text).
 */
import { formatLocale } from '#lib/banto/displayLanguage.js';

/** The standard language's name in the display language (`Japanese`), or its code when the browser has none. */
export function standardLanguageName(code: string): string {
	try {
		return new Intl.DisplayNames([formatLocale()], { type: 'language' }).of(code) || code;
	} catch {
		return code;
	}
}

/** `name` with the code after it: `Japanese (ja)`; only the code when there is no other name. */
export function withCode(name: string, code: string): string {
	const shown = name.trim();
	return shown !== '' && shown !== code ? `${shown} (${code})` : code;
}
