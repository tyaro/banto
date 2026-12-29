import { describe, expect, it } from 'vitest';
import * as m from '#lib/paraglide/messages.js';
import {
	addRow,
	duplicateLines,
	lineAmount,
	MAX_LINES,
	moveLineErrors,
	moveRow,
	numberText,
	parseLineError,
	parseNumberText,
	rebaseLines,
	removeRow,
	sameLines,
	setRowField,
	totalOf,
	validateLines,
	type LineValue
} from './quoteLines';

const line = (over: Partial<LineValue> = {}): LineValue => ({
	description: '部品',
	quantity: 2,
	unitPrice: 100,
	...over
});

describe('number input text', () => {
	it('reads whole numbers, keeps other text, and empties to null', () => {
		expect(parseNumberText('12')).toBe(12);
		expect(parseNumberText(' 007 ')).toBe(7);
		expect(parseNumberText('-0')).toBe(0);
		expect(parseNumberText('')).toBeNull();
		expect(parseNumberText('  ')).toBeNull();
		for (const text of ['1.', '1.5', '-', '1e3', '１２', 'abc', '99999999999999999999']) {
			expect(parseNumberText(text)).toBe(text);
		}
		expect(numberText(null)).toBe('');
		expect(numberText(0)).toBe('0');
		expect(numberText('1.')).toBe('1.');
	});
});

describe('totals', () => {
	it('counts a line that is not two numbers as 0', () => {
		expect(lineAmount(line())).toBe(200);
		expect(lineAmount(line({ quantity: null }))).toBe(0);
		expect(lineAmount(line({ unitPrice: '1.5' }))).toBe(0);
		expect(totalOf([line(), line({ quantity: 'x' }), line({ quantity: 3 })])).toBe(500);
		expect(totalOf(undefined)).toBe(0);
	});
});

describe('sameLines', () => {
	it('compares id, contents and order', () => {
		const rows = [line({ id: 1 }), line({ id: 2, description: 'b' })];
		expect(
			sameLines(
				rows,
				rows.map((row) => ({ ...row }))
			)
		).toBe(true);
		expect(sameLines(rows, [rows[1]!, rows[0]!])).toBe(false);
		expect(sameLines(rows, [rows[0]!])).toBe(false);
		expect(sameLines(rows, [rows[0]!, { ...rows[1]!, quantity: 3 }])).toBe(false);
		expect(sameLines(rows, [rows[0]!, line({ description: 'b' })])).toBe(false);
	});
});

describe('validateLines', () => {
	it('accepts the edges of the ranges and nothing at all', () => {
		expect(validateLines(undefined)).toEqual({});
		expect(validateLines([])).toEqual({});
		expect(
			validateLines([
				line({ quantity: 0, unitPrice: 0, description: 'a'.repeat(80) }),
				line({ quantity: 9999, unitPrice: 9_999_999, description: `  ${'a'.repeat(80)}\u3000` })
			])
		).toEqual({});
	});

	it('names each error as the server does', () => {
		expect(
			validateLines([
				line(),
				line({ description: ' \u3000', quantity: null, unitPrice: '1.5' }),
				line({ description: '𩸽'.repeat(41), quantity: -1, unitPrice: 10_000_000 })
			])
		).toEqual({
			'lines.1.description': m['validation.required'](),
			'lines.1.quantity': m['validation.required'](),
			'lines.1.unitPrice': m['validation.integer'](),
			'lines.2.description': m['validation.maxLength']({ max: 80 }),
			'lines.2.quantity': m['validation.min']({ min: 0 }),
			'lines.2.unitPrice': m['validation.max']({ max: 9_999_999 })
		});
		expect(validateLines([line({ quantity: '99999999999999999999' })])).toEqual({
			'lines.0.quantity': m['validation.max']({ max: 9999 })
		});
	});

	it('refuses more than the maximum number of lines', () => {
		const rows = Array.from({ length: MAX_LINES }, () => line());
		expect(validateLines(rows)).toEqual({});
		expect(validateLines([...rows, line()])).toEqual({
			lines: m['quotes.linesMax']({ max: MAX_LINES })
		});
		expect(addRow(rows)).toHaveLength(MAX_LINES);
	});
});

describe('rebase and duplicate', () => {
	const mine = [line({ id: 1 }), line({ id: 2 }), line({ description: 'new' })];

	it('drops only the ids the other record no longer has', () => {
		const rebased = rebaseLines(mine, [line({ id: 1, quantity: 9 })]) as LineValue[];
		expect(rebased.map((row) => row.id)).toEqual([1, undefined, undefined]);
		expect('id' in rebased[1]!).toBe(false);
		expect(rebaseLines(mine, undefined)).toBe(mine);
	});

	it('copies every line as a new one, without touching the source', () => {
		const copy = duplicateLines(mine);
		expect(copy.map((row) => 'id' in row)).toEqual([false, false, false]);
		expect(mine[0]!.id).toBe(1);
	});
});

describe('row operations', () => {
	it('keeps the key order of an edited line, so typing it back is clean', () => {
		const rows = [line({ id: 1 })];
		const back = setRowField(setRowField(rows, 0, 'quantity', 5), 0, 'quantity', 2);
		expect(JSON.stringify(back)).toBe(JSON.stringify(rows));
	});

	it('moves and removes', () => {
		expect(moveRow(['a', 'b', 'c'], 0, 1)).toEqual(['b', 'a', 'c']);
		expect(moveRow(['a', 'b'], 0, -1)).toEqual(['a', 'b']);
		expect(moveRow(['a', 'b'], 1, 1)).toEqual(['a', 'b']);
		expect(removeRow(['a', 'b', 'c'], 1)).toEqual(['a', 'c']);
	});

	it('moves the errors with their rows', () => {
		const errors = { lines: 'all', 'lines.0.quantity': 'q', 'lines.2.description': 'd' };
		expect(moveLineErrors(errors, (at) => (at === 0 ? null : at > 0 ? at - 1 : at), false)).toEqual(
			{
				'lines.1.description': 'd'
			}
		);
		expect(moveLineErrors(errors, (at) => (at === 0 ? 1 : at), true)).toEqual({
			lines: 'all',
			'lines.1.quantity': 'q',
			'lines.2.description': 'd'
		});
		expect(parseLineError('lines.12.unitPrice')).toEqual({ index: 12, field: 'unitPrice' });
		expect(parseLineError('lines.1')).toBeNull();
		expect(parseLineError('lines')).toBeNull();
	});
});
