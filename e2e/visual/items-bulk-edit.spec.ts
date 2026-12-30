/**
 * Bulk edit (#1362) against a stubbed server, for what the demo build cannot
 * produce: refusals, a lost answer, a request still under way, "all matching",
 * a viewer - plus axe and the narrow / large-text layouts. No screenshot is
 * taken (those are in `visual.spec.ts`).
 */
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page, type Route } from '@playwright/test';
import { chooseItemsMode } from '../items-view-mode';
import { primeThemeAndAuth } from './theme';

interface Stub {
	/** Every `bulk-update` body received. */
	sent: { items: { id: number; version: number }[]; changes: Record<string, unknown> }[];
	/** Answers the next `bulk-update` (default: everything updated). */
	answer: (route: Route, count: number) => Promise<void>;
	listReads: number;
}

async function serve(
	page: Page,
	options: { rows?: number; role?: 'admin' | 'viewer'; theme?: 'light' | 'dark' } = {}
): Promise<Stub> {
	const rows = Array.from({ length: options.rows ?? 3 }, (_, i) => ({
		id: i + 1,
		name: `Item-${i + 1}`,
		price: 100,
		stock: 10,
		updatedAt: '2026-01-01',
		version: 1
	}));
	const stub: Stub = {
		sent: [],
		listReads: 0,
		answer: (route, count) => route.fulfill({ json: { updated: count, unchanged: 0 } })
	};
	await primeThemeAndAuth(page, { theme: options.theme ?? 'light', preset: 'standard' });
	await page.addInitScript(() => {
		localStorage.setItem('banto.locale', 'ja');
		sessionStorage.setItem('banto.auth.token', 'stubbed');
	});
	const role = options.role ?? 'admin';
	await page.route('**/api/**', async (route) => {
		const request = route.request();
		const path = new URL(request.url()).pathname;
		if (path === '/api/auth/check') return route.fulfill({ json: { ok: true } });
		if (path === '/api/auth/status') return route.fulfill({ json: { grants: {} } });
		if (path === '/api/auth/identity')
			return route.fulfill({ json: { id: role, name: role, kind: 'account', role } });
		if (path === '/api/events') return route.fulfill({ status: 204 });
		if (path === '/api/items/list') {
			stub.listReads += 1;
			const { pagination } = request.postDataJSON() as {
				pagination?: { offset: number; limit: number };
			};
			const offset = pagination?.offset ?? 0;
			const limit = pagination?.limit ?? rows.length;
			return route.fulfill({
				json: { rows: rows.slice(offset, offset + limit), totalCount: rows.length }
			});
		}
		if (path === '/api/items/bulk-update') {
			const body = request.postDataJSON() as Stub['sent'][number];
			stub.sent.push(body);
			return stub.answer(route, body.items.length);
		}
		return route.fulfill({ status: 404, json: { kind: 'not_found', message: 'Not stubbed' } });
	});
	return stub;
}

const bulkBar = (page: Page) => page.getByRole('group', { name: '一括操作' });
const editDialog = (page: Page) => page.getByRole('dialog', { name: 'まとめて編集' });
const headerBox = (page: Page) =>
	page
		.getByRole('grid')
		.first()
		.getByRole('checkbox', { name: /をすべて選択/ });

async function selectAll(page: Page): Promise<void> {
	await expect(async () => {
		if (!(await headerBox(page).isChecked())) await headerBox(page).click({ timeout: 1000 });
		await expect(bulkBar(page)).toBeVisible({ timeout: 1000 });
	}).toPass();
}

async function openWithStock(page: Page, value = '5') {
	await bulkBar(page).getByRole('button', { name: 'まとめて編集' }).click();
	const dialog = editDialog(page);
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	await dialog.getByRole('spinbutton', { name: '在庫' }).fill(value);
	return dialog;
}

const submitOf = (page: Page) => editDialog(page).getByRole('button', { name: /件を更新$/ });

test('a refused edit keeps the dialog, the input and the selection; field errors sit under their field', async ({
	page
}) => {
	const stub = await serve(page);
	stub.answer = (route) =>
		route.fulfill({
			status: 422,
			json: {
				kind: 'validation',
				field_errors: [
					{ field: 'stock', message: '在庫の誤り（サーバー）' },
					{ field: 'items', message: '行 2: name: 必須項目です' }
				]
			}
		});
	await page.goto('/items');
	await selectAll(page);
	const dialog = await openWithStock(page);
	await submitOf(page).click();
	const stock = dialog.getByRole('spinbutton', { name: '在庫' });
	await expect(stock).toHaveAttribute('aria-invalid', 'true');
	await expect(stock).toBeFocused();
	await expect(dialog.getByText('在庫の誤り（サーバー）')).toBeVisible();
	await expect(dialog.getByRole('alert')).toContainText('何も変えていません');
	await expect(dialog.getByRole('alert')).toContainText('行 2: name: 必須項目です');
	await expect(stock).toHaveValue('5');
	await expect(bulkBar(page)).toContainText('3件を選択中');
	// Nothing changed, so the same press may be made again - by the user only.
	expect(stub.sent).toHaveLength(1);
	await expect(submitOf(page)).toBeEnabled();
});

test('a lost answer says the result is unknown, closes, drops the selection, reloads and never resends', async ({
	page
}) => {
	const stub = await serve(page);
	stub.answer = (route) => route.abort();
	await page.goto('/items');
	await selectAll(page);
	const dialog = await openWithStock(page);
	const reads = stub.listReads;
	await submitOf(page).click();
	await expect(
		page.getByText('結果を確かめられませんでした。一覧を確かめてください', { exact: true })
	).toBeVisible();
	await expect(dialog).toBeHidden();
	await expect(bulkBar(page)).toHaveCount(0);
	await expect.poll(() => stub.listReads).toBeGreaterThan(reads);
	await page.waitForTimeout(1000);
	expect(stub.sent).toHaveLength(1);
});

test('a conflict reloads the list and leaves no way to resend from the dialog', async ({
	page
}) => {
	const stub = await serve(page);
	stub.answer = (route) =>
		route.fulfill({ status: 409, json: { kind: 'conflict', message: 'stale' } });
	await page.goto('/items');
	await selectAll(page);
	const dialog = await openWithStock(page);
	const reads = stub.listReads;
	await submitOf(page).click();
	await expect(dialog.getByRole('alert')).toContainText('もう一度操作してください');
	await expect(dialog.getByRole('alert')).toBeFocused();
	await expect(submitOf(page)).toHaveCount(0);
	await expect(dialog.getByRole('checkbox', { name: '在庫' })).toBeDisabled();
	await expect.poll(() => stub.listReads).toBeGreaterThan(reads);
	await expect(bulkBar(page)).toContainText('3件を選択中');
	expect(stub.sent).toHaveLength(1);
});

test('while the request is under way it cannot be sent twice or closed', async ({ page }) => {
	const stub = await serve(page);
	let release = () => {};
	const held = new Promise<void>((resolve) => (release = resolve));
	stub.answer = async (route, count) => {
		await held;
		await route.fulfill({ json: { updated: count, unchanged: 0 } });
	};
	await page.goto('/items');
	await selectAll(page);
	const dialog = await openWithStock(page);
	await submitOf(page).click();
	await expect(submitOf(page)).toBeDisabled();
	await expect(dialog.getByRole('button', { name: 'キャンセル' })).toBeDisabled();
	await dialog.getByRole('spinbutton', { name: '在庫' }).press('Enter');
	await page.keyboard.press('Escape');
	await dialog.getByRole('button', { name: '閉じる' }).click();
	await page.mouse.click(5, 5);
	await expect(dialog).toBeVisible();
	release();
	await expect(dialog).toBeHidden();
	expect(stub.sent).toHaveLength(1);
});

test('"all matching": the dialog counts the rows read, and sends exactly those', async ({
	page
}) => {
	const stub = await serve(page, { rows: 600 });
	await page.goto('/items');
	await chooseItemsMode(page, { trigger: '表示', item: '少しずつ読み込む（大量データ向け）' });
	await selectAll(page);
	await bulkBar(page)
		.getByRole('button', { name: /該当する全600件を選択/ })
		.click();
	const dialog = await openWithStock(page);
	await expect(dialog.getByText('600件を変えます')).toBeVisible();
	expect(stub.sent).toHaveLength(0);
	await dialog.getByRole('button', { name: '600件を更新' }).click();
	await expect(page.getByText('600件を更新しました', { exact: true })).toBeVisible();
	expect(stub.sent[0].items).toHaveLength(600);
	expect(stub.sent[0].changes).toEqual({ stock: 5 });
});

test('"all matching" over 1,000 rows shows the reason and sends nothing', async ({ page }) => {
	const stub = await serve(page, { rows: 1200 });
	await page.goto('/items');
	await chooseItemsMode(page, { trigger: '表示', item: '少しずつ読み込む（大量データ向け）' });
	await selectAll(page);
	await bulkBar(page)
		.getByRole('button', { name: /該当する全1,?200件を選択/ })
		.click();
	await bulkBar(page).getByRole('button', { name: 'まとめて編集' }).click();
	const dialog = editDialog(page);
	await expect(dialog.getByRole('alert')).toContainText('一度に更新できるのは1,000件までです');
	await expect(submitOf(page)).toHaveCount(0);
	expect(stub.sent).toHaveLength(0);
});

test('a viewer gets no bulk edit', async ({ page }) => {
	await serve(page, { role: 'viewer' });
	await page.goto('/items');
	// The CSV export still lets a viewer select rows.
	await selectAll(page);
	await expect(bulkBar(page)).toContainText('3件を選択中');
	await expect(page.getByRole('button', { name: 'まとめて編集' })).toHaveCount(0);
});

async function expectNoViolations(page: Page): Promise<void> {
	const results = await new AxeBuilder({ page }).include('[role="dialog"]').analyze();
	expect(results.violations).toEqual([]);
}

/** The dialog and everything in it stay inside the viewport's width. */
async function expectNoHorizontalOverflow(page: Page): Promise<void> {
	const overflow = await editDialog(page).evaluate((panel) => {
		const width = document.documentElement.clientWidth;
		return [panel, ...panel.querySelectorAll('*')].filter((element) => {
			const box = element.getBoundingClientRect();
			return box.width > 0 && (box.left < -1 || box.right > width + 1);
		}).length;
	});
	expect(overflow).toBe(0);
}

for (const theme of ['light', 'dark'] as const) {
	test(`axe: the dialog, empty, filled and with an error (${theme})`, async ({ page }) => {
		const stub = await serve(page, { theme });
		stub.answer = (route) =>
			route.fulfill({ status: 409, json: { kind: 'conflict', message: 'stale' } });
		await page.goto('/items');
		await selectAll(page);
		await bulkBar(page).getByRole('button', { name: 'まとめて編集' }).click();
		const dialog = editDialog(page);
		await expect(dialog.getByRole('group', { name: '変える項目' })).toBeVisible();
		await expectNoViolations(page);
		await dialog.getByRole('checkbox', { name: '在庫' }).check();
		await submitOf(page).click();
		await expect(dialog.getByText('必須項目です')).toBeVisible();
		await expectNoViolations(page);
		await dialog.getByRole('spinbutton', { name: '在庫' }).fill('5');
		await submitOf(page).click();
		await expect(dialog.getByRole('alert')).toBeVisible();
		await expectNoViolations(page);
	});
}

test('320px wide and 200% zoom: no horizontal overflow, and the buttons stay reachable', async ({
	page
}) => {
	await serve(page);
	await page.goto('/items');
	await selectAll(page);
	await bulkBar(page).getByRole('button', { name: 'まとめて編集' }).click();
	const dialog = editDialog(page);
	await dialog.getByRole('checkbox', { name: '価格' }).check();
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	// 200% of 1280x800 is a 640x400 CSS viewport.
	for (const viewport of [
		{ width: 320, height: 640 },
		{ width: 640, height: 400 }
	]) {
		await page.setViewportSize(viewport);
		await expectNoHorizontalOverflow(page);
		await submitOf(page).scrollIntoViewIfNeeded();
		await expect(submitOf(page)).toBeInViewport();
	}
});
