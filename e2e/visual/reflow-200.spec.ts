/**
 * Issue #1044 (WCAG 1.4.4 / 1.4.10): with the root text size at 200% the
 * page must not scroll sideways at 320px, the header's search pill must hold its
 * "Ctrl+K", and a small button's label must stay inside its frame. Judged by
 * numbers, not screenshots (no baseline images). The LAN-only parts (the
 * connection banner, the conflict dialog) are checked in smoke.spec.ts.
 */
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { DIAGONAL_MATRIX, primeKiosk, primeThemeAndAuth } from './theme';

/** Twice the app's own text size (14px): `200%` would be twice the browser's 16px. */
async function enlargeText(page: Page): Promise<void> {
	await page.evaluate(() => {
		const root = document.documentElement;
		root.style.fontSize = `${parseFloat(getComputedStyle(root).fontSize) * 2}px`;
	});
}

async function open(page: Page, path: string, width: number): Promise<void> {
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.setViewportSize({ width, height: 800 });
	await page.goto(path);
	await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
	await enlargeText(page);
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
// The header's row did not fit between 768px and about 1232px: the sidebar takes its part
// from 901px, and the media queries do not follow the text size.
for (const locale of ['ja', 'en']) {
	test(`/dashboard does not scroll sideways from 768px to 1280px at 200% text (${locale})`, async ({
		page
	}) => {
		await primeLocale(page, locale);
		await open(page, '/dashboard', 768);
		for (const width of [768, 784, 896, 901, 912, 1000, 1024, 1120, 1211, 1232, 1248, 1280]) {
			await page.setViewportSize({ width, height: 800 });
			await expect
				.poll(
					() =>
						page.evaluate(
							() => document.documentElement.scrollWidth - document.documentElement.clientWidth
						),
					{ message: `${width}px`, timeout: 2_000 }
				)
				.toBeLessThanOrEqual(0);
		}
	});

	test(`the status the narrow header hides is in the user menu (${locale})`, async ({ page }) => {
		const text: Record<string, string> = JSON.parse(
			readFileSync(
				new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
				'utf8'
			)
		);
		await primeLocale(page, locale);
		await open(page, '/dashboard', 1024);
		await expect(page.locator('.status-area')).toBeHidden();
		await page.getByRole('button', { name: text['shell.openUserMenu'] }).click();
		const menu = page.getByRole('menu', { name: text['shell.userMenu'] });
		for (const part of [text['role.admin'], text['shell.statusDemo']]) {
			await expect(menu.getByRole('group').first()).toHaveAccessibleName(
				new RegExp(` · ${part}( |$)`)
			);
		}
		const box = (await menu.boundingBox())!;
		expect(box.x).toBeGreaterThanOrEqual(0);
		expect(box.x + box.width).toBeLessThanOrEqual(1024);
	});

	test(`the header's search keeps to one line at 200% text (${locale})`, async ({ page }) => {
		await primeLocale(page, locale);
		await open(page, '/dashboard', 1280);
		for (const width of [1280, 1440, 1536, 1600, 1920]) {
			await page.setViewportSize({ width, height: 800 });
			await expect
				.poll(
					() =>
						page.evaluate(() => {
							const bar = document.querySelector('header')!.getBoundingClientRect();
							const pill = document.querySelector('.search-pill')!.getBoundingClientRect();
							// One line of the enlarged text is a little taller than the 48px bar.
							return (
								pill.height === 0 || (pill.top >= bar.top - 8 && pill.bottom <= bar.bottom + 8)
							);
						}),
					{ message: `${width}px`, timeout: 2_000 }
				)
				.toBe(true);
		}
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
// #1348: the stacked stock chart lies on its side, so that every category can be named.
for (const width of [1440, 1211, 375]) {
	test(`the stacked stock chart names all five categories at ${width}px`, async ({ page }) => {
		await openDashboard(page, width);
		const chart = page.getByLabel('カテゴリ別・価格帯別の在庫を積み上げた棒グラフ');
		const labels = chart.locator('text.tick-label[dominant-baseline="middle"]');
		await expect(labels).toHaveCount(5);
		// Polled: the chart is drawn again once its width is measured.
		await expect(async () => {
			const names = await labels.evaluateAll((texts) =>
				texts.map((text) => {
					const title = text.querySelector('title')?.textContent?.trim();
					const shown = [...text.childNodes]
						.filter((node) => node.nodeType === Node.TEXT_NODE)
						.map((node) => node.textContent)
						.join('')
						.trim();
					const box = text.getBoundingClientRect();
					const visible = getComputedStyle(text).visibility === 'visible';
					return { shown, full: title ?? shown, visible, top: box.top, bottom: box.bottom };
				})
			);
			expect(names.filter((name) => !name.visible || name.shown === '')).toEqual([]);
			// A cut name keeps the whole one in its <title>, and no two cut names read alike.
			expect(new Set(names.map((name) => name.full)).size).toBe(5);
			expect(new Set(names.map((name) => name.shown)).size).toBe(5);
			for (const name of names) {
				if (name.shown === name.full) continue;
				expect(name.shown.endsWith('…'), name.shown).toBe(true);
				expect(name.full.startsWith(name.shown.slice(0, -1)), name.shown).toBe(true);
			}
			if (width === 1440) expect(names.filter((name) => name.shown !== name.full)).toEqual([]);
			const rows = [...names].sort((a, b) => a.top - b.top);
			for (let i = 1; i < rows.length; i++) {
				expect(rows[i].top, rows[i].shown).toBeGreaterThanOrEqual(rows[i - 1].bottom);
			}
		}).toPass();
	});
}

// With enlarged text the names' margin may take more than 40% of the chart, so that they can
// still be told apart, and none of them leaves the drawing.
for (const width of [375, 1280]) {
	test(`the stacked stock chart's names can be told apart at ${width}px and 200% text`, async ({
		page
	}) => {
		await open(page, '/dashboard', width);
		const chart = page.getByLabel('カテゴリ別・価格帯別の在庫を積み上げた棒グラフ');
		const labels = chart.locator('text.tick-label[dominant-baseline="middle"]');
		await expect(labels).toHaveCount(5);
		await expect(async () => {
			const names = await labels.evaluateAll((texts) =>
				texts.map((text) => ({
					shown: [...text.childNodes]
						.filter((node) => node.nodeType === Node.TEXT_NODE)
						.map((node) => node.textContent)
						.join('')
						.trim(),
					drawn: getComputedStyle(text).visibility !== 'hidden',
					outside:
						text.closest('svg')!.getBoundingClientRect().left - text.getBoundingClientRect().left
				}))
			);
			// The rows are too low for every name at this size: some are left out (the table below has
			// them all). Told apart are all five, so whichever are drawn.
			expect(names.some((name) => name.drawn)).toBe(true);
			expect(new Set(names.map((name) => name.shown)).size).toBe(5);
			for (const name of names) {
				// Whole, or at least two characters before the ellipsis.
				expect(name.shown).not.toMatch(/^.?…$/u);
				expect(name.outside, name.shown).toBeLessThanOrEqual(0.5);
			}
		}).toPass({ timeout: 5_000 });

		const panel = chart.locator('xpath=ancestor::*[.//button[normalize-space()="表で見る"]][1]');
		await panel.getByRole('button', { name: '表で見る' }).click();
		for (const name of ['コーヒー', '紅茶', '抹茶ラテ', 'オレンジジュース', 'アップルジュース']) {
			await expect(panel.getByRole('rowheader', { name, exact: true })).toBeVisible();
		}
	});
}

// A public viewer and a registered terminal have no user menu, so their role stays in the header.
for (const [kind, role, chip] of [
	['publicViewer', 'viewer', { ja: '閲覧者', en: 'Viewer' }],
	['device_panel', 'editor', { ja: '編集者', en: 'Editor' }]
] as const) {
	for (const locale of ['ja', 'en'] as const) {
		test(`the role of a ${kind} session stays in the header at 200% text (${locale})`, async ({
			page
		}) => {
			await primeLocale(page, locale);
			await page.route('**/api/**', (route) => {
				switch (new URL(route.request().url()).pathname) {
					case '/api/auth/check':
						return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
					case '/api/auth/status':
						return route.fulfill({ json: { grants: { [kind]: true } } });
					case `/api/auth/grant/${kind}`:
						return route.fulfill({ json: { success: true, token: 't' } });
					case '/api/auth/identity':
						return route.fulfill({ json: { id: 'x', name: 'x', kind, role } });
					case '/api/events':
						return route.fulfill({ status: 204 });
					default:
						return route.fulfill({ json: { value: null, revision: '0', rows: [], totalCount: 0 } });
				}
			});
			await page.setViewportSize({ width: 1280, height: 800 });
			await page.goto('/items');
			const shown = page.getByRole('banner').getByText(chip[locale], { exact: true });
			await expect(shown).toBeVisible();
			await enlargeText(page);
			for (const width of [768, 784, 896, 901, 1000, 1024, 1120, 1280]) {
				await page.setViewportSize({ width, height: 800 });
				await expect(shown).toBeVisible();
				await expect
					.poll(
						() =>
							page.evaluate(
								() => document.documentElement.scrollWidth - document.documentElement.clientWidth
							),
						{ message: `${width}px` }
					)
					.toBeLessThanOrEqual(0);
				const [a, b] = [
					(await shown.boundingBox())!,
					(await page.getByRole('banner').boundingBox())!
				];
				expect(a.x + a.width, `${width}px`).toBeLessThanOrEqual(b.x + b.width);
			}
		});
	}
}

// No standard KPI has a `sparkline` (an author's tile may), so the markup the strip draws for one
// is built in the page: what is checked here is the strip's own CSS for it (#1348).
test('a KPI sparkline is drawn only where its 72px are left beside the number', async ({
	page
}) => {
	await openDashboard(page, 1440);
	// The numbers are in (the value's width is measured below).
	await expect(page.locator('[data-partial-note]')).toBeVisible();
	const tile = page.locator('.stat-tile').first();
	await tile.locator('.stat-value').evaluate((value) => {
		// Svelte's scoping class, without which the component's rules do not match.
		const scope = [...value.classList].filter((name) => name.startsWith('svelte-'));
		const row = document.createElement('div');
		row.classList.add('stat-value-row', ...scope);
		value.replaceWith(row);
		const spark = document.createElement('span');
		spark.className = 'stat-spark';
		spark.innerHTML = '<svg class="banto-sparkline" width="72" height="24"></svg>';
		row.append(value, spark);
	});
	const row = tile.locator('.stat-value-row');
	const line = row.locator('.banto-sparkline');
	/** Makes the row just wide enough to leave `room` px beside the number. */
	const leave = (room: number) =>
		row.evaluate((element, px) => {
			const number = element.querySelector('.stat-value')!.getBoundingClientRect().width;
			const gap = parseFloat(getComputedStyle(element).columnGap);
			(element as HTMLElement).style.width = `${number + gap + px}px`;
		}, room);
	await leave(80);
	await expect(line).toBeVisible();
	await leave(64);
	await expect(line).toBeHidden();
	await leave(80);
	await expect(line).toBeVisible();
});
// [scaffold:charts] end

// [scaffold:commandPalette] begin
test('the header search pill keeps its shortcut inside the frame at 200% text', async ({
	page
}) => {
	// Wide enough for the pill: narrower, the icon stands in.
	await open(page, '/items', 1600);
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

// The sidebar takes its part from 901px: the narrowest header that has the pill.
test('the header search pill is still there at 901px and 100% text', async ({ page }) => {
	await open(page, '/items', 901);
	await page.evaluate(() => (document.documentElement.style.fontSize = ''));
	await expect(page.locator('.search-pill')).toBeVisible();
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
