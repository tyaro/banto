import { beforeEach, describe, expect, it, vi } from 'vitest';
import { parseTrashResources, readTrashResources } from './trashAdmin';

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
