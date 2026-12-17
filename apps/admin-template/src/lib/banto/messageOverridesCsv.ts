/**
 * The CSV file of the message-overrides edit screen (Issue #1266, ADR-0044
 * decision 8): writing the texts of one language to a file, and reading such
 * a file back into a plan of what a save would change.
 *
 * Pure: no UI, no network, no Paraglide. The screen
 * (`routes/(app)/message-overrides`) hands in the lines to write, or the
 * bytes of the chosen file with the standard texts and the stored rows, and
 * shows the plan before anything is saved.
 *
 * The file: UTF-8 with a BOM, the columns `locale,key,standard,text` (the
 * same names in every display language). `text` is the override; empty = no
 * override. `standard` is there to read and to translate from - an import
 * does not take it, it only notices when it is no longer the standard text.
 * For a language the administrator added, `standard` is the text of its
 * fallback language (`referenceText`) and an empty `text` is a key that is not
 * translated yet: writing the translation there and importing the file saves it.
 *
 * A text must come back as it went out. Two things are changed on the way,
 * and both are undone when the file is read:
 * - A cell a spreadsheet would run as a formula (it starts with `=` `+` `-`
 *   `@`, a tab or a line break) gets a `'` in front ({@link guardCell}). So
 *   that this can be undone without guessing, a cell that starts with `'`s
 *   and then such a character gets one more `'`, and reading takes exactly
 *   one away ({@link unguardCell}). What is left open: a `'=...` somebody
 *   types into the file by hand, meaning the `'` to be part of the text, is
 *   read as `=...` (the confirmation shows the text that will be saved).
 * - Line breaks inside a cell: Excel may write CRLF; reading makes them LF,
 *   and texts are compared with their line breaks made LF as well.
 */
import { toCsv, csvForExcel, type GridColumn } from '@banto/grid-svelte';
import {
	MAX_OVERRIDES_PER_SAVE,
	problemOf,
	type MessageOverrideEntry,
	type MessageOverrideProblem
} from './messageOverridesCheck';
import {
	isAddedLanguage,
	referenceText,
	type MessageOverrideRow,
	type StandardCatalog
} from './messageOverridesRows';

/** The columns of the file, in the order they are written. */
export const CSV_COLUMNS = ['locale', 'key', 'standard', 'text'] as const;
/** The columns a file must have to be imported (`standard` is only compared). */
const REQUIRED_COLUMNS = ['locale', 'key', 'text'] as const;

/**
 * The most bytes of one save, counted as the JSON array of its entries: the
 * server's `MAX_SAVE_BYTES` (`crates/banto-admin-services/src/message_overrides.rs`).
 */
export const MAX_SAVE_BYTES = 1_500_000;
/**
 * A file over this is refused before it is read. A whole language of the
 * template is about 0.4 MB as a file (both columns); a file that could still
 * be saved in one go (see {@link MAX_SAVE_BYTES}) is far below this.
 */
export const MAX_CSV_FILE_BYTES = 10_000_000;

const FORMULA_START = '[=+\\-@\\t\\r\\n＝＋－＠]';
const NEEDS_GUARD = new RegExp(`^'*${FORMULA_START}`);
const GUARDED = new RegExp(`^'+${FORMULA_START}`);

/** A cell as it is written: with a `'` in front when a spreadsheet could run it as a formula. */
export function guardCell(text: string): string {
	return NEEDS_GUARD.test(text) ? `'${text}` : text;
}

/** Undoes {@link guardCell}. */
export function unguardCell(cell: string): string {
	return GUARDED.test(cell) ? cell.slice(1) : cell;
}

/** Line breaks as the app stores them (LF). */
export function normalizeLineBreaks(text: string): string {
	return text.replace(/\r\n?/g, '\n');
}

/** One line to write: a key of one language, with its override if it has one. */
export interface CsvExportRow {
	readonly locale: string;
	readonly key: string;
	/** The `standard` column: the text the line shows to read (`EditorRow.referenceText`). */
	readonly referenceText: string | null;
	readonly override: string | null;
}

/** The file for `rows`: a header line and one line per row, with a BOM (for Excel). */
export function overridesToCsv(rows: readonly CsvExportRow[]): string {
	type Line = Record<(typeof CSV_COLUMNS)[number], string>;
	const columns: GridColumn<Line>[] = CSV_COLUMNS.map((id) => ({ id, header: id, accessor: id }));
	const lines: Line[] = rows.map((row) => ({
		locale: guardCell(row.locale),
		key: guardCell(row.key),
		standard: guardCell(row.referenceText ?? ''),
		text: guardCell(row.override ?? '')
	}));
	// A line break after the last line too, so a text editor does not join a line added by hand.
	return csvForExcel(`${toCsv(columns, lines)}\r\n`);
}

/** The bytes the server counts for a save of `entries` (compact JSON, UTF-8). */
export function saveBytes(entries: readonly MessageOverrideEntry[]): number {
	const json = JSON.stringify(entries.map(({ locale, key, text }) => ({ locale, key, text })));
	return new TextEncoder().encode(json).length;
}

/** Why a file cannot be read at all. */
export type CsvFileProblem =
	| { readonly code: 'file_too_large'; readonly bytes: number; readonly max: number }
	/** Not UTF-8 (Excel's plain "CSV" is Shift_JIS on a Japanese Windows). */
	| { readonly code: 'not_utf8' }
	| { readonly code: 'empty' }
	/** A `"` that is opened on `line` and never closed: the rest of the file cannot be told apart. */
	| { readonly code: 'unclosed_quote'; readonly line: number }
	| { readonly code: 'missing_columns'; readonly columns: readonly string[] }
	| { readonly code: 'duplicate_columns'; readonly columns: readonly string[] };

/** Why one line cannot be imported: the save's own rules, or the line itself is broken. */
export type CsvRowProblem =
	| MessageOverrideProblem
	/** A filled cell past the header's columns (often a comma in a text that is not in quotes). */
	| { readonly code: 'column_count'; readonly expected: number; readonly found: number }
	/** Something follows a closing `"` inside a cell. */
	| { readonly code: 'bad_quote' };

export interface CsvRowIssue {
	/** The line of the file, counted as a spreadsheet does (the header is 1). */
	readonly line: number;
	readonly locale: string;
	readonly key: string;
	/** The text of the line (for the reason's numbers); empty when the line is broken. */
	readonly text: string;
	readonly problem: CsvRowProblem;
}

export interface CsvChange {
	readonly line: number;
	readonly locale: string;
	readonly key: string;
	/** `new` = the key has no override yet; `rewrite` = it replaces a stored one. */
	readonly kind: 'new' | 'rewrite';
	/** What the screens show now: the stored override, else the standard text. */
	readonly before: string;
	readonly after: string;
}

/** Why a file without errors still cannot be saved in one go. */
export type CsvLimit =
	| { readonly code: 'too_many'; readonly count: number; readonly max: number }
	| { readonly code: 'too_large'; readonly bytes: number; readonly max: number };

/** What saving the file would do. Nothing is saved while `issues` or `limit` is set. */
export interface CsvImportPlan {
	/** Lines read (without the header and wholly empty lines). */
	readonly rows: number;
	readonly changes: readonly CsvChange[];
	/** What a save sends: one entry per change, in the file's order. */
	readonly entries: readonly MessageOverrideEntry[];
	/** For each entry the `revision` of the row it replaces (`null`: none), as `before` showed it. */
	readonly replaces: readonly (string | null)[];
	readonly created: number;
	readonly rewritten: number;
	/** Lines that change nothing: an empty `text`, or the text that is already there. */
	readonly unchanged: number;
	/** Of `unchanged`: lines with an empty `text` whose key has an override (it stays). */
	readonly keptOverrides: number;
	/** Lines whose `standard` is not the standard text any more. */
	readonly standardChanged: number;
	/** Header names the import does not know (left out). */
	readonly ignoredColumns: readonly string[];
	readonly issues: readonly CsvRowIssue[];
	readonly limit: CsvLimit | null;
}

export type CsvImportResult =
	| { readonly stop: CsvFileProblem; readonly plan: null }
	| { readonly stop: null; readonly plan: CsvImportPlan };

/** Can the plan be saved as it is? */
export function canSaveImport(plan: CsvImportPlan): boolean {
	return plan.issues.length === 0 && plan.limit === null && plan.entries.length > 0;
}

/**
 * The file's text, or why it has none. Bytes that are not UTF-8 are refused
 * and never shown as broken characters. A BOM is taken off; a file without
 * one is read the same.
 */
export function decodeCsvFile(
	bytes: Uint8Array
):
	| { readonly text: string; readonly stop: null }
	| { readonly text: null; readonly stop: CsvFileProblem } {
	if (bytes.length > MAX_CSV_FILE_BYTES) {
		return {
			text: null,
			stop: { code: 'file_too_large', bytes: bytes.length, max: MAX_CSV_FILE_BYTES }
		};
	}
	try {
		return { text: new TextDecoder('utf-8', { fatal: true }).decode(bytes), stop: null };
	} catch {
		return { text: null, stop: { code: 'not_utf8' } };
	}
}

interface CsvRecord {
	readonly cells: string[];
	/** Something followed a closing quote inside a cell. */
	readonly badQuote: boolean;
}

/**
 * RFC 4180, read strictly: unlike the grid's `parseCsv` it says where a quote
 * is never closed and which records have text after a closing quote, and it
 * keeps empty lines (so the record numbers are a spreadsheet's row numbers).
 * Records end with CRLF, CR or LF; a line break inside quotes is part of the cell.
 */
export function parseCsvStrict(text: string): {
	readonly records: CsvRecord[];
	/** The record (1 = the first) in which a quote is opened and never closed. */
	readonly unclosedAt: number | null;
} {
	const input = text.charCodeAt(0) === 0xfeff ? text.slice(1) : text;
	const records: CsvRecord[] = [];
	let cells: string[] = [];
	let cell = '';
	let badQuote = false;
	/** `open` = inside quotes; `closed` = after the closing quote of this cell. */
	let quote: 'none' | 'open' | 'closed' = 'none';
	let started = false;
	const endCell = () => {
		cells.push(cell);
		cell = '';
		quote = 'none';
	};
	const endRecord = () => {
		endCell();
		records.push({ cells, badQuote });
		cells = [];
		badQuote = false;
		started = false;
	};
	for (let i = 0; i < input.length; i++) {
		const ch = input[i];
		if (quote === 'open') {
			if (ch !== '"') cell += ch;
			else if (input[i + 1] === '"') {
				cell += '"';
				i++;
			} else quote = 'closed';
			continue;
		}
		if (ch === ',') {
			started = true;
			endCell();
		} else if (ch === '\r' || ch === '\n') {
			if (ch === '\r' && input[i + 1] === '\n') i++;
			endRecord();
		} else if (ch === '"' && quote === 'none' && cell === '') {
			started = true;
			quote = 'open';
		} else {
			started = true;
			if (quote === 'closed') badQuote = true;
			cell += ch;
		}
	}
	if (quote === 'open') return { records, unclosedAt: records.length + 1 };
	if (started || quote === 'closed') endRecord();
	return { records, unclosedAt: null };
}

const pairOf = (locale: string, key: string): string => `${locale}\n${key}`;

/**
 * What saving the file's `text` would change, against the standard texts
 * (`catalog`) and the stored rows (`stored`).
 *
 * - A line with an empty `text` changes nothing: it never removes an override.
 *   Cells missing at the end of a line count as empty (Excel leaves them out).
 * - A text that is already stored, or - without a stored one - is the
 *   standard text, changes nothing. For an added language only a stored text
 *   counts: a translation that reads the same as the fallback language's text
 *   is still a translation to save.
 * - Every other line must pass the save's own check ({@link problemOf}); the
 *   same language and key on two lines is an error on the second.
 * - `locale` is the line's own: a file may hold another language than the
 *   screen shows, or several.
 */
export function planCsvImport(
	text: string,
	catalog: StandardCatalog,
	stored: readonly MessageOverrideRow[]
): CsvImportResult {
	const stop = (problem: CsvFileProblem): CsvImportResult => ({ stop: problem, plan: null });
	const { records, unclosedAt } = parseCsvStrict(text);
	if (records.length === 0 && unclosedAt === null) return stop({ code: 'empty' });
	if (unclosedAt === 1) return stop({ code: 'unclosed_quote', line: 1 });

	const header = records[0].cells.map((name) => name.trim().toLowerCase());
	if (header.every((name) => name === '')) return stop({ code: 'empty' });
	const known: readonly string[] = CSV_COLUMNS;
	const duplicate = known.filter((name) => header.indexOf(name) !== header.lastIndexOf(name));
	if (duplicate.length > 0) return stop({ code: 'duplicate_columns', columns: duplicate });
	const missing = REQUIRED_COLUMNS.filter((name) => !header.includes(name));
	if (missing.length > 0) return stop({ code: 'missing_columns', columns: missing });
	if (unclosedAt !== null) return stop({ code: 'unclosed_quote', line: unclosedAt });

	const at = {
		locale: header.indexOf('locale'),
		key: header.indexOf('key'),
		text: header.indexOf('text'),
		standard: header.indexOf('standard')
	};
	const ignoredColumns = records[0].cells
		.map((name) => name.trim())
		.filter((name) => name !== '' && !known.includes(name.toLowerCase()));

	const storedByPair = new Map<string, MessageOverrideRow>();
	for (const row of stored) storedByPair.set(pairOf(row.locale, row.key), row);

	const seen = new Set<string>();
	const changes: CsvChange[] = [];
	const issues: CsvRowIssue[] = [];
	let rows = 0;
	let unchanged = 0;
	let keptOverrides = 0;
	let standardChanged = 0;

	for (let index = 1; index < records.length; index++) {
		const { cells, badQuote } = records[index];
		if (cells.every((value) => value === '')) continue;
		rows++;
		const line = index + 1;
		const read = (column: number): string =>
			column < 0 ? '' : normalizeLineBreaks(unguardCell(cells[column] ?? ''));
		const locale = read(at.locale).trim();
		const key = read(at.key).trim();
		const broken = (problem: CsvRowProblem): void => {
			issues.push({ line, locale, key, text: '', problem });
		};
		if (badQuote) {
			broken({ code: 'bad_quote' });
			continue;
		}
		// Excel leaves out the commas of empty cells at the end of a line (and may
		// add some): only a filled cell past the header is a broken line.
		if (cells.slice(header.length).some((value) => value !== '')) {
			broken({ code: 'column_count', expected: header.length, found: cells.length });
			continue;
		}
		const value = read(at.text);
		const pair = pairOf(locale, key);
		if (seen.has(pair)) {
			issues.push({ line, locale, key, text: value, problem: { code: 'duplicate' } });
			continue;
		}
		seen.add(pair);

		const standard = catalog.rules.placeholders.has(key)
			? referenceText(catalog, locale, key)
			: null;
		const fileStandard = read(at.standard);
		if (
			standard !== null &&
			fileStandard !== '' &&
			fileStandard !== normalizeLineBreaks(standard)
		) {
			standardChanged++;
		}

		const row = storedByPair.get(pair);
		if (value === '') {
			unchanged++;
			if (row) keptOverrides++;
			continue;
		}
		const current = row ? row.text : isAddedLanguage(catalog, locale) ? null : standard;
		if (current !== null && value === normalizeLineBreaks(current)) {
			unchanged++;
			continue;
		}
		const problem = problemOf({ locale, key, text: value }, catalog.rules);
		if (problem !== null) {
			issues.push({ line, locale, key, text: value, problem });
			continue;
		}
		changes.push({
			line,
			locale,
			key,
			kind: row ? 'rewrite' : 'new',
			before: current ?? '',
			after: value
		});
	}

	const replaces = changes.map(
		({ locale, key }) => storedByPair.get(pairOf(locale, key))?.revision ?? null
	);
	const entries = changes.map(({ locale, key, after }) => ({ locale, key, text: after }));
	let limit: CsvLimit | null = null;
	if (entries.length > MAX_OVERRIDES_PER_SAVE) {
		limit = { code: 'too_many', count: entries.length, max: MAX_OVERRIDES_PER_SAVE };
	} else {
		const bytes = saveBytes(entries);
		if (bytes > MAX_SAVE_BYTES) limit = { code: 'too_large', bytes, max: MAX_SAVE_BYTES };
	}
	const rewritten = changes.filter((change) => change.kind === 'rewrite').length;
	return {
		stop: null,
		plan: {
			rows,
			changes,
			entries,
			replaces,
			created: changes.length - rewritten,
			rewritten,
			unchanged,
			keptOverrides,
			standardChanged,
			ignoredColumns,
			issues,
			limit
		}
	};
}

/** {@link decodeCsvFile} and {@link planCsvImport} in one go. */
export function planCsvImportFile(
	bytes: Uint8Array,
	catalog: StandardCatalog,
	stored: readonly MessageOverrideRow[]
): CsvImportResult {
	const decoded = decodeCsvFile(bytes);
	if (decoded.stop !== null) return { stop: decoded.stop, plan: null };
	return planCsvImport(decoded.text, catalog, stored);
}
