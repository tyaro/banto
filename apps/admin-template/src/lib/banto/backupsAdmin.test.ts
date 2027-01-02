import { ProviderError } from '@banto/admin-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

/** Issue #1169: `importBackupFile` is the desktop's way to bring in a backup file. */
const setupMock = vi.hoisted(() => ({ mode: 'tauri' as 'demo' | 'server' | 'tauri' }));
const invokeMock = vi.hoisted(() => vi.fn());

vi.mock('#lib/banto/setup.js', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setupMock.mode
}));
vi.mock('./setup', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setupMock.mode
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }));

vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	getAuthProvider: () => ({ getToken: () => 'session' })
}));

import {
	createPostgresBackup,
	deleteBackup,
	deletePostgresBackup,
	getPostgresBackups,
	importBackupFile,
	isTooLargeToImport,
	MAX_BACKUP_IMPORT_BYTES
} from './backupsAdmin';

const info = {
	fileName: 'a.sqlite3',
	sizeBytes: 5,
	createdAt: '2026-01-01 00:00:00',
	attachmentCount: 0,
	version: '1-2'
};

beforeEach(() => {
	setupMock.mode = 'tauri';
	invokeMock.mockReset();
});

describe('PostgreSQL backups', () => {
	afterEach(() => vi.unstubAllGlobals());
	const operation = { id: 'run', phase: 'preparing' };
	const status = {
		available: true,
		historyUnavailable: false,
		operation,
		history: [],
		partialCount: 0
	};

	it('uses the authenticated REST endpoints without sending paths or a body', async () => {
		setupMock.mode = 'server';
		const fetchMock = vi
			.fn()
			.mockResolvedValueOnce(Response.json(operation, { status: 202 }))
			.mockResolvedValueOnce(Response.json(status));
		vi.stubGlobal('fetch', fetchMock);
		await expect(createPostgresBackup()).resolves.toEqual(operation);
		await expect(getPostgresBackups()).resolves.toEqual(status);
		const headers = { Authorization: 'Bearer session', 'X-Banto-Client': 'banto' };
		expect(fetchMock.mock.calls).toEqual(
			['POST', 'GET'].map((method) => [
				'/api/postgres-backups',
				{ method, headers, body: undefined }
			])
		);
	});

	it('uses the corresponding desktop commands', async () => {
		invokeMock.mockResolvedValueOnce(operation).mockResolvedValueOnce(status);
		await expect(createPostgresBackup()).resolves.toEqual(operation);
		await expect(getPostgresBackups()).resolves.toEqual(status);
		expect(invokeMock.mock.calls.map(([name]) => name)).toEqual([
			'postgres_backups_create',
			'postgres_backups_list'
		]);
	});

	it.each(['server', 'tauri'] as const)('preserves access denials on %s', async (mode) => {
		setupMock.mode = mode;
		const denied = { kind: 'forbidden' };
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => Response.json(denied, { status: 403 }))
		);
		invokeMock.mockRejectedValue(denied);
		await expect(createPostgresBackup()).rejects.toMatchObject({ body: denied });
		await expect(getPostgresBackups()).rejects.toMatchObject({ body: denied });
	});

	it('rejects demo without contacting a backend', async () => {
		setupMock.mode = 'demo';
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		await expect(createPostgresBackup()).rejects.toBeInstanceOf(ProviderError);
		await expect(getPostgresBackups()).rejects.toBeInstanceOf(ProviderError);
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invokeMock).not.toHaveBeenCalled();
	});
});

describe('importBackupFile', () => {
	it('sends the raw bytes with the percent-encoded file name (tauri)', async () => {
		invokeMock.mockResolvedValue(info);
		const file = new File(['hello'], 'バックアップ 1.sqlite3');

		await expect(importBackupFile(file)).resolves.toEqual(info);

		expect(invokeMock).toHaveBeenCalledTimes(1);
		const [cmd, body, options] = invokeMock.mock.calls[0];
		expect(cmd).toBe('backups_import');
		expect(body).toBeInstanceOf(Uint8Array);
		expect(new TextDecoder().decode(body)).toBe('hello');
		expect(options).toEqual({
			headers: { 'x-banto-file-name': encodeURIComponent('バックアップ 1.sqlite3') }
		});
	});

	it('turns a failure of the command into a ProviderError', async () => {
		invokeMock.mockRejectedValue({ kind: 'validation', field_errors: [] });
		await expect(importBackupFile(new File(['x'], 'a.sqlite3'))).rejects.toBeInstanceOf(
			ProviderError
		);
	});

	it('refuses a file over the size limit before reading it', async () => {
		const file = new File(['x'], 'big.sqlite3');
		Object.defineProperty(file, 'size', { value: MAX_BACKUP_IMPORT_BYTES + 1 });
		const read = vi.spyOn(file, 'arrayBuffer');

		expect(isTooLargeToImport(file)).toBe(true);
		const err = await importBackupFile(file).catch((e: unknown) => e);
		expect(err).toBeInstanceOf(ProviderError);
		expect((err as ProviderError).body.kind).toBe('validation');
		expect(read).not.toHaveBeenCalled();
		expect(invokeMock).not.toHaveBeenCalled();
	});

	it('takes a file exactly at the size limit', async () => {
		invokeMock.mockResolvedValue(info);
		const file = new File(['x'], 'edge.sqlite3');
		Object.defineProperty(file, 'size', { value: MAX_BACKUP_IMPORT_BYTES });

		expect(isTooLargeToImport(file)).toBe(false);
		await expect(importBackupFile(file)).resolves.toEqual(info);
	});

	it('is for the desktop only', async () => {
		setupMock.mode = 'server';
		await expect(importBackupFile(new File(['x'], 'a.sqlite3'))).rejects.toBeInstanceOf(
			ProviderError
		);
		expect(invokeMock).not.toHaveBeenCalled();
	});

	it('is refused in demo mode', async () => {
		setupMock.mode = 'demo';
		await expect(importBackupFile(new File(['x'], 'a.sqlite3'))).rejects.toBeInstanceOf(
			ProviderError
		);
		expect(invokeMock).not.toHaveBeenCalled();
	});
});

describe('deleting a backup', () => {
	afterEach(() => vi.unstubAllGlobals());

	it('sends DELETE to the REST endpoints', async () => {
		setupMock.mode = 'server';
		const fetchMock = vi
			.fn()
			.mockImplementation(() => Promise.resolve(new Response(null, { status: 204 })));
		vi.stubGlobal('fetch', fetchMock);
		await deleteBackup({ fileName: 'a b.sqlite3', version: '1-2' });
		await deletePostgresBackup('run');
		const headers = { Authorization: 'Bearer session', 'X-Banto-Client': 'banto' };
		expect(fetchMock.mock.calls).toEqual(
			['/api/backups/a%20b.sqlite3?version=1-2', '/api/postgres-backups/run'].map((path) => [
				path,
				{ method: 'DELETE', headers, body: undefined }
			])
		);
	});

	it('uses the corresponding desktop commands', async () => {
		invokeMock.mockResolvedValue(undefined);
		await deleteBackup({ fileName: 'a.sqlite3', version: '1-2' });
		await deletePostgresBackup('run');
		expect(invokeMock.mock.calls).toEqual([
			['backups_delete', { fileName: 'a.sqlite3', version: '1-2' }],
			['postgres_backups_delete', { id: 'run' }]
		]);
	});

	it('is unavailable in demo mode', async () => {
		setupMock.mode = 'demo';
		await expect(deleteBackup({ fileName: 'a.sqlite3', version: '1-2' })).rejects.toBeInstanceOf(
			ProviderError
		);
		await expect(deletePostgresBackup('run')).rejects.toBeInstanceOf(ProviderError);
		expect(invokeMock).not.toHaveBeenCalled();
	});
});
