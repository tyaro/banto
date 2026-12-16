import { afterEach, describe, expect, it } from 'vitest';
import { defaultChartMessages, type ChartMessages } from '@banto/charts';
import { overwriteGetLocale, type Locale } from '#lib/paraglide/runtime.js';
import { chartMessages } from './chartMessages.js';

const use = (l: Locale) => overwriteGetLocale(() => l);

/** Calls every message with sample arguments; returns key -> string. */
function render(t: ChartMessages): Record<string, string> {
	return Object.fromEntries(
		(Object.entries(t) as [string, (...args: string[]) => string][]).map(([key, text]) => [
			key,
			text('A', 'B', 'C')
		])
	);
}

describe('chartMessages', () => {
	afterEach(() => use('ja'));

	it('ja keeps the package defaults (no visual change)', () => {
		use('ja');
		expect(render(chartMessages())).toEqual(render(defaultChartMessages));
	});

	it('en has no Japanese left and fills every key', () => {
		use('en');
		const en = render(chartMessages());
		expect(Object.keys(en).sort()).toEqual(Object.keys(defaultChartMessages).sort());
		for (const [key, text] of Object.entries(en)) {
			expect(text, key).not.toMatch(/[\u3000-\u30ff\u4e00-\u9fff\uff00-\uffef]/);
			expect(text, key).not.toBe('');
		}
	});
});
