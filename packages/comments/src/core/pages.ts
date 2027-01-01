/**
 * The list of one record's comments as the panel holds it: newest first,
 * one row per id.
 */
import type { CommentPage, CommentRow } from '../types';

/**
 * A write of this panel that a list read in flight may not have seen. A `put`
 * replaces an older version of its comment and adds nothing: in which order
 * the server did the write and read the list is not known here, so a comment
 * the list does not have may be deleted again.
 */
export type LocalWrite = { type: 'put'; row: CommentRow } | { type: 'remove'; id: number };

/** `row` in its place; an entry of the same id stays when it is not older. */
export function putRow(rows: CommentRow[], row: CommentRow): CommentRow[] {
	const at = rows.findIndex((entry) => entry.id === row.id);
	if (at >= 0) {
		if (rows[at].version >= row.version) return rows;
		return rows.map((entry, index) => (index === at ? row : entry));
	}
	const after = rows.findIndex((entry) => entry.id < row.id);
	return after < 0 ? [...rows, row] : [...rows.slice(0, after), row, ...rows.slice(after)];
}

export function removeRow(rows: CommentRow[], id: number): CommentRow[] {
	return rows.some((row) => row.id === id) ? rows.filter((row) => row.id !== id) : rows;
}

/** What a list read returned, with the writes made while it was on its way. */
export function applyLocal(rows: CommentRow[], writes: LocalWrite[]): CommentRow[] {
	return writes.reduce((list, write) => {
		if (write.type === 'remove') return removeRow(list, write.id);
		if (!list.some((row) => row.id === write.row.id)) return list;
		return putRow(list, write.row);
	}, rows);
}

/** The id to ask the next page with: the oldest row's. */
export function oldestId(rows: CommentRow[]): number | undefined {
	return rows.reduce<number | undefined>(
		(oldest, row) => (oldest === undefined || row.id < oldest ? row.id : oldest),
		undefined
	);
}

/** `rows` with the rows of an older page that it does not have yet. */
export function mergeOlder(
	rows: CommentRow[],
	older: CommentRow[]
): { rows: CommentRow[]; added: CommentRow[] } {
	const known = new Set(rows.map((row) => row.id));
	const added = older.filter((row) => !known.has(row.id));
	if (added.length === 0) return { rows, added };
	return { rows: [...rows, ...added].sort((a, b) => b.id - a.id), added };
}

/**
 * Reads from the newest comment down to `through` (an id that was on screen),
 * so that a list with older pages loaded can be replaced in one step. Without
 * `through`: the first page only.
 */
export async function readThrough(
	list: (before?: number) => Promise<CommentPage>,
	through?: number
): Promise<CommentPage> {
	let rows: CommentRow[] = [];
	let before: number | undefined;
	for (;;) {
		const page = await list(before);
		rows = mergeOlder(rows, page.rows).rows;
		const cursor = oldestId(page.rows);
		// An empty page ends the list whatever it says, and so does a page that
		// does not move the cursor: the loop must end.
		if (cursor === undefined || (before !== undefined && cursor >= before)) {
			return { rows, hasMore: false };
		}
		if (!page.hasMore || through === undefined || cursor <= through) {
			return { rows, hasMore: page.hasMore };
		}
		before = cursor;
	}
}
