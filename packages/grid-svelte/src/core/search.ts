/**
 * The quick search of a client-mode list (Issue #555): the client side of
 * `ListParams.search`. A row matches when ANY text column (`filterType`
 * unset or `'text'`) contains the trimmed term, case-insensitively; a blank
 * term keeps every row. A column with `searchFold` compares the value and the
 * term folded instead (#1357, `search-fold.ts`). Must stay in sync with banto-storage's `push_search`
 * and the InMemory provider's `applySearch` (shared cases:
 * `crates/banto-storage/testdata/list-search-parity.json` and, for folded
 * columns, `list-search-fold-parity.json`).
 */
import { searchFold } from './search-fold';
import { getColumnValue } from './sort';
import type { GridColumn } from '../types';

/** The columns `searchRows` looks in: every column whose `filterType` is text (the default). */
export function searchableColumns<TRow>(columns: readonly GridColumn<TRow>[]): GridColumn<TRow>[] {
	return columns.filter((column) => (column.filterType ?? 'text') === 'text');
}

/** Keep the rows where a text column contains `search` (see the module doc). Returns `rows` itself for a blank term. */
export function searchRows<TRow>(
	rows: TRow[],
	search: string | undefined,
	columns: readonly GridColumn<TRow>[]
): TRow[] {
	const trimmed = search?.trim() ?? '';
	if (trimmed === '') return rows;
	const term = trimmed.toLowerCase();
	const foldedTerm = searchFold(trimmed);
	const text = searchableColumns(columns);
	return rows.filter((row) =>
		text.some((column) => {
			const value = getColumnValue(row, column);
			if (value === null || value === undefined) return false;
			return column.searchFold
				? searchFold(String(value)).includes(foldedTerm)
				: String(value).toLowerCase().includes(term);
		})
	);
}
