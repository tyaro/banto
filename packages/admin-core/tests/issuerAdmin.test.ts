import { describe, expect, it, vi } from 'vitest';
import { isProviderError, ProviderError } from '../src/errors';
import {
	createHttpIssuerAdmin,
	createTauriIssuerAdmin,
	permissionKind
} from '../src/providers/issuerAdmin';

function json(status: number, body: unknown): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { 'content-type': 'application/json' }
	});
}

describe('permissionKind', () => {
	it('takes the first segment of a key or an aud', () => {
		expect(permissionKind('wh.stock.read')).toBe('wh');
		expect(permissionKind('wh:main')).toBe('wh');
		expect(permissionKind('plain')).toBe('plain');
	});
});

describe('createHttpIssuerAdmin', () => {
	it('sends the bearer token and the CSRF header, and encodes the aud', async () => {
		const fetchFn = vi.fn(async () => json(200, []));
		const client = createHttpIssuerAdmin({ getToken: () => 'tok', fetch: fetchFn });
		await client.appPermissions('wh:main');
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/identity/apps/wh%3Amain/permissions');
		expect(init.method).toBe('GET');
		expect(init.headers).toMatchObject({ 'X-Banto-Client': 'banto', Authorization: 'Bearer tok' });
	});

	it('lists the apps', async () => {
		const apps = [{ aud: 'wh:main', label: 'W', active: true, createdAt: 1, credentialAt: 2 }];
		const fetchFn = vi.fn(async () => json(200, apps));
		const client = createHttpIssuerAdmin({ getToken: () => null, fetch: fetchFn });
		expect(await client.listApps()).toEqual(apps);
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/identity/apps');
		expect((init.headers as Record<string, string>).Authorization).toBeUndefined();
	});

	it('PUTs {kind, permissions, version} to the account', async () => {
		const fetchFn = vi.fn(async () => json(200, { added: ['wh.a'], removed: [] }));
		const client = createHttpIssuerAdmin({ getToken: () => 't', fetch: fetchFn });
		const diff = await client.setAccountPermissions(7, {
			kind: 'wh',
			permissions: ['wh.a'],
			version: 3
		});
		expect(diff).toEqual({ added: ['wh.a'], removed: [] });
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/identity/accounts/7/permissions');
		expect(init.method).toBe('PUT');
		expect(JSON.parse(init.body as string)).toEqual({
			kind: 'wh',
			permissions: ['wh.a'],
			version: 3
		});
		expect((init.headers as Record<string, string>)['Content-Type']).toBe('application/json');
	});

	it.each([
		[422, { kind: 'validation', field_errors: [{ field: 'permissions', message: 'x' }] }],
		[409, { kind: 'conflict', message: 'stale' }],
		[403, { kind: 'forbidden' }]
	])('keeps the wire error body of a %i', async (status, body) => {
		const client = createHttpIssuerAdmin({
			getToken: () => 't',
			fetch: async () => json(status, body)
		});
		const error = await client
			.setAccountPermissions(1, { kind: 'wh', permissions: [], version: 1 })
			.catch((e: unknown) => e);
		expect(isProviderError(error)).toBe(true);
		expect((error as ProviderError).body).toEqual(body);
	});

	it('maps a network failure and an unreadable error body to kind other', async () => {
		const down = createHttpIssuerAdmin({
			getToken: () => null,
			fetch: async () => {
				throw new TypeError('down');
			}
		});
		await expect(down.listApps()).rejects.toMatchObject({ body: { kind: 'other' } });
		const odd = createHttpIssuerAdmin({
			getToken: () => null,
			fetch: async () => new Response('<html>', { status: 502, statusText: 'Bad Gateway' })
		});
		await expect(odd.listApps()).rejects.toMatchObject({
			body: { kind: 'other', message: '502 Bad Gateway' }
		});
	});
});

describe('createTauriIssuerAdmin', () => {
	it('calls the default commands with camelCase args', async () => {
		const invoke = vi.fn(async () => ({ added: [], removed: [] }));
		const client = createTauriIssuerAdmin({ invoke });
		await client.listApps();
		await client.appPermissions('wh:main');
		await client.setAccountPermissions(7, { kind: 'wh', permissions: ['wh.a'], version: 3 });
		expect(invoke.mock.calls).toEqual([
			['identity_apps_list', undefined],
			['identity_app_permissions', { aud: 'wh:main' }],
			['identity_account_permissions_set', { id: 7, kind: 'wh', permissions: ['wh.a'], version: 3 }]
		]);
	});

	it('uses the injected command names', async () => {
		const invoke = vi.fn(async (_cmd: string) => []);
		const client = createTauriIssuerAdmin({ invoke, commands: { listApps: 'my_apps' } });
		await client.listApps();
		expect(invoke.mock.calls[0][0]).toBe('my_apps');
	});

	it('turns a rejected invoke into a ProviderError', async () => {
		const client = createTauriIssuerAdmin({
			invoke: async () => {
				throw { kind: 'conflict', message: 'stale' };
			}
		});
		await expect(
			client.setAccountPermissions(1, { kind: 'wh', permissions: [], version: 1 })
		).rejects.toMatchObject({ body: { kind: 'conflict' } });
		const plain = createTauriIssuerAdmin({
			invoke: async () => {
				throw new Error('boom');
			}
		});
		await expect(plain.listApps()).rejects.toMatchObject({
			body: { kind: 'other', message: 'boom' }
		});
	});
});
