import { ProviderError } from '@banto/admin-core';
import { beforeEach, describe, expect, it, vi } from 'vitest';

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

import { importBackupFile } from './backupsAdmin';

const info = {
	fileName: 'a.sqlite3',
	sizeBytes: 5,
	createdAt: '2026-01-01 00:00:00',
	attachmentCount: 0
};

beforeEach(() => {
	setupMock.mode = 'tauri';
	invokeMock.mockReset();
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
		invokeMock.mockRejectedValue({ kind: 'validation', fieldErrors: [] });
		await expect(importBackupFile(new File(['x'], 'a.sqlite3'))).rejects.toBeInstanceOf(
			ProviderError
		);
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
