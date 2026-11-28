// @vitest-environment jsdom
/**
 * @banto/ui Pagination (Issue #1070): the nav landmark, previous / next
 * disabled at the ends, the page asked through `onPageChange`, the page-size
 * select (only with both `pageSize` and `pageSizeOptions`), the total, the
 * polite announcement of a page change (silent on mount), the focus handed
 * over when a button becomes disabled, `messages` overrides and `pageCount` 0.
 * The look (density, wrapping) is the theme's CSS and the visual suite's.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Pagination, defaultUiMessages } from '../src/index';
import PaginationHarness from './fixtures/PaginationHarness.svelte';

afterEach(cleanup);

const prev = () => screen.getByRole('button', { name: '前へ' }) as HTMLButtonElement;
const next = () => screen.getByRole('button', { name: '次へ' }) as HTMLButtonElement;
const pageText = () => document.querySelector('[data-pagination="page"]')?.textContent;
const status = () => screen.getByRole('status').textContent;

describe('Pagination', () => {
	it('is a named nav with the page indicator and both buttons', () => {
		render(Pagination, { page: 2, pageCount: 3, onPageChange: () => {} });
		const nav = screen.getByRole('navigation', { name: defaultUiMessages.paginationLabel() });
		expect(nav.contains(prev())).toBe(true);
		expect(pageText()).toBe('2 / 3');
		expect(prev().disabled).toBe(false);
		expect(next().disabled).toBe(false);
		expect(prev().type).toBe('button');
		// No select and no total unless asked for.
		expect(screen.queryByRole('combobox')).toBeNull();
		expect(nav.textContent).not.toContain('件');
	});

	it('takes the nav name from label', () => {
		render(Pagination, { page: 1, pageCount: 1, onPageChange: () => {}, label: 'Alarm pages' });
		expect(screen.getByRole('navigation', { name: 'Alarm pages' })).toBeTruthy();
	});

	it('disables previous on the first page and next on the last', () => {
		const first = render(Pagination, { page: 1, pageCount: 3, onPageChange: () => {} });
		expect(prev().disabled).toBe(true);
		expect(next().disabled).toBe(false);
		first.unmount();
		render(Pagination, { page: 3, pageCount: 3, onPageChange: () => {} });
		expect(prev().disabled).toBe(false);
		expect(next().disabled).toBe(true);
	});

	it('asks for the neighbouring page and keeps showing the page it is given', async () => {
		const onPageChange = vi.fn();
		render(Pagination, { page: 2, pageCount: 5, onPageChange });
		await fireEvent.click(next());
		expect(onPageChange).toHaveBeenLastCalledWith(3);
		await fireEvent.click(prev());
		expect(onPageChange).toHaveBeenLastCalledWith(1);
		// Controlled: nothing moves until the host changes `page`.
		expect(pageText()).toBe('2 / 5');
	});

	it('shows a page outside the range clamped, without calling the host', () => {
		const onPageChange = vi.fn();
		render(Pagination, { page: 9, pageCount: 3, onPageChange });
		expect(pageText()).toBe('3 / 3');
		expect(next().disabled).toBe(true);
		expect(onPageChange).not.toHaveBeenCalled();
	});

	it('shows "0 / 0" with both buttons disabled when there is no page', () => {
		render(Pagination, { page: 1, pageCount: 0, onPageChange: () => {}, totalCount: 0 });
		expect(pageText()).toBe('0 / 0');
		expect(prev().disabled).toBe(true);
		expect(next().disabled).toBe(true);
		expect(screen.getByText('全 0 件')).toBeTruthy();
	});

	it('announces a page change politely, and nothing on mount', async () => {
		render(PaginationHarness, { pageCount: 5 });
		const region = screen.getByRole('status');
		expect(region.getAttribute('aria-live')).toBe('polite');
		expect(status()).toBe('');
		await fireEvent.click(next());
		expect(pageText()).toBe('2 / 5');
		expect(status()).toBe('2 / 5 ページ');
		await fireEvent.click(next());
		expect(status()).toBe('3 / 5 ページ');
		await fireEvent.click(prev());
		expect(status()).toBe('2 / 5 ページ');
	});

	it('announces a page the host changed, but not a pageCount-only change', async () => {
		const view = render(Pagination, { page: 1, pageCount: 5, onPageChange: () => {} });
		await view.rerender({ pageCount: 4 });
		expect(pageText()).toBe('1 / 4');
		expect(status()).toBe('');
		await view.rerender({ page: 4 });
		expect(status()).toBe('4 / 4 ページ');
	});

	it('hands the focus to the other button when the focused one becomes disabled', async () => {
		render(PaginationHarness, { page: 2, pageCount: 3 });
		next().focus();
		await fireEvent.click(next());
		await tick();
		expect(next().disabled).toBe(true);
		expect(document.activeElement).toBe(prev());
		await fireEvent.click(prev());
		await tick();
		// Page 2: both enabled, the focus stays where it is.
		expect(document.activeElement).toBe(prev());
		await fireEvent.click(prev());
		await tick();
		expect(prev().disabled).toBe(true);
		expect(document.activeElement).toBe(next());
	});

	it('leaves the focus alone when it is not on the button that became disabled', async () => {
		const view = render(Pagination, { page: 2, pageCount: 3, onPageChange: () => {} });
		const outside = document.createElement('button');
		document.body.append(outside);
		outside.focus();
		await view.rerender({ page: 3 });
		await tick();
		expect(document.activeElement).toBe(outside);
		outside.remove();
	});

	it('draws the page-size select only with both pageSize and pageSizeOptions', () => {
		const only = render(Pagination, {
			page: 1,
			pageCount: 2,
			onPageChange: () => {},
			pageSize: 20
		});
		expect(screen.queryByRole('combobox')).toBeNull();
		only.unmount();
		render(Pagination, {
			page: 1,
			pageCount: 2,
			onPageChange: () => {},
			pageSize: 50,
			pageSizeOptions: [20, 50, 100]
		});
		const select = screen.getByRole('combobox', { name: '表示件数' }) as HTMLSelectElement;
		expect(select.value).toBe('50');
		expect([...select.options].map((option) => option.textContent)).toEqual([
			'20 件',
			'50 件',
			'100 件'
		]);
	});

	it('adds a pageSize that is not among the options', () => {
		render(Pagination, {
			page: 1,
			pageCount: 2,
			onPageChange: () => {},
			pageSize: 30,
			pageSizeOptions: [20, 50]
		});
		const select = screen.getByRole('combobox') as HTMLSelectElement;
		expect([...select.options].map((option) => option.value)).toEqual(['20', '30', '50']);
		expect(select.value).toBe('30');
	});

	it('reports the picked page size as a number and follows the host', async () => {
		const onPageSizeChange = vi.fn();
		render(PaginationHarness, {
			pageCount: 2,
			pageSize: 20,
			pageSizeOptions: [20, 50, 100],
			onPageSizeChange
		});
		const select = screen.getByRole('combobox') as HTMLSelectElement;
		await fireEvent.change(select, { target: { value: '100' } });
		expect(onPageSizeChange).toHaveBeenCalledTimes(1);
		expect(onPageSizeChange).toHaveBeenCalledWith(100);
		expect(select.value).toBe('100');
	});

	it('keeps showing pageSize when the host does not take the choice', async () => {
		const onPageSizeChange = vi.fn();
		render(Pagination, {
			page: 1,
			pageCount: 2,
			onPageChange: () => {},
			pageSize: 20,
			pageSizeOptions: [20, 50],
			onPageSizeChange
		});
		const select = screen.getByRole('combobox') as HTMLSelectElement;
		await fireEvent.change(select, { target: { value: '50' } });
		expect(onPageSizeChange).toHaveBeenCalledWith(50);
		expect(select.value).toBe('20');
	});

	it('shows the total, digit-grouped', () => {
		render(Pagination, { page: 1, pageCount: 25, onPageChange: () => {}, totalCount: 1234 });
		expect(screen.getByText('全 1,234 件')).toBeTruthy();
	});

	describe('without the total', () => {
		it('shows the page alone and follows hasNext', async () => {
			const view = render(Pagination, { page: 2, onPageChange: () => {}, hasNext: false });
			expect(pageText()).toBe('2 ページ');
			expect(prev().disabled).toBe(false);
			expect(next().disabled).toBe(true);
			await view.rerender({ hasNext: true });
			expect(next().disabled).toBe(false);
		});

		it('disables previous on page 1, floors page at 1, has no upper bound', async () => {
			const onPageChange = vi.fn();
			const view = render(Pagination, { page: 1, onPageChange, hasNext: true });
			expect(prev().disabled).toBe(true);
			await fireEvent.click(next());
			expect(onPageChange).toHaveBeenLastCalledWith(2);
			await view.rerender({ page: 0 });
			expect(pageText()).toBe('1 ページ');
			await view.rerender({ page: 120 });
			expect(pageText()).toBe('120 ページ');
			await fireEvent.click(prev());
			expect(onPageChange).toHaveBeenLastCalledWith(119);
		});

		it('ignores hasNext when pageCount is given', () => {
			render(Pagination, { page: 3, pageCount: 3, hasNext: true, onPageChange: () => {} });
			expect(pageText()).toBe('3 / 3');
			expect(next().disabled).toBe(true);
		});

		it('announces the page, and nothing on mount', async () => {
			render(PaginationHarness, { hasNext: true });
			expect(status()).toBe('');
			await fireEvent.click(next());
			expect(pageText()).toBe('2 ページ');
			expect(status()).toBe('2 ページ目');
		});

		it('hands the focus to the other button when the focused one becomes disabled', async () => {
			const view = render(Pagination, { page: 2, hasNext: true, onPageChange: () => {} });
			next().focus();
			await view.rerender({ hasNext: false });
			await tick();
			expect(next().disabled).toBe(true);
			expect(document.activeElement).toBe(prev());
			await view.rerender({ hasNext: true });
			await tick();
			prev().focus();
			await view.rerender({ page: 1 });
			await tick();
			expect(prev().disabled).toBe(true);
			expect(document.activeElement).toBe(next());
		});

		it('takes the texts from messages', async () => {
			render(PaginationHarness, {
				hasNext: true,
				messages: {
					paginationPageUnknown: (page) => `Page ${page}`,
					paginationPageChangedUnknown: (page) => `Now on page ${page}`
				}
			});
			expect(pageText()).toBe('Page 1');
			await fireEvent.click(next());
			expect(status()).toBe('Now on page 2');
		});
	});

	it('takes every text from messages', async () => {
		render(PaginationHarness, {
			page: 1,
			pageCount: 3,
			pageSize: 20,
			pageSizeOptions: [20, 50],
			totalCount: 45,
			messages: {
				paginationLabel: () => 'Pages',
				paginationPrev: () => 'Previous',
				paginationNext: () => 'Next',
				paginationPage: (page, pageCount) => `Page ${page} of ${pageCount}`,
				paginationPageChanged: (page, pageCount) => `Now on page ${page} of ${pageCount}`,
				paginationPageSize: () => 'Rows',
				paginationPageSizeOption: (size) => `${size} rows`,
				paginationTotal: (count) => `${count} in total`
			}
		});
		expect(screen.getByRole('navigation', { name: 'Pages' })).toBeTruthy();
		expect(screen.getByRole('button', { name: 'Previous' })).toBeTruthy();
		expect(pageText()).toBe('Page 1 of 3');
		expect(screen.getByText('45 in total')).toBeTruthy();
		const select = screen.getByRole('combobox', { name: 'Rows' }) as HTMLSelectElement;
		expect(select.options[1].textContent).toBe('50 rows');
		await fireEvent.click(screen.getByRole('button', { name: 'Next' }));
		expect(status()).toBe('Now on page 2 of 3');
	});
});
