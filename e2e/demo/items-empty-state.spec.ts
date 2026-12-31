/**
 * Empty list on items (#712): a search with no match says so and offers no
 * first steps. (A list with no rows at all is covered by the add-resource spec:
 * the demo's items are never empty.) The `demo` project (`vite dev`,
 * VITE_BANTO_DEMO=1), admin role.
 */
import { expect, test } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

test.setTimeout(120_000);

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

test('items: a search with no match shows no first-step buttons', async ({ page }) => {
	await page.goto('/items');
	await expect(page.getByRole('checkbox', { name: /を選択$/ }).first()).toBeVisible({
		timeout: 60_000
	});
	const box = page.getByPlaceholder('検索…').first();
	await expect(async () => {
		await box.fill('zzzz-no-such-item');
		await expect(page.getByText('該当するデータがありません')).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await expect(page.locator('[data-empty-action]')).toHaveCount(0);
});

test('items: the empty message stays inside a narrow grid frame without scrolling', async ({
	page
}) => {
	await page.setViewportSize({ width: 360, height: 800 });
	await page.goto('/items');
	await expect(page.getByRole('checkbox', { name: /を選択$/ }).first()).toBeVisible({
		timeout: 60_000
	});
	const box = page.getByPlaceholder('検索…').first();
	await expect(async () => {
		await box.fill('zzzz-no-such-item');
		await expect(page.getByText('該当するデータがありません')).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	const frame = await page.getByRole('grid').boundingBox();
	const text = await page.getByText('該当するデータがありません').boundingBox();
	expect(frame && text).toBeTruthy();
	expect(text!.x).toBeGreaterThanOrEqual(frame!.x - 1);
	expect(text!.x + text!.width).toBeLessThanOrEqual(frame!.x + frame!.width + 1);
});

// #1357: the demo's items fold kana and width, like the server.
test('items: a half-width kana search finds a full-width kana name', async ({ page }) => {
	await page.goto('/items');
	await expect(page.getByRole('checkbox', { name: /を選択$/ }).first()).toBeVisible({
		timeout: 60_000
	});
	// Client-side navigation: the demo store lives only as long as the page.
	await page.getByRole('button', { name: '新規作成', exact: true }).click();
	await expect(page).toHaveURL(/\/items\/new$/);
	await page.getByRole('textbox', { name: /^商品名/ }).fill('アブラ缶');
	await page
		.getByRole('textbox', { name: /^価格/ })
		.or(page.getByRole('spinbutton', { name: /^価格/ }))
		.fill('100');
	await page
		.getByRole('textbox', { name: /^在庫/ })
		.or(page.getByRole('spinbutton', { name: /^在庫/ }))
		.fill('5');
	await page.getByRole('button', { name: /^(作成|保存)$/ }).click();
	await expect(page).toHaveURL(/\/items$/);

	await page.getByPlaceholder('検索…').first().fill('ｱﾌﾞﾗ');
	await expect(page.getByRole('gridcell', { name: 'アブラ缶' })).toBeVisible();
	await expect(page.getByRole('checkbox', { name: /を選択$/ })).toHaveCount(1);
});
