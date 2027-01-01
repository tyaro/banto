/**
 * #1350: the template's charts offer the table view (`tableToggle`). On the dashboard and the
 * chart gallery: keyboard use, the period filter, the kiosk (no buttons), staying inside the
 * widget, and the SPC panel's SVG export. Removed with the charts by `scripts/scaffold.mjs`.
 */
import { expect, test, type Page } from '@playwright/test';
import { primeDensity, primeKiosk, primeThemeAndAuth } from '../visual/theme';

const TOGGLE = '表で見る';
const SCATTER = '価格と在庫の散布図';

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

/** One chart's box on the dashboard (its chart or table, legend and toggle button). */
const chartBox = (page: Page, label: string) =>
	page.locator('.chart-fit').filter({ has: page.getByLabel(label, { exact: true }) });

const toggles = (page: Page) => page.getByRole('button', { name: TOGGLE });

/** Waits until every chart of the dashboard has drawn. */
async function openDashboard(page: Page): Promise<void> {
	await page.goto('/dashboard');
	await expect(chartBox(page, SCATTER).locator('svg.chart-svg')).toBeVisible({ timeout: 60_000 });
}

test('keyboard only: open the table, scroll it, go back with the focus kept', async ({ page }) => {
	await openDashboard(page);
	const box = chartBox(page, SCATTER);
	const toggle = box.getByRole('button', { name: TOGGLE });
	await toggle.focus();
	await page.keyboard.press('Enter');
	await expect(toggle).toHaveAttribute('aria-pressed', 'true');
	await expect(toggle).toBeFocused();

	const region = box.getByRole('region', { name: SCATTER });
	await page.keyboard.press('Shift+Tab');
	await expect(region).toBeFocused();
	await page.keyboard.press('PageDown');
	await expect.poll(() => region.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);

	await page.keyboard.press('Tab');
	await expect(toggle).toBeFocused();
	await page.keyboard.press('Space');
	await expect(region).toHaveCount(0);
	await expect(box.locator('svg.chart-svg')).toBeVisible();
	await expect(toggle).toBeFocused();
});

test('an open table follows the period filter', async ({ page }) => {
	await openDashboard(page);
	const box = chartBox(page, SCATTER);
	await box.getByRole('button', { name: TOGGLE }).click();
	const rows = box.locator('tbody tr');
	await expect(rows.first()).toBeVisible();
	const before = await rows.count();
	await page.getByRole('radio', { name: '直近30日' }).check({ force: true });
	await expect.poll(() => rows.count()).not.toBe(before);
});

for (const width of [1440, 375]) {
	test(`the opened tables stay inside their widgets at ${width}px`, async ({ page }) => {
		await page.setViewportSize({ width, height: 900 });
		await openDashboard(page);
		const count = await page.locator('.chart-fit').count();
		await expect(toggles(page)).toHaveCount(count);
		for (let i = 0; i < count; i++) await toggles(page).nth(i).click();
		await expect(page.locator('.chart-table')).toHaveCount(count);

		// Polled: ChartFit takes the height of what is below the table off on the next frame.
		await expect
			.poll(() =>
				page.locator('.chart-fit').evaluateAll((boxes) =>
					boxes.flatMap((box) => {
						const frame = box.parentElement!;
						const scroll = box.querySelector<HTMLElement>('.table-scroll')!;
						const row = scroll.querySelector('tbody tr')?.getBoundingClientRect().height ?? 0;
						const head = scroll.querySelector('thead')?.getBoundingClientRect().height ?? 0;
						const problems: string[] = [];
						if (frame.scrollHeight > frame.clientHeight + 1) problems.push('taller than widget');
						if (box.scrollWidth > box.clientWidth + 1) problems.push('wider than widget');
						// The sticky header must not cover every value.
						if (scroll.clientHeight < head + row - 1) problems.push('no row visible');
						return problems;
					})
				)
			)
			.toEqual([]);
		expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
			width
		);
	});
}

for (const density of ['standard', 'touch'] as const) {
	test(`long names never hide the rows of a low table (${density})`, async ({ page }) => {
		await primeDensity(page, density);
		await page.setViewportSize({ width: 375, height: 900 });
		await openDashboard(page);
		const box = chartBox(page, SCATTER);
		await box.getByRole('button', { name: TOGGLE }).click();
		const seen = await box.locator('.chart-table').evaluate((table: HTMLElement) => {
			// The lowest chart, and names that would wrap to many lines.
			table.style.minHeight = '40px';
			const long = Array(12).fill('long name').join(' ');
			for (const cell of table.querySelectorAll('th')) cell.textContent = long;
			const scroll = table.querySelector<HTMLElement>('.table-scroll')!;
			const head = scroll.querySelector('thead')!.getBoundingClientRect().height;
			const row = scroll.querySelector('tbody tr')!.getBoundingClientRect().height;
			return {
				rows: (scroll.clientHeight - head) / row,
				scrolls: scroll.scrollWidth > scroll.clientWidth
			};
		});
		expect(seen.rows).toBeGreaterThanOrEqual(1);
		expect(seen.scrolls).toBe(true);
	});
}

test('kiosk: neither the dashboard nor the chart gallery offers the table', async ({ page }) => {
	await primeKiosk(page);
	await openDashboard(page);
	await expect(toggles(page)).toHaveCount(0);

	await page.goto('/chart-gallery');
	await expect(page.locator('svg.chart-svg').first()).toBeVisible();
	await expect(toggles(page)).toHaveCount(0);
});

test('the chart gallery offers the table on every chart but the gauge', async ({ page }) => {
	await page.goto('/chart-gallery');
	await expect(toggles(page)).toHaveCount(5);
	await toggles(page).last().click();
	await expect(
		page.getByRole('region', { name: '棚卸しスケジュールのガントチャート' })
	).toBeVisible();
});

// [scaffold:dock] begin
// The popped-out window (`/panel/[id]`) draws the same widgets.
const HISTOGRAM = '価格分布のヒストグラム（正規分布カーブ重ね描き）';

test('SPC panel: the SVG export waits while the histogram is a table', async ({ page }) => {
	await page.goto('/panel/spc');
	const section = page.locator('section.spc-chart').filter({
		has: page.getByLabel(HISTOGRAM, { exact: true })
	});
	const toggle = section.getByRole('button', { name: TOGGLE });
	const exportButton = section.getByRole('button', { name: 'SVGエクスポート' });
	await expect(toggles(page)).toHaveCount(3);
	await expect(exportButton).toBeEnabled();
	await toggle.click();
	await expect(exportButton).toBeDisabled();
	await toggle.click();
	await expect(exportButton).toBeEnabled();
});

test('kiosk: the popped-out window offers no table either', async ({ page }) => {
	await primeKiosk(page);
	await page.goto('/panel/spc');
	await expect(page.locator('svg.chart-svg').first()).toBeVisible();
	await expect(toggles(page)).toHaveCount(0);
});
// [scaffold:dock] end
