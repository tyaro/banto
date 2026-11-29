/**
 * Opening a local PDF from the app, inside the documents folder only (Issue
 * #1071 second half, ADR-0040): the screen's side of it.
 *
 * On the desktop (Tauri) the app's `local_document_open` command shows the
 * PDF in a window of its own; which folder is "the documents folder" is the
 * app's setting, and the command refuses everything outside it. A browser has
 * no local folder to show, so there the answer is `unavailable` (serving
 * local files over the LAN is a different feature with a different boundary).
 *
 * `path` is **relative to the documents folder** - `manuals/pump.pdf`, never
 * an absolute path. {@link checkLocalDocumentPath} refuses the rest before
 * anything is asked: an absolute path, a drive (`C:`), UNC (`\\server`),
 * a `.` / `..` segment, NUL and other control characters, a name that is not
 * `.pdf`. It is the same text rule as the Rust side's `check_relative_path`
 * (`banto-core`'s `local_document`), pinned by one shared fixture
 * (`crates/banto-core/testdata/local-document-paths.json`).
 *
 * This check is only the early answer. **The gate is in Rust, on every
 * request**: the text rule again, then `canonicalize` (symbolic links,
 * junctions), "still under the folder", `.pdf`, size, and the `%PDF-` magic
 * bytes. A caller that skips this function gains nothing.
 *
 * Nothing throws: the answer is `{ ok: true, path }` or `{ ok: false, reason }`
 * so a screen can show its own message per reason (conventions §13 - this
 * package holds no UI text). This is a separate entry from `openExternalUrl`
 * on purpose: that one refuses `file:` always (ADR-0039).
 *
 * `isTauri` / `invoke` are injected so this package does not import
 * `@tauri-apps/api` (conventions §5, same pattern as `externalUrl.ts`).
 */

/** The app command that opens a document window, as `invoke` takes it: `{ path }`. */
export const OPEN_LOCAL_DOCUMENT_COMMAND = 'local_document_open';

/** The longest relative path accepted, in UTF-8 bytes (the Rust side's `MAX_RELATIVE_PATH_BYTES`). */
export const MAX_LOCAL_DOCUMENT_PATH_BYTES = 1024;

/**
 * Why a document was not opened.
 *
 * - `invalid-path`: not a string, empty, absolute, with a drive / UNC prefix,
 *   a `.` / `..` segment, a control character, or a name Windows would read
 *   as something else (trailing dot or space, `NUL.pdf`).
 * - `not-pdf`: the name does not end in `.pdf`, or (from the desktop) the
 *   file does not start with `%PDF-`.
 * - `unavailable`: not the desktop app (a browser), or Tauri without an
 *   `invoke`.
 * - `not-configured`: no documents folder is set - the feature is off.
 * - `root-unavailable`: a folder is set but cannot be used (missing, not a
 *   folder, an unreachable share).
 * - `not-found`: no such file inside the folder. A path that leaves the
 *   folder through a link is reported the same way.
 * - `too-large`: over the size limit.
 * - `open-failed`: the command failed or answered something unknown
 *   (`error` has what it said) - e.g. no session.
 */
export type LocalDocumentRefusal =
	| 'invalid-path'
	| 'not-pdf'
	| 'unavailable'
	| 'not-configured'
	| 'root-unavailable'
	| 'not-found'
	| 'too-large'
	| 'open-failed';

export type LocalDocumentCheck =
	{ ok: true; path: string } | { ok: false; reason: LocalDocumentRefusal; error?: unknown };

export type OpenLocalDocumentResult = LocalDocumentCheck;

export interface OpenLocalDocumentOptions {
	/** True only in the Tauri webview (the app's own check, e.g. the template's `isTauri`). Absent = a browser. */
	isTauri?: () => boolean;
	/** Pass `@tauri-apps/api/core`'s `invoke`. Only called when `isTauri()` is true. */
	invoke?: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
	/** The command to call instead of {@link OPEN_LOCAL_DOCUMENT_COMMAND} (an app that named it differently). */
	command?: string;
}

/** The refusals the command itself answers with (`{ result: "<code>" }`). */
const COMMAND_REFUSALS: readonly LocalDocumentRefusal[] = [
	'invalid-path',
	'not-pdf',
	'not-configured',
	'root-unavailable',
	'not-found',
	'too-large'
];

// Unicode `Cc`: C0, DEL and C1 - what Rust's `char::is_control` refuses.
// `:` is a drive or an NTFS stream; the rest are Windows wildcards / illegal.
// eslint-disable-next-line no-control-regex
const REFUSED_CHARACTERS = /[\u0000-\u001f\u007f-\u009f:*?"<>|]/;
const SEPARATOR = /[/\\]/;
const DEVICE_NAME = /^(?:CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[0-9¹²³])$/;

/** `CON`, `NUL`, `COM1` ... with or without an extension: Windows opens the device, not a file. */
function isWindowsDeviceName(segment: string): boolean {
	const stem = segment.split('.')[0].replace(/ +$/, '');
	return DEVICE_NAME.test(stem.toUpperCase());
}

function utf8Length(value: string): number {
	return new TextEncoder().encode(value).length;
}

/**
 * The check alone (nothing is opened, nothing is asked): is `value` a
 * relative path to a `.pdf` name, in a form the documents folder accepts?
 * `ok: true` says the text is acceptable - not that the file exists. Use it
 * to decide whether to draw a button. Both `/` and `\` separate segments.
 */
export function checkLocalDocumentPath(value: unknown): LocalDocumentCheck {
	if (typeof value !== 'string' || value === '') return { ok: false, reason: 'invalid-path' };
	if (utf8Length(value) > MAX_LOCAL_DOCUMENT_PATH_BYTES) {
		return { ok: false, reason: 'invalid-path' };
	}
	if (REFUSED_CHARACTERS.test(value)) return { ok: false, reason: 'invalid-path' };
	// Absolute, root-relative, UNC (`\\server`), verbatim (`\\?\`).
	if (SEPARATOR.test(value[0])) return { ok: false, reason: 'invalid-path' };
	const segments = value.split(SEPARATOR);
	for (const segment of segments) {
		if (
			segment === '' ||
			segment === '.' ||
			segment === '..' ||
			// Windows drops a trailing dot or space: `.. ` would become `..`.
			segment.endsWith('.') ||
			segment.endsWith(' ') ||
			segment.startsWith(' ') ||
			isWindowsDeviceName(segment)
		) {
			return { ok: false, reason: 'invalid-path' };
		}
	}
	const name = segments[segments.length - 1];
	// A stem is required: `.pdf` alone is not a PDF name.
	if (name.length <= 4 || name.slice(-4).toLowerCase() !== '.pdf') {
		return { ok: false, reason: 'not-pdf' };
	}
	return { ok: true, path: value };
}

function commandRefusal(answer: unknown): LocalDocumentRefusal | 'opened' | undefined {
	if (typeof answer !== 'object' || answer === null) return undefined;
	const result = (answer as { result?: unknown }).result;
	if (result === 'opened') return 'opened';
	return COMMAND_REFUSALS.find((code) => code === result);
}

/**
 * Shows the PDF at `value` (relative to the documents folder) in a window of
 * the desktop app, after {@link checkLocalDocumentPath}. Never throws; see
 * {@link LocalDocumentRefusal} for the reasons. In a browser the answer is
 * `unavailable`. `ok: true` means the window was opened (or the one already
 * showing that document was brought forward).
 */
export async function openLocalDocument(
	value: unknown,
	options: OpenLocalDocumentOptions = {}
): Promise<OpenLocalDocumentResult> {
	const checked = checkLocalDocumentPath(value);
	if (!checked.ok) return checked;
	if (options.isTauri?.() !== true || !options.invoke) {
		return { ok: false, reason: 'unavailable' };
	}
	try {
		const answer = await options.invoke(options.command ?? OPEN_LOCAL_DOCUMENT_COMMAND, {
			path: checked.path
		});
		const outcome = commandRefusal(answer);
		if (outcome === 'opened') return checked;
		if (outcome) return { ok: false, reason: outcome };
		return { ok: false, reason: 'open-failed', error: answer };
	} catch (error) {
		return { ok: false, reason: 'open-failed', error };
	}
}
