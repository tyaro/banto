/**
 * Issue #396: `bantoReady` in the composition root must go by `isTauri()`'s
 * origin check. A Tauri window navigated to a local service
 * (`http://127.0.0.1:<port>`) still has `__TAURI_INTERNALS__`, yet must probe
 * the service and wire `server` mode without ever calling `invoke()`; on
 * Tauri's own origin it stays `tauri` and never probes. Runs the real
 * `environment.ts` / `startup.ts` and provider factories.
 */
import type { DataProvider } from '@banto/admin-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ initBanto: vi.fn(), connectEvents: vi.fn() }));
const tauriCore = vi.hoisted(() => ({ invoke: vi.fn() }));
// The origin decision needs neither resource screens nor notifications. Keep
// their UI and generated message graphs out of the cold import of setup.ts.
vi.mock('./resources', () => ({ resources: [] }));
vi.mock('#lib/toast.svelte.js', () => ({ toastStore: { push: vi.fn() } }));
vi.mock('#lib/paraglide/messages.js', () => ({ 'connection.recovered': () => 'reconnected' }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriCore.invoke }));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	initBanto: core.initBanto,
	connectEvents: core.connectEvents
}));

const json = (status: number, body: unknown) =>
	new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

beforeEach(() => {
	vi.resetModules();
	core.initBanto.mockReset();
	core.connectEvents.mockReset();
	tauriCore.invoke.mockReset();
});

afterEach(() => {
	vi.unstubAllGlobals();
	vi.unstubAllEnvs();
});

describe('bantoReady: a window that has __TAURI_INTERNALS__', { timeout: 30_000 }, () => {
	it('on a service origin (http://127.0.0.1:<port>): probes, wires server mode, never invokes', async () => {
		vi.stubGlobal('location', { origin: 'http://127.0.0.1:8721' });
		vi.stubGlobal('window', {
			__TAURI_INTERNALS__: {},
			location: { origin: 'http://127.0.0.1:8721' }
		});
		const fetchMock = vi.fn(async () => json(401, { kind: 'unauthorized' }));
		vi.stubGlobal('fetch', fetchMock);

		const setup = await import('./setup');
		await setup.bantoReady;

		expect(setup.isTauri()).toBe(false);
		expect(setup.getBantoMode()).toBe('server');
		expect(core.initBanto).toHaveBeenCalledTimes(1);
		expect(fetchMock).toHaveBeenCalledWith(
			'http://127.0.0.1:8721/api/auth/check',
			expect.anything()
		);
		expect(core.connectEvents).toHaveBeenCalledTimes(1);
		expect(tauriCore.invoke).not.toHaveBeenCalled();
	});

	it("on Tauri's own origin (http://tauri.localhost): tauri mode, no probe", async () => {
		vi.stubGlobal('location', { origin: 'http://tauri.localhost' });
		vi.stubGlobal('window', {
			__TAURI_INTERNALS__: {},
			location: { origin: 'http://tauri.localhost' }
		});
		const fetchMock = vi.fn(async () => json(200, false));
		vi.stubGlobal('fetch', fetchMock);

		const setup = await import('./setup');
		await setup.bantoReady;

		expect(setup.getBantoMode()).toBe('tauri');
		expect(core.initBanto).toHaveBeenCalledTimes(1);
		expect(core.connectEvents).toHaveBeenCalledTimes(1);
		expect(fetchMock).not.toHaveBeenCalled();
	});
});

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
