import { beforeEach, describe, expect, it, vi } from 'vitest';
import { loginBrand } from '#lib/banto/loginBrand.js';
import { documentTitle, type DocumentTitleState } from '#lib/documentTitle.js';
import { BRAND, navItems, navLabel } from '#lib/navigation.js';
import * as m from '#lib/paraglide/messages.js';
import { overwriteGetLocale } from '#lib/paraglide/runtime.js';
import type { RouteId } from '$app/types';

// A page that tries a language out: Paraglide answers that language's fallback (`en`), and only a
// read inside `withUsualLanguage` gets the usual one (`ja`). The real switching is locale.test.ts's.
vi.mock('#lib/banto/displayLanguage.js', async (importOriginal) => {
	const runtime = await import('#lib/paraglide/runtime.js');
	return {
		...(await importOriginal<typeof import('#lib/banto/displayLanguage.js')>()),
		withUsualLanguage: <T>(read: () => T): T => {
			runtime.overwriteGetLocale(() => 'ja');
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
				expect(result).toMatch(new RegExp(` - ${app}$`));
				expect(result).not.toBe(named(() => navLabel(item)));
				expect(result).not.toContain('record-42');
			}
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
