/**
 * Per-app permissions of an issuer (#1195 段 B5b) on `/ui-demo/issuer-permissions`:
 * `@banto/forms` `AppPermissionsField` over a mock client. Covers the groups
 * per app kind, a save of one kind (the account's version moves on and the
 * other kinds stay), the controls waiting for the refreshed account, a 409
 * after another admin wrote first (reload offered, drafts dropped), a held
 * permission nobody delivers any more, and axe. No screenshot is taken (the
 * `/ui-demo` baseline stays as it is).
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 */
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

const group = (page: Page, kind: string): Locator => page.locator(`fieldset[data-kind="${kind}"]`);
const box = (page: Page, kind: string, key: string): Locator =>
	group(page, kind).locator(`input[value="${key}"]`);
const save = (page: Page, kind: string): Locator =>
	group(page, kind).getByRole('button', { name: /^(.* の権限を保存|保存中…)$/ });
const held = (page: Page): Locator => page.getByTestId('issuer-perms-held');
const account = (page: Page): Locator => page.getByTestId('issuer-perms-account');

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/ui-demo/issuer-permissions');
	await expect(group(page, 'wh')).toBeVisible({ timeout: 60_000 });
});

test('one group per app kind, with what the account holds', async ({ page }) => {
	await expect(page.locator('fieldset[data-kind]')).toHaveCount(3);
	await expect(group(page, 'wh').getByText('倉庫システム / 第二倉庫（wh）')).toBeVisible();
	await expect(box(page, 'wh', 'wh.stock.read')).toBeChecked();
	await expect(box(page, 'wh', 'wh.stock.write')).not.toBeChecked();
	await expect(box(page, 'mes', 'mes.run')).toBeChecked();
	// Not delivered any more, still held: shown, and marked.
	await expect(box(page, 'wh', 'wh.old')).toBeChecked();
	await expect(group(page, 'wh').getByText('届いていません')).toBeVisible();
	await expect(account(page)).toContainText('version 4');
});

test('saving one kind moves the version and leaves the other kinds alone', async ({ page }) => {
	await box(page, 'wh', 'wh.stock.write').check();
	// A permission nobody delivers any more cannot stay in the set: the server says so.
	await save(page, 'wh').click();
	await expect(group(page, 'wh').getByRole('alert')).toContainText('wh.old');
	await expect(account(page)).toContainText('version 4');
	// Removing it, the save goes through and the other kinds are untouched.
	await box(page, 'wh', 'wh.old').uncheck();
	await save(page, 'wh').click();
	await expect(account(page)).toContainText('version 5', { timeout: 10_000 });
	await expect(held(page)).toHaveText('mes.run, wh.stock.read, wh.stock.write');
	await expect(box(page, 'wh', 'wh.stock.write')).toBeEnabled();
	await expect(box(page, 'wh', 'wh.stock.write')).toBeChecked();
});

test('a change by another admin is a conflict: reload offered, drafts dropped', async ({
	page
}) => {
	await box(page, 'mes', 'mes.plan').check();
	await page.getByRole('button', { name: '他の管理者が先に変更したことにする' }).click();
	await save(page, 'mes').click();
	await expect(group(page, 'mes').getByRole('alert')).toContainText('他の人が先に変更しました');
	await expect(box(page, 'mes', 'mes.run')).toBeDisabled();
	await group(page, 'mes').getByRole('button', { name: '読み直す' }).click();
	await expect(box(page, 'mes', 'mes.plan')).toBeEnabled();
	await expect(box(page, 'mes', 'mes.plan')).not.toBeChecked();
	// The other admin's change is what is shown now.
	await expect(box(page, 'qa', 'qa.inspect')).toBeChecked();
	await expect(box(page, 'mes', 'mes.run')).not.toBeChecked();
});

test('axe finds nothing', async ({ page }) => {
	const results = await new AxeBuilder({ page })
		.include('[data-testid="app-permissions"]')
		.analyze();
	expect(results.violations).toEqual([]);
});
