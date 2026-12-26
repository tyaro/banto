/**
 * The report page follows the page's language: its own button, the template
 * (`daily.md` / `daily.en.md`) and the numbers in it (#1358).
 */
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

	test(`report: the print button follows the language (${locale})`, async ({ page }) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
		await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
		await page.goto('/items/report');
		await expect(
			page.getByRole('button', { name: copy['report.print'], exact: true })
		).toBeVisible();
	});
}

// The device is German on purpose: the report must follow the display language.
test.describe('report on a de-DE device', () => {
	test.use({ locale: 'de-DE' });

	for (const [locale, heading, total] of [
		['ja', /^日報（/, /商品総数は [\d,]+件、在庫合計は \d{1,3}(,\d{3})+個/],
		['en', /^Daily report \(/, /Products: [\d,]+\. Total stock: \d{1,3}(,\d{3})+ units/]
	] as const) {
		test(`the template and its numbers follow the language (${locale})`, async ({ page }) => {
			await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
			await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
			await page.goto('/items/report');
			await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
			await expect(page.locator('.report-body p').first()).toContainText(total);
		});
	}
});
