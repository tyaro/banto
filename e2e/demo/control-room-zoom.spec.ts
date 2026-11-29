/**
 * Display zoom 200% (Issue #1000 acceptance: "raising the display scale loses no text or
 * control, and what is needed can be scrolled to"). Browser zoom halves the CSS viewport, so
 * 1280x800 at 200% is a 640x400 viewport; that is what these tests use, on /theme-lab (the
 * preview with the control-room preset, and with standard for comparison) and on
 * /theme-lab/workspace.
 *
 * Scope: a 640x400 CSS viewport tests the reflow of a narrow, short screen. It is not the
 * browser's real zoom and not the OS display scale; the WebView2 zoom of the real Tauri shell
 * (Windows) is out of scope here and tracked in #757.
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

type Box = { left: number; top: number; right: number; bottom: number };

/**
 * Proves the whole rectangle of the element (all four edges, not just the click point) lies in
 * the part of the screen the user can see: inside the viewport, inside every scrolling /
 * clipping ancestor, and not under a fixed or sticky element (shell header, launcher bar, ...).
 * Inside a real modal (aria-modal="true"; a dock floating window is not one) the page behind the scrim does not count as an obstacle.
 */
async function expectFullyVisible(locator: Locator, what: string): Promise<void> {
	const problem = await locator.evaluate((el) => {
		const r = el.getBoundingClientRect();
		const vw = document.documentElement.clientWidth;
		const vh = document.documentElement.clientHeight;
		const tol = 1;
		const fmt = (b: Box) =>
			`[${Math.round(b.left)},${Math.round(b.top)} - ${Math.round(b.right)},${Math.round(b.bottom)}]`;
		const inside = (o: Box, area: Box) =>
			o.left >= area.left - tol &&
			o.top >= area.top - tol &&
			o.right <= area.right + tol &&
			o.bottom <= area.bottom + tol;
		if (r.width <= 0 || r.height <= 0) return `empty box ${fmt(r)}`;
		const view = { left: 0, top: 0, right: vw, bottom: vh };
		if (!inside(r, view)) return `${fmt(r)} sticks out of the viewport ${fmt(view)}`;
		// scrolling / clipping ancestors
		for (let a = el.parentElement; a && a !== document.documentElement; a = a.parentElement) {
			const cs = getComputedStyle(a);
			if (cs.overflowX === 'visible' && cs.overflowY === 'visible') continue;
			const c = a.getBoundingClientRect();
			const area = {
				left: cs.overflowX === 'visible' ? -Infinity : c.left + a.clientLeft,
				right: cs.overflowX === 'visible' ? Infinity : c.left + a.clientLeft + a.clientWidth,
				top: cs.overflowY === 'visible' ? -Infinity : c.top + a.clientTop,
				bottom: cs.overflowY === 'visible' ? Infinity : c.top + a.clientTop + a.clientHeight
			};
			if (!inside(r, area)) {
				return `${fmt(r)} is clipped by <${a.tagName.toLowerCase()} class="${a.className}"> ${fmt(area)}`;
			}
		}
		// fixed / sticky obstacles (not in a modal: its scrim hides the page behind)
		if (!el.closest('[aria-modal="true"]')) {
			for (const o of document.body.querySelectorAll('*')) {
				if (o.contains(el) || el.contains(o)) continue;
				const cs = getComputedStyle(o);
				if (cs.position !== 'fixed' && cs.position !== 'sticky') continue;
				if (cs.visibility === 'hidden' || cs.display === 'none' || cs.pointerEvents === 'none') {
					continue;
				}
				const b = o.getBoundingClientRect();
				if (b.width <= 0 || b.height <= 0) continue;
				if (b.width * b.height > 0.9 * vw * vh) continue; // full-screen scrim / layer
				const overlapX = Math.min(r.right, b.right) - Math.max(r.left, b.left);
				const overlapY = Math.min(r.bottom, b.bottom) - Math.max(r.top, b.top);
				if (overlapX > tol && overlapY > tol) {
					return `${fmt(r)} is covered by ${cs.position} <${o.tagName.toLowerCase()} class="${o.className}"> ${fmt(b)}`;
				}
			}
		}
		return '';
	});
	expect(problem, `${what} is fully visible`).toBe('');
}

/** Scrolls to the middle of the view, then proves the whole control is visible and takes a (trial) click. */
async function reachable(locator: Locator, what = 'control'): Promise<void> {
	// centred, so a sticky header at the top cannot sit on the control
	await locator.evaluate((el) => el.scrollIntoView({ block: 'center', inline: 'center' }));
	await expectFullyVisible(locator, what);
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
			// The sample body is short. Make it long here (the sample stays as it is) so the
			// dialog has to scroll inside itself.
			const body = dialog.locator('.body');
			await body.evaluate((el) => {
				for (let i = 1; i <= 40; i++) {
					const p = document.createElement('p');
					p.textContent = `長い本文の行 ${i}`;
					p.setAttribute('data-long-line', String(i));
					el.append(p);
				}
			});
			const overflow = await body.evaluate((el) => ({
				scroll: el.scrollHeight,
				client: el.clientHeight
			}));
			expect(overflow.scroll, 'the body overflows and scrolls inside').toBeGreaterThan(
				overflow.client + 50
			);
			// the dialog itself stays inside the viewport
			await expectFullyVisible(dialog, 'the dialog');
			// the real last row of the body (DOM order), not a fixed number
			const last = body.locator('[data-long-line]').last();
			await expect(last).toHaveAttribute('data-long-line', '40');
			const before = await body.evaluate((el) => el.scrollTop);
			await reachable(last, 'the last line of the body');
			const after = await body.evaluate((el) => el.scrollTop);
			expect(after, 'the body scrolled inside itself').toBeGreaterThan(before);
			const apply = dialog.getByRole('button', { name: '適用する', exact: true });
			const cancel = dialog.getByRole('button', { name: 'キャンセル', exact: true });
			await reachable(cancel, 'the cancel button');
			await reachable(apply, 'the apply button');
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
						// the focused control was scrolled fully into the visible area
						await expectFullyVisible(locator, `focused control ${index}`);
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
	await reachable(page.getByTestId('workspace-bg-dim'), 'dim control');
	await reachable(page.getByTestId('workspace-bg-input'), 'background input');
	await reachable(stage.getByRole('button').first(), 'stage button');
});
