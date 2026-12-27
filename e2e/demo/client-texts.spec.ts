/**
 * The fixed sentences the client code itself builds (Issue #1266) follow the
 * display language: `@banto/admin-core`'s notices (registered in `setup.ts`)
 * and the app's own refusals. They used to stay Japanese under English.
 */
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

for (const locale of ['ja', 'en']) {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);

	test.describe(locale, () => {
		test.beforeEach(async ({ page }) => {
			await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
			await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
		});

		test('saving a record: the notice of admin-core', async ({ page }) => {
			await page.goto('/items/1');
			const name = page.getByRole('textbox', { name: copy['items.fieldName'] });
			await expect(name).toBeVisible({ timeout: 60_000 });
			await name.fill('Renamed');
			await page.getByRole('button', { name: copy['common.save'], exact: true }).click();
			await expect(page.getByText(copy['common.saved'], { exact: true })).toBeVisible();
		});

		test('the demo refuses to create a user', async ({ page }) => {
			await page.goto('/users');
			const create = page.locator('section.create');
			// A hydration-late first click is retried.
			await expect(async () => {
				await page.getByRole('button', { name: copy['resource.create'], exact: true }).click();
				await expect(create).toBeVisible({ timeout: 2_000 });
			}).toPass({ timeout: 60_000 });
			await create.getByLabel(copy['common.username']).fill('newuser');
			await create.locator('input[type="password"]').first().fill('password123');
			await create.getByLabel(copy['common.displayName']).fill('New User');
			await create.getByRole('button', { name: copy['common.create'], exact: true }).click();
			await expect(page.getByText(copy['common.demoModeUnavailable'])).toBeVisible();
		});
	});
}
