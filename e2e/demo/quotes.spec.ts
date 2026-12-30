/**
 * The line table of the quote's form (#1360): what the row buttons do to the
 * focus, the announcement and the errors, and what keeps a save from happening.
 * The `demo` project (`vite dev`, VITE_BANTO_DEMO=1, the in-memory store); the
 * server's side is `tests/quotes.spec.ts`. `pnpm scaffold` removes this file
 * together with the sample (`lineItems`).
 *
 * Quote 1 of the demo (`sampleQuotes.ts`) has three lines.
 */
import { expect, test, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

test.setTimeout(120_000);

const TEA = '緑茶 500ml（24 本入り）';
const BARLEY = '麦茶 2L（6 本入り）';
const SHIPPING = '配送料';

const lines = (page: Page) => page.getByTestId('quote-lines');
const rows = (page: Page) => lines(page).locator('tr[data-row]');
const status = (page: Page) => page.getByTestId('quote-lines-status');
const cell = (page: Page, row: number, name: '品名' | '数量' | '単価') =>
	page.getByLabel(`${row} 行目の${name}`, { exact: true });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const unsaved = (page: Page) => page.getByText('未保存の変更があります');

async function expectDescriptions(page: Page, expected: string[]): Promise<void> {
	await expect(rows(page)).toHaveCount(expected.length);
	for (const [index, description] of expected.entries()) {
		await expect(cell(page, index + 1, '品名')).toHaveValue(description);
	}
}

/** The dev server hydrates late: the values arrive only once the page runs. */
async function openQuote(page: Page): Promise<void> {
	await page.goto('/quotes/1');
	await expect(cell(page, 1, '品名')).toHaveValue(TEA, { timeout: 60_000 });
}

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

test('adding, moving and deleting a line moves the focus with it and says what happened', async ({
	page
}) => {
	await openQuote(page);

	await button(page, '行を追加').click();
	await expect(cell(page, 4, '品名')).toBeFocused();
	await expect(status(page)).toHaveText('4 行目を追加しました');

	await button(page, '2 行目を上へ').click();
	await expectDescriptions(page, [BARLEY, TEA, SHIPPING, '']);
	await expect(status(page)).toHaveText('2 行目を 1 行目へ移動しました');
	// At the top the same button cannot be pressed: the other one of the row.
	await expect(button(page, '1 行目を下へ')).toBeFocused();

	await button(page, '1 行目を下へ').click();
	await expectDescriptions(page, [TEA, BARLEY, SHIPPING, '']);
	await expect(button(page, '2 行目を下へ')).toBeFocused();

	await button(page, '2 行目を削除').click();
	await expectDescriptions(page, [TEA, SHIPPING, '']);
	await expect(status(page)).toHaveText('2 行目を削除しました');
	await expect(button(page, '2 行目を削除')).toBeFocused();

	for (const row of [3, 2, 1]) await button(page, `${row} 行目を削除`).click();
	await expect(rows(page)).toHaveCount(0);
	await expect(button(page, '行を追加')).toBeFocused();
	await expect(page.getByTestId('quote-total')).toHaveText('¥0');
});

test('an error stays with its line, and text that is not a number stops the save', async ({
	page
}) => {
	await openQuote(page);
	await cell(page, 2, '数量').fill('五');
	await button(page, '保存').click();
	await expect(cell(page, 2, '数量')).toBeFocused();
	await expect(cell(page, 2, '数量')).toHaveAccessibleDescription('整数で入力してください');
	// Nothing was saved: the form is still the page's, with the typed text.
	await expect(page).toHaveURL(/\/quotes\/1$/);
	await expect(cell(page, 2, '数量')).toHaveValue('五');
	await expect(unsaved(page)).toBeVisible();

	await button(page, '2 行目を下へ').click();
	await expect(cell(page, 3, '数量')).toHaveAccessibleDescription('整数で入力してください');
	await expect(cell(page, 2, '数量')).not.toHaveAttribute('aria-invalid', 'true');

	await button(page, '1 行目を削除').click();
	await expect(cell(page, 2, '数量')).toHaveAccessibleDescription('整数で入力してください');

	await button(page, '2 行目を削除').click();
	await expect(lines(page).getByText('整数で入力してください')).toHaveCount(0);
});

test('typing a value back is no change, and leaving with a change asks', async ({ page }) => {
	await openQuote(page);
	await cell(page, 1, '数量').fill('11');
	await expect(unsaved(page)).toBeVisible();
	await cell(page, 1, '数量').fill('10');
	await expect(unsaved(page)).toBeHidden();
	await button(page, '行を追加').click();
	await expect(unsaved(page)).toBeVisible();
	await button(page, '4 行目を削除').click();
	await expect(unsaved(page)).toBeHidden();

	await cell(page, 1, '品名').fill('ほうじ茶');
	await page.getByRole('link', { name: '一覧へ戻る' }).click();
	const question = page.getByRole('alertdialog', { name: '未保存の変更', exact: true });
	await expect(question).toContainText('保存していない変更があります');
	await question.getByRole('button', { name: '編集に戻る', exact: true }).click();
	await expect(question).toBeHidden();
	await expect(page).toHaveURL(/\/quotes\/1$/);
	await expect(cell(page, 1, '品名')).toHaveValue('ほうじ茶');
});

test('a phone: the lines stack without scrolling sideways', async ({ page }) => {
	await page.setViewportSize({ width: 390, height: 844 });
	await openQuote(page);
	await button(page, '行を追加').click();
	await cell(page, 4, '品名').fill('長い品名'.repeat(20));
	await cell(page, 4, '数量').fill('9999');
	await cell(page, 4, '単価').fill('9999999');
	await expect(page.getByTestId('quote-total')).toHaveText('¥99,990,025,401');
	for (const locator of [page.locator('html'), lines(page)]) {
		await expect
			.poll(() => locator.evaluate((el) => el.scrollWidth - el.clientWidth))
			.toBeLessThanOrEqual(0);
	}
	await expect(button(page, '4 行目を削除')).toBeInViewport();
});

test('in English the table and its announcements are English', async ({ page }) => {
	await page.addInitScript(() => localStorage.setItem('banto.locale', 'en'));
	await page.goto('/quotes/1');
	await expect(page.getByLabel('Line 1: Item', { exact: true })).toHaveValue(TEA, {
		timeout: 60_000
	});
	await button(page, 'Add line').click();
	await expect(status(page)).toHaveText('Added line 4');
	await button(page, 'Save').click();
	await expect(page.getByLabel('Line 4: Item', { exact: true })).toHaveAccessibleDescription(
		'This field is required'
	);
});

test('a quote has no trash: the confirmation names it and says it cannot be undone', async ({
	page
}) => {
	await openQuote(page);
	await button(page, '削除').click();
	const confirm = page.getByRole('alertdialog', { name: '削除の確認' });
	await expect(
		confirm.getByText(/を削除しますか？\s*この画面からは元に戻せません。/)
	).toBeVisible();
	await confirm.getByRole('button', { name: 'キャンセル', exact: true }).click();
	await expect(confirm).toBeHidden();
});
