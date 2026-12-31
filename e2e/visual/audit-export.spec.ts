import { expect, test, type Page } from '@playwright/test';
import { filterButton } from '../grid-filter-button';

// A fixed zone: the picked LOCAL day goes out as the UTC text the server stores (#1346).
test.use({ timezoneId: 'Asia/Tokyo' });

/** A stubbed server's audit log screen, signed in as an admin. */
async function serveAuditLog(
	page: Page,
	list: 'empty' | 'fails' | object[] = 'empty'
): Promise<void> {
	await page.addInitScript(() => {
		sessionStorage.setItem('banto.auth.token', 'admin-session');
		localStorage.setItem('banto.locale', 'ja');
	});
	await page.route('**/api/**', async (route) => {
		const req = route.request();
		switch (new URL(req.url()).pathname) {
			case '/api/auth/check':
				return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
			case '/api/auth/identity':
				return route.fulfill({
					json: { id: 'account', name: 'Operator', kind: 'account', role: 'admin' }
				});
			case '/api/auth/status':
				return route.fulfill({ json: { grants: {} } });
			case '/api/events':
				return route.fulfill({ status: 204 });
			case '/api/audit-log/config':
				return route.fulfill({ json: { retentionRows: 100000, retentionDays: 90 } });
			case '/api/audit-log/list':
				return list === 'fails'
					? route.fulfill({ status: 500, json: { kind: 'other', message: 'e2e: list failed' } })
					: route.fulfill({
							json:
								list === 'empty'
									? { rows: [], totalCount: 0, asOfId: 1 }
									: { rows: list, totalCount: list.length, asOfId: list.length }
						});
			case '/api/audit-log/export':
				return route.fulfill({ json: { rows: [], totalCount: 5001, limit: 5000 } });
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});
}

// The live smoke covers the happy path. Exercise a fresh export reaching the
// limit after the screen loaded, without seeding thousands of real records.
test('audit CSV uses the current filters and refuses a partial download', async ({ page }) => {
	await serveAuditLog(page);
	let downloads = 0;
	page.on('download', () => downloads++);
	await page.goto('/audit-log');
	await filterButton(page, '時刻').click();
	const dialog = page.getByRole('dialog', { name: '時刻の絞り込み' });
	await dialog.getByLabel('開始日', { exact: true }).fill('2026-12-19');
	await dialog.getByLabel('終了日', { exact: true }).fill('2026-12-19');
	await dialog.getByRole('button', { name: '適用' }).click();
	const request = page.waitForRequest('**/api/audit-log/export');
	await page.getByRole('button', { name: 'CSVエクスポート' }).click();
	expect((await request).postDataJSON()).toEqual({
		sort: [{ field: 'ts', direction: 'desc' }],
		filters: [{ field: 'ts', op: 'between', value: ['2026-12-18 15:00:00', '2026-12-19 15:00:00'] }]
	});
	await expect(page.getByText(/期間や条件を絞って5,000件以下にしてください/).first()).toBeVisible();
	expect(downloads).toBe(0);
});

// A chip names a choice as the cells do, not by the stored value.
test('the applied filter chip of an action shows its name', async ({ page }) => {
	await serveAuditLog(page);
	await page.goto('/audit-log');
	await filterButton(page, 'アクション').click();
	const dialog = page.getByRole('dialog', { name: 'アクションの絞り込み' });
	await dialog.getByRole('combobox').selectOption('eq');
	await dialog.getByRole('textbox').fill('update');
	await dialog.getByRole('button', { name: '適用' }).click();
	const chips = page.getByRole('group', { name: '適用中の絞り込み' });
	await expect(chips.getByText('更新', { exact: true })).toBeVisible();
	await expect(chips.getByText('update')).toHaveCount(0);
});

// #1347: the retention policy and the notes of the two buttons are folded under "詳しく".
test('audit log notes are folded by default and still describe the CSV button', async ({
	page
}) => {
	await serveAuditLog(page);
	await page.goto('/audit-log');
	await expect(page.getByTestId('audit-count-note')).toHaveText(
		'該当する記録はありません（0件）。'
	);
	const notes = [
		page.getByText('保持ポリシー: 最大90日 / 最大100,000件'),
		page.getByText('新しい記録は「再読み込み」で取り込みます。'),
		page.locator('details').getByText('書き出しは監査ログに残ります。')
	];
	for (const note of notes) await expect(note).toBeHidden();
	// The description reaches the button although the fold is closed.
	await expect(page.getByRole('button', { name: 'CSVエクスポート' })).toHaveAccessibleDescription(
		/書き出しは監査ログに残ります。/
	);
	const summary = page.locator('summary', { hasText: '詳しく' });
	await summary.focus();
	await page.keyboard.press('Enter');
	for (const note of notes) await expect(note).toBeVisible();
	await page.keyboard.press('Enter');
	for (const note of notes) await expect(note).toBeHidden();
});

test('a failed audit log read stays visible outside the fold at 375px', async ({ page }) => {
	await page.setViewportSize({ width: 375, height: 812 });
	await serveAuditLog(page, 'fails');
	await page.goto('/audit-log');
	await expect(
		page.getByRole('alert').filter({ hasText: '監査ログを読み込めませんでした' })
	).toBeVisible();
	await expect(page.getByTestId('audit-count-note')).toHaveText('監査ログを読み込めていません。');
	await expect(page.getByRole('button', { name: '再読み込み', exact: true })).toBeEnabled();
	const overflow = () =>
		page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
	expect(await overflow()).toBeLessThanOrEqual(0);
	await page.locator('summary', { hasText: '詳しく' }).click();
	await expect(page.getByText('新しい記録は「再読み込み」で取り込みます。')).toBeVisible();
	expect(await overflow()).toBeLessThanOrEqual(0);
	// The open notes leave the grid usable.
	expect((await page.getByRole('grid').boundingBox())!.height).toBeGreaterThan(200);
});

// The left bar of a failed or selected row takes no width, and the detail names
// the stored values in words (an unknown one stays as it is).
test('failed and selected rows keep the columns in line', async ({ page }) => {
	const row = (id: number, result: string, resource: string, actorKind: string) => ({
		id,
		ts: '2026-12-19 01:00:00',
		actorUsername: 'sato',
		actorId: 2,
		actorRole: 'editor',
		actorKind,
		actorUid: null,
		action: 'update',
		resource,
		entityId: '1',
		detail: null,
		origin: 'rest',
		result
	});
	await serveAuditLog(page, [
		row(3, 'ok', 'items', 'account'),
		row(2, 'failed', 'users', 'grant:device_panel'),
		row(1, 'denied', 'orders', 'grant:commissioning')
	]);
	await page.goto('/audit-log');
	const cells = page.locator('[data-cell-field="ts"][role="gridcell"]');
	await expect(cells).toHaveCount(3);
	const xs = async () =>
		Promise.all([0, 1, 2].map(async (i) => (await cells.nth(i).boundingBox())!.x));
	const before = await xs();
	expect(new Set(before).size).toBe(1);
	const header = page.getByRole('columnheader', { name: '時刻' });
	expect((await header.boundingBox())!.x).toBe(before[0]);

	await cells.nth(2).click();
	expect(await xs()).toEqual(before);
	const detail = page.locator('section.detail');
	await expect(detail).toContainText('orders');
	await expect(detail).toContainText('grant:commissioning');
	await cells.nth(1).click();
	expect(await xs()).toEqual(before);
	await expect(detail).toContainText('ユーザー（users）');
	await expect(detail).toContainText('登録端末（device_panel）');
});
