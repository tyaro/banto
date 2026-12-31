import { describe, expect, it } from 'vitest';
import { isProviderError } from '../src/errors';
import { createInMemoryDataProvider } from '../src/providers/inMemory';

interface Item {
	id: number;
	name: string;
	price: number;
	updatedAt?: string;
	// Index signature so test fixtures satisfy InMemorySeed's
	// `Record<string, unknown>[]` row type.
	[key: string]: unknown;
}

function seedItems(): Item[] {
	return [
		{ id: 1, name: 'Green Tea', price: 140, updatedAt: '2024-01-01' },
		{ id: 2, name: 'Coffee', price: 130, updatedAt: '2024-01-02' },
		{ id: 3, name: 'Black Tea', price: 160, updatedAt: '2024-01-03' }
	];
}

async function expectNotFound(promise: Promise<unknown>): Promise<void> {
	try {
		await promise;
		expect.unreachable('expected a ProviderError to be thrown');
	} catch (err) {
		expect(isProviderError(err)).toBe(true);
		if (isProviderError(err)) expect(err.body.kind).toBe('not_found');
	}
}

describe('createInMemoryDataProvider', () => {
	it('getList filters, sorts, and paginates; totalCount reflects the pre-pagination filtered length', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });

		const result = await provider.getList<Item>('items', {
			sort: [{ field: 'price', direction: 'asc' }],
			filters: [{ field: 'name', op: 'contains', value: 'tea' }],
			pagination: { offset: 0, limit: 1 }
		});

		expect(result.totalCount).toBe(2); // "Green Tea" and "Black Tea" both contain "tea"
		expect(result.rows).toEqual([
			{ id: 1, name: 'Green Tea', price: 140, updatedAt: '2024-01-01' }
		]);
	});

	// #1366: how a navigation count asks "how many" without reading a row.
	it('getList with limit 0 returns no rows and the number of matching rows', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		const result = await provider.getList<Item>('items', {
			sort: [],
			filters: [{ field: 'name', op: 'contains', value: 'tea' }],
			pagination: { offset: 0, limit: 0 }
		});
		expect(result.rows).toEqual([]);
		expect(result.totalCount).toBe(2);
	});

	it('getList with no pagination returns all matching rows', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		const result = await provider.getList<Item>('items', { sort: [], filters: [] });
		expect(result.rows).toHaveLength(3);
		expect(result.totalCount).toBe(3);
	});

	it('sorts numerically by a numeric field', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		const result = await provider.getList<Item>('items', {
			sort: [{ field: 'price', direction: 'desc' }],
			filters: []
		});
		expect(result.rows.map((row) => row.id)).toEqual([3, 1, 2]);
	});

	it('create assigns the next numeric id and stamps updatedAt when the seed uses it', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		const created = await provider.create<Item>('items', { name: 'New Tea', price: 150 });
		expect(created.id).toBe(4);
		expect(created.updatedAt).toBeTruthy();
	});

	it('create does not stamp updatedAt when the resource has no such field', async () => {
		const provider = createInMemoryDataProvider(
			{ plain: { rows: [{ id: 1, name: 'a' }] } },
			{ latencyMs: 0 }
		);
		const created = await provider.create<Record<string, unknown>>('plain', { name: 'b' });
		expect(created.updatedAt).toBeUndefined();
	});

	it('update merges values and refreshes updatedAt', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		const updated = await provider.update<Item>('items', 2, { price: 999 });
		expect(updated.price).toBe(999);
		expect(updated.name).toBe('Coffee'); // untouched fields survive the merge
		expect(updated.updatedAt).not.toBe('2024-01-02');
	});

	it('getOne/update/deleteOne throw ProviderError(not_found) for a missing id', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		await expectNotFound(provider.getOne('items', 999));
		await expectNotFound(provider.update('items', 999, {}));
		await expectNotFound(provider.deleteOne('items', 999));
	});

	it('deleteOne removes the row', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		await provider.deleteOne('items', 1);
		const result = await provider.getList<Item>('items', { sort: [], filters: [] });
		expect(result.rows.map((row) => row.id)).toEqual([2, 3]);
	});

	it('matches ids loosely across string/number (URL params arrive as strings)', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		const row = await provider.getOne<Item>('items', '2');
		expect(row.name).toBe('Coffee');
	});

	// Comparator drift fix (M5): toComparable/compareNonNull must handle
	// Date-valued fields the same way grid-svelte's core/filter.ts and
	// core/sort.ts do.
	interface DatedItem {
		id: number;
		label: string;
		createdAt: Date;
		[key: string]: unknown;
	}

	function seedDatedItems(): DatedItem[] {
		return [
			{ id: 1, label: 'oldest', createdAt: new Date('2024-01-01') },
			{ id: 2, label: 'newest', createdAt: new Date('2024-06-01') },
			{ id: 3, label: 'middle', createdAt: new Date('2024-03-01') }
		];
	}

	it('sorts ascending by a Date-valued field', async () => {
		const provider = createInMemoryDataProvider(
			{ dated: { rows: seedDatedItems() } },
			{ latencyMs: 0 }
		);
		const result = await provider.getList<DatedItem>('dated', {
			sort: [{ field: 'createdAt', direction: 'asc' }],
			filters: []
		});
		expect(result.rows.map((row) => row.label)).toEqual(['oldest', 'middle', 'newest']);
	});

	it('sorts descending by a Date-valued field', async () => {
		const provider = createInMemoryDataProvider(
			{ dated: { rows: seedDatedItems() } },
			{ latencyMs: 0 }
		);
		const result = await provider.getList<DatedItem>('dated', {
			sort: [{ field: 'createdAt', direction: 'desc' }],
			filters: []
		});
		expect(result.rows.map((row) => row.label)).toEqual(['newest', 'middle', 'oldest']);
	});

	it('relational filter (gt) compares Date-valued fields by time', async () => {
		const provider = createInMemoryDataProvider(
			{ dated: { rows: seedDatedItems() } },
			{ latencyMs: 0 }
		);
		const result = await provider.getList<DatedItem>('dated', {
			sort: [],
			filters: [{ field: 'createdAt', op: 'gt', value: new Date('2024-02-01') }]
		});
		expect(result.rows.map((row) => row.label).sort()).toEqual(['middle', 'newest']);
	});
});

describe('createInMemoryDataProvider optimistic lock (Issue #638, same rules as items.rs)', () => {
	function versioned() {
		return createInMemoryDataProvider(
			{
				items: {
					rows: [
						{ id: 1, name: 'Green Tea', price: 140, version: 1 },
						{ id: 2, name: 'Coffee', price: 130, version: 1 }
					]
				}
			},
			{ latencyMs: 0 }
		);
	}

	async function expectConflict(promise: Promise<unknown>): Promise<unknown> {
		try {
			await promise;
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err) && err.body.kind === 'conflict') return err.body.current;
			throw err;
		}
		return expect.unreachable('expected a conflict');
	}

	it('create starts at version 1 whatever was sent', async () => {
		const provider = versioned();
		const row = await provider.create<Item>('items', { name: 'New', price: 1, version: 9 });
		expect(row.version).toBe(1);
	});

	it('update with the current version applies and bumps it', async () => {
		const provider = versioned();
		const row = await provider.update<Item>('items', 1, { price: 150, version: 1 });
		expect(row.version).toBe(2);
		expect(row.price).toBe(150);
	});

	it('update with a stale version conflicts with the current row and changes nothing', async () => {
		const provider = versioned();
		await provider.update('items', 1, { price: 150, version: 1 });
		const current = await expectConflict(provider.update('items', 1, { price: 999, version: 1 }));
		expect(current).toEqual({ id: 1, name: 'Green Tea', price: 150, version: 2 });
		expect((await provider.getOne<Item>('items', 1)).price).toBe(150);
	});

	it('update without a version overwrites and still bumps', async () => {
		const provider = versioned();
		const row = await provider.update<Item>('items', 1, { price: 1 });
		expect(row.version).toBe(2);
	});

	it('deleteOne checks options.version; without it, it deletes as before', async () => {
		const provider = versioned();
		await provider.update('items', 1, { price: 150 });
		await expectConflict(provider.deleteOne('items', 1, { version: 1 }));
		await provider.deleteOne('items', 1, { version: 2 });
		await provider.deleteOne('items', 2);
		const result = await provider.getList<Item>('items', { sort: [], filters: [] });
		expect(result.rows).toEqual([]);
	});

	it('a missing id is not_found before any version check', async () => {
		const provider = versioned();
		await expectNotFound(provider.update('items', 999, { version: 1 }));
		await expectNotFound(provider.deleteOne('items', 999, { version: 1 }));
	});

	it('a resource without version is never checked', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		await expect(provider.deleteOne('items', 1, { version: 5 })).resolves.toBeUndefined();
	});

	it('stays versioned after every row is deleted (create without version starts at 1)', async () => {
		const provider = versioned();
		await provider.deleteOne('items', 1);
		await provider.deleteOne('items', 2);
		const row = await provider.create<Item>('items', { name: 'Fresh', price: 1 });
		expect(row.version).toBe(1);
		await expectConflict(provider.update('items', row.id, { price: 2, version: 99 }));
		await expectConflict(provider.deleteOne('items', row.id, { version: 99 }));
		const updated = await provider.update<Item>('items', row.id, { price: 2, version: 1 });
		expect(updated.version).toBe(2);
		await expect(provider.deleteOne('items', row.id, { version: 2 })).resolves.toBeUndefined();
	});

	it('a non-versioned resource gets no version on create and is never compared', async () => {
		const provider = createInMemoryDataProvider({ items: { rows: seedItems() } }, { latencyMs: 0 });
		const row = await provider.create<Item>('items', { name: 'Plain', price: 1 });
		expect(row.version).toBeUndefined();
		await expect(
			provider.update('items', row.id, { price: 2, version: 99 })
		).resolves.toBeDefined();
	});
});

describe('createInMemoryDataProvider deleteMany (Issue #713, same contract as items.rs bulk_delete)', () => {
	function versioned() {
		return createInMemoryDataProvider(
			{
				items: {
					rows: [
						{ id: 1, name: 'Green Tea', price: 140, version: 1 },
						{ id: 2, name: 'Coffee', price: 130, version: 1 },
						{ id: 3, name: 'Black Tea', price: 160, version: 1 }
					]
				}
			},
			{ latencyMs: 0 }
		);
	}

	async function idsOf(provider: ReturnType<typeof versioned>): Promise<number[]> {
		const result = await provider.getList<Item>('items', { sort: [], filters: [] });
		return result.rows.map((row) => row.id);
	}

	async function expectKind(
		promise: Promise<unknown>,
		kind: 'conflict' | 'bad_request'
	): Promise<unknown> {
		try {
			await promise;
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) {
				expect(err.body.kind).toBe(kind);
				return err.body.kind === 'conflict' ? err.body.current : undefined;
			}
			throw err;
		}
		return expect.unreachable(`expected ${kind}`);
	}

	it('deletes exactly the given records and reports the count', async () => {
		const provider = versioned();
		const result = await provider.deleteMany!('items', {
			kind: 'ids',
			items: [
				{ id: 1, version: 1 },
				{ id: 3, version: 1 }
			]
		});
		expect(result).toEqual({ deleted: 2 });
		expect(await idsOf(provider)).toEqual([2]);
	});

	it('one stale version is a conflict with the current row, and nothing is deleted', async () => {
		const provider = versioned();
		await provider.update('items', 2, { price: 135 });
		const current = await expectKind(
			provider.deleteMany!('items', {
				kind: 'ids',
				items: [
					{ id: 1, version: 1 },
					{ id: 2, version: 1 },
					{ id: 3, version: 1 }
				]
			}),
			'conflict'
		);
		expect(current).toMatchObject({ id: 2, version: 2 });
		expect(await idsOf(provider)).toEqual([1, 2, 3]);
	});

	it('a record that is already gone is a conflict without current, and nothing is deleted', async () => {
		const provider = versioned();
		const current = await expectKind(
			provider.deleteMany!('items', {
				kind: 'ids',
				items: [
					{ id: 1, version: 1 },
					{ id: 999, version: 1 }
				]
			}),
			'conflict'
		);
		expect(current).toBeUndefined();
		expect(await idsOf(provider)).toEqual([1, 2, 3]);
	});

	it('an empty target, a repeated id and one over the limit are bad_request', async () => {
		const provider = versioned();
		await expectKind(provider.deleteMany!('items', { kind: 'ids', items: [] }), 'bad_request');
		await expectKind(
			provider.deleteMany!('items', { kind: 'ids', items: [{ id: 1 }, { id: 1 }] }),
			'bad_request'
		);
		const tooMany = Array.from({ length: 1001 }, (_, index) => ({ id: index + 1 }));
		await expectKind(provider.deleteMany!('items', { kind: 'ids', items: tooMany }), 'bad_request');
		expect(await idsOf(provider)).toEqual([1, 2, 3]);
	});

	it('a record sent without version is not checked, like deleteOne', async () => {
		const provider = versioned();
		await provider.update('items', 1, { price: 150 });
		await expect(
			provider.deleteMany!('items', { kind: 'ids', items: [{ id: 1 }] })
		).resolves.toEqual({ deleted: 1 });
	});
});

describe('createInMemoryDataProvider trash (Issue #1361, same contract as items.rs restore)', () => {
	function withTrash() {
		return createInMemoryDataProvider(
			{
				items: {
					rows: [
						{ id: 1, name: 'Green Tea', price: 140, version: 4 },
						{ id: 2, name: 'Coffee', price: 130, version: 1 },
						{ id: 3, name: 'Black Tea', price: 160, version: 2 }
					],
					trash: true
				},
				notes: { rows: [{ id: 1, name: 'memo' }] }
			},
			{ latencyMs: 0 }
		);
	}

	async function rowsOf(provider: ReturnType<typeof withTrash>, resource = 'items') {
		return (await provider.getList<Item>(resource, { sort: [], filters: [] })).rows;
	}

	async function kindOf(promise: Promise<unknown>): Promise<unknown> {
		try {
			await promise;
		} catch (err) {
			if (isProviderError(err)) return err.body;
			throw err;
		}
		return expect.unreachable('expected a ProviderError');
	}

	it('deleteOne reports a trash id and restoreMany brings the same row back', async () => {
		const provider = withTrash();
		const before = await provider.getOne<Item>('items', 1);
		const seen: number[] = [];
		await provider.deleteOne('items', 1, { version: 4, onTrashed: (id) => seen.push(id) });
		expect(seen).toHaveLength(1);
		expect((await rowsOf(provider)).map((row) => row.id)).toEqual([2, 3]);

		await expect(provider.restoreMany!('items', seen)).resolves.toEqual({ restored: 1 });
		expect(await provider.getOne<Item>('items', 1)).toEqual(before);
		expect((await rowsOf(provider)).map((row) => row.id)).toEqual([1, 2, 3]);
		// The second restore of the same id finds nothing and changes nothing.
		expect(await kindOf(provider.restoreMany!('items', seen))).toEqual({
			kind: 'not_found',
			resource: 'trash',
			id: String(seen[0])
		});
		expect(await rowsOf(provider)).toHaveLength(3);
	});

	it('a throw from onTrashed does not fail the delete', async () => {
		const provider = withTrash();
		await expect(
			provider.deleteOne('items', 1, {
				onTrashed: () => {
					throw new Error('listener');
				}
			})
		).resolves.toBeUndefined();
		expect((await rowsOf(provider)).map((row) => row.id)).toEqual([2, 3]);
	});

	it('a refused delete puts nothing in the trash', async () => {
		const provider = withTrash();
		const seen: number[] = [];
		const onTrashed = (id: number) => seen.push(id);
		expect(await kindOf(provider.deleteOne('items', 1, { version: 9, onTrashed }))).toMatchObject({
			kind: 'conflict'
		});
		expect(await kindOf(provider.deleteOne('items', 99, { onTrashed }))).toMatchObject({
			kind: 'not_found'
		});
		expect(seen).toEqual([]);
	});

	it('deleteMany answers trashIds in the order asked for; one restore brings all back', async () => {
		const provider = withTrash();
		const result = await provider.deleteMany!('items', {
			kind: 'ids',
			items: [
				{ id: 3, version: 2 },
				{ id: 1, version: 4 }
			]
		});
		expect(result.deleted).toBe(2);
		expect(result.trashIds).toHaveLength(2);
		// The first trash id is row 3's.
		await provider.restoreMany!('items', [result.trashIds![0]]);
		expect((await rowsOf(provider)).map((row) => row.id)).toEqual([2, 3]);
		await provider.restoreMany!('items', [result.trashIds![1]]);
		expect((await rowsOf(provider)).map((row) => [row.id, row.version])).toEqual([
			[1, 4],
			[2, 1],
			[3, 2]
		]);
	});

	it('create never reuses the id of a row in the trash', async () => {
		const provider = withTrash();
		const seen: number[] = [];
		await provider.deleteOne('items', 3, { onTrashed: (id) => seen.push(id) });
		const created = await provider.create<Item>('items', { name: 'New', price: 1 });
		expect(created.id).toBe(4);
		await provider.restoreMany!('items', seen);
		expect((await rowsOf(provider)).map((row) => row.id)).toEqual([1, 2, 3, 4]);
	});

	it('restoreMany is all or nothing: one id that is not in the trash restores none', async () => {
		const provider = withTrash();
		const { trashIds } = await provider.deleteMany!('items', {
			kind: 'ids',
			items: [{ id: 1 }, { id: 2 }]
		});
		expect(await kindOf(provider.restoreMany!('items', [trashIds![0], 9999]))).toMatchObject({
			kind: 'not_found',
			resource: 'trash',
			id: '9999'
		});
		expect((await rowsOf(provider)).map((row) => row.id)).toEqual([3]);
		// Still there: both come back afterwards.
		await expect(provider.restoreMany!('items', trashIds!)).resolves.toEqual({ restored: 2 });
	});

	it('an empty list, a repeated id and one over the limit are bad_request', async () => {
		const provider = withTrash();
		const seen: number[] = [];
		await provider.deleteOne('items', 1, { onTrashed: (id) => seen.push(id) });
		expect(await kindOf(provider.restoreMany!('items', []))).toMatchObject({ kind: 'bad_request' });
		expect(await kindOf(provider.restoreMany!('items', [seen[0], seen[0]]))).toMatchObject({
			kind: 'bad_request'
		});
		const tooMany = Array.from({ length: 1001 }, (_, index) => index + 1);
		expect(await kindOf(provider.restoreMany!('items', tooMany))).toMatchObject({
			kind: 'bad_request'
		});
		expect((await rowsOf(provider)).map((row) => row.id)).toEqual([2, 3]);
	});

	it("a trash id of another resource is not found in this one's trash", async () => {
		const provider = withTrash();
		const seen: number[] = [];
		await provider.deleteOne('items', 1, { onTrashed: (id) => seen.push(id) });
		expect(await kindOf(provider.restoreMany!('notes', seen))).toMatchObject({ kind: 'not_found' });
		expect(await rowsOf(provider, 'notes')).toHaveLength(1);
	});

	it('without `trash: true` a delete answers as before and reuses ids as before', async () => {
		const provider = withTrash();
		const seen: number[] = [];
		await provider.deleteOne('notes', 1, { onTrashed: (id) => seen.push(id) });
		expect(seen).toEqual([]);
		expect((await provider.create<Item>('notes', { name: 'again' })).id).toBe(1);
		await expect(
			provider.deleteMany!('notes', { kind: 'ids', items: [{ id: 1 }] })
		).resolves.toEqual({ deleted: 1 });
	});
});
