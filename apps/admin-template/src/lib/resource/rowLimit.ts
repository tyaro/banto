/**
 * The most rows one `getList` read asks for (#1325). Screens that load a set once
 * (the client-mode list, the dashboard, the report and chart samples) read at most
 * this many and MUST say so when the server holds more (`rowsTruncated`). The CSV
 * export reads in pages of this size instead (`exportRows.ts`).
 */
export const ROW_READ_LIMIT = 20_000;

/**
 * Did a read leave rows out? `readRows` is the count BEFORE anything narrows the
 * rows in the browser: narrowing is not a truncation.
 */
export function rowsTruncated(totalCount: number, readRows: number): boolean {
	return totalCount > readRows;
}
