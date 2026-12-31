/**
 * In-memory DataProvider for playground/tests/mocks (spec §3.2). Keeps one
 * mutable row array per resource. Re-implements the grid's filter/sort
 * semantics (spec §4.3) rather than importing @banto/grid-svelte, since
 * admin-core must stay UI-agnostic.
 */
import { notFound, ProviderError, validation, type FieldError } from '../errors';
import { invalidate } from '../invalidate';
import { searchFold } from '../search-fold';
import type {
	DataProvider,
	DeleteManyResult,
	DeleteManyTarget,
	DeleteOneOptions,
	RestoreManyResult,
	UpdateManyRequest,
	UpdateManyResult
} from '../provider';
import type { FilterState, ListParams, ListResult, SortState } from '../types';

/** A row of a versioned resource (Issue #638): it holds a numeric `version`. */
function isVersioned(row: Record<string, unknown>): boolean {
	return typeof row.version === 'number';
}

/**
 * The server's optimistic-lock rule (Issue #638, `items.rs`'s
 * `check_version`): a `sent` version (not `undefined`/`null`) that differs
 * from the row's is a `conflict` carrying a copy of the current row. Rows of
 * a resource without a `version` are never checked.
 */
function checkVersion(row: Record<string, unknown>, sent: unknown): void {
	if (!isVersioned(row) || sent === undefined || sent === null) return;
	if (Number(sent) === row.version) return;
	throw new ProviderError({
		kind: 'conflict',
		message: '他の人が先にこのレコードを変更しました',
		current: { ...row }
	});
}

export interface InMemorySeed {
	rows: Record<string, unknown>[];
	/** Defaults to 'id'. */
	idField?: string;
	/**
	 * The text fields `ListParams.search` looks in (the InMemory side of
	 * banto-storage's `ColumnMap::text_column`, Issue #555). Defaults to every
	 * field that holds a string in some row - list them to leave out a field
	 * stored as text that is not free text (a `YYYY-MM-DD` date, for one).
	 */
	searchFields?: string[];
	/**
	 * The text fields compared with spelling variants folded away (#1357, the
	 * InMemory side of banto-storage's `ColumnMap::folded_text_column`): the
	 * quick search and the `contains` / `starts_with` filters on them apply the
	 * same folding to the value and the term. As on the server, a folded field
	 * is also a quick-search field, whether or not `searchFields` names it.
	 * Only ASCII and full-width `A`-`Z` lose their case (`É` and `é` stay two
	 * letters), and a `null` value never matches. `eq`, `in`, `between` and
	 * sorting are unchanged. Default: none.
	 */
	foldedFields?: string[];
	/**
	 * Issue #1361: deletes of this resource go to a trash kept in memory, the
	 * way the template server's `ItemsService::with_trash()` does - `deleteOne`
	 * reports a trash id (`DeleteOneOptions.onTrashed`), `deleteMany` answers
	 * `trashIds`, `restoreMany` brings the rows back, and `create` never hands
	 * out the id of a row that is in the trash. Default `false`: deletes drop
	 * the row and answer exactly as before.
	 */
	trash?: boolean;
	/**
	 * Issue #1362: what `updateMany` checks, standing in for the rules a real
	 * backend has (this provider knows no schema). Left out, any field but the
	 * id and `version` can be set and no value is checked.
	 */
	bulkUpdate?: {
		/** The only fields `changes` may name; another one is `bad_request`. */
		fields?: readonly string[];
		/**
		 * The rules of a single update, run on each row as it would be after
		 * the change. An error on a field of `changes` is reported on that
		 * field; otherwise the errors of the row are reported on `items`.
		 */
		validate?: (row: Record<string, unknown>) => FieldError[];
	};
}

export interface InMemoryDataProviderOptions {
	/** Simulated network latency in ms, so loading states are visible. Default 150. */
	latencyMs?: number;
}

function isNullish(value: unknown): boolean {
	return value === null || value === undefined;
}

/**
 * Must stay in sync with `packages/grid-svelte/src/core/filter.ts`'s
 * `toComparable` (KNOWN DRIFT, M5 fix: this was missing the `Date` branch).
 */
function toComparable(value: unknown): number {
	if (value instanceof Date) return value.getTime();
	if (typeof value === 'number') return value;
	if (typeof value === 'string') {
		const asNumber = Number(value);
		if (value.trim() !== '' && !Number.isNaN(asNumber)) return asNumber;
		const asDate = Date.parse(value);
		if (!Number.isNaN(asDate)) return asDate;
	}
	return NaN;
}

/**
 * `lt`/`lte`/`gt`/`gte`. Two strings that are not both numbers (dates,
 * times, date-times) compare as text by UTF-16 code unit, like banto-storage's
 * TEXT columns (PostgreSQL: `COLLATE "C"`; shared cases: `compare` in
 * `crates/banto-storage/testdata/filter-between-parity.json`) - never via
 * `Date.parse`, which reads a date as UTC but a date-time as local time.
 * Everything else keeps the numeric `toComparable` order. A NULL never matches.
 */
function compareOrder(value: unknown, operand: unknown): number | null {
	if (isNullish(value) || isNullish(operand)) return null;
	if (typeof value === 'string' && typeof operand === 'string') {
		const bothNumeric = [value, operand].every(
			(text) => text.trim() !== '' && !Number.isNaN(Number(text))
		);
		if (!bothNumeric) return value < operand ? -1 : value > operand ? 1 : 0;
	}
	const a = toComparable(value);
	const b = toComparable(operand);
	if (Number.isNaN(a) || Number.isNaN(b)) return null;
	return a < b ? -1 : a > b ? 1 : 0;
}

function looseEquals(a: unknown, b: unknown): boolean {
	if (a === b) return true;
	if (isNullish(a) || isNullish(b)) return false;
	return String(a) === String(b);
}

function matchOne(
	row: Record<string, unknown>,
	filter: FilterState,
	/** The folded operand of `contains` / `starts_with` on a folded field; else `undefined`. */
	foldedTerm: string | undefined
): boolean {
	const value = row[filter.field];
	switch (filter.op) {
		case 'eq':
			return looseEquals(value, filter.value);
		case 'ne':
			return !looseEquals(value, filter.value);
		case 'lt': {
			const order = compareOrder(value, filter.value);
			return order !== null && order < 0;
		}
		case 'lte': {
			const order = compareOrder(value, filter.value);
			return order !== null && order <= 0;
		}
		case 'gt': {
			const order = compareOrder(value, filter.value);
			return order !== null && order > 0;
		}
		case 'gte': {
			const order = compareOrder(value, filter.value);
			return order !== null && order >= 0;
		}
		case 'contains':
			// Like the server's `LIKE` on a folded column, NULL matches nothing.
			if (foldedTerm !== undefined) {
				return !isNullish(value) && searchFold(String(value)).includes(foldedTerm);
			}
			return String(value ?? '')
				.toLowerCase()
				.includes(String(filter.value ?? '').toLowerCase());
		case 'starts_with':
			if (foldedTerm !== undefined) {
				return !isNullish(value) && searchFold(String(value)).startsWith(foldedTerm);
			}
			return String(value ?? '')
				.toLowerCase()
				.startsWith(String(filter.value ?? '').toLowerCase());
		case 'in':
			return Array.isArray(filter.value) && filter.value.some((entry) => looseEquals(value, entry));
		case 'is_null':
			return isNullish(value);
		case 'not_null':
			return !isNullish(value);
		case 'between':
			return matchesBetween(value, filter.value);
		default:
			return true;
	}
}

/**
 * `between` (date-time-pickers §5.9): the half-open `[from, to)` compared as
 * text, a `null` end dropping that side, both `null` keeping every row.
 * Must stay in sync with `packages/grid-svelte/src/core/filter.ts`'s
 * `matchesBetween` and banto-storage's `push_between` (shared cases:
 * `crates/banto-storage/testdata/filter-between-parity.json`). A malformed
 * value matches nothing (the server answers it with a 400).
 */
function matchesBetween(value: unknown, range: unknown): boolean {
	if (
		!Array.isArray(range) ||
		range.length !== 2 ||
		!range.every((end) => end === null || typeof end === 'string')
	) {
		return false;
	}
	const [from, to] = range as [string | null, string | null];
	if (from === null && to === null) return true;
	if (isNullish(value)) return false;
	const text = String(value);
	return (from === null || text >= from) && (to === null || text < to);
}

/**
 * `ListParams.search` (Issue #555): keep the rows where any of `fields`
 * contains the trimmed term, case-insensitively; a blank term keeps every row.
 * Must stay in sync with banto-storage's `push_search` and grid-svelte's
 * `searchRows` (shared cases:
 * `crates/banto-storage/testdata/list-search-parity.json` and, for the fields
 * in `folded`, `list-search-fold-parity.json`).
 */
function applySearch(
	rows: Record<string, unknown>[],
	search: string | undefined,
	fields: readonly string[],
	folded: ReadonlySet<string>
): Record<string, unknown>[] {
	const trimmed = search?.trim() ?? '';
	if (trimmed === '') return rows;
	const term = trimmed.toLowerCase();
	const foldedTerm = searchFold(trimmed);
	// A folded field is searched even when `fields` leaves it out.
	const searched = [...new Set([...fields, ...folded])];
	return rows.filter((row) =>
		searched.some((field) => {
			const value = row[field];
			if (isNullish(value)) return false;
			return folded.has(field)
				? searchFold(String(value)).includes(foldedTerm)
				: String(value).toLowerCase().includes(term);
		})
	);
}

/** Every field holding a string in some row (`InMemorySeed.searchFields`' default). */
function stringFields(rows: Record<string, unknown>[]): string[] {
	const fields = new Set<string>();
	for (const row of rows) {
		for (const [field, value] of Object.entries(row)) {
			if (typeof value === 'string') fields.add(field);
		}
	}
	return [...fields];
}

/** Apply all filters with AND semantics. */
function applyFilters(
	rows: Record<string, unknown>[],
	filters: FilterState[],
	folded: ReadonlySet<string>
): Record<string, unknown>[] {
	if (filters.length === 0) return rows.slice();
	// Folded once per filter, not once per row.
	const prepared = filters.map((filter) => {
		const folds =
			folded.has(filter.field) && (filter.op === 'contains' || filter.op === 'starts_with');
		return { filter, foldedTerm: folds ? searchFold(String(filter.value ?? '')) : undefined };
	});
	return rows.filter((row) =>
		prepared.every(({ filter, foldedTerm }) => matchOne(row, filter, foldedTerm))
	);
}

/**
 * Must stay in sync with `packages/grid-svelte/src/core/sort.ts`'s
 * `compareNonNull` (KNOWN DRIFT, M5 fix: this was missing the `Date`
 * branch).
 */
function compareNonNull(a: unknown, b: unknown): number {
	if (a instanceof Date && b instanceof Date) return a.getTime() - b.getTime();
	if (typeof a === 'number' && typeof b === 'number') return a - b;
	if (typeof a === 'string' && typeof b === 'string') return a.localeCompare(b);
	return String(a).localeCompare(String(b));
}

function compareForSort(
	a: Record<string, unknown>,
	b: Record<string, unknown>,
	sort: SortState
): number {
	const va = a[sort.field];
	const vb = b[sort.field];
	const aNull = isNullish(va);
	const bNull = isNullish(vb);
	if (aNull && bNull) return 0;
	if (aNull) return 1;
	if (bNull) return -1;
	const base = compareNonNull(va, vb);
	return sort.direction === 'asc' ? base : -base;
}

/**
 * The table's columns: every field that is an own property of at least one
 * of its rows (a field present with a `null` value counts, like a SQL column
 * whose values are all NULL). Taken over the whole table, not the filtered
 * rows, so a filter never changes which sort keys count - the InMemory
 * counterpart of banto-storage's `ColumnMap` whitelist.
 */
function tableColumns(rows: Record<string, unknown>[]): Set<string> {
	const columns = new Set<string>();
	for (const row of rows) for (const field of Object.keys(row)) columns.add(field);
	return columns;
}

/**
 * Multi-column sort (priority = array order) with the list-order contract
 * shared with banto-storage's SQL and the grid's client sort (Issue #243,
 * conventions §6):
 *
 * - sort entries naming a field that is not one of the table's `columns`
 *   are skipped, **before** the tie-break direction is chosen (SQL skips
 *   fields missing from its `ColumnMap` the same way);
 * - ties are broken by the unique key `idField` in the direction of the
 *   last remaining sort key, and a list with no remaining sort key is
 *   ordered by `idField` ascending;
 * - NULLs sort last in both directions (`compareForSort`);
 * - the original index is the final tie-breaker, for rows whose key is
 *   missing or duplicated.
 *
 * Parity with SQL and the grid is pinned by `tests/listOrderParity.test.ts`
 * (shared fixture).
 */
function applySort(
	rows: Record<string, unknown>[],
	sort: SortState[],
	idField: string,
	columns: Set<string>
): Record<string, unknown>[] {
	const known = sort.filter((entry) => columns.has(entry.field));
	const last = known.at(-1)?.direction ?? 'asc';
	const keys: SortState[] = [...known, { field: idField, direction: last }];
	const indexed = rows.map((row, index) => ({ row, index }));
	indexed.sort((a, b) => {
		for (const entry of keys) {
			const result = compareForSort(a.row, b.row, entry);
			if (result !== 0) return result;
		}
		return a.index - b.index;
	});
	return indexed.map((entry) => entry.row);
}

/** `deleteMany`'s row limit: the template server's `MAX_BULK_DELETE_ROWS`. */
const IN_MEMORY_MAX_DELETE_MANY = 1000;

/** `updateMany`'s row limit: the template server's `MAX_BULK_UPDATE_ROWS`. */
const IN_MEMORY_MAX_UPDATE_MANY = 1000;

/** The same value of a stored field: `null` and missing are one, arrays by item. */
function sameStored(a: unknown, b: unknown): boolean {
	if (isNullish(a) || isNullish(b)) return isNullish(a) && isNullish(b);
	if (Array.isArray(a) && Array.isArray(b)) {
		return a.length === b.length && a.every((item, i) => sameStored(item, b[i]));
	}
	return Object.is(a, b);
}

/** `restoreMany`'s row limit: the template server's `MAX_RESTORE_ROWS`. */
const IN_MEMORY_MAX_RESTORE_MANY = 1000;

function badRequest(message: string): ProviderError {
	return new ProviderError({ kind: 'bad_request', message });
}

function todayIso(): string {
	return new Date().toISOString().slice(0, 10);
}

function wait(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}

/**
 * Create an in-memory DataProvider seeded with one row array per resource.
 * `create` assigns the next numeric id (max existing + 1; a resource with
 * `trash: true` also counts the rows in its trash); `create`/`update`
 * stamp `updatedAt` with today's date (ISO) when the resource's rows carry
 * that field.
 */
export function createInMemoryDataProvider(
	seed: Record<string, InMemorySeed>,
	options: InMemoryDataProviderOptions = {}
): DataProvider {
	const latencyMs = options.latencyMs ?? 150;
	interface Table {
		rows: Record<string, unknown>[];
		idField: string;
		searchFields?: readonly string[];
		/** `InMemorySeed.foldedFields` (#1357). */
		foldedFields: ReadonlySet<string>;
		/**
		 * Whether the resource is versioned (Issue #638). Table metadata, not
		 * inferred from the current rows: set by a versioned seed row or a create
		 * that sent `version`, and kept after every row is deleted (the server's
		 * items table always versions, even when empty).
		 */
		versioned: boolean;
		/** `InMemorySeed.trash` (Issue #1361). */
		usesTrash: boolean;
		/** `InMemorySeed.bulkUpdate` (Issue #1362). */
		bulkUpdate?: InMemorySeed['bulkUpdate'];
		/** Trash id -> the deleted row and where it was. Filled only with `usesTrash`. */
		trash: Map<number, { row: Record<string, unknown>; index: number }>;
	}
	const tables = new Map<string, Table>();
	// One counter for every resource, like the server's one `trash` table.
	let nextTrashId = 1;
	for (const [resource, def] of Object.entries(seed)) {
		tables.set(resource, {
			rows: def.rows.slice(),
			idField: def.idField ?? 'id',
			searchFields: def.searchFields,
			foldedFields: new Set(def.foldedFields),
			versioned: def.rows.some(isVersioned),
			usesTrash: def.trash === true,
			bulkUpdate: def.bulkUpdate,
			trash: new Map()
		});
	}

	function table(resource: string): Table {
		let found = tables.get(resource);
		if (!found) {
			found = {
				rows: [],
				idField: 'id',
				foldedFields: new Set(),
				versioned: false,
				usesTrash: false,
				trash: new Map()
			};
			tables.set(resource, found);
		}
		return found;
	}

	async function delay(): Promise<void> {
		if (latencyMs > 0) await wait(latencyMs);
	}

	/** Move the rows at `indexes` (of `entry.rows`, before any is removed) to the trash; their trash ids, in that order. */
	function moveToTrash(entry: Table, indexes: number[]): number[] {
		const trashIds = indexes.map((index) => {
			const trashId = nextTrashId++;
			entry.trash.set(trashId, { row: entry.rows[index], index });
			return trashId;
		});
		const gone = new Set(indexes);
		entry.rows = entry.rows.filter((_, index) => !gone.has(index));
		return trashIds;
	}

	return {
		async getList<T>(resource: string, params: ListParams): Promise<ListResult<T>> {
			await delay();
			const { rows, idField, searchFields, foldedFields } = table(resource);
			const filtered = applySearch(
				applyFilters(rows, params.filters, foldedFields),
				params.search,
				searchFields ?? stringFields(rows),
				foldedFields
			);
			const sorted = applySort(filtered, params.sort, idField, tableColumns(rows));
			const totalCount = sorted.length;
			const paged = params.pagination
				? sorted.slice(
						params.pagination.offset,
						params.pagination.limit !== undefined
							? params.pagination.offset + params.pagination.limit
							: undefined
					)
				: sorted;
			return { rows: paged as T[], totalCount };
		},

		async getOne<T>(resource: string, id: string | number): Promise<T> {
			await delay();
			const { rows, idField } = table(resource);
			const row = rows.find((entry) => looseEquals(entry[idField], id));
			if (!row) throw notFound(resource, id);
			return row as T;
		},

		async create<T>(resource: string, values: Record<string, unknown>): Promise<T> {
			await delay();
			const entry = table(resource);
			// A row in the trash keeps its id: handing it to a new row would make
			// the old one impossible to restore (Issue #1361).
			const held = [...entry.rows, ...[...entry.trash.values()].map((kept) => kept.row)];
			const maxId = held.reduce((max, row) => {
				const value = Number(row[entry.idField]);
				return Number.isFinite(value) && value > max ? value : max;
			}, 0);
			const hasUpdatedAt = 'updatedAt' in values || entry.rows.some((row) => 'updatedAt' in row);
			if ('version' in values) entry.versioned = true;
			const row: Record<string, unknown> = { ...values, [entry.idField]: maxId + 1 };
			if (hasUpdatedAt) row.updatedAt = todayIso();
			// Issue #638, like the server: a new row starts at version 1,
			// whatever the caller sent.
			if (entry.versioned) row.version = 1;
			entry.rows.push(row);
			return row as T;
		},

		async update<T>(
			resource: string,
			id: string | number,
			values: Record<string, unknown>
		): Promise<T> {
			await delay();
			const entry = table(resource);
			const index = entry.rows.findIndex((row) => looseEquals(row[entry.idField], id));
			if (index === -1) throw notFound(resource, id);
			const current = entry.rows[index];
			checkVersion(current, values.version);
			const merged: Record<string, unknown> = { ...current, ...values };
			if ('updatedAt' in merged) merged.updatedAt = todayIso();
			if (isVersioned(current)) merged.version = (current.version as number) + 1;
			entry.rows[index] = merged;
			return merged as T;
		},

		async deleteOne(
			resource: string,
			id: string | number,
			options?: DeleteOneOptions
		): Promise<void> {
			await delay();
			const entry = table(resource);
			const index = entry.rows.findIndex((row) => looseEquals(row[entry.idField], id));
			if (index === -1) throw notFound(resource, id);
			checkVersion(entry.rows[index], options?.version);
			if (!entry.usesTrash) {
				entry.rows.splice(index, 1);
				return;
			}
			const [trashId] = moveToTrash(entry, [index]);
			try {
				options?.onTrashed?.(trashId);
			} catch {
				// The delete has succeeded: a listener cannot fail it.
			}
		},

		// Issue #713, the same contract as the server's `ItemsService::bulk_delete`:
		// all or nothing. Every record is checked before any is removed.
		async deleteMany(resource: string, target: DeleteManyTarget): Promise<DeleteManyResult> {
			await delay();
			const entry = table(resource);
			const { items } = target;
			const seen: (string | number)[] = [];
			for (const item of items) {
				if (seen.some((id) => looseEquals(id, item.id))) {
					throw badRequest(`同じ id が2回指定されています: ${item.id}`);
				}
				seen.push(item.id);
			}
			if (items.length === 0) throw badRequest('削除対象がありません');
			if (items.length > IN_MEMORY_MAX_DELETE_MANY) {
				throw badRequest(`一度に削除できるのは${IN_MEMORY_MAX_DELETE_MANY}件までです`);
			}
			const doomed: number[] = [];
			for (const item of items) {
				const index = entry.rows.findIndex((candidate) =>
					looseEquals(candidate[entry.idField], item.id)
				);
				const row = entry.rows[index];
				if (!row) {
					// Already gone: a conflict without `current`, not `not_found`.
					throw new ProviderError({
						kind: 'conflict',
						message: '削除対象のレコードが見つかりません（他の人が先に削除した可能性があります）'
					});
				}
				checkVersion(row, item.version);
				doomed.push(index);
			}
			if (entry.usesTrash) {
				// In the order asked for, as the server answers.
				const trashIds = moveToTrash(entry, doomed);
				return { deleted: trashIds.length, trashIds };
			}
			const gone = new Set(doomed);
			entry.rows = entry.rows.filter((_, index) => !gone.has(index));
			return { deleted: doomed.length };
		},

		// Issue #1362, the same contract as the server's `ItemsService::bulk_update`:
		// all or nothing. Every row is checked (there and current first, then the
		// values) before any is written; a row that has the values is left alone.
		async updateMany(resource: string, request: UpdateManyRequest): Promise<UpdateManyResult> {
			await delay();
			const entry = table(resource);
			const { items } = request;
			// Like JSON on the wire: an `undefined` value is not sent.
			const changes = Object.fromEntries(
				Object.entries(request.changes).filter(([, value]) => value !== undefined)
			);
			const fields = Object.keys(changes);
			if (fields.length === 0) throw badRequest('変更する項目がありません');
			const allowed = entry.bulkUpdate?.fields;
			const refused = fields.find(
				(field) =>
					field === entry.idField ||
					field === 'version' ||
					(allowed !== undefined && !allowed.includes(field))
			);
			if (refused !== undefined) throw badRequest(`一括で変更できない項目です: ${refused}`);
			const seen: (string | number)[] = [];
			for (const item of items) {
				if (!Number.isSafeInteger(item.version)) throw badRequest('version がありません');
				if (seen.some((id) => looseEquals(id, item.id))) {
					throw badRequest(`同じ id が2回指定されています: ${item.id}`);
				}
				seen.push(item.id);
			}
			if (items.length === 0) throw badRequest('更新対象がありません');
			if (items.length > IN_MEMORY_MAX_UPDATE_MANY) {
				throw badRequest(`一度に更新できるのは${IN_MEMORY_MAX_UPDATE_MANY}件までです`);
			}
			// The server takes the rows in ascending id order, which decides the
			// error reported when more than one row is at fault.
			const sorted = [...items].sort((a, b) => compareNonNull(a.id, b.id));
			const found = sorted.map((item) => {
				const index = entry.rows.findIndex((candidate) =>
					looseEquals(candidate[entry.idField], item.id)
				);
				const row = entry.rows[index];
				if (!row) {
					throw new ProviderError({
						kind: 'conflict',
						message: '更新対象の一部が既に削除されています'
					});
				}
				// There is no unchecked bulk update: a row without a version to
				// compare is refused, not written like `update` would.
				if (!Number.isSafeInteger(row.version)) {
					throw badRequest(`version の無い行は一括で変更できません: ${item.id}`);
				}
				checkVersion(row, item.version);
				return { index, row, id: item.id };
			});
			const writes: { index: number; row: Record<string, unknown> }[] = [];
			for (const { index, row, id } of found) {
				const merged: Record<string, unknown> = { ...row, ...changes };
				const errors = entry.bulkUpdate?.validate?.(merged) ?? [];
				if (errors.length > 0) {
					const own = errors.filter((error) => Object.hasOwn(changes, error.field));
					if (own.length > 0) throw validation(own);
					const detail = errors.map((error) => `${error.field}: ${error.message}`).join(', ');
					throw validation([{ field: 'items', message: `行 ${id}: ${detail}` }]);
				}
				if (fields.every((field) => sameStored(row[field], changes[field]))) continue;
				if ('updatedAt' in merged) merged.updatedAt = todayIso();
				if (isVersioned(row)) merged.version = (row.version as number) + 1;
				writes.push({ index, row: merged });
			}
			for (const { index, row } of writes) entry.rows[index] = row;
			// The server's one change notice, only when something was written.
			if (writes.length > 0) invalidate(resource);
			return { updated: writes.length, unchanged: found.length - writes.length };
		},

		// Issue #1361, the contract of the server's `ItemsService::restore`: all
		// or nothing, every id checked before any row comes back. A restored row
		// is the row that was deleted (same id, values and `version`), put back
		// where it was as far as the rows around it still allow.
		async restoreMany(resource: string, trashIds: number[]): Promise<RestoreManyResult> {
			await delay();
			const entry = table(resource);
			if (trashIds.length === 0) throw badRequest('戻す対象がありません');
			if (trashIds.length > IN_MEMORY_MAX_RESTORE_MANY) {
				throw badRequest(`一度に戻せるのは${IN_MEMORY_MAX_RESTORE_MANY}件までです`);
			}
			if (new Set(trashIds).size !== trashIds.length) {
				throw badRequest('同じごみ箱の id が2回指定されています');
			}
			const kept = trashIds.map((trashId) => {
				const found = entry.trash.get(trashId);
				// Not in this resource's trash: already restored, or never there.
				if (!found) throw notFound('trash', trashId);
				return { ...found, trashId };
			});
			for (const { row } of kept) {
				const id = row[entry.idField];
				if (entry.rows.some((candidate) => looseEquals(candidate[entry.idField], id))) {
					throw new ProviderError({
						kind: 'conflict',
						message: '同じ値の行があるので戻せません'
					});
				}
			}
			// Lowest position first, so each row lands where it was; of two rows
			// deleted from the same position, the one deleted later was behind.
			const order = [...kept].sort((a, b) => a.index - b.index || b.trashId - a.trashId);
			for (const { row, index } of order) {
				entry.rows.splice(Math.min(index, entry.rows.length), 0, row);
			}
			for (const trashId of trashIds) entry.trash.delete(trashId);
			return { restored: kept.length };
		}
	};
}
