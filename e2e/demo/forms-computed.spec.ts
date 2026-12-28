/**
 * Computed fields (#1353) on the /ui-demo card, in a real browser: the computed
 * amount follows its inputs, and the suggested shipping fee can be edited until
 * the amount changes. The rules are unit-tested in packages/forms.
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 */
import { expect, test } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

test('the amount is computed and the shipping suggestion is overwritten', async ({ page }) => {
	await page.goto('/ui-demo');
	const card = page.getByTestId('ui-demo-computed');
	const quantity = card.getByLabel('数量');
	const unitPrice = card.getByLabel('単価');
	const amount = card.getByLabel('金額', { exact: true });
	const shipping = card.getByLabel('送料', { exact: true });
	await expect(quantity).toBeVisible({ timeout: 60_000 });
	await card.scrollIntoViewIfNeeded();

	// Hydration is late on the dev server: retry until the amount follows.
	await expect(async () => {
		await quantity.fill('');
		await quantity.fill('3');
		await unitPrice.fill('1200');
		await expect(amount).toHaveValue('3600', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await expect(amount).not.toBeEditable();
	await expect(shipping).toHaveValue('500');

	await shipping.fill('800');
	await quantity.fill('10');
	await expect(amount).toHaveValue('12000');
	await expect(shipping).toHaveValue('0');

	await unitPrice.fill('');
	await expect(amount).toHaveValue('');
	await unitPrice.fill('100');
	await shipping.fill('300');
	await card.getByRole('button', { name: '送信' }).click();
	await expect(page.getByTestId('ui-demo-computed-values')).toHaveText(
		'{"quantity":10,"unitPrice":100,"amount":1000,"shippingFee":300}'
	);
});
