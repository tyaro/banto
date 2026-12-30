/**
 * `DataProvider.updateMany` (Issue #1362) on the three providers: what is
 * sent, what an answer must look like, and the InMemory side of the server's
 * `ItemsService::bulk_update`.
 */
import { describe, expect, it, vi } from 'vitest';
import { isProviderError, type ErrorBody } from '../src/errors';
import { onInvalidate } from '../src/invalidate';
import type { UpdateManyRequest } from '../src/provider';
import { createHttpDataProvider } from '../src/providers/http';
import { createInMemoryDataProvider, type InMemorySeed } from '../src/providers/inMemory';
import { createTauriDataProvider } from '../src/providers/tauri';

const request: UpdateManyRequest = {
	kind: 'ids',
	items: [
		{ id: 1, version: 3 },
		{ id: 2, version: 1 }
	],
	changes: { stock: 0, note: null }
};

async function bodyOf(promise: Promise<unknown>): Promise<ErrorBody> {
	try {
		await promise;
	} catch (err) {
		if (isProviderError(err)) return err.body;
		throw err;
	}
	return expect.unreachable('expected a ProviderError');
}

const unreadable = { kind: 'other', message: 'unreadable answer to updateMany' };

const wrongAnswers: [string, unknown][] = [
	['nothing', null],
	['text', 'ok'],
	['an empty object', {}],
	['a missing count', { updated: 2 }],
	['a negative count', { updated: 3, unchanged: -1 }],
	['a fraction', { updated: 1.5, unchanged: 0.5 }],
	['a count as text', { updated: '2', unchanged: 0 }],
	['counts that do not add up', { updated: 1, unchanged: 0 }]
];

function json(status: number, body: unknown): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { 'Content-Type': 'application/json' }
	});
}

describe('updateMany over HTTP and Tauri', () => {
	it('sends the same body on both and returns the two counts', async () => {
		const fetchFn = vi.fn().mockResolvedValue(json(200, { updated: 1, unchanged: 1 }));
		const invoke = vi.fn().mockResolvedValue({ updated: 1, unchanged: 1 });
		const http = createHttpDataProvider({ getToken: () => 'tok', fetchFn });
		const tauri = createTauriDataProvider({ invoke });

		await expect(http.updateMany!('items', request)).resolves.toEqual({
			updated: 1,
			unchanged: 1
		});
		await expect(tauri.updateMany!('items', request)).resolves.toEqual({
			updated: 1,
			unchanged: 1
		});

		expect(fetchFn.mock.calls[0][0]).toBe('/api/items/bulk-update');
		expect(fetchFn.mock.calls[0][1].method).toBe('POST');
		expect(fetchFn.mock.calls[0][1].body).toBe(JSON.stringify(request));
		expect(invoke).toHaveBeenCalledWith('items_bulk_update', { request });
	});

	it.each(wrongAnswers)('an answer with %s cannot be read', async (_, answer) => {
		const http = createHttpDataProvider({
			getToken: () => 'tok',
			fetchFn: vi.fn().mockResolvedValue(json(200, answer))
		});
		const tauri = createTauriDataProvider({ invoke: vi.fn().mockResolvedValue(answer) });

		expect(await bodyOf(http.updateMany!('items', request))).toEqual(unreadable);
		expect(await bodyOf(tauri.updateMany!('items', request))).toEqual(unreadable);
	});

	it('a 2xx that is not JSON cannot be read', async () => {
		const http = createHttpDataProvider({
			getToken: () => 'tok',
			fetchFn: vi.fn().mockResolvedValue(new Response('<html>', { status: 200 }))
		});

		expect(await bodyOf(http.updateMany!('items', request))).toEqual(unreadable);
	});

	it('keeps the server refusal: a 409 with its current record', async () => {
		const body = { kind: 'conflict', message: 'changed', current: { id: 2, version: 5 } };
		const http = createHttpDataProvider({
			getToken: () => 'tok',
			fetchFn: vi.fn().mockResolvedValue(json(409, body))
		});
		const tauri = createTauriDataProvider({ invoke: vi.fn().mockRejectedValue(body) });

		expect(await bodyOf(http.updateMany!('items', request))).toEqual(body);
		expect(await bodyOf(tauri.updateMany!('items', request))).toEqual(body);
	});

	const refusals: [number, ErrorBody][] = [
		[400, { kind: 'bad_request', message: 'no' }],
		[401, { kind: 'unauthorized' }],
		[403, { kind: 'forbidden' }],
		[404, { kind: 'not_found', resource: 'items', id: '1' }],
		[409, { kind: 'conflict', message: 'gone' }],
		[422, { kind: 'validation', field_errors: [{ field: 'stock', message: 'no' }] }]
	];

	it.each(refusals)(
		'a %i with its body is a refusal, on another status it is not',
		async (status, body) => {
			const answered = (with_: number) =>
				createHttpDataProvider({
					getToken: () => 'tok',
					fetchFn: vi.fn().mockResolvedValue(json(with_, body))
				});
			expect(await bodyOf(answered(status).updateMany!('items', request))).toEqual(body);
			for (const wrong of [500, 502, status === 409 ? 422 : 409]) {
				expect(await bodyOf(answered(wrong).updateMany!('items', request))).toEqual(unreadable);
			}
			const tauri = createTauriDataProvider({ invoke: vi.fn().mockRejectedValue(body) });
			expect(await bodyOf(tauri.updateMany!('items', request))).toEqual(body);
		}
	);

	it.each<[string, number, unknown]>([
		['a validation without field_errors', 422, { kind: 'validation' }],
		['a validation with none', 422, { kind: 'validation', field_errors: [] }],
		['field_errors that are not a list', 422, { kind: 'validation', field_errors: 'stock' }],
		[
			'a field error without a message',
			422,
			{ kind: 'validation', field_errors: [{ field: 'a' }] }
		],
		['a field error that is null', 422, { kind: 'validation', field_errors: [null] }],
		['a conflict without a message', 409, { kind: 'conflict' }],
		['a bad_request without a message', 400, { kind: 'bad_request', message: 1 }],
		['a not_found without its record', 404, { kind: 'not_found' }]
	])('%s does not say that nothing changed', async (_, status, body) => {
		const http = createHttpDataProvider({
			getToken: () => 'tok',
			fetchFn: vi.fn().mockResolvedValue(json(status, body))
		});
		const tauri = createTauriDataProvider({ invoke: vi.fn().mockRejectedValue(body) });
		for (const provider of [http, tauri]) {
			const answer = await bodyOf(provider.updateMany!('items', request));
			expect(answer.kind).toBe('other');
		}
	});

	it('keeps a storage error as it is', async () => {
		const body = { kind: 'storage', message: 'disk' };
		const http = createHttpDataProvider({
			getToken: () => 'tok',
			fetchFn: vi.fn().mockResolvedValue(json(500, body))
		});
		expect(await bodyOf(http.updateMany!('items', request))).toEqual(body);
	});

	it('keeps a lost connection a network error', async () => {
		const http = createHttpDataProvider({
			getToken: () => 'tok',
			fetchFn: vi.fn().mockRejectedValue(new TypeError('failed to fetch'))
		});

		await expect(http.updateMany!('items', request)).rejects.toMatchObject({
			networkFailure: 'network'
		});
	});
});

describe('updateMany in memory (same contract as items.rs bulk_update)', () => {
	function provider(extra: Partial<InMemorySeed> = {}) {
		return createInMemoryDataProvider(
			{
				items: {
					rows: [
						{ id: 1, name: 'a', price: 10, stock: 5, updatedAt: '2024-01-01', version: 1 },
						{ id: 2, name: 'b', price: 20, stock: 0, updatedAt: '2024-01-01', version: 1 },
						{ id: 3, name: '', price: 30, stock: 7, updatedAt: '2024-01-01', version: 2 }
					],
					bulkUpdate: {
						fields: ['price', 'stock'],
						validate: (row) => [
							...(row.name === '' ? [{ field: 'name', message: 'required' }] : []),
							...(Number(row.stock) < 0 ? [{ field: 'stock', message: 'min 0' }] : [])
						]
					},
					...extra
				}
			},
			{ latencyMs: 0 }
		);
	}
	type Provider = ReturnType<typeof provider>;

	const rows = async (p: Provider) =>
		(await p.getList<Record<string, unknown>>('items', { sort: [], filters: [] })).rows.map(
			(row) => ({ ...row })
		);

	function update(p: Provider, items: [number, number][], changes: Record<string, unknown>) {
		return p.updateMany!('items', {
			kind: 'ids',
			items: items.map(([id, version]) => ({ id, version })),
			changes
		});
	}

	/** Run `act` and count the change notices it gave. */
	async function noticesOf(act: () => Promise<unknown>): Promise<number> {
		const seen = vi.fn();
		const off = onInvalidate('items', seen);
		try {
			await act().catch(() => {});
		} finally {
			off();
		}
		return seen.mock.calls.length;
	}

	it('writes the rows that change, leaves the others, and gives one notice', async () => {
		const p = provider();
		const before = await rows(p);
		let result: unknown;
		const notices = await noticesOf(async () => {
			result = await update(
				p,
				[
					[2, 1],
					[1, 1]
				],
				{ stock: 0, price: undefined }
			);
		});

		expect(result).toEqual({ updated: 1, unchanged: 1 });
		expect(notices).toBe(1);
		const [first, second] = await rows(p);
		expect(first).toMatchObject({ stock: 0, price: 10, version: 2 });
		expect(first.updatedAt).not.toBe('2024-01-01');
		expect(second).toEqual(before[1]);
	});

	it('gives no notice when nothing is written', async () => {
		const p = provider();
		let result: unknown;
		const notices = await noticesOf(async () => {
			result = await update(p, [[2, 1]], { stock: 0 });
		});

		expect(result).toEqual({ updated: 0, unchanged: 1 });
		expect(notices).toBe(0);
	});

	it('a stale version changes nothing and answers the current row', async () => {
		const p = provider();
		const before = await rows(p);
		const notices = await noticesOf(async () => {
			const body = await bodyOf(
				update(
					p,
					[
						[1, 1],
						[2, 9]
					],
					{ stock: 3 }
				)
			);
			expect(body).toMatchObject({ kind: 'conflict', current: { id: 2, version: 1 } });
		});

		expect(notices).toBe(0);
		expect(await rows(p)).toEqual(before);
	});

	it('a row that is gone is a conflict without current', async () => {
		const p = provider();
		const before = await rows(p);
		const body = await bodyOf(
			update(
				p,
				[
					[1, 1],
					[99, 1]
				],
				{ stock: 3 }
			)
		);

		expect(body.kind).toBe('conflict');
		expect(body).not.toHaveProperty('current');
		expect(await rows(p)).toEqual(before);
	});

	it('refuses a row that has no version, and writes none of the others', async () => {
		const provider = createInMemoryDataProvider({
			mixed: {
				rows: [
					{ id: 1, stock: 5, version: 1 },
					{ id: 2, stock: 5 },
					{ id: 3, stock: 5, version: 'x' }
				]
			}
		});
		const heard = vi.fn();
		const stop = onInvalidate('mixed', heard);
		for (const id of [2, 3]) {
			const answer = await bodyOf(
				provider.updateMany!('mixed', {
					kind: 'ids',
					items: [
						{ id: 1, version: 1 },
						{ id, version: 999 }
					],
					changes: { stock: 0 }
				})
			);
			expect(answer.kind).toBe('bad_request');
		}
		stop();
		for (const id of [1, 2, 3]) {
			expect(await provider.getOne('mixed', id)).toMatchObject({ stock: 5 });
		}
		expect(heard).not.toHaveBeenCalled();
	});

	it('looks at every version before any value', async () => {
		const body = await bodyOf(
			update(
				provider(),
				[
					[1, 1],
					[2, 9]
				],
				{ stock: -1 }
			)
		);

		expect(body.kind).toBe('conflict');
	});

	it('reports a changed field on that field', async () => {
		const p = provider();
		const before = await rows(p);
		const body = await bodyOf(update(p, [[1, 1]], { stock: -1 }));

		expect(body).toEqual({
			kind: 'validation',
			field_errors: [{ field: 'stock', message: 'min 0' }]
		});
		expect(await rows(p)).toEqual(before);
	});

	it('reports another field of a row on `items`, and writes no row', async () => {
		const p = provider();
		const before = await rows(p);
		const body = await bodyOf(
			update(
				p,
				[
					[1, 1],
					[3, 2]
				],
				{ price: 99 }
			)
		);

		expect(body).toEqual({
			kind: 'validation',
			field_errors: [{ field: 'items', message: '行 3: name: required' }]
		});
		expect(await rows(p)).toEqual(before);
	});

	it.each<[string, [number, number][], Record<string, unknown>]>([
		['empty changes', [[1, 1]], {}],
		['only an undefined value', [[1, 1]], { stock: undefined }],
		['a field the seed does not list', [[1, 1]], { name: 'x' }],
		['no rows', [], { stock: 1 }],
		[
			'a repeated id',
			[
				[1, 1],
				[1, 1]
			],
			{ stock: 1 }
		],
		['too many rows', Array.from({ length: 1001 }, (_, i) => [i + 1, 1]), { stock: 1 }],
		['a version that is not an integer', [[1, 1.5]], { stock: 1 }]
	])('refuses %s', async (_, items, changes) => {
		expect((await bodyOf(update(provider(), items, changes))).kind).toBe('bad_request');
	});

	it.each(['id', 'version'])('never sets %s', async (field) => {
		const p = provider({ bulkUpdate: undefined });

		expect((await bodyOf(update(p, [[1, 1]], { [field]: 5 }))).kind).toBe('bad_request');
	});

	it('without `bulkUpdate` sets any other field; null and lists compare by value', async () => {
		const p = createInMemoryDataProvider(
			{ notes: { rows: [{ id: 1, tags: ['a'], memo: undefined, version: 1 }] } },
			{ latencyMs: 0 }
		);
		const items = [{ id: 1, version: 1 }];

		await expect(
			p.updateMany!('notes', { kind: 'ids', items, changes: { tags: ['a'], memo: null } })
		).resolves.toEqual({ updated: 0, unchanged: 1 });
		await expect(
			p.updateMany!('notes', { kind: 'ids', items, changes: { tags: ['b'] } })
		).resolves.toEqual({ updated: 1, unchanged: 0 });
	});
});
