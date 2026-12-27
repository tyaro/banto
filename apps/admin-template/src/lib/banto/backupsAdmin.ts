/**
 * Client for the `admin`-only SQLite backup/restore API (spec M17,
 * `docs/roadmap.md`). Same Tauri/REST split as `usersAdmin.ts`/
 * `auditLogAdmin.ts`: the Tauri webview calls `invoke()` directly (the
 * `backups_*` commands, `apps/admin-template/src-tauri/src/lib.rs`), a LAN
 * browser client served by the embedded server calls `fetch()` against
 * `/api/backups/*` (`apps/admin-template/core/src/rest.rs`), reusing the
 * same bearer-token/CSRF-header mechanism `@banto/admin-core`'s
 * `createHttpDataProvider`/`createHttpAuthProvider` use.
 *
 * Deliberately NOT built on `@banto/admin-core`'s generic
 * `DataProvider`/`getDataProvider()` - same reasoning as `usersAdmin.ts`:
 * this is a small, dedicated surface with its own Tauri command names and
 * REST shapes (one of which is a raw-bytes file download/upload, not JSON),
 * not a `{resource}_list`-shaped CRUD resource.
 *
 * Two operations are mode-restricted, not just mode-branched (spec M17's UI
 * bullet "LAN時のみ「ファイルからリストア」" plus this app's own design
 * call for downloads - see each function's doc comment):
 * - `downloadBackup` only works in REST/LAN mode. In Tauri there is no
 *   browser download mechanism to speak of - the desktop equivalent is
 *   `openBackupsFolder` (Windows Explorer on the real `backups/` dir), so
 *   this rejects with a message pointing the caller at that button instead.
 * - `uploadAndStageRestore` only works in REST/LAN mode (spec: "アップロード
 *   or 一覧から選択": the LAN browser picks a local file and uploads it over
 *   HTTP, which reserves the restore directly). Tauri restores are staged
 *   from the existing `backups/` list via `stageRestoreFromBackup`; a file
 *   from anywhere gets into that list with `importBackupFile` (Tauri only,
 *   issue #1169 - the desktop's pair of the LAN upload).
 *
 * Plain `vite dev`/`vite preview` (spec §11.1's third environment, no Rust
 * backend at all): there is no database file to back up, so every export
 * here throws/rejects with a `ProviderError` carrying `demoModeMessage()`,
 * mirroring `usersAdmin.ts`'s `isUsersAdminAvailable()`/`demoModeError()`.
 */
import { invoke } from '@tauri-apps/api/core';
import { getAuthProvider, isProviderError, ProviderError, type ErrorBody } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';
import { demoModeMessage, desktopOnlyMessage, networkErrorMessage } from './clientText';
import { CSRF_HEADER, getBantoMode } from './setup';

/** Mirrors `admin_template_core::backup::BackupInfo` (camelCase on the wire). */
export interface BackupInfo {
	fileName: string;
	sizeBytes: number;
	createdAt: string;
	/**
	 * How many attachment files the backup holds (Issue #1162). `null`: none at
	 * all (a backup made before attachments were included) - restoring it
	 * leaves the attachment files as they are. `0`: a complete backup of a
	 * database without attachments.
	 */
	attachmentCount: number | null;
	/** Which file the name stands for; {@link deleteBackup} sends it back. Opaque. */
	version: string;
}

/** Mirrors `admin_template_core::backup::PendingRestoreInfo` (camelCase on the wire). */
export interface PendingRestoreInfo {
	sizeBytes: number;
	stagedAt: string;
	/** Same meaning as {@link BackupInfo.attachmentCount}. */
	attachmentCount: number | null;
}

/** Mirrors the Tauri `backups_open_folder` command's `OpenFolderResult` (`src-tauri/src/lib.rs`). */
export interface OpenFolderResult {
	opened: boolean;
	path: string;
}

function demoModeError(): ProviderError {
	return new ProviderError({ kind: 'other', message: demoModeMessage() });
}

/** Is this environment backed by a real backup/restore service (Tauri or the embedded server)? False in plain-browser demo mode. */
export function isBackupsAvailable(): boolean {
	return getBantoMode() !== 'demo';
}

const ERROR_KINDS = new Set([
	'not_found',
	'validation',
	'bad_request',
	'unauthorized',
	'forbidden',
	'conflict',
	'storage',
	'other'
]);

/** Same type guard as providers/tauri.ts / providers/http.ts / usersAdmin.ts (spec §10/§11.1). */
function isErrorBody(value: unknown): value is ErrorBody {
	if (typeof value !== 'object' || value === null) return false;
	const kind = (value as { kind?: unknown }).kind;
	return typeof kind === 'string' && ERROR_KINDS.has(kind);
}

function toProviderError(err: unknown): ProviderError {
	if (isProviderError(err)) return err;
	if (isErrorBody(err)) return new ProviderError(err);
	const message = err instanceof Error ? err.message : String(err);
	return new ProviderError({ kind: 'other', message });
}

async function invokeCommand<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
	try {
		return (await invoke(cmd, args)) as T;
	} catch (err) {
		throw toProviderError(err);
	}
}

/** Same token lookup as usersAdmin.ts/auditLogAdmin.ts - see those files' doc comments. */
function currentToken(): string | null {
	const auth = getAuthProvider() as { getToken?: () => string | null };
	return auth.getToken ? auth.getToken() : null;
}

function authHeaders(extra?: Record<string, string>): Record<string, string> {
	const headers: Record<string, string> = { ...CSRF_HEADER, ...extra };
	const token = currentToken();
	if (token) headers.Authorization = `Bearer ${token}`;
	return headers;
}

/** Parse a non-2xx REST response body into a `ProviderError`, same shape-guessing as usersAdmin.ts/auditLogAdmin.ts. */
async function errorFromResponse(response: Response): Promise<ProviderError> {
	let body: unknown;
	try {
		body = await response.json();
	} catch {
		return new ProviderError({
			kind: 'other',
			message: `${response.status} ${response.statusText}`
		});
	}
	if (isErrorBody(body)) return new ProviderError(body);
	return new ProviderError({ kind: 'other', message: `${response.status} ${response.statusText}` });
}

interface HttpInit {
	method: string;
	body?: unknown;
	expectNoContent?: boolean;
}

async function httpRequest<T>(path: string, init: HttpInit): Promise<T> {
	const hasBody = init.body !== undefined;
	const headers = authHeaders(hasBody ? { 'Content-Type': 'application/json' } : undefined);

	let response: Response;
	try {
		response = await fetch(path, {
			method: init.method,
			headers,
			body: hasBody ? JSON.stringify(init.body) : undefined
		});
	} catch {
		throw new ProviderError({ kind: 'other', message: networkErrorMessage() });
	}

	if (!response.ok) throw await errorFromResponse(response);
	if (init.expectNoContent) return undefined as T;
	return (await response.json()) as T;
}

/** The backup settings. */
export interface BackupSettings {
	/** How many backups to keep (Issue #1331); `null` = unlimited. */
	keepCount: number | null;
	/** Tell the admins once the last backup is this many days old (Issue #1356); `0` = never. */
	reminderDays: number;
}

/** `admin`-only. */
export async function getBackupConfig(): Promise<BackupSettings> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') return invokeCommand<BackupSettings>('backups_config_get');
	return httpRequest<BackupSettings>('/api/backups/config', { method: 'GET' });
}

/**
 * `admin`-only. Changes the values it names (`keepCount` `0` = unlimited) and
 * leaves the others as they are stored; answers all of them. Name only what
 * the user changed: another value may be out of date on this screen. Saving
 * deletes nothing; the next backup created does.
 */
export async function setBackupConfig(
	config: Partial<Record<keyof BackupSettings, number>>
): Promise<BackupSettings> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') {
		return invokeCommand<BackupSettings>('backups_config_set', { config });
	}
	return httpRequest<BackupSettings>('/api/backups/config', { method: 'PUT', body: config });
}

/** The age of the last backup (Issue #1356), counted by the server. */
export interface BackupStatus {
	/** `false` on PostgreSQL without a configured backup. */
	available: boolean;
	/** The history could not be read: there may or may not be backups. */
	historyUnavailable: boolean;
	/** UTC, as `BackupInfo.createdAt`; `null` when there is none. */
	lastBackupAt: string | null;
	elapsedDays: number | null;
	reminderDays: number;
	/** Should the admins be told? */
	due: boolean;
}

/** `admin`-only. */
export async function getBackupStatus(): Promise<BackupStatus> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') return invokeCommand<BackupStatus>('backups_status');
	return httpRequest<BackupStatus>('/api/backups/status', { method: 'GET' });
}

export interface PostgresOperation {
	id: string;
	phase:
		| 'preparing'
		| 'dumping'
		| 'attachments'
		| 'checking'
		| 'completed'
		| 'failed'
		| 'interrupted'
		| 'auditUnconfirmed';
}

export interface PostgresBackupStatus {
	available: boolean;
	historyUnavailable: boolean;
	operation: PostgresOperation | null;
	history: {
		id: string;
		finishedUtc: string;
		attachmentCount: number | null;
		payloadBytes: number;
	}[];
	partialCount: number;
}

export async function getPostgresBackups(): Promise<PostgresBackupStatus> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri')
		return invokeCommand<PostgresBackupStatus>('postgres_backups_list');
	return httpRequest<PostgresBackupStatus>('/api/postgres-backups', { method: 'GET' });
}

/** Acceptance only. Completion must be checked against the server's history. */
export async function createPostgresBackup(): Promise<PostgresOperation> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri')
		return invokeCommand<PostgresOperation>('postgres_backups_create');
	return httpRequest<PostgresOperation>('/api/postgres-backups', { method: 'POST' });
}

/** `admin`-only: delete one PostgreSQL backup set, by the id in the history. Cannot be undone. */
export async function deletePostgresBackup(id: string): Promise<void> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') {
		await invokeCommand<void>('postgres_backups_delete', { id });
		return;
	}
	await httpRequest<void>(`/api/postgres-backups/${encodeURIComponent(id)}`, {
		method: 'DELETE',
		expectNoContent: true
	});
}

/**
 * `admin`-only: delete one backup listed by `listBackups()`. Cannot be undone.
 * Rejects with `conflict` when the name stands for another file by now.
 */
export async function deleteBackup({
	fileName,
	version
}: Pick<BackupInfo, 'fileName' | 'version'>): Promise<void> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') {
		await invokeCommand<void>('backups_delete', { fileName, version });
		return;
	}
	const query = new URLSearchParams({ version });
	await httpRequest<void>(`/api/backups/${encodeURIComponent(fileName)}?${query.toString()}`, {
		method: 'DELETE',
		expectNoContent: true
	});
}

/** `admin`-only: create a new backup (`VACUUM INTO`). */
export async function createBackup(): Promise<BackupInfo> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') return invokeCommand<BackupInfo>('backups_create');
	return httpRequest<BackupInfo>('/api/backups', { method: 'POST' });
}

/** `admin`-only: list existing backups, newest first. */
export async function listBackups(): Promise<BackupInfo[]> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') return invokeCommand<BackupInfo[]>('backups_list');
	return httpRequest<BackupInfo[]>('/api/backups', { method: 'GET' });
}

/**
 * `admin`-only, REST/LAN mode only (spec M17: "LANブラウザ向けダウンロード
 * （REST）。デスクトップはフォルダを開く"): fetch the raw bytes of
 * `fileName` and save them via a temporary `Blob` object URL, same download
 * pattern as `routes/(app)/items/+page.svelte`'s `downloadTextFile`. In
 * Tauri mode this rejects with a message directing the caller to
 * `openBackupsFolder` instead - there is no browser download mechanism
 * inside the webview.
 */
export async function downloadBackup(fileName: string): Promise<void> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') {
		throw new ProviderError({
			kind: 'other',
			message: m['backup.downloadDesktopUnavailable']()
		});
	}

	let response: Response;
	try {
		response = await fetch(`/api/backups/${encodeURIComponent(fileName)}`, {
			headers: authHeaders()
		});
	} catch {
		throw new ProviderError({ kind: 'other', message: networkErrorMessage() });
	}
	if (!response.ok) throw await errorFromResponse(response);

	const blob = await response.blob();
	const url = URL.createObjectURL(blob);
	try {
		const a = document.createElement('a');
		a.href = url;
		a.download = fileName;
		document.body.appendChild(a);
		a.click();
		document.body.removeChild(a);
	} finally {
		URL.revokeObjectURL(url);
	}
}

/** `admin`-only, Tauri only: open the `backups/` directory in the OS file explorer. */
export async function openBackupsFolder(): Promise<OpenFolderResult> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() !== 'tauri') {
		throw new ProviderError({
			kind: 'other',
			message: desktopOnlyMessage()
		});
	}
	return invokeCommand<OpenFolderResult>('backups_open_folder');
}

/** `admin`-only: stage a restore from an existing backup already listed by `listBackups()`. Applied at next startup (spec M17). */
export async function stageRestoreFromBackup(fileName: string): Promise<void> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') {
		await invokeCommand<void>('backups_stage_restore', { fileName });
		return;
	}
	await httpRequest<void>(`/api/backups/${encodeURIComponent(fileName)}/restore`, {
		method: 'POST',
		expectNoContent: true
	});
}

/**
 * `admin`-only, REST/LAN mode only (spec M17: desktop restores are staged
 * from the existing `backups/` list, not an arbitrary local upload - see
 * `stageRestoreFromBackup`). Uploads `file`'s raw bytes to
 * `POST /api/backups/restore?fileName=`, which stages it the same way as an
 * existing-file restore (integrity + schema validation, applied at next
 * startup).
 */
export async function uploadAndStageRestore(file: File): Promise<void> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() !== 'server') {
		throw new ProviderError({
			kind: 'other',
			message: m['backup.restoreFileLanOnly']()
		});
	}

	const bytes = await file.arrayBuffer();
	const headers = authHeaders({ 'Content-Type': 'application/octet-stream' });
	const query = new URLSearchParams({ fileName: file.name });

	let response: Response;
	try {
		response = await fetch(`/api/backups/restore?${query.toString()}`, {
			method: 'POST',
			headers,
			body: bytes
		});
	} catch {
		throw new ProviderError({ kind: 'other', message: networkErrorMessage() });
	}
	if (!response.ok) throw await errorFromResponse(response);
}

/**
 * The largest backup file `importBackupFile` takes in (256 MiB). The same
 * value as the Rust side's `banto_admin_services::backup::MAX_BACKUP_UPLOAD_BYTES`
 * (which also caps LAN's `POST /api/backups/restore`) - Rust decides, this one
 * only spares reading a file that would be refused anyway. Keep the two equal.
 */
export const MAX_BACKUP_IMPORT_BYTES = 256 * 1024 * 1024;

/** Whether `file` is over `MAX_BACKUP_IMPORT_BYTES` (checked before it is read). */
export function isTooLargeToImport(file: File): boolean {
	return file.size > MAX_BACKUP_IMPORT_BYTES;
}

// The settings screen checks first; this is the fallback for other callers.
function importTooLargeMessage(): string {
	return m['backup.importTooLarge']({ maxMb: MAX_BACKUP_IMPORT_BYTES / (1024 * 1024) });
}

/**
 * `admin`-only, Tauri only (issue #1169): take a backup file chosen anywhere
 * into `backups/` so it shows in the list and can be restored from there. The
 * desktop's pair of `uploadAndStageRestore`; this one does not reserve a
 * restore. The raw bytes go as the invoke body (same shape as
 * `attachmentsAdmin.ts`'s `attachments_upload`), the file name rides in a
 * percent-encoded header. Resolves with the saved backup, whose name may differ
 * from `file.name` (a name that is already taken, or not safe to keep). A file
 * over `MAX_BACKUP_IMPORT_BYTES` is refused before it is read.
 */
export async function importBackupFile(file: File): Promise<BackupInfo> {
	if (!isBackupsAvailable()) throw demoModeError();
	// Before `arrayBuffer()`: the WebView would hold the whole file in memory.
	if (isTooLargeToImport(file)) {
		throw new ProviderError({
			kind: 'validation',
			field_errors: [{ field: 'file', message: importTooLargeMessage() }]
		});
	}
	if (getBantoMode() !== 'tauri') {
		throw new ProviderError({
			kind: 'other',
			message: m['backup.importFileDesktopOnly']()
		});
	}
	const bytes = await file.arrayBuffer();
	try {
		return await invoke<BackupInfo>('backups_import', new Uint8Array(bytes), {
			headers: { 'x-banto-file-name': encodeURIComponent(file.name) }
		});
	} catch (err) {
		throw toProviderError(err);
	}
}

/** `admin`-only: the currently-staged restore, if any. */
export async function getPendingRestore(): Promise<PendingRestoreInfo | null> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri')
		return invokeCommand<PendingRestoreInfo | null>('backups_pending');
	return httpRequest<PendingRestoreInfo | null>('/api/backups/pending-restore', { method: 'GET' });
}

/** `admin`-only: cancel a staged restore. */
export async function cancelPendingRestore(): Promise<void> {
	if (!isBackupsAvailable()) throw demoModeError();
	if (getBantoMode() === 'tauri') {
		await invokeCommand<void>('backups_cancel_restore');
		return;
	}
	await httpRequest<void>('/api/backups/pending-restore', {
		method: 'DELETE',
		expectNoContent: true
	});
}
