/**
 * Phase 0 visual regression (visual-refresh-plan.md Phase 0,
 * visual-refresh-design.md §12.1). Runs against the `visual` project's
 * `vite preview` server (browser demo mode, spec §11.1's third
 * environment - InMemory data seeded from the deterministic `sampleData.ts`
 * PRNG, fixed admin/admin auth) so screenshots never depend on a live
 * SQLite backend or wall-clock time.
 *
 * No `waitForLoadState('networkidle')` anywhere - demo mode has no SSE and
 * (per the project doc comment) no ongoing network traffic to go idle on.
 * Instead each test waits for a concrete visible element (the thing that
 * only appears once its data has actually rendered) plus a short, fixed
 * settle (`page.waitForTimeout`) for the layout/paint to finish - CSS
 * transitions are already zeroed by `reducedMotion: 'reduce'`
 * (banto.css §2.3), so this settle is purely for chart/dock layout math,
 * not animation.
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import {
	DIAGONAL_MATRIX,
	VIEWPORTS,
	comboLabel,
	primeDensity,
	primeKiosk,
	primeLauncher,
	primeMenubar,
	primeTheme,
	primeThemeAndAuth,
	type LauncherPosition,
	type ThemeCombo
} from './theme';

/** Chart/dock layout settle after the data-dependent element becomes visible. */
const SETTLE_MS = 300;

// login / dashboard use the diagonal pair like every other screen (#798): the
// theme/preset pairs are decided by tokens, and shooting all 4 cost ~12 extra
// Linux-only baselines per change for little extra signal.
test.describe('login', () => {
	for (const combo of DIAGONAL_MATRIX) {
		for (const viewport of VIEWPORTS) {
			const label = `${comboLabel(combo)} ${viewport.width}x${viewport.height}`;
			test(`login ${label}`, async ({ page }) => {
				await page.setViewportSize(viewport);
				await primeTheme(page, combo);
				await page.goto('/login');
				await expect(page.getByRole('heading', { name: 'Banto' })).toBeVisible();
				await expect(page.getByLabel('ユーザー名')).toBeVisible();
				await page.waitForTimeout(SETTLE_MS);
				await expect(page).toHaveScreenshot(
					`login-${comboLabel(combo)}-${viewport.width}x${viewport.height}.png`,
					{
						fullPage: true,
						// The release number changes independently of this layout.
						mask: [page.locator('.login-version')]
					}
				);
			});
		}
	}
});

test.describe('dashboard', () => {
	for (const combo of DIAGONAL_MATRIX) {
		for (const viewport of VIEWPORTS) {
			const label = `${comboLabel(combo)} ${viewport.width}x${viewport.height}`;
			test(`dashboard ${label}`, async ({ page }) => {
				await page.setViewportSize(viewport);
				await primeThemeAndAuth(page, combo);
				await page.goto('/dashboard');
				await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
				// Charts/KPIs render once the 10k-row seeded dataset finishes
				// loading (createListResource) - wait for a chart's <svg> instead
				// of a network signal (demo mode has no network round trip at all).
				await expect(page.locator('svg').first()).toBeVisible();
				await page.waitForTimeout(SETTLE_MS);
				await expect(page).toHaveScreenshot(
					`dashboard-${comboLabel(combo)}-${viewport.width}x${viewport.height}.png`,
					{ fullPage: true }
				);
			});
		}
	}
	// [scaffold:charts] begin
	// #882 C2: the cross-filter's chosen state - the band under the heading, the chosen marks and
	// the faded ones, the other widgets narrowed. Every other dashboard shot has nothing chosen
	// (no band). One viewport: the band wraps like any flex row.
	for (const combo of DIAGONAL_MATRIX) {
		test(`dashboard selection ${comboLabel(combo)} 1440x900`, async ({ page }) => {
			await primeThemeAndAuth(page, combo);
			await page.goto('/dashboard');
			await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			const category = page.locator('[data-dock-drop-id="categoryStock"] g.mark[role="button"]');
			const price = page.locator('[data-dock-drop-id="priceBuckets"] g.mark[role="button"]');
			// A hydration-late first click is retried (#810).
			await expect(async () => {
				await category.first().click({ timeout: 2_000 });
				await expect(category.first()).toHaveAttribute('aria-pressed', 'true', { timeout: 2_000 });
			}).toPass({ timeout: 30_000 });
			// The click event itself: the centre of a donut's slice can be in its hole.
			await price.first().dispatchEvent('click');
			await expect(price.first()).toHaveAttribute('aria-pressed', 'true');
			await expect(page.locator('[data-dashboard-selection] [data-selection-chip]')).toHaveCount(2);
			// No tooltip and no hover state in the shot: the pointer and the focus leave the marks.
			await page.mouse.move(0, 0);
			await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(`dashboard-selection-${comboLabel(combo)}-1440x900.png`, {
				fullPage: true
			});
		});
	}
	// [scaffold:charts] end
});

// Kiosk shell (display-preset-plan.md D1-b): one screenshot, not the full
// matrix - this only proves the ON state renders (collapsed sidebar,
// compact header, no search pill, fullscreen button) at the baseline
// viewport; the default-OFF path is already covered by every other test in
// this file (none of them prime the kiosk key, so they stay byte-for-byte
// unaffected by this unit per display-preset-plan.md's design principle).
test.describe('kiosk shell', () => {
	test('dashboard kiosk light-standard 1440x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await primeKiosk(page);
		await page.goto('/dashboard');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(page.locator('svg').first()).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('dashboard-kiosk-light-standard-1440x900.png', {
			fullPage: true
		});
	});

	// #624 PR-2: the large KPI must not overflow a phone-width tile.
	test('dashboard kiosk light-standard 375x812', async ({ page }) => {
		await page.setViewportSize({ width: 375, height: 812 });
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await primeKiosk(page);
		await page.goto('/dashboard');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(page.locator('svg').first()).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('dashboard-kiosk-light-standard-375x812.png', {
			fullPage: true
		});
	});
});

// Compact density (#623): the only full-page shot with density 'compact'.
// Every other test keeps the 'standard' density `primeTheme` sets.
test.describe('compact density', () => {
	test('dashboard compact light-standard 1440x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await primeDensity(page, 'compact');
		await page.goto('/dashboard');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(page.locator('html')).toHaveAttribute('data-banto-density', 'compact');
		await expect(page.locator('svg').first()).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('dashboard-compact-light-standard-1440x900.png', {
			fullPage: true
		});
	});
});
// [scaffold:tree] begin
// The three-pane screen pattern (#631 PR③): a target and a row picked in the list tab,
// so the tree badges, the table and the right pane's details are all on screen.
test.describe('three-pane workspace', () => {
	for (const size of ['1440x900', '1366x768'] as const) {
		test(`tree workspace light-standard ${size}`, async ({ page }) => {
			const [width, height] = size.split('x').map(Number);
			await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
			await page.setViewportSize({ width, height });
			await page.goto('/tree/workspace?target=line-a-press&row=line-a-press-3');
			await expect(page.getByRole('tree')).toBeVisible();
			await expect(page.getByText('3.9 mm/s', { exact: true }).last()).toBeVisible();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(`tree-workspace-light-standard-${size}.png`);
		});
	}
});
// [scaffold:tree] end
// [scaffold:tree-dock] begin
// The same screen on a dock (#663 ④ PR-6, three-pane-dock-plan §4.10): the default layout, the tree
// floated as a window, and the narrow display (the baselines are generated by visual-baselines.yml).
test.describe('three-pane workspace on a dock', () => {
	const PICKED = '/tree/workspace-dock?target=line-a-press&row=line-a-press-3';

	test('tree workspace dock light-standard 1440x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await page.setViewportSize({ width: 1440, height: 900 });
		await page.goto(PICKED);
		await expect(page.getByRole('tree')).toBeVisible();
		await expect(page.getByText('3.9 mm/s', { exact: true }).last()).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('tree-workspace-dock-light-standard-1440x900.png');
	});

	test('tree workspace dock tree floated light-standard 1440x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await page.setViewportSize({ width: 1440, height: 900 });
		await page.goto(PICKED);
		await expect(page.getByRole('tree')).toBeVisible();
		await page.getByRole('button', { name: 'ツリーを切り離す', exact: true }).click();
		await expect(page.getByRole('dialog', { name: '対象のツリー', exact: true })).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('tree-workspace-dock-floated-light-standard-1440x900.png');
	});

	test('tree workspace dock narrow light-standard 800x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await page.setViewportSize({ width: 800, height: 900 });
		await page.goto(PICKED);
		await expect(page.getByRole('tab', { name: '一覧', exact: true })).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('tree-workspace-dock-narrow-light-standard-800x900.png');
	});
});
// [scaffold:tree-dock] end

// Touch density (#624): the only full-page shot with density 'touch'.
test.describe('touch density', () => {
	test('dashboard touch light-standard 1440x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await primeDensity(page, 'touch');
		await page.goto('/dashboard');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(page.locator('html')).toHaveAttribute('data-banto-density', 'touch');
		await expect(page.locator('svg').first()).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('dashboard-touch-light-standard-1440x900.png', {
			fullPage: true
		});
	});
});

// Dock layout (nav-launcher-plan.md §7.3): the diagonal at the baseline
// viewport plus the <=900px tab bar, and one shot per other edge (D4, one
// combo each). Primed like the kiosk shell, so every other test here keeps
// the default sidebar.
const LAUNCHER_SHOTS: {
	combo: ThemeCombo;
	viewport: { width: number; height: number };
	position: LauncherPosition;
}[] = [
	{ combo: DIAGONAL_MATRIX[0], viewport: { width: 1440, height: 900 }, position: 'bottom' },
	{ combo: DIAGONAL_MATRIX[1], viewport: { width: 1440, height: 900 }, position: 'bottom' },
	{ combo: DIAGONAL_MATRIX[0], viewport: { width: 768, height: 1024 }, position: 'bottom' },
	{ combo: DIAGONAL_MATRIX[0], viewport: { width: 1440, height: 900 }, position: 'left' },
	{ combo: DIAGONAL_MATRIX[1], viewport: { width: 1440, height: 900 }, position: 'right' },
	{ combo: DIAGONAL_MATRIX[1], viewport: { width: 1440, height: 900 }, position: 'top' }
];

test.describe('dock layout', () => {
	for (const { combo, viewport, position } of LAUNCHER_SHOTS) {
		const size = `${viewport.width}x${viewport.height}`;
		// The bottom bar keeps its original names (existing baselines).
		const side = position === 'bottom' ? '' : `${position}-`;
		test(`dashboard launcher ${side}${comboLabel(combo)} ${size}`, async ({ page }) => {
			await page.setViewportSize(viewport);
			await primeThemeAndAuth(page, combo);
			await primeLauncher(page, position);
			await page.goto('/dashboard');
			await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await expect(page.locator('svg').first()).toBeVisible();
			await expect(page.locator('.launcher')).toBeVisible();
			// Viewport shot scrolled to the end, not fullPage: a full-page capture
			// draws the fixed bar at the first viewport's bottom - mid-page - so it
			// would show neither where the dock sits nor that the page's last
			// content clears it (the shell's bottom reserve, plan §4.1).
			// The charts lay out after first paint (the page is one viewport tall
			// until then), so settle first, scroll, and wait until it really moved.
			// A top bar keeps the page start instead: that is where the shell's
			// top reserve shows (the content starts below the bar).
			await page.waitForTimeout(SETTLE_MS);
			if (position !== 'top') {
				await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
				// [scaffold:charts] begin
				// Without the charts the page fits the viewport and has nowhere to scroll.
				await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
				// [scaffold:charts] end
				await page.waitForTimeout(SETTLE_MS);
			}
			await expect(page).toHaveScreenshot(
				`dashboard-launcher-${side}${comboLabel(combo)}-${size}.png`
			);
		});
	}
});

// Menu bar layout (nav-menubar-plan.md §7.3): the diagonal at the baseline
// viewport, plus a narrower one where part of the main nav moves into
// "その他". Primed like the dock, so every other test here keeps the default
// sidebar. The dropdowns stay closed (an open popover's place depends on font
// metrics; the behaviour is covered by menubar.spec.ts).
const MENUBAR_SHOTS: { combo: ThemeCombo; viewport: { width: number; height: number } }[] = [
	{ combo: DIAGONAL_MATRIX[0], viewport: { width: 1440, height: 900 } },
	{ combo: DIAGONAL_MATRIX[1], viewport: { width: 1440, height: 900 } },
	{ combo: DIAGONAL_MATRIX[0], viewport: { width: 1024, height: 768 } }
];

test.describe('menu bar layout', () => {
	for (const { combo, viewport } of MENUBAR_SHOTS) {
		const size = `${viewport.width}x${viewport.height}`;
		test(`dashboard menubar ${comboLabel(combo)} ${size}`, async ({ page }) => {
			await page.setViewportSize(viewport);
			await primeThemeAndAuth(page, combo);
			await primeMenubar(page);
			await page.goto('/dashboard');
			await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await expect(page.locator('svg').first()).toBeVisible();
			const nav = page.getByRole('navigation', { name: '主要ナビゲーション' });
			await expect(nav.getByRole('link', { name: 'ダッシュボード' })).toBeVisible();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(`dashboard-menubar-${comboLabel(combo)}-${size}.png`);
		});
	}
});

interface DiagonalPage {
	name: string;
	path: string;
	heading: string;
}

// Plan Phase 0's thinning rule: everything except login/dashboard only
// shoots the diagonal (light/standard, dark/glass) at the one baseline
// viewport (1440x900).
const DIAGONAL_PAGES: DiagonalPage[] = [
	{ name: 'items', path: '/items', heading: '商品' },
	{ name: 'users', path: '/users', heading: 'ユーザー管理' },
	// settings-routes step 2 (choiapp-feedback-2026-09 §3.2): each category
	// is now its own route, so no single settings screenshot shows all of
	// them anymore - `/settings` (lands on appearance) plus one more
	// category per visibility tier (account: always visible; connectivity:
	// admin-only, but visible in this demo-mode admin session too).
	{ name: 'settings', path: '/settings', heading: '設定' },
	{ name: 'settings-account', path: '/settings/account', heading: '設定' },
	{ name: 'settings-connectivity', path: '/settings/connectivity', heading: '設定' },
	// [scaffold:charts] begin
	// Chart types that are not on the dashboard (demo-only route, same rule as ui-demo).
	{ name: 'chart-gallery', path: '/chart-gallery', heading: 'チャート見本' },
	// [scaffold:charts] end
	// @banto/ui catalog page (Issue #220 / ADR-0018 §6). Reached by URL: its
	// sidebar entry is demo-build-only (`demoOnly`), and this suite builds
	// without VITE_BANTO_DEMO, so the shared sidebar baselines stay unchanged.
	{ name: 'ui-demo', path: '/ui-demo', heading: 'UI 部品の見本' }
];

test.describe('diagonal pages', () => {
	for (const combo of DIAGONAL_MATRIX) {
		for (const p of DIAGONAL_PAGES) {
			test(`${p.name} ${comboLabel(combo)} 1440x900`, async ({ page }) => {
				await primeThemeAndAuth(page, combo);
				await page.goto(p.path);
				await expect(page.getByRole('heading', { name: p.heading })).toBeVisible();
				// [scaffold:charts] begin
				// Chart-heavy page: wait for a drawn chart, not just the heading.
				if (p.name === 'chart-gallery') await expect(page.locator('svg').first()).toBeVisible();
				// [scaffold:charts] end
				await page.waitForTimeout(SETTLE_MS);
				await expect(page).toHaveScreenshot(`${p.name}-${comboLabel(combo)}-1440x900.png`, {
					fullPage: true
				});
			});
		}
	}
});
// [scaffold:commandPalette] begin
test.describe('command palette', () => {
	for (const combo of DIAGONAL_MATRIX) {
		test(`command-palette ${comboLabel(combo)} 1440x900`, async ({ page }) => {
			await primeThemeAndAuth(page, combo);
			await page.goto('/dashboard');
			await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await page.keyboard.press('Control+K');
			await expect(page.getByRole('dialog', { name: 'コマンドパレット' })).toBeVisible();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(`command-palette-${comboLabel(combo)}-1440x900.png`, {
				fullPage: true
			});
		});
	}
});
// [scaffold:commandPalette] end

// #1362: the bulk edit dialog over the items list (two rows selected, the stock
// field chosen and filled). Viewport shot: the dialog is a fixed layer.
test.describe('items bulk edit dialog', () => {
	for (const { combo, viewport } of [
		{ combo: DIAGONAL_MATRIX[0], viewport: { width: 1440, height: 900 } },
		{ combo: DIAGONAL_MATRIX[1], viewport: { width: 1440, height: 900 } },
		{ combo: DIAGONAL_MATRIX[0], viewport: { width: 320, height: 640 } }
	]) {
		const size = `${viewport.width}x${viewport.height}`;
		test(`items-bulk-edit-dialog ${comboLabel(combo)} ${size}`, async ({ page }) => {
			await primeThemeAndAuth(page, combo);
			await page.goto('/items');
			const rows = page.getByRole('checkbox', { name: /を選択$/ });
			await rows.nth(0).check();
			await rows.nth(1).check();
			await page.getByRole('button', { name: 'まとめて編集' }).click();
			const dialog = page.getByRole('dialog', { name: 'まとめて編集' });
			await dialog.getByRole('checkbox', { name: '在庫' }).check();
			await dialog.getByRole('spinbutton', { name: '在庫' }).fill('5');
			await page.setViewportSize(viewport);
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(
				`items-bulk-edit-dialog-${comboLabel(combo)}-${size}.png`
			);
		});
	}
});

// @banto/ui DateInput with its calendar open (date-time-pickers §6, PR-1). The
// clock is pinned so the "today" ring (aria-current) is the same on every
// run; the selected day (the sample's fixed value) is a different day, so both
// states show. Viewport shot (not fullPage): the popover is in the top layer
// beside the field, and the closed card is already in the ui-demo baseline.
test.describe('date picker', () => {
	for (const combo of DIAGONAL_MATRIX) {
		test(`ui-demo-date-picker ${comboLabel(combo)} 1440x900`, async ({ page }) => {
			await page.clock.setFixedTime(new Date('2026-11-10T10:00:00'));
			await primeThemeAndAuth(page, combo);
			await page.goto('/ui-demo');
			await expect(page.getByRole('heading', { name: 'UI 部品の見本' })).toBeVisible();
			const opener = page.getByRole('button', { name: '日付を変更、2026年11月7日土曜日' });
			await opener.scrollIntoViewIfNeeded();
			await page.waitForTimeout(SETTLE_MS);
			await opener.click();
			await expect(page.getByRole('dialog', { name: '日付の選択' })).toBeVisible();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(`ui-demo-date-picker-${comboLabel(combo)}-1440x900.png`);
		});

		// The month and year views (#908), reached from the keyboard so no pointer
		// hovers a cell: Shift+Tab from the day goes back over the next-year and
		// next-month buttons to the heading's month button.
		test(`ui-demo-date-picker-views ${comboLabel(combo)} 1440x900`, async ({ page }) => {
			await page.clock.setFixedTime(new Date('2026-11-10T10:00:00'));
			await primeThemeAndAuth(page, combo);
			await page.goto('/ui-demo');
			await expect(page.getByRole('heading', { name: 'UI 部品の見本' })).toBeVisible();
			const opener = page.getByRole('button', { name: '日付を変更、2026年11月7日土曜日' });
			await opener.scrollIntoViewIfNeeded();
			await page.waitForTimeout(SETTLE_MS);
			await opener.click();
			const dialog = page.getByRole('dialog', { name: '日付の選択' });
			await expect(dialog).toBeVisible();
			await page.keyboard.press('Shift+Tab');
			await page.keyboard.press('Shift+Tab');
			await page.keyboard.press('Shift+Tab');
			await expect(dialog.getByRole('button', { name: '2026年11月' })).toBeFocused();
			await page.keyboard.press('Enter');
			await expect(dialog.getByRole('gridcell', { name: '2026年11月' })).toBeFocused();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(
				`ui-demo-date-picker-months-${comboLabel(combo)}-1440x900.png`
			);
			await page.keyboard.press('Shift+Tab');
			await page.keyboard.press('Shift+Tab');
			await expect(dialog.getByRole('button', { name: '2026年' })).toBeFocused();
			await page.keyboard.press('Enter');
			await expect(dialog.getByRole('gridcell', { name: '2026年' })).toBeFocused();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(
				`ui-demo-date-picker-years-${comboLabel(combo)}-1440x900.png`
			);
		});
	}
});

// @banto/ui TimeInput with its list open (date-time-pickers §6, PR-2): the
// sample's fixed value (09:30) is the active option, centred in the list.
// Opened from the keyboard so no pointer hovers an option. Viewport shot, like
// the date picker above.
test.describe('time picker', () => {
	for (const combo of DIAGONAL_MATRIX) {
		test(`ui-demo-time-picker ${comboLabel(combo)} 1440x900`, async ({ page }) => {
			await primeThemeAndAuth(page, combo);
			await page.goto('/ui-demo');
			await expect(page.getByRole('heading', { name: 'UI 部品の見本' })).toBeVisible();
			const input = page.getByRole('combobox', { name: '開始時刻' });
			await input.scrollIntoViewIfNeeded();
			await page.waitForTimeout(SETTLE_MS);
			await input.focus();
			await page.keyboard.press('ArrowDown');
			await expect(page.getByRole('listbox', { name: '時刻の一覧' })).toBeVisible();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(`ui-demo-time-picker-${comboLabel(combo)}-1440x900.png`);
		});
	}
});

// @banto/ui DateTimeInput with its dialog open (date-time-pickers §6, PR-5): the
// calendar and the time list side by side, on the sample's fixed value
// (2026-11-07 09:30, the active time centred in the list). The clock is pinned
// like the date picker's. Viewport shot, like the pickers above.
test.describe('date-time picker', () => {
	for (const combo of DIAGONAL_MATRIX) {
		test(`ui-demo-datetime-picker ${comboLabel(combo)} 1440x900`, async ({ page }) => {
			await page.clock.setFixedTime(new Date('2026-11-10T10:00:00'));
			await primeThemeAndAuth(page, combo);
			await page.goto('/ui-demo');
			await expect(page.getByRole('heading', { name: 'UI 部品の見本' })).toBeVisible();
			const opener = page.getByRole('button', {
				name: '日時を変更、2026年11月7日土曜日 09:30'
			});
			await opener.scrollIntoViewIfNeeded();
			await page.waitForTimeout(SETTLE_MS);
			await opener.click();
			await expect(page.getByRole('dialog', { name: '日時の選択' })).toBeVisible();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(
				`ui-demo-datetime-picker-${comboLabel(combo)}-1440x900.png`
			);
		});
	}
});

// @banto/ui DateRangePicker (Issue #910): the extended calendar - two months
// side by side, the sample's range crossing the month end - open, then with a
// start picked and the end previewed from the keyboard (so no pointer hovers
// a cell). Clock pinned for the "today" ring, as the date picker above.
test.describe('extended calendar', () => {
	for (const combo of DIAGONAL_MATRIX) {
		test(`ui-demo-date-range-picker ${comboLabel(combo)} 1440x900`, async ({ page }) => {
			await page.clock.setFixedTime(new Date('2026-11-10T10:00:00'));
			await primeThemeAndAuth(page, combo);
			await page.goto('/ui-demo');
			await expect(page.getByRole('heading', { name: 'UI 部品の見本' })).toBeVisible();
			const opener = page.getByRole('button', {
				name: '期間を変更、2026年11月28日土曜日～2026年12月3日木曜日'
			});
			await opener.scrollIntoViewIfNeeded();
			await page.waitForTimeout(SETTLE_MS);
			await opener.click();
			const dialog = page.getByRole('dialog', { name: '期間の選択' });
			await expect(dialog).toBeVisible();
			await expect(dialog.getByRole('gridcell', { name: '2026年11月28日土曜日' })).toBeFocused();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(
				`ui-demo-date-range-picker-${comboLabel(combo)}-1440x900.png`
			);
			await page.keyboard.press('Enter');
			await page.keyboard.press('ArrowDown');
			await expect(dialog.getByRole('gridcell', { name: '2026年12月5日土曜日' })).toBeFocused();
			await page.waitForTimeout(SETTLE_MS);
			await expect(page).toHaveScreenshot(
				`ui-demo-date-range-picker-preview-${comboLabel(combo)}-1440x900.png`
			);
		});
	}
});

// BantoGrid `rowTone` (#1069): the ui-demo shipments grid with its rows painted
// by state (`?rowTone=1`; without the query the page is the plain ui-demo
// baseline). One shot holds every overlap: a selected toned row (the selection
// ground, the tone as a band on the checkbox cell), a toned row at rest with
// the active cell on it, a hovered toned row, and - the grid is scrolled
// sideways at this width - the pinned checkbox / code cells keeping each row's
// ground while the other cells pass under them. The card only, so the other
// ui-demo cards do not move this baseline.
test.describe('grid row tone', () => {
	for (const combo of DIAGONAL_MATRIX) {
		test(`ui-demo-grid-row-tone ${comboLabel(combo)} 800x900`, async ({ page }) => {
			await page.setViewportSize({ width: 800, height: 900 });
			await primeThemeAndAuth(page, combo);
			await page.goto('/ui-demo?rowTone=1');
			await expect(page.getByRole('heading', { name: 'UI 部品の見本' })).toBeVisible();
			const card = page.getByTestId('ui-demo-grid-date');
			const grid = card.getByRole('grid');
			// The sample's frame fits the header and three rows; the bulk bar and the
			// sideways scrollbar of this scene need more, or the first row scrolls away.
			await card.evaluate((el: HTMLElement) => {
				el.style.height = '16rem';
			});
			await grid.scrollIntoViewIfNeeded();
			const row = (index: number) => grid.locator(`.row:has([data-cell-row="${index}"])`);
			await expect(row(0)).toHaveAttribute('data-row-tone', 'success');
			await expect(row(1)).toHaveAttribute('data-row-tone', 'danger');
			await expect(row(2)).toHaveAttribute('data-row-tone', 'warning');

			// selected + toned
			await row(0).getByRole('checkbox').click();
			await expect(row(0)).toHaveClass(/selected/);
			// sideways, so the unpinned cells are under the pinned ones
			await grid.evaluate((el) => {
				el.scrollLeft = 60;
			});
			await expect(grid).toHaveClass(/scrolled-x/);
			// the active cell on a toned row at rest (a display-only cell: no editor opens)
			const active = grid.locator('[data-cell-row="1"][data-cell-field="state"]');
			await active.click();
			await expect(active).toHaveClass(/active/);
			// hover on another toned row
			await grid.locator('[data-cell-row="2"][data-cell-field="state"]').hover();
			await page.waitForTimeout(SETTLE_MS);
			await expect(card).toHaveScreenshot(`ui-demo-grid-row-tone-${comboLabel(combo)}-800x900.png`);
		});
	}
});

// ---- control-room (asset boundary: everything from here to the end of the file belongs to control-room) ----
// control-room preset (Issue #1000). Five shots, each for something no other
// one shows:
// - the theme lab's preview as Control Room with the default corners (B /
//   round): every part the preset restyles in one picture - buttons, badges,
//   inputs, the segmented control, tabs, the title plates (cards and the
//   public class), the state lamps, the grid with row tones, toasts, charts;
// - the same preview with A / sharp corners (only the three radius tokens
//   differ, so this one catches a part that stopped following them);
// - the lab's modal open (frame, glow and title plate of the overlay, which
//   is not in the preview's flow);
// - the whole app as control-room on the dashboard, with the sidebar (the
//   shell's header line, PageHeader, cards and charts on the navy page);
// - the same with the dock, at the page end (the selected dock item).
// The lab shots keep the shell on light / standard and shoot the preview
// element only, so the lab's own knobs and the shell do not move them. The
// shell shots prime `light`: control-room is dark whatever the theme says.

/** Tall enough for the whole lab page: an element shot that has to scroll would put the shell's sticky header over the top of the preview. */
const LAB_VIEWPORT = { width: 1440, height: 2000 };

/** Opens /theme-lab (light / standard shell) and switches the preview to Control Room. */
async function openLabAsControlRoom(page: Page): Promise<Locator> {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(preview).toBeVisible();
	// A click before hydration is lost: repeat until the preview takes the preset.
	await expect(async () => {
		await page.getByText('コントロールルーム', { exact: true }).click({ timeout: 2_000 });
		await expect(preview).toHaveAttribute('data-banto-preset', 'control-room', { timeout: 2_000 });
	}).toPass({ timeout: 30_000 });
	// the shell keeps its own preset
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'standard');
	// the sample charts and the four sticky toasts are drawn
	await expect(preview.locator('svg').first()).toBeVisible();
	await expect(preview.locator('.toast-stage .toast')).toHaveCount(4);
	return preview;
}

/** The element fits the viewport below the shell's header, so its shot needs no scrolling. */
async function expectWholeInViewport(target: Locator): Promise<void> {
	const fits = await target.evaluate((el) => {
		const box = el.getBoundingClientRect();
		const header = document.querySelector('header')?.getBoundingClientRect().bottom ?? 0;
		return window.scrollY === 0 && box.top >= header && box.bottom <= window.innerHeight;
	});
	expect(fits).toBe(true);
}

test.describe('control-room: theme lab preview', () => {
	test('theme-lab control-room round 1440x2000', async ({ page }) => {
		await page.setViewportSize(LAB_VIEWPORT);
		const preview = await openLabAsControlRoom(page);
		await expectWholeInViewport(preview);
		await page.waitForTimeout(SETTLE_MS);
		await expect(preview).toHaveScreenshot('theme-lab-control-room-round-1440x2000.png');
	});

	test('theme-lab control-room sharp 1440x2000', async ({ page }) => {
		await page.setViewportSize(LAB_VIEWPORT);
		const preview = await openLabAsControlRoom(page);
		await expectWholeInViewport(preview);
		await page.getByText('A シャープ', { exact: true }).click();
		await expect
			.poll(() =>
				preview.evaluate((el) => getComputedStyle(el).getPropertyValue('--banto-radius-lg').trim())
			)
			.toBe('0px');
		await page.waitForTimeout(SETTLE_MS);
		await expect(preview).toHaveScreenshot('theme-lab-control-room-sharp-1440x2000.png');
	});

	test('theme-lab control-room modal 1440x900', async ({ page }) => {
		await openLabAsControlRoom(page);
		await page.getByTestId('theme-lab-modal-open').click();
		const dialog = page.getByRole('dialog', { name: '表示設定' });
		await expect(dialog).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		// The dialog only: what is behind the scrim is the page at whatever scroll
		// offset the click left it, and the first two shots already cover it.
		await expect(dialog).toHaveScreenshot('theme-lab-control-room-modal-1440x900.png');
	});
});

test.describe('control-room: whole app', () => {
	test('dashboard control-room 1440x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'control-room' });
		await page.goto('/dashboard');
		await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'control-room');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(page.locator('svg').first()).toBeVisible();
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('dashboard-control-room-1440x900.png', { fullPage: true });
	});

	test('dashboard launcher control-room 1440x900', async ({ page }) => {
		await primeThemeAndAuth(page, { theme: 'light', preset: 'control-room' });
		await primeLauncher(page);
		await page.goto('/dashboard');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(page.locator('svg').first()).toBeVisible();
		await expect(page.locator('.launcher')).toBeVisible();
		// Viewport shot at the page end, as visual.spec.ts's dock shots: a full-page
		// capture would draw the fixed bar mid-page.
		await page.waitForTimeout(SETTLE_MS);
		await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
		await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
		await page.waitForTimeout(SETTLE_MS);
		await expect(page).toHaveScreenshot('dashboard-launcher-control-room-1440x900.png');
	});
});
// ---- end control-room ----
