/**
 * The demo's items as `setup.ts` seeds them (#1357). Apart from `setup.test.ts`,
 * which every copy keeps: this file leaves with the items resource.
 */
import type { DataProvider } from '@banto/admin-core';
import { afterEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ initBanto: vi.fn(), connectEvents: vi.fn() }));
// This needs neither resource screens nor notifications. Keep
// their UI and generated message graphs out of the cold import of setup.ts.
vi.mock('./resources', () => ({ resources: [] }));
vi.mock('#lib/toast.svelte.js', () => ({ toastStore: { push: vi.fn() } }));
vi.mock('#lib/paraglide/messages.js', () => ({ 'connection.recovered': () => 'reconnected' }));
vi.mock('@lucide/svelte', async () => (await import('../testing/stubIcons')).stubIcons());
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	initBanto: core.initBanto,
	connectEvents: core.connectEvents
}));

afterEach(() => vi.unstubAllGlobals());

describe('bantoReady: the demo items (#1357)', { timeout: 30_000 }, () => {
	it('folds the name, and the paged read agrees with the count', async () => {
		vi.stubGlobal('location', { origin: 'http://localhost:5173' });
		vi.stubGlobal('window', { location: { origin: 'http://localhost:5173' } });
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => new Response('', { status: 404 }))
		);

		const setup = await import('./setup');
		await setup.bantoReady;
		expect(setup.getBantoMode()).toBe('demo');
		const provider = core.initBanto.mock.calls[0]![0].dataProvider as DataProvider;

		for (const name of ['アブラ缶', 'ｱﾌﾞﾗ袋', 'あぶら瓶']) {
			await provider.create('items', { name, price: 1, stock: 1 });
		}
		const ids: unknown[] = [];
		for (let offset = 0; offset < 3; offset++) {
			const page = await provider.getList<{ id: number }>('items', {
				pagination: { offset, limit: 1 },
				sort: [],
				filters: [],
				search: 'ｱﾌﾞﾗ'
			});
			expect(page.totalCount).toBe(3);
			ids.push(...page.rows.map((row) => row.id));
		}
		expect(new Set(ids).size).toBe(3);
	});
});
