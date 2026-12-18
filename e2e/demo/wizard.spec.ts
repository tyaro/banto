import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { primeThemeAndAuth } from '../visual/theme';

test('wizard validates, preserves drafts on Back and focuses the new step', async ({ page }) => {
	test.setTimeout(120_000);
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/ui-demo/wizard');
	const next = page.getByRole('button', { name: '次へ', exact: true });
	await expect(next).toBeVisible({ timeout: 60_000 });
	await next.press('Enter');
	await expect(page.getByRole('alert').filter({ hasText: '名前を' })).toBeVisible();
	const names = page.getByLabel('名前（1 行に 1 件）');
	const draft = 'Alpha\n\nBeta\n Alpha';
	await names.fill(draft);
	await next.press('Enter');
	const review = page.getByRole('heading', { name: '確認', exact: true });
	await expect(review).toBeFocused();
	await expect(page.getByText('一覧に含める名前は 2 件です。')).toBeVisible();
	await page.getByRole('button', { name: '戻る', exact: true }).press('Enter');
	await expect(names).toHaveValue(draft);
	await next.click();
	await expect(review).toBeFocused();
	const scan = await new AxeBuilder({ page })
		.include('section:has([aria-current="step"])')
		.analyze();
	expect(scan.violations.map((v) => v.id)).toEqual([]);
	await page.getByRole('button', { name: '一覧を作成', exact: true }).click();
	await expect(page.getByRole('textbox')).toHaveValue('Alpha\nBeta');
	await expect(page.getByRole('button', { name: '戻る', exact: true })).toHaveCount(0);
	await page.getByRole('button', { name: '最初からやり直す' }).click();
	await expect(names).toHaveValue('');
});

test('wizard card on /ui-demo runs the same flow', async ({ page }) => {
	test.setTimeout(120_000);
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/ui-demo');
	const card = page.getByTestId('ui-demo-wizard');
	const next = card.getByRole('button', { name: '次へ', exact: true });
	await expect(next).toBeVisible({ timeout: 60_000 });
	await next.click();
	await expect(card.getByRole('alert').filter({ hasText: '名前を' })).toBeVisible();
	await card.getByLabel('名前（1 行に 1 件）').fill('Alpha\n\nBeta\n Alpha');
	await next.click();
	await expect(card.getByText('一覧に含める名前は 2 件です。')).toBeVisible();
	await card.getByRole('button', { name: '一覧を作成', exact: true }).click();
	await expect(card.getByRole('textbox')).toHaveValue('Alpha\nBeta');
});
