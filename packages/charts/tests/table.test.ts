import { describe, expect, it, vi } from 'vitest';
import {
	nextTablePage,
	seriesTable,
	tablePageCount,
	tablePageRange,
	tablePageSize,
	tableRowKeys
} from '../src/core/table';

const series = (n: number) =>
	Array.from({ length: n }, (_, i) => ({ id: `s${i}`, label: `S${i}` }));
const model = (x: unknown[], n: number, cell = (s: number, r: number) => `${s}/${r}`) =>
	seriesTable({
		x,
		formatX: (v) => String(v),
		series: series(n),
		cell,
		xHeader: 'x',
		seriesHeader: 'series',
		valueHeader: 'value'
	});

describe('paging', () => {
	it('holds at most 500 rows and 2,000 cells, and at least one row', () => {
		expect(tablePageSize(2)).toBe(500);
		expect(tablePageSize(4)).toBe(500);
		expect(tablePageSize(5)).toBe(400);
		expect(tablePageSize(21)).toBe(95);
		expect(tablePageSize(5000)).toBe(1);
	});

	it('counts pages and ranges at the edges', () => {
		expect(tablePageCount(0, 500)).toBe(1);
		expect(tablePageCount(500, 500)).toBe(1);
		expect(tablePageCount(501, 500)).toBe(2);
		expect(tablePageRange(1, 500, 501)).toEqual([500, 501]);
		expect(tablePageRange(0, 500, 0)).toEqual([0, 0]);
	});

	it('follows the last page, keeps other page numbers, clamps on shrink', () => {
		expect(nextTablePage(2, 3, 4, false)).toBe(3);
		expect(nextTablePage(1, 3, 4, false)).toBe(1);
		expect(nextTablePage(1, 3, 1, false)).toBe(0);
		expect(nextTablePage(2, 4, 2, false)).toBe(1);
	});

	it('treats a single page as the last one only for a table that opens at the end', () => {
		expect(nextTablePage(0, 1, 2, true)).toBe(1);
		expect(nextTablePage(0, 1, 2, false)).toBe(0);
	});
});

describe('row keys', () => {
	it('uses the axis value, and the data index where values repeat or have no text', () => {
		const key = tableRowKeys(['a', 'b', 'a', 1, '1', {}, new Date(5)]);
		const keys = Array.from({ length: 7 }, (_, i) => key(i));
		expect(keys).toEqual([
			'index:0',
			'string:b',
			'index:2',
			'number:1',
			'string:1',
			'index:5',
			'date:5'
		]);
		expect(new Set(keys).size).toBe(7);
	});

	it('takes the data index from the caller when rows are left out', () => {
		const key = tableRowKeys([1, 1], (i) => i + 10);
		expect([key(0), key(1)]).toEqual(['index:10', 'index:11']);
	});
});

describe('seriesTable', () => {
	it('has one column per series up to 20', () => {
		const m = model(['a', 'b'], 20);
		expect(m.columns).toHaveLength(21);
		expect(m.rowCount).toBe(2);
		expect(m.row(1).slice(0, 3)).toEqual(['b', '0/1', '1/1']);
	});

	it('switches to (x, series, value) from 21 series, keyed by x and series id', () => {
		const m = model(['a', 'b'], 21);
		expect(m.columns.map((c) => c.label)).toEqual(['x', 'series', 'value']);
		expect(m.rowCount).toBe(42);
		expect(m.row(22)).toEqual(['b', 'S1', '1/1']);
		expect(m.rowKey(22)).toBe(JSON.stringify(['string:b', 's1']));
		expect(new Set(Array.from({ length: 42 }, (_, i) => m.rowKey(i))).size).toBe(42);
	});

	it('formats nothing until a row is asked for', () => {
		const cell = vi.fn(() => 'v');
		const m = model(
			Array.from({ length: 10_000 }, (_, i) => i),
			3,
			cell
		);
		m.rowKey(9999);
		expect(cell).not.toHaveBeenCalled();
		m.row(0);
		expect(cell).toHaveBeenCalledTimes(3);
	});
});
