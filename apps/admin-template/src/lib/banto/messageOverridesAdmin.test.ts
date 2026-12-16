import {
	initBanto,
	isProviderError,
	type CredentialRevision,
	type DataProvider
} from '@banto/admin-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

/**
 * The edit screen's calls go to the Tauri commands in the desktop window and
 * to the REST routes in a LAN browser - the same four on both (conventions §1).
 */
const setupMock = vi.hoisted(() => ({ mode: 'server' as 'demo' | 'server' | 'tauri' }));
const invokeMock = vi.hoisted(() => vi.fn());

vi.mock('./setup', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setupMock.mode
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }));

import {
	listMessageOverrides,
	resetMessageOverride,
	resetMessageOverridesLocale,
	saveMessageOverrides
} from './messageOverridesAdmin';

const entries = [{ locale: 'ja', key: 'nav.settings', text: '環境設定' }];
const list = { fingerprint: 'f'.repeat(64), rows: [] };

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
});

afterEach(() => {
	vi.unstubAllGlobals();
	invokeMock.mockReset();
});

describe('REST (a LAN browser)', () => {
	beforeEach(() => (setupMock.mode = 'server'));

	it('lists with GET /api/message-overrides/rows, with the token and the CSRF header', async () => {
		const fetchMock = fetchAnswering(list);
		await expect(listMessageOverrides()).resolves.toEqual(list);
		const [url, init] = call(fetchMock);
		expect(url).toBe('/api/message-overrides/rows');
		expect(init.method).toBe('GET');
		expect(init.headers).toMatchObject({
			'X-Banto-Client': 'banto',
			Authorization: 'Bearer token-1'
		});
		expect(init.body).toBeUndefined();
	});

	it('saves with PUT /api/message-overrides and { entries }', async () => {
		const fetchMock = fetchAnswering({ saved: 1 });
		await expect(saveMessageOverrides(entries)).resolves.toEqual({ saved: 1 });
		const [url, init] = call(fetchMock);
		expect(url).toBe('/api/message-overrides');
		expect(init.method).toBe('PUT');
		expect(JSON.parse(init.body as string)).toEqual({ entries, fingerprint: null });
	});

	it('sends what each entry replaces when it is given', async () => {
		const fetchMock = fetchAnswering({ saved: 1 });
		await saveMessageOverrides(entries, ['0123456789abcdef']);
		const [, init] = call(fetchMock);
		expect(JSON.parse(init.body as string)).toEqual({
			entries,
			fingerprint: null,
			replaces: ['0123456789abcdef']
		});
	});

	it('resets one text with DELETE, the locale and the key escaped', async () => {
		const fetchMock = fetchAnswering({ removed: 1 });
		await expect(resetMessageOverride('ja', 'old/key name?')).resolves.toEqual({ removed: 1 });
		const [url, init] = call(fetchMock);
		expect(url).toBe('/api/message-overrides/locales/ja/keys/old%2Fkey%20name%3F');
		expect(init.method).toBe('DELETE');
	});

	it('resets a locale with DELETE', async () => {
		const fetchMock = fetchAnswering({ removed: 3 });
		await expect(resetMessageOverridesLocale('ja')).resolves.toEqual({ removed: 3 });
		const [url, init] = call(fetchMock);
		expect(url).toBe('/api/message-overrides/locales/ja');
		expect(init.method).toBe('DELETE');
	});

	it('passes the refusal of a save on with its field errors', async () => {
		const body = {
			kind: 'validation',
			field_errors: [{ field: 'ja/nav.settings', message: '文言を入力してください' }]
		};
		fetchAnswering(body, 422);
		const error = await saveMessageOverrides(entries).catch((err: unknown) => err);
		expect(isProviderError(error) && error.body).toEqual(body);
	});

	it('reports an answer that is not an error body by its status', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => new Response('<html>', { status: 502, statusText: 'Bad Gateway' }))
		);
		const error = await listMessageOverrides().catch((err: unknown) => err);
		expect(isProviderError(error) && error.body).toEqual({
			kind: 'other',
			message: '502 Bad Gateway'
		});
	});
});

describe('Tauri (the desktop window)', () => {
	beforeEach(() => (setupMock.mode = 'tauri'));

	it('calls the four commands with the arguments of the Rust side', async () => {
		const fetchMock = fetchAnswering({});
		invokeMock.mockResolvedValue({ removed: 1 });
		await listMessageOverrides();
		await saveMessageOverrides(entries);
		await resetMessageOverride('ja', 'nav.settings');
		await resetMessageOverridesLocale('ja');
		expect(invokeMock.mock.calls).toEqual([
			['message_overrides_list', undefined],
			['message_overrides_save', { entries, fingerprint: null }],
			['message_overrides_reset', { locale: 'ja', key: 'nav.settings' }],
			['message_overrides_reset_locale', { locale: 'ja' }]
		]);
		expect(fetchMock).not.toHaveBeenCalled();
	});

	it('turns the error body a command rejects with into a ProviderError', async () => {
		const body = { kind: 'forbidden' };
		invokeMock.mockRejectedValue(body);
		const error = await listMessageOverrides().catch((err: unknown) => err);
		expect(isProviderError(error) && error.body).toEqual(body);
	});
});

describe('the demo', () => {
	it('rejects every call without touching the network', async () => {
		setupMock.mode = 'demo';
		const fetchMock = fetchAnswering({});
		await expect(listMessageOverrides()).rejects.toThrow();
		await expect(saveMessageOverrides(entries)).rejects.toThrow();
		await expect(resetMessageOverride('ja', 'nav.settings')).rejects.toThrow();
		await expect(resetMessageOverridesLocale('ja')).rejects.toThrow();
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invokeMock).not.toHaveBeenCalled();
	});
});
