/**
 * Where things sit: "delete" alone at the left end of a record's action row,
 * the settings' section heading above the card headings, and the trash's
 * reload at the end of its filters with the long notes folded. No screenshot
 * is taken.
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeDensity, primeFormDialog, primeThemeAndAuth } from './theme';

const ITEM = { id: 1, name: 'Bolt', price: 10, stock: 5, updatedAt: '2026-01-01', version: 3 };

async function open(page: Page, path: string, listFails = false): Promise<void> {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.addInitScript(() => {
		localStorage.setItem('banto.locale', 'ja');
		sessionStorage.setItem('banto.auth.token', 'stubbed');
	});
	await page.route('**/api/**', async (route) => {
		switch (new URL(route.request().url()).pathname) {
			case '/api/auth/check':
				return route.fulfill({ json: { ok: true } });
			case '/api/auth/status':
				return route.fulfill({ json: { grants: {} } });
			case '/api/auth/identity':
				return route.fulfill({
					json: { id: 'admin', name: 'Admin', kind: 'account', role: 'admin' }
				});
			case '/api/events':
				return route.fulfill({ status: 204 });
			case '/api/items/1':
				return route.fulfill({ json: ITEM });
			case '/api/items/list':
				return route.fulfill({ json: { rows: [ITEM], totalCount: 1 } });
			case '/api/trash/resources':
				return route.fulfill({ json: { resources: ['items'] } });
			case '/api/trash/list':
				return listFails
					? route.fulfill({ status: 500, json: { kind: 'other' } })
					: route.fulfill({ json: { rows: [], totalCount: 0 } });
			case '/api/backups':
				return route.fulfill({ json: [] });
			case '/api/backups/pending-restore':
				return route.fulfill({ json: null });
			case '/api/backups/config':
				return route.fulfill({ json: { keepCount: null, reminderDays: 7 } });
			case '/api/audit-log/config':
				return route.fulfill({ json: { retentionRows: 100000, retentionDays: 90 } });
			case '/api/sessions':
				return route.fulfill({ json: { sessions: [], publicViewers: 0 } });
			default:
				return route.fulfill({ status: 404, json: { kind: 'notFound', message: 'Not stubbed' } });
		}
	});
	await page.goto(path);
}

async function box(locator: Locator) {
	const found = await locator.boundingBox();
	if (!found) throw new Error('no layout');
	return found;
}

/** Delete starts the action row, and nothing (save least of all) sits close to it. */
async function expectDeleteApart(page: Page): Promise<void> {
	const panel = page.locator('.form-panel');
	const remove = panel.getByRole('button', { name: '削除', exact: true });
	const save = panel.getByRole('button', { name: '保存', exact: true });
	await expect(remove).toBeVisible();
	const [row, a, b] = [await box(panel.locator('.footer')), await box(remove), await box(save)];
	expect(Math.abs(a.x - row.x)).toBeLessThan(1);
	const sameLine = b.y < a.y + a.height && a.y < b.y + b.height;
	if (sameLine) expect(b.x - (a.x + a.width)).toBeGreaterThanOrEqual(24);
	else expect(b.y - (a.y + a.height)).toBeGreaterThanOrEqual(8);
	// Tab goes left to right from there.
	await remove.focus();
	for (const name of ['複製', /^(一覧へ戻る|閉じる)$/, '保存']) {
		await page.keyboard.press('Tab');
		await expect(panel.locator(':focus')).toHaveAccessibleName(name);
	}
}

async function expectDeleteApartCleanAndDirty(page: Page): Promise<void> {
	await expect(page.getByRole('textbox', { name: '商品名' })).toHaveValue('Bolt');
	await expectDeleteApart(page);
	await page.getByRole('textbox', { name: '商品名' }).fill('Nut');
	await expect(page.locator('.form-panel .banto-unsaved')).toBeVisible();
	await expectDeleteApart(page);
}

for (const density of ['standard', 'touch'] as const) {
	for (const width of [1280, 390, 320]) {
		test(`the record page (${width}px, ${density}): delete is at the left end`, async ({
			page
		}) => {
			await page.setViewportSize({ width, height: 900 });
			await primeDensity(page, density);
			await open(page, '/items/1');
			await expectDeleteApartCleanAndDirty(page);
		});
	}

	for (const presentation of ['drawer', 'dialog'] as const) {
		for (const width of [1280, 800]) {
			test(`the record ${presentation} (${width}px, ${density}): delete is at the left end`, async ({
				page
			}) => {
				await page.setViewportSize({ width, height: 900 });
				await primeDensity(page, density);
				if (presentation === 'dialog') await primeFormDialog(page);
				await open(page, '/items?id=1');
				await expectDeleteApartCleanAndDirty(page);
			});
		}
	}
}

for (const tab of ['appearance', 'account', 'connectivity', 'data', 'security']) {
	test(`settings/${tab}: the section heading is larger than the card headings`, async ({
		page
	}) => {
		await open(page, `/settings/${tab}`);
		const size = (el: Locator) =>
			el.evaluate((node) => parseFloat(getComputedStyle(node).fontSize));
		const card = page.locator('.settings-page .card-head h3').first();
		await expect(card).toBeVisible();
		const section = page.locator('.settings-page h2.section-heading');
		expect(await size(section)).toBeGreaterThan(await size(card));
	});
}

for (const width of [1280, 390]) {
	test(`the trash (${width}px): reload ends the filter row and the notes are folded`, async ({
		page
	}) => {
		await page.setViewportSize({ width, height: 900 });
		await open(page, '/trash');
		await expect(page.getByTestId('trash-count')).toHaveText('0件');
		const reload = page.getByRole('button', { name: '再読み込み', exact: true });
		const [row, button] = [await box(page.locator('.filters')), await box(reload)];
		expect(Math.abs(row.x + row.width - (button.x + button.width))).toBeLessThan(1);
		const note = page.getByText(/バックアップや監査ログには残る/);
		await expect(page.getByText(/削除したデータの一覧です/)).toBeVisible();
		await expect(note).toBeHidden();
		await page.locator('summary', { hasText: '詳しく' }).click();
		await expect(note).toBeVisible();
	});
}

test('the trash that could not be loaded can still be reloaded', async ({ page }) => {
	await open(page, '/trash', true);
	await expect(page.locator('.load-error')).toBeVisible();
	await expect(page.getByRole('button', { name: '再読み込み', exact: true })).toBeEnabled();
});
