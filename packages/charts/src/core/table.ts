/**
 * Data behind the charts' table view (#1350, docs/design/chart-table-design.md):
 * column / row models, row keys and paging. Pure TS, no DOM.
 *
 * A model builds rows on demand: `row(i)` runs the chart's formatters, and the
 * view only asks for the rows of the page it shows.
 */

/** A page holds at most this many rows ... */
export const TABLE_PAGE_ROWS = 500;
/** ... and at most this many cells (at least one row). */
export const TABLE_PAGE_CELLS = 2000;
/** With more series than this, `seriesTable` lists one row per (x, series). */
export const TABLE_WIDE_SERIES = 20;

export interface TableColumn {
	label: string;
	/** Right-aligned, tabular digits. */
	numeric?: boolean;
}

/**
 * A snapshot: `rowKey` / `row` read only data and formatters taken when the
 * model was built (copy `$derived` / prop values into locals), never live state.
 * The view keeps an old model while updates are paused.
 */
export interface TableModel {
	columns: readonly TableColumn[];
	rowCount: number;
	/** Identity of a row across data updates. */
	rowKey: (index: number) => string;
	/** Formatted cells of a row, one per column; the first is the row header. */
	row: (index: number) => string[];
}

function valueKey(value: unknown): string | null {
	if (value instanceof Date) return `date:${value.getTime()}`;
	if (value !== null && (typeof value === 'object' || typeof value === 'function')) return null;
	return `${typeof value}:${String(value)}`;
}

/**
 * Row keys from the horizontal-axis values. A value that several rows share (or
 * that has no stable text, e.g. a plain object) falls back to the row's data
 * index (`indexOf`, for charts that leave some data rows out).
 */
export function tableRowKeys(
	values: readonly unknown[],
	indexOf: (index: number) => number = (i) => i
): (index: number) => string {
	const keys = values.map(valueKey);
	const uses = new Map<string, number>();
	for (const key of keys) {
		if (key !== null) uses.set(key, (uses.get(key) ?? 0) + 1);
	}
	return (i) => {
		const key = keys[i];
		return key !== null && uses.get(key) === 1 ? key : `index:${indexOf(i)}`;
	};
}

export interface SeriesTableOptions {
	/** Raw horizontal-axis values, one per data row. */
	x: readonly unknown[];
	formatX: (value: unknown) => string;
	series: readonly { id: string; label: string }[];
	/** Formatted value of one series at one data row. */
	cell: (seriesIndex: number, rowIndex: number) => string;
	xHeader: string;
	/** Column headers of the long form. */
	seriesHeader: string;
	valueHeader: string;
	/** A total per x: a last column, or a last row of each x in the long form. */
	total?: { label: string; cell: (rowIndex: number) => string };
}

/** One column per series; above `TABLE_WIDE_SERIES`, the long form "x, series, value". */
export function seriesTable(o: SeriesTableOptions): TableModel {
	const { x, formatX, cell, total } = o;
	const series = o.series.map(({ id, label }) => ({ id, label }));
	const xKey = tableRowKeys(x);
	const count = series.length;
	if (count <= TABLE_WIDE_SERIES) {
		return {
			columns: [
				{ label: o.xHeader },
				...series.map((s) => ({ label: s.label, numeric: true })),
				...(total ? [{ label: total.label, numeric: true }] : [])
			],
			rowCount: count === 0 ? 0 : x.length,
			rowKey: xKey,
			row: (r) => [
				formatX(x[r]),
				...series.map((_, s) => cell(s, r)),
				...(total ? [total.cell(r)] : [])
			]
		};
	}
	const perX = total ? count + 1 : count;
	return {
		columns: [
			{ label: o.xHeader },
			{ label: o.seriesHeader },
			{ label: o.valueHeader, numeric: true }
		],
		rowCount: x.length * perX,
		// The total row's key has no series id, so it can't meet a series' key.
		rowKey: (i) => {
			const key = xKey(Math.floor(i / perX));
			return JSON.stringify(i % perX < count ? [key, series[i % perX].id] : [key]);
		},
		row: (i) => {
			const r = Math.floor(i / perX);
			const s = i % perX;
			return s < count
				? [formatX(x[r]), series[s].label, cell(s, r)]
				: [formatX(x[r]), total!.label, total!.cell(r)];
		}
	};
}

export function tablePageSize(columnCount: number): number {
	const byCells = Math.floor(TABLE_PAGE_CELLS / Math.max(1, columnCount));
	return Math.max(1, Math.min(TABLE_PAGE_ROWS, byCells));
}

export function tablePageCount(rowCount: number, pageSize: number): number {
	return Math.max(1, Math.ceil(rowCount / pageSize));
}

/** Row range `[start, end)` of a page. */
export function tablePageRange(page: number, pageSize: number, rowCount: number): [number, number] {
	const start = Math.min(page * pageSize, rowCount);
	return [start, Math.min(start + pageSize, rowCount)];
}

/**
 * The page to show after the page count changed: someone on the last page stays
 * on the last page, others keep their page number, clamped to the new last one.
 * A single page counts as "the last page" only for a table that opens at the end
 * (`followSinglePage`); one that opens at the start stays at the start.
 */
export function nextTablePage(
	page: number,
	previousCount: number,
	count: number,
	followSinglePage: boolean
): number {
	const onLast = page >= previousCount - 1 && (previousCount > 1 || followSinglePage);
	return onLast ? count - 1 : Math.min(page, count - 1);
}
