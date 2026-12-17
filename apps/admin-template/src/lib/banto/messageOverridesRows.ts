/**
 * The list of the message-overrides edit screen (Issue #1266, ADR-0044
 * decision 8 and 9) as plain data: the app's standard texts joined with the
 * rows the server stores, and the search / filter over them.
 *
 * Pure: no UI, no network, no Paraglide. The screen
 * (`routes/(app)/message-overrides`) reads `messages/*.json` and the server's
 * rows and hands them in.
 */
import {
	placeholderNames,
	type MessageOverrideEntry,
	type MessageOverrideRules
} from './messageOverridesCheck';

/**
 * Keys under these prefixes cannot be overridden: the edit screen's own texts
 * and its navigation entry, so the way back always reads the same (ADR-0044
 * decision 9). Mirrors `MESSAGE_OVERRIDE_EXCLUDED_PREFIXES` in
 * `apps/admin-template/core/src/lib.rs` - change both together.
 */
export const MESSAGE_OVERRIDE_EXCLUDED_PREFIXES: readonly string[] = ['messageOverrides.'];

/** The server's `MessageOverrideStatus` (camelCase on the wire). */
export type MessageOverrideStatus =
	'active' | 'sourceChanged' | 'missingKey' | 'placeholderMismatch' | 'excluded';

/** One stored row: mirrors `MessageOverrideRow` (`GET /api/message-overrides/rows`). */
export interface MessageOverrideRow {
	locale: string;
	key: string;
	/** The override. */
	text: string;
	/** Recognises `text`: sent back by a save that must replace exactly this one. */
	revision: string;
	/** The standard text when the override was saved. */
	sourceText: string;
	/** The standard text now, as the SERVER knows it; `null` when the key has gone. */
	standardText: string | null;
	status: MessageOverrideStatus;
	updatedAt: string;
	updatedBy: string;
}

/** Mirrors `MessageOverrideList`. */
export interface MessageOverrideList {
	/** The fingerprint of the server's base catalog. */
	fingerprint: string;
	rows: MessageOverrideRow[];
	/**
	 * Per locale that has a row: what its rows are recognised by, computed from
	 * the `rows` of this same answer (changes when a text is added, removed or
	 * reworded; a locale without a row is not here - `''` stands for that). The
	 * removal of an added language names the one it saw.
	 */
	textsRevisions: Record<string, string>;
}

/** The standard texts of this build, read from `messages/<locale>.json`. */
export interface StandardCatalog {
	readonly baseLocale: string;
	/** The locales that have a catalog, the base locale first. */
	readonly locales: readonly string[];
	/** The keys that can be overridden, in the order of the base locale's file. */
	readonly keys: readonly string[];
	/** locale -> key -> standard text (keys of the base locale only). */
	readonly texts: ReadonlyMap<string, ReadonlyMap<string, string>>;
	/** What a save is checked against (`messageOverridesCheck.ts`). */
	readonly rules: MessageOverrideRules;
	/**
	 * The languages the administrator added (ADR-0044 "段階 4"), published or
	 * not: code -> the standard language that fills in what is not translated.
	 * Absent = none ({@link withAddedLanguages}).
	 */
	readonly added?: ReadonlyMap<string, string>;
}

/** An added language, as far as the edit screen needs it. */
export interface AddedEditorLanguage {
	readonly code: string;
	readonly fallbackLocale: string;
}

function isExcluded(key: string, prefixes: readonly string[]): boolean {
	return prefixes.some((prefix) => key.startsWith(prefix));
}

/**
 * Builds the catalog from the parsed `messages/<locale>.json` files, by the
 * server's rules (`MessageCatalog::from_json`): a key that starts with `$`
 * and a value that is not a string (a message with variants) are left out,
 * and the base locale decides which keys exist - a key only another locale
 * has is ignored. Throws when `sources` has no object for the base locale.
 */
export function buildStandardCatalog(
	baseLocale: string,
	sources: Readonly<Record<string, unknown>>,
	excludedPrefixes: readonly string[] = MESSAGE_OVERRIDE_EXCLUDED_PREFIXES
): StandardCatalog {
	const read = (locale: string): Map<string, string> | null => {
		const source = sources[locale];
		if (typeof source !== 'object' || source === null || Array.isArray(source)) return null;
		const texts = new Map<string, string>();
		for (const [key, value] of Object.entries(source)) {
			if (!key.startsWith('$') && typeof value === 'string') texts.set(key, value);
		}
		return texts;
	};
	const base = read(baseLocale);
	if (base === null) throw new Error(`no standard texts for the base locale "${baseLocale}"`);

	const locales = [baseLocale, ...Object.keys(sources).filter((locale) => locale !== baseLocale)];
	const texts = new Map<string, Map<string, string>>([[baseLocale, base]]);
	for (const locale of locales.slice(1)) {
		const own = read(locale);
		if (own === null) continue;
		for (const key of [...own.keys()]) if (!base.has(key)) own.delete(key);
		texts.set(locale, own);
	}
	const placeholders = new Map<string, string[]>();
	for (const [key, text] of base) placeholders.set(key, placeholderNames(text));
	return {
		baseLocale,
		locales: locales.filter((locale) => texts.has(locale)),
		keys: [...base.keys()].filter((key) => !isExcluded(key, excludedPrefixes)),
		texts,
		rules: { placeholders, acceptedLocales: [...texts.keys()], excludedPrefixes }
	};
}

/**
 * The standard text of `key` as `locale` shows it: that locale's own, else
 * the base locale's (as the screen falls back); `null` for an unknown key.
 */
export function standardText(catalog: StandardCatalog, locale: string, key: string): string | null {
	return (
		catalog.texts.get(locale)?.get(key) ?? catalog.texts.get(catalog.baseLocale)?.get(key) ?? null
	);
}

/**
 * `catalog` with the added languages: a save for one of them passes the check,
 * and their lines are those of a translation ({@link referenceText}). A code
 * that is one of the catalog's locales is left out; a fallback the catalog
 * does not have counts as the base locale (as the server serves it).
 */
export function withAddedLanguages(
	catalog: StandardCatalog,
	languages: readonly AddedEditorLanguage[]
): StandardCatalog {
	const added = new Map<string, string>();
	for (const { code, fallbackLocale } of languages) {
		if (catalog.texts.has(code)) continue;
		added.set(code, catalog.texts.has(fallbackLocale) ? fallbackLocale : catalog.baseLocale);
	}
	const accepted = catalog.rules.acceptedLocales;
	return {
		...catalog,
		added,
		rules: {
			...catalog.rules,
			acceptedLocales:
				accepted === null
					? null
					: [...accepted, ...[...added.keys()].filter((code) => !accepted.includes(code))]
		}
	};
}

/** Whether `locale` is a language the administrator added. */
export function isAddedLanguage(catalog: StandardCatalog, locale: string): boolean {
	return catalog.added?.has(locale) ?? false;
}

/**
 * The text to read (and to translate from) next to `key` of `locale`: for an
 * added language the standard text of its fallback language - what the
 * screens show until the key is translated; for every other locale
 * {@link standardText}. `null` for an unknown key.
 *
 * Not the text the server compares a stored row with: that is always
 * {@link standardText} (for an added language, the base locale's).
 */
export function referenceText(
	catalog: StandardCatalog,
	locale: string,
	key: string
): string | null {
	return standardText(catalog, catalog.added?.get(locale) ?? locale, key);
}

/** `standard` = no override stored; the rest is the server's state of the stored row. */
export type EditorRowStatus = 'standard' | MessageOverrideStatus;

/** One line of the edit screen: a key of one locale. */
export interface EditorRow {
	readonly locale: string;
	readonly key: string;
	/**
	 * The standard text now, the one the server compares the stored row with
	 * (for an added language: the base locale's); `null` when this build has no
	 * such key (a stored row whose key has gone).
	 */
	readonly standardText: string | null;
	/** What the line shows to read: {@link referenceText}; the same as `standardText` unless the language was added. */
	readonly referenceText: string | null;
	/** The placeholder names the text must have (the base locale's). */
	readonly placeholders: readonly string[];
	/** The stored override, or `null`. */
	readonly override: string | null;
	/** The standard text when the override was saved, or `null` without an override. */
	readonly sourceText: string | null;
	readonly status: EditorRowStatus;
	readonly updatedAt: string | null;
	readonly updatedBy: string | null;
	/** Whether a new text can be saved for it (a key that has gone or is excluded can only be reset). */
	readonly editable: boolean;
}

/** The states the administrator should look at (ADR-0044 decision 8). */
export function needsAttention(status: EditorRowStatus): boolean {
	return status !== 'standard' && status !== 'active';
}

/**
 * The lines of one locale: every key that can be overridden, in the catalog's
 * order, then the stored rows the catalog has no line for (a key that has
 * gone or became excluded), sorted by key - so they can still be reset.
 */
export function buildEditorRows(
	catalog: StandardCatalog,
	stored: readonly MessageOverrideRow[],
	locale: string
): EditorRow[] {
	const byKey = new Map<string, MessageOverrideRow>();
	for (const row of stored) if (row.locale === locale) byKey.set(row.key, row);

	const line = (key: string, row: MessageOverrideRow | undefined, listed: boolean): EditorRow => ({
		locale,
		key,
		standardText: listed ? standardText(catalog, locale, key) : (row?.standardText ?? null),
		referenceText: listed ? referenceText(catalog, locale, key) : (row?.standardText ?? null),
		placeholders: catalog.rules.placeholders.get(key) ?? [],
		override: row?.text ?? null,
		sourceText: row?.sourceText ?? null,
		status: row?.status ?? 'standard',
		updatedAt: row?.updatedAt ?? null,
		updatedBy: row?.updatedBy ?? null,
		editable: listed && row?.status !== 'missingKey' && row?.status !== 'excluded'
	});

	const rows = catalog.keys.map((key) => {
		const row = byKey.get(key);
		byKey.delete(key);
		return line(key, row, true);
	});
	const rest = [...byKey.keys()].sort();
	return [...rows, ...rest.map((key) => line(key, byKey.get(key), false))];
}

/**
 * The locales to offer: the catalog's, then the added languages and any other
 * the stored rows have (sorted together).
 */
export function editorLocales(
	catalog: StandardCatalog,
	stored: readonly MessageOverrideRow[]
): string[] {
	const extra = new Set<string>(catalog.added?.keys());
	for (const row of stored) if (!catalog.locales.includes(row.locale)) extra.add(row.locale);
	return [...catalog.locales, ...[...extra].sort()];
}

/** `untranslated` is offered for an added language only. */
export type EditorFilter = 'all' | 'untranslated' | 'changed' | 'attention';

/**
 * A key the screens show in the fallback language: it has no text, or one
 * that is not served. Counted like the server's `translatable - translated`.
 */
export function isUntranslated(row: EditorRow): boolean {
	return row.editable && (row.status === 'standard' || row.status === 'placeholderMismatch');
}

/** How many lines each filter shows (before the search). */
export function countEditorRows(rows: readonly EditorRow[]): Record<EditorFilter, number> {
	let changed = 0;
	let attention = 0;
	let untranslated = 0;
	for (const row of rows) {
		if (row.override !== null) changed++;
		if (needsAttention(row.status)) attention++;
		if (isUntranslated(row)) untranslated++;
	}
	return { all: rows.length, untranslated, changed, attention };
}

/**
 * The lines the filter and the search leave. The search matches a part of the
 * key, the text the line shows to read or the override, without regard to case; an empty
 * search (or only spaces) matches everything.
 */
export function filterEditorRows(
	rows: readonly EditorRow[],
	filter: EditorFilter,
	search: string
): EditorRow[] {
	const needle = search.trim().toLowerCase();
	return rows.filter((row) => {
		if (filter === 'changed' && row.override === null) return false;
		if (filter === 'attention' && !needsAttention(row.status)) return false;
		if (filter === 'untranslated' && !isUntranslated(row)) return false;
		if (needle === '') return true;
		return (
			row.key.toLowerCase().includes(needle) ||
			(row.referenceText?.toLowerCase().includes(needle) ?? false) ||
			(row.override?.toLowerCase().includes(needle) ?? false)
		);
	});
}

/** The entry a save of `text` for `row` sends. */
export function entryOf(
	row: Pick<EditorRow, 'locale' | 'key'>,
	text: string
): MessageOverrideEntry {
	return { locale: row.locale, key: row.key, text };
}
