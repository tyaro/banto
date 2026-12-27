import { describe, expect, it, vi } from 'vitest';
import type { ListParams, ListResult } from '@banto/admin-core';
import { pickSelectedRows, readAllRows } from './exportRows';
import { ROW_READ_LIMIT, rowsTruncated } from './rowLimit';

type Row = { id: number; group?: number };

const rowsUpTo = (n: number): Row[] => Array.from({ length: n }, (_, i) => ({ id: i + 1 }));

/** A source over a mutable array; `after(n)` runs after the n-th request (1-based). */
function source(data: Row[], after: (call: number, data: Row[]) => void = () => {}) {
	let calls = 0;
	const getList = vi.fn(async (params: ListParams): Promise<ListResult<Row>> => {
		const { offset, limit } = params.pagination!;
		const result = { rows: data.slice(offset, offset + limit!), totalCount: data.length };
		after(++calls, data);
		return result;
	});
	return getList;
}

const conditions = { sort: [], filters: [] };
const ids = (result: Awaited<ReturnType<typeof readAllRows<Row>>>) =>
	result.kind === 'ok' ? result.rows.map((row) => row.id) : result.kind;

describe('rowsTruncated', () => {
	it('is true only when the server holds more than was read', () => {
		expect(rowsTruncated(ROW_READ_LIMIT, ROW_READ_LIMIT)).toBe(false);
		expect(rowsTruncated(ROW_READ_LIMIT + 1, ROW_READ_LIMIT)).toBe(true);
	});
});

describe('readAllRows (#1325)', () => {
	it('reads exactly the limit in one request', async () => {
		const getList = source(rowsUpTo(ROW_READ_LIMIT));
		const result = await readAllRows(getList, conditions);
		expect(result.kind === 'ok' && result.rows.length).toBe(ROW_READ_LIMIT);
		expect(getList).toHaveBeenCalledTimes(1);
	});

	it('reads one row past the limit in a second request', async () => {
		const getList = source(rowsUpTo(ROW_READ_LIMIT + 1));
		const result = await readAllRows(getList, conditions);
		expect(result.kind === 'ok' && result.rows.length).toBe(ROW_READ_LIMIT + 1);
		expect(result.kind === 'ok' && result.rows.at(-1)?.id).toBe(ROW_READ_LIMIT + 1);
		expect(getList).toHaveBeenCalledTimes(2);
	});

	it('reads many pages in order, passing the conditions through', async () => {
		const getList = source(rowsUpTo(10));
		const params = { sort: [], filters: [], search: 'a' };
		expect(ids(await readAllRows(getList, params, { pageSize: 3 }))).toEqual(
			rowsUpTo(10).map((row) => row.id)
		);
		for (const [call] of getList.mock.calls) expect(call.search).toBe('a');
	});

	it('keeps tied rows once each when the order is total', async () => {
		const data = rowsUpTo(7).map((row) => ({ ...row, group: 1 }));
		expect(ids(await readAllRows(source(data), conditions, { pageSize: 3 }))).toEqual([
			1, 2, 3, 4, 5, 6, 7
		]);
	});

	it('takes rows appended while reading', async () => {
		const getList = source(rowsUpTo(5), (call, data) => {
			if (call === 1) data.push({ id: 6 });
		});
		expect(ids(await readAllRows(getList, conditions, { pageSize: 3 }))).toEqual([
			1, 2, 3, 4, 5, 6
		]);
	});

	it('reads once more when a row is deleted before the boundary', async () => {
		const getList = source(rowsUpTo(8), (call, data) => {
			if (call === 1) data.shift();
		});
		expect(ids(await readAllRows(getList, conditions, { pageSize: 3 }))).toEqual([
			2, 3, 4, 5, 6, 7, 8
		]);
	});

	it('notices a delete and an insert that leave the count equal', async () => {
		const getList = source(rowsUpTo(6), (call, data) => {
			if (call !== 1) return;
			data.shift();
			data.push({ id: 7 });
		});
		// Without the overlap row the first read would hold 1-3, 5-7: six rows, "complete".
		expect(ids(await readAllRows(getList, conditions, { pageSize: 3 }))).toEqual([
			2, 3, 4, 5, 6, 7
		]);
	});

	it('gives up when the data moves during both reads', async () => {
		let next = 100;
		const getList = source(rowsUpTo(8), (_call, data) => {
			data.shift();
			data.push({ id: next++ });
		});
		expect(await readAllRows(getList, conditions, { pageSize: 3 })).toEqual({ kind: 'changed' });
		expect(getList.mock.calls.length).toBeLessThanOrEqual(4);
	});

	it('ends on an empty answer that still claims rows', async () => {
		const getList = vi.fn(async () => ({ rows: [] as Row[], totalCount: 5 }));
		expect(await readAllRows(getList, conditions)).toEqual({ kind: 'changed' });
		expect(getList).toHaveBeenCalledTimes(2);
	});

	it('ends when a source ignores the offset', async () => {
		const getList = vi.fn(async () => ({ rows: rowsUpTo(1), totalCount: 5 }));
		expect(await readAllRows(getList, conditions)).toEqual({ kind: 'changed' });
		expect(getList.mock.calls.length).toBeLessThanOrEqual(4);
	});

	it('returns nothing to save for an empty list', async () => {
		expect(await readAllRows(source([]), conditions)).toEqual({ kind: 'ok', rows: [] });
	});

	it('rejects when a later page fails', async () => {
		const data = rowsUpTo(8);
		const inner = source(data);
		const getList = vi.fn(async (params: ListParams) => {
			if (params.pagination!.offset > 0) throw new Error('boom');
			return inner(params);
		});
		await expect(readAllRows(getList, conditions, { pageSize: 3 })).rejects.toThrow('boom');
	});

	it('stops when the screen or session is gone, sending no further request', async () => {
		let active = true;
		const getList = source(rowsUpTo(8), () => {
			active = false;
		});
		const result = await readAllRows(getList, conditions, {
			pageSize: 3,
			isActive: () => active
		});
		expect(result).toEqual({ kind: 'stopped' });
		expect(getList).toHaveBeenCalledTimes(1);
	});
});

describe('pickSelectedRows (#1354)', () => {
	const rows = [{ id: 3 }, { id: 1 }, { id: 2 }, { id: 10 }];

	it('keeps the order of the list, not the order of the selection', () => {
		expect(pickSelectedRows(rows, [10, 2, 3])).toEqual({
			rows: [{ id: 3 }, { id: 2 }, { id: 10 }],
			missing: 0
		});
	});

	it('counts the selected rows that are no longer there', () => {
		expect(pickSelectedRows(rows, [1, 99, 100])).toEqual({ rows: [{ id: 1 }], missing: 2 });
	});

	it('returns no rows when every selected row is gone', () => {
		expect(pickSelectedRows(rows, [98, 99])).toEqual({ rows: [], missing: 2 });
		expect(pickSelectedRows([], [1])).toEqual({ rows: [], missing: 1 });
	});

	it('matches a number id and a string id', () => {
		expect(pickSelectedRows(rows, ['1'])).toEqual({ rows: [{ id: 1 }], missing: 0 });
		expect(pickSelectedRows([{ id: 'A-1' }, { id: '2' }], [2, 'A-1'])).toEqual({
			rows: [{ id: 'A-1' }, { id: '2' }],
			missing: 0
		});
	});
});
