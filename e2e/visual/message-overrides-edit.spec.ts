/**
 * The edit screen of the runtime message overrides (Issue #1266, ADR-0044 decisions 6 to 9):
 * `/message-overrides`, for an administrator, where the app runs against a server.
 *
 * The preview has no server, so the routes the screen needs are answered here by a small stand-in
 * that keeps the stored rows (as message-overrides.spec.ts does for the read at start-up). It does
 * not check what it is sent: the screen has to refuse a bad text itself, before the request.
 */
import { readFileSync } from 'node:fs';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { catalogFingerprint } from '../../apps/admin-template/vite/messageOverrides';
import { DIAGONAL_MATRIX, primeTheme, primeThemeAndAuth } from './theme';

type Locale = 'ja' | 'en';
type Status = 'active' | 'sourceChanged' | 'missingKey' | 'placeholderMismatch' | 'excluded';

const catalog = (locale: Locale): Record<string, string> =>
	JSON.parse(
		readFileSync(
			new URL(`../../apps/admin-template/messages/${locale}.json`, import.meta.url),
			'utf8'
		)
	);
const copy = { ja: catalog('ja'), en: catalog('en') };
const FINGERPRINT = catalogFingerprint(copy.en);
const OTHER_FINGERPRINT = FINGERPRINT.replace(/^./, (c) => (c === '0' ? '1' : '0'));
const t = (locale: Locale, name: string, values: Record<string, string | number> = {}): string =>
	copy[locale][`messageOverrides.${name}`].replace(/\{(\w+)\}/g, (_, key: string) =>
		String(values[key])
	);

/** A text without placeholders every preset keeps, and one with exactly one placeholder. */
const PLAIN = 'nav.settings';
const WITH_PLACEHOLDER = Object.keys(copy.en).find(
	(key) => !key.startsWith('messageOverrides.') && /^[^{}]*\{count\}[^{}]*$/.test(copy.en[key])
)!;

interface Row {
	locale: string;
	key: string;
	text: string;
	sourceText: string;
	standardText: string | null;
	status: Status;
	updatedAt: string;
	updatedBy: string;
	revision: string;
}

const row = (locale: Locale, key: string, text: string, over: Partial<Row> = {}): Row => ({
	locale,
	key,
	text,
	sourceText: copy[locale][key] ?? '',
	standardText: copy[locale][key] ?? null,
	status: 'active',
	updatedAt: '2026-12-16 00:00:00',
	updatedBy: 'Admin',
	revision: `rev:${text}`,
	...over
});

interface Server {
	rows: Row[];
	fingerprint: string;
	/** Set to make the next saves fail as the server's own check would. */
	refuse: { field: string; message: string } | null;
	/** Set to make the list unreadable (no connection). */
	listDown: boolean;
	/** A save answers only after this. */
	hold: Promise<void>;
	saves: { locale: string; key: string; text: string }[][];
	resets: string[];
}

/** Makes the page a LAN browser of a server that stores `rows`, signed in as `role`. */
async function serve(
	page: Page,
	locale: Locale,
	rows: Row[] = [],
	role: 'admin' | 'viewer' = 'admin'
): Promise<Server> {
	const server: Server = {
		rows,
		fingerprint: FINGERPRINT,
		refuse: null,
		listDown: false,
		hold: Promise.resolve(),
		saves: [],
		resets: []
	};
	await primeTheme(page, DIAGONAL_MATRIX[0]);
	await page.addInitScript((locale) => {
		localStorage.setItem('banto.locale', locale);
		sessionStorage.setItem('banto.auth.token', 'stubbed');
	}, locale);
	await page.route(/\/api\//, async (route) => {
		const request = route.request();
		const path = decodeURIComponent(new URL(request.url()).pathname);
		const method = request.method();
		if (path === '/api/message-overrides' && method === 'GET') {
			const overrides: Record<string, Record<string, string>> = {};
			for (const stored of server.rows) {
				if (stored.status !== 'active' && stored.status !== 'sourceChanged') continue;
				(overrides[stored.locale] ??= {})[stored.key] = stored.text;
			}
			return route.fulfill({ json: { fingerprint: server.fingerprint, overrides } });
		}
		if (path === '/api/message-overrides/rows' && method === 'GET') {
			if (server.listDown) return route.abort('connectionfailed');
			return route.fulfill({ json: { fingerprint: server.fingerprint, rows: server.rows } });
		}
		if (path === '/api/message-overrides' && method === 'PUT') {
			const { entries, fingerprint } = request.postDataJSON() as {
				entries: Server['saves'][number];
				fingerprint?: string;
			};
			if (fingerprint !== server.fingerprint) {
				return route.fulfill({ status: 409, json: { kind: 'conflict', message: '版が違います' } });
			}
			server.saves.push(entries);
			await server.hold;
			if (server.refuse) {
				return route.fulfill({
					status: 422,
					json: { kind: 'validation', field_errors: [server.refuse] }
				});
			}
			for (const entry of entries) {
				server.rows = [
					...server.rows.filter((r) => r.locale !== entry.locale || r.key !== entry.key),
					row(entry.locale as Locale, entry.key, entry.text)
				];
			}
			return route.fulfill({ json: { saved: entries.length } });
		}
		const reset = /^\/api\/message-overrides\/locales\/([^/]+)(?:\/keys\/(.+))?$/.exec(path);
		if (reset && method === 'DELETE') {
			const [, resetLocale, key] = reset;
			server.resets.push(key === undefined ? resetLocale : `${resetLocale}/${key}`);
			const before = server.rows.length;
			server.rows = server.rows.filter(
				(r) => r.locale !== resetLocale || (key !== undefined && r.key !== key)
			);
			return route.fulfill({ json: { removed: before - server.rows.length } });
		}
		const replies: Record<string, unknown> = {
			'/api/auth/check': { ok: true },
			'/api/auth/identity': { id: '1', name: 'Admin', role },
			'/api/auth/status': { grants: {} },
			'/api/login-notice': { notice: '' }
		};
		return path in replies
			? route.fulfill({ json: replies[path] })
			: route.fulfill({ status: 404, json: { kind: 'not_found', message: 'Not stubbed' } });
	});
	return server;
}

const search = (page: Page) => page.getByTestId('overrides-search');
/**
 * What a screen reader hears: a region that is in the page from the start (one that
 * appears with its text already in it is not read by NVDA).
 */
const announcement = (page: Page) => page.getByTestId('overrides-announcement');
const textBox = (page: Page) => page.getByTestId('overrides-text');
const saveButton = (page: Page) => page.getByTestId('overrides-save');
const problems = (page: Page) => page.getByTestId('overrides-problem');
const dialog = (page: Page) => page.getByRole('alertdialog');
const cell = (page: Page, text: string) =>
	page.getByRole('gridcell', { name: text, exact: true }).first();
const filter = (page: Page, locale: Locale, name: string, count: number): Locator =>
	page.getByRole('radio', { name: t(locale, name, { count }), exact: true });

async function openScreen(page: Page): Promise<void> {
	await page.goto('/message-overrides');
	await expect(search(page)).toBeVisible();
}

/** Finds `key` with the search box and opens it in the editor. */
async function openKey(page: Page, key: string): Promise<void> {
	await search(page).fill(key);
	await cell(page, key).click();
	await expect(page.getByTestId('overrides-key')).toHaveText(key);
}

test('search, edit and save; the new text shows after the reload the screen offers', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	// Both things the screen has to say about a change.
	await expect(page.getByText(t('ja', 'noteReflect'), { exact: true })).toBeVisible();
	await expect(page.getByText(t('ja', 'notePublic'), { exact: true })).toBeVisible();

	// The search takes a part of the standard text as well as of the key.
	await search(page).fill(copy.ja[PLAIN]);
	await expect(cell(page, PLAIN)).toBeVisible();
	await expect(announcement(page)).toHaveText('');
	await openKey(page, PLAIN);
	await expect(announcement(page)).toHaveText(`${t('ja', 'editorHeading')}: ${PLAIN}`);
	await expect(page.getByTestId('overrides-standard-text')).toHaveText(copy.ja[PLAIN]);
	await expect(textBox(page)).toHaveValue(copy.ja[PLAIN]);
	await expect(saveButton(page)).toBeDisabled();

	await textBox(page).fill('環境設定');
	await saveButton(page).click();
	const done = page.getByTestId('overrides-done');
	await expect(done).toContainText(t('ja', 'saved'));
	await expect(done).toContainText(t('ja', 'reflectHint'));
	// The save button is disabled now: the focus goes to the text, not to the top of the page.
	await expect(announcement(page)).toHaveText(`${t('ja', 'saved')} ${t('ja', 'reflectHint')}`);
	await expect(textBox(page)).toBeFocused();
	expect(server.saves).toEqual([[{ locale: 'ja', key: PLAIN, text: '環境設定' }]]);
	await expect(cell(page, '環境設定')).toBeVisible();
	await expect(filter(page, 'ja', 'filterChanged', 1)).toBeVisible();
	// The search finds the changed text too.
	await search(page).fill('環境設');
	await expect(cell(page, PLAIN)).toBeVisible();

	// Nothing changes on the open page; the reload button shows the new text.
	const nav = page.getByRole('navigation').first();
	await expect(nav.getByRole('link', { name: copy.ja[PLAIN], exact: true })).toBeVisible();
	await done.getByRole('button', { name: t('ja', 'reloadPage'), exact: true }).click();
	await expect(nav.getByRole('link', { name: '環境設定', exact: true })).toBeVisible();
});

for (const locale of ['ja', 'en'] as const) {
	test(`a text the rules refuse is not sent, and the reason is in the display language (${locale})`, async ({
		page
	}) => {
		const server = await serve(page, locale);
		await openScreen(page);
		await openKey(page, WITH_PLACEHOLDER);
		await expect(page.getByTestId('overrides-placeholders')).toContainText('{count}');

		await textBox(page).fill('x {total}');
		await expect(problems(page)).toHaveText([
			t(locale, 'problemPlaceholderMissing', { names: '{count}' }),
			t(locale, 'problemPlaceholderExtra', { names: '{total}' })
		]);
		await expect(textBox(page)).toHaveAttribute('aria-invalid', 'true');
		await expect(saveButton(page)).toBeDisabled();

		await textBox(page).fill('  ');
		await expect(problems(page)).toHaveText([t(locale, 'problemEmptyText')]);
		await expect(saveButton(page)).toBeDisabled();

		// The limit counts characters: 2,000 emoji-and-letters pass although they are 3,993 UTF-16 units.
		await textBox(page).fill(`{count}${'😀'.repeat(1993)}`);
		await expect(problems(page)).toHaveCount(0);
		await textBox(page).fill(`{count}${'😀'.repeat(1994)}`);
		await expect(problems(page)).toHaveText([
			t(locale, 'problemTextTooLong', { max: '2,000', count: '2,001' })
		]);
		await expect(saveButton(page)).toBeDisabled();
		expect(server.saves).toEqual([]);

		// A text that passes can be saved.
		await textBox(page).fill('{count} x');
		await expect(problems(page)).toHaveCount(0);
		await expect(saveButton(page)).toBeEnabled();
	});

	test(`a save the server refuses shows a sentence in the display language and the server's reason (${locale})`, async ({
		page
	}) => {
		const server = await serve(page, locale);
		server.refuse = { field: `${locale}/${PLAIN}`, message: 'この文言は変更できません' };
		await openScreen(page);
		await openKey(page, PLAIN);
		await textBox(page).fill('abc');
		await saveButton(page).click();
		const failure = page.getByTestId('overrides-failure');
		await expect(failure).toContainText(t(locale, 'saveRefused'));
		await expect(failure).toContainText(
			t(locale, 'serverDetail', { detail: `${locale}/${PLAIN}: この文言は変更できません` })
		);
		// The text is still there to correct.
		await expect(textBox(page)).toHaveValue('abc');
		await expect(page.getByTestId('overrides-done')).toHaveCount(0);
		// The button works again, and has the focus for another try.
		await expect(saveButton(page)).toBeFocused();
	});

	test(`the screen has no text of the other language (${locale})`, async ({ page }) => {
		const server = await serve(page, locale, [
			row(locale, PLAIN, locale === 'ja' ? '環境設定' : 'Preferences', {
				status: 'sourceChanged',
				sourceText: locale === 'ja' ? '古い設定' : 'Old settings'
			})
		]);
		await openScreen(page);
		await openKey(page, PLAIN);
		await textBox(page).fill('  ');
		await expect(problems(page)).toHaveCount(1);
		await textBox(page).fill(locale === 'ja' ? '環境の設定' : 'My preferences');
		await saveButton(page).click();
		await expect(page.getByTestId('overrides-done')).toBeVisible();
		expect(server.saves).toHaveLength(1);

		const nav = page.getByRole('navigation').nth(1);
		await expect(nav.getByRole('link', { name: t(locale, 'nav'), exact: true })).toBeVisible();
		const main = page.locator('main');
		if (locale === 'en') {
			// The list shows English texts here (found by the search), so no Japanese character at all.
			expect(await main.innerText()).not.toMatch(/[぀-ヿ㐀-鿿]/);
		} else {
			// Keys and the list are not the screen's own words; everything else has no English word.
			const words = await main.evaluate((el) => {
				const clone = el.cloneNode(true) as HTMLElement;
				for (const part of clone.querySelectorAll(
					'.grid-wrap, [data-testid="overrides-key"], textarea, code'
				)) {
					part.remove();
				}
				return clone.innerText.match(/[A-Za-z]{2,}/g) ?? [];
			});
			// The codes of the two languages, the technical term the help text names, the file format
			// of the two buttons, and the name of who saved the text.
			expect(words.filter((word) => !['ja', 'en', 'HTML', 'CSV', 'Admin'].includes(word))).toEqual(
				[]
			);
		}
	});
}

test('an unsaved text is kept until the administrator agrees to drop it', async ({ page }) => {
	await serve(page, 'ja');
	await openScreen(page);
	await search(page).fill('nav.');
	await cell(page, PLAIN).click();
	await textBox(page).fill('書きかけ');
	await expect(page.getByText(t('ja', 'unsavedNotice'), { exact: true })).toBeVisible();

	await cell(page, 'nav.dashboard').click();
	await expect(dialog(page)).toContainText(t('ja', 'discardConfirmMessage'));
	await dialog(page)
		.getByRole('button', { name: t('ja', 'cancel'), exact: true })
		.click();
	await expect(page.getByTestId('overrides-key')).toHaveText(PLAIN);
	await expect(textBox(page)).toHaveValue('書きかけ');

	// The language is not switched either while the answer is "cancel".
	await page.getByTestId('overrides-locale').selectOption('en');
	await dialog(page)
		.getByRole('button', { name: t('ja', 'cancel'), exact: true })
		.click();
	await expect(page.getByTestId('overrides-locale')).toHaveValue('ja');
	await expect(textBox(page)).toHaveValue('書きかけ');

	await cell(page, 'nav.dashboard').click();
	await dialog(page)
		.getByRole('button', { name: t('ja', 'discardConfirmOk'), exact: true })
		.click();
	await expect(page.getByTestId('overrides-key')).toHaveText('nav.dashboard');
	await expect(textBox(page)).toHaveValue(copy.ja['nav.dashboard']);
});

test('resetting a whole language asks before it drops an unsaved text', async ({ page }) => {
	const server = await serve(page, 'ja', [row('ja', 'nav.dashboard', 'ホーム')]);
	await openScreen(page);
	await openKey(page, PLAIN);
	await textBox(page).fill('書きかけ');
	await page.getByTestId('overrides-reset-locale').click();
	await expect(dialog(page)).toContainText(t('ja', 'discardConfirmMessage'));
	await dialog(page)
		.getByRole('button', { name: t('ja', 'cancel'), exact: true })
		.click();
	await expect(dialog(page)).toHaveCount(0);
	await expect(textBox(page)).toHaveValue('書きかけ');
	expect(server.resets).toEqual([]);
});

test('the text cannot be changed while it is being saved', async ({ page }) => {
	const server = await serve(page, 'ja');
	let release: () => void = () => {};
	server.hold = new Promise<void>((done) => (release = done));
	await openScreen(page);
	await openKey(page, PLAIN);
	await textBox(page).fill('環境設定');
	await saveButton(page).click();
	await expect(textBox(page)).not.toBeEditable();
	release();
	await expect(page.getByTestId('overrides-done')).toBeVisible();
	await expect(textBox(page)).toBeEditable();
});

for (const locale of ['ja', 'en'] as const) {
	test(`a saved text is reported as saved although the list cannot be read again (${locale})`, async ({
		page
	}) => {
		const server = await serve(page, locale);
		await openScreen(page);
		await openKey(page, PLAIN);
		await textBox(page).fill('X 1');
		server.listDown = true;
		await saveButton(page).click();
		await expect(page.getByTestId('overrides-done')).toContainText(t(locale, 'saved'));
		await expect(page.getByTestId('overrides-failure')).toHaveCount(0);
		const error = page.getByTestId('overrides-load-error');
		await expect(error).toContainText(t(locale, 'loadError'));
		await expect(error).toContainText(t(locale, 'networkError'));
		server.listDown = false;
		await error.getByRole('button', { name: t(locale, 'retry'), exact: true }).click();
		await expect(cell(page, 'X 1')).toBeVisible();
	});
}

test('the save button is on the screen of a usual laptop without scrolling', async ({ page }) => {
	await page.setViewportSize({ width: 1440, height: 900 });
	await serve(page, 'ja');
	await openScreen(page);
	await openKey(page, WITH_PLACEHOLDER);
	await expect(saveButton(page)).toBeInViewport({ ratio: 1 });
});

test('one text and a whole language go back to the standard texts after a confirmation', async ({
	page
}) => {
	const server = await serve(page, 'ja', [
		row('ja', PLAIN, '環境設定'),
		row('ja', 'nav.dashboard', 'ホーム'),
		row('ja', 'nav.users', '利用者'),
		row('en', PLAIN, 'Preferences')
	]);
	await openScreen(page);
	await expect(filter(page, 'ja', 'filterChanged', 3)).toBeVisible();
	await openKey(page, PLAIN);
	await expect(textBox(page)).toHaveValue('環境設定');

	const resetOne = page.getByTestId('overrides-reset');
	await resetOne.click();
	await expect(dialog(page)).toContainText(t('ja', 'resetConfirmMessage', { key: PLAIN }));
	await dialog(page)
		.getByRole('button', { name: t('ja', 'cancel'), exact: true })
		.click();
	expect(server.resets).toEqual([]);
	await resetOne.click();
	await dialog(page)
		.getByRole('button', { name: t('ja', 'reset'), exact: true })
		.click();
	await expect(page.getByTestId('overrides-done')).toContainText(t('ja', 'resetDone'));
	await expect(announcement(page)).toContainText(t('ja', 'resetDone'));
	await expect(textBox(page)).toBeFocused();
	expect(server.resets).toEqual([`ja/${PLAIN}`]);
	await expect(textBox(page)).toHaveValue(copy.ja[PLAIN]);
	await expect(resetOne).toBeDisabled();
	await expect(filter(page, 'ja', 'filterChanged', 2)).toBeVisible();

	// The whole language: the dialog says how many texts go.
	await page.getByTestId('overrides-reset-locale').click();
	await expect(dialog(page)).toContainText(
		t('ja', 'resetLocaleConfirmMessage', { language: '日本語 (ja)', count: 2 })
	);
	await dialog(page)
		.getByRole('button', { name: t('ja', 'resetLocale'), exact: true })
		.click();
	await expect(page.getByTestId('overrides-done')).toContainText(
		t('ja', 'resetLocaleDone', { count: 2 })
	);
	await expect(announcement(page)).toContainText(t('ja', 'resetLocaleDone', { count: 2 }));
	await expect(search(page)).toBeFocused();
	expect(server.resets).toEqual([`ja/${PLAIN}`, 'ja']);
	await expect(filter(page, 'ja', 'filterChanged', 0)).toBeVisible();
	await expect(page.getByTestId('overrides-reset-locale')).toBeDisabled();
	// The other language is not touched.
	expect(server.rows.map((r) => `${r.locale}/${r.key}`)).toEqual([`en/${PLAIN}`]);
});

test('the focus reaches the text after a reset that ends while the dialog is still fading out', async ({
	page
}) => {
	// The other tests run without motion; the desktop app answers faster than the dialog closes.
	// (There the focus is still in the closing dialog when the action ends. Headless Chromium has
	// already dropped it by then, so that order was checked in the Tauri app only.)
	await page.emulateMedia({ reducedMotion: 'no-preference' });
	await serve(page, 'ja', [row('ja', PLAIN, '環境設定')]);
	await openScreen(page);
	await page.addStyleTag({ content: ':root { --banto-duration-base: 1500ms !important; }' });
	await openKey(page, PLAIN);
	await page.getByTestId('overrides-reset').click();
	await dialog(page)
		.getByRole('button', { name: t('ja', 'reset'), exact: true })
		.click();
	await expect(announcement(page)).toContainText(t('ja', 'resetDone'));
	await expect(textBox(page)).toBeFocused();
	// It stays there when the dialog has gone.
	await expect(page.getByRole('alertdialog')).toHaveCount(0);
	await expect(textBox(page)).toBeFocused();
});

test('rows that need a look: the state, the reason, and the way out of each', async ({ page }) => {
	const server = await serve(page, 'ja', [
		row('ja', 'nav.dashboard', 'ホーム'),
		row('ja', PLAIN, '環境設定', { status: 'sourceChanged', sourceText: '古い設定' }),
		row('ja', WITH_PLACEHOLDER, '件数なし', { status: 'placeholderMismatch' }),
		row('ja', 'old.removedKey', '昔の文言', { status: 'missingKey', standardText: null }),
		row('ja', 'messageOverrides.nav', '文言', { status: 'excluded' })
	]);
	await openScreen(page);
	// The radio sits under its own label: checked as a keyboard or a reader would.
	await filter(page, 'ja', 'filterAttention', 4).check({ force: true });
	await expect(page.getByTestId('overrides-shown-count')).toHaveText(
		t('ja', 'shownCount', { count: 4 })
	);
	await expect(cell(page, 'nav.dashboard')).toHaveCount(0);
	const reason = page.getByTestId('overrides-reason');

	// The standard text changed: both texts show, and saving the text as it is settles it.
	await cell(page, PLAIN).click();
	await expect(reason).toHaveText(t('ja', 'reasonSourceChanged'));
	await expect(page.getByTestId('overrides-source-text')).toHaveText('古い設定');
	await expect(page.getByTestId('overrides-standard-text')).toHaveText(copy.ja[PLAIN]);
	await expect(textBox(page)).toHaveValue('環境設定');
	await saveButton(page).click();
	await expect(page.getByTestId('overrides-done')).toBeVisible();
	expect(server.saves).toEqual([[{ locale: 'ja', key: PLAIN, text: '環境設定' }]]);
	await expect(filter(page, 'ja', 'filterAttention', 3)).toBeVisible();

	// Placeholders that no longer match: the problem shows at once and has to be corrected.
	await cell(page, WITH_PLACEHOLDER).click();
	await expect(reason).toHaveText(t('ja', 'reasonPlaceholderMismatch'));
	await expect(problems(page)).toHaveText([
		t('ja', 'problemPlaceholderMissing', { names: '{count}' })
	]);
	await expect(saveButton(page)).toBeDisabled();

	// A key the app no longer has: only on the server, cannot be edited, can be removed.
	await cell(page, 'old.removedKey').click();
	await expect(reason).toHaveText(t('ja', 'reasonMissingKey'));
	await expect(page.getByTestId('overrides-standard-text')).toHaveText(t('ja', 'standardGone'));
	await expect(textBox(page)).toHaveValue('昔の文言');
	await expect(textBox(page)).not.toBeEditable();
	await expect(saveButton(page)).toHaveCount(0);
	await page.getByTestId('overrides-reset').click();
	await dialog(page)
		.getByRole('button', { name: t('ja', 'reset'), exact: true })
		.click();
	await expect(page.getByTestId('overrides-done')).toContainText(t('ja', 'resetDone'));
	expect(server.resets).toEqual(['ja/old.removedKey']);
	await expect(cell(page, 'old.removedKey')).toHaveCount(0);

	// A key that became one of the screen's own: listed only because a row is stored.
	await cell(page, 'messageOverrides.nav').click();
	await expect(reason).toHaveText(t('ja', 'reasonExcluded'));
	await expect(saveButton(page)).toHaveCount(0);
	await page.getByRole('radio').first().check({ force: true });
	await search(page).fill('messageOverrides.');
	await expect(page.getByRole('gridcell', { name: /^messageOverrides\./ })).toHaveCount(1);
});

test('a server built from other keys: the screen says so and nothing can be saved', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	server.fingerprint = OTHER_FINGERPRINT;
	await openScreen(page);
	const banner = page.getByTestId('overrides-version-mismatch');
	await expect(banner).toContainText(t('ja', 'versionMismatch'));
	await expect(
		banner.getByRole('button', { name: t('ja', 'reloadPage'), exact: true })
	).toBeVisible();
	await openKey(page, PLAIN);
	await textBox(page).fill('環境設定');
	await expect(problems(page)).toHaveCount(0);
	await expect(saveButton(page)).toBeDisabled();
	expect(server.saves).toEqual([]);
});

test('a server updated while the page is open refuses the save, and the typed text stays', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	await openKey(page, PLAIN);
	await textBox(page).fill('環境設定');
	server.fingerprint = OTHER_FINGERPRINT;
	await saveButton(page).click();
	await expect(page.getByTestId('overrides-version-mismatch')).toContainText(
		t('ja', 'versionMismatch')
	);
	await expect(textBox(page)).toHaveValue('環境設定');
	await expect(saveButton(page)).toBeDisabled();
	expect(server.saves).toEqual([]);
	expect(server.rows).toEqual([]);
});

test('only an administrator of an app with a server reaches the screen', async ({ browser }) => {
	const linkName = t('ja', 'nav');
	const link = (page: Page) => page.getByRole('link', { name: linkName, exact: true });

	// The control: an administrator has the entry and the screen.
	const admin = await browser.newPage();
	await serve(admin, 'ja');
	await admin.goto('/settings/account');
	await link(admin).click();
	await expect(admin).toHaveURL(/\/message-overrides$/);
	await expect(search(admin)).toBeVisible();
	await admin.close();

	// Another role: no entry, and the URL leads back to the dashboard.
	const viewer = await browser.newPage();
	const server = await serve(viewer, 'ja', [], 'viewer');
	await viewer.goto('/settings/account');
	await expect(viewer.getByRole('navigation').first()).toBeVisible();
	await expect(link(viewer)).toHaveCount(0);
	let listed = false;
	await viewer.route('**/api/message-overrides/rows', (route) => {
		listed = true;
		return route.fallback();
	});
	await viewer.goto('/message-overrides');
	await expect(viewer).toHaveURL(/\/dashboard$/);
	expect(listed).toBe(false);
	expect(server.saves).toEqual([]);
	await viewer.close();

	// The demo (no server, nothing stored): the same, also for its administrator.
	const demo = await browser.newPage();
	await primeThemeAndAuth(demo, DIAGONAL_MATRIX[0]);
	await demo.goto('/users');
	await expect(demo.getByRole('navigation').first()).toBeVisible();
	await expect(link(demo)).toHaveCount(0);
	await demo.goto('/message-overrides');
	await expect(demo).toHaveURL(/\/dashboard$/);
	await demo.close();
});

test('a tab opened with the standard texts says so', async ({ page }) => {
	await serve(page, 'ja', [row('ja', PLAIN, '環境設定')]);
	await openScreen(page);
	await expect(page.getByTestId('overrides-standard-tab')).toHaveCount(0);
	await page.goto('/message-overrides?banto-messages=standard');
	await expect(page.getByTestId('overrides-standard-tab')).toHaveText(t('ja', 'standardTabNotice'));
	// The stored text is still listed and can be edited from this tab.
	await expect(filter(page, 'ja', 'filterChanged', 1)).toBeVisible();
});
// [scaffold:commandPalette] begin

/** Runs the command the palette finds for `query`; `title` is what it has to be called. */
async function runCommand(page: Page, query: string, title: string): Promise<void> {
	await page.keyboard.press('Control+k');
	await page.getByPlaceholder(copy.ja['commandPalette.placeholder']).fill(query);
	await page.getByRole('option', { name: title }).click();
}

test('the search box reopens this tab with the standard texts, and back', async ({ page }) => {
	const standard = 'commandPalette.messagesStandard';
	// The command's own title is replaced too: the fixed words still find it.
	const server = await serve(
		page,
		'ja',
		[row('ja', PLAIN, '環境設定'), row('ja', standard, 'よく分からない名前')],
		'viewer'
	);
	const link = (name: string) => page.getByRole('link', { name, exact: true }).first();
	await page.goto('/settings/appearance?tab=x');
	await expect(link('環境設定')).toBeVisible();

	await runCommand(page, '標準の文言', 'よく分からない名前');
	await expect(link(copy.ja[PLAIN])).toBeVisible();
	await expect(link('環境設定')).toHaveCount(0);
	// The choice is the tab's, not the URL's; the rest of the URL is kept.
	await expect(page).toHaveURL(/\/settings\/appearance\?tab=x$/);
	await page.reload();
	await expect(link(copy.ja[PLAIN])).toBeVisible();
	// Another screen, so that going back below loads the earlier page again.
	await page.goto('/dashboard');
	await expect(link(copy.ja[PLAIN])).toBeVisible();

	await runCommand(page, 'standard texts', copy.ja['commandPalette.messagesCustom']);
	await expect(link('環境設定')).toBeVisible();
	await page.goBack();
	await expect(page).toHaveURL(/\/settings\/appearance\?tab=x$/);
	await expect(link('環境設定')).toBeVisible();
	expect(server.saves).toEqual([]);
});

test('with unsaved input the browser asks first; staying keeps the input and makes no choice', async ({
	page
}) => {
	await serve(page, 'ja', [row('ja', PLAIN, '環境設定')]);
	await openScreen(page);
	await openKey(page, PLAIN);
	await textBox(page).fill('書きかけ');
	const asked: string[] = [];
	let stay = true;
	page.on('dialog', async (prompt) => {
		asked.push(prompt.type());
		await (stay ? prompt.dismiss() : prompt.accept());
	});
	const title = copy.ja['commandPalette.messagesStandard'];
	await runCommand(page, '標準の文言', title);
	await expect.poll(() => asked).toEqual(['beforeunload']);
	await expect(textBox(page)).toHaveValue('書きかけ');
	await expect(page).toHaveURL(/\/message-overrides$/);
	// A later reload is still with the administrator's texts.
	stay = false;
	await page.reload();
	await expect(search(page)).toBeVisible();
	await expect(page.getByTestId('overrides-standard-tab')).toHaveCount(0);
	// Agreeing to leave opens the standard texts.
	await runCommand(page, '標準の文言', title);
	await expect(page.getByTestId('overrides-standard-tab')).toBeVisible();
});
// [scaffold:commandPalette] end

test('a page the browser brings back as it was left follows the choice made since', async ({
	page
}) => {
	await serve(page, 'ja', [row('ja', PLAIN, '環境設定')]);
	const link = (name: string) => page.getByRole('link', { name, exact: true }).first();
	let loads = 0;
	page.on('load', () => loads++);
	// Playwright's headless browser has no back/forward cache, so what it does is replayed here:
	// the page is the one that was left, only the tab's choice is newer, and `pageshow` says so.
	const comeBack = (standard: boolean) =>
		page.evaluate((standard) => {
			const key = 'banto.messageOverrides.standard';
			if (standard) sessionStorage.setItem(key, '1');
			else sessionStorage.removeItem(key);
			dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
		}, standard);
	await page.goto('/settings/appearance');
	await expect(link('環境設定')).toBeVisible();

	await comeBack(true);
	await expect(link(copy.ja[PLAIN])).toBeVisible();
	await expect(link('環境設定')).toHaveCount(0);
	expect(loads).toBe(2);

	await comeBack(false);
	await expect(link('環境設定')).toBeVisible();
	expect(loads).toBe(3);

	// The same choice: the page stays as it was left.
	await page.evaluate(() => ((window as unknown as { left: boolean }).left = true));
	await comeBack(false);
	await page.waitForTimeout(500);
	expect(await page.evaluate(() => (window as unknown as { left?: boolean }).left)).toBe(true);
});

test('the choice in the URL is gone before a screen that writes its own query back sees it', async ({
	page
}) => {
	await serve(page, 'ja', [row('ja', PLAIN, '環境設定')]);
	// The list takes `view` out of the URL it was opened with and keeps the rest.
	await page.goto('/items?view=none&banto-messages=standard&kept=1');
	await expect(page).toHaveURL(/\/items\?kept=1$/);
	await expect(page.getByRole('link', { name: copy.ja[PLAIN], exact: true }).first()).toBeVisible();
});

for (const locale of ['ja', 'en'] as const) {
	test(`the screen does not scroll sideways at 320px and 200% text (${locale})`, async ({
		page
	}) => {
		await serve(page, locale, [
			row(locale, PLAIN, 'x'.repeat(300), { status: 'sourceChanged', sourceText: 'y'.repeat(300) })
		]);
		await page.setViewportSize({ width: 320, height: 800 });
		await openScreen(page);
		await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
		await openKey(page, PLAIN);
		await textBox(page).fill('  ');
		await expect(problems(page)).toHaveCount(1);
		const widths = await page.evaluate(() => {
			const limit = document.documentElement.clientWidth;
			const stray: string[] = [];
			for (const el of document.querySelectorAll('main *')) {
				// Inside the list, the list scrolls - not the page.
				if (el.closest('.grid-wrap') && !el.classList.contains('grid-wrap')) continue;
				const r = el.getBoundingClientRect();
				if (r.width > 0 && r.right > limit + 1) {
					stray.push(`${el.tagName.toLowerCase()}.${el.className} ${Math.round(r.right)}`);
				}
			}
			return { scroll: document.documentElement.scrollWidth, client: limit, stray };
		});
		expect(widths.stray).toEqual([]);
		expect(widths.scroll).toBeLessThanOrEqual(widths.client);
	});
}
