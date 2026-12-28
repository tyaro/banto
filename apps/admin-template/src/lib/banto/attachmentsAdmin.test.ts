import { initBanto, type CredentialRevision, type DataProvider } from '@banto/admin-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

/**
 * #714 F2: `uploadAttachment`'s `canSend` is asked AFTER the file's bytes were
 * read and right before the request leaves (`XMLHttpRequest.send` on the REST path, `invoke`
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
import { networkErrorMessage } from './clientText';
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

/** What the REST upload sends through. `answer` settles it; `sendMock` counts the requests. */
class FakeXhr {
	static last: FakeXhr;
	upload: {
		onprogress?: (event: { loaded: number }) => void;
		onload?: () => void;
	} = {};
	method = '';
	url = '';
	headers: Record<string, string> = {};
	status = 0;
	statusText = '';
	responseText = '';
	onload?: () => void;
	onerror?: () => void;
	onabort?: () => void;
	ontimeout?: () => void;
	open(method: string, url: string): void {
		this.method = method;
		this.url = url;
	}
	setRequestHeader(name: string, value: string): void {
		this.headers[name] = value;
	}
	send(body: ArrayBuffer): void {
		FakeXhr.last = this;
		sendMock(this, body);
	}
	answer(status: number, text: string): void {
		this.status = status;
		this.responseText = text;
		this.onload?.();
	}
}

let sendMock: ReturnType<typeof vi.fn<(xhr: FakeXhr, body: ArrayBuffer) => void>>;

/** The server answers every upload with this. */
function serverAnswers(status: number, text: string): void {
	sendMock.mockImplementation((xhr) => queueMicrotask(() => xhr.answer(status, text)));
}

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
	sendMock = vi.fn();
	serverAnswers(200, JSON.stringify(meta));
	vi.stubGlobal('XMLHttpRequest', FakeXhr);
	invokeMock.mockReset();
	invokeMock.mockResolvedValue(meta);
});

afterEach(() => {
	vi.unstubAllGlobals();
	setupMock.mode = 'server';
});

describe.each(['server', 'tauri'] as const)('uploadAttachment canSend (%s)', (mode) => {
	const sent = (): number =>
		mode === 'tauri' ? invokeMock.mock.calls.length : sendMock.mock.calls.length;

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

	it('sends in the same synchronous stretch as the check', async () => {
		let later = false;
		let lateAtSend: boolean | undefined;
		const record = () => (lateAtSend = later);
		sendMock.mockImplementation((xhr) => {
			record();
			queueMicrotask(() => xhr.answer(200, JSON.stringify(meta)));
		});
		invokeMock.mockImplementation(async () => {
			record();
			return meta;
		});
		await uploadAttachment('items', '7', new File(['x'], 'a.txt'), {
			canSend: () => {
				queueMicrotask(() => (later = true));
				return true;
			}
		});
		expect(lateAtSend).toBe(false);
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
		expect(sendMock).not.toHaveBeenCalled();
		await uploadAttachment('items', '1', file(MAX_ATTACHMENT_BYTES));
		expect(sendMock).toHaveBeenCalledTimes(1);
	});

	it.each(['server', 'tauri'] as const)('shows the reason of the server (%s)', async (mode) => {
		setupMock.mode = mode;
		serverAnswers(422, JSON.stringify(refusal));
		invokeMock.mockRejectedValue(refusal);
		await expect(uploadAttachment('items', '1', file(1))).rejects.toThrow('理由');
	});
});

describe('uploadAttachment: the REST request (#1355)', () => {
	const send = (onProgress?: (sent: number, total: number) => void) =>
		uploadAttachment('items', '7', new File(['hello'], 'a b.txt'), { onProgress });

	it('posts the bytes with the headers and the query', async () => {
		await expect(send()).resolves.toEqual(meta);
		const [xhr, body] = sendMock.mock.calls[0];
		expect([xhr.method, xhr.url]).toEqual([
			'POST',
			'/api/attachments?resource=items&resourceId=7&fileName=a+b.txt'
		]);
		expect(xhr.headers).toEqual({
			'X-Banto-Client': 'banto',
			'Content-Type': 'application/octet-stream'
		});
		expect(body.byteLength).toBe(5);
	});

	it('reports how much was sent, up to all of it', async () => {
		sendMock.mockImplementation((xhr) =>
			queueMicrotask(() => {
				xhr.upload.onprogress?.({ loaded: 2 });
				xhr.upload.onload?.();
				xhr.answer(200, JSON.stringify(meta));
			})
		);
		const seen: [number, number][] = [];
		await send((sent, total) => seen.push([sent, total]));
		expect(seen).toEqual([
			[2, 5],
			[5, 5]
		]);
	});

	it('is not broken by a progress callback that throws', async () => {
		sendMock.mockImplementation((xhr) =>
			queueMicrotask(() => {
				expect(() => xhr.upload.onprogress?.({ loaded: 2 })).not.toThrow();
				xhr.answer(200, JSON.stringify(meta));
			})
		);
		await expect(
			send(() => {
				throw new Error('boom');
			})
		).resolves.toEqual(meta);
	});

	it.each(['onerror', 'onabort', 'ontimeout'] as const)(
		'says the server was not reached (%s)',
		async (event) => {
			sendMock.mockImplementation((xhr) => queueMicrotask(() => xhr[event]?.()));
			await expect(send()).rejects.toMatchObject({
				body: { message: networkErrorMessage() }
			});
		}
	);

	it.each([
		[500, ''],
		[502, '<html>']
	])('names the status of an answer without an error body (%i)', async (status, text) => {
		serverAnswers(status, text);
		await expect(send()).rejects.toThrow(String(status));
	});

	it('rejects, not waits for ever, on a 200 with broken JSON', async () => {
		serverAnswers(200, '{"id":');
		await expect(send()).rejects.toThrow(SyntaxError);
	});

	it('never reports from the desktop build', async () => {
		setupMock.mode = 'tauri';
		const onProgress = vi.fn();
		await send(onProgress);
		expect(onProgress).not.toHaveBeenCalled();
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
