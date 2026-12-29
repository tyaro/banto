import { beforeEach, describe, expect, it, vi } from 'vitest';
import { endUserSessions } from './sessionsAdmin';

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
