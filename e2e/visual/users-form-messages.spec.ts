/** The create form on the users page shows its own texts in the page's language. */
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { DIAGONAL_MATRIX, primeThemeAndAuth } from './theme';

for (const [index, locale] of ['ja', 'en'].entries()) {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);

	test(`users create form: validation and select texts follow the language (${locale})`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
		await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
		await page.goto('/users');
		const form = page.locator('section.create');
		// A hydration-late first click is retried (#810).
		await expect(async () => {
			await page.getByRole('button', { name: copy['resource.create'], exact: true }).click();
			await expect(form).toBeVisible({ timeout: 2_000 });
		}).toPass({ timeout: 30_000 });
		await form.getByRole('button', { name: copy['common.create'], exact: true }).click();
		await expect(form.getByText(copy['validation.required'], { exact: true })).toHaveCount(3);
		await form.getByLabel(copy['common.passwordMinLabel']).fill('short');
		await form.getByLabel(copy['common.displayName']).focus();
		await expect(
			form.getByText(copy['validation.minLength'].replace('{min}', '8'), { exact: true })
		).toBeVisible();
		// Not shown while a role is selected (the default), but still in the list.
		await expect(form.getByLabel(copy['common.role']).locator('option[value=""]')).toHaveText(
			copy['common.selectPlaceholder']
		);
	});
}
