/**
 * Every screen has its own `document.title` (WCAG 2.4.2), and SvelteKit's route
 * announcer holds the destination's name after a navigation - it reads the title
 * in `afterNavigate`, so this also says the title is new by then.
 */
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { appName } from './app-name';
import { DIAGONAL_MATRIX, primeThemeAndAuth } from './theme';

const copy: Record<string, string> = JSON.parse(
	readFileSync(new URL('../../apps/admin-template/messages/ja.json', import.meta.url), 'utf8')
);

async function expectScreen(page: Page, title: string): Promise<void> {
	await expect(page).toHaveTitle(title);
	await expect(page.locator('#svelte-announcer')).toHaveText(title);
}

test('the title and the announcement follow the screen', async ({ page }) => {
	const app = await appName(page);
	const named = (key: string): string => `${copy[key]} - ${app}`;
	await primeThemeAndAuth(page, DIAGONAL_MATRIX[0]);
	await page.goto('/dashboard');
	await expect(page).toHaveTitle(named('nav.dashboard'));
	const nav = page.locator('aside nav');

	await nav.locator('a[href$="/items"]').click();
	await expectScreen(page, named('nav.items'));
	await nav.locator('a[href$="/users"]').click();
	await expectScreen(page, named('nav.users'));
	await page.goBack();
	await expectScreen(page, named('nav.items'));

	// Screens below one entry: each has its own name before the entry's.
	await nav.locator('a[href$="/settings"]').click();
	const section = page.locator('.banto-section-nav');
	const below = (key: string): string => `${copy[key]} - ${named('nav.settings')}`;
	await section.locator('a[href$="/settings/appearance"]').click();
	await expectScreen(page, below('settings.sectionAppearance'));
	await section.locator('a[href$="/settings/account"]').click();
	await expectScreen(page, below('settings.sectionAccount'));
	await nav.locator('a[href$="/items"]').click();
	await expectScreen(page, named('nav.items'));
	// [scaffold:report] begin
	await page.getByRole('button', { name: copy['resource.moreMenu'] }).click();
	await page.getByRole('menuitem', { name: copy['items.report'] }).click();
	await expectScreen(page, `${copy['items.report']} - ${named('nav.items')}`);
	// [scaffold:report] end

	// Outside the shell: the previous screen's name does not stay.
	await page.getByRole('button', { name: copy['shell.openUserMenu'] }).click();
	await page.getByRole('menuitem', { name: copy['shell.logout'] }).click();
	await expect(page).toHaveURL(/\/login$/);
	await expectScreen(page, named('auth.login'));
});
