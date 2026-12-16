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
}

/** The same placeholder the server checks: `{name}`, ASCII, not starting with a digit. */
const PLACEHOLDER = /\{([A-Za-z_][A-Za-z0-9_]*)\}/g;
const FINGERPRINT = /^[0-9a-f]{64}$/;
const hasOwn = Object.prototype.hasOwnProperty;

/** `null` = no overrides at all (the common case: one comparison per message call). */
let active: Map<string, Map<string, string>> | null = null;

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * Checks the shape of a delivery (from the network or from the stored copy).
 * `null` for anything else - the caller treats that like a failed read.
 */
export function parseDelivery(value: unknown): MessageOverrideDelivery | null {
	if (!isRecord(value)) return null;
	const { fingerprint, overrides } = value;
	if (typeof fingerprint !== 'string' || !FINGERPRINT.test(fingerprint)) return null;
	if (!isRecord(overrides)) return null;
	for (const texts of Object.values(overrides)) {
		if (!isRecord(texts)) return null;
		for (const text of Object.values(texts)) {
			if (typeof text !== 'string') return null;
		}
	}
	return { fingerprint, overrides: overrides as MessageOverrideDelivery['overrides'] };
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
 * The override of `key` in `locale` with its inputs filled in, or `undefined`
 * for the standard text. Called by every generated message function.
 */
export function overrideMessage(
	key: string,
	locale: string,
	inputs?: Readonly<Record<string, unknown>>
): string | undefined {
	if (active === null) return undefined;
	const text = active.get(locale)?.get(key);
	return text === undefined ? undefined : fillPlaceholders(text, inputs);
}
