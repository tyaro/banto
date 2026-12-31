import { describe, expect, it } from 'vitest';
import type { NavCount } from '#lib/navCounts.svelte.js';
import { navBadgeText, navCountBadge } from './navCountBadge';

const count: NavCount = {
	read: async () => 0,
	label: (value) => `${value} overdue`,
	href: () => '/inspections?view=overdue&view.strict=server'
};

describe('navCountBadge (#1366)', () => {
	it('shows nothing for 0 (zero, not read yet, not allowed)', () => {
		expect(navCountBadge(count, 0, false)).toBeUndefined();
		expect(navCountBadge(count, Number.NaN, false)).toBeUndefined();
	});

	it('is a link of its own, named by the label', () => {
		expect(navCountBadge(count, 3, false)).toEqual({
			text: '3',
			label: '3 overdue',
			href: '/inspections?view=overdue&view.strict=server'
		});
	});

	it('caps the text at 99+ and keeps the exact number in the label', () => {
		expect(navCountBadge(count, 99, false)?.text).toBe('99');
		expect(navCountBadge(count, 100, false)).toMatchObject({ text: '99+', label: '100 overdue' });
		expect(navBadgeText(1234)).toBe('99+');
	});

	it('is not a link in the folded sidebar (a dot), nor without an href', () => {
		expect(navCountBadge(count, 3, true)).toEqual({ text: '3', label: '3 overdue' });
		const { href: _href, ...plain } = count;
		expect(navCountBadge(plain, 3, false)).toEqual({ text: '3', label: '3 overdue' });
	});
});
