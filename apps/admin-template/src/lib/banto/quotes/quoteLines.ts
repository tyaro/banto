/**
 * The pure part of the line-items sample (#1360): the value of a quote's
 * `lines` in the form, its check before a save, totals, and what the row
 * buttons do. No Svelte and no messages of its own beyond the field errors.
 *
 * A line keeps the keys and the order it was read with (`id`, `description`,
 * `quantity`, `unitPrice`): the unsaved-changes check compares JSON text, so
 * typing a value back must give the same text again.
 */
import * as m from '#lib/paraglide/messages.js';

/** The limits of `core/src/quotes.rs`; the server checks them again. */
export const MAX_LINES = 200;
export const MAX_DESCRIPTION_LENGTH = 80;
export const MAX_QUANTITY = 9_999;
export const MAX_UNIT_PRICE = 9_999_999;

/**
 * One line as the form holds it. `quantity` / `unitPrice`: a number, `null`
 * for an emptied input, or the typed text while it is not a whole number (kept
 * so the input is not rewritten; `validateLines` stops it from being sent).
 */
export interface LineValue {
	/** Absent on a line that has not been saved yet. */
	id?: number;
	description: string;
	quantity: number | string | null;
	unitPrice: number | string | null;
}

export type NumberField = 'quantity' | 'unitPrice';
export type LineField = 'description' | NumberField;

export const LINE_FIELDS: readonly LineField[] = ['description', 'quantity', 'unitPrice'];

export function emptyLine(): LineValue {
	return { description: '', quantity: null, unitPrice: null };
}

/** The lines of a value of the form (`undefined` on a create form: none). */
export function rowsOf(value: unknown): LineValue[] {
	return Array.isArray(value) ? (value as LineValue[]) : [];
}

const INTEGER_TEXT = /^-?\d+$/;

/** What the text of a number input means (see {@link LineValue}). */
export function parseNumberText(text: string): number | string | null {
	const trimmed = text.trim();
	if (trimmed === '') return null;
	if (!INTEGER_TEXT.test(trimmed)) return text;
	const value = Number(trimmed);
	return Number.isSafeInteger(value) ? value + 0 : text;
}

/** A value as the text of its input. */
export function numberText(value: unknown): string {
	return value === null || value === undefined ? '' : String(value);
}

/** `quantity * unitPrice`; a line that is not two numbers counts as 0. */
export function lineAmount(line: LineValue): number {
	const { quantity, unitPrice } = line;
	return typeof quantity === 'number' && typeof unitPrice === 'number' ? quantity * unitPrice : 0;
}

export function totalOf(value: unknown): number {
	return rowsOf(value).reduce((sum, line) => sum + lineAmount(line), 0);
}

/** The same lines, in the same order, with the same ids and contents. */
export function sameLines(a: unknown, b: unknown): boolean {
	const left = rowsOf(a);
	const right = rowsOf(b);
	return (
		left.length === right.length &&
		left.every((line, index) => {
			const other = right[index]!;
			return line.id === other.id && LINE_FIELDS.every((field) => line[field] === other[field]);
		})
	);
}

/** As Rust's `str::trim` (Unicode `White_Space`), which differs from JS `trim` at U+0085 / U+FEFF. */
function trimmedLength(text: string): number {
	return text.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '').length;
}

function descriptionError(description: string): string | null {
	const length = trimmedLength(description);
	if (length === 0) return m['validation.required']();
	// UTF-16 code units, as the server counts.
	if (length > MAX_DESCRIPTION_LENGTH) {
		return m['validation.maxLength']({ max: MAX_DESCRIPTION_LENGTH });
	}
	return null;
}

function numberError(value: unknown, max: number): string | null {
	if (value === null || value === undefined || value === '') return m['validation.required']();
	// Text of digits too large for a number is out of range, not "not a whole number".
	const number =
		typeof value === 'string' && INTEGER_TEXT.test(value.trim()) ? Number(value) : value;
	if (typeof number !== 'number' || !Number.isInteger(number)) {
		return m['validation.integer']();
	}
	if (number < 0) return m['validation.min']({ min: 0 });
	if (number > max) return m['validation.max']({ max });
	return null;
}

/** The check before a save: the server's ranges, under the server's names. */
export function validateLines(value: unknown): Record<string, string> {
	const rows = rowsOf(value);
	if (rows.length > MAX_LINES) return { lines: m['quotes.linesMax']({ max: MAX_LINES }) };
	const errors: Record<string, string> = {};
	rows.forEach((line, index) => {
		const found: Record<LineField, string | null> = {
			description: descriptionError(line.description ?? ''),
			quantity: numberError(line.quantity, MAX_QUANTITY),
			unitPrice: numberError(line.unitPrice, MAX_UNIT_PRICE)
		};
		for (const field of LINE_FIELDS) {
			const message = found[field];
			if (message) errors[`lines.${index}.${field}`] = message;
		}
	});
	return errors;
}

function withoutId(line: LineValue): LineValue {
	const copy = { ...line };
	delete copy.id;
	return copy;
}

/**
 * This form's lines as they are re-sent over the other person's record: a
 * line they no longer have is sent as a new one (an unknown `id` is refused).
 */
export function rebaseLines(mine: unknown, theirs: unknown): unknown {
	if (!Array.isArray(mine) || !Array.isArray(theirs)) return mine;
	const kept = new Set(rowsOf(theirs).map((line) => line.id));
	return rowsOf(mine).map((line) =>
		line.id === undefined || kept.has(line.id) ? line : withoutId(line)
	);
}

/** The lines a duplicated quote starts with: all of them new. */
export function duplicateLines(value: unknown): LineValue[] {
	return rowsOf(value).map(withoutId);
}

export function addRow(rows: readonly LineValue[]): LineValue[] {
	return rows.length >= MAX_LINES ? [...rows] : [...rows, emptyLine()];
}

export function setRowField(
	rows: readonly LineValue[],
	index: number,
	field: LineField,
	value: number | string | null
): LineValue[] {
	return rows.map((line, at) => (at === index ? { ...line, [field]: value } : line));
}

export function removeRow<T>(rows: readonly T[], index: number): T[] {
	return rows.filter((_, at) => at !== index);
}

/** Swap the row with its neighbour (`delta` -1 up, 1 down); unchanged at an edge. */
export function moveRow<T>(rows: readonly T[], index: number, delta: -1 | 1): T[] {
	const next = [...rows];
	const to = index + delta;
	if (index < 0 || index >= rows.length || to < 0 || to >= rows.length) return next;
	[next[index], next[to]] = [next[to]!, next[index]!];
	return next;
}

/** `lines.<index>.<field>` -> its parts, or `null` for any other name. */
export function parseLineError(name: string): { index: number; field: LineField } | null {
	const match = /^lines\.(\d+)\.(description|quantity|unitPrice)$/.exec(name);
	return match ? { index: Number(match[1]), field: match[2] as LineField } : null;
}

/**
 * The errors after the rows changed place: each row error moves to
 * `newIndex(oldIndex)`, or goes with its row (`null`). `keepOthers`: whether
 * the errors that name no row (`lines`) stay.
 */
export function moveLineErrors(
	errors: Readonly<Record<string, string>>,
	newIndex: (index: number) => number | null,
	keepOthers: boolean
): Record<string, string> {
	const next: Record<string, string> = {};
	for (const [name, message] of Object.entries(errors)) {
		const match = /^lines\.(\d+)(\..*)?$/.exec(name);
		if (!match) {
			if (keepOthers) next[name] = message;
			continue;
		}
		const index = newIndex(Number(match[1]));
		if (index !== null) next[`lines.${index}${match[2] ?? ''}`] = message;
	}
	return next;
}
