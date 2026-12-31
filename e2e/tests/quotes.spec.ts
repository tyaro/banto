/**
 * The line-items sample (quotes, #1360) against the real `banto-serve`: what the
 * demo's stand-in store cannot show - that the screen and the server agree on
 * the shape of the requests and answers (line ids, the version, the 409 with the
 * other person's record, the field errors of a line, the audit detail).
 *
 * Own context and its own logins, independent of smoke.spec.ts's shared page. It
 * runs before smoke on the same server, so it removes every quote and account it
 * made and ends its sessions. `pnpm scaffold` removes this file together with the
 * sample (`lineItems`).
 */
import { expect, test, type Locator, type Page, type Request, type Route } from '@playwright/test';
import { E2E_ADMIN, loginAsFirstAdmin } from '../first-admin';
import { filterButton } from '../grid-filter-button';

test.describe.configure({ mode: 'serial' });

const PREFIX = `E2E見積-${Date.now()}`;
const VIEWER = { username: 'e2e-quote-viewer', password: 'E2eQuoteViewer1' };

interface Line {
	id?: number;
	description: string;
	quantity: number;
	unitPrice: number;
}
interface Quote {
	id: number;
	title: string;
	customer: string;
	total: number;
	version: number;
	lines: Line[];
}

let page: Page;
let token = '';

const line = (description: string, quantity: number, unitPrice: number): Line => ({
	description,
	quantity,
	unitPrice
});

/** A request of "another client", with its own session. */
async function api<T>(method: string, path: string, data?: unknown): Promise<T> {
	const response = await page.request.fetch(path, {
		method,
		headers: {
			'X-Banto-Client': 'banto',
			...(token ? { Authorization: `Bearer ${token}` } : {})
		},
		data
	});
	expect(response.ok(), `${method} ${path}: ${response.status()}`).toBe(true);
	const text = await response.text();
	return (text ? JSON.parse(text) : null) as T;
}

const createQuote = (name: string, lines: Line[]) =>
	api<Quote>('POST', '/api/quotes', { title: `${PREFIX} ${name}`, lines });
const readQuote = (id: number) => api<Quote>('GET', `/api/quotes/${id}`);
/** Somebody else saves the quote while this page holds the version before. */
async function updateByOther(id: number, change: (quote: Quote) => Partial<Quote>): Promise<Quote> {
	const current = await readQuote(id);
	return api<Quote>('PUT', `/api/quotes/${id}`, { ...current, ...change(current) });
}

const lines = () => page.getByTestId('quote-lines');
const rows = () => lines().locator('tr[data-row]');
const cell = (row: number, name: '品名' | '数量' | '単価') =>
	page.getByLabel(`${row} 行目の${name}`, { exact: true });
const button = (name: string) => page.getByRole('button', { name, exact: true });
const title = () => page.getByRole('textbox', { name: /^件名/ });
const save = () => button('保存').click();
const conflictDialog = () => page.getByRole('dialog', { name: '他の人が先に変更しました' });

/** The inputs show exactly these lines, in this order. */
async function expectLines(expected: Line[]): Promise<void> {
	await expect(rows()).toHaveCount(expected.length);
	for (const [index, { description, quantity, unitPrice }] of expected.entries()) {
		await expect(cell(index + 1, '品名')).toHaveValue(description);
		await expect(cell(index + 1, '数量')).toHaveValue(String(quantity));
		await expect(cell(index + 1, '単価')).toHaveValue(String(unitPrice));
	}
}

async function fillLine(row: number, { description, quantity, unitPrice }: Line): Promise<void> {
	await cell(row, '品名').fill(description);
	await cell(row, '数量').fill(String(quantity));
	await cell(row, '単価').fill(String(unitPrice));
}

/** Stored lines without their ids, for a comparison of contents and order. */
const contents = (quote: Quote) =>
	quote.lines.map((l) => line(l.description, l.quantity, l.unitPrice));

async function openPage(id: number): Promise<void> {
	await page.goto(`/quotes/${id}`);
	await expect(title()).toHaveValue(new RegExp(PREFIX));
}

async function openDrawer(id: number): Promise<Locator> {
	await page.goto(`/quotes?id=${id}`);
	const drawer = page.getByRole('dialog', { name: `見積 ID ${id}`, exact: true });
	await expect(drawer.getByTestId('quote-lines')).toBeVisible();
	return drawer;
}

const isQuoteWrite = (request: Request) =>
	/\/api\/quotes(\/\d+)?$/.test(new URL(request.url()).pathname) &&
	['POST', 'PUT'].includes(request.method());

/** The body of the next save this page sends, and the server's answer to it. */
async function saved(
	trigger: () => Promise<unknown>
): Promise<{ sent: { lines: Line[] }; status: number; answer: Quote }> {
	const response = page.waitForResponse((r) => isQuoteWrite(r.request()));
	await trigger();
	const done = await response;
	return {
		sent: done.request().postDataJSON() as { lines: Line[] },
		status: done.status(),
		answer: (await done.json()) as Quote
	};
}

test.beforeAll(async ({ browser }) => {
	const context = await browser.newContext({ reducedMotion: 'reduce' });
	page = await context.newPage();
	({ token } = await api<{ token: string }>('POST', '/api/auth/login', {
		username: E2E_ADMIN.username,
		password: E2E_ADMIN.password
	}));
	await loginAsFirstAdmin(page);
});

test.afterAll(async () => {
	if (!page) return;
	await page.unrouteAll({ behavior: 'ignoreErrors' });
	const list = await api<{ rows: (Quote & { title: string })[] }>('POST', '/api/quotes/list', {
		offset: 0,
		limit: 200
	});
	for (const quote of list.rows.filter((q) => q.title.startsWith(PREFIX))) {
		await api('DELETE', `/api/quotes/${quote.id}?version=${quote.version}`);
	}
	const users = await api<{ id: number; username: string }[]>('GET', '/api/users');
	for (const user of users.filter((u) => u.username === VIEWER.username)) {
		await api('DELETE', `/api/users/${user.id}`);
	}
	// Both sessions end, so the sessions screen of smoke does not list them.
	const own = await page.evaluate(() => sessionStorage.getItem('banto.auth.token'));
	await api('POST', '/api/auth/logout');
	token = own ?? '';
	if (token) await api('POST', '/api/auth/logout');
	await page.context().close();
});

test('create with lines, save again without doubling them, reorder and reopen', async () => {
	const tea = line('緑茶', 2, 100);
	const coffee = line('コーヒー', 3, 200);
	const water = line('水', 5, 30);

	await page.goto('/quotes/new');
	await title().fill(`${PREFIX} 作成`);
	await button('行を追加').click();
	await fillLine(1, tea);
	await button('行を追加').click();
	await fillLine(2, coffee);
	await expect(page.getByTestId('quote-total')).toHaveText('¥800');
	const created = await saved(save);
	expect(created.sent.lines.map((l) => l.id)).toEqual([undefined, undefined]);
	await expect(page).toHaveURL(/\/quotes$/);
	const { id } = created.answer;
	const [teaId, coffeeId] = created.answer.lines.map((l) => l.id);

	// The drawer stays open after a save: the line added there gets its id and
	// the next save sends it, instead of adding it once more.
	const drawer = await openDrawer(id);
	await expectLines([tea, coffee]);
	await expect(page.getByTestId('quote-total')).toHaveText('¥800');
	await button('行を追加').click();
	await fillLine(3, water);
	const added = await saved(save);
	expect(added.sent.lines.map((l) => l.id)).toEqual([teaId, coffeeId, undefined]);
	const waterId = added.answer.lines[2]!.id;
	expect(waterId).toBeDefined();
	await expect(drawer.getByText('未保存の変更があります')).toBeHidden();
	await expect(button('保存')).toBeEnabled();

	await cell(3, '数量').fill('6');
	const again = await saved(save);
	expect(again.sent.lines.map((l) => l.id)).toEqual([teaId, coffeeId, waterId]);
	expect(again.answer.lines).toHaveLength(3);

	await expect(button('保存')).toBeEnabled();
	await button('3 行目を上へ').click();
	const moved = await saved(save);
	expect(moved.sent.lines.map((l) => l.id)).toEqual([teaId, waterId, coffeeId]);

	await openPage(id);
	await expectLines([tea, { ...water, quantity: 6 }, coffee]);
	await expect(page.getByTestId('quote-total')).toHaveText('¥980');

	// A duplicate is all new lines.
	await button('複製').click();
	await expect(page).toHaveURL(/\/quotes\/new\?from=/);
	await expectLines([tea, { ...water, quantity: 6 }, coffee]);
	const copy = await saved(save);
	expect(copy.sent.lines.map((l) => l.id)).toEqual([undefined, undefined, undefined]);
	expect(copy.answer.id).not.toBe(id);
	expect(copy.answer.lines.map((l) => l.id)).not.toContain(teaId);
});

test('a save answered without the lines reads the quote again; a failed read writes nothing', async () => {
	const quote = await createQuote('読み直し', [line('緑茶', 1, 100)]);
	let failRead = false;
	let answered = false;
	let writes = 0;
	const stripLines = async (route: Route) => {
		const method = route.request().method();
		if (method === 'PUT') {
			writes += 1;
			answered = true;
			const response = await route.fetch();
			const body = (await response.json()) as Partial<Quote>;
			delete body.lines;
			await route.fulfill({ response, json: body });
		} else if (method === 'GET' && answered && failRead) {
			await route.abort('failed');
		} else {
			await route.continue();
		}
	};
	await openDrawer(quote.id);
	await page.route(/\/api\/quotes\/\d+$/, stripLines);
	try {
		await button('行を追加').click();
		await fillLine(2, line('水', 1, 50));
		const first = await saved(save);
		expect(first.sent.lines).toHaveLength(2);
		await expect(button('保存')).toBeEnabled();
		await expect(page.getByText('未保存の変更があります')).toBeHidden();

		await cell(2, '数量').fill('2');
		const second = await saved(save);
		expect(second.sent.lines[1]!.id, 'the added line kept the id it got').toBeDefined();
		expect((await readQuote(quote.id)).lines).toHaveLength(2);
		await expect(button('保存')).toBeEnabled();

		// The read fails: the form is not left with the lines it sent (no ids).
		failRead = true;
		await button('行を追加').click();
		await fillLine(3, line('氷', 1, 10));
		await save();
		await expect(page.getByText('読み込みに失敗しました')).toBeVisible();
		await expect(button('保存')).toHaveCount(0);
		expect(writes).toBe(3);
		failRead = false;
		await button('再読み込み').click();
		await expectLines([line('緑茶', 1, 100), line('水', 2, 50), line('氷', 1, 10)]);
		expect((await readQuote(quote.id)).lines).toHaveLength(3);
	} finally {
		await page.unroute(/\/api\/quotes\/\d+$/, stripLines);
	}
});

test('closing the drawer while the saved quote is read again waits, and offers no discard', async () => {
	const quote = await createQuote('読み直し中', [line('緑茶', 1, 100)]);
	let release = () => {};
	const held = new Promise<void>((resolve) => (release = resolve));
	let saving = false;
	let reading = false;
	const holdRead = async (route: Route) => {
		const method = route.request().method();
		if (method === 'PUT') {
			saving = true;
			const response = await route.fetch();
			const body = (await response.json()) as Partial<Quote>;
			delete body.lines;
			await route.fulfill({ response, json: body });
			return;
		}
		if (method === 'GET' && saving) {
			reading = true;
			await held;
		}
		await route.continue();
	};
	const drawer = await openDrawer(quote.id);
	const discard = page.getByRole('button', { name: '変更を取り消す' });
	await page.route(/\/api\/quotes\/\d+$/, holdRead);
	try {
		await button('行を追加').click();
		await fillLine(2, line('水', 1, 50));
		await save();
		await expect.poll(() => reading).toBe(true);
		// The quote IS saved: "discard your changes?" would be a lie.
		await page.keyboard.press('Escape');
		await expect(discard).toHaveCount(0);
		await expect(drawer).toBeVisible();
		release();
		await expect(button('保存')).toBeEnabled();
		await page.keyboard.press('Escape');
		await expect(drawer).toBeHidden();
		await expect(discard).toHaveCount(0);
	} finally {
		release();
		await page.unroute(/\/api\/quotes\/\d+$/, holdRead);
	}
});

test("a conflict in the lines alone asks, and taking theirs keeps this form's other input", async () => {
	const quote = await createQuote('競合1', [line('緑茶', 2, 100), line('水', 1, 50)]);
	await openPage(quote.id);
	// Same number of lines, same total: only the contents differ.
	await updateByOther(quote.id, (q) => ({
		lines: [{ ...q.lines[0]!, quantity: 1, unitPrice: 200 }, q.lines[1]!]
	}));
	await title().fill(`${PREFIX} 競合1 自分の件名`);
	const refused = await saved(save);
	expect(refused.status).toBe(409);

	const dialog = conflictDialog();
	await expect(dialog.getByTestId('conflict-changes')).toContainText('2 行・合計 ¥250');
	await dialog.getByText('「明細」の中身を見比べる').click();
	await expect(dialog.getByRole('group', { name: '相手の値' })).toContainText('¥200');
	await expect(dialog.getByRole('group', { name: 'あなたの値' })).toContainText('100');
	expect((await readQuote(quote.id)).title).toBe(quote.title);

	// A phone: neither the dialog nor the page scrolls sideways.
	const viewport = page.viewportSize()!;
	await page.setViewportSize({ width: 390, height: 844 });
	for (const locator of [dialog, page.locator('html')]) {
		await expect
			.poll(() => locator.evaluate((el) => el.scrollWidth - el.clientWidth))
			.toBeLessThanOrEqual(0);
	}
	await page.setViewportSize(viewport);

	await dialog.getByRole('button', { name: '相手の値を採る' }).click();
	await expect(dialog).toBeHidden();
	await expectLines([line('緑茶', 1, 200), line('水', 1, 50)]);
	await expect(title()).toHaveValue(`${PREFIX} 競合1 自分の件名`);
	await expect(page.getByText('未保存の変更があります')).toBeVisible();
	const resaved = await saved(save);
	expect(resaved.status).toBe(200);
	expect(resaved.answer.title).toBe(`${PREFIX} 競合1 自分の件名`);
	expect(contents(resaved.answer)).toEqual([line('緑茶', 1, 200), line('水', 1, 50)]);
});

test('overwriting sends a line they deleted as a new one, and asks again if they save again', async () => {
	const quote = await createQuote('競合2', [line('緑茶', 2, 100), line('水', 1, 50)]);
	await openPage(quote.id);
	await updateByOther(quote.id, (q) => ({ lines: [q.lines[0]!] }));
	await cell(2, '数量').fill('4');
	await save();
	const dialog = conflictDialog();
	await expect(dialog).toBeVisible();

	// They save once more just before the overwrite arrives.
	let interfered = false;
	const interfere = async (route: Route) => {
		if (route.request().method() === 'PUT' && !interfered) {
			interfered = true;
			await updateByOther(quote.id, (q) => ({ lines: [{ ...q.lines[0]!, quantity: 9 }] }));
		}
		await route.continue();
	};
	await page.route(/\/api\/quotes\/\d+$/, interfere);
	try {
		const second = await saved(() =>
			dialog.getByRole('button', { name: '自分の値で上書き' }).click()
		);
		expect(second.status).toBe(409);
		await expect(dialog.getByTestId('conflict-changes')).toContainText('1 行・合計 ¥900');
		const third = await saved(() =>
			dialog.getByRole('button', { name: '自分の値で上書き' }).click()
		);
		expect(third.status).toBe(200);
		expect(third.sent.lines.map((l) => l.id)).toEqual([quote.lines[0]!.id, undefined]);
		expect(contents(third.answer)).toEqual([line('緑茶', 2, 100), line('水', 4, 50)]);
	} finally {
		await page.unroute(/\/api\/quotes\/\d+$/, interfere);
	}
});

test('choosing per field mixes my header with their lines', async () => {
	const quote = await createQuote('競合3', [line('緑茶', 2, 100)]);
	await openPage(quote.id);
	await updateByOther(quote.id, (q) => ({
		title: `${PREFIX} 競合3 相手の件名`,
		lines: [{ ...q.lines[0]!, description: 'ほうじ茶' }]
	}));
	await title().fill(`${PREFIX} 競合3 自分の件名`);
	await cell(1, '数量').fill('7');
	await save();
	const dialog = conflictDialog();
	await dialog.getByRole('button', { name: '項目ごとに選ぶ' }).click();
	await dialog.getByRole('radio', { name: '「件名」はあなたの値を残す' }).check();
	await dialog.getByRole('radio', { name: '「明細」は相手の値を残す' }).check();
	const resent = await saved(() => dialog.getByRole('button', { name: '選んだ値で保存' }).click());
	expect(resent.status).toBe(200);
	expect(resent.answer.title).toBe(`${PREFIX} 競合3 自分の件名`);
	expect(contents(resent.answer)).toEqual([line('ほうじ茶', 2, 100)]);
});

test("the server's errors show under the header field and the line, with the focus on the first", async () => {
	const quote = await createQuote('誤り', [line('緑茶', 2, 100), line('水', 1, 50)]);
	await openPage(quote.id);
	// The screen's own check passes; the body is changed on the way out.
	let breakBody: (body: Quote) => void = () => {};
	const tamper = async (route: Route) => {
		if (route.request().method() !== 'PUT') return route.continue();
		const body = route.request().postDataJSON() as Quote;
		breakBody(body);
		await route.continue({ postData: JSON.stringify(body) });
	};
	await page.route(/\/api\/quotes\/\d+$/, tamper);
	try {
		await cell(1, '数量').fill('3');

		breakBody = (body) => {
			body.title = '';
			body.lines[1]!.quantity = 100_000;
		};
		await save();
		await expect(title()).toHaveAccessibleDescription(/必須項目です/);
		await expect(cell(2, '数量')).toHaveAccessibleDescription('9999以下で入力してください');
		await expect(title()).toBeFocused();

		breakBody = (body) => {
			body.lines[1]!.quantity = 100_000;
		};
		await save();
		await expect(cell(2, '数量')).toBeFocused();
		await expect(cell(2, '数量')).toHaveAttribute('aria-invalid', 'true');

		breakBody = (body) => {
			body.lines[1]!.id = 999_999_999;
		};
		await save();
		await expect(lines().getByRole('alert')).toContainText('明細の行の指定が正しくありません');
		await expect(button('行を追加')).toBeFocused();
	} finally {
		await page.unroute(/\/api\/quotes\/\d+$/, tamper);
	}
});

test('the audit log names the changed line and field', async () => {
	const quote = await createQuote('監査', [line('緑茶', 2, 100)]);
	await updateByOther(quote.id, (q) => ({ lines: [{ ...q.lines[0]!, quantity: 5 }] }));

	await page.goto('/audit-log');
	for (const [column, value] of [
		['リソース', 'quotes'],
		['アクション', 'update']
	] as const) {
		await filterButton(page, column).click();
		const filter = page.getByRole('dialog', { name: `${column}の絞り込み` });
		await filter.getByPlaceholder('値を入力').fill(value);
		await filter.getByRole('button', { name: '適用' }).click();
	}
	const changes = page.getByTestId('audit-changes');
	// The newest record is the update above (the list is newest first).
	await expect(async () => {
		await page.getByRole('row').filter({ hasText: '見積' }).first().click();
		await expect(changes).toContainText(`明細 #${quote.lines[0]!.id} の数量`, { timeout: 1_000 });
	}).toPass();
});

test('deleting from the screen removes the quote', async () => {
	const quote = await createQuote('削除', [line('緑茶', 2, 100)]);
	await openPage(quote.id);
	await button('削除').click();
	await page
		.getByRole('alertdialog', { name: '削除の確認' })
		.getByRole('button', { name: '削除', exact: true })
		.click();
	await expect(page).toHaveURL(/\/quotes$/);
	const list = await api<{ rows: Quote[] }>('POST', '/api/quotes/list', { offset: 0, limit: 200 });
	expect(list.rows.map((row) => row.id)).not.toContain(quote.id);
});

test('a viewer reads the lines but cannot change or save them', async ({ browser }) => {
	const quote = await createQuote('閲覧', [line('緑茶', 2, 100), line('水', 1, 50)]);
	await api('POST', '/api/users', {
		...VIEWER,
		displayName: 'E2E見積閲覧者',
		role: 'viewer'
	});
	const context = await browser.newContext({ reducedMotion: 'reduce' });
	try {
		const other = await context.newPage();
		await other.goto('/login');
		await other.getByLabel('ユーザー名').fill(VIEWER.username);
		await other.getByLabel('パスワード', { exact: true }).fill(VIEWER.password);
		await other.getByRole('button', { name: 'ログイン', exact: true }).click();
		await expect(other).toHaveURL(/\/dashboard$/);

		await other.goto(`/quotes/${quote.id}`);
		const lines = other.getByTestId('quote-lines');
		await expect(lines.locator('[data-row="1"] [data-field-value="description"]')).toHaveText('水');
		await expect(lines.getByRole('textbox')).toHaveCount(0);
		await expect(lines.getByRole('button')).toHaveCount(0);
		await expect(lines.getByTestId('quote-total')).toHaveText('¥250');
		await expect(other.getByRole('heading', { name: /の詳細$/ })).toBeVisible();
		await expect(other.getByRole('button', { name: '保存', exact: true })).toHaveCount(0);
		await expect(other.getByRole('button', { name: '削除', exact: true })).toHaveCount(0);
		await other.evaluate(async () => {
			await fetch('/api/auth/logout', {
				method: 'POST',
				headers: {
					'X-Banto-Client': 'banto',
					Authorization: `Bearer ${sessionStorage.getItem('banto.auth.token')}`
				}
			});
		});
	} finally {
		await context.close();
	}
});

// #1357: the server folds kana and width, and the list's own check of a row
// just saved ("does it still match?") answers the same way.
test('a half-width kana search finds the quote, and saving keeps it in the list', async () => {
	const quote = await createQuote('アブラ', [line('品', 1, 100)]);
	// Another one that the search must leave out.
	await createQuote('緑茶', [line('品', 1, 100)]);
	await page.goto('/quotes');
	await page.getByRole('searchbox', { name: '見積を検索' }).fill(`${PREFIX} ｱﾌﾞﾗ`);
	const row = page.getByRole('row').filter({ hasText: `${PREFIX} アブラ` });
	await expect(row).toBeVisible();
	await expect(page.getByRole('row')).toHaveCount(2);

	await row.getByRole('button', { name: `ID ${quote.id} を編集`, exact: true }).click();
	const drawer = page.getByRole('dialog', { name: `見積 ID ${quote.id}`, exact: true });
	await expect(drawer.getByTestId('quote-lines')).toBeVisible();
	const excluded = page.locator('.filter-exclusion-notice');
	await drawer.getByRole('textbox', { name: /^得意先/ }).fill('Ａ１商事');
	expect((await saved(save)).status).toBe(200);
	await expect(drawer.getByText('未保存の変更があります')).toBeHidden();
	await expect(excluded).toHaveCount(0);
	// The control: a row that no longer matches is said so.
	await title().fill(`${PREFIX} 別の件名`);
	expect((await saved(save)).status).toBe(200);
	await expect(excluded).toBeVisible();
});
