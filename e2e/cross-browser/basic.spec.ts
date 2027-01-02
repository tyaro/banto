/**
 * The basic flow in Firefox and WebKit (Issue #1345): `pnpm e2e:cross-browser`.
 * smoke.spec.ts stays Chromium-only; this checks only where browsers tend to
 * differ. It uses the items list and no optional feature, and also runs on
 * Chromium (`--project=cross-chromium`).
 *
 * Written so that no browser needs its own branch:
 * - one `goto` (the login), then in-app navigation only: leaving a page with
 *   requests still open is reported as an error by some browsers;
 * - focus is placed with `focus()` before a keyboard action: WebKit does not
 *   focus a button on click, and Tab skips buttons there by default.
 *
 * The browser projects run side by side against one server and database, so
 * the record's name carries the project name.
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import { loginAsFirstAdmin } from '../first-admin';
import { filterButton } from '../grid-filter-button';

const DATE_FILTER = '更新日';

/** Opens a column's filter popover. A click before hydration does nothing, hence the retry. */
async function openFilter(page: Page, column: string): Promise<Locator> {
	const dialog = page.getByRole('dialog', { name: `${column}の絞り込み` });
	await expect(async () => {
		if (!(await dialog.isVisible())) await filterButton(page, column).click();
		await expect(dialog).toBeVisible({ timeout: 1000 });
	}).toPass();
	return dialog;
}

/** Filters the 更新日 column by a range typed into the two date inputs. */
async function filterByDays(page: Page, from: string, to: string): Promise<void> {
	const dialog = await openFilter(page, DATE_FILTER);
	await dialog.getByRole('textbox', { name: '開始日' }).fill(from);
	const end = dialog.getByRole('textbox', { name: '終了日' });
	await end.fill(to);
	await end.press('Enter');
	await expect(dialog).toHaveCount(0);
}

/** The prices of the rendered rows, top to bottom. */
async function prices(grid: Locator): Promise<number[]> {
	const texts = await grid.locator('[data-cell-field="price"]').allTextContents();
	return texts.filter((t) => t.includes('¥')).map((t) => Number(t.replace(/[^0-9]/g, '')));
}

test('login, list, create and edit, dialog focus, logout', async ({ page }, testInfo) => {
	test.setTimeout(90_000);
	const errors: string[] = [];
	page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
	page.on('console', (message) => {
		if (message.type() === 'error') {
			errors.push(`console: ${message.text()} (${message.location().url})`);
		}
	});
	// Characters outside the basic JIS set, to see they survive the round trip.
	const name = `表示確認 髙﨑① ${testInfo.project.name}-${Date.now()}`;
	const grid = page.getByRole('grid');
	const row = page.getByRole('row').filter({ hasText: name });

	await test.step('log in', async () => {
		await loginAsFirstAdmin(page);
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
	});

	await test.step('the list sorts and scrolls', async () => {
		await page.getByRole('link', { name: '商品' }).first().click();
		await expect(page).toHaveURL(/\/items$/);
		const header = grid.getByRole('columnheader', { name: '価格', exact: true });
		// Once sorted, the button's name carries the direction mark too.
		const sortButton = header.getByRole('button', { name: /^価格/ });
		await expect(grid.locator('[data-cell-field="price"]').first()).toContainText('¥');

		for (const [direction, sign] of [
			['ascending', 1],
			['descending', -1]
		] as const) {
			await sortButton.click();
			await expect(header).toHaveAttribute('aria-sort', direction);
			await expect(async () => {
				const shown = await prices(grid);
				expect(shown.length).toBeGreaterThan(5);
				expect(shown).toEqual([...shown].sort((a, b) => (a - b) * sign));
			}).toPass();
		}

		// The rows are virtualized: after a wheel scroll the first one is gone.
		const ids = grid.locator('[data-cell-field="id"]').filter({ hasText: /^\s*\d+\s*$/ });
		const firstId = (await ids.first().innerText()).trim();
		await grid.locator('[data-cell-field="name"]').nth(3).hover();
		await page.mouse.wheel(0, 3000);
		await expect(ids.filter({ hasText: new RegExp(`^\\s*${firstId}\\s*$`) })).toHaveCount(0);
		await expect(ids.first()).toBeVisible();
	});

	await test.step('create a record', async () => {
		await page.getByRole('button', { name: '新規作成' }).click();
		await expect(page).toHaveURL(/\/items\/new$/);
		await page.getByLabel('商品名').fill(name);
		await page.getByLabel('価格').fill('1200');
		await page.getByLabel('在庫').fill('10');
		await page.getByRole('button', { name: '保存', exact: true }).click();
		await expect(page).toHaveURL(/\/items$/);

		const dialog = await openFilter(page, '商品名');
		await dialog.getByPlaceholder('値を入力').fill(name);
		await dialog.getByRole('button', { name: '適用' }).click();
		await expect(row.locator('[data-cell-field="name"]')).toHaveText(name);
		await expect(row.locator('[data-cell-field="price"]')).toHaveText('¥1,200');
		await expect(row.locator('[data-cell-field="updatedAt"]')).toHaveText(/^\d{4}-\d{2}-\d{2}$/);
	});

	await test.step('the date inputs filter the list', async () => {
		await filterByDays(page, '2000-01-01', '2000-01-02');
		await expect(row).toHaveCount(0);
		// Typed with slashes, over the previous range.
		await filterByDays(page, '2000/01/01', '2099/12/31');
		await expect(row).toBeVisible();
	});

	await test.step('edit in the drawer; Esc closes dialogs and returns the focus', async () => {
		const id = (await row.locator('[data-cell-field="id"]').innerText()).trim();
		const openButton = row.getByRole('button', { name: `ID ${id} を編集`, exact: true });
		const drawer = page.getByRole('dialog', { name: `商品 ID ${id}`, exact: true });
		await openButton.focus();
		await page.keyboard.press('Enter');
		await expect(drawer).toBeVisible();

		const price = drawer.getByRole('spinbutton', { name: /^価格/ });
		await expect(price).toHaveValue('1200');
		await price.fill('1500');
		await drawer.getByRole('button', { name: '保存', exact: true }).click();
		await expect(row.locator('[data-cell-field="price"]')).toHaveText('¥1,500');

		// A confirmation over the drawer: Esc closes it alone.
		const deleteButton = drawer.getByRole('button', { name: '削除', exact: true });
		const confirm = page.getByRole('alertdialog', { name: '削除の確認' });
		await expect(deleteButton).toBeEnabled();
		await deleteButton.focus();
		await page.keyboard.press('Enter');
		await expect(confirm).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(confirm).toBeHidden();
		await expect(drawer).toBeVisible();
		await expect(deleteButton).toBeFocused();

		await page.keyboard.press('Escape');
		await expect(drawer).toBeHidden();
		await expect(openButton).toBeFocused();

		// Opened again, the saved value is there.
		await page.keyboard.press('Enter');
		await expect(price).toHaveValue('1500');
		await page.keyboard.press('Escape');
		await expect(drawer).toBeHidden();
	});

	await test.step('log out', async () => {
		await page.getByRole('button', { name: 'ユーザーメニューを開く' }).click();
		await page.getByRole('menuitem', { name: 'ログアウト' }).click();
		await expect(page).toHaveURL(/\/login$/);
		await expect(page.getByRole('button', { name: 'ログイン', exact: true })).toBeVisible();
		await expect(page.locator('html')).toHaveAttribute('lang', 'ja');
	});

	expect(errors).toEqual([]);
});
