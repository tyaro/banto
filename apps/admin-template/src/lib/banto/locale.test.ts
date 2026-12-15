/**
 * locale.ts: the custom Paraglide strategy must never write the provider just
 * because a page was opened, the page's language is fixed for the page load,
 * and `syncLocaleFromProvider` reloads at most once and never mid-work.
 * Node environment - localStorage, `<html>` and `location` are small fakes;
 * `vi.resetModules()` + a fresh import stands for "a new page load".
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type Handler = {
	getLocale: () => string | undefined;
	setLocale: (l: string) => void | Promise<void>;
};

const mocks = vi.hoisted(() => ({
	get: vi.fn<(key: string) => Promise<string | null>>(),
	set: vi.fn<(key: string, value: string) => Promise<void>>(),
	settled: { value: true },
	generation: { value: 1 },
	unsaved: { value: false },
	handler: { current: undefined as unknown }
}));

vi.mock('./setup', () => ({
	getUiSettings: () => ({
		get: async (key: string) => ({ value: await mocks.get(key), revision: 'rev' }),
		set: async (key: string, value: string) => {
			await mocks.set(key, value);
			return { revision: 'rev' };
		}
	})
}));
vi.mock('./navigationSettled.svelte', () => ({ isNavigationSettled: () => mocks.settled.value }));
vi.mock('@banto/forms', () => ({ hasUnsavedChanges: () => mocks.unsaved.value }));
vi.mock('@banto/admin-core', () => ({
	getSessionController: () => ({ snapshot: { generation: mocks.generation.value } })
}));
vi.mock('#lib/paraglide/runtime.js', () => ({
	isLocale: (v: unknown) => v === 'ja' || v === 'en',
	defineCustomClientStrategy: (_name: string, h: unknown) => {
		mocks.handler.current = h;
	}
}));

const reload = vi.fn();
let store: Map<string, string>;
let readBackBroken = false;
const root = { lang: '' };

/** A new page load: fresh module state, same localStorage. */
async function loadPage() {
	vi.resetModules();
	const mod = await import('./locale');
	return { mod, handler: mocks.handler.current as Handler };
}

beforeEach(() => {
	store = new Map();
	readBackBroken = false;
	root.lang = '';
	mocks.get.mockReset().mockResolvedValue(null);
	mocks.set.mockReset().mockResolvedValue(undefined);
	mocks.settled.value = true;
	mocks.generation.value = 1;
	mocks.unsaved.value = false;
	reload.mockReset();
	vi.stubGlobal('localStorage', {
		getItem: (k: string) => (readBackBroken ? null : (store.get(k) ?? null)),
		setItem: (k: string, v: string) => void store.set(k, v)
	});
	vi.stubGlobal('document', { documentElement: root });
	vi.stubGlobal('location', { reload });
	vi.useFakeTimers();
});
afterEach(() => {
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

describe('strategy getLocale / setLocale', () => {
	it('defaults to ja and returns undefined without localStorage (server)', async () => {
		const { handler } = await loadPage();
		expect(handler.getLocale()).toBe('ja');
		vi.stubGlobal('localStorage', undefined);
		const server = await loadPage();
		expect(server.handler.getLocale()).toBeUndefined();
	});

	it('does not write the provider for the initial setLocale (same as the page)', async () => {
		store.set('banto.locale', 'en');
		const { handler } = await loadPage();
		expect(handler.getLocale()).toBe('en');
		await handler.setLocale('en'); // what Paraglide's first getLocale() does
		expect(mocks.set).not.toHaveBeenCalled();
	});

	it('writes once on a real switch and resolves only after the save finished', async () => {
		const { handler } = await loadPage();
		handler.getLocale();
		let finishSave!: () => void;
		mocks.set.mockImplementation(() => new Promise<void>((r) => (finishSave = r)));
		let resolved = false;
		const p = Promise.resolve(handler.setLocale('en')).then(() => (resolved = true));
		await vi.advanceTimersByTimeAsync(10);
		expect(resolved).toBe(false);
		expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'en');
		expect(store.get('banto.locale')).toBe('en');
		expect(root.lang).toBe('en');
		expect(handler.getLocale()).toBe('en');
		finishSave();
		await p;
		expect(resolved).toBe(true);
	});

	it('swallows a failed save', async () => {
		const { handler } = await loadPage();
		mocks.set.mockRejectedValue(new Error('401'));
		await expect(handler.setLocale('en')).resolves.toBeUndefined();
	});

	it('gives up waiting for an unresponsive save after about 2 s', async () => {
		const { handler } = await loadPage();
		mocks.set.mockImplementation(() => new Promise<void>(() => {}));
		let resolved = false;
		void Promise.resolve(handler.setLocale('en')).then(() => (resolved = true));
		await vi.advanceTimersByTimeAsync(1900);
		expect(resolved).toBe(false);
		await vi.advanceTimersByTimeAsync(200);
		expect(resolved).toBe(true);
	});

	it('keeps the page language when localStorage changes from outside', async () => {
		store.set('banto.locale', 'ja');
		const { handler } = await loadPage();
		expect(handler.getLocale()).toBe('ja');
		store.set('banto.locale', 'en'); // another tab, or the sync
		expect(handler.getLocale()).toBe('ja');
	});
});

describe('syncLocaleFromProvider', () => {
	/** Runs the sync to completion (timers + microtasks). */
	async function runSync(mod: typeof import('./locale'), generation = 1) {
		const p = mod.syncLocaleFromProvider(generation);
		await vi.advanceTimersByTimeAsync(20);
		await p;
	}

	it('reloads once when the saved locale differs, never writes the provider', async () => {
		const { mod, handler } = await loadPage();
		handler.getLocale(); // page = ja
		mocks.get.mockResolvedValue('en');
		await runSync(mod);
		expect(store.get('banto.locale')).toBe('en');
		expect(reload).toHaveBeenCalledTimes(1);
		expect(mocks.set).not.toHaveBeenCalled();
		expect(handler.getLocale()).toBe('ja'); // this page stays as it was
	});

	it('does nothing when the saved locale equals the page locale', async () => {
		store.set('banto.locale', 'en');
		const { mod } = await loadPage();
		mocks.get.mockResolvedValue('en');
		await runSync(mod);
		expect(reload).not.toHaveBeenCalled();
	});

	it.each([null, 'fr', ''])('ignores an unusable saved value (%j)', async (value) => {
		const { mod } = await loadPage();
		mocks.get.mockResolvedValue(value);
		await runSync(mod);
		expect(reload).not.toHaveBeenCalled();
		expect(store.has('banto.locale')).toBe(false);
	});

	it('ignores a failed read', async () => {
		const { mod } = await loadPage();
		mocks.get.mockRejectedValue(new Error('offline'));
		await runSync(mod);
		expect(reload).not.toHaveBeenCalled();
	});

	it('does nothing when the reply is slower than 3 s', async () => {
		const { mod } = await loadPage();
		mocks.get.mockImplementation(() => new Promise((r) => setTimeout(() => r('en'), 4000)));
		const p = mod.syncLocaleFromProvider(1);
		await vi.advanceTimersByTimeAsync(5000);
		await p;
		expect(reload).not.toHaveBeenCalled();
		expect(store.has('banto.locale')).toBe(false);
	});

	it('does nothing when the user switched the language while reading', async () => {
		const { mod, handler } = await loadPage();
		let reply!: (v: string) => void;
		mocks.get.mockImplementation(() => new Promise<string>((r) => (reply = r)));
		const p = mod.syncLocaleFromProvider(1);
		await vi.advanceTimersByTimeAsync(10);
		void handler.setLocale('en');
		reply('en');
		await vi.advanceTimersByTimeAsync(20);
		await p;
		expect(reload).not.toHaveBeenCalled();
	});

	it('does nothing when the session generation moved while reading', async () => {
		const { mod } = await loadPage();
		let reply!: (v: string) => void;
		mocks.get.mockImplementation(() => new Promise<string>((r) => (reply = r)));
		const p = mod.syncLocaleFromProvider(1);
		await vi.advanceTimersByTimeAsync(10);
		mocks.generation.value = 2;
		reply('en');
		await vi.advanceTimersByTimeAsync(20);
		await p;
		expect(reload).not.toHaveBeenCalled();
	});

	it('acts only on the first call per generation, again for a new one', async () => {
		const { mod } = await loadPage();
		mocks.get.mockResolvedValue('en');
		await runSync(mod, 1);
		await runSync(mod, 1);
		expect(mocks.get).toHaveBeenCalledTimes(1);
		expect(reload).toHaveBeenCalledTimes(1);
		mocks.generation.value = 2;
		await runSync(mod, 2);
		expect(mocks.get).toHaveBeenCalledTimes(2);
	});

	it('does not reload when localStorage does not read back (no reload loop)', async () => {
		const { mod } = await loadPage();
		readBackBroken = true;
		mocks.get.mockResolvedValue('en');
		await runSync(mod);
		expect(reload).not.toHaveBeenCalled();
	});

	it('does not reload over unsaved input typed while reading; the next load adopts it', async () => {
		const { mod, handler } = await loadPage();
		let reply!: (v: string) => void;
		mocks.get.mockImplementation(() => new Promise<string>((r) => (reply = r)));
		const p = mod.syncLocaleFromProvider(1);
		await vi.advanceTimersByTimeAsync(10);
		mocks.unsaved.value = true;
		reply('en');
		await vi.advanceTimersByTimeAsync(20);
		await p;
		expect(reload).not.toHaveBeenCalled();
		expect(handler.getLocale()).toBe('ja'); // this page stays as it was
		const next = await loadPage();
		expect(next.handler.getLocale()).toBe('en');
	});

	it('does not reload over input typed while waiting for a navigation to end', async () => {
		const { mod } = await loadPage();
		mocks.settled.value = false;
		mocks.get.mockResolvedValue('en');
		const p = mod.syncLocaleFromProvider(1);
		await vi.advanceTimersByTimeAsync(200);
		mocks.unsaved.value = true;
		mocks.settled.value = true;
		await vi.advanceTimersByTimeAsync(100);
		await p;
		expect(reload).not.toHaveBeenCalled();
	});

	it('waits for a running navigation to end before reloading', async () => {
		const { mod } = await loadPage();
		mocks.settled.value = false;
		mocks.get.mockResolvedValue('en');
		const p = mod.syncLocaleFromProvider(1);
		await vi.advanceTimersByTimeAsync(500);
		expect(reload).not.toHaveBeenCalled();
		mocks.settled.value = true;
		await vi.advanceTimersByTimeAsync(100);
		await p;
		expect(reload).toHaveBeenCalledTimes(1);
	});
});
