// @vitest-environment jsdom
/**
 * `locale` sets the grouping of the default `yen` / `number` formats. Omitted
 * keeps the device's locale; a caller's formatter wins; `date` never changes.
 */
import { cleanup, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { renderReport } from '../src/core/index';
import ReportView from '../src/ReportView.svelte';

const template = '{{ n | number }} / {{ n | yen }} / {{ d | date }}';
const data = { n: 1234567, d: '2026-01-15' };

afterEach(cleanup);

describe('renderReport: locale', () => {
	it('groups numbers in that locale and leaves ¥ and the date alone', () => {
		const { html } = renderReport(template, data, { locale: 'de-DE' });
		expect(html).toBe('<div class="report-body"><p>1.234.567 / ¥1.234.567 / 2026-01-15</p></div>');
	});

	it("keeps the device's locale without it", () => {
		const n = (1234567).toLocaleString();
		expect(renderReport(template, data).html).toBe(
			`<div class="report-body"><p>${n} / ¥${n} / 2026-01-15</p></div>`
		);
	});

	it('is replaced by a caller’s formatter, for that name only', () => {
		const { html } = renderReport(template, data, {
			locale: 'de-DE',
			formatters: { yen: () => 'custom' }
		});
		expect(html).toBe('<div class="report-body"><p>1.234.567 / custom / 2026-01-15</p></div>');
	});

	it('throws for a string Intl rejects', () => {
		expect(() => renderReport(template, data, { locale: 'not a locale' })).toThrow(RangeError);
	});
});

describe('ReportView: locale', () => {
	it('passes it on, and follows a later change', async () => {
		const { container, rerender } = render(ReportView, { template, data, locale: 'de-DE' });
		expect(container.textContent).toContain('1.234.567');
		await rerender({ locale: 'en-US' });
		expect(container.textContent).toContain('1,234,567');
	});
});
