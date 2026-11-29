/**
 * BantoGrid `pageSize` / `page` with a `Pagination` under it (#1070) on the
 * /ui-demo "BantoGrid + Pagination" card, in a real browser: the page count
 * and the total follow a filter, a filter or a sort goes back to page 1, and
 * the page-size select re-cuts the pages. The wiring is unit-tested in
 * packages/grid-svelte (tests/paging.test.ts).
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 */
import { expect, test } from '@playwright/test';
import { filterButton } from '../grid-filter-button';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

test('the pager follows the grid: filter, sort and page size', async ({ page }) => {
	await page.goto('/ui-demo');
	const card = page.getByTestId('ui-demo-grid-paging');
	const grid = card.getByRole('grid', { name: 'ページ送りつきの一覧' });
	await expect(grid).toBeVisible({ timeout: 60_000 });
	await grid.scrollIntoViewIfNeeded();

	const pager = card.getByRole('navigation', { name: '一覧のページ送り' });
	const indicator = pager.locator('[data-pagination="page"]');
	const next = pager.getByRole('button', { name: '次へ' });
	const prev = pager.getByRole('button', { name: '前へ' });
	const codes = grid.locator('[data-cell-row][data-cell-field="code"]');

	// 23 rows, 5 per page.
	await expect(indicator).toHaveText('1 / 5');
	await expect(pager).toContainText('全 23 件');
	await expect(codes).toHaveText(['AL-001', 'AL-002', 'AL-003', 'AL-004', 'AL-005']);
	await expect(grid).toHaveAttribute('aria-rowcount', '24');
	// The sample is sized for a page: five rows need no scrolling - the grid's
	// scroll area (inside its border and any scrollbar) holds them all.
	await expect
		.poll(() => grid.evaluate((el) => el.scrollHeight - el.clientHeight))
		.toBeLessThanOrEqual(0);

	// Hydration is late on the dev server: retry until the button reacts.
	await expect(async () => {
		if ((await indicator.innerText()).trim() === '1 / 5') await next.click();
		await expect(indicator).toHaveText('2 / 5', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await expect(codes).toHaveText(['AL-006', 'AL-007', 'AL-008', 'AL-009', 'AL-010']);

	// A filter on page 2: back to page 1, and the counts are the filtered ones.
	const trigger = filterButton(grid, 'ライン');
	await trigger.click();
	const value = grid
		.getByRole('dialog', { name: 'ラインの絞り込み', exact: true })
		.getByRole('textbox', { name: '絞り込み値', exact: true });
	await value.fill('L1');
	await value.press('Enter');
	await expect(indicator).toHaveText('1 / 2');
	await expect(pager).toContainText('全 8 件');
	await expect(codes).toHaveText(['AL-001', 'AL-004', 'AL-007', 'AL-010', 'AL-013']);
	await expect(prev).toBeDisabled();

	await next.click();
	await expect(indicator).toHaveText('2 / 2');
	await expect(codes).toHaveText(['AL-016', 'AL-019', 'AL-022']);
	await expect(next).toBeDisabled();

	// A sort on page 2: back to page 1 as well.
	await grid.getByRole('columnheader', { name: '番号', exact: true }).locator('.cell-body').click();
	await expect(indicator).toHaveText('1 / 2');
	await expect(codes).toHaveText(['AL-001', 'AL-004', 'AL-007', 'AL-010', 'AL-013']);

	// Ten per page: the eight filtered rows are one page.
	await pager.getByLabel('表示件数').selectOption('10');
	await expect(indicator).toHaveText('1 / 1');
	await expect(codes).toHaveCount(8);
	await expect(next).toBeDisabled();
	await expect(prev).toBeDisabled();

	// Back to five, without the filter: all 23 rows again, in 5 pages.
	await pager.getByLabel('表示件数').selectOption('5');
	await trigger.click();
	await grid
		.getByRole('dialog', { name: 'ラインの絞り込み', exact: true })
		.getByRole('button', { name: 'クリア', exact: true })
		.click();
	await expect(indicator).toHaveText('1 / 5');
	await expect(pager).toContainText('全 23 件');
});

test('a page of five rows needs no scrolling at 320px wide either', async ({ page }) => {
	// #1070: the width where the columns overflow sideways. The headless browser draws no
	// scrollbar (not even a styled ::-webkit-scrollbar), so this cannot see the case where
	// the horizontal one takes room (17px on WebView2 / Windows, which hid the fifth row of
	// a sample sized for five rows): the next test checks that the sample grows instead.
	await page.setViewportSize({ width: 320, height: 900 });
	await page.goto('/ui-demo');
	const grid = page.getByTestId('ui-demo-grid-paging').getByRole('grid');
	await expect(grid).toBeVisible({ timeout: 60_000 });
	await expect.poll(() => grid.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
	await expect
		.poll(() => grid.evaluate((el) => el.scrollHeight - el.clientHeight))
		.toBeLessThanOrEqual(0);
});

test('every row of a longer page is on screen without scrolling inside', async ({ page }) => {
	await page.goto('/ui-demo');
	const card = page.getByTestId('ui-demo-grid-paging');
	const grid = card.getByRole('grid');
	await expect(grid).toBeVisible({ timeout: 60_000 });
	await grid.scrollIntoViewIfNeeded();
	const sizes = card.getByRole('navigation', { name: '一覧のページ送り' }).getByLabel('表示件数');
	// Hydration is late on the dev server: retry until the select reacts.
	await expect(async () => {
		await sizes.selectOption('20');
		await expect(grid.locator('[data-cell-row][data-cell-field="code"]')).toHaveCount(20, {
			timeout: 2_000
		});
	}).toPass({ timeout: 60_000 });
	await expect
		.poll(() => grid.evaluate((el) => el.scrollHeight - el.clientHeight))
		.toBeLessThanOrEqual(0);
});
