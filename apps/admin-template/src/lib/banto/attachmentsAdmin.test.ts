import { initBanto, type CredentialRevision, type DataProvider } from '@banto/admin-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

/**
 * #714 F2: `uploadAttachment`'s `canSend` is asked AFTER the file's bytes were
 * read and right before the request leaves (`fetch` on the REST path, `invoke`
 * on the Tauri path). A session that changes while the bytes are being read
 * therefore sends nothing - the file never goes out with the next session's
 * credentials.
 */
const setupMock = vi.hoisted(() => ({ mode: 'server' as 'demo' | 'server' | 'tauri' }));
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

import * as m from '#lib/paraglide/messages.js';
import {
	getAttachmentBlob,
	MAX_ATTACHMENT_BYTES,
	uploadAttachment,
	uploadRefusedMessage
} from './attachmentsAdmin';

const meta = { id: 1, fileName: 'a.txt' };

/** A file whose bytes arrive only when `release()` is called. */
function slowFile(): { file: File; release: () => void; reading: Promise<void> } {
	const file = new File(['hello'], 'a.txt', { type: 'text/plain' });
	let release = (): void => {};
	let started = (): void => {};
	const reading = new Promise<void>((resolve) => (started = resolve));
	const gate = new Promise<void>((resolve) => (release = resolve));
	const read = file.arrayBuffer.bind(file);
	file.arrayBuffer = async () => {
		started();
		await gate;
		return read();
	};
	return { file, release, reading };
}

let fetchMock: ReturnType<typeof vi.fn>;

beforeEach(() => {
	initBanto({
		dataProvider: {} as DataProvider,
		authProvider: {
			login: async () => ({ success: true }),
			logout: async () => {},
			resolve: async () => ({
				status: 'none',
				checked: '0.0' as CredentialRevision,
				current: '0.0' as CredentialRevision
			}),
			credentialRevision: () => '0.0' as CredentialRevision,
			onCredentialChanged: () => () => {}
		},
		resources: []
	});
	fetchMock = vi.fn(async () => new Response(JSON.stringify(meta), { status: 200 }));
	vi.stubGlobal('fetch', fetchMock);
	invokeMock.mockReset();
	invokeMock.mockResolvedValue(meta);
});

afterEach(() => {
	vi.unstubAllGlobals();
	setupMock.mode = 'server';
});

describe.each(['server', 'tauri'] as const)('uploadAttachment canSend (%s)', (mode) => {
	const sent = (): number =>
		mode === 'tauri' ? invokeMock.mock.calls.length : fetchMock.mock.calls.length;

	beforeEach(() => {
		setupMock.mode = mode;
	});

	it('sends when the session is still live after the bytes were read', async () => {
		const canSend = vi.fn(() => true);
		await expect(
			uploadAttachment('items', '7', new File(['x'], 'a.txt'), { canSend })
		).resolves.toEqual(meta);
		expect(canSend).toHaveBeenCalled();
		expect(sent()).toBe(1);
	});

	it('sends without options (the attachments panel)', async () => {
		await expect(uploadAttachment('items', '7', new File(['x'], 'a.txt'))).resolves.toEqual(meta);
		expect(sent()).toBe(1);
	});

	it('refuses, sending nothing, when the session changed while the bytes were read', async () => {
		let live = true;
		const { file, release, reading } = slowFile();
		const upload = uploadAttachment('items', '7', file, { canSend: () => live });
		await reading;
		// Logout / another login while the file is still being read.
		live = false;
		release();
		await expect(upload).rejects.toMatchObject({ body: { message: uploadRefusedMessage() } });
		expect(sent()).toBe(0);
	});

	it('asks only after the bytes were read (not before)', async () => {
		const canSend = vi.fn(() => true);
		const { file, release, reading } = slowFile();
		const upload = uploadAttachment('items', '7', file, { canSend });
		await reading;
		expect(canSend).not.toHaveBeenCalled();
		release();
		await upload;
		expect(canSend).toHaveBeenCalledTimes(1);
		expect(sent()).toBe(1);
	});
});

describe('uploadAttachment: why a file was refused (#1355)', () => {
	const file = (size: number) => {
		const made = new File(['x'], 'a.txt');
		Object.defineProperty(made, 'size', { value: size });
		return made;
	};
	const refusal = { kind: 'validation', field_errors: [{ field: 'file', message: '理由' }] };

	it('sends nothing for an empty or a too large file, and says so', async () => {
		await expect(uploadAttachment('items', '1', file(0))).rejects.toThrow(
			m['attachments.emptyFile']()
		);
		await expect(uploadAttachment('items', '1', file(MAX_ATTACHMENT_BYTES + 1))).rejects.toThrow(
			'25 MB'
		);
		expect(fetchMock).not.toHaveBeenCalled();
		await uploadAttachment('items', '1', file(MAX_ATTACHMENT_BYTES));
		expect(fetchMock).toHaveBeenCalledTimes(1);
	});

	it.each(['server', 'tauri'] as const)('shows the reason of the server (%s)', async (mode) => {
		setupMock.mode = mode;
		fetchMock.mockResolvedValue(new Response(JSON.stringify(refusal), { status: 422 }));
		invokeMock.mockRejectedValue(refusal);
		await expect(uploadAttachment('items', '1', file(1))).rejects.toThrow('理由');
	});
});

describe('getAttachmentBlob', () => {
	it('returns the body typed with the meta MIME (tauri)', async () => {
		setupMock.mode = 'tauri';
		invokeMock.mockResolvedValue(new TextEncoder().encode('%PDF-1.7').buffer);
		const blob = await getAttachmentBlob({ id: 1, mime: 'application/pdf' } as never);
		expect(blob.type).toBe('application/pdf');
		expect(blob.size).toBe(8);
	});

	it('is refused in demo mode', async () => {
		setupMock.mode = 'demo';
		await expect(
			getAttachmentBlob({ id: 1, mime: 'application/pdf' } as never)
		).rejects.toBeDefined();
	});
});
