/**
 * Public types for @banto/grid-svelte.
 *
 * `SortState` / `FilterOp` / `FilterState` mirror the Rust types in
 * `crates/banto-core/src/params.rs` field-for-field so the same
 * client-side state can later drive server mode (spec §4.1, §10) without a
 * shape change. Keep these two definitions in sync by hand.
 */
import type { Snippet } from 'svelte';
import type { ColumnPin } from './core/pinning';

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

/**
 * What FilterPopover offers for a column: text / number operators, or a
 * day range (`between`) for a column of canonical dates (`date`) or dates
 * and times (`datetime`) - date-time-pickers §5.9.
 */
export type FilterType = 'text' | 'number' | 'date' | 'datetime';

/** Built-in per-group aggregate functions for a column (spec §4.3, client mode only). */
export type AggregateKind = 'sum' | 'avg' | 'count';

/**
 * Built-in cell editor kinds (spec §4.5). `time` edits a canonical `HH:mm`,
 * `datetime` a canonical `YYYY-MM-DDTHH:mm` (date-time-pickers §5.1, PR-5).
 */
export type CellEditorType =
	'text' | 'number' | 'date' | 'time' | 'datetime' | 'select' | 'checkbox';

/**
 * One committed (or about-to-be-committed) cell edit, passed to
 * `onCellEdit`/`onRangePaste` (spec §4.5). `value` is already parsed to the
 * editor's native type (number for 'number', boolean for 'checkbox', string
 * otherwise); `oldValue` is the raw value read via the column's accessor
 * before the edit.
 */
export interface CellEdit<TRow> {
	row: TRow;
	rowId: string | number;
	field: string;
	value: unknown;
	oldValue: unknown;
	/**
	 * Inline edits only: the row as displayed when the edit session opened.
	 * `row` is re-read at commit time (it may already carry someone else's
	 * update that arrived while the editor was open); `baseRow` is what the
	 * user's draft was based on, e.g. for an optimistic-lock version. Absent
	 * on `onRangePaste` edits, whose `row` is read at paste time.
	 */
	baseRow?: TRow;
}

/**
 * Normalized, inclusive rectangular selection, expressed as row indices into
 * the current (filtered+sorted) row array and field indices into the
 * current column *display* order (spec §4.5). Shared by `CellSelection`
 * (src/selection.svelte.ts) and `core/clipboard.ts`.
 */
export interface CellRange {
	rowStart: number;
	rowEnd: number;
	fieldStart: number;
	fieldEnd: number;
}

/** Built-in cell drawing of `GridColumn.renderer` (#713). */
export type CellRenderer = 'badge' | 'progress' | 'boolean' | 'link';

/** Role colour of `GridColumn.tone` (#713), mapped to the theme's state tokens. */
export type CellTone = 'success' | 'warning' | 'danger' | 'info' | 'neutral';

export interface GridColumn<TRow> {
	/** Stable identifier; used as SortState.field / FilterState.field. */
	id: string;
	header: string;
	accessor: keyof TRow | ((row: TRow) => unknown);
	/** Width in px. Default 150. */
	width?: number;
	/** Default 60. */
	minWidth?: number;
	maxWidth?: number;
	/** Default true. */
	resizable?: boolean;
	/** Default true. */
	sortable?: boolean;
	/** Default false. */
	filterable?: boolean;
	/**
	 * Default 'text'; controls which ops FilterPopover offers. `date` /
	 * `datetime` offer a day range (`between`) and also make the client sort
	 * and filter compare the values as text (canonical strings sort in time
	 * order, §5.9).
	 */
	filterType?: FilterType;
	/**
	 * Default false. Compare this column with spelling variants folded away
	 * (#1357): the quick search (`searchRows`) and the `contains` /
	 * `starts_with` filters apply the same folding to the value and the term,
	 * so half-width and full-width, and hiragana and katakana, find each other.
	 * Only ASCII and full-width `A`-`Z` lose their case (`É` and `é` stay two
	 * letters), and a `null` value never matches. `eq`, `in`, `between` and
	 * sorting are unchanged. Client mode only: a server-mode list is searched
	 * by the server, so give the same column `ColumnMap::folded_text_column`
	 * there. The quick search still looks in text columns only (`filterType`).
	 */
	searchFold?: boolean;
	align?: 'left' | 'right' | 'center';
	format?: (value: unknown, row: TRow) => string;
	/**
	 * The name of one filter value of a column of choices, shown in the
	 * applied-filter chips (`FilterChips`) for `eq` / `ne` / `in`. `value` is
	 * the filter's value, which may be the option's value as text. Return
	 * `undefined` to show the value as it is. Without this, the chips look the
	 * value up in `editorOptions`. `columnsFromSchema` sets it for `select` /
	 * `radio` / `multiselect` fields.
	 */
	filterValueLabel?: (value: unknown) => string | undefined;
	comparator?: (a: unknown, b: unknown) => number;
	/** Default false. Function form lets editability depend on the row (spec §4.5). */
	editable?: boolean | ((row: TRow) => boolean);
	/** Default 'text'. */
	editor?: CellEditorType;
	/** Options for `editor: 'select'`. */
	editorOptions?: { value: string | number; label: string }[];
	/**
	 * `editor: 'date'` / `'time'` / `'datetime'` (date-time-pickers §5.6 /
	 * §5.8): the earliest / latest value the picker offers (canonical
	 * `YYYY-MM-DD` / `HH:mm` / `YYYY-MM-DDTHH:mm`, inclusive), the days it
	 * refuses (date / datetime) and the minutes between listed times (time /
	 * datetime). Display hints for the picker (and the native input's
	 * `min` / `max` / `step`) only - `validate` is what rejects a committed
	 * value (`columnsFromSchema` sets both from the schema field).
	 */
	editorMin?: string;
	editorMax?: string;
	isDateDisabled?: (date: string) => boolean;
	editorStep?: number;
	/** Column-level validator; return a Japanese error message, or null when valid. */
	validate?: (value: unknown, row: TRow) => string | null;
	/**
	 * Minimal cellRenderer escape hatch (the `cellRenderer` mentioned in spec
	 * §4.1): returns display text and an optional link href, rendered as an
	 * `<a>` when `href` is present. A column defining `cell` is never
	 * editable regardless of `editable` (see `isColumnEditable` in
	 * `core/edit.ts`), so its rendered link/text and an inline editor can
	 * never both apply to the same cell.
	 */
	cell?: (row: TRow) => { text: string; href?: string };
	/**
	 * Built-in way to draw the cell (#713). Precedence: `render` (snippet) >
	 * `cell` > `renderer` > plain text. A value that cannot be drawn that way
	 * (non-numeric `progress`, non-boolean `boolean`, `link` without a safe
	 * `href`) falls back to its text.
	 *
	 * - `badge`: the formatted value as a small pill; colour from `tone`
	 *   (neutral when none).
	 * - `progress`: a number as a bar plus a label. The value is divided by
	 *   `progressMax` (default 1, so 0..1) and clamped to 0..1; the label is
	 *   `format`'s result or else the rounded percentage. The bar is a
	 *   `progressbar` (valuenow 0..100) whose value text is the label.
	 * - `boolean`: a check mark for true, blank for false, with the
	 *   `booleanTrue` / `booleanFalse` message as its text for screen readers.
	 * - `link`: the formatted value as an `<a>` to `href(row)` (http(s),
	 *   mailto, tel or a relative URL only). Use `cell` instead when the text
	 *   itself depends on the row.
	 *
	 * Editability (`isColumnEditable`): the renderer only draws the cell at
	 * rest and the inline editor replaces it while editing, so `badge` /
	 * `progress` / `boolean` follow `editable` unchanged. `link` is never
	 * editable, like `cell` (an `<a>` and an editor cannot share a cell).
	 * Copy and CSV export use the raw value, exactly as without a renderer.
	 */
	renderer?: CellRenderer;
	/** `renderer: 'progress'`: the value that means 100%. Default 1. Ignored unless it is > 0. */
	progressMax?: number;
	/** `renderer: 'link'`: the link target for a row (see `renderer`). */
	href?: (row: TRow) => string;
	/**
	 * Conditional format (#713): a role colour for a cell from its value;
	 * `null` means none. Colours come from the theme's state tokens
	 * (`--banto-success` etc.; a badge uses the `-tint` pair), never raw
	 * values. Applies to plain text, `cell` and every `renderer`; not to a
	 * `render` snippet, which owns its own look. The role is also exposed as
	 * `data-tone` on the cell. Colour alone should not carry meaning, so pair
	 * it with text (`format`, a badge label).
	 */
	tone?: (value: unknown, row: TRow) => CellTone | null;
	/**
	 * Custom cell content (#591): the snippet is rendered in the cell in
	 * place of the value - e.g. a small "open" button at the start of the
	 * row. Like `cell`, a column with `render` is never editable. When the
	 * cell is the active one, Enter / Space click its first button or link
	 * (the keyboard path of the same control). The control should stop the
	 * `click` / `dblclick` from bubbling so the row's own click handling
	 * (`onRowClick` of a read-only grid, the double-click) does not also run.
	 * Takes precedence over `cell`.
	 */
	render?: Snippet<[TRow]>;
	/**
	 * Per-group aggregate shown as a chip in the group header row (spec
	 * §4.3, client mode grouping only - a later milestone wires the server
	 * mode SQL GROUP BY equivalent). 'sum'/'avg' coerce each row's value to a
	 * number (skipping non-numeric values); 'count' is the group's row
	 * count regardless of this column's values; the function form receives
	 * every row's raw accessor value plus the row itself and returns the
	 * already-formatted display string.
	 */
	aggregate?: AggregateKind | ((values: unknown[], rows: TRow[]) => string);
	/**
	 * Whether this column may be offered as a group-by candidate (spec
	 * §4.3). Default true. Purely informational: BantoGrid itself does not
	 * read this flag anywhere - it exists only for the caller's own group-by
	 * picker UI (e.g. a <select>) to filter its option list against.
	 */
	groupable?: boolean;
	/**
	 * Default false: the column starts hidden (spec §4.4 "列の表示/非表示
	 * 切り替え"). Lets a definition exist without occupying screen width -
	 * internal ids, auto-numbered codes, anything "rarely read but
	 * occasionally needed" - instead of the caller dropping the column from
	 * the array entirely (which also drops the user's ability to bring it
	 * back).
	 *
	 * This is the INITIAL value only: `GridState` seeds `hidden` from it and
	 * owns live visibility from then on (`setColumnHidden`/
	 * `toggleColumnHidden`, persisted through `serialize()`). Reading
	 * `column.hidden` to decide whether a column renders is therefore always
	 * wrong - ask `GridState.isHidden(id)`, or iterate
	 * `GridState.orderedColumns`, which already excludes hidden columns.
	 */
	hidden?: boolean;
	/**
	 * `'left'`: the column starts pinned to the left edge (#713) - it is shown
	 * ahead of every unpinned column and stays in place while the rest scroll
	 * sideways, with a shadow on the boundary once the grid is scrolled. With
	 * `selectable`, the checkbox column is pinned too, before the pinned
	 * columns. Drag-reorder keeps a column inside its zone.
	 *
	 * Like `hidden`, this is the INITIAL value only: `GridState` seeds
	 * `pinned` from it and owns the live state (`setColumnPinned`/
	 * `toggleColumnPinned`/`isPinned`, persisted through `serialize()`).
	 */
	pinned?: ColumnPin;
}

/** What BantoGrid's `bulkActions` snippet receives (#713). */
export interface GridBulkActionsContext {
	/** Ids (`getRowId`) of the selected rows, in the order they were selected. */
	ids: (string | number)[];
	/** Clears the selection (the bar goes away and focus returns to the grid). */
	clear: () => void;
	/**
	 * Server mode's "all matching" selection: every row the current filters
	 * match is selected, loaded or not. `ids` then still holds only the loaded
	 * rows that were selected when the mode was entered, so act on the filter
	 * conditions (`GridState.filters`, plus any search term the host keeps
	 * outside the grid) instead of `ids`. Always `false` in client mode.
	 */
	allMatching: boolean;
	/**
	 * How many rows the current filters match: `totalRows` in server mode
	 * (the loaded count when it is not given), the listed rows in client mode.
	 */
	matchingCount: number;
}

/** Resolved defaults applied on top of a user-supplied GridColumn. */
export const DEFAULT_COLUMN_WIDTH = 150;
export const DEFAULT_MIN_WIDTH = 60;

/** Shape persisted by GridState.serialize() (spec §4.4, §4.3). */
export interface SerializedGridState {
	sort: SortState[];
	filters: FilterState[];
	order: string[];
	widths: Record<string, number>;
	/** Ids of the columns currently hidden (spec §4.4). Ids absent here are visible. */
	hidden: string[];
	/**
	 * Ids of the columns pinned to the left (#713). Optional so that a payload
	 * saved before pinning still hydrates (the column definitions' `pinned`
	 * then apply); `serialize()` always writes it.
	 */
	pinned?: string[];
	/** Client-mode group-by column id, or null (spec §4.3). `collapsedGroups` is deliberately NOT persisted - it's ephemeral UI state. */
	groupBy: string | null;
}
