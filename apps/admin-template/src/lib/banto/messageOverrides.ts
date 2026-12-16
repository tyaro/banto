/**
 * PROTOTYPE (#1266 stage 1): the runtime side of `vite/messageOverrides.ts`.
 * Holds the texts an administrator changed (or added for an extra language)
 * and answers one message at a time. Plain text only: the result goes through
 * Svelte's normal escaping like any other message.
 */
export type MessageDictionary = Readonly<Record<string, string>>;
export interface MessageOverrideSet {
	/** The page's language. May be one the build does not know (e.g. `zh`). */
	readonly locale: string;
	/** Changed texts by language, then by message key. */
	readonly texts: Readonly<Record<string, MessageDictionary>>;
	/** The built-in language shown where an added language has no text. */
	readonly fallback?: string;
}

const PLACEHOLDER = /\{(\w+)\}/g;
const own = Object.prototype.hasOwnProperty;

let active: MessageOverrideSet | null = null;
/** Prototype diagnostics: set by the measuring script only. */
const probe = (globalThis as { __bantoProbe?: (key: string) => void }).__bantoProbe;

export function setMessageOverrides(set: MessageOverrideSet | null): void {
	active = set;
}

/** The overriding text with its inputs filled in, or undefined for the built-in one. */
export function overrideMessage(
	key: string,
	inputs?: Readonly<Record<string, unknown>>,
	locale?: string
): string | undefined {
	probe?.(key);
	if (active === null) return undefined;
	const text =
		find(locale ?? active.locale, key) ??
		(locale === undefined && active.fallback ? find(active.fallback, key) : undefined);
	if (text === undefined || !text.includes('{')) return text;
	return text.replace(PLACEHOLDER, (whole, name: string) =>
		inputs && own.call(inputs, name) ? String(inputs[name]) : whole
	);
}

function find(locale: string, key: string): string | undefined {
	const texts = active?.texts;
	if (!texts || !own.call(texts, locale)) return undefined;
	return own.call(texts[locale], key) ? texts[locale][key] : undefined;
}

// Prototype only: the set comes from localStorage, read synchronously at import
// time, i.e. before the first message call.
if (typeof localStorage !== 'undefined') {
	try {
		const raw = localStorage.getItem('banto.messageOverrides');
		setMessageOverrides(raw ? (JSON.parse(raw) as MessageOverrideSet) : null);
	} catch {
		setMessageOverrides(null);
	}
}
