/**
 * "Undo" on the toast of a delete (#1361): the demo build's in-memory provider
 * keeps a trash for items, so a deleted item comes back as it was - the `demo`
 * project (`vite dev`, VITE_BANTO_DEMO=1), admin role. The server's side
 * (the real trash, an older server, a logout) is in `tests/smoke.spec.ts` 3i.
 */
import { expect, test, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

/** Row 1's detail in the list's drawer, once the record's values are in the form. */
async function openFirstItem(page: Page): Promise<string> {
	const panel = page.getByRole('dialog');
	await expect(async () => {
		await page.getByRole('button', { name: 'ID 1 を開く', exact: true }).click();
		await expect(panel).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	const name = panel.getByRole('textbox', { name: '商品名' });
	await expect(name).toHaveValue(/.+/);
	return name.inputValue();
}

test('items: a record deleted without a confirmation comes back from the toast', async ({
	page
}) => {
	await page.goto('/items');
	const itemName = await openFirstItem(page);
	const panel = page.getByRole('dialog');

	await panel.getByRole('button', { name: '削除', exact: true }).click();
	// No confirmation: the delete can be undone.
	await expect(page.getByRole('alertdialog')).toHaveCount(0);
	await expect(panel).toHaveCount(0);
	const toast = page.locator('.toast').filter({ hasText: '削除しました' });
	await expect(toast).toBeVisible();
	await expect(page.getByRole('button', { name: 'ID 1 を開く', exact: true })).toHaveCount(0);

	await toast.getByRole('button', { name: '元に戻す', exact: true }).click();
	await expect(page.getByText('元に戻しました', { exact: true })).toBeVisible();
	await expect(toast).toHaveCount(0);
	// The same record, under the same id.
	expect(await openFirstItem(page)).toBe(itemName);
});

test('items: unsaved input brings the confirmation back', async ({ page }) => {
	await page.goto('/items');
	await openFirstItem(page);
	const panel = page.getByRole('dialog');
	await panel.getByRole('textbox', { name: '商品名' }).fill('保存していない名前');

	await panel.getByRole('button', { name: '削除', exact: true }).click();
	const confirm = page.getByRole('alertdialog', { name: '削除の確認' });
	// The saved record's name, not the one typed and not saved.
	await expect(
		confirm.getByText(/「.+」を削除しますか？.*保存していない入力は戻りません。/)
	).toBeVisible();
	await expect(confirm.getByText('保存していない名前')).toHaveCount(0);
	await confirm.getByRole('button', { name: 'キャンセル', exact: true }).click();
	await expect(confirm).toBeHidden();
	await expect(panel).toBeVisible();
});
