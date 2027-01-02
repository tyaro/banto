/**
 * A navigation count's link (#1366) that narrows the list already on screen: the title does not
 * change, so SvelteKit's announcer says nothing, and the shell says the count instead. From
 * another page the title says it. The template's entries have no count, so the dev server's
 * module of the items resource is given one on its way to the browser.
 */
import { expect, test, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

const COUNT = /^在庫僅少 \d+ 件$/;
const SAID = /^商品、在庫僅少 \d+ 件$/;
const countLink = (page: Page) => page.getByRole('link', { name: COUNT });
const said = (page: Page) => page.getByTestId('count-link-announcement');

test.beforeEach(async ({ page }) => {
	await page.route(/\/src\/lib\/banto\/resources\/items\.ts/, async (route) => {
		const response = await route.fetch();
		const code = await response.text();
		const counted = code.replace(
			/badge: true/,
			'count: { view: LOW_STOCK_VIEW_ID, label: (n) => `在庫僅少 ${n} 件` }'
		);
		expect(counted, 'the items entry has no `badge: true` to replace').not.toBe(code);
		await route.fulfill({ response, body: counted });
	});
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

test('from another page the title says it, on the same page the count does', async ({ page }) => {
	await page.goto('/dashboard');
	await expect(countLink(page)).toBeVisible({ timeout: 60_000 });
	await countLink(page).click();
	await expect(page).toHaveURL(/\/items(\?|$)/);
	await expect(page.locator('#svelte-announcer')).toHaveText(/^商品 - /);
	await expect(said(page)).toHaveText('');

	await countLink(page).click();
	await expect(said(page)).toHaveText(SAID);
});

test('a press that opens a new tab is not said here, nor by a later move', async ({
	page,
	context
}) => {
	await page.goto('/items');
	await expect(countLink(page)).toBeVisible({ timeout: 60_000 });
	await countLink(page).click();
	await expect(said(page)).toHaveText(SAID);
	// Back to the plain list (the same page), then the link in a new tab.
	await page.goBack();
	await expect(said(page)).toHaveText('');
	const opened = context.waitForEvent('page');
	await countLink(page).click({ modifiers: ['ControlOrMeta'] });
	await (await opened).close();
	await page.goForward();
	// Longer than the delay before a count is said: nothing may come.
	await page.waitForTimeout(500);
	await expect(said(page)).toHaveText('');
});
