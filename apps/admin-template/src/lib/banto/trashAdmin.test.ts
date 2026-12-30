import { beforeEach, describe, expect, it, vi } from 'vitest';
import { isNetworkError } from '@banto/admin-core';
import { restoreFailureOf } from '#lib/resource/undoDelete.js';
import {
	isTrashScreenAvailable,
	listTrash,
	parsePurgeAnswer,
	parseTrashList,
	parseTrashResources,
	purgeTrash,
	readTrashResources
} from './trashAdmin';

const setup = vi.hoisted(() => ({ mode: 'server' as 'server' | 'tauri' | 'demo' }));
const invoke = vi.hoisted(() => vi.fn());
vi.mock('./setup', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setup.mode
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	getAuthProvider: () => ({ getToken: () => 'token' })
}));

beforeEach(() => {
	invoke.mockReset();
	vi.unstubAllGlobals();
});

describe('parseTrashResources (#1361)', () => {
	it('takes { resources: string[] } and nothing else', () => {
		expect(parseTrashResources({ resources: ['items'] })).toEqual(['items']);
		expect(parseTrashResources({ resources: [] })).toEqual([]);
		for (const other of [null, undefined, 'items', ['items'], {}, { resources: 'items' }]) {
			expect(parseTrashResources(other)).toBeNull();
		}
		expect(parseTrashResources({ resources: ['items', 1] })).toBeNull();
	});
});

describe('readTrashResources (#1361)', () => {
	it('over the LAN GETs /api/trash/resources with the token', async () => {
		setup.mode = 'server';
		const fetchMock = vi.fn(async () =>
			Response.json({ resources: ['items'] }, { headers: { 'X-Banto-Trash-Id': '0' } })
		);
		vi.stubGlobal('fetch', fetchMock);
		await expect(readTrashResources()).resolves.toEqual(['items']);
		expect(fetchMock).toHaveBeenCalledWith(
			'/api/trash/resources',
			expect.objectContaining({
				method: 'GET',
				headers: expect.objectContaining({ Authorization: 'Bearer token' })
			})
		);
	});

	it('rejects on an older server (404), a page instead of JSON, and another shape', async () => {
		setup.mode = 'server';
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => new Response('Not Found', { status: 404, statusText: 'Not Found' }))
		);
		await expect(readTrashResources()).rejects.toThrow();
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => new Response('<!doctype html>', { status: 200 }))
		);
		await expect(readTrashResources()).rejects.toThrow();
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => Response.json({ items: true }, { headers: { 'X-Banto-Trash-Id': '0' } }))
		);
		await expect(readTrashResources()).rejects.toThrow();
	});

	// A cross-origin page the header is not exposed to, and a proxy that drops
	// it, look the same from here: the answer arrives without it.
	it('rejects when the page cannot read the trash id header', async () => {
		setup.mode = 'server';
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => Response.json({ resources: ['items'] }))
		);
		await expect(readTrashResources()).rejects.toThrow('header');
	});

	it('on the desktop calls trash_resources', async () => {
		setup.mode = 'tauri';
		invoke.mockResolvedValue({ resources: ['items'] });
		await expect(readTrashResources()).resolves.toEqual(['items']);
		expect(invoke).toHaveBeenCalledWith('trash_resources', undefined);
	});

	it('in the demo answers the resources the InMemory provider keeps a trash for', async () => {
		setup.mode = 'demo';
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		await expect(readTrashResources()).resolves.toEqual(['items']);
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invoke).not.toHaveBeenCalled();
	});
});

const trashRow = {
	id: 3,
	resource: 'items',
	resourceId: '12',
	title: 'x',
	deletedAt: '2026-12-30T00:00:00Z',
	deletedBy: null,
	purgeAfter: null
};
const params = { pagination: { offset: 0, limit: 200 }, sort: [], filters: [] };

describe('parseTrashList / parsePurgeAnswer (#1361)', () => {
	it('takes the server shapes and nothing else', () => {
		expect(parseTrashList({ rows: [trashRow], totalCount: 1 })).toEqual({
			rows: [trashRow],
			totalCount: 1
		});
		for (const other of [
			null,
			{},
			{ rows: [trashRow] },
			{ rows: [trashRow], totalCount: -1 },
			{ rows: [{ ...trashRow, id: '3' }], totalCount: 1 },
			{ rows: [{ ...trashRow, deletedBy: 1 }], totalCount: 1 },
			{ rows: [{ ...trashRow, purgeAfter: undefined }], totalCount: 1 }
		]) {
			expect(parseTrashList(other)).toBeNull();
		}
		expect(parsePurgeAnswer({ purged: 1, attachmentsPending: 0 })).toEqual({
			purged: 1,
			attachmentsPending: 0
		});
		for (const other of [null, {}, { purged: 1 }, { purged: '1', attachmentsPending: 0 }]) {
			expect(parsePurgeAnswer(other)).toBeNull();
		}
	});
});

describe('listTrash / purgeTrash (#1361)', () => {
	it('over the LAN posts the params as the body, and the ids as { trashIds }', async () => {
		setup.mode = 'server';
		const fetchMock = vi.fn(async (path: string) =>
			Response.json(
				path === '/api/trash/list'
					? { rows: [trashRow], totalCount: 1 }
					: { purged: 1, attachmentsPending: 0 }
			)
		);
		vi.stubGlobal('fetch', fetchMock);
		await expect(listTrash(params)).resolves.toMatchObject({ totalCount: 1 });
		await expect(purgeTrash([3])).resolves.toEqual({ purged: 1, attachmentsPending: 0 });
		expect(fetchMock).toHaveBeenNthCalledWith(
			1,
			'/api/trash/list',
			expect.objectContaining({ method: 'POST', body: JSON.stringify(params) })
		);
		expect(fetchMock).toHaveBeenNthCalledWith(
			2,
			'/api/trash/purge',
			expect.objectContaining({ method: 'POST', body: '{"trashIds":[3]}' })
		);
	});

	it('marks a request that never got an answer as a network failure', async () => {
		setup.mode = 'server';
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => {
				throw new TypeError('offline');
			})
		);
		await expect(purgeTrash([3])).rejects.toSatisfy(isNetworkError);
		const aborted = new AbortController();
		aborted.abort();
		await expect(listTrash(params, aborted.signal)).rejects.not.toSatisfy(isNetworkError);
	});

	it('a purge whose successful answer cannot be read ends as unknown, not as failed', async () => {
		setup.mode = 'server';
		const cutOff = new Response(
			new ReadableStream({ start: (c) => c.error(new TypeError('connection reset')) })
		);
		for (const response of [new Response('{"purged":'), cutOff]) {
			vi.stubGlobal(
				'fetch',
				vi.fn(async () => response)
			);
			const failure = await purgeTrash([3]).then(
				() => null,
				(err: unknown) => restoreFailureOf(err)
			);
			expect(failure).toEqual({ kind: 'unconfirmed' });
		}
	});

	it('on the desktop calls trash_list and trash_purge', async () => {
		setup.mode = 'tauri';
		invoke.mockResolvedValueOnce({ rows: [], totalCount: 0 });
		await expect(listTrash(params)).resolves.toEqual({ rows: [], totalCount: 0 });
		expect(invoke).toHaveBeenLastCalledWith('trash_list', { params });
		invoke.mockResolvedValueOnce({ purged: 0, attachmentsPending: 2 });
		await expect(purgeTrash([1, 2])).resolves.toEqual({ purged: 0, attachmentsPending: 2 });
		expect(invoke).toHaveBeenLastCalledWith('trash_purge', { trashIds: [1, 2] });
		invoke.mockResolvedValueOnce({ rows: 'x' });
		await expect(listTrash(params)).rejects.toThrow('unexpected answer');
	});

	it('is refused in the demo, with no request', async () => {
		setup.mode = 'demo';
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		expect(isTrashScreenAvailable()).toBe(false);
		await expect(listTrash(params)).rejects.toThrow();
		await expect(purgeTrash([1])).rejects.toThrow();
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invoke).not.toHaveBeenCalled();
	});
});
