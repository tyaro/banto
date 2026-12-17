/** The charts draw their own texts in the page's language. */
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

	test(`charts: the "today" line of the Gantt chart follows the language (${locale})`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
		await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
		await page.goto('/chart-gallery');
		const gantt = page.getByRole('img', { name: copy['chartGallery.scheduleAria'], exact: true });
		await expect(gantt.getByText(copy['charts.ganttToday'], { exact: true })).toBeVisible();
	});

	test(`charts: the weekdays of the heatmap follow the language (${locale})`, async ({ page }) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
		await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
		await page.goto('/chart-gallery');
		const heatmap = page.getByRole('img', { name: copy['chartGallery.heatmapAria'], exact: true });
		for (const weekday of locale === 'ja' ? ['日', '土'] : ['Sun', 'Sat'])
			await expect(heatmap.getByText(weekday, { exact: true })).toBeVisible();
	});
}
