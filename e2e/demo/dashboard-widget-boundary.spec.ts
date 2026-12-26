/**
 * An exception while drawing one dashboard widget stays inside that widget's frame (#1326):
 * `DashboardWidgetFrame.svelte` wraps the widget in `<svelte:boundary>`.
 *
 * The app's vitest runs in node and draws no component, so this runs on the dev server (`demo`
 * project): on /dashboard it imports the app's `DashboardWidgetStack` (which draws each widget in
 * the frame) and mounts its own stack of two `lowStock` widgets over the page. One of them
 * (`usesPeriod`, so it is given `data.byPeriod`) reads rows that throw while a flag is set; the
 * other one is given `data.all`, which never throws.
 */
import { expect, test, type Page } from '@playwright/test';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { primeThemeAndAuth } from '../visual/theme';

// Cold dev server: first compile / dep optimisation can reload the page.
test.setTimeout(120_000);

const ja: Record<string, string> = JSON.parse(
	readFileSync(new URL('../../apps/admin-template/messages/ja.json', import.meta.url), 'utf8')
);
const FAILED = ja['dashboard.widgetFailed'];
const RETRY = ja['dashboard.widgetRetry'];

const here = path.dirname(fileURLToPath(import.meta.url));
const fsUrl = (file: string): string => `/@fs/${file.replaceAll('\\', '/').replace(/^\//, '')}`;
const svelteDir = path.dirname(
	createRequire(path.resolve(here, '../../apps/admin-template/package.json')).resolve(
		'svelte/package.json'
	)
);
/** Used where the dev server has not pre-bundled the entry. */
const SOURCE_URLS = {
	svelte: fsUrl(path.join(svelteDir, 'src/index-client.js')),
	reactivity: fsUrl(path.join(svelteDir, 'src/reactivity/index-client.js'))
};

/** Mounts two cards, `wb-throwing` and `wb-steady`, each with a body of 120px (the smallest). */
async function mountHarness(page: Page, faultOnFirstDraw: boolean): Promise<void> {
	await primeThemeAndAuth(page, { theme: 'light', preset: 'standard' });
	await page.goto('/dashboard');
	await expect(page.locator('[data-dock-host], [data-dashboard-stack]')).toBeVisible({
		timeout: 60_000
	});
	// The dev server may reload the page once more while it optimises deps: mount until it holds.
	await expect(async () => {
		// The SAME runtime instance as the app's components (see dock-harness.ts). The
		// `svelte/reactivity` entry is named after the `svelte` one (same `?v=`), not looked up:
		// the browser keeps only the first 250 resource entries.
		const urls = await page.evaluate((source) => {
			const svelte = performance
				.getEntriesByType('resource')
				.map((entry) => entry.name)
				.find((name) => /\/node_modules\/\.vite\/deps\/svelte\.js(\?|$)/.test(name));
			return svelte
				? { svelte, reactivity: svelte.replace('/svelte.js', '/svelte_reactivity.js') }
				: source;
		}, SOURCE_URLS);
		await page.evaluate(
			async ({ urls, faultOnFirstDraw }) => {
				const w = window as unknown as Record<string, unknown>;
				if (w.__wb1326) return;
				const svelte = await import(/* @vite-ignore */ urls.svelte);
				const { createSubscriber } = await import(/* @vite-ignore */ urls.reactivity);
				const stackUrl = '/src/lib/components/dashboard/DashboardWidgetStack.svelte';
				const widgetUrl = '/src/lib/components/dashboard/LowStockWidget.svelte';
				const stack = await import(/* @vite-ignore */ stackUrl);
				const widget = await import(/* @vite-ignore */ widgetUrl);
				let on = faultOnFirstDraw;
				let changed = () => {};
				const subscribe = createSubscriber((update: () => void) => {
					changed = update;
					return () => {};
				});
				const faulty = {
					get rows() {
						subscribe();
						if (on) throw new Error('wb1326: widget fault');
						return [];
					}
				};
				const target = document.createElement('div');
				target.id = 'wb1326';
				target.style.cssText =
					'position:fixed;inset:0;overflow:auto;z-index:2147483000;background:#fff';
				document.body.append(target);
				// `height` is a floating window's height: the card's body is 40px lower.
				const def = { height: 160, component: widget.default };
				svelte.mount(stack.default, {
					target,
					props: {
						data: { all: { rows: [] }, byPeriod: faulty },
						widgets: [
							{ ...def, id: 'wb-throwing', title: 'Throwing', usesPeriod: true },
							{ ...def, id: 'wb-steady', title: 'Steady' }
						]
					}
				});
				w.__wb1326 = (next: boolean) => {
					on = next;
					changed();
				};
			},
			{ urls, faultOnFirstDraw }
		);
		await expect(page.locator('#wb1326')).toBeVisible({ timeout: 5_000 });
	}).toPass({ timeout: 60_000 });
}

const setFault = (page: Page, on: boolean) =>
	page.evaluate((on) => {
		(window as unknown as { __wb1326: (on: boolean) => void }).__wb1326(on);
	}, on);

function cards(page: Page) {
	const root = page.locator('#wb1326');
	return {
		throwing: root.getByRole('region', { name: 'Throwing' }),
		steady: root.getByRole('region', { name: 'Steady' })
	};
}

async function expectFailed(page: Page) {
	const { throwing, steady } = cards(page);
	await expect(throwing.getByRole('alert')).toHaveText(FAILED);
	// Whole inside the card's 120px body, without scrolling (not cut off by the frame).
	await expect(throwing.getByRole('button', { name: RETRY })).toBeInViewport({ ratio: 1 });
	await expect(throwing.getByRole('grid')).toHaveCount(0);
	await expect(throwing).not.toContainText('wb1326');
	await expect(steady.getByRole('grid')).toBeVisible();
	await expect(steady.getByRole('alert')).toHaveCount(0);
}

async function expectDrawn(page: Page) {
	const { throwing, steady } = cards(page);
	await expect(throwing.getByRole('grid')).toBeVisible();
	await expect(throwing.getByRole('alert')).toHaveCount(0);
	await expect(steady.getByRole('grid')).toBeVisible();
}

/** The console's lines that name the failed widget and carry the exception. */
function reports(page: Page): string[] {
	const seen: string[] = [];
	page.on('console', (message) => {
		if (message.type() === 'error' && message.text().includes('"wb-throwing"'))
			seen.push(message.text());
	});
	return seen;
}

test('an exception at the first drawing stays in that widget', async ({ page }) => {
	const seen = reports(page);
	await mountHarness(page, true);
	await expectFailed(page);
	await expect.poll(() => seen.length).toBe(1);
	expect(seen[0]).toContain('wb1326: widget fault');

	// Still broken: the button draws it again and it fails again (no retry by itself).
	const retry = cards(page).throwing.getByRole('button', { name: RETRY });
	await retry.click();
	await expect.poll(() => seen.length).toBe(2);
	await expectFailed(page);

	await setFault(page, false);
	await expect(retry).toBeVisible();
	await retry.click();
	await expectDrawn(page);
});

test('an exception at a later update stays in that widget, every time', async ({ page }) => {
	const seen = reports(page);
	await mountHarness(page, false);
	await expectDrawn(page);

	for (const round of [1, 2]) {
		await setFault(page, true);
		await expectFailed(page);
		await expect.poll(() => seen.length).toBe(round);
		await setFault(page, false);
		await cards(page).throwing.getByRole('button', { name: RETRY }).click();
		await expectDrawn(page);
	}
});
