/**
 * Reads EVERY row the conditions match, page by page: the CSV export (#1325) and
 * the daily report (#1324).
 *
 * The pages line up because the order is total: banto-storage and the InMemory
 * provider break ties on the sort columns by the unique key (#243), and an
 * unsorted list is ordered by it.
 *
 * Rows can still move while they are read. Each page starts one row BEFORE the
 * end of the previous one: if that row is not the same, rows were inserted or
 * deleted before the boundary (even when the count stayed equal). Together with
 * "the collected ids must equal the last `totalCount`", a move seen this way is
 * not returned: it is read once more, then given up (`changed`).
 *
 * This is NOT a snapshot of one moment. A change inside the range already read
 * goes unnoticed: an equal number of rows added and deleted there (the boundary
 * row and the count stay), or a row updated after its page was read.
 */
import type { ListParams, ListResult } from '@banto/admin-core';
import { ROW_READ_LIMIT } from './rowLimit';

export type ReadAllRowsResult<Row> =
	| { kind: 'ok'; rows: Row[] }
	/** The data moved during both reads: there are no rows to use. */
	| { kind: 'changed' }
	/** `isActive` turned false (screen left, session changed, read replaced): say and save nothing. */
	| { kind: 'stopped' };

export interface ReadAllRowsOptions {
	/** Rows asked for per request (2 or more). */
	pageSize?: number;
	/** Asked before and after every request. */
	isActive?: () => boolean;
}

/** A failing request rejects: there is no partial result. */
export async function readAllRows<Row extends { id?: unknown }>(
	getList: (params: ListParams) => Promise<ListResult<Row>>,
	conditions: Omit<ListParams, 'pagination'>,
	options: ReadAllRowsOptions = {}
): Promise<ReadAllRowsResult<Row>> {
	const first = await readOnce(getList, conditions, options);
	return first.kind === 'changed' ? readOnce(getList, conditions, options) : first;
}

async function readOnce<Row extends { id?: unknown }>(
	getList: (params: ListParams) => Promise<ListResult<Row>>,
	conditions: Omit<ListParams, 'pagination'>,
	{ pageSize = ROW_READ_LIMIT, isActive = () => true }: ReadAllRowsOptions
): Promise<ReadAllRowsResult<Row>> {
	const byId = new Map<unknown, Row>();
	let offset = 0;
	let lastId: unknown;
	let firstTotal: number | undefined;
	for (;;) {
		if (!isActive()) return { kind: 'stopped' };
		const { rows, totalCount } = await getList({
			...conditions,
			pagination: { offset, limit: pageSize }
		});
		if (!isActive()) return { kind: 'stopped' };
		firstTotal ??= totalCount;
		if (offset > 0 && rows[0]?.id !== lastId) return { kind: 'changed' };
		const before = byId.size;
		for (const row of rows) byId.set(row.id, row);
		const end = offset + rows.length;
		if (rows.length === 0 || end >= totalCount) {
			return byId.size === totalCount
				? { kind: 'ok', rows: [...byId.values()] }
				: { kind: 'changed' };
		}
		// No new row (a page that does not move on), or a set that keeps growing
		// faster than it is read: stop instead of looping.
		if (byId.size === before || byId.size > firstTotal + pageSize) return { kind: 'changed' };
		lastId = rows[rows.length - 1].id;
		offset = end - 1; // one row of overlap
	}
}

/**
 * The selected rows out of what an export just read (#1354), in the list's order.
 *
 * `missing` counts the selected ids that are not among them: deleted since the
 * selection, or no longer matching the list's conditions. Ids are compared as
 * text: a row's `id` and the grid's `RowId` may be a number or a string.
 */
export function pickSelectedRows<Row extends { id?: unknown }>(
	rows: readonly Row[],
	selectedIds: readonly (string | number)[]
): { rows: Row[]; missing: number } {
	const wanted = new Set(selectedIds.map(String));
	const picked = rows.filter((row) => wanted.has(String(row.id)));
	return { rows: picked, missing: wanted.size - picked.length };
}
