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
	/** The options of every `set` (kept apart so the call checks above stay short). */
	setOptions: [] as unknown[],
	superseded: { value: false },
	/** Who a fresh session check finds (undefined = the same as the snapshot). */
	actualOwner: { value: undefined as string | undefined },
	settled: { value: true },
	generation: { value: 1 },
	owner: { value: 'u1' as string | null },
	/** What the provider's `sessionGuard` compares (the auth token). */
	token: { value: 't1' },
	unsaved: { value: false },
	handler: { current: undefined as unknown }
}));

vi.mock('./setup', () => ({
	getUiSettings: () => ({
		sessionGuard: () => {
			const captured = mocks.token.value;
			return () => mocks.token.value === captured;
		},
		get: async (key: string) => ({ value: await mocks.get(key), revision: 'rev' }),
		set: async (key: string, value: string, options?: unknown) => {
			mocks.setOptions.push(options);
			await mocks.set(key, value);
			return mocks.superseded.value ? { revision: null, superseded: true } : { revision: 'rev' };
		}
	})
}));
vi.mock('./navigationSettled.svelte', () => ({ isNavigationSettled: () => mocks.settled.value }));
vi.mock('@banto/forms', () => ({ hasUnsavedChanges: () => mocks.unsaved.value }));
vi.mock('@banto/admin-core', () => ({
	uiSettingConflict: (e: unknown) =>
		e instanceof Error && e.message === 'conflict' ? { value: 'ja', revision: 'r2' } : null,
	getSessionController: () => ({
		snapshot: { generation: mocks.generation.value, owner: mocks.owner.value },
		resolve: async () => ({
			outcome: 'confirmed',
			snapshot: { owner: mocks.actualOwner.value ?? mocks.owner.value }
		})
	})
}));
vi.mock('#lib/paraglide/runtime.js', () => ({
	baseLocale: 'en',
	isLocale: (v: unknown) => v === 'ja' || v === 'en',
	getLocale: () => (mocks.handler.current as Handler).getLocale(),
	defineCustomClientStrategy: (_name: string, h: unknown) => {
		mocks.handler.current = h;
	}
}));

const reload = vi.fn();
let store: Map<string, string>;
let readBackBroken = false;
const root = { lang: '' };
let session: Map<string, string>;
let listeners: Map<string, Set<(e: unknown) => void>>;
/** Fires `type` on the document like a capture listener would see it. */
function fire(type: string) {
	for (const l of listeners.get(type) ?? []) l({ type });
}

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
	mocks.setOptions.length = 0;
	mocks.superseded.value = false;
	mocks.actualOwner.value = undefined;
	mocks.owner.value = 'u1';
	mocks.token.value = 't1';
	mocks.unsaved.value = false;
	reload.mockReset();
	vi.stubGlobal('localStorage', {
		getItem: (k: string) => (readBackBroken ? null : (store.get(k) ?? null)),
		setItem: (k: string, v: string) => void store.set(k, v),
		removeItem: (k: string) => void store.delete(k)
	});
	session = new Map();
	listeners = new Map();
	vi.stubGlobal('sessionStorage', {
		getItem: (k: string) => session.get(k) ?? null,
		setItem: (k: string, v: string) => void session.set(k, v),
		removeItem: (k: string) => void session.delete(k)
	});
	vi.stubGlobal('document', {
		documentElement: root,
		addEventListener: (t: string, l: (e: unknown) => void) => {
			if (!listeners.has(t)) listeners.set(t, new Set());
			listeners.get(t)!.add(l);
		},
		removeEventListener: (t: string, l: (e: unknown) => void) => void listeners.get(t)?.delete(l)
	});
	vi.stubGlobal('location', { reload });
	vi.useFakeTimers();
});
afterEach(() => {
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

/** Runs the sync to completion (timers + microtasks). */
async function runSync(mod: typeof import('./locale'), generation = 1) {
	const p = mod.syncLocaleFromProvider(generation);
	await vi.advanceTimersByTimeAsync(20);
	await p;
}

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

	it('keeps an unsaved choice across a reload when the save failed', async () => {
		const { handler } = await loadPage();
		mocks.set.mockRejectedValue(new Error('offline'));
		await handler.setLocale('en');
		expect(JSON.parse(session.get('banto.locale.pending')!)).toMatchObject({
			locale: 'en',
			owner: 'u1'
		});
	});

	it('clears the unsaved record once the save succeeded, not before', async () => {
		const { handler } = await loadPage();
		let finishSave!: () => void;
		mocks.set.mockImplementation(() => new Promise<void>((r) => (finishSave = r)));
		const p = Promise.resolve(handler.setLocale('en'));
		await vi.advanceTimersByTimeAsync(10);
		expect(session.has('banto.locale.pending')).toBe(true);
		finishSave();
		await p;
		expect(session.has('banto.locale.pending')).toBe(false);
	});

	it('keeps the record when the write was superseded (never sent)', async () => {
		const { handler } = await loadPage();
		mocks.superseded.value = true;
		await handler.setLocale('en');
		expect(session.has('banto.locale.pending')).toBe(true);
	});

	it('does not save with a credential replaced since the load confirmed the session', async () => {
		const { mod, handler } = await loadPage();
		await runSync(mod);
		mocks.token.value = 't2'; // another tab; this tab's snapshot still says u1
		await handler.setLocale('en');
		expect(mocks.set).not.toHaveBeenCalled();
		expect(session.has('banto.locale.pending')).toBe(true);
	});

	it('remembers nothing without a user key, and survives an unusable sessionStorage', async () => {
		const { handler } = await loadPage();
		mocks.owner.value = null;
		await handler.setLocale('en');
		expect(session.size).toBe(0);
		expect(mocks.set).toHaveBeenCalledTimes(1);
		vi.stubGlobal('sessionStorage', {
			getItem: () => {
				throw new Error('denied');
			},
			setItem: () => {
				throw new Error('denied');
			},
			removeItem: () => {
				throw new Error('denied');
			}
		});
		mocks.owner.value = 'u1';
		await expect(Promise.resolve(handler.setLocale('ja'))).resolves.toBeUndefined();
		expect(mocks.set).toHaveBeenLastCalledWith('ui.locale', 'ja');
	});

	describe('quick successive switches', () => {
		it('writes in order and no returned promise resolves before the newest save finished', async () => {
			store.set('banto.locale', 'en');
			const { handler } = await loadPage();
			handler.getLocale(); // page = en
			const finish: Array<() => void> = [];
			mocks.set.mockImplementation(() => new Promise<void>((r) => finish.push(r)));
			const resolvedAt: string[] = [];
			const first = Promise.resolve(handler.setLocale('ja')).then(() => resolvedAt.push('first'));
			const second = Promise.resolve(handler.setLocale('en')).then(() => resolvedAt.push('second'));
			await vi.advanceTimersByTimeAsync(10);
			expect(mocks.set).toHaveBeenCalledTimes(1); // the second waits for the first
			expect(mocks.set).toHaveBeenLastCalledWith('ui.locale', 'ja');
			finish[0]();
			await vi.advanceTimersByTimeAsync(10);
			expect(resolvedAt).toEqual([]); // the first save is over, the newest is not
			expect(mocks.set).toHaveBeenLastCalledWith('ui.locale', 'en');
			finish[1]();
			await Promise.all([first, second]);
			expect(resolvedAt).toHaveLength(2);
			expect(session.has('banto.locale.pending')).toBe(false);
		});

		it('keeps the newest choice recorded when only the earlier save succeeded', async () => {
			store.set('banto.locale', 'en');
			const { handler } = await loadPage();
			handler.getLocale();
			mocks.set.mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('x'));
			await Promise.all([
				Promise.resolve(handler.setLocale('ja')),
				Promise.resolve(handler.setLocale('en'))
			]);
			expect(JSON.parse(session.get('banto.locale.pending')!).locale).toBe('en');
		});

		it.each([
			['the snapshot changed', () => (mocks.generation.value = 2)],
			[
				'another tab replaced the token (snapshot not updated yet)',
				() => (mocks.token.value = 't2')
			]
		])('does not send a queued choice to another session: %s', async (_name, change) => {
			mocks.owner.value = null; // the check must not depend on a known owner
			store.set('banto.locale', 'en');
			const { handler } = await loadPage();
			handler.getLocale();
			let finishFirst!: () => void;
			mocks.set.mockImplementation(() => new Promise<void>((r) => (finishFirst = r)));
			const first = Promise.resolve(handler.setLocale('ja'));
			const second = Promise.resolve(handler.setLocale('en'));
			await vi.advanceTimersByTimeAsync(10);
			change();
			finishFirst();
			await Promise.all([first, second]);
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'ja');
		});

		it('still resolves about 2 s after the newest switch when a save never answers', async () => {
			store.set('banto.locale', 'en');
			const { handler } = await loadPage();
			handler.getLocale();
			mocks.set.mockImplementation(() => new Promise<void>(() => {}));
			let resolved = 0;
			void Promise.resolve(handler.setLocale('ja')).then(() => resolved++);
			await vi.advanceTimersByTimeAsync(1000);
			void Promise.resolve(handler.setLocale('en')).then(() => resolved++);
			await vi.advanceTimersByTimeAsync(1900);
			expect(resolved).toBe(0);
			await vi.advanceTimersByTimeAsync(200);
			expect(resolved).toBe(2);
		});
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

	describe('an unsaved choice from before a reload', () => {
		const keep = (locale: string, owner = 'u1') =>
			session.set('banto.locale.pending', JSON.stringify({ locale, owner, choice: 'c1' }));

		it('is retried instead of adopting the stale saved value; success clears it', async () => {
			store.set('banto.locale', 'en');
			keep('en');
			const { mod, handler } = await loadPage();
			mocks.get.mockResolvedValue('ja'); // the stale value the failed save left behind
			await runSync(mod);
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'en');
			expect(reload).not.toHaveBeenCalled();
			expect(store.get('banto.locale')).toBe('en');
			expect(handler.getLocale()).toBe('en');
			expect(session.has('banto.locale.pending')).toBe(false);
		});

		it('stays recorded and on the page language when the retry fails', async () => {
			store.set('banto.locale', 'en');
			keep('en');
			const { mod, handler } = await loadPage();
			mocks.set.mockRejectedValue(new Error('offline'));
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(reload).not.toHaveBeenCalled();
			expect(handler.getLocale()).toBe('en');
			expect(store.get('banto.locale')).toBe('en');
			expect(session.has('banto.locale.pending')).toBe(true);
		});

		it('wins over a stale value another tab put into the shared cache', async () => {
			store.set('banto.locale.choice.u1', 'c1');
			store.set('banto.locale', 'ja'); // another tab adopted the stale saved value
			keep('en');
			const { mod } = await loadPage();
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'en');
			expect(store.get('banto.locale')).toBe('en');
			expect(reload).toHaveBeenCalledTimes(1);
		});

		it('does not reload over typed input to restore the choice', async () => {
			keep('en');
			const { mod } = await loadPage(); // page = ja
			mocks.settled.value = false;
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(100);
			fire('input');
			mocks.settled.value = true;
			await vi.advanceTimersByTimeAsync(100);
			await p;
			expect(reload).not.toHaveBeenCalled();
			expect(store.get('banto.locale')).toBe('en');
		});

		it('gives way to a switch in another tab while the retry is still reading', async () => {
			store.set('banto.locale.choice.u1', 'c1');
			store.set('banto.locale', 'en');
			keep('en');
			const { mod } = await loadPage();
			let reply!: (v: string) => void;
			mocks.get.mockImplementation(() => new Promise<string>((r) => (reply = r)));
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(10);
			store.set('banto.locale.choice.u1', 'c2'); // the other tab chose Japanese
			store.set('banto.locale', 'ja');
			reply('ja');
			await vi.advanceTimersByTimeAsync(20);
			await p;
			expect(mocks.set).not.toHaveBeenCalled();
			expect(store.get('banto.locale')).toBe('ja');
			expect(reload).not.toHaveBeenCalled();
		});

		it('gives way to a switch in another tab during the navigation wait after the retry', async () => {
			store.set('banto.locale.choice.u1', 'c1');
			keep('en');
			const { mod } = await loadPage(); // page = ja
			mocks.settled.value = false;
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(200);
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'en');
			store.set('banto.locale.choice.u1', 'c2');
			store.set('banto.locale', 'ja');
			mocks.settled.value = true;
			await vi.advanceTimersByTimeAsync(100);
			await p;
			expect(store.get('banto.locale')).toBe('ja');
			expect(reload).not.toHaveBeenCalled();
		});

		it('writes conditionally, and a value stored meanwhile wins over the retry', async () => {
			store.set('banto.locale', 'en');
			keep('en');
			const { mod } = await loadPage();
			mocks.get.mockResolvedValue('ja');
			mocks.set.mockRejectedValue(new Error('conflict'));
			await runSync(mod);
			expect(mocks.setOptions).toEqual([{ ifRevision: 'rev' }]);
			expect(session.has('banto.locale.pending')).toBe(false);
			expect(store.get('banto.locale')).toBe('ja'); // the newer value is adopted
			expect(reload).toHaveBeenCalledTimes(1);
		});

		it('does not write after a read that outlived the save turn', async () => {
			store.set('banto.locale', 'en');
			keep('en');
			const { mod } = await loadPage();
			mocks.get.mockImplementation(() => new Promise((r) => setTimeout(() => r('ja'), 2500)));
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(4000);
			await p;
			expect(mocks.set).not.toHaveBeenCalled();
			expect(session.has('banto.locale.pending')).toBe(true);
		});

		it('gives way to a later switch of the same user in another tab', async () => {
			store.set('banto.locale.choice.u1', 'c2');
			store.set('banto.locale', 'ja');
			keep('en');
			const { mod } = await loadPage();
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(mocks.set).not.toHaveBeenCalled();
			expect(session.has('banto.locale.pending')).toBe(false);
			expect(reload).not.toHaveBeenCalled();
		});

		it("notices this user's later switch even after another user switched too", async () => {
			store.set('banto.locale.choice.u1', 'c2');
			store.set('banto.locale.choice.u2', 'c3');
			keep('en');
			const { mod } = await loadPage();
			await runSync(mod);
			expect(mocks.set).not.toHaveBeenCalled();
			expect(session.has('banto.locale.pending')).toBe(false);
		});

		it('is not written when the credential already belongs to another user', async () => {
			store.set('banto.locale', 'en');
			keep('en');
			mocks.actualOwner.value = 'u2'; // token replaced, snapshot not updated yet
			const { mod } = await loadPage();
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(mocks.set).not.toHaveBeenCalled();
			expect(session.has('banto.locale.pending')).toBe(true);
		});

		it("is not affected by another user's switch in another tab", async () => {
			store.set('banto.locale.choice.u2', 'c2');
			keep('en');
			const { mod } = await loadPage();
			await runSync(mod);
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'en');
		});

		it('keeps the newest record when a retry of the same language succeeds late', async () => {
			store.set('banto.locale', 'en');
			keep('en');
			const { mod, handler } = await loadPage();
			handler.getLocale();
			let finishRetry!: () => void;
			mocks.set
				.mockImplementationOnce(() => new Promise<void>((r) => (finishRetry = r)))
				.mockResolvedValueOnce(undefined) // ja
				.mockRejectedValueOnce(new Error('offline')); // the newest en
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(10);
			const switches = [handler.setLocale('ja'), handler.setLocale('en')];
			finishRetry();
			await vi.advanceTimersByTimeAsync(100);
			await Promise.all([p, ...switches]);
			expect(mocks.set.mock.calls.map((c) => c[1])).toEqual(['en', 'ja', 'en']);
			expect(JSON.parse(session.get('banto.locale.pending')!).locale).toBe('en');
		});

		it("drops another user's record without writing it, then syncs normally", async () => {
			store.set('banto.locale', 'en');
			keep('en', 'someone-else');
			const { mod } = await loadPage();
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(mocks.set).not.toHaveBeenCalled();
			expect(session.has('banto.locale.pending')).toBe(false);
			expect(reload).toHaveBeenCalledTimes(1); // the saved value is adopted as usual
		});

		it('is ignored (and nothing written) when the user cannot be identified', async () => {
			store.set('banto.locale', 'en');
			keep('en');
			mocks.owner.value = null;
			const { mod } = await loadPage();
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(mocks.set).not.toHaveBeenCalled();
		});
	});

	describe('localStorage and the session', () => {
		it('is not written when the credential changed while reading', async () => {
			const { mod } = await loadPage();
			let reply!: (v: string) => void;
			mocks.get.mockImplementation(() => new Promise<string>((r) => (reply = r)));
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(10);
			mocks.token.value = 't2'; // the snapshot (generation) has not noticed yet
			reply('en');
			await vi.advanceTimersByTimeAsync(20);
			await p;
			expect(store.has('banto.locale')).toBe(false);
			expect(reload).not.toHaveBeenCalled();
		});

		it('is not written when the session generation changed during the navigation wait', async () => {
			const { mod } = await loadPage();
			mocks.settled.value = false;
			mocks.get.mockResolvedValue('en');
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(200);
			expect(store.has('banto.locale')).toBe(false); // not before the wait is over
			mocks.generation.value = 2;
			mocks.settled.value = true;
			await vi.advanceTimersByTimeAsync(100);
			await p;
			expect(store.has('banto.locale')).toBe(false);
			expect(reload).not.toHaveBeenCalled();
		});

		it('is not written and no reload happens when the user switched during the navigation wait', async () => {
			store.set('banto.locale', 'en');
			const { mod, handler } = await loadPage();
			handler.getLocale(); // page = en
			mocks.settled.value = false;
			mocks.get.mockResolvedValue('ja');
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(200);
			void handler.setLocale('ja'); // a real switch
			mocks.settled.value = true;
			await vi.advanceTimersByTimeAsync(100);
			await p;
			expect(reload).not.toHaveBeenCalled();
		});

		it('is corrected, without a reload, when the saved value equals the page but localStorage differs', async () => {
			store.set('banto.locale', 'en');
			const { mod, handler } = await loadPage();
			handler.getLocale(); // page = en
			store.set('banto.locale', 'ja'); // e.g. another tab changed it
			mocks.get.mockResolvedValue('en');
			await runSync(mod);
			expect(store.get('banto.locale')).toBe('en');
			expect(reload).not.toHaveBeenCalled();
		});
	});

	describe('typing on a screen the unsaved check does not know', () => {
		it.each(['input', 'change'])('a %s event during the sync stops the reload', async (type) => {
			const { mod, handler } = await loadPage();
			let reply!: (v: string) => void;
			mocks.get.mockImplementation(() => new Promise<string>((r) => (reply = r)));
			const p = mod.syncLocaleFromProvider(1);
			await vi.advanceTimersByTimeAsync(10);
			fire(type);
			reply('en');
			await vi.advanceTimersByTimeAsync(20);
			await p;
			expect(reload).not.toHaveBeenCalled();
			expect(store.get('banto.locale')).toBe('en'); // the next load shows it
			expect(handler.getLocale()).toBe('ja');
		});

		it('removes its listeners when the sync ends, however it ends', async () => {
			const { mod } = await loadPage();
			mocks.get.mockResolvedValue('en');
			await runSync(mod, 1);
			mocks.get.mockRejectedValue(new Error('offline'));
			mocks.generation.value = 2;
			await runSync(mod, 2);
			mocks.get.mockImplementation(() => new Promise<string>(() => {}));
			mocks.generation.value = 3;
			const p = mod.syncLocaleFromProvider(3);
			await vi.advanceTimersByTimeAsync(4000); // the read times out
			await p;
			expect([...listeners.values()].every((set) => set.size === 0)).toBe(true);
		});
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

describe('a language the administrator added (#1266)', () => {
	const FR = { code: 'fr', name: 'Français', fallbackLocale: 'en' };
	const DE = { code: 'de', name: 'Deutsch', fallbackLocale: 'ja' };

	/** A new page load whose start-up read answered `languages` (what `bantoReady` does before any route renders). */
	async function loadPageWith(languages: (typeof FR)[]) {
		const page = await loadPage();
		const language = await import('./displayLanguage');
		const overrides = await import('./messageOverrides');
		language.setAddedLanguages(languages);
		return { ...page, language, overrides };
	}

	describe('starting', () => {
		it('starts in the remembered fallback locale, then shows the language once the list is there', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			const { mod, handler } = await loadPage();
			expect(handler.getLocale()).toBe('en');
			await handler.setLocale('en'); // what Paraglide's first getLocale() does
			mod.initLocale();
			expect(root.lang).toBe('en');
			const language = await import('./displayLanguage');
			language.setAddedLanguages([FR]);
			expect(handler.getLocale()).toBe('en');
			expect(root.lang).toBe('fr');
			expect(mod.selectedLanguage()).toBe('fr');
			expect(store.get('banto.locale')).toBe('fr');
			expect(mocks.set).not.toHaveBeenCalled();
			expect(session.has('banto.locale.pending')).toBe(false);
		});

		it('the list wins over the hint when the fallback locale changed, and corrects the hint', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'ja');
			const { handler } = await loadPage();
			expect(handler.getLocale()).toBe('ja');
			const language = await import('./displayLanguage');
			language.setAddedLanguages([FR]);
			expect(handler.getLocale()).toBe('en');
			expect(store.get('banto.locale.fallback')).toBe('en');
			expect(mocks.set).not.toHaveBeenCalled();
		});

		it.each([undefined, 'fr', '', 'xx-broken'])(
			'without a usable hint (%j) it starts in ja',
			async (hint) => {
				store.set('banto.locale', 'fr');
				if (hint !== undefined) store.set('banto.locale.fallback', hint);
				const { handler } = await loadPage();
				expect(handler.getLocale()).toBe('ja');
			}
		);

		it('tells the override hook, so the texts of the language come first', async () => {
			store.set('banto.locale', 'fr');
			const { overrides } = await loadPageWith([FR]);
			overrides.setMessageOverrides({ fr: { a: 'fr-a' }, en: { a: 'en-a', b: 'en-b' } });
			expect(overrides.overrideMessage('a', 'en')).toBe('fr-a');
			expect(overrides.overrideMessage('b', 'en')).toBe('en-b');
			expect(overrides.overrideMessage('a', 'en', undefined, 'en')).toBe('en-a');
		});

		it('writes nothing new for a standard language', async () => {
			store.set('banto.locale', 'en');
			const { handler, mod } = await loadPageWith([FR]);
			expect(handler.getLocale()).toBe('en');
			expect(mod.selectedLanguage()).toBe('en');
			expect([...store.keys()]).toEqual(['banto.locale']);
		});

		it('leaves out entries this build cannot show', async () => {
			const { language } = await loadPageWith([
				FR,
				{ code: 'en', name: 'Not English', fallbackLocale: 'ja' },
				{ code: 'it', name: 'Italiano', fallbackLocale: 'fr' },
				{ code: 'FR-fr', name: 'x', fallbackLocale: 'en' },
				{ code: 'es', name: ' ', fallbackLocale: 'ja' }
			]);
			expect(language.addedLanguageChoices()).toEqual([
				{ code: 'fr', name: 'Français' },
				{ code: 'es', name: 'es' }
			]);
		});
	});

	describe('switchLanguage', () => {
		it('chooses an added language: cache, hint, one save, then the reload', async () => {
			const { mod, handler } = await loadPageWith([FR]);
			expect(handler.getLocale()).toBe('ja');
			let finishSave!: () => void;
			mocks.set.mockImplementation(() => new Promise<void>((r) => (finishSave = r)));
			const done = mod.switchLanguage('fr');
			await vi.advanceTimersByTimeAsync(10);
			expect(reload).not.toHaveBeenCalled(); // waits for the save
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'fr');
			expect(store.get('banto.locale')).toBe('fr');
			expect(store.get('banto.locale.fallback')).toBe('en');
			expect(root.lang).toBe('fr');
			expect(handler.getLocale()).toBe('en');
			expect(JSON.parse(session.get('banto.locale.pending')!)).toMatchObject({ locale: 'fr' });
			finishSave();
			await done;
			expect(reload).toHaveBeenCalledTimes(1);
			expect(session.has('banto.locale.pending')).toBe(false);
		});

		it('switches to the standard language that is the fallback of the current one', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			const { mod, handler } = await loadPageWith([FR]);
			expect(handler.getLocale()).toBe('en');
			// Paraglide's own setLocale('en') is the no-op of a page load here ...
			await handler.setLocale('en');
			expect(mocks.set).not.toHaveBeenCalled();
			expect(store.get('banto.locale')).toBe('fr');
			// ... so the picker goes through switchLanguage.
			await mod.switchLanguage('en');
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'en');
			expect(store.get('banto.locale')).toBe('en');
			expect(store.has('banto.locale.fallback')).toBe(false);
			expect(root.lang).toBe('en');
			expect(mod.selectedLanguage()).toBe('en');
			expect(reload).toHaveBeenCalledTimes(1);
		});

		it('switches between two standard languages like setLocale does', async () => {
			const { mod, handler } = await loadPageWith([]);
			await mod.switchLanguage('en');
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'en');
			expect(store.get('banto.locale')).toBe('en');
			expect(handler.getLocale()).toBe('en');
			expect(reload).toHaveBeenCalledTimes(1);
		});

		it('gives up waiting for an unresponsive save after about 2 s, then reloads', async () => {
			const { mod } = await loadPageWith([FR]);
			mocks.set.mockImplementation(() => new Promise<void>(() => {}));
			void mod.switchLanguage('fr');
			await vi.advanceTimersByTimeAsync(1900);
			expect(reload).not.toHaveBeenCalled();
			await vi.advanceTimersByTimeAsync(200);
			expect(reload).toHaveBeenCalledTimes(1);
		});

		it.each(['ja', 'de', 'xx', ''])(
			'does nothing for %j (chosen already, or not selectable)',
			async (code) => {
				const { mod } = await loadPageWith([FR]);
				await mod.switchLanguage(code);
				expect(mocks.set).not.toHaveBeenCalled();
				expect(reload).not.toHaveBeenCalled();
				expect(store.size).toBe(0);
			}
		);

		it("Paraglide's setLocale still switches from an added language to another standard one", async () => {
			store.set('banto.locale', 'fr');
			const { handler, mod } = await loadPageWith([FR]);
			await handler.setLocale('ja');
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'ja');
			expect(store.get('banto.locale')).toBe('ja');
			expect(handler.getLocale()).toBe('ja');
			expect(mod.selectedLanguage()).toBe('ja');
		});
	});

	describe('a chosen language that cannot be used (unpublished, removed, no list)', () => {
		it('shows the remembered fallback locale and changes nothing that is stored', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			const { mod, handler } = await loadPageWith([DE]);
			mocks.get.mockResolvedValue('fr');
			mod.initLocale();
			await runSync(mod);
			expect(handler.getLocale()).toBe('en');
			expect(root.lang).toBe('en');
			expect(mod.selectedLanguage()).toBe('en');
			expect(store.get('banto.locale')).toBe('fr');
			expect(store.get('banto.locale.fallback')).toBe('en');
			expect(mocks.set).not.toHaveBeenCalled();
			expect(reload).not.toHaveBeenCalled();
		});

		it('comes back when it is published again', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			await loadPageWith([]);
			const { mod } = await loadPageWith([FR]);
			expect(mod.selectedLanguage()).toBe('fr');
		});

		it('can be left for a standard language', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			const { mod } = await loadPageWith([]);
			await mod.switchLanguage('ja');
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'ja');
			expect(store.get('banto.locale')).toBe('ja');
			expect(reload).toHaveBeenCalledTimes(1);
		});
	});

	describe('syncLocaleFromProvider', () => {
		it('adopts a published added language with one reload, and the next page does not reload again', async () => {
			const first = await loadPageWith([FR]);
			mocks.get.mockResolvedValue('fr');
			await runSync(first.mod);
			expect(store.get('banto.locale')).toBe('fr');
			expect(store.get('banto.locale.fallback')).toBe('en');
			expect(reload).toHaveBeenCalledTimes(1);
			expect(mocks.set).not.toHaveBeenCalled();
			expect(first.handler.getLocale()).toBe('ja'); // this page stays as it was

			const second = await loadPageWith([FR]);
			expect(second.mod.selectedLanguage()).toBe('fr');
			await runSync(second.mod);
			expect(reload).toHaveBeenCalledTimes(1);
			expect(mocks.set).not.toHaveBeenCalled();
		});

		it('does not reload again when the language was unpublished between the two page loads', async () => {
			const first = await loadPageWith([FR]);
			mocks.get.mockResolvedValue('fr');
			await runSync(first.mod);
			expect(reload).toHaveBeenCalledTimes(1);
			const second = await loadPageWith([]);
			await runSync(second.mod);
			expect(reload).toHaveBeenCalledTimes(1);
			expect(store.get('banto.locale')).toBe('fr');
			expect(mocks.set).not.toHaveBeenCalled();
		});

		it.each(['de', 'fr-FR', 'xx'])(
			'ignores a saved value that is not published (%j)',
			async (value) => {
				const { mod } = await loadPageWith([FR]);
				mocks.get.mockResolvedValue(value);
				await runSync(mod);
				expect(reload).not.toHaveBeenCalled();
				expect(store.has('banto.locale')).toBe(false);
				expect(mocks.set).not.toHaveBeenCalled();
			}
		);

		it('leaves an added language for the saved standard one', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			const { mod } = await loadPageWith([FR]);
			mocks.get.mockResolvedValue('en');
			await runSync(mod);
			expect(store.get('banto.locale')).toBe('en');
			expect(reload).toHaveBeenCalledTimes(1);
		});

		it('does not reload over typed input', async () => {
			const { mod } = await loadPageWith([FR]);
			mocks.get.mockImplementation(async () => {
				fire('input');
				return 'fr';
			});
			await runSync(mod);
			expect(reload).not.toHaveBeenCalled();
		});
	});

	describe('an unsaved choice from before a reload', () => {
		const keep = (locale: string) =>
			session.set('banto.locale.pending', JSON.stringify({ locale, owner: 'u1', choice: 'c1' }));

		it('is retried for an added language', async () => {
			store.set('banto.locale', 'fr');
			keep('fr');
			const { mod } = await loadPageWith([FR]);
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'fr');
			expect(session.has('banto.locale.pending')).toBe(false);
			expect(reload).not.toHaveBeenCalled();
			expect(store.get('banto.locale')).toBe('fr');
		});

		it('is kept and retried even when the language is not in the list now', async () => {
			store.set('banto.locale', 'fr');
			keep('fr');
			mocks.set.mockRejectedValue(new Error('offline'));
			const first = await loadPageWith([]);
			mocks.get.mockResolvedValue('ja');
			await runSync(first.mod);
			expect(session.has('banto.locale.pending')).toBe(true); // failed: stays
			expect(reload).not.toHaveBeenCalled();
			expect(store.get('banto.locale')).toBe('fr');

			mocks.set.mockReset().mockResolvedValue(undefined);
			const second = await loadPageWith([]);
			await runSync(second.mod);
			expect(mocks.set).toHaveBeenCalledExactlyOnceWith('ui.locale', 'fr');
			expect(session.has('banto.locale.pending')).toBe(false);
			expect(reload).not.toHaveBeenCalled();
		});

		it('restores the cache another tab overwrote without a reload when nothing would look different', async () => {
			// This tab chose fr (not usable now, shown as ja); another tab put the stale ja back.
			store.set('banto.locale', 'ja');
			keep('fr');
			const { mod } = await loadPageWith([]);
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(store.get('banto.locale')).toBe('fr');
			expect(reload).not.toHaveBeenCalled();
		});

		it('ignores a record whose language is not a well-formed code', async () => {
			keep('<fr>');
			const { mod } = await loadPageWith([FR]);
			mocks.get.mockResolvedValue('ja');
			await runSync(mod);
			expect(mocks.set).not.toHaveBeenCalled();
		});
	});

	describe('formatLocale (dates and numbers)', () => {
		it('is the added language when Intl knows it', async () => {
			store.set('banto.locale', 'fr');
			const { language } = await loadPageWith([FR]);
			expect(language.formatLocale()).toBe('fr');
			expect((1234.5).toLocaleString(language.formatLocale())).not.toBe('1,234.5');
		});

		it('is the fallback locale when Intl does not know the language', async () => {
			vi.spyOn(Intl.DateTimeFormat, 'supportedLocalesOf').mockReturnValue([]);
			store.set('banto.locale', 'fr');
			const { language } = await loadPageWith([FR]);
			expect(language.formatLocale()).toBe('en');
			vi.restoreAllMocks();
		});

		it('is the Paraglide locale for a standard language and for a language that cannot be used', async () => {
			const standard = await loadPageWith([FR]);
			expect(standard.language.formatLocale()).toBe('ja');
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			const unusable = await loadPageWith([]);
			expect(unusable.language.formatLocale()).toBe('en');
		});
	});

	describe('a language that is only tried out on this tab (ADR-0044 "試し表示")', () => {
		/** Nothing the trial may leave behind: the cache, the hint, the account, the unsaved record. */
		function expectNothingStored(before: Map<string, string>) {
			expect([...store]).toEqual([...before]);
			expect(mocks.set).not.toHaveBeenCalled();
			expect(session.has('banto.locale.pending')).toBe(false);
		}

		it('shows like a published language that was chosen - and stores nothing', async () => {
			const chosen = await (async () => {
				store.set('banto.locale', 'fr');
				store.set('banto.locale.fallback', 'en');
				const { handler, language } = await loadPageWith([FR]);
				return [handler.getLocale(), root.lang, language.formatLocale(), language.shownLanguage()];
			})();
			store.clear();
			store.set('banto.locale', 'ja');
			const before = new Map(store);
			// Not published: the list does not have it.
			const { mod, handler, language } = await loadPageWith([]);
			await handler.setLocale('ja'); // Paraglide's first getLocale()
			expect(language.setTrialLanguage(FR)).toBe(true);
			expect([
				handler.getLocale(),
				root.lang,
				language.formatLocale(),
				language.shownLanguage()
			]).toEqual(chosen);
			expect(language.trialLanguage()).toEqual({ code: 'fr', name: 'Français' });
			// The stored choice is what the picker shows, and what stays chosen.
			expect(language.chosenLanguage()).toBe('ja');
			expect(language.chosenLocale()).toBe('ja'); // what the band of the trial reads in
			expect(mod.selectedLanguage()).toBe('ja');
			expect(language.addedLanguageChoices()).toEqual([]);
			expectNothingStored(before);
		});

		it('a fallback this build does not have counts as the base locale; a malformed code is refused', async () => {
			const { handler, language } = await loadPageWith([]);
			expect(language.setTrialLanguage({ ...FR, fallbackLocale: 'zz' })).toBe(true);
			expect(handler.getLocale()).toBe('en');
			expect(language.setTrialLanguage({ ...FR, code: 'en' })).toBe(false);
			expect(language.setTrialLanguage({ ...FR, code: 'FR_fr' })).toBe(false);
			expect(language.trialLanguage()).toBeNull();
			expect(handler.getLocale()).toBe('ja');
		});

		it('the picker and setLocale switch nothing, and nothing is saved', async () => {
			const before = new Map(store);
			const { mod, handler, language } = await loadPageWith([FR, DE]);
			language.setTrialLanguage(FR);
			await mod.switchLanguage('de');
			await mod.switchLanguage('en');
			await handler.setLocale('ja');
			await handler.setLocale('en');
			expect(reload).not.toHaveBeenCalled();
			expect(language.shownLanguage()).toBe('fr');
			expectNothingStored(before);
		});

		it.each(['en', 'de'])(
			'the saved language (%s) is not applied: no cache, no reload',
			async (saved) => {
				const before = new Map(store);
				const { mod, language } = await loadPageWith([DE]);
				language.setTrialLanguage(FR);
				mocks.get.mockResolvedValue(saved);
				await runSync(mod);
				expect(reload).not.toHaveBeenCalled();
				expect(language.shownLanguage()).toBe('fr');
				expectNothingStored(before);
			}
		);

		it('an unsaved choice is still retried, but it is never the tried language', async () => {
			session.set(
				'banto.locale.pending',
				JSON.stringify({ locale: 'en', owner: 'u1', choice: 'c1' })
			);
			const { mod, language } = await loadPageWith([]);
			language.setTrialLanguage(FR);
			await runSync(mod);
			expect(mocks.set.mock.calls).toEqual([['ui.locale', 'en']]);
			expect(reload).not.toHaveBeenCalled();
			expect(store.has('banto.locale')).toBe(false);
			expect(language.shownLanguage()).toBe('fr');
		});

		it('ending it brings the chosen language back', async () => {
			store.set('banto.locale', 'de');
			const { handler, language } = await loadPageWith([DE]);
			language.setTrialLanguage(FR);
			expect(root.lang).toBe('fr');
			language.setTrialLanguage(null);
			expect([handler.getLocale(), root.lang, language.formatLocale()]).toEqual(['ja', 'de', 'de']);
		});
	});

	describe('withUsualLanguage: what leaves the page is read without the trial (PR #1289 review)', () => {
		/** What a screen text read right now comes from: Paraglide's locale, the shown language, the format locale. */
		const reading = (language: typeof import('./displayLanguage'), handler: Handler) => [
			handler.getLocale(),
			language.shownLanguage(),
			language.formatLocale()
		];

		it('without a trial it only calls `read`', async () => {
			store.set('banto.locale', 'de');
			const { handler, language } = await loadPageWith([DE]);
			const before = new Map(store);
			const read = vi.fn(() => reading(language, handler));
			expect(language.languageWasTried()).toBe(false);
			expect(language.withUsualLanguage(read)).toEqual(['ja', 'de', 'de']);
			expect(read).toHaveBeenCalledTimes(1);
			expect([...store]).toEqual([...before]);
		});

		it('reads in the chosen language, puts the trial back, and touches neither <html lang> nor the storage', async () => {
			store.set('banto.locale', 'ja');
			const { handler, language } = await loadPageWith([]);
			language.setTrialLanguage(FR);
			expect(language.languageWasTried()).toBe(true);
			const before = new Map(store);
			const langs: string[] = [];
			const inside = language.withUsualLanguage(() => {
				langs.push(root.lang);
				return reading(language, handler);
			});
			expect(inside).toEqual(['ja', 'ja', 'ja']);
			expect(langs).toEqual(['fr']);
			expect(reading(language, handler)).toEqual(['en', 'fr', 'fr']);
			expect(language.trialLanguage()).toEqual({ code: 'fr', name: 'Français' });
			expect(root.lang).toBe('fr');
			expect([...store]).toEqual([...before]);
			expect(mocks.set).not.toHaveBeenCalled();
		});

		it('a chosen language that is a published added one is read as that language, not as its fallback', async () => {
			store.set('banto.locale', 'de');
			const { handler, language } = await loadPageWith([DE]);
			const texts = await import('./messageOverrides');
			const shown = { de: { 'panels.memo': 'Notiz' }, fr: { 'panels.memo': 'Note' } };
			texts.setMessageOverrides(shown);
			language.setTrialLanguage(FR, { usual: { de: shown.de }, shown });
			const before = new Map(store);
			const text = () => texts.overrideMessage('panels.memo', language.paraglideLocale());
			expect(text()).toBe('Note');
			expect(language.withUsualLanguage(() => [...reading(language, handler), text()])).toEqual([
				'ja',
				'de',
				'de',
				'Notiz'
			]);
			expect(text()).toBe('Note');
			// The hint of the chosen language is not written while the trial is set aside.
			expect([...store]).toEqual([...before]);
		});

		it('the chosen language has the code that is tried out: its usual texts are read, then the tried ones are back', async () => {
			store.set('banto.locale', 'fr');
			store.set('banto.locale.fallback', 'en');
			const { language } = await loadPageWith([FR]);
			const texts = await import('./messageOverrides');
			const usual = { fr: { 'panels.memo': 'Note' } };
			const shown = { fr: { 'panels.memo': 'Bloc-notes' } };
			texts.setMessageOverrides(shown);
			language.setTrialLanguage(FR, { usual, shown });
			const text = () => texts.overrideMessage('panels.memo', language.paraglideLocale());
			expect(text()).toBe('Bloc-notes');
			expect(language.withUsualLanguage(text)).toBe('Note');
			expect(text()).toBe('Bloc-notes');
			expect(() =>
				language.withUsualLanguage(() => {
					throw new Error(text());
				})
			).toThrow('Note');
			expect(text()).toBe('Bloc-notes');
		});

		it('puts the trial back when `read` throws, and a call inside a call is fine', async () => {
			const { handler, language } = await loadPageWith([]);
			language.setTrialLanguage(FR);
			expect(() =>
				language.withUsualLanguage(() => {
					throw new Error('boom');
				})
			).toThrow('boom');
			expect(reading(language, handler)).toEqual(['en', 'fr', 'fr']);
			expect(
				language.withUsualLanguage(() => language.withUsualLanguage(() => handler.getLocale()))
			).toBe('ja');
			expect(reading(language, handler)).toEqual(['en', 'fr', 'fr']);
		});

		it('an async `read` is covered only up to its first await (so: do not pass one)', async () => {
			const { handler, language } = await loadPageWith([]);
			language.setTrialLanguage(FR);
			const seen = await language.withUsualLanguage(async () => {
				const first = handler.getLocale();
				await Promise.resolve();
				return [first, handler.getLocale()];
			});
			expect(seen).toEqual(['ja', 'en']);
		});

		it('after the trial ended it only calls `read`, and the page still counts as one that tried a language', async () => {
			const { handler, language } = await loadPageWith([]);
			language.setTrialLanguage(FR);
			language.setTrialLanguage(null);
			expect(language.languageWasTried()).toBe(true);
			expect(language.withUsualLanguage(() => reading(language, handler))).toEqual([
				'ja',
				'ja',
				'ja'
			]);
		});
	});
});
