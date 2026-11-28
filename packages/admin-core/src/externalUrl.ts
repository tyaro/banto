/**
 * Opening an external URL in the system's default browser (Issue #1071,
 * ADR-0039): one function for both shapes of an app. In the Tauri webview it
 * asks the official opener plugin (`tauri-plugin-opener`, command
 * `plugin:opener|open_url`); in a browser it calls
 * `window.open(url, '_blank', 'noopener,noreferrer')`.
 *
 * What may be opened is narrow on purpose, and the rule is here so each app
 * does not write its own:
 *
 * - The string must parse as an **absolute** URL (`new URL(value)` with no
 *   base). A relative URL, `//host/path` and anything unparsable is refused.
 * - Its scheme must be in `allowedSchemes` - by default `https:` only.
 * - `javascript:`, `vbscript:`, `data:`, `blob:` and `file:` are refused even
 *   when `allowedSchemes` names them.
 * - What is opened is the parser's normalised `href`, never the raw string,
 *   so what was checked is what is opened (the parser drops surrounding
 *   whitespace and tabs / newlines inside, and lower-cases the scheme).
 *
 * This check is the first line. On the desktop the second line is the
 * capability: `opener:allow-open-url` with a scope of the same schemes
 * (`src-tauri/capabilities/default.json`), which the plugin enforces in Rust.
 * Keep the two in step - a scheme allowed here but not in the scope fails
 * with `open-failed`.
 *
 * Nothing throws: the answer is `{ ok: true, url }` or `{ ok: false, reason }`
 * so a screen can show its own message per reason (conventions §13 - this
 * package holds no UI text).
 *
 * `isTauri` / `invoke` are injected so this package imports neither
 * `@tauri-apps/api` nor `@tauri-apps/plugin-opener` (conventions §5, same
 * pattern as `panelWindow.ts`).
 */

/**
 * The opener plugin's command, as `invoke` takes it. It is what
 * `@tauri-apps/plugin-opener`'s `openUrl(url)` sends: `{ url }`, no `with`
 * (the system's default handler). Needs `opener:allow-open-url` in the
 * capability, with a scope that covers the URL.
 */
export const OPEN_URL_COMMAND = 'plugin:opener|open_url';

/** The schemes `openExternalUrl` accepts when `allowedSchemes` is not given. */
export const DEFAULT_EXTERNAL_URL_SCHEMES: readonly string[] = ['https:'];

/**
 * Schemes that are never opened, whatever `allowedSchemes` says: they run
 * script or read local / in-memory data instead of going to a site.
 */
export const FORBIDDEN_EXTERNAL_URL_SCHEMES: readonly string[] = [
	'javascript:',
	'vbscript:',
	'data:',
	'blob:',
	'file:'
];

/**
 * Why a URL was not opened.
 *
 * - `invalid-url`: not a string, or not an absolute URL (relative URLs and
 *   `//host` included).
 * - `forbidden-scheme`: one of {@link FORBIDDEN_EXTERNAL_URL_SCHEMES}.
 * - `scheme-not-allowed`: a scheme outside `allowedSchemes`.
 * - `unavailable`: nothing to open it with (no `window`, or Tauri without an
 *   `invoke`).
 * - `open-failed`: the opener refused or failed (`error` has what it said) -
 *   on the desktop typically a URL outside the capability's scope.
 */
export type ExternalUrlRefusal =
	'invalid-url' | 'forbidden-scheme' | 'scheme-not-allowed' | 'unavailable' | 'open-failed';

export interface ExternalUrlCheckOptions {
	/**
	 * The schemes to accept instead of the default (`https:` only), e.g.
	 * `['https:', 'http:', 'mailto:']`. Case and the trailing `:` do not
	 * matter. The forbidden schemes stay refused.
	 */
	allowedSchemes?: readonly string[];
}

export interface OpenExternalUrlOptions extends ExternalUrlCheckOptions {
	/** True only in the Tauri webview (the app's own check, e.g. the template's `isTauri`). Absent = a browser. */
	isTauri?: () => boolean;
	/** Pass `@tauri-apps/api/core`'s `invoke`. Only called when `isTauri()` is true. */
	invoke?: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
	/**
	 * How a browser opens the URL. The default is
	 * `window.open(url, '_blank', 'noopener,noreferrer')`; a test passes its own.
	 */
	open?: (url: string) => void;
}

export type ExternalUrlCheck =
	{ ok: true; url: string } | { ok: false; reason: ExternalUrlRefusal; error?: unknown };

export type OpenExternalUrlResult = ExternalUrlCheck;

function normalizeScheme(scheme: string): string {
	const lower = scheme.trim().toLowerCase();
	return lower.endsWith(':') ? lower : `${lower}:`;
}

/**
 * The check alone (no opening): is `value` an absolute URL with an allowed
 * scheme? On success `url` is the normalised `href` - open that, not `value`.
 * Use it to decide whether to draw a link / enable a button.
 */
export function checkExternalUrl(
	value: unknown,
	options: ExternalUrlCheckOptions = {}
): ExternalUrlCheck {
	if (typeof value !== 'string') return { ok: false, reason: 'invalid-url' };
	let parsed: URL;
	try {
		// No base on purpose: a relative URL and `//host/path` must not resolve
		// against the app's own origin.
		parsed = new URL(value);
	} catch {
		return { ok: false, reason: 'invalid-url' };
	}
	const scheme = parsed.protocol.toLowerCase();
	if (FORBIDDEN_EXTERNAL_URL_SCHEMES.includes(scheme)) {
		return { ok: false, reason: 'forbidden-scheme' };
	}
	const allowed = (options.allowedSchemes ?? DEFAULT_EXTERNAL_URL_SCHEMES).map(normalizeScheme);
	if (!allowed.includes(scheme)) return { ok: false, reason: 'scheme-not-allowed' };
	return { ok: true, url: parsed.href };
}

function browserOpen(): ((url: string) => void) | undefined {
	if (typeof window === 'undefined' || typeof window.open !== 'function') return undefined;
	// `noopener` cuts `window.opener`, `noreferrer` the Referer header. With
	// `noopener` the call answers `null` whether or not a tab opened, so a
	// blocked pop-up cannot be told apart here.
	return (url) => void window.open(url, '_blank', 'noopener,noreferrer');
}

/**
 * Opens `value` in the system's default browser (Tauri) or a new tab (a
 * browser), after {@link checkExternalUrl}. Never throws; see
 * {@link ExternalUrlRefusal} for the reasons. `ok: true` means the request was
 * handed over, not that a tab opened (a browser may block the pop-up without
 * telling). Call it from a user's action (a
 * click): a browser blocks `window.open` outside one.
 */
export async function openExternalUrl(
	value: unknown,
	options: OpenExternalUrlOptions = {}
): Promise<OpenExternalUrlResult> {
	const checked = checkExternalUrl(value, options);
	if (!checked.ok) return checked;
	try {
		if (options.isTauri?.() === true) {
			if (!options.invoke) return { ok: false, reason: 'unavailable' };
			await options.invoke(OPEN_URL_COMMAND, { url: checked.url });
			return checked;
		}
		const open = options.open ?? browserOpen();
		if (!open) return { ok: false, reason: 'unavailable' };
		open(checked.url);
		return checked;
	} catch (error) {
		return { ok: false, reason: 'open-failed', error };
	}
}
