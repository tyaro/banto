/**
 * The CSV file of the message-overrides edit screen (Issue #1266, ADR-0044 decision 8): writing
 * the lines on the screen to a file, and importing a file after a confirmation.
 *
 * The server is the same kind of stand-in as in message-overrides-edit.spec.ts (the preview has
 * none): it keeps the stored rows and does not check what it is sent, so the screen has to refuse
 * a bad file itself, before the request.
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
const OTHER_FINGERPRINT = FINGERPRINT.replace(/^./, (c) => (c === '0' ? '1' : '0'));
const t = (locale: Locale, name: string, values: Record<string, string | number> = {}): string =>
	copy[locale][`messageOverrides.${name}`].replace(/\{(\w+)\}/g, (_, key: string) =>
		String(values[key])
	);
/** The keys the screen lists: every text but the screen's own. */
const KEYS = Object.keys(copy.en).filter(
	(key) =>
		!key.startsWith('$') && !key.startsWith('messageOverrides.') && typeof copy.en[key] === 'string'
);
const count = (locale: Locale, n: number): string => n.toLocaleString(locale);

/** A text without placeholders, and one with exactly one placeholder. */
const PLAIN = 'nav.settings';
const OTHER = 'nav.dashboard';
const WITH_PLACEHOLDER = KEYS.find((key) => /^[^{}]*\{count\}[^{}]*$/.test(copy.en[key]))!;

interface Row {
	locale: string;
	key: string;
	text: string;
	sourceText: string;
	standardText: string | null;
	status: 'active';
	updatedAt: string;
	updatedBy: string;
	revision: string;
}
type Entry = { locale: string; key: string; text: string };

const row = (locale: Locale, key: string, text: string): Row => ({
	locale,
	key,
	text,
	sourceText: copy[locale][key] ?? '',
	standardText: copy[locale][key] ?? null,
	status: 'active',
	updatedAt: '2026-12-16 00:00:00',
	updatedBy: 'Admin',
	revision: `rev:${text}`
});

interface Server {
	rows: Row[];
	fingerprint: string;
	/** Set to make the next saves fail as the server's own check would. */
	refuse: { field: string; message: string } | null;
	saves: Entry[][];
}

/** Makes the page a LAN browser of a server that stores `rows`, signed in as an administrator. */
async function serve(page: Page, locale: Locale, rows: Row[] = []): Promise<Server> {
	const server: Server = { rows, fingerprint: FINGERPRINT, refuse: null, saves: [] };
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
			return route.fulfill({ json: { fingerprint: server.fingerprint, overrides: {} } });
		}
		if (path === '/api/message-overrides/rows' && method === 'GET') {
			return route.fulfill({ json: { fingerprint: server.fingerprint, rows: server.rows } });
		}
		if (path === '/api/message-overrides' && method === 'PUT') {
			const { entries, fingerprint, replaces } = request.postDataJSON() as {
				entries: Entry[];
				fingerprint?: string;
				replaces?: (string | null)[];
			};
			if (fingerprint !== server.fingerprint) {
				return route.fulfill({ status: 409, json: { kind: 'conflict', message: '版が違います' } });
			}
			const stored = entries.map(
				(e) => server.rows.find((r) => r.locale === e.locale && r.key === e.key)?.revision ?? null
			);
			if (JSON.stringify(replaces) !== JSON.stringify(stored)) {
				return route.fulfill({ status: 409, json: { kind: 'conflict', message: '変わりました' } });
			}
			server.saves.push(entries);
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

const search = (page: Page) => page.getByTestId('overrides-search');
/**
 * What a screen reader hears: a region that is in the page from the start (one that
 * appears with its text already in it is not read by NVDA).
 */
const announcement = (page: Page) => page.getByTestId('overrides-announcement');
const exportButton = (page: Page) => page.getByTestId('overrides-csv-export');
const panel = (page: Page) => page.getByTestId('overrides-csv-panel');
const panelSave = (page: Page) => page.getByTestId('overrides-csv-save');
const errors = (page: Page) => page.getByTestId('overrides-csv-error');
const changes = (page: Page) => page.getByTestId('overrides-csv-change');
const dialog = (page: Page) => page.getByRole('alertdialog');

async function openScreen(page: Page): Promise<void> {
	await page.goto('/message-overrides');
	await expect(search(page)).toBeVisible();
}

const HEADER = 'locale,key,standard,text';
const csvFile = (...lines: string[]): Buffer => Buffer.from(`\uFEFF${lines.join('\r\n')}\r\n`);

/** Chooses `content` as the file to import (the input the "Import from CSV" button opens). */
async function chooseFile(page: Page, content: Buffer, name = 'texts.csv'): Promise<void> {
	await page
		.getByTestId('overrides-csv-input')
		.setInputFiles({ name, mimeType: 'text/csv', buffer: content });
}

/** Presses the export button and gives the bytes of the file the browser saves. */
async function exportFile(page: Page): Promise<{ name: string; bytes: Buffer }> {
	const [download] = await Promise.all([page.waitForEvent('download'), exportButton(page).click()]);
	return { name: download.suggestedFilename(), bytes: readFileSync(await download.path()) };
}

/** No element of the page (outside the list, which scrolls on its own) reaches past the window. */
async function strayWidths(page: Page) {
	return page.evaluate(() => {
		const limit = document.documentElement.clientWidth;
		const stray: string[] = [];
		for (const el of document.querySelectorAll('main *')) {
			if (el.closest('.grid-wrap') && !el.classList.contains('grid-wrap')) continue;
			const r = el.getBoundingClientRect();
			if (r.width > 0 && r.right > limit + 1) {
				stray.push(`${el.tagName.toLowerCase()}.${el.className} ${Math.round(r.right)}`);
			}
		}
		return { scroll: document.documentElement.scrollWidth, client: limit, stray };
	});
}

test('the export writes the lines on the screen: a BOM, the fixed header, and every text as it is', async ({
	page
}) => {
	const risky = '=環境, "設定"\n2 行目 ';
	await serve(page, 'ja', [row('ja', PLAIN, risky), row('en', PLAIN, 'Preferences')]);
	await openScreen(page);

	// Everything of the language on the screen.
	await expect(exportButton(page)).toHaveText(
		t('ja', 'csvExport', { count: count('ja', KEYS.length) })
	);
	const all = await exportFile(page);
	expect(all.name).toMatch(/^message-overrides-ja-\d{8}-\d{4}\.csv$/);
	expect([...all.bytes.subarray(0, 3)]).toEqual([0xef, 0xbb, 0xbf]);
	const text = all.bytes.toString('utf8');
	expect(text.startsWith(`\uFEFF${HEADER}\r\n`)).toBe(true);
	// The formula start gets a quote mark, the quotes are doubled, the line break and the space stay.
	expect(text).toContain(`\r\nja,${PLAIN},${copy.ja[PLAIN]},"'=環境, ""設定""\n2 行目 "\r\n`);
	// A key without an override: an empty text.
	expect(text).toContain(`\r\nja,${OTHER},${copy.ja[OTHER]},\r\n`);
	// The other language's override is not in this file.
	expect(text).not.toContain('Preferences');
	await expect(page.getByTestId('overrides-csv-exported')).toHaveText(
		t('ja', 'csvExported', { count: count('ja', KEYS.length) })
	);
	await expect(announcement(page)).toHaveText(
		t('ja', 'csvExported', { count: count('ja', KEYS.length) })
	);
	await expect(exportButton(page)).toBeFocused();

	// The filter and the search narrow the file as they narrow the list.
	await page
		.getByRole('radio', { name: t('ja', 'filterChanged', { count: 1 }) })
		.check({ force: true });
	await expect(exportButton(page)).toHaveText(t('ja', 'csvExport', { count: 1 }));
	const changed = await exportFile(page);
	expect(changed.bytes.toString('utf8')).toBe(
		`\uFEFF${HEADER}\r\nja,${PLAIN},${copy.ja[PLAIN]},"'=環境, ""設定""\n2 行目 "\r\n`
	);

	// Read back as it is, the file changes nothing - the risky text included.
	await chooseFile(page, all.bytes);
	await expect(page.getByTestId('overrides-csv-nothing')).toBeVisible();
	await expect(page.getByTestId('overrides-csv-summary')).toContainText(
		t('ja', 'csvSummaryUnchanged', { count: count('ja', KEYS.length) })
	);
	await expect(errors(page)).toHaveCount(0);
	await expect(panelSave(page)).toHaveCount(0);
});

test('export, change a part in the file, import, confirm and save', async ({ page }) => {
	const server = await serve(page, 'ja', [row('ja', OTHER, 'トップ')]);
	await openScreen(page);
	const { bytes } = await exportFile(page);

	// What a spreadsheet would write back: one text filled in (with a comma, quotes and a CRLF
	// inside the cell), one override rewritten, the rest untouched.
	const plainLine = `ja,${PLAIN},${copy.ja[PLAIN]},\r\n`;
	const otherLine = `ja,${OTHER},${copy.ja[OTHER]},トップ\r\n`;
	const original = bytes.toString('utf8');
	expect(original).toContain(plainLine);
	expect(original).toContain(otherLine);
	const edited = original
		.replace(plainLine, `ja,${PLAIN},${copy.ja[PLAIN]},"新しい, ""設定""\r\n二行目"\r\n`)
		.replace(otherLine, `ja,${OTHER},${copy.ja[OTHER]},はじめの画面\r\n`);

	// The button opens the file dialog; the confirmation comes before any save.
	const [chooser] = await Promise.all([
		page.waitForEvent('filechooser'),
		page.getByTestId('overrides-csv-import').click()
	]);
	await chooser.setFiles({ name: '文言.csv', mimeType: 'text/csv', buffer: Buffer.from(edited) });
	await expect(panel(page)).toBeVisible();
	await expect(page.getByRole('heading', { name: t('ja', 'csvHeading') })).toBeFocused();
	await expect(page.getByTestId('overrides-csv-file')).toHaveText(
		t('ja', 'csvFile', { name: '文言.csv' })
	);
	expect(server.saves).toEqual([]);

	const summary = page.getByTestId('overrides-csv-summary');
	await expect(summary).toContainText(t('ja', 'csvSummaryNew', { count: 1 }));
	await expect(summary).toContainText(t('ja', 'csvSummaryRewrite', { count: 1 }));
	await expect(summary).toContainText(
		t('ja', 'csvSummaryUnchanged', { count: count('ja', KEYS.length - 2) })
	);
	await expect(summary).toContainText(t('ja', 'csvSummaryErrors', { count: 0 }));
	await expect(changes(page)).toHaveCount(2);
	// What is there now, and what it becomes.
	const first = changes(page).filter({ hasText: PLAIN });
	await expect(first).toContainText(t('ja', 'csvKindNew'));
	await expect(first.locator('dd').nth(0)).toHaveText(copy.ja[PLAIN]);
	await expect(first.locator('dd').nth(1)).toHaveText('新しい, "設定"\n二行目');
	const second = changes(page).filter({ hasText: OTHER });
	await expect(second).toContainText(t('ja', 'csvKindRewrite'));
	await expect(second.locator('dd').nth(0)).toHaveText('トップ');
	await expect(second.locator('dd').nth(1)).toHaveText('はじめの画面');

	await expect(panelSave(page)).toHaveText(t('ja', 'csvSave', { count: 2 }));
	await panelSave(page).click();
	const done = page.getByTestId('overrides-done');
	await expect(done).toContainText(t('ja', 'csvSaved', { count: 2 }));
	await expect(done).toContainText(t('ja', 'reflectHint'));
	await expect(done.getByRole('button', { name: t('ja', 'reloadPage') })).toBeVisible();
	await expect(panel(page)).toHaveCount(0);
	await expect(announcement(page)).toContainText(t('ja', 'csvSaved', { count: 2 }));
	await expect(page.getByTestId('overrides-csv-import')).toBeFocused();
	// One save, only the changed texts, in the file's order, with the line break as the app stores it.
	const sent = [
		{ locale: 'ja', key: OTHER, text: 'はじめの画面' },
		{ locale: 'ja', key: PLAIN, text: '新しい, "設定"\n二行目' }
	].sort((a, b) => KEYS.indexOf(a.key) - KEYS.indexOf(b.key));
	expect(server.saves).toEqual([sent]);
	// The list is read again.
	await expect(
		page.getByRole('radio', { name: t('ja', 'filterChanged', { count: 2 }) })
	).toBeVisible();
	await search(page).fill('はじめの画面');
	await expect(page.getByRole('gridcell', { name: 'はじめの画面', exact: true })).toBeVisible();
});

for (const locale of ['ja', 'en'] as const) {
	test(`a file with an error cannot be saved, and the reasons are in the display language (${locale})`, async ({
		page
	}) => {
		const server = await serve(page, locale, [
			row(locale, OTHER, locale === 'ja' ? 'トップ' : 'Start')
		]);
		await openScreen(page);
		const good = locale === 'ja' ? '環境設定' : 'Preferences';
		await chooseFile(
			page,
			csvFile(
				HEADER,
				`${locale},${PLAIN},${copy[locale][PLAIN]},${good}`,
				`${locale},no.such.key,,x`,
				`${locale},${WITH_PLACEHOLDER},,${locale === 'ja' ? '件数なし' : 'no number'}`,
				`${locale},${OTHER},,`,
				`${locale},${PLAIN},,${good}`,
				`${locale},nav.users,,one, two`
			)
		);
		await expect(panel(page)).toBeVisible();
		await expect(page.getByTestId('overrides-csv-errors')).toContainText(t(locale, 'csvHasErrors'));
		await expect(errors(page)).toHaveText([
			t(locale, 'csvErrorLine', {
				line: 3,
				locale,
				key: 'no.such.key',
				reason: t(locale, 'problemUnknownKey')
			}),
			t(locale, 'csvErrorLine', {
				line: 4,
				locale,
				key: WITH_PLACEHOLDER,
				reason: t(locale, 'problemPlaceholderMissing', { names: '{count}' })
			}),
			t(locale, 'csvErrorLine', {
				line: 6,
				locale,
				key: PLAIN,
				reason: t(locale, 'problemDuplicate')
			}),
			t(locale, 'csvErrorLine', {
				line: 7,
				locale,
				key: 'nav.users',
				reason: t(locale, 'csvProblemColumnCount', { expected: 4, found: 5 })
			})
		]);
		const summary = page.getByTestId('overrides-csv-summary');
		await expect(summary).toContainText(t(locale, 'csvSummaryNew', { count: 1 }));
		await expect(summary).toContainText(t(locale, 'csvSummaryErrors', { count: 4 }));
		// The good line is shown, but nothing of the file can be saved.
		await expect(changes(page)).toHaveCount(1);
		await expect(panelSave(page)).toBeDisabled();
		await expect(page.getByTestId('overrides-csv-kept')).toHaveText(
			t(locale, 'csvKeptOverrides', { count: 1 })
		);

		const shots = process.env.BANTO_CSV_SHOTS;
		if (shots) await page.screenshot({ path: `${shots}/csv-${locale}.png`, fullPage: true });

		const main = page.locator('main');
		if (locale === 'en') {
			expect(await main.innerText()).not.toMatch(/[぀-ヿ㐀-鿿]/);
		} else {
			// Keys, language codes and the file's own texts are not the screen's words.
			const words = await main.evaluate((el) => {
				const clone = el.cloneNode(true) as HTMLElement;
				for (const part of clone.querySelectorAll('.key, dd.text, [data-testid$="-file"]')) {
					part.remove();
				}
				return clone.innerText.match(/[A-Za-z]{2,}/g) ?? [];
			});
			// The file format, the name of the column an empty cell is in, the language code and
			// the keys the error lines name.
			const keyWords = ['no', 'such', 'key', ...WITH_PLACEHOLDER.split(/[^A-Za-z]+/), 'count'];
			const allowed = new Set(['CSV', 'text', 'ja', 'nav', 'settings', 'users', ...keyWords]);
			expect(words.filter((word) => !allowed.has(word))).toEqual([]);
		}

		await page.getByTestId('overrides-csv-close').click();
		await expect(panel(page)).toHaveCount(0);
		await expect(page.getByTestId('overrides-csv-import')).toBeFocused();
		expect(server.saves).toEqual([]);
	});
}

test('an empty text does not remove an override', async ({ page }) => {
	const server = await serve(page, 'ja', [row('ja', PLAIN, '環境設定')]);
	await openScreen(page);
	await chooseFile(
		page,
		csvFile(
			HEADER,
			`ja,${PLAIN},${copy.ja[PLAIN]},`,
			`ja,${OTHER},昔の標準,トップ`,
			`ja,${WITH_PLACEHOLDER},,`
		)
	);
	await expect(page.getByTestId('overrides-csv-kept')).toHaveText(
		t('ja', 'csvKeptOverrides', { count: 1 })
	);
	// The standard column is not read; a stale one is only pointed out.
	await expect(page.getByTestId('overrides-csv-standard-changed')).toHaveText(
		t('ja', 'csvStandardChanged', { count: 1 })
	);
	await expect(page.getByTestId('overrides-csv-summary')).toContainText(
		t('ja', 'csvSummaryUnchanged', { count: 2 })
	);
	await panelSave(page).click();
	await expect(page.getByTestId('overrides-done')).toContainText(t('ja', 'csvSaved', { count: 1 }));
	expect(server.saves).toEqual([[{ locale: 'ja', key: OTHER, text: 'トップ' }]]);
	expect(server.rows.find((r) => r.key === PLAIN)?.text).toBe('環境設定');

	// A file with nothing but empty texts has nothing to save.
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,`));
	await expect(page.getByTestId('overrides-csv-nothing')).toBeVisible();
	await expect(panelSave(page)).toHaveCount(0);
	await page.getByTestId('overrides-csv-close').click();
	expect(server.saves).toHaveLength(1);
});

test('a focus moved elsewhere while the import is being saved stays there', async ({ page }) => {
	await serve(page, 'ja');
	let release: () => void = () => {};
	const held = new Promise<void>((done) => (release = done));
	await page.route('**/api/message-overrides', async (route) => {
		if (route.request().method() === 'PUT') await held;
		return route.fallback();
	});
	await openScreen(page);
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,環境設定`));
	await panelSave(page).click();
	await expect(panelSave(page)).toBeDisabled();
	const link = page
		.getByRole('navigation')
		.first()
		.getByRole('link', { name: copy.ja[PLAIN], exact: true });
	await link.focus();
	release();
	await expect(announcement(page)).toContainText(t('ja', 'csvSaved', { count: 1 }));
	await expect(panel(page)).toHaveCount(0);
	await expect(link).toBeFocused();
});

test('a file that is not UTF-8 (Shift_JIS) is refused, not imported as broken characters', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	// `ja,nav.settings,,環境設定` as Excel's plain "CSV" writes it on a Japanese Windows.
	const shiftJis = Buffer.concat([
		Buffer.from(`${HEADER}\r\nja,${PLAIN},,`),
		Buffer.from([0x8a, 0xc2, 0x8b, 0xab, 0x90, 0xdd, 0x92, 0xe8, 0x0d, 0x0a])
	]);
	await chooseFile(page, shiftJis);
	await expect(page.getByTestId('overrides-csv-stop')).toHaveText(t('ja', 'csvStopNotUtf8'));
	await expect(changes(page)).toHaveCount(0);
	await expect(panelSave(page)).toHaveCount(0);

	// Other files that cannot be read say why, too.
	await page.getByTestId('overrides-csv-close').click();
	await chooseFile(page, csvFile('言語,キー,標準,文言', `ja,${PLAIN},,x`));
	await expect(page.getByTestId('overrides-csv-stop')).toHaveText(
		t('ja', 'csvStopMissingColumns', { columns: 'locale, key, text' })
	);
	await page.getByTestId('overrides-csv-close').click();
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,ok`, `ja,${OTHER},,"閉じない`));
	await expect(page.getByTestId('overrides-csv-stop')).toHaveText(
		t('ja', 'csvStopUnclosedQuote', { line: 3 })
	);
	expect(server.saves).toEqual([]);
});

test('the file brings its own language, and a column the import does not know is named', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	await chooseFile(page, csvFile('memo,text,key,locale', `later,Preferences,${PLAIN},en`));
	await expect(page.getByTestId('overrides-csv-ignored')).toHaveText(
		t('ja', 'csvIgnoredColumns', { columns: 'memo' })
	);
	await panelSave(page).click();
	await expect(page.getByTestId('overrides-done')).toBeVisible();
	expect(server.saves).toEqual([[{ locale: 'en', key: PLAIN, text: 'Preferences' }]]);
});

test('the confirmation stays open with the reason when the server refuses, and nothing is saved from a screen of another version', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	server.refuse = { field: `ja/${PLAIN}`, message: 'サーバーの理由' };
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,環境設定`));
	await panelSave(page).click();
	const failure = page.getByTestId('overrides-csv-failure');
	await expect(failure).toContainText(t('ja', 'saveRefused'));
	await expect(failure).toContainText(`ja/${PLAIN}: サーバーの理由`);
	await expect(panel(page)).toBeVisible();
	await expect(page.getByTestId('overrides-done')).toHaveCount(0);
	expect(server.saves).toHaveLength(1);

	// A server built from other keys: the screen says so, and the file cannot be saved.
	server.fingerprint = OTHER_FINGERPRINT;
	await page.reload();
	await expect(page.getByTestId('overrides-version-mismatch')).toBeVisible();
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,環境設定`));
	await expect(changes(page)).toHaveCount(1);
	await expect(panelSave(page)).toBeDisabled();
	expect(server.saves).toHaveLength(1);
});

test('a server updated while the confirmation is open refuses the import', async ({ page }) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,環境設定`));
	await expect(panelSave(page)).toBeEnabled();
	server.fingerprint = OTHER_FINGERPRINT;
	await panelSave(page).click();
	await expect(page.getByTestId('overrides-version-mismatch')).toBeVisible();
	await expect(panel(page)).toBeVisible();
	await expect(panelSave(page)).toBeDisabled();
	expect(server.saves).toEqual([]);
	expect(server.rows).toEqual([]);
});

test('a text changed elsewhere while the confirmation is open: nothing is saved, and the confirmation shows it', async ({
	page
}) => {
	const server = await serve(page, 'ja', [row('ja', PLAIN, '見せた文言')]);
	await openScreen(page);
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,環境設定`, `ja,${OTHER},,トップ`));
	await expect(changes(page).first()).toContainText('見せた文言');

	// Another administrator saves one of the two texts.
	server.rows = [row('ja', PLAIN, '別の人の文言')];
	await panelSave(page).click();
	await expect(page.getByTestId('overrides-csv-failure')).toContainText(t('ja', 'csvTextsChanged'));
	await expect(changes(page).first()).toContainText('別の人の文言');
	await expect(page.getByTestId('overrides-version-mismatch')).toHaveCount(0);
	expect(server.saves).toEqual([]);
	expect(server.rows.map((r) => r.text)).toEqual(['別の人の文言']);

	// Looked at again, it can be saved.
	await panelSave(page).click();
	await expect(panel(page)).toHaveCount(0);
	expect(server.rows.map((r) => r.text)).toEqual(['環境設定', 'トップ']);
});

test('the same text saved elsewhere: nothing is left to save, and the focus goes to the heading of the confirmation', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,環境設定`));
	await expect(changes(page)).toHaveCount(1);
	server.rows = [row('ja', PLAIN, '環境設定')];
	await panelSave(page).click();
	await expect(page.getByTestId('overrides-csv-failure')).toContainText(t('ja', 'csvTextsChanged'));
	// The save button is gone with the last change, and the list is not on the screen.
	await expect(page.getByTestId('overrides-csv-nothing')).toBeVisible();
	await expect(panelSave(page)).toHaveCount(0);
	await expect(page.getByRole('heading', { name: t('ja', 'csvHeading') })).toBeFocused();
});

test('while a slow file is being read, another one cannot be chosen', async ({ page }) => {
	await serve(page, 'ja');
	await page.addInitScript(() => {
		const read = File.prototype.arrayBuffer;
		File.prototype.arrayBuffer = async function () {
			if (this.name === 'slow.csv') {
				await new Promise<void>((resolve) =>
					addEventListener('e2e-release', () => resolve(), { once: true })
				);
			}
			return read.call(this);
		};
	});
	await openScreen(page);
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,遅い`), 'slow.csv');
	await expect(page.getByTestId('overrides-csv-import')).toBeDisabled();
	await chooseFile(page, csvFile(HEADER, `ja,${PLAIN},,速い`), 'fast.csv');
	await expect(panel(page)).toHaveCount(0);
	await page.evaluate(() => dispatchEvent(new Event('e2e-release')));
	await expect(page.getByTestId('overrides-csv-file')).toContainText('slow.csv');
	await expect(changes(page)).toContainText('遅い');
	await page.getByTestId('overrides-csv-close').click();
	await expect(page.getByTestId('overrides-csv-import')).toBeEnabled();
});

test('an unsaved text in the editor is asked about before the confirmation opens', async ({
	page
}) => {
	await serve(page, 'ja');
	await openScreen(page);
	await search(page).fill(PLAIN);
	await page.getByRole('gridcell', { name: PLAIN, exact: true }).first().click();
	await page.getByTestId('overrides-text').fill('書きかけ');
	const file = csvFile(HEADER, `ja,${OTHER},,トップ`);

	await chooseFile(page, file);
	await expect(dialog(page)).toContainText(t('ja', 'discardConfirmMessage'));
	await dialog(page)
		.getByRole('button', { name: t('ja', 'cancel') })
		.click();
	await expect(panel(page)).toHaveCount(0);
	await expect(page.getByTestId('overrides-text')).toHaveValue('書きかけ');

	await chooseFile(page, file);
	await dialog(page)
		.getByRole('button', { name: t('ja', 'discardConfirmOk') })
		.click();
	await expect(panel(page)).toBeVisible();
	await page.getByTestId('overrides-csv-close').click();
	await expect(page.getByTestId('overrides-text')).toHaveValue(copy.ja[PLAIN]);
});

test('a long list of changes and errors shows its start, and the rest on demand', async ({
	page
}) => {
	await serve(page, 'ja');
	await openScreen(page);
	const good = KEYS.filter((key) => !/[{}]/.test(copy.en[key])).slice(0, 60);
	await chooseFile(
		page,
		csvFile(
			HEADER,
			...good.map((key) => `ja,${key},,変更`),
			...Array.from({ length: 55 }, (_, i) => `ja,no.such.${i},,x`)
		)
	);
	await expect(changes(page)).toHaveCount(50);
	await expect(page.getByTestId('overrides-csv-changes-more')).toHaveText(
		t('ja', 'csvMore', { count: 10 })
	);
	await expect(errors(page)).toHaveCount(50);
	await expect(page.getByTestId('overrides-csv-errors-more')).toHaveText(
		t('ja', 'csvMore', { count: 5 })
	);

	await page.getByTestId('overrides-csv-errors-show').click();
	await expect(errors(page)).toHaveCount(55);
	await expect(errors(page).nth(50)).toBeFocused();
	await expect(page.getByTestId('overrides-csv-errors-more')).toHaveCount(0);
	await page.getByTestId('overrides-csv-changes-show').click();
	await expect(changes(page)).toHaveCount(60);
});

test('every change can be looked at before the save: the last of 51, and of more than one part', async ({
	page
}) => {
	const server = await serve(page, 'ja');
	await openScreen(page);
	const good = KEYS.filter((key) => !/[{}]/.test(copy.en[key])).slice(0, 260);
	const file = (n: number) =>
		csvFile(
			HEADER,
			...good.slice(0, n).map((key, i) => `ja,${key},,${i === n - 1 ? 123 : '変更'}`)
		);

	await chooseFile(page, file(51));
	await expect(changes(page)).toHaveCount(50);
	await expect(panel(page)).not.toContainText('123');
	await page.getByTestId('overrides-csv-changes-show').click();
	await expect(changes(page)).toHaveCount(51);
	await expect(changes(page).last()).toContainText(good[50]);
	await expect(changes(page).last()).toContainText(copy.ja[good[50]]);
	await expect(changes(page).last()).toContainText('123');
	await expect(changes(page).last()).toBeFocused();
	await page.getByTestId('overrides-csv-close').click();

	await chooseFile(page, file(260));
	await expect(changes(page)).toHaveCount(50);
	await page.getByTestId('overrides-csv-changes-show').click();
	await expect(changes(page)).toHaveCount(250);
	await expect(page.getByTestId('overrides-csv-changes-more')).toHaveText(
		t('ja', 'csvMore', { count: 10 })
	);
	await page.getByTestId('overrides-csv-changes-show').click();
	await expect(changes(page)).toHaveCount(260);
	await expect(page.getByTestId('overrides-csv-changes-more')).toHaveCount(0);
	expect(server.saves).toEqual([]);
});

for (const locale of ['ja', 'en'] as const) {
	test(`the confirmation does not scroll sideways at 320px and 200% text (${locale})`, async ({
		page
	}) => {
		await serve(page, locale, [row(locale, OTHER, 'y'.repeat(300))]);
		await page.setViewportSize({ width: 320, height: 800 });
		await openScreen(page);
		await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
		// The two buttons of the toolbar fit as well.
		await expect(exportButton(page)).toBeVisible();
		expect((await strayWidths(page)).stray).toEqual([]);

		await chooseFile(
			page,
			csvFile(
				HEADER,
				`${locale},${PLAIN},stale,${'x'.repeat(300)}`,
				`${locale},${OTHER},,`,
				`${locale},${'no.such.key.'.repeat(12)},,x`,
				`${locale},${WITH_PLACEHOLDER},,{count}{other}{more}`
			),
			`${'a-very-long-file-name-'.repeat(6)}.csv`
		);
		await expect(changes(page)).toHaveCount(1);
		await expect(errors(page)).toHaveCount(2);
		await expect(page.getByTestId('overrides-csv-kept')).toBeVisible();
		await expect(page.getByTestId('overrides-csv-standard-changed')).toBeVisible();
		const widths = await strayWidths(page);
		expect(widths.stray).toEqual([]);
		expect(widths.scroll).toBeLessThanOrEqual(widths.client);

		// A file that cannot be read: the longest of those sentences.
		await page.getByTestId('overrides-csv-close').click();
		await chooseFile(page, Buffer.from([0x83, 0x67, 0x83]));
		await expect(page.getByTestId('overrides-csv-stop')).toHaveText(t(locale, 'csvStopNotUtf8'));
		expect((await strayWidths(page)).stray).toEqual([]);
	});
}
