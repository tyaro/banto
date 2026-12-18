import { expect, test, type Page } from '@playwright/test';

async function openAccount(page: Page, role = 'admin', enabled = true) {
	const state = { requests: 0, revocations: 0 };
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
				return route.fulfill({ json: { id: 'account', name: 'Operator', kind: 'account', role } });
			case '/api/auth/status':
				return route.fulfill({ json: { grants: {} } });
			case '/api/events':
				return route.fulfill({ status: 204 });
			case '/api/machine-tokens':
				state.requests++;
				if (req.method() === 'POST') {
					const input = req.postDataJSON();
					expect(input).toEqual({
						name: 'Reports',
						role: 'viewer',
						expiresAt: Date.parse('2099-01-02T03:04Z') / 1000
					});
					return route.fulfill({
						json: {
							token: 'shown-once',
							info: { ...input, id: '1', revoked: false, lastUsedAt: null }
						}
					});
				}
				return route.fulfill({ json: { enabled, tokens: [] } });
			case '/api/machine-tokens/1':
				expect(req.method()).toBe('DELETE');
				state.revocations++;
				return route.fulfill({ status: 204 });
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});
	await page.goto('/settings/account');
	await expect(page.getByRole('heading', { name: 'パスワード変更' })).toBeVisible();
	return state;
}

test('admin issues a viewer token with UTC expiry, sees it once and confirms revocation', async ({
	page
}) => {
	const state = await openAccount(page);
	await page.getByLabel('トークン名', { exact: true }).fill('Reports');
	await page.getByLabel('有効期限（UTC、任意）').fill('2099-01-02T03:04');
	await page.getByRole('button', { name: '発行する' }).click();
	const secret = page.getByLabel(/今ここでトークンをコピー/);
	await expect(secret).toHaveValue('shown-once');
	await page.getByText('閉じる', { exact: true }).click();
	await expect(secret).toHaveCount(0);
	const revoke = page.getByRole('button', { name: '失効させる Reports' });
	await revoke.click();
	await page.getByRole('button', { name: '失効させる', exact: true }).click();
	await expect(page.getByText('失効済み', { exact: true })).toBeVisible();
	expect(state.revocations).toBe(1);
});

test('viewer has no machine-token controls or requests', async ({ page }) => {
	const state = await openAccount(page, 'viewer');
	await expect(page.getByRole('heading', { name: '機械用 API トークン' })).toHaveCount(0);
	expect(state.requests).toBe(0);
});

test('disabled machine-token management is hidden', async ({ page }) => {
	const state = await openAccount(page, 'admin', false);
	await expect.poll(() => state.requests).toBeGreaterThan(0);
	await expect(page.getByRole('heading', { name: '機械用 API トークン' })).toHaveCount(0);
});
