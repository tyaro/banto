/**
 * The settings screen's field for the documents folder (Issue #1071 second
 * half, ADR-0040): this app's binding of the `documents_dir_get` /
 * `documents_dir_set` Tauri commands (`src-tauri/src/documents_setting.rs`,
 * admin only). The folder is the setting `documents.dir`, the one
 * `openLocalDocument` opens PDFs from.
 *
 * Desktop only: there is no REST route that writes `settings`, so a LAN
 * browser has nothing to call (`canEditDocumentsDir` is false there and in
 * the plain-browser demo). The `@tauri-apps/api` import stays in `lib/banto`
 * (conventions §10), out of the screen.
 *
 * `setDocumentsDir` answers instead of throwing when the folder is refused:
 * `{ result: 'not-absolute' | 'root-unavailable' }` (the text per code is the
 * screen's). Everything else (no admin session, a failed write) rejects with
 * a `ProviderError`, like the other Tauri calls.
 */
import { invoke } from '@tauri-apps/api/core';
import { isProviderError, ProviderError, type ErrorBody } from '@banto/admin-core';
import { isTauri } from './environment';

/** The refusal codes of `documents_dir_set` (`documents_setting.rs`). */
export type DocumentsDirRefusal = 'not-absolute' | 'root-unavailable';

export type SetDocumentsDirResult =
	{ result: 'saved'; dir: string } | { result: DocumentsDirRefusal; dir: '' };

const ERROR_KINDS = new Set<ErrorBody['kind']>([
	'not_found',
	'validation',
	'bad_request',
	'unauthorized',
	'forbidden',
	'conflict',
	'storage',
	'other'
]);

function isErrorBody(value: unknown): value is ErrorBody {
	if (!value || typeof value !== 'object') return false;
	const kind = (value as { kind?: unknown }).kind;
	return typeof kind === 'string' && ERROR_KINDS.has(kind as ErrorBody['kind']);
}

function toProviderError(error: unknown): ProviderError {
	if (isProviderError(error)) return error;
	if (isErrorBody(error)) return new ProviderError(error);
	const message = error instanceof Error ? error.message : String(error);
	return new ProviderError({ kind: 'other', message });
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
	try {
		return await invoke<T>(command, args);
	} catch (error) {
		throw toProviderError(error);
	}
}

/** Can this environment change the documents folder? Only the desktop app can. */
export function canEditDocumentsDir(): boolean {
	return isTauri();
}

/** The stored folder ("" = the feature is off). */
export function getDocumentsDir(): Promise<string> {
	return call<string>('documents_dir_get');
}

/**
 * Stores the folder after the desktop app has checked that it is an absolute
 * path to an existing folder. A blank value turns the feature off.
 */
export function setDocumentsDir(dir: string): Promise<SetDocumentsDirResult> {
	return call<SetDocumentsDirResult>('documents_dir_set', { dir });
}
