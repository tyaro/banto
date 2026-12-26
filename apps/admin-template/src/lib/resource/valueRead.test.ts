import { ProviderError } from '@banto/admin-core';
import { describe, expect, it } from 'vitest';
import { ValueRead } from './valueRead.svelte';

const refused = () => new ProviderError({ kind: 'forbidden' });
const broken = () =>
	new ProviderError({ kind: 'storage', message: 'internal error (id: 1a2b3c4d)' });

/** A read the test answers by hand, in any order. */
function controlled() {
	const calls: { ok: (value: string) => void; fail: (error: unknown) => void }[] = [];
	const read = new ValueRead<string>(
		() => new Promise((ok, fail) => void calls.push({ ok, fail }))
	);
	return { read, calls };
}

async function answer(promise: Promise<unknown>, act: () => void): Promise<void> {
	act();
	await promise;
}

describe('ValueRead (Issue #1326)', () => {
	it('has no value after a failed first read, and keeps the failure while retrying', async () => {
		const { read, calls } = controlled();
		await answer(read.load(), () => calls[0].fail(broken()));
		expect(read.value).toBeNull();
		expect(read.error?.body.kind).toBe('storage');

		const retry = read.load();
		expect(read.error).not.toBeNull();
		await answer(retry, () => calls[1].ok('a'));
		expect(read.value).toBe('a');
		expect(read.error).toBeNull();
	});

	it('keeps the value when a later read fails, and drops it when refused', async () => {
		const { read, calls } = controlled();
		await answer(read.load(), () => calls[0].ok('a'));
		await answer(read.load(), () => calls[1].fail(broken()));
		expect(read.value).toBe('a');
		expect(read.error).not.toBeNull();

		await answer(read.load(), () => calls[2].fail(refused()));
		expect(read.value).toBeNull();
		// A later failure of another kind does not bring it back.
		await answer(read.load(), () => calls[3].fail(broken()));
		expect(read.value).toBeNull();
	});

	it('ignores a read that a newer read or a save overtook', async () => {
		const { read, calls } = controlled();
		const slow = read.load();
		const fast = read.load();
		await answer(fast, () => calls[1].ok('new'));
		await answer(slow, () => calls[0].fail(refused()));
		expect(read.value).toBe('new');
		expect(read.error).toBeNull();

		const before = read.load();
		read.value = 'saved';
		await answer(before, () => calls[2].ok('old'));
		expect(read.value).toBe('saved');
	});

	it('load() says whether its value was taken', async () => {
		const { read, calls } = controlled();
		const taken = read.load();
		calls[0].ok('a');
		await expect(taken).resolves.toBe(true);

		const slow = read.load();
		const fast = read.load();
		calls[2].ok('b');
		await expect(fast).resolves.toBe(true);
		calls[1].ok('old');
		await expect(slow).resolves.toBe(false);

		const failed = read.load();
		calls[3].fail(broken());
		await expect(failed).resolves.toBe(false);
		expect(read.value).toBe('b');
	});

	it('stays refused until a read succeeds', async () => {
		const { read, calls } = controlled();
		await answer(read.load(), () => calls[0].fail(broken()));
		expect(read.refused).toBe(false);
		await answer(read.load(), () => calls[1].fail(refused()));
		expect(read.refused).toBe(true);
		await answer(read.load(), () => calls[2].fail(broken()));
		expect(read.refused).toBe(true);
		await answer(read.load(), () => calls[3].ok('a'));
		expect(read.refused).toBe(false);
	});

	it('renew() drops the value but keeps a refusal', async () => {
		const { read, calls } = controlled();
		await answer(read.load(), () => calls[0].ok('a'));
		const next = read.renew();
		expect(read.value).toBeNull();
		await answer(next, () => calls[1].fail(refused()));

		const again = read.renew();
		expect(read.refused).toBe(true);
		expect(read.error).not.toBeNull();
		await answer(again, () => calls[2].fail(broken()));
		expect(read.refused).toBe(true);
		await answer(read.renew(), () => calls[3].ok('b'));
		expect(read.refused).toBe(false);
		expect(read.value).toBe('b');
	});

	it('open() forgets the earlier visit', async () => {
		const { read, calls } = controlled();
		await answer(read.load(), () => calls[0].ok('a'));
		const next = read.open();
		expect(read.value).toBeNull();
		await answer(next, () => calls[1].fail(broken()));
		expect(read.value).toBeNull();
	});
});
