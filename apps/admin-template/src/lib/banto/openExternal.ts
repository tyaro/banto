/**
 * Opening an external URL in the default browser (Issue #1071, ADR-0039):
 * this app's binding of `@banto/admin-core`'s `openExternalUrl`.
 *
 * The rule (which URLs may be opened) and the switch between the two paths
 * are admin-core's `externalUrl.ts`. This file only hands over what
 * admin-core does not import itself - `isTauri` and `invoke` - and keeps the
 * `@tauri-apps/api` import in `lib/banto` (conventions §10), out of the
 * screens. On the desktop the call reaches the opener plugin registered in
 * `src-tauri/src/lib.rs`; what it may open is the scope of
 * `opener:allow-open-url` in `src-tauri/capabilities/default.json`.
 *
 * {@link EXTERNAL_URL_SCHEMES} and that scope must name the same schemes
 * (`openExternal.test.ts` pins it): to allow `mailto:` as well, add it to
 * both. See docs/recipes/open-external-url.md.
 */
import { invoke } from '@tauri-apps/api/core'; // safe to import outside Tauri (see setup.ts) - only ever CALLED when isTauri()
import {
	checkExternalUrl as checkUrl,
	openExternalUrl as openUrl,
	type ExternalUrlCheck,
	type OpenExternalUrlResult
} from '@banto/admin-core';
import { isTauri } from './environment';

/**
 * The schemes this app opens. Keep it in step with the scope of
 * `opener:allow-open-url` in `src-tauri/capabilities/default.json`
 * (`"https:"` here = `{ "url": "https://*" }` there, `"mailto:"` =
 * `{ "url": "mailto:*" }`).
 */
export const EXTERNAL_URL_SCHEMES: readonly string[] = ['https:'];

/** Would {@link openExternalUrl} open `url`? For deciding whether to draw a link / enable a button. */
export function checkExternalUrl(url: unknown): ExternalUrlCheck {
	return checkUrl(url, { allowedSchemes: EXTERNAL_URL_SCHEMES });
}

/**
 * Opens `url` in the system's default browser (Tauri) or a new tab (a
 * browser). Never throws: `{ ok: false, reason }` says why nothing was
 * opened. Call it from a user's action (a click).
 */
export function openExternalUrl(url: unknown): Promise<OpenExternalUrlResult> {
	return openUrl(url, { allowedSchemes: EXTERNAL_URL_SCHEMES, isTauri, invoke });
}
