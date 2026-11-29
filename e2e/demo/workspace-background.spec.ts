/**
 * The workspace background layer (Issue #1000) in a real browser, on /theme-lab/workspace: a
 * `DockHost` with two floating windows over `@banto/ui`'s `WorkspaceBackground`. The unit tests
 * have no layout, no painting order and no image decoding, so this checks that
 *
 *  - the image is painted behind the windows and takes no pointer: a press on the picture reaches
 *    the host, a window is dragged and its input typed into as without a background;
 *  - Tab never lands in the background, and it is hidden from the accessibility tree;
 *  - no image (the default of the part) and an image that cannot be loaded both leave the theme's
 *    background colour, with no `<img>` left;
 *  - under reduced motion the image appears without a transition.
 *
 * (This spec is removed with the dock.)
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

const stage = (page: Page): Locator => page.getByTestId('workspace-bg-stage');
const host = (page: Page): Locator => stage(page).locator('[data-dock-host]');
const layer = (page: Page): Locator => host(page).locator('.banto-workspace-bg');
const image = (page: Page): Locator => layer(page).locator('img');
const win = (page: Page, title: string): Locator => host(page).getByRole('dialog', { name: title });

/** Picks a segment of the "background image" control (its radios are under their labels). */
async function pick(page: Page, label: string): Promise<void> {
	await page.getByRole('radiogroup').getByText(label, { exact: true }).click();
}

async function open(page: Page): Promise<void> {
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'standard' });
	await page.goto('/theme-lab/workspace');
	await expect(host(page)).toBeVisible({ timeout: 60_000 });
}

test.beforeEach(async ({ page }) => {
	await page.setViewportSize({ width: 1280, height: 900 });
});

test('the image loads behind the windows and takes no pointer', async ({ page }) => {
	await open(page);
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	await expect(image(page)).toHaveCSS('opacity', '0.5');
	await expect(layer(page)).toHaveCSS('pointer-events', 'none');

	// A point of the host no window covers: the hit goes to the host, not to the picture.
	const box = (await host(page).boundingBox())!;
	const hit = await page.evaluate(
		([x, y]) => {
			const el = document.elementFromPoint(x, y);
			return {
				inBackground: !!el?.closest('[data-dock-background]'),
				isHost: !!el?.matches('[data-dock-host]')
			};
		},
		[box.x + box.width - 20, box.y + box.height - 20]
	);
	expect(hit).toEqual({ inBackground: false, isHost: true });

	// A window still moves by its title bar and its input still takes text.
	const form = win(page, '入力');
	const before = (await form.boundingBox())!;
	await page.mouse.move(before.x + 60, before.y + 14);
	await page.mouse.down();
	await page.mouse.move(before.x + 160, before.y + 94, { steps: 8 });
	await page.mouse.up();
	const after = (await form.boundingBox())!;
	expect(after.x).toBeGreaterThan(before.x + 50);
	expect(after.y).toBeGreaterThan(before.y + 40);

	const input = page.getByTestId('workspace-bg-input');
	await input.click();
	await page.keyboard.type('abc');
	await expect(input).toHaveValue('abc');
});

test('the background is out of the tab order and of the accessibility tree', async ({ page }) => {
	await open(page);
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	await expect(host(page).locator('[data-dock-background]')).toHaveAttribute('aria-hidden', 'true');
	await expect(host(page).locator('[data-dock-background]')).toHaveAttribute('inert', '');

	await page.getByTestId('workspace-bg-dim').focus();
	for (let i = 0; i < 40; i += 1) {
		await page.keyboard.press('Tab');
		const inBackground = await page.evaluate(
			() => !!document.activeElement?.closest('[data-dock-background]')
		);
		expect(inBackground).toBe(false);
	}
});

test('no image and an unloadable image leave the theme background colour', async ({ page }) => {
	await open(page);
	const themeBg = await host(page).evaluate((el) => getComputedStyle(el).backgroundColor);

	await pick(page, '読み込めない画像');
	await expect(layer(page)).toHaveAttribute('data-state', 'error');
	await expect(image(page)).toHaveCount(0);
	await expect(layer(page)).toHaveCSS('background-color', themeBg);
	await expect(page.getByTestId('workspace-bg-status')).toContainText('読み込めませんでした');

	await pick(page, 'なし');
	await expect(layer(page)).toHaveAttribute('data-state', 'none');
	await expect(image(page)).toHaveCount(0);
	await expect(layer(page)).toHaveCSS('background-color', themeBg);

	// Back to the demo picture, dimmed further.
	await pick(page, '見本');
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	await page.getByTestId('workspace-bg-dim').fill('80');
	await expect(image(page)).toHaveCSS('opacity', '0.2');
});

test('Glass: the body of a window stays opaque with and without a background', async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'glass' });
	await page.goto('/theme-lab/workspace');
	await expect(host(page)).toBeVisible({ timeout: 60_000 });

	const alpha = (): Promise<number> =>
		page.getByTestId('workspace-bg-input').evaluate((el) => {
			const body = el.closest('.panel-body')!;
			const c = getComputedStyle(body).backgroundColor;
			// `rgb(r, g, b)` (opaque) or `rgba(...)` / `color(srgb r g b / a)` (with alpha).
			const m = /\/\s*([\d.]+)\s*\)|rgba\([^)]*,\s*([\d.]+)\)/.exec(c);
			return m ? parseFloat(m[1] ?? m[2]) : 1;
		});

	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	expect(await alpha()).toBe(1);
	await pick(page, 'なし');
	await expect(layer(page)).toHaveAttribute('data-state', 'none');
	expect(await alpha()).toBe(1);
});

test('selecting the same broken image again after none loads it again', async ({ page }) => {
	await open(page);
	await pick(page, '読み込めない画像');
	await expect(layer(page)).toHaveAttribute('data-state', 'error');
	await pick(page, 'なし');
	await pick(page, '読み込めない画像');
	await expect(layer(page)).toHaveAttribute('data-state', 'error');
	await pick(page, 'なし');
	await pick(page, '見本');
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
});

test('reduced motion: the image appears without a transition', async ({ page }) => {
	await page.emulateMedia({ reducedMotion: 'reduce' });
	await open(page);
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	const duration = await image(page).evaluate((el) => {
		const style = getComputedStyle(el);
		return style.transitionProperty === 'none' ? 0 : parseFloat(style.transitionDuration);
	});
	expect(duration).toBe(0);
});
