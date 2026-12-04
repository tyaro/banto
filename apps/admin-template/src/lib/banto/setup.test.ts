/**
 * Issue #396: `bantoReady` in the composition root must go by `isTauri()`'s
 * origin check. A Tauri window navigated to a local service
 * (`http://127.0.0.1:<port>`) still has `__TAURI_INTERNALS__`, yet must probe
 * the service and wire `server` mode without ever calling `invoke()`; on
 * Tauri's own origin it stays `tauri` and never probes. Runs the real
 * `environment.ts` / `startup.ts`; only `initBanto` / `connectEvents` and
 * Tauri's `invoke` are replaced (to see WHICH path was taken).
 */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ initBanto: vi.fn(), connectEvents: vi.fn() }));
const tauriCore = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriCore.invoke }));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	initBanto: core.initBanto,
	connectEvents: core.connectEvents
}));

const json = (status: number, body: unknown) =>
	new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

/** In-memory `Storage` stand-in: Node has no web storage. */
function memoryStorage(initial: Record<string, string> = {}): Storage {
	const map = new Map(Object.entries(initial));
	return {
		getItem: (key: string) => map.get(key) ?? null,
		setItem: (key: string, value: string) => void map.set(key, value),
		removeItem: (key: string) => void map.delete(key),
		clear: () => map.clear(),
		key: () => null,
		get length() {
			return map.size;
		}
	};
}

// Warm the module graph once (setup.ts pulls in all of admin-core): a cold first
// import can exceed the default timeout on a loaded machine, which would leave
// that import running into the next test.
beforeAll(async () => {
	vi.stubGlobal('location', { origin: 'http://lan.test' });
	vi.stubGlobal(
		'fetch',
		vi.fn(async () => new Response('<html>', { status: 404 }))
	);
	try {
		const setup = await import('./setup');
		await setup.bantoReady;
	} finally {
		vi.unstubAllGlobals();
		core.initBanto.mockReset();
		core.connectEvents.mockReset();
	}
}, 60_000);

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
		// `server` mode reads the token's web storage when it starts (#1128).
		vi.stubGlobal('localStorage', memoryStorage());
		vi.stubGlobal('sessionStorage', memoryStorage());
		const fetchMock = vi.fn(async () => json(401, { kind: 'unauthorized' }));
		vi.stubGlobal('fetch', fetchMock);

		const setup = await import('./setup');
		await setup.bantoReady;

		expect(setup.isTauri()).toBe(false);
		expect(setup.getBantoMode()).toBe('server');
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
		expect(fetchMock).not.toHaveBeenCalled();
	});
});

/**
 * Issue #1128 (docs/design/panel-session-design.md): in `server` mode a
 * pop-out panel window without a token of its own takes the session the main
 * window hands over; every other document shares its session; a panel window
 * never shares. Runs over Node's real `BroadcastChannel`.
 */
describe(
	'bantoReady in server mode: the panel session hand-over (#1128)',
	{ timeout: 30_000 },
	() => {
		const ORIGIN = 'http://127.0.0.1:8721';
		const opened: BroadcastChannel[] = [];

		afterEach(() => {
			for (const channel of opened.splice(0)) channel.close();
		});

		// Each test gets channels of its own: a document wired by an earlier test
		// (its share cannot be stopped from here) must not answer in a later one.
		const RealBroadcastChannel = globalThis.BroadcastChannel;
		let round = 0;

		async function wire(pathname: string, token: string | null) {
			round += 1;
			const prefix = `setup-test-${round}:`;
			vi.stubGlobal(
				'BroadcastChannel',
				class extends RealBroadcastChannel {
					constructor(name: string) {
						super(prefix + name);
					}
				}
			);
			vi.stubGlobal('location', { origin: ORIGIN, pathname });
			vi.stubGlobal('window', { __TAURI_INTERNALS__: {}, location: { origin: ORIGIN, pathname } });
			vi.stubGlobal('localStorage', memoryStorage());
			vi.stubGlobal(
				'sessionStorage',
				memoryStorage(token === null ? {} : { 'banto.auth.token': token })
			);
			vi.stubGlobal(
				'fetch',
				vi.fn(async () => json(401, { kind: 'unauthorized' }))
			);
			const setup = await import('./setup');
			await setup.bantoReady;
			expect(setup.getBantoMode()).toBe('server');
			const { authProvider } = core.initBanto.mock.calls[0][0] as {
				authProvider: { getToken(): string | null; dispose?: () => void };
			};
			return authProvider;
		}

		/** Ask like a panel window would; the token answered within a moment, or `'silence'`. */
		function askForSession(): Promise<string | null> {
			const channel = new BroadcastChannel('banto.auth.panel-session');
			opened.push(channel);
			return new Promise((resolve) => {
				channel.onmessage = (event) => {
					const data = event.data as { type?: string; token?: string | null };
					if (data.type === 'session') resolve(data.token ?? null);
				};
				channel.postMessage({ banto: 'panel-session', v: 1, type: 'request' });
				setTimeout(() => resolve('silence'), 300);
			});
		}

		it('a main-window document shares its session', async () => {
			const authProvider = await wire('/dashboard', 'tok-main');
			expect(authProvider.dispose).toBeUndefined();
			expect(await askForSession()).toBe('tok-main');
		});

		it('a panel window without a token of its own takes the handed-over session, and never shares', async () => {
			const authProvider = await wire('/panel/monthly', null);
			try {
				// The panel-session provider (memory only), not the web-storage one.
				expect(authProvider.dispose).toBeTypeOf('function');
				expect(authProvider.getToken()).toBeNull();
				expect(await askForSession()).toBe('silence');
			} finally {
				authProvider.dispose?.();
			}
		});

		it('a panel route in a document that holds its own token keeps using it, and never shares', async () => {
			const authProvider = await wire('/panel/monthly', 'tok-own');
			expect(authProvider.dispose).toBeUndefined();
			expect(authProvider.getToken()).toBe('tok-own');
			expect(await askForSession()).toBe('silence');
		});
	}
);
