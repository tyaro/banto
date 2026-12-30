/**
 * Phase 0 / §7.1 axe-core accessibility scan (visual-refresh-plan.md §7.1,
 * visual-refresh-design.md §12.2). Same `visual` project (vite preview,
 * browser demo mode) and theme-priming helpers as visual.spec.ts, but
 * asserting on `axe-core` violations instead of pixels.
 *
 * Scope: the screens in `PAGES` (dashboard, items, users, audit log, every
 * settings category, ...) and login, each scanned once per the
 * diagonal matrix (light/standard, dark/glass) - contrast is theme-
 * dependent, so both ends of the matrix must be checked; wcag2a/wcag2aa
 * violations that are NOT contrast (roles, labels, ...) are theme-
 * independent but cheap enough to just re-check anyway rather than special
 * -case them.
 */
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import {
	DIAGONAL_MATRIX,
	comboLabel,
	primeLauncher,
	primeMenubar,
	primeTheme,
	primeThemeAndAuth
} from './theme';
import { serveStubbedDesktop, serveStubbedServer } from './a11y-fixtures';
import { tauriUrl } from '../tests/tauri-settings-fixture';

interface ScannedPage {
	name: string;
	path: string;
	heading: string;
	/** Where `path` redirects to, when it does (the URL the scan must end up on). */
	landsOn?: string;
	/** Protected (app) route vs. the public login screen. */
	authed: boolean;
	/** Not openable in the browser demo: run as a stubbed server's LAN browser / the desktop app. */
	runAs?: 'server' | 'desktop';
	/** The screen's own content has arrived (rows, values) - the heading alone does not say so. */
	ready?: (page: Page) => Promise<void>;
}

const PAGES: ScannedPage[] = [
	{ name: 'dashboard', path: '/dashboard', heading: 'ダッシュボード', authed: true },
	{ name: 'items', path: '/items', heading: '商品', authed: true },
	// [scaffold:charts] begin
	{ name: 'chart-gallery', path: '/chart-gallery', heading: 'チャート見本', authed: true },
	{
		name: 'chart-marks',
		path: '/chart-gallery/marks',
		heading: '印を選べるチャート',
		authed: true
	},
	// [scaffold:charts] end
	// settings-routes step 2 (choiapp-feedback-2026-09 §3.2): categories are
	// now separate routes, so axe scans each one individually instead of
	// relying on a single page showing everything at once.
	{
		name: 'settings',
		path: '/settings',
		landsOn: '/settings/appearance',
		heading: '設定',
		authed: true
	},
	{ name: 'settings-account', path: '/settings/account', heading: '設定', authed: true },
	{ name: 'settings-connectivity', path: '/settings/connectivity', heading: '設定', authed: true },
	// [scaffold:line-items] begin
	// #1360: the quote's detail - the form with the line table (inputs, row buttons).
	{
		name: 'quote-detail',
		path: '/quotes/1',
		heading: '見積を編集',
		authed: true,
		ready: (page) => expect(page.getByLabel('1 行目の品名', { exact: true })).toHaveValue(/.+/)
	},
	// [scaffold:line-items] end
	{ name: 'login', path: '/login', heading: 'Banto', authed: false },
	// Issue #1343
	{
		name: 'users',
		path: '/users',
		heading: 'ユーザー管理',
		authed: true,
		ready: (page) => expect(page.getByRole('gridcell', { name: 'sato', exact: true })).toBeVisible()
	},
	{
		name: 'audit-log',
		path: '/audit-log',
		heading: '監査ログ',
		authed: true,
		ready: async (page) => {
			await expect(page.getByTestId('audit-count-note')).toContainText('件の記録があります');
			await expect(page.getByRole('gridcell').first()).toBeVisible();
		}
	},
	// #1347: the folded notes, opened.
	{
		name: 'audit-log-notes-open',
		path: '/audit-log',
		heading: '監査ログ',
		authed: true,
		ready: async (page) => {
			await expect(page.getByRole('gridcell').first()).toBeVisible();
			await page.locator('summary', { hasText: '詳しく' }).click();
			await expect(page.getByText('新しい記録は「再読み込み」で取り込みます。')).toBeVisible();
		}
	},
	// [scaffold:trash-screen] begin
	{
		name: 'trash',
		path: '/trash',
		heading: 'ごみ箱',
		authed: false,
		runAs: 'server',
		ready: async (page) => {
			await expect(page.getByTestId('trash-count')).toHaveText('1件');
			await expect(page.getByRole('gridcell', { name: '消した商品', exact: true })).toBeVisible();
			// With a row selected, so the buttons are scanned too.
			await page.getByRole('row').filter({ hasText: '消した商品' }).getByRole('checkbox').click();
			await expect(page.getByRole('button', { name: '完全に消す', exact: true })).toBeVisible();
		}
	},
	// [scaffold:trash-screen] end
	// [scaffold:tree] begin
	{
		name: 'tree',
		path: '/tree',
		heading: 'ツリービュー',
		authed: true,
		ready: (page) => expect(page.getByRole('treeitem').first()).toBeVisible()
	},
	// [scaffold:tree] end
	{
		name: 'settings-appearance',
		path: '/settings/appearance',
		heading: '設定',
		authed: true,
		ready: (page) => expect(page.locator('input[name="theme-preset"]:checked')).toHaveCount(1)
	},
	{
		name: 'settings-data',
		path: '/settings/data',
		heading: '設定',
		authed: false,
		runAs: 'server',
		ready: async (page) => {
			await expect(page.getByLabel('保持日数')).toHaveValue('90');
			await expect(page.getByText('banto-20261216-000000.sqlite3')).toBeVisible();
		}
	},
	{
		name: 'settings-security',
		path: '/settings/security',
		heading: '設定',
		authed: false,
		runAs: 'desktop',
		ready: (page) => expect(page.getByRole('switch').first()).toBeEnabled()
	},
	{
		name: 'message-overrides',
		path: '/message-overrides',
		heading: '画面の文言',
		authed: false,
		runAs: 'server',
		ready: async (page) => {
			// The list is loaded: the one stored change is counted, and rows are drawn.
			await expect(page.getByRole('radio', { name: '変更あり（1）' })).toBeVisible();
			await expect(page.getByRole('gridcell').first()).toBeVisible();
		}
	},
	{
		name: 'message-languages',
		path: '/message-overrides/languages',
		heading: '表示言語の管理',
		authed: false,
		runAs: 'server',
		ready: (page) => expect(page.getByTestId('language-fr')).toBeVisible()
	}
];

/** Readable failure message: rule id + impact + affected node selectors, so a CI failure is actionable without opening the HTML report. */
function formatViolations(violations: import('axe-core').Result[]): string {
	return violations
		.map((v) => {
			const nodes = v.nodes.map((n) => `    - ${n.target.join(' ')}`).join('\n');
			return `[${v.impact ?? 'n/a'}] ${v.id}: ${v.help}\n${nodes}`;
		})
		.join('\n\n');
}

async function gotoScanned(page: Page, target: ScannedPage): Promise<void> {
	await page.goto(target.runAs === 'desktop' ? tauriUrl(target.path) : target.path);
	await expect(page.getByRole('heading', { name: target.heading })).toBeVisible();
	// A redirect to another screen with the same heading (settings) must not pass for the target.
	await expect(page).toHaveURL((url) => url.pathname === (target.landsOn ?? target.path));
	// [scaffold:charts] begin
	// Chart-heavy pages (dashboard) render async off the seeded dataset -
	// same rationale as visual.spec.ts: wait for a concrete element, not a
	// network signal.
	if (
		target.name === 'dashboard' ||
		target.name === 'chart-gallery' ||
		target.name === 'chart-marks'
	) {
		await expect(page.locator('svg').first()).toBeVisible();
	}
	// [scaffold:charts] end
	await target.ready?.(page);
}

for (const combo of DIAGONAL_MATRIX) {
	test.describe(`a11y ${comboLabel(combo)}`, () => {
		for (const target of PAGES) {
			test(`${target.name} has no wcag2a/wcag2aa violations`, async ({ page, baseURL }) => {
				if (target.authed) {
					await primeThemeAndAuth(page, combo);
				} else {
					await primeTheme(page, combo);
				}
				if (target.runAs === 'server') await serveStubbedServer(page);
				if (target.runAs === 'desktop') await serveStubbedDesktop(page, baseURL);
				await gotoScanned(page, target);

				const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();

				expect(results.violations, formatViolations(results.violations)).toEqual([]);
			});
		}
	});
}

// #716 W2 (downstream-requests-2026-11-plan §4.13.7 a): the dashboard above is the ONE dock of
// widgets; on a narrow page (and in a copy scaffolded without the dock) the same widgets are
// stacked in one column instead. Both combos: the cards have their own surface and headings.
for (const combo of DIAGONAL_MATRIX) {
	test(`a11y ${comboLabel(combo)} dashboard stacked in one column has no wcag2a/wcag2aa violations`, async ({
		page
	}) => {
		await page.setViewportSize({ width: 375, height: 812 });
		await primeThemeAndAuth(page, combo);
		await gotoScanned(page, PAGES[0]);
		await expect(page.locator('[data-dashboard-stack] section').first()).toBeVisible();

		const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();

		expect(results.violations, formatViolations(results.violations)).toEqual([]);
	});
}

// Dock layout (nav-launcher-plan.md §4.8/§7.3): the shell's other navigation.
for (const combo of DIAGONAL_MATRIX) {
	test(`a11y ${comboLabel(combo)} dashboard with the dock has no wcag2a/wcag2aa violations`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, combo);
		await primeLauncher(page);
		await gotoScanned(page, PAGES[0]);
		await expect(page.locator('.launcher')).toBeVisible();

		const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();

		expect(results.violations, formatViolations(results.violations)).toEqual([]);
	});
}
// [scaffold:charts] begin

// #882 C2: the dashboard with marks chosen - the band under the heading (chips, clear all) and
// the marks as pressed / not pressed toggles.
for (const combo of DIAGONAL_MATRIX) {
	test(`a11y ${comboLabel(combo)} dashboard with a selection has no wcag2a/wcag2aa violations`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, combo);
		await gotoScanned(page, PAGES[0]);
		// The widget is a dock pane, or a card of the stack in a copy scaffolded without the dock.
		const price = page.locator(
			':is([data-dock-drop-id="priceBuckets"], [aria-labelledby="dashboard-stack-priceBuckets"]) g.mark[role="button"]'
		);
		// A hydration-late first click is retried (#810).
		await expect(async () => {
			await price.first().dispatchEvent('click');
			await expect(price.first()).toHaveAttribute('aria-pressed', 'true', { timeout: 2_000 });
		}).toPass({ timeout: 30_000 });
		await expect(page.locator('[data-dashboard-selection] [data-selection-open]')).toBeVisible();

		const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();

		expect(results.violations, formatViolations(results.violations)).toEqual([]);
	});
}
// [scaffold:charts] end

// A vertical dock (D4): one side and one combo - the same markup as the
// bottom bar, but the tooltips, the active dot and the separator move.
test(`a11y ${comboLabel(DIAGONAL_MATRIX[1])} dashboard with a left dock has no wcag2a/wcag2aa violations`, async ({
	page
}) => {
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[1]);
	await primeLauncher(page, 'left');
	await gotoScanned(page, PAGES[0]);
	await expect(page.locator('.launcher--left')).toBeVisible();

	const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();

	expect(results.violations, formatViolations(results.violations)).toEqual([]);
});

// Menu bar layout (nav-menubar-plan.md §4.8/§7.3): the header nav closed,
// and with the admin group's dropdown open (a popover in the top layer).
for (const combo of DIAGONAL_MATRIX) {
	test(`a11y ${comboLabel(combo)} dashboard with the menu bar has no wcag2a/wcag2aa violations`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, combo);
		await primeMenubar(page);
		await gotoScanned(page, PAGES[0]);
		const mainNav = page.getByRole('navigation', { name: '主要ナビゲーション' });
		await expect(mainNav.getByRole('link', { name: 'ダッシュボード' })).toBeVisible();

		const closed = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
		expect(closed.violations, formatViolations(closed.violations)).toEqual([]);

		const adminNav = page.getByRole('navigation', { name: '管理ナビゲーション' });
		await adminNav.getByRole('button', { name: '管理' }).click();
		await expect(adminNav.getByRole('link', { name: 'ユーザー管理' })).toBeVisible();

		const open = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
		expect(open.violations, formatViolations(open.violations)).toEqual([]);
	});
}

// Issue #1343: the items list's drawer, create form and delete confirmation, and the users
// screen's create drawer (#1347). One combo each (the
// panels' surfaces and colours are tokens the screens above already scan in both).
const OVERLAYS: {
	name: string;
	combo: (typeof DIAGONAL_MATRIX)[number];
	/** The list the overlay is opened from. Default `/items`. */
	path?: string;
	open: (page: Page) => Promise<void>;
}[] = [
	{
		name: 'item detail drawer',
		combo: DIAGONAL_MATRIX[0],
		open: openItemDetail
	},
	{
		name: 'item create form',
		combo: DIAGONAL_MATRIX[1],
		// The create form is a page of its own (/items/new), reached from the list.
		open: async (page) => {
			// A hydration-late first click is retried (#810).
			await expect(async () => {
				await page.getByRole('button', { name: '新規作成', exact: true }).click();
				await expect(page).toHaveURL(/\/items\/new$/, { timeout: 2_000 });
			}).toPass({ timeout: 30_000 });
			await expect(page.getByRole('textbox', { name: '商品名' })).toBeVisible();
		}
	},
	{
		name: 'user create drawer',
		combo: DIAGONAL_MATRIX[0],
		path: '/users',
		open: async (page) => {
			await expect(async () => {
				await page.getByRole('button', { name: '新規作成', exact: true }).click();
				await expect(page.getByRole('dialog')).toBeVisible({ timeout: 2_000 });
			}).toPass({ timeout: 30_000 });
			await expect(page.getByRole('dialog').getByRole('textbox', { name: '表示名' })).toBeVisible();
		}
	},
	{
		name: 'delete confirmation',
		combo: DIAGONAL_MATRIX[1],
		open: async (page) => {
			await openItemDetail(page);
			// #1361: an item's delete can be undone, so a clean form deletes at
			// once. The confirmation comes with unsaved input.
			await page.getByRole('dialog').getByRole('textbox', { name: '商品名' }).fill('未保存の名前');
			await page.getByRole('dialog').getByRole('button', { name: '削除', exact: true }).click();
			await expect(page.getByRole('alertdialog')).toBeVisible();
		}
	},
	{
		name: 'undo toast of a delete',
		combo: DIAGONAL_MATRIX[1],
		open: async (page) => {
			await openItemDetail(page);
			await page.getByRole('dialog').getByRole('button', { name: '削除', exact: true }).click();
			await expect(page.getByRole('button', { name: '元に戻す', exact: true })).toBeVisible();
		}
	}
];

/** Row 1's detail, once the record's values are in the form. */
async function openItemDetail(page: Page): Promise<void> {
	const panel = page.getByRole('dialog');
	await expect(async () => {
		await page.getByRole('button', { name: 'ID 1 を開く', exact: true }).click();
		await expect(panel).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 30_000 });
	await expect(panel.getByRole('textbox', { name: '商品名' })).toHaveValue(/.+/);
}

for (const overlay of OVERLAYS) {
	test(`a11y ${comboLabel(overlay.combo)} ${overlay.name} has no wcag2a/wcag2aa violations`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, overlay.combo);
		await page.goto(overlay.path ?? '/items');
		await expect(page.getByRole('gridcell').first()).toBeVisible();
		await overlay.open(page);

		const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();

		expect(results.violations, formatViolations(results.violations)).toEqual([]);
	});
}
