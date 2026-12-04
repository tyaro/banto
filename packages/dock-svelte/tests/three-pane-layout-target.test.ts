import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	createDockLayoutStore,
	createThreePaneLayoutTarget,
	type DockLayout,
	type DockLayoutSettings,
	type ThreePaneLayoutApi
} from '../src/index';

const EMPTY: DockLayout = { version: 4, floating: [], docked: null };
const DEFAULT = { schema: 1, name: 'default' };

function fakeDock(shown: object = DEFAULT) {
	const state = { shown, restored: [] as unknown[] };
	const api: ThreePaneLayoutApi = {
		layoutSnapshot: () => state.shown,
		restoreLayout: (saved) => {
			state.restored.push(saved);
			state.shown = saved === undefined ? DEFAULT : JSON.parse(String(saved));
			return Promise.resolve();
		}
	};
	return { state, api };
}

function make() {
	let current: ThreePaneLayoutApi | undefined;
	const target = createThreePaneLayoutTarget({ layout: EMPTY, autoHidden: [] }, () => current);
	return {
		target,
		mount(api: ThreePaneLayoutApi, status?: string) {
			current = api;
			target.attach(status);
		}
	};
}

describe('createThreePaneLayoutTarget', () => {
	it('before the dock is mounted a stored value becomes initialLayout and is what serialize() says', () => {
		const { target } = make();
		expect(target.initialLayout).toBeUndefined();
		expect(target.hydrate('{"schema":1}')).toBe(true);
		expect(target.initialLayout).toBe('{"schema":1}');
		expect(target.serialize()).toBe('{"schema":1}');
	});

	it('rejects a stored value that is not a JSON object', () => {
		const { target } = make();
		expect(target.hydrate('nope')).toBe(false);
		expect(target.hydrate('42')).toBe(false);
		expect(target.hydrate('null')).toBe(false);
		expect(target.initialLayout).toBeUndefined();
	});

	it('after mounting, serialize() is the snapshot text and a stored value is installed with restoreLayout', async () => {
		const { state, api } = fakeDock();
		const { target, mount } = make();
		mount(api);
		expect(target.serialize()).toBe(JSON.stringify(DEFAULT));
		expect(target.hydrate('{"schema":1,"name":"saved"}')).toBe(true);
		// while it is being installed the stored text is the answer (not a user's change)
		expect(target.serialize()).toBe('{"schema":1,"name":"saved"}');
		await Promise.resolve();
		await Promise.resolve();
		expect(state.restored).toEqual(['{"schema":1,"name":"saved"}']);
		expect(target.serialize()).toBe('{"schema":1,"name":"saved"}');
	});

	it('does not install a stored value that is already what is shown', () => {
		const { state, api } = fakeDock({ schema: 1, name: 'same' });
		const { target, mount } = make();
		mount(api);
		expect(target.hydrate(JSON.stringify({ schema: 1, name: 'same' }))).toBe(true);
		expect(state.restored).toEqual([]);
	});

	it('assigning the default skips the install while the dock still shows the default it started with', () => {
		const { state, api } = fakeDock();
		const { target, mount } = make();
		mount(api);
		target.layout = target.defaultLayout;
		expect(state.restored).toEqual([]);
		state.shown = { schema: 1, name: 'moved' };
		target.layout = target.defaultLayout;
		expect(state.restored).toEqual([undefined]);
	});

	it('a dock that started from a stored value is always re-installed to the default', () => {
		const { state, api } = fakeDock({ schema: 1, name: 'stored' });
		const { target, mount } = make();
		target.hydrate('{"schema":1,"name":"stored"}');
		mount(api);
		target.layout = target.defaultLayout;
		expect(state.restored).toEqual([undefined]);
	});

	it('ignores the assignment of any layout that is not the default', () => {
		const { state, api } = fakeDock();
		const { target, mount } = make();
		mount(api);
		state.shown = { schema: 1, name: 'moved' };
		target.layout = EMPTY;
		expect(state.restored).toEqual([]);
	});
});

/** A dock whose `restoreLayout` finishes when the test says (what lands is reconciled). */
function asyncDock(shown: object) {
	const state = { shown, restored: [] as unknown[] };
	const queue: { finish: () => void; fail: () => void }[] = [];
	const api: ThreePaneLayoutApi = {
		layoutSnapshot: () => state.shown,
		restoreLayout: (saved) => {
			state.restored.push(saved);
			const next = saved === undefined ? DEFAULT : JSON.parse(String(saved));
			return new Promise((resolve, reject) => {
				queue.push({
					finish: () => {
						// reconciled: what lands is never byte-equal to the stored text
						state.shown = { ...next, reconciled: true };
						resolve(undefined);
					},
					fail: () => {
						state.shown = { schema: 1, name: 'half-way' };
						reject(new Error('restore failed'));
					}
				});
			});
		}
	};
	return { state, api, queue };
}

const flushAsync = async () => {
	for (let i = 0; i < 5; i++) await Promise.resolve();
};

describe('createThreePaneLayoutTarget: a layout being applied is never a user change', () => {
	it('freezes serialize() until the last of overlapping installs settles, then reports onApplied once', async () => {
		const { state, api, queue } = asyncDock({ schema: 1, name: 'custom' });
		const { target, mount } = make();
		mount(api);
		const applied = vi.fn();
		target.onApplied!(applied);
		target.hydrate('{"schema":1,"name":"a"}');
		target.layout = target.defaultLayout;
		expect(state.restored).toEqual(['{"schema":1,"name":"a"}', undefined]);
		queue[0].finish();
		await flushAsync();
		expect(target.serialize()).toBe('{"schema":1,"name":"a"}');
		expect(applied).not.toHaveBeenCalled();
		queue[1].finish();
		await flushAsync();
		expect(applied).toHaveBeenCalledTimes(1);
		expect(target.serialize()).toBe(JSON.stringify({ ...DEFAULT, reconciled: true }));
	});

	it('a rejected restore still ends the freeze and reports onApplied', async () => {
		const { api, queue } = asyncDock({ schema: 1, name: 'custom' });
		const { target, mount } = make();
		mount(api);
		const applied = vi.fn();
		target.onApplied!(applied);
		target.hydrate('{"schema":1,"name":"a"}');
		queue[0].fail();
		await flushAsync();
		expect(applied).toHaveBeenCalledTimes(1);
		expect(target.serialize()).toBe(JSON.stringify({ schema: 1, name: 'half-way' }));
	});

	it('a stored value equal to what is shown is still installed while another install is running', () => {
		const { state, api } = asyncDock({ schema: 1, name: 'same' });
		const { target, mount } = make();
		mount(api);
		target.hydrate('{"schema":1,"name":"other"}');
		target.hydrate(JSON.stringify({ schema: 1, name: 'same' }));
		expect(state.restored).toHaveLength(2);
	});

	it('the default is still installed while another install is running, even over the start default', () => {
		const { state, api } = asyncDock(DEFAULT);
		const { target, mount } = make();
		mount(api);
		target.hydrate('{"schema":1,"name":"other"}');
		target.layout = target.defaultLayout;
		expect(state.restored).toEqual(['{"schema":1,"name":"other"}', undefined]);
	});

	it('before mount, attach reports the held value (or the default) as applied', () => {
		const { api } = asyncDock({ schema: 1, name: 'reconciled' });
		const { target, mount } = make();
		const applied = vi.fn();
		target.onApplied!(applied);
		target.hydrate('{"schema":1,"name":"stored"}');
		target.layout = target.defaultLayout;
		expect(target.initialLayout).toBeUndefined();
		mount(api);
		expect(applied).toHaveBeenCalledTimes(1);
		expect(target.serialize()).toBe(JSON.stringify({ schema: 1, name: 'reconciled' }));
	});
});

describe('ThreePaneDock + dockLayoutStore: applying a layout never writes to the provider', () => {
	const SCOPE = { generation: 1, owner: 'acct:1' };
	const KEY = 'banto.dock.three-test';

	function memoryStorage(): Storage {
		const map = new Map<string, string>();
		return {
			get length() {
				return map.size;
			},
			clear: () => map.clear(),
			getItem: (k) => map.get(k) ?? null,
			key: (i) => [...map.keys()][i] ?? null,
			removeItem: (k) => void map.delete(k),
			setItem: (k, v) => void map.set(k, v)
		};
	}

	function wire(opts: {
		local?: object;
		shown: object;
		get: () => Promise<string | null>;
		beforeBaseline?: (state: { shown: object }) => void;
	}) {
		const storage = memoryStorage();
		if (opts.local) storage.setItem(`${KEY}:${SCOPE.owner}`, JSON.stringify(opts.local));
		// The provider's #786 shape: `{ value, revision }` / `{ revision }`.
		const provider = {
			get: vi.fn(async (_key: string) => {
				const value = await opts.get();
				return { value, revision: value === null ? '0' : 'rev' };
			}),
			set: vi.fn(async (_key: string, _value: string) => ({ revision: 'rev' })),
			remove: vi.fn(async (_key: string) => ({ revision: '0' }))
		} satisfies DockLayoutSettings;
		const dock = asyncDock(opts.shown);
		const { target, mount } = make();
		const store = createDockLayoutStore({
			dock: target,
			storageKey: KEY,
			settingKey: 'dock.three-test',
			provider: () => provider,
			defaultLayout: () => target.defaultLayout,
			beforeBaseline: opts.beforeBaseline && (() => opts.beforeBaseline!(dock.state)),
			storage,
			scope: SCOPE,
			isCurrent: () => true
		});
		/** The dock's `onLayoutCommit` (a settled value to save; never while a restore is running). */
		const report = () => store.commit(dock.state.shown, 'user');
		/** The dock's `onLayoutCommit` after its own `resetLayout()`. */
		const reset = () => {
			dock.state.shown = DEFAULT;
			store.commit(DEFAULT, 'reset');
		};
		/** The page's mount effect. */
		const start = () => {
			mount(dock.api);
			void store.load();
		};
		const local = () => storage.getItem(`${KEY}:${SCOPE.owner}`);
		return { ...dock, target, store, provider, report, reset, start, local };
	}

	beforeEach(() => {
		vi.useFakeTimers();
	});
	afterEach(() => {
		vi.useRealTimers();
	});

	it('the cached custom layout, then a failed read: it stays shown, and nothing is written (Issue #1118)', async () => {
		const custom = { schema: 1, name: 'custom' };
		const w = wire({ local: custom, shown: custom, get: () => Promise.reject(new Error('down')) });
		w.start();
		await flushAsync();
		// A failed read is not "nothing saved": no default is asked for, the copy is kept.
		expect(w.state.restored).toEqual([]);
		w.report();
		await vi.advanceTimersByTimeAsync(2000);
		expect(w.provider.set).not.toHaveBeenCalled();
		expect(w.local()).toBe(JSON.stringify(custom));
	});

	it('a failed read, then onLoadError puts the default in with target.layout = defaultLayout: nothing is written (Issue #1118)', async () => {
		const custom = { schema: 1, name: 'custom' };
		const w = wire({ local: custom, shown: custom, get: () => Promise.reject(new Error('down')) });
		w.start();
		await flushAsync();
		// The app's `onLoadError`: the same route the store takes for its own default.
		w.target.layout = w.target.defaultLayout;
		expect(w.state.restored).toEqual([undefined]);
		w.queue[0].finish();
		await flushAsync();
		w.report();
		await vi.advanceTimersByTimeAsync(2000);
		expect(w.provider.set).not.toHaveBeenCalled();
		expect(w.provider.remove).not.toHaveBeenCalled();
	});

	it('the cached custom layout, then nothing saved: the default is shown and nothing is written', async () => {
		const custom = { schema: 1, name: 'custom' };
		const w = wire({ local: custom, shown: custom, get: async () => null });
		expect(w.target.initialLayout).toBe(JSON.stringify(custom));
		w.start();
		await flushAsync();
		expect(w.state.restored).toEqual([undefined]);
		w.report();
		w.queue[0].finish();
		await flushAsync();
		w.report();
		await vi.advanceTimersByTimeAsync(2000);
		expect(w.provider.set).not.toHaveBeenCalled();
		expect(w.local()).toBe(JSON.stringify({ ...DEFAULT, reconciled: true }));
	});

	it('a restore that rejects half-way is not written either', async () => {
		const custom = { schema: 1, name: 'custom' };
		const w = wire({ local: custom, shown: custom, get: async () => null });
		w.start();
		await flushAsync();
		w.queue[0].fail();
		await flushAsync();
		w.report();
		await vi.advanceTimersByTimeAsync(2000);
		expect(w.provider.set).not.toHaveBeenCalled();
	});

	it('a provider value reconciled by restoreLayout is not written back', async () => {
		const w = wire({ shown: DEFAULT, get: async () => '{"schema":1,"name":"remote"}' });
		w.start();
		await flushAsync();
		// The dock reports nothing while a restore is running.
		w.queue[0].finish();
		await flushAsync();
		w.report();
		await vi.advanceTimersByTimeAsync(2000);
		expect(w.provider.set).not.toHaveBeenCalled();
		expect(w.local()).toBe(JSON.stringify({ schema: 1, name: 'remote', reconciled: true }));
	});

	it('the cached value reconciled at mount is not written while the read is pending', async () => {
		let answer!: (v: string | null) => void;
		const w = wire({
			local: { schema: 1, name: 'cached' },
			shown: { schema: 1, name: 'cached', repaired: true },
			get: () => new Promise((resolve) => (answer = resolve))
		});
		w.start();
		await vi.advanceTimersByTimeAsync(2000);
		expect(w.provider.set).not.toHaveBeenCalled();
		answer(null);
		await flushAsync();
		w.queue[0].finish();
		await flushAsync();
		w.report();
		await vi.advanceTimersByTimeAsync(2000);
		expect(w.provider.set).not.toHaveBeenCalled();
	});

	it("a user's move after the default landed is still saved, and so is reset", async () => {
		const custom = { schema: 1, name: 'custom' };
		const w = wire({ local: custom, shown: custom, get: async () => null });
		w.start();
		await flushAsync();
		w.queue[0].finish();
		await flushAsync();
		w.report();
		w.state.shown = { schema: 1, name: 'moved' };
		w.report();
		await vi.advanceTimersByTimeAsync(600);
		expect(w.provider.set).toHaveBeenLastCalledWith(
			'dock.three-test',
			'{"schema":1,"name":"moved"}'
		);
		// "Reset layout": the dock installed the default itself and reports it; the store saves it.
		w.reset();
		await vi.advanceTimersByTimeAsync(600);
		expect(w.provider.set).toHaveBeenLastCalledWith('dock.three-test', JSON.stringify(DEFAULT));
		expect(w.state.restored).toEqual([undefined]);
	});

	it('a reset made while an install is running is not swallowed when the install lands', async () => {
		const custom = { schema: 1, name: 'custom' };
		const w = wire({ local: custom, shown: custom, get: async () => null });
		w.start();
		await flushAsync();
		w.reset();
		w.queue[0].finish();
		await flushAsync();
		w.report();
		await vi.advanceTimersByTimeAsync(600);
		expect(w.provider.set).toHaveBeenCalled();
	});

	it('beforeBaseline adjusts the default the dock mounted with, and again a default installed later - never a stored layout', async () => {
		const adjusted = { schema: 1, name: 'default', log: 'band' };
		const beforeBaseline = vi.fn((state: { shown: object }) => {
			state.shown = adjusted;
		});
		const fresh = wire({ shown: DEFAULT, get: async () => null, beforeBaseline });
		expect(beforeBaseline).not.toHaveBeenCalled();
		fresh.start();
		expect(beforeBaseline).toHaveBeenCalledTimes(1);
		await flushAsync();
		// What the app adjusted is the baseline: the dock's report of it is not a change to save.
		fresh.report();
		await vi.advanceTimersByTimeAsync(2000);
		expect(fresh.provider.set).not.toHaveBeenCalled();
		expect(fresh.local()).toBe(JSON.stringify(adjusted));

		const custom = { schema: 1, name: 'custom' };
		const stored = wire({ local: custom, shown: custom, get: async () => null, beforeBaseline });
		stored.start();
		expect(beforeBaseline).toHaveBeenCalledTimes(1);
		await flushAsync();
		// Nothing saved on the provider: the default is installed, then adjusted.
		stored.queue[0].finish();
		await flushAsync();
		expect(beforeBaseline).toHaveBeenCalledTimes(2);
		await vi.advanceTimersByTimeAsync(2000);
		expect(stored.provider.set).not.toHaveBeenCalled();
	});

	it('beforeBaseline also runs when the dock could not use a stored value and fell back to the default (PR #881 review)', async () => {
		const beforeBaseline = vi.fn();
		// At mount: the page tells `attach` what `onRestore` reported for the held value.
		const storage = memoryStorage();
		storage.setItem(`${KEY}:${SCOPE.owner}`, '{"schema":99}');
		const mounted = make();
		createDockLayoutStore({
			dock: mounted.target,
			storageKey: KEY,
			settingKey: 'dock.three-test',
			provider: () => ({ get: () => new Promise(() => {}), set: async () => {} }),
			defaultLayout: () => mounted.target.defaultLayout,
			beforeBaseline,
			storage,
			scope: SCOPE,
			isCurrent: () => true
		});
		expect(mounted.target.initialLayout).toBe('{"schema":99}');
		mounted.mount(fakeDock().api, 'default');
		expect(beforeBaseline).toHaveBeenCalledTimes(1);

		// After mount: `restoreLayout` answers `status: 'default'` for the provider's value.
		const { state, api } = fakeDock();
		const later = make();
		const provider = {
			get: vi.fn(async () => ({ value: '{"schema":99}' })),
			set: vi.fn(async () => {})
		};
		const store = createDockLayoutStore({
			dock: later.target,
			settingKey: 'dock.three-test',
			provider: () => provider,
			defaultLayout: () => later.target.defaultLayout,
			beforeBaseline
		});
		later.mount({
			layoutSnapshot: api.layoutSnapshot,
			restoreLayout: async () => {
				state.shown = DEFAULT;
				return { status: 'default', outcome: 'applied' };
			}
		});
		expect(beforeBaseline).toHaveBeenCalledTimes(2);
		// The dock starts from a custom layout the user made; the read then falls back.
		state.shown = { schema: 1, name: 'custom' };
		await store.load();
		await flushAsync();
		expect(beforeBaseline).toHaveBeenCalledTimes(3);
		await vi.advanceTimersByTimeAsync(2000);
		expect(provider.set).not.toHaveBeenCalled();
	});

	it.each(['refused', 'stale', 'invalid', 'unavailable', 'throws'])(
		'beforeBaseline does not run when the default was not put in (%s): the earlier layout stays (PR #881 review)',
		async (outcome) => {
			const beforeBaseline = vi.fn();
			const custom = { schema: 1, name: 'custom' };
			for (const value of [null, '{"schema":99}']) {
				beforeBaseline.mockClear();
				const { api } = fakeDock(custom);
				const { target, mount } = make();
				const provider = {
					get: vi.fn(async () => ({ value })),
					set: vi.fn(async () => {})
				};
				const storage = memoryStorage();
				storage.setItem(`${KEY}:${SCOPE.owner}`, JSON.stringify(custom));
				const store = createDockLayoutStore({
					dock: target,
					storageKey: KEY,
					settingKey: 'dock.three-test',
					provider: () => provider,
					defaultLayout: () => target.defaultLayout,
					beforeBaseline,
					storage,
					scope: SCOPE,
					isCurrent: () => true
				});
				const restoreLayout = vi.fn(async () => {
					if (outcome === 'throws') throw new Error('restore failed');
					// The dock's guard said no: `custom` is still what is shown.
					return { status: 'default', outcome };
				});
				mount({ layoutSnapshot: api.layoutSnapshot, restoreLayout }, 'restored');
				await store.load();
				await flushAsync();
				expect(restoreLayout).toHaveBeenCalledTimes(1);
				expect(beforeBaseline).not.toHaveBeenCalled();
				await vi.advanceTimersByTimeAsync(2000);
				expect(provider.set).not.toHaveBeenCalled();
			}
		}
	);
});
