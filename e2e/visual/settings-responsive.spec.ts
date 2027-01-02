/** Exercise every desktop settings category with loaded IPC data at narrow widths and text enlargement. */
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import {
	installSettingsLayoutStub,
	openLanDetails,
	serveOnTauriOrigin,
	tauriUrl
} from '../tests/tauri-settings-fixture';
import { DIAGONAL_MATRIX, primeTheme } from './theme';

for (const [index, locale] of ['ja', 'en'].entries()) {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);
	for (const width of [320, 1440]) {
		test(`desktop settings fit at ${width}px and 200% text (${locale})`, async ({
			page,
			baseURL
		}) => {
			test.setTimeout(90_000);
			await page.setViewportSize({ width, height: 900 });
			await installSettingsLayoutStub(page);
			await primeTheme(page, DIAGONAL_MATRIX[index]);
			await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
			await serveOnTauriOrigin(page, baseURL);
			for (const scale of [1, 2]) {
				for (const category of ['appearance', 'account', 'connectivity', 'data', 'security']) {
					await page.goto(tauriUrl(`/settings/${category}`));
					await expect(page.locator('.settings-grid .surface-card').first()).toBeVisible();
					await expect(
						page
							.getByRole('navigation', { name: copy['settings.sectionNavAria'] })
							.getByRole('link')
					).toHaveCount(5);
					if (category === 'connectivity') {
						// Issue #558: the fields sit under "詳しく".
						await openLanDetails(page);
						await expect(page.getByLabel(copy['settings.port'])).toBeEnabled();
					}
					if (category === 'data')
						await expect(page.getByLabel(copy['settings.retentionDays'])).toHaveValue('90');
					if (scale === 2)
						await page.evaluate(() => {
							document.documentElement.style.fontSize = `${parseFloat(getComputedStyle(document.documentElement).fontSize) * 2}px`;
						});
					await expect
						.poll(() => page.evaluate(() => document.documentElement.scrollWidth - innerWidth), {
							message: `${locale}/${width}/${scale}/${category}: horizontal overflow`
						})
						.toBeLessThanOrEqual(1);
					for (const control of await page.locator('.settings-page .banto-field-control').all()) {
						if (await control.isEnabled()) await control.focus();
						const label = await control.evaluate(
							(element) =>
								(element.closest('.banto-affix') ?? element).nextElementSibling!.textContent
						);
						const gap = await control.evaluate(
							(element) =>
								element.getBoundingClientRect().top +
								parseFloat(getComputedStyle(element).paddingTop) -
								(
									element.closest('.banto-affix') ?? element
								).nextElementSibling!.getBoundingClientRect().bottom
						);
						expect(
							gap,
							`${locale}/${width}/${scale}/${category}/${label}: label must clear the input value`
						).toBeGreaterThanOrEqual(-1);
						await control.blur();
					}
					for (const button of await page.locator('.settings-page .banto-btn').all()) {
						if (!(await button.isVisible())) continue;
						expect(
							await button.evaluate((element) => ({
								width: element.scrollWidth <= element.clientWidth + 1,
								height: element.scrollHeight <= element.clientHeight + 1
							})),
							`${locale}/${width}/${scale}/${category}: action text must fit`
						).toEqual({ width: true, height: true });
					}
					await expect(page.getByText(copy['unsaved.notice'], { exact: true })).toHaveCount(0);
				}
			}
		});
	}
}

// The header at its fullest: the sharing chip with its count, the role, the search and the name.
for (const locale of ['ja', 'en']) {
	test(`the header with the sharing chip fits at every width (${locale})`, async ({
		page,
		baseURL
	}) => {
		await installSettingsLayoutStub(page);
		await page.addInitScript((locale) => {
			localStorage.setItem('banto.locale', locale);
			const host = window as unknown as {
				__bantoMock: { serverStatusPatch: Record<string, unknown> };
			};
			host.__bantoMock.serverStatusPatch.sseConnections = 3;
		}, locale);
		await primeTheme(page, DIAGONAL_MATRIX[0]);
		await serveOnTauriOrigin(page, baseURL);
		await page.setViewportSize({ width: 1440, height: 900 });
		await page.goto(tauriUrl('/settings/appearance'));
		await expect(page.locator('a.lan-share-link')).toContainText('3');
		for (const scale of [1, 2]) {
			if (scale === 2)
				await page.evaluate(() => {
					const root = document.documentElement;
					root.style.fontSize = `${parseFloat(getComputedStyle(root).fontSize) * 2}px`;
				});
			for (const width of [
				768, 769, 800, 900, 901, 1000, 1100, 1240, 1280, 1360, 1440, 1480, 1600
			]) {
				await page.setViewportSize({ width, height: 900 });
				await expect
					.poll(
						() =>
							page.locator('header').evaluate((header) => {
								const right = header.getBoundingClientRect().right;
								return Math.max(
									document.documentElement.scrollWidth - innerWidth,
									...[...header.querySelectorAll('button, a, .status-area *')]
										.filter((el) => el.checkVisibility())
										.map((el) => Math.round(el.getBoundingClientRect().right - right))
								);
							}),
						{ message: `${scale}x ${width}px`, timeout: 2_000 }
					)
					.toBeLessThanOrEqual(0);
			}
		}
	});
}
