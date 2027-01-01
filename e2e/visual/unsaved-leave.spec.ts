/**
 * Leaving a screen with unsaved input (`#lib/unsavedChanges.ts`): in-app moves
 * ask with the app's dialog and, once agreed, are made again; a reload keeps
 * the browser's prompt. No screenshot is taken.
 */
import { expect, test, type Page } from '@playwright/test';
import { primeThemeAndAuth } from './theme';

const ITEM = { id: 1, name: 'Bolt', price: 10, stock: 5, updatedAt: '2026-01-01', version: 3 };

/** Opens the item from the dashboard (so there is history to go back to) and edits it. */
async function edit(page: Page): Promise<{ prompts: string[]; finishSave: () => void }> {
	let finishSave = () => {};
	const saved = new Promise<void>((resolve) => (finishSave = resolve));
	const prompts: string[] = [];
	page.on('dialog', (dialog) => {
		prompts.push(dialog.type());
		void dialog.dismiss();
	});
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
					json: { id: '1', name: 'Admin', kind: 'account', role: 'admin' }
				});
			case '/api/auth/logout':
				return route.fulfill({ json: { success: true } });
			case '/api/events':
				return route.fulfill({ status: 204 });
			case '/api/items/list':
				return route.fulfill({ json: { rows: [ITEM], totalCount: 1 } });
			case '/api/items/1':
				if (route.request().method() !== 'GET') await saved;
				return route.fulfill({ json: ITEM });
			default:
				return route.fulfill({ status: 404, json: { kind: 'notFound', message: 'Not stubbed' } });
		}
	});
	await page.goto('/settings/appearance');
	await nav(page, '商品').click();
	await expect(page).toHaveURL(/\/items$/);
	await page.evaluate(() => {
		const link = document.body.appendChild(document.createElement('a'));
		link.href = '/items/1';
		link.click();
		link.remove();
	});
	await expect(name(page)).toHaveValue('Bolt');
	await name(page).fill('Bolt 2');
	return { prompts, finishSave };
}

const nav = (page: Page, label: string) =>
	page
		.getByRole('navigation', { name: '主要ナビゲーション' })
		.getByRole('link', { name: label, exact: true });
const name = (page: Page) => page.locator('[data-field="name"] input');
const question = (page: Page) =>
	page.getByRole('alertdialog', { name: '未保存の変更', exact: true });
const sendingQuestion = (page: Page) =>
	page.getByRole('alertdialog', { name: '送信の途中です', exact: true });
const answer = (page: Page, label: string) =>
	question(page).getByRole('button', { name: label, exact: true }).click();

test('a link asks in the app: stay keeps the input, and each later move asks again', async ({
	page
}) => {
	const { prompts } = await edit(page);
	for (const close of [() => answer(page, '編集に戻る'), () => page.keyboard.press('Escape')]) {
		await nav(page, '設定').click();
		await expect(question(page)).toBeVisible();
		await close();
		await expect(question(page)).toBeHidden();
		await expect(page).toHaveURL(/\/items\/1$/);
		await expect(name(page)).toHaveValue('Bolt 2');
	}
	await nav(page, '設定').click();
	await answer(page, '破棄して移動');
	await expect(page).toHaveURL(/\/settings\/appearance$/);
	await expect(question(page)).toHaveCount(0);
	// The agreement was for that one move: a new edit asks again.
	await page.goBack();
	await expect(name(page)).toHaveValue('Bolt');
	await name(page).fill('Bolt 3');
	await nav(page, '設定').click();
	await expect(question(page)).toBeVisible();
	expect(prompts).toEqual([]);
});

test('Back asks; agreeing walks the history, so Forward still returns to the form', async ({
	page
}) => {
	const { prompts } = await edit(page);
	const entries = await page.evaluate(() => history.length);
	await page.evaluate(() => history.back());
	await answer(page, '編集に戻る');
	await expect(page).toHaveURL(/\/items\/1$/);
	await expect(name(page)).toHaveValue('Bolt 2');
	await page.evaluate(() => history.back());
	await answer(page, '破棄して移動');
	await expect(page).toHaveURL(/\/items$/);
	expect(await page.evaluate(() => history.length)).toBe(entries);
	await page.goForward();
	await expect(page).toHaveURL(/\/items\/1$/);
	await expect(name(page)).toHaveValue('Bolt');
	expect(prompts).toEqual([]);
});

test('another move while the question is open replaces it: one dialog, the latest target', async ({
	page
}) => {
	const { prompts } = await edit(page);
	await nav(page, '設定').click();
	await expect(question(page)).toBeVisible();
	await page.evaluate(() => history.back());
	await page.waitForTimeout(300);
	await expect(question(page)).toHaveCount(1);
	await answer(page, '破棄して移動');
	await expect(page).toHaveURL(/\/items$/);
	expect(prompts).toEqual([]);
});

test('a save that finishes while the question is open is kept and closes it', async ({ page }) => {
	const { prompts, finishSave } = await edit(page);
	await page.getByRole('button', { name: '保存', exact: true }).click();
	await expect(name(page)).toBeDisabled();
	await nav(page, '設定').click();
	// The save is on its way: the question does not offer to discard it.
	await expect(sendingQuestion(page)).toContainText('すでに送信した操作は取り消せません');
	await expect(question(page)).toHaveCount(0);
	finishSave();
	await expect(sendingQuestion(page)).toHaveCount(0);
	await expect(page).toHaveURL(/\/items$/);
	expect(prompts).toEqual([]);
});

test('a save that finishes between "leave" and the move does not replace the chosen screen', async ({
	page
}) => {
	const { prompts, finishSave } = await edit(page);
	await page.getByRole('button', { name: '保存', exact: true }).click();
	await expect(name(page)).toBeDisabled();
	// Two entries back is the settings screen; the save would go to the list.
	await page.evaluate(() => history.go(-2));
	await expect(sendingQuestion(page)).toBeVisible();
	// Hold the walk that follows the answer, so the save surely ends inside the gap.
	await page.evaluate(() => {
		const go = history.go.bind(history);
		history.go = (delta) => {
			document.documentElement.dataset.walk = String(delta);
			addEventListener('test:walk', () => go(delta), { once: true });
		};
	});
	await sendingQuestion(page).getByRole('button', { name: '移動する', exact: true }).click();
	await expect(page.locator('html')).toHaveAttribute('data-walk', '-2');
	finishSave();
	await expect(page.getByText('保存しました')).toBeVisible();
	await expect(page).toHaveURL(/\/items\/1$/);
	await page.evaluate(() => dispatchEvent(new Event('test:walk')));
	await expect(page).toHaveURL(/\/settings\/appearance$/);
	expect(prompts).toEqual([]);
});

test('a reload keeps the browser prompt; logging out asks nothing', async ({ page }) => {
	const { prompts } = await edit(page);
	await page.evaluate(() => location.reload());
	await expect.poll(() => prompts).toEqual(['beforeunload']);
	await expect(name(page)).toHaveValue('Bolt 2');
	await expect(question(page)).toHaveCount(0);

	await page.getByRole('button', { name: 'ユーザーメニューを開く' }).click();
	await page.getByRole('menuitem', { name: 'ログアウト' }).click();
	await expect(page).toHaveURL(/\/login/);
	expect(prompts).toEqual(['beforeunload']);
});
