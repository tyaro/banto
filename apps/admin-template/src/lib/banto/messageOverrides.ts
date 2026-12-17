/**
 * Runtime message overrides (Issue #1266, ADR-0044): the screen texts an
 * administrator replaced, answered one message at a time.
 *
 * `vite/messageOverrides.ts` adds a call to {@link overrideMessage} to every
 * generated Paraglide message function, so this module is imported by all of
 * them: it must stay small and must not import anything of the app.
 *
 * - **A text is a plain string** (decision 2). Only `{name}` is filled in;
 *   the result goes through Svelte's normal escaping like any other message
 *   and is never treated as HTML or as an expression.
 * - The texts are set once, while the app starts
 *   (`messageOverridesLoader.ts`, awaited inside `bantoReady`), and do not
 *   change while the page is open (decision 4).
 * - Reading and storing them is the loader's job; this module only holds
 *   what the loader decided to use.
 * - **A language the administrator added** (decision 3) is not one of
 *   Paraglide's: Paraglide resolves its fallback locale, and
 *   {@link useAddedLanguage} tells this module which added language the page
 *   shows (`displayLanguage.ts` decides). Its texts are then looked up first.
 */

/** Set by `vite/messageOverrides.ts` (`define`); absent without the plugin (Vitest, `banto.i18n: "raw"`). */
declare const __BANTO_MESSAGE_FINGERPRINT__: string | undefined;

/**
 * The fingerprint of this build's base catalog (keys + placeholder names), or
 * `null` when the build has no override hook - then nothing is read or applied.
 */
export const BUILD_FINGERPRINT: string | null =
	typeof __BANTO_MESSAGE_FINGERPRINT__ === 'string' ? __BANTO_MESSAGE_FINGERPRINT__ : null;

/** What `GET /api/message-overrides` / `message_overrides_get` answer. */
export interface MessageOverrideDelivery {
	/** The fingerprint of the server's base catalog (64 lowercase hex digits). */
	readonly fingerprint: string;
	/** locale -> key -> text. */
	readonly overrides: Readonly<Record<string, Readonly<Record<string, string>>>>;
	/**
	 * The published languages the administrator added (their texts are in
	 * `overrides[code]`). Empty when the answer has no such field: a server that
	 * does not use the feature, or a copy stored before it existed.
	 */
	readonly languages: readonly AddedLanguage[];
}

/** One added language of a delivery. */
export interface AddedLanguage {
	readonly code: string;
	/** The name the administrator gave it: plain text. */
	readonly name: string;
	/** The standard language that fills in what is not translated. */
	readonly fallbackLocale: string;
}

/** The same placeholder the server checks: `{name}`, ASCII, not starting with a digit. */
const PLACEHOLDER = /\{([A-Za-z_][A-Za-z0-9_]*)\}/g;
const FINGERPRINT = /^[0-9a-f]{64}$/;
const hasOwn = Object.prototype.hasOwnProperty;

/** `null` = no overrides at all (the common case: one comparison per message call). */
let active: Map<string, Map<string, string>> | null = null;
/** The added language this page shows ({@link useAddedLanguage}), or `null`. */
let added: string | null = null;

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** `languages` of a delivery: absent = none; anything but a list of `{ code, name, fallbackLocale }` strings = `null`. */
function parseLanguages(value: unknown): AddedLanguage[] | null {
	if (value === undefined) return [];
	if (!Array.isArray(value)) return null;
	const languages: AddedLanguage[] = [];
	for (const entry of value) {
		if (!isRecord(entry)) return null;
		const { code, name, fallbackLocale } = entry;
		if (
			typeof code !== 'string' ||
			typeof name !== 'string' ||
			typeof fallbackLocale !== 'string'
		) {
			return null;
		}
		// Only what is used: a field a later server adds is not carried along.
		languages.push({ code, name, fallbackLocale });
	}
	return languages;
}

/**
 * Checks the shape of a delivery (from the network or from the stored copy).
 * `null` for anything else - the caller treats that like a failed read.
 * Fields it does not know are ignored.
 */
export function parseDelivery(value: unknown): MessageOverrideDelivery | null {
	if (!isRecord(value)) return null;
	const { fingerprint, overrides } = value;
	const languages = parseLanguages(value.languages);
	if (languages === null) return null;
	if (typeof fingerprint !== 'string' || !FINGERPRINT.test(fingerprint)) return null;
	if (!isRecord(overrides)) return null;
	for (const texts of Object.values(overrides)) {
		if (!isRecord(texts)) return null;
		for (const text of Object.values(texts)) {
			if (typeof text !== 'string') return null;
		}
	}
	return { fingerprint, overrides: overrides as MessageOverrideDelivery['overrides'], languages };
}

/**
 * Replaces the texts in use. `null` (or nothing to override) = the standard
 * texts. Maps, not objects: a key like `constructor` or `__proto__` is just a key.
 */
export function setMessageOverrides(overrides: MessageOverrideDelivery['overrides'] | null): void {
	const next = new Map<string, Map<string, string>>();
	for (const [locale, texts] of Object.entries(overrides ?? {})) {
		const entries = Object.entries(texts);
		if (entries.length > 0) next.set(locale, new Map(entries));
	}
	active = next.size > 0 ? next : null;
}

/**
 * The added language whose texts come first on this page (`null` = none).
 * Called by `displayLanguage.ts`, which knows what the user chose and which
 * languages are published.
 */
export function useAddedLanguage(code: string | null): void {
	added = code;
}

/** Whether any override is in use on this page. */
export function hasMessageOverrides(): boolean {
	return active !== null;
}

/**
 * Fills `{name}` from `inputs` in ONE pass: a value that itself contains
 * `{other}` or `$&` is inserted as it is. A name `inputs` does not have
 * (as its own property) stays as written.
 */
export function fillPlaceholders(text: string, inputs?: Readonly<Record<string, unknown>>): string {
	if (!text.includes('{')) return text;
	return text.replace(PLACEHOLDER, (whole, name: string) =>
		inputs != null && hasOwn.call(inputs, name) ? String(inputs[name]) : whole
	);
}

/**
 * The override of `key` with its inputs filled in, or `undefined` for the
 * standard text. Called by every generated message function with the locale
 * Paraglide resolved (`locale`) and the one the caller asked for, if any
 * (`requested`, the `options.locale` of `m.x({}, { locale: 'en' })`).
 *
 * The order: the text of the added language in use, then the override of
 * `locale` (that language's fallback), then the standard text. A caller that
 * names a locale gets that locale: the added language is left out.
 */
export function overrideMessage(
	key: string,
	locale: string,
	inputs?: Readonly<Record<string, unknown>>,
	requested?: string
): string | undefined {
	if (active === null) return undefined;
	const text =
		(added !== null && requested === undefined ? active.get(added)?.get(key) : undefined) ??
		active.get(locale)?.get(key);
	return text === undefined ? undefined : fillPlaceholders(text, inputs);
}
