/**
 * The attachments panel of an item shows its own texts in the page's language. The panel is hidden
 * in demo mode, so the few endpoints the page needs are stubbed to make the app talk to a server.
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

	test(`attachments: the panel's texts follow the language (${locale})`, async ({ page }) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
		await page.addInitScript((locale) => {
			localStorage.setItem('banto.locale', locale);
			sessionStorage.setItem('banto.auth.token', 'stubbed');
		}, locale);
		await page.route(/\/api\//, (route) => {
			const url = new URL(route.request().url());
			const replies: Record<string, unknown> = {
				'/api/auth/check': { ok: true },
				'/api/auth/identity': { id: '1', name: 'Editor', role: 'editor' },
				'/api/auth/status': { grants: {} },
				'/api/items/1': { id: 1, name: 'Bolt', price: 10, stock: 5, updatedAt: '2026-01-01' },
				'/api/attachments/list': []
			};
			return url.pathname in replies
				? route.fulfill({ json: replies[url.pathname] })
				: route.fulfill({ status: 404, json: { kind: 'notFound', message: 'Not stubbed' } });
		});
		await page.goto('/items/1');
		const panel = page.locator('section.panel').filter({
			has: page.getByRole('heading', { name: copy['attachments.title'], exact: true })
		});
		await expect(panel.getByText(copy['attachments.empty'], { exact: true })).toBeVisible();
		await expect(
			panel.getByRole('button', { name: copy['attachments.upload'], exact: true })
		).toBeVisible();
	});
}
