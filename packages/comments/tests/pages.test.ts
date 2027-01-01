import { describe, expect, it } from 'vitest';
import { countText } from '../src/core/count';
import { deviceDateTime } from '../src/core/format';
import {
	applyLocal,
	mergeOlder,
	oldestId,
	putRow,
	readThrough,
	removeRow
} from '../src/core/pages';
import type { CommentPage } from '../src/types';
import { page, row } from './helpers';

const ids = (rows: { id: number }[]) => rows.map((entry) => entry.id);

describe('putRow', () => {
	it('puts a new comment in its place, newest first', () => {
		expect(ids(putRow(page([5, 3]).rows, row(7)))).toEqual([7, 5, 3]);
		expect(ids(putRow(page([5, 3]).rows, row(4)))).toEqual([5, 4, 3]);
		expect(ids(putRow(page([5, 3]).rows, row(1)))).toEqual([5, 3, 1]);
		expect(ids(putRow([], row(1)))).toEqual([1]);
	});

	it('replaces an older version of the same comment and adds no second row', () => {
		const next = putRow(page([5, 3]).rows, row(3, { version: 2, body: 'new' }));
		expect(ids(next)).toEqual([5, 3]);
		expect(next[1].body).toBe('new');
	});

	it('keeps the row it has when that is not older', () => {
		const rows = [row(3, { version: 2, body: 'newer' })];
		expect(putRow(rows, row(3, { version: 1, body: 'old' }))).toBe(rows);
	});
});

describe('applyLocal', () => {
	it('gives a list read the writes it has not seen', () => {
		const next = applyLocal(page([3, 2, 1]).rows, [
			// Not in the list: it may be deleted again, so it is not added.
			{ type: 'put', row: row(4) },
			{ type: 'remove', id: 2 },
			{ type: 'put', row: row(1, { version: 2 }) }
		]);
		expect(ids(next)).toEqual([3, 1]);
		expect(next[1].version).toBe(2);
	});

	it('does not repeat a comment the read already has', () => {
		expect(ids(applyLocal(page([4, 3]).rows, [{ type: 'put', row: row(4) }]))).toEqual([4, 3]);
	});

	it('answers the same list when nothing is to be removed', () => {
		const rows = page([2, 1]).rows;
		expect(removeRow(rows, 9)).toBe(rows);
	});
});

describe('mergeOlder', () => {
	it('adds the rows it does not have and tells which', () => {
		const merged = mergeOlder(page([5, 4]).rows, page([4, 3, 2]).rows);
		expect(ids(merged.rows)).toEqual([5, 4, 3, 2]);
		expect(ids(merged.added)).toEqual([3, 2]);
	});

	it('answers the same list for an empty page', () => {
		const rows = page([5, 4]).rows;
		expect(mergeOlder(rows, [])).toEqual({ rows, added: [] });
		expect(mergeOlder(rows, []).rows).toBe(rows);
	});
});

describe('oldestId', () => {
	it('is the smallest id, or undefined without rows', () => {
		expect(oldestId(page([5, 2, 3]).rows)).toBe(2);
		expect(oldestId([])).toBeUndefined();
	});
});

describe('readThrough', () => {
	function server(pages: Record<string, CommentPage>) {
		const asked: (number | undefined)[] = [];
		const list = async (before?: number) => {
			asked.push(before);
			return pages[String(before)];
		};
		return { asked, list };
	}

	it('reads the first page only when nothing older was on screen', async () => {
		const { asked, list } = server({ undefined: page([9, 8], true) });
		expect(await readThrough(list)).toEqual(page([9, 8], true));
		expect(asked).toEqual([undefined]);
	});

	it('reads on until the comment that was on screen is reached', async () => {
		const { asked, list } = server({
			undefined: page([9, 8], true),
			8: page([7, 6], true),
			6: page([5, 4], true)
		});
		const read = await readThrough(list, 5);
		expect(ids(read.rows)).toEqual([9, 8, 7, 6, 5, 4]);
		expect(read.hasMore).toBe(true);
		expect(asked).toEqual([undefined, 8, 6]);
	});

	it('stops where the list ends, also before the comment that was on screen', async () => {
		const { asked, list } = server({ undefined: page([9, 8], true), 8: page([7], false) });
		expect(await readThrough(list, 2)).toEqual(page([9, 8, 7], false));
		expect(asked).toEqual([undefined, 8]);
	});

	it('takes an empty page after "more" as the end', async () => {
		const { list } = server({ undefined: page([9, 8], true), 8: page([], true) });
		expect(await readThrough(list, 2)).toEqual(page([9, 8], false));
	});

	it('ends when a page does not go further down', async () => {
		const { asked, list } = server({ undefined: page([9, 8], true), 8: page([9, 8], true) });
		expect(await readThrough(list, 2)).toEqual(page([9, 8], false));
		expect(asked).toEqual([undefined, 8]);
	});
});

describe('countText', () => {
	const messages = {
		count: (shown: number) => `${shown} 件`,
		countOrMore: (shown: number) => `${shown} 件以上`
	};

	it('tells the number shown, "or more" while older ones are not loaded', () => {
		expect(countText(3, false, messages)).toBe('3 件');
		expect(countText(50, true, messages)).toBe('50 件以上');
		expect(countText(0, false, messages)).toBe('0 件');
	});
});

describe('deviceDateTime', () => {
	it('shows a text that is not a date as it came', () => {
		expect(deviceDateTime('not a date')).toBe('not a date');
	});

	it('formats a date', () => {
		expect(deviceDateTime('2027-01-01T00:00:00Z')).not.toBe('2027-01-01T00:00:00Z');
	});
});
