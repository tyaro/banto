import { describe, expect, it } from 'vitest';
import { createInMemoryDataProvider, ProviderError, type DataProvider } from '@banto/admin-core';
import { addDemoQuotes } from './demoQuotes';

type Row = Record<string, unknown> & { lines: Record<string, unknown>[] };

function demo(): DataProvider {
	const provider = createInMemoryDataProvider({ other: { rows: [{ id: 1 }] } }, { latencyMs: 0 });
	addDemoQuotes(provider, { latencyMs: 0 });
	return provider;
}

const body = async (request: Promise<unknown>) =>
	request.then(
		() => null,
		(err: unknown) => (err as ProviderError).body
	);

describe('the demo quotes (#1360)', () => {
	it('lists without the lines and reads one with them', async () => {
		const provider = demo();
		const list = await provider.getList<Row>('quotes', { sort: [], filters: [] });
		expect(list.totalCount).toBe(3);
		expect(list.rows.every((row) => !('lines' in row))).toBe(true);
		const one = await provider.getOne<Row>('quotes', 1);
		expect(one.lines).toHaveLength(3);
		one.lines.length = 0;
		expect((await provider.getOne<Row>('quotes', 1)).lines).toHaveLength(3);
		expect(await provider.getOne('other', 1)).toEqual({ id: 1 });
	});

	it('trims what the server trims (U+0085, not U+FEFF)', async () => {
		const row = await demo().create<Row>('quotes', {
			title: '\u0085t\u3000',
			lines: [{ description: '\ufeffa\u0085', quantity: 1, unitPrice: 1 }]
		});
		expect(row.title).toBe('t');
		expect(row.lines[0]!.description).toBe('\ufeffa');
	});

	it('gives new lines an id and computes the total, ignoring a sent one', async () => {
		const provider = demo();
		const created = await provider.create<Row>('quotes', {
			title: ' t ',
			total: 999,
			lines: [{ description: 'a', quantity: 2, unitPrice: 30 }]
		});
		expect(created).toMatchObject({ title: 't', total: 60, version: 1 });
		expect(created.lines[0]!.id).toBe(7);
		const updated = await provider.update<Row>('quotes', created.id as number, {
			title: 't',
			version: 1,
			lines: [{ description: 'b', quantity: 1, unitPrice: 5 }, created.lines[0]]
		});
		expect(updated).toMatchObject({ total: 65, version: 2 });
		expect(updated.lines.map((line) => line.id)).toEqual([8, 7]);
	});

	it('leaves the lines alone without `lines`, and refuses what the server refuses', async () => {
		const provider = demo();
		const header = await provider.update<Row>('quotes', 1, { title: 'x', total: 1, version: 1 });
		expect(header.lines).toHaveLength(3);
		expect(header.total).toBe(35400);
		expect(await body(provider.update('quotes', 1, { title: 'x' }))).toMatchObject({
			kind: 'validation',
			field_errors: [{ field: 'version' }]
		});
		expect(await body(provider.deleteOne('quotes', 1))).toMatchObject({ kind: 'validation' });
		for (const lines of [null, [{ id: 4, description: 'a', quantity: 1, unitPrice: 1 }]]) {
			expect(await body(provider.update('quotes', 1, { version: 2, lines }))).toMatchObject({
				field_errors: [{ field: 'lines' }]
			});
		}
		expect(await body(provider.update('quotes', 1, { version: 1, lines: [] }))).toMatchObject({
			kind: 'conflict'
		});
		// Theirs removed a line this request still names: a conflict first.
		const stale = [{ id: 99, description: 'a', quantity: 1, unitPrice: 1 }];
		expect(await body(provider.update('quotes', 1, { version: 1, lines: stale }))).toMatchObject({
			kind: 'conflict',
			current: { version: 2, lines: expect.any(Array) }
		});
		await provider.deleteOne('quotes', 1, { version: 2 });
		expect(await body(provider.getOne('quotes', 1))).toMatchObject({ kind: 'not_found' });
	});
});

describe('the demo quotes search (#1357)', () => {
	it('folds kana and width in the title and the customer', async () => {
		const provider = demo();
		await provider.create('quotes', {
			title: 'ｱﾌﾞﾗ見積',
			customer: 'Ａ１商事',
			lines: []
		});
		for (const search of ['アブラ', 'あぶら', 'a1']) {
			const found = await provider.getList('quotes', { sort: [], filters: [], search });
			expect(found.totalCount, search).toBe(1);
		}
		const filtered = await provider.getList('quotes', {
			sort: [],
			filters: [{ field: 'customer', op: 'starts_with', value: 'A1' }]
		});
		expect(filtered.totalCount).toBe(1);
	});
});
