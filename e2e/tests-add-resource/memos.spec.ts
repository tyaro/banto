/**
 * `"trash": true` で生成した `memos` の E2E（Issue #1361）。
 *
 * 前提は orders.spec.ts と同じ: このスペックは **生成後のコピーでだけ動く**。`memos` は生成器
 * （scripts/fixtures/add-resource/memos.json）が作るリソースで、素のリポジトリには無い。
 * CI の template-acceptance `add-resource` ジョブが、生成→ビルド→`pnpm e2e:add-resource` の
 * 順で走らせる。
 *
 * 見るのは「生成したリソースの削除が、画面から元に戻せる」ことだけ: フォームで 1 件作成 →
 * その行を開いて削除（確認は出ない）→ 通知の「元に戻す」→ 同じ行が一覧に戻る。
 * 待ちは locator の auto-retry と応答待ちのみ（sleep なし）。
 */
import { expect, test } from '@playwright/test';
import { loginAsFirstAdmin } from '../first-admin';

// フィクスチャ（scripts/fixtures/add-resource/memos.json）の ja ラベル。
const RESOURCE_LABEL = 'メモ';
const FIELD_SUBJECT = '件名';
const FIELD_PRIORITY = '優先度';
const FIELD_WRITTEN_ON = '記入日';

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
