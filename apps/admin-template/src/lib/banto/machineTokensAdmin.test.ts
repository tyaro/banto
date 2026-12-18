import { afterEach, describe, expect, it, vi } from 'vitest';
import { issueMachineToken, listMachineTokens, revokeMachineToken } from './machineTokensAdmin';

const setup = vi.hoisted(() => ({ mode: 'server' as 'server' | 'tauri' | 'demo' }));
const invoke = vi.hoisted(() => vi.fn());
vi.mock('./setup', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setup.mode
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	getAuthProvider: () => ({ getToken: () => 'human-session' })
}));

const input = { name: 'Reports', role: 'viewer' as const, expiresAt: 2000000000 };
const info = { ...input, id: 'machine-1', revoked: false, lastUsedAt: null };
const issued = { info, token: 'one-time-value' };
const list = { enabled: true, tokens: [info] };
afterEach(() => {
	vi.unstubAllGlobals();
	invoke.mockReset();
});

describe('machine token administration (#1295)', () => {
	it('issues, lists and revokes by id with the human admin session and no cache', async () => {
		setup.mode = 'server';
		const fetchMock = vi
			.fn()
			.mockResolvedValueOnce(Response.json(issued))
			.mockResolvedValueOnce(Response.json(list))
			.mockResolvedValueOnce(new Response(null, { status: 204 }));
		vi.stubGlobal('fetch', fetchMock);
		await expect(issueMachineToken(input)).resolves.toEqual(issued);
		await expect(listMachineTokens()).resolves.toEqual(list);
		await expect(revokeMachineToken(info.id)).resolves.toBeUndefined();
		const headers = expect.objectContaining({
			'X-Banto-Client': 'banto',
			Authorization: 'Bearer human-session'
		});
		expect(fetchMock.mock.calls).toEqual([
			[
				'/api/machine-tokens',
				expect.objectContaining({
					method: 'POST',
					headers,
					body: JSON.stringify(input),
					cache: 'no-store'
				})
			],
			[
				'/api/machine-tokens',
				expect.objectContaining({ method: 'GET', headers, cache: 'no-store' })
			],
			['/api/machine-tokens/machine-1', expect.objectContaining({ method: 'DELETE', headers })]
		]);
	});
	it('uses the corresponding Tauri commands, including an optional expiry', async () => {
		setup.mode = 'tauri';
		invoke
			.mockResolvedValueOnce(list)
			.mockResolvedValueOnce(issued)
			.mockResolvedValueOnce(undefined);
		await expect(listMachineTokens()).resolves.toEqual(list);
		await expect(issueMachineToken({ ...input, expiresAt: null })).resolves.toEqual(issued);
		await revokeMachineToken(info.id);
		expect(invoke.mock.calls).toEqual([
			['machine_tokens_list', undefined],
			['machine_tokens_issue', { input: { ...input, expiresAt: null } }],
			['machine_tokens_revoke', { id: info.id }]
		]);
	});
	it.each(['tauri', 'server'] as const)('preserves denied operations on %s', async (mode) => {
		setup.mode = mode;
		const denied = { kind: 'forbidden', message: 'denied' };
		invoke.mockRejectedValue(denied);
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => Response.json(denied, { status: 403 }))
		);
		await expect(issueMachineToken(input)).rejects.toMatchObject({ body: denied });
		await expect(revokeMachineToken(info.id)).rejects.toMatchObject({ body: denied });
	});
	it('hides the card in demo and refuses both writes without transport', async () => {
		setup.mode = 'demo';
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		await expect(listMachineTokens()).resolves.toEqual({ enabled: false, tokens: [] });
		await expect(issueMachineToken(input)).rejects.toThrow();
		await expect(revokeMachineToken(info.id)).rejects.toThrow();
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invoke).not.toHaveBeenCalled();
	});
});
