import { expect, test } from '@playwright/test';

// #1294. Exercise the production HTTP provider, session controller and route
// guard together. Only the server is simulated, including loss of its token
// table at restart. Leave browser storage intact across both reloads.
test('a registered terminal gets a fresh device session after restart and loses access on removal', async ({
	page
}) => {
	let registered = true;
	let current: string | undefined;
	const issued: string[] = [];
	const rejected: string[] = [];
	await page.addInitScript(() => localStorage.setItem('banto.locale', 'ja'));
	await page.route('**/api/**', async (route) => {
		const req = route.request();
		switch (new URL(req.url()).pathname) {
			case '/api/auth/check':
				return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
			case '/api/auth/status':
				return route.fulfill({
					json: { grants: registered ? { publicViewer: true, device_panel: true } : {} }
				});
			case '/api/auth/grant/device_panel':
				expect(req.method()).toBe('POST');
				expect(registered).toBe(true);
				current = 'panel-' + (issued.length + 1);
				issued.push(current);
				return route.fulfill({ json: { success: true, token: current } });
			case '/api/auth/identity': {
				const auth = req.headers().authorization;
				if (!current || auth !== 'Bearer ' + current) {
					rejected.push(auth);
					return route.fulfill({ status: 401, json: { kind: 'unauthorized' } });
				}
				return route.fulfill({
					json: { id: 'device:panel', name: 'panel', kind: 'device_panel', role: 'editor' }
				});
			}
			case '/api/events':
				return route.fulfill({ status: 204 });
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});

	const appearance = page.getByRole('heading', { name: '外観・言語' });
	await page.goto('/settings/account');
	await expect(appearance).toBeVisible();
	await expect(page.getByRole('link', { name: 'アカウント' })).toHaveCount(0);
	expect(issued).toEqual(['panel-1']);

	current = undefined;
	await page.reload();
	await expect(appearance).toBeVisible();
	expect(rejected).toContain('Bearer panel-1');
	expect(issued).toEqual(['panel-1', 'panel-2']);

	registered = false;
	current = undefined;
	await page.reload();
	await expect(page).toHaveURL(/\/login$/);
	await expect(page.getByRole('button', { name: 'ログイン', exact: true })).toBeVisible();
	expect(rejected).toContain('Bearer panel-2');
	expect(issued).toHaveLength(2);
});
