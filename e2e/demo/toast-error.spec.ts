/**
 * An error toast stays until dismissed (#1326): it outlives the 4 s of the
 * other kinds, its close button works from the keyboard and by touch, and
 * while a modal is open (its button inert then) it lets the pointer through.
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

test.use({ hasTouch: true });

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

/** Buttons of the /ui-demo ToastHost card (in order: success, error, info, warning). */
async function toastButtons(page: Page) {
	await page.goto('/ui-demo');
	const buttons = page
		.getByTestId('ui-demo-toast-undone')
		.locator('xpath=ancestor::*[contains(@class,"row")][1]')
		.locator('button');
	await expect(buttons.first()).toBeVisible({ timeout: 60_000 });
	return { success: buttons.nth(0), error: buttons.nth(1), warning: buttons.nth(3) };
}

const errors = (page: Page) => page.locator('.toast-host .toast[data-kind="error"]');

test('an error stays (one toast however often) and is closed by keyboard or touch', async ({
	page
}) => {
	const push = await toastButtons(page);
	await push.error.click();
	await push.error.click();
	await push.success.click();
	// The success toast timing out is the clock for "longer than the default".
	await expect(page.locator('.toast[data-kind="success"]')).toHaveCount(0, { timeout: 10_000 });
	await expect(errors(page)).toHaveCount(1);

	const close = errors(page).getByRole('button', { name: '閉じる' });
	await close.focus();
	await page.keyboard.press('Enter');
	await expect(errors(page)).toHaveCount(0);

	await push.error.click();
	await close.tap();
	await expect(errors(page)).toHaveCount(0);
});

// The buttons are clicked from script here: a real click would move the focus,
// and the toasts of a low window would cover them.
const press = (button: Locator) => button.evaluate((el: HTMLElement) => el.click());

test('a new success is in view however many errors wait, wherever they are scrolled', async ({
	page
}) => {
	await page.setViewportSize({ width: 800, height: 240 });
	const push = await toastButtons(page);
	// An error and a few (timed) warnings: far more than the stack holds here.
	await press(push.error);
	for (let i = 0; i < 4; i++) await press(push.warning);
	const alerts = page.locator('.toast-scroll.urgent');
	await press(push.success);
	await expect
		.poll(() => alerts.evaluate((el) => el.scrollHeight - el.clientHeight))
		.toBeGreaterThan(0);
	const successInView = () =>
		page
			.locator('.toast[data-kind="success"]')
			.last()
			.evaluate((toast) => {
				const box = toast.getBoundingClientRect();
				const at = (y: number) => toast.contains(document.elementFromPoint(box.x + 20, y));
				return at(box.top + 4) && at(box.bottom - 4);
			});
	await expect.poll(successInView).toBe(true);

	// Scrolled up to read: the next success still shows.
	await alerts.evaluate((el) => (el.scrollTop = -el.scrollHeight));
	await press(push.success);
	await expect.poll(successInView).toBe(true);
});

test('the same error again keeps the focus on its close button', async ({ page }) => {
	const push = await toastButtons(page);
	await press(push.error);
	const close = errors(page).getByRole('button', { name: '閉じる' });
	await close.focus();
	const first = await close.elementHandle();
	await press(push.error);
	await expect.poll(() => first?.evaluate((el) => el.isConnected)).toBe(false);
	await expect(close).toBeFocused();
	await page.keyboard.press('Enter');
	await expect(errors(page)).toHaveCount(0);
});

test('under a modal the toast does not take clicks from what it covers', async ({ page }) => {
	const push = await toastButtons(page);
	await push.error.click();
	const toastTakesPoint = () =>
		errors(page).evaluate((toast) => {
			const box = toast.getBoundingClientRect();
			const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
			return toast.contains(hit);
		});
	// The slide-in moves the box for a moment.
	await expect.poll(toastTakesPoint).toBe(true);

	await page.getByTestId('ui-demo-open-drawer').click();
	await expect(page.getByRole('dialog')).toBeVisible();
	await expect.poll(toastTakesPoint).toBe(false);

	await page.keyboard.press('Escape');
	await expect(page.getByRole('dialog')).toHaveCount(0);
	await expect.poll(toastTakesPoint).toBe(true);
});

test('logging out drops the error toast', async ({ page }) => {
	const push = await toastButtons(page);
	await push.error.click();
	await expect(errors(page)).toHaveCount(1);
	await page.getByRole('button', { name: 'ユーザーメニューを開く' }).click();
	await page.getByRole('menuitem', { name: 'ログアウト' }).click();
	await expect(page).toHaveURL(/\/login/);
	await expect(errors(page)).toHaveCount(0);
});
