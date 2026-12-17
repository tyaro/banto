/**
 * The languages an administrator adds (Issue #1266, ADR-0044 "段階 4"):
 * `/message-overrides/languages`, and the edit screen (`/message-overrides`)
 * on such a language.
 *
 * The preview has no server, so the routes the screens need are answered here by a small stand-in
 * that keeps the languages and the stored rows, as message-overrides-edit.spec.ts does. It checks
 * the `revision` of a change (for a removal also the `textsRevision`, which stands for every
 * stored text of the language and comes with the rows, as the real row list gives it) and nothing
 * else: the screen has to refuse a bad input itself.
 */
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { catalogFingerprint } from '../../apps/admin-template/vite/messageOverrides';
import { DIAGONAL_MATRIX, primeTheme } from './theme';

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
const t = (name: string, values: Record<string, string | number> = {}): string =>
	copy.ja[`messageOverrides.${name}`].replace(/\{(\w+)\}/g, (_, key: string) =>
		String(values[key])
	);
/** The keys an administrator can translate: strings, without the screens' own. */
const TRANSLATABLE = Object.keys(copy.en).filter(
	(key) =>
		!key.startsWith('$') && !key.startsWith('messageOverrides.') && typeof copy.en[key] === 'string'
).length;
const count = (value: number): string => value.toLocaleString('ja');
const PLAIN = 'nav.settings';

interface Language {
	code: string;
	name: string;
	fallbackLocale: Locale;
	published: boolean;
	revision: string;
	updatedBy: string;
	updatedAt: string;
}
interface Row {
	locale: string;
	key: string;
	text: string;
	sourceText: string;
	standardText: string | null;
	status: 'active' | 'missingKey' | 'excluded';
	updatedAt: string;
	updatedBy: string;
	revision: string;
}

const language = (code: string, name: string, over: Partial<Language> = {}): Language => ({
	code,
	name,
	fallbackLocale: 'en',
	published: false,
	revision: `rev-${code}-0`,
	updatedBy: 'Admin',
	updatedAt: '2026-12-16 00:00:00',
	...over
});
/** A stored text as the server keeps it: compared with the base locale's (English) text. */
const row = (locale: string, key: string, text: string): Row => ({
	locale,
	key,
	text,
	sourceText: copy.en[key] ?? '',
	standardText: copy.en[key] ?? null,
	status: 'active',
	updatedAt: '2026-12-16 00:00:00',
	updatedBy: 'Admin',
	revision: `rev:${text}`
});
/** A stored text no screen offers to change: its key is not in this build, or is one of the screens' own. */
const unlisted = (locale: string, key: string, text: string): Row => ({
	...row(locale, key, text),
	standardText: copy.en[key] ?? null,
	status: key in copy.en ? 'excluded' : 'missingKey'
});
/** What the stored texts of a language are recognised by: every row, its key and its text ('' = none). */
const textsRevision = (rows: Row[], locale: string): string => {
	const own = rows.filter((r) => r.locale === locale);
	return own.length === 0 ? '' : JSON.stringify(own.map((r) => [r.key, r.revision]).sort());
};
/** The table of the row list: per locale that has a row, computed from these very rows. */
const textsRevisions = (rows: Row[]): Record<string, string> =>
	Object.fromEntries(
		[...new Set(rows.map((r) => r.locale))].map((locale) => [locale, textsRevision(rows, locale)])
	);

interface Server {
	languages: Language[];
	rows: Row[];
	/** `false`: a server that does not use the feature (the four routes are 404). */
	supported: boolean;
	/** `true`: reading the list fails (not a missing route). */
	broken: boolean;
	/** Set to make the next additions / changes fail as the server's own check would. */
	refuse: { field: string; message: string } | null;
	writes: string[];
	/** Runs once, just before the next answer of the row list (something that happens in between). */
	beforeRows: (() => void) | null;
	saves: { locale: string; key: string; text: string }[][];
}

/** Makes the page a LAN browser of a server with `languages`, signed in as an administrator. */
async function serve(
	page: Page,
	languages: Language[] = [],
	rows: Row[] = [],
	chosen: string = 'ja'
): Promise<Server> {
	const server: Server = {
		languages,
		rows,
		supported: true,
		broken: false,
		refuse: null,
		writes: [],
		beforeRows: null,
		saves: []
	};
	let writes = 0;
	await primeTheme(page, DIAGONAL_MATRIX[0]);
	await page.addInitScript((chosen) => {
		localStorage.setItem('banto.locale', chosen);
		if (chosen !== 'ja' && chosen !== 'en') localStorage.setItem('banto.locale.fallback', 'ja');
		sessionStorage.setItem('banto.auth.token', 'stubbed');
	}, chosen);
	await page.route(/\/api\//, async (route) => {
		const request = route.request();
		const url = new URL(request.url());
		const path = decodeURIComponent(url.pathname);
		const method = request.method();
		const conflict = () =>
			route.fulfill({ status: 409, json: { kind: 'conflict', message: 'ほかで変更されました' } });
		const missing = () =>
			route.fulfill({ status: 404, json: { kind: 'not_found', message: 'ありません' } });
		const refused = () =>
			route.fulfill({ status: 422, json: { kind: 'validation', field_errors: [server.refuse] } });

		if (path === '/api/message-overrides' && method === 'GET') {
			const published = server.languages.filter((l) => l.published);
			const served = new Set(['ja', 'en', ...published.map((l) => l.code)]);
			const overrides: Record<string, Record<string, string>> = {};
			for (const stored of server.rows) {
				if (served.has(stored.locale)) (overrides[stored.locale] ??= {})[stored.key] = stored.text;
			}
			const listed = published.map(({ code, name, fallbackLocale }) => ({
				code,
				name,
				fallbackLocale
			}));
			return route.fulfill({
				json: {
					fingerprint: FINGERPRINT,
					overrides,
					...(server.supported ? { languages: listed } : {})
				}
			});
		}
		if (path === '/api/message-overrides/rows' && method === 'GET') {
			const hook = server.beforeRows;
			server.beforeRows = null;
			hook?.();
			return route.fulfill({
				json: {
					fingerprint: FINGERPRINT,
					rows: server.rows,
					textsRevisions: textsRevisions(server.rows)
				}
			});
		}
		if (path === '/api/message-overrides' && method === 'PUT') {
			const { entries } = request.postDataJSON() as { entries: Server['saves'][number] };
			server.saves.push(entries);
			for (const entry of entries) {
				server.rows = [
					...server.rows.filter((r) => r.locale !== entry.locale || r.key !== entry.key),
					row(entry.locale, entry.key, entry.text)
				];
			}
			return route.fulfill({ json: { saved: entries.length } });
		}
		const reset = /^\/api\/message-overrides\/locales\/([^/]+)\/keys\/(.+)$/.exec(path);
		if (reset && method === 'DELETE') {
			const before = server.rows.length;
			server.rows = server.rows.filter((r) => r.locale !== reset[1] || r.key !== reset[2]);
			return route.fulfill({ json: { removed: before - server.rows.length } });
		}
		if (path === '/api/message-overrides/languages' && server.supported) {
			if (method === 'GET') {
				if (server.broken) return route.fulfill({ status: 503, body: 'down' });
				return route.fulfill({
					json: {
						languages: [...server.languages]
							.sort((a, b) => a.code.localeCompare(b.code))
							.map((l) => ({
								...l,
								translated: server.rows.filter((r) => r.locale === l.code && r.status === 'active')
									.length,
								translatable: TRANSLATABLE
							}))
					}
				});
			}
			if (method === 'POST') {
				const body = request.postDataJSON() as Pick<Language, 'code' | 'name' | 'fallbackLocale'>;
				server.writes.push(`add ${JSON.stringify(body)}`);
				if (server.refuse) return refused();
				const added = language(body.code, body.name.trim(), {
					fallbackLocale: body.fallbackLocale
				});
				server.languages.push(added);
				return route.fulfill({ json: added });
			}
		}
		const one = /^\/api\/message-overrides\/languages\/([^/]+)$/.exec(path);
		if (one && server.supported) {
			const found = server.languages.find((l) => l.code === one[1]);
			if (method === 'PUT') {
				const body = request.postDataJSON() as Pick<
					Language,
					'revision' | 'name' | 'fallbackLocale' | 'published'
				>;
				server.writes.push(`update ${one[1]} ${JSON.stringify(body)}`);
				if (server.refuse) return refused();
				if (!found) return missing();
				if (found.revision !== body.revision) return conflict();
				Object.assign(found, body, { name: body.name.trim(), revision: `rev-${++writes}` });
				return route.fulfill({ json: found });
			}
			if (method === 'DELETE') {
				server.writes.push(`remove ${one[1]}`);
				const seen = ['revision', 'textsRevision'].map((name) => url.searchParams.get(name));
				if (seen.includes(null)) {
					return route.fulfill({ status: 400, json: { kind: 'bad_request', message: 'required' } });
				}
				if (!found) return missing();
				if (found.revision !== seen[0]) return conflict();
				if (textsRevision(server.rows, found.code) !== seen[1]) return conflict();
				const before = server.rows.length;
				server.languages = server.languages.filter((l) => l !== found);
				server.rows = server.rows.filter((r) => r.locale !== found.code);
				return route.fulfill({ json: { removed: before - server.rows.length } });
			}
		}
		const replies: Record<string, unknown> = {
			'/api/auth/check': { ok: true },
			'/api/auth/identity': { id: '1', name: 'Admin', role: 'admin' },
			'/api/auth/status': { grants: {} },
			'/api/login-notice': { notice: '' }
		};
		return path in replies
			? route.fulfill({ json: replies[path] })
			: route.fulfill({ status: 404, json: { kind: 'not_found', message: 'Not stubbed' } });
	});
	return server;
}

const card = (page: Page, code: string) => page.getByTestId(`language-${code}`);
const dialog = (page: Page) => page.getByRole('alertdialog');
const announcement = (page: Page) => page.getByTestId('languages-announcement');
const done = (page: Page) => page.getByTestId('languages-done');
const failure = (page: Page) => page.getByTestId('languages-failure');
const problems = (page: Page) => page.getByTestId('languages-problem');
const codeBox = (page: Page) => page.getByTestId('languages-code');
const nameBox = (page: Page) => page.getByTestId('languages-name');
const confirm = (page: Page, label: string) =>
	dialog(page).getByRole('button', { name: label, exact: true }).click();
const filter = (page: Page, name: string, shown: number) =>
	page.getByRole('radio', { name: t(name, { count: count(shown) }), exact: true });
/** How far the page is wider than the window (0 = nothing to scroll sideways). */
const sideways = (page: Page) =>
	page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);

async function openLanguages(page: Page): Promise<void> {
	await page.goto('/message-overrides/languages');
	await expect(page.getByTestId('languages-heading')).toBeVisible();
}

test('an empty list explains itself; a language is added with the keyboard and starts in preparation', async ({
	page
}) => {
	const server = await serve(page);
	await openLanguages(page);
	await expect(page.getByTestId('languages-empty')).toHaveText(t('langEmpty'));
	// The standard languages are listed apart: they are not managed here.
	const standard = page.getByTestId('languages-standard');
	await expect(standard).toContainText('日本語 (ja)');
	await expect(standard).toContainText(t('langStandardNote'));
	await expect(page.getByText(t('langAddIntro'), { exact: true })).toBeVisible();

	// Nothing typed: the reasons show in the display language, nothing is sent, the focus goes to the first bad field.
	await codeBox(page).focus();
	await page.keyboard.press('Enter');
	await expect(problems(page)).toHaveText([
		t('langProblemMalformedCode'),
		t('langProblemEmptyName')
	]);
	await expect(codeBox(page)).toBeFocused();
	await expect(codeBox(page)).toHaveAttribute('aria-invalid', 'true');

	// One reason at a time, each by the server's rule.
	const reasons: [string, string][] = [
		['fr_FR', t('langProblemMalformedCode')],
		['JA', t('langProblemStandardLanguage')],
		['ar', t('langProblemRightToLeft')]
	];
	await nameBox(page).fill('Français');
	for (const [code, reason] of reasons) {
		await codeBox(page).fill(code);
		await page.keyboard.press('Enter');
		await expect(problems(page)).toHaveText([reason]);
	}
	await codeBox(page).fill('fr');
	await nameBox(page).fill('a'.repeat(61));
	await nameBox(page).press('Enter');
	await expect(problems(page)).toHaveText([t('langProblemNameTooLong', { max: 60, count: 61 })]);
	await expect(nameBox(page)).toBeFocused();
	expect(server.writes).toEqual([]);

	// A good one: the spaces around the code are dropped, the rest goes as typed.
	await codeBox(page).fill(' fr ');
	await nameBox(page).fill('Français');
	await page.getByTestId('languages-fallback').selectOption('en');
	await page.getByTestId('languages-fallback').focus();
	await page.keyboard.press('Tab');
	await expect(page.getByTestId('languages-add')).toBeFocused();
	await page.keyboard.press('Enter');
	const added = t('langAdded', { name: 'Français' });
	await expect(done(page)).toContainText(added);
	await expect(announcement(page)).toHaveText(added);
	expect(server.writes).toEqual(['add {"code":"fr","name":"Français","fallbackLocale":"en"}']);
	await expect(problems(page)).toHaveCount(0);
	// The button was disabled meanwhile: the focus is back on it, the form is empty for the next one.
	await expect(page.getByTestId('languages-add')).toBeFocused();
	await expect(codeBox(page)).toHaveValue('');
	await expect(nameBox(page)).toHaveValue('');

	const french = card(page, 'fr');
	await expect(french.getByRole('heading', { name: 'Français', exact: true })).toBeVisible();
	await expect(french).toContainText(t('langStatusDraft'));
	await expect(french).toContainText('英語 (en)');
	await expect(french.getByTestId('language-progress')).toHaveText(
		t('langProgressValue', {
			translated: 0,
			total: count(TRANSLATABLE),
			untranslated: count(TRANSLATABLE)
		})
	);
	await expect(page.getByTestId('languages-heading')).toHaveText(
		t('langAddedHeading', { count: 1, max: 20 })
	);

	// The same code again is refused before it is sent.
	await codeBox(page).fill('FR');
	await nameBox(page).fill('French');
	await nameBox(page).press('Enter');
	await expect(problems(page)).toHaveText([t('langProblemAlreadyExists')]);
	expect(server.writes).toHaveLength(1);

	// The way on: the edit screen opens on the new language, ready to translate.
	await done(page).getByTestId('languages-done-edit').click();
	await expect(page).toHaveURL(/\/message-overrides\?locale=fr$/);
	await expect(page.getByTestId('overrides-locale')).toHaveValue('fr');
});

test("on a page in an added language, a standard language is named in the language of this screen's own sentences", async ({
	page
}) => {
	await serve(
		page,
		[language('de', 'Deutsch', { fallbackLocale: 'ja', published: true })],
		[],
		'de'
	);
	await page.goto('/message-overrides/languages');
	await expect(page.locator('html')).toHaveAttribute('lang', 'de');
	const row = page.getByTestId('language-de');
	await expect(row).toContainText('日本語 (ja)');
	await expect(page.getByTestId('languages-standard')).toContainText('英語 (en)');
	await expect(page.locator('main')).not.toContainText(/Japanisch|Englisch/);
});

test('what the server refuses shows under its field, and the input stays', async ({ page }) => {
	const server = await serve(page);
	await openLanguages(page);
	server.refuse = { field: 'code', message: '右から左に書く言語には対応していません' };
	await codeBox(page).fill('xx');
	await nameBox(page).fill('Xx');
	await nameBox(page).press('Enter');
	await expect(failure(page)).toContainText(t('langRefused'));
	await expect(problems(page)).toHaveText([
		t('serverDetail', { detail: '右から左に書く言語には対応していません' })
	]);
	await expect(codeBox(page)).toHaveAttribute('aria-invalid', 'true');
	await expect(codeBox(page)).toHaveValue('xx');
	await expect(nameBox(page)).toHaveValue('Xx');
	// A live region holds no control.
	await expect(failure(page).getByRole('button')).toHaveCount(0);
});

test('publishing warns about what is not translated; unpublishing says what its users see', async ({
	page
}) => {
	const server = await serve(page, [language('fr', 'Français')], [row('fr', PLAIN, 'Paramètres')]);
	await openLanguages(page);
	const french = card(page, 'fr');
	const toggle = french.getByTestId('language-publish');
	await expect(toggle).toHaveText(t('langPublish'));

	// Cancelled: nothing is sent, the focus is back on the button.
	await toggle.click();
	await expect(dialog(page)).toContainText(t('langPublishConfirmTitle', { name: 'Français' }));
	await expect(dialog(page)).toContainText(
		t('langPublishUntranslated', { count: count(TRANSLATABLE - 1), language: '英語' })
	);
	await confirm(page, t('cancel'));
	await expect(dialog(page)).toHaveCount(0);
	await expect(toggle).toBeFocused();
	expect(server.writes).toEqual([]);

	// Confirmed with the keyboard: it is published all the same.
	await toggle.press('Enter');
	await dialog(page)
		.getByRole('button', { name: t('langPublish'), exact: true })
		.press('Enter');
	const published = t('langPublished', { name: 'Français' });
	await expect(done(page)).toContainText(published);
	await expect(announcement(page)).toHaveText(`${published} ${t('reflectHint')}`);
	await expect(french).toContainText(t('langStatusPublished'));
	await expect(toggle).toHaveText(t('langUnpublish'));
	await expect(toggle).toBeFocused();
	expect(server.languages[0].published).toBe(true);
	// The name and the fallback language go along unchanged, with the revision that was shown.
	expect(server.writes).toEqual([
		'update fr {"revision":"rev-fr-0","name":"Français","fallbackLocale":"en","published":true}'
	]);

	await toggle.click();
	await expect(dialog(page)).toContainText(t('langUnpublishConfirmMessage', { language: '英語' }));
	await confirm(page, t('langUnpublish'));
	await expect(done(page)).toContainText(t('langUnpublished', { name: 'Français' }));
	await expect(french).toContainText(t('langStatusDraft'));
	expect(server.languages[0].published).toBe(false);
});

test('a language changed elsewhere: the list is read again and what was typed stays', async ({
	page
}) => {
	const server = await serve(page, [language('fr', 'Français')]);
	await openLanguages(page);
	const french = card(page, 'fr');
	await french.getByTestId('language-edit').click();
	const form = french.getByTestId('language-edit-form');
	const name = form.getByRole('textbox');
	await expect(name).toBeFocused();
	await expect(name).toHaveValue('Français');
	await name.fill('Français (FR)');
	await form.getByRole('combobox').selectOption('ja');

	// Another administrator publishes it meanwhile.
	Object.assign(server.languages[0], { published: true, revision: 'rev-other' });
	await name.press('Enter');
	await expect(failure(page)).toContainText(t('langConflict'));
	await expect(french).toContainText(t('langStatusPublished'));
	await expect(name).toHaveValue('Français (FR)');
	await expect(form.getByRole('combobox')).toHaveValue('ja');
	expect(server.languages[0].name).toBe('Français');

	// Looked at again, the same save goes through with the new revision - and keeps it published.
	await form.getByTestId('language-edit-save').click();
	await expect(done(page)).toContainText(t('langUpdated', { name: 'Français (FR)' }));
	await expect(french.getByRole('heading', { name: 'Français (FR)', exact: true })).toBeVisible();
	await expect(french).toContainText('日本語 (ja)');
	expect(server.languages[0]).toMatchObject({ fallbackLocale: 'ja', published: true });
	// The form is gone: the focus goes to the button that opened it.
	await expect(french.getByTestId('language-edit')).toBeFocused();

	// Cancel puts the focus back as well, and a bad name is refused before it is sent.
	const sent = server.writes.length;
	await french.getByTestId('language-edit').press('Enter');
	await name.fill('  ');
	await name.press('Enter');
	await expect(problems(page)).toHaveText([t('langProblemEmptyName')]);
	expect(server.writes).toHaveLength(sent);
	await form.getByRole('button', { name: t('cancel'), exact: true }).click();
	await expect(french.getByTestId('language-edit')).toBeFocused();

	// Deleted elsewhere: the line goes, with the reason.
	server.languages = [];
	await french.getByTestId('language-publish').click();
	await confirm(page, t('langUnpublish'));
	await expect(failure(page)).toContainText(t('langGone'));
	await expect(french).toHaveCount(0);
	await expect(page.getByTestId('languages-empty')).toBeVisible();
});

test('a form opened before the list was read again saves with the revision it was opened with', async ({
	page
}) => {
	const server = await serve(page, [language('fr', 'Français'), language('de', 'Deutsch')]);
	await openLanguages(page);
	const french = card(page, 'fr');
	await french.getByTestId('language-edit').click();
	const form = french.getByTestId('language-edit-form');
	const name = form.getByRole('textbox');
	await name.fill('Français (FR)');

	// Another administrator renames French and changes its fallback language...
	Object.assign(server.languages[0], {
		name: 'Français de France',
		fallbackLocale: 'ja',
		revision: 'rev-other'
	});
	// ...and this one publishes German with the form still open: the list is read again, and it
	// now holds the other administrator's revision of French.
	await card(page, 'de').getByTestId('language-publish').click();
	await confirm(page, t('langPublish'));
	await expect(done(page)).toContainText(t('langPublished', { name: 'Deutsch' }));
	await expect(french.getByRole('heading', { name: 'Français de France' })).toBeVisible();
	await expect(name).toHaveValue('Français (FR)');

	// The form still means the French it was opened on: the save is refused, nothing is overwritten.
	await form.getByTestId('language-edit-save').click();
	await expect(failure(page)).toContainText(t('langConflict'));
	expect(server.writes.at(-1)).toContain('"revision":"rev-fr-0"');
	expect(server.languages[0]).toMatchObject({
		name: 'Français de France',
		fallbackLocale: 'ja',
		revision: 'rev-other'
	});
	await expect(name).toHaveValue('Français (FR)');

	// Told so, the administrator looks again and saves once more: that goes through.
	await form.getByRole('combobox').selectOption('ja');
	await form.getByTestId('language-edit-save').click();
	await expect(done(page)).toContainText(t('langUpdated', { name: 'Français (FR)' }));
	expect(server.writes.at(-1)).toContain('"revision":"rev-other"');
	expect(server.languages[0]).toMatchObject({ name: 'Français (FR)', fallbackLocale: 'ja' });
});

test('a translation saved elsewhere while the deletion is being confirmed stops it', async ({
	page
}) => {
	const server = await serve(
		page,
		[language('fr', 'Français')],
		[row('fr', PLAIN, 'Paramètres'), row('ja', PLAIN, '環境設定')]
	);
	await openLanguages(page);
	const french = card(page, 'fr');
	const refusedWith = async (texts: string[]): Promise<void> => {
		await confirm(page, t('langDelete'));
		await expect(failure(page)).toContainText(t('langDeleteConflict'));
		await expect(done(page)).toHaveCount(0);
		// Nothing went: the language is listed, with the texts it has now.
		await expect(french).toBeVisible();
		expect(server.languages.map((l) => l.code)).toEqual(['fr']);
		expect(server.rows.filter((r) => r.locale === 'fr').map((r) => r.text)).toEqual(texts);
		await expect(french.getByTestId('language-delete')).toBeFocused();
	};

	// One more translation, saved on another screen with the question still open.
	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmMessage', { count: 1 }));
	server.rows.push(row('fr', 'nav.dashboard', 'Tableau de bord'));
	await refusedWith(['Paramètres', 'Tableau de bord']);

	// A translation reworded: as many as the question says, and still not the ones it counted.
	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmMessage', { count: 2 }));
	server.rows = server.rows.map((r) =>
		r.text === 'Paramètres' ? row('fr', PLAIN, 'Réglages') : r
	);
	await refusedWith(['Réglages', 'Tableau de bord']);
	expect(server.writes).toEqual(['remove fr', 'remove fr']);

	// Asked again about what is there now, the deletion goes through.
	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmMessage', { count: 2 }));
	await confirm(page, t('langDelete'));
	await expect(done(page)).toContainText(t('langDeleted', { name: 'Français', count: 2 }));
	expect(server.rows.map((r) => r.locale)).toEqual(['ja']);
});

test('the texts went and came back while the question was open: the deletion is stopped, nothing goes', async ({
	page
}) => {
	const server = await serve(
		page,
		[language('fr', 'Français')],
		[row('fr', PLAIN, 'Paramètres'), row('ja', PLAIN, '環境設定')]
	);
	await openLanguages(page);
	const french = card(page, 'fr');
	// The language list answers (one text), then the text is taken away on another screen before
	// the rows are read: the question says there are none.
	const original = server.rows;
	server.beforeRows = () => {
		server.rows = original.filter((r) => r.locale !== 'fr');
	};
	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmNoTexts'));
	// The very same text is saved again with the question still open: the list is as it was seen
	// first, but not what the question was counted with.
	server.rows = original;
	await confirm(page, t('langDelete'));
	await expect(failure(page)).toContainText(t('langDeleteConflict'));
	await expect(done(page)).toHaveCount(0);
	await expect(french).toBeVisible();
	expect(server.writes).toEqual(['remove fr']);
	expect(server.languages.map((l) => l.code)).toEqual(['fr']);
	expect(server.rows.filter((r) => r.locale === 'fr').map((r) => r.text)).toEqual(['Paramètres']);
});

test('translations the CSV file does not hold are counted: in the export and before deleting', async ({
	page
}) => {
	const GONE = 'old.removedKey';
	const OWN = 'messageOverrides.cancel';
	const server = await serve(
		page,
		[language('fr', 'Français')],
		[
			row('fr', PLAIN, 'Paramètres'),
			unlisted('fr', GONE, 'Ancien texte'),
			unlisted('fr', OWN, 'Annuler'),
			unlisted('ja', GONE, '古い文言')
		]
	);
	await openLanguages(page);
	const french = card(page, 'fr');
	const notInCsv = t('langDeleteConfirmNotInCsv', { count: 2 });
	const changed = t('langDeleteConfirmChangedSinceExport');

	// Three texts go with the language; an export would hold one of them.
	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmMessage', { count: 3 }));
	await expect(dialog(page)).toContainText(notInCsv);
	await expect(dialog(page)).not.toContainText(changed);
	await confirm(page, t('cancel'));

	// The export says so too. The file is the lines that can be imported again.
	const [download] = await Promise.all([
		page.waitForEvent('download'),
		french.getByTestId('language-export').click()
	]);
	const file = readFileSync(await download.path(), 'utf8');
	expect(file).toContain(`fr,${PLAIN},`);
	expect(file).toContain('Paramètres');
	expect(file).not.toContain(GONE);
	expect(file).not.toContain('Ancien texte');
	expect(file).not.toContain(OWN);
	const exported = t('csvExported', { count: count(TRANSLATABLE) });
	const note = t('csvExportedNotIncluded', { count: 2 });
	await expect(done(page)).toContainText(exported);
	await expect(page.getByTestId('languages-done-note')).toHaveText(note);
	await expect(announcement(page)).toHaveText(`${exported} ${note}`);
	// Nothing to reload for: the note is not the hint.
	await expect(done(page).getByRole('button')).toHaveCount(0);

	// Deleting right after the export: the texts are the exported ones.
	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(notInCsv);
	await expect(dialog(page)).not.toContainText(changed);
	await confirm(page, t('cancel'));

	// A translation saved on another screen after the export: the question says so.
	server.rows.push(row('fr', 'nav.dashboard', 'Tableau de bord'));
	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmMessage', { count: 4 }));
	await expect(dialog(page)).toContainText(notInCsv);
	await expect(dialog(page)).toContainText(changed);
	await confirm(page, t('langDelete'));
	await expect(done(page)).toContainText(t('langDeleted', { name: 'Français', count: 4 }));
	expect(server.rows.map((r) => `${r.locale}/${r.key}`)).toEqual([`ja/${GONE}`]);
});

test('deleting says what goes with the language and offers the export first', async ({ page }) => {
	const server = await serve(
		page,
		[
			language('fr', 'Français', { published: true, fallbackLocale: 'ja' }),
			language('de', 'Deutsch')
		],
		[
			row('fr', PLAIN, 'Paramètres'),
			row('fr', 'nav.dashboard', 'Tableau de bord'),
			row('ja', PLAIN, '環境設定')
		],
		'fr'
	);
	await openLanguages(page);
	const french = card(page, 'fr');
	// The page is shown in French (the Japanese texts, where there is no translation): numbers are
	// formatted as French writes them, a language named inside a Japanese sentence is in Japanese.
	const japanese = '日本語';

	await french.getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmTitle', { name: 'Français' }));
	await expect(dialog(page)).toContainText(t('langDeleteConfirmMessage', { count: 2 }));
	await expect(dialog(page)).toContainText(t('langDeleteConfirmExport'));
	await expect(dialog(page)).toContainText(t('langDeleteConfirmPublished', { language: japanese }));
	// Every translation is one an export holds: nothing more to say.
	await expect(dialog(page)).not.toContainText(t('langDeleteConfirmNotInCsv', { count: 0 }));
	await confirm(page, t('cancel'));
	await expect(french.getByTestId('language-delete')).toBeFocused();
	expect(server.writes).toEqual([]);

	// The export right there: every key of the language, translated or not.
	const [download] = await Promise.all([
		page.waitForEvent('download'),
		french.getByTestId('language-export').click()
	]);
	expect(download.suggestedFilename()).toMatch(/^message-overrides-fr.*\.csv$/);
	const file = readFileSync(await download.path(), 'utf8');
	expect(file).toContain('locale,key,standard,text');
	expect(file).toContain(`fr,${PLAIN},${copy.ja[PLAIN]},Paramètres`);
	await expect(done(page)).toContainText(
		t('csvExported', { count: TRANSLATABLE.toLocaleString('fr') })
	);
	await expect(page.getByTestId('languages-done-note')).toHaveCount(0);
	await expect(french.getByTestId('language-export')).toBeFocused();

	await french.getByTestId('language-delete').click();
	await confirm(page, t('langDelete'));
	const deleted = t('langDeleted', { name: 'Français', count: 2 });
	// This very page is set to French: it says what a reload does.
	const inUse = t('langInUseNotice', { language: japanese });
	await expect(done(page)).toContainText(deleted);
	await expect(done(page)).toContainText(inUse);
	await expect(announcement(page)).toHaveText(`${deleted} ${inUse}`);
	await expect(french).toHaveCount(0);
	await expect(card(page, 'de')).toBeVisible();
	// The line and its button are gone: the focus goes to the list's heading.
	await expect(page.getByTestId('languages-heading')).toBeFocused();
	expect(server.rows.map((r) => r.locale)).toEqual(['ja']);
	expect(server.writes).toEqual(['remove fr']);

	// A language without texts that nobody can use: a short question, no export to offer.
	await card(page, 'de').getByTestId('language-delete').click();
	await expect(dialog(page)).toContainText(t('langDeleteConfirmNoTexts'));
	await expect(dialog(page)).not.toContainText(t('langDeleteConfirmExport'));
	await confirm(page, t('langDelete'));
	await expect(done(page)).toContainText(t('langDeleted', { name: 'Deutsch', count: 0 }));
	await expect(done(page)).not.toContainText(t('reflectHint'));
});

test('at 20 languages nothing more can be added, and a phone shows the screens without scrolling sideways', async ({
	page
}) => {
	const codes = Array.from({ length: 20 }, (_, i) => `a${String.fromCharCode(97 + i)}`);
	await serve(
		page,
		codes.map((code, i) =>
			language(code, i === 0 ? 'とても長い名前の言語'.repeat(6) : `Language ${code}`, {
				published: i % 2 === 0
			})
		)
	);
	await page.setViewportSize({ width: 390, height: 844 });
	await openLanguages(page);
	await expect(page.getByTestId('languages-heading')).toHaveText(
		t('langAddedHeading', { count: 20, max: 20 })
	);
	await expect(page.getByTestId('languages-limit')).toHaveText(t('langLimitReached', { max: 20 }));
	await expect(page.getByTestId('languages-add')).toBeDisabled();
	await expect(codeBox(page)).toBeDisabled();
	expect(await sideways(page)).toBeLessThanOrEqual(0);
	// With a form open as well.
	await card(page, 'aa').getByTestId('language-edit').click();
	await expect(card(page, 'aa').getByTestId('language-edit-form')).toBeVisible();
	expect(await sideways(page)).toBeLessThanOrEqual(0);

	// The edit screen on an added language, at the same width.
	await page.goto('/message-overrides?locale=ab');
	await expect(page.getByTestId('overrides-locale')).toHaveValue('ab');
	expect(await sideways(page)).toBeLessThanOrEqual(0);
});

test('a server without the feature: the screen says so, and the edit screen is as it was', async ({
	page
}) => {
	const server = await serve(page);
	server.supported = false;
	await page.goto('/message-overrides/languages');
	await expect(page.getByTestId('languages-load-error')).toContainText(t('langNotSupported'));
	await expect(page.getByTestId('languages-add-form')).toHaveCount(0);

	await page.getByTestId('languages-back').click();
	await expect(page.getByTestId('overrides-search')).toBeVisible();
	await expect(page.getByTestId('overrides-locale').locator('option')).toHaveText([
		'英語 (en)',
		'日本語 (ja)'
	]);
	await expect(page.getByTestId('overrides-manage-languages')).toHaveCount(0);
	await expect(page.getByTestId('overrides-languages-note')).toHaveCount(0);
});

test('a list that cannot be read is said, the standard languages stay, and a retry opens the wanted one', async ({
	page
}) => {
	const server = await serve(page, [language('fr', 'Français')]);
	server.broken = true;
	await page.goto('/message-overrides?locale=fr');
	const error = page.getByTestId('overrides-languages-error');
	await expect(error.getByRole('alert')).toContainText(t('trLanguagesError'));
	await expect(page.getByTestId('overrides-locale')).toHaveValue('ja');
	await expect(page.getByTestId('overrides-manage-languages')).toHaveCount(0);

	server.broken = false;
	await error.getByRole('button', { name: t('retry') }).click();
	await expect(page.getByTestId('overrides-locale')).toHaveValue('fr');
	await expect(error).toHaveCount(0);
	// The button that was pressed is gone: the focus is not lost with it.
	await expect(page.getByTestId('overrides-search')).toBeFocused();
});

test('the edit screen on an added language: translations beside the fallback text, and what is left', async ({
	page
}) => {
	const server = await serve(
		page,
		[
			language('fr', 'Français', { fallbackLocale: 'ja' }),
			language('de', 'Deutsch', { published: true })
		],
		[row('fr', 'nav.dashboard', 'Tableau de bord')]
	);
	await page.goto('/message-overrides');
	const picker = page.getByTestId('overrides-locale');
	await expect(page.getByTestId('overrides-search')).toBeVisible();
	// Both are offered, under the administrator's names; the one in preparation says so.
	await expect(picker.locator('option')).toHaveText([
		'英語 (en)',
		'日本語 (ja)',
		'Deutsch (de)',
		t('localeUnpublished', { name: 'Français (fr)' })
	]);
	// A standard language reads as before: no filter for what is not translated.
	await expect(picker).toHaveValue('ja');
	await expect(page.getByRole('radio')).toHaveCount(3);
	await expect(page.getByTestId('overrides-languages-note')).toHaveText(t('manageLanguages'));

	await picker.selectOption('fr');
	const note = page.getByTestId('overrides-languages-note');
	await expect(note).toContainText(t('trNoticeUnpublished'));
	await expect(note).toContainText(t('trNoticeFallback', { language: '日本語' }));
	await expect(
		page.getByRole('columnheader', { name: t('trColReference', { language: '日本語' }) })
	).toBeVisible();
	await expect(page.getByRole('radio')).toHaveCount(4);
	await expect(filter(page, 'trFilterTranslated', 1)).toBeVisible();
	await filter(page, 'trFilterUntranslated', TRANSLATABLE - 1).check({ force: true });

	// A key that is not translated: the Japanese text to read, an empty box, nothing to complain about yet.
	await page.getByTestId('overrides-search').fill(PLAIN);
	await page.getByRole('gridcell', { name: PLAIN, exact: true }).first().click();
	await expect(page.getByTestId('overrides-standard-text')).toHaveText(copy.ja[PLAIN]);
	const text = page.getByTestId('overrides-text');
	await expect(text).toHaveValue('');
	await expect(page.getByTestId('overrides-problem')).toHaveCount(0);
	await expect(page.getByTestId('overrides-save')).toBeDisabled();
	await expect(page.getByTestId('overrides-reset')).toHaveText(t('trDelete'));
	await expect(page.getByTestId('overrides-reset')).toBeDisabled();
	await expect(page.getByTestId('overrides-reset-locale')).toHaveText(t('trDeleteAll'));

	// A translation that reads the same as the text beside it is a translation too.
	await text.fill(copy.ja[PLAIN]);
	await page.getByTestId('overrides-save').click();
	await expect(page.getByTestId('overrides-done')).toContainText(t('saved'));
	expect(server.saves).toEqual([[{ locale: 'fr', key: PLAIN, text: copy.ja[PLAIN] }]]);
	// It is no longer "not translated": the filter lets it go.
	await expect(page.getByTestId('overrides-shown-count')).toHaveText(t('noRows'));
	await expect(filter(page, 'trFilterUntranslated', TRANSLATABLE - 2)).toBeChecked();

	// Emptied again, the reason speaks of a translation.
	await filter(page, 'trFilterTranslated', 2).check({ force: true });
	await page.getByRole('gridcell', { name: PLAIN, exact: true }).first().click();
	await text.fill('');
	await expect(page.getByTestId('overrides-problem')).toHaveText([t('trProblemEmptyText')]);
	await text.fill(copy.ja[PLAIN]);

	// Deleting it asks in the words of a translation.
	await page.getByTestId('overrides-reset').click();
	await expect(dialog(page)).toContainText(
		t('trDeleteConfirmMessage', { key: PLAIN, language: '日本語' })
	);
	await confirm(page, t('trDelete'));
	await expect(page.getByTestId('overrides-done')).toContainText(t('trDeleted'));

	// Back on a standard language, the filter that only an added one has is gone.
	await filter(page, 'trFilterUntranslated', TRANSLATABLE - 1).check({ force: true });
	await picker.selectOption('ja');
	await expect(page.getByRole('radio')).toHaveCount(3);
	await expect(page.getByRole('radio').first()).toBeChecked();

	// The way to the languages screen, and back onto a language from there.
	await page.getByTestId('overrides-manage-languages').click();
	await expect(page.getByTestId('languages-heading')).toBeVisible();
	await card(page, 'de').getByTestId('language-texts').click();
	await expect(picker).toHaveValue('de');
	await expect(page.getByTestId('overrides-languages-note')).toContainText(t('trNoticePublished'));
});
