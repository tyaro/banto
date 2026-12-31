/**
 * The app layer's resource definition (ADR-0030 §3).
 *
 * `AppResourceDefinition` extends admin-core's `ResourceDefinition` (which stays
 * unchanged, so no breaking change for consumers) with what the screens need.
 * Stage 1 added `path` and `nav`; stage 4 added what `ResourceListPage` reads
 * (`description`, `list`, `csv.export`, `demoNotes`); stage 5 adds the CSV
 * import (`csv.import`).
 *
 * Text is a function (`label?: () => string`) for the same reason
 * `resources/items.ts` uses `get label()`: evaluating at module load would
 * freeze the default locale.
 */
import { assertBulkEdit } from './bulkEdit';
import { assertNavCount } from './navCount';
import type { Component } from 'svelte';
import type { ResourceDefinition } from '@banto/admin-core';
import type { FilterState, GridColumn, SortState } from '@banto/grid-svelte';
import type { AppPath } from '#lib/appPath.js';
import type { NavGroupKey } from '#lib/navigation.js';

/**
 * A count on the resource's navigation entry (#1366, nav-count-design §3): how
 * many rows one of the definition's views matches, counted by the server.
 * The sidebar, the dock and the menu bar show it. Pressing it (only the
 * sidebar makes the count a link) opens that view with the server load mode, every
 * condition applied - so the list shows what was counted.
 *
 * Needs (checked when the resource is defined, `assertNavCount`): the view
 * exists and has no `'required'` argument; `list.loadModes` offers `server`;
 * every sort / filter entry of the view is on a column of the server list.
 * A count the list cannot express goes on a hand-written `NavItem.count`
 * instead (its `read` is any function).
 */
export interface ResourceNavCount {
	/** Id of one of `list.views`. Its `filters` (a getter is read on every count) and `search` are what is counted. */
	view: string;
	/** The sentence for the accessible name and the tooltip ("3 overdue"): a bare number says nothing. */
	label: (count: number) => string;
	/** Time between reads. Default 5 minutes, at least 1 minute (`#lib/navCounts.svelte.ts`). */
	intervalMs?: number;
}

export interface ResourceNav {
	/** lucide component held directly by the definition file. */
	icon: Component;
	/** Sidebar / palette label. Defaults to the resource `label`. */
	label?: () => string;
	/** Allowlist for the LAN viewer-public session (ADR-0012; not an authorization check). */
	publicViewer?: boolean;
	/** Show the unseen-change badge (navBadges) for this resource. Not shown (nor counted) with `count`: an entry has one badge. */
	badge?: boolean;
	/** Show how many rows a view matches (e.g. "overdue"), and open that view when pressed. */
	count?: ResourceNavCount;
	/** Only shown to the `admin` role. */
	adminOnly?: boolean;
	/** Nav group (`NavItem.group`): entries with the same key are gathered in the menubar. */
	group?: NavGroupKey;
}

/**
 * A row as the list screens see it. Deliberately not generic: a resource's own
 * row type (e.g. `Item`) needs an index signature to fit, and callbacks that
 * want the narrow type cast inside (a generic definition would not fit the
 * `resources` array under strictFunctionTypes).
 */
export type ResourceRow = { id: string | number } & Record<string, unknown>;

/**
 * How the list fetches rows (spec §4.1): `server` = sort / filter / paging in
 * the DataProvider, rows fetched block by block as the user scrolls; `client`
 * = everything fetched once, sorted / filtered / grouped in the browser.
 */
export type ListLoadMode = 'server' | 'client';

/**
 * A named list view the definition ships (#555 (4)): the "Views" menu lists
 * it, and `<path>?view=<id>` opens the list with it (a KPI card links there).
 * A view holds the filters, sort and quick-search term - not the columns or
 * the load mode. Applying it replaces what the list had, and puts the pinned
 * columns back to the column definitions' own `pinned` (#713; only the user's
 * saved views record which columns are pinned). Entries on a field the
 * active grid has no column for are dropped when applied.
 */
export interface ResourceListView {
	/** URL-safe id (`?view=<id>`), unique among the resource's views. */
	id: string;
	label: () => string;
	sort?: SortState[];
	/** Fixed conditions (always applied). */
	filters?: FilterState[];
	search?: string;
	/**
	 * Arguments this view reads from the URL (`?view=<id>&arg.<name>=<value>`, #882).
	 * Only the declared names are read; a name is `[a-z][A-Za-z0-9]*`. A view with a
	 * `'required'` argument is not listed in the "Views" menu (it means nothing without
	 * the value): it is opened by a link only. A view with only `'optional'` ones stays
	 * in the menu and is applied from there without arguments (just `filters`).
	 */
	args?: Readonly<Record<string, 'required' | 'optional'>>;
	/**
	 * Build conditions from the arguments (added after `filters`). Called when the URL
	 * carries at least one declared argument (or the view has a required one). `null` =
	 * "this link's narrowing cannot be applied": nothing is applied and the list says so
	 * (it never falls back to the plain view). The values are checked for length and
	 * control characters before this runs, but they are still the URL's text: only ever
	 * use them as condition VALUES; the fields and operators are yours.
	 */
	filtersFor?: (args: Readonly<Record<string, string>>) => FilterState[] | null;
}

export interface ResourceListOptions {
	/**
	 * Which load modes the list offers. Default `['server']` (ADR-0030 decision
	 * 3: the side that stays fast as the data grows). With two, the "View" menu
	 * offers the switch; the first visit uses `server` when it is offered.
	 */
	loadModes?: readonly ListLoadMode[];
	/** `columnsFromSchema` overrides (widths, `format`, ...), keyed by schema field name. */
	columns?: Record<string, Partial<GridColumn<ResourceRow>>>;
	/**
	 * Group-by candidates for the client grid (spec §4.3), in select order.
	 * Shown only when `client` is one of `loadModes`; disabled while the
	 * server grid is on screen.
	 */
	groupBy?: readonly { field: string; label: () => string }[];
	/**
	 * Views shipped with the resource (#555 (4)), listed first in the "Views"
	 * menu, before the user's own saved views.
	 */
	views?: readonly ResourceListView[];
	/** Client grid only. */
	client?: {
		/**
		 * Derive the row the client grid renders AND filters (e.g. a synthetic
		 * grouping field). The "saved row left the filter" check runs through
		 * it too, so it must be pure.
		 */
		toRow?: (row: ResourceRow) => ResourceRow;
		/** Rework the column set for the client grid (extra columns, aggregates). */
		columns?: (columns: GridColumn<ResourceRow>[]) => GridColumn<ResourceRow>[];
	};
}

/** Where the desktop build writes an exported CSV (WebView2 has no save dialog for `<a download>`). */
export interface FolderExportResult {
	path: string;
	/** `false` on non-Windows, where no folder opens. */
	opened: boolean;
}

/** One row handed to `csv.import.run`: `id` absent = create, present = update; then the editable columns the CSV names. */
export type ResourceImportRow = { id?: string | number } & Record<string, unknown>;

/**
 * What `csv.import.run` resolves with. `errors[].row` is the 0-based index into
 * the rows passed to `run` (not a CSV line number). Ideally all-or-nothing
 * (items' server rolls the whole batch back, so `created` / `updated` are then
 * 0); a `run` that applies part of a batch reports what it did apply, and the
 * page reloads the list and keeps the run button off for that file.
 */
export interface ResourceImportResult {
	created: number;
	updated: number;
	errors: { row: number; message: string }[];
}

/**
 * CSV import (ADR-0030 §4, stage 5). `DataProvider` has no import entry point,
 * so the definition passes the call itself (`run`). Offered only with the
 * `import` permission (`capabilities.create` AND `edit`, plus a writing role).
 */
export interface ResourceCsvImport {
	/**
	 * Is the import backed by a real server right now (provider layer,
	 * conventions §10)? When false, the button explains it instead of opening
	 * the file picker. Default: always available.
	 */
	available?: () => boolean;
	/** The import rules, shown as the button's title and in the confirmation panel (production builds too). */
	rules: () => string;
	/** Send the confirmed rows. Map them to the resource's own request type here. */
	run: (rows: ResourceImportRow[]) => Promise<ResourceImportResult>;
	/** Fields the CSV header must contain. Default: the schema's `required`, non-`readonly` fields. */
	required?: readonly string[];
	/** Fields the preview table shows, after line / action / ID. Default: `required`. */
	preview?: readonly string[];
	/** How a non-blank `id` cell is read. Default `'integer'` (anything else is a row error). */
	idType?: 'integer' | 'string';
}

export interface ResourceCsvOptions {
	/**
	 * Offer "Export CSV" (a read: shown to every role when `capabilities.list`).
	 * `toFolder` is the desktop (Tauri) path; without it the desktop build
	 * falls back to a browser download.
	 */
	export?: boolean | { toFolder?: (csv: string, filename: string) => Promise<FolderExportResult> };
	/** "Import CSV" and its confirmation panel. Omit for no import. */
	import?: ResourceCsvImport;
}

/** What the form part of an extra key is given (`ResourceExtraKey.form`). */
export interface ExtraKeyFormProps {
	/** The key's value in the form (`undefined` on a create form that has none yet). */
	value: unknown;
	/**
	 * This key's errors by name (`lines`, `lines.1.quantity`): the ones
	 * `validate` found and the ones the server answered a save with. Show
	 * every one of them - no field of the form does.
	 */
	errors: Readonly<Record<string, string>>;
	/** A save is under way, or the role may not save (a viewer): show, do not edit. */
	disabled: boolean;
	/**
	 * The role may not save this record (`disabled` is on too): show the value as
	 * text and leave out the controls, like the fields around it. Off while saving.
	 */
	readOnly?: boolean;
	/**
	 * Put a new value in the form (a new array / object, never the old one
	 * changed in place). `errors`: this key's errors that still stand, under
	 * their names for the NEW value (rows may have moved); omitted = none.
	 */
	onChange: (value: unknown, errors?: Record<string, string>) => void;
}

/**
 * A key of the record that the schema has no field for (#1360), e.g. the
 * `lines` of a quote: the detail form holds it next to the fields, draws it
 * with `form` between the fields and the save button (the list's drawer too),
 * and takes it into the unsaved-changes check, the conflict dialog, duplicate
 * and the check before a save. Everything that knows what the value IS stays
 * in these callbacks; `lib/resource/` only calls them.
 *
 * The list never sends the key (cell edits, the CSV import), and a record
 * that was read without it is never taken for an empty one: the form part is
 * then not drawn and the key is not sent.
 */
export interface ResourceExtraKey {
	/** The key in the record and in the save request. Not a schema field, `id` or `version`. */
	key: string;
	/** Its name in the conflict dialog. */
	label: () => string;
	/**
	 * The form part. It may export `focusError()`: called when a save stopped
	 * on this key's errors and no field of the form has one, to move the focus
	 * to the first of them.
	 */
	form: Component<ExtraKeyFormProps, { focusError?: () => void }>;
	/** Are two values the same content? Default: the same JSON. */
	equals?: (a: unknown, b: unknown) => boolean;
	/**
	 * Checked before a save, and before the re-send after a conflict (what
	 * `rebase` returned); nothing is sent while it returns an error. Names as
	 * the server's: the key itself or `<key>.<index>.<field>`
	 * (`lines.1.quantity`). `value` is `undefined` on a create form whose form
	 * part has not set one.
	 */
	validate?: (value: unknown) => Record<string, string>;
	/** The value in one line of the conflict dialog ("3 lines, total 4,500"). */
	summary: (value: unknown) => string;
	/** Draws the whole value in the conflict dialog, for both sides ("compare the contents"). */
	detail?: Component<{ value: unknown }>;
	/**
	 * This form's value as it is re-sent against the other person's record
	 * (`theirs`) after a conflict - e.g. without the `id` of the lines they
	 * deleted. Default: sent as it is.
	 */
	rebase?: (mine: unknown, theirs: unknown) => unknown;
	/**
	 * The value a duplicate starts with, from the source record's (a copy:
	 * change it freely) - e.g. the lines without their `id`. Omitted = the key
	 * is not copied.
	 */
	duplicate?: (value: unknown) => unknown;
}

export interface AppResourceDefinition extends ResourceDefinition {
	/** Route of the resource's list page, e.g. `'/items'`. */
	path: AppPath;
	/** `false` or omitted = not listed in the navigation. */
	nav?: false | ResourceNav;
	/** One line under the list's heading. */
	description?: () => string;
	/**
	 * How a record is named in the command palette (record search, recent
	 * records, #711). Default: the row's `name` / `title` / `label`, then `#id`.
	 */
	recordTitle?: (row: ResourceRow) => string;
	/** The list page (`ResourceListPage`). */
	list?: ResourceListOptions;
	csv?: ResourceCsvOptions;
	/**
	 * Offer the list's bulk delete (#713): "delete N" in the bulk bar (the row
	 * checkboxes are also shown for the CSV export, #1354). Set it ONLY when the resource's backend implements the bulk
	 * delete (`POST /api/<resource>/bulk-delete` and `<resource>_bulk_delete`,
	 * add-resource recipe). The HTTP and Tauri providers have `deleteMany` for
	 * every resource name, so the method being there says nothing about this
	 * resource. Also needs `provider.deleteMany` and the delete permission
	 * (`bulkDeleteOffered`). Default: not offered.
	 */
	bulkDelete?: boolean;
	/**
	 * Offer the list's bulk edit (#1362): the names of the schema fields one
	 * value can be set on for many records at once. Name ONLY fields the
	 * resource's backend implements (`POST /api/<resource>/bulk-update` and
	 * `<resource>_bulk_update`); leave out fields whose value must be unique.
	 * `readonly`, computed, `file` and `dependsOn` fields, and fields another
	 * field's `dependsOn` names, are refused when the resource is defined
	 * (`assertBulkEdit`). Also needs `provider.updateMany` and the edit
	 * permission (`bulkEditOffered`). Default: not offered.
	 */
	bulkEdit?: readonly string[];
	/**
	 * The resource's deletes go to the trash and can be undone (#1361,
	 * trash-design §6). Set it ONLY when the resource's backend does that
	 * (`POST /api/<resource>/restore` and `<resource>_restore`). With it, a
	 * single delete is not confirmed first - but only while the backend's own
	 * answer (`/api/trash/resources`) names the resource too and the provider
	 * has `restoreMany`; otherwise the confirmation stays
	 * (`deleteConfirmSkipped`). The HTTP and Tauri providers have `restoreMany`
	 * for every resource name, so the method being there says nothing about
	 * this resource. Default: confirmed, as before.
	 */
	trash?: boolean;
	/**
	 * Offer "duplicate" (#1359): a button on the detail form and a row context
	 * menu ("open" / "duplicate") in the list, for roles that may create. It
	 * opens `<path>/new?from=<id>` with the saved values of that record;
	 * nothing is created until the user saves. `id`, `version`, `readonly`,
	 * `password` and `file` fields are never copied. List the fields that must
	 * not be repeated (unique ones) in `exclude`. The resource's
	 * `new/+page.svelte` must pass `copyFrom` to `ResourceDetail`
	 * (add-resource recipe). Default: not offered. A list row then no longer
	 * shows the browser's own context menu.
	 */
	duplicate?: boolean | { exclude: readonly string[] };
	/** Keys of the record outside the schema that the detail form edits (#1360). */
	extraKeys?: readonly ResourceExtraKey[];
	/**
	 * The name the audit log's screens give a changed field that is not a
	 * schema field, e.g. a path into a line (`/lines/12/quantity`). `null`:
	 * the schema's label, else the name as recorded.
	 */
	auditFieldLabel?: (field: string) => string | null;
	/**
	 * Paragraphs of the demo build's annotation drawer on the list page
	 * (ADR-0030 §7). Omit for no annotation; production builds never show it.
	 */
	demoNotes?: () => string[];
}

/**
 * Type inference helper: returns the definition as it is. Throws for a
 * `bulkEdit` that names a field it cannot (`assertBulkEdit`) and for a
 * `nav.count` that cannot work (`assertNavCount`).
 */
export function defineResource<T extends AppResourceDefinition>(definition: T): T {
	assertBulkEdit(definition);
	assertNavCount(definition);
	return definition;
}
