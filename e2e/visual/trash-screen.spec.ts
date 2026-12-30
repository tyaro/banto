import { expect, test, type Page, type Route } from '@playwright/test';

/**
 * The trash screen where a real server cannot easily be brought (#1361): an
 * answer cut off after the work was done, a list that changes while it is
 * read, more rows than one request takes. The live smoke (3j) covers the rest.
 */
interface TrashStub {
	/** Rows in the trash, as the next list request sees it. */
	total: number;
	/** The purge / restore requests' bodies. */
	sent: string[];
	answer: (route: Route) => Promise<void>;
	/** Row ids another client has taken out of the trash since. */
	gone?: number[];
	/** The next list requests fail. */
	listFails?: boolean;
	/** Set while the page listens: tells it, once, that the trash changed. */
	announce?: () => void;
}

const trashRow = (id: number) => ({
	id,
	resource: 'items',
	resourceId: String(id),
	title: `消した商品 ${id}`,
	deletedAt: '2026-12-16T00:00:00Z',
	deletedBy: 'Admin',
	purgeAfter: '2027-01-15T00:00:00Z'
});

async function openTrash(page: Page, stub: TrashStub): Promise<void> {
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
				return route.fulfill({
					json: { id: 'account', name: 'Operator', kind: 'account', role: 'admin' }
				});
			case '/api/auth/status':
				return route.fulfill({ json: { grants: {} } });
			case '/api/events':
				await new Promise<void>((resolve) => (stub.announce = resolve));
				return route.fulfill({
					contentType: 'text/event-stream',
					body: 'data: {"kind":"resource_changed","resource":"trash"}\n\n'
				});
			case '/api/trash/resources':
				return route.fulfill({ json: { resources: ['items'] } });
			case '/api/trash/list': {
				const { offset, limit } = req.postDataJSON().pagination;
				if (stub.listFails) return route.fulfill({ status: 500, json: { kind: 'other' } });
				const gone = stub.gone ?? [];
				const ids = Array.from({ length: stub.total }, (_, i) => i + 1);
				const left = ids.filter((id) => !gone.includes(id));
				const rows = left.slice(offset, offset + limit).map(trashRow);
				return route.fulfill({ json: { rows, totalCount: left.length } });
			}
			case '/api/trash/purge':
			case '/api/items/restore':
				stub.sent.push(req.postData() ?? '');
				return stub.answer(route);
			default:
				return route.fulfill({ json: { value: null, revision: '0' } });
		}
	});
	await page.goto('/trash');
	await expect(page.getByTestId('trash-count')).toHaveText(
		`${stub.total.toLocaleString('ja-JP')}件`
	);
}

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const cutOff = (route: Route) =>
	route.fulfill({ status: 200, contentType: 'application/json', body: '{"purged":' });

async function selectFirst(page: Page): Promise<void> {
	await page
		.getByRole('row')
		.filter({ hasText: '消した商品 1' })
		.getByRole('checkbox')
		.first()
		.click();
}

test('an answer cut off after the work was done is neither a success nor a failure', async ({
	page
}) => {
	const stub: TrashStub = { total: 3, sent: [], answer: cutOff };
	await openTrash(page, stub);
	await selectFirst(page);
	await button(page, '元に戻す').click();
	await expect(page.getByText(/元に戻せたか分かりません/).first()).toBeVisible();
	await button(page, '完全に消す').click();
	await page.getByRole('alertdialog').getByRole('button', { name: '完全に消す' }).click();
	await expect(page.getByText(/完全に消せたか分かりません/).first()).toBeVisible();
	await expect(page.getByText(/元に戻せませんでした|完全に消せませんでした/)).toHaveCount(0);
	// Never sent again by itself.
	expect(stub.sent).toHaveLength(2);
});

test('a row is deleted forever with the keyboard alone', async ({ page }) => {
	const stub: TrashStub = {
		total: 2,
		sent: [],
		answer: async (route) => {
			stub.total = 1;
			await route.fulfill({ json: { purged: 1, attachmentsPending: 0 } });
		}
	};
	await openTrash(page, stub);
	const grid = page.getByRole('grid', { name: 'ごみ箱の一覧' });
	await grid.focus();
	await page.keyboard.press('Space');
	const purge = button(page, '完全に消す');
	await expect(purge).toBeVisible();
	for (let i = 0; i < 10; i++) {
		if (await purge.evaluate((el) => el === document.activeElement)) break;
		await page.keyboard.press('Tab');
	}
	await expect(purge).toBeFocused();
	await page.keyboard.press('Enter');
	const confirm = page.getByRole('alertdialog').getByRole('button', { name: '完全に消す' });
	for (let i = 0; i < 5; i++) {
		if (await confirm.evaluate((el) => el === document.activeElement)) break;
		await page.keyboard.press('Tab');
	}
	await expect(confirm).toBeFocused();
	await page.keyboard.press('Enter');
	await expect(page.getByText('1件を完全に消しました').first()).toBeVisible();
	expect(stub.sent).toEqual(['{"trashIds":[1]}']);
	await expect(page.getByTestId('trash-count')).toHaveText('1件');
	await expect(grid).toBeFocused();
});

test('nothing can be restored or deleted from a list that changed while it was read', async ({
	page
}) => {
	const stub: TrashStub = {
		total: 600,
		sent: [],
		answer: (route) => route.fulfill({ json: { purged: 1, attachmentsPending: 0 } })
	};
	await openTrash(page, stub);
	await selectFirst(page);
	await expect(button(page, '完全に消す')).toHaveAttribute('aria-disabled', 'false');
	stub.total = 599;
	await page.getByRole('grid', { name: 'ごみ箱の一覧' }).evaluate((el) => (el.scrollTop = 1e6));
	await expect(page.getByText(/読み込みの途中で一覧が変わりました/)).toBeVisible();
	for (const name of ['元に戻す', '完全に消す']) {
		await expect(button(page, name)).toHaveAttribute('aria-disabled', 'true');
		await button(page, name).click({ force: true });
	}
	await expect(page.getByRole('alertdialog')).toHaveCount(0);
	expect(stub.sent).toEqual([]);
	await button(page, '再読み込み').click();
	await expect(page.getByTestId('trash-count')).toHaveText('599件');
	await expect(page.getByText(/読み込みの途中で一覧が変わりました/)).toHaveCount(0);
});

for (const [name, change, sent] of [
	['a chosen row is gone', (stub: TrashStub) => (stub.gone = [1]), []],
	['the list could not be read again', (stub: TrashStub) => (stub.listFails = true), []],
	['only another row is gone', (stub: TrashStub) => (stub.gone = [3]), ['{"trashIds":[1]}']]
] as const) {
	test(`the list changes while the delete is being confirmed: ${name}`, async ({ page }) => {
		const stub: TrashStub = {
			total: 3,
			sent: [],
			answer: (route) => route.fulfill({ json: { purged: 1, attachmentsPending: 0 } })
		};
		await openTrash(page, stub);
		await selectFirst(page);
		await button(page, '完全に消す').click();
		const dialog = page.getByRole('alertdialog');
		await expect(dialog).toBeVisible();
		await expect.poll(() => typeof stub.announce).toBe('function');
		change(stub);
		const reread = page.waitForResponse('**/api/trash/list');
		stub.announce?.();
		await reread;
		// Behind the dialog the list has taken the answer in.
		if (stub.listFails) await expect(page.locator('.load-error')).toBeVisible();
		else await expect(page.getByTestId('trash-count')).toHaveText('2件');
		await dialog.getByRole('button', { name: '完全に消す' }).click();
		await expect(
			page.getByText(sent.length > 0 ? '1件を完全に消しました' : /何も消していません/).first()
		).toBeVisible();
		expect(stub.sent).toEqual(sent);
	});
}

test('more rows than one request takes cannot be sent', async ({ page }) => {
	const stub: TrashStub = {
		total: 1001,
		sent: [],
		answer: (route) => route.fulfill({ json: { restored: 1 } })
	};
	await openTrash(page, stub);
	const grid = page.getByRole('grid', { name: 'ごみ箱の一覧' });
	// Every block is read, so "select all" takes every row.
	for (let part = 1; part <= 6; part++) {
		await grid.evaluate((el, n) => (el.scrollTop = (el.scrollHeight * n) / 6), part);
		// A row near the top of what is now on screen (the last one at the end).
		const id = Math.min(1001, Math.floor((1001 * part) / 6) + 3);
		await expect(
			page.getByRole('gridcell', { name: `消した商品 ${id}`, exact: true })
		).toBeVisible();
	}
	await page.getByRole('columnheader').getByRole('checkbox').click();
	await expect(page.getByText(/一度に操作できるのは1,000件までです/)).toBeVisible();
	await expect(button(page, '元に戻す')).toHaveAttribute('aria-disabled', 'true');
	await button(page, '元に戻す').click({ force: true });
	expect(stub.sent).toEqual([]);
});
