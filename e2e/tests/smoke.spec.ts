/**
 * M18 Phase B smoke E2E (docs/roadmap.md M18, docs/history/improvements.md §4).
 *
 * Runs against a real `banto-serve --features embed-ui` (LAN/REST mode, no
 * mocked DataProvider - see playwright.config.ts's doc comment) with a
 * brand-new SQLite database whose only account is the administrator
 * `banto-serve create-admin` made before the server started (first-admin.ts;
 * there is no first-run setup screen). All scenarios share ONE browser page/session and run in
 * file order (`describe.serial` + `workers: 1`, config-wide): later
 * scenarios rely on state earlier ones created (the admin account, the
 * item, the viewer account, the audit trail, ...), the same way a person
 * clicking through the app once would. This is intentionally NOT a
 * from-scratch-state-per-test suite - keep new scenarios in this ordering
 * discipline rather than trying to make them independent.
 *
 * Deliberately scoped to a smoke pass (one scenario per screen, ~11 tests
 * total, per roadmap M18's non-scope note) - not exhaustive coverage of any
 * one feature (M14 audit log, M15 CSV, M16 command palette, M17 backups,
 * M20 attachments already have their own focused unit/integration tests
 * elsewhere).
 *
 * Flakiness: no explicit `waitForTimeout`/`sleep` in this file except one -
 * every wait is either Playwright's built-in locator auto-retry
 * (`expect(locator)...`) or a real event (`page.waitForEvent('download')`).
 * The exception is scenario 13b's "the event
 * stream sends nothing more" check, which can only be observed over a window.
 */
import {
	expect,
	test,
	type APIRequestContext,
	type BrowserContext,
	type Dialog,
	type Locator,
	type Page,
	type Request,
	type Response,
	type Route,
	type Download
} from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import fs from 'node:fs';
import { E2E_ADMIN, loginAsFirstAdmin } from '../first-admin';
import { filterButton } from '../grid-filter-button';
import {
	chooseItemsMode,
	chooseItemsMoreAction,
	expectItemsMode,
	type ItemsViewLabels
} from '../items-view-mode';
import { reloadAndReadIdentity } from '../reload-identity';
import { expectCheckOutageKeepsTheSession } from './session-check-outage';
import { installTauriStub, serveOnTauriOrigin, tauriUrl } from './tauri-settings-fixture';

// items の「表示」メニュー（読み込み方の切り替え、#553）。
const CLIENT_MODE: ItemsViewLabels = {
	trigger: '表示',
	item: '全件を読み込む（グループ化できる）'
};
const SERVER_MODE: ItemsViewLabels = {
	trigger: '表示',
	item: '少しずつ読み込む（大量データ向け）'
};

// An ordinary account. (Until v8.0.0 this was `public`, to show that an
// account sharing the viewer-public grant's fixed id is not taken for a
// synthetic session - #209. That name is reserved now, ADR-0034 §4: the
// account cannot be created. The rule itself - a session is judged by how it
// was issued, never by its name - is covered by the Rust tests.)
// The account `create-admin` made before the server started (first-admin.ts).
const ADMIN_USERNAME = E2E_ADMIN.username;
const ADMIN_PASSWORD = E2E_ADMIN.password;
const ADMIN_DISPLAY_NAME = E2E_ADMIN.displayName;

const VIEWER_USERNAME = 'e2e-viewer';
const VIEWER_PASSWORD = 'E2eViewerPass1';
const VIEWER_DISPLAY_NAME = 'E2E閲覧者';

// Timestamped so a stray leftover row from an interrupted previous run (this
// suite always starts from a fresh DB, so that shouldn't happen, but the
// name doubling as the grid-filter needle makes it worth being paranoid)
// can never collide with the row this run creates.
const ITEM_NAME = `E2Eテスト商品-${Date.now()}`;

// #757: items 4c imports and 4d deletes these (own prefix; more rows than the first 200-row block the grid loads).
const E2E_IMPORT_PREFIX = `E2E取込-${Date.now()}`;
const E2E_IMPORT_ROWS = 250;
const ITEM_PRICE = 1200;
const ITEM_PRICE_UPDATED = 1500;
const ITEM_STOCK = 10;

// Issue #215 scenario 3c: a dedicated item so its filter/sort round trip
// never touches (or is touched by) scenario 3's own item, which scenario 3
// deletes at its end.
const ROUNDTRIP_ITEM_NAME = `E2E往復テスト商品-${Date.now()}`;

// M20 attachments scenario (docs/design/attachments-plan.md §4 unit D): a
// dedicated item so uploads/deletes never touch the item scenario 3 already
// created and deleted.
const ATTACHMENT_ITEM_NAME = `E2E添付テスト商品-${Date.now()}`;
const PNG_FILE_NAME = 'attachment-test.png';
const PNG_FILE_NAME_2 = 'attachment-test-2.png';
const TXT_FILE_NAME = 'attachment-note.txt';

// Smallest possible valid PNG (1x1, black pixel) inlined as base64 rather
// than a committed binary fixture (spec's unit D guidance: prefer
// `setInputFiles({ name, mimeType, buffer })` over adding a binary to the
// repo) - real bytes so the server's `image::guess_format`/thumbnail
// pipeline (banto-attachments) actually exercises its real decode path,
// not a fake MIME label.
const MIN_PNG_BASE64 =
	'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=';

/**
 * The dashboard's View menu (#663 ①-C). With the default sidebar layout it is
 * the 「表示」 button in the page header (the menu bar would carry it instead).
 */
function dashboardViewMenu(page: Page): { open: () => Promise<Locator> } {
	const button = page.getByRole('main').getByRole('button', { name: '表示', exact: true });
	const menu = page.getByRole('menu', { name: '表示' });
	return {
		async open() {
			await button.click();
			await expect(menu).toBeVisible();
			return menu;
		}
	};
}

/** Puts the dashboard's dock back to the default layout from the View menu. */
async function resetDashboardLayout(page: Page): Promise<void> {
	const menu = await dashboardViewMenu(page).open();
	await menu.getByRole('menuitem', { name: 'レイアウトを既定に戻す' }).click();
	await expect(menu).toHaveCount(0);
}

/** Toggles one panel's checkbox in the dashboard's View menu, then closes the menu. */
async function toggleDashboardPanel(page: Page, name: string): Promise<void> {
	const menu = await dashboardViewMenu(page).open();
	await menu.getByRole('menuitemcheckbox', { name, exact: true }).click();
	// A checkbox keeps the menu open (ui Menu); Escape closes it.
	await expect(menu).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(menu).toHaveCount(0);
}

/**
 * The dashboard's dock docks the memo in its default arrangement (#716 W2). The scenarios below
 * that start from a FLOATING memo float it first: the last item of its "panel actions" menu.
 */
async function floatDashboardMemo(page: Page): Promise<void> {
	const host = page.locator('.dock-wrapper [data-dock-host]');
	await host.getByRole('button', { name: 'メモのパネルの操作', exact: true }).click();
	await page
		.getByRole('menu', { name: 'メモのパネルの操作', exact: true })
		.getByRole('menuitem', { name: '浮かせる', exact: true })
		.click();
	await expect(page.getByRole('dialog', { name: 'メモ' })).toBeVisible();
}

/**
 * The dashboard's dock is 900px high (three rows, #716 W2) - taller than what is left of the
 * suite's 1440x900 viewport. A scenario that drags across the dock makes the viewport tall enough
 * to show all of it, and puts it back when done.
 */
const DOCK_VIEWPORT = { width: 1440, height: 1300 };
const SUITE_VIEWPORT = { width: 1440, height: 900 };

/**
 * What this copy of the template is meant to have, read from the app's dependencies - NOT from
 * the page. A scenario that needs an optional package skips by this, and then asserts the DOM:
 * asking the page instead ("is there a dock?") would also skip when a regression removed the
 * dock from a copy that should have it (#884 cross review).
 */
const APP_DEPENDENCIES: Record<string, string> =
	(
		JSON.parse(
			fs.readFileSync(new URL('../../apps/admin-template/package.json', import.meta.url), 'utf8')
		) as { dependencies?: Record<string, string> }
	).dependencies ?? {};
const HAS_CHARTS = '@banto/charts' in APP_DEPENDENCIES;
const HAS_DOCK = '@banto/dock-svelte' in APP_DEPENDENCIES;
const HAS_ATTACHMENTS = '@banto/attachments' in APP_DEPENDENCIES;
const HAS_COMMENTS = '@banto/comments' in APP_DEPENDENCIES;
const HAS_REPORT = '@banto/report' in APP_DEPENDENCIES;
const HAS_PDF = '@banto/pdf-viewer-svelte' in APP_DEPENDENCIES;
// The command palette is app code, not a package: its component file says whether it is there.
const HAS_PALETTE = fs.existsSync(
	new URL('../../apps/admin-template/src/lib/components/CommandPalette.svelte', import.meta.url)
);

function minimalPngBuffer(): Buffer {
	return Buffer.from(MIN_PNG_BASE64, 'base64');
}

/** Open a filterable column's header filter and apply a "contains" filter (the default op) with `value`. Mirrors a user clicking the ▾ icon, typing, and clicking 適用 (FilterPopover.svelte). */
async function applyColumnFilter(page: Page, columnHeader: string, value: string): Promise<void> {
	const label = `${columnHeader}の絞り込み`;
	await filterButton(page, columnHeader).click();
	const dialog = page.getByRole('dialog', { name: label });
	await dialog.getByPlaceholder('値を入力').fill(value);
	await dialog.getByRole('button', { name: '適用' }).click();
}

/** Same as `applyColumnFilter` but for a number-typed column: picks `op` (FilterPopover.svelte's `<select>`, e.g. `'gte'`) before filling the numeric value. */
async function applyNumberFilter(
	page: Page,
	columnHeader: string,
	op: string,
	value: number
): Promise<void> {
	const label = `${columnHeader}の絞り込み`;
	await filterButton(page, columnHeader).click();
	const dialog = page.getByRole('dialog', { name: label });
	await dialog.getByRole('combobox').selectOption(op);
	await dialog.getByPlaceholder('値を入力').fill(String(value));
	await dialog.getByRole('button', { name: '適用' }).click();
}

/** Reopen a column's filter and clear it (クリア), leaving the grid unfiltered on that column. */
async function clearColumnFilter(page: Page, columnHeader: string): Promise<void> {
	const label = `${columnHeader}の絞り込み`;
	await filterButton(page, columnHeader).click();
	await page.getByRole('dialog', { name: label }).getByRole('button', { name: 'クリア' }).click();
}

/** A grid data row (role="row") whose rendered text contains `text` - matches both the header row and data rows structurally, so callers should pass text unique to a data row. */
/** /users: open the create panel (#1347) and return the form's own scope. */
async function openUserCreate(page: Page): Promise<Locator> {
	await page.getByRole('button', { name: '新規作成', exact: true }).click();
	const form = page.getByRole('dialog').locator('section.create');
	await expect(form).toBeVisible();
	return form;
}

function rowWithText(page: Page, text: string): Locator {
	return page.getByRole('row').filter({ hasText: text });
}

/** #591: the id of a grid data row (its ID cell), as text. */
async function rowItemId(row: Locator): Promise<string> {
	const id = (await row.locator('[data-cell-field="id"]').innerText()).trim();
	expect(id).toMatch(/^\d+$/);
	return id;
}

/**
 * What the row's open button offers: 「編集」 (a pencil) to a role that may
 * edit, 「開く」 (an eye) to one that may only read.
 */
type RowAction = '編集' | '開く';

/** #591: the row's "open" button (the first column), which opens the record in the list's drawer. */
function openButtonOf(row: Locator, id: string, action: RowAction = '編集'): Locator {
	return row.getByRole('button', { name: `ID ${id} を${action}`, exact: true });
}

/** #591: the list's detail drawer for item `id` (its title is the accessible name). */
function itemDrawer(page: Page, id: string): Locator {
	return page.getByRole('dialog', { name: `商品 ID ${id}`, exact: true });
}

/** #591: click the row's open button until the drawer shows (a click before hydration does nothing). */
async function openInDrawer(
	page: Page,
	row: Locator,
	id: string,
	action: RowAction = '編集'
): Promise<Locator> {
	const drawer = itemDrawer(page, id);
	await expect(async () => {
		if (!(await drawer.isVisible())) await openButtonOf(row, id, action).click();
		await expect(drawer).toBeVisible({ timeout: 1_000 });
	}).toPass();
	return drawer;
}

/** Opens the header's user menu and clicks "ログアウト" (Header.svelte moved logout off a bare header button into the shared Menu component - visual-refresh-design.md §8.2). */
async function logout(page: Page): Promise<void> {
	await page.getByRole('button', { name: 'ユーザーメニューを開く' }).click();
	await page.getByRole('menuitem', { name: 'ログアウト' }).click();
}

/** Issue #260 実装-3 (wiring ②): the change-of-user notice (messages/ja.json `session.ownerChanged`). */
const OWNER_CHANGED_NOTICE = '別のユーザーでログインされました';

/** Issue #214: the unsaved-changes guard's prompt (messages/ja.json `unsaved.confirmLeave`). */
const LEAVE_PROMPT = '保存していない変更があります。変更を破棄してこの画面から移動しますか？';
/** The same guard while a save is in flight (`unsaved.sendingLeave`). */
const SENDING_PROMPT =
	'送信中の操作があります。すでに送信した操作は取り消せません。保存していない入力は失われます。この画面から移動しますか？';

/**
 * Answers the unsaved-changes dialog from a queue and records every question,
 * so a test can assert both that it was asked and that NO unexpected one was.
 * With no queued answer it says "stay", which also makes an unexpected question
 * fail the following URL assertion. A browser prompt (`window.confirm`) is
 * dismissed and recorded too: in-app moves must not raise one.
 */
function trackDialogs(page: Page): {
	messages: string[];
	answer(accept: boolean): void;
	stop(): void;
} {
	const messages: string[] = [];
	const answers: boolean[] = [];
	const onDialog = (dialog: Dialog) => {
		messages.push(`browser prompt: ${dialog.message()}`);
		void dialog.dismiss();
	};
	page.on('dialog', onDialog);
	const unsaved = page
		.getByRole('alertdialog', { name: '未保存の変更', exact: true })
		.filter({ hasText: LEAVE_PROMPT });
	const sending = page
		.getByRole('alertdialog', { name: '送信の途中です', exact: true })
		.filter({ hasText: SENDING_PROMPT });
	const question = unsaved.or(sending);
	let stopped = false;
	void (async () => {
		while (!stopped && !page.isClosed()) {
			try {
				await question.waitFor({ state: 'visible', timeout: 1_000 });
				if (stopped) return;
				const leave = answers.shift() ?? false;
				const isSending = await sending.isVisible();
				const prompt = isSending ? SENDING_PROMPT : LEAVE_PROMPT;
				const label = isSending
					? leave
						? '移動する'
						: 'この画面に残る'
					: leave
						? '破棄して移動'
						: '編集に戻る';
				// "Leave" is recorded before the page goes, "stay" once the dialog is gone.
				if (leave) messages.push(prompt);
				await question.getByRole('button', { name: label, exact: true }).click();
				await question.waitFor({ state: 'hidden' });
				if (!leave) messages.push(prompt);
			} catch {
				// Nothing asked within the second (or the page is closing): look again.
			}
		}
	})();
	return {
		messages,
		answer: (accept) => answers.push(accept),
		stop: () => {
			stopped = true;
			page.off('dialog', onDialog);
		}
	};
}

/**
 * Answers the in-page confirm dialog (`@banto/ui` ConfirmDialog, Issue #556)
 * that replaced `window.confirm` for deletes and the like. The click that opens
 * it is retried (`toPass`): a click that lands before hydration does nothing.
 * `type` fills the type-to-confirm text box first (user delete).
 */
async function confirmInDialog(
	page: Page,
	trigger: Locator,
	options: { title: string; confirm: string; type?: string }
): Promise<void> {
	const dialog = page.getByRole('alertdialog', { name: options.title });
	await expect(async () => {
		if (!(await dialog.isVisible())) await trigger.click();
		await expect(dialog).toBeVisible({ timeout: 1_000 });
	}).toPass();
	if (options.type !== undefined) await dialog.getByRole('textbox').fill(options.type);
	await dialog.getByRole('button', { name: options.confirm, exact: true }).click();
	await expect(dialog).toBeHidden();
}

/**
 * Deletes the record whose form is open (the detail page or the drawer). An
 * item goes to the trash (#1361), so a form with nothing unsaved deletes at
 * once; the confirmation still opens while the page has not heard that the
 * delete can be undone, or over unsaved input - it is answered when it does.
 * `settled`: what shows that the press was taken when the form stays open (a
 * refused delete). Default: the form is gone.
 */
async function deleteOpenRecord(page: Page, settled?: Locator): Promise<void> {
	const trigger = page.locator('.form-panel').getByRole('button', { name: '削除', exact: true });
	const dialog = page.getByRole('alertdialog', { name: '削除の確認' });
	await trigger.click();
	await expect(async () => {
		if (await dialog.isVisible()) return;
		if (settled) await expect(settled).toBeVisible({ timeout: 500 });
		else await expect(trigger).toHaveCount(0, { timeout: 500 });
	}).toPass();
	if (await dialog.isVisible()) {
		await dialog.getByRole('button', { name: '削除', exact: true }).click();
		await expect(dialog).toBeHidden();
	}
}

/**
 * Drops the settings that the scenarios leave saved on the account: a serial
 * retry starts over on the same server and must start like the first run. 10
 * leaves the dark theme, 14 leaves English, and the dashboard's last layout
 * reset may be cut off by the next page load (its save is debounced).
 *
 * Runs BEFORE the scenarios, with a session of its own: a run can fail while
 * the shared page is logged out, so cleaning up after it is not reliable. A
 * failure here is reported as such instead of failing some later scenario.
 */
async function forgetSavedSettings(request: APIRequestContext): Promise<void> {
	const headers = { 'X-Banto-Client': 'banto' };
	const login = await request.post('/api/auth/login', {
		headers,
		data: { username: E2E_ADMIN.username, password: E2E_ADMIN.password }
	});
	expect(login.status(), 'login to reset the saved settings').toBe(200);
	const { token } = (await login.json()) as { token: string };
	const authorized = { ...headers, Authorization: `Bearer ${token}` };
	for (const key of ['ui.locale', 'theme.mode', 'dashboard.widgets']) {
		const reset = await request.delete(`/api/ui-settings/${key}`, { headers: authorized });
		expect(reset.status(), `reset the saved ${key}`).toBe(200);
	}
	const logout = await request.post('/api/auth/logout', { headers: authorized });
	expect(logout.ok(), 'logout after the reset').toBe(true);
}

test.describe.serial('Banto LAN/REST smoke', () => {
	let page: Page;

	test.beforeAll(async ({ browser, request }) => {
		await forgetSavedSettings(request);
		// This manually-created shared page bypasses the config's `use`
		// context options, so reduced motion must be passed here explicitly.
		// Without it, View Transitions (visual-refresh-design.md §11.1) freeze
		// the OLD page's snapshot for the crossfade after each navigation and
		// locators can pin an element from the outgoing page (e.g. getByLabel
		// substring-matching a grid filter button right after goto /items/new).
		page = await browser.newPage({ reducedMotion: 'reduce' });
	});

	test.afterAll(async () => {
		// Optional chaining: if beforeAll throws before `page` is assigned, an
		// unguarded page.close() raises a TypeError here that masks the real
		// failure cause (e.g. a missing Playwright browser).
		await page?.close();
	});

	test('1. the first visit shows the login form; the create-admin account reaches the dashboard', async () => {
		// Not logged in: a gated route leads to the login form (no setup form).
		await page.goto('/dashboard');
		await expect(page).toHaveURL(/\/login$/);
		// The route that used to create the first account is gone.
		const setup = await page.request.post('/api/auth/setup', {
			headers: { 'X-Banto-Client': 'banto' },
			data: { username: 'intruder', password: 'IntruderPass1', displayName: 'x' }
		});
		expect(setup.ok()).toBe(false);
		const status = await page.request.get('/api/auth/status', {
			headers: { 'X-Banto-Client': 'banto' }
		});
		expect(await status.json()).not.toHaveProperty('initialized');

		await loginAsFirstAdmin(page);
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		// With public viewing disabled, reload restores the ordinary account
		// from the identity endpoint.
		expect(await reloadAndReadIdentity(page)).toMatchObject({
			id: ADMIN_USERNAME,
			role: 'admin',
			kind: 'account'
		});
		await expect(page.getByRole('button', { name: 'ユーザーメニューを開く' })).toBeVisible();
	});

	test('2. logout returns to the login screen, then login restores the session', async () => {
		// #609 B-7: an admin notice is saved once and visible before login.
		await page.goto('/settings/appearance');
		await page.getByRole('textbox', { name: 'お知らせ' }).fill('本日 18 時から保守します');
		await page.getByRole('button', { name: 'お知らせを保存' }).click();
		await expect(
			page.getByText('ログイン画面のお知らせを保存しました', { exact: true })
		).toBeVisible();
		await logout(page);
		await expect(page).toHaveURL(/\/login$/);
		await expect(page.getByText('本日 18 時から保守します')).toBeVisible();
		await expect(page.locator('.login-context')).toContainText('接続先');
		await expect(page.locator('.login-context')).toContainText('バージョン');

		await page.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
		await page.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
		await page.getByRole('button', { name: 'ログイン' }).click();

		await expect(page).toHaveURL(/\/dashboard$/);
		await page.goto('/settings/appearance');
		await page.getByRole('textbox', { name: 'お知らせ' }).fill('');
		await page.getByRole('button', { name: 'お知らせを保存' }).click();
		await expect(
			page.getByText('ログイン画面のお知らせを保存しました', { exact: true })
		).toBeVisible();
	});

	test('3. items: create, appears in the grid, edit, delete', async () => {
		await page.goto('/items');
		await page.getByRole('button', { name: '新規作成' }).click();
		await expect(page).toHaveURL(/\/items\/new$/);

		await page.getByLabel('商品名').fill(ITEM_NAME);
		await page.getByLabel('価格').fill(String(ITEM_PRICE));
		await page.getByLabel('在庫').fill(String(ITEM_STOCK));
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);

		// Server-mode grid, 1,000 seeded demo rows: filter by name (unique,
		// timestamped) rather than scrolling/scanning for the new row.
		await applyColumnFilter(page, '商品名', ITEM_NAME);
		const row = rowWithText(page, ITEM_NAME);
		await expect(row).toBeVisible();

		// #591: the row's open button (the first column) opens the drawer.
		const itemId = await rowItemId(row);
		const href = `/items/${itemId}`;
		const openButton = openButtonOf(row, itemId);

		// Keyboard edit completion returns focus for the next action (#212,
		// spec §4.5). Use real server saves before continuing without a mouse.
		const grid = page.getByRole('grid');
		const priceCell = row.locator('[data-cell-field="price"]');
		const editor = grid.locator('.cell-editor');
		// Hold every list response while saving two different columns (#212,
		// PR #225 P1). A successful update must become the next edit's row
		// before refresh completes, otherwise its full payload loses a save.
		let releaseLists!: () => void;
		const listGate = new Promise<void>((resolve) => {
			releaseLists = resolve;
		});
		let heldLists = 0;
		const listUrl = /\/api\/items\/list$/;
		const pendingLists = new Set<Promise<void>>();
		await page.route(listUrl, (route) => {
			const pending = (async () => {
				if (route.request().method() !== 'POST') return route.continue();
				const response = await route.fetch();
				heldLists++;
				await listGate;
				await route.fulfill({ response });
			})();
			pendingLists.add(pending);
			return pending.finally(() => pendingLists.delete(pending));
		});
		try {
			await priceCell.dblclick();
			await editor.fill(String(ITEM_PRICE + 1));
			await page.keyboard.press('Tab');
			await expect(grid).toBeFocused();
			await expect.poll(() => heldLists).toBeGreaterThan(0);
			await page.keyboard.press('F2');
			await expect(editor).toHaveValue(String(ITEM_STOCK));
			await editor.fill(String(ITEM_STOCK + 1));
			await page.keyboard.press('Enter');
			await expect(grid).toBeFocused();
			const saved = await page.evaluate(async (url) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const response = await fetch(`/api${url}`, {
					headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
				});
				if (!response.ok) throw new Error(`get item failed: ${response.status}`);
				return response.json();
			}, href);
			expect(saved).toMatchObject({ price: ITEM_PRICE + 1, stock: ITEM_STOCK + 1 });
			// Restore through the same keyboard path, still without any list
			// response reaching the app, for the existing CRUD assertions below.
			await page.keyboard.press('F2');
			await expect(editor).toHaveValue(String(ITEM_STOCK + 1));
			await editor.fill(String(ITEM_STOCK));
			await page.keyboard.press('Shift+Tab');
			await expect(grid).toBeFocused();
			await page.keyboard.press('F2');
			await expect(editor).toHaveValue(String(ITEM_PRICE + 1));
			await editor.fill(String(ITEM_PRICE));
			await page.keyboard.press('Enter');
			await expect(grid).toBeFocused();
		} finally {
			releaseLists();
			// Finish the held replies before disabling network interception.
			while (pendingLists.size > 0) await Promise.all([...pendingLists]);
			await page.unrouteAll({ behavior: 'wait' });
		}
		await priceCell.dblclick();
		for (const price of [ITEM_PRICE + 1, ITEM_PRICE]) {
			await expect(editor).toBeFocused();
			await editor.fill(String(price));
			await page.keyboard.press('Enter');
			await expect(grid).toBeFocused();
			// The saved row is available even before the provider's refresh.
			await expect(priceCell).toHaveText(`¥${price.toLocaleString('en-US')}`);
			await page.keyboard.press('F2');
			await expect(editor).toHaveValue(String(price));
		}
		await editor.fill('9999');
		await page.keyboard.press('Escape');
		await expect(editor).toHaveCount(0);
		await expect(grid).toBeFocused();
		await page.keyboard.press('ArrowRight');
		await expect(grid.locator('.cell.active')).toHaveAttribute('data-cell-field', 'stock');
		await page.keyboard.press('F2');
		await expect(editor).toBeFocused();
		await page.keyboard.press('Tab');
		await expect(grid).toBeFocused();
		await expect(grid.locator('.cell.active')).toHaveAttribute('data-cell-field', 'updatedAt');
		await page.keyboard.press('ArrowLeft');
		await page.keyboard.press('F2');
		await expect(editor).toBeFocused();
		await page.keyboard.press('Shift+Tab');
		await expect(grid).toBeFocused();
		await expect(grid.locator('.cell.active')).toHaveAttribute('data-cell-field', 'price');

		// Non-editing Tab follows native focus order (spec §4.5, #211).
		// jsdom cannot perform default Tab navigation, so exercise both grid
		// boundaries here, with one filtered row to keep the sequence bounded.
		const createButton = page.getByRole('button', { name: '新規作成' });
		// The applied filter's chip x sits between "New" and the grid (#555 B-2).
		const chipRemove = page.getByRole('button', { name: /の絞り込みを外す$/ });
		await expect(chipRemove).toHaveCount(1);
		await row.locator('[data-cell-field="name"]').click();
		await expect(grid).toBeFocused();
		await page.keyboard.press('Home');
		await expect(grid.locator('.cell.active')).toHaveAttribute('data-cell-field', 'open');
		await page.keyboard.press('Shift+Tab');
		await expect(chipRemove).toBeFocused();
		await page.keyboard.press('Shift+Tab');
		await expect(createButton).toBeFocused();
		await page.keyboard.press('Tab');
		await expect(chipRemove).toBeFocused();
		await page.keyboard.press('Tab');
		await expect(grid).toBeFocused();
		await page.keyboard.press('End');
		await expect(grid.locator('.cell.active')).toHaveAttribute('data-cell-field', 'updatedAt');

		// #1016: the grid is three tab stops - the grid element (the body), the
		// header row (a roving tabindex; arrows / Home / End walk its controls)
		// and, while rows are selected, the bulk bar. The row's checkbox and its
		// open button are not tab stops; the non-sortable actions header is not
		// one of the header's controls. Keys bubbling from those controls must
		// not move the selected cell or trap focus either.
		// #713: items offers the bulk delete, so the grid is `selectable` - the
		// header's "select all" checkbox is the first control of the header row.
		const headerControls = await grid
			.getByRole('row')
			.first()
			.locator('[data-banto-grid-header-stop]')
			.all();
		expect(headerControls.length).toBeGreaterThan(4);
		await expect(headerControls[0]).toHaveAttribute('type', 'checkbox');
		const lastHeaderControl = headerControls.at(-1)!;
		const rowCheckbox = row.getByRole('checkbox');
		await expect(rowCheckbox).toHaveCount(1);
		await expect(grid.locator('.header-row [tabindex="0"]')).toHaveCount(1);
		await expect(rowCheckbox).toHaveAttribute('tabindex', '-32768');
		await expect(openButton).toHaveAttribute('tabindex', '-32768');
		// One Tab into the header: the control touched last (a filter was applied
		// above), not necessarily the first one. Home goes to the first.
		await page.keyboard.press('Tab');
		await expect(grid.locator('.header-row :focus')).toHaveAttribute('tabindex', '0');
		await page.keyboard.press('Home');
		await expect(headerControls[0]).toBeFocused();
		for (const control of headerControls.slice(1)) {
			await page.keyboard.press('ArrowRight');
			await expect(control).toBeFocused();
		}
		await page.keyboard.press('ArrowRight');
		await expect(lastHeaderControl).toBeFocused();
		await page.keyboard.press('Home');
		await expect(headerControls[0]).toBeFocused();
		await page.keyboard.press('ArrowLeft');
		await expect(headerControls[0]).toBeFocused();
		await page.keyboard.press('End');
		await expect(lastHeaderControl).toBeFocused();
		await expect(grid.locator('.header-row [tabindex="0"]')).toHaveCount(1);
		// One more Tab leaves the grid: nothing in the rows takes it.
		await page.keyboard.press('Tab');
		await expect(grid.locator(':focus')).toHaveCount(0);
		await expect(grid).not.toBeFocused();
		// Back: the header control touched last, the grid element, then out.
		for (const control of [lastHeaderControl, grid, chipRemove, createButton]) {
			await page.keyboard.press('Shift+Tab');
			await expect(control).toBeFocused();
		}
		await expect(grid.locator('.cell.active')).toHaveAttribute('data-cell-field', 'updatedAt');

		// Activate controls reached by Tab while an editable cell remains
		// selected: Enter must act on the focused control, not start editing.
		await row.locator('[data-cell-field="name"]').click();
		// Into the header, to the "select all" checkbox, then the ID header.
		await page.keyboard.press('Tab');
		await expect(lastHeaderControl).toBeFocused();
		await page.keyboard.press('Home');
		await expect(headerControls[0]).toBeFocused();
		await page.keyboard.press('ArrowRight');
		await expect(grid.getByRole('button', { name: 'ID', exact: true })).toBeFocused();
		await page.keyboard.press('Enter');
		// Column headers: "select all", the open button's, then ID.
		await expect(grid.getByRole('columnheader').nth(2)).toHaveAttribute('aria-sort', 'ascending');
		await expect(grid.locator('.cell-editor')).toHaveCount(0);
		await expect(row).toBeVisible();
		await row.locator('[data-cell-field="name"]').click();
		// Tab comes back to the ID sort button (touched last); then the ID
		// filter, the name sort, the name filter.
		await page.keyboard.press('Tab');
		await expect(headerControls[1]).toBeFocused();
		for (const control of headerControls.slice(2, 5)) {
			await page.keyboard.press('ArrowRight');
			await expect(control).toBeFocused();
		}
		await expect(filterButton(grid, '商品名')).toBeFocused();
		await page.keyboard.press('Enter');
		const filterDialog = page.getByRole('dialog', { name: '商品名の絞り込み' });
		await expect(filterDialog).toBeVisible();
		await expect(grid.locator('.cell-editor')).toHaveCount(0);
		// #213: keyboard events inside the filter retain native control
		// behavior even while an editable grid cell remains selected.
		const filterInput = filterDialog.getByPlaceholder('値を入力');
		const filterOperator = filterDialog.getByRole('combobox');
		await filterInput.fill(ITEM_NAME);
		for (const [key, caret] of [
			['Home', 0],
			['ArrowRight', 1],
			['ArrowLeft', 0],
			['End', ITEM_NAME.length]
		] as const) {
			await page.keyboard.press(key);
			await expect(filterInput).toBeFocused();
			await expect
				.poll(() => filterInput.evaluate((input: HTMLInputElement) => input.selectionStart))
				.toBe(caret);
			await expect(row.locator('.cell.active')).toHaveAttribute('data-cell-field', 'name');
			await expect(editor).toHaveCount(0);
		}
		await page.keyboard.press('Shift+Tab');
		await expect(filterOperator).toBeFocused();
		await page.keyboard.press('ArrowDown');
		await expect(filterOperator).toHaveValue('starts_with');
		await page.keyboard.press('ArrowDown');
		await expect(filterOperator).toHaveValue('eq');
		await page.keyboard.press('Tab');
		await expect(filterInput).toBeFocused();
		await page.keyboard.press('Tab');
		await expect(filterDialog.getByRole('button', { name: '適用', exact: true })).toBeFocused();
		await page.keyboard.press('Shift+Tab');
		await expect(filterInput).toBeFocused();
		await expect(row.locator('.cell.active')).toHaveAttribute('data-cell-field', 'name');
		await expect(editor).toHaveCount(0);
		const appliedFilter = page.waitForRequest(
			(request) =>
				new URL(request.url()).pathname === '/api/items/list' && request.method() === 'POST'
		);
		await page.keyboard.press('Enter');
		expect((await appliedFilter).postDataJSON().filters).toEqual([
			{ field: 'name', op: 'eq', value: ITEM_NAME }
		]);
		await expect(filterDialog).toHaveCount(0);
		await expect(grid.locator('.cell-editor')).toHaveCount(0);
		await expect(row).toBeVisible();
		await row.locator('[data-cell-field="name"]').click();
		// The filter button (touched last) is still the header's tab stop.
		await page.keyboard.press('Tab');
		await expect(headerControls[4]).toBeFocused();
		// The row's open button from the keyboard (#1016): F2 on its cell moves
		// the focus into the cell's control; Escape comes back to the grid.
		await page.keyboard.press('Shift+Tab');
		await expect(grid).toBeFocused();
		await page.keyboard.press('Home');
		await expect(grid.locator('.cell.active')).toHaveAttribute('data-cell-field', 'open');
		await page.keyboard.press('F2');
		await expect(openButton).toBeFocused();
		await page.keyboard.press('Escape');
		await expect(grid).toBeFocused();
		await page.keyboard.press('F2');
		await expect(openButton).toBeFocused();

		// Edit in the drawer (#591): Enter on the focused open button opens it
		// next to the list with `?id=`; a save keeps it open and refreshes the
		// row; closing gives focus back to the button. Then independently
		// re-open the record (by URL, the detail page) to confirm the new value
		// actually persisted server-side.
		await page.keyboard.press('Enter');
		const drawer = itemDrawer(page, itemId);
		await expect(drawer).toBeVisible();
		await expect(page).toHaveURL(new RegExp(`/items[?]id=${itemId}$`));
		const drawerPrice = drawer.getByRole('spinbutton', { name: /^価格/ });
		await expect(drawerPrice).toHaveValue(String(ITEM_PRICE));
		await drawerPrice.fill(String(ITEM_PRICE_UPDATED));
		await drawer.getByRole('button', { name: '保存', exact: true }).click();
		await expect(row.locator('[data-cell-field="price"]')).toHaveText(
			`¥${ITEM_PRICE_UPDATED.toLocaleString('en-US')}`
		);
		await expect(drawer).toBeVisible();

		// History tab (#591 stage 2, admin only): this record's audit log,
		// narrowed by resource and entityId. The save above is on the list.
		await drawer.getByRole('tab', { name: '履歴', exact: true }).click();
		const historyTable = drawer.getByRole('table', { name: /履歴/ });
		await expect(async () => {
			await expect(historyTable).toBeVisible();
			await expect(
				historyTable.getByRole('cell', { name: '更新', exact: true }).first()
			).toBeVisible();
		}).toPass();
		// #597: the update row carries what changed (the price, before -> after),
		// under the form's label, not the internal field name. This record can
		// have several update rows (earlier steps and retries reuse the id), so
		// take the newest one that carries the new price (the list is ts desc).
		const historyChanges = drawer
			.getByTestId('audit-changes-inline')
			.filter({ hasText: String(ITEM_PRICE_UPDATED) })
			.first();
		await expect(historyChanges).toContainText('価格');
		await expect(historyChanges).toContainText(String(ITEM_PRICE));
		await expect(historyChanges).toContainText(String(ITEM_PRICE_UPDATED));
		// The link to the audit-log screen carries the record scope; it is
		// followed after the drawer flow below (same page: the token lives in this
		// tab's sessionStorage).
		const auditHref = await drawer
			.getByRole('link', { name: '監査ログで全部見る' })
			.getAttribute('href');
		expect(auditHref).toContain(`recordResource=items&recordId=${itemId}`);
		await drawer.getByRole('tab', { name: '詳細', exact: true }).click();
		await expect(drawerPrice).toHaveValue(String(ITEM_PRICE_UPDATED));

		await drawer.getByRole('button', { name: '閉じる', exact: true }).first().click();
		await expect(drawer).toBeHidden();
		await expect(page).toHaveURL(/\/items$/);
		await expect(openButton).toBeFocused();

		// The audit-log screen starts filtered to this record and the query
		// leaves the URL.
		await page.goto(auditHref!);
		await expect(page).toHaveURL(/\/audit-log$/);
		const activeFilters = page.getByRole('group', { name: '適用中の絞り込み' });
		await expect(activeFilters.getByText('記録先リソース')).toBeVisible();
		await expect(activeFilters.getByText('記録先ID')).toBeVisible();
		await expect(activeFilters.getByRole('button', { name: 'すべて解除' })).toBeVisible();
		await expect(page.getByTestId('audit-count-note')).toContainText(/\d/);
		await expect(rowWithText(page, '商品').first()).toBeVisible();
		// Every row shown belongs to this record: no other item's history. The
		// whole cell text must equal the id (a string `hasNotText` is a substring
		// match, so id 1 would let 10 / 100 through).
		await expect(page.locator('[data-cell-field="entityId"]').first()).toHaveText(String(itemId));
		await expect(
			page
				.locator('[data-cell-field="entityId"]')
				.filter({ hasNotText: new RegExp(`^\\s*${itemId}\\s*$`) })
		).toHaveCount(0);

		// #597: selecting the update row shows the field table (field / before /
		// after) instead of the raw JSON. This record can have several update
		// rows (earlier steps and retries reuse the id), so look through them for
		// the one whose price went ITEM_PRICE -> ITEM_PRICE_UPDATED.
		await expect(async () => {
			const updateRows = rowWithText(page, '更新');
			const count = await updateRows.count();
			expect(count).toBeGreaterThan(0);
			let found = false;
			for (let i = 0; i < count && !found; i++) {
				await updateRows.nth(i).click();
				const changes = page.getByTestId('audit-changes');
				// An update that changed nothing shows a note instead of the table.
				await expect(changes.or(page.getByText('変更された欄はありません'))).toBeVisible();
				const priceRow = changes
					.getByRole('row')
					.filter({ hasText: '価格' })
					.filter({ hasText: String(ITEM_PRICE) })
					.filter({ hasText: String(ITEM_PRICE_UPDATED) });
				found = (await priceRow.count()) > 0;
			}
			expect(found).toBe(true);
		}).toPass();

		// #597 stage 2: the detail's 「対象を開く」 opens that record in the
		// list's drawer (`?id=`).
		await page.getByTestId('audit-open-target').click();
		await expect(page).toHaveURL(new RegExp(`/items[?]id=${itemId}$`));
		await expect(itemDrawer(page, itemId)).toBeVisible();

		await page.goto(href);
		await expect(page.getByLabel('価格')).toHaveValue(String(ITEM_PRICE_UPDATED));

		// Delete (the in-page confirm dialog, Issue #556).
		await deleteOpenRecord(page);
		await expect(page).toHaveURL(/\/items$/);

		await page.goto(href);
		await expect(page.getByText('商品が見つかりません')).toBeVisible();
	});

	// Issue #214: leaving the item form with unsaved input asks first. "Stay"
	// keeps the input, "leave" moves; no prompt after a save, after undoing
	// the edit, or for a clean form.
	test('3a. items: unsaved input asks before leaving, save and a clean form do not', async () => {
		const dialogs = trackDialogs(page);
		const unsaved = page.getByText('未保存の変更があります');
		const mainNav = page.getByRole('navigation', { name: '主要ナビゲーション' });
		try {
			await page.goto('/items/new');
			const name = page.getByLabel('商品名');
			await expect(name).toBeVisible();
			await expect(unsaved).toHaveCount(0);

			await name.fill('E2E未保存の入力');
			await expect(unsaved).toBeVisible();

			// Stay: the navigation is cancelled and the input survives.
			dialogs.answer(false);
			await mainNav.getByRole('link', { name: 'ダッシュボード' }).click();
			await expect.poll(() => dialogs.messages).toEqual([LEAVE_PROMPT]);
			await expect(page).toHaveURL(/\/items\/new$/);
			await expect(name).toHaveValue('E2E未保存の入力');
			await expect(page.getByRole('button', { name: '保存' })).toBeEnabled();

			// Leave via the form's own "back to list" (= cancel).
			dialogs.answer(true);
			await page.getByRole('link', { name: '一覧へ戻る' }).click();
			await expect(page).toHaveURL(/\/items$/);
			expect(dialogs.messages).toHaveLength(2);

			// Typing and then undoing the edit is not "unsaved".
			await page.getByRole('button', { name: '新規作成' }).click();
			await expect(page).toHaveURL(/\/items\/new$/);
			await page.getByLabel('商品名').fill('一時的');
			await expect(unsaved).toBeVisible();
			await page.getByLabel('商品名').fill('');
			await expect(unsaved).toHaveCount(0);
			// Blur first: the now-empty required field shows its error on
			// blur, which shifts the footer - clicking straight away would let
			// that layout shift swallow the click.
			await page.getByLabel('商品名').blur();
			await expect(page.getByText('必須項目です')).toBeVisible();
			await page.getByRole('link', { name: '一覧へ戻る' }).click();
			await expect(page).toHaveURL(/\/items$/);

			// A successful save goes back to the list without a prompt.
			await page.getByRole('button', { name: '新規作成' }).click();
			await expect(page).toHaveURL(/\/items\/new$/);
			await page.getByLabel('商品名').fill(`E2E未保存ガード-${Date.now()}`);
			await page.getByLabel('価格').fill('10');
			await page.getByLabel('在庫').fill('1');
			const created = page.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/items' &&
					response.request().method() === 'POST'
			);
			await page.getByRole('button', { name: '保存' }).click();
			const createdId = ((await (await created).json()) as { id: number }).id;
			await expect(page).toHaveURL(/\/items$/);
			expect(dialogs.messages).toHaveLength(2);

			// Keep the item count at its seed baseline for later scenarios.
			await page.evaluate(async (id) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const res = await fetch(`/api/items/${id}`, {
					method: 'DELETE',
					headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
				});
				if (!res.ok) throw new Error(`delete failed: ${res.status}`);
			}, createdId);
		} finally {
			dialogs.stop();
		}
	});

	// Owner review on PR #232: agreeing to leave while a save is in flight,
	// then the save finishing BEFORE the chosen screen has loaded, must still
	// end on the chosen screen - not be overridden by the post-save goto back
	// to the list. The save reply and the chosen screen's code (its route
	// chunk - this page was freshly loaded, so the dashboard's is not in the
	// module cache yet) are both held so the order is fixed:
	// agree to leave -> save succeeds -> the chosen screen finishes loading.
	test('3b. items: a save that finishes after agreeing to leave does not override the chosen screen', async () => {
		const dialogs = trackDialogs(page);
		const mainNav = page.getByRole('navigation', { name: '主要ナビゲーション' });
		let releaseSave!: () => void;
		const saveGate = new Promise<void>((resolve) => (releaseSave = resolve));
		let releaseChunks!: () => void;
		const chunkGate = new Promise<void>((resolve) => (releaseChunks = resolve));
		let chunkHeld = false;
		let createdId: number | undefined;
		try {
			await page.goto('/items/new');
			await page.getByLabel('商品名').fill(`E2E離脱中の保存-${Date.now()}`);
			await page.getByLabel('価格').fill('10');
			await page.getByLabel('在庫').fill('1');

			await page.route('**/api/items', async (route) => {
				if (route.request().method() !== 'POST') return route.continue();
				await saveGate;
				return route.continue();
			});
			const created = page.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/items' &&
					response.request().method() === 'POST'
			);
			await page.getByRole('button', { name: '保存' }).click();

			// Hold every app chunk requested from now on: the chosen screen
			// cannot finish loading until they are released.
			await page.route('**/_app/immutable/**', async (route) => {
				chunkHeld = true;
				await chunkGate;
				return route.continue();
			});
			dialogs.answer(true);
			await mainNav.getByRole('link', { name: 'ダッシュボード' }).click();
			await expect.poll(() => dialogs.messages).toEqual([SENDING_PROMPT]);
			await expect.poll(() => chunkHeld).toBe(true);
			// The question is recorded before it is answered, and hovering the link
			// already asks for the chunks: only the closed dialog shows the agreement.
			// (A save that finishes while the dialog is open goes back to the list.)
			await expect(page.getByRole('alertdialog', { name: '送信の途中です' })).toBeHidden();

			// The save wins the race while the dashboard is still loading.
			releaseSave();
			createdId = ((await (await created).json()) as { id: number }).id;
			await expect(page.getByText('保存しました')).toBeVisible();

			releaseChunks();
			await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await expect(page).toHaveURL(/\/dashboard$/);
			expect(dialogs.messages).toHaveLength(1);
		} finally {
			releaseSave();
			releaseChunks();
			await page.unrouteAll({ behavior: 'wait' });
			dialogs.stop();
			// Keep the item count at its seed baseline for later scenarios, also after a failure.
			if (createdId !== undefined) {
				await page.evaluate(async (id) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const res = await fetch(`/api/items/${id}`, {
						method: 'DELETE',
						headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
					});
					if (!res.ok) throw new Error(`delete failed: ${res.status}`);
				}, createdId);
			}
		}
		// A late goto('/items') would have replaced the dashboard by now:
		// every request it makes has been let through above.
		await expect(page).toHaveURL(/\/dashboard$/);
	});

	// Issue #215: a list -> detail -> save -> list round trip must restore
	// the filter/sort the user had (not reset to the page's defaults), mark
	// the row that was just worked on, and - if the save moved the row
	// outside the still-active filter - explain that instead of silently
	// clearing the filter. サーバーモード grid (the page's default), which is
	// also what scenario 3 above exercises.
	test('3c. items: a save round trip restores the filter/sort and marks the row; an edit that no longer matches the filter is explained, not hidden by clearing it', async () => {
		await page.goto('/items');
		await page.getByRole('button', { name: '新規作成' }).click();
		await expect(page).toHaveURL(/\/items\/new$/);
		await page.getByLabel('商品名').fill(ROUNDTRIP_ITEM_NAME);
		await page.getByLabel('価格').fill('800');
		await page.getByLabel('在庫').fill('3');
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);

		// Narrow to just this row (name filter) and add a second, numeric
		// filter that price=800 currently satisfies - so editing price alone
		// can later violate ONLY the second filter without the row ever
		// leaving view via the first. Also sort - a second axis of "state"
		// that must survive the round trip alongside the filters.
		await applyColumnFilter(page, '商品名', ROUNDTRIP_ITEM_NAME);
		await applyNumberFilter(page, '価格', 'gte', 500);
		const row = rowWithText(page, ROUNDTRIP_ITEM_NAME);
		await expect(row).toBeVisible();

		const grid = page.getByRole('grid');
		// Substring match on the columnheader is stable across a sort toggle
		// (no other column's name contains "価格"); the inner `.cell-body` is
		// clicked directly rather than by accessible name, since HeaderCell
		// appends the sort arrow to THAT name once sorted (e.g. "価格 ▲"),
		// which would make an `exact: true` button-name lookup stop matching
		// after the first click.
		const priceHeader = grid.getByRole('columnheader', { name: '価格' });
		const priceSortBody = priceHeader.locator('.cell-body');
		await priceSortBody.click();
		await expect(priceHeader).toHaveAttribute('aria-sort', 'ascending');
		await priceSortBody.click();
		await expect(priceHeader).toHaveAttribute('aria-sort', 'descending');

		const itemId = await rowItemId(row);
		const href = `/items/${itemId}`;

		// Edit 1 (in the list's drawer, #591): price still satisfies both
		// filters (name unaffected, price 850 >= 500) - the row must still be
		// there, under the same filters and sort, AND marked as the one just
		// worked on (rowClass `resource-row-last-opened`, ResourceListPage.svelte).
		const drawer = await openInDrawer(page, row, itemId);
		await drawer.getByRole('spinbutton', { name: /^価格/ }).fill('850');
		await drawer.getByRole('button', { name: '保存', exact: true }).click();
		await expect(row.locator('[data-cell-field="price"]')).toHaveText('¥850');
		// The list can show the new price (SSE refresh) before the save's own
		// answer settles, and the drawer ignores closing while a save is in
		// flight - wait for the save to finish, as test 4 does.
		await expect(drawer.getByText('未保存の変更があります')).toHaveCount(0);
		await page.keyboard.press('Escape');
		await expect(drawer).toBeHidden();
		await expect(page).toHaveURL(/\/items$/);

		await expect(priceHeader).toHaveAttribute('aria-sort', 'descending');
		await expect(row).toBeVisible();
		await expect(row).toHaveClass(/resource-row-last-opened/);
		await filterButton(page, '商品名').click();
		await expect(
			page.getByRole('dialog', { name: '商品名の絞り込み' }).getByPlaceholder('値を入力')
		).toHaveValue(ROUNDTRIP_ITEM_NAME);
		await page.keyboard.press('Escape');
		await filterButton(page, '価格').click();
		await expect(
			page.getByRole('dialog', { name: '価格の絞り込み' }).getByPlaceholder('値を入力')
		).toHaveValue('500');
		await page.keyboard.press('Escape');
		await expect(page.getByText(/現在の絞り込み条件に当てはまりません/)).toHaveCount(0);

		// Edit 2 (on the detail page, the round trip of #215): price now FAILS
		// the 価格>=500 filter (still passes the name filter). The row must
		// disappear from view (真面目にフィルタが効いて いる証拠) - but the
		// filter itself must NOT be reset, and a notice must explain why this
		// item no longer shows.
		await page.goto(href);
		await expect(page.getByLabel('価格')).toHaveValue('850');
		await page.getByLabel('価格').fill('100');
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);

		await expect(row).toHaveCount(0);
		await expect(
			page.getByText(new RegExp(`商品 #${itemId} は現在の絞り込み条件に当てはまりません`))
		).toBeVisible();
		await filterButton(page, '商品名').click();
		await expect(
			page.getByRole('dialog', { name: '商品名の絞り込み' }).getByPlaceholder('値を入力')
		).toHaveValue(ROUNDTRIP_ITEM_NAME);
		await page.keyboard.press('Escape');
		await filterButton(page, '価格').click();
		await expect(
			page.getByRole('dialog', { name: '価格の絞り込み' }).getByPlaceholder('値を入力')
		).toHaveValue('500');
		await page.keyboard.press('Escape');

		// Dismissing the notice hides it without touching the filters again.
		await page.locator('.filter-exclusion-notice').getByRole('button', { name: '閉じる' }).click();
		await expect(page.locator('.filter-exclusion-notice')).toHaveCount(0);
		await filterButton(page, '商品名').click();
		await expect(
			page.getByRole('dialog', { name: '商品名の絞り込み' }).getByPlaceholder('値を入力')
		).toHaveValue(ROUNDTRIP_ITEM_NAME);
		await page.keyboard.press('Escape');

		// Cleanup: clear the filters and sort (leaves the grid exactly as
		// later scenarios expect it - unfiltered, unsorted) and delete the
		// item via the API, same pattern scenario 3a/3b use for their own
		// leftover items.
		await clearColumnFilter(page, '商品名');
		await clearColumnFilter(page, '価格');
		await priceSortBody.click(); // desc -> removed (toggleSort)
		await expect(priceHeader).not.toHaveAttribute('aria-sort', 'descending');
		await page.evaluate(async (id) => {
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const res = await fetch(`/api/items/${id}`, {
				method: 'DELETE',
				headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
			});
			if (!res.ok) throw new Error(`delete failed: ${res.status}`);
		}, itemId);
	});

	// Issue #215/#255 review (fix 2): a detail-page save's response can
	// arrive after this tab's session has already moved on - the user (or
	// someone else) logged out and a login (same or different account)
	// completed while the request was still in flight. That response must
	// not resurrect the OLD session's "last edited row" marker under the
	// NEW session, or the exclusion-notice check (scenario 3c) would run
	// against a row that has nothing to do with what's on screen now.
	test('3d. items: a save response that arrives after logout+re-login does not resurrect the last-edited marker', async () => {
		await page.goto('/items');
		await page.getByRole('button', { name: '新規作成' }).click();
		await expect(page).toHaveURL(/\/items\/new$/);
		const STALE_SAVE_ITEM_NAME = `E2E陳腐化保存-${Date.now()}`;
		await page.getByLabel('商品名').fill(STALE_SAVE_ITEM_NAME);
		await page.getByLabel('価格').fill('300');
		await page.getByLabel('在庫').fill('2');
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);

		await applyColumnFilter(page, '商品名', STALE_SAVE_ITEM_NAME);
		const row = rowWithText(page, STALE_SAVE_ITEM_NAME);
		const itemId = await rowItemId(row);
		const href = `/items/${itemId}`;

		await page.goto(href);
		await expect(page.getByLabel('価格')).toHaveValue('300');

		let releaseSave!: () => void;
		const saveGate = new Promise<void>((resolve) => (releaseSave = resolve));
		// Fulfill with a FAKE success instead of `route.continue()`: the real
		// backend revokes the bearer token on logout, so a request that was
		// only IN FLIGHT before the logout below would come back 401 either
		// way once actually forwarded - which would make this test pass
		// regardless of whether the fix exists (confirmed while writing this
		// test: `result.ok` was already `false` via the real server, so the
		// marker-write code this scenario targets was never even reached).
		// Faking the response is what actually exercises "a save that
		// SUCCEEDS after the session moved on", the case the fix guards.
		await page.route(`**/api/items/${itemId}`, async (route) => {
			if (route.request().method() !== 'PUT') return route.continue();
			await saveGate;
			return route.fulfill({
				status: 200,
				contentType: 'application/json',
				body: JSON.stringify({
					id: Number(itemId),
					name: STALE_SAVE_ITEM_NAME,
					price: 850,
					stock: 2,
					updatedAt: '2026-01-01'
				})
			});
		});
		try {
			await page.getByLabel('価格').fill('850');
			await page.getByRole('button', { name: '保存' }).click();
			// The click starts `formResource.submit()`, which is now held at
			// the route above - no response yet, so nothing to `waitForResponse`
			// on until `releaseSave()` below.

			// Logging out is a FORCED navigation (unsavedChanges.ts:
			// "every path to /login means the session is ending") - no
			// confirm dialog, unlike scenario 3b's leave-to-dashboard case.
			await logout(page);
			await expect(page).toHaveURL(/\/login$/);

			// Re-login as the SAME account: the owner matches again, so only
			// the session generation (the logout ended the session; the
			// detail page's captured scope is stale) and the page's own
			// teardown keep the old save from writing its marker.
			await page.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await page.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await page.getByRole('button', { name: 'ログイン' }).click();
			await expect(page).toHaveURL(/\/dashboard$/);

			// NOW let the held (faked-success) save resolve - after both the
			// logout and the next login have fully completed.
			releaseSave();

			// A deliberate, bounded exception to this file's no-waitForTimeout
			// policy (like scenario 13b's own exception): there is no visible
			// UI signal for "handleSubmit's `.then` continuation has run" once
			// its page has already navigated away twice - `expect.poll` would
			// wrongly PASS on its very first check (before the write has had a
			// chance to happen) rather than catch a write that happens a
			// moment later, since a poll stops at its first matching read.
			await page.waitForTimeout(500);
			expect(
				await page.evaluate(() => sessionStorage.getItem('banto.listView.lastEdited.items'))
			).toBeNull();
			// The dashboard is still what's on screen - the stale save did not
			// drag this tab back to /items either (guard.canAutoNavigate is
			// false once the user has already left, same as scenario 3b).
			await expect(page).toHaveURL(/\/dashboard$/);
		} finally {
			releaseSave();
			await page.unrouteAll({ behavior: 'wait' });
		}

		await page.goto('/items');
		await page.evaluate(() => sessionStorage.removeItem('banto.listView.lastEdited.items'));
		await page.evaluate(async (id) => {
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const res = await fetch(`/api/items/${id}`, {
				method: 'DELETE',
				headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
			});
			if (!res.ok) throw new Error(`delete failed: ${res.status}`);
		}, itemId);
	});

	// #555 B-2 review: in SERVER mode the chip's x must reach the fetch too
	// (BantoGrid only reports header-driven changes).
	test('3d2. items: server mode - the filter chip x brings the rows back', async () => {
		await page.goto('/items');
		await expectItemsMode(page, SERVER_MODE, true);
		const openButtons = page.getByRole('button', { name: /^ID \d+ を編集$/ });
		await expect(openButtons.first()).toBeVisible();
		await applyColumnFilter(page, '商品名', 'zz-no-such-item-zz');
		await expect(openButtons).toHaveCount(0);
		const chipRemove = page.getByRole('button', { name: '商品名の絞り込みを外す' });
		await expect(chipRemove).toBeVisible();
		await chipRemove.click();
		await expect(chipRemove).toHaveCount(0);
		await expect(openButtons.first()).toBeVisible();
	});

	// #1328: a failed load shows what the server answered (the ID an
	// administrator looks up in the log) on both list modes, the detail page and
	// the history tab. An internal error without an ID (an older server) may
	// carry the database's text: that is not shown.
	test('3d2b. items: a failed load shows the error ID; a successful reload clears it', async () => {
		const body = JSON.stringify({ kind: 'storage', message: 'internal error (id: 1a2b3c4d)' });
		const fail = (route: Route) =>
			route.fulfill({ status: 500, contentType: 'application/json', body });
		const failOld = (route: Route) =>
			route.fulfill({
				status: 500,
				contentType: 'application/json',
				body: JSON.stringify({ kind: 'storage', message: 'no such table: secret_table' })
			});
		const banner = page.getByRole('alert').filter({ hasText: '読み込みに失敗しました' });
		const openButtons = page.getByRole('button', { name: /^ID \d+ を編集$/ });
		const listUrl = (url: URL) => url.pathname === '/api/items/list';
		let itemId = '';

		await page.goto('/items');
		for (const mode of [SERVER_MODE, CLIENT_MODE]) {
			await chooseItemsMode(page, mode);
			await expectItemsMode(page, mode, true);
			await expect(openButtons.first()).toBeVisible();
			itemId = await rowItemId(page.getByRole('row').filter({ has: openButtons }).first());
			await page.route(listUrl, fail);
			try {
				await page.goto('/items');
				await expect(banner).toContainText('(ID: 1a2b3c4d)');
				await expect(banner).not.toContainText('通信状態');
				// Server mode says it in the banner only (client mode also toasts:
				// `createListResource` always does).
				if (mode === SERVER_MODE) {
					await expect(page.locator('.toast').filter({ hasText: '1a2b3c4d' })).toHaveCount(0);
				}
				const size = page.viewportSize()!;
				await page.setViewportSize({ width: 320, height: size.height });
				await expect(banner).toBeVisible();
				expect(await banner.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(
					0
				);
				await page.setViewportSize(size);
			} finally {
				await page.unroute(listUrl, fail);
			}
			await page.route(listUrl, failOld);
			try {
				await page.getByRole('button', { name: '再読み込み', exact: true }).click();
				await expect(banner).toContainText('続くときは管理者に連絡してください');
				await expect(banner).not.toContainText('secret_table');
				await expect(banner).not.toContainText('通信状態');
			} finally {
				await page.unroute(listUrl, failOld);
			}
			await page.getByRole('button', { name: '再読み込み', exact: true }).click();
			await expect(openButtons.first()).toBeVisible();
			await expect(banner).toHaveCount(0);
		}
		// Back to the mode later scenarios expect (it is session-persisted).
		await chooseItemsMode(page, SERVER_MODE);
		await expectItemsMode(page, SERVER_MODE, true);

		const oneUrl = (url: URL) => url.pathname === `/api/items/${itemId}`;
		await page.route(oneUrl, fail);
		try {
			await page.goto(`/items/${itemId}`);
			await expect(banner).toContainText('(ID: 1a2b3c4d)');
			await expect(banner).not.toContainText('通信状態');
		} finally {
			await page.unroute(oneUrl, fail);
		}
		await page.getByRole('button', { name: '再読み込み', exact: true }).click();
		await expect(page.getByRole('spinbutton', { name: /^価格/ })).toBeVisible();
		await expect(banner).toHaveCount(0);

		const auditUrl = (url: URL) => url.pathname === '/api/audit-log/list';
		await page.goto(`/items?id=${itemId}`);
		const drawer = itemDrawer(page, itemId);
		await expect(drawer).toBeVisible();
		const historyError = drawer
			.getByRole('alert')
			.filter({ hasText: '履歴を読み込めませんでした' });
		await page.route(auditUrl, fail);
		try {
			await drawer.getByRole('tab', { name: '履歴', exact: true }).click();
			await expect(historyError).toContainText('(ID: 1a2b3c4d)');
		} finally {
			await page.unroute(auditUrl, fail);
		}
		await drawer.getByRole('button', { name: '再読み込み', exact: true }).click();
		await expect(drawer.getByRole('tab', { name: '履歴', exact: true })).toBeVisible();
		await expect(historyError).toHaveCount(0);
	});

	// #555 (4): the dashboard's 在庫僅少 tile opens /items on the `low-stock`
	// view (the view id leaves the URL once applied), then a saved view round
	// trip: save the current view, find it checked in the menu, delete it.
	test('3d3. items: the low-stock tile opens its view; a saved view can be saved and deleted', async () => {
		await page.goto('/dashboard');
		await page.getByRole('link', { name: /^在庫僅少/ }).click();
		await expect(page).toHaveURL(/\/items$/);
		const chipRemove = page.getByRole('button', { name: '在庫の絞り込みを外す', exact: true });
		await expect(chipRemove).toBeVisible();

		const viewsTrigger = page.getByRole('button', { name: 'ビュー', exact: true });
		async function expectViewChecked(name: string): Promise<void> {
			const item = page.getByRole('menuitemradio', { name, exact: true });
			await expect(async () => {
				if (!(await item.isVisible())) await viewsTrigger.click();
				await expect(item).toHaveAttribute('aria-checked', 'true', { timeout: 1000 });
			}).toPass();
		}
		await expectViewChecked('在庫僅少（50未満）');

		await page.getByRole('menuitem', { name: '今の表示を保存…', exact: true }).click();
		const saveDialog = page.getByRole('dialog', { name: '今の表示をビューとして保存' });
		await saveDialog.getByLabel('ビューの名前').fill('e2e 在庫僅少');
		await saveDialog.getByRole('button', { name: '保存', exact: true }).click();
		await expect(saveDialog).toBeHidden();

		await expectViewChecked('e2e 在庫僅少');
		await page.getByRole('menuitem', { name: '「e2e 在庫僅少」を削除', exact: true }).click();
		const confirmDialog = page.getByRole('alertdialog', { name: 'ビューの削除' });
		await confirmDialog.getByRole('button', { name: '削除', exact: true }).click();
		await expect(confirmDialog).toBeHidden();

		const savedItem = page.getByRole('menuitemradio', { name: 'e2e 在庫僅少', exact: true });
		const lowStockItem = page.getByRole('menuitemradio', {
			name: '在庫僅少（50未満）',
			exact: true
		});
		await expect(async () => {
			if (!(await lowStockItem.isVisible())) await viewsTrigger.click();
			await expect(lowStockItem).toBeVisible({ timeout: 1000 });
		}).toPass();
		await expect(savedItem).toHaveCount(0);
		await page.keyboard.press('Escape');

		// Cleanup: the view's filter and sort live on in this session's list
		// state; later scenarios expect the unfiltered, unsorted list.
		await page.evaluate(() => {
			for (const key of Object.keys(sessionStorage)) {
				if (key.startsWith('banto.listView.items:')) sessionStorage.removeItem(key);
			}
		});
	});

	// #882 D1: links with view arguments against the REAL server (ColumnMap allow-list, the
	// `between` / `gte` / `lt` conditions in SQL). The data is whatever the earlier scenarios left,
	// so the checks are invariants: the four price bands partition the list (cut points included),
	// and `after` excludes its own day (a day-by-day count falls at the day the item was updated).
	test('3d4. items: view links with arguments count the right rows on the real server', async () => {
		// Two snapshots of ten links each, every link counted twice (to see it settle).
		test.setTimeout(180_000);
		await page.goto('/items');
		await chooseItemsMode(page, SERVER_MODE);
		const grid = page.getByRole('grid').first();
		// Open the link and read the count the server answered for ITS conditions (the list request
		// that carries filters), then wait for the grid to show exactly that: the response only
		// says the answer arrived, the grid shows it a moment later (an empty grid and a grid that
		// has not heard yet both read as a header row only). The link swaps the URL to `/items` once
		// applied, and a response body read after that navigation is gone ("No resource with given
		// identifier"), so the body is read inside a route, before the page ever sees the answer.
		const settled = async (href: string): Promise<number> => {
			const filtered = href.includes('view=');
			const isList = (url: URL) => url.pathname === '/api/items/list';
			let answered = false;
			let onCount!: (count: number) => void;
			const counted = new Promise<number>((resolve) => {
				onCount = resolve;
			});
			const handler = async (route: Route) => {
				const req = route.request();
				if (req.method() !== 'POST') {
					await route.fallback();
					return;
				}
				const response = await route.fetch();
				if (!answered && response.ok()) {
					const sent = (req.postDataJSON()?.filters ?? []) as unknown[];
					if (sent.length > 0 === filtered) {
						answered = true;
						onCount(((await response.json()) as { totalCount: number }).totalCount);
					}
				}
				await route.fulfill({ response });
			};
			await page.route(isList, handler);
			try {
				await page.goto(href);
				let timer: NodeJS.Timeout | undefined;
				const totalCount = await Promise.race([
					counted,
					new Promise<never>((_, reject) => {
						timer = setTimeout(
							() => reject(new Error(`no list answer for ${href} within 30s`)),
							30_000
						);
					})
				]).finally(() => clearTimeout(timer));
				await expect(grid).toHaveAttribute('aria-rowcount', String(totalCount + 1));
				// The link's own parameters are gone once applied.
				await expect(page).toHaveURL(/\/items$/);
				return totalCount;
			} finally {
				await page.unroute(isList, handler);
			}
		};

		// Counts before and after this test puts its own boundary rows (stock 1, price 99 / 100 /
		// 149 / 150 / 199 / 200), so the checks do not depend on what the seed holds.
		const dayOf = (offset: number) =>
			new Date(Date.now() + offset * 86_400_000).toISOString().slice(0, 10);
		const days = [-2, -1, 0, 1].map(dayOf);
		const snapshot = async () => ({
			bands: [
				await settled('/items?view=price-band&arg.band=0-99'),
				await settled('/items?view=price-band&arg.band=100-149'),
				await settled('/items?view=price-band&arg.band=150-199'),
				await settled('/items?view=price-band&arg.band=200-')
			],
			lowStock: await settled('/items?view=low-stock'),
			after: [
				await settled(`/items?view=low-stock&arg.after=${days[0]}`),
				await settled(`/items?view=low-stock&arg.after=${days[1]}`),
				await settled(`/items?view=low-stock&arg.after=${days[2]}`),
				await settled(`/items?view=low-stock&arg.after=${days[3]}`)
			]
		});
		const before = await snapshot();
		expect(await settled('/items?view=low-stock&arg.after=2000-01-01')).toBe(before.lowStock);
		expect(await settled('/items?view=low-stock&arg.after=2999-12-31')).toBe(0);

		await page.goto('/items');
		const ids: number[] = await page.evaluate(
			async (prices) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const made: number[] = [];
				for (const price of prices) {
					const res = await fetch('/api/items', {
						method: 'POST',
						headers: {
							'Content-Type': 'application/json',
							'X-Banto-Client': 'banto',
							Authorization: `Bearer ${token}`
						},
						body: JSON.stringify({ name: `E2E境界${price}`, price, stock: 1 })
					});
					if (!res.ok) throw new Error(`create failed: ${res.status}`);
					made.push(((await res.json()) as { id: number }).id);
				}
				return made;
			},
			[99, 100, 149, 150, 199, 200]
		);
		try {
			const now = await snapshot();
			expect(now.bands.reduce((x, y) => x + y, 0) - before.bands.reduce((x, y) => x + y, 0)).toBe(
				6
			);
			// 99 | 100, 149 | 150, 199 | 200: each side of every cut point lands in its own band.
			expect(now.bands.map((n, i) => n - before.bands[i]!)).toEqual([1, 2, 2, 1]);
			expect(now.lowStock - before.lowStock).toBe(6);
			// `after` leaves out its own day: the rows are stamped on one day S (today by the
			// server's clock, UTC or local), counted for after = S - 1 and not for after = S.
			const delta = now.after.map((n, i) => n - before.after[i]!);
			expect(delta[3]).toBe(0);
			expect(delta).toContain(6);
			const firstZero = delta.indexOf(0);
			expect(delta.slice(0, firstZero).every((n) => n === 6)).toBe(true);
		} finally {
			await page.evaluate(async (all) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				for (const id of all) {
					await fetch(`/api/items/${id}`, {
						method: 'DELETE',
						headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
					});
				}
			}, ids);
		}

		// A link that cannot be applied changes nothing.
		await page.goto('/items?view=low-stock');
		await expect.poll(() => grid.getAttribute('aria-rowcount')).toBe(String(before.lowStock + 1));
		await page.evaluate(() => {
			const a = document.createElement('a');
			a.href = '/items?view=price-band';
			a.id = 'e2e-view-link';
			a.textContent = 'e2e link';
			document.body.appendChild(a);
		});
		await page.locator('#e2e-view-link').click();
		await expect(page.getByText('このリンクの絞り込みを適用できません').first()).toBeVisible();
		expect(await grid.getAttribute('aria-rowcount')).toBe(String(before.lowStock + 1));

		// #1366: nor does an EARLIER link then land. The first link names a saved view while the
		// saved views are still loading; the second is refused; the views arrive after that. In the
		// client mode, so that the refused link is also seen to leave the load mode (shown and saved).
		await chooseItemsMode(page, CLIENT_MODE);
		const savedViewsUrl = '**/api/ui-settings/list.views.items';
		const saved = {
			id: 'my-e2e',
			label: 'E2E 遅いビュー',
			sort: [],
			filters: [],
			search: '該当なし'
		};
		let release = (): void => {};
		const held = new Promise<void>((resolve) => (release = resolve));
		await page.route(savedViewsUrl, async (route) => {
			if (route.request().method() !== 'GET') return route.continue();
			await held;
			await route.fulfill({
				json: { value: JSON.stringify({ version: 1, views: [saved] }), revision: '1' }
			});
		});
		try {
			await page.goto(`/items?view=${saved.id}`);
			await expect.poll(() => grid.getAttribute('aria-rowcount')).toBe(String(before.lowStock + 1));
			await page.evaluate(() => {
				const a = document.createElement('a');
				a.href = '/items?view=price-band&view.strict=server';
				a.id = 'e2e-view-link';
				a.textContent = 'e2e link';
				document.body.appendChild(a);
			});
			await page.locator('#e2e-view-link').click();
			await expect(page.getByText('このリンクの絞り込みを適用できません').first()).toBeVisible();
			release();
			// The saved views are here (the menu lists it), and the list is as it was.
			await page.getByRole('button', { name: 'ビュー', exact: true }).click();
			await expect(page.getByText(saved.label, { exact: true })).toBeVisible();
			await page.keyboard.press('Escape');
			expect(await grid.getAttribute('aria-rowcount')).toBe(String(before.lowStock + 1));
			await expectItemsMode(page, CLIENT_MODE, true);
			await page.goto('/items');
			await expectItemsMode(page, CLIENT_MODE, true);
			// By itself the same link does apply.
			await page.goto(`/items?view=${saved.id}`);
			await expect.poll(() => grid.getAttribute('aria-rowcount')).toBe('1');
		} finally {
			release();
			await page.unroute(savedViewsUrl);
			await chooseItemsMode(page, SERVER_MODE);
		}

		// Cleanup: the applied view lives on in this session's list state.
		await page.evaluate(() => {
			for (const key of Object.keys(sessionStorage)) {
				if (key.startsWith('banto.listView.items:')) sessionStorage.removeItem(key);
			}
		});
	});

	// Issue #215/#255 review (fix 3): the CLIENT grid filters/shows rows
	// through `toItemRow()` (adds the synthetic `category` field), not the
	// raw `Item`. The exclusion check must run the SAME derivation, or a
	// category-filtered row whose non-category field was the only thing
	// saved gets wrongly flagged as excluded even though it's still plainly
	// visible in the grid.
	test('3e. items: client mode - saving a field other than category keeps a category-filtered row visible, no false exclusion notice', async () => {
		await page.goto('/items');
		await chooseItemsMode(page, CLIENT_MODE);
		await expectItemsMode(page, CLIENT_MODE, true);

		await applyColumnFilter(page, 'カテゴリ', '緑茶');
		const row = page.getByRole('row').filter({ hasText: '緑茶' }).first();
		await expect(row).toBeVisible();
		const itemId = await rowItemId(row);
		// The item id is unique, unlike the row's name/category text (many
		// seeded rows share e.g. "緑茶 350ml") - identify the row again after
		// the save by its open button, not by text.
		const rowAfterSave = (): Locator =>
			page.getByRole('row').filter({ has: page.locator(`[data-resource-open="${itemId}"]`) });

		// #591: saved in the list's drawer, the exclusion check runs in the
		// page itself (`checkFilterExclusion` with the client `toRow`).
		const drawer = await openInDrawer(page, row, itemId);
		const drawerPrice = drawer.getByRole('spinbutton', { name: /^価格/ });
		await expect(drawerPrice).not.toHaveValue('');
		const currentPrice = await drawerPrice.inputValue();
		await drawerPrice.fill(String(Number(currentPrice) + 1));
		await drawer.getByRole('button', { name: '保存', exact: true }).click();
		await expect(drawer.getByText('未保存の変更があります')).toHaveCount(0);
		await page.keyboard.press('Escape');
		await expect(drawer).toBeHidden();

		// Still visible under the same カテゴリ filter, and no false "この行
		// は現在の絞り込み条件に当てはまりません" notice.
		await expectItemsMode(page, CLIENT_MODE, true);
		await expect(rowAfterSave()).toBeVisible();
		await expect(page.getByText(/現在の絞り込み条件に当てはまりません/)).toHaveCount(0);

		await clearColumnFilter(page, 'カテゴリ');
		// Cleanup: leave the page in the same サーバー default later scenarios
		// expect (mode is itself session-persisted, Issue #215).
		await chooseItemsMode(page, SERVER_MODE);
		await expectItemsMode(page, SERVER_MODE, true);
	});

	// #591 (B-3): the list's detail drawer. `?id=` opens it (and a missing id
	// shows not-found in it), previous / next (buttons and Alt+Up/Down while
	// focus is inside) follow the list's order and stop at the ends, unsaved
	// edits ask before closing or moving (in-page confirm), "open as a page"
	// goes to the detail route, and under 768px `?id=` goes to that page.
	test('3e2. items: the detail drawer - ?id=, previous/next, unsaved confirm, expand, narrow screens', async () => {
		await page.goto('/items');
		await expectItemsMode(page, SERVER_MODE, true);
		const rows = page.getByRole('row').filter({ has: page.locator('[data-resource-open]') });
		await expect(rows.nth(2)).toBeVisible();
		const firstId = await rowItemId(rows.nth(0));
		const secondId = await rowItemId(rows.nth(1));
		const thirdId = await rowItemId(rows.nth(2));
		const anyDrawer = page.getByRole('dialog', { name: /^商品 ID / });
		const previous = anyDrawer.getByRole('button', { name: '前の行（Alt+↑）', exact: true });
		const next = anyDrawer.getByRole('button', { name: '次の行（Alt+↓）', exact: true });

		// `?id=` opens the drawer over the list.
		await page.goto(`/items?id=${secondId}`);
		await expect(itemDrawer(page, secondId)).toBeVisible();
		await expect(rows.nth(1)).toHaveClass(/resource-row-last-opened/);

		// Next (button), then back up with the keyboard from inside the form.
		await next.click();
		await expect(itemDrawer(page, thirdId)).toBeVisible();
		await expect(page).toHaveURL(new RegExp(`/items[?]id=${thirdId}$`));
		await expect(rows.nth(2)).toHaveClass(/resource-row-last-opened/);
		const price = anyDrawer.getByRole('spinbutton', { name: /^価格/ });
		await expect(price).not.toHaveValue('');
		await price.focus();
		await page.keyboard.press('Alt+ArrowUp');
		await expect(itemDrawer(page, secondId)).toBeVisible();
		// No refocus: the replaced form must not drop focus out of the drawer,
		// or the next shortcut would not reach it (#592 review).
		await expect(anyDrawer.locator(':focus')).toHaveCount(1);
		await page.keyboard.press('Alt+ArrowUp');
		await expect(itemDrawer(page, firstId)).toBeVisible();
		// The first row: nothing before it.
		await expect(previous).toBeDisabled();
		await expect(next).toBeEnabled();

		// Unsaved edits: closing asks; "cancel" keeps the edit and the drawer.
		const edited = anyDrawer.getByRole('spinbutton', { name: /^価格/ });
		await expect(edited).not.toHaveValue('');
		const original = await edited.inputValue();
		await edited.fill(String(Number(original) + 7));
		const discard = page.getByRole('alertdialog', { name: '未保存の変更' });
		await anyDrawer.getByRole('button', { name: '閉じる', exact: true }).first().click();
		await expect(discard).toBeVisible();
		await discard.getByRole('button', { name: 'キャンセル', exact: true }).click();
		await expect(discard).toBeHidden();
		await expect(itemDrawer(page, firstId)).toBeVisible();
		await expect(edited).toHaveValue(String(Number(original) + 7));
		// Moving asks too; discarding moves without saving.
		await next.click();
		await expect(discard).toBeVisible();
		await discard.getByRole('button', { name: '変更を取り消す', exact: true }).click();
		await expect(itemDrawer(page, secondId)).toBeVisible();
		await expect(rows.nth(0).locator('[data-cell-field="price"]')).not.toHaveText(
			`¥${(Number(original) + 7).toLocaleString('en-US')}`
		);
		// A clean drawer closes on Esc and gives focus back to the grid.
		await page.keyboard.press('Escape');
		await expect(anyDrawer).toBeHidden();
		await expect(page).toHaveURL(/\/items$/);

		// A missing id: not-found inside the drawer, no neighbours.
		await page.goto('/items?id=999999999');
		const missing = itemDrawer(page, '999999999');
		await expect(missing.getByText('商品が見つかりません')).toBeVisible();
		await expect(previous).toBeDisabled();
		await expect(next).toBeDisabled();
		await missing.getByRole('button', { name: '閉じる', exact: true }).last().click();
		await expect(missing).toBeHidden();
		await expect(page).toHaveURL(/\/items$/);

		// "Open as a page" goes to the detail route.
		await openInDrawer(page, rows.nth(0), firstId);
		await anyDrawer.getByRole('button', { name: 'ページで開く', exact: true }).click();
		await expect(page).toHaveURL(new RegExp(`/items/${firstId}$`));
		await expect(page.getByRole('heading', { name: '商品を編集' })).toBeVisible();

		// Under 768px the drawer is not used: `?id=` goes to the detail page.
		const viewport = page.viewportSize();
		try {
			await page.setViewportSize({ width: 600, height: 800 });
			await page.goto(`/items?id=${secondId}`);
			await expect(page).toHaveURL(new RegExp(`/items/${secondId}$`));
			await expect(page.getByRole('heading', { name: '商品を編集' })).toBeVisible();
		} finally {
			if (viewport) await page.setViewportSize(viewport);
		}
	});

	// Issue #290: SvelteKit reuses the page component between two URLs of the
	// same route (items/1 -> items/2 only updates `page.params`). The detail
	// page reads its id once at setup, so without the (app) layout keying the
	// page on its params the URL moved on while the form, attachments and
	// save target stayed on the previous record (a save then PUT the WRONG id).
	// Every hop here is a client-side navigation (anchor click handled by
	// SvelteKit / history), never a full page load.
	test('3f. items: moving between two detail URLs (SPA) keeps URL, form and save target on the same record', async () => {
		const dialogs = trackDialogs(page);
		/** Click a plain anchor to `href`: SvelteKit turns it into a client-side navigation. */
		const spa = (href: string) =>
			page.evaluate((href) => {
				const a = document.createElement('a');
				a.href = href;
				document.body.appendChild(a);
				a.click();
				a.remove();
			}, href);
		const readItem = (id: number) =>
			page.evaluate(async (id) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const res = await fetch(`/api/items/${id}`, {
					headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
				});
				return (await res.json()) as { name: string };
			}, id);
		const name = page.getByLabel('商品名');
		try {
			await page.goto('/dashboard');
			await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			const a = await readItem(1);
			const b = await readItem(2);
			expect(a.name).not.toBe(b.name);

			// Saves are answered by the test (echoing the body), so the seed data
			// is untouched and the request path says which record was targeted.
			const puts: string[] = [];
			await page.route('**/api/items/*', async (route) => {
				const request = route.request();
				if (request.method() !== 'PUT') return route.fallback();
				puts.push(new URL(request.url()).pathname);
				await route.fulfill({
					status: 200,
					contentType: 'application/json',
					body: request.postData() ?? '{}'
				});
			});

			// B -> A directly (the case that reuses the component).
			await spa('/items/2');
			await expect(page).toHaveURL(/\/items\/2$/);
			await expect(name).toHaveValue(b.name);
			await spa('/items/1');
			await expect(page).toHaveURL(/\/items\/1$/);
			await expect(name).toHaveValue(a.name);

			// The user-visible form is A's, so the save must target A.
			await name.fill(`${a.name}-3f`);
			await page.getByRole('button', { name: '保存' }).click();
			await expect(page).toHaveURL(/\/items$/);
			expect(puts).toEqual(['/api/items/1']);

			// History: A -> list -> B, then back to the list and back to A.
			await spa('/items/1');
			await expect(page).toHaveURL(/\/items\/1$/);
			await expect(name).toHaveValue(a.name);
			await spa('/items');
			await expect(page).toHaveURL(/\/items$/);
			await spa('/items/2');
			await expect(page).toHaveURL(/\/items\/2$/);
			await expect(name).toHaveValue(b.name);
			await page.goBack();
			await expect(page).toHaveURL(/\/items$/);
			await page.goBack();
			await expect(page).toHaveURL(/\/items\/1$/);
			await expect(name).toHaveValue(a.name);

			// An unsaved edit is still guarded when the move is to ANOTHER detail
			// URL: staying keeps the edit and the URL.
			await name.fill('E2E未保存-3f');
			dialogs.answer(false);
			await spa('/items/2');
			await expect.poll(() => dialogs.messages).toEqual([LEAVE_PROMPT]);
			await expect(page).toHaveURL(/\/items\/1$/);
			await expect(name).toHaveValue('E2E未保存-3f');
			// Leaving discards it and shows B.
			dialogs.answer(true);
			await spa('/items/2');
			await expect(page).toHaveURL(/\/items\/2$/);
			await expect(name).toHaveValue(b.name);
			expect(dialogs.messages).toHaveLength(2);

			// A slow answer for the page we already left must not land on the
			// page we are on now: hold B's GET, move on to A, then release it.
			let release: () => void = () => {};
			const gate = new Promise<void>((resolve) => (release = resolve));
			await page.route('**/api/items/2', async (route) => {
				if (route.request().method() !== 'GET') return route.fallback();
				await gate;
				await route.fallback();
			});
			await spa('/items');
			await expect(page).toHaveURL(/\/items$/);
			await spa('/items/2');
			await expect(page).toHaveURL(/\/items\/2$/);
			await spa('/items/1');
			await expect(page).toHaveURL(/\/items\/1$/);
			await expect(name).toHaveValue(a.name);
			release();
			await page.waitForTimeout(300);
			await expect(page).toHaveURL(/\/items\/1$/);
			await expect(name).toHaveValue(a.name);

			// An id that cannot be a record, between two valid ones: not found,
			// and the next valid id loads normally (no stale "valid" state).
			await spa('/items/abc');
			await expect(page.getByText('が見つかりません').first()).toBeVisible();
			await expect(name).toHaveCount(0);
			await spa('/items/2');
			await expect(page).toHaveURL(/\/items\/2$/);
			await expect(name).toHaveValue(b.name);
		} finally {
			dialogs.stop();
			await page.unroute('**/api/items/*');
			await page.unroute('**/api/items/2');
		}
	});

	// date-time-pickers PR-6 (§5.9): the 更新日 column filters by a day range.
	// Both days are inclusive on screen; the request carries the half-open
	// `between` with the day after the end day. With the calendar open over
	// the filter popover, Esc closes only the calendar and the next Esc the
	// popover (§5.8 promise 1 inside FilterPopover).
	test('3g. items: 更新日 filters by a day range (between), Esc closes the calendar before the popover', async () => {
		await page.goto('/items');
		// Before hydration a click does nothing: chooseItemsMode retries until it takes.
		await chooseItemsMode(page, SERVER_MODE);
		await expectItemsMode(page, SERVER_MODE, true);
		const grid = page.getByRole('grid');
		const dayCells = grid.locator('[data-cell-field="updatedAt"]');
		await expect(dayCells.first()).toHaveText(/^\d{4}-\d{2}-\d{2}$/);
		const day = (await dayCells.first().textContent())!.trim();
		const next = new Date(`${day}T00:00:00Z`);
		next.setUTCDate(next.getUTCDate() + 1);
		const nextDay = next.toISOString().slice(0, 10);

		const updatedAtFilter = filterButton(page, '更新日');
		const dialog = page.getByRole('dialog', { name: '更新日の絞り込み' });
		await expect(async () => {
			if (!(await dialog.isVisible())) await updatedAtFilter.click();
			await expect(dialog).toBeVisible({ timeout: 1000 });
		}).toPass();
		const range = dialog.getByRole('group', { name: '期間' });
		const start = range.getByRole('textbox', { name: '開始日' });
		const end = range.getByRole('textbox', { name: '終了日' });
		await expect(start).toBeFocused();

		// The calendar over the popover: Esc 1 closes it only.
		const calendar = page.getByRole('dialog', { name: '日付の選択' });
		await end.focus();
		await page.keyboard.press('Alt+ArrowDown');
		await expect(calendar).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(calendar).toBeHidden();
		await expect(dialog).toBeVisible();
		await expect(end).toBeFocused();

		// An end before the start is refused in the popover, nothing is sent.
		await start.fill('2999-01-01');
		await end.fill(day);
		await page.keyboard.press('Enter');
		await expect(dialog.getByRole('alert')).toHaveText(
			'終了日は開始日と同じ日かそれより後にしてください'
		);
		await expect(dialog).toBeVisible();

		// One day, typed leniently: the request ends at the next day.
		await start.fill(day.replaceAll('-', '/'));
		await end.fill(day);
		const applied = page.waitForRequest(
			(request) =>
				new URL(request.url()).pathname === '/api/items/list' && request.method() === 'POST'
		);
		await page.keyboard.press('Enter');
		expect((await applied).postDataJSON().filters).toContainEqual({
			field: 'updatedAt',
			op: 'between',
			value: [day, nextDay]
		});
		await expect(dialog).toHaveCount(0);
		await expect(updatedAtFilter).toBeFocused();
		await expect(dayCells.first()).toHaveText(day);
		const shown = await dayCells.allTextContents();
		expect(shown.length).toBeGreaterThan(0);
		expect(new Set(shown.map((text) => text.trim()))).toEqual(new Set([day]));

		// Reopened, the popover shows the inclusive end day; Esc 2 closes it.
		await updatedAtFilter.click();
		await expect(start).toHaveValue(day);
		await expect(end).toHaveValue(day);
		await page.keyboard.press('Escape');
		await expect(dialog).toHaveCount(0);
		await expect(updatedAtFilter).toBeFocused();

		await clearColumnFilter(page, '更新日');
		await expect(dialog).toHaveCount(0);
	});

	test('3h. items: duplicate from the row menu and the detail opens a filled create form (#1359)', async () => {
		const dialogs = trackDialogs(page);
		const sourceName = `E2E複製元-${Date.now()}`;
		const copyName = `${sourceName}-写し`;
		const createdIds: number[] = [];
		const api = (path: string, method: string, body?: unknown) =>
			page.evaluate(
				async ([path, method, body]) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const response = await fetch(path!, {
						method,
						headers: {
							'X-Banto-Client': 'banto',
							'Content-Type': 'application/json',
							Authorization: `Bearer ${token}`
						},
						body
					});
					if (!response.ok) throw new Error(`${method} ${path}: ${response.status}`);
					const text = await response.text();
					return text ? (JSON.parse(text) as Record<string, unknown>) : null;
				},
				[path, method, body === undefined ? undefined : JSON.stringify(body)] as const
			);
		const saved = () =>
			page.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/items' &&
					response.request().method() === 'POST'
			);
		// A client-side navigation to the empty create form, as a link does.
		const goToEmptyForm = () =>
			page.evaluate(() => {
				const link = document.createElement('a');
				link.href = '/items/new';
				document.body.append(link);
				link.click();
				link.remove();
			});
		const name = page.getByLabel('商品名');
		const price = page.getByRole('spinbutton', { name: /^価格/ });
		const unsaved = page.getByText('未保存の変更があります');

		try {
			await page.goto('/items');
			const source = (await api('/api/items', 'POST', {
				name: sourceName,
				price: 123,
				stock: 45
			}))!;
			const sourceId = String(source.id);
			createdIds.push(Number(source.id));
			const fromUrl = new RegExp(`/items/new[?]from=${sourceId}$`);

			await page.goto('/items');
			await chooseItemsMode(page, SERVER_MODE);
			await applyColumnFilter(page, '商品名', sourceName);
			const row = rowWithText(page, sourceName);
			await expect(row).toBeVisible();

			// The row menu: right-click, and Shift+F10 on the active cell.
			const menu = page.getByRole('menu', { name: `ID ${sourceId} の操作`, exact: true });
			await row.locator('[data-cell-field="id"]').click({ button: 'right' });
			await expect(menu.getByRole('menuitem')).toHaveText(['編集', '複製']);
			await page.keyboard.press('Escape');
			await expect(menu).toBeHidden();
			await page.keyboard.press('Shift+F10');
			await expect(menu).toBeVisible();
			await menu.getByRole('menuitem', { name: '複製', exact: true }).click();

			await expect(page).toHaveURL(fromUrl);
			await expect(name).toHaveValue(sourceName);
			await expect(price).toHaveValue('123');
			await expect(page.getByLabel('在庫')).toHaveValue('45');
			await expect(unsaved).toHaveCount(0);

			// An untouched copy is left without a question, and the empty form is empty.
			await goToEmptyForm();
			await expect(page).toHaveURL(/\/items\/new$/);
			await expect(name).toHaveValue('');
			expect(dialogs.messages).toEqual([]);

			// Edited: the same move asks once.
			await page.goto(`/items/new?from=${sourceId}`);
			await expect(name).toHaveValue(sourceName);
			await name.fill(copyName);
			dialogs.answer(true);
			await goToEmptyForm();
			await expect(page).toHaveURL(/\/items\/new$/);
			await expect(name).toHaveValue('');
			expect(dialogs.messages).toEqual([LEAVE_PROMPT]);

			// Save a changed copy: a new record, the source as it was.
			await page.goto(`/items/new?from=${sourceId}`);
			await expect(name).toHaveValue(sourceName);
			await name.fill(copyName);
			const created = saved();
			await page.getByRole('button', { name: '保存', exact: true }).click();
			const copy = (await (await created).json()) as { id: number; name: string };
			createdIds.push(copy.id);
			expect(copy.id).not.toBe(source.id);
			expect(copy.name).toBe(copyName);
			await expect(page).toHaveURL(/\/items$/);
			expect(await api(`/api/items/${sourceId}`, 'GET')).toMatchObject({
				name: sourceName,
				price: 123,
				stock: 45,
				version: source.version
			});

			// The drawer's button; with unsaved edits it asks first.
			await applyColumnFilter(page, '商品名', sourceName);
			const sourceRow = rowWithText(page, sourceName).filter({ hasNotText: copyName });
			const drawer = await openInDrawer(page, sourceRow, sourceId);
			await drawer.getByRole('spinbutton', { name: /^価格/ }).fill('999');
			dialogs.answer(false);
			await drawer.getByRole('button', { name: '複製', exact: true }).click();
			await expect.poll(() => dialogs.messages.length).toBe(2);
			await expect(drawer).toBeVisible();
			dialogs.answer(true);
			await drawer.getByRole('button', { name: '複製', exact: true }).click();
			await expect(page).toHaveURL(fromUrl);
			// The saved values, not the discarded edit; saving unchanged works.
			await expect(price).toHaveValue('123');
			const unchanged = saved();
			await page.getByRole('button', { name: '保存', exact: true }).click();
			createdIds.push(((await (await unchanged).json()) as { id: number }).id);
			await expect(page).toHaveURL(/\/items$/);

			// The full page's button.
			await page.goto(`/items/${sourceId}`);
			await page.getByRole('button', { name: '複製', exact: true }).click();
			await expect(page).toHaveURL(fromUrl);
			await expect(name).toHaveValue(sourceName);
			expect(dialogs.messages).toHaveLength(3);

			// No such source: not-found, never an empty form.
			for (const from of ['999999999', 'abc']) {
				await page.goto(`/items/new?from=${from}`);
				await expect(page.getByText('商品が見つかりません')).toBeVisible();
				await expect(name).toHaveCount(0);
			}
			await page.goto('/items');
			await clearColumnFilter(page, '商品名');
			// The client grid's row menu.
			await chooseItemsMode(page, CLIENT_MODE);
			await applyColumnFilter(page, '商品名', sourceName);
			// The unchanged copy has the same name: the row is picked by its id.
			await page
				.locator('[data-cell-field="id"]', { hasText: new RegExp(`^${sourceId}$`) })
				.click({ button: 'right' });
			await expect(menu).toBeVisible();
			await menu.getByRole('menuitem', { name: '複製', exact: true }).click();
			await expect(page).toHaveURL(fromUrl);
			await expect(name).toHaveValue(sourceName);
			await expect(price).toHaveValue('123');

			// From one source to another while the first is still being read: its
			// late answer must not reach the second one's form.
			const otherName = `${sourceName}-別`;
			const other = (await api('/api/items', 'POST', { name: otherName, price: 7, stock: 8 }))!;
			createdIds.push(Number(other.id));
			await goToEmptyForm();
			await expect(name).toHaveValue('');
			const held: Route[] = [];
			await page.route(`**/api/items/${sourceId}`, (route) => {
				// Only the read: the cleanup's DELETE must go through after a failure.
				if (route.request().method() !== 'GET') return route.fallback();
				held.push(route);
			});
			const goTo = (href: string) =>
				page.evaluate((href) => {
					const link = document.createElement('a');
					link.href = href;
					document.body.append(link);
					link.click();
					link.remove();
				}, href);
			await goTo(`/items/new?from=${sourceId}`);
			await expect.poll(() => held.length).toBe(1);
			await goTo(`/items/new?from=${String(other.id)}`);
			await expect(name).toHaveValue(otherName);
			const late = page.waitForResponse(
				(response) => new URL(response.url()).pathname === `/api/items/${sourceId}`
			);
			await held[0].continue();
			await (await late).finished();
			await page.unroute(`**/api/items/${sourceId}`);
			// Let the page take the answer in before looking.
			await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 200)));
			await expect(name).toHaveValue(otherName);
			await expect(price).toHaveValue('7');
			await expect(page.getByLabel('在庫')).toHaveValue('8');

			await page.goto('/items');
			await clearColumnFilter(page, '商品名');
			await chooseItemsMode(page, SERVER_MODE);
		} finally {
			dialogs.stop();
			// Keep the item count at its seed baseline for later scenarios.
			for (const id of createdIds) await api(`/api/items/${id}`, 'DELETE');
		}
	});

	test('3i. items: a delete is undone from its toast - one record, a bulk delete, an older server, a narrow screen, a logout (#1361)', async ({
		browser
	}) => {
		test.setTimeout(120_000);
		const NAME = `E2E元に戻す-${Date.now()}`;
		const confirmDialog = page.getByRole('alertdialog', { name: '削除の確認' });
		const formDelete = (on: Page) =>
			on.locator('.form-panel').getByRole('button', { name: '削除', exact: true });
		const deletedToast = (on: Page, text = '削除しました') =>
			on.locator('.toast').filter({ has: on.getByText(text, { exact: true }) });
		const undoOf = (toast: Locator) => toast.getByRole('button', { name: '元に戻す', exact: true });

		/** REST call with a page's session; the status instead of a throw. */
		async function api(
			method: string,
			path: string,
			body?: unknown,
			on: Page = page
		): Promise<{ status: number; body: Record<string, unknown> }> {
			return on.evaluate(
				async ({ method, path, body }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const res = await fetch(path, {
						method,
						headers: {
							'Content-Type': 'application/json',
							'X-Banto-Client': 'banto',
							Authorization: `Bearer ${token}`
						},
						body: body === undefined ? undefined : JSON.stringify(body)
					});
					const text = await res.text();
					let parsed: Record<string, unknown> = {};
					try {
						parsed = text === '' ? {} : (JSON.parse(text) as Record<string, unknown>);
					} catch {
						// Not JSON: only the status matters.
					}
					return { status: res.status, body: parsed };
				},
				{ method, path, body }
			);
		}
		/** Opens the record's page afresh and waits for the answer that says its delete can be undone. */
		async function openDetail(on: Page, id: string, name: string): Promise<void> {
			const answered = on.waitForResponse(
				(response) => new URL(response.url()).pathname === '/api/trash/resources'
			);
			await on.goto(`/items/${id}`);
			await answered;
			await expect(on.getByLabel('商品名')).toHaveValue(name);
		}

		await page.goto('/items');
		const ids: string[] = [];
		for (const suffix of ['A', 'B']) {
			const created = await api('POST', '/api/items', {
				name: `${NAME}-${suffix}`,
				price: 100,
				stock: 10
			});
			expect(created.status).toBe(200);
			ids.push(String(created.body.id));
		}
		const [idA, idB] = ids;
		const viewport = page.viewportSize();

		try {
			// (a) One record, from the detail page: no confirmation, and the toast
			// (with its button) is still there on the list the page went back to.
			const before = (await api('GET', `/api/items/${idA}`)).body;
			await openDetail(page, idA, `${NAME}-A`);
			await formDelete(page).click();
			await expect(page).toHaveURL(/\/items$/);
			await expect(confirmDialog).toHaveCount(0);
			await expect(deletedToast(page)).toBeVisible();
			expect((await api('GET', `/api/items/${idA}`)).status).toBe(404);
			await applyColumnFilter(page, '商品名', NAME);
			await expect(rowWithText(page, `${NAME}-A`)).toHaveCount(0);
			await expect(rowWithText(page, `${NAME}-B`)).toHaveCount(1);

			// The button is an ordinary one: the keyboard reaches and presses it.
			await undoOf(deletedToast(page)).focus();
			await expect(undoOf(deletedToast(page))).toBeFocused();
			await page.keyboard.press('Enter');
			await expect(page.getByText('元に戻しました', { exact: true })).toBeVisible();
			await expect(deletedToast(page)).toHaveCount(0);
			// The same record: id, values and version. The list shows it again.
			expect((await api('GET', `/api/items/${idA}`)).body).toEqual(before);
			await expect(rowWithText(page, `${NAME}-A`)).toHaveCount(1);

			// (b) A bulk delete keeps its confirmation; its toast restores every row
			// with one request.
			const grid = page.getByRole('grid').first();
			const bar = page.getByRole('group', { name: '一括操作' });
			const headerBox = grid.getByRole('checkbox', { name: /をすべて選択/ });
			await expect(async () => {
				if (!(await headerBox.isChecked())) await headerBox.click({ timeout: 1000 });
				await expect(bar).toContainText('2件を選択中', { timeout: 1000 });
			}).toPass({ timeout: 30_000 });
			await bar.getByRole('button', { name: '2件を削除' }).click();
			const bulkDialog = page.getByRole('alertdialog', { name: '選んだ行を削除' });
			await expect(bulkDialog.getByText('選んだ2件を削除しますか？')).toBeVisible();
			await bulkDialog.getByRole('button', { name: '削除', exact: true }).click();
			const bulkToast = deletedToast(page, '2件を削除しました');
			await expect(bulkToast).toBeVisible();
			await expect(rowWithText(page, NAME)).toHaveCount(0);
			const restores: string[] = [];
			const onRequest = (request: { url(): string; postData(): string | null }): void => {
				if (new URL(request.url()).pathname === '/api/items/restore') {
					restores.push(request.postData() ?? '');
				}
			};
			page.on('request', onRequest);
			await undoOf(bulkToast).click();
			await expect(page.getByText('2件を元に戻しました', { exact: true })).toBeVisible();
			page.off('request', onRequest);
			expect(restores).toHaveLength(1);
			expect((JSON.parse(restores[0]) as { trashIds: number[] }).trashIds).toHaveLength(2);
			await expect(rowWithText(page, NAME)).toHaveCount(2);
			await clearColumnFilter(page, '商品名');

			// (c) Unsaved input: undo would not bring it back, so the delete asks
			// first and says so. Cancelled: nothing is deleted.
			await openDetail(page, idB, `${NAME}-B`);
			await page.getByLabel('価格').fill('123');
			await formDelete(page).click();
			await expect(
				confirmDialog.getByText('保存していない入力は戻りません。', { exact: false })
			).toBeVisible();
			await confirmDialog.getByRole('button', { name: 'キャンセル', exact: true }).click();
			await expect(confirmDialog).toBeHidden();
			expect((await api('GET', `/api/items/${idB}`)).status).toBe(200);
			await page.getByLabel('価格').fill('100');

			// (d) A server without the "which resources" endpoint (an older one):
			// the confirmation is back. The delete's answer still carries the trash
			// id here, so its toast offers undo.
			await page.route('**/api/trash/resources', (route) =>
				route.fulfill({ status: 404, contentType: 'text/plain', body: 'Not Found' })
			);
			try {
				await openDetail(page, idB, `${NAME}-B`);
				await formDelete(page).click();
				await expect(
					confirmDialog.getByText(`「${NAME}-B」を削除しますか？`, { exact: true })
				).toBeVisible();
				await confirmDialog.getByRole('button', { name: '削除', exact: true }).click();
				await expect(page).toHaveURL(/\/items$/);
				await undoOf(deletedToast(page)).click();
				await expect(page.getByText('元に戻しました', { exact: true })).toBeVisible();
				expect((await api('GET', `/api/items/${idB}`)).status).toBe(200);
			} finally {
				await page.unroute('**/api/trash/resources');
			}

			// (e) From the keyboard the delete is confirmed: its toast may be out of
			// reach before it goes.
			await openDetail(page, idA, `${NAME}-A`);
			await formDelete(page).focus();
			await page.keyboard.press('Enter');
			await expect(
				confirmDialog.getByText(
					`「${NAME}-A」を削除しますか？ 削除したデータはごみ箱に入り、元に戻せます。`,
					{ exact: true }
				)
			).toBeVisible();
			await confirmDialog.getByRole('button', { name: 'キャンセル', exact: true }).click();
			await expect(confirmDialog).toBeHidden();

			// (e2) The trash id header never reaches the page (a proxy that drops
			// it): known from the first answer, so the first delete is confirmed.
			const withoutTrashId = async (route: Route): Promise<string | undefined> => {
				const response = await route.fetch();
				const { 'x-banto-trash-id': hidden, ...headers } = response.headers();
				await route.fulfill({ status: response.status(), headers, body: await response.body() });
				return hidden;
			};
			await page.route(
				'**/api/trash/resources',
				async (route) => void (await withoutTrashId(route))
			);
			try {
				await openDetail(page, idA, `${NAME}-A`);
				await formDelete(page).click();
				await expect(
					confirmDialog.getByText(`「${NAME}-A」を削除しますか？`, { exact: true })
				).toBeVisible();
				await confirmDialog.getByRole('button', { name: 'キャンセル', exact: true }).click();
				await expect(confirmDialog).toBeHidden();
			} finally {
				await page.unroute('**/api/trash/resources');
			}

			// (e3) Only the delete's own answer loses it: the notice says that undo
			// was not available, and the confirmation is back for the next one.
			let hiddenId = 0;
			await page.route(`**/api/items/${idA}?*`, async (route) => {
				if (route.request().method() !== 'DELETE') return route.fallback();
				hiddenId = Number(await withoutTrashId(route));
			});
			try {
				await openDetail(page, idA, `${NAME}-A`);
				await formDelete(page).click();
				await expect(page).toHaveURL(/\/items$/);
				await expect(
					page.getByText('「元に戻す」は使えませんでした。', { exact: false })
				).toBeVisible();
				await expect(page.getByRole('button', { name: '元に戻す', exact: true })).toHaveCount(0);
				expect(hiddenId).toBeGreaterThan(0);
				expect((await api('POST', '/api/items/restore', { trashIds: [hiddenId] })).status).toBe(
					200
				);
				await page.goBack();
				// By role: the list's own "商品名" column is there until it is gone.
				await expect(page.getByRole('textbox', { name: '商品名' })).toHaveValue(`${NAME}-A`);
				await formDelete(page).click();
				await expect(
					confirmDialog.getByText(`「${NAME}-A」を削除しますか？`, { exact: true })
				).toBeVisible();
				await confirmDialog.getByRole('button', { name: 'キャンセル', exact: true }).click();
				await expect(confirmDialog).toBeHidden();
			} finally {
				await page.unroute(`**/api/items/${idA}?*`);
			}

			// (f) 390px: the toast and its buttons stay inside the screen.
			await page.setViewportSize({ width: 390, height: 800 });
			await openDetail(page, idA, `${NAME}-A`);
			await formDelete(page).click();
			await expect(page).toHaveURL(/\/items$/);
			const narrowToast = deletedToast(page);
			await expect(narrowToast).toBeVisible();
			for (const part of [narrowToast, undoOf(narrowToast)]) {
				const box = (await part.boundingBox())!;
				expect(box.x).toBeGreaterThanOrEqual(0);
				expect(box.x + box.width).toBeLessThanOrEqual(390);
			}
			expect(
				await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
			).toBe(true);
			await undoOf(narrowToast).click();
			await expect(page.getByText('元に戻しました', { exact: true })).toBeVisible();
			if (viewport) await page.setViewportSize(viewport);

			// (g) A logout takes the toast away: the next person cannot restore in
			// this one's name. (A context of its own - the shared page stays logged in.)
			const context = await browser.newContext({ reducedMotion: 'reduce' });
			const other = await context.newPage();
			try {
				await other.goto('/login');
				await other.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
				await other.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
				await other.getByRole('button', { name: 'ログイン' }).click();
				await expect(other).toHaveURL(/\/dashboard$/);
				await openDetail(other, idA, `${NAME}-A`);
				await formDelete(other).click();
				await expect(other).toHaveURL(/\/items$/);
				await expect(undoOf(deletedToast(other))).toBeVisible();
				await logout(other);
				await expect(other).toHaveURL(/\/login$/);
				await expect(other.getByRole('button', { name: '元に戻す', exact: true })).toHaveCount(0);
				// Not restored by leaving: the record is still in the trash.
				expect((await api('GET', `/api/items/${idA}`)).status).toBe(404);
			} finally {
				await context.close();
			}
		} finally {
			if (viewport) await page.setViewportSize(viewport);
			// Keep the item count at its seed baseline for later scenarios.
			for (const id of ids) await api('DELETE', `/api/items/${id}`);
		}
	});

	test('3j. trash: an administrator restores and deletes forever from the trash screen, by keyboard and on a narrow screen; an editor cannot (#1361)', async ({
		browser
	}) => {
		test.setTimeout(120_000);
		const NAME = `E2Eごみ箱-${Date.now()}`;
		const EDITOR = `e2e-trash-editor-${Date.now()}`;

		/** REST call with the shared page's session; the status instead of a throw. */
		async function api(
			method: string,
			path: string,
			body?: unknown
		): Promise<{ status: number; body: Record<string, unknown> }> {
			return page.evaluate(
				async ({ method, path, body }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const res = await fetch(path, {
						method,
						headers: {
							'Content-Type': 'application/json',
							'X-Banto-Client': 'banto',
							Authorization: `Bearer ${token}`
						},
						body: body === undefined ? undefined : JSON.stringify(body)
					});
					const parsed = (await res.json().catch(() => ({}))) as Record<string, unknown>;
					return { status: res.status, body: parsed };
				},
				{ method, path, body }
			);
		}
		const grid = page.getByRole('grid', { name: 'ごみ箱の一覧' });
		const bar = page.getByRole('group', { name: '一括操作' });
		const restoreButton = bar.getByRole('button', { name: '元に戻す', exact: true });
		const purgeButton = bar.getByRole('button', { name: '完全に消す', exact: true });
		const purgeDialog = page.getByRole('alertdialog', { name: '完全に消しますか？' });
		const search = page.getByRole('searchbox', { name: '名前を検索' });
		/** Selects the row with `text` by its checkbox. */
		async function select(text: string): Promise<void> {
			await rowWithText(page, text).getByRole('checkbox').click();
			await expect(rowWithText(page, text).getByRole('checkbox')).toBeChecked();
		}

		await page.goto('/items');
		const ids: Record<string, string> = {};
		for (const suffix of ['A', 'B', 'C']) {
			const created = await api('POST', '/api/items', {
				name: `${NAME}-${suffix}`,
				price: 100,
				stock: 10
			});
			expect(created.status).toBe(200);
			ids[suffix] = String(created.body.id);
		}
		for (const id of Object.values(ids)) {
			expect((await api('DELETE', `/api/items/${id}`)).status).toBe(204);
		}
		const viewport = page.viewportSize();

		try {
			await page.getByRole('link', { name: 'ごみ箱', exact: true }).click();
			await expect(page).toHaveURL(/\/trash$/);
			await search.fill(NAME);
			await expect(page.getByTestId('trash-count')).toHaveText('3件');
			await expect(rowWithText(page, `${NAME}-A`)).toContainText('商品');
			await expect(rowWithText(page, `${NAME}-A`)).toContainText(ADMIN_USERNAME);
			// The resource filter.
			await page.getByRole('combobox', { name: 'リソース' }).selectOption('items');
			await expect(page.getByTestId('trash-count')).toHaveText('3件');

			// A failed read is said once, on the page: no toast beside it.
			const failTrashList = (url: URL) => url.pathname === '/api/trash/list';
			await page.route(failTrashList, (route) =>
				route.fulfill({
					status: 500,
					contentType: 'application/json',
					body: JSON.stringify({ kind: 'other', message: 'e2e: trash list failed' })
				})
			);
			await page.getByRole('button', { name: '再読み込み', exact: true }).click();
			await expect(
				page.getByRole('alert').filter({ hasText: 'e2e: trash list failed' })
			).toBeVisible();
			await expect(
				page.locator('.toast').filter({ hasText: 'e2e: trash list failed' })
			).toHaveCount(0);
			await page.unroute(failTrashList);
			await page.getByRole('button', { name: '再読み込み', exact: true }).click();
			await expect(page.getByTestId('trash-count')).toHaveText('3件');

			// (a) The keyboard alone: Space selects the active row, Tab reaches the
			// button, Enter restores. The focus stays on the list.
			await search.fill(`${NAME}-A`);
			await expect(page.getByTestId('trash-count')).toHaveText('1件');
			await grid.focus();
			await page.keyboard.press('Space');
			await expect(bar).toContainText('1件を選択中');
			for (let step = 0; step < 20; step += 1) {
				if (await restoreButton.evaluate((button) => button === document.activeElement)) break;
				await page.keyboard.press('Tab');
			}
			await expect(restoreButton).toBeFocused();
			await page.keyboard.press('Enter');
			await expect(page.getByText('1件を元に戻しました', { exact: true })).toBeVisible();
			await expect(page.getByTestId('trash-count')).toHaveText('0件');
			await expect(bar).toHaveCount(0);
			await expect(grid).toBeFocused();
			expect((await api('GET', `/api/items/${ids.A}`)).status).toBe(200);

			// (b) Someone else was first (404), and a connection that drops: said as
			// they are, nothing claimed to have worked.
			await search.fill(`${NAME}-B`);
			await expect(page.getByTestId('trash-count')).toHaveText('1件');
			await page.route('**/api/items/restore', (route) =>
				route.fulfill({
					status: 404,
					json: { kind: 'not_found', resource: 'trash', id: '0' }
				})
			);
			await select(`${NAME}-B`);
			await restoreButton.click();
			await expect(
				page.getByText(
					'「商品」の1件は元に戻せませんでした。もう戻されたか、完全に消されています。'
				)
			).toBeVisible();
			await page.unroute('**/api/items/restore');
			await page.route('**/api/trash/purge', (route) => route.abort());
			await expect(restoreButton).not.toHaveAttribute('aria-disabled', 'true');
			await purgeButton.click();
			await purgeDialog.getByRole('button', { name: '完全に消す', exact: true }).click();
			await expect(page.getByText('完全に消せたか分かりません。', { exact: false })).toBeVisible();
			await page.unroute('**/api/trash/purge');

			// (c) Delete forever asks first, with the count; cancelled, nothing goes.
			await expect(purgeButton).not.toHaveAttribute('aria-disabled', 'true');
			await purgeButton.click();
			await expect(
				purgeDialog.getByText('1件を完全に消します。元に戻せません。', { exact: true })
			).toBeVisible();
			await purgeDialog.getByRole('button', { name: 'キャンセル', exact: true }).click();
			await expect(purgeDialog).toBeHidden();
			await expect(rowWithText(page, `${NAME}-B`)).toHaveCount(1);
			await purgeButton.click();
			await purgeDialog.getByRole('button', { name: '完全に消す', exact: true }).click();
			await expect(page.getByText('1件を完全に消しました', { exact: true })).toBeVisible();
			await expect(page.getByTestId('trash-count')).toHaveText('0件');
			expect((await api('GET', `/api/items/${ids.B}`)).status).toBe(404);

			// (d) The audit log names both in words.
			await page.goto('/audit-log');
			await applyColumnFilter(page, 'アクション', 'purge');
			await expect(page.getByRole('gridcell', { name: '完全に削除' }).first()).toBeVisible();
			await clearColumnFilter(page, 'アクション');
			await applyColumnFilter(page, 'アクション', 'restore');
			await expect(page.getByRole('gridcell', { name: '復元' }).first()).toBeVisible();

			// (e) 390px: the screen itself does not scroll sideways, and the
			// buttons are inside it.
			await page.setViewportSize({ width: 390, height: 800 });
			await page.goto('/trash');
			await search.fill(`${NAME}-C`);
			await expect(page.getByTestId('trash-count')).toHaveText('1件');
			await grid.focus();
			await page.keyboard.press('Space');
			for (const button of [restoreButton, purgeButton]) {
				const box = (await button.boundingBox())!;
				expect(box.x).toBeGreaterThanOrEqual(0);
				expect(box.x + box.width).toBeLessThanOrEqual(390);
			}
			expect(
				await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
			).toBe(true);
			if (viewport) await page.setViewportSize(viewport);

			// (f) An editor: no nav entry, and the URL leads away.
			expect(
				(
					await api('POST', '/api/users', {
						username: EDITOR,
						password: VIEWER_PASSWORD,
						displayName: EDITOR,
						role: 'editor'
					})
				).status
			).toBe(200);
			const context = await browser.newContext({ reducedMotion: 'reduce' });
			const other = await context.newPage();
			try {
				await other.goto('/login');
				await other.getByLabel('ユーザー名').fill(EDITOR);
				await other.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
				await other.getByRole('button', { name: 'ログイン' }).click();
				await expect(other).toHaveURL(/\/dashboard$/);
				await expect(other.getByRole('link', { name: '商品', exact: true })).toBeVisible();
				await expect(other.getByRole('link', { name: 'ごみ箱', exact: true })).toHaveCount(0);
				await other.goto('/trash');
				await expect(other).toHaveURL(/\/dashboard$/);
			} finally {
				await context.close();
			}
		} finally {
			if (viewport) await page.setViewportSize(viewport);
			await page.unroute('**/api/items/restore');
			await page.unroute('**/api/trash/purge');
			const users = (await api('GET', '/api/users')).body as unknown as
				{ id: number; username: string }[] | { rows: { id: number; username: string }[] };
			const editor = (Array.isArray(users) ? users : users.rows).find(
				(user) => user.username === EDITOR
			);
			if (editor) await api('DELETE', `/api/users/${editor.id}`);
			// Keep the item count at its seed baseline for later scenarios.
			for (const id of Object.values(ids)) await api('DELETE', `/api/items/${id}`);
		}
	});

	test('4. CSV export downloads a UTF-8-BOM CSV file', async () => {
		await page.goto('/items');

		const downloadPromise = page.waitForEvent('download');
		await chooseItemsMoreAction(page, 'その他の操作', 'CSVエクスポート');
		const download = await downloadPromise;

		expect(download.suggestedFilename()).toMatch(/^items-\d{8}-\d{4}\.csv$/);
		const filePath = await download.path();
		expect(filePath).not.toBeNull();

		// csvForExcel (packages/grid-svelte/src/core/csv.ts) prefixes a UTF-8
		// BOM so Excel on Japanese Windows opens the file without mojibake -
		// verify the actual downloaded bytes, not just the in-app helper.
		const firstBytes = fs.readFileSync(filePath!).subarray(0, 3);
		expect(Buffer.from(firstBytes)).toEqual(Buffer.from([0xef, 0xbb, 0xbf]));
	});

	// #1354: only the selected rows, in the list's order. The answers of the read
	// are narrowed to show the "not included" notices without touching the data.
	test('4a. items: export only the selected rows; rows that are gone are reported', async () => {
		await page.goto('/items');
		const exportedIds = async (download: Download) => {
			const lines = fs
				.readFileSync((await download.path())!, 'utf-8')
				.trim()
				.split(/\r?\n/);
			return lines.slice(1).map((line) => line.split(',')[0]);
		};
		// Client mode (every row loaded): the same item, the same file.
		await chooseItemsMode(page, CLIENT_MODE);
		const clientRow = page
			.getByRole('row')
			.filter({ has: page.locator('[data-resource-open]') })
			.nth(1);
		const clientId = await rowItemId(clientRow);
		await expect(async () => {
			await clientRow.getByRole('checkbox').check({ timeout: 1000 });
			await expect(page.getByRole('group', { name: '一括操作' })).toContainText('1件を選択中', {
				timeout: 1000
			});
		}).toPass();
		const clientDownload = page.waitForEvent('download');
		await chooseItemsMoreAction(page, 'その他の操作', '選択した1件をCSVエクスポート');
		expect(await exportedIds(await clientDownload)).toEqual([clientId]);
		// A change of mode drops the selection.
		await chooseItemsMode(page, SERVER_MODE);
		const rows = page.getByRole('row').filter({ has: page.locator('[data-resource-open]') });
		const bar = page.getByRole('group', { name: '一括操作' });
		const more = page.getByRole('button', { name: 'その他の操作', exact: true });
		const selectedItem = page.getByRole('menuitem', { name: /選択した.*CSVエクスポート/ });

		// Nothing selected: only the export of the whole list.
		await expect(rows.nth(2)).toBeVisible();
		await more.click();
		await expect(
			page.getByRole('menuitem', { name: 'CSVエクスポート', exact: true })
		).toBeVisible();
		await expect(selectedItem).toHaveCount(0);
		await page.keyboard.press('Escape');

		const first = await rowItemId(rows.nth(0));
		const third = await rowItemId(rows.nth(2));
		// Picked from the bottom up: the file still follows the list.
		await expect(async () => {
			await rows.nth(2).getByRole('checkbox').check({ timeout: 1000 });
			await rows.nth(0).getByRole('checkbox').check({ timeout: 1000 });
			await expect(bar).toContainText('2件を選択中', { timeout: 1000 });
		}).toPass();

		let downloadPromise = page.waitForEvent('download');
		await chooseItemsMoreAction(page, 'その他の操作', '選択した2件をCSVエクスポート');
		expect(await exportedIds(await downloadPromise)).toEqual([first, third]);
		await expect(page.getByText('選択した2件をエクスポートしました')).toBeVisible();
		// The selection stays.
		await expect(bar).toContainText('2件を選択中');

		// One of the two is no longer in what the list's conditions match.
		let keep = 1;
		await page.route('**/api/items/list', async (route) => {
			const response = await route.fetch();
			const body = (await response.json()) as { rows: { id: number }[] };
			const left = body.rows.filter((row) => String(row.id) === first).slice(0, keep);
			await route.fulfill({ response, json: { rows: left, totalCount: left.length } });
		});
		downloadPromise = page.waitForEvent('download');
		await chooseItemsMoreAction(page, 'その他の操作', '選択した2件をCSVエクスポート');
		expect(await exportedIds(await downloadPromise)).toEqual([first]);
		await expect(page.getByText('選択した行のうち1件は')).toBeVisible();

		// Neither is: a notice, and no file.
		keep = 0;
		let downloads = 0;
		const countDownload = () => {
			downloads += 1;
		};
		page.on('download', countDownload);
		await chooseItemsMoreAction(page, 'その他の操作', '選択した2件をCSVエクスポート');
		await expect(page.getByText('CSV を出力しませんでした')).toBeVisible();
		expect(downloads).toBe(0);
		page.off('download', countDownload);
		await page.unroute('**/api/items/list');

		await bar.getByRole('button', { name: '選択を解除' }).click();
		await expect(bar).toHaveCount(0);
	});

	test('4a1. items: rows selected across the server window all reach the CSV, in the list order', async () => {
		await page.goto('/items');
		await chooseItemsMode(page, SERVER_MODE);
		const grid = page.getByRole('grid');
		const rows = page.getByRole('row').filter({ has: page.locator('[data-resource-open]') });
		const bar = page.getByRole('group', { name: '一括操作' });
		// ID descending, so that the file's order is the list's, not the ids'.
		const idHeader = page.getByRole('columnheader', { name: 'ID' });
		await expect(rows.nth(2)).toBeVisible();
		for (const order of ['ascending', 'descending']) {
			await idHeader.getByText('ID', { exact: true }).click();
			await expect(idHeader).toHaveAttribute('aria-sort', order);
		}
		const scrollTo = (ratio: number) =>
			grid.evaluate((element, ratio) => {
				element.scrollTop = (element.scrollHeight - element.clientHeight) * ratio;
			}, ratio);
		const picked: string[] = [];
		const pick = async (row: Locator) => {
			await expect(row).toBeVisible();
			const id = await rowItemId(row);
			await row.getByRole('checkbox').check();
			picked.push(id);
			await expect(bar).toContainText(`${picked.length}件を選択中`);
		};
		await scrollTo(0);
		await expect.poll(async () => Number(await rowItemId(rows.nth(0)))).toBeGreaterThan(900);
		const firstId = await rowItemId(rows.nth(0));
		const rowById = (id: string) =>
			rows.filter({
				has: page.locator('[data-cell-field="id"]', { hasText: new RegExp(`^${id}$`) })
			});
		// The end of the list first, then the middle, then the top: the order of
		// selection is not the order of the list.
		await scrollTo(1);
		await expect.poll(async () => Number(await rowItemId(rows.last()))).toBeLessThan(10);
		await expect(rowById(firstId)).toHaveCount(0);
		await pick(rows.last());
		await scrollTo(0.5);
		await expect
			.poll(async () => Number(await rowItemId(rows.nth(5))))
			.toBeLessThan(Number(firstId) - 300);
		await pick(rows.nth(5));
		await scrollTo(0);
		await expect(rowById(firstId)).toBeVisible();
		await pick(rows.nth(1));
		await pick(rows.nth(0));
		// The other two rows are far outside the rendered window by now.
		await expect(rowById(picked[0])).toHaveCount(0);
		await expect(rowById(picked[1])).toHaveCount(0);

		const download = page.waitForEvent('download');
		await chooseItemsMoreAction(page, 'その他の操作', '選択した4件をCSVエクスポート');
		const [header, ...lines] = fs
			.readFileSync((await (await download).path())!, 'utf-8')
			.replace(/^\uFEFF/, '')
			.trim()
			.split(/\r?\n/)
			.map((line) => line.split(','));
		const expected = [...picked].sort((a, b) => Number(b) - Number(a));
		expect(lines.map((cells) => cells[0])).toEqual(expected);
		for (const cells of lines) {
			const record = await page.evaluate(async (id) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const response = await fetch(`/api/items/${id}`, {
					headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
				});
				return (await response.json()) as { name: string; price: number; stock: number };
			}, cells[0]);
			const cell = (label: string) => cells[header.indexOf(label)];
			expect([cell('name'), cell('price'), cell('stock')]).toEqual([
				record.name,
				String(record.price),
				String(record.stock)
			]);
		}

		await bar.getByRole('button', { name: '選択を解除' }).click();
		await expect(bar).toHaveCount(0);
		// Back to the unsorted list for the scenarios that follow.
		await idHeader.getByText('ID', { exact: true }).click();
		await expect(idHeader).not.toHaveAttribute('aria-sort', /ending/);
	});

	test('4a2. items: bulk edit on the real server writes the values and a history row for each record (#1362)', async () => {
		const NAME = `E2Eまとめて編集-${Date.now()}`;
		await page.goto('/items');
		// The same session as the page, for setting up, checking and cleaning up.
		const api = (method: string, path: string, body?: unknown) =>
			page.evaluate(
				async ({ method, path, body }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const res = await fetch(path, {
						method,
						headers: {
							'Content-Type': 'application/json',
							'X-Banto-Client': 'banto',
							Authorization: `Bearer ${token}`
						},
						body: body === undefined ? undefined : JSON.stringify(body)
					});
					const text = await res.text();
					return {
						status: res.status,
						body: (text === '' ? {} : JSON.parse(text)) as Record<string, unknown>
					};
				},
				{ method, path, body }
			);
		const ids: string[] = [];
		try {
			for (const suffix of ['A', 'B']) {
				const created = await api('POST', '/api/items', {
					name: `${NAME}-${suffix}`,
					price: 100,
					stock: 10
				});
				expect(created.status).toBe(200);
				ids.push(String(created.body.id));
			}
			await page.goto('/items');
			await applyColumnFilter(page, '商品名', NAME);
			await expect(rowWithText(page, NAME)).toHaveCount(2);
			const bar = page.getByRole('group', { name: '一括操作' });
			const headerBox = page
				.getByRole('grid')
				.first()
				.getByRole('checkbox', { name: /をすべて選択/ });
			await expect(async () => {
				if (!(await headerBox.isChecked())) await headerBox.click({ timeout: 1000 });
				await expect(bar).toContainText('2件を選択中', { timeout: 1000 });
			}).toPass({ timeout: 30_000 });

			await bar.getByRole('button', { name: 'まとめて編集' }).click();
			const dialog = page.getByRole('dialog', { name: 'まとめて編集' });
			await dialog.getByRole('checkbox', { name: '在庫' }).check();
			await dialog.getByRole('spinbutton', { name: '在庫' }).fill('77');
			await dialog.getByRole('button', { name: '2件を更新' }).click();
			await expect(page.getByText('2件を更新しました', { exact: true })).toBeVisible();
			await expect(dialog).toBeHidden();
			await clearColumnFilter(page, '商品名');

			for (const id of ids) {
				const after = (await api('GET', `/api/items/${id}`)).body;
				expect(after).toMatchObject({ price: 100, stock: 77, version: 2 });
			}
			// One `update` row per record, with what changed (the record's history).
			for (const id of ids) {
				await page.goto(`/items?id=${id}`);
				const drawer = page.getByRole('dialog');
				await drawer.getByRole('tab', { name: '履歴', exact: true }).click();
				const history = drawer.getByRole('table', { name: /履歴/ });
				await expect(history.getByRole('cell', { name: '更新', exact: true })).toHaveCount(1);
				await expect(history).toContainText('77');
				await page.keyboard.press('Escape');
				await expect(drawer).toBeHidden();
			}
		} finally {
			// Keep the item count at its seed baseline for later scenarios.
			for (const id of ids) await api('DELETE', `/api/items/${id}`);
		}
	});

	test('4b. CSV import: the preview shows the first 10 rows, new/update labels, and cancel imports nothing', async () => {
		await page.goto('/items');

		// 12 data rows: 11 new (no id) + 1 update (id 1) -> over the 10-row
		// preview limit (issue #218). Cancelled below, never executed, so no
		// later scenario's data changes.
		const lines = ['id,name,price,stock', '1,プレビュー更新,150,7'];
		for (let i = 1; i <= 11; i++) lines.push(`,プレビュー新規${i},${100 + i},${i}`);
		await page.locator('input[type="file"][accept=".csv,.txt"]').setInputFiles({
			name: 'preview.csv',
			mimeType: 'text/csv',
			buffer: Buffer.from(lines.join('\n'), 'utf-8')
		});

		const panel = page.locator('section.import-panel');
		await expect(panel).toBeVisible();
		await expect(panel.getByText('新規 11件 / 更新 1件 / エラー 0件（全12行）')).toBeVisible();
		// Issue #553: the import rules sit in the confirmation panel itself
		// (production build too, where the page-level annotation is gone).
		await expect(panel.getByTestId('import-rules')).toContainText(
			'1件でもエラーがあると全体が取り消されます'
		);
		await expect(panel.getByText('全12行中 先頭10行を表示')).toBeVisible();
		const table = panel.getByRole('table', { name: '取込内容のプレビュー（先頭の行）' });
		// header row + 10 shown rows (the 12-row file is cut at the limit)
		await expect(table.getByRole('row')).toHaveCount(11);
		await expect(table.getByRole('row', { name: /更新.*プレビュー更新/ })).toBeVisible();
		await expect(table.getByRole('cell', { name: '新規', exact: true }).first()).toBeVisible();
		await expect(table.getByText('プレビュー新規9')).toBeVisible();
		await expect(table.getByText('プレビュー新規10')).toHaveCount(0);
		await expect(panel.getByText('1件は既存レコードの更新です', { exact: false })).toBeVisible();

		await panel.getByRole('button', { name: 'キャンセル' }).click();
		await expect(panel).toHaveCount(0);
	});

	// #1327: Excel on Japanese Windows saves "CSV (comma delimited)" as Shift_JIS.
	test('4b2. CSV import: a Shift_JIS file is read as such and the panel says so', async () => {
		await page.goto('/items');

		// The name is the CP932 bytes of 商品～①髙 (Node has no Shift_JIS encoder).
		await page.locator('input[type="file"][accept=".csv,.txt"]').setInputFiles({
			name: 'sjis.csv',
			mimeType: 'text/csv',
			buffer: Buffer.concat([
				Buffer.from('name,price,stock\r\n'),
				Buffer.from('8fa4956981608740fbfc', 'hex'),
				Buffer.from(',100,1\r\n')
			])
		});

		const panel = page.locator('section.import-panel');
		await expect(panel.getByText('Shift_JIS として読み込みました')).toBeVisible();
		await expect(panel.getByRole('cell', { name: '商品～①髙' })).toBeVisible();
		await panel.getByRole('button', { name: 'キャンセル' }).click();
		await expect(panel).toHaveCount(0);
	});

	// #1327: reading a file is async, and so is running an import. `File.arrayBuffer`
	// is replaced in the page (by file name) and the import API is held by a route;
	// both are undone at the end.
	test('4b3. CSV import: a preview never outlives a new selection, and no file is taken while an import runs', async () => {
		await page.goto('/items');
		const fileInput = page.locator('input[type="file"][accept=".csv,.txt"]');
		const panel = page.locator('section.import-panel');
		const runButton = panel.getByRole('button', { name: 'インポート実行' });
		const csv = (name: string) => ({
			name,
			mimeType: 'text/csv',
			buffer: Buffer.from(`name,price,stock\n${name},100,1`, 'utf-8')
		});

		await page.evaluate(() => {
			const original = File.prototype.arrayBuffer;
			const w = window as unknown as {
				a1bFailRead?: () => void;
				a1bRestoreRead?: () => void;
			};
			File.prototype.arrayBuffer = function (this: File) {
				if (this.name !== 'held.csv') return original.call(this);
				return new Promise<ArrayBuffer>((_resolve, reject) => {
					w.a1bFailRead = () => reject(new Error('e2e-read-error'));
				});
			};
			w.a1bRestoreRead = () => {
				File.prototype.arrayBuffer = original;
			};
		});

		let release = () => {};
		const held = new Promise<void>((resolve) => (release = resolve));
		const importUrl = '**/api/items/import';
		try {
			// While the second file is being read, the first one's preview is gone.
			await fileInput.setInputFiles(csv('first.csv'));
			await expect(runButton).toBeEnabled();
			await fileInput.setInputFiles(csv('held.csv'));
			await expect(panel).toHaveCount(0);

			// The read fails: it is reported, and the old preview does not come back.
			await page.evaluate(() => (window as unknown as { a1bFailRead: () => void }).a1bFailRead());
			await expect(
				page.getByText('ファイルを読み込めませんでした（e2e-read-error）', { exact: false })
			).toBeVisible();
			await expect(panel).toHaveCount(0);

			// While an import runs, another file cannot be selected. The request is
			// answered here, so nothing is written.
			await page.route(importUrl, async (route) => {
				await held;
				await route.fulfill({
					json: { created: 0, updated: 0, errors: [{ row: 0, message: 'e2e-held' }] }
				});
			});
			await fileInput.setInputFiles(csv('running.csv'));
			await runButton.click();
			await expect(fileInput).toBeDisabled();
			// The handler refuses it too, not only the disabled control.
			const left = await fileInput.evaluate((input: HTMLInputElement) => {
				const files = new DataTransfer();
				files.items.add(new File(['name,price,stock\nlate,1,1'], 'late.csv'));
				input.files = files.files;
				input.dispatchEvent(new Event('change', { bubbles: true }));
				return input.files?.length;
			});
			expect(left).toBe(0); // the handler ran (it empties the input)
			await expect(panel.getByRole('heading', { name: 'running.csv' })).toBeVisible();
			release();
			await expect(panel.getByText('e2e-held', { exact: false })).toBeVisible();
			await expect(fileInput).toBeEnabled();
			await panel.getByRole('button', { name: 'キャンセル' }).click();
		} finally {
			release();
			await page.unroute(importUrl);
			await page.evaluate(() =>
				(window as unknown as { a1bRestoreRead: () => void }).a1bRestoreRead()
			);
		}
	});

	// The page in the old session must not report into the new one (as bulk delete).
	test('4b4. CSV import: a result that arrives after a new login is not shown to the new session', async ({
		browser
	}) => {
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const other = await context.newPage();
		let release = () => {};
		const held = new Promise<void>((resolve) => (release = resolve));
		const login = async () => {
			await other.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await other.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await other.getByRole('button', { name: 'ログイン' }).click();
			await expect(other).toHaveURL(/\/dashboard$/);
		};
		try {
			await other.goto('/login');
			await login();
			// Client-side navigation from here on: a reload would drop the old page.
			await other.getByRole('link', { name: '商品', exact: true }).first().click();
			// Answered here, so nothing is written.
			await other.route('**/api/items/import', async (route) => {
				await held;
				await route.fulfill({ json: { created: 7, updated: 0, errors: [] } });
			});
			await other.locator('input[type="file"][accept=".csv,.txt"]').setInputFiles({
				name: 'old-session.csv',
				mimeType: 'text/csv',
				buffer: Buffer.from('name,price,stock\nold,100,1', 'utf-8')
			});
			const sent = other.waitForRequest('**/api/items/import');
			await other.getByRole('button', { name: 'インポート実行' }).click();
			await sent;

			await logout(other);
			await expect(other).toHaveURL(/\/login/);
			await login();
			const answered = other.waitForResponse('**/api/items/import');
			release();
			await (await answered).finished();
			// A notification would be on screen by now. Counted once: a retrying
			// `toHaveCount(0)` would just wait until it closes by itself.
			await other.waitForTimeout(1_000);
			expect(await other.getByText('インポートしました').count()).toBe(0);
		} finally {
			release();
			await context.close();
		}
	});

	// #1325: the export reads page by page; a read still running when the session
	// changes owner asks for no further page and saves and reports nothing.
	test('4b5. CSV export: a read that outlives its session stops without a file or a notification', async ({
		browser
	}) => {
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const other = await context.newPage();
		let release = () => {};
		const held = new Promise<void>((resolve) => (release = resolve));
		const login = async () => {
			await other.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await other.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await other.getByRole('button', { name: 'ログイン' }).click();
			await expect(other).toHaveURL(/\/dashboard$/);
		};
		try {
			await other.goto('/login');
			await login();
			// Client-side navigation from here on: a reload would drop the old page.
			await other.getByRole('link', { name: '商品', exact: true }).first().click();
			await expect(other.getByRole('grid').first()).toBeVisible();
			let downloads = 0;
			other.on('download', () => downloads++);
			// Full reads only (the list's own blocks are smaller): the export's, and after
			// the next login the dashboard's (offset 0). The count is raised so that the
			// export needs a second page.
			const offsets: number[] = [];
			await other.route('**/api/items/list', async (route) => {
				const body = route.request().postDataJSON() as {
					pagination?: { offset: number; limit: number };
				} | null;
				if (body?.pagination?.limit !== 20_000) return route.fallback();
				offsets.push(body.pagination.offset);
				const response = await route.fetch();
				const json = (await response.json()) as { totalCount: number };
				await held;
				await route.fulfill({ response, json: { ...json, totalCount: 20_005 } });
			});
			const sent = other.waitForRequest((request) =>
				(request.postData() ?? '').includes('"limit":20000')
			);
			await chooseItemsMoreAction(other, 'その他の操作', 'CSVエクスポート');
			const first = await sent;

			await logout(other);
			await expect(other).toHaveURL(/\/login/);
			await login();
			release();
			await (await first.response())!.finished();
			// A next page, a download or a notification would be here by now. Counted
			// once: a retrying `toHaveCount(0)` would wait until a toast closes.
			await other.waitForTimeout(1_000);
			expect(offsets.filter((offset) => offset > 0)).toEqual([]);
			expect(downloads).toBe(0);
			expect(await other.getByText('エクスポートしました').count()).toBe(0);
			expect(await other.getByText('CSV を出力しませんでした').count()).toBe(0);
		} finally {
			release();
			await context.close();
		}
	});

	// #1325: the desktop save (`toFolder`) is one more await. The Tauri IPC is the
	// settings suite's stub, plus a list, a held save, and a logout/login that move
	// its session slot.
	test('4b6. CSV export: a desktop save that returns after a new login is not reported', async ({
		browser,
		baseURL
	}) => {
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const other = await context.newPage();
		try {
			await serveOnTauriOrigin(other, baseURL);
			await installTauriStub(other);
			await other.addInitScript(() => {
				const host = window as unknown as {
					__bantoMock: { slot: { seq: number; local: boolean; none: boolean; role: string } };
					__TAURI_INTERNALS__: {
						invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
					};
					a2rSaves: number;
					a2rRelease: () => void;
				};
				const gate = new Promise<void>((resolve) => (host.a2rRelease = resolve));
				host.a2rSaves = 0;
				const original = host.__TAURI_INTERNALS__.invoke;
				host.__TAURI_INTERNALS__.invoke = async (command, args) => {
					const { slot } = host.__bantoMock;
					if (command === 'auth_logout' || command === 'auth_login') {
						host.__bantoMock.slot = {
							...slot,
							seq: slot.seq + 1,
							none: command === 'auth_logout'
						};
						return { success: true, seq: slot.seq + 1 };
					}
					if (command === 'items_list') {
						return { rows: [{ id: 1, name: 'a2r', price: 1, stock: 1 }], totalCount: 1 };
					}
					if (command === 'items_export_csv_to_folder') {
						host.a2rSaves++;
						await gate;
						return { path: 'C:\\a2r\\items.csv', opened: true };
					}
					return original(command, args);
				};
			});
			await other.goto(tauriUrl('/items'));
			await expect(other.getByRole('grid').first()).toBeVisible();
			await chooseItemsMoreAction(other, 'その他の操作', 'CSVエクスポート');
			const saves = () =>
				other.evaluate(() => (window as unknown as { a2rSaves: number }).a2rSaves);
			await expect.poll(saves).toBe(1);

			await logout(other);
			await expect(other).toHaveURL(/\/login/);
			await other.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await other.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await other.getByRole('button', { name: 'ログイン' }).click();
			await expect(other).toHaveURL(/\/dashboard$/);
			await other.evaluate(() => (window as unknown as { a2rRelease: () => void }).a2rRelease());
			// Counted once, as above.
			await other.waitForTimeout(1_000);
			expect(await other.getByText('エクスポートしました').count()).toBe(0);
		} finally {
			await context.close();
		}
	});

	// #757: the import's run -> reload path. Its rows (E2E_IMPORT_PREFIX) are the
	// ones 4d later selects and deletes, so nothing here outlives that test.
	test('4c. CSV import: a file with an error row cannot run; a clean one imports and the list reloads with the new rows', async () => {
		test.setTimeout(120_000);
		await page.goto('/items');
		await chooseItemsMode(page, SERVER_MODE);
		const grid = page.getByRole('grid').first();
		const fileInput = page.locator('input[type="file"][accept=".csv,.txt"]');
		const panel = page.locator('section.import-panel');
		const runButton = panel.getByRole('button', { name: 'インポート実行' });

		// One row's price is not a number: the panel counts and names it, the run
		// button stays disabled, and cancelling imports nothing.
		const withError = [
			'name,price,stock',
			`${E2E_IMPORT_PREFIX}-ok,100,1`,
			`${E2E_IMPORT_PREFIX}-bad,abc,1`
		];
		await fileInput.setInputFiles({
			name: 'with-error.csv',
			mimeType: 'text/csv',
			buffer: Buffer.from(withError.join('\n'), 'utf-8')
		});
		await expect(panel).toBeVisible();
		await expect(panel.getByText('新規 2件 / 更新 0件 / エラー 1件（全2行）')).toBeVisible();
		await expect(panel.getByRole('listitem').filter({ hasText: '3行目' })).toBeVisible();
		await expect(runButton).toBeDisabled();
		await panel.getByRole('button', { name: 'キャンセル' }).click();
		await expect(panel).toHaveCount(0);
		await applyColumnFilter(page, '商品名', E2E_IMPORT_PREFIX);
		await expect(grid).toHaveAttribute('aria-rowcount', '1');

		// A clean file: preview, run, and the list (already filtered to the prefix)
		// reloads by itself with every imported row.
		const lines = ['name,price,stock'];
		for (let i = 1; i <= E2E_IMPORT_ROWS; i++) {
			lines.push(`${E2E_IMPORT_PREFIX}-${String(i).padStart(3, '0')},${100 + i},${i}`);
		}
		await fileInput.setInputFiles({
			name: 'clean.csv',
			mimeType: 'text/csv',
			buffer: Buffer.from(lines.join('\n'), 'utf-8')
		});
		await expect(
			panel.getByText(`新規 ${E2E_IMPORT_ROWS}件 / 更新 0件 / エラー 0件`)
		).toBeVisible();
		await expect(runButton).toBeEnabled();
		await runButton.click();
		await expect(
			page.getByText(`インポートしました（新規${E2E_IMPORT_ROWS}件・更新0件）`)
		).toBeVisible();
		await expect(panel).toHaveCount(0);
		await expect(grid).toHaveAttribute('aria-rowcount', String(E2E_IMPORT_ROWS + 1));
		await expect(rowWithText(page, `${E2E_IMPORT_PREFIX}-001`)).toBeVisible();
		await clearColumnFilter(page, '商品名');
	});

	// #749-#753: "select all M matching" in server mode, through the screen. Works
	// only on the rows 4c imported (filtered by their prefix), so the other
	// scenarios' items are never selected or deleted.
	test('4d. items: select all matching covers rows beyond the loaded ones, only for the filter; clear drops it; bulk delete removes exactly those', async () => {
		test.setTimeout(180_000);
		await page.goto('/items');
		await chooseItemsMode(page, SERVER_MODE);
		const grid = page.getByRole('grid').first();
		const bar = page.getByRole('group', { name: '一括操作' });
		const headerBox = grid.getByRole('checkbox', { name: /をすべて選択/ });
		const offer = bar.getByRole('button', { name: /該当する全\d+件を選択/ });
		const dialog = page.getByRole('alertdialog').or(page.getByRole('dialog'));

		// The whole list before any filter: the delete below must take exactly the
		// imported rows out of it and leave every other item.
		await expect
			.poll(async () => Number(await grid.getAttribute('aria-rowcount')))
			.toBeGreaterThan(E2E_IMPORT_ROWS);
		const rowCountBefore = Number(await grid.getAttribute('aria-rowcount'));

		await applyColumnFilter(page, '商品名', E2E_IMPORT_PREFIX);
		await expect(grid).toHaveAttribute('aria-rowcount', String(E2E_IMPORT_ROWS + 1));

		// Select every loaded row with the header box: with rows beyond the loaded
		// ones the bar offers the whole filtered count.
		await expect(async () => {
			if (!(await headerBox.isChecked())) await headerBox.click({ timeout: 1000 });
			await expect(offer).toBeVisible({ timeout: 1000 });
		}).toPass({ timeout: 30_000 });
		await expect(offer).toHaveText(`該当する全${E2E_IMPORT_ROWS}件を選択`);

		// Widen to the whole filtered set (a flag apart from the ordinary selection,
		// #752), then clear: the bar, the header check and the all-matching mode go.
		await offer.click();
		await expect(bar).toContainText(`${E2E_IMPORT_ROWS}件を選択中`);
		await expect(offer).toHaveCount(0);
		await bar.getByRole('button', { name: '選択を解除' }).click();
		await expect(bar).toHaveCount(0);
		await expect(headerBox).not.toBeChecked();

		// Selecting again must offer the whole set afresh: had clearing left the
		// all-matching mode on, the bar would already read 250 and offer nothing.
		await expect(async () => {
			if (!(await headerBox.isChecked())) await headerBox.click({ timeout: 1000 });
			await expect(offer).toBeVisible({ timeout: 1000 });
		}).toPass({ timeout: 30_000 });
		await expect(bar).not.toContainText(`${E2E_IMPORT_ROWS}件を選択中`);
		await bar.getByRole('button', { name: '選択を解除' }).click();
		await expect(bar).toHaveCount(0);

		// Narrow the filter to a handful of rows: all of them are loaded, so
		// nothing is left beyond them and there is no offer.
		await clearColumnFilter(page, '商品名');
		await applyColumnFilter(page, '商品名', `${E2E_IMPORT_PREFIX}-00`);
		await expect(grid).toHaveAttribute('aria-rowcount', '10');
		await expect(async () => {
			if (!(await headerBox.isChecked())) await headerBox.click({ timeout: 1000 });
			await expect(bar).toContainText('9件を選択中', { timeout: 1000 });
		}).toPass({ timeout: 30_000 });
		await expect(offer).toHaveCount(0);
		await bar.getByRole('button', { name: '選択を解除' }).click();
		await expect(bar).toHaveCount(0);

		// Back to the whole import: take the offer. The count is the filtered
		// total, not just the loaded rows.
		await clearColumnFilter(page, '商品名');
		await applyColumnFilter(page, '商品名', E2E_IMPORT_PREFIX);
		await expect(grid).toHaveAttribute('aria-rowcount', String(E2E_IMPORT_ROWS + 1));
		await expect(async () => {
			if (!(await headerBox.isChecked())) await headerBox.click({ timeout: 1000 });
			await expect(offer).toBeVisible({ timeout: 1000 });
		}).toPass({ timeout: 30_000 });
		await offer.click();
		await expect(bar).toContainText(`${E2E_IMPORT_ROWS}件を選択中`);
		await expect(offer).toHaveCount(0);

		// Delete: the dialog counts the matching rows; afterwards the list reloads
		// with none of them.
		await bar.getByRole('button', { name: `${E2E_IMPORT_ROWS}件を削除` }).click();
		await expect(
			dialog.getByText(`条件に該当する${E2E_IMPORT_ROWS}件を削除しますか？`)
		).toBeVisible();
		await dialog.getByRole('button', { name: '削除', exact: true }).click();
		await expect(page.getByText(`${E2E_IMPORT_ROWS}件を削除しました`)).toBeVisible();
		await expect(bar).toHaveCount(0);
		await expect(grid).toHaveAttribute('aria-rowcount', '1');

		await clearColumnFilter(page, '商品名');
		await expect(grid).toHaveAttribute('aria-rowcount', String(rowCountBefore - E2E_IMPORT_ROWS));
	});

	// #1352: the column mapping of CSV import. Own prefix; the rows are deleted at the end.
	test('4e. CSV import: headers are matched by label, other headers are mapped on screen and remembered', async () => {
		test.setTimeout(120_000);
		await page.goto('/items');
		const fileInput = page.locator('input[type="file"][accept=".csv,.txt"]');
		const panel = page.locator('section.import-panel');
		const runButton = panel.getByRole('button', { name: 'インポート実行' });
		const toggle = panel.getByRole('button', { name: '列の対応を変更' });
		const target = (column: string) =>
			panel.getByRole('combobox', { name: `「${column}」の取り込み先` });
		const prefix = `E2E対応-${Date.now()}`;
		const file = (header: string, suffix: string) => ({
			name: 'mapping.csv',
			mimeType: 'text/csv',
			buffer: Buffer.from(`${header}\n${prefix}-${suffix},100,1`, 'utf-8')
		});
		const cancel = () => panel.getByRole('button', { name: 'キャンセル' }).click();

		try {
			// On-screen labels as headers: ready as it is, the table closed.
			await fileInput.setInputFiles(file('商品名,価格,在庫', 'label'));
			await expect(panel.getByText('インポート準備完了')).toBeVisible();
			await expect(toggle).toHaveAttribute('aria-expanded', 'false');
			await expect(panel.getByRole('combobox')).toHaveCount(0);
			await expect(runButton).toBeEnabled();
			await cancel();

			// Unknown headers: the table is open and nothing runs until the
			// required fields are chosen.
			await fileInput.setInputFiles(file('品名,単価,数量', 'mapped'));
			await expect(toggle).toHaveAttribute('aria-expanded', 'true');
			await expect(panel.getByText('必須列が不足しています')).toBeVisible();
			await expect(runButton).toBeDisabled();
			await target('品名').selectOption({ label: '商品名' });
			await target('単価').selectOption({ label: '価格' });
			await expect(target('数量').locator('option', { hasText: '価格' })).toBeDisabled();
			await expect(runButton).toBeDisabled();
			await target('数量').focus();
			await target('数量').selectOption({ label: '在庫' });
			await expect(target('数量')).toBeFocused();
			await expect(runButton).toBeEnabled();
			await runButton.click();
			await expect(page.getByText('インポートしました（新規1件・更新0件）')).toBeVisible();
			await expect(panel).toHaveCount(0);

			// The same header again: last time's mapping.
			await fileInput.setInputFiles(file('品名,単価,数量', 'again'));
			await expect(panel.getByText('前回の対応を使いました')).toBeVisible();
			await expect(runButton).toBeEnabled();
			await toggle.click();
			await expect(target('単価')).toHaveValue('price');

			// Forgotten: back to the automatic mapping, now and for the next file.
			await panel.getByRole('button', { name: '覚えた対応を消して、自動の対応に戻す' }).click();
			await expect(target('単価')).toHaveValue('');
			await expect(toggle).toBeFocused();
			await cancel();

			// Not to be remembered: used for this import only.
			await fileInput.setInputFiles(file('品名,単価,数量', 'once'));
			await expect(panel.getByText('必須列が不足しています')).toBeVisible();
			await target('品名').selectOption({ label: '商品名' });
			await target('単価').selectOption({ label: '価格' });
			await target('数量').selectOption({ label: '在庫' });
			await panel.getByRole('checkbox', { name: /この端末に覚える/ }).uncheck();
			await runButton.click();
			await expect(panel).toHaveCount(0);
			await fileInput.setInputFiles(file('品名,単価,数量', 'after'));
			await expect(panel.getByText('必須列が不足しています')).toBeVisible();
			await expect(panel.getByText('前回の対応を使いました')).toHaveCount(0);
			await cancel();

			// An ID picked by hand is warned about.
			await fileInput.setInputFiles(file('商品名,価格,番号', 'id'));
			await expect(panel.getByText('このアプリの ID として扱います', { exact: false })).toHaveCount(
				0
			);
			await target('番号').selectOption({ label: 'ID' });
			await expect(
				panel.getByText('このアプリの ID として扱います', { exact: false })
			).toBeVisible();
			await cancel();
		} finally {
			await page.evaluate(async (prefix) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const headers = {
					'X-Banto-Client': 'banto',
					Authorization: `Bearer ${token}`,
					'Content-Type': 'application/json'
				};
				const listed = await fetch('/api/items/list', {
					method: 'POST',
					headers,
					body: JSON.stringify({ sort: [], filters: [], search: prefix })
				});
				if (!listed.ok) throw new Error(`list failed: ${listed.status}`);
				const { rows } = (await listed.json()) as { rows: { id: number; name: string }[] };
				for (const row of rows.filter((r) => r.name.startsWith(prefix))) {
					const res = await fetch(`/api/items/${row.id}`, { method: 'DELETE', headers });
					if (!res.ok) throw new Error(`delete failed: ${res.status}`);
				}
			}, prefix);
		}
	});

	test('5. user management: create a viewer account and preserve selection across replies', async () => {
		test.setTimeout(60_000);
		await page.goto('/users');

		// No row selected yet: there is no edit panel and the list has the width.
		await expect(rowWithText(page, ADMIN_USERNAME)).toBeVisible();
		await expect(page.locator('.edit-column')).toHaveCount(0);

		// Scoped to the create form (not just page.getByLabel(...)): the
		// grid's ユーザー名/表示名 column headers (aria-label "<列名>") also
		// match those label texts by substring (users/+page.svelte's
		// "section.create", inside the create drawer).
		const createForm = await openUserCreate(page);
		// The password box's underline sits on its `.banto-affix` wrapper (PasswordInput, #944).
		await expect(createForm.getByLabel('パスワード（8文字以上）').locator('xpath=..')).toHaveCSS(
			'border-bottom-width',
			'2px'
		);
		const createFont = await createForm
			.getByLabel('ユーザー名')
			.evaluate((element) => getComputedStyle(element).fontSize);
		await createForm.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
		await createForm.getByLabel('パスワード（8文字以上）').fill(VIEWER_PASSWORD);
		await createForm.getByLabel('表示名').fill(VIEWER_DISPLAY_NAME);
		await createForm.getByLabel('ロール').selectOption('viewer');
		// This account is used as is: no forced password change (#1351).
		await createForm.getByLabel('次のログインでパスワードの変更を求める').uncheck();
		await createForm.getByRole('button', { name: '作成' }).click();

		// Created: the drawer closes, focus returns to the button, the row is listed.
		await expect(page.getByRole('dialog')).toHaveCount(0);
		await expect(page.getByRole('button', { name: '新規作成', exact: true })).toBeFocused();
		await expect(rowWithText(page, VIEWER_USERNAME)).toBeVisible();

		// A duplicate name is refused: the drawer stays, the input is kept and
		// the error is on the field. Closing then asks before dropping it.
		const duplicateForm = await openUserCreate(page);
		await expect(duplicateForm.getByLabel('パスワード（8文字以上）')).toHaveValue('');
		await duplicateForm.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
		await duplicateForm.getByLabel('パスワード（8文字以上）').fill(VIEWER_PASSWORD);
		await duplicateForm.getByLabel('表示名').fill('E2E duplicate');
		await duplicateForm.getByRole('button', { name: '作成' }).click();
		await expect(duplicateForm.getByLabel('ユーザー名')).toHaveAttribute('aria-invalid', 'true');
		await expect(duplicateForm.getByLabel('表示名')).toHaveValue('E2E duplicate');
		await confirmInDialog(page, duplicateForm.getByRole('button', { name: '閉じる' }), {
			title: '未保存の変更',
			confirm: '変更を取り消す'
		});
		await expect(page.getByRole('dialog')).toHaveCount(0);

		// #206: a reply for an earlier selection must not replace the panel
		// while leaving another user's draft attached to the wrong identity.
		const panel = page.locator('.edit-column');
		const displayName = panel.getByLabel('表示名', { exact: true });
		const role = panel.getByLabel('ロール');
		const save = panel.getByRole('button', { name: '保存', exact: true });
		const viewerRow = rowWithText(page, VIEWER_USERNAME);
		const adminRow = rowWithText(page, ADMIN_USERNAME);
		async function selectUserRow(username: string): Promise<void> {
			await rowWithText(page, username).locator('[data-cell-field="username"]').click();
			// Activate the selected read-only row through the grid's keyboard
			// contract; assert the panel before testing asynchronous mutations.
			await page.keyboard.press('Enter');
			await expect(panel.getByRole('heading', { level: 2 })).toContainText(username);
		}
		const viewerId = Number(await viewerRow.locator('[data-cell-field="id"]').innerText());
		const adminId = Number(await adminRow.locator('[data-cell-field="id"]').innerText());
		expect(viewerId).toBeGreaterThan(0);
		expect(adminId).toBeGreaterThan(0);

		for (const outcome of ['success', 'failure', 'reselect'] as const) {
			await selectUserRow(VIEWER_USERNAME);
			await expect(displayName).toHaveCSS('font-size', createFont);
			await expect(role).toHaveCSS('border-bottom-width', '2px');
			const savedName = `${VIEWER_DISPLAY_NAME}-${outcome}`;
			await displayName.fill(savedName);
			if (outcome === 'reselect') await role.selectOption('editor');
			let releaseReply!: () => void;
			const replyGate = new Promise<void>((resolve) => (releaseReply = resolve));
			let requestArrived!: () => void;
			const arrived = new Promise<void>((resolve) => (requestArrived = resolve));
			const pendingReplies = new Set<Promise<void>>();
			await page.route(`**/api/users/${viewerId}`, (route) => {
				if (route.request().method() !== 'PUT') return route.continue();
				const pending = (async () => {
					// Successful saves reach the real API, including its normal auth
					// and CSRF headers; only delivery of the reply is delayed.
					const response = outcome === 'failure' ? null : await route.fetch();
					if (response) expect(response.ok()).toBe(true);
					requestArrived();
					await replyGate;
					if (response) await route.fulfill({ response });
					else
						await route.fulfill({
							status: 500,
							json: { kind: 'other', message: 'E2E delayed user save failure' }
						});
				})();
				pendingReplies.add(pending);
				return pending.finally(() => pendingReplies.delete(pending));
			});
			try {
				await save.click();
				await arrived;
				await selectUserRow(ADMIN_USERNAME);
				if (outcome === 'reselect') await selectUserRow(VIEWER_USERNAME);
				const targetUsername = outcome === 'reselect' ? VIEWER_USERNAME : ADMIN_USERNAME;
				const targetId = outcome === 'reselect' ? viewerId : adminId;
				const targetRole = outcome === 'reselect' ? 'viewer' : 'admin';
				const draft = `E2E newer ${outcome} draft`;
				await displayName.fill(draft);
				await expect(role).toHaveValue(targetRole);
				const lateReply = page.waitForResponse(
					(response) =>
						new URL(response.url()).pathname === `/api/users/${viewerId}` &&
						response.request().method() === 'PUT'
				);
				releaseReply();
				await (await lateReply).finished();
				if (outcome === 'failure') {
					await expect(
						page.getByText('E2E delayed user save failure', { exact: true })
					).toBeVisible();
				} else {
					await expect(viewerRow.locator('[data-cell-field="displayName"]')).toHaveText(savedName);
				}
				await expect(panel.getByRole('heading', { level: 2 })).toContainText(targetUsername);
				await expect(displayName).toHaveValue(draft);
				if (outcome === 'reselect') {
					// An ID-only guard would accept the old A reply and replace
					// this new selection's saved-role badge with editor.
					await expect(panel.locator('.role-row')).toHaveText('閲覧者');
				}
				await expect(role).toHaveValue(targetRole);
				await expect(save).toBeEnabled();

				const subsequentSave = page.waitForRequest(
					(request) =>
						/\/api\/users\/\d+$/.test(new URL(request.url()).pathname) && request.method() === 'PUT'
				);
				await save.click();
				const request = await subsequentSave;
				expect(new URL(request.url()).pathname).toBe(`/api/users/${targetId}`);
				expect(request.postDataJSON()).toEqual({
					displayName: draft,
					role: targetRole,
					version: expect.any(Number)
				});
				await expect(
					rowWithText(page, targetUsername).locator('[data-cell-field="displayName"]')
				).toHaveText(draft);
				if (outcome === 'success') {
					await expect(viewerRow.locator('[data-cell-field="displayName"]')).toHaveText(savedName);
				}
			} finally {
				releaseReply();
				while (pendingReplies.size > 0) await Promise.all([...pendingReplies]);
				await page.unrouteAll({ behavior: 'wait' });
			}
		}

		// A password-reset reply must also leave the newly selected user's
		// password draft alone. Reset only the viewer to its existing password.
		await selectUserRow(VIEWER_USERNAME);
		const password = panel.getByLabel('新しいパスワード（8文字以上）', { exact: true });
		await expect(password).toHaveCSS('font-size', createFont);
		// The underline sits on the `.banto-affix` wrapper (PasswordInput, #944).
		await expect(password.locator('xpath=..')).toHaveCSS('border-bottom-width', '2px');
		await password.fill(VIEWER_PASSWORD);
		let releaseReset!: () => void;
		const resetGate = new Promise<void>((resolve) => (releaseReset = resolve));
		let resetArrived!: () => void;
		const resetStarted = new Promise<void>((resolve) => (resetArrived = resolve));
		const pendingResets = new Set<Promise<void>>();
		await page.route(`**/api/users/${viewerId}/reset-password`, (route) => {
			const pending = (async () => {
				const response = await route.fetch();
				expect(response.ok()).toBe(true);
				resetArrived();
				await resetGate;
				await route.fulfill({ response });
			})();
			pendingResets.add(pending);
			return pending.finally(() => pendingResets.delete(pending));
		});
		try {
			// The viewer keeps signing in with this password later (#1351).
			await panel.getByLabel('次のログインでパスワードの変更を求める').uncheck();
			await panel.getByRole('button', { name: 'パスワードをリセット', exact: true }).click();
			await resetStarted;
			await selectUserRow(ADMIN_USERNAME);
			await password.fill('E2E unsent admin password');
			releaseReset();
			await expect(page.getByText('パスワードをリセットしました', { exact: true })).toBeVisible();
			await expect(panel.getByRole('heading', { level: 2 })).toContainText(ADMIN_USERNAME);
			await expect(password).toHaveValue('E2E unsent admin password');
		} finally {
			releaseReset();
			while (pendingResets.size > 0) await Promise.all([...pendingResets]);
			await page.unrouteAll({ behavior: 'wait' });
		}

		// Later scenarios log into the viewer account; preserve both roles and
		// restore display names through the same UI after exercising the race.
		for (const [username, name] of [
			[VIEWER_USERNAME, VIEWER_DISPLAY_NAME],
			[ADMIN_USERNAME, ADMIN_DISPLAY_NAME]
		]) {
			await selectUserRow(username);
			await displayName.fill(name);
			await save.click();
			await expect(
				rowWithText(page, username).locator('[data-cell-field="displayName"]')
			).toHaveText(name);
		}
	});

	/**
	 * Scrolls /users so `cell` is just inside the viewport while the grid still
	 * runs past its bottom. Re-opening the same URL may or may not bring back
	 * part of the previous scroll position (it races the start-up reads), and
	 * at the very top the administrator's row is cut off by the viewport.
	 */
	async function scrollUserCellIntoView(cell: Locator): Promise<void> {
		await cell.evaluate((element) => {
			const bottom = window.scrollY + element.getBoundingClientRect().bottom;
			window.scrollTo({ top: Math.max(0, bottom + 16 - window.innerHeight), behavior: 'instant' });
		});
	}

	test('5a. users: a row click right after opening the page opens its edit panel (#236)', async () => {
		// Short enough for the list to run past the bottom (the precondition below).
		const viewport = page.viewportSize()!;
		await page.setViewportSize({ width: viewport.width, height: 400 });
		await page.goto('/users');
		// No wait for the page to settle between the load and the click: the
		// click must work as soon as the row is there.
		const grid = page.getByRole('grid');
		const cell = rowWithText(page, ADMIN_USERNAME).locator('[data-cell-field="username"]');
		await expect(cell).toBeVisible();
		await scrollUserCellIntoView(cell);
		// Precondition that makes this scenario meaningful: the grid runs past
		// the bottom of the viewport. Focusing it
		// on pointerdown without `preventScroll` scrolled the page between press
		// and release, so the click landed on the grid instead of the cell and
		// onRowClick never ran (the cell was still selected). If the layout ever
		// fits the whole grid on screen, this fails instead of passing vacuously.
		const gridBottom = await grid.evaluate((element) => element.getBoundingClientRect().bottom);
		const viewportHeight = page.viewportSize()!.height;
		expect(gridBottom).toBeGreaterThan(viewportHeight);
		// The clicked cell itself must be fully on screen. Otherwise click()'s
		// own actionability scroll would move the page too, and the scrollY
		// comparison below could no longer tell it from a focus() scroll.
		const cellBox = await cell.boundingBox();
		expect(cellBox, 'the clicked cell must have a layout box').not.toBeNull();
		expect(
			cellBox!.y >= 0 && cellBox!.y + cellBox!.height <= viewportHeight,
			`precondition: the clicked cell (y=${cellBox!.y}, height=${cellBox!.height}) must lie fully inside the ${viewportHeight}px viewport, or click() auto-scrolls and the scroll check below is meaningless`
		).toBe(true);
		const scrollBefore = await page.evaluate(() => window.scrollY);

		await cell.click();

		await expect(page.locator('.edit-column').getByRole('heading', { level: 2 })).toContainText(
			ADMIN_USERNAME
		);
		expect(await page.evaluate(() => window.scrollY)).toBe(scrollBefore);
		await page.setViewportSize(viewport);

		// The panel's close button gives the list the width back and keeps focus on it.
		await page.locator('.edit-column').getByRole('button', { name: '閉じる' }).click();
		await expect(page.locator('.edit-column')).toHaveCount(0);
		await expect(grid).toBeFocused();
	});

	test('5a-2. users: the row context menu opens at the pointer, Esc returns focus, Edit selects (#889)', async () => {
		await page.goto('/users');
		const grid = page.getByRole('grid');
		const cell = rowWithText(page, ADMIN_USERNAME).locator('[data-cell-field="username"]');
		await expect(cell).toBeVisible();
		await scrollUserCellIntoView(cell);
		const box = (await cell.boundingBox())!;
		const point = { x: box.x + 10, y: box.y + box.height / 2 };
		// A real right-click: on Linux Chromium `contextmenu` fires on the press,
		// so this also covers waiting for the release (the browser's light
		// dismiss of that release would close a menu shown before it).
		await page.mouse.click(point.x, point.y, { button: 'right' });
		const menu = page.getByRole('menu', { name: ADMIN_USERNAME });
		await expect(menu).toBeVisible();
		const menuBox = (await menu.boundingBox())!;
		expect(Math.abs(menuBox.x - point.x)).toBeLessThanOrEqual(1);
		// Below the point, or flipped above it when there is no room below (the
		// grid runs past the bottom of the viewport here).
		expect(menuBox.y >= point.y || menuBox.y + menuBox.height <= point.y).toBe(true);
		await expect(menu.getByRole('menuitem').first()).toBeFocused();
		await page.keyboard.press('Escape');
		await expect(menu).toBeHidden();
		await expect(grid).toBeFocused();

		// From the keyboard (Shift+F10 on the active cell), then pick Edit.
		await page.keyboard.press('Shift+F10');
		await expect(menu).toBeVisible();
		await expect(menu.getByRole('menuitem').first()).toBeFocused();
		await page.keyboard.press('Enter');
		await expect(menu).toBeHidden();
		await expect(page.locator('.edit-column').getByRole('heading', { level: 2 })).toContainText(
			ADMIN_USERNAME
		);
		await expect(grid).toBeFocused();
	});

	test('5b. delayed deletion preserves another user but closes a reselected deleted user', async () => {
		test.setTimeout(60_000);
		await page.goto('/users');
		const panel = page.locator('.edit-column');
		const displayName = panel.getByLabel('表示名', { exact: true });
		async function selectUserRow(username: string): Promise<void> {
			await rowWithText(page, username).locator('[data-cell-field="username"]').click();
			await page.keyboard.press('Enter');
			await expect(panel.getByRole('heading', { level: 2 })).toContainText(username);
		}

		for (const reselect of [false, true]) {
			// Real disposable accounts: the existing viewer is needed by scenario 6.
			const username = `e2e-delete-${reselect ? 'reselect' : 'other'}`;
			const createForm = await openUserCreate(page);
			await createForm.getByLabel('ユーザー名').fill(username);
			await createForm.getByLabel('パスワード（8文字以上）').fill(VIEWER_PASSWORD);
			await createForm.getByLabel('表示名').fill('E2E削除対象');
			await createForm.getByLabel('ロール').selectOption('viewer');
			// This account is used as is: no forced password change (#1351).
			await createForm.getByLabel('次のログインでパスワードの変更を求める').uncheck();
			await createForm.getByRole('button', { name: '作成' }).click();
			const deletedRow = rowWithText(page, username);
			await expect(deletedRow).toBeVisible();
			const id = Number(await deletedRow.locator('[data-cell-field="id"]').innerText());
			expect(id).toBeGreaterThan(0);
			await selectUserRow(username);

			let releaseDelete!: () => void;
			const replyGate = new Promise<void>((resolve) => (releaseDelete = resolve));
			let deleteArrived!: () => void;
			const deleted = new Promise<void>((resolve) => (deleteArrived = resolve));
			const pendingReplies = new Set<Promise<void>>();
			// Matched by pathname: the DELETE carries `?version=` (Issue #651),
			// which a `**/api/users/${id}` glob would not match.
			await page.route(
				(url) => url.pathname === `/api/users/${id}`,
				(route) => {
					if (route.request().method() !== 'DELETE') return route.continue();
					const pending = (async () => {
						// Delete in the real database now, but let the user change
						// selection before the browser receives the success response.
						const response = await route.fetch();
						expect(response.status()).toBe(204);
						deleteArrived();
						await replyGate;
						await route.fulfill({ response });
					})();
					pendingReplies.add(pending);
					return pending.finally(() => pendingReplies.delete(pending));
				}
			);
			try {
				// Cannot be undone: the dialog asks for the user name (Issue #556).
				await confirmInDialog(page, panel.getByRole('button', { name: '削除', exact: true }), {
					title: 'ユーザーの削除',
					confirm: '削除',
					type: username
				});
				await deleted;
				await selectUserRow(ADMIN_USERNAME);
				if (reselect) await selectUserRow(username);
				const draft = 'E2E draft during deletion';
				await displayName.fill(draft);
				releaseDelete();
				// Row removal establishes that the delayed callback and its list
				// refresh completed before inspecting the selected edit panel.
				await expect(deletedRow).toHaveCount(0);
				if (reselect) {
					await expect(panel).toHaveCount(0);
				} else {
					await expect(panel.getByRole('heading', { level: 2 })).toContainText(ADMIN_USERNAME);
					await expect(displayName).toHaveValue(draft);
					await expect(panel.getByLabel('ロール')).toHaveValue('admin');
					await expect(panel.getByRole('button', { name: '保存', exact: true })).toBeEnabled();
				}
			} finally {
				releaseDelete();
				while (pendingReplies.size > 0) await Promise.all([...pendingReplies]);
				await page.unrouteAll({ behavior: 'wait' });
			}
		}
	});

	test('5c. users: a disabled account loses its session and cannot log in until it is enabled again (#1351)', async ({
		browser
	}) => {
		test.setTimeout(60_000);
		// Its own account: the viewer of scenario 6 is left alone.
		const username = 'e2e-disable';
		await page.goto('/users');
		await expect(rowWithText(page, ADMIN_USERNAME)).toBeVisible();
		const panel = page.locator('.edit-column');
		const row = rowWithText(page, username);
		const status = row.locator('[data-cell-field="status"]');
		const lastLogin = row.locator('[data-cell-field="lastLoginAt"]');
		const disable = panel.getByRole('button', { name: '無効にする', exact: true });
		const enable = panel.getByRole('button', { name: '有効に戻す', exact: true });
		async function selectUserRow(name: string): Promise<void> {
			await rowWithText(page, name).locator('[data-cell-field="username"]').click();
			await page.keyboard.press('Enter');
			await expect(panel.getByRole('heading', { level: 2 })).toContainText(name);
		}

		if ((await row.count()) === 0) {
			const createForm = await openUserCreate(page);
			await createForm.getByLabel('ユーザー名').fill(username);
			await createForm.getByLabel('パスワード（8文字以上）').fill(VIEWER_PASSWORD);
			await createForm.getByLabel('表示名').fill('E2E無効化対象');
			await createForm.getByLabel('ロール').selectOption('viewer');
			// This account is used as is: no forced password change (#1351).
			await createForm.getByLabel('次のログインでパスワードの変更を求める').uncheck();
			await createForm.getByRole('button', { name: '作成' }).click();
		}
		await expect(row).toBeVisible();
		await selectUserRow(username);
		// Left disabled by an earlier attempt of this run.
		if ((await status.innerText()).trim() === '無効') {
			await confirmInDialog(page, enable, {
				title: 'ユーザーを有効に戻す',
				confirm: '有効に戻す'
			});
		}
		await expect(status).toHaveText('有効');

		const context = await browser.newContext({ reducedMotion: 'reduce' });
		try {
			const other = await context.newPage();
			async function logIn(password: string): Promise<void> {
				await other.goto('/login');
				await other.getByLabel('ユーザー名').fill(username);
				await other.getByLabel('パスワード', { exact: true }).fill(password);
				await other.getByRole('button', { name: 'ログイン' }).click();
			}
			// Never logged in yet (a retried run already has).
			if (test.info().retry === 0) await expect(lastLogin).toHaveText('記録なし');
			const loginError = other.locator('p.error[role="alert"]');
			await logIn(`${VIEWER_PASSWORD}x`);
			await expect(loginError).toBeVisible();
			const wrongPassword = await loginError.innerText();
			await logIn(VIEWER_PASSWORD);
			await expect(other).toHaveURL(/\/dashboard$/);
			// #1351: the login shows up in the list.
			await page.reload();
			await expect(lastLogin).toHaveText(/\d{4}\D\d{1,2}\D\d{1,2}.*\d{1,2}:\d{2}/);
			await selectUserRow(username);

			// A typed, unsaved name survives the disabling, and saving it
			// afterwards is not a conflict with our own write.
			const displayName = panel.getByLabel('表示名', { exact: true });
			await displayName.fill('E2E無効化対象（入力中）');
			await confirmInDialog(page, disable, { title: 'ユーザーの無効化', confirm: '無効にする' });
			await expect(status).toHaveText('無効');
			await expect(page.getByText(`${username} を無効にしました`, { exact: true })).toBeVisible();
			await expect(panel.getByText('このアカウントは無効です', { exact: false })).toBeVisible();
			await expect(enable).toBeFocused();
			await expect(displayName).toHaveValue('E2E無効化対象（入力中）');
			await panel.getByRole('button', { name: '保存', exact: true }).click();
			await expect(row.locator('[data-cell-field="displayName"]')).toHaveText(
				'E2E無効化対象（入力中）'
			);
			await expect(status).toHaveText('無効');

			// The open session ends at its next request.
			await other.goto('/items');
			await expect(other).toHaveURL(/\/login$/);
			await logIn(VIEWER_PASSWORD);
			await expect(loginError).toHaveText(wrongPassword);
			await expect(other).toHaveURL(/\/login$/);

			// Not the own account.
			await selectUserRow(ADMIN_USERNAME);
			await expect(disable).toBeDisabled();
			await expect(disable).toHaveAccessibleDescription('自分自身は無効にできません。');

			// Back again, from the row menu this time.
			await row.locator('[data-cell-field="username"]').click({ button: 'right' });
			await confirmInDialog(page, page.getByRole('menuitem', { name: '有効に戻す' }), {
				title: 'ユーザーを有効に戻す',
				confirm: '有効に戻す'
			});
			await expect(status).toHaveText('有効');
			// The menu acts on its row without moving the selection.
			await expect(panel.getByRole('heading', { level: 2 })).toContainText(ADMIN_USERNAME);
			await logIn(VIEWER_PASSWORD);
			await expect(other).toHaveURL(/\/dashboard$/);
		} finally {
			await context.close();
		}

		await page.goto('/audit-log');
		for (const [action, before, after] of [
			['無効化', '有効', '無効（'],
			['有効化', '無効（', '有効']
		]) {
			await page
				.getByRole('row')
				.filter({ has: page.getByRole('gridcell', { name: action, exact: true }) })
				.first()
				.locator('[data-cell-field="action"]')
				.click();
			const changes = page.getByTestId('audit-changes');
			await expect(changes.getByRole('rowheader', { name: '状態' })).toBeVisible();
			const cells = changes.getByRole('row').filter({ hasText: '状態' }).getByRole('cell');
			await expect(cells.nth(0)).toContainText(before);
			await expect(cells.nth(1)).toContainText(after);
		}
		await page
			.getByRole('row')
			.filter({ has: page.getByRole('gridcell', { name: 'ログイン失敗', exact: true }) })
			.filter({ hasText: username })
			.first()
			.locator('[data-cell-field="action"]')
			.click();
		await expect(page.locator('section.detail')).toContainText('アカウントが無効です');
	});

	test('5d. users: an account that must change its password gets only that screen until it does (#1351)', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		// A new account per attempt: it starts marked.
		const username = `e2e-must${test.info().retry}`;
		const newPassword = 'E2eChangedPass1';
		await page.goto('/users');
		await expect(rowWithText(page, ADMIN_USERNAME)).toBeVisible();
		const panel = page.locator('.edit-column');
		const row = rowWithText(page, username);
		const status = row.locator('[data-cell-field="status"]');

		const createForm = await openUserCreate(page);
		await createForm.getByLabel('ユーザー名').fill(username);
		await createForm.getByLabel('パスワード（8文字以上）').fill(VIEWER_PASSWORD);
		await createForm.getByLabel('表示名').fill('E2E変更待ち');
		await createForm.getByLabel('ロール').selectOption('viewer');
		// On unless taken off.
		await expect(createForm.getByLabel('次のログインでパスワードの変更を求める')).toBeChecked();
		await createForm.getByRole('button', { name: '作成' }).click();
		await expect(status).toHaveText('有効・変更待ち');

		const context = await browser.newContext({ reducedMotion: 'reduce' });
		try {
			const other = await context.newPage();
			async function logIn(password: string): Promise<void> {
				await other.goto('/login');
				await other.getByLabel('ユーザー名').fill(username);
				await other.getByLabel('パスワード', { exact: true }).fill(password);
				await other.getByRole('button', { name: 'ログイン' }).click();
			}
			const current = other.getByLabel('現在のパスワード', { exact: true });
			const next = other.getByLabel('新しいパスワード（8文字以上）', { exact: true });
			const confirmation = other.getByLabel('新しいパスワード（確認）', { exact: true });
			const change = other.getByRole('button', { name: 'パスワードを変更', exact: true });
			async function expectOnlyTheForm(): Promise<void> {
				await expect(other).toHaveURL(/\/password-change$/);
				await expect(other.getByRole('heading', { level: 1 })).toHaveText('パスワードの変更');
				await expect(current).toBeFocused();
				await expect(other.getByRole('navigation')).toHaveCount(0);
			}

			await logIn(VIEWER_PASSWORD);
			await expectOnlyTheForm();
			await other.goto('/items');
			await expectOnlyTheForm();

			await current.fill(VIEWER_PASSWORD);
			await next.fill(VIEWER_PASSWORD);
			await confirmation.fill(VIEWER_PASSWORD);
			await change.click();
			await expect(other.locator('p.error[role="alert"]')).toHaveText(
				'今のパスワードとは別のパスワードにしてください'
			);
			await expect(other).toHaveURL(/\/password-change$/);

			await next.fill(newPassword);
			await confirmation.fill(newPassword);
			await change.click();
			await expect(other).toHaveURL(/\/dashboard$/);
			await expect(other.getByRole('navigation').first()).toBeVisible();
			// The form's own address sends a session without the mark on.
			await other.goto('/password-change');
			await expect(other).toHaveURL(/\/dashboard$/);

			await page.reload();
			await expect(status).toHaveText('有効');

			// Asked again with the current password: the session ends.
			await row.locator('[data-cell-field="username"]').click();
			await page.keyboard.press('Enter');
			await expect(panel.getByRole('heading', { level: 2 })).toContainText(username);
			const require = panel.getByRole('button', { name: 'パスワードの変更を求める', exact: true });
			const clear = panel.getByRole('button', { name: '変更の要求を取り消す', exact: true });
			await confirmInDialog(page, require, {
				title: 'パスワードの変更を求める',
				confirm: 'パスワードの変更を求める'
			});
			await expect(status).toHaveText('有効・変更待ち');
			await expect(panel.getByText('次のログインで、パスワードの変更が必要です')).toBeVisible();
			await expect(clear).toBeFocused();
			await other.goto('/items');
			await expect(other).toHaveURL(/\/login$/);

			// Logging out from the form is possible without changing anything.
			await logIn(newPassword);
			await expectOnlyTheForm();
			await other.getByRole('button', { name: 'ログアウト', exact: true }).click();
			await expect(other).toHaveURL(/\/login$/);

			await clear.click();
			await expect(status).toHaveText('有効');
			await logIn(newPassword);
			await expect(other).toHaveURL(/\/dashboard$/);
		} finally {
			await context.close();
		}

		await page.goto('/audit-log');
		for (const [action, before, after] of [
			['パスワード変更の要求', '不要', '必要'],
			['パスワード変更の要求の取り消し', '必要', '不要']
		]) {
			await page
				.getByRole('row')
				.filter({ has: page.getByRole('gridcell', { name: action, exact: true }) })
				.first()
				.locator('[data-cell-field="action"]')
				.click();
			const cells = page
				.getByTestId('audit-changes')
				.getByRole('row')
				.filter({ hasText: 'パスワードの変更' })
				.getByRole('cell');
			await expect(cells.nth(0)).toHaveText(before);
			await expect(cells.nth(1)).toHaveText(after);
		}
	});

	// Cross-review of PR #1436: two accounts with the same temporary password.
	// While another tab's login is being confirmed, what was typed for the
	// first account must not be sent as the second one.
	test('5e. forced password change: another tab logging in as somebody else hides the form and drops the input (#1351)', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const names = ['a', 'b'].map((name) => `e2e-swap-${name}${test.info().retry}`);
		// Through the API, as the admin of the shared page (scenario 7b's way).
		const api = (method: string, path: string, body?: object) =>
			page.evaluate(
				async ({ method, path, body }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const response = await fetch(path, {
						method,
						headers: {
							'X-Banto-Client': 'banto',
							Authorization: `Bearer ${token}`,
							'Content-Type': 'application/json'
						},
						body: body && JSON.stringify(body)
					});
					if (!response.ok) throw new Error(`${method} ${path}: ${response.status}`);
					return response.status === 204 ? null : ((await response.json()) as { id: number });
				},
				{ method, path, body }
			);
		const ids: number[] = [];
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		try {
			for (const username of names) {
				const created = await api('POST', '/api/users', {
					username,
					password: VIEWER_PASSWORD,
					displayName: username,
					role: 'viewer',
					mustChangePassword: true
				});
				ids.push(created!.id);
			}
			const first = await context.newPage();
			const second = await context.newPage();
			const fields = [
				'現在のパスワード',
				'新しいパスワード（8文字以上）',
				'新しいパスワード（確認）'
			];
			const change = first.getByRole('button', { name: 'パスワードを変更', exact: true });
			async function logIn(tab: Page, username: string, remember: boolean): Promise<void> {
				await tab.goto('/login');
				await tab.getByLabel('ユーザー名').fill(username);
				await tab.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
				if (remember) await tab.getByLabel('ログイン状態を保持する（30日間）').check();
				await tab.getByRole('button', { name: 'ログイン' }).click();
				await expect(tab).toHaveURL(/\/password-change$/);
			}
			await logIn(first, names[0], false);
			await expect(first.getByText(names[0], { exact: true })).toBeVisible();
			for (const [index, label] of fields.entries()) {
				await first
					.getByLabel(label, { exact: true })
					.fill(index === 0 ? VIEWER_PASSWORD : 'E2eChangedPass1');
			}

			let sent = 0;
			first.on('request', (request) => {
				if (request.url().endsWith('/api/auth/change-password')) sent += 1;
			});
			// The first tab's confirmation of the new session is held back.
			let release!: () => void;
			const held = new Promise<void>((resolve) => (release = resolve));
			await first.route('**/api/auth/identity', async (route) => {
				await held;
				await route.continue();
			});
			await logIn(second, names[1], true);
			await expect(first.getByText('ログインの状態を確認しています…')).toBeVisible();
			await expect(change).toHaveCount(0);

			release();
			await expect(first.getByText(names[1], { exact: true })).toBeVisible();
			for (const label of fields) {
				await expect(first.getByLabel(label, { exact: true })).toHaveValue('');
			}
			expect(sent).toBe(0);
		} finally {
			await context.close();
			for (const id of ids) await api('DELETE', `/api/users/${id}`);
		}
	});

	test('5f. settings: an administrator on the LAN sees the sessions and ends one (#1363)', async ({
		browser
	}) => {
		test.setTimeout(60_000);
		// Its own account: nobody else's session is ended.
		const username = 'e2e-sessions';
		await page.goto('/users');
		await expect(rowWithText(page, ADMIN_USERNAME)).toBeVisible();
		if ((await rowWithText(page, username).count()) === 0) {
			const createForm = await openUserCreate(page);
			await createForm.getByLabel('ユーザー名').fill(username);
			await createForm.getByLabel('パスワード（8文字以上）').fill(VIEWER_PASSWORD);
			await createForm.getByLabel('表示名').fill('E2Eセッション対象');
			await createForm.getByLabel('ロール').selectOption('viewer');
			await createForm.getByLabel('次のログインでパスワードの変更を求める').uncheck();
			await createForm.getByRole('button', { name: '作成' }).click();
		}
		await expect(rowWithText(page, username)).toBeVisible();

		const context = await browser.newContext({ reducedMotion: 'reduce' });
		try {
			const other = await context.newPage();
			await other.goto('/login');
			await other.getByLabel('ユーザー名').fill(username);
			await other.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
			await other.getByRole('button', { name: 'ログイン' }).click();
			await expect(other).toHaveURL(/\/dashboard$/);

			// Not an administrator: the URL leads to the first category instead.
			await other.goto('/settings/security');
			await expect(other).toHaveURL(/\/settings\/appearance$/);
			await expect(other.getByRole('heading', { name: 'ログイン中のセッション' })).toHaveCount(0);

			await page.goto('/settings/security');
			await expect(page.getByRole('heading', { name: 'ログイン中のセッション' })).toBeVisible();
			// The login mode is the desktop app's, not the LAN's.
			await expect(
				page.getByRole('switch', { name: 'ログイン不要モードを有効にする' })
			).toHaveCount(0);
			const own = page.getByRole('row').filter({ hasText: 'このセッション' });
			await expect(own).toContainText(ADMIN_USERNAME);
			await expect(own.getByRole('button')).toHaveCount(0);

			const row = page.getByRole('row').filter({ hasText: username });
			await expect(row).toHaveCount(1);
			await confirmInDialog(
				page,
				row.getByRole('button', { name: new RegExp(`^${username} のセッション`) }),
				{ title: 'ログアウトさせる', confirm: 'ログアウトさせる' }
			);
			await expect(row).toHaveCount(0);
			await expect(
				page.getByText(`${username} のセッションを終了しました`, { exact: true })
			).toBeVisible();
			await expect(page.getByRole('button', { name: '更新', exact: true })).toBeFocused();

			// Refused at its next request.
			await other.goto('/items');
			await expect(other).toHaveURL(/\/login$/);
		} finally {
			await context.close();
		}
	});

	test('6. viewer role: no admin nav entries, no items create button; #215 list state does not leak to a different user logging in', async () => {
		// #215/#255 review (P2): the admin sets a filter/sort and opens a row
		// right before logging out - none of it may resurrect for the VIEWER
		// who logs into this same tab next (it would show them the admin's
		// search term and which row the admin had open).
		await page.goto('/items');
		await applyColumnFilter(page, '商品名', '茶');
		const grid = page.getByRole('grid');
		const priceHeader = grid.getByRole('columnheader', { name: '価格' });
		await priceHeader.locator('.cell-body').click();
		await expect(priceHeader).toHaveAttribute('aria-sort', 'ascending');
		// #591: opening the row in the drawer marks it as the last opened one.
		const teaRow = rowWithText(page, '茶').first();
		const teaDrawer = await openInDrawer(page, teaRow, await rowItemId(teaRow));
		await page.keyboard.press('Escape');
		await expect(teaDrawer).toBeHidden();
		await expect(page).toHaveURL(/\/items$/);
		await expect(page.locator('.resource-row-last-opened')).toHaveCount(1);

		await logout(page);
		await expect(page).toHaveURL(/\/login$/);

		await page.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
		await page.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
		await page.getByRole('button', { name: 'ログイン' }).click();
		await expect(page).toHaveURL(/\/dashboard$/);

		// Sidebar.svelte hides adminOnly nav entries entirely (not just
		// disabled) for non-admin roles.
		await expect(page.getByRole('link', { name: 'ユーザー管理' })).toHaveCount(0);
		await expect(page.getByRole('link', { name: '監査ログ' })).toHaveCount(0);

		await page.goto('/items');
		await expect(page.getByRole('button', { name: '新規作成' })).toHaveCount(0);

		// The filter, sort and highlighted row the admin left behind must all
		// be gone - saved list state carries its owner and is only restored
		// for the identity the guard confirmed (the logout also cleared it;
		// scenario 6a covers the case where no logout happened in this tab).
		await filterButton(page, '商品名').click();
		await expect(
			page.getByRole('dialog', { name: '商品名の絞り込み' }).getByPlaceholder('値を入力')
		).toHaveValue('');
		await page.keyboard.press('Escape');
		await expect(grid.getByRole('columnheader', { name: '価格' })).toHaveAttribute(
			'aria-sort',
			'none'
		);
		await expect(page.locator('.resource-row-last-opened')).toHaveCount(0);

		// M20 attachments (attachments-plan §2.1: "閲覧 = viewer 以上、追加/削除 = editor
		// 以上"): open any seeded demo item (the grid always has 1,000 rows,
		// so this doesn't depend on scenario 3's item, which is deleted by
		// now) and confirm the panel renders read-only - no upload affordance.
		// #591: in the list's drawer (its `detailAfter`), read-only too.
		const anyRow = page
			.getByRole('row')
			.filter({ has: page.locator('[data-resource-open]') })
			.first();
		const viewerDrawer = await openInDrawer(page, anyRow, await rowItemId(anyRow), '開く');
		if (HAS_ATTACHMENTS) {
			await expect(viewerDrawer.getByRole('heading', { name: '添付ファイル' })).toBeVisible();
			await expect(viewerDrawer.getByLabel('添付ファイルをアップロード')).toHaveCount(0);
			await expect(viewerDrawer.getByRole('button', { name: 'アップロード' })).toHaveCount(0);
		}
		// No save button (hidden, not disabled), and nothing is marked required.
		await expect(viewerDrawer.getByRole('button', { name: '保存', exact: true })).toHaveCount(0);
		await expect(viewerDrawer.locator('.required')).toHaveCount(0);
		// #1359: no "duplicate" without the create permission, and no row menu.
		await expect(viewerDrawer.getByRole('button', { name: '複製', exact: true })).toHaveCount(0);
		await page.keyboard.press('Escape');
		await expect(viewerDrawer).toBeHidden();

		// Opened by address: the page is named "details", and the create page
		// says it is not allowed instead of showing a form.
		const viewedId = await rowItemId(anyRow);
		await page.goto(`/items/${viewedId}`);
		await expect(page.getByRole('heading', { name: '商品の詳細' })).toBeVisible();
		await expect(page.getByRole('textbox', { name: '商品名' })).toBeDisabled();
		await expect(page.getByRole('button', { name: '保存', exact: true })).toHaveCount(0);
		await page.goto('/items/new');
		await expect(page.getByText('この操作を行う権限がありません')).toBeVisible();
		await expect(page.getByRole('textbox', { name: '商品名' })).toHaveCount(0);
		await page.getByRole('link', { name: '一覧へ戻る' }).click();
		await expect(page).toHaveURL(/\/items$/);
		await anyRow.locator('[data-cell-field="id"]').click({ button: 'right' });
		await expect(page.getByRole('menu')).toHaveCount(0);

		// #1354: a viewer can select rows and export them, and is offered no delete.
		const bar = page.getByRole('group', { name: '一括操作' });
		await expect(async () => {
			await anyRow.getByRole('checkbox').check({ timeout: 1000 });
			await expect(bar).toContainText('1件を選択中', { timeout: 1000 });
		}).toPass();
		await expect(bar.getByRole('button')).toHaveText(['選択を解除']);
		const downloadPromise = page.waitForEvent('download');
		await chooseItemsMoreAction(page, 'その他の操作', '選択した1件をCSVエクスポート');
		await downloadPromise;
		await expect(page.getByText('選択した1件をエクスポートしました')).toBeVisible();
	});

	// Issue #215/#255 4th review (P2 1): two tabs of ONE browser share the
	// "Remember me" token (localStorage) but not their sessionStorage. The
	// first tab saves the admin's list state; the second tab logs the admin
	// out and logs in as the viewer with Remember me - an identity change the
	// first tab's own login/logout never saw. Opening the list in the first
	// tab again then passes the guard with the VIEWER's valid token, and must
	// not restore the admin's search term, sort or highlighted row: saved
	// state carries its owner and is only restored for the identity the
	// guard confirmed. (Issue #260 実装-2: the first tab now also follows the
	// other tab's logout to /login on its own - see below.)
	test('6a. items: after another tab switches the Remember me user, reloading this tab does not restore the previous user list state', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const first = await context.newPage();
		const second = await context.newPage();
		try {
			// Hold the first tab's event stream open without ever answering:
			// otherwise a reconnect that happens to fall between the second
			// tab's logout and login would find the token gone, end the first
			// tab's session and clear its state by itself - the stream is not
			// the path under test (the shared token's `storage` event is).
			await first.route('**/api/events', () => {});

			await first.goto('/login');
			await first.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await first.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await first.getByLabel('ログイン状態を保持する（30日間）').check();
			await first.getByRole('button', { name: 'ログイン' }).click();
			await expect(first).toHaveURL(/\/dashboard$/);

			await first.goto('/items');
			await applyColumnFilter(first, '商品名', '茶');
			const firstGrid = first.getByRole('grid');
			const firstPrice = firstGrid.getByRole('columnheader', { name: '価格' });
			await firstPrice.locator('.cell-body').click();
			await expect(firstPrice).toHaveAttribute('aria-sort', 'ascending');
			// #591: the drawer's ResourceDetail records the opened row when it is created.
			const firstTeaRow = rowWithText(first, '茶').first();
			const firstDrawer = await openInDrawer(first, firstTeaRow, await rowItemId(firstTeaRow));
			await first.keyboard.press('Escape');
			await expect(firstDrawer).toBeHidden();
			await expect(first).toHaveURL(/\/items$/);
			await expect(first.locator('.resource-row-last-opened')).toHaveCount(1);
			const savedState = () =>
				first.evaluate(() =>
					Object.keys(sessionStorage)
						.filter((key) => key.startsWith('banto.listView.'))
						.map((key) => sessionStorage.getItem(key))
						.join('\n')
				);
			expect(await savedState(), 'precondition: the admin state is saved').toContain('茶');

			// The second tab: same shared token, so it opens as the admin; then
			// the admin logs out there and the viewer logs in with Remember me.
			await second.goto('/dashboard');
			await expect(second.getByRole('button', { name: 'ユーザーメニューを開く' })).toBeVisible();
			await logout(second);
			await expect(second).toHaveURL(/\/login$/);
			// Issue #260 実装-2 (S-39, I-5): the first tab is no longer left
			// unaware - the shared token's `storage` event holds its session,
			// the confirmation finds no token, and its layout re-runs the guard
			// (generation check), which sends it to /login too.
			await expect(first).toHaveURL(/\/login$/);
			await second.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
			await second.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
			await second.getByLabel('ログイン状態を保持する（30日間）').check();
			await second.getByRole('button', { name: 'ログイン' }).click();
			await expect(second).toHaveURL(/\/dashboard$/);

			// Opening the list again in the first tab passes the guard as the
			// viewer (the shared Remember me token).
			await first.goto('/items');
			await expect(first).toHaveURL(/\/items$/);
			await expect(firstGrid).toBeVisible();
			await expect(first.getByRole('button', { name: '新規作成' })).toHaveCount(0);

			await filterButton(first, '商品名').click();
			await expect(
				first.getByRole('dialog', { name: '商品名の絞り込み' }).getByPlaceholder('値を入力')
			).toHaveValue('');
			await first.keyboard.press('Escape');
			await expect(firstPrice).toHaveAttribute('aria-sort', 'none');
			await expect(first.locator('.resource-row-last-opened')).toHaveCount(0);
			expect(await savedState(), "the admin's search term is gone").not.toContain('茶');
		} finally {
			await context.close();
		}
	});

	// Issue #215/#255 6th review: the session is still valid (check() passes)
	// but its identity cannot be fetched for a moment (a 500). That is not
	// "nobody is signed in": the guard shows its retryable error page, and
	// nothing about the session - owner, generation, saved list state - is
	// changed, so the retry restores the list exactly as it was.
	test('6b. items: an identity outage keeps the list state, and the retry restores it', async () => {
		await page.goto('/items');
		await applyColumnFilter(page, '商品名', '茶');
		await expect(rowWithText(page, '茶').first()).toBeVisible();

		const outage = (route: Route) =>
			route.fulfill({
				status: 500,
				contentType: 'application/json',
				body: JSON.stringify({ kind: 'other', message: 'identity outage' })
			});
		await page.route('**/api/auth/identity', outage);
		await page.reload();
		await expect(page.getByText('ログイン状態を確認できませんでした')).toBeVisible();
		await expect(page).toHaveURL(/\/items$/);

		await page.unroute('**/api/auth/identity', outage);
		await page.getByRole('button', { name: '再試行' }).click();
		await expect(page).toHaveURL(/\/items$/);
		await filterButton(page, '商品名').click();
		await expect(
			page.getByRole('dialog', { name: '商品名の絞り込み' }).getByPlaceholder('値を入力')
		).toHaveValue('茶');
		await page.keyboard.press('Escape');
		await clearColumnFilter(page, '商品名');
	});

	// #1312: an admin shares a view; a viewer sees and applies it but cannot
	// save for everyone or delete it; the admin removes it. Own contexts, so the
	// shared page's session and list state are left as they are.
	test('6c. items: a view shared by the admin is applied by a viewer, who cannot change it', async ({
		browser
	}) => {
		const contexts: BrowserContext[] = [];
		async function signIn(username: string, password: string): Promise<Page> {
			const context = await browser.newContext({ reducedMotion: 'reduce' });
			contexts.push(context);
			const tab = await context.newPage();
			await tab.goto('/login');
			await tab.getByLabel('ユーザー名').fill(username);
			await tab.getByLabel('パスワード', { exact: true }).fill(password);
			await tab.getByRole('button', { name: 'ログイン' }).click();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await tab.goto('/items');
			await expect(tab.getByRole('grid')).toBeVisible();
			return tab;
		}
		const sharedGroup = (tab: Page) => tab.getByRole('group', { name: '共有のビュー' });
		const sharedItem = (tab: Page) =>
			sharedGroup(tab).getByRole('menuitemradio', { name: 'e2e 共有', exact: true });
		async function openViews(tab: Page): Promise<void> {
			await tab.getByRole('button', { name: 'ビュー', exact: true }).click();
		}
		async function saveShared(tab: Page): Promise<Locator> {
			await openViews(tab);
			await tab.getByRole('menuitem', { name: '今の表示を保存…', exact: true }).click();
			const dialog = tab.getByRole('dialog', { name: '今の表示をビューとして保存' });
			await dialog.getByLabel('ビューの名前').fill('e2e 共有');
			await dialog.getByLabel('全員で使う').check();
			await dialog.getByRole('button', { name: '保存', exact: true }).click();
			return dialog;
		}

		try {
			const admin = await signIn(ADMIN_USERNAME, ADMIN_PASSWORD);
			await applyColumnFilter(admin, '商品名', '茶');
			await expect(await saveShared(admin)).toBeHidden();
			// The same name again: asked first, then replaced.
			const again = await saveShared(admin);
			const overwrite = admin.getByRole('alertdialog', { name: '共有のビューの上書き' });
			await overwrite.getByRole('button', { name: '上書き', exact: true }).click();
			await expect(again).toBeHidden();
			await openViews(admin);
			await expect(sharedItem(admin)).toHaveCount(1);
			await admin.keyboard.press('Escape');

			const viewer = await signIn(VIEWER_USERNAME, VIEWER_PASSWORD);
			await openViews(viewer);
			await sharedItem(viewer).click();
			await expect(
				viewer.getByRole('button', { name: '商品名の絞り込みを外す', exact: true })
			).toBeVisible();
			await openViews(viewer);
			await expect(sharedItem(viewer)).toHaveAttribute('aria-checked', 'true');
			await expect(
				viewer.getByRole('menuitem', { name: '共有の「e2e 共有」を削除', exact: true })
			).toHaveCount(0);
			await viewer.getByRole('menuitem', { name: '今の表示を保存…', exact: true }).click();
			const viewerDialog = viewer.getByRole('dialog', { name: '今の表示をビューとして保存' });
			await expect(viewerDialog.getByLabel('ビューの名前')).toBeVisible();
			await expect(viewerDialog.getByLabel('全員で使う')).toHaveCount(0);

			await openViews(admin);
			await admin.getByRole('menuitem', { name: '共有の「e2e 共有」を削除', exact: true }).click();
			const confirmDelete = admin.getByRole('alertdialog', { name: 'ビューの削除' });
			await expect(confirmDelete).toContainText('全員の画面から消えます');
			await confirmDelete.getByRole('button', { name: '削除', exact: true }).click();
			await expect(confirmDelete).toBeHidden();
			await openViews(admin);
			await expect(admin.getByRole('menuitem', { name: '今の表示を保存…' })).toBeVisible();
			await expect(sharedGroup(admin)).toHaveCount(0);

			// The viewer's page still holds the view: opening the menu with a key reads again.
			await viewerDialog.getByRole('button', { name: 'キャンセル', exact: true }).click();
			await expect(viewerDialog).toBeHidden();
			await viewer.getByRole('button', { name: 'ビュー', exact: true }).press('Enter');
			await expect(viewer.getByRole('menuitem', { name: '今の表示を保存…' })).toBeVisible();
			await expect(sharedGroup(viewer)).toHaveCount(0);
		} finally {
			for (const context of contexts) await context.close();
		}
	});

	// #1326: an error toast stays, so a save that fails only after the next user
	// logged in must say nothing to them (their own failures still show).
	test('6d. items: a save that fails after another user logged in is not toasted to them', async ({
		browser
	}) => {
		const OLD_FAILURE = '前の利用者の保存の失敗';
		const OWN_FAILURE = '今の利用者の読み込みの失敗';
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const other = await context.newPage();
		let release = () => {};
		const held = new Promise<void>((resolve) => (release = resolve));
		const errorToasts = other.locator('.toast[data-kind="error"]');
		const login = async (username: string, password: string) => {
			await other.getByLabel('ユーザー名').fill(username);
			await other.getByLabel('パスワード', { exact: true }).fill(password);
			await other.getByRole('button', { name: 'ログイン' }).click();
			await expect(other).toHaveURL(/\/dashboard$/);
		};
		// Client-side navigation only: a reload would drop the old page's request.
		const openItems = () => other.getByRole('link', { name: '商品', exact: true }).first().click();
		try {
			await other.goto('/login');
			await login(ADMIN_USERNAME, ADMIN_PASSWORD);
			await openItems();
			// Answered here, so nothing is written.
			await other.route('**/api/items/*', async (route) => {
				if (route.request().method() !== 'PUT') return route.fallback();
				await held;
				await route.fulfill({ status: 500, json: { kind: 'other', message: OLD_FAILURE } });
			});
			const grid = other.getByRole('grid');
			await grid.locator('[data-cell-field="price"]').first().dblclick();
			await grid.locator('.cell-editor').fill('4321');
			const sent = other.waitForRequest((request) => request.method() === 'PUT');
			await other.keyboard.press('Enter');
			await sent;

			await logout(other);
			await expect(other).toHaveURL(/\/login/);
			await login(VIEWER_USERNAME, VIEWER_PASSWORD);
			const answered = other.waitForResponse((response) => response.request().method() === 'PUT');
			release();
			await (await answered).finished();

			await other.route('**/api/items/list', (route) =>
				route.fulfill({ status: 500, json: { kind: 'other', message: OWN_FAILURE } })
			);
			await openItems();
			// The new user's own failure is on the page (a failed list load is not
			// toasted), so the old one, answered before it, would be toasted by now.
			await expect(other.getByRole('alert').filter({ hasText: OWN_FAILURE })).toBeVisible();
			await expect(errorToasts.filter({ hasText: OLD_FAILURE })).toHaveCount(0);
		} finally {
			release();
			await context.close();
		}
	});

	test('7. admin: audit log shows the login and items records', async () => {
		await logout(page);
		await expect(page).toHaveURL(/\/login$/);

		await page.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
		await page.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
		await page.getByRole('button', { name: 'ログイン' }).click();
		await expect(page).toHaveURL(/\/dashboard$/);

		await page.goto('/audit-log');

		// action is stored/filtered on its raw wire value ('login'); the grid
		// cell renders it through actionLabel() as 'ログイン'.
		await applyColumnFilter(page, 'アクション', 'login');
		await expect(rowWithText(page, 'ログイン').first()).toBeVisible();

		// #1298: export the matching day, actor and action with the same filters.
		// The cell shows the LOCAL time (`2026/11/02 16:20:00`), the CSV the stored UTC text.
		const shown = (await rowWithText(page, 'ログイン').first().innerText()).match(
			/\d{4}\/\d{2}\/\d{2}/
		)?.[0];
		if (!shown) throw new Error('No date on the login record');
		const day = shown.replaceAll('/', '-');
		await applyColumnFilter(page, 'ユーザー', ADMIN_USERNAME);
		await filterButton(page, '時刻').click();
		const dialog = page.getByRole('dialog', { name: '時刻の絞り込み' });
		await dialog.getByLabel('開始日', { exact: true }).fill(day);
		await dialog.getByLabel('終了日', { exact: true }).fill(day);
		await dialog.getByRole('button', { name: '適用' }).click();
		await expect(rowWithText(page, 'ログイン').first()).toBeVisible();

		const downloadPromise = page.waitForEvent('download');
		await page.getByRole('button', { name: 'CSVエクスポート' }).click();
		const download = await downloadPromise;
		expect(download.suggestedFilename()).toMatch(/^audit-log-.*\.csv$/);
		const csv = fs.readFileSync(await download.path(), 'utf8');
		expect(csv.startsWith('\uFEFFid,ts,actorUsername,')).toBe(true);
		const lines = csv.split('\r\n').slice(1);
		expect(lines.length).toBeGreaterThan(0);
		for (const line of lines) {
			const cells = line.split(',');
			expect(cells[1]).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/);
			// The browser shares this process's time zone: `sv-SE` writes YYYY-MM-DD.
			const stored = new Date(`${cells[1].replace(' ', 'T')}Z`);
			expect(stored.toLocaleDateString('sv-SE')).toBe(day);
			expect(cells[2]).toBe(ADMIN_USERNAME);
			expect(cells[7]).toContain('login');
		}
		await clearColumnFilter(page, '時刻');
		await clearColumnFilter(page, 'ユーザー');

		// Filters AND together, so the previous one must be cleared before a
		// resource-only filter is applied, or nothing would match.
		await clearColumnFilter(page, 'アクション');
		await applyColumnFilter(page, 'リソース', 'items');
		await expect(rowWithText(page, '商品').first()).toBeVisible();
	});

	test('7a. audit log: a 0-row filter recovers when cleared, and reload shows failures and new records', async () => {
		// Issue #248. Continues on /audit-log from scenario 7 (resource filter set).
		const countNote = page.getByTestId('audit-count-note');
		const reload = page.getByRole('button', { name: '再読み込み', exact: true });
		await clearColumnFilter(page, 'リソース');
		await expect(countNote).toContainText('件の記録があります');

		// A filter that matches nothing is a real 0-row result, not "not loaded".
		await applyColumnFilter(page, 'アクション', 'no-such-action');
		await expect(countNote).toHaveText('該当する記録はありません（0件）。');
		// Clearing it must reach the server although the grid now reports an
		// empty window {0, 0} (the old page made no request here).
		await clearColumnFilter(page, 'アクション');
		await expect(countNote).toContainText('件の記録があります');
		const before = Number((await countNote.innerText()).replace(/[^0-9]/g, ''));
		expect(before).toBeGreaterThan(0);

		// A failed read is shown on the page (not only as a toast) and
		// "再読み込み" recovers from it.
		await page.route('**/api/audit-log/list**', (route) =>
			route.fulfill({
				status: 500,
				contentType: 'application/json',
				body: JSON.stringify({ kind: 'other', message: 'e2e: list failed' })
			})
		);
		await reload.click();
		await expect(
			page.getByRole('alert').filter({ hasText: '監査ログを読み込めませんでした' })
		).toBeVisible();
		// One failure, one place: the page says it, so no toast.
		await expect(page.locator('.toast').filter({ hasText: 'e2e: list failed' })).toHaveCount(0);
		await page.unrouteAll({ behavior: 'wait' });

		// Record one more entry (a no-op retention-policy save is audited as
		// settings_change). The list keeps its snapshot until "再読み込み".
		await page.evaluate(async () => {
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const headers = {
				'X-Banto-Client': 'banto',
				Authorization: `Bearer ${token}`,
				'Content-Type': 'application/json'
			};
			const current = await fetch('/api/audit-log/config', { headers });
			if (!current.ok) throw new Error(`get config failed: ${current.status}`);
			const saved = await fetch('/api/audit-log/config', {
				method: 'PUT',
				headers,
				body: JSON.stringify(await current.json())
			});
			if (!saved.ok) throw new Error(`put config failed: ${saved.status}`);
		});
		await reload.click();
		await expect(
			page.getByRole('alert').filter({ hasText: '監査ログを読み込めませんでした' })
		).toHaveCount(0);
		await expect(countNote).toContainText(
			`${(before + 1).toLocaleString('ja-JP')}件の記録があります`
		);
		await expect(rowWithText(page, '設定変更').first()).toBeVisible();
	});

	test('7a2. audit log: filtering by a local day keeps records whose UTC day differs (#1346)', async ({
		browser
	}) => {
		// A zone whose calendar day differs from UTC's right now, whatever the hour.
		const zone = new Date().getUTCHours() >= 10 ? 'Pacific/Kiritimati' : 'Etc/GMT+12';
		// Its own context: the shared page keeps its time zone and session.
		const context = await browser.newContext({ reducedMotion: 'reduce', timezoneId: zone });
		try {
			const tab = await context.newPage();
			await loginAsFirstAdmin(tab);
			await tab.goto('/audit-log');
			await applyColumnFilter(tab, 'アクション', 'login');
			// Newest first: the first row is the login just made.
			const newest = tab.locator('[data-cell-field="ts"][role="gridcell"]').first();
			const day = new Intl.DateTimeFormat('sv-SE', { timeZone: zone }).format(new Date());
			expect(day).not.toBe(new Date().toISOString().slice(0, 10));
			await expect(newest).toContainText(day.replaceAll('-', '/'));
			const shown = await newest.innerText();

			await filterButton(tab, '時刻').click();
			const dialog = tab.getByRole('dialog', { name: '時刻の絞り込み' });
			await dialog.getByLabel('開始日', { exact: true }).fill(day);
			await dialog.getByLabel('終了日', { exact: true }).fill(day);
			await dialog.getByRole('button', { name: '適用' }).click();
			await expect(dialog).toHaveCount(0);
			await expect(tab.getByTestId('audit-count-note')).toContainText('件の記録があります');
			await expect(newest).toHaveText(shown);
		} finally {
			await context.close();
		}
	});

	// #591 stage 2: the drawer's 履歴 tab (the audit log of the record) is for
	// admins only. An editor and a viewer see the detail directly - no tablist,
	// no 履歴 tab - and the form is still there (editable / read-only).
	test('7b. items drawer: editor and viewer get no 履歴 tab, the detail is shown as is', async () => {
		test.setTimeout(60_000);
		const EDITOR_USERNAME = 'e2e-editor';
		const EDITOR_PASSWORD = 'E2eEditorPass1';

		// The editor account is created through the API from the admin's own
		// session (scenario 5 keeps the users list as the later scenarios expect).
		const editorId = await page.evaluate(
			async ({ username, password }) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const created = await fetch('/api/users', {
					method: 'POST',
					headers: {
						'X-Banto-Client': 'banto',
						Authorization: `Bearer ${token}`,
						'Content-Type': 'application/json'
					},
					body: JSON.stringify({
						username,
						password,
						displayName: 'E2E編集者',
						role: 'editor'
					})
				});
				if (!created.ok) throw new Error(`create editor failed: ${created.status}`);
				return ((await created.json()) as { id: number }).id;
			},
			{ username: EDITOR_USERNAME, password: EDITOR_PASSWORD }
		);

		async function loginAs(username: string, password: string): Promise<void> {
			await logout(page);
			await expect(page).toHaveURL(/\/login$/);
			await page.getByLabel('ユーザー名').fill(username);
			await page.getByLabel('パスワード', { exact: true }).fill(password);
			await page.getByRole('button', { name: 'ログイン' }).click();
			await expect(page).toHaveURL(/\/dashboard$/);
		}

		// The same row is opened for every role (its id is fixed from the
		// admin's first look), so only the role differs between the drawers.
		let targetId: string | null = null;
		async function openTargetRowDrawer(action: RowAction = '編集'): Promise<Locator> {
			await page.goto('/items');
			const rows = page.getByRole('row').filter({ has: page.locator('[data-resource-open]') });
			if (targetId === null) targetId = await rowItemId(rows.first());
			const row = rows.filter({ has: page.locator(`[data-resource-open="${targetId}"]`) }).first();
			return openInDrawer(page, row, targetId, action);
		}

		let cleanupError: unknown;
		try {
			// Control: the admin sees the 履歴 tab on that very row, so the
			// locator is right and only the role explains its absence below.
			const adminDrawer = await openTargetRowDrawer();
			await expect(adminDrawer.getByRole('tab', { name: '履歴', exact: true })).toBeVisible();
			await page.keyboard.press('Escape');
			await expect(adminDrawer).toBeHidden();

			await loginAs(EDITOR_USERNAME, EDITOR_PASSWORD);
			const editorDrawer = await openTargetRowDrawer();
			await expect(editorDrawer.getByRole('tablist')).toHaveCount(0);
			await expect(editorDrawer.getByRole('tab', { name: '履歴', exact: true })).toHaveCount(0);
			await expect(editorDrawer.getByRole('spinbutton', { name: /^価格/ })).toBeEditable();
			await expect(editorDrawer.getByRole('button', { name: '保存', exact: true })).toBeVisible();
			await page.keyboard.press('Escape');
			await expect(editorDrawer).toBeHidden();

			await loginAs(VIEWER_USERNAME, VIEWER_PASSWORD);
			const viewerDrawer = await openTargetRowDrawer('開く');
			await expect(viewerDrawer.getByRole('tablist')).toHaveCount(0);
			await expect(viewerDrawer.getByRole('tab', { name: '履歴', exact: true })).toHaveCount(0);
			await expect(viewerDrawer.getByRole('spinbutton', { name: /^価格/ })).not.toBeEditable();
			await expect(viewerDrawer.getByRole('button', { name: '保存', exact: true })).toHaveCount(0);
			await page.keyboard.press('Escape');
			await expect(viewerDrawer).toBeHidden();
		} finally {
			// Cleanup must not hide the original failure: if a role check failed
			// the drawer is still open and its overlay covers the header, so
			// close it first, and let the original exception win over any
			// cleanup error.
			try {
				if (targetId !== null) {
					const openDrawer = itemDrawer(page, targetId);
					if (await openDrawer.isVisible()) {
						await page.keyboard.press('Escape');
						await expect(openDrawer).toBeHidden({ timeout: 5_000 });
					}
				}
				// Later scenarios continue as the admin, and the editor is removed again.
				await loginAs(ADMIN_USERNAME, ADMIN_PASSWORD);
				await page.evaluate(async (id) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const res = await fetch(`/api/users/${id}`, {
						method: 'DELETE',
						headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
					});
					if (!res.ok) throw new Error(`delete editor failed: ${res.status}`);
				}, editorId);
			} catch (error) {
				// Rethrown below only when the test body itself passed.
				cleanupError = error;
			}
		}
		if (cleanupError !== undefined) throw cleanupError;
	});

	test('8. items detail: attachments upload, thumbnail, history, and delete', async () => {
		test.skip(!HAS_ATTACHMENTS, 'needs @banto/attachments');
		await page.goto('/items');
		await page.getByRole('button', { name: '新規作成' }).click();
		await expect(page).toHaveURL(/\/items\/new$/);

		await page.getByLabel('商品名').fill(ATTACHMENT_ITEM_NAME);
		await page.getByLabel('価格').fill(String(ITEM_PRICE));
		await page.getByLabel('在庫').fill(String(ITEM_STOCK));
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);

		await applyColumnFilter(page, '商品名', ATTACHMENT_ITEM_NAME);
		const row = rowWithText(page, ATTACHMENT_ITEM_NAME);
		await expect(row).toBeVisible();
		const itemId = await rowItemId(row);
		const href = `/items/${itemId}`;

		await page.goto(href);
		await expect(page.getByRole('heading', { name: '添付ファイル' })).toBeVisible();
		await expect(page.getByText('添付ファイルはありません')).toBeVisible();

		const uploadInput = page.getByLabel('添付ファイルをアップロード');

		// 1. Upload a PNG image - it goes into the thumbnail grid as an <img>
		// (AttachmentsPanel.svelte's `grouped.withThumbnail`).
		await uploadInput.setInputFiles({
			name: PNG_FILE_NAME,
			mimeType: 'image/png',
			buffer: minimalPngBuffer()
		});
		await expect(page.getByRole('img', { name: PNG_FILE_NAME, exact: true })).toBeVisible();

		// 2. Upload a non-image file - it goes into the plain file-row list
		// with its name and an extension badge (`fileTypeLabel`), not the
		// thumbnail grid.
		await uploadInput.setInputFiles({
			name: TXT_FILE_NAME,
			mimeType: 'text/plain',
			buffer: Buffer.from('e2e attachment smoke test\n', 'utf-8')
		});
		const fileRow = page.locator('.file-row').filter({ hasText: TXT_FILE_NAME });
		await expect(fileRow).toBeVisible();
		await expect(fileRow.getByText('TXT', { exact: true })).toBeVisible();

		// 3. Delete the text file first (the in-page confirm dialog the app
		// injects as `confirmDelete`, Issue #556). Partial state: the
		// file-row list empties out but the PNG thumbnail is still there.
		await confirmInDialog(page, fileRow.getByRole('button', { name: '削除' }), {
			title: '削除の確認',
			confirm: '削除'
		});
		await expect(fileRow).toHaveCount(0);
		await expect(page.getByRole('img', { name: PNG_FILE_NAME, exact: true })).toBeVisible();

		// 4. Delete the PNG too - the panel returns to its empty-state copy.
		const thumbTile = page.locator('.thumb-tile').filter({ hasText: PNG_FILE_NAME });
		await confirmInDialog(page, thumbTile.getByRole('button', { name: '削除' }), {
			title: '削除の確認',
			confirm: '削除'
		});
		await expect(page.getByText('添付ファイルはありません')).toBeVisible();

		// The parent record's history includes both actions on the removed file.
		await page.goto('/items');
		await applyColumnFilter(page, '商品名', ATTACHMENT_ITEM_NAME);
		const historyRow = rowWithText(page, ATTACHMENT_ITEM_NAME);
		const drawer = await openInDrawer(page, historyRow, itemId);
		await drawer.getByRole('tab', { name: '履歴', exact: true }).click();
		const historyTable = drawer.getByRole('table', { name: /履歴/ });
		await expect(
			historyTable.getByRole('cell', { name: `添付ファイル：作成（${TXT_FILE_NAME}）` })
		).toBeVisible();
		await expect(
			historyTable.getByRole('cell', { name: `添付ファイル：削除（${TXT_FILE_NAME}）` })
		).toBeVisible();
		await page.goto(href);

		// #1297: only a static raster reaches the panel. An SVG <script>
		// would turn this green rectangle red in a document context.
		await uploadInput.setInputFiles({
			name: 'drawing.svg',
			mimeType: 'application/octet-stream',
			buffer: Buffer.from(
				'<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32">' +
					'<rect width="32" height="32" fill="green"/>' +
					'<script>document.querySelector("rect").setAttribute("fill","red")</script></svg>'
			)
		});
		const drawing = page.getByRole('img', { name: 'drawing.svg' });
		await expect(drawing).toBeVisible();
		expect(
			await drawing.evaluate(async (node: HTMLImageElement) => {
				await node.decode();
				const ctx = document.createElement('canvas').getContext('2d')!;
				ctx.drawImage(node, 0, 0);
				return [node.naturalWidth, ...ctx.getImageData(5, 5, 1, 1).data];
			})
		).toEqual([256, 0, 128, 0, 255]);
		await confirmInDialog(
			page,
			page
				.locator('.thumb-tile')
				.filter({ hasText: 'drawing.svg' })
				.getByRole('button', { name: '削除' }),
			{
				title: '削除の確認',
				confirm: '削除'
			}
		);
		await expect(drawing).toHaveCount(0);
		// #1355: the deleted file's button is gone; the focus is not.
		await expect(page.getByRole('button', { name: 'アップロード', exact: true })).toBeFocused();

		// 5. Re-upload one attachment and deliberately leave it in place: the
		// cleanup step below deletes the item itself while it still owns an
		// attachment, exercising the demo wiring's orphan cleanup
		// (`delete_for_record("items", id)`, attachments-plan §3.8) rather than only ever
		// deleting items with zero attachments.
		await uploadInput.setInputFiles({
			name: PNG_FILE_NAME_2,
			mimeType: 'image/png',
			buffer: minimalPngBuffer()
		});
		await expect(page.getByRole('img', { name: PNG_FILE_NAME_2, exact: true })).toBeVisible();

		// 6. #1355: several files from one pick, then one dropped on the panel.
		// They stay: the cleanup below sweeps them with the item.
		const attachedRow = (name: string) => page.locator('.file-row').filter({ hasText: name });
		await uploadInput.setInputFiles(
			['multi-a.txt', 'multi-b.txt'].map((name) => ({
				name,
				mimeType: 'text/plain',
				buffer: Buffer.from(name, 'utf-8')
			}))
		);
		await expect(attachedRow('multi-a.txt')).toBeVisible();
		await expect(attachedRow('multi-b.txt')).toBeVisible();
		const dataTransfer = await page.evaluateHandle(() => {
			const data = new DataTransfer();
			data.items.add(new File(['dropped'], 'dropped.txt', { type: 'text/plain' }));
			return data;
		});
		const panel = page.locator('section.panel').filter({ has: uploadInput });
		await panel.dispatchEvent('dragover', { dataTransfer });
		await expect(panel.getByText('ここにドロップして追加')).toBeVisible();
		await panel.dispatchEvent('drop', { dataTransfer });
		await expect(attachedRow('dropped.txt')).toBeVisible();

		// Cleanup: delete the scenario item (`.form-panel`-scoped - the
		// attachment tile above has its own same-labelled "削除" button, so an
		// unscoped getByRole would be ambiguous). Deleting an item that still
		// has an attachment must not error.
		await deleteOpenRecord(page);
		await expect(page).toHaveURL(/\/items$/);

		await page.goto(href);
		await expect(page.getByText('商品が見つかりません')).toBeVisible();
	});

	test('8b. items: files chosen on the create form upload after the save; a failed upload is retried on the edit form (#714)', async () => {
		test.skip(!HAS_ATTACHMENTS, 'needs @banto/attachments');
		const name = `E2Eファイル欄商品-${Date.now()}`;
		const fillItem = async () => {
			await page.goto('/items/new');
			await page.getByLabel('商品名').fill(name);
			await page.getByLabel('価格').fill(String(ITEM_PRICE));
			await page.getByLabel('在庫').fill(String(ITEM_STOCK));
		};
		const group = page.getByRole('group', { name: '添付ファイル' });
		const png = { name: PNG_FILE_NAME, mimeType: 'image/png', buffer: minimalPngBuffer() };

		// 1. A chosen file waits on the create form, then uploads once the record exists.
		await fillItem();
		await group.locator('input[type=file]').setInputFiles(png);
		await expect(
			group.getByText('選んだファイルは、保存のあとでアップロードされます')
		).toBeVisible();
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);
		await applyColumnFilter(page, '商品名', name);
		const row = rowWithText(page, name);
		const id = await rowItemId(row);
		await page.goto(`/items/${id}`);
		await expect(page.getByRole('img', { name: PNG_FILE_NAME, exact: true })).toBeVisible();
		await deleteOpenRecord(page);
		await expect(page).toHaveURL(/\/items$/);

		// 2. The upload fails once: the record stays, its edit form opens with the file
		// still pending and the reason shown; 再試行 uploads it.
		let refuse = true;
		await page.route('**/api/attachments?*', async (route) => {
			if (refuse && route.request().method() === 'POST') await route.abort('failed');
			else await route.continue();
		});
		await fillItem();
		await group.locator('input[type=file]').setInputFiles(png);
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items\/\d+$/);
		const failed = page.getByRole('group', { name: '添付ファイル' });
		await expect(failed.getByRole('alert')).toHaveText('サーバーに接続できません');
		refuse = false;
		await failed.getByRole('button', { name: `${PNG_FILE_NAME}: 再試行` }).click();
		await expect(failed.getByRole('alert')).toHaveCount(0);
		await expect(failed.getByText(PNG_FILE_NAME)).toBeVisible();
		await page.unroute('**/api/attachments?*');

		// Cleanup: the item and its attachment.
		await deleteOpenRecord(page);
		await expect(page).toHaveURL(/\/items$/);
	});

	test('8c. items: a second save while the files of a create are still uploading does not create the record twice (#714)', async () => {
		test.skip(!HAS_ATTACHMENTS, 'needs @banto/attachments');
		const name = `E2E二重保存商品-${Date.now()}`;
		let release: () => void = () => {};
		const held = new Promise<void>((resolve) => (release = resolve));
		let uploadHeld: () => void = () => {};
		const uploadStarted = new Promise<void>((resolve) => (uploadHeld = resolve));
		await page.route('**/api/attachments?*', async (route) => {
			if (route.request().method() === 'POST') {
				uploadHeld();
				await held;
			}
			await route.continue();
		});
		await page.goto('/items/new');
		await page.getByLabel('商品名').fill(name);
		await page.getByLabel('価格').fill(String(ITEM_PRICE));
		await page.getByLabel('在庫').fill(String(ITEM_STOCK));
		await page
			.getByRole('group', { name: '添付ファイル' })
			.locator('input[type=file]')
			.setInputFiles({ name: PNG_FILE_NAME, mimeType: 'image/png', buffer: minimalPngBuffer() });
		await page.getByRole('button', { name: '保存' }).click();
		// The record exists, the upload is held: Enter in a field must not save again.
		await uploadStarted;
		// #1355: an upload that takes long shows its progress on the file's row.
		await expect(page.getByRole('progressbar', { name: PNG_FILE_NAME })).toBeVisible();
		await page.getByLabel('商品名').press('Enter');
		await page.getByLabel('商品名').press('Enter');
		release();
		await expect(page).toHaveURL(/\/items$/);
		await page.unroute('**/api/attachments?*');

		await applyColumnFilter(page, '商品名', name);
		await expect(rowWithText(page, name)).toHaveCount(1);
		const id = await rowItemId(rowWithText(page, name));
		await page.goto(`/items/${id}`);
		await deleteOpenRecord(page);
		await expect(page).toHaveURL(/\/items$/);
	});

	test('8d. items: a PDF attachment opens inside the page, on the detail page and over the drawer (#1355)', async () => {
		test.skip(!HAS_ATTACHMENTS || !HAS_PDF, 'needs @banto/attachments and the PDF viewer');
		const name = `E2E PDF添付商品-${Date.now()}`;
		const create = async (itemName: string): Promise<string> => {
			await page.goto('/items/new');
			await page.getByLabel('商品名').fill(itemName);
			await page.getByLabel('価格').fill(String(ITEM_PRICE));
			await page.getByLabel('在庫').fill(String(ITEM_STOCK));
			await page.getByRole('button', { name: '保存' }).click();
			await expect(page).toHaveURL(/\/items$/);
			await applyColumnFilter(page, '商品名', itemName);
			return rowItemId(rowWithText(page, itemName));
		};
		const itemId = await create(name);
		// The row below it in the list, without attachments.
		const nextId = await create(`${name}-次`);
		const href = `/items/${itemId}`;
		await page.goto(href);

		const uploadInput = page.getByLabel('添付ファイルをアップロード');
		await uploadInput.setInputFiles({
			name: 'manual.pdf',
			mimeType: 'application/pdf',
			buffer: fs.readFileSync(
				new URL('../../apps/admin-template/static/ui-demo/pdf/sample.pdf', import.meta.url)
			)
		});
		// The next pick is refused while the first one is on its way.
		await expect(page.locator('.file-row').filter({ hasText: 'manual.pdf' })).toBeVisible();
		// Only the head says PDF: the server takes it as one, the viewer cannot open it.
		await uploadInput.setInputFiles({
			name: 'broken.pdf',
			mimeType: 'application/pdf',
			buffer: Buffer.from('%PDF-1.7\nnot a document\n', 'utf-8')
		});
		const row = (file: string) => page.locator('.file-row').filter({ hasText: file });
		const open = row('manual.pdf').getByRole('button', { name: 'manual.pdf: 開く', exact: true });
		const dialog = page.getByRole('dialog', { name: 'manual.pdf' });
		const canvas = dialog.getByTestId('page-canvas');
		// The reload after the second upload draws the list anew: wait for it, or
		// the button that opens the dialog is gone when the focus comes back.
		await expect(row('broken.pdf')).toBeVisible();

		await open.click();
		await expect(canvas).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(dialog).toHaveCount(0);
		await expect(open).toBeFocused();

		await row('broken.pdf').getByRole('button', { name: 'broken.pdf: 開く', exact: true }).click();
		const broken = page.getByRole('dialog', { name: 'broken.pdf' });
		await expect(broken.getByRole('alert')).toBeVisible();
		const download = page.waitForEvent('download');
		await broken.getByRole('button', { name: 'ダウンロード', exact: true }).click();
		expect((await download).suggestedFilename()).toBe('broken.pdf');
		await page.keyboard.press('Escape');
		await expect(broken).toHaveCount(0);

		// The row with three buttons stays inside a narrow screen.
		await page.setViewportSize({ width: 375, height: 800 });
		const buttons = row('manual.pdf').getByRole('button');
		await expect(buttons).toHaveCount(3);
		for (const button of await buttons.all()) {
			const box = (await button.boundingBox())!;
			expect(box.x + box.width).toBeLessThanOrEqual(375);
		}
		await page.setViewportSize(SUITE_VIEWPORT);

		// Over the list's drawer, with a `backdrop-filter` on its panel (what the
		// glass preset asks for): a dialog drawn inside would be confined to it.
		await page.goto('/items');
		await applyColumnFilter(page, '商品名', name);
		const drawer = await openInDrawer(
			page,
			rowWithText(page, name).filter({ hasNotText: `${name}-次` }),
			itemId
		);
		await drawer.evaluate((panel: HTMLElement) => (panel.style.backdropFilter = 'blur(14px)'));
		const openInPanel = drawer
			.locator('.file-row')
			.filter({ hasText: 'manual.pdf' })
			.getByRole('button', { name: 'manual.pdf: 開く', exact: true });
		await openInPanel.click();
		await expect(canvas).toBeVisible();
		await expect
			.poll(async () => {
				const box = (await dialog.boundingBox())!;
				return Math.abs(box.x + box.width / 2 - SUITE_VIEWPORT.width / 2);
			})
			.toBeLessThan(2);
		await page.keyboard.press('Escape');
		await expect(dialog).toHaveCount(0);
		await expect(drawer).toBeVisible();
		await expect(openInPanel).toBeFocused();

		// The drawer's key for the next record does not reach it from the dialog.
		// When the record does change underneath, the PDF of the one before goes.
		await openInPanel.click();
		await expect(canvas).toBeVisible();
		await page.keyboard.press('Alt+ArrowDown');
		await expect(drawer).toBeVisible();
		await expect(canvas).toBeVisible();
		await drawer.getByRole('button', { name: '次の行（Alt+↓）' }).dispatchEvent('click');
		await expect(itemDrawer(page, nextId)).toBeVisible();
		await expect(dialog).toHaveCount(0);

		// Cleanup (the reload also drops the style set above).
		for (const id of [itemId, nextId]) {
			await page.goto(`/items/${id}`);
			await deleteOpenRecord(page);
			await expect(page).toHaveURL(/\/items$/);
		}
	});

	// Record comments (#1365, record-comments-design §4.2, §4.5): the panel below
	// the attachments, on the detail page and in the list's drawer. Three
	// sessions look at one item. (Viewer-public has a server of its own:
	// tests-public-viewer/with-login.)
	test('8e. items: a comment reaches another user without a reload, only its writer edits it, and a draft asks before leaving (#1365)', async ({
		browser
	}) => {
		test.skip(!HAS_COMMENTS, 'needs @banto/comments');
		test.setTimeout(120_000);
		const EDITOR_USERNAME = 'e2e-commenter';
		const EDITOR_PASSWORD = 'E2eCommenterPass1';
		const EDITOR_NAME = 'E2Eコメント編集者';
		const stamp = Date.now();
		const adminText = `管理者のコメント-${stamp}`;
		const editorText = `編集者のコメント-${stamp}`;
		const editedText = `編集者が直したコメント-${stamp}`;
		const draftText = `書きかけ-${stamp}`;
		const unavailable = 'コメントを表示できません。レコードが見つからないか、権限がありません';

		const itemName = `E2Eコメント商品-${stamp}`;
		await page.goto('/items/new');
		await page.getByLabel('商品名').fill(itemName);
		await page.getByLabel('価格').fill(String(ITEM_PRICE));
		await page.getByLabel('在庫').fill(String(ITEM_STOCK));
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);
		// A second row of the same filter: a record the drawer can move to.
		const neighbourId = await page.evaluate(async (name) => {
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const res = await fetch('/api/items', {
				method: 'POST',
				headers: {
					'Content-Type': 'application/json',
					'X-Banto-Client': 'banto',
					Authorization: `Bearer ${token}`
				},
				body: JSON.stringify({ name, price: 1, stock: 1 })
			});
			if (!res.ok) throw new Error(`create failed: ${res.status}`);
			return ((await res.json()) as { id: number }).id;
		}, `E2E隣の商品-${stamp}`);
		await applyColumnFilter(page, '商品名', String(stamp));
		const itemId = await rowItemId(rowWithText(page, itemName));
		const href = `/items/${itemId}`;

		// The editor account, from the admin's own session (as in 7b).
		const editorId = await page.evaluate(
			async ({ username, password, displayName }) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const created = await fetch('/api/users', {
					method: 'POST',
					headers: {
						'X-Banto-Client': 'banto',
						Authorization: `Bearer ${token}`,
						'Content-Type': 'application/json'
					},
					body: JSON.stringify({ username, password, displayName, role: 'editor' })
				});
				if (!created.ok) throw new Error(`create editor failed: ${created.status}`);
				return ((await created.json()) as { id: number }).id;
			},
			{ username: EDITOR_USERNAME, password: EDITOR_PASSWORD, displayName: EDITOR_NAME }
		);

		const contexts: BrowserContext[] = [];
		async function signIn(username: string, password: string): Promise<Page> {
			const context = await browser.newContext({ reducedMotion: 'reduce' });
			contexts.push(context);
			const tab = await context.newPage();
			await tab.goto('/login');
			await tab.getByLabel('ユーザー名').fill(username);
			await tab.getByLabel('パスワード', { exact: true }).fill(password);
			await tab.getByRole('button', { name: 'ログイン' }).click();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await tab.goto(href);
			await expect(panelOf(tab)).toBeVisible();
			return tab;
		}
		const panelOf = (tab: Page | Locator) =>
			tab.getByRole('region', { name: 'コメント', exact: true });
		const composerOf = (tab: Page | Locator) => panelOf(tab).getByLabel('コメントを書く');
		const commentOf = (tab: Page | Locator, text: string) =>
			panelOf(tab).locator('.comment').filter({ hasText: text });
		async function write(tab: Page, text: string): Promise<void> {
			await composerOf(tab).fill(text);
			await panelOf(tab).getByRole('button', { name: '書き込む', exact: true }).click();
			await expect(commentOf(tab, text)).toBeVisible();
			await expect(composerOf(tab)).toHaveValue('');
		}

		const dialogs = trackDialogs(page);
		let cleanupError: unknown;
		try {
			await page.goto(href);
			await expect(panelOf(page).getByText('コメントはありません')).toBeVisible();
			const editor = await signIn(EDITOR_USERNAME, EDITOR_PASSWORD);

			// The admin writes: the editor's open page shows it, and may not touch it.
			await write(page, adminText);
			const adminsAtEditor = commentOf(editor, adminText);
			await expect(adminsAtEditor).toBeVisible();
			await expect(adminsAtEditor.getByText(ADMIN_DISPLAY_NAME, { exact: true })).toBeVisible();
			await expect(adminsAtEditor.getByRole('button')).toHaveCount(0);

			// The editor writes: the writer edits and deletes, the admin only deletes.
			await write(editor, editorText);
			const own = commentOf(editor, editorText);
			await expect(own.getByRole('button', { name: /: 編集$/ })).toBeVisible();
			await expect(own.getByRole('button', { name: /: 削除$/ })).toBeVisible();
			const editorsAtAdmin = commentOf(page, editorText);
			await expect(editorsAtAdmin).toBeVisible();
			await expect(editorsAtAdmin.getByText(EDITOR_NAME, { exact: true })).toBeVisible();
			await expect(editorsAtAdmin.getByRole('button', { name: /: 編集$/ })).toHaveCount(0);
			await expect(editorsAtAdmin.getByRole('button', { name: /: 削除$/ })).toBeVisible();

			// An edit reaches the other page too, marked as edited.
			await own.getByRole('button', { name: /: 編集$/ }).click();
			await panelOf(editor)
				.getByRole('textbox', { name: /のコメントを編集$/ })
				.fill(editedText);
			await panelOf(editor).getByRole('button', { name: '保存', exact: true }).click();
			await expect(commentOf(editor, editedText).getByText('編集済み')).toBeVisible();
			await expect(commentOf(page, editedText).getByText('編集済み')).toBeVisible();
			await expect(commentOf(page, editorText)).toHaveCount(0);

			// On the editor's page (axe needs a page of a context of its own): the
			// field, a comment of its own with both buttons, and one of someone else.
			const scan = await new AxeBuilder({ page: editor })
				.include('section:has(.comment-list)')
				.withTags(['wcag2a', 'wcag2aa'])
				.analyze();
			expect(scan.violations.map((violation) => violation.id)).toEqual([]);

			// A viewer reads, and gets neither the field nor a button.
			const viewer = await signIn(VIEWER_USERNAME, VIEWER_PASSWORD);
			await expect(commentOf(viewer, adminText)).toBeVisible();
			await expect(commentOf(viewer, editedText)).toBeVisible();
			await expect(composerOf(viewer)).toHaveCount(0);
			await expect(panelOf(viewer).getByRole('button')).toHaveCount(0);

			// A comment is no unseen change of 商品: no nav badge on another screen.
			await editor.goto('/dashboard');
			await expect(editor.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await write(page, `${adminText}-2`);
			await expect(commentOf(viewer, `${adminText}-2`)).toBeVisible();
			await expect(editor.locator('.nav-badge')).toHaveCount(0);
			await editor.goto(href);
			await expect(commentOf(editor, `${adminText}-2`)).toBeVisible();

			// A comment being written asks before leaving, and is no "unsaved" of the form.
			await composerOf(page).fill(draftText);
			await expect(page.getByText('未保存の変更があります')).toHaveCount(0);
			dialogs.answer(false);
			await page.getByRole('link', { name: '一覧へ戻る' }).click();
			await expect.poll(() => dialogs.messages).toEqual([LEAVE_PROMPT]);
			await expect(page).toHaveURL(new RegExp(`${href}$`));
			await expect(composerOf(page)).toHaveValue(draftText);

			// Saving the form does not take it away either: the move to the list asks.
			const price = page.getByRole('spinbutton', { name: /^価格/ });
			await price.fill(String(ITEM_PRICE + 1));
			dialogs.answer(false);
			await page.getByRole('button', { name: '保存', exact: true }).click();
			await expect.poll(() => dialogs.messages).toHaveLength(2);
			await expect(page).toHaveURL(new RegExp(`${href}$`));
			await expect(composerOf(page)).toHaveValue(draftText);
			await expect(price).toHaveValue(String(ITEM_PRICE + 1));
			await expect(page.getByText('未保存の変更があります')).toHaveCount(0);

			// Agreeing leaves. In the drawer, closing asks the same way.
			dialogs.answer(true);
			await page.getByRole('link', { name: '一覧へ戻る' }).click();
			await expect(page).toHaveURL(/\/items$/);
			expect(dialogs.messages).toHaveLength(3);
			const drawer = await openInDrawer(page, rowWithText(page, itemName), itemId);
			await expect(commentOf(drawer, adminText).first()).toBeVisible();
			await composerOf(drawer).fill(draftText);
			const discard = page.getByRole('alertdialog', { name: '未保存の変更' });
			await drawer.getByRole('button', { name: '閉じる', exact: true }).first().click();
			await expect(discard).toBeVisible();
			await discard.getByRole('button', { name: 'キャンセル', exact: true }).click();
			await expect(discard).toBeHidden();
			await expect(composerOf(drawer)).toHaveValue(draftText);
			await drawer.getByRole('button', { name: '閉じる', exact: true }).first().click();
			await discard.getByRole('button', { name: '変更を取り消す', exact: true }).click();
			await expect(drawer).toBeHidden();

			// Sent and not answered yet: "discard" would be a lie (it lands all
			// the same), so the drawer stays without asking, also with an emptied
			// field and for the move to another record. Then it closes.
			const sentText = `送信中-${stamp}`;
			const resentText = `保存中-${stamp}`;
			const again = await openInDrawer(page, rowWithText(page, itemName), itemId);
			const close = again.getByRole('button', { name: '閉じる', exact: true }).first();
			// Newest first or last: one of the two has a record to go to.
			const move = again
				.getByRole('button', { name: /^(前|次)の行/ })
				.and(again.locator('button:enabled'))
				.first();
			await expect(move).toBeVisible();
			for (const method of ['POST', 'PUT']) {
				let release = () => {};
				const held = new Promise<void>((resolve) => (release = resolve));
				let arrived = () => {};
				const onItsWay = new Promise<void>((resolve) => (arrived = resolve));
				await page.route(/\/api\/comments(\/\d+)?$/, async (route) => {
					if (route.request().method() === method) {
						arrived();
						await held;
					}
					await route.continue();
				});
				if (method === 'POST') {
					await composerOf(again).fill(sentText);
					await panelOf(again).getByRole('button', { name: '書き込む', exact: true }).click();
					await onItsWay;
					await composerOf(again).fill('');
				} else {
					await commentOf(again, sentText)
						.getByRole('button', { name: /: 編集$/ })
						.click();
					await panelOf(again)
						.getByRole('textbox', { name: /のコメントを編集$/ })
						.fill(resentText);
					await panelOf(again).getByRole('button', { name: '保存', exact: true }).click();
					await onItsWay;
				}
				await close.click();
				await move.click();
				await expect(again).toBeVisible();
				await expect(discard).toHaveCount(0);
				release();
				await expect(commentOf(again, method === 'POST' ? sentText : resentText)).toBeVisible();
				await page.unroute(/\/api\/comments(\/\d+)?$/);
			}
			await close.click();
			await expect(again).toBeHidden();
			await expect(discard).toHaveCount(0);

			// The full page may be left while it is sent, so the question says
			// that what was sent stays, and it does.
			const leftText = `送信中に移動-${stamp}`;
			await page.goto(href);
			await expect(commentOf(page, editedText)).toBeVisible();
			let releasePost = () => {};
			const heldPost = new Promise<void>((resolve) => (releasePost = resolve));
			await page.route(/\/api\/comments$/, async (route) => {
				if (route.request().method() === 'POST') await heldPost;
				await route.continue();
			});
			await composerOf(page).fill(leftText);
			const posted = page.waitForRequest(
				(request) => request.method() === 'POST' && request.url().endsWith('/api/comments')
			);
			await panelOf(page).getByRole('button', { name: '書き込む', exact: true }).click();
			await posted;
			dialogs.answer(true);
			await page.getByRole('link', { name: '一覧へ戻る' }).click();
			await expect(page).toHaveURL(/\/items$/);
			expect(dialogs.messages.at(-1)).toBe(SENDING_PROMPT);
			expect(dialogs.messages).toHaveLength(4);
			releasePost();
			await expect(commentOf(editor, leftText)).toBeVisible();
			await page.unroute(/\/api\/comments$/);

			// Deleting the record with a draft below it: the delete is confirmed,
			// the move to the list is not asked about (the record is gone).
			await page.goto(href);
			await expect(commentOf(page, editedText)).toBeVisible();
			await composerOf(page).fill(draftText);
			await deleteOpenRecord(page);
			await expect(page).toHaveURL(/\/items$/);
			expect(dialogs.messages).toHaveLength(4);

			// The editor's open page hears that the item changed and shows no comment of it.
			await expect(panelOf(editor).getByText(unavailable)).toBeVisible();
			await expect(panelOf(editor).locator('.comment')).toHaveCount(0);
		} finally {
			dialogs.stop();
			try {
				for (const context of contexts) await context.close();
				await page.evaluate(
					async (paths) => {
						const token =
							localStorage.getItem('banto.auth.token') ??
							sessionStorage.getItem('banto.auth.token');
						for (const path of paths) {
							const res = await fetch(path, {
								method: 'DELETE',
								headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
							});
							if (!res.ok) throw new Error(`delete ${path} failed: ${res.status}`);
						}
					},
					[`/api/users/${editorId}`, `/api/items/${neighbourId}`]
				);
			} catch (error) {
				// Rethrown below only when the test body itself passed.
				cleanupError = error;
			}
		}
		if (cleanupError !== undefined) throw cleanupError;
	});

	test('9. command palette: search and navigate to the audit log', async () => {
		test.skip(!HAS_PALETTE, 'needs the command palette');
		await page.goto('/items');
		// The Ctrl+K listener lives on (app)/+layout.svelte's `<svelte:window>`,
		// which only mounts after the route guard's async work (bantoReady,
		// the session confirmation) resolves - later than page.goto()'s "load"
		// event. Wait for a page-specific element first so the keypress below
		// isn't racing that mount.
		await expect(page.getByRole('button', { name: '新規作成' })).toBeVisible();

		await page.keyboard.press('Control+K');
		const search = page.getByPlaceholder('画面・操作を検索…');
		await expect(search).toBeVisible();
		await search.fill('監査');
		await search.press('Enter');

		await expect(page).toHaveURL(/\/audit-log$/);
	});

	// Issue #435 PR-11: Ctrl+K is a command of the app's shortcut dispatcher.
	// The open palette is its `ownerLayer`, so the key that closes it still
	// works from the palette's own search box (`allowInEditable`); an IME
	// composition never toggles it; a held key toggles once and its repeats are
	// still kept from the browser.
	test('9a. command palette: Ctrl+K closes it from its own search box; IME and held keys do not toggle it', async () => {
		test.skip(!HAS_PALETTE, 'needs the command palette');
		await page.goto('/items');
		await expect(page.getByRole('button', { name: '新規作成' })).toBeVisible();
		const palette = page.getByRole('dialog', { name: 'コマンドパレット' });
		const search = page.getByPlaceholder('画面・操作を検索…');

		/** Dispatch a synthetic Ctrl+K keydown at the focused element; was it consumed? */
		const ctrlK = (init: { isComposing?: boolean; repeat?: boolean }) =>
			page.evaluate((extra) => {
				const event = new KeyboardEvent('keydown', {
					key: 'k',
					code: 'KeyK',
					ctrlKey: true,
					bubbles: true,
					cancelable: true,
					...extra
				});
				(document.activeElement ?? document.body).dispatchEvent(event);
				return event.defaultPrevented;
			}, init);

		await page.keyboard.press('Control+K');
		await expect(palette).toBeVisible();
		await search.fill('監');
		await expect(search).toBeFocused();
		await page.keyboard.press('Control+K');
		await expect(palette).toHaveCount(0);

		// Composing: left to the IME / browser, nothing toggles.
		expect(await ctrlK({ isComposing: true })).toBe(false);
		await expect(palette).toHaveCount(0);
		// An auto-repeat: consumed (no browser Ctrl+K), but it does not toggle.
		expect(await ctrlK({ repeat: true })).toBe(true);
		await expect(palette).toHaveCount(0);
	});

	// #711 (B-5): the palette finds a record by what is typed and opens it in the
	// list's drawer; the record then shows under "recently opened" for an empty
	// query. The record is created here and deleted at the end.
	test('9b. command palette: search a record, open it in the drawer, then find it under recent records', async () => {
		test.skip(!HAS_PALETTE, 'needs the command palette');
		const name = `E2Eパレット商品-${Date.now()}`;
		await page.goto('/items/new');
		await page.getByLabel('商品名').fill(name);
		await page.getByLabel('価格').fill('100');
		await page.getByLabel('在庫').fill('1');
		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);
		await expect(page.getByRole('button', { name: '新規作成' })).toBeVisible();

		const palette = page.getByRole('dialog', { name: 'コマンドパレット' });
		// The Ctrl+K listener may not be mounted yet right after the navigation.
		await expect(async () => {
			await page.keyboard.press('Control+K');
			await expect(palette).toBeVisible({ timeout: 1_000 });
		}).toPass();
		await page.getByPlaceholder('画面・操作を検索…').fill(name);
		// The hit appears under the resource's heading (the source is debounced).
		const hit = palette.getByRole('option', { name, exact: true });
		await expect(hit).toBeVisible();
		await hit.click();

		await expect(page).toHaveURL(/\/items\?id=\d+$/);
		const id = new URL(page.url()).searchParams.get('id') ?? '';
		await expect(itemDrawer(page, id)).toBeVisible();
		// Only a loaded record counts as opened: closed earlier, it is not listed.
		await expect(itemDrawer(page, id).getByLabel('商品名')).toHaveValue(name);

		// Empty query: the record just opened is the first thing offered.
		await page.keyboard.press('Escape');
		await expect(itemDrawer(page, id)).toHaveCount(0);
		await expect(async () => {
			await page.keyboard.press('Control+K');
			await expect(palette).toBeVisible({ timeout: 1_000 });
		}).toPass();
		await expect(palette.getByText('最近開いたレコード', { exact: true })).toBeVisible();
		await expect(palette.getByRole('option', { name, exact: true })).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(palette).toHaveCount(0);

		// Cleanup.
		await page.goto(`/items/${id}`);
		await deleteOpenRecord(page);
		await expect(page).toHaveURL(/\/items$/);
	});

	test('10. header: the sun/moon button pins the opposite theme and sets data-theme', async () => {
		await page.goto('/settings');

		// The button shows the OPPOSITE of the theme on screen (the colour-mode
		// picker left the settings page). This run's browser follows a light OS,
		// so it starts as "switch to dark" and, once pressed, offers the way back.
		await page.getByRole('button', { name: 'ダークモードに切り替え' }).click();
		await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
		await expect(page.getByRole('button', { name: 'ライトモードに切り替え' })).toBeVisible();
	});

	// Issue #214: the account page's password form is the save-type settings
	// form this LAN/REST run can reach (サーバ・接続 / セキュリティ drafts are
	// desktop-only). Unsaved input asks before switching category; a failed
	// save keeps it unsaved; "discard" and a successful save do not ask.
	test('10a. settings: unsaved password input asks before switching category', async () => {
		const dialogs = trackDialogs(page);
		const unsaved = page.getByText('未保存の変更があります');
		const categoryNav = page.getByRole('navigation', { name: '設定カテゴリ' });
		const current = page.getByLabel('現在のパスワード');
		const next = page.getByLabel('新しいパスワード（8文字以上）');
		const confirmNext = page.getByLabel('新しいパスワード（確認）');
		const changePassword = '**/api/auth/change-password';
		try {
			await categoryNav.getByRole('link', { name: 'アカウント' }).click();
			await expect(page).toHaveURL(/\/settings\/account$/);
			await expect(unsaved).toHaveCount(0);

			// Current credentials alone (including browser autofill) are not a
			// replacement password draft and must not block navigation.
			await current.fill('typed-but-not-saved');
			await expect(unsaved).toHaveCount(0);
			await categoryNav.getByRole('link', { name: '外観・言語' }).click();
			await expect(page).toHaveURL(/\/settings\/appearance$/);
			expect(dialogs.messages).toHaveLength(0);
			await categoryNav.getByRole('link', { name: 'アカウント' }).click();
			await expect(page).toHaveURL(/\/settings\/account$/);
			await current.fill('typed-but-not-saved');
			await next.fill('E2eUnsavedNew1');
			await expect(unsaved).toBeVisible();

			dialogs.answer(false);
			await categoryNav.getByRole('link', { name: '外観・言語' }).click();
			await expect.poll(() => dialogs.messages).toEqual([LEAVE_PROMPT]);
			await expect(page).toHaveURL(/\/settings\/account$/);
			await expect(current).toHaveValue('typed-but-not-saved');

			// A failed save keeps the input and the unsaved marker (network
			// failure stubbed: no password attempt reaches the server).
			await confirmNext.fill('E2eUnsavedNew1');
			await page.route(changePassword, (route) => route.abort());
			try {
				await page.getByRole('button', { name: 'パスワードを変更' }).click();
				await expect(page.locator('.settings-page .error')).toBeVisible();
			} finally {
				await page.unroute(changePassword);
			}
			await expect(unsaved).toBeVisible();
			await expect(current).toHaveValue('typed-but-not-saved');

			// Explicit discard clears it: switching category no longer asks.
			await page.getByRole('button', { name: '変更を取り消す' }).click();
			await expect(current).toHaveValue('');
			await expect(unsaved).toHaveCount(0);
			await categoryNav.getByRole('link', { name: '外観・言語' }).click();
			await expect(page).toHaveURL(/\/settings\/appearance$/);
			expect(dialogs.messages).toHaveLength(1);

			// A successful save (stubbed, so the admin password stays as is)
			// clears the form: switching category does not ask either.
			await categoryNav.getByRole('link', { name: 'アカウント' }).click();
			await expect(page).toHaveURL(/\/settings\/account$/);
			await current.fill(ADMIN_PASSWORD);
			await next.fill('E2eUnsavedNew1');
			await confirmNext.fill('E2eUnsavedNew1');
			await page.route(changePassword, (route) =>
				route.fulfill({ status: 200, json: { success: true } })
			);
			try {
				await page.getByRole('button', { name: 'パスワードを変更' }).click();
				await expect(current).toHaveValue('');
			} finally {
				await page.unroute(changePassword);
			}
			await expect(unsaved).toHaveCount(0);
			await categoryNav.getByRole('link', { name: '外観・言語' }).click();
			await expect(page).toHaveURL(/\/settings\/appearance$/);
			expect(dialogs.messages).toHaveLength(1);
		} finally {
			dialogs.stop();
		}
	});

	test('11. backups: create a backup, see it in the list and delete it', async () => {
		// settings-routes step 2 (choiapp-feedback-2026-09 §3.2): backups live
		// on the データ管理 category's own route now, not on `/settings`
		// (which redirects to 外観・言語).
		await page.goto('/settings/data');

		const backupRows = page.locator('.backup-list li');
		await expect(backupRows).toHaveCount(0);

		// #1356: the card says how old the last backup is, and reads it again
		// after a creation and a delete.
		await expect(page.getByText('最後のバックアップ: まだありません')).toBeVisible();
		await page.getByRole('button', { name: '今すぐバックアップ' }).click();
		await expect(backupRows).toHaveCount(1);
		await expect(page.getByText('最後のバックアップ: 24 時間以内', { exact: false })).toBeVisible();

		// #1331: deleting asks first, and the file is gone from the server too.
		const fileName = await backupRows.locator('.file-name').innerText();
		await confirmInDialog(page, page.getByRole('button', { name: `削除: ${fileName}` }), {
			title: 'バックアップの削除',
			confirm: '削除'
		});
		await expect(backupRows).toHaveCount(0);
		await expect(page.getByText('最後のバックアップ: まだありません')).toBeVisible();
		const status = await page.evaluate(async (name) => {
			const token = sessionStorage.getItem('banto.auth.token');
			const response = await fetch(`/api/backups/${name}`, {
				headers: { Authorization: `Bearer ${token}`, 'X-Banto-Client': 'banto' }
			});
			return response.status;
		}, fileName);
		expect(status).toBe(404);

		// #1331: the number to keep is saved and read back. Set back to
		// unlimited so that the later scenarios keep their backups.
		const keep = page.getByLabel('残す数（0=無制限）');
		const save = page.getByRole('button', { name: 'バックアップの設定を保存' });
		await expect(keep).toHaveValue('0');
		await keep.fill('1');
		await save.click();
		await expect(page.getByText('バックアップの設定を保存しました').first()).toBeVisible();
		await page.getByRole('button', { name: '今すぐバックアップ' }).click();
		await expect(backupRows).toHaveCount(1);
		const first = await backupRows.locator('.file-name').innerText();
		await page.getByRole('button', { name: '今すぐバックアップ' }).click();
		await expect(backupRows.locator('.file-name')).not.toHaveText(first);
		await expect(backupRows).toHaveCount(1);
		await page.reload();
		await expect(keep).toHaveValue('1');
		await keep.fill('0');
		await save.click();
		await expect(page.getByText('バックアップの設定を保存しました').first()).toBeVisible();
		await page.reload();
		await expect(keep).toHaveValue('0');
		const last = await backupRows.locator('.file-name').innerText();
		await confirmInDialog(page, page.getByRole('button', { name: `削除: ${last}` }), {
			title: 'バックアップの削除',
			confirm: '削除'
		});
		await expect(backupRows).toHaveCount(0);
	});

	// Copilot review on PR #198 (settings-routes step 2): authSettingsStore/
	// systemInfoStore used to be loaded by whichever section's own mount
	// effect happened to own the fetch (SecuritySection/ConnectivitySection),
	// which silently no-oped on a direct visit to any OTHER category's route
	// since that section never mounts there. The fix moved both initial
	// loads to the persistent `settings/+layout.svelte`. Assert that
	// directly - not via scenario 11's `/settings/data` visit above, which
	// would still pass even if the layout-level load were broken as long as
	// ConnectivitySection had happened to run first in the same session -
	// by going straight to `/settings/connectivity` and confirming the
	// System Info card (systemInfoStore) is populated, plus that the nav
	// marks the current category via `aria-current` (base-aware `isActive`).
	test('11a. settings: a direct visit to /settings/connectivity loads System Info via the layout', async () => {
		await page.goto('/settings/connectivity');

		await expect(page.getByRole('link', { name: 'サーバ・接続' })).toHaveAttribute(
			'aria-current',
			'page'
		);
		await expect(page.getByText('sqlite', { exact: false })).toBeVisible();
	});

	// M19 report demo (docs/design/report-plan.md §3.6, docs/template-scope.md §3):
	// items -> 日報 -> the report renders. Deliberately does NOT trigger
	// window.print() (report-plan §3.6) - only confirms the template rendered real
	// data, not the print dialog itself. Placed last: by this point
	// scenarios 3 and 8 have each created then deleted exactly one item
	// (net zero), so the grid is back to its 1,000-row seed baseline and
	// the report's total-count string is deterministic.
	test('12. items: 日報 report renders a heading, totals, and a category table', async () => {
		test.skip(!HAS_REPORT, 'needs @banto/report');
		await page.goto('/items');
		await chooseItemsMoreAction(page, 'その他の操作', '日報');
		await expect(page).toHaveURL(/\/items\/report$/);

		await expect(page.getByRole('heading', { level: 1, name: /^日報/ })).toBeVisible();
		await expect(page.getByText('1,000件')).toBeVisible();

		// PRODUCT_BASES seeds exactly 12 categories (db.rs) and byCategory
		// (dashboard.ts) never folds them, so the rendered category table has
		// exactly 12 data rows.
		const categoryRows = page.locator('.report-body table').first().locator('tbody tr');
		await expect(categoryRows).toHaveCount(12);
	});

	// #1326: a failed read is not "0 rows". The report is not drawn (nothing to
	// print), the dashboard and the pop-out window show no KPI / widget until a
	// read succeeds, and a failed RE-read keeps the earlier numbers.
	const failItems = {
		500: (route: Route) =>
			route.fulfill({
				status: 500,
				contentType: 'application/json',
				body: JSON.stringify({ kind: 'storage', message: 'internal error (id: 1a2b3c4d)' })
			}),
		403: (route: Route) =>
			route.fulfill({
				status: 403,
				contentType: 'application/json',
				body: JSON.stringify({ kind: 'forbidden' })
			})
	};
	const itemsList = (url: URL) => url.pathname === '/api/items/list';
	const loadFailed = () => page.getByRole('alert').filter({ hasText: '読み込みに失敗しました' });
	const reloadButton = () => page.getByRole('button', { name: '再読み込み', exact: true });
	const FORBIDDEN = 'この操作を行う権限がありません';
	/** The API as another client uses it: the screens hear of the change and read again. */
	const itemsApi = (method: string, path: string, body?: unknown) =>
		page.evaluate(
			async ({ method, path, body }) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const res = await fetch(path, {
					method,
					headers: {
						'Content-Type': 'application/json',
						'X-Banto-Client': 'banto',
						Authorization: `Bearer ${token}`
					},
					body: body === undefined ? undefined : JSON.stringify(body)
				});
				if (!res.ok) throw new Error(`${method} ${path} failed: ${res.status}`);
				return method === 'DELETE' ? null : ((await res.json()) as { id: number });
			},
			{ method, path, body }
		);

	test('12b. items: a failed load shows no report and nothing to print (#1326)', async () => {
		test.skip(!HAS_REPORT, 'needs @banto/report');
		const report = page.locator('.report-body');
		const print = page.getByRole('button', { name: '印刷', exact: true });
		await page.route(itemsList, failItems[500]);
		try {
			await page.goto('/items/report');
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			// One failure, one place: the page says it, so no toast.
			await expect(page.locator('.toast').filter({ hasText: '1a2b3c4d' })).toHaveCount(0);
			await expect(report).toHaveCount(0);
			await expect(print).toHaveCount(0);
		} finally {
			await page.unroute(itemsList, failItems[500]);
		}
		await page.route(itemsList, failItems[403]);
		try {
			await reloadButton().click();
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(report).toHaveCount(0);
		} finally {
			await page.unroute(itemsList, failItems[403]);
		}
		await reloadButton().click();
		await expect(report).toBeVisible();
		await expect(print).toBeVisible();
		await expect(loadFailed()).toHaveCount(0);
	});

	test('12c. dashboard: a failed load shows no zeros; a failed reload keeps the numbers (#1326)', async () => {
		const values = page.locator('.stat-value');
		const widgets = page.locator('[data-dock-host], [data-dashboard-stack]');
		const count = page.getByText(/商品データ\s*[\d,]+\s*件/);
		// Before the first answer there is no number either.
		let answer = () => {};
		const answered = new Promise<void>((resolve) => (answer = resolve));
		const failLate = async (route: Route) => {
			await answered;
			await failItems[500](route);
		};
		await page.route(itemsList, failLate);
		try {
			await page.goto('/dashboard');
			await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await expect(page.getByText('商品データを読み込み中…')).toBeVisible();
			await expect(values).toHaveCount(0);
			await expect(count).toHaveCount(0);
			answer();
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			await expect(loadFailed()).toHaveCount(1);
			await expect(values).toHaveCount(0);
			await expect(widgets).toHaveCount(0);
		} finally {
			answer();
			await page.unroute(itemsList, failLate);
		}
		await page.route(itemsList, failItems[403]);
		try {
			await reloadButton().click();
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(values).toHaveCount(0);
		} finally {
			await page.unroute(itemsList, failItems[403]);
		}
		await reloadButton().click();
		await expect(values.first()).not.toHaveText('0');
		await expect(widgets).toHaveCount(1);
		await expect(loadFailed()).toHaveCount(0);

		// A change from elsewhere makes the page read again; that read fails.
		const before = await values.first().innerText();
		let createdId: number | undefined;
		await page.route(itemsList, failItems[500]);
		try {
			createdId = (await itemsApi('POST', '/api/items', {
				name: 'E2E失敗確認',
				price: 1,
				stock: 1
			}))!.id;
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			await expect(values.first()).toHaveText(before);
			await expect(widgets).toHaveCount(1);
			// Refused: the earlier numbers go too, and a later failure of another kind does not
			// bring them back.
			await page.unroute(itemsList, failItems[500]);
			await page.route(itemsList, failItems[403]);
			await reloadButton().click();
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(values).toHaveCount(0);
			await expect(count).toHaveCount(0);
			await expect(widgets).toHaveCount(0);
			await page.unroute(itemsList, failItems[403]);
			await page.route(itemsList, failItems[500]);
			await reloadButton().click();
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			await expect(values).toHaveCount(0);
			await expect(widgets).toHaveCount(0);
		} finally {
			await page.unroute(itemsList, failItems[403]);
			await page.unroute(itemsList, failItems[500]);
			if (createdId !== undefined) await itemsApi('DELETE', `/api/items/${createdId}`);
		}
		await expect(loadFailed()).toHaveCount(0);
		await expect(values.first()).toHaveText(before);
		// Leave no unseen-changes badge for the next scenario.
		await page.goto('/items');
	});

	test('12d. popped-out panel: a failed load shows no widget (#1326)', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		const widget = page.locator('.panel-widget');
		for (const [status, text] of [
			[500, '(ID: 1a2b3c4d)'],
			[403, FORBIDDEN]
		] as const) {
			await page.route(itemsList, failItems[status]);
			try {
				await page.goto('/panel/lowStock');
				await expect(loadFailed()).toContainText(text);
				await expect(widget).toHaveCount(0);
			} finally {
				await page.unroute(itemsList, failItems[status]);
			}
			await reloadButton().click();
			await expect(widget.getByRole('row').nth(1)).toBeVisible();
			await expect(loadFailed()).toHaveCount(0);
		}
		// Drawn, then refused on a later read: the rows go.
		let createdId: number | undefined;
		await page.route(itemsList, failItems[403]);
		try {
			createdId = (await itemsApi('POST', '/api/items', {
				name: 'E2E拒否確認',
				price: 1,
				stock: 1
			}))!.id;
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(widget).toHaveCount(0);
		} finally {
			await page.unroute(itemsList, failItems[403]);
			if (createdId !== undefined) await itemsApi('DELETE', `/api/items/${createdId}`);
		}
		await expect(widget.getByRole('row').nth(1)).toBeVisible();
		await page.goto('/items');
	});

	// #1326 (the settings sections): a failed read is not a default, "off" or
	// "nothing there" - no field or save button until it is read.
	test('12e. settings: a failed load shows the failure, nothing to save, and a retry (#1326)', async () => {
		const days = page.getByLabel('保持日数');
		const save = page.getByRole('button', { name: '保存', exact: true });
		const create = page.getByRole('button', { name: '今すぐバックアップ' });
		const auditConfig = (url: URL) => url.pathname === '/api/audit-log/config';
		const backups = (url: URL) => url.pathname === '/api/backups';
		for (const [status, text] of [
			[500, '(ID: 1a2b3c4d)'],
			[403, FORBIDDEN]
		] as const) {
			await page.route(auditConfig, failItems[status]);
			try {
				await page.goto('/settings/data');
				await expect(loadFailed()).toContainText(text);
				await expect(loadFailed()).toHaveCount(1);
				await expect(days).toHaveCount(0);
				await expect(save).toHaveCount(0);
				// The other card is not taken down with it.
				await expect(create).toBeVisible();
			} finally {
				await page.unroute(auditConfig, failItems[status]);
			}
			await reloadButton().click();
			await expect(days).toBeVisible();
			await expect(save).toBeVisible();
			await expect(loadFailed()).toHaveCount(0);

			await page.route(backups, failItems[status]);
			try {
				await page.goto('/settings/data');
				await expect(loadFailed()).toContainText(text);
				await expect(create).toHaveCount(0);
				await expect(page.getByText('バックアップはまだありません')).toHaveCount(0);
				await expect(days).toBeVisible();
			} finally {
				await page.unroute(backups, failItems[status]);
			}
			await reloadButton().click();
			await expect(create).toBeVisible();
			await expect(loadFailed()).toHaveCount(0);
		}

		// A list that was drawn and is refused on a later read drops its rows.
		// Earlier scenarios' filters are kept for the tab: start from an unfiltered list.
		await page.evaluate(() => {
			for (const key of Object.keys(sessionStorage)) {
				if (!key.startsWith('banto.auth')) sessionStorage.removeItem(key);
			}
		});
		await page.goto('/items');
		const cells = page.locator('[data-cell-field="id"]');
		await expect(cells.first()).toBeVisible();
		let createdId: number | undefined;
		await page.route(itemsList, failItems[403]);
		try {
			createdId = (await itemsApi('POST', '/api/items', {
				name: 'E2E一覧拒否確認',
				price: 1,
				stock: 1
			}))!.id;
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(cells).toHaveCount(0);
		} finally {
			await page.unroute(itemsList, failItems[403]);
			if (createdId !== undefined) await itemsApi('DELETE', `/api/items/${createdId}`);
		}
		await expect(cells.first()).toBeVisible();
		await expect(loadFailed()).toHaveCount(0);
	});

	// #1326: the backup list and the staged restore are two reads in one card - a
	// refusal of either hides all of it, whichever answer arrives first.
	const backupList = (url: URL) => url.pathname === '/api/backups';
	const pendingRestore = (url: URL) => url.pathname === '/api/backups/pending-restore';
	const backupEntry = (fileName: string) => ({
		fileName,
		sizeBytes: 1024,
		createdAt: '2026-01-02 03:04:05',
		attachmentCount: null
	});

	test('12e2. settings: a refused backup read hides the whole card (#1326)', async () => {
		const create = page.getByRole('button', { name: '今すぐバックアップ' });
		const upload = page.getByRole('button', { name: 'ファイルからリストア' });
		for (const [firstUrl, firstStatus, secondUrl, secondStatus] of [
			[backupList, 500, pendingRestore, 403],
			[pendingRestore, 403, backupList, 500]
		] as const) {
			let answered!: () => void;
			const firstAnswered = new Promise<void>((resolve) => (answered = resolve));
			const second = async (route: Route) => {
				await firstAnswered;
				await failItems[secondStatus](route);
			};
			await page.route(firstUrl, failItems[firstStatus]);
			await page.route(secondUrl, second);
			try {
				const first = page.waitForResponse((response) => firstUrl(new URL(response.url())));
				await page.goto('/settings/data');
				await (await first).finished();
				answered();
				await expect(loadFailed()).toContainText(FORBIDDEN);
				await expect(loadFailed()).toHaveCount(1);
				await expect(create).toHaveCount(0);
				await expect(upload).toHaveCount(0);
				await expect(page.getByText('バックアップはまだありません')).toHaveCount(0);
			} finally {
				await page.unroute(firstUrl, failItems[firstStatus]);
				await page.unroute(secondUrl, second);
			}
			await reloadButton().click();
			await expect(create).toBeVisible();
			await expect(loadFailed()).toHaveCount(0);
		}
	});

	// Everything that would write a backup or stage a restore is answered here.
	test('12e3. settings: an unread restore reservation is not shown as "none" (#1326)', async () => {
		const fileName = 'e2e-1326.sqlite3';
		const addedName = 'e2e-1326-added.sqlite3';
		const create = page.getByRole('button', { name: '今すぐバックアップ' });
		const file = page.getByText(fileName, { exact: true });
		const unknown = page.getByText('復元の予約の状態を確かめられていません');
		const reserved = page.getByText('再起動後に適用されます: ');
		const cancel = page.getByRole('button', { name: '取消', exact: true });
		let reservation: 'none' | 'staged' | 403 | 500 = 'none';
		let entries = [backupEntry(fileName)];
		let listGate: Promise<void> = Promise.resolve();
		let pendingGate: Promise<void> = Promise.resolve();
		let restoreGate: Promise<void> = Promise.resolve();
		const list = async (route: Route) => {
			if (route.request().method() === 'POST') {
				return route.fulfill({ json: backupEntry(addedName) });
			}
			await listGate;
			await route.fulfill({ json: entries });
		};
		const pending = async (route: Route) => {
			if (route.request().method() === 'DELETE') return route.fulfill({ status: 204 });
			await pendingGate;
			if (typeof reservation === 'number') return failItems[reservation](route);
			await route.fulfill({
				json:
					reservation === 'none'
						? null
						: { stagedAt: '2026-01-02 03:04:05', sizeBytes: 1024, attachmentCount: null }
			});
		};
		const restoreUrl = (url: URL) => url.pathname === `/api/backups/${fileName}/restore`;
		const restore = async (route: Route) => {
			await restoreGate;
			await route.fulfill({ status: 204 });
		};
		const stage = () =>
			confirmInDialog(
				page,
				page.getByRole('button', { name: 'このバックアップからリストア' }).last(),
				{
					title: 'リストアの確認',
					confirm: 'リストアを予約',
					type: fileName
				}
			);
		await page.route(backupList, list);
		await page.route(pendingRestore, pending);
		await page.route(restoreUrl, restore);
		try {
			await page.goto('/settings/data');
			await expect(file).toBeVisible();
			await expect(reserved).toHaveCount(0);

			reservation = 500;
			await stage();
			await expect(unknown).toBeVisible();
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			await expect(file).toBeVisible();
			reservation = 'staged';
			await reloadButton().click();
			await expect(reserved).toBeVisible();
			await expect(unknown).toHaveCount(0);

			// Cancelling keeps the list read that is still in flight.
			let release!: () => void;
			listGate = new Promise<void>((resolve) => (release = resolve));
			entries = [backupEntry(addedName), backupEntry(fileName)];
			const reread = page.waitForRequest(
				(request) => request.method() === 'GET' && backupList(new URL(request.url()))
			);
			await create.click();
			await reread;
			await cancel.click();
			await expect(reserved).toHaveCount(0);
			release();
			await expect(page.getByText(addedName, { exact: true })).toBeVisible();

			// Refused after it was drawn: the whole card goes, and a later
			// failure of another kind does not bring it back.
			reservation = 403;
			await stage();
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(file).toHaveCount(0);
			await expect(create).toHaveCount(0);
			reservation = 500;
			const retried = page.waitForResponse((response) => pendingRestore(new URL(response.url())));
			await reloadButton().click();
			await (await retried).finished();
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			await expect(file).toHaveCount(0);
			await expect(create).toHaveCount(0);
			reservation = 'none';
			await reloadButton().click();
			await expect(file).toBeVisible();
			await expect(loadFailed()).toHaveCount(0);

			// Refused while a reservation is on its way: its late success does
			// not bring the card back, only a successful read does.
			reservation = 500;
			await page.goto('/settings/data');
			await expect(unknown).toBeVisible();
			await expect(file).toBeVisible();
			let releaseRestore!: () => void;
			restoreGate = new Promise<void>((resolve) => (releaseRestore = resolve));
			const posted = page.waitForRequest((request) => restoreUrl(new URL(request.url())));
			await stage();
			await posted;
			reservation = 403;
			await reloadButton().click();
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(file).toHaveCount(0);
			let releasePending!: () => void;
			pendingGate = new Promise<void>((resolve) => (releasePending = resolve));
			reservation = 500;
			const renewed = page.waitForRequest((request) => pendingRestore(new URL(request.url())));
			releaseRestore();
			await renewed;
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(file).toHaveCount(0);
			await expect(create).toHaveCount(0);
			releasePending();
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			await expect(file).toHaveCount(0);
			await expect(create).toHaveCount(0);
			reservation = 'staged';
			await reloadButton().click();
			await expect(file).toBeVisible();
			await expect(reserved).toBeVisible();
			await expect(loadFailed()).toHaveCount(0);
		} finally {
			await page.unroute(backupList, list);
			await page.unroute(pendingRestore, pending);
			await page.unroute(restoreUrl, restore);
		}
	});

	test('12e4. items: a save answered after a refused read does not bring the rows back (#1326)', async () => {
		await page.evaluate(() => {
			for (const key of Object.keys(sessionStorage)) {
				if (!key.startsWith('banto.auth')) sessionStorage.removeItem(key);
			}
		});
		await page.goto('/items');
		await chooseItemsMode(page, CLIENT_MODE);
		await expectItemsMode(page, CLIENT_MODE, true);
		const cells = page.locator('[data-cell-field="id"]');
		const count = page.getByText(/件のデータを表示しています/);
		await expect(cells.first()).toBeVisible();
		const itemId = Number((await cells.first().innerText()).trim());

		// The save is answered here (nothing is written), after the refusal.
		let releaseSave!: () => void;
		const saveGate = new Promise<void>((resolve) => (releaseSave = resolve));
		const itemUrl = (url: URL) => url.pathname === `/api/items/${itemId}`;
		const save = async (route: Route) => {
			if (route.request().method() !== 'PUT') return route.fallback();
			await saveGate;
			await route.fulfill({ json: { ...route.request().postDataJSON(), id: itemId } });
		};
		let releaseList!: () => void;
		const listGate = new Promise<void>((resolve) => (releaseList = resolve));
		let heldLists = 0;
		const holdList = async (route: Route) => {
			heldLists++;
			await listGate;
			await route.continue();
		};
		let createdId: number | undefined;
		await page.route(itemUrl, save);
		try {
			const grid = page.getByRole('grid');
			await grid.locator('[data-cell-field="price"]').first().dblclick();
			await grid.locator('.cell-editor').fill('4321');
			const sent = page.waitForRequest((request) => request.method() === 'PUT');
			await page.keyboard.press('Enter');
			await sent;

			await page.route(itemsList, failItems[403]);
			createdId = (await itemsApi('POST', '/api/items', {
				name: 'E2E保存後拒否確認',
				price: 1,
				stock: 1
			}))!.id;
			await expect(loadFailed()).toContainText(FORBIDDEN);
			await expect(cells).toHaveCount(0);
			await expect(count).toHaveCount(0);

			await page.route(itemsList, holdList);
			releaseSave();
			// The read the save asks for is on its way: the answer was taken in.
			await expect.poll(() => heldLists).toBeGreaterThan(0);
			await expect(cells).toHaveCount(0);
			await expect(count).toHaveCount(0);

			releaseList();
			await expect(cells.first()).toBeVisible();
			await expect(count).toBeVisible();
			await expect(loadFailed()).toHaveCount(0);
		} finally {
			releaseSave();
			releaseList();
			await page.unroute(itemUrl, save);
			await page.unroute(itemsList, holdList);
			await page.unroute(itemsList, failItems[403]);
			if (createdId !== undefined) await itemsApi('DELETE', `/api/items/${createdId}`);
		}
		await chooseItemsMode(page, SERVER_MODE);
		await expectItemsMode(page, SERVER_MODE, true);
	});

	test('12e5. settings: an older retry of the login notice does not overwrite the input (#1326)', async () => {
		const noticeUrl = (url: URL) => url.pathname === '/api/login-notice';
		const input = page.getByLabel('お知らせ', { exact: true });
		const held: Route[] = [];
		let failing = true;
		const notice = async (route: Route) => {
			if (failing) return failItems[500](route);
			held.push(route);
		};
		await page.route(noticeUrl, notice);
		try {
			await page.goto('/settings/appearance');
			await expect(loadFailed()).toContainText('(ID: 1a2b3c4d)');
			failing = false;
			await reloadButton().click();
			await reloadButton().click();
			await expect.poll(() => held.length).toBe(2);
			await held[1].fulfill({ json: { notice: '新しいお知らせ' } });
			await expect(input).toHaveValue('新しいお知らせ');
			await input.fill('編集中のお知らせ');
			const late = page.waitForResponse((response) => noticeUrl(new URL(response.url())));
			await held[0].fulfill({ json: { notice: '古いお知らせ' } });
			await (await late).finished();
			// Give the page the chance to (wrongly) take the late answer.
			await page.waitForTimeout(500);
			await expect(input).toHaveValue('編集中のお知らせ');
		} finally {
			await page.unroute(noticeUrl, notice);
		}
		await page.goto('/items');
	});

	// Nav badge (choiapp-feedback-2026-09 §4.1): a `resource_changed` server
	// event for a resource whose page is NOT on screen shows an
	// unseen-updates badge on that resource's sidebar entry
	// (#lib/navBadges.svelte.ts), and visiting the page clears it. The
	// "another client" is simulated by calling the REST API directly from
	// the page context with the session's own bearer token - the server
	// broadcasts the same SSE event either way. Creates then deletes one
	// item (net zero), so scenario 14's state is untouched.
	test('13. sidebar: an item change from another client shows an unseen-updates badge', async () => {
		await page.goto('/dashboard');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();

		const badge = page.locator('.nav-badge');
		await expect(badge).toHaveCount(0);

		const createdId = await page.evaluate(async () => {
			// Same lookup order as admin-core's `createHttpAuthProvider().getToken`
			// (localStorage only when "remember me" was used - this login wasn't).
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const res = await fetch('/api/items', {
				method: 'POST',
				headers: {
					'Content-Type': 'application/json',
					'X-Banto-Client': 'banto',
					Authorization: `Bearer ${token}`
				},
				body: JSON.stringify({ name: 'E2Eバッジ確認商品', price: 100, stock: 1 })
			});
			if (!res.ok) throw new Error(`create failed: ${res.status}`);
			return ((await res.json()) as { id: number }).id;
		});

		// SSE delivery -> onInvalidate('items') -> badge on 商品 (the
		// auto-retrying expect absorbs the event latency).
		await expect(badge).toHaveText('1');

		// Cleanup while still on the dashboard: the delete broadcasts another
		// resource_changed, so the same badge counts it too.
		await page.evaluate(async (id) => {
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const res = await fetch(`/api/items/${id}`, {
				method: 'DELETE',
				headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
			});
			if (!res.ok) throw new Error(`delete failed: ${res.status}`);
		}, createdId);
		await expect(badge).toHaveText('2');

		// Landing on the page marks the changes as seen.
		await page.goto('/items');
		await expect(badge).toHaveCount(0);
	});

	// Issue #204 review: a session the server could not verify (500 from the
	// session check - `/api/auth/identity` since Issue #260 実装-2) stays - regular and "Remember me" tokens alike - and
	// resumes after "再試行". Public viewing is OFF on this server, so the old
	// behavior would have bounced to /login.
	test('13a. an auth-check outage keeps the session instead of logging out', async () => {
		await expectCheckOutageKeepsTheSession(page, false);

		await logout(page);
		await expect(page).toHaveURL(/\/login$/);
		await page.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
		await page.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
		await page.getByLabel('ログイン状態を保持する（30日間）').check();
		await page.getByRole('button', { name: 'ログイン' }).click();
		await expect(page).toHaveURL(/\/dashboard$/);

		await expectCheckOutageKeepsTheSession(page, true);
	});

	// Issue #321 (follow-up to #286): a protected screen opened directly while
	// the server is unreachable. The route guard used to wait for startup, and
	// on a first load SvelteKit draws nothing until the loads finish - so the
	// screen stayed blank with no way to reconnect. Now the splash shows
	// "起動中…" then "サーバーに接続できません" + 再接続 on the protected URL
	// itself (never demo, #286), and once the server is back the reconnect
	// opens that same screen with the session kept (Remember me from 13a).
	test('13a2. a protected screen opened while the server is unreachable offers reconnect and then opens', async () => {
		const serverDown = (route: Route) => route.abort('connectionrefused');
		await page.route('**/api/**', serverDown);
		try {
			await page.goto('/dashboard');
			await expect(page.getByRole('status')).toHaveText('起動中…');
			const unreachable = page.getByRole('alert');
			// 3 probes 1.5 s apart (STARTUP_AUTO_RETRIES) before the screen appears.
			await expect(unreachable).toContainText('サーバーに接続できません', { timeout: 15_000 });
			await expect(page).toHaveURL(/\/dashboard$/);
			await expect(page.getByRole('button', { name: 'ユーザーメニューを開く' })).toHaveCount(0);
		} finally {
			await page.unroute('**/api/**', serverDown);
		}

		await page.getByRole('button', { name: '再接続' }).click();
		await expect(page).toHaveURL(/\/dashboard$/);
		await expect(page.getByRole('button', { name: 'ユーザーメニューを開く' })).toBeVisible();
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(page.getByText('サーバーに接続できません')).toHaveCount(0);
	});

	// Issue #637 (D-4): a LAN browser that loses the server shows a banner under
	// the header, a failed save keeps what was typed (form and grid cell) and
	// says the connection is the reason, and once requests are answered again
	// the banner goes, "再接続しました" is toasted once, and the same input saves.
	// Requests are made to fail with `page.route`; the already-open event stream
	// is untouched, so it is the requests that tell the page.
	test('13a3. #637: a lost connection shows the banner; failed saves keep the input; retry brings it back', async () => {
		const DRAFT_NAME = `E2E切断テスト商品-${Date.now()}`;
		const banner = page.getByTestId('connection-region');
		const serverDown = (route: Route) => route.abort('connectionrefused');

		await page.goto('/items/new');
		await expect(page.getByTestId('connection-region')).toBeAttached();
		await expect(banner.getByRole('button', { name: '再試行', exact: true })).toHaveCount(0);
		await page.getByLabel('商品名').fill(DRAFT_NAME);
		await page.getByLabel('価格').fill('321');
		await page.getByLabel('在庫').fill('7');

		await page.route('**/api/**', serverDown);
		try {
			// One failed request is not a disconnect; the second is.
			await page.getByRole('button', { name: '保存' }).click();
			await expect(page.getByText('接続できないため保存できませんでした').first()).toBeVisible();
			await page.getByRole('button', { name: '保存' }).click();
			await expect(banner).toContainText('サーバーに接続できません。再接続しています…');
			await expect(banner).toContainText('再読み込みすると、編集中の内容は消えます。');
			await expect(page).toHaveURL(/\/items\/new$/);
			// The draft is still there.
			await expect(page.getByLabel('商品名')).toHaveValue(DRAFT_NAME);
			await expect(page.getByLabel('価格')).toHaveValue('321');
			await expect(page.getByLabel('在庫')).toHaveValue('7');
			// Retrying while it is still down changes nothing.
			await banner.getByRole('button', { name: '再試行', exact: true }).click();
			await expect(banner).toContainText('サーバーに接続できません。再接続しています…');
		} finally {
			await page.unroute('**/api/**', serverDown);
		}

		await banner.getByRole('button', { name: '再試行', exact: true }).click();
		await expect(banner.getByRole('button', { name: '再試行', exact: true })).toHaveCount(0);
		await expect(page.getByText('再接続しました', { exact: true })).toHaveCount(1);
		await expect(page.getByLabel('商品名')).toHaveValue(DRAFT_NAME);

		await page.getByRole('button', { name: '保存' }).click();
		await expect(page).toHaveURL(/\/items$/);

		// The grid cell: a failed inline save keeps the typed value in the editor.
		await applyColumnFilter(page, '商品名', DRAFT_NAME);
		const row = rowWithText(page, DRAFT_NAME);
		await expect(row).toBeVisible();
		const itemId = await rowItemId(row);
		const editor = page.getByRole('grid').locator('.cell-editor');
		await page.route('**/api/**', serverDown);
		try {
			await row.locator('[data-cell-field="price"]').dblclick();
			await editor.fill('654');
			await page.keyboard.press('Enter');
			await expect(editor).toBeVisible();
			await expect(editor).toHaveValue('654');
			await expect(page.getByText('接続できないため保存できませんでした').first()).toBeVisible();
		} finally {
			await page.unroute('**/api/**', serverDown);
		}
		await editor.press('Enter');
		await expect(editor).toHaveCount(0);
		await expect(row.locator('[data-cell-field="price"]')).toContainText('654');

		// Clean up so later scenarios see the data they expect.
		await page.goto(`/items/${itemId}`);
		await deleteOpenRecord(page);
		await expect(page).toHaveURL(/\/items$/);
	});

	// Issue #638 (optimistic lock): two clients edit the same item. (a) The
	// detail form's second save opens the diff dialog, and "choose per field"
	// saves one field from each side. (b) A grid cell edit on a row someone
	// else changed is not saved: the row shows the latest values and a toast
	// says why - also when their change already reached this list through
	// the SSE refresh while the editor was open. (c) A delete of a record
	// someone else changed is refused and the form shows their record.
	test('13a5. #638: concurrent edits - the diff dialog, a refused cell edit, a refused delete', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const NAME = `E2E楽観ロック商品-${Date.now()}`;
		const CONFLICT_TITLE = '他の人が先に変更しました';
		const NOT_SAVED = '他の人が変更したため保存しませんでした。最新の値を表示しています。';
		const NOT_DELETED = '他の人が変更したため削除しませんでした。最新の値を表示しています。';

		/** REST call with a page's session (no `version` = overwrite, like another client). */
		async function api(
			method: string,
			path: string,
			body?: unknown,
			on: Page = page
		): Promise<Record<string, unknown>> {
			return on.evaluate(
				async ({ method, path, body }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const res = await fetch(path, {
						method,
						headers: {
							'Content-Type': 'application/json',
							'X-Banto-Client': 'banto',
							Authorization: `Bearer ${token}`
						},
						body: body === undefined ? undefined : JSON.stringify(body)
					});
					if (!res.ok) throw new Error(`${method} ${path} failed: ${res.status}`);
					return res.status === 204 ? {} : ((await res.json()) as Record<string, unknown>);
				},
				{ method, path, body }
			);
		}

		await page.goto('/items');
		const created = await api('POST', '/api/items', { name: NAME, price: 100, stock: 10 });
		const id = String(created.id);

		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const other = await context.newPage();
		try {
			await other.goto('/login');
			await other.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await other.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await other.getByRole('button', { name: 'ログイン' }).click();
			await expect(other).toHaveURL(/\/dashboard$/);

			// (a) Both open the record; this page saves first.
			await page.goto(`/items/${id}`);
			await other.goto(`/items/${id}`);
			await expect(page.getByLabel('価格')).toHaveValue('100');
			await expect(other.getByLabel('価格')).toHaveValue('100');
			await page.getByLabel('価格').fill('200');
			await page.getByLabel('在庫').fill('20');
			await page.getByRole('button', { name: '保存', exact: true }).click();
			await expect(page).toHaveURL(/\/items$/);

			// The other client saves on the version it loaded: the dialog shows
			// the two fields this page changed (not the name, only theirs).
			await other.getByLabel('商品名').fill(`${NAME}-B`);
			await other.getByLabel('価格').fill('300');
			await other.getByLabel('在庫').fill('30');
			await other.getByRole('button', { name: '保存', exact: true }).click();
			const dialog = other.getByRole('dialog', { name: CONFLICT_TITLE, exact: true });
			await expect(dialog).toBeVisible();
			const table = dialog.getByTestId('conflict-changes');
			await expect(table.getByRole('row')).toHaveCount(3);
			await expect(table.getByRole('row', { name: /価格/ })).toContainText('200');
			await expect(table.getByRole('row', { name: /価格/ })).toContainText('300');

			await dialog.getByRole('button', { name: '項目ごとに選ぶ', exact: true }).click();
			await dialog.getByRole('radio', { name: '「価格」は相手の値を残す', exact: true }).check();
			await expect(
				dialog.getByRole('radio', { name: '「在庫」はあなたの値を残す', exact: true })
			).toBeChecked();
			await dialog.getByRole('button', { name: '選んだ値で保存', exact: true }).click();
			await expect(dialog).toBeHidden();
			await expect(other).toHaveURL(/\/items$/);
			await expect
				.poll(async () => {
					const saved = await api('GET', `/api/items/${id}`);
					return { name: saved.name, price: saved.price, stock: saved.stock };
				})
				.toEqual({ name: `${NAME}-B`, price: 200, stock: 30 });

			// (b) This page opens a price editor; the other client then saves the
			// same row, and the SSE refresh brings it into this list while the
			// editor is still open (the name cell changes). Enter must not save
			// the draft on the refreshed row's newer version: it was typed
			// against the old row, so it is refused and the latest value shows.
			await applyColumnFilter(page, '商品名', NAME);
			const row = rowWithText(page, `${NAME}-B`);
			await expect(row.locator('[data-cell-field="price"]')).toHaveText('¥200');
			const editor = page.getByRole('grid').locator('.cell-editor');
			await expect(async () => {
				if (!(await editor.isVisible())) await row.locator('[data-cell-field="price"]').dblclick();
				await expect(editor).toBeVisible({ timeout: 1_000 });
			}).toPass();
			await editor.fill('555');
			await api('PUT', `/api/items/${id}`, { name: `${NAME}-B2`, price: 777, stock: 30 }, other);
			await expect(row.locator('[data-cell-field="name"]')).toHaveText(`${NAME}-B2`);
			await expect(editor).toBeVisible();
			await editor.press('Enter');
			await expect(page.getByText(NOT_SAVED, { exact: true }).first()).toBeVisible();
			await expect(editor).toHaveCount(0);
			await expect(row.locator('[data-cell-field="price"]')).toHaveText('¥777');
			expect((await api('GET', `/api/items/${id}`)).price).toBe(777);

			// (c) A delete of a record someone else changed after it was opened.
			await page.goto(`/items/${id}`);
			await expect(page.getByLabel('価格')).toHaveValue('777');
			await api('PUT', `/api/items/${id}`, { name: `${NAME}-C`, price: 777, stock: 30 });
			await deleteOpenRecord(page, page.getByText(NOT_DELETED, { exact: true }).first());
			await expect(page.getByText(NOT_DELETED, { exact: true }).first()).toBeVisible();
			await expect(page).toHaveURL(new RegExp(`/items/${id}$`));
			await expect(page.getByLabel('商品名')).toHaveValue(`${NAME}-C`);

			// The form now holds the latest version: deleting again goes through.
			await deleteOpenRecord(page);
			await expect(page).toHaveURL(/\/items$/);
		} finally {
			await context.close();
		}
	});

	// Issue #757 (#641 / #642 / #652): the optimistic lock in the list's detail
	// drawer (#591). When the other side only moved `version` (a PUT that writes
	// the same values) there is no field to choose, so the save goes through on
	// the latest version without a dialog; when they changed a field, the
	// dialog opens and "自分の値で上書き" saves the drawer's draft.
	test('13a6. #757: the detail drawer - a version-only conflict saves silently, a changed field opens the dialog', async () => {
		test.setTimeout(90_000);
		const NAME = `E2Eドロワー衝突商品-${Date.now()}`;
		const CONFLICT_TITLE = '他の人が先に変更しました';

		async function api(
			method: string,
			path: string,
			body?: unknown
		): Promise<Record<string, unknown>> {
			return page.evaluate(
				async ({ method, path, body }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const res = await fetch(path, {
						method,
						headers: {
							'Content-Type': 'application/json',
							'X-Banto-Client': 'banto',
							Authorization: `Bearer ${token}`
						},
						body: body === undefined ? undefined : JSON.stringify(body)
					});
					if (!res.ok) throw new Error(`${method} ${path} failed: ${res.status}`);
					return res.status === 204 ? {} : ((await res.json()) as Record<string, unknown>);
				},
				{ method, path, body }
			);
		}

		await page.goto('/items');
		const created = await api('POST', '/api/items', { name: NAME, price: 100, stock: 10 });
		const id = String(created.id);
		const version0 = created.version;
		try {
			await applyColumnFilter(page, '商品名', NAME);
			const row = rowWithText(page, NAME);
			const drawer = await openInDrawer(page, row, id);
			const price = drawer.getByRole('spinbutton', { name: /^価格/ });
			await expect(price).toHaveValue('100');
			await price.fill('150');

			// The other client writes the same values: only `version` moves. No
			// field differs from what the drawer loaded, so there is nothing to
			// choose: the save is sent again on the latest version, no dialog.
			const bumped = await api('PUT', `/api/items/${id}`, { name: NAME, price: 100, stock: 10 });
			expect(bumped.version).not.toBe(version0);
			expect(bumped.price).toBe(100);

			const dialog = page.getByRole('dialog', { name: CONFLICT_TITLE, exact: true });
			// Watch only the drawer's own PUTs from here (the other client's PUT
			// above is already done). REST accepts a PUT without a matching version,
			// so the end state alone cannot tell "409, then resent" from "saved at
			// once": the order of the requests is what proves the silent resend.
			const drawerPuts: { status: number; version: unknown }[] = [];
			const onResponse = (res: Response) => {
				const req = res.request();
				if (req.method() !== 'PUT' || new URL(res.url()).pathname !== `/api/items/${id}`) return;
				const sent = req.postDataJSON() as { version?: unknown } | null;
				drawerPuts.push({ status: res.status(), version: sent?.version });
			};
			page.on('response', onResponse);
			try {
				await drawer.getByRole('button', { name: '保存', exact: true }).click();
				await expect
					.poll(async () => {
						const saved = await api('GET', `/api/items/${id}`);
						return { price: saved.price, newer: Number(saved.version) > Number(bumped.version) };
					})
					.toEqual({ price: 150, newer: true });
				// Exactly twice: the stale version is refused (409), then the same
				// save goes out on the version the other client left (2xx).
				await expect
					.poll(() => drawerPuts)
					.toEqual([
						{ status: 409, version: version0 },
						{ status: 200, version: bumped.version }
					]);
			} finally {
				page.off('response', onResponse);
			}
			await expect(dialog).toHaveCount(0);
			await expect(drawer.getByText('未保存の変更があります')).toHaveCount(0);
			await expect(price).toHaveValue('150');

			// A field the other client really changed does open the dialog (here
			// 在庫: one row), and "自分の値で上書き" saves this form's draft.
			await price.fill('160');
			await api('PUT', `/api/items/${id}`, { name: NAME, price: 150, stock: 77 });
			await drawer.getByRole('button', { name: '保存', exact: true }).click();
			await expect(dialog).toBeVisible();
			const table = dialog.getByTestId('conflict-changes');
			await expect(table.getByRole('row')).toHaveCount(2);
			await expect(table.getByRole('row', { name: /在庫/ })).toContainText('77');
			// Nothing is saved yet, and the drawer keeps the unsaved edit.
			expect((await api('GET', `/api/items/${id}`)).price).toBe(150);
			await expect(price).toHaveValue('160');

			// #1044 (WCAG 1.4.4 / 1.4.10): at 320px wide and 200% text the dialog's
			// table has no sideways scroll of its own, and no button runs into
			// the next (both the list and the "choose per field" screens).
			const fit = async () =>
				dialog.evaluate((el) => {
					const wrap = el.querySelector('.table-wrap')!;
					const rects = [...el.querySelectorAll('.actions button')].map((b) =>
						b.getBoundingClientRect()
					);
					const overlap = rects.some((a, i) =>
						rects.some(
							(b, j) =>
								i < j &&
								a.left < b.right - 1 &&
								b.left < a.right - 1 &&
								a.top < b.bottom - 1 &&
								b.top < a.bottom - 1
						)
					);
					const buttonsFit = [...el.querySelectorAll('.actions button')].every(
						(b) => b.scrollHeight <= b.clientHeight
					);
					const box = el.getBoundingClientRect();
					const spill = [...el.querySelectorAll('.table-wrap th, .table-wrap td')].some(
						(c) => c.getBoundingClientRect().right > box.right + 1
					);
					return {
						sideways: wrap.scrollWidth - wrap.clientWidth,
						overlap,
						buttonsFit,
						spill
					};
				});
			const viewport = page.viewportSize();
			await page.setViewportSize({ width: 320, height: 700 });
			await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
			// Long field names / unbroken values must wrap, not spill out of the dialog.
			await dialog.evaluate((el) => {
				const th = el.querySelector('.table-wrap tbody th');
				if (th)
					th.textContent =
						'非常に長い項目名'.repeat(6) + 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789'.repeat(3);
				el.querySelectorAll('.table-wrap tbody td').forEach((td) => {
					td.append('x'.repeat(80));
				});
			});
			const fits = { sideways: 0, overlap: false, buttonsFit: true, spill: false };
			try {
				expect(await fit()).toEqual(fits);
				// The stacked layout keeps table semantics and names each value's column.
				const firstRow = dialog.getByTestId('conflict-changes').getByRole('row').nth(1);
				await expect(firstRow.getByRole('rowheader')).toHaveCount(1);
				await expect(firstRow.getByRole('cell').first()).toContainText('相手の値');
				await expect(firstRow.getByRole('cell').nth(1)).toContainText('あなたの値');
				await dialog.getByRole('button', { name: '項目ごとに選ぶ', exact: true }).click();
				expect(await fit()).toEqual(fits);
				await dialog.getByRole('button', { name: '戻る', exact: true }).click();
			} finally {
				await page.evaluate(() => (document.documentElement.style.fontSize = ''));
				if (viewport) await page.setViewportSize(viewport);
			}

			await dialog.getByRole('button', { name: '自分の値で上書き', exact: true }).click();
			await expect(dialog).toBeHidden();
			await expect
				.poll(async () => {
					const saved = await api('GET', `/api/items/${id}`);
					return { price: saved.price, stock: saved.stock };
				})
				.toEqual({ price: 160, stock: 10 });
			await expect(drawer.getByText('未保存の変更があります')).toHaveCount(0);
		} finally {
			await api('DELETE', `/api/items/${id}`).catch(() => {});
		}
	});

	// Issue #757 (#645 / #646): the columns menu after a header drag. The menu
	// lists the columns in the grid's order (hidden ones included), so a drag
	// shows up in it, and hiding / showing a column from the menu leaves the
	// order the drag made. The layout is not persisted in the list (only saved
	// views keep it), so a reload gives the default order back.
	test('13a7. #757: the columns menu follows a header drag and keeps the order when toggling', async () => {
		await page.goto('/items');
		const headers = page.getByRole('columnheader');
		const grid = page.getByRole('grid');
		/** The visible, non-empty column headers, left to right. */
		const headerLabels = async (): Promise<string[]> =>
			(await headers.locator('.label').allInnerTexts())
				.map((t) => t.trim())
				.filter((t) => t !== '');
		await expect(grid).toBeVisible();
		await expect.poll(async () => (await headerLabels()).length).toBeGreaterThan(3);
		const initial = await headerLabels();

		// Drag the third column to the left half of the first one.
		const moved = initial[2];
		const target = initial[0];
		const source = headers.filter({ hasText: moved }).first();
		const dest = headers.filter({ hasText: target }).first();
		const destBox = await dest.boundingBox();
		if (!destBox) throw new Error('header not visible');
		const sourceBox = await source.boundingBox();
		if (!sourceBox) throw new Error('header not visible');
		const dragged = [moved, initial[0], initial[1], ...initial.slice(3)];
		await expect(async () => {
			if ((await headerLabels()).join('|') !== dragged.join('|')) {
				const y = sourceBox.y + sourceBox.height / 2;
				await page.mouse.move(sourceBox.x + 20, y);
				await page.mouse.down();
				await page.mouse.move(sourceBox.x + 8, y, { steps: 3 });
				await page.mouse.move(destBox.x + 4, y, { steps: 12 });
				await page.mouse.up();
			}
			await expect.poll(headerLabels, { timeout: 1_000 }).toEqual(dragged);
		}).toPass();

		const trigger = page.getByRole('button', { name: /^列/ });
		const menu = page.getByRole('menu', { name: '列の表示', exact: true });
		const show = menu.getByRole('group', { name: '表示する列', exact: true });
		async function openMenu(): Promise<void> {
			await expect(async () => {
				if (!(await menu.isVisible())) {
					await trigger.focus();
					await trigger.press('Enter');
				}
				await expect(menu).toBeVisible({ timeout: 1_000 });
			}).toPass();
		}
		/** The menu's names in listed order, narrowed to the columns that have a header. */
		const menuLabels = async (): Promise<string[]> =>
			(await show.getByRole('menuitemcheckbox').allInnerTexts())
				.map((t) => t.trim())
				.filter((t) => dragged.includes(t));

		await openMenu();
		// The menu lists the grid's order.
		expect(await menuLabels()).toEqual(dragged);

		// Hide a column from the menu: it leaves the grid, the others keep their order.
		const hidden = dragged[1];
		const hiddenItem = show.getByRole('menuitemcheckbox', { name: hidden, exact: true });
		await hiddenItem.click();
		await expect(hiddenItem).toHaveAttribute('aria-checked', 'false');
		await expect(menu).toBeVisible();
		await expect.poll(headerLabels).toEqual(dragged.filter((t) => t !== hidden));
		expect(await menuLabels()).toEqual(dragged);

		// Show it again: it comes back where it was, not at the end.
		await hiddenItem.click();
		await expect(hiddenItem).toHaveAttribute('aria-checked', 'true');
		await expect.poll(headerLabels).toEqual(dragged);
		expect(await menuLabels()).toEqual(dragged);
		await page.keyboard.press('Escape');
		await expect(menu).toBeHidden();

		// Not persisted in the list: a reload gives the default order back.
		await page.reload();
		await expect(grid).toBeVisible();
		await expect.poll(headerLabels).toEqual(initial);
	});

	// Issue #637: the browser's own offline state is its own banner, and it goes
	// when the network is back (`online` event) without any request being sent.
	test('13a4. #637: the browser going offline shows its own banner and clears when it is back', async () => {
		const banner = page.getByTestId('connection-region');
		await page.goto('/dashboard');
		await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
		await expect(banner.getByText('ネットワークに接続されていません')).toHaveCount(0);

		await page.context().setOffline(true);
		try {
			await expect(banner).toContainText('ネットワークに接続されていません');
			await expect(banner).toContainText('再読み込みすると、編集中の内容は消えます。');
		} finally {
			await page.context().setOffline(false);
		}
		await expect(banner.getByText('ネットワークに接続されていません')).toHaveCount(0);
		await expect(page.getByText('再接続しました', { exact: true })).toHaveCount(1);
	});

	// Issue #241: a session revoked while its screen is open. A second
	// browser (its own storage) logs in as the viewer with "Remember me"; the
	// admin page then resets that account's password (Issue #204: this ends
	// every session of the account). The viewer's event stream is closed by
	// the server's periodic revalidation (15 s), its reconnect gets a `401`,
	// the session check confirms it (`/api/auth/identity` answers `200 null`
	// since Issue #260 実装-2) and clears the stored token, and the route
	// guard sends the open screen to /login. The stream must then stop
	// retrying (it used to retry every 3 s forever).
	test('13b. a session revoked from another session leaves its open screen for the login page', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const other = await context.newPage();
		try {
			const events: { at: number; status: number }[] = [];
			const checks: { status: number; body: string }[] = [];
			other.on('response', async (response) => {
				const path = new URL(response.url()).pathname;
				if (path === '/api/events') events.push({ at: Date.now(), status: response.status() });
				if (path === '/api/auth/identity') {
					checks.push({ status: response.status(), body: await response.text() });
				}
			});

			await other.goto('/login');
			await other.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
			await other.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
			await other.getByLabel('ログイン状態を保持する（30日間）').check();
			const streamOpened = other.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/events' && response.status() === 200
			);
			await other.getByRole('button', { name: 'ログイン' }).click();
			await expect(other).toHaveURL(/\/dashboard$/);
			await streamOpened;
			expect(
				await other.evaluate(() => localStorage.getItem('banto.auth.token')),
				'a Remember me token'
			).toBeTruthy();

			// Reset the viewer's password (to the same value, so nothing else in
			// this suite changes) from the admin's own session.
			await page.evaluate(
				async ({ username, password }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const headers = { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` };
					const list = await fetch('/api/users', { headers });
					if (!list.ok) throw new Error(`list failed: ${list.status}`);
					const body = (await list.json()) as
						{ id: number; username: string }[] | { rows: { id: number; username: string }[] };
					const rows = Array.isArray(body) ? body : body.rows;
					const viewer = rows.find((row) => row.username === username);
					if (!viewer) throw new Error('viewer account not found');
					const reset = await fetch(`/api/users/${viewer.id}/reset-password`, {
						method: 'POST',
						headers: { ...headers, 'Content-Type': 'application/json' },
						body: JSON.stringify({ newPassword: password })
					});
					if (!reset.ok) throw new Error(`reset failed: ${reset.status}`);
				},
				{ username: VIEWER_USERNAME, password: VIEWER_PASSWORD }
			);

			// Up to one revalidation interval (15 s) + one reconnect (3 s).
			await expect(other).toHaveURL(/\/login$/, { timeout: 40_000 });
			expect(
				await other.evaluate(() => ({
					local: localStorage.getItem('banto.auth.token'),
					session: sessionStorage.getItem('banto.auth.token')
				})),
				'the revoked token is cleared'
			).toEqual({ local: null, session: null });
			expect(checks, 'the session check confirmed the revocation').toContainEqual({
				status: 200,
				body: 'null'
			});

			// The stream stops: after its one 401 there is no further request.
			// The only fixed wait in this file - "nothing more happens" needs a
			// window; 2 reconnect intervals (3 s each) plus margin.
			const rejected = events.filter((event) => event.status === 401);
			expect(rejected, 'exactly one rejected reconnect').toHaveLength(1);
			await other.waitForTimeout(7_000);
			expect(events.filter((event) => event.at > rejected[0].at)).toEqual([]);
			expect(events.filter((event) => event.status === 401)).toHaveLength(1);
		} finally {
			await context.close();
		}
	});

	// Review of #242: two tabs of ONE browser share the "Remember me" token
	// (localStorage). The first tab's stream gets the `401`, confirms and
	// clears the shared token; the second tab's reconnect then finds no token
	// at all (no `401` of its own) and must still leave for /login. The second
	// tab's `/api/events` requests are aborted after the reset so it cannot
	// take the `401` path itself - only the "token disappeared" path.
	test('13c. a revoked Remember me session shared by two tabs sends both to the login page', async ({
		browser
	}) => {
		test.setTimeout(120_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const first = await context.newPage();
		const second = await context.newPage();
		try {
			const isEvents = (url: string) => new URL(url).pathname === '/api/events';
			const secondEventStatuses: number[] = [];
			second.on('response', (response) => {
				if (isEvents(response.url())) secondEventStatuses.push(response.status());
			});

			await first.goto('/login');
			await first.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
			await first.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
			await first.getByLabel('ログイン状態を保持する（30日間）').check();
			const firstStream = first.waitForResponse(
				(response) => isEvents(response.url()) && response.status() === 200
			);
			await first.getByRole('button', { name: 'ログイン' }).click();
			await expect(first).toHaveURL(/\/dashboard$/);
			await firstStream;

			const secondStream = second.waitForResponse(
				(response) => isEvents(response.url()) && response.status() === 200
			);
			await second.goto('/dashboard');
			await expect(second.getByRole('button', { name: 'ユーザーメニューを開く' })).toBeVisible();
			await secondStream;
			const shared = await first.evaluate(() => localStorage.getItem('banto.auth.token'));
			expect(shared, 'one shared Remember me token').toBeTruthy();
			expect(await second.evaluate(() => localStorage.getItem('banto.auth.token'))).toBe(shared);

			// From here on the second tab cannot reach the server's `401`.
			await second.route('**/api/events', (route) => route.abort());

			await page.evaluate(
				async ({ username, password }) => {
					const token =
						localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
					const headers = { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` };
					const list = await fetch('/api/users', { headers });
					if (!list.ok) throw new Error(`list failed: ${list.status}`);
					const body = (await list.json()) as
						{ id: number; username: string }[] | { rows: { id: number; username: string }[] };
					const rows = Array.isArray(body) ? body : body.rows;
					const viewer = rows.find((row) => row.username === username);
					if (!viewer) throw new Error('viewer account not found');
					const reset = await fetch(`/api/users/${viewer.id}/reset-password`, {
						method: 'POST',
						headers: { ...headers, 'Content-Type': 'application/json' },
						body: JSON.stringify({ newPassword: password })
					});
					if (!reset.ok) throw new Error(`reset failed: ${reset.status}`);
				},
				{ username: VIEWER_USERNAME, password: VIEWER_PASSWORD }
			);

			await expect(first).toHaveURL(/\/login$/, { timeout: 40_000 });
			expect(
				await first.evaluate(() => localStorage.getItem('banto.auth.token')),
				'the first tab cleared the shared token'
			).toBeNull();
			// The second tab's stream ends at the server's next revalidation;
			// its reconnect finds the token gone.
			await expect(second).toHaveURL(/\/login$/, { timeout: 40_000 });
			expect(
				await second.evaluate(() => ({
					local: localStorage.getItem('banto.auth.token'),
					session: sessionStorage.getItem('banto.auth.token')
				}))
			).toEqual({ local: null, session: null });
			expect(secondEventStatuses, 'the second tab never got a 401 itself').not.toContain(401);
		} finally {
			await context.close();
		}
	});

	// Third review of #242: the revocation is confirmed while the FIRST
	// protected load is still waiting for its guard's check (judged valid by
	// the server, delivered late) - before the protected layout subscribes to
	// `onSessionEnded`. Once the held answer lets the route through and the
	// layout mounts, it must still leave for /login.
	test('13d. a revocation confirmed before the protected layout mounts still reaches it', async ({
		browser
	}) => {
		test.setTimeout(120_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		try {
			const isPath = (url: string, path: string) => new URL(url).pathname === path;
			await tab.goto('/login');
			await tab.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
			await tab.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
			await tab.getByLabel('ログイン状態を保持する（30日間）').check();
			await tab.getByRole('button', { name: 'ログイン' }).click();
			await expect(tab).toHaveURL(/\/dashboard$/);

			// Revocation seen by the stream, then its confirmation's check.
			const rejected = tab.waitForResponse(
				(response) => isPath(response.url(), '/api/events') && response.status() === 401,
				{ timeout: 60_000 }
			);
			let held = 0;
			let released!: () => void;
			const guardReleased = new Promise<void>((resolve) => (released = resolve));
			// Issue #260 実装-2: deterministic within the guard's 10 s deadline.
			// Every authorized stream request is held until the account is
			// revoked, then sent on - so the NEW document's stream gets its own
			// 401 right away instead of at the server's next revalidation (up to
			// 15 s later, past the guard's deadline: the retry page instead of
			// /login). Holding only the FIRST such request (the 実装-2 form)
			// assumed the dashboard document had already opened its stream when
			// this route was registered; when it had not (CI of #266 after
			// 73919f1, reproduced locally by registering the route before the
			// login), its request took the one hold and was dropped by the
			// navigation, and the new document's stream went through unheld.
			let revokedNow!: () => void;
			const revoked = new Promise<void>((resolve) => (revokedNow = resolve));
			await tab.route('**/api/events', async (route) => {
				if (!route.request().headers()['authorization']) return route.continue();
				await revoked;
				// The dashboard document's request may be gone with its navigation.
				await route.continue().catch(() => {});
			});
			// Issue #260 実装-2: the guard's session check is `/api/auth/identity`.
			await tab.route('**/api/auth/identity', async (route) => {
				// The confirmation's own check passes through; only the guard's
				// first check is held.
				if (held > 0 || !route.request().headers()['authorization']) return route.continue();
				held += 1;
				// The first guard's check of the next load: the server judges the
				// session valid now...
				const response = await route.fetch();
				expect(await response.json()).not.toBeNull();
				// ...then it is revoked, the stream gets its 401 and the
				// confirmation clears the token - all before this answer arrives.
				await page.evaluate(
					async ({ username, password }) => {
						const token =
							localStorage.getItem('banto.auth.token') ??
							sessionStorage.getItem('banto.auth.token');
						const headers = { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` };
						const list = await fetch('/api/users', { headers });
						const body = (await list.json()) as
							{ id: number; username: string }[] | { rows: { id: number; username: string }[] };
						const rows = Array.isArray(body) ? body : body.rows;
						const viewer = rows.find((row) => row.username === username);
						if (!viewer) throw new Error('viewer account not found');
						const reset = await fetch(`/api/users/${viewer.id}/reset-password`, {
							method: 'POST',
							headers: { ...headers, 'Content-Type': 'application/json' },
							body: JSON.stringify({ newPassword: password })
						});
						if (!reset.ok) throw new Error(`reset failed: ${reset.status}`);
					},
					{ username: VIEWER_USERNAME, password: VIEWER_PASSWORD }
				);
				revokedNow();
				await rejected;
				await expect
					.poll(() => tab.evaluate(() => localStorage.getItem('banto.auth.token')), {
						timeout: 10_000
					})
					.toBeNull();
				// The confirmation's signal-caused check replaced the guard's
				// probe, and the SessionController aborted it (I-22), so this
				// request may be gone already - fulfilling it is best effort.
				await route.fulfill({ response }).catch(() => {});
				released();
			});

			// A fresh load of a protected screen: the guard waits on the held check.
			await tab.goto('/items', { waitUntil: 'commit' });
			await guardReleased;
			// Issue #260 実装-2: the held (stale) `valid` answer is never applied.
			// The confirmation's signal-caused probe replaced the guard's probe
			// (I-9/I-22) and answered the guard too, so it goes straight to
			// /login - not through the retry page (all within its deadline).
			await expect(tab).toHaveURL(/\/login$/, { timeout: 10_000 });
			await expect(tab.getByRole('button', { name: '再試行' })).toHaveCount(0);
			expect(
				await tab.evaluate(() => ({
					local: localStorage.getItem('banto.auth.token'),
					session: sessionStorage.getItem('banto.auth.token')
				}))
			).toEqual({ local: null, session: null });
		} finally {
			await context.close();
		}
	});

	// Issue #260 (design §6.1, §8.4): the protected layout re-runs its load
	// whenever `snapshot.generation` differs from the generation that load
	// confirmed (wiring ①, since 実装-2), and reports a change of user the
	// controller recorded (wiring ②, 実装-3). These orders change the
	// generation without ever passing through `none`.
	async function loginRemembered(tab: Page, username: string, password: string): Promise<void> {
		await tab.goto('/login');
		await tab.getByLabel('ユーザー名').fill(username);
		await tab.getByLabel('パスワード', { exact: true }).fill(password);
		await tab.getByLabel('ログイン状態を保持する（30日間）').check();
		await tab.getByRole('button', { name: 'ログイン' }).click();
		await expect(tab).toHaveURL(/\/dashboard$/);
	}

	// S-79: another tab logs in as a different user (the shared Remember me
	// token is replaced). This tab holds its session (unknown, g+1) on the
	// `storage` event, re-runs its load and confirms the new user (g+2) -
	// never passing through `none`. The page is rebuilt for the new user
	// instead of staying hidden behind the generation gate.
	test('13e. S-79: another tab’s login as a different user rebuilds this tab for that user', async ({
		browser
	}) => {
		test.setTimeout(60_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const other = await context.newPage();
		try {
			await loginRemembered(tab, VIEWER_USERNAME, VIEWER_PASSWORD);
			await expect(tab.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await expect(tab.getByRole('link', { name: 'ユーザー管理' })).toHaveCount(0);

			// #258: a command palette left open by the previous user must not
			// outlive the switch (its query/selection/history are that user's).
			if (HAS_PALETTE) {
				await tab.keyboard.press('Control+K');
				await expect(tab.getByRole('dialog', { name: 'コマンドパレット' })).toBeVisible();
			}

			await loginRemembered(other, ADMIN_USERNAME, ADMIN_PASSWORD);

			await expect(tab.getByRole('link', { name: 'ユーザー管理' })).toBeVisible();
			await expect(tab.getByRole('button', { name: 'ユーザーメニューを開く' })).toContainText(
				ADMIN_DISPLAY_NAME
			);
			await expect(tab.getByRole('dialog', { name: 'コマンドパレット' })).toHaveCount(0);
			await expect(tab.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
			await expect(tab).toHaveURL(/\/dashboard$/);
			// S-35 (wiring ②, 実装-3): the change of user is told once.
			await expect(tab.getByText(OWNER_CHANGED_NOTICE)).toHaveCount(1);
			// This tab did not clear the shared token (I-17).
			expect(await tab.evaluate(() => localStorage.getItem('banto.auth.token'))).toBe(
				await other.evaluate(() => localStorage.getItem('banto.auth.token'))
			);
		} finally {
			await context.close();
		}
	});

	// #1355: the PDF dialog is moved to `<body>`, outside the page that is
	// rebuilt for the new user. It must go with that page, both while its bytes
	// are on the way and once it is drawn, and a late answer must not bring it back.
	test('13e-2. another tab’s login as a different user takes an open PDF attachment away (#1355)', async ({
		browser
	}) => {
		test.skip(!HAS_ATTACHMENTS || !HAS_PDF, 'needs @banto/attachments and the PDF viewer');
		test.setTimeout(90_000);
		const context = await browser.newContext({
			reducedMotion: 'reduce',
			viewport: SUITE_VIEWPORT
		});
		const tab = await context.newPage();
		const other = await context.newPage();
		const row = tab.locator('.file-row').filter({ hasText: 'switch.pdf' });
		const open = row.getByRole('button', { name: 'switch.pdf: 開く', exact: true });
		const dialog = tab.getByRole('dialog', { name: 'switch.pdf' });
		const canvas = tab.getByTestId('page-canvas');
		let saved = 0;
		tab.on('download', () => (saved += 1));
		try {
			await loginRemembered(tab, ADMIN_USERNAME, ADMIN_PASSWORD);
			const name = `E2E PDF切替商品-${Date.now()}`;
			await tab.goto('/items/new');
			await tab.getByLabel('商品名').fill(name);
			await tab.getByLabel('価格').fill(String(ITEM_PRICE));
			await tab.getByLabel('在庫').fill(String(ITEM_STOCK));
			await tab.getByRole('button', { name: '保存' }).click();
			await expect(tab).toHaveURL(/\/items$/);
			await applyColumnFilter(tab, '商品名', name);
			const href = `/items/${await rowItemId(rowWithText(tab, name))}`;
			await tab.goto(href);
			await tab.getByLabel('添付ファイルをアップロード').setInputFiles({
				name: 'switch.pdf',
				mimeType: 'application/pdf',
				buffer: fs.readFileSync(
					new URL('../../apps/admin-template/static/ui-demo/pdf/sample.pdf', import.meta.url)
				)
			});
			await expect(row).toBeVisible();

			// (a) The administrator's bytes are held back while the viewer logs in.
			let reads = 0;
			let release!: () => void;
			const held = new Promise<void>((resolve) => (release = resolve));
			let answered!: () => void;
			const lateAnswer = new Promise<void>((resolve) => (answered = resolve));
			await tab.route('**/api/attachments/*/download', async (route) => {
				reads += 1;
				const response = await route.fetch();
				await held;
				await route.fulfill({ response }).catch(() => {});
				answered();
			});
			await open.click();
			await expect(dialog.getByRole('status')).toBeVisible();
			await expect.poll(() => reads).toBe(1);
			await loginRemembered(other, VIEWER_USERNAME, VIEWER_PASSWORD);
			const userMenu = tab.getByRole('button', { name: 'ユーザーメニューを開く' });
			await expect(userMenu).toContainText(VIEWER_DISPLAY_NAME);
			await expect(dialog).toHaveCount(0);
			release();
			await lateAnswer;
			await expect(open).toBeVisible();
			await tab.waitForTimeout(500);
			await expect(dialog).toHaveCount(0);
			await expect(canvas).toHaveCount(0);
			expect(reads).toBe(1);
			await tab.unroute('**/api/attachments/*/download');

			// (b) The viewer's PDF is on the screen while the administrator logs in.
			await open.click();
			await expect(canvas).toBeVisible();
			await loginRemembered(other, ADMIN_USERNAME, ADMIN_PASSWORD);
			await expect(userMenu).toContainText(ADMIN_DISPLAY_NAME);
			await expect(dialog).toHaveCount(0);
			await expect(canvas).toHaveCount(0);
			expect(saved).toBe(0);

			await tab.goto(href);
			await deleteOpenRecord(tab);
			await expect(tab).toHaveURL(/\/items$/);
		} finally {
			await context.close();
		}
	});

	// S-80: another tab logs in again as the SAME user. The owner does not
	// change, but the hold and the re-confirmation move the generation by 2,
	// so the page is rebuilt (its in-memory state does not survive) - and is
	// shown again, not hidden.
	test('13f. S-80: another tab’s re-login as the same user rebuilds this tab’s page', async ({
		browser
	}) => {
		test.setTimeout(60_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const other = await context.newPage();
		try {
			await loginRemembered(tab, VIEWER_USERNAME, VIEWER_PASSWORD);
			const heading = tab.getByRole('heading', { name: 'ダッシュボード' });
			await expect(heading).toBeVisible();
			await heading.evaluate((element) => element.setAttribute('data-s80', 'before'));
			expect(await tab.locator('[data-s80]').count()).toBe(1);

			await loginRemembered(other, VIEWER_USERNAME, VIEWER_PASSWORD);

			await expect(tab.locator('[data-s80]')).toHaveCount(0);
			await expect(heading).toBeVisible();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await expect(tab.getByRole('button', { name: 'ユーザーメニューを開く' })).toContainText(
				VIEWER_DISPLAY_NAME
			);
			// S-59: the same user - no change-of-user notice.
			await expect(tab.getByText(OWNER_CHANGED_NOTICE)).toHaveCount(0);
		} finally {
			await context.close();
		}
	});

	/**
	 * The built client chunk (`_app/immutable/nodes/N.hash.js`) of one route file.
	 * Reads SvelteKit's build internals (layout as of SvelteKit 3: the node
	 * entries stay in `generated/build/client/nodes/`, the Vite manifest keys
	 * them as `generated/build/client-optimized/nodes/`); revisit on a kit
	 * upgrade if this throws.
	 */
	function nodeChunkOf(routeFile: string): string {
		const kit = new URL('../../apps/admin-template/.svelte-kit/', import.meta.url);
		const nodes = new URL('generated/build/client/nodes/', kit);
		const manifest = JSON.parse(
			fs.readFileSync(new URL('output/client/.vite/manifest.json', kit), 'utf8')
		) as Record<string, { file: string }>;
		for (const name of fs.readdirSync(nodes)) {
			if (!fs.readFileSync(new URL(name, nodes), 'utf8').includes(routeFile)) continue;
			const entry = manifest[`.svelte-kit/generated/build/client-optimized/nodes/${name}`];
			if (entry) return entry.file;
		}
		throw new Error(`no client chunk for ${routeFile} - run the admin-template build first`);
	}

	// S-74: the protected load confirmed the session (generation g), but the
	// page cannot mount yet (its client chunk is held). Meanwhile another tab
	// logs out - the shared token disappears - and this tab confirms `none`
	// (g+2) with nothing subscribed. When the layout finally mounts, wiring ①
	// sees g ≠ g+2 and re-runs the load, which sends the tab to /login: the
	// generation gate does not keep the screen hidden.
	test('13g. S-74: an ending confirmed before the protected layout mounts still sends it to /login', async ({
		browser
	}) => {
		test.setTimeout(60_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const other = await context.newPage();
		try {
			await loginRemembered(tab, VIEWER_USERNAME, VIEWER_PASSWORD);
			await other.goto('/login');

			const chunk = nodeChunkOf('routes/(app)/dashboard/+page.svelte');
			let release!: () => void;
			const released = new Promise<void>((resolve) => (release = resolve));
			let requested!: () => void;
			const chunkRequested = new Promise<void>((resolve) => (requested = resolve));
			await tab.route(`**/${chunk}`, async (route) => {
				requested();
				await released;
				await route.continue();
			});
			const sessionChecks: number[] = [];
			tab.on('response', (response) => {
				if (new URL(response.url()).pathname === '/api/auth/identity') {
					sessionChecks.push(response.status());
				}
			});

			await tab.goto('/dashboard', { waitUntil: 'commit' });
			await chunkRequested;
			// The guard confirmed the viewer (Issue #260 実装-3: one confirmation
			// per load - there is no separate `sessionStore.load()` any more).
			await expect.poll(() => sessionChecks.length, { timeout: 10_000 }).toBeGreaterThanOrEqual(1);
			expect(sessionChecks.every((status) => status === 200)).toBe(true);

			// Another tab logs out: the shared Remember me token disappears.
			await other.evaluate(() => localStorage.removeItem('banto.auth.token'));
			release();

			await expect(tab).toHaveURL(/\/login$/, { timeout: 20_000 });
		} finally {
			await context.close();
		}
	});

	/** Make this page's session checks fail (a 500) until `unroute`d. */
	async function failSessionChecks(tab: Page): Promise<() => Promise<void>> {
		const outage = async (route: Route) => {
			await route.fulfill({
				status: 500,
				contentType: 'application/json',
				body: JSON.stringify({ kind: 'storage', message: 'database is locked' })
			});
		};
		await tab.route('**/api/auth/identity', outage);
		return () => tab.unroute('**/api/auth/identity', outage);
	}

	// S-36 / S-81 (Issue #260 実装-3, design §6.1 wiring ②③, I-24): another
	// tab logs in as a different user while this tab cannot confirm it (the
	// session check answers 500). This tab never shows the old user's screen:
	// its load ends on the retry page (503). The background confirmation later
	// confirms the new user - the retry page is NOT replaced on its own - and
	// the real "再試行" button (an in-document `refreshAll()` that keeps the
	// SessionController) rebuilds the screen for the new user and tells them
	// once: the change was recorded while no protected layout was mounted.
	test('13h. S-36/S-81: a switch that cannot be confirmed waits on the retry page; 再試行 opens the new user and tells them once', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const other = await context.newPage();
		try {
			await loginRemembered(tab, VIEWER_USERNAME, VIEWER_PASSWORD);
			await expect(tab.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();

			const restore = await failSessionChecks(tab);
			await loginRemembered(other, ADMIN_USERNAME, ADMIN_PASSWORD);

			// S-36: the retry page, on the same URL - not the viewer's screen, not /login.
			await expect(tab.getByText('ログイン状態を確認できませんでした')).toBeVisible();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await expect(tab.getByRole('button', { name: 'ユーザーメニューを開く' })).toHaveCount(0);

			// The server recovers; the background confirmation (backoff) confirms
			// the admin. The retry page stays until the user retries.
			const confirmed = tab.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/auth/identity' && response.status() === 200,
				{ timeout: 60_000 }
			);
			await restore();
			await confirmed;
			await expect(tab.getByText('ログイン状態を確認できませんでした')).toBeVisible();
			await expect(tab.getByText(OWNER_CHANGED_NOTICE)).toHaveCount(0);

			// S-81: the real retry button.
			await tab.getByRole('button', { name: '再試行' }).click();
			await expect(tab.getByRole('button', { name: 'ユーザーメニューを開く' })).toContainText(
				ADMIN_DISPLAY_NAME
			);
			await expect(tab.getByRole('link', { name: 'ユーザー管理' })).toBeVisible();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await expect(tab.getByText(OWNER_CHANGED_NOTICE)).toHaveCount(1);
		} finally {
			await context.close();
		}
	});

	// S-83 (I-24): an unhandled change of user (A -> B, recorded while this tab
	// was on the retry page) is discarded when `none` is confirmed - here the
	// other tab logs out. The user goes home from the retry page, lands on
	// /login and signs in explicitly: no change-of-user notice for the old
	// A -> B, and the fresh login is not sent anywhere else.
	test('13i. S-83: a change of user left unhandled does not outlive a confirmed logout', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const other = await context.newPage();
		try {
			await loginRemembered(tab, VIEWER_USERNAME, VIEWER_PASSWORD);
			await expect(tab.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();

			const restore = await failSessionChecks(tab);
			await loginRemembered(other, ADMIN_USERNAME, ADMIN_PASSWORD);
			await expect(tab.getByText('ログイン状態を確認できませんでした')).toBeVisible();
			const confirmed = tab.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/auth/identity' && response.status() === 200,
				{ timeout: 60_000 }
			);
			await restore();
			await confirmed; // A -> B recorded, not handled (no protected layout)

			// The other tab logs out: the shared token disappears, this tab confirms `none`.
			await logout(other);
			await expect(other).toHaveURL(/\/login$/);

			await tab.getByRole('link', { name: 'トップへ戻る' }).click();
			await expect(tab).toHaveURL(/\/login$/);
			await tab.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await tab.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await tab.getByRole('button', { name: 'ログイン' }).click();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await expect(tab.getByRole('button', { name: 'ユーザーメニューを開く' })).toContainText(
				ADMIN_DISPLAY_NAME
			);
			await expect(tab.getByText(OWNER_CHANGED_NOTICE)).toHaveCount(0);
		} finally {
			await context.close();
		}
	});

	// Issue #326: the generation moves WHILE a navigation is in flight - here
	// another tab logs in again (the shared Remember me token is replaced)
	// while this tab's move from the item form to the list is still loading
	// (the list's client chunk is held). Wiring ① must not start
	// `refreshAll()` in the middle of that navigation: SvelteKit 2.70
	// would abort it and leave its internal "navigating" flag set, after
	// which `beforeNavigate` - the unsaved-changes guard - is skipped. The
	// move completes, the re-run happens after it, and leaving a form with
	// unsaved input still asks.
	test('13j. #326: a generation change during a navigation keeps the move and the unsaved-changes guard', async ({
		browser
	}) => {
		test.setTimeout(60_000);
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const other = await context.newPage();
		const dialogs = trackDialogs(tab);
		try {
			await loginRemembered(tab, ADMIN_USERNAME, ADMIN_PASSWORD);
			await tab.goto('/items/new');
			await expect(tab.getByLabel('商品名')).toBeVisible();

			const chunk = nodeChunkOf('routes/(app)/items/+page.svelte');
			let release!: () => void;
			const released = new Promise<void>((resolve) => (release = resolve));
			let requested!: () => void;
			const chunkRequested = new Promise<void>((resolve) => (requested = resolve));
			await tab.route(`**/${chunk}`, async (route) => {
				requested();
				await released;
				await route.continue();
			});

			// The form is clean: the move to the list starts without a prompt
			// and waits on the held chunk.
			await tab.getByRole('link', { name: '一覧へ戻る' }).click();
			await chunkRequested;

			// Another tab logs in again: this tab holds its session (the
			// generation moves) and confirms it again with the server.
			const reconfirmed = tab.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/auth/identity' && response.status() === 200
			);
			await loginRemembered(other, ADMIN_USERNAME, ADMIN_PASSWORD);
			await reconfirmed;
			release();

			// The move completed (the re-run did not send the tab back to the
			// form) and the list is shown for the re-confirmed session.
			await expect(tab).toHaveURL(/\/items$/);
			await expect(tab.getByRole('button', { name: '新規作成' })).toBeVisible();
			await expect(tab.getByRole('button', { name: 'ユーザーメニューを開く' })).toContainText(
				ADMIN_DISPLAY_NAME
			);

			// The unsaved-changes guard still runs: "stay" keeps the input.
			await tab.getByRole('button', { name: '新規作成' }).click();
			await expect(tab).toHaveURL(/\/items\/new$/);
			const name = tab.getByLabel('商品名');
			await expect(name).toBeVisible();
			await name.fill('E2E未保存-326');
			await expect(tab.getByText('未保存の変更があります')).toBeVisible();
			dialogs.answer(false);
			await tab
				.getByRole('navigation', { name: '主要ナビゲーション' })
				.getByRole('link', { name: 'ダッシュボード' })
				.click();
			await expect.poll(() => dialogs.messages).toEqual([LEAVE_PROMPT]);
			await expect(tab).toHaveURL(/\/items\/new$/);
			await expect(name).toHaveValue('E2E未保存-326');
		} finally {
			dialogs.stop();
			await context.close();
		}
	});

	// nav-launcher-plan.md §3/§7.2: the dock is a per-user setting on the real
	// REST provider. Chosen in 外観, it navigates and survives a reload; a user
	// who never chose one gets the default sidebar on the same browser (the
	// localStorage cache is shared, the provider's "nothing stored" resets it);
	// the first user gets the dock back on their next login. Own context, and
	// the admin's setting is put back to the sidebar at the end so the shared
	// page of the scenarios below keeps the default.
	test('13k. dock layout: chosen per user, kept across a reload, not inherited by another user', async ({
		browser
	}) => {
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const layoutGroup = () => tab.getByRole('radiogroup', { name: 'ナビゲーションの表示形式' });
		const savedLayout = () =>
			tab.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/ui-settings/shell.navLayout' &&
					response.request().method() === 'PUT'
			);
		try {
			await loginRemembered(tab, ADMIN_USERNAME, ADMIN_PASSWORD);
			await tab.goto('/settings');
			let saved = savedLayout();
			await layoutGroup().getByText('ドック', { exact: true }).click();
			expect((await saved).status()).toBe(200);
			await expect(tab.locator('.launcher')).toBeVisible();
			await expect(tab.locator('aside')).toHaveCount(0);
			await expect(tab.locator('html')).toHaveAttribute('data-banto-shell-nav', 'launcher');

			const nav = tab.getByRole('navigation', { name: '主要ナビゲーション' });
			await nav.getByRole('link', { name: '商品' }).click();
			await expect(tab).toHaveURL(/\/items$/);
			await expect(nav.getByRole('link', { name: '商品' })).toHaveAttribute('aria-current', 'page');

			await tab.reload();
			await expect(tab.getByRole('grid')).toBeVisible();
			await expect(tab.locator('.launcher')).toBeVisible();

			// Another user on the same browser: nothing stored for them -> sidebar.
			await logout(tab);
			await expect(tab).toHaveURL(/\/login$/);
			await tab.getByLabel('ユーザー名').fill(VIEWER_USERNAME);
			await tab.getByLabel('パスワード', { exact: true }).fill(VIEWER_PASSWORD);
			await tab.getByRole('button', { name: 'ログイン' }).click();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await expect(tab.locator('aside')).toBeVisible();
			await expect(tab.locator('.launcher')).toHaveCount(0);
			await expect(tab.locator('html')).not.toHaveAttribute('data-banto-shell-nav', 'launcher');

			// The admin gets their own choice back, then restores the default.
			await logout(tab);
			await expect(tab).toHaveURL(/\/login$/);
			await tab.getByLabel('ユーザー名').fill(ADMIN_USERNAME);
			await tab.getByLabel('パスワード', { exact: true }).fill(ADMIN_PASSWORD);
			await tab.getByRole('button', { name: 'ログイン' }).click();
			await expect(tab).toHaveURL(/\/dashboard$/);
			await expect(tab.locator('.launcher')).toBeVisible();

			await tab.goto('/settings');
			saved = savedLayout();
			await layoutGroup().getByText('サイドバー', { exact: true }).click();
			expect((await saved).status()).toBe(200);
			await expect(tab.locator('aside')).toBeVisible();
		} finally {
			await context.close();
		}
	});

	// #624: the touch density is chosen in 外観, lands on <html> and survives a
	// reload. The admin's setting is put back to the standard density at the end.
	test('13k2. touch density: chosen in 外観, kept across a reload', async () => {
		const densityGroup = () => page.getByRole('radiogroup', { name: '表示密度' });
		await page.goto('/settings/appearance');
		await densityGroup().getByText('タッチ', { exact: true }).click();
		await expect(page.locator('html')).toHaveAttribute('data-banto-density', 'touch');
		await page.reload();
		await expect(page.locator('html')).toHaveAttribute('data-banto-density', 'touch');
		await expect(densityGroup().getByRole('radio', { name: 'タッチ' })).toBeChecked();
		if (HAS_DOCK) {
			// Dock window buttons are a tap target: at least the small control height.
			await page.goto('/dashboard');
			const dockButton = page
				.locator('.dock-wrapper .close-btn, .dock-wrapper .popout-btn')
				.first();
			await dockButton.scrollIntoViewIfNeeded();
			expect((await dockButton.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(40);
		}
		await page.goto('/settings/appearance');
		await densityGroup().getByText('標準', { exact: true }).click();
		await expect(page.locator('html')).toHaveAttribute('data-banto-density', 'standard');
	});

	// #716 W1 (downstream-requests-2026-11-plan §4.13.3): the dashboard reads `items` ONCE per
	// page load and hands the rows to the KPI strip and to every widget of the dock. Before W1 the
	// page read it and every dock panel read its own copy (3 requests with the default layout, one
	// more for each panel shown later).
	//
	// Two tests, so the first holds in any scaffolded copy that keeps the dashboard (it needs
	// neither the charts nor the dock: the KPI strip is always there); the second needs both.
	function countItemsReads(): { reads: string[]; stop: () => void } {
		const reads: string[] = [];
		const onRequest = (request: Request) => {
			if (new URL(request.url()).pathname === '/api/items/list' && request.method() === 'POST')
				reads.push(request.url());
		};
		page.on('request', onRequest);
		return { reads, stop: () => page.off('request', onRequest) };
	}

	test('13k3. dashboard: opening the page reads items once', async () => {
		await page.goto('/dashboard');
		const counter = countItemsReads();
		try {
			await page.reload();
			// The KPI strip's first tile (商品数) shows the count once the read has settled.
			await expect(page.locator('.stat-value').first()).not.toHaveText('0');
			// No late read either (REST mode keeps an SSE stream open, so there is no network idle to wait for).
			await page.waitForTimeout(500);
			expect(counter.reads).toHaveLength(1);
		} finally {
			counter.stop();
		}
	});

	test('13k4. dashboard: the docked widgets and a widget added later draw from that one read', async () => {
		// Only where the dashboard has both the charts and the dock. Decided by what this copy is
		// meant to have (its dependencies), not by the page: below, the DOM is then REQUIRED.
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		await page.goto('/dashboard');
		await expect(page.locator('.stat-value').first()).not.toHaveText('0');
		// #716 W2: one dock holds every widget - no fixed grid of cards, no second place.
		await expect(page.locator('.dock-wrapper [data-dock-host]')).toHaveCount(1);
		await expect(page.locator('.chart-grid, .workspace')).toHaveCount(0);
		await resetDashboardLayout(page);
		const counter = countItemsReads();
		try {
			await page.reload();
			// The default arrangement: the five charts, the list and the memo, each ONCE (before W2
			// 月別更新件数 and 価格帯分布 were drawn twice, as a card and as a panel).
			for (const id of [
				'monthly',
				'categoryStock',
				'stackedBar',
				'priceBuckets',
				'scatter',
				'lowStock',
				'memo'
			])
				await expect(page.locator(`.dock-wrapper [data-dock-drop-id="${id}"]`)).toHaveCount(1);
			await expect(page.getByRole('img', { name: '月別更新件数の面グラフ' })).toHaveCount(1);
			// The donut's marks are selectable here (drill-down, #882 D3): a group, not an image.
			await expect(page.getByRole('group', { name: '価格帯分布のドーナツグラフ' })).toHaveCount(1);
			// The list shows rows of the same read.
			await expect(
				page.locator('.dock-wrapper [data-dock-drop-id="lowStock"]').getByRole('row').nth(1)
			).toBeVisible();
			// A widget added later (not in the default) draws from the rows already read.
			await toggleDashboardPanel(page, 'SPC');
			await expect(
				page.getByRole('img', { name: '価格分布のヒストグラム（正規分布カーブ重ね描き）' })
			).toBeVisible();
			await page.waitForTimeout(500);
			expect(counter.reads).toHaveLength(1);
		} finally {
			counter.stop();
			await resetDashboardLayout(page);
		}
	});

	// #716 W2: a chart with a legend fits its pane. The legend is drawn below the chart's SVG; the
	// widget used to be handed the pane's height for the SVG alone, so the legend (and the bottom
	// of the chart) was cut off by about 28px.
	test('13k5. dashboard: a chart and its legend fit inside the pane', async () => {
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		// 価格帯分布 (a donut with a four-item legend) and the stacked bar (three items).
		for (const id of ['priceBuckets', 'stackedBar']) {
			const paneBody = page.locator(`.dock-wrapper [data-dock-drop-id="${id}"] .dock-panel`);
			await expect(paneBody.locator('svg').first()).toBeVisible();
			await expect
				.poll(() =>
					paneBody.evaluate((body) => {
						const fit = body.querySelector('.chart-fit');
						if (!fit) return 'no chart';
						const style = getComputedStyle(body);
						const room =
							body.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
						// Fits (a pixel of rounding), and uses the room it has.
						const used = fit.getBoundingClientRect().height;
						return used <= room + 1 && used >= room - 4 ? 'fits' : `${used} of ${room}`;
					})
				)
				.toBe('fits');
		}
	});

	// #1056 (WCAG 1.4.4): at 200% text the axis labels of the dashboard charts and of the gallery
	// stay inside their svg, and the labels of one chart do not run into each other.
	test('13k5b. charts: at 200% text the axis labels stay inside the svg and do not overlap', async () => {
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		const problems = () =>
			page.evaluate(() => {
				const out: string[] = [];
				document.querySelectorAll('svg').forEach((svg, n) => {
					const box = svg.getBoundingClientRect();
					if (box.width === 0) return;
					const texts = [...svg.querySelectorAll('text.tick-label, text.range-label')]
						.filter(
							(t) =>
								t.getAttribute('visibility') !== 'hidden' && (t.textContent ?? '').trim() !== ''
						)
						.map((t) => ({ text: (t.textContent ?? '').trim(), r: t.getBoundingClientRect() }));
					const name =
						svg.getAttribute('aria-label') ?? svg.parentElement?.getAttribute('aria-label');
					texts.forEach((a, i) => {
						if (a.r.left < box.left - 1 || a.r.right > box.right + 1)
							out.push(`${name ?? n}: "${a.text}" leaves the svg`);
						texts.forEach((b, j) => {
							if (i >= j) return;
							const across = a.r.left < b.r.right - 1 && b.r.left < a.r.right - 1;
							// A real collision: the centre of one label lies inside the other's box (the
							// boxes carry line-height padding, so merely touching does not count).
							const ca = (a.r.top + a.r.bottom) / 2;
							const cb = (b.r.top + b.r.bottom) / 2;
							const hit = (ca > b.r.top && ca < b.r.bottom) || (cb > a.r.top && cb < a.r.bottom);
							if (across && hit) out.push(`${name ?? n}: "${a.text}" overlaps "${b.text}"`);
						});
					});
				});
				return out;
			});
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		await page.setViewportSize({ width: 1280, height: 900 });
		await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
		try {
			await expect(page.getByRole('img', { name: '価格と在庫の散布図' })).toBeVisible();
			await page.waitForTimeout(500);
			expect(await problems()).toEqual([]);
			await page.goto('/chart-gallery');
			await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
			await expect(page.getByRole('img', { name: '在庫充足率のゲージ' })).toBeVisible();
			await page.waitForTimeout(500);
			expect(await problems()).toEqual([]);
		} finally {
			await page.evaluate(() => (document.documentElement.style.fontSize = ''));
		}
	});

	// #716 W3 (downstream-requests-2026-11-plan §4.13.3): the page holds ONE period. The KPI strip
	// and the widgets registered with `usesPeriod` draw the rows it leaves - narrowed in the page,
	// from the one read. The period is the page's state only: nothing is written, a reload starts
	// at 全期間. Runs in every preset that keeps the dashboard: without the charts the period still
	// works, on the KPI strip (and the list) alone.
	test('13k6. dashboard: the period narrows the KPI strip and the charts, reads nothing again and is not saved', async () => {
		await page.goto('/dashboard');
		const count = page.locator('.stat-value').first();
		await expect(count).not.toHaveText('0');
		const number = async () => Number(((await count.textContent()) ?? '').replace(/[^\d]/g, ''));
		const allCount = await number();
		// A segment is chosen by its label: the radio is invisible and takes no pointer events.
		const period = page.getByRole('radiogroup', { name: '期間（更新日）' });
		await expect(period.getByRole('radio')).toHaveCount(4);
		await expect(period.getByRole('radio', { name: '全期間' })).toBeChecked();

		const monthly = page.getByRole('img', { name: '月別更新件数の面グラフ' });
		const chartBefore = HAS_CHARTS ? await monthly.innerHTML() : '';

		const counter = countItemsReads();
		const writes: string[] = [];
		const onRequest = (request: Request) => {
			if (
				request.method() !== 'GET' &&
				new URL(request.url()).pathname.startsWith('/api/ui-settings/')
			)
				writes.push(request.url());
		};
		page.on('request', onRequest);
		try {
			// The sample data covers about 2.5 years, so the last 12 months leave a part of it.
			await period.getByText('直近12か月', { exact: true }).click();
			await expect.poll(number).toBeLessThan(allCount);
			expect(await number()).toBeGreaterThan(0);
			if (HAS_CHARTS) {
				// The chart is drawn again from the same narrowed rows (fewer months).
				await expect.poll(() => monthly.innerHTML()).not.toBe(chartBefore);
			}
			const twelveMonths = await number();
			await expect(period.getByRole('radio', { name: '直近12か月' })).toBeChecked();
			// A shorter period leaves fewer rows: the sample dates are spread over about 2.5 years, so
			// 30 days hold far fewer than 12 months (a control that did not switch would fail here).
			await period.getByText('直近30日', { exact: true }).click();
			await expect(period.getByRole('radio', { name: '直近30日' })).toBeChecked();
			await expect.poll(number).toBeLessThan(twelveMonths);
			expect(await number()).toBeGreaterThan(0);
			// Back to everything: the same numbers and the same chart as before.
			await period.getByText('全期間', { exact: true }).click();
			await expect.poll(number).toBe(allCount);
			if (HAS_CHARTS) await expect.poll(() => monthly.innerHTML()).toBe(chartBefore);

			await period.getByText('直近12か月', { exact: true }).click();
			await expect.poll(number).toBe(twelveMonths);
			// Narrowed in the page: no second read. Not saved: no setting written (the arrangement's
			// autosave would come 500ms after a change, so this also shows the period is not part of it).
			await page.waitForTimeout(800);
			expect(counter.reads).toHaveLength(0);
			expect(writes).toEqual([]);
		} finally {
			counter.stop();
			page.off('request', onRequest);
		}
		// A reload starts at 全期間 again.
		await page.reload();
		await expect(period.getByRole('radio', { name: '全期間' })).toBeChecked();
		await expect.poll(number).toBe(allCount);
	});

	// #882 D3 (crossfilter-drilldown-design §7.2): a mark of the 価格帯分布 donut leads to the items
	// list on that band, and the list holds as many rows as the mark says - with and without a
	// period, on the client grid and on the server grid. Needs the charts (the marks) and the dock
	// (the default layout shows the donut).
	// #882 C2 (§7.4): the mark itself now CHOOSES the band (cross-filtering); the list is opened
	// from the band under the heading ("一覧で開く"), which carries the same link.
	const PRICE_MARKS = '[data-dock-drop-id="priceBuckets"] g.mark[role="button"]';
	const CATEGORY_MARKS = '[data-dock-drop-id="categoryStock"] g.mark[role="button"]';
	const SELECTION_BAR = '[data-dashboard-selection]';
	const OPEN_LIST = `${SELECTION_BAR} [data-selection-open]`;

	const PRICE_CHART = '[data-dock-drop-id="priceBuckets"]';
	const PRICE_CHART_NAME = '価格帯分布のドーナツグラフ';
	const BAND_LABELS = ['〜¥99', '¥100〜149', '¥150〜199', '¥200〜'];
	/** The band (0..3) a price falls in: the cut points 100 / 150 / 200, written out here on purpose. */
	const bandOf = (price: number) => (price < 100 ? 0 : price < 150 ? 1 : price < 200 ? 2 : 3);

	/** The marks of the donut as `{ label, count }`, read once the chart is drawn (none for an empty chart). */
	async function readPriceMarks(): Promise<{ label: string; count: number }[]> {
		await expect(
			page.locator(PRICE_CHART).getByRole('group', { name: PRICE_CHART_NAME })
		).toBeVisible();
		const names = await page
			.locator(PRICE_MARKS)
			.evaluateAll((nodes) => nodes.map((node) => node.getAttribute('aria-label') ?? ''));
		return names.map((name) => {
			const found = /^(.+): ([\d,]+)件/.exec(name);
			if (!found) throw new Error(`unexpected mark name: ${name}`);
			return { label: found[1]!, count: Number(found[2]!.replace(/,/g, '')) };
		});
	}

	/** The count each band's mark shows, in band order (0 where the donut has no mark). */
	async function readBandCounts(): Promise<number[]> {
		const marks = await readPriceMarks();
		return BAND_LABELS.map((label) => marks.find((mark) => mark.label === label)?.count ?? 0);
	}

	/** After a mark opened the list: the link is consumed, and the list holds `count` rows. */
	async function expectListRows(
		count: number,
		answer: Promise<{ totalCount: number }> | null
	): Promise<void> {
		// Server grid: the answer's own count first, then the grid showing it.
		if (answer) expect((await answer).totalCount).toBe(count);
		await expect(page).toHaveURL(/\/items$/);
		await expect(page.getByRole('grid').first()).toHaveAttribute(
			'aria-rowcount',
			String(count + 1)
		);
	}

	/** The server's answer to the list request that carries conditions (started before the click). */
	function filteredListAnswer(): Promise<{ totalCount: number }> {
		return page
			.waitForResponse((res) => {
				const req = res.request();
				if (new URL(res.url()).pathname !== '/api/items/list' || req.method() !== 'POST') {
					return false;
				}
				const sent = (req.postDataJSON()?.filters ?? []) as unknown[];
				return res.ok() && sent.length > 0;
			})
			.then((res) => res.json() as Promise<{ totalCount: number }>);
	}

	function clearListState(): Promise<void> {
		return page.evaluate(() => {
			for (const key of Object.keys(sessionStorage)) {
				if (key.startsWith('banto.listView.items:')) sessionStorage.removeItem(key);
			}
		});
	}

	test('13k7. dashboard: a chosen mark opens the list with as many rows as it counts (period or not, client and server)', async () => {
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		test.setTimeout(300_000);
		const PERIOD = '直近30日';

		// Known rows on the price cut points (stock 1: low stock; updated today by the server's
		// clock), so what is expected below does not depend on what earlier scenarios left.
		await page.goto('/items');
		const prices = [99, 100, 149, 150, 199, 200];
		const ids: number[] = await page.evaluate(async (list) => {
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const made: number[] = [];
			for (const price of list) {
				const res = await fetch('/api/items', {
					method: 'POST',
					headers: {
						'Content-Type': 'application/json',
						'X-Banto-Client': 'banto',
						Authorization: `Bearer ${token}`
					},
					body: JSON.stringify({ name: `E2E境界${price}`, price, stock: 1 })
				});
				if (!res.ok) throw new Error(`create failed: ${res.status}`);
				made.push(((await res.json()) as { id: number }).id);
			}
			return made;
		}, prices);
		try {
			// What is expected is worked out here from the rows themselves, not read from the page:
			// the band of each price, "low stock" under 50, and the period = the 30 days up to the
			// newest day (the start day itself not included).
			const rows = await page.evaluate(async () => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const res = await fetch('/api/items/list', {
					method: 'POST',
					headers: {
						'Content-Type': 'application/json',
						'X-Banto-Client': 'banto',
						Authorization: `Bearer ${token}`
					},
					body: JSON.stringify({ pagination: { offset: 0, limit: 20000 } })
				});
				const body = (await res.json()) as {
					rows: { price: number; stock: number; updatedAt: string }[];
				};
				return body.rows;
			});
			const dayOf = (value: string) => value.slice(0, 10);
			const newest = rows
				.map((row) => dayOf(row.updatedAt))
				.sort()
				.at(-1)!;
			const start = new Date(Date.parse(`${newest}T00:00:00Z`) - 30 * 86_400_000)
				.toISOString()
				.slice(0, 10);
			const expected = (period: string | null) => {
				const inside = rows.filter((row) => period === null || dayOf(row.updatedAt) > start);
				const bands = [0, 0, 0, 0];
				for (const row of inside) bands[bandOf(row.price)]!++;
				return { bands, low: inside.filter((row) => row.stock < 50).length };
			};
			// The rows this test made are inside the 30 days: the period's donut holds at least them.
			expect(expected(PERIOD).bands.map((n, i) => n >= [1, 2, 2, 1][i]!)).toEqual([
				true,
				true,
				true,
				true
			]);

			const openDashboard = async (period: string | null) => {
				await page.goto('/dashboard');
				await resetDashboardLayout(page);
				if (period) {
					await page
						.getByRole('radiogroup', { name: '期間（更新日）' })
						.getByText(period, { exact: true })
						.click();
					await expect(page.getByRole('radio', { name: period })).toBeChecked();
				}
			};
			const lowTile = page.getByRole('link', { name: /^在庫僅少/ });
			const lowValue = async () =>
				Number(((await lowTile.locator('.stat-value').textContent()) ?? '').replace(/[^\d]/g, ''));

			for (const mode of [CLIENT_MODE, SERVER_MODE]) {
				const server = mode === SERVER_MODE;
				await page.goto('/items');
				await chooseItemsMode(page, mode);
				for (const period of [null, PERIOD]) {
					const want = expected(period);
					for (const [i, label] of BAND_LABELS.entries()) {
						await openDashboard(period);
						// The donut and the tile show the expected numbers, whatever came before.
						await expect.poll(readBandCounts).toEqual(want.bands);
						await expect.poll(lowValue).toBe(want.low);
						const answer = server ? filteredListAnswer() : null;
						// The click event itself: the centre of a thin slice of a donut is in its hole.
						// The mark chooses the band; the band under the heading opens the list on it.
						const mark = page.locator(`${PRICE_MARKS}[aria-label^="${label}: "]`);
						await mark.dispatchEvent('click');
						await expect(mark).toHaveAttribute('aria-pressed', 'true');
						// The donut is not narrowed by its own choice: the mark still says the same number.
						expect(await readBandCounts()).toEqual(want.bands);
						await page.locator(OPEN_LIST).click();
						await expectListRows(want.bands[i]!, answer);
						if (period) {
							// Inside the 30 days the list is short: the rows of the band are there, the
							// boundary rows of the other bands are not.
							for (const price of prices) {
								const row = page.getByText(`E2E境界${price}`, { exact: true });
								if (bandOf(price) === i) await expect(row.first()).toBeVisible();
								else await expect(row).toHaveCount(0);
							}
						}
						await clearListState();
					}
					// The low-stock tile, with the period when there is one.
					await openDashboard(period);
					await expect.poll(lowValue).toBe(want.low);
					const answer = server ? filteredListAnswer() : null;
					await lowTile.click();
					await expectListRows(want.low, answer);
					await clearListState();
				}
			}
		} finally {
			await page.evaluate(async (all) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				for (const id of all) {
					await fetch(`/api/items/${id}`, {
						method: 'DELETE',
						headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
					});
				}
			}, ids);
			await clearListState();
		}
	});

	test('13k8. dashboard: a mark can be reached, chosen, cleared and opened in the list with the keyboard alone', async () => {
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		try {
			await page.goto('/items');
			await chooseItemsMode(page, CLIENT_MODE);
			await page.goto('/dashboard');
			await resetDashboardLayout(page);
			const marks = await readPriceMarks();
			expect(marks.length).toBeGreaterThan(1);
			// One Tab stop for the whole donut; the arrow keys move inside it.
			await expect(page.locator(`${PRICE_MARKS}[tabindex="0"]`)).toHaveCount(1);
			await page.locator(`${PRICE_MARKS}[tabindex="0"]`).focus();
			await page.keyboard.press('ArrowRight');
			await expect(page.locator(`${PRICE_MARKS}:focus`)).toHaveAttribute(
				'aria-label',
				new RegExp(`^${marks[1]!.label}: `)
			);
			// Enter chooses the focused mark: it is pressed, the focus stays on it, the band shows it.
			await page.keyboard.press('Enter');
			const focused = page.locator(`${PRICE_MARKS}:focus`);
			await expect(focused).toHaveAttribute('aria-pressed', 'true');
			await expect(focused).toHaveAttribute('aria-label', new RegExp(`^${marks[1]!.label}: `));
			const bar = page.locator(SELECTION_BAR);
			await expect(bar.locator('[data-selection-chip="priceBucket"]')).toHaveText(
				new RegExp(`価格帯: ${marks[1]!.label}`)
			);
			// Space on the same mark takes the choice off again; the band goes away.
			await page.keyboard.press('Space');
			await expect(focused).toHaveAttribute('aria-pressed', 'false');
			await expect(bar).toHaveCount(0);
			// Chosen again, the band's link is reached and followed with the keyboard: the list
			// holds as many rows as the mark says.
			await page.keyboard.press('Space');
			await expect(focused).toHaveAttribute('aria-pressed', 'true');
			await page.locator(OPEN_LIST).focus();
			await page.keyboard.press('Enter');
			await expectListRows(marks[1]!.count, null);
			await clearListState();

			// The band's own buttons with the keyboard: a chip takes its choice off and the focus
			// does not fall out of the page (it goes to the period control when the band is gone).
			await page.goto('/dashboard');
			await expect(page.locator(PRICE_MARKS).first()).toBeVisible();
			await page.locator(`${PRICE_MARKS}[tabindex="0"]`).focus();
			await page.keyboard.press('Enter');
			await page.locator(`${SELECTION_BAR} [data-selection-chip="priceBucket"]`).focus();
			await page.keyboard.press('Enter');
			await expect(page.locator(SELECTION_BAR)).toHaveCount(0);
			await expect(page.locator(`${PRICE_MARKS}[aria-pressed="true"]`)).toHaveCount(0);
			await expect(page.locator('input[name="dashboard-period"]:checked')).toBeFocused();
		} finally {
			await clearListState();
		}
	});

	// The dashboard reads at most 20,000 rows; when the server holds more, the page says so (the
	// list a mark opens shows every matching row). Narrowing by a period is NOT a cut. The server's
	// count is raised in the answer: the demo data never reaches the limit.
	test('13k9. dashboard: the row limit is told only when rows were left out (not by a period)', async () => {
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		const note =
			'先頭 20,000 件）の集計です。一覧は、サーバー方式（少しずつ読み込む）なら条件に合う全件に対して絞ります';
		const tile = page.getByRole('link', { name: /^在庫僅少/ });
		await page.goto('/dashboard');
		await expect(page.locator('.stat-value').first()).not.toHaveText('0');
		await expect(page.getByText(note)).toHaveCount(0);
		// A period leaves fewer rows, but nothing was left out of the read.
		const period = page.getByRole('radiogroup', { name: '期間（更新日）' });
		await period.getByText('直近30日', { exact: true }).click();
		await expect(period.getByRole('radio', { name: '直近30日' })).toBeChecked();
		await expect(page.getByText(note)).toHaveCount(0);
		await expect(tile).not.toHaveAttribute('title', new RegExp(note));

		const patch = async (route: Route) => {
			const request = route.request();
			const body = request.postDataJSON() as { pagination?: { limit?: number } } | null;
			if (request.method() !== 'POST' || body?.pagination?.limit !== 20_000) {
				return route.fallback();
			}
			const response = await route.fetch();
			const json = (await response.json()) as { totalCount: number };
			await route.fulfill({ response, json: { ...json, totalCount: 20_005 } });
		};
		await page.route('**/api/items/list', patch);
		try {
			await page.reload();
			await expect(page.getByText(note).first()).toBeVisible();
			// The list shows every matching row only in the server mode: the page must not promise it for all.
			await expect(page.getByText('一覧は条件に合う全件を表示します')).toHaveCount(0);
			// The tile's tooltip says it too, and so does the link that opens the list for a chosen
			// mark (#882 C2: the mark chooses, the band's link opens).
			await expect(tile).toHaveAttribute('title', new RegExp(note));
			await page.locator(PRICE_MARKS).first().dispatchEvent('click');
			await expect(page.locator(OPEN_LIST)).toHaveAttribute('title', new RegExp(note));
		} finally {
			await page.unroute('**/api/items/list', patch);
		}
		await page.reload();
		await expect(page.locator('.stat-value').first()).not.toHaveText('0');
		await expect(page.getByText(note)).toHaveCount(0);
	});

	// #1325: the client-mode list reads at most 20,000 rows and must say so. The server's count is
	// raised in the answer: the demo data never reaches the limit.
	test('13k9b. items: a list cut at the row limit says so', async () => {
		const patch = async (route: Route) => {
			const request = route.request();
			const body = request.postDataJSON() as { pagination?: { limit?: number } } | null;
			if (request.method() !== 'POST' || body?.pagination?.limit !== 20_000) {
				return route.fallback();
			}
			const response = await route.fetch();
			const json = (await response.json()) as { totalCount: number };
			await route.fulfill({ response, json: { ...json, totalCount: 20_005 } });
		};
		await page.route('**/api/items/list', patch);
		try {
			await page.goto('/items');
			await chooseItemsMode(page, { trigger: '表示', item: '全件を読み込む（グループ化できる）' });
			const notice = page.getByRole('status').filter({ hasText: '全 20,005 件のうち先頭' });
			await expect(notice).toBeVisible();
			await expect(notice).toContainText('検索・絞り込み・並べ替え・グループの集計も');
			await page.getByRole('button', { name: '少しずつ読み込む方式に切り替える' }).click();
			await expectItemsMode(
				page,
				{ trigger: '表示', item: '少しずつ読み込む（大量データ向け）' },
				true
			);
			await chooseItemsMode(page, { trigger: '表示', item: '全件を読み込む（グループ化できる）' });
			await expect(notice).toBeVisible();
		} finally {
			await page.unroute('**/api/items/list', patch);
		}
	});

	// #1324: the report prints totals, so it reads every row, page by page. A page is 20,000 rows:
	// the answers are stand-ins that give 3 of 7 rows at the asked offset, so no large data is made.
	test('13k9c. items: the report adds up every page, and draws nothing from a part of them', async () => {
		test.skip(!HAS_REPORT, 'needs @banto/report');
		const itemsList = (url: URL) => url.pathname === '/api/items/list';
		const rows = Array.from({ length: 7 }, (_, i) => ({
			id: i + 1,
			name: `帳票 ${i + 1}`,
			price: 100,
			stock: 101 + i,
			updatedAt: '2026-01-01T00:00:00Z',
			version: 1
		}));
		let mode: 'ok' | 'fail' | 'moving' | 'hold' = 'ok';
		let offsets: number[] = [];
		let release = () => {};
		const held = new Promise<void>((resolve) => (release = resolve));
		const answer = async (route: Route) => {
			const body = route.request().postDataJSON() as { pagination: { offset: number } };
			const { offset } = body.pagination;
			offsets.push(offset);
			if (mode === 'fail' && offset > 0) {
				return route.fulfill({
					status: 500,
					contentType: 'application/json',
					body: JSON.stringify({ kind: 'storage', message: 'internal error (id: 5e6f7a8b)' })
				});
			}
			// `moving`: a row before the boundary is gone each time the next page is asked for.
			const from = mode === 'moving' && offset > 0 ? offset + 1 : offset;
			let answered = rows.slice(from, from + 3);
			if (mode === 'hold') {
				// The first request only: its answer is old (stock 1) when it arrives.
				mode = 'ok';
				answered = answered.map((row) => ({ ...row, stock: 1 }));
				await held;
			}
			await route.fulfill({ json: { rows: answered, totalCount: rows.length } });
		};
		const events = (url: URL) => url.pathname === '/api/events';
		let signal = () => {};
		const signalled = new Promise<void>((resolve) => (signal = resolve));
		const unauthorized = async (route: Route) => {
			await signalled;
			await route.fulfill({
				status: 401,
				contentType: 'application/json',
				body: JSON.stringify({ kind: 'unauthorized', message: 'unauthorized' })
			});
		};
		let restoreChecks: (() => Promise<void>) | undefined;
		const report = page.locator('.report-body');
		const reload = page.getByRole('button', { name: '再読み込み', exact: true });
		// 101 + … + 107
		const totals = '商品総数は 7件、在庫合計は 728個';
		let createdId: number | undefined;
		await page.route(itemsList, answer);
		try {
			await page.goto('/items/report');
			await expect(report).toContainText(totals);
			await expect(report).not.toContainText('注意');
			expect(offsets).toEqual([0, 2, 4]);
			await page.emulateMedia({ media: 'print' });
			await expect(page.getByText(totals)).toBeVisible();
			await page.emulateMedia({ media: null });

			// The second page fails: no report of the first page's rows.
			mode = 'fail';
			await page.reload();
			await expect(loadFailed()).toContainText('(ID: 5e6f7a8b)');
			await expect(report).toHaveCount(0);

			// The data moves during both reads: no report; a reload reads it again.
			mode = 'moving';
			offsets = [];
			await reload.click();
			await expect(
				page.getByRole('alert').filter({ hasText: '読み込みの間にデータが変わったため' })
			).toBeVisible();
			await expect(report).toHaveCount(0);
			expect(offsets).toEqual([0, 2, 0, 2]);
			mode = 'ok';
			await reload.click();
			await expect(report).toContainText(totals);

			// A change takes the drawn report away (its numbers are known to be old), until
			// the new read is in. A change while a read is in flight: the newer read is drawn, and the replaced one
			// asks for no further page.
			mode = 'hold';
			offsets = [];
			createdId = (await itemsApi('POST', '/api/items', {
				name: 'E2E帳票の通知',
				price: 1,
				stock: 1
			}))!.id;
			await expect.poll(() => offsets).toEqual([0]);
			await expect(report).toHaveCount(0);
			await expect(page.getByRole('button', { name: '印刷', exact: true })).toHaveCount(0);
			await itemsApi('DELETE', `/api/items/${createdId}`);
			createdId = undefined;
			await expect.poll(() => offsets).toEqual([0, 0, 2, 4]);
			const late = page.waitForResponse((response) => itemsList(new URL(response.url())));
			release();
			await late;
			await page.waitForTimeout(500);
			await expect(report).toContainText(totals);
			expect(offsets).toEqual([0, 0, 2, 4]);

			// A session check that fails for a moment (the event stream answers 401, then the
			// check a 500) leaves the report as it is.
			await page.route(events, unauthorized);
			await page.reload();
			await expect(report).toContainText(totals);
			offsets = [];
			restoreChecks = await failSessionChecks(page);
			const failedCheck = page.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === '/api/auth/identity' && response.status() === 500
			);
			signal();
			await (await failedCheck).finished();
			await page.waitForTimeout(500);
			await expect(report).toContainText(totals);
			expect(offsets).toEqual([]);
		} finally {
			release();
			signal();
			await restoreChecks?.();
			await page.unroute(events, unauthorized);
			await page.emulateMedia({ media: null });
			await page.unroute(itemsList, answer);
			if (createdId !== undefined) await itemsApi('DELETE', `/api/items/${createdId}`);
		}
	});

	// The popped-out window (Tauri `WebviewWindow`, here its route in a plain tab) has no
	// drill-down: the donut is an image, nothing in it takes the focus.
	test('13k10. dashboard: the panel route has no selectable marks and nothing takes the focus', async () => {
		// `/panel/[id]` goes with the dock (removeDock).
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		// Both widgets whose marks choose on the dashboard (#882 C2) are plain images here.
		for (const [id, name] of [
			['priceBuckets', '価格帯分布のドーナツグラフ'],
			['categoryStock', 'カテゴリ別在庫の横棒グラフ']
		] as const) {
			await page.goto(`/panel/${id}`);
			const chart = page.getByRole('img', { name });
			await expect(chart).toBeVisible();
			await expect(
				chart.locator('[role="button"], [data-mark-index], [tabindex], [aria-pressed]')
			).toHaveCount(0);
			await expect(page.locator(SELECTION_BAR)).toHaveCount(0);
			// Tabbing through the document never stops inside the chart.
			for (let i = 0; i < 6; i++) {
				await page.keyboard.press('Tab');
				expect(
					await page.evaluate(() => document.activeElement?.closest('svg, [role="img"]') !== null)
				).toBe(false);
			}
		}
	});

	// #882 C2 (crossfilter-drilldown-design §6.3・§7.3): a mark chooses one value of its dimension;
	// the KPI strip and the other widgets are narrowed by it (the choosing widget keeps all its
	// marks), the band under the heading shows the choices and takes them off, nothing is read
	// again and nothing is saved.
	test('13k11. dashboard: marks cross-filter the page; the band clears one choice or all', async () => {
		test.skip(!HAS_CHARTS || !HAS_DOCK, 'needs @banto/charts and @banto/dock-svelte');
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		const count = page.locator('.stat-value').first();
		const number = async () => Number(((await count.textContent()) ?? '').replace(/[^\d]/g, ''));
		await expect(count).not.toHaveText('0');
		const allCount = await number();
		const allBands = await readBandCounts();
		expect(allBands.reduce((a, b) => a + b, 0)).toBe(allCount);
		const bar = page.locator(SELECTION_BAR);
		await expect(bar).toHaveCount(0);
		const categoryMarks = page.locator(CATEGORY_MARKS);
		const categoryCount = await categoryMarks.count();
		expect(categoryCount).toBeGreaterThan(1);
		// Nothing chosen: the marks are toggles that are off, none is faded.
		await expect(page.locator(`${CATEGORY_MARKS}[aria-pressed="false"]`)).toHaveCount(
			categoryCount
		);
		await expect(page.locator(`${CATEGORY_MARKS}.dimmed`)).toHaveCount(0);
		const monthly = page.getByRole('img', { name: '月別更新件数の面グラフ' });
		const monthlyBefore = await monthly.innerHTML();

		const counter = countItemsReads();
		// What is written to the saved settings meanwhile (the reset above saves the arrangement a
		// moment later): none of it may hold a choice.
		const writes: string[] = [];
		const onRequest = (request: Request) => {
			if (
				request.method() !== 'GET' &&
				new URL(request.url()).pathname.startsWith('/api/ui-settings/')
			)
				writes.push(request.postData() ?? '');
		};
		page.on('request', onRequest);
		try {
			// Choose the first category bar.
			const first = categoryMarks.first();
			const category = /^(.+): /.exec((await first.getAttribute('aria-label')) ?? '')?.[1];
			expect(category).toBeTruthy();
			await first.click();
			await expect(first).toHaveAttribute('aria-pressed', 'true');
			await expect(bar).toBeVisible();
			await expect(bar.locator('[data-selection-chip="category"]')).toHaveText(
				new RegExp(`カテゴリ: ${category}`)
			);
			// Its own chart keeps every bar (the others step back); the rest is narrowed.
			await expect(categoryMarks).toHaveCount(categoryCount);
			await expect(page.locator(`${CATEGORY_MARKS}.dimmed`)).toHaveCount(categoryCount - 1);
			await expect.poll(number).toBeLessThan(allCount);
			const inCategory = await number();
			expect(inCategory).toBeGreaterThan(0);
			// The donut counts the category's rows only: its bands add up to the KPI.
			await expect
				.poll(async () => (await readBandCounts()).reduce((a, b) => a + b, 0))
				.toBe(inCategory);
			await expect.poll(() => monthly.innerHTML()).not.toBe(monthlyBefore);
			// The low-stock tile's link carries the period only: while something is chosen the tile
			// says so in words that are seen (and so are part of the link's name).
			const lowTile = page.getByRole('link', { name: /^在庫僅少/ });
			await expect(lowTile.locator('[data-stat-note]')).toHaveText(
				'一覧は全カテゴリ・全価格帯の在庫僅少を開きます（期間のみ引き継ぎます）'
			);
			await expect(lowTile).toHaveAccessibleName(/期間のみ引き継ぎます/);
			// The list cannot narrow by a category: no link to it for this choice.
			await expect(page.locator(OPEN_LIST)).toHaveCount(0);

			// Choose a price band as well (the first slice the narrowed donut has).
			const bandsInCategory = await readPriceMarks();
			const band = bandsInCategory[0]!;
			await page.locator(`${PRICE_MARKS}[aria-label^="${band.label}: "]`).dispatchEvent('click');
			await expect(bar.locator('[data-selection-chip="priceBucket"]')).toHaveText(
				new RegExp(`価格帯: ${band.label}`)
			);
			// Both choices: the KPI is the chosen slice (the donut still shows its siblings).
			await expect.poll(number).toBe(band.count);
			expect(await readPriceMarks()).toEqual(bandsInCategory);
			await expect(page.locator(OPEN_LIST)).toHaveCount(0);

			// Take the category off with its chip: the band stays, the focus stays inside it.
			await bar.locator('[data-selection-chip="category"]').click();
			await expect(bar.locator('[data-selection-chip="category"]')).toHaveCount(0);
			await expect(bar.locator('[data-selection-clear-all]')).toBeFocused();
			await expect(page.locator(`${CATEGORY_MARKS}[aria-pressed="true"]`)).toHaveCount(0);
			const bandAll = allBands[BAND_LABELS.indexOf(band.label)]!;
			await expect.poll(number).toBe(bandAll);
			// Only a price band is chosen now: the list link is offered.
			await expect(page.locator(OPEN_LIST)).toBeVisible();

			// Choosing another bar of the same chart replaces the choice (one value per dimension).
			await categoryMarks.first().click();
			await categoryMarks.nth(1).click();
			await expect(page.locator(`${CATEGORY_MARKS}[aria-pressed="true"]`)).toHaveCount(1);
			await expect(bar.locator('[data-selection-chip]')).toHaveCount(2);

			// Clear all: the band goes away and everything is as at the start.
			await bar.locator('[data-selection-clear-all]').click();
			await expect(bar).toHaveCount(0);
			await expect(lowTile.locator('[data-stat-note]')).toHaveCount(0);
			await expect.poll(number).toBe(allCount);
			await expect.poll(readBandCounts).toEqual(allBands);
			await expect(page.locator(`${CATEGORY_MARKS}[aria-pressed="true"]`)).toHaveCount(0);
			await expect(page.locator(`${PRICE_MARKS}[aria-pressed="true"]`)).toHaveCount(0);
			await expect.poll(() => monthly.innerHTML()).toBe(monthlyBefore);

			// The period stacks on a choice, and a choice stays when the period changes.
			await categoryMarks.first().click();
			await expect.poll(number).toBe(inCategory);
			const period = page.getByRole('radiogroup', { name: '期間（更新日）' });
			await period.getByText('直近12か月', { exact: true }).click();
			await expect.poll(number).toBeLessThan(inCategory);
			await expect(bar.locator('[data-selection-chip="category"]')).toBeVisible();

			// Choosing read nothing and saved nothing.
			await page.waitForTimeout(500);
			expect(counter.reads).toHaveLength(0);
			for (const written of writes) {
				expect(written).not.toMatch(/selection|"category"|"priceBucket"/);
				expect(written).not.toContain(category!);
			}
		} finally {
			counter.stop();
			page.off('request', onRequest);
		}
		// Not saved: a reload starts with nothing chosen.
		await page.reload();
		await expect(count).not.toHaveText('0');
		await expect.poll(number).toBe(allCount);
		await expect(bar).toHaveCount(0);
	});

	// Runs in every copy: with nothing chosen there is no band, and in a copy without the charts
	// (scripts/scaffold.mjs `removeCharts`) nothing can choose - the page is the KPI strip and the
	// list, drawn from the period's rows as before.
	test('13k12. dashboard: no selection band while nothing is chosen (and nothing chooses without the charts)', async () => {
		await page.goto('/dashboard');
		await expect(page.locator('.stat-value').first()).not.toHaveText('0');
		await expect(page.locator(SELECTION_BAR)).toHaveCount(0);
		if (!HAS_CHARTS) {
			await expect(page.locator('g.mark[role="button"], [aria-pressed]')).toHaveCount(0);
			// The list widget still shows rows of the one read.
			await expect(page.getByRole('row').nth(1)).toBeVisible();
			// The period still narrows the strip.
			const count = page.locator('.stat-value').first();
			const before = await count.textContent();
			await page
				.getByRole('radiogroup', { name: '期間（更新日）' })
				.getByText('直近30日', { exact: true })
				.click();
			await expect(count).not.toHaveText(before ?? '');
			await expect(page.locator(SELECTION_BAR)).toHaveCount(0);
		}
	});

	// Issue #432 PR-10 (shared-primitives-upstream-plan §3.5・D9): the dashboard
	// メモ pane keeps unapplied input across the dock's structure changes (the
	// draft is owned by the page, the pane is re-created), a close settles it
	// (apply / discard / cancel), and leaving the page asks. The apply is held
	// open by routing the memo's ui-settings PUT, so input typed while it is in
	// flight must keep the pane open and dirty after v1 is saved.
	test('13l. dashboard memo: unapplied input survives dock / undock / tabs; close settles it; leaving asks', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		test.setTimeout(90_000);
		const dialogs = trackDialogs(page);
		const mainNav = page.getByRole('navigation', { name: '主要ナビゲーション' });
		const memoWindow = page.getByRole('dialog', { name: 'メモ' });
		const memoInput = page.getByRole('textbox', { name: 'メモの本文' });
		const workspace = page.locator('.dock-wrapper');
		const unsaved = workspace.getByText('未保存の変更があります');
		const settleDialog = page.getByRole('dialog', { name: '保存していないメモ' });

		/** Press at `from`, cross the dock's drag threshold, release at `to`. */
		async function drag(
			from: { x: number; y: number },
			to: { x: number; y: number }
		): Promise<void> {
			await page.mouse.move(from.x, from.y);
			await page.mouse.down();
			await page.mouse.move(from.x + 12, from.y + 12, { steps: 3 });
			await page.mouse.move(to.x, to.y, { steps: 12 });
			await page.mouse.up();
		}
		async function centerOf(locator: Locator): Promise<{ x: number; y: number }> {
			const box = await locator.boundingBox();
			if (!box) throw new Error('not visible');
			return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
		}

		const memoPath = '/api/ui-settings/dashboard.memo';
		let releasePut: () => void = () => {};
		const putHeld = new Promise<void>((resolve) => (releasePut = resolve));
		const putBodies: string[] = [];
		const holdPut = async (route: Route) => {
			if (route.request().method() !== 'PUT') return route.continue();
			putBodies.push(route.request().postData() ?? '');
			await putHeld;
			await route.continue();
		};

		try {
			await page.setViewportSize(DOCK_VIEWPORT);
			await page.goto('/dashboard');
			await resetDashboardLayout(page);
			await page.locator('.dock-wrapper').scrollIntoViewIfNeeded();
			await floatDashboardMemo(page);
			await expect(unsaved).toHaveCount(0);

			// Repeats share the same server and account. The previous run saved
			// its first draft, so entering that same text would leave the memo clean.
			const firstDraft = `unsaved-${Date.now()}`;
			await memoInput.fill(firstDraft);
			await expect(unsaved).toBeVisible();

			// dock: the floating title bar onto the centre button of the 月別更新件数 pane's cross
			// guide (#694 PR-2: drawn at the centre of the pane).
			const titlebar = memoWindow.locator('.titlebar');
			const barBox = await titlebar.boundingBox();
			if (!barBox) throw new Error('no title bar');
			await drag(
				{ x: barBox.x + 30, y: barBox.y + barBox.height / 2 },
				await centerOf(page.locator('[data-dock-drop-id="monthly"]'))
			);
			await expect(memoWindow).toHaveCount(0);
			const memoTab = page.getByRole('tab', { name: 'メモ' });
			await expect(memoTab).toBeVisible();
			await expect(memoInput).toHaveValue(firstDraft);
			await expect(unsaved).toBeVisible();

			// tab switch away and back (the pane is re-created both times).
			await page.getByRole('tab', { name: '月別更新件数' }).click();
			await expect(memoInput).toHaveCount(0);
			await memoTab.click();
			await expect(memoInput).toHaveValue(firstDraft);

			// undock: the tab onto another floating window (= free floating space,
			// the docked tree fills the host). The window opens at the top left, over
			// the tab strip, so it is first moved down with the keyboard move mode
			// (geometry only - a pointer drag over a docked pane could land on its cross guide).
			await toggleDashboardPanel(page, 'トレンド');
			const trendWindow = page.getByRole('dialog', { name: 'トレンド' });
			await expect(trendWindow).toBeVisible();
			// The mode buttons are visually hidden until focused (#433-b).
			await trendWindow.getByRole('button', { name: /^トレンドをキーボードで移動/ }).focus();
			await page.keyboard.press('Enter');
			await page.keyboard.press('Shift+ArrowDown', { delay: 20 });
			await page.keyboard.press('Shift+ArrowDown', { delay: 20 });
			await page.keyboard.press('Shift+ArrowDown', { delay: 20 });
			await page.keyboard.press('Enter');
			await memoTab.click({ trial: true }); // the tab is not covered any more
			await drag(
				await centerOf(memoTab),
				await centerOf(trendWindow.getByRole('region', { name: 'トレンド', exact: true }))
			);
			await expect(memoWindow).toBeVisible();
			await expect(memoTab).toHaveCount(0);
			await expect(memoInput).toHaveValue(firstDraft);
			await expect(unsaved).toBeVisible();
			// A pane with nothing unapplied closes without a question (the View
			// menu's checkbox goes through the same lifecycle as ✕).
			await toggleDashboardPanel(page, 'トレンド');
			await expect(trendWindow).toHaveCount(0);
			await expect(settleDialog).toHaveCount(0);

			// close -> apply, typing while the save is in flight: v1 is saved, the
			// pane stays open with the later input still unapplied.
			await page.route(`**${memoPath}`, holdPut);
			await memoWindow.getByRole('button', { name: 'メモを閉じる' }).click();
			await expect(settleDialog).toBeVisible();
			await settleDialog.getByRole('button', { name: '保存して閉じる' }).click();
			await expect(settleDialog).toHaveCount(0);
			await expect.poll(() => putBodies.length).toBe(1);
			await memoInput.fill('unsaved v2');
			const saved = page.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === memoPath && response.request().method() === 'PUT'
			);
			releasePut();
			expect((await saved).ok()).toBe(true);
			expect((JSON.parse(putBodies[0]!) as { value: string }).value).toBe(firstDraft);
			await expect(
				workspace.getByText('保存中に入力した内容は、まだ保存されていません。')
			).toBeVisible();
			await expect(memoWindow).toBeVisible();
			await expect(memoInput).toHaveValue('unsaved v2');
			await expect(unsaved).toBeVisible();
			await page.unroute(`**${memoPath}`, holdPut);

			// close -> discard: closes, and the reopened memo shows what was saved. (Reopened, it is
			// docked again: a pane floated from the default arrangement goes back to its place there.)
			await memoWindow.getByRole('button', { name: 'メモを閉じる' }).click();
			await settleDialog.getByRole('button', { name: '破棄して閉じる' }).click();
			await expect(memoWindow).toHaveCount(0);
			await expect(memoInput).toHaveCount(0);
			const viewMenu = await dashboardViewMenu(page).open();
			const memoCheckbox = viewMenu.getByRole('menuitemcheckbox', { name: 'メモ', exact: true });
			await expect(memoCheckbox).toHaveAttribute('aria-checked', 'false');
			await memoCheckbox.click();
			await expect(memoCheckbox).toHaveAttribute('aria-checked', 'true');
			await page.keyboard.press('Escape');
			await expect(memoInput).toBeVisible();
			await expect(memoInput).toHaveValue(firstDraft);
			await expect(unsaved).toHaveCount(0);
			expect(putBodies).toHaveLength(1);

			// Hiding the dirty memo from the View menu asks too. The checkbox keeps
			// its menu open, so asking closes it first: the question is the only
			// layer (no menu over the scrim) and holds focus; Esc cancels it and
			// focus goes back to the menu's button.
			await memoInput.fill('menu check');
			const memoItem = (await dashboardViewMenu(page).open()).getByRole('menuitemcheckbox', {
				name: 'メモ',
				exact: true
			});
			await memoItem.click();
			await expect(settleDialog).toBeVisible();
			await expect(page.getByRole('menu', { name: '表示' })).toHaveCount(0);
			await expect(settleDialog.locator(':focus')).toHaveCount(1);
			await page.keyboard.press('Escape');
			await expect(settleDialog).toHaveCount(0);
			await expect(
				page.getByRole('main').getByRole('button', { name: '表示', exact: true })
			).toBeFocused();
			await expect(memoInput).toBeVisible();
			await expect(memoInput).toHaveValue('menu check');

			// Leaving with unapplied input asks (the router guard): stay, then leave.
			await memoInput.fill('leave check');
			dialogs.answer(false);
			await mainNav.getByRole('link', { name: '商品' }).click();
			await expect.poll(() => dialogs.messages).toEqual([LEAVE_PROMPT]);
			await expect(page).toHaveURL(/\/dashboard$/);
			await expect(memoInput).toHaveValue('leave check');
			dialogs.answer(true);
			await mainNav.getByRole('link', { name: '商品' }).click();
			await expect(page).toHaveURL(/\/items$/);
			expect(dialogs.messages).toHaveLength(2);
		} finally {
			dialogs.stop();
			await page.unroute(`**${memoPath}`, holdPut);
			releasePut();
			await page.setViewportSize(SUITE_VIEWPORT);
		}
	});

	// #694 PR-3: the pin on a docked pane's header auto-hides it to the band on
	// its side; the band tab slides it out over the docked tree, Esc slides it
	// back (the focus returns to the tab), and its pin puts it back in its place.
	test('13l2. dashboard dock: unpin to the edge band, slide out, Esc, pin back', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		const wrapper = page.locator('.dock-wrapper');
		await wrapper.scrollIntoViewIfNeeded();
		// The right-hand pane of the default arrangement's first row (#716 W2): its band is the right one.
		const pane = wrapper.locator('[data-dock-drop-id="categoryStock"]');
		await expect(pane).toBeVisible();

		await wrapper.getByRole('button', { name: 'カテゴリ別在庫を自動で隠す（ピンを外す）' }).click();
		await expect(pane).toHaveCount(0);
		const band = wrapper.getByRole('group', { name: '右に自動で隠したパネル' });
		const tab = band.getByRole('button', { name: 'カテゴリ別在庫', exact: true });
		await expect(tab).toBeVisible();
		await expect(tab).toBeFocused();

		await tab.click();
		const flyout = wrapper.locator('[data-dock-flyout="categoryStock"]');
		await expect(flyout).toBeVisible();
		await expect(tab).toHaveAttribute('aria-expanded', 'true');

		await page.keyboard.press('Escape');
		await expect(flyout).toHaveCount(0);
		await expect(tab).toBeFocused();

		await tab.click();
		await expect(flyout).toBeVisible();
		await flyout
			.getByRole('button', { name: 'カテゴリ別在庫を元の場所に固定（ピンを留める）' })
			.click();
		await expect(pane).toBeVisible();
		await expect(band).toHaveCount(0);

		await resetDashboardLayout(page);
	});

	// A reload does not run the page's cleanup: the change still waiting for the 500ms debounce is
	// sent on `pagehide`. The provider's copy wins over the local one, so it has to have arrived.
	test('13l2b. dashboard dock: a change reloaded right away is still there', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		await page.goto('/dashboard');
		const path = '/api/ui-settings/dashboard.widgets';
		const answered = (method: string) =>
			page.waitForResponse(
				(response) =>
					response.request().method() === method && new URL(response.url()).pathname === path
			);
		// Nothing saved to start from (the reset's deletion is debounced too).
		const removed = answered('DELETE');
		await resetDashboardLayout(page);
		await removed;

		await floatDashboardMemo(page);
		const read = answered('GET');
		await page.reload();
		expect(((await (await read).json()) as { value: string | null }).value).not.toBeNull();
		await expect(page.getByRole('dialog', { name: 'メモ' })).toBeVisible();

		await resetDashboardLayout(page);
	});

	// #694 PR-3b: a real `@banto/ui` Modal opened from inside a slid-out pane. The memo's close
	// prompt (a Modal in the top layer, outside the flyout's DOM) is the one a pane opens. Its
	// inside is not "outside" for the flyout's outside-click / focusout / Esc, so the flyout stays,
	// Esc closes only the Modal, and the focus goes back into the flyout.
	test('13l3. dashboard dock: a Modal opened from a slid-out pane keeps the flyout; Esc closes only the Modal', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		const settleDialog = page.getByRole('dialog', { name: '保存していないメモ' });
		const memoInput = page.getByRole('textbox', { name: 'メモの本文' });
		const wrapper = page.locator('.dock-wrapper');
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		await wrapper.scrollIntoViewIfNeeded();

		await wrapper.getByRole('button', { name: 'メモを自動で隠す（ピンを外す）' }).click();
		const band = wrapper.locator('[aria-label$="に自動で隠したパネル"]');
		const tab = band.getByRole('button', { name: 'メモ', exact: true });
		await expect(tab).toBeVisible();
		await tab.click();
		const flyout = wrapper.locator('[data-dock-flyout="memo"]');
		await expect(flyout).toBeVisible();

		// An unapplied input makes the close button ask. A click before hydration does nothing,
		// so the open is retried.
		await memoInput.fill('flyout draft');
		const closeButton = flyout.getByRole('button', { name: 'メモを閉じる' });
		await expect(async () => {
			await closeButton.click();
			await expect(settleDialog).toBeVisible({ timeout: 1000 });
		}).toPass();
		await expect(flyout).toBeVisible();

		// Clicks and Tab inside the Modal: the flyout stays, the focus stays in the Modal.
		await settleDialog.getByText('メモに保存していない入力があります').click();
		await expect(flyout).toBeVisible();
		await page.keyboard.press('Tab');
		await expect(settleDialog.locator(':focus')).toHaveCount(1);
		await expect(flyout).toBeVisible();

		// Esc closes the Modal only (the cancel answer), the flyout is still open and holds the focus.
		await page.keyboard.press('Escape');
		await expect(settleDialog).toHaveCount(0);
		await expect(flyout).toBeVisible();
		await expect(flyout.locator(':focus')).toHaveCount(1);
		await expect(memoInput).toHaveValue('flyout draft');

		// The Modal again, closed by its cancel button this time: the flyout is untouched.
		await closeButton.click();
		await expect(settleDialog).toBeVisible();
		await settleDialog.getByRole('button', { name: 'キャンセル' }).click();
		await expect(settleDialog).toHaveCount(0);
		await expect(flyout).toBeVisible();
		await expect(flyout.locator(':focus')).toHaveCount(1);

		// The second Esc is the flyout's own: it slides back and the focus returns to the tab.
		await page.keyboard.press('Escape');
		await expect(flyout).toHaveCount(0);
		await expect(tab).toBeFocused();

		// Put the memo back in its place, with the draft cleared.
		await tab.click();
		await expect(flyout).toBeVisible();
		await flyout.getByRole('button', { name: 'メモを元の場所に固定（ピンを留める）' }).click();
		await expect(band).toHaveCount(0);
		await expect(memoInput).toHaveValue('flyout draft');
		await memoInput.fill('');
		await resetDashboardLayout(page);
	});

	// #694 PR-3b: the same Modal over a FLOATING window - clicking in it, and closing it, does not
	// move or close the window, and the focus comes back into the window.
	test('13l4. dashboard dock: a Modal opened from a floating window leaves the window as it was', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		const settleDialog = page.getByRole('dialog', { name: '保存していないメモ' });
		const memoWindow = page.getByRole('dialog', { name: 'メモ', exact: true });
		const memoInput = page.getByRole('textbox', { name: 'メモの本文' });
		const host = page.locator('.dock-wrapper [data-dock-host]');
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		await page.locator('.dock-wrapper').scrollIntoViewIfNeeded();
		await floatDashboardMemo(page);

		// The window's place inside the dock host (the page itself may scroll under a Modal's lock).
		const placeInHost = async () => {
			const [box, hostBox] = [await memoWindow.boundingBox(), await host.boundingBox()];
			if (!box || !hostBox) throw new Error('not visible');
			return { x: box.x - hostBox.x, y: box.y - hostBox.y, width: box.width, height: box.height };
		};
		await memoInput.fill('window draft');
		const before = await placeInHost();
		const closeButton = memoWindow.getByRole('button', { name: 'メモを閉じる' });
		await expect(async () => {
			await closeButton.click();
			await expect(settleDialog).toBeVisible({ timeout: 1000 });
		}).toPass();

		await settleDialog.getByText('メモに保存していない入力があります').click();
		await settleDialog.getByRole('heading', { name: '保存していないメモ' }).click();
		await expect(memoWindow).toBeVisible();

		await page.keyboard.press('Escape');
		await expect(settleDialog).toHaveCount(0);
		await expect(memoWindow).toBeVisible();
		await expect(memoWindow.locator(':focus')).toHaveCount(1);
		expect(await placeInHost()).toEqual(before);
		await expect(memoWindow).toHaveClass(/frontmost/);
		await expect(memoInput).toHaveValue('window draft');

		// Cancel button path; then the window is still in front (a click lands on its textarea).
		await closeButton.click();
		await expect(settleDialog).toBeVisible();
		await settleDialog.getByRole('button', { name: 'キャンセル' }).click();
		await expect(settleDialog).toHaveCount(0);
		await expect(memoWindow.locator(':focus')).toHaveCount(1);
		expect(await placeInHost()).toEqual(before);
		await memoInput.click();
		await expect(memoInput).toBeFocused();

		// Leave clean: discard and close, then put the layout back.
		await closeButton.click();
		await settleDialog.getByRole('button', { name: '破棄して閉じる' }).click();
		await expect(memoWindow).toHaveCount(0);
		await resetDashboardLayout(page);
	});

	// Issue #435 PR-11: Ctrl+S in the memo is the pane's save button as a
	// command of the app's shortcut dispatcher - taken inside the textarea, the
	// same serialized save. With nothing to save (or a held key) it is still
	// kept from the browser's "save page"; an IME composition is left alone.
	// Ctrl+K is taken in the textarea too, but not while another modal (the
	// memo's close prompt) is on screen.
	test('13m. dashboard memo: Ctrl+S saves from the textarea; Ctrl+K does not open over the close prompt', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		const memoWindow = page.getByRole('dialog', { name: 'メモ' });
		const memoInput = page.getByRole('textbox', { name: 'メモの本文' });
		const workspace = page.locator('.dock-wrapper');
		const unsaved = workspace.getByText('未保存の変更があります');
		const settleDialog = page.getByRole('dialog', { name: '保存していないメモ' });
		const palette = page.getByRole('dialog', { name: 'コマンドパレット' });
		const memoPath = '/api/ui-settings/dashboard.memo';
		const putBodies: string[] = [];
		const recordPut = async (route: Route) => {
			if (route.request().method() === 'PUT') putBodies.push(route.request().postData() ?? '');
			await route.continue();
		};

		/** Dispatch a synthetic Ctrl+S keydown at the focused element; was it consumed? */
		const ctrlS = (init: { isComposing?: boolean; repeat?: boolean }) =>
			page.evaluate((extra) => {
				const event = new KeyboardEvent('keydown', {
					key: 's',
					code: 'KeyS',
					ctrlKey: true,
					bubbles: true,
					cancelable: true,
					...extra
				});
				(document.activeElement ?? document.body).dispatchEvent(event);
				return event.defaultPrevented;
			}, init);

		try {
			await page.route(`**${memoPath}`, recordPut);
			await page.goto('/dashboard');
			await resetDashboardLayout(page);
			await page.locator('.dock-wrapper').scrollIntoViewIfNeeded();
			await floatDashboardMemo(page);
			await memoInput.fill('saved with ctrl+s');
			await expect(unsaved).toBeVisible();

			// Composing: not taken, nothing saved.
			await memoInput.focus();
			expect(await ctrlS({ isComposing: true })).toBe(false);
			await expect(unsaved).toBeVisible();
			expect(putBodies).toHaveLength(0);

			// Ctrl+S in the textarea saves; the unsaved notice goes away.
			const saved = page.waitForResponse(
				(response) =>
					new URL(response.url()).pathname === memoPath && response.request().method() === 'PUT'
			);
			await memoInput.press('Control+S');
			expect((await saved).ok()).toBe(true);
			await expect(unsaved).toHaveCount(0);
			expect(putBodies).toHaveLength(1);
			expect((JSON.parse(putBodies[0]!) as { value: string }).value).toBe('saved with ctrl+s');

			// Nothing to save, and a held key: consumed, nothing sent.
			expect(await ctrlS({})).toBe(true);
			expect(await ctrlS({ repeat: true })).toBe(true);
			await expect(unsaved).toHaveCount(0);
			expect(putBodies).toHaveLength(1);

			// Ctrl+K from the textarea opens and closes the palette (a copy can keep the dock without it).
			if (HAS_PALETTE) {
				await memoInput.focus();
				await page.keyboard.press('Control+K');
				await expect(palette).toBeVisible();
				await page.keyboard.press('Control+K');
				await expect(palette).toHaveCount(0);
			}

			// Another modal on screen (the close prompt): Ctrl+K does not open the palette.
			await memoInput.fill('typed again');
			await memoWindow.getByRole('button', { name: 'メモを閉じる' }).click();
			await expect(settleDialog).toBeVisible();
			await page.keyboard.press('Control+K');
			await expect(palette).toHaveCount(0);
			await settleDialog.getByRole('button', { name: 'キャンセル' }).click();
			await expect(settleDialog).toHaveCount(0);

			// Leave clean for the next test (back to the stored text).
			await memoInput.fill('saved with ctrl+s');
			await expect(unsaved).toHaveCount(0);
			expect(putBodies).toHaveLength(1);
		} finally {
			await page.unroute(`**${memoPath}`, recordPut);
		}
	});

	// #694 PR-1/PR-2: a drop on the outer left button of the dock host wraps the whole
	// docked tree and the pane spans that side (full height, a quarter of the width).
	test('13m2. dock: a floating pane dropped on the outer left edge spans the full height', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		const memoWindow = page.getByRole('dialog', { name: 'メモ' });
		await page.setViewportSize(DOCK_VIEWPORT);
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		await page.locator('.dock-wrapper').scrollIntoViewIfNeeded();
		await floatDashboardMemo(page);
		const host = page.locator('.dock-wrapper [data-dock-host]');
		const hostBox = await host.boundingBox();
		const barBox = await memoWindow.locator('.titlebar').boundingBox();
		if (!hostBox || !barBox) throw new Error('not visible');

		try {
			const from = { x: barBox.x + 30, y: barBox.y + barBox.height / 2 };
			await page.mouse.move(from.x, from.y);
			await page.mouse.down();
			await page.mouse.move(from.x + 12, from.y + 12, { steps: 3 });
			// The left outer button: 8 px in from the side, 32 px, at the middle of the part of the
			// host that is on screen (`core/edges.ts`, #1043: the dock is taller than the viewport,
			// so the middle of the host itself may be off screen) - where it is drawn is asked.
			const leftButton = host.locator('.guide-button.outer[data-dock-edge="left"]');
			await expect(leftButton).toBeInViewport({ ratio: 1 });
			const buttonBox = await leftButton.boundingBox();
			if (!buttonBox) throw new Error('left outer button not visible');
			expect(Math.abs(buttonBox.x - (hostBox.x + 8))).toBeLessThan(3);
			const to = {
				x: buttonBox.x + buttonBox.width / 2,
				y: buttonBox.y + buttonBox.height / 2
			};
			await page.mouse.move(to.x, to.y, { steps: 12 });
			// Every outer button is on screen, the bottom one too (#1043).
			for (const edge of ['left', 'right', 'top', 'bottom'])
				await expect(host.locator(`.guide-button.outer[data-dock-edge="${edge}"]`)).toBeInViewport({
					ratio: 1
				});
			// Only during the drag: the four outer buttons, the left one active.
			await expect(host.locator('.guide-button.outer')).toHaveCount(4);
			await expect(host.locator('.guide-button.outer.active')).toHaveAttribute(
				'data-dock-edge',
				'left'
			);
			await page.mouse.up();
			await expect(host.locator('.guide-button')).toHaveCount(0);

			await expect(memoWindow).toHaveCount(0);
			const memoPane = host.locator('[data-dock-drop-id="memo"]');
			await expect(memoPane).toBeVisible();
			const paneBox = await memoPane.boundingBox();
			if (!paneBox) throw new Error('memo pane not visible');
			expect(Math.abs(paneBox.x - hostBox.x)).toBeLessThan(8);
			expect(paneBox.height).toBeGreaterThan(hostBox.height - 16);
			// A quarter of the host (`EDGE_DOCK_RATIO`), not half.
			expect(paneBox.width).toBeLessThan(hostBox.width * 0.3);
		} finally {
			await resetDashboardLayout(page);
			await page.setViewportSize(SUITE_VIEWPORT);
		}
	});

	// #663 ④: the same moves with the keyboard only - the "panel actions" menu on the title bar
	// (a WAI-ARIA menu button): dock at the outer left edge, float, and dock back where it was.
	// Each result is read out by the host's polite live region.
	test('13m3. dock: keyboard only - panel actions menu docks at the left edge, floats, docks back', async () => {
		test.skip(!HAS_DOCK, 'needs @banto/dock-svelte');
		const memoWindow = page.getByRole('dialog', { name: 'メモ' });
		await page.goto('/dashboard');
		await resetDashboardLayout(page);
		await page.locator('.dock-wrapper').scrollIntoViewIfNeeded();
		await floatDashboardMemo(page);
		const host = page.locator('.dock-wrapper [data-dock-host]');
		const live = host.locator('.dock-live[aria-live="polite"]');
		const menuButton = host.getByRole('button', { name: 'メモのパネルの操作', exact: true });
		const menu = page.getByRole('menu', { name: 'メモのパネルの操作', exact: true });
		/** Focus the button, Enter: the menu opens with the focus on its first item. */
		async function openMenu(): Promise<void> {
			await expect(async () => {
				if (!(await menu.isVisible())) {
					await menuButton.focus();
					await page.keyboard.press('Enter');
				}
				await expect(menu).toBeVisible({ timeout: 1000 });
			}).toPass();
			await expect(menu.getByRole('menuitem').first()).toBeFocused();
		}

		try {
			// 1. Outer left edge (the first item).
			await openMenu();
			await expect(
				menu.getByRole('menuitem', { name: '左端にドッキング', exact: true })
			).toBeFocused();
			await page.keyboard.press('Enter');
			await expect(menu).toHaveCount(0);
			await expect(memoWindow).toHaveCount(0);
			const memoPane = host.locator('[data-dock-drop-id="memo"]');
			await expect(memoPane).toBeVisible();
			const hostBox = await host.boundingBox();
			const paneBox = await memoPane.boundingBox();
			if (!hostBox || !paneBox) throw new Error('not visible');
			expect(Math.abs(paneBox.x - hostBox.x)).toBeLessThan(8);
			expect(paneBox.width).toBeLessThan(hostBox.width * 0.3);
			await expect(live).toHaveText('メモを左端にドッキングしました');
			// The focus is on the moved pane's title bar (its menu button).
			await expect(menuButton).toBeFocused();

			// 2. Float it (the last item of a docked pane's menu).
			await openMenu();
			await page.keyboard.press('End');
			await expect(menu.getByRole('menuitem', { name: '浮かせる', exact: true })).toBeFocused();
			await page.keyboard.press('Enter');
			await expect(memoWindow).toBeVisible();
			await expect(live).toHaveText('メモを浮かせました');

			// 3. Back where it was floated from (the left edge), via Esc once to check it closes.
			await openMenu();
			await page.keyboard.press('Escape');
			await expect(menu).toHaveCount(0);
			await expect(menuButton).toBeFocused();
			await openMenu();
			await page.keyboard.press('End');
			await expect(
				menu.getByRole('menuitem', { name: '元の場所に戻す', exact: true })
			).toBeFocused();
			await page.keyboard.press('Enter');
			await expect(memoWindow).toHaveCount(0);
			await expect(memoPane).toBeVisible();
			const backBox = await memoPane.boundingBox();
			if (!backBox) throw new Error('memo pane not visible');
			expect(Math.abs(backBox.x - hostBox.x)).toBeLessThan(8);
			await expect(live).toHaveText('メモを元の場所に戻しました');
		} finally {
			await resetDashboardLayout(page);
		}
	});

	// PR-B3 (i18n layer ②, ADR-0005): the settings
	// language picker actually switches the whole UI locale. Deliberately LAST:
	// Paraglide's setLocale() persists the choice to this shared page's
	// localStorage and reloads every screen, so switching to English here can't
	// disturb the Japanese-asserting scenarios above (which run first).
	test('14. settings: the language picker switches the whole UI to English', async () => {
		await page.goto('/settings');

		// The <select> is still labelled in Japanese (表示言語) at this point. Its
		// option labels (日本語 / English) are intentionally NOT translated, so
		// switch by value. selectOption fires the change handler -> setLocale('en')
		// -> a full reload into English (Paraglide's default).
		const languageSelect = page.getByLabel('表示言語');
		await expect(languageSelect).toBeVisible();
		await languageSelect.selectOption('en');

		// After the reload the page renders in English: the page header
		// (nav.settings) and the language card heading (settings.languageHeading)
		// both flip. Asserting a keyed string proves the switch reached the UI,
		// not just localStorage.
		await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
		await expect(page.getByRole('heading', { name: 'Language', exact: true })).toBeVisible();
	});

	// The account's display language (`ui.locale`) is saved by an actual
	// switch only - opening a page never writes it - and another device picks
	// it up when its page loads (once, then it stays put).
	async function savedLocale(tab: Page): Promise<string | null> {
		return tab.evaluate(async () => {
			const token =
				localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
			const response = await fetch('/api/ui-settings/ui.locale', {
				headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
			});
			if (!response.ok) throw new Error(`get ui.locale failed: ${response.status}`);
			return ((await response.json()) as { value: string | null }).value;
		});
	}

	/**
	 * Sets the account's saved language through the REST API of an already
	 * logged-in tab (no UI, so it works whatever language the page shows). The
	 * tab may reload to adopt the saved language right after a login, which
	 * destroys an evaluate in flight: retry across it.
	 */
	async function putSavedLocale(tab: Page, value: string, timeout = 15_000): Promise<void> {
		await expect(async () => {
			await tab.evaluate(async (next) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const response = await fetch('/api/ui-settings/ui.locale', {
					method: 'PUT',
					headers: {
						'X-Banto-Client': 'banto',
						'Content-Type': 'application/json',
						Authorization: `Bearer ${token}`
					},
					body: JSON.stringify({ value: next })
				});
				if (!response.ok) throw new Error(`put ui.locale failed: ${response.status}`);
			}, value);
		}).toPass({ timeout });
	}

	/**
	 * Cleanup: leave the account in Japanese through the first tab that still
	 * has a session; never throws. Pass the shared `page` first: it is logged in
	 * even when the test failed before its own login. Routes are dropped first,
	 * so a read/write the test still holds back cannot hold this one too.
	 */
	async function restoreJapanese(...tabs: Page[]): Promise<void> {
		for (const tab of tabs) {
			try {
				await tab.unrouteAll({ behavior: 'ignoreErrors' });
				await putSavedLocale(tab, 'ja', 5_000);
				return;
			} catch {
				// This tab has no session (the test failed before/at login): try the next.
			}
		}
	}

	test('15. settings: a language chosen on device B reaches device A on reload and is not written back', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const contextA = await browser.newContext({ reducedMotion: 'reduce' });
		const contextB = await browser.newContext({ reducedMotion: 'reduce' });
		const a = await contextA.newPage();
		const b = await contextB.newPage();
		try {
			// Start from Japanese on both devices. The account's saved value
			// depends on what ran before (English after scenario 14, unset when
			// run alone), so put it in a known state through the API and let
			// device A's page adopt it.
			await loginAsFirstAdmin(a);
			// Device A may adopt the saved language with a reload right after
			// the login, which destroys an evaluate in flight: retry across it.
			await putSavedLocale(a, 'ja');
			// A reload to adopt the earlier saved language may still be on its way
			// and abort this navigation, or leave it waiting for good: retry it, and
			// bound each try, since `toPass` cannot interrupt a pending one. The
			// reload can also win just after `goto` succeeded and bring the
			// dashboard back, so a try counts only once the page is on screen.
			await expect(async () => {
				await a.goto('/settings/appearance', { timeout: 4_000 });
				await expect(a.getByLabel('表示言語')).toHaveValue('ja', { timeout: 4_000 });
			}).toPass({ timeout: 25_000 });
			expect(await savedLocale(a)).toBe('ja');

			await loginAsFirstAdmin(b);
			await b.goto('/settings/appearance');
			await expect(b.getByLabel('表示言語')).toHaveValue('ja');

			// B switches to English (this is the only write).
			await b.getByLabel('表示言語').selectOption('en');
			await expect(b.getByRole('heading', { name: 'Language', exact: true })).toBeVisible();
			await expect.poll(() => savedLocale(b)).toBe('en');

			// A still shows Japanese (its page was not touched); reloading it
			// adopts English instead of writing its own Japanese back.
			await expect(a.getByLabel('表示言語')).toBeVisible();
			await a.reload();
			await expect(a.getByRole('heading', { name: 'Language', exact: true })).toBeVisible();
			await expect(a.getByLabel('Display language')).toHaveValue('en');
			expect(await savedLocale(a)).toBe('en');

			// ... and B, reloaded again, is still English (no ping-pong).
			await b.reload();
			await expect(b.getByRole('heading', { name: 'Language', exact: true })).toBeVisible();
			expect(await savedLocale(b)).toBe('en');

			// B goes back to Japanese. A opens a form and the user types before
			// the saved language arrives: the sync must not reload over it.
			await b.getByLabel('Display language').selectOption('ja');
			await expect(b.getByLabel('表示言語')).toHaveValue('ja');
			await expect.poll(() => savedLocale(b)).toBe('ja');
			const localePath = '**/api/ui-settings/ui.locale';
			let releaseRead: () => void = () => {};
			const readHeld = new Promise<void>((done) => (releaseRead = done));
			await a.route(localePath, async (route) => {
				await readHeld;
				await route.continue();
			});
			await a.goto('/items/new');
			const firstField = a.locator('form').getByRole('textbox').first();
			await firstField.fill('typed before the language arrived');
			await a.evaluate(() => Object.assign(window, { sameDocument: true }));
			releaseRead();
			// The reply was handled (the cache holds it for the next load) ...
			await expect.poll(() => a.evaluate(() => localStorage.getItem('banto.locale'))).toBe('ja');
			await a.waitForTimeout(500);
			// ... but this document, its language and the input are untouched.
			expect(await a.evaluate(() => 'sameDocument' in window)).toBe(true);
			await expect(firstField).toHaveValue('typed before the language arrived');
			expect(await a.evaluate(() => document.documentElement.lang)).toBe('en');
			await a.unroute(localePath);
			await firstField.fill('');
			await a.goto('/settings/appearance');
			await expect(a.getByLabel('表示言語')).toHaveValue('ja');

			// The same on a screen the unsaved-changes check does not know (the
			// login notice card on this very page): B saves English, A opens the
			// page with the read held, types, and the sync must not reload.
			await b.getByLabel('表示言語').selectOption('en');
			await expect(b.getByRole('heading', { name: 'Language', exact: true })).toBeVisible();
			await expect.poll(() => savedLocale(b)).toBe('en');
			let releaseNoticeRead: () => void = () => {};
			const noticeReadHeld = new Promise<void>((done) => (releaseNoticeRead = done));
			await a.route(localePath, async (route) => {
				await noticeReadHeld;
				await route.continue();
			});
			await a.goto('/settings/appearance');
			const notice = a.getByLabel('お知らせ');
			await notice.fill('typed on a card the guard does not know');
			await a.evaluate(() => Object.assign(window, { sameDocument: true }));
			releaseNoticeRead();
			await expect.poll(() => a.evaluate(() => localStorage.getItem('banto.locale'))).toBe('en');
			await a.waitForTimeout(500);
			expect(await a.evaluate(() => 'sameDocument' in window)).toBe(true);
			await expect(notice).toHaveValue('typed on a card the guard does not know');
			expect(await a.evaluate(() => document.documentElement.lang)).toBe('ja');
			await a.unroute(localePath);

			// A switch whose save fails keeps the choice across reloads instead of
			// falling back to the saved English, and is saved once writing works.
			await a.goto('/settings/appearance');
			await expect(a.getByLabel('Display language')).toHaveValue('en');
			await a.route(localePath, (route) =>
				route.request().method() === 'PUT' ? route.abort() : route.continue()
			);
			await a.getByLabel('Display language').selectOption('ja');
			await expect(a.getByLabel('表示言語')).toHaveValue('ja');
			await a.waitForTimeout(500); // the retry of this load has failed too
			await expect(a.getByLabel('表示言語')).toHaveValue('ja');
			expect(await savedLocale(a)).toBe('en');
			await a.unroute(localePath);
			await a.reload();
			await expect(a.getByLabel('表示言語')).toHaveValue('ja');
			await expect.poll(() => savedLocale(a)).toBe('ja');
			await expect
				.poll(() => a.evaluate(() => sessionStorage.getItem('banto.locale.pending')))
				.toBeNull();
		} finally {
			// Whatever failed above, leave the account in Japanese (the other
			// scenarios, and a retry of this one, start from it).
			await restoreJapanese(page, a, b);
			await contextA.close();
			await contextB.close();
		}
	});

	test('16. an English account logging in on a fresh device sees the whole UI in English', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const seedContext = await browser.newContext({ reducedMotion: 'reduce' });
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const seed = await seedContext.newPage();
		const fresh = await context.newPage();
		try {
			// Make the account English through the API (no dependency on 15), from
			// a throwaway device; the device under test has no localStorage, so its
			// login form is Japanese.
			await loginAsFirstAdmin(seed);
			await putSavedLocale(seed, 'en');
			await loginAsFirstAdmin(fresh);
			// The first load adopts the saved language with one reload - the
			// route stays /dashboard - and then every part is English: the page
			// heading, the navigation and no leftover Japanese.
			await expect(fresh.getByRole('heading', { name: 'Dashboard', exact: true })).toBeVisible();
			await expect(fresh).toHaveURL(/\/dashboard$/);
			const nav = fresh.getByRole('navigation').first();
			await expect(nav.getByRole('link', { name: 'Settings', exact: true })).toBeVisible();
			await expect(fresh.getByText('ダッシュボード')).toHaveCount(0);
			await expect(nav.getByText('設定')).toHaveCount(0);
			expect(await fresh.evaluate(() => document.documentElement.lang)).toBe('en');
		} finally {
			// Leave the account in Japanese, as every other scenario expects.
			await restoreJapanese(page, seed, fresh);
			await seedContext.close();
			await context.close();
		}
	});

	/**
	 * Calls the REST API with the session of an already logged-in tab; answers
	 * the status and the JSON body (`null` when there is none).
	 */
	async function api(
		tab: Page,
		method: string,
		path: string,
		body?: unknown
	): Promise<{ status: number; json: unknown }> {
		return tab.evaluate(
			async ({ method, path, body }) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const response = await fetch(path, {
					method,
					headers: {
						'X-Banto-Client': 'banto',
						Authorization: `Bearer ${token}`,
						...(body === undefined ? {} : { 'Content-Type': 'application/json' })
					},
					body: body === undefined ? undefined : JSON.stringify(body)
				});
				return { status: response.status, json: await response.json().catch(() => null) };
			},
			{ method, path, body }
		);
	}

	type AddedLanguageRow = {
		code: string;
		name: string;
		fallbackLocale: string;
		revision: string;
	};

	/**
	 * How many texts are stored for the locale `code`, and what they are recognised by
	 * (a removal names it; `''` = none): both from one read of the rows.
	 */
	async function textsOf(
		tab: Page,
		code: string
	): Promise<{ stored: number; textsRevision: string }> {
		const list = await api(tab, 'GET', '/api/message-overrides/rows');
		if (list.status !== 200) throw new Error(`list rows failed: ${list.status}`);
		const { rows, textsRevisions } = list.json as {
			rows: { locale: string }[];
			textsRevisions: Record<string, string>;
		};
		return {
			stored: rows.filter((row) => row.locale === code).length,
			textsRevision: textsRevisions[code] ?? ''
		};
	}

	/** The added language `code` as the administrator's list has it, or `undefined`. */
	async function addedLanguage(tab: Page, code: string): Promise<AddedLanguageRow | undefined> {
		const list = await api(tab, 'GET', '/api/message-overrides/languages');
		if (list.status !== 200) throw new Error(`list languages failed: ${list.status}`);
		return (list.json as { languages: AddedLanguageRow[] }).languages.find(
			(language) => language.code === code
		);
	}

	/** Publishes or unpublishes the added language `code` (name and fallback stay). */
	async function publishLanguage(tab: Page, code: string, published: boolean): Promise<void> {
		const language = await addedLanguage(tab, code);
		if (!language) throw new Error(`no language ${code}`);
		const { revision, name, fallbackLocale } = language;
		const update = await api(tab, 'PUT', `/api/message-overrides/languages/${code}`, {
			revision,
			name,
			fallbackLocale,
			published
		});
		expect(update.status, `set published=${published} for ${code}`).toBe(200);
	}

	/**
	 * Removes the added language `code` with its texts, through the first tab
	 * that has a session; never throws (cleanup, also of a run that was cut off).
	 */
	async function removeLanguage(code: string, ...tabs: Page[]): Promise<void> {
		for (const tab of tabs) {
			try {
				const language = await addedLanguage(tab, code);
				if (language) {
					// Both as the lists just gave them: the language and its texts.
					const seen = new URLSearchParams({
						revision: language.revision,
						textsRevision: (await textsOf(tab, code)).textsRevision
					});
					await api(tab, 'DELETE', `/api/message-overrides/languages/${code}?${seen}`);
				}
				return;
			} catch {
				// This tab has no session, or is in the middle of a reload: try the next.
			}
		}
	}

	test('17. settings: a language the administrator added can be chosen, falls back where it is not translated, and steps aside when unpublished', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		const CODE = 'fr';
		const NAME = 'Français (E2E)';
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const lang = () => tab.evaluate(() => document.documentElement.lang);
		const stored = (key: string) => tab.evaluate((k) => localStorage.getItem(k), key);
		const heading = (name: string) => tab.getByRole('heading', { name, exact: true });
		try {
			// Start from Japanese, as in 15 (the page may reload once to adopt it).
			await loginAsFirstAdmin(tab);
			await putSavedLocale(tab, 'ja');
			await expect(async () => {
				await tab.goto('/settings/appearance', { timeout: 4_000 });
				await expect(tab.getByLabel('表示言語')).toHaveValue('ja', { timeout: 4_000 });
			}).toPass({ timeout: 25_000 });

			// The administrator adds French (fallback: English), translates one
			// text and publishes it. A leftover of an earlier try goes first.
			await removeLanguage(CODE, tab);
			const added = await api(tab, 'POST', '/api/message-overrides/languages', {
				code: CODE,
				name: NAME,
				fallbackLocale: 'en'
			});
			expect(added.status, 'add the language').toBe(200);
			const saved = await api(tab, 'PUT', '/api/message-overrides', {
				entries: [{ locale: CODE, key: 'settings.languageHeading', text: 'Langue' }]
			});
			expect(saved.status, 'save one French text').toBe(200);

			// Not published yet: the picker does not offer it.
			await tab.reload();
			await expect(tab.getByLabel('表示言語')).toHaveValue('ja');
			await expect(tab.getByLabel('表示言語').locator(`option[value="${CODE}"]`)).toHaveCount(0);

			// Published: the next page load offers it after the standard languages,
			// under the administrator's name.
			await publishLanguage(tab, CODE, true);
			await tab.reload();
			const picker = tab.getByLabel('表示言語');
			await expect(picker.locator('option').last()).toHaveText(NAME);
			await picker.selectOption(CODE);

			// The translated text is French, everything else is the fallback
			// (English - the page was Japanese a moment ago), and the document says `fr`.
			await expect(heading('Langue')).toBeVisible();
			await expect(heading('Settings')).toBeVisible();
			await expect(tab.getByLabel('Display language')).toHaveValue(CODE);
			expect(await lang()).toBe(CODE);
			expect(await stored('banto.locale')).toBe(CODE);
			expect(await stored('banto.locale.fallback')).toBe('en');
			await expect.poll(() => savedLocale(tab)).toBe(CODE);

			// It stays across a reload. On the texts screen numbers are formatted in French
			// (`1 778`, not `1,778`); a language is named in the language of the
			// screen's own sentences, which are never in an added one.
			await tab.reload();
			await expect(heading('Langue')).toBeVisible();
			expect(await lang()).toBe(CODE);
			await tab.goto('/message-overrides');
			await expect(tab.locator('option', { hasText: 'Japanese (ja)' })).toHaveCount(1);
			await expect(tab.getByTestId('overrides-shown-count')).toHaveText(/\d\s\d{3}(?!\d)/);
			expect(await lang()).toBe(CODE);

			// Switching to the very language French falls back to: Paraglide's
			// locale stays `en`, so this must not be mistaken for "no change".
			await tab.goto('/settings/appearance');
			await tab.getByLabel('Display language').selectOption('en');
			await expect(heading('Language')).toBeVisible();
			await expect(tab.getByLabel('Display language')).toHaveValue('en');
			expect(await lang()).toBe('en');
			expect(await stored('banto.locale')).toBe('en');
			await expect.poll(() => savedLocale(tab)).toBe('en');

			// Back to French, then the administrator unpublishes it: the next
			// page load shows the fallback, the picker shows that standard
			// language, and the choice itself is left as it is (stored and saved).
			await tab.getByLabel('Display language').selectOption(CODE);
			await expect(heading('Langue')).toBeVisible();
			await expect.poll(() => savedLocale(tab)).toBe(CODE);
			await publishLanguage(tab, CODE, false);
			await tab.reload();
			await expect(heading('Language')).toBeVisible();
			await expect(heading('Langue')).toHaveCount(0);
			await expect(tab.getByLabel('Display language')).toHaveValue('en');
			await expect(
				tab.getByLabel('Display language').locator(`option[value="${CODE}"]`)
			).toHaveCount(0);
			expect(await lang()).toBe('en');
			expect(await stored('banto.locale')).toBe(CODE);
			// The sync has run by now and must not have rewritten the account's choice.
			await tab.waitForTimeout(500);
			expect(await savedLocale(tab)).toBe(CODE);
			expect(await tab.evaluate(() => document.documentElement.lang)).toBe('en');

			// Published again, it is back without choosing it again.
			await publishLanguage(tab, CODE, true);
			await tab.reload();
			await expect(heading('Langue')).toBeVisible();
			expect(await lang()).toBe(CODE);
			await expect(tab.getByRole('button', { name: /^Keep using/ })).toHaveCount(0);

			// Unpublished once more, and this time the user settles on the language
			// shown instead. The picker cannot say that (it already has English), so
			// the button does; French then stays away when it is published again.
			await publishLanguage(tab, CODE, false);
			await tab.reload();
			const keep = tab.getByRole('button', { name: 'Keep using English', exact: true });
			// The click ends in a reload: wait for it, or the reads below meet a page that is going away.
			await Promise.all([tab.waitForEvent('load'), keep.click()]);
			await expect(heading('Language')).toBeVisible();
			await expect(keep).toHaveCount(0);
			await expect.poll(() => savedLocale(tab)).toBe('en');
			expect(await stored('banto.locale')).toBe('en');
			await publishLanguage(tab, CODE, true);
			await tab.reload();
			await expect(heading('Language')).toBeVisible();
			await expect(
				tab.getByLabel('Display language').locator(`option[value="${CODE}"]`)
			).toHaveCount(1);
			await expect(tab.getByLabel('Display language')).toHaveValue('en');
			expect(await savedLocale(tab)).toBe('en');
		} finally {
			// Leave no added language and the account in Japanese, as every other scenario expects.
			await tab.unrouteAll({ behavior: 'ignoreErrors' }).catch(() => {});
			await removeLanguage(CODE, page, tab);
			await restoreJapanese(page, tab);
			await context.close();
		}
	});

	test('18. languages screen: add a language, translate one text, publish it, choose it in the settings, delete it', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		// Not the code of 17: a leftover of one never meets the other.
		const CODE = 'it';
		const NAME = 'Italiano (E2E)';
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const lang = () => tab.evaluate(() => document.documentElement.lang);
		const card = tab.getByTestId(`language-${CODE}`);
		const dialog = tab.getByRole('alertdialog');
		try {
			// Start from Japanese, as in 17 (the page may reload once to adopt it).
			await loginAsFirstAdmin(tab);
			await putSavedLocale(tab, 'ja');
			await removeLanguage(CODE, tab);
			await expect(async () => {
				await tab.goto('/message-overrides/languages', { timeout: 4_000 });
			}).toPass({ timeout: 15_000 });
			await expect(tab.getByTestId('languages-heading')).toBeVisible();
			await expect(card).toHaveCount(0);

			// Added on the screen: it starts in preparation.
			await tab.getByTestId('languages-code').fill(CODE);
			await tab.getByTestId('languages-name').fill(NAME);
			await tab.getByTestId('languages-fallback').selectOption('en');
			await tab.getByTestId('languages-add').click();
			await expect(card.getByRole('heading', { name: NAME, exact: true })).toBeVisible();
			await expect(card).toContainText('準備中');

			// From there to the texts: one translation, saved on the edit screen.
			await tab.getByTestId('languages-done-edit').click();
			await expect(tab.getByTestId('overrides-locale')).toHaveValue(CODE);
			await tab.getByTestId('overrides-search').fill('settings.languageHeading');
			await tab
				.getByRole('gridcell', { name: 'settings.languageHeading', exact: true })
				.first()
				.click();
			await expect(tab.getByTestId('overrides-standard-text')).toHaveText('Language');
			await tab.getByTestId('overrides-text').fill('Lingua');
			await tab.getByTestId('overrides-save').click();
			await expect(tab.getByTestId('overrides-done')).toContainText('保存しました。');

			// Back on the languages screen: one text is translated, and publishing warns about the rest.
			await tab.getByTestId('overrides-manage-languages').click();
			await expect(card.getByTestId('language-progress')).toHaveText(/^1 \/ /);
			await card.getByTestId('language-publish').click();
			await expect(dialog).toContainText(/まだ訳していない文言が [\d,]+ 件あります/);
			await dialog.getByRole('button', { name: '公開する', exact: true }).click();
			await expect(card).toContainText('公開中');

			// The next page load offers it in the settings; chosen, the translated
			// text is Italian and the rest is the fallback (English).
			await tab.goto('/settings/appearance');
			await tab.getByLabel('表示言語').selectOption(CODE);
			await expect(tab.getByRole('heading', { name: 'Lingua', exact: true })).toBeVisible();
			await expect(tab.getByLabel('Display language')).toHaveValue(CODE);
			expect(await lang()).toBe(CODE);

			// Deleted while this very page uses it: the screen says how many texts
			// go, and what a reload does - the fallback language.
			await tab.goto('/message-overrides/languages');
			await card.getByTestId('language-delete').click();
			await expect(dialog).toContainText('every translation of it (1)');
			await expect(dialog).toContainText('Export translations to CSV');
			expect(await textsOf(tab, CODE)).toMatchObject({ stored: 1 });

			// A translation saved elsewhere while the question is open: the server
			// refuses the deletion (the texts are not the ones that were counted),
			// and nothing goes.
			const elsewhere = await api(tab, 'PUT', '/api/message-overrides', {
				entries: [{ locale: CODE, key: 'nav.settings', text: 'Impostazioni' }]
			});
			expect(elsewhere.status, 'save a second translation').toBe(200);
			await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
			await expect(tab.getByTestId('languages-failure')).toContainText('nothing was deleted');
			expect(await textsOf(tab, CODE)).toMatchObject({ stored: 2 });

			// Asked again, with what is there now.
			await card.getByTestId('language-delete').click();
			await expect(dialog).toContainText('every translation of it (2)');
			await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
			const done = tab.getByTestId('languages-done');
			await expect(done).toContainText('Your own screens are set to this language.');
			await expect(card).toHaveCount(0);
			expect(await addedLanguage(tab, CODE)).toBeUndefined();
			// The click ends in a reload: wait for it, or the reads below meet a page that is going away.
			await Promise.all([
				tab.waitForEvent('load'),
				done.getByRole('button', { name: 'Reload the page', exact: true }).click()
			]);
			await expect(tab.getByTestId('languages-heading')).toBeVisible();
			await expect(card).toHaveCount(0);
			expect(await lang()).toBe('en');
		} finally {
			// Leave no added language and the account in Japanese, as every other scenario expects.
			await tab.unrouteAll({ behavior: 'ignoreErrors' }).catch(() => {});
			await removeLanguage(CODE, page, tab);
			await restoreJapanese(page, tab);
			await context.close();
		}
	});

	test('19. languages screen: a language in preparation is tried out on this tab only, and the trial ends with the logout', async ({
		browser
	}) => {
		test.setTimeout(90_000);
		// Not the codes of 17 and 18: a leftover of one never meets the other.
		const CODE = 'es';
		const NAME = 'Español (E2E)';
		const LOGIN_NOTE = 'Acceda con su cuenta (E2E).';
		const CHOICE_KEY = 'banto.messageOverrides.standard';
		const context = await browser.newContext({ reducedMotion: 'reduce' });
		const device = await browser.newContext({ reducedMotion: 'reduce' });
		const tab = await context.newPage();
		const lang = (of: Page) => of.evaluate(() => document.documentElement.lang);
		const band = (of: Page) => of.getByTestId('message-trial-band');
		const heading = (of: Page, name: string) => of.getByRole('heading', { name, exact: true });
		const choice = () => tab.evaluate((key) => sessionStorage.getItem(key), CHOICE_KEY);
		const stored = (key: string) => tab.evaluate((k) => localStorage.getItem(k), key);
		try {
			// Start from Japanese, as in 17 (the page may reload once to adopt it).
			await loginAsFirstAdmin(tab);
			await putSavedLocale(tab, 'ja');
			await removeLanguage(CODE, tab);
			const added = await api(tab, 'POST', '/api/message-overrides/languages', {
				code: CODE,
				name: NAME,
				fallbackLocale: 'en'
			});
			expect(added.status, 'add the language').toBe(200);
			// One text of the settings, and one of the login screen (anybody could read that one).
			const saved = await api(tab, 'PUT', '/api/message-overrides', {
				entries: [
					{ locale: CODE, key: 'settings.languageHeading', text: 'Idioma' },
					{ locale: CODE, key: 'auth.loginNote', text: LOGIN_NOTE }
				]
			});
			expect(saved.status, 'save two Spanish texts').toBe(200);
			await expect(async () => {
				await tab.goto('/message-overrides/languages', { timeout: 4_000 });
			}).toPass({ timeout: 15_000 });
			const card = tab.getByTestId(`language-${CODE}`);
			await expect(card).toContainText('準備中');
			await expect(band(tab)).toHaveCount(0);

			// Tried out: the same page opens again, in the language, and says so.
			// The click ends in a reload: wait for it, or the reads below meet a page that is going away.
			await Promise.all([tab.waitForEvent('load'), card.getByTestId('language-trial').click()]);
			await expect(tab).toHaveURL(/\/message-overrides\/languages$/);
			await expect(tab.getByTestId('message-trial-text')).toHaveText(
				`「${NAME}」を試し表示中です。このタブだけの表示です。`
			);
			expect(await lang(tab)).toBe(CODE);
			expect(await choice()).toBe(`try:${CODE}`);

			// The translated text shows, the rest is the fallback (English). The
			// picker keeps the stored choice, does not offer the language, and
			// nothing was stored or saved for it.
			await tab.goto('/settings/appearance');
			await expect(heading(tab, 'Idioma')).toBeVisible();
			await expect(heading(tab, 'Settings')).toBeVisible();
			await expect(band(tab)).toBeVisible();
			const picker = tab.getByTestId('settings-language');
			await expect(picker).toBeDisabled();
			await expect(picker).toHaveValue('ja');
			await expect(picker.locator(`option[value="${CODE}"]`)).toHaveCount(0);
			await expect(tab.getByTestId('settings-language-trial')).toContainText(NAME);
			// The sync has run by now and must not have changed the page or the choice.
			await tab.waitForTimeout(500);
			await expect(heading(tab, 'Idioma')).toBeVisible();
			expect(await stored('banto.locale')).toBe('ja');
			expect(await stored('banto.locale.fallback')).toBeNull();
			expect(await savedLocale(tab)).toBe('ja');

			// Another tab of this browser (not signed in: the login screen) and
			// another device of the same account see nothing of it.
			const second = await context.newPage();
			await second.goto('/login');
			await expect(second.getByRole('button', { name: 'ログイン', exact: true })).toBeVisible();
			await expect(second.getByText(LOGIN_NOTE)).toHaveCount(0);
			await expect(band(second)).toHaveCount(0);
			await second.close();
			const other = await device.newPage();
			await loginAsFirstAdmin(other);
			await other.goto('/settings/appearance');
			await expect(heading(other, '言語')).toBeVisible();
			await expect(heading(other, 'Idioma')).toHaveCount(0);
			await expect(band(other)).toHaveCount(0);
			await expect(other.getByLabel('表示言語')).toHaveValue('ja');
			await expect(other.getByLabel('表示言語').locator(`option[value="${CODE}"]`)).toHaveCount(0);
			expect(await lang(other)).toBe('ja');

			// The logout ends the trial: the page is loaded again once the login
			// screen is reached, and nothing of the language is left on it.
			await Promise.all([
				tab.waitForEvent('load'),
				(async () => {
					await tab.getByRole('button', { name: 'Open user menu' }).click();
					await tab.getByRole('menuitem', { name: 'Log out' }).click();
				})()
			]);
			await expect(tab).toHaveURL(/\/login$/);
			await expect(tab.getByRole('button', { name: 'ログイン', exact: true })).toBeVisible();
			await expect(tab.getByText(LOGIN_NOTE)).toHaveCount(0);
			await expect(band(tab)).toHaveCount(0);
			expect(await lang(tab)).toBe('ja');
			expect(await choice()).toBeNull();

			// Logged in again: the language the account had, no trial.
			await loginAsFirstAdmin(tab);
			await tab.goto('/settings/appearance');
			await expect(heading(tab, '言語')).toBeVisible();
			await expect(band(tab)).toHaveCount(0);
			await expect(tab.getByTestId('settings-language')).toBeEnabled();
			await expect(tab.getByTestId('settings-language')).toHaveValue('ja');
			expect(await lang(tab)).toBe('ja');
			expect(await savedLocale(tab)).toBe('ja');
		} finally {
			// Leave no added language and the account in Japanese, as every other scenario expects.
			await tab.unrouteAll({ behavior: 'ignoreErrors' }).catch(() => {});
			await removeLanguage(CODE, page, tab);
			await restoreJapanese(page, tab);
			await device.close();
			await context.close();
		}
	});
});
