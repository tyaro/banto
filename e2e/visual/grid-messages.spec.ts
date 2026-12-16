/** The tables on the users and audit-log pages take the grid's own texts in the page's language. */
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

	for (const path of ['/users', '/audit-log']) {
		test(`${path}: the grid's name and filter texts follow the language (${locale})`, async ({
			page
		}) => {
			await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
			await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
			await page.goto(path);
			const grid = page.getByRole('grid', { name: copy['grid.gridLabel'], exact: true });
			await expect(grid).toBeVisible();
			await grid
				.getByRole('button', { name: copy['grid.filterButtonLabel'], exact: true })
				.first()
				.click();
			await expect(
				page.getByRole('button', { name: copy['grid.filterApply'], exact: true })
			).toBeVisible();
		});
	}
}
