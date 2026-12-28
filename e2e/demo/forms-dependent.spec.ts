/**
 * Dependent choices (#1353) on the /ui-demo card, in a real browser: what a
 * native select shows must be what the store holds after its options are
 * swapped, and a reference follows its parent. The rules are unit-tested in
 * packages/forms.
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 */
import { expect, test } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

test('changing the category swaps the choices and empties what no longer fits', async ({
	page
}) => {
	await page.goto('/ui-demo');
	const card = page.getByTestId('ui-demo-dependent');
	const category = card.getByLabel('大分類', { exact: true });
	const sub = card.getByLabel('小分類');
	const staff = card.getByRole('combobox', { name: '分類の担当者' });
	const values = page.getByTestId('ui-demo-dependent-values');
	const shown = () =>
		sub.evaluate((el: HTMLSelectElement) => el.selectedOptions[0]?.textContent?.trim() ?? null);
	await expect(category).toBeVisible({ timeout: 60_000 });
	await card.scrollIntoViewIfNeeded();

	// Hydration is late on the dev server: retry until the choices follow.
	await expect(async () => {
		await category.selectOption('tool');
		await expect(sub.locator('option')).toHaveCount(3, { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await sub.selectOption({ label: 'レンチ' });
	await staff.focus();
	await page.keyboard.press('ArrowDown');
	await card.getByRole('option', { name: /Aoki Sakura/ }).click();
	await expect(staff).toHaveValue('Aoki Sakura');

	await category.selectOption('part');
	await expect(sub).toHaveValue('');
	expect(await shown()).toBe('選択してください');
	await expect(sub.locator('option')).toHaveText(['選択してください', 'ねじ', 'ベアリング']);
	await expect(staff).toHaveValue('');

	await sub.selectOption({ label: 'ベアリング' });
	await card.getByRole('button', { name: '送信' }).click();
	await expect(values).toHaveText('{"category":"part","subcategory":22,"staff":null}');
});
