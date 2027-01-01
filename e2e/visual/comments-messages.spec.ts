/**
 * The comments panel of an item (#1365) shows its own texts in the page's language, and axe finds
 * nothing in it. The panel is not mounted in demo mode, so the few endpoints the page needs are
 * stubbed to make the app talk to a server (as attachments-messages.spec.ts does). One comment of
 * the session's own (both buttons) and one of someone else (no button). No screenshot is taken.
 */
import { readFileSync } from 'node:fs';
import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { DIAGONAL_MATRIX, primeThemeAndAuth } from './theme';

const comment = (id: number, authorName: string, own: boolean, updatedAt: string | null) => ({
	id,
	resource: 'items',
	resourceId: '1',
	body: `comment ${id}`,
	authorUsername: authorName.toLowerCase(),
	authorName,
	createdAt: '2026-12-30 01:02:03',
	updatedAt,
	version: 1,
	canEdit: own,
	canDelete: own
});

for (const [index, locale] of ['ja', 'en'].entries()) {
	const copy: Record<string, string> = JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);

	test(`comments: the panel's texts follow the language, and axe finds nothing (${locale})`, async ({
		page
	}) => {
		await primeThemeAndAuth(page, DIAGONAL_MATRIX[index]);
		await page.addInitScript((locale) => {
			localStorage.setItem('banto.locale', locale);
			sessionStorage.setItem('banto.auth.token', 'stubbed');
		}, locale);
		await page.route(/\/api\//, (route) => {
			const url = new URL(route.request().url());
			const replies: Record<string, unknown> = {
				'/api/auth/check': { ok: true },
				'/api/auth/identity': { id: '1', name: 'Editor', role: 'editor' },
				'/api/auth/status': { grants: {} },
				'/api/items/1': { id: 1, name: 'Bolt', price: 10, stock: 5, updatedAt: '2026-01-01' },
				'/api/attachments/list': [],
				'/api/comments': {
					rows: [
						comment(2, 'Editor', true, '2026-12-30 02:00:00'),
						comment(1, 'Admin', false, null)
					],
					hasMore: false
				}
			};
			return url.pathname in replies
				? route.fulfill({ json: replies[url.pathname] })
				: route.fulfill({ status: 404, json: { kind: 'notFound', message: 'Not stubbed' } });
		});
		await page.goto('/items/1');
		const panel = page.getByRole('region', { name: copy['comments.title'], exact: true });
		await expect(panel.getByLabel(copy['comments.composerLabel'], { exact: true })).toBeVisible();
		await expect(
			panel.getByRole('button', { name: copy['comments.submit'], exact: true })
		).toBeVisible();
		await expect(panel.getByText(copy['comments.submitHint'], { exact: true })).toBeVisible();
		const own = panel.locator('.comment').filter({ hasText: 'comment 2' });
		await expect(own.getByText(copy['comments.edited'], { exact: true })).toBeVisible();
		for (const action of ['comments.edit', 'comments.remove'])
			await expect(own.getByRole('button', { name: new RegExp(`${copy[action]}$`) })).toBeVisible();
		await expect(
			panel.locator('.comment').filter({ hasText: 'comment 1' }).getByRole('button')
		).toHaveCount(0);

		// With an edit open: the second field and its buttons.
		await own.getByRole('button', { name: new RegExp(`${copy['comments.edit']}$`) }).click();
		await expect(
			panel.getByRole('button', { name: copy['comments.cancel'], exact: true })
		).toBeVisible();
		const scan = await new AxeBuilder({ page })
			.include('section:has(.comment-list)')
			.withTags(['wcag2a', 'wcag2aa'])
			.analyze();
		expect(
			scan.violations.map((violation) => `${violation.id}: ${violation.nodes[0]?.target}`)
		).toEqual([]);
	});
}
