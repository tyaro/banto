/**
 * Document tabs (#1114) on `/ui-demo/document-tabs`: `@banto/ui` `Tabs` with
 * closable / dirty tabs. Three documents share one name, so everything here
 * goes by the id. Covers the acceptance list: select by id from outside,
 * cancel, a failed save, a confirmed close, the last tab, and the pointer and
 * the keyboard ending with the same target, selection and focus. Also: the
 * close button sits right after its tab on screen while staying outside the
 * tablist, and axe finds nothing in the tab row. No screenshot is taken.
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 */
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

const tab = (page: Page, id: string): Locator => page.locator(`[role="tab"][id$="-tab-${id}"]`);
const tabs = (page: Page): Locator => page.getByRole('tab');
/** The close buttons follow the tabs' order (every tab here is closable). */
const closeButton = (page: Page, index: number): Locator =>
	page.locator('.banto-doc-tabs__close').nth(index);
const status = (page: Page): Locator => page.getByTestId('doc-tabs-status');
const selectedId = (page: Page): Locator => page.getByTestId('doc-tabs-selected');
const dialog = (page: Page): Locator =>
	page.getByRole('dialog', { name: '未保存の変更があります' });

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/ui-demo/document-tabs');
	await expect(page.getByRole('tablist', { name: '開いている文書' })).toBeVisible({
		timeout: 60_000
	});
	await expect(tabs(page)).toHaveCount(3);
});

test('three documents with one name are told apart by id, also from outside the tabs', async ({
	page
}) => {
	// Same label; the second one is unsaved, and says so in its name.
	await expect(tabs(page).nth(0)).toHaveAccessibleName('Sheet1');
	await expect(tabs(page).nth(1)).toHaveAccessibleName(/^Sheet1\s*未保存$/);
	await expect(tabs(page).nth(2)).toHaveAccessibleName('Sheet1');
	await expect(closeButton(page, 0)).toHaveAccessibleName('Sheet1 を閉じる');
	await expect(closeButton(page, 1)).toHaveAccessibleName('Sheet1 を閉じる（未保存）');
	await expect(tab(page, 'doc-1')).toHaveAttribute('aria-selected', 'true');

	await page.getByTestId('doc-tabs-select-doc-3').click();
	await expect(tab(page, 'doc-3')).toHaveAttribute('aria-selected', 'true');
	await expect(tab(page, 'doc-1')).toHaveAttribute('aria-selected', 'false');
	await expect(page.getByTestId('doc-tabs-panel-id')).toContainText('doc-3');
	await expect(selectedId(page)).toContainText('doc-3');
});

test('each close button is drawn right after its tab, outside the tablist', async ({ page }) => {
	for (const [index, id] of ['doc-1', 'doc-2', 'doc-3'].entries()) {
		const tabBox = await tab(page, id).boundingBox();
		const closeBox = await closeButton(page, index).boundingBox();
		if (!tabBox || !closeBox) throw new Error(`no box for ${id}`);
		// Flush against the tab's end, on the same row.
		expect(Math.abs(closeBox.x - (tabBox.x + tabBox.width))).toBeLessThanOrEqual(1);
		expect(Math.abs(closeBox.y - tabBox.y)).toBeLessThanOrEqual(1);
	}
	// The tablist owns tabs only; the buttons are no Tab stops.
	const list = page.getByRole('tablist');
	await expect(list.locator('> *')).toHaveCount(3);
	await expect(list.locator('.banto-doc-tabs__close')).toHaveCount(0);
	await expect(closeButton(page, 0)).toHaveAttribute('tabindex', '-1');
	await expect(tab(page, 'doc-1')).toHaveAttribute('aria-keyshortcuts', 'Delete');

	const results = await new AxeBuilder({ page }).include('.banto-doc-tabs').analyze();
	expect(results.violations.map((violation) => violation.id)).toEqual([]);
});

test('cancel keeps the document, its selection and the focus', async ({ page }) => {
	await closeButton(page, 1).click();
	await expect(dialog(page)).toBeVisible();
	await expect(dialog(page)).toContainText('doc-2');
	await page.getByTestId('doc-tabs-confirm-cancel').click();
	await expect(dialog(page)).toBeHidden();
	await expect(status(page)).toContainText('doc-2: 中止しました');
	await expect(tabs(page)).toHaveCount(3);
	// Asking to close did not select the tab.
	await expect(tab(page, 'doc-1')).toHaveAttribute('aria-selected', 'true');

	// Esc is a cancel too.
	await closeButton(page, 1).click();
	await expect(dialog(page)).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(dialog(page)).toBeHidden();
	await expect(tabs(page)).toHaveCount(3);
});

test('a failed save keeps the document open and unsaved', async ({ page }) => {
	await page.getByRole('radio', { name: '失敗' }).check({ force: true });
	await tab(page, 'doc-2').click();
	await page.keyboard.press('Delete');
	await expect(dialog(page)).toBeVisible();
	await page.getByTestId('doc-tabs-confirm-save').click();
	await expect(status(page)).toContainText('doc-2: 保存に失敗しました');
	await expect(dialog(page)).toBeHidden();
	await expect(tabs(page)).toHaveCount(3);
	await expect(tab(page, 'doc-2')).toHaveAttribute('aria-selected', 'true');
	await expect(tab(page, 'doc-2')).toHaveAccessibleName(/未保存/);
});

for (const how of ['pointer', 'keyboard'] as const) {
	test(`${how}: discarding closes the selected document and moves on to the next one`, async ({
		page
	}) => {
		await tab(page, 'doc-2').click();
		if (how === 'pointer') await closeButton(page, 1).click();
		else await page.keyboard.press('Delete');
		await expect(dialog(page)).toBeVisible();
		await page.getByTestId('doc-tabs-confirm-discard').click();
		await expect(status(page)).toContainText('doc-2: 閉じました');
		await expect(tabs(page)).toHaveCount(2);
		await expect(tab(page, 'doc-2')).toHaveCount(0);
		// The next tab is selected and holds the focus, whichever way it was closed.
		await expect(tab(page, 'doc-3')).toHaveAttribute('aria-selected', 'true');
		await expect(tab(page, 'doc-3')).toBeFocused();
		await expect(page.getByTestId('doc-tabs-panel-id')).toContainText('doc-3');
		await expect(selectedId(page)).toContainText('doc-3');
	});

	test(`${how}: closing down to nothing lands on the empty state's action`, async ({ page }) => {
		// doc-1 (clean, selected) -> doc-2; doc-2 (unsaved) is saved and closed -> doc-3; doc-3 -> none.
		await tab(page, 'doc-1').click();
		const close = async (): Promise<void> => {
			if (how === 'pointer') await closeButton(page, 0).click();
			else await page.keyboard.press('Delete');
		};
		await close();
		await expect(tabs(page)).toHaveCount(2);
		await expect(tab(page, 'doc-2')).toBeFocused();
		await close();
		await page.getByTestId('doc-tabs-confirm-save').click();
		await expect(tabs(page)).toHaveCount(1);
		await expect(tab(page, 'doc-3')).toBeFocused();
		await expect(tab(page, 'doc-3')).toHaveAttribute('aria-selected', 'true');
		await close();
		await expect(tabs(page)).toHaveCount(0);
		await expect(page.getByTestId('doc-tabs-empty-open')).toBeFocused();
		await expect(selectedId(page)).toContainText('なし');

		// The empty state's action opens them again.
		await page.keyboard.press('Enter');
		await expect(tabs(page)).toHaveCount(3);
		await expect(tab(page, 'doc-1')).toHaveAttribute('aria-selected', 'true');
	});
}

test('closing another document keeps the selected one', async ({ page }) => {
	await page.getByTestId('doc-tabs-select-doc-3').click();
	await closeButton(page, 0).click();
	await expect(status(page)).toContainText('doc-1: 閉じました');
	await expect(tabs(page)).toHaveCount(2);
	await expect(tab(page, 'doc-3')).toHaveAttribute('aria-selected', 'true');
	await expect(tab(page, 'doc-3')).toBeFocused();
	await expect(page.getByTestId('doc-tabs-panel-id')).toContainText('doc-3');
});

test("the app's own action takes the same route", async ({ page }) => {
	// Typing makes doc-1 unsaved; the app's button then asks like the close button does.
	await page.getByTestId('doc-tabs-draft').fill('edited');
	await expect(tab(page, 'doc-1')).toHaveAccessibleName(/未保存/);
	await page.getByTestId('doc-tabs-close-selected').click();
	await expect(dialog(page)).toBeVisible();
	await expect(dialog(page)).toContainText('doc-1');
	await page.getByTestId('doc-tabs-confirm-save').click();
	await expect(status(page)).toContainText('doc-1: 閉じました');
	await expect(tabs(page)).toHaveCount(2);
	await expect(tab(page, 'doc-2')).toHaveAttribute('aria-selected', 'true');
});
