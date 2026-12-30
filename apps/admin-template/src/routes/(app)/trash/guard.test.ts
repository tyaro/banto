import { describe, expect, it, vi } from 'vitest';

const session = vi.hoisted(() => ({ role: 'admin' as 'admin' | 'editor' | 'viewer' }));
vi.mock('#lib/session.svelte.js', () => ({ sessionStore: session }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => `/${path}` }));

import { load } from './+page';

const run = () => load({ parent: async () => ({}) } as unknown as Parameters<typeof load>[0]);

describe('/trash guard (#1361)', () => {
	it('lets an admin in and sends everyone else to the dashboard', async () => {
		session.role = 'admin';
		await expect(run()).resolves.toBeUndefined();
		for (const role of ['editor', 'viewer'] as const) {
			session.role = role;
			await expect(run()).rejects.toMatchObject({ status: 307, location: '/dashboard' });
		}
	});
});
