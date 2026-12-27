/**
 * Issue #1356: the dashboard tells an administrator that there has been no
 * backup for too long. The server is stubbed; no screenshot is taken.
 */
import { expect, test, type Page } from '@playwright/test';

async function open(
	page: Page,
	{ role = 'admin', due = true, elapsedDays = 12 as number | null, fail = false } = {}
) {
	const state = { statusReads: 0 };
	await page.addInitScript(() => {
		sessionStorage.setItem('banto.auth.token', 'test');
		localStorage.setItem('banto.locale', 'ja');
	});
	await page.route('**/api/**', async (route) => {
		switch (new URL(route.request().url()).pathname) {
			case '/api/auth/check':
				return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
			case '/api/auth/identity':
				return route.fulfill({ json: { id: 'user', name: 'User', kind: 'account', role } });
			case '/api/auth/status':
				return route.fulfill({ json: { grants: {} } });
			case '/api/system/info':
				return route.fulfill({ json: { dbDialect: 'sqlite' } });
			case '/api/items/list':
				return route.fulfill({ json: { rows: [], totalCount: 0 } });
			case '/api/backups':
				return route.fulfill({ json: [] });
			case '/api/backups/pending-restore':
				return route.fulfill({ json: null });
			case '/api/backups/config':
				return route.fulfill({ json: { keepCount: null, reminderDays: 7 } });
			case '/api/backups/status':
				state.statusReads++;
				if (fail) return route.abort();
				return route.fulfill({
					json: {
						available: true,
						historyUnavailable: false,
						lastBackupAt: elapsedDays === null ? null : '2026-12-01 00:00:00',
						elapsedDays,
						reminderDays: 7,
						due
					}
				});
			case '/api/audit-log/config':
				return route.fulfill({ json: { retentionRows: 100000, retentionDays: 90 } });
			case '/api/events':
				return route.fulfill({ status: 204 });
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});
	await page.goto('/dashboard');
	await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeAttached();
	return state;
}

const reminder = (page: Page) => page.locator('.backup-reminder');

test('an administrator is told, and the link leads to the data settings', async ({ page }) => {
	await page.setViewportSize({ width: 320, height: 720 });
	await open(page);
	await expect(reminder(page).getByRole('status')).toHaveText(
		'最後のバックアップから 12 日たっています。'
	);
	// Narrow (400% of 1280px): nothing sticks out sideways.
	expect(
		await reminder(page).evaluate((box) => {
			const { left, right } = box.getBoundingClientRect();
			return left >= 0 && right <= document.documentElement.clientWidth;
		})
	).toBe(true);
	await reminder(page).getByRole('link', { name: '設定のデータ管理を開く' }).click();
	await expect(page).toHaveURL(/\/settings\/data$/);
	await expect(page.getByText('最後のバックアップ: 12 日前', { exact: false })).toBeVisible();
});

test('without any backup it says so', async ({ page }) => {
	await open(page, { elapsedDays: null });
	await expect(reminder(page)).toContainText('バックアップがまだありません。');
});

for (const [name, options] of [
	['nothing is due', { due: false }],
	['the read fails', { fail: true }]
] as const) {
	test(`nothing is shown when ${name}`, async ({ page }) => {
		const state = await open(page, options);
		await expect.poll(() => state.statusReads).toBe(1);
		await expect(reminder(page)).toHaveCount(0);
	});
}

test('a viewer is told nothing and asks nothing', async ({ page }) => {
	const state = await open(page, { role: 'viewer' });
	// The rows of `items` are in: the page has been up long enough to ask.
	await page.waitForLoadState('networkidle');
	await expect(reminder(page)).toHaveCount(0);
	expect(state.statusReads).toBe(0);
});
