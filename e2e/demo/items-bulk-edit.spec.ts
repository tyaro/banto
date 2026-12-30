/**
 * Bulk edit on the items list (#1362, docs/design/bulk-edit-design.md §6) on
 * the in-memory provider (`demo` project): the same all-or-nothing contract as
 * the server. Refusals and lost answers, which this build cannot produce, are
 * in `e2e/visual/items-bulk-edit.spec.ts` (stubbed server).
 */
import { expect, test, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

const bulkBar = (page: Page) => page.getByRole('group', { name: '一括操作' });
const editDialog = (page: Page) => page.getByRole('dialog', { name: 'まとめて編集' });
/** The row checkboxes (not the header's "...をすべて選択"). */
const rowBoxes = (page: Page) => page.getByRole('checkbox', { name: /を選択$/ });
const rowOf = (page: Page, checkbox: string) =>
	page
		.getByRole('row')
		.filter({ has: page.getByRole('checkbox', { name: checkbox, exact: true }) });

async function openItemsWithTwoSelected(page: Page): Promise<[string, string]> {
	await page.goto('/items');
	await expect(rowBoxes(page).first()).toBeVisible({ timeout: 60_000 });
	const names: [string, string] = [
		(await rowBoxes(page).nth(0).getAttribute('aria-label')) ?? '',
		(await rowBoxes(page).nth(1).getAttribute('aria-label')) ?? ''
	];
	await selectTwo(page);
	return names;
}

async function selectTwo(page: Page): Promise<void> {
	// The dev server hydrates late, so a click made before hydration is lost.
	await expect(async () => {
		if (!(await rowBoxes(page).nth(0).isChecked())) await rowBoxes(page).nth(0).click();
		await expect(bulkBar(page)).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	if (!(await rowBoxes(page).nth(1).isChecked())) await rowBoxes(page).nth(1).click();
	await expect(bulkBar(page)).toContainText('2件を選択中');
}

async function openDialog(page: Page) {
	await bulkBar(page).getByRole('button', { name: 'まとめて編集' }).click();
	const dialog = editDialog(page);
	await expect(dialog.getByText('2件を変えます')).toBeVisible();
	return dialog;
}

test('items: the stock of two rows, then price and stock; rows that have the values are reported', async ({
	page
}) => {
	const [first, second] = await openItemsWithTwoSelected(page);
	let dialog = await openDialog(page);
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	// No default: the schema's 0 must not be written unnoticed.
	await expect(dialog.getByLabel('在庫').last()).toHaveValue('');
	await expect(dialog.getByRole('spinbutton')).toHaveCount(1);
	await dialog.getByRole('spinbutton', { name: '在庫' }).fill('4321');
	await dialog.getByRole('button', { name: '2件を更新' }).click();
	await expect(page.getByText('2件を更新しました', { exact: true })).toBeVisible();
	await expect(dialog).toBeHidden();
	await expect(bulkBar(page)).toHaveCount(0);
	for (const name of [first, second]) await expect(rowOf(page, name)).toContainText('4321');

	// The button that opened the dialog is gone with the selection.
	await expect(page.getByRole('grid').first()).toBeFocused();

	await selectTwo(page);
	dialog = await openDialog(page);
	await dialog.getByRole('checkbox', { name: '価格' }).check();
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	await dialog.getByRole('spinbutton', { name: '価格' }).fill('12345');
	await dialog.getByRole('spinbutton', { name: '在庫' }).fill('8765');
	await dialog.getByRole('button', { name: '2件を更新' }).click();
	await expect(dialog).toBeHidden();
	for (const name of [first, second]) {
		await expect(rowOf(page, name)).toContainText('12,345');
		await expect(rowOf(page, name)).toContainText('8765');
	}

	await selectTwo(page);
	dialog = await openDialog(page);
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	await dialog.getByRole('spinbutton', { name: '在庫' }).fill('8765');
	await dialog.getByRole('button', { name: '2件を更新' }).click();
	await expect(page.getByText('0件を更新しました（2件は変更なし）', { exact: true })).toBeVisible();
});

test('items: nothing chosen or an empty required field sends nothing; a field checked again keeps its value', async ({
	page
}) => {
	await openItemsWithTwoSelected(page);
	const dialog = await openDialog(page);
	const submit = dialog.getByRole('button', { name: '2件を更新' });
	await expect(dialog.getByRole('group', { name: '変える項目' })).toBeVisible();
	await expect(dialog.getByRole('spinbutton')).toHaveCount(0);
	await submit.click();
	await expect(dialog.getByRole('alert')).toHaveText('変える項目を選んでください');

	const stock = dialog.getByRole('checkbox', { name: '在庫' });
	await stock.check();
	await expect(dialog.getByRole('alert')).toHaveCount(0);
	await submit.click();
	const input = dialog.getByRole('spinbutton', { name: '在庫' });
	await expect(input).toHaveAttribute('aria-invalid', 'true');
	await expect(input).toBeFocused();
	await expect(dialog.getByText('必須項目です')).toBeVisible();

	// Unchecked: the field, its error and its value are all out of the request.
	await input.fill('-1');
	await stock.uncheck();
	await expect(input).toHaveCount(0);
	await dialog.getByRole('checkbox', { name: '価格' }).check();
	await dialog.getByRole('spinbutton', { name: '価格' }).fill('50');
	await stock.check();
	await expect(input).toHaveValue('-1');
	await expect(input).not.toHaveAttribute('aria-invalid', 'true');
	// Checked again, it is validated again.
	await submit.click();
	await expect(input).toHaveAttribute('aria-invalid', 'true');
	await stock.uncheck();
	await submit.click();
	await expect(dialog).toBeHidden();
	await expect(page.getByText('2件を更新しました', { exact: true })).toBeVisible();
});

test('items: Escape closes without sending, keeps the selection and gives the focus back', async ({
	page
}) => {
	const [first] = await openItemsWithTwoSelected(page);
	const before = await rowOf(page, first).textContent();
	const dialog = await openDialog(page);
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	await dialog.getByRole('spinbutton', { name: '在庫' }).fill('999');
	await page.keyboard.press('Escape');
	await expect(dialog).toBeHidden();
	await expect(bulkBar(page).getByRole('button', { name: 'まとめて編集' })).toBeFocused();
	await expect(bulkBar(page)).toContainText('2件を選択中');
	expect(await rowOf(page, first).textContent()).toBe(before);
	// Opened again: a fresh form.
	await openDialog(page);
	await expect(dialog.getByRole('spinbutton')).toHaveCount(0);
});

test('items: a row changed after it was selected refuses the whole edit (409)', async ({
	page
}) => {
	const [first, second] = await openItemsWithTwoSelected(page);
	const secondBefore = await rowOf(page, second).textContent();

	// Someone saves the first row after it was selected (the drawer's own save
	// does not refresh the list's captured versions).
	await rowOf(page, first).locator('[data-resource-open] button').click();
	const drawer = page.getByRole('dialog');
	await drawer.getByLabel('在庫').fill('111');
	await drawer.getByRole('button', { name: '保存', exact: true }).click();
	// The drawer stays on the saved record; Escape closes it.
	await expect(rowOf(page, first)).toContainText('111');
	await expect(async () => {
		if (await drawer.isVisible()) await page.keyboard.press('Escape');
		await expect(drawer).toBeHidden({ timeout: 1000 });
	}).toPass();
	await expect(bulkBar(page)).toContainText('2件を選択中');

	let dialog = await openDialog(page);
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	await dialog.getByRole('spinbutton', { name: '在庫' }).fill('222');
	await dialog.getByRole('button', { name: '2件を更新' }).click();
	await expect(dialog.getByRole('alert')).toContainText('ほかで変更されたため、何も変えていません');
	// The input stays to be seen; it cannot be sent again from here.
	await expect(dialog.getByRole('spinbutton', { name: '在庫' })).toHaveValue('222');
	await expect(dialog.getByRole('spinbutton', { name: '在庫' })).toBeDisabled();
	await expect(dialog.getByRole('button', { name: '2件を更新' })).toHaveCount(0);
	await dialog.locator('form').getByRole('button', { name: '閉じる' }).click();
	await expect(dialog).toBeHidden();
	await expect(rowOf(page, first)).toContainText('111');
	expect(await rowOf(page, second).textContent()).toBe(secondBefore);

	// Pressed again by the user, after seeing the rows: the fresh versions, which
	// the selection takes when the reload has finished (a press before that is
	// refused once more, never sent over the other change).
	await page.waitForTimeout(1_000);
	dialog = await openDialog(page);
	await dialog.getByRole('checkbox', { name: '在庫' }).check();
	await dialog.getByRole('spinbutton', { name: '在庫' }).fill('222');
	await dialog.getByRole('button', { name: '2件を更新' }).click();
	await expect(page.getByText('2件を更新しました', { exact: true })).toBeVisible();
});

test('items: in English every control of the dialog has an English name', async ({ page }) => {
	await page.addInitScript(() => localStorage.setItem('banto.locale', 'en'));
	await page.goto('/items');
	const box = page.getByRole('grid').first().getByRole('checkbox').nth(1);
	await expect(box).toBeVisible({ timeout: 60_000 });
	const open = page.getByRole('button', { name: 'Edit selected', exact: true });
	// Late hydration, as in `selectTwo`.
	await expect(async () => {
		if (!(await box.isChecked())) await box.click();
		await expect(open).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await open.click();
	const dialog = page.getByRole('dialog', { name: 'Edit selected items' });
	await expect(dialog.getByRole('button', { name: 'Close', exact: true })).toBeVisible();
	const names = await dialog
		.getByRole('button')
		.evaluateAll((all) => all.map((el) => el.getAttribute('aria-label') ?? el.textContent ?? ''));
	expect(names.join(' ')).not.toMatch(/[\u3040-\u30ff\u4e00-\u9fff]/);
});
