import { filterRows, searchRows } from '@banto/grid-svelte';
import { describe, expect, it } from 'vitest';
import * as m from '#lib/paraglide/messages.js';
import { auditFieldLabel } from '#lib/resource/auditChanges.js';
import { resourceColumns } from '#lib/resource/columns.js';
import { quotesResource } from './quotes';

describe('the quotes resource in the audit log (#1360)', () => {
	it('names the fields and the paths into the lines', () => {
		expect(auditFieldLabel('quotes', 'total')).toBe(m['quotes.fieldTotal']());
		expect(auditFieldLabel('quotes', '/lines/12/quantity')).toBe(
			m['quotes.auditLineField']({ id: '12', field: m['quotes.lineQuantity']() })
		);
		expect(auditFieldLabel('quotes', '/lines/15')).toBe(m['quotes.auditLine']({ id: '15' }));
		expect(auditFieldLabel('quotes', '/lines/15/other')).toBe('/lines/15/other');
	});
});

// #1357: the list is server mode, and `ResourceListPage` asks these columns
// whether a row just saved is still listed.
describe('quotes search folds the title and the customer (#1357)', () => {
	const columns = resourceColumns(quotesResource);
	const row = { id: 1, title: 'ｱﾌﾞﾗ見積', customer: 'Ａ１商事' };

	it('a row still matches a folded search and filter', () => {
		expect(searchRows([row], 'あぶら', columns)).toHaveLength(1);
		expect(searchRows([row], 'a1', columns)).toHaveLength(1);
		for (const [field, value] of [
			['title', 'アブラ'],
			['customer', 'a1']
		]) {
			expect(filterRows([row], [{ field, op: 'contains', value }], columns)).toHaveLength(1);
		}
	});
});
