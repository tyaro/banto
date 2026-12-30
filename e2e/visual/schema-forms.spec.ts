/** Exercise the actual schema renderer and its scoped CSS with theme styling. */
import { readFileSync } from 'node:fs';
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator } from '@playwright/test';
import { DIAGONAL_MATRIX, primeThemeAndAuth } from './theme';

for (const [index, locale] of ['ja', 'en'].entries()) {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);
	test(`item schema form keeps labels, errors and numeric styles (${locale})`, async ({ page }) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
		await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
		await page.goto('/items/new');
		const form = page.locator('form');
		const name = form.getByLabel(copy['items.fieldName']);
		const price = form.getByRole('spinbutton', { name: copy['items.fieldPrice'] });
		await expect(name).toBeVisible();
		await expect(name).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
		await name.hover();
		await expect(name).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
		// name / price / stock; the date is the injected DateInput (date-time-pickers
		// PR-3), which has no .banto-field-control and sits under a sibling stacked label.
		await expect(form.locator('.banto-field-control')).toHaveCount(3);
		await expect(price).toHaveCSS('border-bottom-width', '2px');
		await expect(price).toHaveCSS('font-variant-numeric', 'tabular-nums');
		await form.getByRole('button', { name: copy['common.save'], exact: true }).click();
		await expect(name).toHaveAttribute('aria-invalid', 'true');
		const errorId = await name.getAttribute('aria-describedby');
		expect(errorId).toBeTruthy();
		const error = page.locator(`[id="${errorId}"]`);
		await expect(error).toBeVisible();
		expect(await error.evaluate((element) => element.closest('label'))).toBeNull();
		await name.fill('Example');
		await expect(name).not.toHaveAttribute('aria-describedby');
		await expect(error).toHaveCount(0);
		await price.fill('12');
		await form.getByRole('spinbutton', { name: copy['items.fieldStock'] }).fill('2');
		const date = form.getByRole('textbox', { name: copy['items.fieldUpdatedAt'] });
		await expect(date).toHaveClass(/date-input-text/);
		await expect(date).toHaveJSProperty('readOnly', true);
		await expect(date).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
		await expect(date).toBeEnabled();
		// Read-only: the calendar cannot be opened.
		await expect(form.getByRole('button', { name: copy['datePicker.open'] })).toBeDisabled();
		await date.focus();
		await expect(date).toBeFocused();
		await expect(date).toHaveCSS('outline-style', 'solid');

		await page.setViewportSize({ width: 320, height: 700 });
		await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
		for (const control of await form.locator('.banto-field-control').all()) {
			const bounds = await control.evaluate((element) => ({
				labelBottom: element.nextElementSibling!.getBoundingClientRect().bottom,
				valueTop:
					element.getBoundingClientRect().top + parseFloat(getComputedStyle(element).paddingTop)
			}));
			expect(bounds.labelBottom).toBeLessThan(bounds.valueTop);
		}
		const dateBounds = await date.evaluate((element) => {
			const label = document.querySelector(`label[for="${element.id}"]`)!;
			return {
				labelBottom: label.getBoundingClientRect().bottom,
				valueTop: element.getBoundingClientRect().top
			};
		});
		expect(dateBounds.labelBottom).toBeLessThanOrEqual(dateBounds.valueTop);
		for (const action of await form.locator('.footer > button, .footer > a.banto-btn').all()) {
			const fits = await action.evaluate((element) => ({
				width: element.scrollWidth <= element.clientWidth,
				height: element.scrollHeight <= element.clientHeight
			}));
			expect(fits).toEqual({ width: true, height: true });
		}
		await page.emulateMedia({ forcedColors: 'active' });
		await price.focus();
		await expect(price).toHaveCSS('outline-style', 'solid');
		await page.emulateMedia({ forcedColors: 'none' });
		const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
		expect(results.violations).toEqual([]);
	});
}

test('stacked fields keep a 13px label and a 16px value, empty or filled', async ({ page }) => {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(new URL('../../apps/admin-template/messages/ja.json', import.meta.url), 'utf8')
	);
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.addInitScript(() => localStorage.setItem('banto.locale', 'ja'));
	await page.goto('/items/new');
	const form = page.locator('form');
	const fontSize = (element: Locator) =>
		element.evaluate((node) => parseFloat(getComputedStyle(node).fontSize));
	// Text, number and the injected date input (read-only here, so not filled).
	const fields = [
		[form.getByLabel(copy['items.fieldName']), 'name', 'テスト商品'],
		[form.getByRole('spinbutton', { name: copy['items.fieldPrice'] }), 'price', '210'],
		[form.locator('.date-input-text'), 'updatedAt', null]
	] as const;
	for (const [input, field, value] of fields) {
		const label = form.locator(`[data-field="${field}"] .banto-field-label`);
		for (const next of value === null ? [null] : ['', value]) {
			if (next !== null) await input.fill(next);
			// The scale is rem (0.9286rem = 13.0004px), so compare rounded.
			expect(await fontSize(label)).toBeCloseTo(13, 1);
			expect(await fontSize(input)).toBeCloseTo(16, 1);
		}
	}
});

test('the stacked date field shares the underline of the text fields', async ({ page }) => {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(new URL('../../apps/admin-template/messages/ja.json', import.meta.url), 'utf8')
	);
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.addInitScript(() => localStorage.setItem('banto.locale', 'ja'));
	await page.goto('/items/new');
	const form = page.locator('form');
	await expect(form.locator('.date-input-text')).toBeVisible();

	// The underline: the input's own for a text field, the box's for the date.
	const line = (element: Locator) =>
		element.evaluate((node) => {
			const cell = node.closest('[data-field]')!.getBoundingClientRect();
			const rect = node.getBoundingClientRect();
			const style = getComputedStyle(node);
			return {
				height: rect.height,
				left: rect.x - cell.x,
				widthGap: cell.width - rect.width,
				borderBottom: `${style.borderBottomWidth} ${style.borderBottomStyle} ${style.borderBottomColor}`,
				borderTop: style.borderTopWidth
			};
		});
	const text = await line(form.getByLabel(copy['items.fieldName']));
	const date = await line(form.locator('.date-input-field'));
	expect(text.height).toBe(34);
	expect(date).toEqual(text);

	const indent = (element: Locator) =>
		element.evaluate((node) => {
			const style = getComputedStyle(node);
			return [style.paddingLeft, style.paddingTop, style.paddingBottom, style.borderLeftWidth];
		});
	expect(await indent(form.locator('.date-input-text'))).toEqual(
		await indent(form.getByLabel(copy['items.fieldName']))
	);
});

test('an invalid stacked field keeps its danger line under the pointer', async ({ page }) => {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(new URL('../../apps/admin-template/messages/ja.json', import.meta.url), 'utf8')
	);
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.addInitScript(() => localStorage.setItem('banto.locale', 'ja'));
	await page.goto('/items/new');
	const form = page.locator('form');
	const text = form.getByLabel(copy['items.fieldName']);
	const date = form.locator('.date-input-text');
	const lines = [
		[text, text],
		[date, form.locator('.date-input-field')]
	] as const;
	for (const [input, line] of lines) {
		const color = () => line.evaluate((node) => getComputedStyle(node).borderBottomColor);
		const plain = await color();
		await input.evaluate((node) => node.setAttribute('aria-invalid', 'true'));
		await expect.poll(color).not.toBe(plain);
		// The colour is eased: read it once the transition is over.
		await line.evaluate((node) =>
			Promise.all(node.getAnimations().map((animation) => animation.finished))
		);
		const danger = await color();
		await input.hover();
		await line.evaluate((node) =>
			Promise.all(node.getAnimations().map((animation) => animation.finished))
		);
		expect(await color()).toBe(danger);
	}
});
