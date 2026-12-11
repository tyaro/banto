/**
 * Parts for a joining app's screens (#1195 段 B5c) on `/ui-demo/joiner`:
 * `@banto/ui` `UserManagementNotice` / `IdentityLoginNotice` /
 * `IdentityLinkBanner` over `@banto/admin-core` `createIdentityLinkMonitor`
 * and a mock reader. Covers the link only with a URL, the two login refusals
 * worded apart (any other failure keeps the page's own text), the band
 * following the mock server (shown, other words, gone, announced on a
 * change), an old session's answer dropped on a user switch, and axe. No
 * screenshot is taken (the `/ui-demo` baseline stays as it is).
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 */
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

const card = (page: Page, name: string): Locator => page.getByTestId(`joiner-${name}`);
const band = (page: Page): Locator => page.getByTestId('identity-link-banner');
const pick = (page: Page, name: string, label: string): Promise<void> =>
	card(page, name).getByText(label, { exact: true }).click();

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/ui-demo/joiner');
	await expect(band(page)).toBeVisible({ timeout: 60_000 });
});

test('the place users are managed in, with a link only when there is a URL', async ({ page }) => {
	const management = card(page, 'management');
	await expect(management.getByText('利用者は 基幹システム で管理しています。')).toBeVisible();
	const link = management.getByRole('link', { name: '基幹システム を開く' });
	await expect(link).toHaveAttribute('href', 'https://id.example.test/users');
	await expect(link).toHaveAttribute('rel', 'noopener noreferrer');
	await management.getByRole('checkbox').uncheck();
	await expect(management.getByRole('link')).toHaveCount(0);
	await expect(management.getByText('利用者は 基幹システム で管理しています。')).toBeVisible();
});

test('the login screen words the two refusals apart and leaves other failures alone', async ({
	page
}) => {
	const login = card(page, 'login');
	const notice = login.getByTestId('identity-login-notice');
	await expect(notice).toContainText('しばらくしてからもう一度お試しください');
	await pick(page, 'login', '確かめられない');
	await expect(notice).toContainText('管理者に連絡してください');
	await expect(notice).not.toContainText('しばらくしてから');
	await expect(login.getByTestId('joiner-login-plain')).toHaveCount(0);
	// An own account's 503 and a wrong password: the page's own text, no notice.
	await pick(page, 'login', '自前のアカウントの 503');
	await expect(notice).toHaveCount(0);
	await expect(login.getByTestId('joiner-login-plain')).toHaveText(
		'アカウントの状態を確認できませんでした。'
	);
	await pick(page, 'login', 'パスワードが違う');
	await expect(login.getByTestId('joiner-login-plain')).toHaveText(
		'ユーザー名またはパスワードが違います'
	);
});

test('the band follows the link and is announced only on a change', async ({ page }) => {
	const link = card(page, 'link');
	const live = link.getByRole('status');
	await expect(band(page)).toContainText('権限の変更は反映されていません');
	await expect(band(page)).toContainText('最後に確かめた時刻:');
	await expect(live).toHaveText('利用者管理につながらないため、権限の変更は反映されていません。');

	await pick(page, 'link', '確かめられない');
	await expect(band(page)).toHaveAttribute('data-status', 'unverified');
	await expect(band(page)).toContainText('操作を受け付けられません');
	// The time known from before stays.
	await expect(band(page)).toContainText('最後に確かめた時刻:');

	await pick(page, 'link', 'つながっている');
	await expect(band(page)).toHaveCount(0);
	await expect(live).toHaveText('利用者管理につながりました。');
});

test('switching the user drops the old session answer', async ({ page }) => {
	const link = card(page, 'link');
	await expect(band(page)).toBeVisible();
	await link.getByRole('button', { name: '利用者を切り替える（古い応答を捨てる）' }).click();
	// Cleared at once; the old read (answering "unreachable" 150 ms later) never shows.
	await expect(band(page)).toHaveCount(0);
	await page.waitForTimeout(600);
	await expect(band(page)).toHaveCount(0);
	await expect(link.getByRole('status')).toHaveText('');
});

test('axe finds nothing', async ({ page }) => {
	const results = await new AxeBuilder({ page }).include('[data-testid="joiner-demo"]').analyze();
	expect(results.violations).toEqual([]);
});
