import { describe, expect, it } from 'vitest';
import { parseCsv } from '@banto/grid-svelte';
import { MAX_OVERRIDES_PER_SAVE } from './messageOverridesCheck';
import {
	MAX_CSV_FILE_BYTES,
	MAX_SAVE_BYTES,
	canSaveImport,
	decodeCsvFile,
	guardCell,
	overridesToCsv,
	parseCsvStrict,
	planCsvImport,
	planCsvImportFile,
	saveBytes,
	unguardCell,
	type CsvExportRow,
	type CsvImportPlan
} from './messageOverridesCsv';
import {
	buildEditorRows,
	buildStandardCatalog,
	countEditorRows,
	withAddedLanguages,
	type MessageOverrideRow
} from './messageOverridesRows';

const catalog = buildStandardCatalog('en', {
	en: {
		'nav.home': 'Home',
		'nav.count': '{count} rows',
		'help.lines': 'First line\nSecond line',
		'messageOverrides.nav': 'Screen texts'
	},
	ja: { 'nav.home': 'ホーム', 'nav.count': '{count} 件', 'help.lines': '1 行目\n2 行目' }
});

const stored = (locale: string, key: string, text: string): MessageOverrideRow => ({
	locale,
	key,
	text,
	sourceText: '',
	standardText: null,
	status: 'active',
	updatedAt: '2026-12-16 00:00:00',
	updatedBy: 'Admin',
	revision: `rev:${text}`
});

const utf8 = (text: string): Uint8Array => new TextEncoder().encode(text);
const csv = (...lines: string[]): string => lines.join('\r\n');
const HEADER = 'locale,key,standard,text';

function plan(text: string, rows: MessageOverrideRow[] = []): CsvImportPlan {
	const result = planCsvImport(text, catalog, rows);
	if (result.plan === null) throw new Error(`stopped: ${JSON.stringify(result.stop)}`);
	return result.plan;
}
const stopOf = (text: string) => planCsvImport(text, catalog, []).stop;

describe('overridesToCsv', () => {
	it('writes a BOM, the fixed header, and an empty text where there is no override', () => {
		const file = overridesToCsv([
			{ locale: 'ja', key: 'nav.home', referenceText: 'ホーム', override: null },
			{ locale: 'ja', key: 'nav.count', referenceText: '{count} 件', override: '全 {count} 件' }
		]);
		expect(file).toBe(
			'\uFEFFlocale,key,standard,text\r\nja,nav.home,ホーム,\r\nja,nav.count,{count} 件,全 {count} 件\r\n'
		);
	});

	it('puts a quote mark before a cell a spreadsheet would run', () => {
		const file = overridesToCsv([
			{ locale: 'ja', key: 'nav.home', referenceText: '=1+1', override: '@home' }
		]);
		expect(parseCsv(file)[1]).toEqual(['ja', 'nav.home', "'=1+1", "'@home"]);
	});
});

describe('guardCell / unguardCell', () => {
	const texts = [
		'plain',
		'=SUM(A1)',
		'+1',
		'-1',
		'@you',
		'＝全角',
		'\tstarts with a tab',
		'\nstarts with a line break',
		"'quoted'",
		"'=already has a quote mark",
		"''=two",
		"'90s",
		"'",
		''
	];
	it.each(texts)('gives %j back', (text) => {
		expect(unguardCell(guardCell(text))).toBe(text);
	});

	it('leaves a quote mark alone when no formula character follows', () => {
		expect(guardCell("'90s")).toBe("'90s");
		expect(unguardCell("'90s")).toBe("'90s");
	});
});

describe('a round trip', () => {
	const risky = [
		'two\nlines',
		'three\n\nlines\n',
		'say "hello"',
		'"',
		'a,b,c',
		'  spaces around  ',
		'=1+1',
		'+plus',
		'-minus',
		'@at',
		"'=quote and formula",
		'\ttab first',
		'tab\tinside',
		'絵文字 😀 と全角　空白',
		'{count} rows, "quoted"\nand a line'
	];

	it.each(risky)('keeps %j as the override', (text) => {
		// The one text with a placeholder goes to the key that has it.
		const key = text.includes('{count}') ? 'nav.count' : 'nav.home';
		const rows: CsvExportRow[] = [{ locale: 'en', key, referenceText: 'Home', override: text }];
		// Stored already: the file changes nothing.
		const same = plan(overridesToCsv(rows), [stored('en', key, text)]);
		expect(same.issues).toEqual([]);
		expect(same.entries).toEqual([]);
		expect(same.unchanged).toBe(1);
		// Not stored: the file brings exactly this text.
		const fresh = plan(overridesToCsv(rows));
		expect(fresh.entries.map((entry) => entry.text)).toEqual([text]);
	});

	it.each(risky)('keeps %j as the standard text', (text) => {
		const own = buildStandardCatalog('en', { en: { 'nav.home': text } });
		const result = planCsvImport(
			overridesToCsv([{ locale: 'en', key: 'nav.home', referenceText: text, override: null }]),
			own,
			[]
		);
		expect(result.plan?.standardChanged).toBe(0);
	});

	it('a whole language written and read back changes nothing and has no error', () => {
		const rows = [stored('ja', 'nav.home', '=ホーム'), stored('ja', 'help.lines', 'a\nb')];
		const file = overridesToCsv(buildEditorRows(catalog, rows, 'ja'));
		const back = plan(file, rows);
		expect(back).toMatchObject({
			rows: 3,
			unchanged: 3,
			keptOverrides: 0,
			standardChanged: 0,
			issues: [],
			entries: [],
			limit: null
		});
		expect(canSaveImport(back)).toBe(false);
	});

	it('reads the line breaks Excel writes (CRLF) as the stored ones (LF)', () => {
		const file = csv(HEADER, 'ja,help.lines,"1 行目\r\n2 行目","一\r\n二"');
		const same = plan(file, [stored('ja', 'help.lines', '一\n二')]);
		expect(same.unchanged).toBe(1);
		expect(same.standardChanged).toBe(0);
		expect(plan(file).entries).toEqual([{ locale: 'ja', key: 'help.lines', text: '一\n二' }]);
		// A stored text with CRLF is the same text too.
		expect(plan(file, [stored('ja', 'help.lines', '一\r\n二')]).unchanged).toBe(1);
	});
});

describe('planCsvImport', () => {
	it('tells new texts from rewritten ones, and shows what is there now', () => {
		const result = plan(
			csv(HEADER, 'ja,nav.home,ホーム,トップ', 'ja,nav.count,{count} 件,計 {count} 件'),
			[stored('ja', 'nav.count', '全 {count} 件')]
		);
		expect(result.changes).toEqual([
			{ line: 2, locale: 'ja', key: 'nav.home', kind: 'new', before: 'ホーム', after: 'トップ' },
			{
				line: 3,
				locale: 'ja',
				key: 'nav.count',
				kind: 'rewrite',
				before: '全 {count} 件',
				after: '計 {count} 件'
			}
		]);
		expect(result).toMatchObject({ created: 1, rewritten: 1, unchanged: 0, rows: 2 });
		expect(result.entries).toEqual([
			{ locale: 'ja', key: 'nav.home', text: 'トップ' },
			{ locale: 'ja', key: 'nav.count', text: '計 {count} 件' }
		]);
		expect(result.replaces).toEqual([null, 'rev:全 {count} 件']);
		expect(canSaveImport(result)).toBe(true);
	});

	it('an empty text changes nothing and keeps a stored override', () => {
		const result = plan(csv(HEADER, 'ja,nav.home,ホーム,', 'ja,nav.count,{count} 件,'), [
			stored('ja', 'nav.home', 'トップ')
		]);
		expect(result).toMatchObject({ unchanged: 2, keptOverrides: 1, entries: [], issues: [] });
		expect(canSaveImport(result)).toBe(false);
	});

	it('does not send the stored text again, nor the standard text of a key without an override', () => {
		const result = plan(csv(HEADER, 'ja,nav.home,ホーム,トップ', 'ja,nav.count,x,{count} 件'), [
			stored('ja', 'nav.home', 'トップ')
		]);
		expect(result).toMatchObject({ unchanged: 2, keptOverrides: 0, entries: [] });
	});

	it('the standard text over a stored override is a change (it is not a reset)', () => {
		const result = plan(csv(HEADER, 'ja,nav.home,ホーム,ホーム'), [
			stored('ja', 'nav.home', 'トップ')
		]);
		expect(result.changes).toMatchObject([{ kind: 'rewrite', before: 'トップ', after: 'ホーム' }]);
	});

	it('lists every error with its line, by the rules of a save', () => {
		const result = plan(
			csv(
				HEADER,
				'ja,nav.home,ホーム,トップ',
				'ja,no.such,,x',
				'ja,nav.count,{count} 件,件数なし',
				'fr,nav.home,Home,Accueil',
				'ja,messageOverrides.nav,,x',
				'j_a,nav.home,,x',
				'ja,help.lines,,"   "'
			)
		);
		expect(result.issues.map((issue) => [issue.line, issue.key, issue.problem.code])).toEqual([
			[3, 'no.such', 'unknown_key'],
			[4, 'nav.count', 'placeholder_mismatch'],
			[5, 'nav.home', 'locale_not_accepted'],
			[6, 'messageOverrides.nav', 'excluded_key'],
			[7, 'nav.home', 'malformed_locale'],
			[8, 'help.lines', 'empty_text']
		]);
		// One good line does not make the file savable.
		expect(result.entries).toHaveLength(1);
		expect(canSaveImport(result)).toBe(false);
	});

	it('the same language and key twice is an error on the second line, even with an empty text', () => {
		const result = plan(
			csv(HEADER, 'ja,nav.home,,トップ', 'en,nav.home,,Top', 'ja,nav.home,,', 'ja,nav.home,,別')
		);
		expect(result.issues.map((issue) => [issue.line, issue.problem.code])).toEqual([
			[4, 'duplicate'],
			[5, 'duplicate']
		]);
		expect(result.entries).toHaveLength(2);
	});

	it('takes the language of each line, not one for the file', () => {
		const result = plan(csv(HEADER, 'en,nav.home,Home,Start', 'ja,nav.home,ホーム,トップ'));
		expect(result.entries).toEqual([
			{ locale: 'en', key: 'nav.home', text: 'Start' },
			{ locale: 'ja', key: 'nav.home', text: 'トップ' }
		]);
	});

	it('does not read the standard column, but counts the lines where it is out of date', () => {
		const result = plan(
			csv(HEADER, 'ja,nav.home,昔のホーム,トップ', 'ja,nav.count,{count} 件,', 'ja,help.lines,,')
		);
		expect(result.standardChanged).toBe(1);
		expect(result.entries).toEqual([{ locale: 'ja', key: 'nav.home', text: 'トップ' }]);
		expect(canSaveImport(result)).toBe(true);
	});

	it('takes the columns in any order, without the standard column, and names the ones it leaves out', () => {
		const result = plan(csv(' Text ,memo,key,LOCALE,', 'トップ,あとで見る,nav.home,ja,'));
		expect(result.entries).toEqual([{ locale: 'ja', key: 'nav.home', text: 'トップ' }]);
		expect(result.ignoredColumns).toEqual(['memo']);
		expect(result.standardChanged).toBe(0);
	});

	it('stops when a column it needs is missing or is there twice', () => {
		expect(stopOf(csv('locale,standard', 'ja,x'))).toEqual({
			code: 'missing_columns',
			columns: ['key', 'text']
		});
		expect(stopOf(csv('言語,キー,標準,文言', 'ja,nav.home,,x'))).toEqual({
			code: 'missing_columns',
			columns: ['locale', 'key', 'text']
		});
		expect(stopOf(csv('locale,key,text,text', 'ja,nav.home,a,b'))).toEqual({
			code: 'duplicate_columns',
			columns: ['text']
		});
	});

	it('stops on a file with nothing in it', () => {
		expect(stopOf('')).toEqual({ code: 'empty' });
		expect(stopOf('\uFEFF\r\n')).toEqual({ code: 'empty' });
	});

	it('a file with only the header has nothing to save', () => {
		const result = plan(`${HEADER}\r\n`);
		expect(result).toMatchObject({ rows: 0, entries: [], issues: [] });
		expect(canSaveImport(result)).toBe(false);
	});

	it('stops at a quote that is never closed, with the line where it opens', () => {
		expect(
			stopOf(csv(HEADER, 'ja,nav.home,ホーム,トップ', 'ja,nav.count,,"計 {count} 件'))
		).toEqual({
			code: 'unclosed_quote',
			line: 3
		});
		expect(stopOf('locale,key,"text')).toEqual({ code: 'unclosed_quote', line: 1 });
	});

	it('empty cells left out at the end of a line, or added there, change nothing (Excel does both)', () => {
		const result = plan(
			csv(HEADER, 'ja,nav.home,ホーム', 'ja,help.lines,,x,,', 'ja,nav.count,{count} 件')
		);
		expect(result.issues).toEqual([]);
		expect(result.unchanged).toBe(2);
		expect(result.entries).toEqual([{ locale: 'ja', key: 'help.lines', text: 'x' }]);
	});

	it('a filled cell past the header is an error, not a shorter text', () => {
		const result = plan(
			csv(HEADER, 'ja,nav.count,{count} 件,計 {count} 件, です', 'ja,help.lines,,x')
		);
		expect(result.issues).toEqual([
			{
				line: 2,
				locale: 'ja',
				key: 'nav.count',
				text: '',
				problem: { code: 'column_count', expected: 4, found: 5 }
			}
		]);
		expect(result.entries).toHaveLength(1);
	});

	it('text after a closing quote is an error', () => {
		const result = plan(csv(HEADER, 'ja,nav.home,ホーム,"トッ"プ'));
		expect(result.issues.map((issue) => issue.problem.code)).toEqual(['bad_quote']);
		expect(result.entries).toEqual([]);
	});

	it('skips wholly empty lines but keeps the numbers of the lines after them', () => {
		const result = plan(csv(HEADER, '', ',,,', 'ja,no.such,,x', ''));
		expect(result.rows).toBe(1);
		expect(result.issues.map((issue) => issue.line)).toEqual([4]);
	});

	it('a quoted line break does not shift the line numbers a spreadsheet shows', () => {
		const result = plan(csv(HEADER, 'ja,help.lines,,"一\n二"', 'ja,no.such,,x'));
		expect(result.issues.map((issue) => issue.line)).toEqual([3]);
	});

	it('stops over the number of texts of one save, and says how many', () => {
		const keys = Array.from({ length: MAX_OVERRIDES_PER_SAVE + 1 }, (_, i) => `k.${i}`);
		const big = buildStandardCatalog('en', {
			en: Object.fromEntries(keys.map((key) => [key, 'x']))
		});
		const lines = (count: number) =>
			csv(HEADER, ...keys.slice(0, count).map((key) => `en,${key},x,y`));
		const over = planCsvImport(lines(MAX_OVERRIDES_PER_SAVE + 1), big, []).plan!;
		expect(over.limit).toEqual({
			code: 'too_many',
			count: MAX_OVERRIDES_PER_SAVE + 1,
			max: MAX_OVERRIDES_PER_SAVE
		});
		expect(canSaveImport(over)).toBe(false);
		const at = planCsvImport(lines(MAX_OVERRIDES_PER_SAVE), big, []).plan!;
		expect(at.limit).toBeNull();
		expect(canSaveImport(at)).toBe(true);
		// Lines that change nothing do not count.
		const mostlySame = planCsvImport(
			csv(HEADER, ...keys.map((key, i) => `en,${key},x,${i === 0 ? 'y' : 'x'}`)),
			big,
			[]
		).plan!;
		expect(mostlySame.limit).toBeNull();
		expect(mostlySame.entries).toHaveLength(1);
	});

	it('stops over the bytes of one save, counted as the server counts them', () => {
		// 2,000 three-byte characters per text: 6,000 bytes and a few for the rest of the entry.
		const text = 'あ'.repeat(2000);
		const keys = Array.from({ length: 300 }, (_, i) => `k.${i}`);
		const big = buildStandardCatalog('en', {
			en: Object.fromEntries(keys.map((key) => [key, 'x']))
		});
		const lines = (count: number) =>
			csv(HEADER, ...keys.slice(0, count).map((key) => `en,${key},x,${text}`));
		const over = planCsvImport(lines(260), big, []).plan!;
		expect(over.limit).toEqual({
			code: 'too_large',
			bytes: saveBytes(over.entries),
			max: MAX_SAVE_BYTES
		});
		expect(saveBytes(over.entries)).toBeGreaterThan(MAX_SAVE_BYTES);
		const under = planCsvImport(lines(240), big, []).plan!;
		expect(saveBytes(under.entries)).toBeLessThanOrEqual(MAX_SAVE_BYTES);
		expect(under.limit).toBeNull();
	});
});

describe('saveBytes', () => {
	it('counts the compact JSON of the entries in UTF-8, escapes included', () => {
		// [{"locale":"ja","key":"k","text":"..."}] - what serde_json writes for the same entries.
		const frame = '[{"locale":"ja","key":"k","text":""}]'.length;
		expect(saveBytes([{ locale: 'ja', key: 'k', text: '' }])).toBe(frame);
		expect(saveBytes([{ locale: 'ja', key: 'k', text: 'あ😀' }])).toBe(frame + 3 + 4);
		// `"` `\` and a line break take two bytes each, another control character six.
		expect(saveBytes([{ locale: 'ja', key: 'k', text: '"\\\n\u0001' }])).toBe(
			frame + 2 + 2 + 2 + 6
		);
		expect(saveBytes([])).toBe(2);
	});
});

describe('decodeCsvFile / planCsvImportFile', () => {
	it('reads UTF-8 with and without a BOM', () => {
		const body = csv(HEADER, 'ja,nav.home,ホーム,トップ');
		for (const bytes of [utf8(body), utf8(`\uFEFF${body}`)]) {
			expect(planCsvImportFile(bytes, catalog, []).plan?.entries).toEqual([
				{ locale: 'ja', key: 'nav.home', text: 'トップ' }
			]);
		}
	});

	it('refuses Shift_JIS instead of importing broken characters', () => {
		// "ja,nav.home,,トップ" as Excel's plain CSV writes it on a Japanese Windows.
		const shiftJis = new Uint8Array([
			...utf8(`${HEADER}\r\nja,nav.home,,`),
			0x83,
			0x67,
			0x83,
			0x62,
			0x83,
			0x76,
			0x0d,
			0x0a
		]);
		expect(planCsvImportFile(shiftJis, catalog, [])).toEqual({
			stop: { code: 'not_utf8' },
			plan: null
		});
		expect(decodeCsvFile(shiftJis)).toEqual({ text: null, stop: { code: 'not_utf8' } });
	});

	it('refuses UTF-16 (Excel\'s "Unicode text")', () => {
		const utf16 = new Uint8Array([0xff, 0xfe, 0x6c, 0x00, 0x6f, 0x00]);
		expect(decodeCsvFile(utf16).stop).toEqual({ code: 'not_utf8' });
	});

	it('refuses a file over the size it reads', () => {
		const bytes = new Uint8Array(MAX_CSV_FILE_BYTES + 1);
		expect(decodeCsvFile(bytes).stop).toEqual({
			code: 'file_too_large',
			bytes: MAX_CSV_FILE_BYTES + 1,
			max: MAX_CSV_FILE_BYTES
		});
	});
});

describe('parseCsvStrict', () => {
	it('reads quotes, doubled quotes and line breaks inside quotes', () => {
		expect(parseCsvStrict('a,"b,""c""\nd",\r\n"",e').records.map((r) => r.cells)).toEqual([
			['a', 'b,"c"\nd', ''],
			['', 'e']
		]);
	});

	it('keeps a quote in the middle of a cell without quotes as it is', () => {
		const { records } = parseCsvStrict('a"b,c');
		expect(records).toEqual([{ cells: ['a"b', 'c'], badQuote: false }]);
	});

	it('takes CR, LF and CRLF as line ends, and no extra record for the last one', () => {
		expect(parseCsvStrict('a\rb\nc\r\n').records.map((r) => r.cells)).toEqual([
			['a'],
			['b'],
			['c']
		]);
	});
});

describe('a language the administrator added', () => {
	// French falls back to Japanese: the `standard` column is the Japanese text.
	const withFrench = withAddedLanguages(catalog, [{ code: 'fr', fallbackLocale: 'ja' }]);
	const planFrench = (text: string, rows: MessageOverrideRow[] = []): CsvImportPlan => {
		const result = planCsvImport(text, withFrench, rows);
		if (result.plan === null) throw new Error(`stopped: ${JSON.stringify(result.stop)}`);
		return result.plan;
	};

	it('round trip: the exported file, with translations written into the empty text cells, saves them', () => {
		const before = [stored('fr', 'nav.home', 'Accueil')];
		const file = overridesToCsv(buildEditorRows(withFrench, before, 'fr'));
		expect(file).toBe(
			'\uFEFF' +
				csv(
					HEADER,
					'fr,nav.home,ホーム,Accueil',
					'fr,nav.count,{count} 件,',
					'fr,help.lines,"1 行目\n2 行目",',
					''
				)
		);
		// Unchanged, the file changes nothing - also not the standard column.
		const same = planFrench(file.slice(1), before);
		expect(same.changes).toEqual([]);
		expect(same.standardChanged).toBe(0);
		expect(same.issues).toEqual([]);

		// A translator fills in the empty cells (Excel writes CRLF inside a cell).
		const translated = file
			.slice(1)
			.replace('{count} 件,\r\n', '{count} 件,{count} lignes\r\n')
			.replace('2 行目",\r\n', '2 行目","Ligne 1\r\nLigne 2"\r\n');
		const filled = planFrench(translated, before);
		expect(filled.issues).toEqual([]);
		expect(filled.standardChanged).toBe(0);
		expect(filled.entries).toEqual([
			{ locale: 'fr', key: 'nav.count', text: '{count} lignes' },
			{ locale: 'fr', key: 'help.lines', text: 'Ligne 1\nLigne 2' }
		]);
		expect(filled.replaces).toEqual([null, null]);
		expect(filled.created).toBe(2);
		expect(canSaveImport(filled)).toBe(true);

		// Saved, the language has nothing left to translate, and the file of that state changes nothing.
		const after = [...before, ...filled.entries.map((e) => stored(e.locale, e.key, e.text))];
		const rows = buildEditorRows(withFrench, after, 'fr');
		expect(countEditorRows(rows).untranslated).toBe(0);
		expect(planFrench(overridesToCsv(rows).slice(1), after).changes).toEqual([]);
	});

	it('saves a translation that reads the same as the text it was translated from', () => {
		const same = planFrench(csv(HEADER, 'fr,nav.home,ホーム,ホーム'));
		expect(same.entries).toEqual([{ locale: 'fr', key: 'nav.home', text: 'ホーム' }]);
		// For a standard language that line is "no change", as before.
		expect(planFrench(csv(HEADER, 'ja,nav.home,ホーム,ホーム')).entries).toEqual([]);
	});

	it("still checks the translation: the placeholders are the key's", () => {
		const bad = planFrench(csv(HEADER, 'fr,nav.count,{count} 件,lignes'));
		expect(bad.entries).toEqual([]);
		expect(bad.issues.map((issue) => issue.problem.code)).toEqual(['placeholder_mismatch']);
	});

	it("notices a standard column that is no longer the fallback language's text", () => {
		expect(planFrench(csv(HEADER, 'fr,nav.home,Home,Accueil')).standardChanged).toBe(1);
	});

	it('refuses a language that was not added', () => {
		const other = planFrench(csv(HEADER, 'de,nav.home,Home,Start'));
		expect(other.issues.map((issue) => issue.problem.code)).toEqual(['locale_not_accepted']);
		// Without the list (a server that has none), French is such a language too.
		expect(plan(csv(HEADER, 'fr,nav.home,ホーム,Accueil')).issues).toHaveLength(1);
	});
});
