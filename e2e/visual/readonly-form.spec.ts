/**
 * A record someone may only look at (`<BantoForm readOnly>`): the values read as
 * content, not as fields. The sizes stay those of the editable form. No
 * screenshot is taken.
 */
import { expect, test, type Page } from '@playwright/test';
import { primeThemeAndAuth } from './theme';

const QUOTE = {
	id: 1,
	title: '見積 A',
	customer: '山田商店',
	issuedOn: '2026-05-17',
	total: 1420,
	updatedAt: '2026-05-17',
	version: 1,
	lines: [
		{ id: 1, position: 1, description: 'ペン', quantity: 2, unitPrice: 210 },
		{ id: 2, position: 2, description: 'ノート', quantity: 1, unitPrice: 1000 }
	]
};
const ITEM = { id: 1, name: 'Bolt', price: 10, stock: 5, updatedAt: '2026-01-01', version: 3 };

async function open(
	page: Page,
	role: 'viewer' | 'admin',
	theme: 'light' | 'dark' = 'light',
	path = '/items/1'
) {
	await primeThemeAndAuth(page, { theme, preset: 'standard' });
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
				return route.fulfill({ json: { id: '1', name: 'Someone', kind: 'account', role } });
			case '/api/events':
				return route.fulfill({ status: 204 });
			case '/api/items/1':
				if (route.request().method() !== 'GET') return; // a save that never answers
				return route.fulfill({ json: ITEM });
			case '/api/quotes/1':
				return route.fulfill({ json: QUOTE });
			default:
				return route.fulfill({ status: 404, json: { kind: 'notFound', message: 'Not stubbed' } });
		}
	});
	await page.goto(path);
	await expect(page.locator('.form-panel [data-field] input').first()).toHaveValue(/Bolt|見積/);
}

/** What each field draws: its line, how strong its value is, where the value starts, its height. */
function looks(page: Page) {
	return page.locator('.form-panel [data-field]').evaluateAll((fields) =>
		fields.map((field) => {
			const input = field.querySelector('input')!;
			const line = getComputedStyle(field.querySelector('.banto-picker-box') ?? input);
			const text = getComputedStyle(input);
			return {
				line: line.borderBottomColor,
				style: line.borderBottomStyle,
				opacity: Number(line.opacity) * Number(text.opacity),
				color: text.color,
				indent: text.paddingInlineStart,
				height: field.getBoundingClientRect().height,
				disabled: input.disabled
			};
		})
	);
}

for (const theme of ['light', 'dark'] as const) {
	test(`${theme}: a viewer sees text without lines, as tall and indented as the editable form`, async ({
		page,
		context
	}) => {
		await open(page, 'viewer', theme);
		const editor = await context.newPage();
		await open(editor, 'admin', theme);
		const [seen, edited] = [await looks(page), await looks(editor)];
		expect(seen).toHaveLength(4);
		expect(edited).toHaveLength(4);
		for (const [i, field] of seen.entries()) {
			expect(field).toEqual({
				...edited[i],
				line: 'rgba(0, 0, 0, 0)',
				opacity: 1,
				disabled: true
			});
		}
		await expect(page.locator('.form-panel .banto-picker-button')).toBeHidden();
		await expect(editor.locator('.form-panel .banto-picker-button')).toBeVisible();
	});
}

test('forced colours draw no line under a value to read', async ({ page }) => {
	await page.emulateMedia({ forcedColors: 'active' });
	await open(page, 'viewer');
	const canvas = await page.evaluate(() => {
		const probe = document.body.appendChild(document.createElement('i'));
		probe.style.cssText = 'color: CanvasText; background: Canvas; forced-color-adjust: none';
		const { color, backgroundColor } = getComputedStyle(probe);
		return { color, backgroundColor };
	});
	for (const field of await looks(page)) {
		expect(field.line).toBe(canvas.backgroundColor);
		expect(field.color).toBe(canvas.color);
	}
});

test('saving disables the fields without the read-only look', async ({ page }) => {
	await open(page, 'admin');
	await page.locator('[data-field="name"] input').fill('Bolt 2');
	await page.locator('.form-panel').getByRole('button', { name: '保存', exact: true }).click();
	await expect(page.locator('[data-field="name"] input')).toBeDisabled();
	await expect(page.locator('.banto-form--readonly')).toHaveCount(0);
	for (const field of await looks(page)) expect(field.style).toBe('dashed');
});

for (const width of [1280, 320]) {
	test(`${width}px: a viewer reads a quote's lines as text; an editor keeps the inputs`, async ({
		page,
		context
	}) => {
		await page.setViewportSize({ width, height: 900 });
		await open(page, 'viewer', 'light', '/quotes/1');
		const lines = page.getByTestId('quote-lines');
		await expect(lines.locator('[data-row="1"] [data-field-value]')).toHaveText([
			'ノート',
			'1',
			'1000'
		]);
		await expect(lines.getByRole('textbox')).toHaveCount(0);
		await expect(lines.getByRole('button')).toHaveCount(0);
		await expect(lines.getByRole('columnheader')).toHaveCount(4);
		await expect(lines.getByTestId('quote-total')).toHaveText('¥1,420');
		expect(await lines.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);

		const editor = await context.newPage();
		await editor.setViewportSize({ width, height: 900 });
		await open(editor, 'admin', 'light', '/quotes/1');
		await expect(editor.getByTestId('quote-lines').getByRole('textbox')).toHaveCount(6);
		await expect(editor.getByTestId('quote-lines').getByRole('button')).toHaveCount(7);
		await expect(editor.getByTestId('quote-lines').getByRole('columnheader')).toHaveCount(5);
	});
}
