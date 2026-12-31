/**
 * Wire types for @banto/admin-core.
 *
 * `SortState`/`FilterState` mirror both `@banto/grid-svelte`'s src/types.ts
 * and the Rust types in `crates/banto-core/src/params.rs` field-for-field,
 * so the same shapes flow client grid -> DataProvider -> (Phase B) Rust
 * without conversion. admin-core intentionally does NOT import from
 * grid-svelte (UI-agnostic core, spec §3) — keep these three definitions in
 * sync by hand.
 */

export type SortDirection = 'asc' | 'desc';

export interface SortState {
	field: string;
	direction: SortDirection;
}

export type FilterOp =
	| 'eq'
	| 'ne'
	| 'lt'
	| 'lte'
	| 'gt'
	| 'gte'
	| 'contains'
	| 'starts_with'
	| 'in'
	| 'is_null'
	| 'not_null'
	/**
	 * Half-open range `[from, to)` (date-time-pickers §5.9, D12): the value is
	 * `[from | null, to | null]`, matched as text (`from <= v && v < to`); a
	 * `null` end drops that side. Mirrors Rust's `FilterOp::Between`.
	 */
	| 'between';

export interface FilterState {
	field: string;
	op: FilterOp;
	value: unknown;
}

/** Offset-based pagination, mirrors `crates/banto-core/src/params.rs::Pagination`. */
export interface Pagination {
	offset: number;
	limit: number;
}

/** Parameters for `DataProvider.getList` (spec §3.2). */
export interface ListParams {
	pagination?: Pagination;
	sort: SortState[];
	filters: FilterState[];
	/**
	 * Quick search (Issue #555): a row matches when ANY of the resource's text
	 * columns contains the term, case-insensitively; ANDed with `filters`. A
	 * folded column (#1357) compares the value and the term with spelling
	 * variants folded away instead, lowercasing only ASCII and full-width
	 * `A`-`Z`; its `contains` / `starts_with` filters do too. The
	 * term is trimmed, and a missing, empty or whitespace-only one is no search.
	 * Which columns are text, and which are folded, is the server's call
	 * (`ColumnMap::text_column` / `folded_text_column` in banto-storage;
	 * `InMemorySeed.searchFields` / `foldedFields` here). Mirrors
	 * `crates/banto-core/src/params.rs::ListParams::search`; the shared cases are
	 * `crates/banto-storage/testdata/list-search-parity.json` and
	 * `list-search-fold-parity.json`.
	 */
	search?: string;
}

/** Result envelope for `DataProvider.getList`. */
export interface ListResult<T> {
	rows: T[];
	totalCount: number;
}
