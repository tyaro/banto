/**
 * Runtime message overrides (Issue #1266, ADR-0044 decision 4 and 9): the texts an administrator
 * replaced are read while the app starts, a stored copy covers a start without a connection, and
 * `?banto-messages=standard` opens a tab with the standard texts.
 *
 * The demo never reads overrides, so the few endpoints a page needs are stubbed to make the app
 * talk to a server (as attachments-messages.spec.ts does). The fingerprint is the build's own
 * computation (`vite/messageOverrides.ts`). Only texts every preset keeps are used: the login
 * form and the "settings" entry of the navigation.
 */
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { catalogFingerprint } from '../../apps/admin-template/vite/messageOverrides';
import { DIAGONAL_MATRIX, primeTheme } from './theme';

const catalog = (locale: string): Record<string, string> =>
	JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);
const ja = catalog('ja');
const en = catalog('en');
const FINGERPRINT = catalogFingerprint(en);
const OTHER_FINGERPRINT = FINGERPRINT.replace(/^./, (c) => (c === '0' ? '1' : '0'));
/** `messageOverridesCopyKey('server', '/')` in messageOverridesLoader.ts. */
const COPY_KEY = 'banto.messageOverrides.server:/';

const LOGIN = 'サインインする';
const SETTINGS = '環境設定';
const OVERRIDES = {
	ja: { 'auth.login': LOGIN, 'nav.settings': SETTINGS },
	en: { 'auth.login': 'Enter', 'nav.settings': 'Preferences' }
};

type Reply = 'offline' | 'missing' | 'never' | { fingerprint: string; overrides: unknown };

/** Makes the page a LAN browser of a server whose `GET /api/message-overrides` behaves as `reply()` says. */
async function serve(page: Page, reply: () => Reply, options: { loggedIn?: boolean } = {}) {
	const requests = { count: 0 };
	await primeTheme(page, DIAGONAL_MATRIX[0]);
	if (options.loggedIn) {
		await page.addInitScript(() => sessionStorage.setItem('banto.auth.token', 'stubbed'));
	}
	await page.route(/\/api\//, async (route) => {
		const path = new URL(route.request().url()).pathname;
		if (path === '/api/message-overrides') {
			requests.count++;
			const answer = reply();
			if (answer === 'offline') return route.abort('connectionfailed');
			if (answer === 'never') return; // left pending: the app's own limit has to end the wait
			if (answer === 'missing') {
				return route.fulfill({ status: 404, json: { kind: 'not_found', message: 'no route' } });
			}
			return route.fulfill({ json: answer, headers: { 'cache-control': 'no-store' } });
		}
		if (path === '/api/auth/check') {
			return options.loggedIn
				? route.fulfill({ json: { ok: true } })
				: route.fulfill({ status: 401, json: { kind: 'unauthorized', message: 'no session' } });
		}
		const replies: Record<string, unknown> = {
			'/api/login-notice': { notice: '' },
			...(options.loggedIn
				? {
						'/api/auth/identity': { id: '1', name: 'Admin', role: 'admin' },
						'/api/auth/status': { grants: {} }
					}
				: {})
		};
		return path in replies
			? route.fulfill({ json: replies[path] })
			: route.fulfill({ status: 404, json: { kind: 'not_found', message: 'Not stubbed' } });
	});
	return requests;
}

/** Puts a stored copy in place before the FIRST page load of this tab only (later loads keep what the app wrote). */
async function seedCopy(page: Page, fingerprint: string, overrides: unknown) {
	await page.addInitScript(
		({ key, value }) => {
			if (sessionStorage.getItem('e2e.copySeeded')) return;
			sessionStorage.setItem('e2e.copySeeded', '1');
			localStorage.setItem(key, value);
		},
		{ key: `${COPY_KEY}#seed`, value: JSON.stringify({ fingerprint, overrides }) }
	);
}

const loginButton = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const storedCopy = (page: Page) =>
	page.evaluate((prefix) => {
		const keys = Object.keys(localStorage).filter((key) => key.startsWith(`${prefix}#`));
		if (keys.length > 1) throw new Error(`${keys.length} copies`);
		return JSON.parse(localStorage.getItem(keys[0] ?? '') ?? 'null');
	}, COPY_KEY);

test('overrides show on the login screen (before login) and are stored as the copy', async ({
	page
}) => {
	await serve(page, () => ({ fingerprint: FINGERPRINT, overrides: OVERRIDES }));
	await page.goto('/login');
	await expect(loginButton(page, LOGIN)).toBeVisible();
	await expect(loginButton(page, ja['auth.login'])).toHaveCount(0);
	// A text without an override stays standard.
	await expect(page.getByText(ja['common.password'], { exact: true })).toBeVisible();
	expect(await storedCopy(page)).toMatchObject({ fingerprint: FINGERPRINT, overrides: OVERRIDES });
});

for (const [locale, name, standard] of [
	['ja', SETTINGS, ja['nav.settings']],
	['en', 'Preferences', en['nav.settings']]
]) {
	test(`overrides show after login (${locale})`, async ({ page }) => {
		await page.addInitScript((locale) => localStorage.setItem('banto.locale', locale), locale);
		await serve(page, () => ({ fingerprint: FINGERPRINT, overrides: OVERRIDES }), {
			loggedIn: true
		});
		await page.goto('/settings/account');
		const nav = page.getByRole('navigation').first();
		await expect(nav.getByRole('link', { name, exact: true })).toBeVisible();
		await expect(nav.getByRole('link', { name: standard, exact: true })).toHaveCount(0);
	});
}

test('a reload keeps the scroll position although the page waits for the overrides', async ({
	page
}) => {
	await page.setViewportSize({ width: 1280, height: 320 });
	await serve(page, () => ({ fingerprint: FINGERPRINT, overrides: OVERRIDES }), { loggedIn: true });
	// Long enough that the page's first navigation ends on the splash.
	await page.route('**/api/message-overrides', async (route) => {
		await new Promise((resolve) => setTimeout(resolve, 400));
		await route.fallback();
	});
	const nav = page.getByRole('navigation').first();
	const settings = nav.getByRole('link', { name: SETTINGS, exact: true });
	const scrollY = () => page.evaluate(() => window.scrollY);

	await page.goto('/settings/account');
	await expect(settings).toBeVisible();
	await page.evaluate(() => window.scrollTo({ top: 120, behavior: 'instant' }));
	expect(await scrollY()).toBe(120);

	// Twice: the second one starts from a position that was put back.
	for (let round = 0; round < 2; round++) {
		await page.reload();
		await expect(settings).toBeVisible();
		await expect.poll(scrollY).toBe(120);
	}

	// Another page opens at its top.
	await settings.click();
	await page.waitForURL((url) => url.pathname !== '/settings/account');
	await expect.poll(scrollY).toBe(0);
});

test('without a connection: a copy of this build is used, a copy for other keys is not', async ({
	browser
}) => {
	// The control first: the stored copy IS what a start without a connection shows.
	const matching = await browser.newPage();
	await seedCopy(matching, FINGERPRINT, OVERRIDES);
	await serve(matching, () => 'offline');
	await matching.goto('/login');
	await expect(loginButton(matching, LOGIN)).toBeVisible();
	await matching.close();

	// ADR-0044: a copy saved by a build with other keys / placeholder names is not used.
	const other = await browser.newPage();
	await seedCopy(other, OTHER_FINGERPRINT, OVERRIDES);
	const requests = await serve(other, () => 'offline');
	await other.goto('/login');
	await expect(loginButton(other, ja['auth.login'])).toBeVisible();
	await expect(loginButton(other, LOGIN)).toHaveCount(0);
	expect(requests.count).toBe(1);
	await other.close();
});

test('a reset is not undone by the copy: empty overrides replace it', async ({ page }) => {
	let reply: Reply = 'offline';
	await seedCopy(page, FINGERPRINT, OVERRIDES);
	await serve(page, () => reply);
	// Before the reset reaches this browser, the copy is in use.
	await page.goto('/login');
	await expect(loginButton(page, LOGIN)).toBeVisible();

	// The administrator went back to the standard texts: the server delivers nothing.
	reply = { fingerprint: FINGERPRINT, overrides: {} };
	await page.reload();
	await expect(loginButton(page, ja['auth.login'])).toBeVisible();
	expect(await storedCopy(page)).toMatchObject({ fingerprint: FINGERPRINT, overrides: {} });

	// ADR-0044: the next start without a connection still shows the standard texts.
	reply = 'offline';
	await page.reload();
	await expect(loginButton(page, ja['auth.login'])).toBeVisible();
	await expect(loginButton(page, LOGIN)).toHaveCount(0);
});

test('a delivery for other keys is not used, and neither is the older copy', async ({ page }) => {
	let reply: Reply = { fingerprint: OTHER_FINGERPRINT, overrides: OVERRIDES };
	await seedCopy(page, FINGERPRINT, OVERRIDES);
	await serve(page, () => reply);
	await page.goto('/login');
	await expect(loginButton(page, ja['auth.login'])).toBeVisible();
	reply = 'offline';
	await page.reload();
	await expect(loginButton(page, ja['auth.login'])).toBeVisible();
	await expect(loginButton(page, LOGIN)).toHaveCount(0);
});

test('a text with HTML in it is shown as characters', async ({ page }) => {
	const html =
		'<b onclick="window.__clicked = 1">ログイン</b> <img src=x onerror="window.__img = 1">';
	await serve(page, () => ({
		fingerprint: FINGERPRINT,
		overrides: { ja: { 'auth.login': html } }
	}));
	await page.goto('/login');
	const button = loginButton(page, html);
	await expect(button).toBeVisible();
	await expect(button.locator('b, img')).toHaveCount(0);
	await button.click({ trial: true });
	expect(await page.evaluate(() => [window.__clicked, window.__img])).toEqual([
		undefined,
		undefined
	]);
});

test('?banto-messages=standard opens this tab with the standard texts until ?banto-messages=custom', async ({
	page
}) => {
	await seedCopy(page, FINGERPRINT, OVERRIDES);
	const requests = await serve(page, () => ({ fingerprint: FINGERPRINT, overrides: OVERRIDES }));
	await page.goto('/login?banto-messages=standard');
	await expect(loginButton(page, ja['auth.login'])).toBeVisible();
	await expect(loginButton(page, LOGIN)).toHaveCount(0);
	// Reloading and opening another URL in the tab keep the choice.
	await page.reload();
	await expect(loginButton(page, ja['auth.login'])).toBeVisible();
	await page.goto('/login');
	await expect(loginButton(page, ja['auth.login'])).toBeVisible();
	expect(requests.count).toBe(0);
	// Another tab of the same browser is not affected.
	const second = await page.context().newPage();
	await serve(second, () => ({ fingerprint: FINGERPRINT, overrides: OVERRIDES }));
	await second.goto('/login');
	await expect(loginButton(second, LOGIN)).toBeVisible();
	await second.close();
	// Back to the administrator's texts.
	await page.goto('/login?banto-messages=custom');
	await expect(loginButton(page, LOGIN)).toBeVisible();
	await page.goto('/login');
	await expect(loginButton(page, LOGIN)).toBeVisible();
});

test('the choice survives the redirect of the root URL while the server is still being probed', async ({
	page
}) => {
	const requests = await serve(page, () => ({ fingerprint: FINGERPRINT, overrides: OVERRIDES }));
	// `/` redirects to /dashboard, then /login, dropping the query; the start-up
	// step that reads the overrides comes after the probe.
	let release: () => void = () => {};
	let held = Promise.resolve();
	await page.route('**/api/auth/check', async (route) => {
		await held;
		await route.fallback();
	});
	for (const [choice, text, reads] of [
		['standard', ja['auth.login'], 0],
		['custom', LOGIN, 1]
	] as const) {
		held = new Promise<void>((done) => (release = done));
		await page.goto(`/?banto-messages=${choice}`);
		await expect(page).toHaveURL(/\/dashboard$/);
		release();
		await expect(loginButton(page, text)).toBeVisible();
		expect(requests.count).toBe(reads);
	}
});

for (const [name, reply] of [
	['an older server without the route', 'missing'],
	[
		'a malformed answer',
		{ fingerprint: 'not-a-fingerprint', overrides: { ja: { 'auth.login': 1 } } }
	]
] as const) {
	test(`${name} does not stop the start: standard texts, no error`, async ({ page }) => {
		const errors: string[] = [];
		page.on('pageerror', (error) => errors.push(error.message));
		await serve(page, () => reply);
		await page.goto('/login');
		await expect(loginButton(page, ja['auth.login'])).toBeVisible();
		expect(await storedCopy(page)).toBeNull();
		expect(errors).toEqual([]);
	});
}

test('an answer that does not come ends the wait after about 2 seconds, with the copy', async ({
	page
}) => {
	await seedCopy(page, FINGERPRINT, OVERRIDES);
	await serve(page, () => 'never');
	const started = Date.now();
	await page.goto('/login');
	await expect(loginButton(page, LOGIN)).toBeVisible({ timeout: 8000 });
	const waited = Date.now() - started;
	expect(waited).toBeGreaterThanOrEqual(1900);
	expect(waited).toBeLessThan(8000);
});

declare global {
	interface Window {
		__clicked?: number;
		__img?: number;
	}
}
