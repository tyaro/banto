/**
 * Theme lab (Issue #690): /theme-lab in the demo build. The knobs change the
 * preview (a nested data-theme element) and the exported CSS, never the shell.
 * Runs against `vite dev` with VITE_BANTO_DEMO=1 (the `demo` project).
 *
 * The dev server hydrates late, so an input made before hydration is lost:
 * the first change goes inside `toPass()` and repeats until it shows.
 */
import { expect, test } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

test.beforeEach(async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
});

test('the page opens with nothing to export, and the sidebar lists it', async ({ page }) => {
	await page.goto('/theme-lab');
	await expect(
		page.getByRole('heading', { name: 'プレビュー', level: 2, exact: true })
	).toBeVisible({ timeout: 60_000 });
	await expect(page.getByTestId('theme-lab-export-default')).toBeVisible();
	await expect(page.getByTestId('theme-lab-css')).toHaveText(':root {\n}\n');
	const nav = page.getByRole('navigation', { name: '主要ナビゲーション' });
	await expect(nav.getByRole('link', { name: 'テーマを試す', exact: true })).toBeVisible();
});

test('hue: the export and the preview change, the shell does not', async ({ page }) => {
	await page.goto('/theme-lab');
	const hue = page.getByRole('spinbutton', { name: 'ブランド色相', exact: true });
	await expect(async () => {
		await hue.fill('150', { timeout: 2_000 });
		await expect(page.getByTestId('theme-lab-css')).toContainText('--banto-brand-hue: 150;', {
			timeout: 2_000
		});
	}).toPass({ timeout: 60_000 });
	await expect(page.getByTestId('theme-lab-export-default')).toHaveCount(0);

	const preview = page.getByTestId('theme-lab-preview');
	const hueOf = (selector: string) =>
		page.evaluate(
			(sel) =>
				getComputedStyle(document.querySelector(sel) as Element)
					.getPropertyValue('--banto-brand-hue')
					.trim(),
			selector
		);
	await expect(preview).toHaveAttribute('style', /--banto-brand-hue: 150/);
	expect(await hueOf('[data-testid="theme-lab-preview"]')).toBe('150');
	expect(await hueOf('html')).toBe('258');

	// back to the default: nothing to export again
	await page.getByRole('button', { name: '既定に戻す', exact: true }).click();
	await expect(page.getByTestId('theme-lab-css')).toHaveText(':root {\n}\n');
});

test('density, light / dark and corner radius reach the preview and the export', async ({
	page
}) => {
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(async () => {
		await page.getByText('compact', { exact: true }).click({ timeout: 2_000 });
		await expect(preview).toHaveAttribute('data-banto-density', 'compact', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await expect(page.getByTestId('theme-lab-css')).toContainText("applyDensity('compact')");
	// The sample grid follows the preview's density without being recreated (#692).
	const rowHeights = () =>
		preview
			.getByRole('grid')
			.locator('[role="row"]:has([data-cell-row])')
			.evaluateAll((rows) => rows.map((row) => row.getBoundingClientRect().height));
	await expect.poll(async () => [...new Set(await rowHeights())]).toEqual([32]);
	await page.getByText('touch', { exact: true }).click();
	await expect.poll(async () => [...new Set(await rowHeights())]).toEqual([52]);

	await page.getByText('ダーク', { exact: true }).click();
	await expect(preview).toHaveAttribute('data-theme', 'dark');
	// the shell stays in the theme the test primed
	await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');

	await page.getByTestId('theme-lab-radius').fill('12');
	await expect(page.getByTestId('theme-lab-css')).toContainText('--banto-radius-md: 12px;');
	await expect(page.getByTestId('theme-lab-css')).toContainText('--banto-radius-lg: 20px;');
});

test('contrast: ratios are listed and the default hue passes', async ({ page }) => {
	await page.goto('/theme-lab');
	const list = page.getByTestId('theme-lab-contrast');
	await expect(list).toBeVisible({ timeout: 60_000 });
	await expect(list.getByText('primary の上の文字', { exact: true })).toBeVisible();
	await expect(page.getByTestId('theme-lab-contrast-note')).toHaveText('すべて 4.5:1 以上です。');
});

// The preview carries its own density: the values do not come from the shell.
const previewPx = (page: import('@playwright/test').Page, name: string) =>
	page.evaluate((n) => {
		const el = document.querySelector('[data-testid="theme-lab-preview"]') as HTMLElement;
		const probe = document.createElement('div');
		probe.style.width = `var(${n})`;
		el.appendChild(probe);
		const px = getComputedStyle(probe).width;
		probe.remove();
		return px;
	}, name);

test('density: standard in the preview holds while the shell is compact', async ({ page }) => {
	await page.goto('/theme-lab');
	await expect(page.getByTestId('theme-lab-preview')).toBeVisible({ timeout: 60_000 });
	await page.evaluate(() => document.documentElement.setAttribute('data-banto-density', 'compact'));
	expect(await previewPx(page, '--banto-control-height')).toBe('36px');
	expect(await previewPx(page, '--banto-space-4')).toBe('14px');
});

test('density: touch in the preview is 16px based while the shell is standard', async ({
	page
}) => {
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(async () => {
		await page.getByText('touch', { exact: true }).click({ timeout: 2_000 });
		await expect(preview).toHaveAttribute('data-banto-density', 'touch', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	expect(await previewPx(page, '--banto-space-4')).toBe('16px');
	expect(await previewPx(page, '--banto-control-height')).toBe('48px');
	const lg = parseFloat(await previewPx(page, '--banto-font-size-lg'));
	expect(lg).toBeGreaterThan(18.2);
	expect(lg).toBeLessThan(18.4);
	// BantoGrid sets its row height inline from the rowHeight prop, not the CSS variable
	await expect(preview.locator('[role="row"][aria-rowindex="2"]')).toHaveCSS('height', '52px');
});

test('density: compact, standard and reset in the preview hold while the shell is touch', async ({
	page
}) => {
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(preview).toBeVisible({ timeout: 60_000 });
	// the shell's touch block also sets values compact leaves alone (control-height-sm, font size)
	await page.evaluate(() => document.documentElement.setAttribute('data-banto-density', 'touch'));

	await expect(async () => {
		await page.getByText('compact', { exact: true }).click({ timeout: 2_000 });
		await expect(preview).toHaveAttribute('data-banto-density', 'compact', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	expect(await previewPx(page, '--banto-control-height')).toBe('32px');
	expect(await previewPx(page, '--banto-control-height-sm')).toBe('28px');
	expect(await previewPx(page, '--banto-space-4')).toBe('10.5px');
	expect(await previewPx(page, '--banto-font-size')).toBe('14px');

	const expectStandard = async () => {
		await expect(preview).not.toHaveAttribute('data-banto-density');
		expect(await previewPx(page, '--banto-control-height')).toBe('36px');
		expect(await previewPx(page, '--banto-control-height-sm')).toBe('28px');
		expect(await previewPx(page, '--banto-space-4')).toBe('14px');
		expect(await previewPx(page, '--banto-font-size')).toBe('14px');
	};
	await page.getByText('標準', { exact: true }).click();
	await expectStandard();

	await page.getByText('compact', { exact: true }).click();
	await expect(preview).toHaveAttribute('data-banto-density', 'compact');
	await page.getByRole('button', { name: '既定に戻す', exact: true }).click();
	await expectStandard();
});

// control-room preset (Issue #1000): the lab scopes it to the preview, it is
// dark under light and dark alike, and A / B differ only in the radius tokens.
test('control-room: the preview is dark in both themes, and the corners switch B / A', async ({
	page
}) => {
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(async () => {
		await page.getByText('コントロールルーム', { exact: true }).click({ timeout: 2_000 });
		await expect(preview).toHaveAttribute('data-banto-preset', 'control-room', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	// the shell keeps its own preset
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'standard');
	// the public .banto-title-plate class works on a plain section
	const plate = page.getByTestId('theme-lab-title-plate').locator('.banto-title-plate__text');
	await expect(plate).toHaveCSS('clip-path', /polygon/);

	const looks = () =>
		preview.evaluate((el) => {
			const style = getComputedStyle(el);
			return {
				scheme: style.colorScheme,
				bg: style.backgroundColor,
				radii: ['sm', 'md', 'lg'].map((s) => style.getPropertyValue(`--banto-radius-${s}`).trim())
			};
		});
	await expect(preview).toHaveAttribute('data-theme', 'light');
	const light = await looks();
	expect(light.scheme).toBe('dark');
	expect(light.radii).toEqual(['8px', '8px', '12px']);
	await page.getByText('ダーク', { exact: true }).click();
	await expect(preview).toHaveAttribute('data-theme', 'dark');
	expect((await looks()).bg).toBe(light.bg);

	await page.getByText('A シャープ', { exact: true }).click();
	expect((await looks()).radii).toEqual(['2px', '2px', '0px']);
	const css = page.getByTestId('theme-lab-css');
	await expect(css).toContainText(":root[data-banto-preset='control-room'] {");
	await expect(css).toContainText('--banto-radius-lg: 0px;');
	await expect(css).not.toContainText('--banto-brand-hue');

	// the card title is a plate narrower than the card, and a long title wraps inside it
	const plates = await preview
		.locator('.surface-card h2 .banto-title-plate__text')
		.evaluateAll((els) =>
			els.map((el) => {
				const plate = el.getBoundingClientRect();
				const card = el.closest('.surface-card')!.getBoundingClientRect();
				return plate.right <= card.right && plate.left >= card.left && plate.width < card.width;
			})
		);
	expect(plates.length).toBeGreaterThanOrEqual(2);
	expect(plates.every(Boolean)).toBe(true);

	// the modal opened from the preview takes the preview's preset
	await page.getByTestId('theme-lab-modal-open').click();
	const dialog = page.getByRole('dialog', { name: '表示設定' });
	await expect(dialog).toBeVisible();
	expect(await dialog.evaluate((el) => el.closest('[data-banto-preset]')?.tagName)).toBe('DIV');
	await dialog.getByRole('button', { name: '適用する', exact: true }).click();
	await expect(dialog).toBeHidden();
});

// Preset boundary (#1000 review): the preview carries its own preset, so the
// shell's preset stops there. With a control-room shell, Standard in the lab
// shows no control-room decoration, and it comes back with Control Room.
test('control-room shell: the preview is a preset boundary', async ({ page }) => {
	// a later init script wins over the one of beforeEach
	await primeThemeAndAuth(page, { theme: 'light', preset: 'control-room' });
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'control-room', {
		timeout: 60_000
	});
	await expect(preview).toHaveAttribute('data-banto-preset', 'standard');

	const looks = () =>
		preview.evaluate((el) => {
			const one = (selector: string) => {
				const found = el.querySelector(selector);
				if (!found) throw new Error(`no ${selector}`);
				return found;
			};
			const card = one('.surface-card h2.banto-title-plate');
			// the public classes on a plain section of the page (no @banto/ui part)
			const plain = one('[data-testid="theme-lab-title-plate"] .banto-title-plate');
			const plainText = one('[data-testid="theme-lab-title-plate"] .banto-title-plate__text');
			const button = getComputedStyle(one('.banto-btn--primary'));
			return {
				cardClip: getComputedStyle(one('.surface-card h2 .banto-title-plate__text')).clipPath,
				cardRule: getComputedStyle(card, '::after').content,
				cardHeaderMargin: getComputedStyle(card.closest('header')!).marginLeft,
				plainClip: getComputedStyle(plainText).clipPath,
				plainRule: getComputedStyle(plain, '::after').content,
				plainDisplay: getComputedStyle(plain).display,
				buttonBorder: button.borderTopColor,
				buttonShadow: button.boxShadow
			};
		});
	const expectStandard = async () => {
		const s = await looks();
		expect(s.cardClip).toBe('none');
		expect(s.cardRule).toBe('none');
		expect(s.cardHeaderMargin).toBe('0px');
		expect(s.plainClip).toBe('none');
		expect(s.plainRule).toBe('none');
		expect(s.plainDisplay).toBe('block');
		expect(s.buttonShadow).toBe('none');
		return s;
	};
	// the shell's own card (outside the preview) keeps the control-room plate throughout
	const shellPlate = page.locator('.side .surface-card h2 .banto-title-plate__text').first();
	await expect(shellPlate).toHaveCSS('clip-path', /polygon/);

	const before = await expectStandard();

	await expect(async () => {
		await page.getByText('コントロールルーム', { exact: true }).click({ timeout: 2_000 });
		await expect(preview).toHaveAttribute('data-banto-preset', 'control-room', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	const inside = await looks();
	expect(inside.cardClip).toMatch(/polygon/);
	expect(inside.cardRule).toBe('""');
	expect(inside.cardHeaderMargin).not.toBe('0px');
	expect(inside.plainClip).toMatch(/polygon/);
	expect(inside.plainRule).toBe('""');
	expect(inside.plainDisplay).toBe('flex');
	expect(inside.buttonShadow).not.toBe('none');
	expect(inside.buttonBorder).not.toBe(before.buttonBorder);

	await page.getByText('スタンダード', { exact: true }).click();
	await expect(preview).toHaveAttribute('data-banto-preset', 'standard');
	expect(await expectStandard()).toEqual(before);
	await expect(shellPlate).toHaveCSS('clip-path', /polygon/);
});

// The same boundary for glass: its grid opt-out pins the surface roles of the
// shell's theme, which must not reach a Standard preview of the other theme.
test('glass shell: the grid in the Standard preview keeps the roles of its own theme', async ({
	page
}) => {
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'glass' });
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'glass', {
		timeout: 60_000
	});
	await expect(preview).toHaveAttribute('data-theme', 'light');
	const roles = await preview.evaluate((el) => {
		const grid = el.querySelector('.banto-grid');
		if (!grid) throw new Error('no grid in the preview');
		const read = (node: Element) =>
			['--banto-surface', '--banto-surface-raised', '--banto-border'].map((name) =>
				getComputedStyle(node).getPropertyValue(name).trim()
			);
		return { preview: read(el), grid: read(grid) };
	});
	expect(roles.grid).toEqual(roles.preview);
});

// The tokens only the preset sets are not re-derived by a nested data-theme
// (#1092 review, P3): glass's blur was inherited by the Standard preview, so a
// card there kept `backdrop-filter`. The boundary puts them back, and the
// shell's own card keeps the blur.
test('glass shell: the Standard preview has no blur and no page image', async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'glass' });
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'glass', {
		timeout: 60_000
	});
	await expect(preview).toHaveAttribute('data-banto-preset', 'standard');
	await expect(preview.locator('.surface-card').first()).toHaveCSS('backdrop-filter', 'none');
	const tokens = (el: Element) =>
		['--banto-backdrop', '--banto-bg-image'].map((name) =>
			getComputedStyle(el).getPropertyValue(name).trim()
		);
	expect(await preview.evaluate(tokens)).toEqual(['none', 'none']);
	// outside the preview the shell is still glass
	await expect(page.locator('.side .surface-card').first()).toHaveCSS('backdrop-filter', /blur/);
});

// The modal is not in the preview's flow but still inside it, and its panel
// reads the same token (OverlayPanel's `.panel`): a card is not the only path.
test('glass shell: the modal of the Standard preview has no blur', async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'glass' });
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'glass', {
		timeout: 60_000
	});
	await expect(preview).toHaveAttribute('data-banto-preset', 'standard');
	const dialog = page.getByRole('dialog', { name: '表示設定' });
	await expect(async () => {
		await page.getByTestId('theme-lab-modal-open').click({ timeout: 2_000 });
		await expect(dialog).toBeVisible({ timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await expect(dialog).toHaveCSS('backdrop-filter', 'none');
});

// ---- control-room + glass (asset boundary: remove this region with
// control-room, keep the glass tests above when only control-room goes) ----
// Control Room in the preview of a glass shell sets the same two tokens on its
// own element, so the blur is gone there as well.
test('glass shell: Control Room in the preview has no blur either', async ({ page }) => {
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'glass' });
	await page.goto('/theme-lab');
	const preview = page.getByTestId('theme-lab-preview');
	await expect(page.locator('html')).toHaveAttribute('data-banto-preset', 'glass', {
		timeout: 60_000
	});
	await expect(async () => {
		await page.getByText('コントロールルーム', { exact: true }).click({ timeout: 2_000 });
		await expect(preview).toHaveAttribute('data-banto-preset', 'control-room', { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
	await expect(preview.locator('.surface-card').first()).toHaveCSS('backdrop-filter', 'none');
});
// ---- end control-room + glass ----
