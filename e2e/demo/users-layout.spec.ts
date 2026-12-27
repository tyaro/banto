/**
 * Users screen (#1347): the list is the page, the create form opens from "New"
 * as a drawer or a dialog (the "form display" setting), and the edit panel
 * exists only while a row is selected. Creating for real needs a backend
 * (smoke scenario 5); here the demo refuses it, which shows the failure path.
 * The `demo` project (`vite dev`, VITE_BANTO_DEMO=1), admin role.
 */
import { expect, test, type Page } from '@playwright/test';
import { primeFormDialog, primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

async function openCreate(page: Page) {
	const dialog = page.getByRole('dialog', { name: 'ユーザーの新規作成' });
	await expect(async () => {
		await page.getByRole('button', { name: '新規作成', exact: true }).click();
		await expect(dialog).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	return dialog;
}

for (const presentation of ['drawer', 'dialog'] as const) {
	test(`create opens as a ${presentation}; closing with input asks, then forgets it`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		if (presentation === 'dialog') await primeFormDialog(page);
		await page.goto('/users');
		let dialog = await openCreate(page);
		const viewport = page.viewportSize()!;
		// The drawer slides in: wait for it to settle against the right edge.
		await expect
			.poll(async () => {
				const box = (await dialog.boundingBox())!;
				return Math.round(viewport.width - box.x - box.width) <= 1;
			})
			.toBe(presentation === 'drawer');

		// Untouched: Esc closes at once and focus returns to the button.
		await page.keyboard.press('Escape');
		await expect(page.getByRole('dialog')).toHaveCount(0);
		await expect(page.getByRole('button', { name: '新規作成', exact: true })).toBeFocused();

		dialog = await openCreate(page);
		await dialog.getByLabel('ユーザー名').fill('newuser');
		await dialog.getByLabel('パスワード（8文字以上）').fill('password123');
		await page.keyboard.press('Escape');
		const question = page.getByRole('alertdialog', { name: '未保存の変更' });
		await question.getByRole('button', { name: 'キャンセル' }).click();
		await expect(dialog.getByLabel('ユーザー名')).toHaveValue('newuser');

		await dialog.getByRole('button', { name: '閉じる' }).last().click();
		await question.getByRole('button', { name: '変更を取り消す' }).click();
		await expect(page.getByRole('dialog')).toHaveCount(0);

		dialog = await openCreate(page);
		await expect(dialog.getByLabel('ユーザー名')).toHaveValue('');
		await expect(dialog.getByLabel('パスワード（8文字以上）')).toHaveValue('');
	});
}

test('the edit panel exists only while a row is selected', async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/users');
	const grid = page.getByRole('grid');
	const cell = grid.getByRole('gridcell', { name: 'sato', exact: true });
	await expect(cell).toBeVisible({ timeout: 60_000 });
	const panel = page.locator('.edit-column');
	await expect(panel).toHaveCount(0);
	const fullWidth = (await grid.boundingBox())!.width;

	await expect(async () => {
		await cell.click();
		await expect(panel.getByRole('heading', { level: 2 })).toContainText('sato', {
			timeout: 2_000
		});
	}).toPass({ timeout: 30_000 });
	expect((await grid.boundingBox())!.width).toBeLessThan(fullWidth);

	await panel.getByRole('button', { name: '閉じる' }).click();
	await expect(panel).toHaveCount(0);
	await expect(grid).toBeFocused();
});
