import { beforeEach, describe, expect, it, vi } from 'vitest';
import { loginBrand } from '#lib/banto/loginBrand.js';
import { documentTitle, type DocumentTitleState } from '#lib/documentTitle.js';
import { BRAND, navItems, navLabel } from '#lib/navigation.js';
import * as m from '#lib/paraglide/messages.js';
import { overwriteGetLocale } from '#lib/paraglide/runtime.js';
import type { RouteId } from '$app/types';

// A page that tries a language out: Paraglide answers that language's fallback (`en`), and only a
// read inside `withUsualLanguage` gets the usual one (`ja`). The real switching is locale.test.ts's.
const usual = vi.hoisted(() => ({ locale: 'ja' as 'ja' | 'en' }));
vi.mock('#lib/banto/displayLanguage.js', async (importOriginal) => {
	const runtime = await import('#lib/paraglide/runtime.js');
	return {
		...(await importOriginal<typeof import('#lib/banto/displayLanguage.js')>()),
		withUsualLanguage: <T>(read: () => T): T => {
			runtime.overwriteGetLocale(() => usual.locale);
			try {
				return read();
			} finally {
				runtime.overwriteGetLocale(() => 'en');
			}
		}
	};
});

// Scaffold presets remove nav entries, so the paths come from what the copy still has.
const entry = navItems[0];
const app = loginBrand.name;
const named = (name: () => string) => {
	overwriteGetLocale(() => 'ja');
	const text = name();
	overwriteGetLocale(() => 'en');
	return `${text} - ${app}`;
};
const title = (pathname: string, extra: Partial<DocumentTitleState> = {}) =>
	documentTitle({
		pathname,
		routeId: null,
		role: 'admin',
		error: null,
		leaving: false,
		...extra
	});
const routeId = (id: string) => id as RouteId;

describe('documentTitle', () => {
	beforeEach(() => {
		overwriteGetLocale(() => 'en');
		usual.locale = 'ja';
	});

	it('names a screen of the shell, and its sub-paths', () => {
		expect(title(entry.path)).toBe(named(() => navLabel(entry)));
		expect(title(`${entry.path}/3`)).toBe(named(() => navLabel(entry)));
	});

	it('uses the title of a record screen, without anything of the record', () => {
		for (const item of navItems) {
			for (const id of Object.keys(item.pageTitles ?? {})) {
				const path = id.replace(/\/\([^/]+\)/g, '').replace(/\[[^/]+\]/g, 'record-42');
				const result = title(path, { routeId: routeId(id) });
				expect(result?.endsWith(` - ${app}`)).toBe(true);
				expect(result).not.toBe(named(() => navLabel(item)));
				expect(result).not.toContain('record-42');
			}
		}
	});

	// Every screen of the copy, so a new route that shares a title with another fails here. Screens
	// that differ only in a parameter share one: the route ID stands for them.
	it.each(['ja', 'en'] as const)('gives no two screens the same title (%s)', (locale) => {
		usual.locale = locale;
		const files = Object.keys(import.meta.glob('../routes/**/+page.svelte'));
		const routes = new Map<string, string[]>();
		for (const file of files) {
			const id = file.slice('../routes'.length, -'/+page.svelte'.length);
			const path = id.replace(/\/\([^/]+\)/g, '').replace(/\[[^/]+\]/g, 'record-42');
			const result = title(path, { routeId: routeId(id) });
			if (result !== null) routes.set(result, [...(routes.get(result) ?? []), id]);
		}
		expect(files.length).toBeGreaterThan(0);
		expect([...routes].filter(([, ids]) => ids.length > 1)).toEqual([]);
	});

	// A `screenName.ts` is found by its directory: one that is not next to a page names nothing.
	it('has every screenName.ts next to a page', () => {
		const pages = Object.keys(import.meta.glob('../routes/**/+page.svelte'));
		for (const file of Object.keys(import.meta.glob('../routes/**/screenName.ts'))) {
			expect(pages).toContain(file.replace('screenName.ts', '+page.svelte'));
		}
	});

	it('is the app name alone when there is no screen name', () => {
		expect(title('/nowhere')).toBe(app);
		expect(title('/nowhere')).not.toContain(`${BRAND} - `);
	});

	it('names the login and the password change screens', () => {
		expect(title('/login', { routeId: routeId('/login') })).toBe(named(() => m['auth.login']()));
		expect(title('/password-change', { routeId: routeId('/password-change') })).toBe(
			named(() => m['auth.changeRequiredTitle']())
		);
	});

	it('leaves a route with its own <title> alone', () => {
		expect(title('/panel/memo', { routeId: routeId('/panel/[id]') })).toBeNull();
		expect(title('/reach', { routeId: routeId('/reach') })).toBeNull();
	});

	it('does not give the error page the name of the screen', () => {
		const error = { message: 'nope', status: 500 };
		expect(title(entry.path, { error })).toBe(named(() => m['app.error.title']()));
		expect(title('/panel/memo', { routeId: routeId('/panel/[id]'), error })).toBe(
			named(() => m['app.error.title']())
		);
		expect(title(entry.path, { error: { message: '', status: 503, startupPending: true } })).toBe(
			app
		);
	});

	it('is the app name on every route while a trial is leaving', () => {
		expect(title(entry.path, { leaving: true })).toBe(app);
		expect(title('/panel/memo', { routeId: routeId('/panel/[id]'), leaving: true })).toBe(app);
	});

	it('is in the usual language while another one is tried out', () => {
		expect(m['auth.login']()).toBe('Log in');
		expect(title('/login', { routeId: routeId('/login') })).toBe(`ログイン - ${app}`);
	});
});
