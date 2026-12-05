/**
 * The three-pane screen pattern at `/tree/workspace` (Issue #631 PR③): the
 * target and tab in the URL, the unsaved-settings confirm (and that a refusal
 * puts the tree's highlight, the tab and the focus back), the tree's context
 * menu opening exactly once from the mouse and the keyboard, and the narrow
 * layout (the tree as a drawer that leaves the target's name in the band).
 * Same `visual` project as menubar.spec.ts (vite preview, browser demo mode as
 * admin, reduced motion). No pixels: the screenshots are in visual.spec.ts.
 */
import { expect, test, type Page } from '@playwright/test';
import { DIAGONAL_MATRIX, primeKiosk, primeThemeAndAuth } from './theme';

const PATH = '/tree/workspace';

function tree(page: Page) {
	return page.getByRole('tree');
}

/** A tree row by its exact name (the badge text is not part of the name: `label` keeps `aria-label`). */
function row(page: Page, name: string) {
	return tree(page).getByRole('treeitem', { name, exact: true });
}

function tab(page: Page, name: string) {
	return page.getByRole('tab', { name, exact: true });
}

async function open(page: Page, search = ''): Promise<void> {
	await page.goto(`${PATH}${search}`);
	await expect(tree(page)).toBeVisible();
}

/** `window.location` (not `page.url()` of the SvelteKit router) is the truth for the address bar. */
async function search(page: Page): Promise<string> {
	return page.evaluate(() => window.location.search);
}

async function activeIs(page: Page, selector: string): Promise<boolean> {
	return page.evaluate((sel) => document.activeElement?.matches(sel) ?? false, selector);
}

/** The settings tab of the press: opened by URL, with the name field edited. */
async function editPressSettings(page: Page): Promise<void> {
	await open(page, '?target=line-a-press&tab=settings');
	const name = page.getByRole('textbox', { name: '表示名', exact: true });
	await name.fill('プレス機（改）');
	await expect(page.getByText('未保存の変更があります', { exact: true })).toBeVisible();
}

test.describe('three-pane workspace', () => {
	test.beforeEach(async ({ page }) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
		await page.setViewportSize({ width: 1440, height: 900 });
	});

	test('picking a target puts it in the URL, and a reload restores it with its tab', async ({
		page
	}) => {
		await open(page);
		await expect(page.getByText('対象を選んでください', { exact: true })).toBeVisible();

		await row(page, 'プレス機').click();
		await expect(row(page, 'プレス機')).toHaveAttribute('aria-selected', 'true');
		await expect.poll(() => search(page)).toBe('?target=line-a-press');

		await tab(page, '設定').click();
		await expect(tab(page, '設定')).toHaveAttribute('aria-selected', 'true');
		await expect.poll(() => search(page)).toBe('?target=line-a-press&tab=settings');

		await page.reload();
		await expect(tab(page, '設定')).toHaveAttribute('aria-selected', 'true');
		await expect(row(page, 'プレス機')).toHaveAttribute('aria-selected', 'true');
		await expect(page.getByRole('heading', { name: 'プレス機 の設定', exact: true })).toBeVisible();
	});

	test('a row goes in the URL, fills the right pane, and Back/Forward follow targets (tabs replace)', async ({
		page
	}) => {
		await open(page);
		await row(page, '溶接機').click();
		await page.getByRole('button', { name: '09:10', exact: true }).click();
		await expect.poll(() => search(page)).toBe('?target=line-a-weld&row=line-a-weld-1');
		await expect(page.getByText('182 A', { exact: true }).last()).toBeVisible();

		await row(page, 'CNC 旋盤').click();
		await expect.poll(() => search(page)).toBe('?target=line-b-cnc');
		await tab(page, '設定').click();
		await expect.poll(() => search(page)).toBe('?target=line-b-cnc&tab=settings');

		// the tab replaced its entry: one Back lands on the previous target, not on the list tab
		await page.goBack();
		await expect.poll(() => search(page)).toBe('?target=line-a-weld&row=line-a-weld-1');
		await expect(row(page, '溶接機')).toHaveAttribute('aria-selected', 'true');
		await expect(page.getByText('182 A', { exact: true }).last()).toBeVisible();
		await page.goForward();
		await expect.poll(() => search(page)).toBe('?target=line-b-cnc&tab=settings');
	});

	test('bad values in the URL fall back to the defaults', async ({ page }) => {
		await open(page, '?target=nope&tab=settings&row=x');
		await expect(page.getByText('対象を選んでください', { exact: true })).toBeVisible();
		await open(page, '?target=line-a-press&tab=bogus&row=line-b-cnc-1');
		await expect(tab(page, '一覧')).toHaveAttribute('aria-selected', 'true');
		await expect(page.getByText('行を選んでいません', { exact: true })).toBeVisible();
	});

	test('unsaved settings: another target asks; cancel keeps the target, the tab and the focus', async ({
		page
	}) => {
		await editPressSettings(page);
		await row(page, '溶接機').click();

		const dialog = page.getByRole('alertdialog', { name: '未保存の変更があります', exact: true });
		await expect(dialog).toBeVisible();
		await dialog.getByRole('button', { name: '編集に戻る', exact: true }).click();
		await expect(dialog).toBeHidden();

		// the screen is exactly as before: URL, highlight, tab, draft, and the focus on the shown row
		await expect.poll(() => search(page)).toBe('?target=line-a-press&tab=settings');
		await expect(row(page, 'プレス機')).toHaveAttribute('aria-selected', 'true');
		await expect(row(page, '溶接機')).toHaveAttribute('aria-selected', 'false');
		await expect(tab(page, '設定')).toHaveAttribute('aria-selected', 'true');
		await expect(page.getByRole('textbox', { name: '表示名', exact: true })).toHaveValue(
			'プレス機（改）'
		);
		await expect.poll(() => activeIs(page, '[role="treeitem"][aria-selected="true"]')).toBe(true);
	});

	test('unsaved settings: discarding moves to the other target and drops the draft', async ({
		page
	}) => {
		await editPressSettings(page);
		await row(page, '溶接機').click();
		const dialog = page.getByRole('alertdialog', { name: '未保存の変更があります', exact: true });
		await dialog.getByRole('button', { name: '破棄して移動', exact: true }).click();

		await expect.poll(() => search(page)).toBe('?target=line-a-weld&tab=settings');
		await expect(row(page, '溶接機')).toHaveAttribute('aria-selected', 'true');
		await expect(page.getByRole('textbox', { name: '表示名', exact: true })).toHaveValue('溶接機');
		// and the old target's edit is gone for good
		await row(page, 'プレス機').click();
		await expect(page.getByRole('textbox', { name: '表示名', exact: true })).toHaveValue(
			'プレス機'
		);
		await expect(page.getByRole('alertdialog')).toBeHidden();
	});

	test('unsaved settings: Back asks; discard walks the history (no new entry), cancel stays with the draft', async ({
		page
	}) => {
		await open(page);
		await row(page, '溶接機').click();
		await expect.poll(() => search(page)).toBe('?target=line-a-weld');
		await row(page, 'プレス機').click();
		await expect.poll(() => search(page)).toBe('?target=line-a-press');
		await tab(page, '設定').click();
		const name = page.getByRole('textbox', { name: '表示名', exact: true });
		await name.fill('プレス機（改）');
		const dialog = page.getByRole('alertdialog', { name: '未保存の変更があります', exact: true });

		// cancel: stay on the second target with the draft
		await page.goBack();
		await expect(dialog).toBeVisible();
		await dialog.getByRole('button', { name: '編集に戻る', exact: true }).click();
		await expect(dialog).toBeHidden();
		await expect.poll(() => search(page)).toBe('?target=line-a-press&tab=settings');
		await expect(name).toHaveValue('プレス機（改）');

		// discard: land on the first target, and Forward still reaches the second one
		await page.goBack();
		await dialog.getByRole('button', { name: '破棄して移動', exact: true }).click();
		await expect.poll(() => search(page)).toBe('?target=line-a-weld');
		await expect(dialog).toBeHidden();
		await page.goForward();
		await expect.poll(() => search(page)).toContain('target=line-a-press');
		await expect(dialog).toBeHidden();
	});

	test('unsaved settings: switching the tab asks; cancel keeps the settings tab focused', async ({
		page
	}) => {
		await editPressSettings(page);
		await tab(page, '一覧').click();
		const dialog = page.getByRole('alertdialog', { name: '未保存の変更があります', exact: true });
		await expect(dialog).toBeVisible();
		await dialog.getByRole('button', { name: '編集に戻る', exact: true }).click();
		await expect(tab(page, '設定')).toHaveAttribute('aria-selected', 'true');
		await expect.poll(() => search(page)).toBe('?target=line-a-press&tab=settings');
		await expect.poll(() => activeIs(page, '[role="tab"][aria-selected="true"]')).toBe(true);

		await tab(page, '一覧').click();
		await dialog.getByRole('button', { name: '破棄して移動', exact: true }).click();
		await expect(tab(page, '一覧')).toHaveAttribute('aria-selected', 'true');
		await expect.poll(() => search(page)).toBe('?target=line-a-press');
	});

	test('unsaved settings: leaving the page asks; cancel stays, discard leaves', async ({
		page
	}) => {
		await editPressSettings(page);
		await page
			.getByRole('navigation', { name: '主要ナビゲーション' })
			.getByRole('link', { name: 'ダッシュボード', exact: true })
			.click();
		const dialog = page.getByRole('alertdialog', { name: '未保存の変更があります', exact: true });
		await expect(dialog).toBeVisible();
		await dialog.getByRole('button', { name: '編集に戻る', exact: true }).click();
		await expect(page).toHaveURL(/\/tree\/workspace\?target=line-a-press&tab=settings$/);

		await page
			.getByRole('navigation', { name: '主要ナビゲーション' })
			.getByRole('link', { name: 'ダッシュボード', exact: true })
			.click();
		await dialog.getByRole('button', { name: '破棄して移動', exact: true }).click();
		await expect(page).toHaveURL(/\/dashboard$/);
	});

	test('unsaved settings: Back while the dialog is open does not leave two dialogs; a saved edit asks nothing', async ({
		page
	}) => {
		await open(page);
		await row(page, 'プレス機').click();
		await tab(page, '設定').click();
		await page.getByRole('textbox', { name: '表示名', exact: true }).fill('プレス機（改）');
		await page.getByRole('button', { name: '保存', exact: true }).click();
		await expect(page.getByText('保存しました', { exact: true })).toBeVisible();
		// saved = clean: another target needs no question
		await row(page, '溶接機').click();
		await expect.poll(() => search(page)).toBe('?target=line-a-weld&tab=settings');
		await expect(page.getByRole('alertdialog')).toHaveCount(0);

		// dirty again, ask, then press Back with the dialog open: still at most one dialog, nothing lost
		await page.getByRole('textbox', { name: '表示名', exact: true }).fill('溶接機（改）');
		await row(page, 'プレス機（改）'.slice(0, 4)).click();
		await expect(page.getByRole('alertdialog')).toHaveCount(1);
		await page.goBack();
		await expect.poll(() => page.getByRole('alertdialog').count()).toBeLessThanOrEqual(1);
	});

	test('the tree row menu opens exactly once from the mouse, Shift+F10 and the ContextMenu key', async ({
		page
	}) => {
		await open(page);
		const menu = page.getByRole('menu', { name: 'プレス機 のメニュー', exact: true });

		await row(page, 'プレス機').click({ button: 'right' });
		await expect(menu).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(menu).toBeHidden();

		for (const key of ['Shift+F10', 'ContextMenu']) {
			await row(page, 'プレス機').focus();
			await page.keyboard.press(key);
			// a second, duplicate request would toggle the menu shut again: it must stay open
			await expect(async () => {
				await expect(menu).toBeVisible();
			}).toPass();
			await page.waitForTimeout(300);
			await expect(menu).toBeVisible();
			await page.getByRole('menuitem', { name: '名前を変更', exact: true }).click();
			await expect(menu).toBeHidden();
			await expect(
				page.getByText('「プレス機」の「名前を変更」を選びました', { exact: false })
			).toBeVisible();
			// the focus is back on the row, and the menu did not move the selection
			await expect.poll(() => activeIs(page, '[role="treeitem"]')).toBe(true);
			await expect(row(page, 'プレス機')).toHaveAttribute('aria-selected', 'false');
		}
	});

	test('a second right-click on another row reopens the menu for that row', async ({ page }) => {
		await open(page);
		// the lower row first: its menu opens below it, so the upper row stays reachable
		await row(page, '溶接機').click({ button: 'right' });
		await expect(page.getByRole('menu', { name: '溶接機 のメニュー', exact: true })).toBeVisible();
		await row(page, 'プレス機').click({ button: 'right' });
		await expect(
			page.getByRole('menu', { name: 'プレス機 のメニュー', exact: true })
		).toBeVisible();
		await expect(page.getByRole('menu', { name: '溶接機 のメニュー', exact: true })).toBeHidden();
	});

	test('at 800px the tree is a drawer, the target stays named in the band, and the confirm sits over an open drawer', async ({
		page
	}) => {
		await page.setViewportSize({ width: 800, height: 900 });
		await page.goto(`${PATH}?target=line-a-press&tab=settings`);
		await expect(tab(page, '設定')).toHaveAttribute('aria-selected', 'true');
		const toggle = page.getByRole('button', { name: '対象のツリー', exact: true });
		// the pane is a closed drawer: its tree is not reachable until opened
		await expect(tree(page)).toBeHidden();
		await expect(page.locator('.three-pane__title')).toHaveText('プレス機'); // the band names the target

		await page.getByRole('textbox', { name: '表示名', exact: true }).fill('プレス機（改）');
		await toggle.click();
		await expect(tree(page)).toBeVisible();
		await row(page, '溶接機').click();

		const dialog = page.getByRole('alertdialog', { name: '未保存の変更があります', exact: true });
		await expect(dialog).toBeVisible();
		await dialog.getByRole('button', { name: '編集に戻る', exact: true }).click();
		await expect(dialog).toBeHidden();
		// refused: the drawer is still open on the old target
		await expect(tree(page)).toBeVisible();
		await expect(row(page, 'プレス機')).toHaveAttribute('aria-selected', 'true');

		await row(page, '溶接機').click();
		await dialog.getByRole('button', { name: '破棄して移動', exact: true }).click();
		// taken: the drawer closes, and the band names the new target
		await expect(tree(page)).toBeHidden();
		await expect.poll(() => search(page)).toBe('?target=line-a-weld&tab=settings');
		await expect(page.locator('.three-pane__title')).toHaveText('溶接機');
	});

	// #1055: the drawer is a true modal - what `aria-modal` hides is what cannot be reached.
	test('at 320px the open tree drawer is a modal dialog: the header behind it is out of reach, Tab stays inside, × closes and focus returns', async ({
		page
	}) => {
		await page.setViewportSize({ width: 320, height: 800 });
		await page.goto(PATH);
		const toggle = page.getByRole('button', { name: '対象のツリー', exact: true });
		const userMenu = page.getByRole('button', { name: 'ユーザーメニューを開く', exact: true });
		await expect(userMenu).toBeVisible();
		// Taken before the drawer opens: an inert element is not in the accessibility tree.
		const userMenuEl = await userMenu.elementHandle();
		const box = await userMenu.boundingBox();
		if (!userMenuEl || !box) throw new Error('the user menu button is not laid out');
		const blocked = () => userMenuEl.evaluate((el) => el.closest('[inert]') !== null);
		expect(await blocked()).toBe(false);

		await toggle.click();
		const dialog = page.getByRole('dialog', { name: '対象のツリー', exact: true });
		await expect(dialog).toBeVisible();
		await expect(dialog).toHaveAttribute('aria-modal', 'true');
		const close = dialog.getByRole('button', { name: '閉じる', exact: true });
		await expect(close).toBeFocused();

		// the header outside the frame: inert, and a press where its button is does nothing
		expect(await blocked()).toBe(true);
		await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
		await expect(page.getByRole('menu')).toHaveCount(0);
		await expect(dialog).toBeVisible();

		// Tab and Shift+Tab never leave the drawer
		const inDrawer = () =>
			page.evaluate(
				() => document.activeElement?.closest('[role="dialog"][aria-modal="true"]') !== null
			);
		for (let i = 0; i < 12; i++) {
			await page.keyboard.press('Tab');
			expect(await inDrawer()).toBe(true);
		}
		for (let i = 0; i < 4; i++) {
			await page.keyboard.press('Shift+Tab');
			expect(await inDrawer()).toBe(true);
		}

		// × closes it: no dialog, focus back on the toggle, the header usable again
		await close.click();
		await expect(dialog).toHaveCount(0);
		await expect(tree(page)).toBeHidden();
		await expect(toggle).toBeFocused();
		expect(await blocked()).toBe(false);
		await userMenu.click();
		await expect(page.getByRole('menu')).toBeVisible();
	});

	test('rapid picks settle on the last target and leave one URL entry per target', async ({
		page
	}) => {
		await open(page);
		await row(page, 'プレス機').click();
		await row(page, '溶接機').click();
		await row(page, '塗装炉').click();
		await expect.poll(() => search(page)).toBe('?target=line-a-paint');
		await expect(row(page, '塗装炉')).toHaveAttribute('aria-selected', 'true');
		await expect(tree(page).locator('[aria-selected="true"]')).toHaveCount(1);
	});
});

// #757: the checks that were done by hand (kiosk fills the viewport, text at 200%).
test.describe('three-pane workspace: viewport fit', () => {
	/** The page itself must not scroll: the panes scroll inside, not the document. */
	async function pageScroll(page: Page) {
		return page.evaluate(() => {
			const el = document.scrollingElement ?? document.documentElement;
			return {
				scrollHeight: el.scrollHeight,
				clientHeight: el.clientHeight,
				scrollWidth: el.scrollWidth,
				clientWidth: el.clientWidth
			};
		});
	}

	/** Left, centre and right panes are all laid out, left to right, on one row. */
	async function expectSideBySide(page: Page): Promise<void> {
		const boxes = [
			page.locator('.three-pane__side--left'),
			page.locator('.three-pane__center'),
			page.locator('.three-pane__side--right')
		];
		const [l, c, r] = await Promise.all(boxes.map((b) => b.boundingBox()));
		if (!l || !c || !r) throw new Error('a pane is not laid out');
		expect(l.width).toBeGreaterThan(0);
		expect(c.width).toBeGreaterThan(0);
		expect(r.width).toBeGreaterThan(0);
		expect(l.x + l.width).toBeLessThanOrEqual(c.x + 1);
		expect(c.x + c.width).toBeLessThanOrEqual(r.x + 1);
		expect(Math.abs(l.y - c.y)).toBeLessThan(2);
		expect(Math.abs(c.y - r.y)).toBeLessThan(2);
	}

	test('kiosk: the page fills the viewport with no page scroll and keeps three panes side by side', async ({
		page
	}) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
		await primeKiosk(page);
		await page.setViewportSize({ width: 1440, height: 900 });
		await open(page, '?target=line-a-press');
		await expect(page.getByRole('tab', { name: '設定', exact: true })).toBeVisible();
		const m = await pageScroll(page);
		expect(m.scrollHeight).toBeLessThanOrEqual(m.clientHeight);
		expect(m.scrollWidth).toBeLessThanOrEqual(m.clientWidth);
		await expectSideBySide(page);
		// kiosk (compact) really took effect, not only stored
		await expect(page.locator('.shell.kiosk')).toHaveCount(1);
		// the panes reach the bottom of the available area (viewport minus main's bottom padding)
		const fit = await page.evaluate(() => {
			const main = document.querySelector('.shell main') as HTMLElement;
			const pane = document.querySelector('.three-pane') as HTMLElement;
			return {
				bottom: pane.getBoundingClientRect().bottom,
				viewport: window.innerHeight,
				padBottom: parseFloat(getComputedStyle(main).paddingBottom)
			};
		});
		expect(Math.abs(fit.bottom - (fit.viewport - fit.padBottom))).toBeLessThanOrEqual(2);
	});

	test('text at 200%: the page has no horizontal scroll and keeps three panes side by side', async ({
		page
	}) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
		await page.setViewportSize({ width: 1440, height: 900 });
		await open(page, '?target=line-a-press');
		await page.evaluate(() => {
			document.documentElement.style.fontSize = '200%';
		});
		await expect(page.getByRole('tab', { name: '設定', exact: true })).toBeVisible();
		const m = await pageScroll(page);
		expect(m.scrollWidth).toBeLessThanOrEqual(m.clientWidth);
		await expectSideBySide(page);
		// `.three-pane` clips (overflow: hidden): the right pane must lie inside it
		const container = await page.locator('.three-pane').boundingBox();
		const right = await page.locator('.three-pane__side--right').boundingBox();
		if (!container || !right) throw new Error('three-pane is not laid out');
		expect(right.x + right.width).toBeLessThanOrEqual(container.x + container.width + 1);
		// and a tab can still be operated after the zoom
		const settings = tab(page, '設定');
		await settings.click();
		await expect(settings).toHaveAttribute('aria-selected', 'true');
	});
});
