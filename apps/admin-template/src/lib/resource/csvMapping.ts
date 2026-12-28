/**
 * Which list column each CSV column fills (#1352): the pure part behind the
 * mapping table of `ResourceImportPanel`. An assignment has one entry per CSV
 * column (by header position): a column id, or null for "do not import".
 *
 * Automatic matching: first the column id (`name`), then the column's on-screen
 * label (`商品名`), both exact after trimming. `id` is never matched by label:
 * only a header that is exactly `id` may overwrite existing records unasked.
 * A label two columns share is never matched either: the user chooses.
 * Read-only columns are recognized (an exported CSV re-imports cleanly) but are
 * never a target.
 */
import { parseCsv, type CsvMapping, type GridColumn } from '@banto/grid-svelte';
import type { ResourceRow } from './types';

/** A column id, or null: not imported. */
export type ImportTarget = string | null;

/** The selected file, parsed once. */
export interface ImportSource {
	header: string[];
	rows: string[][];
	/** Per CSV column: no header and no value anywhere (hidden, never reported). */
	blank: boolean[];
	/** Per CSV column: the read-only column it matches, if any. */
	readonly: ImportTarget[];
}

type Columns = GridColumn<ResourceRow>[];

/** The columns a CSV column can be assigned to: the id and the writable fields. */
export function targetColumns(columns: Columns): Columns {
	return columns.filter(
		(column) => column.id === 'id' || (column.id !== 'open' && column.editable)
	);
}

function label(column: GridColumn<ResourceRow>): string {
	return (column.header ?? '').trim();
}

/** Do two list columns have this on-screen label? */
export function isSharedLabel(columns: Columns, name: string): boolean {
	return columns.filter((c) => c.id !== 'open' && label(c) === name.trim()).length > 1;
}

/** For each header cell, the read-only column it names (id first, then label). */
export function readonlyMatches(header: string[], columns: Columns): ImportTarget[] {
	const targets = targetColumns(columns);
	const readOnly = columns.filter((c) => c.id !== 'open' && !targets.includes(c));
	return header.map((cell) => {
		const name = cell.trim();
		if (name === '' || targets.some((c) => c.id === name)) return null;
		const byId = readOnly.find((c) => c.id === name);
		if (byId) return byId.id;
		if (targets.some((c) => c.id !== 'id' && label(c) === name)) return null;
		return readOnly.find((c) => label(c) === name)?.id ?? null;
	});
}

export function autoMapping(header: string[], columns: Columns): ImportTarget[] {
	const targets = targetColumns(columns);
	const names = header.map((cell) => cell.trim());
	const readOnly = readonlyMatches(header, columns);
	const assignment: ImportTarget[] = names.map(() => null);
	const used = new Set<string>();
	const assign = (index: number, column: GridColumn<ResourceRow> | undefined) => {
		if (!column || used.has(column.id)) return;
		assignment[index] = column.id;
		used.add(column.id);
	};
	// Every id match before any label match, so an id wins over a label.
	names.forEach((name, index) =>
		assign(
			index,
			targets.find((c) => c.id === name)
		)
	);
	names.forEach((name, index) => {
		if (name === '' || readOnly[index] !== null) return;
		if (columns.some((c) => c.id === name) || isSharedLabel(columns, name)) return;
		assign(
			index,
			targets.find((c) => c.id !== 'id' && label(c) === name)
		);
	});
	return assignment;
}

/**
 * A remembered assignment over the automatic one. An entry that names a column
 * which is gone or no longer writable is ignored (that CSV column keeps its
 * automatic target if still free).
 */
export function applyRemembered(
	header: string[],
	columns: Columns,
	remembered: ImportTarget[]
): ImportTarget[] {
	const auto = autoMapping(header, columns);
	const writable = new Set(targetColumns(columns).map((c) => c.id));
	const usable = header.map((cell, index) => {
		const target = remembered[index];
		if (target === null) return true;
		if (typeof target !== 'string' || !writable.has(target)) return false;
		return target !== 'id' || cell.trim() === 'id';
	});
	const used = new Set<string>();
	const result: ImportTarget[] = header.map(() => null);
	header.forEach((_, index) => {
		const target = usable[index] ? remembered[index] : null;
		if (target === null || used.has(target)) return;
		result[index] = target;
		used.add(target);
	});
	header.forEach((_, index) => {
		const target = auto[index];
		if (usable[index] || target === null || used.has(target)) return;
		result[index] = target;
		used.add(target);
	});
	return result;
}

/** Is `target` already filled by another CSV column than `index`? */
export function isTargetTaken(assignment: ImportTarget[], index: number, target: string): boolean {
	return assignment.some((other, i) => i !== index && other === target);
}

/** The assignment with CSV column `index` set to `target`; unchanged when the target is taken. */
export function assignTarget(
	assignment: ImportTarget[],
	index: number,
	target: ImportTarget
): ImportTarget[] {
	if (target !== null && isTargetTaken(assignment, index, target)) return assignment;
	return assignment.map((current, i) => (i === index ? target : current));
}

export function toCsvMappings(
	assignment: ImportTarget[],
	columns: Columns
): CsvMapping<ResourceRow>[] {
	const byId = new Map(targetColumns(columns).map((c) => [c.id, c]));
	return assignment.flatMap((target, index) => {
		const column = target === null ? undefined : byId.get(target);
		return column ? [{ column, index }] : [];
	});
}

/** CSV columns that are not imported and should be reported as such. */
export function unmatchedIndexes(source: ImportSource, assignment: ImportTarget[]): number[] {
	return source.header.flatMap((_, index) =>
		assignment[index] === null && source.readonly[index] === null && !source.blank[index]
			? [index]
			: []
	);
}

/** CSV columns the user assigned to the ID although their header is not `id`. */
export function handPickedIdIndexes(header: string[], assignment: ImportTarget[]): number[] {
	return header.flatMap((cell, index) =>
		assignment[index] === 'id' && cell.trim() !== 'id' ? [index] : []
	);
}

/** Parse a CSV file's text; null when it has no rows at all. */
export function parseImportSource(text: string, columns: Columns): ImportSource | null {
	const parsed = parseCsv(text);
	if (parsed.length === 0) return null;
	const [header, ...rows] = parsed;
	return {
		header,
		rows,
		blank: header.map(
			(cell, index) => cell.trim() === '' && rows.every((row) => (row[index] ?? '').trim() === '')
		),
		readonly: readonlyMatches(header, columns)
	};
}
