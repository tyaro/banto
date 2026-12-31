/**
 * The `items` demo resource definition (spec §3): form schema + resource
 * registration object. **This is the file app authors replace** when
 * swapping the demo resource for their own (docs/recipes/add-resource.md
 * step 7) - copy it to `resources/<yours>.ts`, rewrite, register in
 * `resources/index.ts`, and delete this one when done.
 */
import { Package } from '@lucide/svelte';
import type { InMemorySeed } from '@banto/admin-core';
import { validateAll, type FormSchema } from '@banto/forms';
import { nextDay, type FilterState } from '@banto/grid-svelte';
import * as m from '#lib/paraglide/messages.js';
import { formatCount } from '#lib/banto/i18n.js';
// [scaffold:attachments] begin
import { isAttachmentsAvailable } from '#lib/banto/attachmentsAdmin.js';
import { attachmentsClient } from '#lib/banto/attachmentsClient.js';
import { confirmAction } from '#lib/confirm.svelte.js';
// [scaffold:attachments] end
import { defineResource, type ResourceImportRow, type ResourceRow } from '#lib/resource/types.js';
import {
	exportCsvToFolder,
	importItems,
	isItemsImportAvailable,
	type ItemImportRow
} from '#lib/banto/itemsAdmin.js';

// Rust's ItemInput.price/.stock (apps/admin-template/core/src/items.rs) are
// `i64`, so a fractional value must be rejected client-side too (not just
// bounds-checked) - otherwise it passes here and only fails after a round
// trip to the real backend. `validateField` (packages/forms/src/
// validate.ts) runs required, then min/max, then this `validate` in that
// order, so the built-in required/min/max checks still run first; this only
// adds an extra integer check on top.
//
// i18n (ADR-0005, PR-B2/B2b): the custom validator resolves its message lazily
// at call time (render/validation), so it is locale-correct. The resource
// `label` and field `label`s use the SAME lazy trick — a `get label()` getter
// (typed `string`, so the package contracts are untouched, conventions §4/§5)
// instead of an eager string literal. This module is evaluated at app startup
// (initBanto) BEFORE locale.ts registers the `custom-banto` client strategy, so
// a module-eval `m['…']()` would freeze to the English `baseLocale`; a getter
// defers the `m['…']()` call to when the label is actually read (grid/form
// render), by which point the locale is resolved. The registry stores the
// resource object by reference (packages/admin-core/src/registry.svelte.ts) and
// `columnsFromSchema`/`BantoForm` read `.label` at render, so the getter fires
// locale-ready and stays reactive to the active locale.
const integerValidate = (value: unknown): string | null =>
	Number.isInteger(Number(value)) ? null : m['validation.integer']();

export const itemsSchema: FormSchema = {
	fields: [
		{
			name: 'name',
			get label() {
				return m['items.fieldName']();
			},
			type: 'text',
			required: true,
			min: 1,
			max: 40
		},
		{
			name: 'price',
			get label() {
				return m['items.fieldPrice']();
			},
			type: 'number',
			required: true,
			min: 0,
			max: 99999,
			validate: integerValidate
		},
		{
			name: 'stock',
			get label() {
				return m['items.fieldStock']();
			},
			type: 'number',
			required: true,
			min: 0,
			validate: integerValidate
		},
		{
			name: 'updatedAt',
			get label() {
				return m['items.fieldUpdatedAt']();
			},
			type: 'date',
			readonly: true
		},
		// [scaffold:attachments] begin
		// #714 F2: files chosen on the create form go to the new record's attachments
		// (after the record is created). Only meaningful with attachments - the
		// scaffold's attachments remover cuts this field and its imports. Hidden
		// in demo mode, where attachments are refused.
		{
			name: 'files',
			get label() {
				return m['items.fieldFiles']();
			},
			type: 'file',
			visibleWhen: () => isAttachmentsAvailable(),
			file: {
				client: attachmentsClient,
				resource: 'items',
				confirmRemove: (message) =>
					confirmAction({
						title: m['common.deleteConfirmTitle'](),
						message,
						confirmLabel: m['common.delete'](),
						danger: true
					})
			}
		}
		// [scaffold:attachments] end
	]
};

/**
 * #1362: what the demo build's `updateMany` checks, like the server's
 * `items_bulk_update`: the fields it takes and the rules of a single update.
 */
export const itemsDemoBulkUpdate: InMemorySeed['bulkUpdate'] = {
	fields: ['price', 'stock'],
	validate: (row) =>
		validateAll(
			{ fields: itemsSchema.fields.filter((field) => !field.readonly && field.type !== 'file') },
			row
		)
};

/**
 * M5 Phase B (spec §4.3) grouping demo: the client grid's rows get a derived
 * `category` field (the item name's first whitespace token, e.g. "緑茶
 * 500ml" -> "緑茶"), so the group-by select has a column worth grouping by.
 * `Item` itself (and the server grid) stay untouched - this is purely a
 * client-mode presentation concern. ResourceListPage also runs the "did this
 * save fall outside the restored filters?" check through it (Issue #215/#255),
 * so a category filter never reports a false "excluded".
 */
function toItemRow(row: ResourceRow): ResourceRow {
	const name = String(row.name ?? '');
	return { ...row, category: name.split(/\s+/)[0] ?? name };
}

/**
 * 在庫僅少 = `stock` below this. The ONE place the cutoff lives (#555 (4)):
 * the dashboard's KPI tile (`computeStatTiles`), the daily report's table and
 * the list's `low-stock` view below all read it.
 */
export const LOW_STOCK_THRESHOLD = 50;

/** The list view the dashboard's 在庫僅少 tile opens (`/items?view=low-stock`). */
export const LOW_STOCK_VIEW_ID = 'low-stock';

/**
 * The price bands (#882). The ONE place the cut points live: the dashboard's
 * 価格帯 aggregate (`priceBuckets`) and the list's `price-band` view
 * (`?view=price-band&arg.band=<id>`) both read this table, so a chart mark and
 * the list it opens count the same rows. `from` is inclusive, `to` exclusive
 * (`null` = open); prices are whole yen.
 */
export const PRICE_BANDS = [
	{ id: '0-99', label: '〜¥99', from: null, to: 100 },
	{ id: '100-149', label: '¥100〜149', from: 100, to: 150 },
	{ id: '150-199', label: '¥150〜199', from: 150, to: 200 },
	{ id: '200-', label: '¥200〜', from: 200, to: null }
] as const satisfies readonly PriceBand[];

export interface PriceBand {
	id: string;
	label: string;
	from: number | null;
	to: number | null;
}

/** The index in {@link PRICE_BANDS} of the band a price falls in. */
export function priceBandIndex(price: number): number {
	const index = PRICE_BANDS.findIndex((band) => band.to === null || price < band.to);
	return index === -1 ? PRICE_BANDS.length - 1 : index;
}

/** The grid conditions that select a band (`null` for an id that is not one). */
export function priceBandFilters(id: string): FilterState[] | null {
	const band: PriceBand | undefined = PRICE_BANDS.find((entry) => entry.id === id);
	if (!band) return null;
	const filters: FilterState[] = [];
	if (band.from !== null) filters.push({ field: 'price', op: 'gte', value: band.from });
	if (band.to !== null) filters.push({ field: 'price', op: 'lt', value: band.to });
	return filters;
}

/** The `price-band` view's id (`/items?view=price-band&arg.band=100-149`). */
export const PRICE_BAND_VIEW_ID = 'price-band';

/**
 * `after` (a day, `YYYY-MM-DD`; that day NOT included, like the dashboard's
 * period start) -> the condition "updated from the next day on". `updatedAt`
 * is a date-time text, so comparing with `after` itself would let that day's
 * rows in. `null` for anything that is not a real day.
 */
export function updatedAfterFilters(after: string): FilterState[] | null {
	const next = nextDay(after);
	return next === null ? null : [{ field: 'updatedAt', op: 'between', value: [next, null] }];
}

/**
 * The generic import row -> `ItemImportRow` (the Rust `ItemImportRow` shape).
 * The panel only sends rows without errors and with every required column
 * present, so the defaults never stand in for real input.
 */
export function toItemImportRow(row: ResourceImportRow): ItemImportRow {
	return {
		id: row.id === undefined ? undefined : Number(row.id),
		name: String(row.name ?? ''),
		price: Number(row.price ?? 0),
		stock: Number(row.stock ?? 0)
	};
}

export const itemsResource = defineResource({
	name: 'items',
	path: '/items',
	description: () => m['items.description'](),
	// #713: items has the bulk delete on both transports (`rest/items.rs`,
	// `items_bulk_delete`), so the list offers it.
	bulkDelete: true,
	// #1362: price and stock can be set on many items at once (design B6, not
	// the name); `items_bulk_update` takes exactly these.
	bulkEdit: ['stock', 'price'],
	// #1361: a deleted item goes to the trash (`ItemsService::with_trash()`) and
	// both transports can restore it (`rest/items.rs`, `items_restore`).
	trash: true,
	// #1359: no field of an item has to be unique, so nothing is excluded.
	// `routes/(app)/items/new/+page.svelte` passes `copyFrom`.
	duplicate: true,
	list: {
		// Both, as the demo of the "View" menu's switch (a new resource gets
		// `server` only by default, ADR-0030 decision 3).
		loadModes: ['client', 'server'],
		columns: {
			// #1357: the server folds `name` too (`ColumnMap::folded_text_column`).
			name: { width: 260, searchFold: true },
			price: { width: 120, format: (value) => `¥${formatCount(value as number)}` },
			stock: { width: 100 },
			updatedAt: { width: 140 }
		},
		groupBy: [
			{ field: 'category', label: () => m['items.groupCategory']() },
			{ field: 'updatedAt', label: () => m['items.fieldUpdatedAt']() }
		],
		// #555 (4): views shipped with the resource. `low-stock` is what the
		// dashboard's 在庫僅少 tile counts, lowest stock first.
		views: [
			{
				id: LOW_STOCK_VIEW_ID,
				label: () => m['items.viewLowStock']({ threshold: LOW_STOCK_THRESHOLD }),
				filters: [{ field: 'stock', op: 'lt', value: LOW_STOCK_THRESHOLD }],
				sort: [{ field: 'stock', direction: 'asc' }],
				// #882: the dashboard's KPI tile passes its period start, so the
				// list counts what the tile counts.
				args: { after: 'optional' },
				filtersFor: (args) => (args.after === undefined ? [] : updatedAfterFilters(args.after))
			},
			{
				// #882: opened by the price-band chart's marks (link only: a required
				// argument keeps it out of the "Views" menu).
				id: PRICE_BAND_VIEW_ID,
				label: () => m['items.viewPriceBand'](),
				sort: [{ field: 'price', direction: 'asc' }],
				// `after`: the dashboard's period start, so a mark counts what the chart counted
				// (#882 D3).
				args: { band: 'required', after: 'optional' },
				filtersFor: (args) => {
					const band = priceBandFilters(args.band ?? '');
					if (band === null || args.after === undefined) return band;
					const after = updatedAfterFilters(args.after);
					return after === null ? null : [...band, ...after];
				}
			}
		],
		client: {
			toRow: toItemRow,
			// The client grid gets the derived 「カテゴリ」 column plus
			// per-column aggregates (spec §4.3).
			columns: (columns) => {
				const byId = (id: string) => columns.find((column) => column.id === id)!;
				return [
					byId('open'),
					{ ...byId('id'), aggregate: 'count' },
					byId('name'),
					{
						id: 'category',
						header: m['items.groupCategory'](),
						accessor: 'category',
						width: 140,
						filterable: true,
						filterType: 'text',
						groupable: true
					},
					{ ...byId('price'), aggregate: 'avg' },
					{ ...byId('stock'), aggregate: 'sum' },
					byId('updatedAt')
				];
			}
		}
	},
	csv: {
		// Desktop: write into the app's `exports/` folder (WebView2 has no save
		// dialog for `<a download>`). A wrapper, not the bare function: this
		// module and itemsAdmin.ts sit on an import cycle through setup.ts.
		export: { toFolder: (csv, filename) => exportCsvToFolder(csv, filename) },
		// Bulk import (spec M15). `DataProvider` has no import entry point, so
		// the definition passes the items endpoint itself (wrappers for the
		// same import-cycle reason as above). Required columns and the
		// preview table default to the schema's required fields
		// (name / price / stock); `id` is an integer.
		import: {
			available: () => isItemsImportAvailable(),
			rules: () => m['items.importRules'](),
			run: (rows) => importItems(rows.map(toItemImportRow))
		}
	},
	demoNotes: () => [
		m['items.annotationEdit'](),
		m['items.annotationMode'](),
		m['items.annotationGroup'](),
		m['items.annotationExport'](),
		m['items.importRules']()
	],
	nav: {
		icon: Package,
		label: () => m['nav.items'](),
		publicViewer: true,
		badge: true
	},
	get label() {
		return m['items.resourceLabel']();
	},
	icon: '📦',
	schema: itemsSchema,
	capabilities: { list: true, create: true, edit: true, delete: true }
});
