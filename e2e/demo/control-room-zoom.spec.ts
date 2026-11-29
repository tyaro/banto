/**
 * Display zoom 200% (Issue #1000 acceptance: "raising the display scale loses no text or
 * control, and what is needed can be scrolled to"). Browser zoom halves the CSS viewport, so
 * 1280x800 at 200% is a 640x400 viewport; that is what these tests use, on /theme-lab (the
 * preview with the control-room preset, and with standard for comparison) and on
 * /theme-lab/workspace. The WebView2 zoom of the real Tauri shell is out of scope (#757).
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import { primeThemeAndAuth, type ThemePreset } from '../visual/theme';

test.setTimeout(120_000);

const ZOOMED = { width: 640, height: 400 };

const preview = (page: Page): Locator => page.getByTestId('theme-lab-preview');

async function openLab(page: Page, preset: ThemePreset): Promise<void> {
	await page.setViewportSize(ZOOMED);
	await primeThemeAndAuth(page, { theme: 'light', preset });
	await page.goto('/theme-lab');
	await expect(preview(page)).toBeVisible({ timeout: 60_000 });
	// The dev server hydrates late: repeat until the lab's own preset radio takes.
	const label = preset === 'control-room' ? 'コントロールルーム' : 'スタンダード';
	await expect(async () => {
		await page.getByText(label, { exact: true }).first().click({ timeout: 2_000 });
		await expect(preview(page)).toHaveAttribute('data-banto-preset', preset, { timeout: 2_000 });
	}).toPass({ timeout: 60_000 });
}

/** Scrolls into view, then proves the control is inside the viewport and takes a (trial) click. */
async function reachable(locator: Locator): Promise<void> {
	await locator.scrollIntoViewIfNeeded();
	const view = locator.page().viewportSize()!;
	const box = (await locator.boundingBox())!;
	expect(box.x, 'left edge on screen').toBeGreaterThanOrEqual(-0.5);
	expect(box.x + box.width, 'right edge on screen').toBeLessThanOrEqual(view.width + 0.5);
	await locator.click({ trial: true, timeout: 5_000 });
}

for (const preset of ['control-room', 'standard'] as const) {
	test.describe(`zoom 200%, ${preset}`, () => {
		test('the main controls scroll into view and take a click', async ({ page }) => {
			await openLab(page, preset);
			const p = preview(page);
			const controls = [
				p.getByRole('button', { name: '保存', exact: true }),
				p.getByRole('textbox').first(),
				p.getByRole('tab').first(),
				p.getByRole('tab').last(),
				p.getByTestId('theme-lab-modal-open')
			];
			for (const control of controls) await reachable(control);
		});

		test('the modal body and its buttons are reachable by scrolling', async ({ page }) => {
			await openLab(page, preset);
			await preview(page).getByTestId('theme-lab-modal-open').click();
			const dialog = page.getByRole('dialog', { name: '表示設定' });
			await expect(dialog).toBeVisible();
			const apply = dialog.getByRole('button', { name: '適用する', exact: true });
			const cancel = dialog.getByRole('button', { name: 'キャンセル', exact: true });
			await reachable(cancel);
			await reachable(apply);
			// the dialog stays inside the viewport (it scrolls inside when its content is taller)
			const box = (await dialog.boundingBox())!;
			expect(box.y).toBeGreaterThanOrEqual(-0.5);
			expect(box.y + box.height).toBeLessThanOrEqual(ZOOMED.height + 0.5);
			expect(box.x + box.width).toBeLessThanOrEqual(ZOOMED.width + 0.5);
			await apply.click();
			await expect(dialog).toBeHidden();
		});

		test('title plates do not clip their text', async ({ page }) => {
			await openLab(page, preset);
			const texts = preview(page).locator('.banto-title-plate__text');
			expect(await texts.count()).toBeGreaterThanOrEqual(3);
			const clipped = await texts.evaluateAll((els) =>
				els
					.filter(
						(el) => el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1
					)
					.map(
						(el) =>
							`${el.textContent} ${el.scrollWidth}x${el.scrollHeight} > ${el.clientWidth}x${el.clientHeight}`
					)
			);
			expect(clipped).toEqual([]);
			// a plate stays inside its card / panel
			const outside = await texts.evaluateAll(
				(els) =>
					els.filter((el) => {
						const parent = el.closest('.surface-card, .custom-panel')!.getBoundingClientRect();
						const r = el.getBoundingClientRect();
						return r.left < parent.left - 0.5 || r.right > parent.right + 0.5;
					}).length
			);
			expect(outside).toBe(0);
		});

		test('Tab reaches the controls', async ({ page }) => {
			await openLab(page, preset);
			const p = preview(page);
			await p.getByRole('button', { name: '保存', exact: true }).focus();
			const wanted = [
				p.getByRole('button', { name: '削除', exact: true }),
				p.getByRole('textbox').first(),
				p.getByTestId('theme-lab-modal-open')
			];
			const seen = new Set<number>();
			for (let i = 0; i < 60 && seen.size < wanted.length; i++) {
				await page.keyboard.press('Tab');
				for (const [index, locator] of wanted.entries()) {
					if (await locator.evaluate((el) => el === document.activeElement)) {
						seen.add(index);
						// the focused control was scrolled into the viewport
						const box = (await locator.boundingBox())!;
						expect(box.y + box.height).toBeGreaterThan(0);
						expect(box.y).toBeLessThan(ZOOMED.height);
					}
				}
			}
			expect([...seen].sort()).toEqual([0, 1, 2]);
		});
	});
}

test('workspace: the controls and the stage scroll into view at zoom 200%', async ({ page }) => {
	await page.setViewportSize(ZOOMED);
	await primeThemeAndAuth(page, { theme: 'dark', preset: 'control-room' });
	await page.goto('/theme-lab/workspace');
	const stage = page.getByTestId('workspace-bg-stage');
	await expect(stage).toBeVisible({ timeout: 60_000 });
	await reachable(page.getByTestId('workspace-bg-dim'));
	await reachable(page.getByTestId('workspace-bg-input'));
	await reachable(stage.getByRole('button').first());
});
