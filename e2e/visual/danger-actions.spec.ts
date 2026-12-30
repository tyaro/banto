/**
 * Where a destructive action sits and what it looks like: in data management the
 * red fill is only on the confirmation's button and delete is away from restore;
 * in the session list only "all devices" is marked as dangerous; and a toast
 * stands above the grid's bulk bar. No screenshot is taken.
 */
import { readFileSync } from 'node:fs';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeThemeAndAuth } from './theme';

const BACKUP = {
	fileName: 'banto-20261231-090000.sqlite3',
	sizeBytes: 1_048_576,
	createdAt: '2026-12-31 09:00:00',
	attachmentCount: 3
};

async function openSettings(page: Page, path: string): Promise<void> {
	await page.addInitScript(() => {
		sessionStorage.setItem('banto.auth.token', 'test-admin');
		localStorage.setItem('banto.locale', 'ja');
	});
	const session = {
		id: 's1',
		username: 'sato',
		accountId: 2,
		displayName: '佐藤',
		role: 'editor',
		kind: 'account',
		startedAt: '2026-12-31 08:00:00',
		lastActiveAt: '2026-12-31 09:00:00',
		remembered: false,
		ip: '192.168.1.20',
		current: false
	};
	const answers: Record<string, unknown> = {
		'/api/auth/identity': { id: 'admin', name: 'Admin', kind: 'account', role: 'admin' },
		'/api/auth/status': { grants: {} },
		'/api/system/info': { dbDialect: 'sqlite' },
		'/api/backups': [BACKUP],
		'/api/backups/pending-restore': null,
		'/api/backups/config': { keepCount: null, reminderDays: 7 },
		'/api/backups/status': {
			available: true,
			historyUnavailable: false,
			lastBackupAt: BACKUP.createdAt,
			elapsedDays: 0,
			reminderDays: 7,
			due: false
		},
		'/api/audit-log/config': { retentionRows: 100000, retentionDays: 90 },
		'/api/sessions': { sessions: [session, { ...session, id: 's2' }], publicViewers: 0 }
	};
	await page.route('**/api/**', async (route) => {
		const name = new URL(route.request().url()).pathname;
		if (name === '/api/auth/check')
			return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
		if (name === '/api/events') return route.fulfill({ status: 204 });
		return route.fulfill({
			json: name in answers ? answers[name] : { value: null, revision: '0' }
		});
	});
	await page.goto(path);
}

async function box(locator: Locator) {
	const found = await locator.boundingBox();
	if (!found) throw new Error('no layout');
	return found;
}

for (const width of [1280, 390]) {
	test(`data management (${width}px): delete is away from restore, the red fill is the confirmation's`, async ({
		page
	}) => {
		await page.setViewportSize({ width, height: 900 });
		await openSettings(page, '/settings/data');
		const restore = page.getByRole('button', { name: 'このバックアップからリストア' });
		const remove = page.getByRole('button', { name: `削除: ${BACKUP.fileName}` });
		await expect(remove).toBeVisible();
		await expect(page.locator('.banto-btn--danger')).toHaveCount(0);

		const [a, b] = [await box(restore), await box(remove)];
		const apartAcross = b.x - (a.x + a.width);
		const apartDown = b.y - (a.y + a.height);
		expect(apartAcross >= 24 || apartDown >= 8).toBe(true);
		// At the right end of its row.
		const row = await box(page.locator('.backup-list li'));
		expect(row.x + row.width - (b.x + b.width)).toBeLessThan(20);

		for (const [trigger, confirm] of [
			[restore, 'リストアを予約'],
			[remove, '削除']
		] as const) {
			await trigger.click();
			const dialog = page.getByRole('alertdialog');
			await expect(dialog.getByRole('button', { name: confirm, exact: true })).toHaveClass(
				/banto-btn--danger/
			);
			await dialog.getByRole('button', { name: 'キャンセル' }).click();
			await expect(dialog).toHaveCount(0);
		}
		// Restoring from a file is confirmed too.
		await page.getByLabel('ファイルからリストア').setInputFiles({
			name: 'other.sqlite3',
			mimeType: 'application/octet-stream',
			buffer: Buffer.from('x')
		});
		await expect(page.getByRole('alertdialog').locator('.banto-btn--danger')).toBeVisible();
		await page.getByRole('alertdialog').getByRole('button', { name: 'キャンセル' }).click();

		// The long explanation is folded; when a restore applies stays in view.
		await expect(page.getByText('次回起動時に適用します。')).toBeVisible();
		await expect(page.getByText(/オンラインバックアップを作成します/)).toBeHidden();
	});
}

test('sessions: no red fill in the rows, "all devices" is marked as dangerous', async ({
	page
}) => {
	await openSettings(page, '/settings/security');
	const one = page.getByRole('button', { name: /をログアウトさせる$/ }).first();
	const all = page.locator('.sessions-card .end-all').first();
	await expect(all).toBeVisible();
	await expect(page.locator('.sessions-card .banto-btn--danger')).toHaveCount(0);
	await expect(one).toHaveClass(/banto-btn--secondary/);
	const colour = (locator: Locator) => locator.evaluate((el) => getComputedStyle(el).color);
	expect(await colour(all)).not.toBe(await colour(page.locator('[data-sessions-refresh]')));
	await all.click();
	await expect(page.getByRole('alertdialog').locator('.banto-btn--danger')).toBeVisible();
});

// 320px: the bar wraps.
for (const width of [1280, 390, 320]) {
	test(`a toast stands above the bulk bar (${width}px)`, async ({ page }) => {
		await page.setViewportSize({ width, height: 800 });
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await page.goto('/items');
		const boxes = page.getByRole('checkbox', { name: /を選択$/ });
		const bar = page.getByRole('group', { name: '一括操作' });
		await expect(async () => {
			if (!(await boxes.nth(0).isChecked())) await boxes.nth(0).click();
			await expect(bar).toBeVisible({ timeout: 2_000 });
		}).toPass();
		await bar.getByRole('button', { name: '1件を削除' }).click();
		await page.getByRole('alertdialog').getByRole('button', { name: '削除', exact: true }).click();
		const toast = page.locator('.toast-host .toast').first();
		await expect(toast).toBeVisible();
		await expect(bar).toHaveCount(0);
		const bottomGap = () =>
			toast.evaluate((el) => window.innerHeight - el.getBoundingClientRect().bottom);
		const atRest = await bottomGap();

		await boxes.nth(0).click();
		await expect(bar).toBeVisible();
		await expect
			.poll(async () => {
				const [t, b] = [await box(toast), await box(bar)];
				return b.y - (t.y + t.height);
			})
			.toBeGreaterThanOrEqual(0);
		// The bar's own button takes the click.
		await bar.getByRole('button', { name: '選択を解除' }).click({ trial: true });

		await bar.getByRole('button', { name: '選択を解除' }).click();
		await expect(bar).toHaveCount(0);
		await expect.poll(bottomGap).toBeCloseTo(atRest, 0);

		// Leaving the screen with rows selected leaves nothing behind.
		await boxes.nth(0).click();
		await expect(bar).toBeVisible();
		await page.goBack();
		await expect(bar).toHaveCount(0);
		await expect
			.poll(() =>
				page.evaluate(() =>
					document.documentElement.style.getPropertyValue('--banto-toast-avoid-bottom')
				)
			)
			.toBe('');
	});
}

// A low screen: what the grid reserves for a bar near the middle, and an app's own offset.
for (const [name, variable] of [
	['a bar near the middle', '--banto-toast-avoid-bottom'],
	['a high offset of the app', '--banto-toast-bottom']
] as const) {
	test(`many toasts stay on the screen above ${name}`, async ({ page }) => {
		await page.setViewportSize({ width: 800, height: 420 });
		await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
		await page.goto('/ui-demo');
		const copy: Record<string, string> = JSON.parse(
			readFileSync(new URL('../../apps/admin-template/messages/ja.json', import.meta.url), 'utf8')
		);
		const push = (key: string) =>
			page.getByRole('button', { name: copy[`uiDemo.toast.${key}`], exact: true });
		await push('error').scrollIntoViewIfNeeded();
		await page.evaluate((v) => document.documentElement.style.setProperty(v, '230px'), variable);
		// Dispatched, so that a toast over a button does not matter.
		for (const key of ['error', 'warning', 'success', 'info'])
			await push(key).dispatchEvent('click');
		const host = page.locator('.toast-host');
		await expect(host.locator('.toast')).toHaveCount(4);
		for (const region of ['alert', 'status'] as const) {
			const newest = host.getByRole(region).locator('.toast').last();
			await expect
				.poll(async () => {
					const { y, height } = await box(newest);
					return y >= 0 && y + height <= 420 - 230 + 1;
				})
				.toBe(true);
			await newest.locator('.close').click({ trial: true });
		}
		expect((await box(host)).y).toBeGreaterThanOrEqual(0);
	});
}
