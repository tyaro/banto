/**
 * Sidebar toggle. Above 900px the ONE fold button is pinned to the bottom of
 * the sidebar, below the menu (the header does not carry it); at
 * <=900px the header's button opens/closes the drawer. Same `visual` project as
 * the other specs here (vite preview, browser demo mode).
 */
import { expect, test, type Page } from '@playwright/test';
import { DIAGONAL_MATRIX, primeKiosk, primeThemeAndAuth } from './theme';

async function gotoDashboard(page: Page): Promise<void> {
	await page.goto('/dashboard');
	await expect(page.getByRole('heading', { name: 'ダッシュボード' })).toBeVisible();
}

test.describe('sidebar toggle', () => {
	test.beforeEach(async ({ page }) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	});

	test('>900px: the button at the bottom folds / unfolds the sidebar, in place', async ({
		page
	}) => {
		await page.setViewportSize({ width: 1440, height: 900 });
		await gotoDashboard(page);
		const aside = page.locator('#app-sidebar');
		const collapse = aside.getByRole('button', { name: 'サイドバーをたたむ' });
		await expect(collapse).toHaveAttribute('aria-expanded', 'true');
		await expect(collapse).toHaveAttribute('aria-controls', 'app-sidebar');
		const wide = (await aside.boundingBox())!.width;
		// The visible word is part of the accessible name (WCAG 2.5.3).
		await expect(collapse).toHaveText('たたむ');
		const mark = aside.locator('.brand-mark');
		const icon = collapse.locator('svg');
		const logo = (await mark.boundingBox())!;
		const spot = (await icon.boundingBox())!;
		const row = (await collapse.boundingBox())!;

		// At the bottom, same row height as a menu item, icon and logo mark on
		// the menu's icon column; the header has no toggle.
		const link = aside.getByRole('link').first();
		const linkBox = (await link.boundingBox())!;
		const linkIcon = (await link.locator('svg').boundingBox())!;
		expect(row.y + row.height).toBeGreaterThan(900 - 20);
		expect(row.height).toBeCloseTo(linkBox.height, 0);
		expect(spot.x).toBeCloseTo(linkIcon.x, 0);
		expect(logo.x + logo.width / 2).toBeCloseTo(linkIcon.x + linkIcon.width / 2, 0);
		await expect(page.locator('header').getByRole('button', { name: /サイドバー/ })).toHaveCount(0);

		await collapse.click();
		const expand = aside.getByRole('button', { name: 'サイドバーを開く' });
		await expect(expand).toHaveAttribute('aria-expanded', 'false');
		await expect.poll(async () => (await aside.boundingBox())!.width).toBeLessThan(wide);
		// Folded: the logo mark stays (only the name is hidden), neither it nor the
		// button's icon moves, and the button keeps focus.
		await expect(aside.getByText('Banto', { exact: true })).toBeHidden();
		await expect(mark).toBeVisible();
		await expect(expand).toBeFocused();
		await expect.poll(async () => await expand.locator('svg').boundingBox()).toEqual(spot);
		expect(await mark.boundingBox()).toEqual(logo);

		await expand.click();
		await expect(aside.getByRole('button', { name: 'サイドバーをたたむ' })).toHaveAttribute(
			'aria-expanded',
			'true'
		);
		await expect.poll(async () => (await aside.boundingBox())!.width).toBe(wide);
		await expect(aside.getByText('Banto', { exact: true })).toBeVisible();

		// The logo is not a control: pressing it changes nothing.
		await aside.locator('.brand-mark').click({ force: true });
		expect((await aside.boundingBox())!.width).toBe(wide);
		await expect(aside.getByRole('button')).toHaveCount(1);
	});

	test('<=900px: the same button opens / closes the drawer, Esc closes it', async ({ page }) => {
		await page.setViewportSize({ width: 768, height: 900 });
		await gotoDashboard(page);
		const aside = page.locator('#app-sidebar');
		const header = page.locator('header');
		// Only the header's drawer button exists here; the sidebar's fold button is not rendered.
		await expect(aside.getByRole('button')).toHaveCount(0);
		const open = header.getByRole('button', { name: 'サイドバーを開く' });
		await expect(open).toHaveAttribute('aria-expanded', 'false');
		await expect(aside).not.toHaveClass(/overlay-open/);

		await open.click();
		await expect(aside).toHaveClass(/overlay-open/);
		const close = header.getByRole('button', { name: 'サイドバーを閉じる' });
		await expect(close).toHaveAttribute('aria-expanded', 'true');

		// The drawer (z-index above the header) covers the button, as the old
		// hamburger was: pointer users close via the backdrop, keyboard users
		// via the still-focused button.
		await close.focus();
		await page.keyboard.press('Enter');
		await expect(aside).not.toHaveClass(/overlay-open/);
		await expect(open).toHaveAttribute('aria-expanded', 'false');

		await open.click();
		await expect(aside).toHaveClass(/overlay-open/);
		await page.keyboard.press('Escape');
		await expect(aside).not.toHaveClass(/overlay-open/);
	});

	test('<=900px: a closed drawer is inert, and focus inside it moves to the header button', async ({
		page
	}) => {
		await page.setViewportSize({ width: 768, height: 900 });
		await gotoDashboard(page);
		const aside = page.locator('#app-sidebar');
		const header = page.locator('header');
		// Closed: its links are off screen and out of the tab order.
		await expect(aside).toHaveJSProperty('inert', true);

		// Open, focus a link, widen (the drawer closes), narrow again: the same
		// <aside> stays mounted off screen and must not keep a focusable link.
		await header.getByRole('button', { name: 'サイドバーを開く' }).click();
		await expect(aside).toHaveJSProperty('inert', false);
		await aside.getByRole('link').first().focus();
		await page.setViewportSize({ width: 1440, height: 900 });
		await expect(aside).toHaveJSProperty('inert', false);
		await page.setViewportSize({ width: 768, height: 900 });
		await expect(aside).toHaveJSProperty('inert', true);
		await expect(aside).not.toHaveClass(/overlay-open/);
		await expect(page.locator('#app-sidebar a:focus')).toHaveCount(0);

		// Esc with focus on a link: focus goes to the header's button, not <body>.
		const open = header.getByRole('button', { name: 'サイドバーを開く' });
		await open.click();
		await aside.getByRole('link').first().focus();
		await page.keyboard.press('Escape');
		await expect(aside).toHaveJSProperty('inert', true);
		await expect(header.getByRole('button', { name: 'サイドバーを開く' })).toBeFocused();
	});

	test('keyboard: the fold button is the last focusable control of the sidebar', async ({
		page
	}) => {
		await page.setViewportSize({ width: 1440, height: 900 });
		await gotoDashboard(page);
		const last = page.locator('#app-sidebar').locator('a, button, [tabindex]').last();
		await expect(last).toHaveAccessibleName('サイドバーをたたむ');
		await last.focus();
		await expect(last).toBeFocused();
	});

	test('low window, long menu: only the menu scrolls, the button stays in view', async ({
		page
	}) => {
		await page.setViewportSize({ width: 1440, height: 260 });
		await gotoDashboard(page);
		const aside = page.locator('#app-sidebar');
		const menu = aside.locator('.nav-scroll');
		expect(await menu.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
		const button = aside.getByRole('button', { name: 'サイドバーをたたむ' });
		await expect(button).toBeInViewport({ ratio: 1 });
		const spot = (await button.boundingBox())!;
		await menu.evaluate((el) => el.scrollTo(0, el.scrollHeight));
		await expect(aside.getByRole('link').last()).toBeInViewport();
		expect(await button.boundingBox()).toEqual(spot);
		await button.click();
		await expect(aside.getByRole('button', { name: 'サイドバーを開く' })).toBeInViewport({
			ratio: 1
		});
	});

	test('kiosk (folded by default) keeps the button in the sidebar', async ({ page }) => {
		await primeKiosk(page);
		await page.setViewportSize({ width: 1440, height: 900 });
		await gotoDashboard(page);
		await expect(
			page.locator('#app-sidebar').getByRole('button', { name: 'サイドバーを開く' })
		).toBeVisible();
	});
});
