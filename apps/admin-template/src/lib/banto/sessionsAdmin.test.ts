import { beforeEach, describe, expect, it, vi } from 'vitest';
import { endAllConfirmText, endUserSessions, revokeConfirmText } from './sessionsAdmin';

const setup = vi.hoisted(() => ({ mode: 'server' as 'server' | 'tauri' | 'demo' }));
const run = vi.hoisted(() => vi.fn(async () => ({ seq: 2 })));
const confirmSession = vi.hoisted(() => vi.fn(async () => ({})));
vi.mock('./setup', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setup.mode
}));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	getAuthProvider: () => ({ runSessionCommand: run, getToken: () => 'token' }),
	getSessionController: () => ({ resolve: confirmSession })
}));

beforeEach(() => {
	run.mockClear();
	confirmSession.mockClear();
	vi.unstubAllGlobals();
});

describe('ending every session of an account (#1363)', () => {
	it('on the desktop goes through the auth provider, which takes the new seq', async () => {
		setup.mode = 'tauri';
		await endUserSessions(5, false);
		expect(run).toHaveBeenCalledWith('users_end_sessions', { id: 5 });
		expect(confirmSession).not.toHaveBeenCalled();
	});

	it('confirms the session again after ending one’s own', async () => {
		setup.mode = 'tauri';
		await endUserSessions(5, true);
		expect(confirmSession).toHaveBeenCalledWith({ cause: 'signal' });
	});

	it('over the LAN posts to the account’s route', async () => {
		setup.mode = 'server';
		const fetchMock = vi.fn(async () => Response.json({ success: true }));
		vi.stubGlobal('fetch', fetchMock);
		await endUserSessions(5, true);
		expect(fetchMock).toHaveBeenCalledWith(
			'/api/users/5/end-sessions',
			expect.objectContaining({ method: 'POST' })
		);
		expect(confirmSession).toHaveBeenCalled();
	});

	it('is refused in the demo', async () => {
		setup.mode = 'demo';
		await expect(endUserSessions(5, false)).rejects.toThrow();
		expect(run).not.toHaveBeenCalled();
	});
});

describe('the confirmations (#1363)', () => {
	it('ending one session names which one: when it began and from where', () => {
		const entry = {
			id: 'a',
			username: 'alice',
			accountId: 7,
			displayName: 'Alice',
			role: 'editor',
			kind: 'account',
			startedAt: '2026-01-01 00:00:00',
			lastActiveAt: '2026-01-01 00:00:00',
			remembered: false,
			ip: '192.168.1.20',
			current: false
		};
		const text = revokeConfirmText(entry);
		expect(text).toContain('alice');
		expect(text).toContain('192.168.1.20');
		expect(text).toContain('2026');
		expect(revokeConfirmText({ ...entry, ip: null })).not.toContain('null');
	});

	it('says that the own session stays only for oneself', () => {
		const self = endAllConfirmText('alice', true).split('\n');
		const other = endAllConfirmText('alice', false).split('\n');
		expect(self).toHaveLength(other.length + 1);
	});
});
