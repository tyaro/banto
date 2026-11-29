/**
 * Opening a local PDF of the documents folder in a window of the desktop app
 * (Issue #1071 second half, ADR-0040): this app's binding of
 * `@banto/admin-core`'s `openLocalDocument`.
 *
 * The text rule of the path and the "browser = unavailable" answer are
 * admin-core's `localDocument.ts`. This file only hands over what admin-core
 * does not import itself - `isTauri` and `invoke` - and keeps the
 * `@tauri-apps/api` import in `lib/banto` (conventions §10), out of the
 * screens. On the desktop the call reaches the `local_document_open` command
 * in `src-tauri/src/lib.rs`; the gate (folder, links, `.pdf`, `%PDF-`) is
 * `src-tauri/src/local_documents.rs` + `banto-core`'s `local_document`, on
 * every request of the document window.
 *
 * `path` is relative to the folder in the setting `documents.dir` (an
 * absolute path, admin-only, desktop-only). Not set = `not-configured`.
 * See docs/recipes/open-local-pdf.md.
 */
import { invoke } from '@tauri-apps/api/core'; // safe to import outside Tauri (see setup.ts) - only ever CALLED when isTauri()
import {
	checkLocalDocumentPath as checkPath,
	openLocalDocument as openDocument,
	type LocalDocumentCheck,
	type OpenLocalDocumentResult
} from '@banto/admin-core';
import { isTauri } from './environment';

/**
 * Could {@link openLocalDocument} ask for `path`? The text only (relative,
 * no `..`, a `.pdf` name) - not whether the file exists. For deciding whether
 * to draw a button; in a browser also check `isTauri()` (there every open
 * answers `unavailable`).
 */
export function checkLocalDocumentPath(path: unknown): LocalDocumentCheck {
	return checkPath(path);
}

/**
 * Shows the PDF at `path` (relative to the documents folder) in a window of
 * its own. Never throws: `{ ok: false, reason }` says why nothing was opened
 * (`unavailable` in a browser, `not-configured` until the folder is set).
 */
export function openLocalDocument(path: unknown): Promise<OpenLocalDocumentResult> {
	return openDocument(path, { isTauri, invoke });
}
