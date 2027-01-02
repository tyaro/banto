/**
 * The report page follows the page's language: its own button, the template
 * (`daily.md` / `daily.en.md`) and the numbers in it (#1358).
 */
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { catalogFingerprint } from '../../apps/admin-template/vite/messageOverrides';
import { DIAGONAL_MATRIX, primeLauncher, primeTheme, primeThemeAndAuth } from './theme';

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

// The preview's 12mm stands in for the paper's margin (`@page`): printed, it would be added to it.
test('report: the printed text is as wide as the preview, with one margin', async ({ page }) => {
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.setViewportSize({ width: 1440, height: 900 });
	await page.goto('/items/report');
	const table = page.locator('.report-body table').first();
	const width = () => table.evaluate((el) => el.getBoundingClientRect().width);
	await expect(table).toBeVisible();
	const mm = 96 / 25.4;
	expect(Math.abs((await width()) - 186 * mm)).toBeLessThan(1);

	// What A4 leaves inside the two 12mm margins.
	await page.emulateMedia({ media: 'print' });
	await page.setViewportSize({ width: Math.round(186 * mm), height: 1000 });
	await expect(page.locator('.report-body')).toHaveCSS('padding', '0px');
	expect(Math.abs((await width()) - 186 * mm)).toBeLessThan(1);
});

// The dock is `position: fixed` (it would print over every page), and the room
// <main> keeps for it would shift the paper or add a blank page.
for (const position of ['bottom', 'top', 'left', 'right'] as const) {
	test(`report: the dock is not printed (${position})`, async ({ page }) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
		await primeLauncher(page, position);
		await page.goto('/items/report');
		await expect(page.locator('.report-body h1')).toBeVisible();
		await expect(page.locator('.launcher')).toBeVisible();

		await page.emulateMedia({ media: 'print' });
		await expect(page.locator('.report-body h1')).toBeVisible();
		await expect(page.locator('.launcher')).toBeHidden();
		await expect(page.locator('.shell main')).toHaveCSS('padding', '0px');
		// A printed page is narrower than 900px, where the dock is a tab bar.
		await page.setViewportSize({ width: 700, height: 1000 });
		await expect(page.locator('.launcher')).toBeHidden();
		await expect(page.locator('.shell main')).toHaveCSS('padding', '0px');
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

// An added language (ADR-0044) has no template of its own: the prose is its
// fallback's (English), the numbers are the chosen language's (German).
test('an added language reads the fallback template with its own numbers', async ({ page }) => {
	const fingerprint = catalogFingerprint(
		JSON.parse(
			readFileSync(new URL('../../apps/admin-template/messages/en.json', import.meta.url), 'utf8')
		)
	);
	const item = { id: 1, name: 'A', price: 1234, stock: 1500, updatedAt: '2026-01-15', version: 1 };
	await primeTheme(page, DIAGONAL_MATRIX[0]);
	await page.addInitScript(() => {
		sessionStorage.setItem('banto.auth.token', 'stubbed');
		localStorage.setItem('banto.locale', 'de');
		localStorage.setItem('banto.locale.fallback', 'en');
	});
	await page.route('**/api/**', (route) => {
		switch (new URL(route.request().url()).pathname) {
			case '/api/auth/check':
				return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
			case '/api/auth/identity':
				return route.fulfill({
					json: { id: 'account', name: 'Operator', kind: 'account', role: 'admin' }
				});
			case '/api/auth/status':
				return route.fulfill({ json: { grants: {} } });
			case '/api/events':
				return route.fulfill({ status: 204 });
			case '/api/message-overrides':
				return route.fulfill({
					json: {
						fingerprint,
						overrides: {},
						languages: [{ code: 'de', name: 'Deutsch', fallbackLocale: 'en' }]
					}
				});
			case '/api/items/list':
				return route.fulfill({ json: { rows: [item], totalCount: 1 } });
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});
	await page.goto('/items/report');
	await expect(page.getByRole('heading', { level: 1, name: /^Daily report \(/ })).toBeVisible();
	const summary = page.locator('.report-body p').first();
	await expect(summary).toContainText('Total stock: 1.500 units');
	await expect(summary).toContainText('Average price: ¥1.234');
});
