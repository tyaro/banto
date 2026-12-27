/**
 * Issue #1044 (WCAG 1.4.4 / 1.4.10): with the root text size at 200% the
 * page must not scroll sideways at 320px, the header's search pill must hold its
 * "Ctrl+K", and a small button's label must stay inside its frame. Judged by
 * numbers, not screenshots (no baseline images). The LAN-only parts (the
 * connection banner, the conflict dialog) are checked in smoke.spec.ts.
 */
import { expect, test, type Page } from '@playwright/test';
import { DIAGONAL_MATRIX, primeKiosk, primeThemeAndAuth } from './theme';

async function open(page: Page, path: string, width: number): Promise<void> {
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.setViewportSize({ width, height: 800 });
	await page.goto(path);
	await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
	await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
}

/** Elements whose right edge passes the viewport (what makes the page scroll), for the failure message. */
async function stray(page: Page): Promise<string[]> {
	return page.evaluate(() => {
		const limit = document.documentElement.clientWidth;
		const out: string[] = [];
		for (const el of document.body.querySelectorAll('*')) {
			const r = el.getBoundingClientRect();
			if (r.width > 0 && r.right > limit + 1) {
				out.push(
					`${el.tagName.toLowerCase()}.${(el as HTMLElement).className} ${Math.round(r.right)}`
				);
			}
		}
		return out.slice(0, 8);
	});
}

for (const path of ['/items', '/dashboard']) {
	test(`${path} does not scroll sideways at 320px and 200% text`, async ({ page }) => {
		await open(page, path, 320);
		const widths = await page.evaluate(() => ({
			scroll: document.documentElement.scrollWidth,
			client: document.documentElement.clientWidth
		}));
		expect(widths.scroll, (await stray(page)).join('\n')).toBeLessThanOrEqual(widths.client);
	});
}
// #1348: the dashboard's KPI strip stands four in a row or two by two, and the month the data
// only partly covers is said, not drawn. Numbers only, like the rest of this file.
async function openDashboard(page: Page, width: number): Promise<void> {
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.setViewportSize({ width, height: 900 });
	await page.goto('/dashboard');
	await expect(page.locator('.stat-tile')).toHaveCount(4);
}

/** How many tiles each row of the strip holds, top to bottom. */
async function tilesPerRow(page: Page): Promise<number[]> {
	return page.locator('.stat-tile').evaluateAll((tiles) => {
		const rows = new Map<number, number>();
		for (const tile of tiles) {
			const top = Math.round(tile.getBoundingClientRect().top);
			rows.set(top, (rows.get(top) ?? 0) + 1);
		}
		return [...rows.values()];
	});
}

for (const [width, expected] of [
	[1440, [4]],
	[1211, [4]],
	[1000, [2, 2]],
	[375, [2, 2]]
] as const) {
	test(`the KPI tiles stand ${expected.join(' + ')} at ${width}px`, async ({ page }) => {
		await openDashboard(page, width);
		await expect.poll(() => tilesPerRow(page)).toEqual(expected);
	});
}

test('no trend line stands beside a standard KPI, for every period', async ({ page }) => {
	await openDashboard(page, 1440);
	const lines = page.locator('.stat-tile .banto-sparkline');
	await expect(lines).toHaveCount(0);
	const count = page.locator('.stat-value').first();
	const all = await count.textContent();
	// A hydration-late first click is retried.
	await expect(async () => {
		await page.getByText('直近30日', { exact: true }).click();
		await expect(count).not.toHaveText(all!, { timeout: 2_000 });
	}).toPass({ timeout: 30_000 });
	await expect(lines).toHaveCount(0);
});

/**
 * What of the link tile lies under its chevron: the text column, and each line of words. Empty
 * when they are apart.
 */
async function underChevron(page: Page): Promise<string[]> {
	await expect(page.locator('.stat-link .stat-link-icon')).toBeVisible();
	return page.locator('.stat-link').evaluate((tile) => {
		const icon = tile.querySelector('.stat-link-icon')!.getBoundingClientRect();
		const covered = (r: DOMRect) =>
			r.right > icon.left + 0.5 &&
			r.left < icon.right &&
			r.bottom > icon.top &&
			r.top < icon.bottom;
		const out: string[] = [];
		if (covered(tile.querySelector('.stat-body')!.getBoundingClientRect())) out.push('(column)');
		const walker = document.createTreeWalker(tile, NodeFilter.SHOW_TEXT);
		for (let node = walker.nextNode(); node; node = walker.nextNode()) {
			const range = document.createRange();
			range.selectNodeContents(node);
			if ([...range.getClientRects()].some(covered)) out.push(node.textContent!.trim());
		}
		return out;
	});
}

async function primeLocale(page: Page, locale: string): Promise<void> {
	await page.addInitScript((value) => localStorage.setItem('banto.locale', value), locale);
}

for (const locale of ['ja', 'en']) {
	test(`the KPI link chevron covers no text at 375px (${locale})`, async ({ page }) => {
		await primeLocale(page, locale);
		await openDashboard(page, 375);
		expect(await underChevron(page)).toEqual([]);
	});

	test(`the KPI link chevron covers no text at 200% text (${locale})`, async ({ page }) => {
		await primeLocale(page, locale);
		await open(page, '/dashboard', 375);
		await expect(page.locator('.stat-tile')).toHaveCount(4);
		expect(await underChevron(page)).toEqual([]);
	});
}

test('the kiosk KPI tiles are two by two where four do not fit', async ({ page }) => {
	await primeKiosk(page);
	await openDashboard(page, 1000);
	await expect.poll(() => tilesPerRow(page)).toEqual([2, 2]);
});

// The two narrowest tiles: two by two on a phone, and four in a row at 1211px.
for (const width of [375, 1211]) {
	test(`at ${width}px no KPI text is cut or broken and the page does not scroll sideways`, async ({
		page
	}) => {
		await openDashboard(page, width);
		await expect(page.locator('.stat-value').nth(1)).toHaveText('2,499,963');
		const bad = await page.locator('.stat-value, .stat-label').evaluateAll((texts) =>
			texts
				.filter((el) => {
					const tile = el.closest('.stat-tile')!.getBoundingClientRect();
					const box = el.getBoundingClientRect();
					const oneLine = box.height < parseFloat(getComputedStyle(el).fontSize) * 2;
					return (
						el.scrollWidth > el.clientWidth ||
						box.right > tile.right ||
						(el.classList.contains('stat-value') && !oneLine)
					);
				})
				.map((el) => el.textContent)
		);
		expect(bad).toEqual([]);
		const widths = await page.evaluate(() => ({
			scroll: document.documentElement.scrollWidth,
			client: document.documentElement.clientWidth
		}));
		expect(widths.scroll, (await stray(page)).join('\n')).toBeLessThanOrEqual(widths.client);
	});
}

// [scaffold:charts] begin
test('the monthly chart says which months are unfinished', async ({ page }) => {
	await openDashboard(page, 1440);
	const note = page.locator('[data-partial-note]');
	// The sample data ends on 2026-07-02 (sampleData.ts).
	await expect(note).toHaveText('2026-07 は途中のため除いています');
	await page.getByText('直近12か月', { exact: true }).click();
	await expect(note).toHaveText('2025-07、2026-07 は途中のため除いています');
	// Two months, both unfinished: nothing to leave out.
	await page.getByText('直近30日', { exact: true }).click();
	await expect(note).toHaveText('2026-06、2026-07 は途中の集計です');
});

// The note under the number is the tile's longest text, and only a chosen mark draws it.
for (const locale of ['ja', 'en']) {
	test(`the KPI link chevron covers no text with a mark chosen (${locale})`, async ({ page }) => {
		await primeLocale(page, locale);
		await openDashboard(page, 375);
		const mark = page.locator('g.mark[role="button"]').first();
		// A hydration-late first click is retried (#810).
		await expect(async () => {
			await mark.click({ timeout: 2_000 });
			await expect(mark).toHaveAttribute('aria-pressed', 'true', { timeout: 2_000 });
		}).toPass({ timeout: 30_000 });
		await expect(page.locator('[data-stat-note]')).toBeVisible();
		expect(await underChevron(page)).toEqual([]);
	});
}
// [scaffold:charts] end

// [scaffold:commandPalette] begin
test('the header search pill keeps its shortcut inside the frame at 200% text', async ({
	page
}) => {
	await open(page, '/items', 1280);
	const pill = page.locator('.search-pill');
	await expect(pill).toBeVisible();
	const gap = await pill.evaluate((el) => {
		const kbd = el.querySelector('kbd')!.getBoundingClientRect();
		const r = el.getBoundingClientRect();
		return {
			top: kbd.top - r.top,
			bottom: r.bottom - kbd.bottom,
			left: kbd.left - r.left,
			right: r.right - kbd.right
		};
	});
	expect(gap.top).toBeGreaterThanOrEqual(0);
	expect(gap.bottom).toBeGreaterThanOrEqual(0);
	expect(gap.left).toBeGreaterThanOrEqual(0);
	expect(gap.right).toBeGreaterThanOrEqual(0);
});

test('the header search pill keeps the shortcut inside its frame at 100% text', async ({
	page
}) => {
	await open(page, '/items', 1440);
	await page.evaluate(() => (document.documentElement.style.fontSize = ''));
	const m = await page.locator('.search-pill').evaluate((el) => ({
		pill: el.getBoundingClientRect().height,
		kbd: el.querySelector('kbd')!.getBoundingClientRect().height
	}));
	// Never shorter than the control height (28px). Where the shortcut's line is taller
	// (Linux fonts: 27px + the 1px borders), the frame grows by that pixel instead of
	// letting the shortcut stick out as the fixed 28px did before #1044.
	expect(m.pill, JSON.stringify(m)).toBeGreaterThanOrEqual(28);
	expect(m.pill, JSON.stringify(m)).toBeLessThanOrEqual(30);
	expect(m.pill - m.kbd, JSON.stringify(m)).toBeGreaterThanOrEqual(0);
});
// [scaffold:commandPalette] end

test('a small button grows with its label instead of overflowing at 200% text', async ({
	page
}) => {
	await open(page, '/items', 320);
	const result = await page.evaluate(() => {
		const row = document.createElement('div');
		row.style.cssText =
			'display:flex;gap:8px;width:200px;position:fixed;top:0;left:0;z-index:99999';
		row.innerHTML =
			'<button class="banto-btn banto-btn--secondary banto-btn--sm">Retry the connection</button>' +
			'<button class="banto-btn banto-btn--primary banto-btn--sm">Save the chosen values</button>';
		document.body.append(row);
		const buttons = [...row.querySelectorAll('button')];
		const [a, b] = buttons.map((x) => x.getBoundingClientRect());
		return {
			fits: buttons.every((x) => x.scrollHeight <= x.clientHeight),
			overlap: a.right > b.left + 1 && a.bottom > b.top + 1 && b.bottom > a.top + 1
		};
	});
	expect(result.fits).toBe(true);
	expect(result.overlap).toBe(false);
});
