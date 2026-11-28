/**
 * Paging decisions for `BantoGrid`'s `pageSize` / `page` (#1070), kept pure:
 * the component slices the filtered + sorted rows with these and reports the
 * result to the host, which owns `page` and draws the pager.
 */

/** What `onPageInfoChange` reports. */
export interface GridPageInfo {
	/** Pages of `pageSize` rows; 0 when no row is listed. 1 (or 0) while paging is suspended by `groupBy`. */
	pageCount: number;
	/** Rows after the filters, on all pages. */
	rowCount: number;
}

/** Rows per page as a whole number of 1 or more, or null when the prop does not ask for paging. */
export function normalizePageSize(pageSize: number | undefined): number | null {
	if (pageSize === undefined || !Number.isFinite(pageSize)) return null;
	const size = Math.floor(pageSize);
	return size >= 1 ? size : null;
}

/** Pages needed for `rowCount` rows; `pageSize` null = everything on one page. 0 rows = 0 pages. */
export function pageCountOf(rowCount: number, pageSize: number | null): number {
	if (rowCount <= 0) return 0;
	return pageSize === null ? 1 : Math.ceil(rowCount / pageSize);
}

/** `page` (1-based) brought into 1..pageCount; 1 when there is no page or the value is not a number. */
export function clampPage(page: number, pageCount: number): number {
	const floored = Number.isFinite(page) ? Math.floor(page) : 1;
	return Math.min(Math.max(1, pageCount), Math.max(1, floored));
}
