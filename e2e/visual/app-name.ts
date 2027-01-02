import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';

const APP_HTML = readFileSync(
	new URL('../../apps/admin-template/src/app.html', import.meta.url),
	'utf8'
);

/**
 * The app's name as app.html's `<title>` has it - `scripts/rename.mjs` rewrites that one, so
 * the specs of a renamed copy expect the copy's own name. Parsed by the page: entities come
 * out as in `document.title`.
 */
export async function appName(page: Page): Promise<string> {
	return page.evaluate(
		(html) => new DOMParser().parseFromString(html, 'text/html').title,
		APP_HTML
	);
}
