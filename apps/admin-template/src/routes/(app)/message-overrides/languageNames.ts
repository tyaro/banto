/**
 * How the message-overrides screens name a language (Issue #1266, ADR-0044).
 * A standard language is named by the browser, in the language these screens'
 * sentences are in; an added one by the name its administrator gave it (plain
 * text).
 */
import { getLocale } from '#lib/paraglide/runtime.js';

/**
 * The standard language's name (`Japanese`), or its code when the browser has none. Not in
 * `formatLocale()`: the name stands inside this screen's own sentences, which are never in an
 * added language (the `messageOverrides.` keys cannot be translated) but in its fallback locale.
 */
export function standardLanguageName(code: string): string {
	const sentences = getLocale();
	try {
		return new Intl.DisplayNames([sentences], { type: 'language' }).of(code) || code;
	} catch {
		return code;
	}
}

/** `name` with the code after it: `Japanese (ja)`; only the code when there is no other name. */
export function withCode(name: string, code: string): string {
	const shown = name.trim();
	return shown !== '' && shown !== code ? `${shown} (${code})` : code;
}
