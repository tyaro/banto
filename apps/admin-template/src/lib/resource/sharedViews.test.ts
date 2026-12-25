import { ProviderError } from '@banto/admin-core';
import { describe, expect, it, vi } from 'vitest';
import type { SharedViewsSnapshot } from '../banto/listViewsAdmin';
import { SAVED_VIEW_LIMIT, serializeSavedViews, type SavedListView } from './listViews';
import { createSharedViews, type SharedViewsClient } from './sharedViews.svelte';

vi.mock('../banto/listViewsAdmin', () => ({ getSharedViews: vi.fn(), setSharedViews: vi.fn() }));

const content = { sort: [], filters: [], search: 'x' };
const view = (id: string, label: string): SavedListView => ({ id, label, ...content });
const stored = (revision: string, ...views: SavedListView[]): SharedViewsSnapshot => ({
	value: views.length ? serializeSavedViews(views) : null,
	revision
});
const conflict = (current: SharedViewsSnapshot) =>
	new ProviderError({ kind: 'conflict', message: 'x', current });
const yes = async () => true;
const no = async () => false;

function deferred<T>() {
	let resolve!: (value: T) => void;
	let reject!: (error: unknown) => void;
	const promise = new Promise<T>((res, rej) => {
		resolve = res;
		reject = rej;
	});
	return { promise, resolve, reject };
}

async function loaded(snapshot: SharedViewsSnapshot) {
	const client = {
		get: vi.fn<SharedViewsClient['get']>(async () => snapshot),
		set: vi.fn<SharedViewsClient['set']>(async (_resource, value) => ({ value, revision: 'next' }))
	};
	const store = createSharedViews('items', client);
	await store.reload();
	return { store, client };
}
const labels = (store: { views: SavedListView[] }) => store.views.map((v) => v.label);

describe('createSharedViews', () => {
	it('adds a view with the revision it read, under a shared- id', async () => {
		const { store, client } = await loaded(stored('r1', view('shared-a', 'A')));
		await expect(store.save(' B ', content, no)).resolves.toEqual({ kind: 'done' });
		expect(client.set.mock.calls[0]?.[2]).toBe('r1');
		expect(labels(store)).toEqual(['A', 'B']);
		expect(store.views[1]?.id).toMatch(/^shared-/);
	});

	it('asks before replacing a view of the same name, and keeps id and place', async () => {
		const { store, client } = await loaded(
			stored('r1', view('shared-a', 'A'), view('shared-b', 'B'))
		);
		await expect(store.save('A', { ...content, search: 'new' }, no)).resolves.toEqual({
			kind: 'cancelled'
		});
		expect(client.set).not.toHaveBeenCalled();
		await store.save('A', { ...content, search: 'new' }, yes);
		expect(store.views.map((v) => [v.id, v.search])).toEqual([
			['shared-a', 'new'],
			['shared-b', 'x']
		]);
	});

	it('stops at the limit', async () => {
		const views = Array.from({ length: SAVED_VIEW_LIMIT }, (_, i) => view(`shared-${i}`, `v${i}`));
		const { store, client } = await loaded(stored('r1', ...views));
		await expect(store.save('more', content, yes)).resolves.toEqual({ kind: 'limit' });
		expect(client.set).not.toHaveBeenCalled();
	});

	it('removes after the confirmation only', async () => {
		const { store, client } = await loaded(stored('r1', view('shared-a', 'A')));
		await expect(store.remove('shared-a', no)).resolves.toEqual({ kind: 'cancelled' });
		expect(client.set).not.toHaveBeenCalled();
		await expect(store.remove('shared-a', yes)).resolves.toEqual({ kind: 'done' });
		expect(client.set.mock.calls[0]?.[2]).toBe('r1');
		expect(store.views).toEqual([]);
	});

	it('takes the current value of a conflict and does not send again', async () => {
		const { store, client } = await loaded(stored('r1', view('shared-a', 'A')));
		const theirs = stored('r2', view('shared-a', 'A'), view('shared-c', 'C'));
		client.set.mockRejectedValueOnce(conflict(theirs));
		await expect(store.save('B', content, yes)).resolves.toEqual({ kind: 'conflict' });
		expect(client.set).toHaveBeenCalledTimes(1);
		expect(labels(store)).toEqual(['A', 'C']);
		// The user's own second try names the new revision.
		await store.save('B', content, yes);
		expect(client.set.mock.calls[1]?.[2]).toBe('r2');
		expect(labels(store)).toEqual(['A', 'C', 'B']);
	});

	it('keeps what was read when a write fails', async () => {
		const { store, client } = await loaded(stored('r1', view('shared-a', 'A')));
		const error = new ProviderError({ kind: 'forbidden' });
		client.set.mockRejectedValueOnce(error);
		await expect(store.remove('shared-a', yes)).resolves.toEqual({ kind: 'error', error });
		expect(labels(store)).toEqual(['A']);
		expect(store.busy).toBe(false);
	});

	it('runs one write at a time', async () => {
		const { store, client } = await loaded(stored('r1'));
		const gate = deferred<SharedViewsSnapshot>();
		client.set.mockReturnValueOnce(gate.promise);
		const first = store.save('A', content, yes);
		expect(store.busy).toBe(true);
		await expect(store.save('A', content, yes)).resolves.toEqual({ kind: 'busy' });
		gate.resolve(stored('r2', view('shared-a', 'A')));
		await first;
		expect(client.set).toHaveBeenCalledTimes(1);
	});

	it('does not share while the first read failed; a later read repairs it', async () => {
		const client = {
			get: vi.fn<SharedViewsClient['get']>().mockRejectedValueOnce(new Error('offline')),
			set: vi.fn<SharedViewsClient['set']>()
		};
		const store = createSharedViews('items', client);
		expect(store.block).toBe('loading');
		await store.reload();
		expect(store.block).toBe('failed');
		await expect(store.save('A', content, yes)).resolves.toEqual({ kind: 'blocked' });
		expect(client.set).not.toHaveBeenCalled();
		client.get.mockResolvedValueOnce(stored('r1'));
		await store.reload();
		expect(store.block).toBeNull();
	});

	it('keeps the content when a later read fails, but does not share', async () => {
		const { store, client } = await loaded(stored('r1', view('shared-a', 'A')));
		client.get.mockRejectedValueOnce(new Error('offline'));
		await store.reload();
		expect(labels(store)).toEqual(['A']);
		expect(store.block).toBe('failed');
	});

	it('never writes over a value of an unknown version', async () => {
		const { store, client } = await loaded({ value: '{"version":2,"views":[]}', revision: 'r1' });
		expect(store.block).toBe('unreadable');
		await expect(store.save('A', content, yes)).resolves.toEqual({ kind: 'blocked' });
		expect(client.set).not.toHaveBeenCalled();
	});

	it('does not remove unless the stored views were read and hold the view', async () => {
		const confirm = vi.fn(yes);
		const unknown = JSON.stringify({ version: 2, views: [view('shared-a', 'A')] });
		const { store, client } = await loaded({ value: unknown, revision: 'r1' });
		await expect(store.remove('shared-a', confirm)).resolves.toEqual({ kind: 'blocked' });

		// The first read failed; then a read works, but another admin removed the view.
		const second = await loaded(stored('r1', view('shared-b', 'B')));
		second.client.get.mockRejectedValueOnce(new Error('offline'));
		const fresh = createSharedViews('items', second.client);
		await fresh.reload();
		await expect(fresh.remove('shared-b', confirm)).resolves.toEqual({ kind: 'blocked' });
		await fresh.reload();
		await expect(fresh.remove('shared-a', confirm)).resolves.toEqual({ kind: 'blocked' });

		// A later read failed: the view is still shown, but not removed.
		second.client.get.mockRejectedValueOnce(new Error('offline'));
		await second.store.reload();
		expect(labels(second.store)).toEqual(['B']);
		await expect(second.store.remove('shared-b', confirm)).resolves.toEqual({ kind: 'blocked' });

		expect(confirm).not.toHaveBeenCalled();
		expect(client.set).not.toHaveBeenCalled();
		expect(second.client.set).not.toHaveBeenCalled();
	});

	it.each(['unauthorized', 'forbidden'] as const)('drops what it holds on %s', async (kind) => {
		const { store, client } = await loaded(stored('r1', view('shared-a', 'A')));
		client.get.mockRejectedValueOnce(new ProviderError({ kind }));
		await store.reload();
		expect(store.views).toEqual([]);
		expect(store.block).toBe('failed');
	});

	it('drops a read that answers after a newer one', async () => {
		const { store, client } = await loaded(stored('r1'));
		const slow = deferred<SharedViewsSnapshot>();
		client.get.mockReturnValueOnce(slow.promise);
		client.get.mockResolvedValueOnce(stored('r3', view('shared-n', 'new')));
		const older = store.reload();
		await store.reload();
		slow.resolve(stored('r2', view('shared-o', 'old')));
		await older;
		expect(labels(store)).toEqual(['new']);
	});

	it('drops a read that answers after a write', async () => {
		const { store, client } = await loaded(stored('r1'));
		const slow = deferred<SharedViewsSnapshot>();
		client.get.mockReturnValueOnce(slow.promise);
		const older = store.reload();
		await store.save('A', content, yes);
		slow.resolve(stored('r1'));
		await older;
		expect(labels(store)).toEqual(['A']);
	});

	it('drops everything that answers after dispose (another list is shown)', async () => {
		const slow = deferred<SharedViewsSnapshot>();
		const client = {
			get: vi.fn<SharedViewsClient['get']>(() => slow.promise),
			set: vi.fn<SharedViewsClient['set']>()
		};
		const store = createSharedViews('items', client);
		const reading = store.reload();
		store.dispose();
		slow.resolve(stored('r1', view('shared-a', 'A')));
		await reading;
		expect(store.views).toEqual([]);
		await expect(store.save('A', content, yes)).resolves.toEqual({ kind: 'disposed' });
		expect(client.set).not.toHaveBeenCalled();
	});
});
