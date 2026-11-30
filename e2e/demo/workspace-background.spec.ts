/**
 * The workspace background layer (Issue #1000) in a real browser, on /theme-lab/workspace: a
 * `DockHost` with floating windows (a list, an input, a chart) over `@banto/ui`'s
 * `WorkspaceBackground`. The unit tests
 * have no layout, no painting order and no image decoding, so this checks that
 *
 *  - the image is painted behind the windows and takes no pointer: a press on the picture reaches
 *    the host, a window is dragged and its input typed into as without a background;
 *  - Tab never lands in the background, and it is hidden from the accessibility tree;
 *  - no image (the default of the part) and an image that cannot be loaded both leave the theme's
 *    background colour, with no `<img>` left;
 *  - under reduced motion the image appears without a transition;
 *  - over the image a window is resized (pointer and keyboard), raised by a press, and reached
 *    by taps, and what is read sits on an opaque surface in every preset.
 *
 * (This spec is removed with the dock; the marked region at the end with `@banto/charts`.)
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
// [scaffold:glass] begin
test('Glass: the body of a window stays opaque with and without a background', async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'glass' });
	await page.goto('/theme-lab/workspace');
	await expect(host(page)).toBeVisible({ timeout: 60_000 });
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'glass');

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
// [scaffold:glass] end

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

// --- Readability and window operations over the picture (Issue #1000) ---------------------------
// The acceptance asks that moving, resizing and raising a window, pointer / touch / keyboard, and
// reading a list or a chart do not depend on the background. The tests above cover the move, the
// typing and the Tab order; these cover the rest, with the demo picture shown.

/** Id of the dock window painted on top at a point of the host (host coordinates). */
async function topWindowAt(page: Page, x: number, y: number): Promise<string | null> {
	const box = (await host(page).boundingBox())!;
	return page.evaluate(
		([px, py]) =>
			document
				.elementFromPoint(px, py)
				?.closest('[data-dock-window-id]')
				?.getAttribute('data-dock-window-id') ?? null,
		[box.x + x, box.y + y]
	);
}

/**
 * Whether what `target` shows sits on an opaque surface of its own window: from the element up to
 * the window, some background has alpha 1 and nothing is made translucent by `opacity`. (The
 * window's frame itself may be translucent - Glass - which is why the walk stops inside it.)
 */
async function onOpaqueSurface(target: Locator): Promise<boolean> {
	return target.evaluate((el) => {
		const alphaOf = (color: string): number => {
			// `rgb(r, g, b)` (opaque) or `rgba(...)` / `color(srgb r g b / a)` (with alpha).
			const m = /\/\s*([\d.]+)\s*\)|rgba\([^)]*,\s*([\d.]+)\)/.exec(color);
			return m ? parseFloat(m[1] ?? m[2]) : 1;
		};
		let opaque = false;
		for (
			let node: Element | null = el;
			node && !node.matches('[data-dock-window-id]');
			node = node.parentElement
		) {
			const style = getComputedStyle(node);
			if (parseFloat(style.opacity) < 1) return false;
			if (alphaOf(style.backgroundColor) === 1) opaque = true;
		}
		return opaque;
	});
}

const PRESETS = ['standard', 'glass', 'control-room'] as const;

async function openWith(page: Page, preset: (typeof PRESETS)[number]): Promise<void> {
	await primeThemeAndAuth(page, { theme: 'light', preset });
	await page.goto('/theme-lab/workspace');
	await expect(host(page)).toBeVisible({ timeout: 60_000 });
	// The preset really applied: a stored value the theme does not know falls back to Standard, and
	// the checks below would then pass on the wrong theme.
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', preset);
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
}

test('over the image, a window is resized by its corner and from the keyboard', async ({
	page
}) => {
	await open(page);
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	const list = win(page, '一覧');
	const before = (await list.boundingBox())!;

	// The bottom-right handle, dragged out.
	const handle = (await list.locator('.handle-se').boundingBox())!;
	const from = { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 };
	await page.mouse.move(from.x, from.y);
	await page.mouse.down();
	await page.mouse.move(from.x + 60, from.y + 40, { steps: 8 });
	await page.mouse.up();
	const dragged = (await list.boundingBox())!;
	expect(dragged.width).toBeGreaterThan(before.width + 40);
	expect(dragged.height).toBeGreaterThan(before.height + 25);
	expect(dragged.x).toBeCloseTo(before.x, 0);
	expect(dragged.y).toBeCloseTo(before.y, 0);

	// The keyboard mode of the title bar: arrows change the size, Enter commits.
	const mode = list.getByRole('button', { name: /キーボードでサイズ変更/ });
	await mode.focus();
	await page.keyboard.press('Enter');
	await expect(mode).toHaveAttribute('aria-pressed', 'true');
	await page.keyboard.press('ArrowRight');
	await page.keyboard.press('ArrowRight');
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('Enter');
	await expect(mode).toHaveAttribute('aria-pressed', 'false');
	const keyed = (await list.boundingBox())!;
	expect(keyed.width).toBeCloseTo(dragged.width + 20, 0);
	expect(keyed.height).toBeCloseTo(dragged.height + 10, 0);

	// The list is still there to read, and the picture too.
	await expect(list.getByText('サンプル A')).toBeVisible();
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
});

test('over the image, pressing a window that is behind brings it to the front', async ({
	page
}) => {
	await open(page);
	await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	const list = win(page, '一覧');
	const form = win(page, '入力');
	const origin = (await host(page).boundingBox())!;

	// Move the input window over the list (list: 32,32 320x220; input: 400,120 -> 260,94).
	const bar = (await form.boundingBox())!;
	await page.mouse.move(bar.x + 60, bar.y + 14);
	await page.mouse.down();
	await page.mouse.move(bar.x - 80, bar.y - 12, { steps: 8 });
	await page.mouse.up();
	const moved = (await form.boundingBox())!;
	const listBox = (await list.boundingBox())!;
	expect(moved.x).toBeLessThan(listBox.x + listBox.width - 40);
	// A point both windows cover: the middle of the overlap.
	const shared = {
		x: (moved.x + listBox.x + listBox.width) / 2 - origin.x,
		y: (moved.y + listBox.y + listBox.height) / 2 - origin.y
	};
	await expect(form).toHaveClass(/frontmost/);
	expect(await topWindowAt(page, shared.x, shared.y)).toBe('form');

	// A press on the part of the list that still shows (its title, left of the input window).
	await page.mouse.click(listBox.x + 60, listBox.y + 14);
	await expect(list).toHaveClass(/frontmost/);
	await expect(form).not.toHaveClass(/frontmost/);
	expect(await topWindowAt(page, shared.x, shared.y)).toBe('list');

	// And back: a press on the input window's own field.
	await page.getByTestId('workspace-bg-input').click();
	await expect(form).toHaveClass(/frontmost/);
	expect(await topWindowAt(page, shared.x, shared.y)).toBe('form');
});

test.describe('touch', () => {
	test.use({ hasTouch: true });

	test('over the image, taps reach the windows and never the picture', async ({ page }) => {
		await open(page);
		await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
		const list = win(page, '一覧');
		const form = win(page, '入力');

		// A tap puts the caret in the field, and its window in front.
		const input = page.getByTestId('workspace-bg-input');
		await input.tap();
		await expect(input).toBeFocused();
		await page.keyboard.type('abc');
		await expect(input).toHaveValue('abc');
		await expect(form).toHaveClass(/frontmost/);

		// A tap on a column header of the list sorts it, and raises the list.
		const header = list.getByRole('columnheader').filter({ hasText: '値' });
		await header.tap();
		await expect(header).toHaveAttribute('aria-sort', 'ascending');
		await expect(list.getByRole('row').nth(1)).toContainText('サンプル E');
		await expect(list).toHaveClass(/frontmost/);

		// A tap on the picture (no window there) changes nothing: both windows stay, the text too.
		const box = (await host(page).boundingBox())!;
		await page.touchscreen.tap(box.x + box.width - 20, box.y + box.height - 20);
		await expect(list).toBeVisible();
		await expect(input).toHaveValue('abc');
		await expect(layer(page)).toHaveAttribute('data-state', 'loaded');
	});
});

for (const preset of PRESETS) {
	test(`${preset}: the list is read on an opaque surface with and without the image`, async ({
		page
	}) => {
		await openWith(page, preset);
		const grid = page.getByTestId('workspace-bg-grid');
		await expect(grid.getByText('サンプル A')).toBeVisible();
		expect(await onOpaqueSurface(grid)).toBe(true);
		await pick(page, 'なし');
		await expect(layer(page)).toHaveAttribute('data-state', 'none');
		expect(await onOpaqueSurface(grid)).toBe(true);
		await pick(page, '読み込めない画像');
		await expect(layer(page)).toHaveAttribute('data-state', 'error');
		expect(await onOpaqueSurface(grid)).toBe(true);
	});
}
// [scaffold:charts] begin
for (const preset of PRESETS) {
	test(`${preset}: the trend is read on an opaque surface, and a press raises its window`, async ({
		page
	}) => {
		await openWith(page, preset);
		const trend = page.getByTestId('workspace-bg-trend');
		await expect(trend.getByRole('img', { name: '汎用の値のトレンド（見本）' })).toBeVisible();
		expect(await onOpaqueSurface(trend)).toBe(true);
		await pick(page, 'なし');
		await expect(layer(page)).toHaveAttribute('data-state', 'none');
		expect(await onOpaqueSurface(trend)).toBe(true);
		await pick(page, '読み込めない画像');
		await expect(layer(page)).toHaveAttribute('data-state', 'error');
		await expect(trend.getByRole('img', { name: '汎用の値のトレンド（見本）' })).toBeVisible();
		expect(await onOpaqueSurface(trend)).toBe(true);
		await pick(page, '見本');
		await expect(layer(page)).toHaveAttribute('data-state', 'loaded');

		// A press on the chart raises its window (the stacking itself is checked above).
		await page.getByTestId('workspace-bg-input').click();
		await expect(win(page, '入力')).toHaveClass(/frontmost/);
		await trend.click();
		await expect(win(page, 'トレンド')).toHaveClass(/frontmost/);
		await expect(win(page, '入力')).not.toHaveClass(/frontmost/);
	});
}
// [scaffold:charts] end
