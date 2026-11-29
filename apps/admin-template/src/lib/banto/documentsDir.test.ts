/**
 * The settings screen's documents folder (Issue #1071 second half,
 * ADR-0040): this app's binding of `documents_dir_get` / `documents_dir_set`.
 * The checks themselves (absolute, an existing folder, admin only, audit)
 * are Rust's - `src-tauri/src/tests/documents_setting.rs`.
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { ProviderError } from '@banto/admin-core';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const tauri = vi.hoisted(() => ({
	isTauri: true,
	invoke: vi.fn(async (_command: string, _args?: unknown): Promise<unknown> => '')
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauri.invoke }));
vi.mock('./environment', () => ({ isTauri: () => tauri.isTauri }));

import { canEditDocumentsDir, getDocumentsDir, setDocumentsDir } from './documentsDir';

beforeEach(() => {
	tauri.isTauri = true;
	tauri.invoke.mockReset();
});

describe('documentsDir', () => {
	it('can be edited in the desktop app only', () => {
		expect(canEditDocumentsDir()).toBe(true);
		tauri.isTauri = false;
		expect(canEditDocumentsDir()).toBe(false);
	});

	it('reads the stored folder through documents_dir_get', async () => {
		tauri.invoke.mockResolvedValue('D:/docs');
		await expect(getDocumentsDir()).resolves.toBe('D:/docs');
		expect(tauri.invoke).toHaveBeenCalledWith('documents_dir_get', undefined);
	});

	it('hands the text to documents_dir_set as it is typed (the check is Rust)', async () => {
		tauri.invoke.mockResolvedValue({ result: 'saved', dir: 'D:/docs' });
		await expect(setDocumentsDir('  D:/docs ')).resolves.toEqual({
			result: 'saved',
			dir: 'D:/docs'
		});
		expect(tauri.invoke).toHaveBeenCalledWith('documents_dir_set', { dir: '  D:/docs ' });
	});

	it('answers a refusal instead of throwing', async () => {
		tauri.invoke.mockResolvedValue({ result: 'root-unavailable', dir: '' });
		await expect(setDocumentsDir('D:/no-such')).resolves.toEqual({
			result: 'root-unavailable',
			dir: ''
		});
	});

	it('rejects with a ProviderError that keeps the Rust error body', async () => {
		const body = { kind: 'forbidden' };
		tauri.invoke.mockRejectedValue(body);
		const request = setDocumentsDir('D:/docs');
		await expect(request).rejects.toBeInstanceOf(ProviderError);
		await expect(request).rejects.toMatchObject({ body });
		tauri.invoke.mockRejectedValue(new Error('boom'));
		await expect(getDocumentsDir()).rejects.toMatchObject({ body: { kind: 'other' } });
	});
});

describe('src-tauri: the commands', () => {
	const read = (path: string) =>
		readFileSync(fileURLToPath(new URL(`../../../src-tauri/${path}`, import.meta.url)), 'utf8');

	it('registers both commands and gates them on the administrator', () => {
		const lib = read('src/lib.rs');
		const handler = lib.slice(lib.indexOf('generate_handler!['));
		expect(handler).toContain('documents_dir_get,');
		expect(handler).toContain('documents_dir_set,');
		const rust = read('src/documents_setting.rs');
		expect(rust.match(/require_role\(state, Role::Admin, RESOURCE\)/g)).toHaveLength(2);
		// Writes the same key `local_documents` reads.
		expect(rust).toContain('DOCUMENTS_DIR_KEY');
	});
});
