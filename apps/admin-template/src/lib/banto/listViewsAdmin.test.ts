import {
	initBanto,
	uiSettingConflict,
	type CredentialRevision,
	type DataProvider
} from '@banto/admin-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

/**
 * The shared views go to the Tauri commands in the desktop window, to the REST
 * routes in a LAN browser and to localStorage in the demo (Issue #1312).
 */
const setupMock = vi.hoisted(() => ({ mode: 'server' as 'demo' | 'server' | 'tauri' }));
const invokeMock = vi.hoisted(() => vi.fn());

vi.mock('./setup', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setupMock.mode
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }));

import { getSharedViews, setSharedViews } from './listViewsAdmin';

const view = { id: 'shared-1', label: 'A', sort: [], filters: [], search: '' };
const value = JSON.stringify({ version: 1, views: [view] });
const empty = JSON.stringify({ version: 1, views: [] });

function fetchAnswering(body: unknown, status = 200) {
	const fetchMock = vi.fn(async () => new Response(JSON.stringify(body), { status }));
	vi.stubGlobal('fetch', fetchMock);
	return fetchMock;
}
const call = (fetchMock: ReturnType<typeof fetchAnswering>) =>
	fetchMock.mock.calls[0] as unknown as [string, RequestInit];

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
			onCredentialChanged: () => () => {},
			getToken: () => 'token-1'
		} as never,
		resources: []
	});
	setupMock.mode = 'server';
});
afterEach(() => {
	vi.unstubAllGlobals();
	invokeMock.mockReset();
});

describe('LAN browser', () => {
	it('reads with the token', async () => {
		const fetchMock = fetchAnswering({ value: null, revision: '0' });
		await expect(getSharedViews('items')).resolves.toEqual({ value: null, revision: '0' });
		const [url, init] = call(fetchMock);
		expect(url).toBe('/api/list-views/items');
		expect(init.method).toBe('GET');
		expect(init.headers).toMatchObject({ Authorization: 'Bearer token-1' });
	});

	it('writes the value with the revision it read', async () => {
		const fetchMock = fetchAnswering({ value, revision: 'r2' });
		await setSharedViews('items', value, 'r1');
		const [, init] = call(fetchMock);
		expect(init.method).toBe('PUT');
		expect(JSON.parse(init.body as string)).toEqual({ value, ifRevision: 'r1' });
		expect(init.headers).toMatchObject({ 'X-Banto-Client': 'banto' });
	});

	it('carries the current value of a conflict', async () => {
		fetchAnswering({ kind: 'conflict', message: 'x', current: { value, revision: 'r9' } }, 409);
		const error = await setSharedViews('items', empty, 'r1').catch((e: unknown) => e);
		expect(uiSettingConflict(error)).toEqual({ value, revision: 'r9' });
	});

	it('refuses an answer of another shape', async () => {
		fetchAnswering({ views: [] });
		await expect(getSharedViews('items')).rejects.toMatchObject({ body: { kind: 'other' } });
	});
});

describe('desktop', () => {
	it('uses the two commands', async () => {
		setupMock.mode = 'tauri';
		invokeMock.mockResolvedValue({ value, revision: 'r1' });
		await getSharedViews('items');
		await setSharedViews('items', value, 'r1');
		expect(invokeMock.mock.calls).toEqual([
			['list_views_get', { resource: 'items' }],
			['list_views_set', { resource: 'items', value, ifRevision: 'r1' }]
		]);
	});

	it('carries the current value of a conflict', async () => {
		setupMock.mode = 'tauri';
		invokeMock.mockRejectedValue({
			kind: 'conflict',
			message: 'x',
			current: { value: null, revision: '0' }
		});
		const error = await setSharedViews('items', value, 'r1').catch((e: unknown) => e);
		expect(uiSettingConflict(error)).toEqual({ value: null, revision: '0' });
	});
});

describe('demo', () => {
	it('keeps the value in localStorage, with revisions', async () => {
		setupMock.mode = 'demo';
		const data = new Map<string, string>();
		vi.stubGlobal('localStorage', {
			getItem: (key: string) => data.get(key) ?? null,
			setItem: (key: string, v: string) => void data.set(key, v),
			removeItem: (key: string) => void data.delete(key)
		});
		await expect(getSharedViews('items')).resolves.toEqual({ value: null, revision: '0' });
		const first = await setSharedViews('items', value, '0');
		await expect(getSharedViews('items')).resolves.toEqual(first);
		const error = await setSharedViews('items', value, '0').catch((e: unknown) => e);
		expect(uiSettingConflict(error)).toEqual(first);
		// No views left: nothing stays stored.
		await expect(setSharedViews('items', empty, first.revision)).resolves.toEqual({
			value: null,
			revision: '0'
		});
		await expect(getSharedViews('items')).resolves.toEqual({ value: null, revision: '0' });
	});
});
