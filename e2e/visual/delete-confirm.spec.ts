/**
 * The delete confirmation names the record that is deleted: while a save is
 * under way there is no delete, and afterwards both the name and the version
 * are the saved ones. No screenshot is taken.
 */
import { expect, test } from '@playwright/test';
import { primeThemeAndAuth } from './theme';

test('a delete waits for the save under way, then names and sends the saved record', async ({
	page
}) => {
	let item = { id: 1, name: 'Bolt', price: 10, stock: 5, updatedAt: '2026-01-01', version: 3 };
	let release = () => {};
	const held = new Promise<void>((resolve) => (release = resolve));
	const deletes: string[] = [];
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.addInitScript(() => {
		localStorage.setItem('banto.locale', 'ja');
		sessionStorage.setItem('banto.auth.token', 'stubbed');
	});
	await page.route('**/api/**', async (route) => {
		const request = route.request();
		const url = new URL(request.url());
		if (url.pathname === '/api/auth/check') return route.fulfill({ json: { ok: true } });
		if (url.pathname === '/api/auth/status') return route.fulfill({ json: { grants: {} } });
		if (url.pathname === '/api/auth/identity')
			return route.fulfill({
				json: { id: 'admin', name: 'Admin', kind: 'account', role: 'admin' }
			});
		if (url.pathname === '/api/events') return route.fulfill({ status: 204 });
		if (url.pathname === '/api/items/1') {
			if (request.method() === 'PUT') {
				await held;
				item = { ...item, ...request.postDataJSON(), version: 4 };
			}
			if (request.method() === 'DELETE') {
				deletes.push(url.search + (request.postData() ?? ''));
				return route.fulfill({ status: 204 });
			}
			return route.fulfill({ json: item });
		}
		return route.fulfill({ status: 404, json: { kind: 'notFound', message: 'Not stubbed' } });
	});
	await page.goto('/items/1');
	const name = page.getByRole('textbox', { name: '商品名' });
	await expect(name).toHaveValue('Bolt');
	await name.fill('Nut');
	const remove = page.getByRole('button', { name: '削除', exact: true });
	await expect(remove).toBeEnabled();
	await page.getByRole('button', { name: '保存', exact: true }).click();
	await expect(remove).toBeDisabled();
	release();
	// A save goes back to the list: open the record again.
	await expect(page).toHaveURL(/\/items$/);
	await page.goto('/items/1');
	await expect(remove).toBeEnabled();
	await remove.click();
	const confirm = page.getByRole('alertdialog');
	await expect(confirm.getByText(/「Nut」を削除しますか？/)).toBeVisible();
	await confirm.getByRole('button', { name: '削除', exact: true }).click();
	await expect.poll(() => deletes.length).toBe(1);
	expect(deletes[0]).toBe('?version=4');
});
