import { describe, expect, it } from 'vitest';
import * as m from '#lib/paraglide/messages.js';
import { auditFieldLabel } from '#lib/resource/auditChanges.js';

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
