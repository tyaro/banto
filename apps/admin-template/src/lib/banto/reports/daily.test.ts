/**
 * The daily report has one template per language (#1358). A change to one must
 * reach the other: same `{{…}}` placeholders, same blocks.
 */
import { renderReport } from '@banto/report';
import { describe, expect, it } from 'vitest';
import en from './daily.en.md?raw';
import ja from './daily.md?raw';

const tokens = (template: string) =>
	[...template.matchAll(/\{\{\s*(.*?)\s*\}\}/g)].map((match) => match[1]);
/** `{{#each …}}` / `{{/if}}` in order: the nesting. */
const blocks = (template: string) => tokens(template).filter((t) => /^[#/]/.test(t));
const data = {
	date: '2026-01-15',
	totalCount: 2,
	stockTotal: 1500,
	avgPrice: 1234,
	lowStockCount: 1,
	lowStockThreshold: 10,
	categories: [{ category: 'c', count: 2, stock: 1500 }],
	lowStock: [{ name: 'n', stock: 3 }]
};
/** The HTML's tags in order: headings, tables, columns and page breaks. */
const shape = (template: string) => renderReport(template, data).html.match(/<\/?[a-z][a-z0-9]*/g);

describe('daily report templates', () => {
	it('fill in the same placeholders', () => {
		expect([...tokens(en)].sort()).toEqual([...tokens(ja)].sort());
	});

	it('have the same blocks', () => {
		expect(blocks(en)).toEqual(blocks(ja));
		expect(shape(en)).toEqual(shape(ja));
	});

	it('render without warnings', () => {
		expect(renderReport(ja, data).warnings).toEqual([]);
		expect(renderReport(en, data).warnings).toEqual([]);
	});
});
