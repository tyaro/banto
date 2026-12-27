import { expect, test, type Page } from '@playwright/test';

async function openData(page: Page, role = 'admin') {
	const row = {
		id: 'previous',
		finishedUtc: '2026-12-10 08:00:00',
		attachmentCount: null,
		payloadBytes: 1024
	};
	const state = {
		available: true,
		historyUnavailable: false,
		partialCount: 0,
		operation: null as null | { id: string; phase: string },
		history: [row] as (Omit<typeof row, 'attachmentCount'> & { attachmentCount: number | null })[],
		posts: 0,
		reads: 0,
		sqlite: 0,
		keep: { keepCount: null as number | null, reminderDays: 7 },
		saves: [] as unknown[],
		offline: false,
		conflict: false,
		lostReceipt: false
	};
	await page.addInitScript(() => {
		sessionStorage.setItem('banto.auth.token', 'test-admin');
		localStorage.setItem('banto.locale', 'ja');
	});
	await page.route('**/api/**', async (route) => {
		const path = new URL(route.request().url()).pathname;
		// The retention setting is shared with PostgreSQL, not a SQLite backup.
		if (
			path.startsWith('/api/backups') &&
			path !== '/api/backups/config' &&
			path !== '/api/backups/status'
		)
			state.sqlite++;
		switch (path) {
			case '/api/auth/check':
				return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
			case '/api/auth/identity':
				return route.fulfill({ json: { id: 'user', name: 'User', kind: 'account', role } });
			case '/api/auth/status':
				return route.fulfill({ json: { grants: {} } });
			case '/api/system/info':
				return route.fulfill({ json: { dbDialect: 'postgres' } });
			case '/api/postgres-backups': {
				if (route.request().method() === 'POST') {
					state.posts++;
					if (state.lostReceipt) {
						state.operation = { id: 'previous', phase: 'completed' };
						return route.abort();
					}
					state.operation = { id: 'new', phase: 'preparing' };
					if (state.conflict)
						return route.fulfill({
							status: 409,
							json: { kind: 'conflict', message: 'busy', current: { id: 'new' } }
						});
					return route.fulfill({ status: 202, json: state.operation });
				}
				state.reads++;
				if (state.offline) return route.abort();
				const { available, historyUnavailable, operation, history, partialCount } = state;
				return route.fulfill({
					json: { available, historyUnavailable, operation, history, partialCount }
				});
			}
			case '/api/backups/config': {
				if (route.request().method() === 'PUT') {
					const change = route.request().postDataJSON();
					state.saves.push(change);
					Object.assign(state.keep, change);
				}
				return route.fulfill({ json: state.keep });
			}
			case '/api/backups/status': {
				const last = state.history[0]?.finishedUtc ?? null;
				return route.fulfill({
					json: {
						available: state.available,
						historyUnavailable: state.historyUnavailable,
						lastBackupAt: last,
						elapsedDays: last === null ? null : 3,
						reminderDays: state.keep.reminderDays,
						due: false
					}
				});
			}
			case '/api/audit-log/config':
				return route.fulfill({ json: { retentionRows: 100000, retentionDays: 90 } });
			case '/api/events':
				return route.fulfill({ status: 204 });
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});
	await page.goto('/settings/data');
	return state;
}

test('PostgreSQL backup confirms, resumes and checks history before announcing completion', async ({
	page
}) => {
	const state = await openData(page);
	const start = page.getByRole('button', { name: '今すぐバックアップ' });
	await expect(page.getByText('添付機能なし', { exact: false })).toBeVisible();
	await start.press('Enter');
	await page.getByRole('button', { name: '作成する', exact: true }).press('Escape');
	await expect(start).toBeEnabled();
	expect(state.posts).toBe(0);
	await start.press('Enter');
	await page.getByRole('button', { name: '作成する', exact: true }).press('Enter');
	await expect(page.getByText('バックアップを準備中…')).toBeVisible();
	await expect(start).toBeDisabled();
	state.operation!.phase = 'dumping';
	await page.reload();
	await expect(page.getByText('データベースを保存中…')).toBeVisible();
	state.operation!.phase = 'completed';
	await expect(page.getByText(/バックアップの完了を確認できません/)).toBeVisible();
	state.history.unshift({
		id: 'new',
		finishedUtc: '2026-12-12 09:00:00',
		attachmentCount: 0,
		payloadBytes: 2048
	});
	await page.getByRole('button', { name: '状態を更新' }).click();
	await expect(page.getByText('サーバーの最新の処理')).toBeVisible();
	await expect(page.getByText('保存完了', { exact: true })).toBeVisible();
	await expect(page.getByText('今回の依頼')).toHaveCount(0);
	await expect(page.getByText(/添付 0 件/)).toBeVisible();
	expect(state.posts).toBe(1);
	expect(state.sqlite).toBe(0);
});

test('another administrator’s failed job cannot replace the accepted backup after a transient read error', async ({
	page
}) => {
	const state = await openData(page);
	await page.getByRole('button', { name: '今すぐバックアップ' }).click();
	await page.getByRole('button', { name: '作成する', exact: true }).click();
	const own = page.locator('.backup-info').filter({ hasText: '今回の依頼' });
	const server = page.locator('.backup-info').filter({ hasText: 'サーバーの最新の処理' });
	await expect(own).toContainText('バックアップを準備中');
	state.offline = true;
	await expect(page.getByText(/状態を取得できません/)).toBeVisible();
	state.history.unshift({ ...state.history[0], id: 'new' });
	state.operation = { id: 'other', phase: 'dumping' };
	state.offline = false;
	await expect(own).toContainText('バックアップを作成しました');
	await expect(server).toContainText('データベースを保存中');
	state.operation.phase = 'failed';
	await expect(server).toContainText('作成に失敗しました');
	await expect(own).toContainText('バックアップを作成しました');
	await expect(own).toContainText('new');
	expect(state.posts).toBe(1);
});

test('PostgreSQL backup distinguishes contention, audit, history and connectivity errors', async ({
	page
}) => {
	const state = await openData(page);
	const refresh = page.getByRole('button', { name: '状態を更新' });
	const start = page.getByRole('button', { name: '今すぐバックアップ' });
	state.conflict = true;
	await start.click();
	await page.getByRole('button', { name: '作成する', exact: true }).click();
	await expect(page.getByText(/別のバックアップが進行中/)).toBeVisible();
	state.operation!.phase = 'auditUnconfirmed';
	state.historyUnavailable = true;
	await expect(page.getByText(/監査記録を確認できません/)).toBeVisible();
	await expect(page.getByText(/保存履歴を取得できません/)).toBeVisible();
	await expect(page.getByText(/保存済みのバックアップはありません/)).toHaveCount(0);
	state.historyUnavailable = false;
	state.partialCount = 1;
	state.operation!.phase = 'interrupted';
	await refresh.click();
	await expect(page.getByText(/作成が中断/)).toBeVisible();
	await expect(page.getByText(/未完了のデータが 1 件/)).toBeVisible();
	await expect(page.getByText(/前回の成功日時/)).toBeVisible();
	state.offline = true;
	await refresh.click();
	await expect(page.getByText(/状態を取得できません/)).toBeVisible();
	await expect(start).toBeDisabled();
	state.offline = false;
	state.available = false;
	await refresh.click();
	await expect(page.getByText(/バックアップを利用できません/)).toBeVisible();
	await expect(start).toHaveCount(0);
	expect(state.posts).toBe(1);
});

test('a lost receipt never replays creation or attributes a previous success to this request', async ({
	page
}) => {
	const state = await openData(page);
	state.lostReceipt = true;
	await page.getByRole('button', { name: '今すぐバックアップ' }).click();
	await page.getByRole('button', { name: '作成する', exact: true }).click();
	await expect(page.getByText(/作成要求の結果を確認できません/)).toBeVisible();
	await page.getByRole('button', { name: '状態を更新' }).click();
	await expect(page.getByRole('button', { name: '今すぐバックアップ' })).toBeEnabled();
	await expect(page.getByText('バックアップを作成しました')).toHaveCount(0);
	expect(state.posts).toBe(1);
});

test('a PostgreSQL backup is deleted only after confirmation', async ({ page }) => {
	const state = await openData(page);
	const deleted: string[] = [];
	await page.route('**/api/postgres-backups/*', async (route) => {
		deleted.push(`${route.request().method()} ${new URL(route.request().url()).pathname}`);
		state.history = [];
		await route.fulfill({ status: 204 });
	});
	const remove = page.getByRole('button', { name: '削除: 2026-12-10 08:00:00 UTC (previous)' });
	const dialog = page.getByRole('alertdialog', { name: 'バックアップの削除' });
	await remove.click();
	await expect(dialog).toContainText('previous');
	await dialog.getByRole('button', { name: 'キャンセル' }).click();
	expect(deleted).toEqual([]);
	await remove.click();
	await dialog.getByRole('button', { name: '削除', exact: true }).click();
	await expect(page.getByText(/保存済みのバックアップはありません/)).toBeVisible();
	expect(deleted).toEqual(['DELETE /api/postgres-backups/previous']);
});

test('the number of PostgreSQL backups to keep is saved', async ({ page }) => {
	const state = await openData(page);
	const field = page.getByLabel('残す数（0=無制限）');
	await expect(field).toHaveValue('0');
	await field.fill('3');
	await page.getByRole('button', { name: 'バックアップの設定を保存' }).click();
	await expect(page.getByText('バックアップの設定を保存しました')).toBeVisible();
	expect(state.keep).toEqual({ keepCount: 3, reminderDays: 7 });
	// Issue #1356: the card says how old the newest set is.
	await expect(page.getByText('最後のバックアップ: 3 日前', { exact: false })).toBeVisible();
	expect(state.saves).toEqual([{ keepCount: 3 }]);

	// Another administrator keeps more now; this screen still shows 3. Saving
	// the days alone must not bring the 3 back.
	state.keep.keepCount = 100;
	await page.getByLabel('知らせるまでの日数（0=知らせない）').fill('14');
	await page.getByRole('button', { name: 'バックアップの設定を保存' }).click();
	await expect(field).toHaveValue('100');
	expect(state.saves[1]).toEqual({ reminderDays: 14 });
	expect(state.keep).toEqual({ keepCount: 100, reminderDays: 14 });
});

test('a viewer cannot open the PostgreSQL backup controls', async ({ page }) => {
	const state = await openData(page, 'viewer');
	await expect(page).not.toHaveURL(/\/settings\/data$/);
	await expect(page.getByRole('button', { name: '今すぐバックアップ' })).toHaveCount(0);
	expect(state.reads).toBe(0);
});
