/**
 * Trying an added language out on one tab before it is published (Issue #1266, ADR-0044
 * "試し表示"): the ways in, the band every screen shows, the display-language picker meanwhile,
 * what happens when the texts cannot be read, and that it ends when the session is no longer
 * the administrator's it was read for.
 *
 * The preview has no server, so the routes are answered here by a small stand-in, as
 * message-languages.spec.ts does. It serves the public delivery by the server's rule (only
 * published languages) and the administrator's two lists, which is all a trial reads.
 */
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { catalogFingerprint } from '../../apps/admin-template/vite/messageOverrides';
import { appName } from './app-name';
import { DIAGONAL_MATRIX, primeLauncher, primeTheme } from './theme';

type Locale = 'ja' | 'en';

const catalog = (locale: Locale): Record<string, string> =>
	JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);
const copy = { ja: catalog('ja'), en: catalog('en') };
const FINGERPRINT = catalogFingerprint(copy.en);
const t = (key: string, values: Record<string, string> = {}): string =>
	copy.ja[key].replace(/\{(\w+)\}/g, (_, name: string) => values[name]);
/** A text every screen of the shell shows: the navigation's link to the settings. */
const PLAIN = 'nav.settings';
const CHOICE_KEY = 'banto.messageOverrides.standard';

interface Language {
	code: string;
	name: string;
	fallbackLocale: Locale;
	published: boolean;
}
interface Row {
	locale: string;
	key: string;
	text: string;
	status: 'active' | 'missingKey';
}
interface Server {
	languages: Language[];
	rows: Row[];
	role: 'admin' | 'viewer';
	/** How the administrator's two lists answer: as they are, or a server that is down. */
	admin: 'ok' | 'down';
	/** The fingerprint the row list names (another build's when changed). */
	rowsFingerprint: string;
	/**
	 * How the session is confirmed: as it is, a server that cannot answer (500), or one that stops
	 * answering once the texts of a trial are shown - it answers until the confirmation that follows
	 * the two lists (the one a trial asks for right before it shows them), and no more after that.
	 * A screen's guard confirms the session only when the screen is loaded, so this is how a page
	 * that already shows the language meets a confirmation.
	 */
	identity: 'ok' | 'down' | 'downOnceShown';
}

const FR: Language = { code: 'fr', name: 'Français', fallbackLocale: 'en', published: false };
const DE: Language = { code: 'de', name: 'Deutsch', fallbackLocale: 'ja', published: true };
const row = (locale: string, key: string, text: string, status: Row['status'] = 'active'): Row => ({
	locale,
	key,
	text,
	status
});
const newServer = (): Server => ({
	languages: [structuredClone(FR), structuredClone(DE)],
	rows: [
		row('fr', PLAIN, 'Paramètres'),
		row('fr', 'nav.gone', 'Parti', 'missingKey'),
		row('de', PLAIN, 'Einstellungen'),
		row('en', 'nav.dashboard', 'Home board')
	],
	role: 'admin',
	admin: 'ok',
	rowsFingerprint: FINGERPRINT,
	identity: 'ok'
});

/** Makes the page a LAN browser of `server`, signed in, with `chosen` as its stored display language. */
async function attach(page: Page, server: Server, chosen: string = 'ja'): Promise<void> {
	await primeTheme(page, DIAGONAL_MATRIX[0]);
	await page.addInitScript((chosen) => {
		localStorage.setItem('banto.locale', chosen);
		sessionStorage.setItem('banto.auth.token', 'stubbed');
	}, chosen);
	const listsRead = new Set<string>();
	let confirmedSinceLists = 0;
	await page.route(/\/api\//, async (route) => {
		const request = route.request();
		const path = decodeURIComponent(new URL(request.url()).pathname);
		const stored = (r: Row) => ({
			...r,
			sourceText: copy.en[r.key] ?? '',
			standardText: copy.en[r.key] ?? null,
			revision: `rev:${r.text}`,
			updatedAt: '2026-12-17 00:00:00',
			updatedBy: 'Admin'
		});
		if (request.method() !== 'GET') {
			return route.fulfill({ status: 404, json: { kind: 'not_found', message: 'Not stubbed' } });
		}
		if (path === '/api/message-overrides') {
			const published = server.languages.filter((l) => l.published);
			const served = new Set(['ja', 'en', ...published.map((l) => l.code)]);
			const overrides: Record<string, Record<string, string>> = {};
			for (const r of server.rows) {
				if (served.has(r.locale) && r.status === 'active')
					(overrides[r.locale] ??= {})[r.key] = r.text;
			}
			return route.fulfill({
				json: {
					fingerprint: FINGERPRINT,
					overrides,
					languages: published.map(({ code, name, fallbackLocale }) => ({
						code,
						name,
						fallbackLocale
					}))
				}
			});
		}
		if (path === '/api/message-overrides/rows' || path === '/api/message-overrides/languages') {
			if (server.role !== 'admin') {
				return route.fulfill({
					status: 403,
					json: { kind: 'forbidden', message: '権限がありません' }
				});
			}
			if (server.admin === 'down') return route.fulfill({ status: 503, body: 'down' });
			listsRead.add(path);
			confirmedSinceLists = 0;
			if (path.endsWith('/rows')) {
				return route.fulfill({
					json: {
						fingerprint: server.rowsFingerprint,
						rows: server.rows.map(stored),
						textsRevisions: {}
					}
				});
			}
			return route.fulfill({
				json: {
					languages: server.languages.map((l) => ({
						...l,
						revision: `rev-${l.code}`,
						updatedBy: 'Admin',
						updatedAt: '2026-12-17 00:00:00',
						translated: server.rows.filter((r) => r.locale === l.code && r.status === 'active')
							.length,
						translatable: 100
					}))
				}
			});
		}
		if (path === '/api/auth/identity') {
			const shown = listsRead.size === 2 && ++confirmedSinceLists > 1;
			if (server.identity === 'down' || (server.identity === 'downOnceShown' && shown)) {
				return route.fulfill({ status: 500, json: { kind: 'internal', message: 'down' } });
			}
		}
		const replies: Record<string, unknown> = {
			'/api/auth/check': { ok: true },
			'/api/auth/identity': { id: '1', name: 'Admin', role: server.role },
			'/api/auth/status': { grants: {} },
			'/api/login-notice': { notice: '' }
		};
		return path in replies
			? route.fulfill({ json: replies[path] })
			: route.fulfill({ status: 404, json: { kind: 'not_found', message: 'Not stubbed' } });
	});
}

const band = (page: Page) => page.getByTestId('message-trial-band');
const link = (page: Page, name: string) => page.getByRole('link', { name, exact: true }).first();
/** The tab's choice. Poll it: right after a load the app has not read the URL yet, and there is no band either. */
const choice = (page: Page) => page.evaluate((key) => sessionStorage.getItem(key), CHOICE_KEY);
/** What a trial must never write: the stored language, its hint, a copy of the texts. */
const storedLanguage = (page: Page) =>
	page.evaluate(() => ({
		locale: localStorage.getItem('banto.locale'),
		hint: localStorage.getItem('banto.locale.fallback'),
		texts: Object.keys(localStorage)
			.filter((key) => key.startsWith('banto.messageOverrides.'))
			.map((key) => localStorage.getItem(key))
			.join('\n')
	}));
/** How far the page is wider than the window (0 = nothing to scroll sideways). */
const sideways = (page: Page) =>
	page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
/** Clicks something that opens the page again, and waits for that load. */
async function reopening(page: Page, click: () => Promise<void>): Promise<void> {
	const loaded = page.waitForEvent('load');
	await click();
	await loaded;
}

test('the list of languages starts a trial of a language in preparation: this tab shows it, says so, and nothing is stored', async ({
	page
}) => {
	const server = newServer();
	await attach(page, server);
	await page.goto('/message-overrides/languages?from=list');
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveCount(0);

	const start = page.getByTestId('language-fr').getByTestId('language-trial');
	await expect(start).toHaveText(t('messageOverrides.langTrial'));
	await reopening(page, () => start.click());

	// The same page, in the language: its text first, then its fallback's (English) override and standard text.
	await expect(page).toHaveURL(/\/message-overrides\/languages\?from=list$/);
	await expect(link(page, 'Paramètres')).toBeVisible();
	await expect(link(page, 'Home board')).toBeVisible();
	await expect(page.getByRole('button', { name: copy.en['shell.openUserMenu'] })).toBeVisible();
	await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
	await expect(band(page)).toHaveAttribute('data-trial', 'on');
	// Its own sentences are not in the page's language: a screen reader is told.
	await expect(band(page)).toHaveAttribute('lang', 'ja');
	await expect(page.getByTestId('message-trial-text')).toHaveText(
		t('messageOverrides.trialBand', { name: 'Français' })
	);
	// A region with a name, not a live region: it holds a button.
	await expect(band(page)).toHaveAttribute('aria-label', t('messageOverrides.trialRegion'));
	expect(
		await band(page).evaluate(
			(el) =>
				el.closest('[role="alert"], [role="status"], [role="log"], [aria-live]') === null &&
				el.querySelector('[role="alert"], [role="status"], [role="log"], [aria-live]') === null
		)
	).toBe(true);

	// The tab remembers the trial; nothing else does.
	await expect.poll(() => choice(page)).toBe('try:fr');
	const stored = await storedLanguage(page);
	expect(stored.locale).toBe('ja');
	expect(stored.hint).toBeNull();
	expect(stored.texts).not.toContain('Paramètres');

	// Another screen and a reload keep it.
	await link(page, 'Home board').click();
	await expect(page).toHaveURL(/\/dashboard$/);
	await expect(band(page)).toBeVisible();
	await page.reload();
	await expect(link(page, 'Paramètres')).toBeVisible();
	await expect(band(page)).toBeVisible();

	// Another tab of the same browser is not part of it.
	const other = await page.context().newPage();
	await attach(other, server);
	await other.goto('/dashboard');
	await expect(link(other, copy.ja[PLAIN])).toBeVisible();
	await expect(band(other)).toHaveCount(0);
	await other.close();

	// The way out, with the keyboard.
	const end = page.getByTestId('message-trial-end');
	await expect(end).toHaveText(t('messageOverrides.trialEnd'));
	await end.focus();
	await reopening(page, () => page.keyboard.press('Enter'));
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveCount(0);
	await expect(page).toHaveURL(/\/dashboard$/);
	await expect(page.locator('html')).toHaveAttribute('lang', 'ja');
	await expect.poll(() => choice(page)).toBeNull();
	expect((await storedLanguage(page)).locale).toBe('ja');
});

test('the edit screen starts a trial of the added language it has open, also a published one', async ({
	page
}) => {
	await attach(page, newServer());
	await page.goto('/message-overrides?locale=ja');
	await expect(page.getByTestId('overrides-languages-note')).toBeVisible();
	await expect(page.getByTestId('overrides-trial')).toHaveCount(0);

	await page.goto('/message-overrides?locale=de');
	await reopening(page, () => page.getByTestId('overrides-trial').click());
	await expect(link(page, 'Einstellungen')).toBeVisible();
	await expect(page.getByTestId('message-trial-text')).toHaveText(
		t('messageOverrides.trialBand', { name: 'Deutsch' })
	);
	// The band's own texts are never the language's, and stay in the language the tab had before.
	await expect(page.getByTestId('message-trial-end')).toHaveText(t('messageOverrides.trialEnd'));
	await expect(page.locator('html')).toHaveAttribute('lang', 'de');
	expect((await storedLanguage(page)).locale).toBe('ja');
});

test('the display-language picker shows the stored choice and waits for the trial to end', async ({
	page
}) => {
	await attach(page, newServer(), 'en');
	await page.goto('/settings/appearance?banto-messages=try:fr');
	await expect(band(page)).toBeVisible();
	// The choice left the URL once the tab remembered it.
	await expect(page).toHaveURL(/\/settings\/appearance$/);

	const picker = page.getByTestId('settings-language');
	await expect(picker).toBeDisabled();
	await expect(picker).toHaveValue('en');
	// Only what everybody can choose: the language in preparation is not offered.
	await expect(picker.locator('option')).toHaveText([
		copy.en['settings.languageEn'],
		copy.en['settings.languageJa'],
		'Deutsch'
	]);
	const note = page.getByTestId('settings-language-trial');
	await expect(note).toHaveText(copy.en['settings.languageTrial'].replace('{name}', 'Français'));
	await expect(picker).toHaveAttribute('aria-describedby', (await note.getAttribute('id')) ?? '-');
	await expect(
		page.getByRole('button', {
			name: copy.en['settings.languageKeepShown'].replace('{shown}', 'English')
		})
	).toHaveCount(0);
	expect((await storedLanguage(page)).locale).toBe('en');

	await reopening(page, () => page.getByTestId('message-trial-end').click());
	await expect(page.getByTestId('settings-language')).toBeEnabled();
	await expect(page.getByTestId('settings-language')).toHaveValue('en');
	await expect(page.getByTestId('settings-language-trial')).toHaveCount(0);
});

test('texts that cannot be read: the usual texts, with a way to try again and a way out', async ({
	page
}) => {
	const server = newServer();
	server.admin = 'down';
	await attach(page, server);
	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveAttribute('data-trial', 'failed');
	await expect(page.getByTestId('message-trial-text')).toHaveText(
		t('messageOverrides.trialFailed', { code: 'fr' })
	);
	await expect.poll(() => choice(page)).toBe('try:fr');

	// Still down: the same again. Then the server is back.
	await reopening(page, () => page.getByTestId('message-trial-reload').click());
	await expect(band(page)).toHaveAttribute('data-trial', 'failed');
	server.admin = 'ok';
	await page.getByTestId('message-trial-reload').focus();
	await reopening(page, () => page.keyboard.press('Enter'));
	await expect(link(page, 'Paramètres')).toBeVisible();
	await expect(band(page)).toHaveAttribute('data-trial', 'on');

	server.admin = 'down';
	await page.reload();
	await expect(band(page)).toHaveAttribute('data-trial', 'failed');
	await reopening(page, () => page.getByTestId('message-trial-end').click());
	await expect(band(page)).toHaveCount(0);
	await expect.poll(() => choice(page)).toBeNull();
});

test('somebody who is not an administrator never sees a language in preparation: the trial is dropped without a word', async ({
	page
}) => {
	const server = newServer();
	server.role = 'viewer';
	await attach(page, server);
	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(link(page, 'Paramètres')).toHaveCount(0);
	await expect(band(page)).toHaveCount(0);
	await expect(page).toHaveURL(/\/dashboard$/);
	await expect.poll(() => choice(page)).toBeNull();
	await expect(page.locator('html')).toHaveAttribute('lang', 'ja');
});

test('a language that is gone, or a server of another version, ends the trial and says why once', async ({
	page
}) => {
	const server = newServer();
	await attach(page, server);
	await page.goto('/dashboard?banto-messages=try:it');
	await expect(band(page)).toHaveAttribute('data-trial', 'ended');
	await expect(page.getByTestId('message-trial-text')).toHaveText(
		t('messageOverrides.trialEndedGone', { code: 'it' })
	);
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect.poll(() => choice(page)).toBeNull();
	await page.getByTestId('message-trial-dismiss').focus();
	await page.keyboard.press('Enter');
	await expect(band(page)).toHaveCount(0);
	await page.reload();
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveCount(0);

	server.rowsFingerprint = 'f'.repeat(64);
	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(page.getByTestId('message-trial-text')).toHaveText(
		t('messageOverrides.trialEndedMismatch')
	);
	await expect(link(page, 'Paramètres')).toHaveCount(0);
	await expect.poll(() => choice(page)).toBeNull();
});

test("a code that is not an added language's is ignored, and the standard texts and a trial replace each other", async ({
	page
}) => {
	await attach(page, newServer());
	for (const value of ['try:en', 'try:fr_FR', 'try:']) {
		await page.goto(`/dashboard?banto-messages=${encodeURIComponent(value)}`);
		await expect(link(page, copy.ja[PLAIN])).toBeVisible();
		await expect(band(page)).toHaveCount(0);
		await expect.poll(() => choice(page)).toBeNull();
	}
	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(band(page)).toBeVisible();
	await page.goto('/message-overrides?banto-messages=standard');
	await expect(page.getByTestId('overrides-standard-tab')).toBeVisible();
	await expect(band(page)).toHaveCount(0);
	await expect.poll(() => choice(page)).toBe('1');
	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(band(page)).toBeVisible();
	await expect(link(page, 'Paramètres')).toBeVisible();
	await expect.poll(() => choice(page)).toBe('try:fr');
});

test('a page the browser brings back as it was left follows a trial started or ended since', async ({
	page
}) => {
	await attach(page, newServer());
	let loads = 0;
	page.on('load', () => loads++);
	// Playwright's headless browser has no back/forward cache: what it does is replayed here.
	const comeBack = (stored: string | null) =>
		page.evaluate(
			([key, stored]) => {
				if (stored === null) sessionStorage.removeItem(key as string);
				else sessionStorage.setItem(key as string, stored);
				dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
			},
			[CHOICE_KEY, stored]
		);
	await page.goto('/dashboard');
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await comeBack('try:fr');
	await expect(link(page, 'Paramètres')).toBeVisible();
	expect(loads).toBe(2);
	await comeBack(null);
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	expect(loads).toBe(3);
});

for (const [name, prime] of [
	['the sidebar', async () => {}],
	['the dock at the top', (page: Page) => primeLauncher(page, 'top')],
	['the dock at the bottom', (page: Page) => primeLauncher(page, 'bottom')]
] as const) {
	test(`the band takes room of its own with ${name}: nothing covers it, and it covers nothing`, async ({
		page
	}) => {
		await page.setViewportSize({ width: 1280, height: 600 });
		await attach(page, newServer());
		await prime(page);
		await page.goto('/settings/appearance?banto-messages=try:fr');
		await expect(band(page)).toBeVisible();
		const check = async () => {
			const boxes = await page.evaluate(() => {
				const box = (el: Element | null) => el?.getBoundingClientRect().toJSON() ?? null;
				const bandEl = document.querySelector('[data-testid="message-trial-band"]');
				const end = document.querySelector('[data-testid="message-trial-end"]');
				const at = end?.getBoundingClientRect();
				return {
					band: box(bandEl),
					header: box(document.querySelector('.main > header')),
					heading: box(document.querySelector('main h1, main h2')),
					bar: box(document.querySelector('.launcher--top .launcher__bar')),
					// What a click on the button's middle would hit.
					hit:
						at === undefined
							? null
							: (document
									.elementFromPoint(at.x + at.width / 2, at.y + at.height / 2)
									?.getAttribute('data-testid') ?? null)
				};
			});
			expect(boxes.hit).toBe('message-trial-end');
			// Right below the header, above the page (and above a dock at the top).
			expect(boxes.band!.top).toBeGreaterThanOrEqual(boxes.header!.bottom - 1);
			if (boxes.bar !== null) expect(boxes.bar.top).toBeGreaterThanOrEqual(boxes.band!.bottom - 1);
			return boxes;
		};
		const top = await check();
		expect(top.heading!.top).toBeGreaterThanOrEqual(top.band!.bottom);
		// It stays in sight while the page scrolls.
		await page.mouse.wheel(0, 400);
		await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(0);
		await check();
		await expect(band(page)).toBeInViewport();
	});
}

test('an ordinary screen in the language is hidden as soon as another tab signs in, while that session is still being confirmed', async ({
	page
}) => {
	const server = newServer();
	await attach(page, server);
	await page.goto('/settings?banto-messages=try:fr');
	await expect(band(page)).toHaveAttribute('data-trial', 'on');
	await expect(page.getByText('Paramètres').first()).toBeVisible();
	// The server does not answer who the new session is yet: the reload waits for that.
	let answer = () => {};
	const held = new Promise<void>((done) => (answer = done));
	await page.route('**/api/auth/identity', async (route) => {
		await held;
		await route.fallback();
	});
	let loads = 0;
	page.on('load', () => loads++);
	await page.evaluate(() => {
		localStorage.setItem('banto.auth.token', 'another');
		window.dispatchEvent(
			new StorageEvent('storage', {
				key: 'banto.auth.token',
				oldValue: null,
				newValue: 'another',
				storageArea: localStorage
			})
		);
	});
	await expect(page.getByTestId('message-trial-leaving-text')).toBeFocused();
	const rendered = await page.evaluate(() => document.body.innerText);
	expect(rendered).not.toContain('Paramètres');
	expect(rendered).not.toContain('Français');
	await expect(page.getByRole('navigation')).toHaveCount(0);
	expect(loads).toBe(0);

	answer();
	await expect.poll(() => loads).toBe(1);
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveCount(0);
	await expect.poll(() => choice(page)).toBeNull();
});

test('at 390px the band wraps instead of widening the page, and it is not printed', async ({
	page
}) => {
	await page.setViewportSize({ width: 390, height: 844 });
	await attach(page, newServer());
	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(band(page)).toBeVisible();
	await expect(page.getByTestId('message-trial-end')).toBeInViewport();
	expect(await sideways(page)).toBe(0);
	const { bandBottom, mainTop } = await page.evaluate(() => ({
		bandBottom: document
			.querySelector('[data-testid="message-trial-band"]')!
			.getBoundingClientRect().bottom,
		mainTop: document.querySelector('main')!.getBoundingClientRect().top
	}));
	expect(mainTop).toBeGreaterThanOrEqual(bandBottom - 1);

	// The longest state: the sentence and two buttons.
	await page.unrouteAll({ behavior: 'wait' });
	const down = newServer();
	down.admin = 'down';
	await attach(page, down);
	await page.reload();
	await expect(band(page)).toHaveAttribute('data-trial', 'failed');
	await expect(page.getByTestId('message-trial-reload')).toBeInViewport();
	await expect(page.getByTestId('message-trial-end')).toBeInViewport();
	expect(await sideways(page)).toBe(0);

	await page.emulateMedia({ media: 'print' });
	await expect(band(page)).toBeHidden();
});

test("a screen's title (kept by the browser's history) is never a text that is only tried out", async ({
	page
}) => {
	const server = newServer();
	server.rows.push(row('fr', 'nav.items', 'Articles'));
	await attach(page, server);
	await page.goto('/items?banto-messages=try:fr');
	await expect(band(page)).toHaveAttribute('data-trial', 'on');
	await expect(page.locator('aside nav a[href$="/items"]')).toContainText('Articles');
	await expect(page).toHaveTitle(`${copy.ja['nav.items']} - ${await appName(page)}`);
});

// [scaffold:dock] begin
test('a screen without the shell (a popped-out panel) shows the band too', async ({ page }) => {
	await attach(page, newServer());
	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(band(page)).toBeVisible();
	// Outside the shell there is no header: the root layout shows the band.
	await page.goto('/panel/nothing');
	await expect(band(page)).toHaveCount(1);
	await expect(band(page)).toBeVisible();
});

test("a panel's window title (kept by the browser's history) is never a text that is only tried out", async ({
	page
}) => {
	const server = newServer();
	server.rows.push(row('fr', 'panels.monthly', 'Tendance mensuelle'));
	await attach(page, server);
	await page.goto('/panel/monthly?banto-messages=try:fr');
	await expect(band(page)).toHaveAttribute('data-trial', 'on');
	await expect(page.getByText('Tendance mensuelle').first()).toBeVisible();
	await expect(page).toHaveTitle(copy.ja['panels.monthly']);
});
// [scaffold:dock] end

/** Opens a screen with a trial of `fr` whose guard cannot verify the session: the 503 page, the language shown. */
async function openOnErrorPage(page: Page, server: Server) {
	server.identity = 'downOnceShown';
	await page.goto('/dashboard?banto-messages=try:fr');
	// The page's own words are in the language's fallback (English).
	const retry = page.getByRole('button', { name: copy.en['app.error.retry'], exact: true });
	await expect(retry).toBeVisible();
	await expect(band(page)).toHaveAttribute('data-trial', 'on');
	return retry;
}

test('the error page a screen of the shell ends on shows the band and its way out, once', async ({
	page
}) => {
	const server = newServer();
	await attach(page, server);
	// The guard of the screen cannot verify the session: the 503 page, without the shell.
	const retry = await openOnErrorPage(page, server);
	await expect(page.getByRole('navigation')).toHaveCount(0);
	// The session was not confirmed as anybody else's: the trial goes on, and says so.
	await expect(band(page)).toHaveCount(1);
	await expect(band(page)).toBeInViewport();
	await expect(page.getByTestId('message-trial-text')).toHaveText(
		t('messageOverrides.trialBand', { name: 'Français' })
	);
	await expect(page.getByTestId('message-trial-end')).toHaveCount(1);
	await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
	await expect.poll(() => choice(page)).toBe('try:fr');

	// The server answers again: the shell is back in the language, with one band - its own.
	server.identity = 'ok';
	await retry.click();
	await expect(link(page, 'Paramètres')).toBeVisible();
	await expect(band(page)).toHaveCount(1);
	await expect(band(page)).toHaveAttribute('data-trial', 'on');

	// A trial that could not even be started says so there too, and its way out works.
	server.identity = 'down';
	await page.reload();
	await expect(retry).toHaveCount(0); // the usual texts
	await expect(
		page.getByRole('button', { name: copy.ja['app.error.retry'], exact: true })
	).toBeVisible();
	await expect(band(page)).toHaveCount(1);
	await expect(band(page)).toHaveAttribute('data-trial', 'failed');
	await expect(page.getByTestId('message-trial-reload')).toHaveCount(1);
	await expect(page.getByTestId('message-trial-end')).toHaveCount(1);
	await reopening(page, () => page.getByTestId('message-trial-end').click());
	await expect(
		page.getByRole('button', { name: copy.ja['app.error.retry'], exact: true })
	).toBeVisible();
	await expect(band(page)).toHaveCount(0);
	await expect.poll(() => choice(page)).toBeNull();
});

test("the same user loses the administrator's role: the next confirmation of the session ends the trial, and nothing of the language stays", async ({
	page
}) => {
	const server = newServer();
	await attach(page, server);
	const retry = await openOnErrorPage(page, server);
	await expect.poll(() => choice(page)).toBe('try:fr');

	// Still the same account and the same token - only the role. The screen that opens next
	// confirms the session; the page is then loaded again, once.
	server.role = 'viewer';
	server.identity = 'ok';
	let loads = 0;
	page.on('load', () => loads++);
	await reopening(page, () => retry.click());
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(link(page, 'Paramètres')).toHaveCount(0);
	await expect(link(page, 'Home board')).toHaveCount(0);
	await expect(band(page)).toHaveCount(0);
	await expect(page.locator('html')).toHaveAttribute('lang', 'ja');
	await expect.poll(() => choice(page)).toBeNull();
	expect(loads).toBe(1);

	// Gone for good: a reload does not ask for the texts again.
	const asked: string[] = [];
	page.on('request', (request) => {
		const { pathname } = new URL(request.url());
		if (pathname.startsWith('/api/message-overrides/')) asked.push(pathname);
	});
	await page.reload();
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveCount(0);
	expect(asked).toEqual([]);
});

test('a trial that ends with its session hides the screen at once - not after the reload that is waited for - and says so', async ({
	page
}) => {
	await page.setViewportSize({ width: 390, height: 844 });
	const server = newServer();
	await attach(page, server);
	const retry = await openOnErrorPage(page, server);
	await expect.poll(() => choice(page)).toBe('try:fr');
	// Still the same account and token, only the role. The page is loaded again when the retry's
	// confirmation shows it. A page with unsaved input makes the browser ask first (beforeunload):
	// declined here, so the old page stays for as long as the test looks at it - as it does for a
	// person who declines - and nothing is waited for with a fixed sleep.
	const dialogs: string[] = [];
	let leave = false;
	page.on('dialog', async (dialog) => {
		dialogs.push(dialog.type());
		await (leave ? dialog.accept() : dialog.dismiss());
	});
	await page.evaluate(() => {
		window.onbeforeunload = () => '';
	});
	// At the very moment the screen is told to hide - the same task as the end of the trial, before
	// anything is painted - the words of the language must already be out of what is rendered.
	await page.evaluate(() => {
		const seen: { text: string; title: string }[] = [];
		(window as unknown as { leavingSeen: typeof seen }).leavingSeen = seen;
		new MutationObserver(() => {
			if (document.documentElement.hasAttribute('data-message-trial-leaving')) {
				seen.push({ text: document.body.innerText, title: document.title });
			}
		}).observe(document.documentElement, { attributes: true });
	});
	server.role = 'viewer';
	server.identity = 'ok';
	const spoken = copy.en['app.error.retry'];
	let loads = 0;
	page.on('load', () => loads++);
	await retry.focus();
	await retry.click();

	// Nothing of the language is visible anywhere, and the notice is there, before any reload.
	const notice = page.getByTestId('message-trial-leaving-text');
	await expect(notice).toBeVisible();
	await expect(notice).toHaveText(t('messageOverrides.trialLeaving'));
	await expect(page.getByTestId('message-trial-leaving-reload')).toBeVisible();
	await expect(page.getByTestId('message-trial-leaving-reload')).toHaveText(
		t('messageOverrides.trialReload')
	);
	await expect(page.locator('html')).toHaveAttribute('data-message-trial-leaving', '');
	// What the page said in the language (the error page in its fallback, English) is nowhere.
	await expect(page.getByText(spoken)).toHaveCount(0);
	await expect(page.getByRole('button', { name: spoken })).toHaveCount(0);
	await expect(band(page)).toHaveCount(0);
	await expect(page.getByTestId('message-trial-text')).toHaveCount(0);
	expect(await page.evaluate(() => document.body.innerText)).not.toContain(spoken);
	expect(await page.evaluate(() => document.body.innerText)).not.toContain('Français');
	const app = await appName(page);
	expect(await page.title()).toBe(app);
	await expect(notice).toBeFocused();
	expect(await sideways(page)).toBe(0);
	expect(loads).toBe(0);
	const seen = await page.evaluate(
		() => (window as unknown as { leavingSeen: { text: string; title: string }[] }).leavingSeen
	);
	expect(seen.length).toBeGreaterThan(0);
	for (const { text, title } of seen) {
		expect(text).not.toContain(spoken);
		expect(text).not.toContain('Français');
		expect(title).toBe(app);
	}

	// The reload was tried once and declined; the hidden page has its own way out.
	expect(dialogs).toEqual(['beforeunload']);
	leave = true;
	const loaded = page.waitForEvent('load');
	await page.getByTestId('message-trial-leaving-reload').click();
	await loaded;
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(page.getByTestId('message-trial-leaving-text')).toHaveCount(0);
	await expect(page.locator('html')).not.toHaveAttribute('data-message-trial-leaving', '');
	await expect(band(page)).toHaveCount(0);
	await expect.poll(() => choice(page)).toBeNull();
	expect(loads).toBe(1);
	expect(dialogs).toEqual(['beforeunload', 'beforeunload']);
});

// [scaffold:commandPalette] begin

test('where the tab cannot remember its choice, a trial that ended with its session is gone from the URL too: a reload does not start it again', async ({
	page
}) => {
	const server = newServer();
	await attach(page, server);
	// The tab's memory of the choice can be neither read nor written, as where sessionStorage is
	// blocked. (Only that entry: the token of this stubbed sign-in is kept in sessionStorage too.)
	// The app then leaves the parameter in the URL - the only memory there is.
	await page.addInitScript((key) => {
		const { getItem, setItem } = Storage.prototype;
		const refuse = (storage: Storage, name: string) => {
			if (storage === sessionStorage && name === key) {
				throw new DOMException('refused', 'SecurityError');
			}
		};
		Storage.prototype.getItem = function (name: string) {
			refuse(this, name);
			return getItem.call(this, name);
		};
		Storage.prototype.setItem = function (name: string, value: string) {
			refuse(this, name);
			setItem.call(this, name, value);
		};
	}, CHOICE_KEY);
	const inUrl = () => new URL(page.url()).searchParams.get('banto-messages');
	const retry = await openOnErrorPage(page, server);
	await expect.poll(inUrl).toBe('try:fr');

	// The same user loses the role: the trial ends with the next confirmation, and the page is
	// loaded again. The URL no longer asks for the language.
	server.role = 'viewer';
	server.identity = 'ok';
	await reopening(page, () => retry.click());
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveCount(0);
	await expect.poll(inUrl).toBeNull();
	expect(new URL(page.url()).pathname).toBe('/dashboard');

	// An administrator again (signed in anew, the role given back): a reload of this tab must
	// not show the language, nor read its texts.
	server.role = 'admin';
	const asked: string[] = [];
	page.on('request', (request) => {
		const { pathname } = new URL(request.url());
		if (pathname.startsWith('/api/message-overrides/')) asked.push(pathname);
	});
	await page.reload();
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(link(page, 'Paramètres')).toHaveCount(0);
	await expect(band(page)).toHaveCount(0);
	await expect(page.locator('html')).toHaveAttribute('lang', 'ja');
	await expect.poll(inUrl).toBeNull();
	expect(asked).toEqual([]);
});

test("a dashboard arranged while a language is tried out is saved with the usual titles: the tried language's texts reach neither this browser's storage nor the server", async ({
	page
}) => {
	const server = newServer();
	const TRIED = { lowStock: 'Stock le plus bas', memo: 'Bloc-notes' };
	server.rows.push(
		row('fr', 'panels.lowStock', TRIED.lowStock),
		row('fr', 'panels.memo', TRIED.memo)
	);
	await attach(page, server);
	// An account (the layout's copies are kept per user), and a server that stores UI settings.
	await page.route('**/api/auth/identity', (route) =>
		route.fulfill({ json: { id: '1', name: 'Admin', role: 'admin', accountId: 'uid-1' } })
	);
	// The dashboard is drawn only when its read succeeds (#1326).
	await page.route('**/api/items/list', (route) =>
		route.fulfill({ json: { rows: [], totalCount: 0 } })
	);
	const written: string[] = [];
	await page.route('**/api/ui-settings/**', (route) => {
		const request = route.request();
		if (request.method() === 'GET') return route.fulfill({ json: { value: null, revision: '0' } });
		written.push(`${request.method()} ${request.url()} ${request.postData() ?? ''}`);
		return route.fulfill({ json: { revision: String(written.length) } });
	});
	/** Everything this origin keeps in the browser, as one text. */
	const kept = () =>
		page.evaluate(() =>
			[localStorage, sessionStorage]
				.flatMap((storage) => Object.keys(storage).map((key) => `${key}=${storage.getItem(key)}`))
				.join('\n')
		);
	/** The first-paint copy of the dashboard's layout (one per user). */
	const layoutCopy = () =>
		page.evaluate(
			() =>
				Object.keys(localStorage)
					.filter((key) => key.startsWith('banto.dashboard.widgets'))
					.map((key) => localStorage.getItem(key))
					.join('\n') || null
		);

	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(band(page)).toHaveAttribute('data-trial', 'on');
	await expect.poll(() => choice(page)).toBe('try:fr');
	const dock = page.locator('.dock-wrapper [data-dock-host]');
	// The dock shows the tried language's titles.
	await expect(dock.getByText(TRIED.lowStock, { exact: true }).first()).toBeVisible();
	await expect(dock.getByText(TRIED.memo, { exact: true }).first()).toBeVisible();

	// Rearranged: a pane goes to an edge band (a user's change, saved in both copies).
	await dock.locator('[data-dock-autohide-for="lowStock"]').first().click();
	await expect.poll(layoutCopy).toContain('"autoHidden"');
	await expect.poll(() => written.filter((w) => w.includes('dashboard.widgets')).length).toBe(1);

	const copies = `${await layoutCopy()}\n${written.join('\n')}`;
	// Each copy names the panes in the stored language (ja) ...
	expect((await layoutCopy()) ?? '').toContain(copy.ja['panels.lowStock']);
	expect(written.join('\n')).toContain(copy.ja['panels.memo']);
	// ... and neither the tried language's texts nor its fallback's are anywhere.
	for (const text of [TRIED.lowStock, TRIED.memo, copy.en['panels.lowStock']]) {
		expect(copies).not.toContain(text);
	}
	const everything = await kept();
	expect(everything).not.toContain(TRIED.lowStock);
	expect(everything).not.toContain(TRIED.memo);
	expect(everything).not.toContain('Paramètres');
	// The screen keeps the language: the band's tab carries the tried title.
	await expect(dock.getByText(TRIED.lowStock, { exact: true }).first()).toBeVisible();
});

test('the search box ends the trial; the command is there only while one is on', async ({
	page
}) => {
	await attach(page, newServer());
	const find = async (query: string, locale: Locale) => {
		await page.keyboard.press('Control+k');
		await page.getByPlaceholder(copy[locale]['commandPalette.placeholder']).fill(query);
	};
	const title = copy.en['commandPalette.messagesTrialEnd'];
	await page.goto('/dashboard');
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await find('試し表示', 'ja');
	await expect(
		page.getByRole('option', { name: copy.ja['commandPalette.messagesTrialEnd'] })
	).toHaveCount(0);
	await page.keyboard.press('Escape');

	await page.goto('/dashboard?banto-messages=try:fr');
	await expect(band(page)).toBeVisible();
	// The title follows the language (English, its fallback); the fixed words find it.
	await find('試し表示', 'en');
	await reopening(page, () => page.getByRole('option', { name: title }).click());
	await expect(link(page, copy.ja[PLAIN])).toBeVisible();
	await expect(band(page)).toHaveCount(0);
	await expect.poll(() => choice(page)).toBeNull();
});

// [scaffold:commandPalette] end
