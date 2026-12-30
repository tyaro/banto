/**
 * `"trash": true` で生成した `memos` の E2E（Issue #1361）。
 *
 * 前提は orders.spec.ts と同じ: このスペックは **生成後のコピーでだけ動く**。`memos` は生成器
 * （scripts/fixtures/add-resource/memos.json）が作るリソースで、素のリポジトリには無い。
 * CI の template-acceptance `add-resource` ジョブが、生成→ビルド→`pnpm e2e:add-resource` の
 * 順で走らせる。
 *
 * 見るのは 2 つ:
 * - 生成したリソースの削除が、画面から元に戻せる: フォームで 1 件作成 → その行を開いて削除
 *   （確認は出ない）→ 通知の「元に戻す」→ 同じ行が一覧に戻る。
 * - `"bulkEdit"` で指定した欄を、一覧の「まとめて編集」で変えられる（Issue #1362）: 選んだ行の
 *   優先度を同じ値にし、期日を空にする。送らなかった欄はそのまま残る。
 * 待ちは locator の auto-retry と応答待ちのみ（sleep なし）。
 */
import { expect, test } from '@playwright/test';
import { loginAsFirstAdmin } from '../first-admin';

// フィクスチャ（scripts/fixtures/add-resource/memos.json）の ja ラベル。
const RESOURCE_LABEL = 'メモ';
const FIELD_SUBJECT = '件名';
const FIELD_PRIORITY = '優先度';
const FIELD_WRITTEN_ON = '記入日';
// ラベルを書いていない欄は、列名から作った名前になる（dueOn -> Due On）。
const FIELD_DUE_ON = 'Due On';

const SUBJECT = `E2Eメモ-${Date.now()}`;

test('生成した memos: 画面で消した 1 件を「元に戻す」で一覧に戻せる', async ({ page }) => {
	await loginAsFirstAdmin(page);

	await page
		.getByRole('navigation', { name: '主要ナビゲーション' })
		.getByRole('link', { name: RESOURCE_LABEL, exact: true })
		.click();
	await expect(page).toHaveURL(/\/memos$/);
	await expect(page.getByRole('grid')).toBeVisible();

	// フォームで 1 件作る。作った行の id は、保存の応答から読む。
	await page.locator('[data-empty-action="create"]').click();
	await expect(page).toHaveURL(/\/memos\/new$/);
	await page.getByLabel(FIELD_SUBJECT).fill(SUBJECT);
	await page.getByLabel(FIELD_PRIORITY).fill('3');
	await page.getByLabel(FIELD_WRITTEN_ON).fill('2026-01-15');
	const saved = page.waitForResponse(
		(response) =>
			new URL(response.url()).pathname === '/api/memos' && response.request().method() === 'POST'
	);
	await page.getByRole('button', { name: '保存' }).click();
	const created = (await (await saved).json()) as { id: number; version: number };
	await expect(page).toHaveURL(/\/memos$/);
	const row = page.getByRole('row').filter({ hasText: SUBJECT });
	await expect(row).toBeVisible();

	// 詳細を開く。「ごみ箱を使うリソース」の答え（/api/trash/resources）が届いてから消す
	// （届く前に押すと、今までどおり確認が出る）。
	const answered = page.waitForResponse(
		(response) => new URL(response.url()).pathname === '/api/trash/resources'
	);
	await page.goto(`/memos/${created.id}`);
	await answered;
	await expect(page.getByLabel(FIELD_SUBJECT)).toHaveValue(SUBJECT);
	await page.locator('.form-panel').getByRole('button', { name: '削除', exact: true }).click();

	// 確認なしで消えて一覧へ戻り、通知に「元に戻す」が出る。行は一覧から消えている。
	await expect(page).toHaveURL(/\/memos$/);
	await expect(page.getByRole('alertdialog', { name: '削除の確認' })).toHaveCount(0);
	const toast = page
		.locator('.toast')
		.filter({ has: page.getByText('削除しました', { exact: true }) });
	await expect(toast).toBeVisible();
	await expect(row).toHaveCount(0);

	// 「元に戻す」で、同じ行（id も版も同じ）が一覧に戻る。
	await toast.getByRole('button', { name: '元に戻す', exact: true }).click();
	await expect(page.getByText('元に戻しました', { exact: true })).toBeVisible();
	await expect(row).toBeVisible();
	const restored = await page.evaluate(async (id) => {
		const token =
			localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
		const response = await fetch(`/api/memos/${id}`, {
			headers: { 'X-Banto-Client': 'banto', Authorization: `Bearer ${token}` }
		});
		return { status: response.status, body: (await response.json()) as Record<string, unknown> };
	}, created.id);
	expect(restored.status).toBe(200);
	expect(restored.body).toMatchObject({ id: created.id, version: created.version });
});

test('生成した memos: 「まとめて編集」で、選んだ行の優先度を変え、期日を空にできる', async ({
	page
}) => {
	await loginAsFirstAdmin(page);
	await page.goto('/memos');
	await expect(page.getByRole('grid')).toBeVisible();

	// 画面と同じセッションで、行を作り、結果を読む。
	const api = (method: string, path: string, body?: unknown) =>
		page.evaluate(
			async ({ method, path, body }) => {
				const token =
					localStorage.getItem('banto.auth.token') ?? sessionStorage.getItem('banto.auth.token');
				const response = await fetch(path, {
					method,
					headers: {
						'Content-Type': 'application/json',
						'X-Banto-Client': 'banto',
						Authorization: `Bearer ${token}`
					},
					body: body === undefined ? undefined : JSON.stringify(body)
				});
				return {
					status: response.status,
					body: (await response.json()) as Record<string, unknown>
				};
			},
			{ method, path, body }
		);
	const ids: number[] = [];
	for (const suffix of ['A', 'B']) {
		const created = await api('POST', '/api/memos', {
			subject: `E2Eまとめて編集-${Date.now()}-${suffix}`,
			body: `本文 ${suffix}`,
			priority: 2,
			pages: 7,
			writtenOn: '2026-01-15',
			dueOn: '2026-03-01'
		});
		expect(created.status).toBe(200);
		ids.push(created.body.id as number);
	}

	// 一覧の全部の行を選ぶ（前のテストの行も入る。件数は帯から読む）。
	await page.goto('/memos');
	const bar = page.getByRole('group', { name: '一括操作' });
	const headerBox = page
		.getByRole('grid')
		.first()
		.getByRole('checkbox', { name: /をすべて選択/ });
	await expect(async () => {
		if (!(await headerBox.isChecked())) await headerBox.click({ timeout: 1000 });
		await expect(bar).toContainText(/\d+件を選択中/, { timeout: 1000 });
	}).toPass({ timeout: 30_000 });
	const count = Number(((await bar.textContent()) ?? '').match(/(\d+)件を選択中/)?.[1]);
	expect(count).toBeGreaterThanOrEqual(2);

	// 優先度に値を入れ、期日はチェックだけ付けて空のままにする（= 空にする）。
	await bar.getByRole('button', { name: 'まとめて編集' }).click();
	const dialog = page.getByRole('dialog', { name: 'まとめて編集' });
	await dialog.getByRole('checkbox', { name: FIELD_PRIORITY }).check();
	await dialog.getByRole('spinbutton', { name: FIELD_PRIORITY }).fill('5');
	await dialog.getByRole('checkbox', { name: FIELD_DUE_ON }).check();
	const sent = page.waitForRequest(
		(request) => new URL(request.url()).pathname === '/api/memos/bulk-update'
	);
	await dialog.getByRole('button', { name: `${count}件を更新` }).click();
	// 送るのは選んだ欄だけ。空にする欄は null。
	expect(((await sent).postDataJSON() as { changes: unknown }).changes).toEqual({
		priority: 5,
		dueOn: null
	});
	await expect(page.getByText(`${count}件を更新しました`, { exact: true })).toBeVisible();
	await expect(dialog).toBeHidden();

	// 指定した欄だけが変わり、版が 1 つ上がる。送らなかった欄はそのまま。
	for (const [index, id] of ids.entries()) {
		const after = await api('GET', `/api/memos/${id}`);
		expect(after.status).toBe(200);
		expect(after.body).toMatchObject({
			body: `本文 ${index === 0 ? 'A' : 'B'}`,
			priority: 5,
			pages: 7,
			writtenOn: '2026-01-15',
			dueOn: null,
			version: 2
		});
	}
});
