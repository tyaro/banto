/**
 * A late failure (or "saved") of one user's request is not toasted to the
 * next one (#1326): the list, form, windowed and snapshot resources.
 */
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { ProviderError } from '../src/errors';
import { createFormResource } from '../src/form.svelte';
import { createListResource } from '../src/list.svelte';
import type { DataProvider } from '../src/provider';
import { initBanto } from '../src/registry.svelte';
import {
	getSessionController,
	resetDefaultSessionController
} from '../src/sessionController.svelte';
import { createSnapshotListResource } from '../src/snapshot.svelte';
import { createWindowedListResource } from '../src/windowed.svelte';
import { ALICE, BOB, deferred, flush, makeProbeProvider } from './sessionHarness';

let toasts: string[];
let pending: ReturnType<typeof deferred<never>>;

beforeEach(() => {
	resetDefaultSessionController();
	toasts = [];
	pending = deferred<never>();
});

afterEach(() => {
	resetDefaultSessionController();
});

function setup(overrides: Partial<DataProvider> = {}) {
	const probe = makeProbeProvider();
	const late = () => pending.promise;
	const dataProvider: DataProvider = {
		getList: late,
		getOne: late,
		create: late,
		update: late,
		deleteOne: late,
		...overrides
	};
	initBanto({
		dataProvider,
		authProvider: probe.provider,
		notifier: { notify: (kind, message) => void toasts.push(`${kind}:${message}`) },
		resources: [{ name: 'items', label: 'Items' }]
	});
	async function confirm(identity: typeof ALICE | null): Promise<void> {
		const done = getSessionController().resolve();
		await flush();
		const index = probe.probes.length - 1;
		if (identity) probe.active(index, identity);
		else probe.none(index);
		await done;
	}
	return {
		signIn: async (identity: typeof ALICE | null) => {
			probe.change();
			await confirm(identity);
		},
		confirm,
		change: () => probe.change()
	};
}

const operations: [string, () => Promise<unknown>][] = [
	['list', () => createListResource('items').load()],
	['form submit', () => createFormResource('items').submit({})],
	['form remove', () => createFormResource('items', 1).remove()],
	['windowed', () => createWindowedListResource('items').ensureRange(0, 10)],
	[
		'snapshot',
		() => {
			const list = createSnapshotListResource(() => pending.promise);
			list.ensureRange(0, 10);
			return flush();
		}
	]
];

async function fail(running: Promise<unknown>): Promise<void> {
	pending.reject(new ProviderError({ kind: 'other', message: 'failed' }));
	await running;
	await flush();
}

describe.each(operations)('%s: a late failure', (name, start) => {
	it.each([
		['another user', BOB],
		['logout', null]
	])('is not toasted after %s', async (_label, next) => {
		const t = setup();
		await t.confirm(ALICE);
		const running = start();
		await t.signIn(next);
		await fail(running);
		expect(toasts).toEqual([]);
	});

	it('is toasted when the same user was confirmed again (through unknown)', async () => {
		const t = setup();
		await t.confirm(ALICE);
		const generation = getSessionController().snapshot.generation;
		const running = start();
		await t.signIn(ALICE);
		expect(getSessionController().snapshot.generation).toBeGreaterThan(generation);
		await fail(running);
		expect(toasts).toEqual(['error:failed']);
	});

	it('is not toasted when the same login name without an accountId is confirmed again', async () => {
		const unowned = { id: 'shared', name: 'Shared', role: 'admin' };
		const t = setup();
		await t.confirm(unowned);
		const running = start();
		await t.signIn({ ...unowned });
		expect(getSessionController().snapshot.owner).toBeNull();
		await fail(running);
		expect(toasts).toEqual([]);
	});

	it('is toasted when an account without an accountId is confirmed without a change', async () => {
		const unowned = { id: 'shared', name: 'Shared', role: 'admin' };
		const t = setup();
		await t.confirm(unowned);
		const running = start();
		await t.confirm({ ...unowned });
		await fail(running);
		expect(toasts).toEqual(['error:failed']);
	});

	it.each([
		['another user', BOB, []],
		['the same user', ALICE, ['error:failed']]
	])('first followed while being confirmed again: %s', async (_label, next, expected) => {
		const t = setup();
		await t.confirm(ALICE);
		t.change();
		expect(getSessionController().snapshot.status).toBe('unknown');
		const running = start();
		await t.confirm(next);
		await fail(running);
		expect(toasts).toEqual(expected);
	});

	it.each([
		['another user', BOB],
		['the same login name', { id: 'shared', name: 'Shared', role: 'admin' }]
	])(
		'first followed while an account without an accountId is confirmed again: %s',
		async (_label, next) => {
			const t = setup();
			await t.confirm({ id: 'shared', name: 'Shared', role: 'admin' });
			t.change();
			const { status, previousActiveOwner } = getSessionController().snapshot;
			expect([status, previousActiveOwner]).toEqual(['unknown', null]);
			const running = start();
			await t.confirm(next);
			await fail(running);
			expect(toasts).toEqual([]);
		}
	);

	it('is toasted when started before the first confirmation of all', async () => {
		const t = setup();
		expect(getSessionController().snapshot.status).toBe('unknown');
		const running = start();
		await t.confirm(ALICE);
		await fail(running);
		expect(toasts).toEqual(['error:failed']);
	});

	it('is toasted without a confirmed session', async () => {
		setup();
		await fail(start());
		expect(toasts).toEqual(['error:failed']);
	});
});

describe('form: a late success', () => {
	it('is not toasted to another user', async () => {
		const done = deferred<void>();
		const t = setup({ deleteOne: () => done.promise });
		await t.confirm(ALICE);
		const removed = createFormResource('items', 1).remove();
		await t.confirm(null);
		done.resolve();
		expect(await removed).toBe(true);
		expect(toasts).toEqual([]);
	});
});
