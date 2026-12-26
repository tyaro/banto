import { expect, test } from '@playwright/test';
import { filterButton } from '../grid-filter-button';

// A fixed zone: the picked LOCAL day goes out as the UTC text the server stores (#1346).
test.use({ timezoneId: 'Asia/Tokyo' });

// The live smoke covers the happy path. Exercise a fresh export reaching the
// limit after the screen loaded, without seeding thousands of real records.
test('audit CSV uses the current filters and refuses a partial download', async ({ page }) => {
	await page.addInitScript(() => {
		sessionStorage.setItem('banto.auth.token', 'admin-session');
		localStorage.setItem('banto.locale', 'ja');
	});
	let downloads = 0;
	page.on('download', () => downloads++);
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
				return route.fulfill({ json: { rows: [], totalCount: 0, asOfId: 1 } });
			case '/api/audit-log/export':
				return route.fulfill({ json: { rows: [], totalCount: 5001, limit: 5000 } });
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});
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
