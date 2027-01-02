<!--
	@component
	The list page of one resource (ADR-0030 §4, stage 4).

	`<ResourceListPage resource={definition}>` renders the whole page: the
	heading (`label` / `description`), the "Views" menu (#555 (4): the
	definition's `list.views` and the user's saved views - filters, sort and
	search term - with "save the current view" / delete; `?view=<id>` opens the
	list with one), the "View" menu (load mode, when the
	definition offers two; group-by, client grid only), the column menu, the
	"..." menu (CSV export and import with `csv.import` and its confirmation
	panel, plus the `actions` entries), "New" (the only button left in view, #555), the demo build's annotation, and the server /
	client grid with #215's restore (sort / filters / group-by per load mode,
	the last-opened row marker, the "saved row left the filter" notice), inline
	cell edits and range pastes through one per-row save queue (#284).

	What is offered follows `resourcePermissions` (ADR-0030 §5 - hidden, not
	disabled): "New" needs `create`, inline edits need `edit` (every column is
	read-only otherwise), CSV import needs `import` (create AND edit), export
	needs only `list`. The server's `RoleGuard` / Tauri's `require_role` stay the real
	check (conventions §1). A LAN viewer-public session is a `viewer`.

	Slots (snippets):
	- `actions`: extra `MenuItem`s at the start of the "..." menu (the items daily report).
	- `viewMenu`: extra entries at the end of the "View" menu.
	- `beforeGrid`: above the grid (KPIs etc.), below the import panel.
	- `annotation`: the demo annotation's paragraphs, instead of `demoNotes`.
	- `detailAfter`: below the form in the detail drawer (`ResourceDetail`'s
	  `after`; the items attachments and comments panels). What a panel reports
	  through `setUnsaved` is part of `hasPendingChanges()`, so closing the
	  drawer or moving to another record asks first.

	Detail drawer (#591, B-3): the small button at the start of each row (and
	a read-only grid's row click / a double-click on a read-only cell) opens
	the record in a right-hand `Drawer` with `ResourceDetail`, next to the list.
	The URL carries `?id=<id>` (replaceState: opening does not add history
	entries), so the link can be shared; a URL with `?id=` opens the drawer;
	closing removes it. The header has previous / next (also Alt+Up / Alt+Down
	while focus is in the drawer) in the order on screen - within the rows the
	grid has (server mode: the loaded ones) - and "open as a page" to the
	`/<path>/[id]` route, which stays (direct links, and the create page).
	Under 768px the drawer is not used: opening goes to that page. Closing,
	moving and expanding with unsaved edits go through a confirmation.

	History tab (#591, stage 2): for `admin` only (and not in the browser-only
	demo, which has no audit log), the drawer has "Details" / "History" tabs;
	"History" lists the audit log of this record (`ResourceHistory`), read when
	the tab is opened. The form stays mounted (hidden) while the history shows,
	so unsaved edits survive a tab switch. Other roles see the drawer as before.

	The definition is read ONCE, when the component is created (the (app)
	layout keys every page on its route).

	Like everything under `lib/resource/`, this must not import an optional
	asset (attachments, reports, ...; conventions §4, `verify:architecture`
	rule `resource-no-optional`): optional extras come in through the slots.
-->
<script lang="ts">
	import { onDestroy, tick, untrack, type Snippet } from 'svelte';
	import {
		FilterChips,
		GridState,
		csvFilename,
		csvForExcel,
		filterRows,
		searchRows,
		toCsv,
		type CellEdit,
		type GridBulkActionsContext,
		type GridColumn,
		type RowId
	} from '@banto/grid-svelte';
	import {
		createSavedSetting,
		currentSessionScope,
		isCurrentSessionScope,
		getDataProvider,
		conflictOf,
		getSessionController,
		invalidate,
		isNetworkError,
		isProviderError,
		loadActiveListMode,
		loadLastOpenedId,
		loadListViewState,
		saveActiveListMode,
		saveListViewState,
		takeLastEditedRecord,
		type SavedSetting
	} from '@banto/admin-core';
	import type { FormSchema } from '@banto/forms';
	import { goto, replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import {
		Bookmark,
		ChevronDown,
		ChevronUp,
		Copy,
		Download,
		Ellipsis,
		Eye,
		Maximize2,
		Pencil,
		Plus,
		Search,
		SearchX,
		SlidersHorizontal,
		Upload
	} from '@lucide/svelte';
	import {
		Button,
		Drawer,
		EmptyState,
		IconButton,
		Menu,
		MenuGroup,
		MenuItem,
		MenuSeparator,
		Modal,
		PageHeader,
		Tabs,
		type TabItem
	} from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { saveErrorMessage } from '#lib/banto/connectionRecovery.js';
	import { formatCount, gridMessages } from '#lib/banto/i18n.js';
	import { getBantoMode, getUiSettings } from '#lib/banto/setup.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import { settings } from '#lib/settings.svelte.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { isAdmin } from '#lib/permissions.js';
	import { isAuditLogAvailable } from '#lib/banto/auditLogAdmin.js';
	import { resolveAppPath, type AppPath } from '#lib/appPath.js';
	import AnnotationButton from '#lib/components/AnnotationButton.svelte';
	import AnnotationDrawer from '#lib/components/AnnotationDrawer.svelte';
	import { detailHref, duplicateHref, resourceColumns } from './columns';
	import { createSharedViews, type SharedWriteResult } from './sharedViews.svelte';
	import {
		BULK_DELETE_MAX_ROWS,
		bulkDeleteOffered,
		captureSendGuard,
		captureViewGuard,
		refreshCapturedVersions,
		runBulkDelete,
		settleVersionsAfterConflict,
		type PendingVersionRefresh,
		updateVersionCapture,
		type VersionCapture
	} from './bulkDelete';
	import { LOCK_VERSION_FIELD, lockVersionOf } from './conflict';
	import { offerUndoDelete, trashAvailability } from '#lib/banto/trashUndo.js';
	import {
		buildImportPreview,
		canRunImport,
		numericFields,
		previewImportFields,
		toImportPayload,
		withImportResult,
		type ImportPreviewState
	} from './csvImport';
	import {
		assignTarget,
		autoMapping,
		parseImportSource,
		unmatchedIndexes,
		type ImportSource,
		type ImportTarget
	} from './csvMapping';
	import {
		forgetCsvMapping,
		isWorthRemembering,
		loadCsvMapping,
		saveCsvMapping
	} from './csvMappingStore';
	import { decodeCsvBytes } from './csvDecode';
	import {
		composeEditableValues,
		editableFieldNames,
		exportListParams,
		initialLoadMode,
		listLoadModes
	} from './listState';
	import { pickSelectedRows, readAllRows } from './exportRows';
	import { ListModeState } from './listMode.svelte';
	import {
		SAVED_VIEW_LIMIT,
		VIEW_LABEL_MAX,
		canSaveListViews,
		definitionPinned,
		newSavedViewId,
		parseSavedViews,
		presetViewContent,
		presetViewLinkRequest,
		menuViews,
		VIEW_STRICT_PARAM,
		viewFitsFields,
		viewLinkId,
		viewLinkParamNames,
		removeSavedView,
		sameViewContent,
		savedViewsKey,
		serializeSavedViews,
		sharedViewsSupported,
		upsertSavedView,
		viewForFields,
		type ListViewContent,
		type SavedListView
	} from './listViews';
	import { duplicateOffered } from './duplicate';
	import { resourcePermissions } from './permissions';
	import { bulkDeleteConfirmText } from './deleteConfirmText';
	import { bulkEditFieldsOf, bulkEditOffered } from './bulkEdit';
	import BulkEditDialog from './BulkEditDialog.svelte';
	import { deleteFate } from './trashAvailability';
	import { createRowSaveQueue } from './rowSaveQueue';
	import ResourceClientGrid from './ResourceClientGrid.svelte';
	import ResourceDetail from './ResourceDetail.svelte';
	import type { SetAfterUnsaved } from './afterUnsaved.svelte';
	import ResourceHistory from './ResourceHistory.svelte';
	import ResourceImportPanel from './ResourceImportPanel.svelte';
	import ResourceServerGrid from './ResourceServerGrid.svelte';
	import type { AppResourceDefinition, ListLoadMode, ResourceRow } from './types';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();

	interface Props {
		resource: AppResourceDefinition;
		actions?: Snippet;
		viewMenu?: Snippet;
		beforeGrid?: Snippet;
		annotation?: Snippet;
		detailAfter?: Snippet<[{ id: number; canWrite: boolean; setUnsaved: SetAfterUnsaved }]>;
	}

	// `actions` is renamed: PageHeader's own `actions` snippet below shadows the name.
	let {
		resource,
		actions: extraActions,
		viewMenu,
		beforeGrid,
		annotation,
		detailAfter
	}: Props = $props();

	// Read once (see the component doc above); `untrack` says so explicitly.
	const def = untrack(() => resource);
	const name = def.name;
	const createHref = resolveAppPath(`${def.path}/new` as AppPath);

	// ADR-0030 §5 / spec M10 RBAC: a `viewer` gets a read-only list (no "New",
	// no inline cell editing below).
	const perms = $derived(resourcePermissions(def, sessionStore.role));
	// The row's open button and row menu say what the detail will allow: its
	// form takes input exactly when `perms.edit` (ResourceDetail's `canSave`).
	const RowOpenIcon = $derived(perms.edit ? Pencil : Eye);

	// Issue #215: a list -> detail -> save/cancel -> list round trip must
	// restore the filter/sort the user had, not reset to the page's own
	// defaults. Persistence is `@banto/admin-core`'s `saveListViewState`/
	// `loadListViewState` (sessionStorage-backed, see that module's doc
	// comment) keyed per load mode - the client and server grids keep
	// independent GridStates/column sets (spec §4.1/§4.3), so their saved
	// sort/filters/groupBy must not bleed into each other.
	const CLIENT_VIEW_KEY = `${name}:client`;
	const SERVER_VIEW_KEY = `${name}:server`;

	// Issue #215/#255 (4th review): the session this page instance was built
	// for. Every list-state read/write below passes it: reads only return
	// state saved by this scope's owner (another account's - or the public
	// viewer's - search terms are never restored, however the identity
	// changed), and writes stop the moment the session ends or changes
	// owner, so this instance cannot save its (old session's) GridState back
	// on behalf of the next session. `(app)/+layout.svelte` rebuilds the page
	// for the new session, which captures a fresh scope.
	const scope = currentSessionScope();
	// #1361: ask once per login whether this resource's deletes can be undone,
	// so the answer is there by the time a record's form (the drawer, or the
	// detail page) offers its delete. Only for someone who may delete.
	$effect(() => {
		if (def.trash === true && perms.delete) trashAvailability.prime();
	});

	// M5 Phase A (spec §4.1, §10) / ADR-0030 decision 3: `server` only unless
	// the definition offers both (items does, as the demo of the switch).
	// Restored from the last mode the user had (#215) - without this,
	// `lastOpenedId`/the restored filters of whichever mode was actually
	// active on save would silently go unused. `initialLoadMode` never picks a
	// mode the resource does not offer.
	const loadModes = listLoadModes(def);
	const hasClient = loadModes.includes('client');
	const hasServer = loadModes.includes('server');
	// #1366: a link may show the server grid for one visit (`view.strict=server`,
	// a navigation count's link). That is not the user's choice, so it is not
	// saved - `ListModeState.toSave` is then `null`.
	const modeState = new ListModeState(initialLoadMode(loadActiveListMode(scope, name), loadModes));
	const mode: ListLoadMode = $derived(modeState.shown);
	$effect(() => {
		const chosen = modeState.toSave;
		if (chosen !== null) saveActiveListMode(scope, name, chosen);
	});

	// #713: row selection, the bulk delete, the bulk edit (#1362) and the export
	// of the selected rows (#1354). Not part of GridState (saved views): a selection is a moment's
	// work.
	//
	// The bulk delete is offered only when the resource opts in
	// (`bulkDelete: true`), the provider has `deleteMany` and the user may delete
	// (`bulkDeleteOffered`). Rows can be selected when that, the bulk edit
	// (`bulkEditOffered`) or the CSV export (`canExport`) is offered; otherwise
	// neither the checkboxes nor the bar exist on this page.
	const canBulkDelete = $derived(
		bulkDeleteOffered({
			resourceOptIn: def.bulkDelete,
			provider: getDataProvider(),
			canDelete: perms.delete
		})
	);
	// M15 Phase C: CSV export.
	const exportOption = def.csv?.export;
	const toFolder = typeof exportOption === 'object' ? exportOption.toFolder : undefined;
	const canExport = $derived(perms.export && exportOption !== undefined && exportOption !== false);
	const bulkEditFields = bulkEditFieldsOf(def);
	const canBulkEdit = $derived(
		bulkEditOffered({
			bulkEdit: def.bulkEdit,
			provider: getDataProvider(),
			canEdit: perms.edit
		})
	);
	const hasBulkAction = $derived(canBulkDelete || canBulkEdit);
	const canSelect = $derived(hasBulkAction || canExport);
	let bulkEditDialog: BulkEditDialog | undefined = $state();
	let selectedIds: RowId[] = $state([]);
	let bulkDeleting = $state(false);
	// Each selected row's `version` as it was when the row was selected
	// (`bulkDelete.ts`): by the time delete is pressed, a server-mode row may
	// have left the loaded window and could no longer be looked up.
	let selectedVersions: VersionCapture = new Map();
	function handleSelectionChange(ids: RowId[]): void {
		selectedVersions = updateVersionCapture(selectedVersions, ids, (id) => currentRowLookup?.(id));
	}
	function clearSelection(): void {
		selectedIds = [];
		selectedVersions = new Map();
		pendingVersionRefresh = null;
	}
	// Set by a conflict; the next time a list load settles SUCCESSFULLY in the
	// same view generation, the captured versions of the conflicting request's
	// ids (still selected, loaded) are replaced by the fresh rows' (once). A
	// failed load keeps it; a changed view drops it (`bulkDelete.ts`).
	let pendingVersionRefresh: PendingVersionRefresh | null = null;
	function handleListLoadSettled(outcome: { ok: boolean }): void {
		const step = settleVersionsAfterConflict(
			pendingVersionRefresh,
			viewKey,
			outcome.ok,
			selectedVersions,
			(id) => currentRowLookup?.(id)
		);
		pendingVersionRefresh = step.pending;
		selectedVersions = step.capture;
	}
	let destroyed = false;
	onDestroy(() => {
		destroyed = true;
	});

	/**
	 * Delete the selected rows with ONE all-or-nothing `deleteMany` request
	 * (`bulkDelete.ts` holds the decisions): the role check, every record's
	 * optimistic-lock check and the audit entry are the backend's, on both
	 * transports (conventions §1).
	 *
	 * - A selection sends the ids with the versions captured at selection.
	 * - "All matching" (server mode) first reads what the list's conditions
	 *   match NOW - the grid's sort and filters and the page's search term -
	 *   and sends those ids and versions: the confirmation shows that count,
	 *   only rows that were read are deleted, and a later change is a conflict.
	 * - Nothing is sent when the session changed (or the page went away)
	 *   between the press and the request.
	 */
	async function bulkDelete(context: GridBulkActionsContext): Promise<void> {
		if (!canBulkDelete || bulkDeleting || context.ids.length === 0) return;
		const provider = getDataProvider();
		const deleteMany = provider.deleteMany;
		if (!deleteMany) return;
		// Captured at the press, before the read and the dialog. The page's own
		// `scope` counts too: an instance left over from an earlier session
		// (until the layout rebuilds it) never sends.
		const canSend = captureSendGuard({
			capture: currentSessionScope,
			isCurrent: isCurrentSessionScope,
			isDestroyed: () => destroyed || !isCurrentSessionScope(scope),
			// The read of "all matching" and the dialog take a while: a search or
			// a mode change meanwhile (it empties the selection) makes the count
			// and the ids stale.
			view: () => viewKey
		});
		const sameView = captureViewGuard(() => viewKey);
		// The session the request goes out in (`canSend` refuses any other).
		const sentAs = currentSessionScope();
		if (!canSend()) return;
		// Set before the dialog: the button stays off while it is open too.
		bulkDeleting = true;
		try {
			const outcome = await runBulkDelete(
				{
					ids: context.ids,
					allMatching: context.allMatching,
					capture: selectedVersions,
					// What ResourceServerGrid is sending for the rows on screen.
					conditions: {
						sort: serverGridState.sort,
						filters: serverGridState.filters,
						search: search.trim() === '' ? undefined : search
					}
				},
				{
					getList: (params) => provider.getList<ResourceRow>(name, params),
					deleteMany: (target) => deleteMany.call(provider, name, target),
					confirm: ({ count, allMatching }) =>
						confirmAction({
							title: m['resource.bulkDeleteTitle'](),
							message: bulkDeleteConfirmText(
								allMatching
									? m['resource.bulkDeleteConfirmMatching']({ count: formatCount(count) })
									: m['resource.bulkDeleteConfirm']({ count: formatCount(count) }),
								deleteFate({
									available: trashAvailability.uses(name),
									resourceOptIn: def.trash,
									provider
								})
							),
							confirmLabel: m['common.delete'](),
							danger: true
						}),
					canSend
				}
			);
			// The session changed or the page is gone: this instance says and
			// touches nothing more (the layout rebuilds the page for the new one).
			// A changed list only keeps the new selection: the delete itself (when
			// it ran) is still reported.
			if (outcome.kind === 'stale' || destroyed || !isCurrentSessionScope(scope)) return;
			switch (outcome.kind) {
				case 'cancelled':
					break;
				case 'done':
					// #1361: with the trash ids of the deleted rows, the notice carries
					// "undo" (one request restores them all). The confirmation above
					// stays either way.
					if (
						!outcome.trashIds ||
						!offerUndoDelete({
							resource: name,
							trashIds: outcome.trashIds,
							scope: sentAs,
							kind: 'many'
						})
					) {
						notify(
							'success',
							m['resource.bulkDeleteDone']({ count: formatCount(outcome.deleted) })
						);
					}
					if (sameView()) {
						context.clear();
						clearSelection();
					}
					invalidate(name);
					break;
				case 'conflict':
					// Nothing was deleted; the selection stays. Show the latest rows.
					notify('error', m['resource.bulkDeleteConflict']());
					if (sameView()) pendingVersionRefresh = { generation: viewKey, ids: [...context.ids] };
					invalidate(name);
					break;
				case 'tooMany':
					notify(
						'error',
						m['resource.bulkDeleteTooMany']({ max: formatCount(BULK_DELETE_MAX_ROWS) })
					);
					break;
				case 'versionMissing':
					notify('error', m['resource.bulkDeleteVersionMissing']());
					break;
				case 'noRows':
					notify('info', m['resource.bulkDeleteNoRows']());
					if (sameView()) {
						context.clear();
						clearSelection();
					}
					invalidate(name);
					break;
				case 'changed':
					notify('error', m['resource.bulkDeleteChanged']());
					break;
				case 'rejected':
					notify('error', m['resource.bulkDeleteRejected']());
					break;
				case 'error':
					notify('error', outcome.message);
					break;
			}
		} finally {
			bulkDeleting = false;
		}
	}

	/**
	 * Set the same values on the selected rows (#1362): the dialog owns the flow
	 * (`BulkEditDialog.svelte`); this page only says what its screen is at the
	 * press and applies the effects to it. As the bulk delete, it does not wait
	 * for inline edits still saving: their rows then conflict.
	 */
	function bulkEdit(context: GridBulkActionsContext): void {
		if (!canBulkEdit || bulkDeleting || context.ids.length === 0) return;
		const canSend = captureSendGuard({
			capture: currentSessionScope,
			isCurrent: isCurrentSessionScope,
			isDestroyed: () => destroyed || !isCurrentSessionScope(scope),
			view: () => viewKey
		});
		if (!canSend()) return;
		const sentAs = currentSessionScope();
		const ids = [...context.ids];
		void bulkEditDialog?.start({
			ids,
			allMatching: context.allMatching,
			capture: selectedVersions,
			// What ResourceServerGrid is sending for the rows on screen.
			conditions: {
				sort: serverGridState.sort,
				filters: serverGridState.filters,
				search: search.trim() === '' ? undefined : search
			},
			canSend,
			sessionCurrent: () =>
				!destroyed && isCurrentSessionScope(sentAs) && isCurrentSessionScope(scope),
			sameView: captureViewGuard(() => viewKey),
			apply: (after) => {
				if (after.clearSelection) {
					context.clear();
					clearSelection();
				}
				if (after.refreshVersions) pendingVersionRefresh = { generation: viewKey, ids };
				if (after.reload) invalidate(name);
			}
		});
	}

	const MODE_LABELS: Record<ListLoadMode, () => string> = {
		client: () => m['resource.modeClient'](),
		server: () => m['resource.modeServer']()
	};

	const groupByOptions = hasClient ? (def.list?.groupBy ?? []) : [];

	// `openCell` is the row's "open" button (#591, the snippet at the end of the markup).
	const baseColumns = resourceColumns(def, openCell);

	/**
	 * Force every column's `editable` off without the `edit` permission (spec
	 * M10 RBAC): `editable: false` disables BantoGrid's inline cell editor for
	 * that column entirely, same mechanism already used for naturally
	 * read-only columns like `updatedAt`/`open`.
	 */
	function withWritePermission(cols: GridColumn<ResourceRow>[]): GridColumn<ResourceRow>[] {
		if (perms.edit) return cols;
		return cols.map((column) => (column.editable ? { ...column, editable: false } : column));
	}

	const columns = $derived(withWritePermission(baseColumns));

	// M5 Phase B (spec §4.3): the client grid may rework the column set (items
	// adds a derived grouping column and per-column aggregates) through
	// `list.client.columns`; the server grid keeps `columns` as-is (grouping
	// has no server-mode equivalent yet). The permission is applied again to
	// the callback's result: a column the callback adds (or re-enables) must
	// not hand a viewer an inline editor.
	const toClientRow = def.list?.client?.toRow;
	const clientColumns = $derived.by((): GridColumn<ResourceRow>[] => {
		const reworked = def.list?.client?.columns?.(columns);
		return reworked ? withWritePermission(reworked) : columns;
	});

	// Owned here (not inside the grids) so the group-by <select>, the column
	// menu and CSV export can read / drive them directly (spec §4.1/§4.3,
	// M15 Phase C).
	// svelte-ignore state_referenced_locally
	const clientGridState = new GridState<ResourceRow>(clientColumns);
	// svelte-ignore state_referenced_locally
	const serverGridState = new GridState<ResourceRow>(columns);
	/** The column menu follows the active mode's GridState (separate column sets). */
	const columnsState = $derived(mode === 'client' ? clientGridState : serverGridState);
	/** The one visible column left stays checked and disabled (setColumnHidden refuses to hide it). */
	const lockedColumnId = $derived(
		columnsState.orderedColumns.length === 1 ? columnsState.orderedColumns[0]?.id : undefined
	);

	/**
	 * Pin / unpin a column from the column menu (#713). The menu lists pinned
	 * columns first, so the picked item's node moves - and a moved node loses
	 * focus, which would leave the open menu without keyboard control. Focus
	 * goes back to the item once the list has been redrawn.
	 */
	async function toggleColumnPinned(id: string): Promise<void> {
		const focused = document.activeElement;
		columnsState.toggleColumnPinned(id);
		await tick();
		if (
			focused instanceof HTMLElement &&
			focused.isConnected &&
			document.activeElement !== focused
		) {
			focused.focus();
		}
	}

	// Issue #215: restore whatever sort/filters/groupBy this session last
	// left each mode with, BEFORE either grid's first render (plain
	// synchronous assignment, not inside an $effect - `state.svelte.ts`'s
	// setters below are perfectly ordinary property writes, no different
	// from the constructor's own seeding a few lines up). Deliberately NOT
	// `GridState.hydrate()`: that also restores column order/widths/hidden,
	// which is issue #168's scope, not this one's - mixing the two would
	// silently start persisting column layout as a side effect of this fix.
	// `knownFields` (#255 review): drop any restored sort/filter whose field
	// isn't one of THIS session's actual columns - a schema/column change
	// between sessions must not resurrect a filter/sort the current screen
	// has no column for (`loadListViewState`'s own doc comment has the full
	// reasoning). `groupBy` must also be one of the definition's candidates.
	// #555 (3): the quick-search term is ONE value for the page (the box sits
	// in the toolbar, above whichever grid is shown), saved into both modes'
	// snapshots; the active mode's saved term wins on restore.
	// The column ids each grid has (fixed for the page's life: the definition
	// is read once). Also what a list view is narrowed to when applied.
	// svelte-ignore state_referenced_locally
	const clientFieldIds = clientColumns.map((column) => column.id);
	// svelte-ignore state_referenced_locally
	const serverFieldIds = columns.map((column) => column.id);
	// What each grid pins when a view says nothing about it (#713): a
	// definition view, or one saved before pinning.
	// svelte-ignore state_referenced_locally
	const clientDefaultPinned = definitionPinned(clientColumns);
	// svelte-ignore state_referenced_locally
	const serverDefaultPinned = definitionPinned(columns);
	const restoredSearch: Partial<Record<ListLoadMode, string>> = {};
	if (hasClient) {
		const clientSnapshot = loadListViewState(scope, CLIENT_VIEW_KEY, clientFieldIds);
		if (clientSnapshot) {
			restoredSearch.client = clientSnapshot.search;
			clientGridState.sort = clientSnapshot.sort;
			clientGridState.filters = clientSnapshot.filters;
			const groupBy = clientSnapshot.groupBy;
			if (
				groupBy &&
				clientFieldIds.includes(groupBy) &&
				groupByOptions.some((option) => option.field === groupBy)
			) {
				clientGridState.setGroupBy(groupBy);
			}
		}
	}
	if (hasServer) {
		const serverSnapshot = loadListViewState(scope, SERVER_VIEW_KEY, serverFieldIds);
		if (serverSnapshot) {
			restoredSearch.server = serverSnapshot.search;
			serverGridState.sort = serverSnapshot.sort;
			serverGridState.filters = serverSnapshot.filters;
		}
	}

	// #555 (3): quick search across the resource's text columns
	// (`ListParams.search`). `searchInput` follows the box keystroke by
	// keystroke; `search` - what the grids, the CSV export and the saved
	// snapshot use - follows it SEARCH_DEBOUNCE_MS after the last keystroke,
	// so typing a word is one query, not one per letter. Not a filter chip:
	// the box itself shows the term and clears it.
	const SEARCH_DEBOUNCE_MS = 300;
	// svelte-ignore state_referenced_locally
	let searchInput = $state(
		restoredSearch[mode] ?? restoredSearch.server ?? restoredSearch.client ?? ''
	);
	// svelte-ignore state_referenced_locally
	let search = $state(searchInput);
	// The list and selection a delete was pressed on: a counter bumped whenever
	// the mode, search, sort, filters, selection or "all matching" flag change,
	// so entering all-matching mode or A -> B -> A is seen too (a value-derived
	// key could not tell those apart).
	let allMatchingSelected = $state(false);
	let viewKey = $state(0);
	$effect(() => {
		void mode;
		void search;
		void serverGridState.sort;
		void serverGridState.filters;
		void selectedIds;
		void allMatchingSelected;
		untrack(() => {
			viewKey += 1;
		});
	});
	// #713: the two modes have different row sets, and a new search term
	// changes which rows the list (and "all matching") means - the grid cannot
	// see the term, so the page drops the selection (grid-svelte README).
	$effect(() => {
		void mode;
		void search;
		untrack(clearSelection);
	});
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	function handleSearchInput(): void {
		clearTimeout(searchTimer);
		searchTimer = setTimeout(() => {
			search = searchInput;
		}, SEARCH_DEBOUNCE_MS);
	}
	$effect(() => () => clearTimeout(searchTimer));

	// --- #555 (4): list views -------------------------------------------------
	//
	// A view = filters + sort + quick-search term + pinned columns
	// (`listViews.ts`). Applying one REPLACES what both grids had (each keeps
	// only the entries it has a column for), so the chips, the search box and
	// - in server mode - the fetched rows follow. Pinned columns (#713): a
	// saved view carries them; a view without them (a definition view, one
	// saved before pinning) puts each grid back to its column definitions'. Sources: the definition's `list.views`, the
	// views shared with everyone (#1312) and the user's own saved views in the
	// per-user UI settings. `?view=<id>` opens the list with one of them
	// (definition, then own, then shared); the parameter is then removed from
	// the URL (a reload must not re-apply it over what the user changed since).

	const presetViews = def.list?.views ?? [];
	const savedViewsSettingKey = savedViewsKey(name);
	// A grant session (LAN public viewer) shares one settings namespace across
	// every screen it runs on, so it gets the views but no "Save".
	const canSaveViews = $derived(
		savedViewsSettingKey !== null && canSaveListViews(getSessionController().snapshot)
	);
	const savedViewsSetting = savedViewsSettingKey
		? createSavedSetting<SavedListView[]>({
				provider: getUiSettings(),
				key: savedViewsSettingKey,
				parse: parseSavedViews,
				serialize: serializeSavedViews,
				fallback: () => []
			})
		: null;
	// `idle` until the first load starts. Saving waits for `ready`: a save
	// before the load answered would overwrite the views stored meanwhile.
	let savedViewsLoad: 'idle' | 'loading' | 'ready' | 'failed' = $state('idle');
	const savedViews = $derived(canSaveViews ? (savedViewsSetting?.saved ?? []) : []);
	// A view with a required argument (#882) is opened by a link only.
	const menuPresetViews = menuViews(presetViews);
	// #1312: every session reads the shared views; only `admin` gets the controls
	// that write them (the server decides).
	const sharedStore = sharedViewsSupported(name) ? createSharedViews(name) : null;
	const sharedViews = $derived(sharedStore?.views ?? []);
	const canShareViews = $derived(sharedStore !== null && isAdmin(sessionStore.role));
	const hasViewsMenu = $derived(
		menuPresetViews.length > 0 || canSaveViews || sharedViews.length > 0
	);
	let viewsMenuRef: Menu | undefined = $state();

	/** A `?view=` id that names a saved view, waiting for the saved views to load. */
	let pendingViewId: string | null = null;

	$effect(() => {
		if (!canSaveViews || !savedViewsSetting) return;
		untrack(() => {
			if (savedViewsLoad === 'idle') void loadSavedViews(savedViewsSetting);
		});
	});
	$effect(() => () => savedViewsSetting?.dispose());
	$effect(() => {
		if (!sharedStore) return;
		untrack(() => void loadSharedViews());
		return () => sharedStore.dispose();
	});

	/** Read the shared views: when the list opens, and again when the menu opens. */
	async function loadSharedViews(): Promise<void> {
		if (!sharedStore) return;
		await sharedStore.reload();
		retryPendingView();
		// The menu may be open: its height follows the number of views.
		await tick();
		viewsMenuRef?.reposition();
	}

	function retryPendingView(): void {
		const pending = pendingViewId;
		pendingViewId = null;
		if (pending) resolveViewRequest(pending, true, new URLSearchParams());
	}

	async function loadSavedViews(setting: SavedSetting<SavedListView[]>): Promise<void> {
		savedViewsLoad = 'loading';
		const result = await setting.load();
		if (result === 'stale') return;
		savedViewsLoad = result === 'failed' ? 'failed' : 'ready';
		retryPendingView();
	}

	function setGridView(state: GridState<ResourceRow>, content: ListViewContent): void {
		state.sort = [...content.sort];
		state.filters = [...content.filters];
		// Always present here: `viewForFields` was given the grid's defaults.
		if (content.pinned) state.pinned = [...content.pinned];
	}

	/** Apply a view to both grids and the search box. `refetch`: the server grid already exists. */
	function applyView(content: ListViewContent, refetch: boolean, strict = false): void {
		// A newer choice supersedes a `?view=` still waiting for the saved
		// views to load: it must not land over this one afterwards.
		pendingViewId = null;
		// `strict` (a link with arguments, #882): a grid that lacks a column the
		// conditions use is left as it is, never given a narrower view.
		if (hasClient && (!strict || viewFitsFields(content, clientFieldIds))) {
			setGridView(clientGridState, viewForFields(content, clientFieldIds, clientDefaultPinned));
		}
		if (hasServer && (!strict || viewFitsFields(content, serverFieldIds))) {
			setGridView(serverGridState, viewForFields(content, serverFieldIds, serverDefaultPinned));
		}
		clearTimeout(searchTimer);
		searchInput = content.search;
		search = content.search;
		// A server grid just asked for by a link is not mounted yet: its first
		// fetch carries the state set above.
		if (refetch && modeState.shown === 'server') serverGridRef?.applyStateParams();
	}

	/** `?view=<id>`: a definition view, else an own one, else a shared one (once loaded), else a notice. */
	function resolveViewRequest(
		id: string,
		refetch: boolean,
		params: Pick<URLSearchParams, 'getAll' | 'keys'>
	): void {
		// The newest link wins, applied or refused: an earlier `?view=` still
		// waiting for the saved views must not land after this one's answer.
		pendingViewId = null;
		const preset = presetViews.find((view) => view.id === id);
		if (preset) {
			// #882: a link with arguments is applied whole or not at all. #1366: so
			// is one marked `view.strict=server`, which also shows the server grid
			// for this visit (the saved load mode stays as it is).
			const request = presetViewLinkRequest(preset, params, {
				mode,
				hasServer,
				serverFields: serverFieldIds,
				clientFields: clientFieldIds
			});
			if (request.kind === 'refuse') {
				notify('info', m['resource.viewLinkNotApplicable']());
				return;
			}
			if (request.showServer) modeState.showServerForLink();
			applyView(request.content, refetch, request.strict);
			return;
		}
		// The mark is a promise about a definition view's conditions: a saved or
		// shared view cannot keep it, so it is not applied in its place.
		if (params.getAll(VIEW_STRICT_PARAM).length > 0) {
			notify('info', m['resource.viewLinkNotApplicable']());
			return;
		}
		if (canSaveViews && (savedViewsLoad === 'idle' || savedViewsLoad === 'loading')) {
			pendingViewId = id;
			return;
		}
		const own = savedViews.find((view) => view.id === id);
		if (!own && sharedStore && (sharedStore.load === 'idle' || sharedStore.load === 'loading')) {
			pendingViewId = id;
			return;
		}
		const saved = own ?? sharedStore?.views.find((view) => view.id === id);
		if (saved) applyView(saved, refetch);
		else notify('info', m['resource.viewNotFound']({ id }));
	}

	// The URL this page was created with: a definition view in it is applied
	// right here, before either grid exists (so the server grid's first fetch
	// already carries it). The effect below handles a later `?view=` (a link
	// to the same list while it is open) and removes the parameter.
	const initialUrl = page.url;
	const initialViewId = viewLinkId(initialUrl.searchParams);
	if (initialViewId || initialUrl.searchParams.has(VIEW_STRICT_PARAM)) {
		resolveViewRequest(initialViewId ?? '', false, initialUrl.searchParams);
	}

	$effect(() => {
		const url = page.url;
		const id = viewLinkId(url.searchParams);
		if (id === null) return;
		untrack(() => {
			if (url !== initialUrl) resolveViewRequest(id, true, url.searchParams);
			const next = new URL(url.href);
			// Only the view link's own names (`view`, `arg.*`): `id` and the rest stay.
			for (const key of viewLinkParamNames(next.searchParams)) next.searchParams.delete(key);
			try {
				replaceState(next, page.state);
			} catch {
				// Router not ready yet: the parameter stays, which only means a
				// reload applies the view again.
			}
		});
	});

	/** What the active grid shows now, as a view (for the menu's check mark and "Save"). */
	function currentViewContent(): ListViewContent {
		const state = mode === 'client' ? clientGridState : serverGridState;
		return {
			sort: $state.snapshot(state.sort),
			filters: $state.snapshot(state.filters),
			search,
			pinned: $state.snapshot(state.pinned)
		};
	}

	function isShownView(content: ListViewContent): boolean {
		const fields = mode === 'client' ? clientFieldIds : serverFieldIds;
		const defaultPinned = mode === 'client' ? clientDefaultPinned : serverDefaultPinned;
		return sameViewContent(viewForFields(content, fields, defaultPinned), currentViewContent());
	}

	/**
	 * Store the saved views `build` derives from the stored ones; on failure
	 * the menu keeps the stored ones. The whole read-modify-write runs one at
	 * a time: two deletes confirmed back to back must each start from what the
	 * previous one stored, or the second would write the first's view back.
	 * `build` returning `null` skips the write (resolves `null`).
	 */
	let savedViewsMutation: Promise<unknown> = Promise.resolve();
	function mutateSavedViews(
		build: (stored: SavedListView[]) => SavedListView[] | null
	): Promise<boolean | null> {
		const run = savedViewsMutation.then(async () => {
			const setting = savedViewsSetting;
			if (!setting) return false;
			const previous = setting.saved ?? [];
			const next = build(previous);
			if (next === null) return null;
			setting.set(next);
			const ok = await setting.save();
			if (!ok) setting.set(previous);
			return ok;
		});
		savedViewsMutation = run.catch(() => undefined);
		return run;
	}

	let saveViewOpen = $state(false);
	let saveViewName = $state('');
	let saveViewBusy = $state(false);

	/** #1312: save for everyone (`admin` only; off each time the dialog opens). */
	let saveViewShared = $state(false);
	const sharing = $derived(canShareViews && saveViewShared);
	const shareBlockedReason = $derived.by(() => {
		switch (sharedStore?.block) {
			case 'loading':
				return m['resource.viewShareLoading']();
			case 'failed':
				return m['resource.viewShareLoadFailed']();
			case 'unreadable':
				return m['resource.viewShareUnreadable']();
			default:
				return null;
		}
	});

	function openSaveView(): void {
		if (savedViewsLoad !== 'ready') {
			notify('error', m['resource.viewSaveFailed']());
			return;
		}
		saveViewName = '';
		saveViewShared = false;
		saveViewOpen = true;
	}

	/** Tell why a shared write did not happen (`done`, `cancelled` and `busy` say nothing). */
	function notifySharedFailure(result: SharedWriteResult, failed: () => string): void {
		if (result.kind === 'conflict') notify('error', m['resource.viewSharedConflict']());
		else if (result.kind === 'limit') {
			notify('error', m['resource.viewLimit']({ count: SAVED_VIEW_LIMIT }));
		} else if (result.kind === 'blocked') notify('error', shareBlockedReason ?? failed());
		else if (result.kind === 'error') {
			notify('error', `${failed()}: ${saveErrorMessage(result.error, failed)}`);
		}
	}

	/** The dialog stays open (with its input) unless the view was stored. */
	async function submitSharedView(label: string, content: ListViewContent): Promise<void> {
		if (!sharedStore) return;
		const result = await sharedStore.save(label, content, (existing) =>
			confirmAction({
				title: m['resource.viewOverwriteSharedTitle'](),
				message: m['resource.viewOverwriteSharedMessage']({ name: existing }),
				confirmLabel: m['resource.viewOverwriteConfirm']()
			})
		);
		if (result.kind === 'done') {
			notify('success', m['resource.viewSaved']({ name: label }));
			saveViewOpen = false;
		} else {
			notifySharedFailure(result, m['resource.viewSaveFailed']);
		}
	}

	async function deleteSharedView(view: SavedListView): Promise<void> {
		if (!sharedStore) return;
		const result = await sharedStore.remove(view.id, () =>
			confirmAction({
				title: m['resource.viewDeleteTitle'](),
				message: m['resource.viewDeleteSharedMessage']({ name: view.label }),
				confirmLabel: m['common.delete'](),
				danger: true
			})
		);
		if (result.kind === 'done') {
			notify('success', m['resource.viewDeleted']({ name: view.label }));
		} else {
			notifySharedFailure(result, m['resource.viewDeleteFailed']);
		}
	}

	async function submitSaveView(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		const label = saveViewName.trim();
		if (!savedViewsSetting || saveViewBusy || label === '') return;
		const content = { ...currentViewContent(), search: searchInput };
		saveViewBusy = true;
		try {
			if (sharing) {
				await submitSharedView(label, content);
				return;
			}
			const ok = await mutateSavedViews((stored) => {
				const result = upsertSavedView(stored, label, content, () => newSavedViewId(stored));
				return result.kind === 'limit' ? null : result.views;
			});
			if (ok === null) {
				notify('error', m['resource.viewLimit']({ count: SAVED_VIEW_LIMIT }));
			} else if (ok) {
				notify('success', m['resource.viewSaved']({ name: label }));
				saveViewOpen = false;
			} else {
				notify('error', m['resource.viewSaveFailed']());
			}
		} finally {
			saveViewBusy = false;
		}
	}

	async function deleteSavedView(view: SavedListView): Promise<void> {
		const confirmed = await confirmAction({
			title: m['resource.viewDeleteTitle'](),
			message: m['resource.viewDeleteMessage']({ name: view.label }),
			confirmLabel: m['common.delete'](),
			danger: true
		});
		if (!confirmed || !savedViewsSetting) return;
		if (await mutateSavedViews((stored) => removeSavedView(stored, view.id))) {
			notify('success', m['resource.viewDeleted']({ name: view.label }));
		} else {
			notify('error', m['resource.viewDeleteFailed']());
		}
	}

	// Persist on every sort/filter/groupBy change - cheap (a small JSON blob
	// into sessionStorage) and keeps the saved snapshot live even if the user
	// never leaves this page instance before closing the tab mid-session.
	$effect(() => {
		if (!hasClient) return;
		saveListViewState(scope, CLIENT_VIEW_KEY, {
			sort: clientGridState.sort,
			filters: clientGridState.filters,
			groupBy: clientGridState.groupBy,
			search
		});
	});
	$effect(() => {
		if (!hasServer) return;
		saveListViewState(scope, SERVER_VIEW_KEY, {
			sort: serverGridState.sort,
			filters: serverGridState.filters,
			search
		});
	});

	// The row most recently opened for this RESOURCE (#215's "直前の作業位置
	// を見つけられるようにする" - via `rowClass` highlighting below, rather
	// than scroll restoration). Deliberately ONE value shared by both load
	// modes (admin-core's `saveLastOpenedId` doc comment explains why), and
	// stored by ResourceDetail itself (`saveLastOpenedId` on mount), the one
	// place every way of opening a record passes through - the detail page and
	// the drawer below (#591) alike. Read from storage once (returning from the
	// detail page remounts this page); the drawer then updates it as it shows
	// a record, so the highlight follows previous / next too.
	let lastOpenedId: string | number | null = $state(loadLastOpenedId(scope, name));

	// --- #591 (B-3): the detail drawer ---------------------------------------

	/** Below this width the drawer is not used: opening goes to the detail page. */
	const NARROW_DETAIL_QUERY = '(max-width: 767.98px)';
	const DRAWER_PARAM = 'id';
	const drawerMessages = { overlayClose: () => m['common.close']() };

	/** The record the drawer shows (`null` = none). A `?id=` value stays a string until it parses. */
	let drawerId: string | number | null = $state(null);
	let drawerOpen = $state(false);
	/** The id the drawer was opened with, to put focus back on another row's button when it moved. */
	let drawerOpenedWith: string | number | null = null;
	/** Bumped by every show / close: an answer to a confirmation that is no longer current is dropped. */
	let drawerGeneration = 0;
	/** A discard confirmation is on screen: a second request waits for it instead of asking twice. */
	let drawerConfirming = false;
	let detailRef: ReturnType<typeof ResourceDetail> | undefined = $state();
	let drawerBodyEl: HTMLDivElement | undefined = $state();

	// The active grid's "row next to this one" (BantoGrid's `adjacentRow`).
	let adjacentLookup:
		((rowId: string | number, delta: number) => ResourceRow | undefined) | undefined = $state.raw();
	const registerAdjacentRow = (lookup: typeof adjacentLookup): void => {
		adjacentLookup = lookup;
	};

	/** A `?id=` value as the rows hold ids (integers), so it matches `row.id`. */
	function normalizeId(id: string | number): string | number {
		if (typeof id === 'number') return id;
		return /^-?\d+$/.test(id) && Number.isSafeInteger(Number(id)) ? Number(id) : id;
	}

	const drawerRowId = $derived(drawerId === null ? null : normalizeId(drawerId));

	// --- #591 stage 2: the drawer's "History" tab ----------------------------
	/** Who may read the audit log (the server's `audit_log_list` is `admin`-only and stays the real check), and only where there is one. */
	const historyAvailable = $derived(isAdmin(sessionStore.role) && isAuditLogAvailable());
	let drawerTab = $state('detail');
	/** Bumped when a save answers while the History tab is open, so the list reads again. */
	let historyReloadKey = $state(0);
	const drawerTabs: TabItem[] = $derived([
		{ id: 'detail', label: m['resource.detailTab']() },
		{ id: 'history', label: m['resource.historyTab']() }
	]);
	/** The tab actually shown (without the tabs, always the form). */
	const historyShown = $derived(
		historyAvailable && drawerTab === 'history' && typeof drawerRowId === 'number'
	);
	const previousRow = $derived(
		drawerOpen && drawerRowId !== null ? adjacentLookup?.(drawerRowId, -1) : undefined
	);
	const nextRow = $derived(
		drawerOpen && drawerRowId !== null ? adjacentLookup?.(drawerRowId, 1) : undefined
	);

	function isNarrowViewport(): boolean {
		return typeof window !== 'undefined' && window.matchMedia(NARROW_DETAIL_QUERY).matches;
	}

	/** Put the shown record into the URL (or take it out) without a history entry or a navigation. */
	function writeDrawerParam(id: string | number | null): void {
		// From the address bar, not `page.url`: SvelteKit's shallow
		// `replaceState` leaves `page.url` as it was, so after opening the
		// drawer `page.url` still lacks `?id=` and closing would see nothing
		// to remove.
		const current = window.location.href;
		const next = new URL(current);
		if (id === null) next.searchParams.delete(DRAWER_PARAM);
		else next.searchParams.set(DRAWER_PARAM, String(id));
		if (next.href === current) return;
		try {
			replaceState(next, page.state);
		} catch {
			// Router not ready yet: the URL keeps its old value; the drawer is right.
		}
	}

	/**
	 * `Drawer` or `Modal` from the per-user "form display" setting (same props).
	 * Fixed when the panel opens and kept while it is open (and while it closes):
	 * swapping the component would rebuild `ResourceDetail` and drop an unsaved
	 * draft without `confirmLeaveRecord`. A change takes effect on the next open.
	 */
	let panelPresentation = $state(settings.formPresentation);
	const Panel = $derived(panelPresentation === 'dialog' ? Modal : Drawer);

	function showInDrawer(id: string | number): void {
		drawerGeneration++;
		if (!drawerOpen) {
			drawerOpenedWith = id;
			panelPresentation = settings.formPresentation;
		}
		drawerId = id;
		drawerOpen = true;
		lastOpenedId = normalizeId(id);
		writeDrawerParam(id);
	}

	function closeDrawerNow(): void {
		if (!drawerOpen) return;
		drawerGeneration++;
		const shown = drawerRowId;
		const openedWith = drawerOpenedWith === null ? null : normalizeId(drawerOpenedWith);
		drawerOpen = false;
		drawerId = null;
		drawerOpenedWith = null;
		drawerTab = 'detail';
		writeDrawerParam(null);
		// The Drawer gives focus back to the button that opened it. After a
		// move to another record, that record's button is the better place -
		// after the Drawer's own restore (a microtask), when it is on screen.
		if (shown !== null && shown !== openedWith) {
			setTimeout(() => {
				const button = pageEl?.querySelector<HTMLElement>(
					`[data-resource-open="${CSS.escape(String(shown))}"] button`
				);
				// Scrolled out of the virtualised grid: back to the grid itself.
				(button ?? pageEl?.querySelector<HTMLElement>('[role="grid"]'))?.focus();
			}, 0);
		}
	}

	/**
	 * `true` when the drawer may leave its record now: nothing unsaved, or
	 * the user chose to discard it. `false` also while another confirmation
	 * of this drawer is open, and when the drawer changed while asking.
	 */
	async function confirmLeaveRecord(): Promise<boolean> {
		if (!drawerOpen || !detailRef?.hasPendingChanges()) return true;
		// A save in flight cannot be called off: "discard" would be a lie (the
		// change still lands). Stay until it finishes; then nothing is pending.
		if (detailRef.isSaving()) return false;
		if (drawerConfirming) return false;
		const generation = drawerGeneration;
		drawerConfirming = true;
		try {
			const discard = await confirmAction({
				title: m['resource.discardTitle'](),
				message: m['resource.discardMessage'](),
				confirmLabel: m['unsaved.discard'](),
				danger: true
			});
			return discard && generation === drawerGeneration;
		} finally {
			drawerConfirming = false;
		}
	}

	/** Open a record from the list: the drawer, or the detail page on a narrow screen. */
	async function openRecord(id: string | number): Promise<void> {
		if (isNarrowViewport()) {
			void goto(detailHref(def, id));
			return;
		}
		if (drawerOpen && drawerRowId === normalizeId(id)) return;
		if (!(await confirmLeaveRecord())) return;
		showInDrawer(id);
	}

	/** Previous (-1) / next (+1) row in the list's order. Nothing at either end. */
	async function moveDrawer(delta: -1 | 1): Promise<void> {
		const target = delta < 0 ? previousRow : nextRow;
		if (!target) return;
		if (!(await confirmLeaveRecord())) return;
		// `{#key drawerId}` replaces the form, so a focused field goes away and
		// focus would fall to <body> - out of the drawer, where Alt+Up / Down
		// no longer reach `handleDrawerKeydown`. Keep it in the drawer body.
		const focusWasInBody = drawerBodyEl?.contains(document.activeElement) ?? false;
		showInDrawer(target.id);
		if (!focusWasInBody) return;
		await tick();
		if (drawerBodyEl && !drawerBodyEl.contains(document.activeElement)) drawerBodyEl.focus();
	}

	/** The Drawer's Esc / scrim / × (sync): ask first when something would be lost. */
	function handleDrawerRequestClose(): boolean {
		if (!detailRef?.hasPendingChanges()) return true;
		void (async () => {
			if (await confirmLeaveRecord()) closeDrawerNow();
		})();
		return false;
	}

	/** The form's own "close" button: the same as the ×. */
	function closeDrawerFromDetail(): void {
		if (handleDrawerRequestClose()) closeDrawerNow();
	}

	/** "Open as a page": a real navigation, so the detail's unsaved guard asks. */
	function expandDrawer(): void {
		if (drawerId === null) return;
		void goto(detailHref(def, drawerId));
	}

	function handleDrawerSaved(row: ResourceRow): void {
		// The list refreshes itself (`createFormResource` invalidates the
		// resource); only the #215 "left the filter" check is ours.
		checkFilterExclusion(row);
		// A save that answered after the History tab was opened: read it again.
		if (historyShown) historyReloadKey++;
	}

	// Alt+Up / Alt+Down: previous / next, only while focus is in the drawer
	// (the grid's own arrows are not touched). Not on a <select>, where
	// Alt+Down opens the list of options.
	function handleDrawerKeydown(event: KeyboardEvent): void {
		if (!drawerOpen || !event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
		// A field already used the key (DateInput / DateTimeInput open their
		// picker on Alt+Down and prevent the default): leave it to the field.
		if (event.defaultPrevented) return;
		if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
		const dialog = drawerBodyEl?.closest('[role="dialog"]');
		const target = event.target;
		if (!dialog || !(target instanceof Node) || !dialog.contains(target)) return;
		if (target instanceof HTMLSelectElement) return;
		event.preventDefault();
		void moveDrawer(event.key === 'ArrowUp' ? -1 : 1);
	}

	// `?id=` in the URL: opening the page with it, or a later navigation to
	// the same list with another value (a link, the browser's address bar).
	// A navigation already went through the detail's unsaved guard, so this
	// follows it without asking again. Our own replaceState lands here too,
	// with the value the drawer already has - nothing to do then.
	$effect(() => {
		const raw = page.url.searchParams.get(DRAWER_PARAM);
		untrack(() => {
			if (raw === null || raw === '') {
				closeDrawerNow();
				return;
			}
			if (drawerOpen && drawerId !== null && String(drawerId) === raw) return;
			if (isNarrowViewport()) {
				void goto(detailHref(def, raw), { replaceState: true });
				return;
			}
			showInDrawer(raw);
		});
	});

	function handleRowClick(row: ResourceRow) {
		void openRecord(row.id);
	}

	// #1359: the row context menu ("open" / "duplicate"), only where duplicate is
	// offered. It acts on the row it was opened on, whatever the selection.
	const offersDuplicate = $derived(duplicateOffered(def, perms));
	let rowMenu: ReturnType<typeof Menu> | undefined = $state();
	let menuRow: ResourceRow | null = $state(null);

	function openRowMenu(row: ResourceRow, position: { x: number; y: number }): void {
		menuRow = row;
		rowMenu?.openAt(position);
	}

	/** Issue #215: highlight whichever row was last opened (any mode, any navigation path - see `lastOpenedId` above) - same `rowClass` mechanism audit-log's `+page.svelte` already uses for its selected-row accent. */
	function rowClass(row: ResourceRow): string | undefined {
		return lastOpenedId !== null && row.id === lastOpenedId
			? 'resource-row-last-opened'
			: undefined;
	}

	// Issue #215: "編集結果が絞り込みの条件から外れた場合も、フィルタを勝手に
	// 解除しない" - a detail page that just saved leaves a one-shot marker
	// (admin-core's `noteLastEditedRecord`/`takeLastEditedRecord`) with the
	// row's values AT SAVE TIME. Reusing `filterRows` (the exact function
	// BantoGrid's own client mode filters with) against the CURRENT mode's
	// restored filters answers "does this row still match?" without a round
	// trip - if not, explain it instead of silently clearing the filter.
	// Naturally one-shot and idempotent: `takeLastEditedRecord` clears the
	// marker on read, so a later re-run of this effect (e.g. `mode` toggled)
	// finds nothing and leaves `filterExclusionNotice` alone.
	let filterExclusionNotice: { id: string | number } | null = $state(null);
	$effect(() => {
		const record = takeLastEditedRecord(scope, name);
		if (!record) return;
		checkFilterExclusion({ ...record.values, id: record.id } as ResourceRow);
	});

	/** Show the notice when `values` (a row just saved) no longer matches the active filter / search. #591: the drawer's saves come here directly. */
	function checkFilterExclusion(values: ResourceRow): void {
		// #255 review: the CLIENT grid filters `toRow(row)`, which may add a
		// derived field a filter matches against (items' `category`). The
		// check must run through the exact same derivation the grid renders
		// and filters with, or such a filter always reports a false "excluded".
		const isClient = mode === 'client';
		const row = isClient && toClientRow ? toClientRow(values) : values;
		const activeColumns = isClient ? clientColumns : columns;
		const activeFilters = isClient ? clientGridState.filters : serverGridState.filters;
		// #555 (3): the quick search narrows the list too.
		const term = untrack(() => search);
		if (
			searchRows(filterRows([row], activeFilters, activeColumns), term, activeColumns).length === 0
		) {
			filterExclusionNotice = { id: values.id };
		} else if (filterExclusionNotice !== null && filterExclusionNotice.id === values.id) {
			// #591 review: saved again in the drawer and back inside the filter.
			filterExclusionNotice = null;
		}
	}

	// Issue #284: inline edits and range pastes share ONE per-row save queue.
	// Saves for the same row run in order, and each request body is composed at
	// send time from the previous save's confirmed row + only that save's
	// changed columns - never from the stale `edit.row` snapshot, which used to
	// make an overlapping save revert the earlier one's column.
	const editableFields = editableFieldNames(def.schema as FormSchema);
	let currentRowLookup: ((rowId: string | number) => ResourceRow | undefined) | undefined;
	const registerCurrentRow = (lookup: typeof currentRowLookup): void => {
		currentRowLookup = lookup;
	};
	const saveQueue = createRowSaveQueue<ResourceRow>({
		save: (rowId, values) => getDataProvider().update<ResourceRow>(name, rowId, values),
		compose: (row, changes) => composeEditableValues(editableFields, row, changes),
		currentRow: (rowId) => currentRowLookup?.(rowId),
		isConflict: (err) => conflictOf(err) !== null,
		// Issue #638: send the version the edit was based on, not the one a
		// refetch brought in while the editor was open (see rowSaveQueue).
		lock: {
			versionOf: lockVersionOf,
			withVersion: (values, version) =>
				LOCK_VERSION_FIELD in values ? { ...values, [LOCK_VERSION_FIELD]: version } : values
		}
	});

	/**
	 * Issue #638: a cell edit / paste refused by the optimistic lock (someone
	 * else changed the row first) is not retried - the row goes back to the
	 * latest record and the user re-enters the value there. The latest record
	 * is the conflict's `current`; without one it is fetched. A fetched row is
	 * not shown over a newer one already on screen (a later save of the row
	 * may have landed while it was in flight), and when the fetch fails the
	 * row stays as displayed - the list reloads right after (`publishSaved`
	 * invalidates).
	 */
	async function latestRowAfterConflict(
		rowId: string | number,
		err: unknown,
		fallback: ResourceRow
	): Promise<ResourceRow> {
		const current = conflictOf(err)?.current;
		if (current) return current as ResourceRow;
		const shown = currentRowLookup?.(rowId) ?? fallback;
		try {
			const fetched = await getDataProvider().getOne<ResourceRow>(name, rowId);
			const shownNow = currentRowLookup?.(rowId) ?? shown;
			return (lockVersionOf(shownNow) ?? -Infinity) > (lockVersionOf(fetched) ?? -Infinity)
				? shownNow
				: fetched;
		} catch {
			return shown;
		}
	}

	// M3 (spec §4.5): commit a single inline cell edit. A validation error
	// from the provider is re-thrown as a plain Error so BantoGrid re-enters
	// edit mode on that cell and shows the message inline; any other
	// provider error is unexpected, so it's also toasted before rethrowing.
	//
	// BantoGrid's onCellEdit contract only understands `Error.message` - a
	// cell can display exactly one message, no structured shape - so when the
	// provider returns several field_errors (the full editable row is always
	// sent, so an edit to one field can surface a violation on another), we
	// must pick just one. Priority: the entry for the field the user actually
	// edited wins if present (that's the one they can see and fix inline);
	// only fall back to the first entry when the edited field itself has no
	// violation (rare - e.g. some other field was already invalid).
	//
	// Return the saved row to the resource-owning grid. It publishes that
	// row before invalidating, so the next edit merges against confirmed
	// values even while the follow-up list request is still in flight (spec §4.5).
	async function handleCellEdit(edit: CellEdit<ResourceRow>): Promise<ResourceRow> {
		try {
			const saved = await saveQueue.enqueue(
				edit.rowId,
				edit.row,
				{ [edit.field]: edit.value },
				edit.baseRow ?? edit.row
			);
			// #713: a selected row this user just edited keeps being deletable.
			selectedVersions = refreshCapturedVersions(selectedVersions, [saved]);
			return saved;
		} catch (err) {
			// Issue #638: resolve with the latest row (the grid shows it and
			// closes the editor) instead of keeping the refused value in the cell.
			if (conflictOf(err)) {
				notify('error', m['resource.conflictNotSaved']());
				return await latestRowAfterConflict(edit.rowId, err, edit.row);
			}
			if (isProviderError(err) && err.body.kind === 'validation') {
				const fieldError =
					err.body.field_errors.find((fe) => fe.field === edit.field) ?? err.body.field_errors[0];
				throw new Error(fieldError?.message ?? err.message, { cause: err });
			}
			notify('error', saveErrorMessage(err, m['connection.saveFailed']));
			// BantoGrid shows the thrown message in the cell and keeps what was
			// typed; a lost connection explains itself there too (Issue #637).
			throw isNetworkError(err) ? new Error(m['connection.saveFailed'](), { cause: err }) : err;
		}
	}

	// M3 (spec §4.5): a pasted TSV range can touch several rows/columns at
	// once. Group by row so multi-column pastes on one row become a single
	// queued save with all of that row's edited fields merged.
	async function handleRangePaste(
		edits: CellEdit<ResourceRow>[],
		info: { skipped: number }
	): Promise<ResourceRow[]> {
		const byRow = new Map<
			string | number,
			{ row: ResourceRow; changes: Record<string, unknown> }
		>();
		for (const edit of edits) {
			const entry = byRow.get(edit.rowId) ?? { row: edit.row, changes: {} };
			entry.changes[edit.field] = edit.value;
			byRow.set(edit.rowId, entry);
		}

		// Enqueue every row first (rows are independent lanes), then settle in
		// row order. A failed row only toasts; it never poisons later saves.
		const entries = [...byRow];
		const results = await Promise.allSettled(
			entries.map(([rowId, entry]) => saveQueue.enqueue(rowId, entry.row, entry.changes))
		);
		const saved: ResourceRow[] = [];
		// Issue #638: rows refused by the optimistic lock go back to their
		// latest record (published with the saved rows); one toast counts them.
		const conflicted: Promise<ResourceRow>[] = [];
		results.forEach((result, index) => {
			if (result.status === 'fulfilled') {
				saved.push(result.value);
				return;
			}
			const pasted = entries[index];
			if (pasted && conflictOf(result.reason)) {
				conflicted.push(latestRowAfterConflict(pasted[0], result.reason, pasted[1].row));
			} else {
				notify('error', saveErrorMessage(result.reason, m['connection.saveFailed']));
			}
		});
		const latest = await Promise.all(conflicted);

		if (saved.length > 0) {
			notify('success', m['resource.updatedCount']({ count: saved.length }));
		}
		if (latest.length > 0) {
			notify('error', m['resource.conflictNotSavedCount']({ count: latest.length }));
		}
		if (info.skipped > 0) {
			notify('info', m['resource.skippedCells']({ count: info.skipped }));
		}
		selectedVersions = refreshCapturedVersions(selectedVersions, saved);
		return [...saved, ...latest];
	}

	// --- M15 Phase C: CSV export -------------------------------------------

	/** CSV columns: every real column except the synthetic "open" link column (its accessor is `() => ''` - a blank, useless CSV cell/header). The same set a re-import maps against, so a round-tripped export re-imports cleanly. */
	const csvColumns = $derived(columns.filter((column) => column.id !== 'open'));

	/** Trigger a browser download of `content` named `filename` via a temporary Blob object URL - same pattern as `packages/charts/src/core/export.ts`'s `downloadSvg`. */
	function downloadTextFile(content: string, filename: string, mimeType: string): void {
		const blob = new Blob([content], { type: mimeType });
		const url = URL.createObjectURL(blob);
		try {
			const a = document.createElement('a');
			a.href = url;
			a.download = filename;
			document.body.appendChild(a);
			a.click();
			document.body.removeChild(a);
		} finally {
			URL.revokeObjectURL(url);
		}
	}

	let exporting = $state(false);

	/** The export stops once the screen is left or the session changes owner. */
	const isExportActive = () => !destroyed && isCurrentSessionScope(scope);

	// Export always reflects whichever grid is currently on screen: the
	// server grid's sort/filters are sent straight through to
	// getDataProvider().getList() (they ARE ListParams already); the client
	// grid instead applies sort/filters itself inside BantoGrid, so its
	// GridState is read the same way and forwarded through the same getList()
	// call - the DataProvider (InMemory/Tauri/REST) reproduces identical
	// filtering to what BantoGrid shows client-side (spec §4.1/§4.2 keep both
	// implementations in lockstep). Entries on a column that is not a real
	// resource column (a client-only derived field) are dropped
	// (`exportListParams`).
	//
	// #1354: with `selected` (the ids as they were at the press), the same read
	// is narrowed to those rows, so the list's order and the values of now are
	// kept. The selection itself is left as it is.
	async function handleExport(selected?: readonly RowId[]): Promise<void> {
		if (exporting || !canExport || !isExportActive()) return;
		exporting = true;
		try {
			// One provider for every page of this export.
			const provider = getDataProvider();
			const active = mode === 'client' ? clientGridState : serverGridState;
			const validFields = new Set(csvColumns.map((column) => column.id));
			const { sort, filters } = exportListParams(active, validFields);
			// #1325: every matching row, read in pages. The conditions are those of
			// the press (a later search must not change the pages half way).
			// #555 (3): the rows on screen are also narrowed by the quick search.
			const result = await readAllRows<ResourceRow>(
				(params) => provider.getList<ResourceRow>(name, params),
				{ sort, filters, search },
				{ isActive: isExportActive }
			);
			// Asked again after every await, as in the CSV import: nothing is
			// reported or saved for a session that no longer owns this screen.
			if (result.kind === 'stopped' || !isExportActive() || !canExport) return;
			if (result.kind === 'changed') {
				notify('error', m['resource.exportChanged']());
				return;
			}
			const { rows, missing } = selected
				? pickSelectedRows(result.rows, selected)
				: { rows: result.rows, missing: 0 };
			// None of the selected rows is left: no file.
			if (selected && rows.length === 0) {
				notify('info', m['resource.exportSelectedNone']({ count: formatCount(missing) }));
				return;
			}
			const csv = csvForExcel(toCsv(csvColumns, rows, { formulaSafe: true }));
			const filename = csvFilename(name);
			if (getBantoMode() === 'tauri' && toFolder) {
				// Desktop (finding⑤ Option A): WebView2 has no visible save
				// dialog for `<a download>`, so write into the app's
				// `exports/` folder and reveal it in Explorer instead - same
				// "no native save dialog in v1" fallback as
				// `openBackupsFolder`/backups' folder UX.
				const folderResult = await toFolder(csv, filename);
				// The file is saved (nothing to take back), but its path is not the
				// next session's to see.
				if (!isExportActive()) return;
				// Always show the saved path (the folder opens on success, but
				// the toast makes the location explicit so the file is never
				// "missing"). `opened: false` = non-Windows, where no folder opens.
				const done = { count: rows.length, path: folderResult.path };
				notify(
					'success',
					selected
						? folderResult.opened
							? m['resource.exportedSelectedToPath'](done)
							: m['resource.exportedSelectedToPathClosed'](done)
						: folderResult.opened
							? m['resource.exportedToPath'](done)
							: m['resource.exportedToPathClosed'](done)
				);
			} else {
				downloadTextFile(csv, filename, 'text/csv;charset=utf-8');
				notify(
					'success',
					selected
						? m['resource.exportedSelected']({ count: rows.length })
						: m['resource.exported']({ count: rows.length })
				);
			}
			if (missing > 0) {
				notify('info', m['resource.exportSelectedMissing']({ count: formatCount(missing) }));
			}
		} catch (err) {
			if (isExportActive()) notify('error', isProviderError(err) ? err.message : String(err));
		} finally {
			exporting = false;
		}
	}

	// --- M15 Phase C: CSV import (`csv.import`) -----------------------------

	const importOption = def.csv?.import;
	const canImport = $derived(perms.import && importOption !== undefined);
	const importPreviewFields = importOption ? previewImportFields(def, importOption) : [];
	const importNumericFields = numericFields(def);

	// Raw state: the parsed rows can be large, and each is replaced as a whole.
	let importPreview: ImportPreviewState | null = $state.raw(null);
	/** The selected file behind `importPreview`, parsed once. */
	let importSource: ImportSource | null = $state.raw(null);
	let importAssignment: ImportTarget[] = $state.raw([]);
	let importMappingOpen = $state(false);
	let importRemembered = $state(false);
	/** Remember the mapping if this import succeeds (the panel's checkbox, per file). */
	let importRemember = $state(true);
	const importRememberable = $derived.by(
		() =>
			importSource !== null &&
			isWorthRemembering(importSource.header, importAssignment, baseColumns)
	);
	let importSubmitting = $state(false);
	let importFileInput: HTMLInputElement | undefined = $state();

	function handleImportButtonClick(): void {
		if (importSubmitting) return;
		if (importOption?.available && !importOption.available()) {
			notify('info', m['resource.importUnavailable']());
			return;
		}
		importFileInput?.click();
	}

	// --- Empty list: next steps (#712) ---------------------------------------
	// What the grid shows when the list has no rows at all. The actions are the
	// header's own (same handlers, same permission / availability checks) and are
	// kept in ONE list, so a further first step can be added here later.
	interface EmptyAction {
		key: string;
		label: string;
		icon: typeof Plus;
		primary: boolean;
		disabled?: boolean;
		run: () => void;
	}
	const emptyActions = $derived.by((): EmptyAction[] => {
		const actions: EmptyAction[] = [];
		if (perms.create) {
			actions.push({
				key: 'create',
				label: m['resource.emptyCreate'](),
				icon: Plus,
				primary: true,
				run: () => void goto(createHref)
			});
		}
		// Unlike the header menu (which explains an unavailable import with a
		// toast), a first step that cannot work here is simply not offered.
		if (canImport && importOption && (importOption.available?.() ?? true)) {
			actions.push({
				key: 'import',
				label: m['resource.emptyImport'](),
				icon: Upload,
				primary: false,
				disabled: importSubmitting,
				run: handleImportButtonClick
			});
		}
		return actions;
	});
	// A search term or filter is narrowing the list: "no rows" then means "no
	// match", and the way on is to loosen the condition, not to add data.
	const listNarrowed = $derived(
		search.trim() !== '' ||
			(mode === 'client' ? clientGridState.filters : serverGridState.filters).length > 0
	);

	/**
	 * Counts file selections: reading is async, and only the latest one may set
	 * the preview. A selection also removes the preview on screen at once, so no
	 * import can run while a file is being read.
	 */
	let importSelection = 0;

	async function handleImportFileChange(event: Event): Promise<void> {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = ''; // allow re-selecting the same file (e.g. after fixing it) later
		// No new file while an import runs (its controls are disabled too).
		if (!file || !canImport || importSubmitting || !isCurrentSessionScope(scope)) return;
		const selection = ++importSelection;
		importPreview = null;
		// Another file was selected, the page was left or the session changed
		// while this one was read.
		const stale = () => selection !== importSelection || destroyed || !isCurrentSessionScope(scope);
		let bytes: Uint8Array;
		try {
			bytes = new Uint8Array(await file.arrayBuffer());
		} catch (err) {
			if (stale()) return;
			const reason = err instanceof Error ? err.message : String(err);
			notify('error', m['resource.csvReadFailed']({ reason }));
			return;
		}
		if (stale() || !importOption) return;
		const decoded = decodeCsvBytes(bytes);
		if (!decoded) {
			notify('error', m['resource.csvUnreadable']());
			return;
		}
		// Base columns, not the permission-narrowed ones: `editable` there marks
		// a writable schema field (the `import` permission implies `edit` anyway).
		const source = parseImportSource(decoded.text, baseColumns);
		if (!source) {
			notify('error', m['resource.csvEmpty']());
			return;
		}
		const remembered = loadCsvMapping(scope, name, source.header, baseColumns);
		const assignment = remembered ?? autoMapping(source.header, baseColumns);
		importSource = source;
		importAssignment = assignment;
		importRemembered = remembered !== null;
		importRemember = true;
		importMappingOpen = unmatchedIndexes(source, assignment).length > 0;
		importPreview = buildImportPreview(
			def,
			importOption,
			baseColumns,
			source,
			assignment,
			file.name,
			decoded.encoding
		);
	}

	/** Change one column's target: the preview is rebuilt from the parsed rows. */
	function handleImportAssign(index: number, target: ImportTarget): void {
		setImportAssignment(assignTarget(importAssignment, index, target));
	}

	/** Forget the mapping remembered for this header and go back to the automatic one. */
	function handleImportForget(): void {
		if (!importSource || importSubmitting || importPreview?.applied) return;
		forgetCsvMapping(scope, name, importSource.header, baseColumns);
		importRemembered = false;
		importMappingOpen = true;
		setImportAssignment(autoMapping(importSource.header, baseColumns));
	}

	function setImportAssignment(next: ImportTarget[]): void {
		const preview = importPreview;
		if (!preview || !importSource || !importOption) return;
		if (importSubmitting || preview.applied) return;
		importAssignment = next;
		// Rebuilt, so an earlier server error goes away with the old mapping.
		importPreview = buildImportPreview(
			def,
			importOption,
			baseColumns,
			importSource,
			importAssignment,
			preview.fileName,
			preview.encoding
		);
	}

	// Guarded a second time here (not just via the button's `disabled`, spec
	// M15: 実行ボタンを無効化) - items' server runs the whole batch
	// all-or-nothing, so sending it with known-bad rows would just get every
	// row rejected together.
	async function executeImport(): Promise<void> {
		const preview = importPreview;
		if (!preview || !importOption || !canImport || importSubmitting) return;
		if (!canRunImport(preview)) return;
		// As in `bulkDelete`: an instance left over from an earlier session (until
		// the layout rebuilds it) never sends.
		if (destroyed || !isCurrentSessionScope(scope)) return;
		// The result goes to the panel only if this preview is still the one shown.
		// The notification and the list reload happen either way.
		const selection = importSelection;
		// What is being sent, to remember if the whole of it succeeds.
		const header = importSource?.header;
		const assignment = importAssignment;
		const remember = importRemember;

		importSubmitting = true;
		try {
			// Same validated rows the preview table renders (issue #218).
			const result = await importOption.run(toImportPayload(preview.rows));
			// What was sent stays done on the server, but its result is not the new
			// session's to see. (Leaving the page in the same session still reports.)
			if (!isCurrentSessionScope(scope)) return;
			if (result.errors.length > 0) {
				// Keep the panel open so the user sees exactly what to fix. A
				// partial apply (a `run` that is not all-or-nothing) still
				// changed rows: reload the list, and the run button stays off.
				if (selection === importSelection) importPreview = withImportResult(preview, result);
				if (result.created + result.updated > 0) {
					notify(
						'error',
						m['resource.importPartialCount']({
							count: result.errors.length,
							created: result.created,
							updated: result.updated
						})
					);
					invalidate(name);
				} else {
					notify('error', m['resource.importFailedCount']({ count: result.errors.length }));
				}
			} else {
				if (header && remember) saveCsvMapping(scope, name, header, assignment, baseColumns);
				notify(
					'success',
					m['resource.importSucceeded']({ created: result.created, updated: result.updated })
				);
				// Both grids subscribe to `invalidate(<resource>)`: the server grid
				// refetches its blocks, the client grid its full list.
				invalidate(name);
				if (selection === importSelection) importPreview = null;
			}
		} catch (err) {
			if (!isCurrentSessionScope(scope)) return;
			notify('error', isProviderError(err) ? err.message : String(err));
		} finally {
			importSubmitting = false;
		}
	}

	const hasViewMenu = $derived(
		loadModes.length > 1 || groupByOptions.length > 0 || viewMenu !== undefined
	);
	const hasMoreMenu = $derived(
		canExport || (canImport && importOption !== undefined) || extraActions !== undefined
	);

	const demoNotes = def.demoNotes;
	const hasAnnotation = $derived(annotation !== undefined || demoNotes !== undefined);

	// FilterChips' last x / "clear all" removes the focused button itself;
	// hand focus to the grid instead of losing it to <body>.
	let pageEl: HTMLDivElement | undefined = $state();
	// Server mode only: chips change filters outside BantoGrid's header path.
	let serverGridRef: ReturnType<typeof ResourceServerGrid> | undefined = $state();
	function focusGrid() {
		pageEl?.querySelector<HTMLElement>('[role="grid"]')?.focus();
	}
	// #1325: the pressed button goes away with the client grid; keep the focus on the list.
	async function switchToServer() {
		modeState.choose('server');
		await tick();
		focusGrid();
	}
</script>

<div class="page" bind:this={pageEl}>
	<PageHeader hideTitle title={def.label} description={def.description?.()}>
		{#snippet actions()}
			<!-- #555 (3): quick search across the text columns. A real <label>
			     (its text visually hidden; the icon and placeholder show what the
			     box is for). -->
			<label class="search">
				<Search size={14} aria-hidden="true" />
				<span class="search-label">{m['resource.searchLabel']({ resource: def.label })}</span>
				<input
					class="banto-input search-input"
					type="search"
					placeholder={m['resource.searchPlaceholder']()}
					bind:value={searchInput}
					oninput={handleSearchInput}
				/>
			</label>
			<!-- #555 (4): named views (filters + sort + search term). The one
			     the list shows right now carries the check mark. -->
			{#if hasViewsMenu}
				<Menu
					bind:this={viewsMenuRef}
					label={m['resource.savedViewsMenu']()}
					placement="bottom-start"
				>
					{#snippet trigger(props)}
						<!-- Opening reads the shared views again (another admin's changes). -->
						<button
							{...props}
							type="button"
							class="banto-btn banto-btn--ghost views-trigger"
							onclick={(event) => {
								if (!props['aria-expanded']) void loadSharedViews();
								props.onclick(event);
							}}
							onkeydown={(event) => {
								// The menu takes (`preventDefault`) exactly the keys that open it.
								const wasOpen = props['aria-expanded'];
								props.onkeydown(event);
								if (!wasOpen && event.defaultPrevented) void loadSharedViews();
							}}
						>
							<Bookmark size={14} aria-hidden="true" />
							{m['resource.savedViewsMenu']()}
						</button>
					{/snippet}
					{#if menuPresetViews.length > 0}
						<MenuGroup label={m['resource.viewsPreset']()}>
							{#each menuPresetViews as view (view.id)}
								<MenuItem
									label={view.label()}
									checked={isShownView(presetViewContent(view))}
									onSelect={() => applyView(presetViewContent(view), true)}
								/>
							{/each}
						</MenuGroup>
					{/if}
					{#if sharedViews.length > 0}
						<MenuGroup label={m['resource.viewsShared']()}>
							{#each sharedViews as view (view.id)}
								<MenuItem
									label={view.label}
									checked={isShownView(view)}
									onSelect={() => applyView(view, true)}
								/>
							{/each}
						</MenuGroup>
					{/if}
					{#if savedViews.length > 0}
						<MenuGroup label={m['resource.viewsSaved']()}>
							{#each savedViews as view (view.id)}
								<MenuItem
									label={view.label}
									checked={isShownView(view)}
									onSelect={() => applyView(view, true)}
								/>
							{/each}
						</MenuGroup>
					{/if}
					{#if canSaveViews}
						{#if menuPresetViews.length > 0 || sharedViews.length > 0 || savedViews.length > 0}
							<MenuSeparator />
						{/if}
						<MenuItem
							label={m['resource.viewSave']()}
							disabled={savedViewsLoad !== 'ready'}
							onSelect={openSaveView}
						/>
						{#if savedViews.length > 0 || (canShareViews && sharedViews.length > 0)}
							<MenuGroup label={m['resource.viewDeleteGroup']()}>
								{#if canShareViews}
									{#each sharedViews as view (view.id)}
										<MenuItem
											label={m['resource.viewDeleteSharedItem']({ name: view.label })}
											danger
											disabled={sharedStore?.busy}
											onSelect={() => void deleteSharedView(view)}
										/>
									{/each}
								{/if}
								{#each savedViews as view (view.id)}
									<MenuItem
										label={m['resource.viewDeleteItem']({ name: view.label })}
										danger
										onSelect={() => void deleteSavedView(view)}
									/>
								{/each}
							</MenuGroup>
						{/if}
					{/if}
				</Menu>
			{/if}
			<!-- #555 (1): "New" is the only action left in view. Everything else is
			     in menus: "View" (how the list looks), "Columns" (which columns show)
			     and "…" (what to do with the data). -->
			{#if hasViewMenu}
				<Menu label={m['resource.viewMenu']()} placement="bottom-start">
					{#snippet trigger(props)}
						<button {...props} type="button" class="banto-btn banto-btn--ghost view-trigger">
							<SlidersHorizontal size={14} aria-hidden="true" />
							{m['resource.viewMenu']()}
						</button>
					{/snippet}
					{#if loadModes.length > 1}
						<MenuGroup label={m['resource.modeToggleAria']()}>
							{#each loadModes as option (option)}
								<MenuItem
									label={MODE_LABELS[option]()}
									checked={mode === option}
									onSelect={() => modeState.choose(option)}
								/>
							{/each}
						</MenuGroup>
					{/if}
					{#if groupByOptions.length > 0}
						<!-- Grouping exists in the client grid only (spec §4.3): in server
						     mode the items stay visible but disabled, and the heading says why. -->
						<MenuGroup
							label={mode === 'client'
								? m['resource.groupByMenu']()
								: m['resource.groupByClientOnly']()}
						>
							<MenuItem
								label={m['resource.groupNone']()}
								checked={mode === 'client' && !clientGridState.groupBy}
								disabled={mode !== 'client'}
								onSelect={() => clientGridState.setGroupBy(null)}
							/>
							{#each groupByOptions as option (option.field)}
								<MenuItem
									label={option.label()}
									checked={mode === 'client' && clientGridState.groupBy === option.field}
									disabled={mode !== 'client'}
									onSelect={() => clientGridState.setGroupBy(option.field)}
								/>
							{/each}
						</MenuGroup>
					{/if}
					{@render viewMenu?.()}
				</Menu>
			{/if}
			<!-- Column manager (spec §4.4, issue #168): toggles the SAME GridState
			     the active grid was handed, so hiding a column here immediately
			     drops it from that grid. Deliberately per-mode - the client and
			     server grids own separate GridStates (and separate column sets),
			     so one shared menu would show the wrong list for whichever mode
			     is not active. A checkbox-kind MenuItem stays open on pick, so
			     several columns can be toggled in one go. The second group pins
			     columns to the left (#713, `toggleColumnPinned`): the menu lists
			     pinned columns first, like the grid (Menu follows the DOM order). -->
			<Menu label={m['grid.columnsMenuTitle']()} placement="bottom-start">
				{#snippet trigger(props)}
					<button {...props} type="button" class="banto-btn banto-btn--ghost columns-trigger">
						{m['grid.columnsMenuButton']()}
						<span class="columns-count">
							{m['grid.columnsMenuCount']({
								visible: columnsState.orderedColumns.length,
								total: columnsState.allColumns.length
							})}
						</span>
					</button>
				{/snippet}
				<MenuGroup label={m['resource.columnsShowGroup']()}>
					{#each columnsState.allColumns as column (column.id)}
						{const locked = $derived(column.id === lockedColumnId)}
						<MenuItem
							kind="checkbox"
							label={column.header.trim() === '' ? column.id : column.header}
							checked={!columnsState.isHidden(column.id)}
							disabled={locked}
							title={locked ? m['grid.columnsMenuLastColumn']() : undefined}
							onSelect={() => columnsState.toggleColumnHidden(column.id)}
						/>
					{/each}
				</MenuGroup>
				<MenuGroup label={m['resource.columnsPinGroup']()}>
					{#each columnsState.allColumns as column (column.id)}
						{const label = $derived(column.header.trim() === '' ? column.id : column.header)}
						{const pinned = $derived(columnsState.isPinned(column.id))}
						<MenuItem
							kind="checkbox"
							{label}
							checked={pinned}
							title={pinned
								? m['grid.unpinColumn']({ header: label })
								: m['grid.pinColumn']({ header: label })}
							onSelect={() => void toggleColumnPinned(column.id)}
						/>
					{/each}
				</MenuGroup>
			</Menu>
			{#if hasMoreMenu}
				<Menu label={m['resource.moreMenu']()} placement="bottom-end">
					{#snippet trigger(props)}
						<button
							{...props}
							type="button"
							class={['banto-btn banto-btn--ghost more-trigger', exporting && 'banto-btn--loading']}
							aria-label={m['resource.moreMenu']()}
							aria-busy={exporting ? 'true' : undefined}
						>
							<!-- The menu closes on pick, so a running CSV export shows here
							     (same spinner as <Button loading>). -->
							{#if exporting}
								<span class="banto-btn__content"><Ellipsis size={16} aria-hidden="true" /></span>
								<span class="banto-btn__spinner" aria-hidden="true"></span>
							{:else}
								<Ellipsis size={16} aria-hidden="true" />
							{/if}
						</button>
					{/snippet}
					{@render extraActions?.()}
					{#if canExport}
						<MenuItem
							label={m['resource.exportCsv']()}
							icon={Download}
							disabled={exporting}
							onSelect={() => void handleExport()}
						/>
						<!-- #1354: "all matching" is what the item above writes. -->
						{#if selectedIds.length > 0 && !allMatchingSelected}
							<MenuItem
								label={m['resource.exportSelectedCsv']({ count: formatCount(selectedIds.length) })}
								icon={Download}
								disabled={exporting}
								onSelect={() => void handleExport([...selectedIds])}
							/>
						{/if}
					{/if}
					{#if canImport && importOption}
						<MenuItem
							label={m['resource.importCsv']()}
							icon={Upload}
							disabled={importSubmitting}
							onSelect={handleImportButtonClick}
						/>
					{/if}
				</Menu>
			{/if}
			{#if canImport && importOption}
				<input
					class="file-input"
					type="file"
					accept=".csv,.txt"
					aria-label={m['resource.importCsv']()}
					bind:this={importFileInput}
					disabled={importSubmitting}
					onchange={handleImportFileChange}
				/>
			{/if}
			{#if perms.create}
				<button
					type="button"
					class="banto-btn banto-btn--primary create-btn"
					onclick={() => goto(createHref)}
				>
					<Plus size={16} aria-hidden="true" />
					{m['resource.create']()}
				</button>
			{/if}
			{#if hasAnnotation}
				<AnnotationButton />
			{/if}
		{/snippet}
	</PageHeader>

	<!-- At the page root, not in PageHeader's actions: the header is a
	     containing block for fixed descendants (annotation.svelte.ts). -->
	{#if hasAnnotation}
		<AnnotationDrawer>
			{#if annotation}
				{@render annotation()}
			{:else if demoNotes}
				{#each demoNotes() as note, i (i)}
					<p>{note}</p>
				{/each}
			{/if}
		</AnnotationDrawer>
	{/if}

	<!-- #555 (4): name the current view and save it (personal UI settings). -->
	{#if canSaveViews}
		<Modal
			open={saveViewOpen}
			title={m['resource.viewSaveTitle']()}
			width="28rem"
			messages={{ overlayClose: () => m['common.close']() }}
			onRequestClose={() => !saveViewBusy}
			onclose={() => (saveViewOpen = false)}
		>
			<form class="save-view" onsubmit={submitSaveView}>
				<p class="save-view-hint">{m['resource.viewSaveHint']()}</p>
				<label class="save-view-field">
					<span>{m['resource.viewName']()}</span>
					<!-- svelte-ignore a11y_autofocus -->
					<input
						class="banto-input"
						type="text"
						required
						autofocus
						maxlength={VIEW_LABEL_MAX}
						bind:value={saveViewName}
					/>
				</label>
				{#if canShareViews}
					<div class="save-view-share">
						<label class="save-view-share-label">
							<!-- Stays clickable once checked, so it can always be cleared. -->
							<input
								type="checkbox"
								bind:checked={saveViewShared}
								disabled={saveViewBusy || (shareBlockedReason !== null && !saveViewShared)}
								aria-describedby="save-view-share-hint"
							/>
							<span>{m['resource.viewShare']()}</span>
						</label>
						<p id="save-view-share-hint" class="save-view-hint">
							{shareBlockedReason ?? m['resource.viewShareHint']()}
						</p>
					</div>
				{/if}
				<div class="save-view-actions">
					<Button
						variant="secondary"
						disabled={saveViewBusy}
						onclick={() => (saveViewOpen = false)}
					>
						{m['common.cancel']()}
					</Button>
					<Button
						variant="primary"
						type="submit"
						loading={saveViewBusy}
						disabled={saveViewName.trim() === '' || (sharing && shareBlockedReason !== null)}
					>
						{m['common.save']()}
					</Button>
				</div>
			</form>
		</Modal>
	{/if}

	<!-- Issue #215: the row just saved may no longer match the filter the
	     user still has active (restored from this session, above). Never
	     clear that filter for them - explain the mismatch instead, and let
	     them dismiss the notice once they've seen it. -->
	{#if filterExclusionNotice}
		<div class="filter-exclusion-notice">
			<span role="status">
				{m['resource.filterExcludedNotice']({ resource: def.label, id: filterExclusionNotice.id })}
			</span>
			<button
				type="button"
				class="banto-btn banto-btn--ghost"
				onclick={() => (filterExclusionNotice = null)}
			>
				{m['common.close']()}
			</button>
		</div>
	{/if}

	{#if importPreview && importSource && importOption && canImport}
		<ResourceImportPanel
			preview={importPreview}
			source={importSource}
			assignment={importAssignment}
			mappingOpen={importMappingOpen}
			remembered={importRemembered}
			onToggleMapping={() => (importMappingOpen = !importMappingOpen)}
			onAssign={handleImportAssign}
			rememberable={importRememberable}
			bind:remember={importRemember}
			onForget={handleImportForget}
			columns={baseColumns}
			rules={importOption.rules()}
			previewFields={importPreviewFields}
			numeric={importNumericFields}
			submitting={importSubmitting}
			onRun={executeImport}
			onCancel={() => (importPreview = null)}
		/>
	{/if}

	{@render beforeGrid?.()}

	<!-- #555 B-2: what the active mode's grid is filtered by, with x to remove.
	     Takes the same per-mode GridState as the grid below (and the Columns menu). -->
	<FilterChips
		state={mode === 'client' ? clientGridState : serverGridState}
		messages={gridMessages()}
		onEmpty={focusGrid}
		onchange={() => serverGridRef?.applyStateParams()}
	/>

	{#if mode === 'client'}
		<ResourceClientGrid
			resource={name}
			label={def.label}
			columns={clientColumns}
			state={clientGridState}
			{search}
			toRow={toClientRow}
			onRowClick={handleRowClick}
			onRowContextMenu={offersDuplicate ? openRowMenu : undefined}
			onCellEdit={handleCellEdit}
			onRangePaste={handleRangePaste}
			{rowClass}
			{registerCurrentRow}
			onLoadSettled={handleListLoadSettled}
			{registerAdjacentRow}
			selectable={canSelect}
			bind:selectedRowIds={selectedIds}
			onSelectionChange={handleSelectionChange}
			bulkActions={hasBulkAction ? bulkActions : undefined}
			empty={emptyList}
			onSwitchToServer={hasServer ? switchToServer : undefined}
		/>
	{:else}
		<ResourceServerGrid
			bind:this={serverGridRef}
			resource={name}
			label={def.label}
			{columns}
			state={serverGridState}
			{search}
			onRowClick={handleRowClick}
			onRowContextMenu={offersDuplicate ? openRowMenu : undefined}
			onCellEdit={handleCellEdit}
			onRangePaste={handleRangePaste}
			{rowClass}
			{registerCurrentRow}
			onLoadSettled={handleListLoadSettled}
			{registerAdjacentRow}
			selectable={canSelect}
			selectAllMatching={hasBulkAction}
			bind:allMatchingSelected
			bind:selectedRowIds={selectedIds}
			onSelectionChange={handleSelectionChange}
			bulkActions={hasBulkAction ? bulkActions : undefined}
			empty={emptyList}
		/>
	{/if}

	{#if offersDuplicate}
		<Menu bind:this={rowMenu} label={m['resource.rowMenu']({ id: String(menuRow?.id ?? '') })}>
			<MenuItem
				label={perms.edit ? m['resource.rowMenuEdit']() : m['resource.rowMenuOpen']()}
				icon={RowOpenIcon}
				onSelect={() => {
					if (menuRow) void openRecord(menuRow.id);
				}}
			/>
			<MenuItem
				label={m['resource.duplicate']()}
				icon={Copy}
				onSelect={() => {
					if (menuRow) void goto(duplicateHref(def, menuRow.id));
				}}
			/>
		</Menu>
	{/if}
</div>

<!-- #712: the grid's "no rows" body. Narrowed by a search / filter: say so, no
     first-step buttons. Otherwise the list is really empty: offer the actions
     that work here (`emptyActions`). -->
{#snippet emptyList()}
	{#if listNarrowed}
		<EmptyState
			icon={SearchX}
			title={m['resource.emptyFilteredTitle']()}
			description={m['resource.emptyFilteredDesc']()}
		/>
	{:else}
		<EmptyState
			title={m['resource.emptyTitle']({ resource: def.label })}
			description={emptyActions.length > 0 ? m['resource.emptyDesc']() : undefined}
			action={emptyActions.length > 0 ? emptyActionButtons : undefined}
		/>
	{/if}
{/snippet}

{#snippet emptyActionButtons()}
	<div class="empty-actions">
		{#each emptyActions as action (action.key)}
			<button
				type="button"
				class={['banto-btn', action.primary ? 'banto-btn--primary' : 'banto-btn--secondary']}
				data-empty-action={action.key}
				disabled={action.disabled}
				onclick={action.run}
			>
				<action.icon size={16} aria-hidden="true" />
				{action.label}
			</button>
		{/each}
	</div>
{/snippet}

<!-- #713 / #1362: the bulk bar's actions. Only passed when there is one. In
     "all matching" mode the count is the list's total (`matchingCount`); the
     dialog shows the count actually read. -->
{#snippet bulkActions(context: GridBulkActionsContext)}
	{#if canBulkEdit}
		<button
			type="button"
			class="banto-btn banto-btn--secondary"
			disabled={bulkDeleting}
			onclick={() => bulkEdit(context)}
		>
			{m['resource.bulkEdit']()}
		</button>
	{/if}
	{#if canBulkDelete}
		<button
			type="button"
			class="banto-btn banto-btn--danger"
			disabled={bulkDeleting}
			onclick={() => void bulkDelete(context)}
		>
			{m['resource.bulkDelete']({
				count: formatCount(context.allMatching ? context.matchingCount : context.ids.length)
			})}
		</button>
	{/if}
{/snippet}

{#if canBulkEdit}
	<BulkEditDialog bind:this={bulkEditDialog} resource={name} fields={bulkEditFields} />
{/if}

<svelte:window onkeydown={handleDrawerKeydown} />

<!-- #591: the row's "open" button (the `open` column's `render`, `columns.ts`).
     The wrapper stops the click / double-click from reaching the cell: a
     read-only grid opens the row on a cell click, which would open it twice. -->
{#snippet openCell(row: ResourceRow)}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<span
		class="open-cell"
		data-resource-open={row.id}
		onclick={(event) => event.stopPropagation()}
		ondblclick={(event) => event.stopPropagation()}
	>
		<IconButton
			size="sm"
			icon={RowOpenIcon}
			label={perms.edit
				? m['resource.editRecord']({ id: String(row.id) })
				: m['resource.openRecord']({ id: String(row.id) })}
			onclick={() => void openRecord(row.id)}
		/>
	</span>
{/snippet}

{#snippet drawerActions()}
	<IconButton
		size="sm"
		icon={ChevronUp}
		label={m['resource.previousRecord']()}
		disabled={!previousRow}
		onclick={() => void moveDrawer(-1)}
	/>
	<IconButton
		size="sm"
		icon={ChevronDown}
		label={m['resource.nextRecord']()}
		disabled={!nextRow}
		onclick={() => void moveDrawer(1)}
	/>
	<IconButton
		size="sm"
		icon={Maximize2}
		label={m['resource.openFullPage']()}
		onclick={expandDrawer}
	/>
{/snippet}

{#snippet detailForm()}
	{#key drawerId}
		<ResourceDetail
			bind:this={detailRef}
			resource={def}
			id={drawerId}
			after={detailAfter}
			onClose={closeDrawerFromDetail}
			onSaved={handleDrawerSaved}
			onDeleted={closeDrawerNow}
		/>
	{/key}
{/snippet}

<!-- The record panel: the drawer (default) or, per the user's appearance setting, a centred dialog. Same props, same OverlayPanel. -->
<Panel
	open={drawerOpen}
	title={drawerId === null
		? undefined
		: m['resource.drawerTitle']({ resource: def.label, id: String(drawerId) })}
	width="40rem"
	messages={drawerMessages}
	headerActions={drawerActions}
	onRequestClose={handleDrawerRequestClose}
	onclose={closeDrawerNow}
	focusFallback={() => pageEl?.querySelector<HTMLElement>('[role="grid"]')}
>
	{#if drawerId !== null}
		<div class="drawer-body" tabindex="-1" bind:this={drawerBodyEl}>
			{#if historyAvailable && typeof drawerRowId === 'number'}
				<!-- keepMounted: the form stays in the (hidden) Detail panel so unsaved edits survive; History is drawn only while selected. -->
				<Tabs
					tabs={drawerTabs}
					bind:value={drawerTab}
					label={m['resource.tabsLabel']()}
					keepMounted
				>
					{#snippet panel(tab)}
						<div class="tab-panel-body">
							{#if tab === 'detail'}
								{@render detailForm()}
							{:else if tab === 'history' && drawerTab === 'history'}
								{#key drawerRowId}
									<ResourceHistory
										resource={def.name}
										id={drawerRowId}
										reloadKey={historyReloadKey}
									/>
								{/key}
							{/if}
						</div>
					{/snippet}
				</Tabs>
			{:else}
				{@render detailForm()}
			{/if}
		</div>
	{/if}
</Panel>

<style>
	.page {
		height: calc(100vh - var(--banto-shell-header-height) - 2.5rem);
		display: flex;
		flex-direction: column;
		min-height: 0;
	}

	/* Priority-ordered toolbar (design.md §Phase 4, #555): the "View" and "..."
	   menus stay ghost, "New" is the sole primary action.
	   DOM order is left as it always was; only "New" is pulled to the front
	   once the toolbar wraps under 768px, below. */
	.views-trigger,
	.view-trigger,
	.columns-trigger,
	.more-trigger {
		min-height: var(--banto-control-height-sm);
		padding: 0 var(--banto-space-3);
		font-size: var(--banto-font-size-sm);
	}

	.empty-actions {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: var(--banto-space-2);
	}

	.columns-count {
		color: var(--banto-text-muted);
		font-variant-numeric: tabular-nums;
	}

	/* #555 (4): the "save the current view" dialog. */
	.save-view {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	.save-view-hint {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		text-wrap: pretty;
	}

	.save-view-field {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		font-size: var(--banto-font-size-sm);
	}

	.save-view-share {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		font-size: var(--banto-font-size-sm);
	}

	.save-view-share-label {
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-2);
		align-self: flex-start;
	}

	.save-view-actions {
		display: flex;
		justify-content: flex-end;
		gap: var(--banto-space-2);
	}

	/* #555 (3): the quick-search box, first in the toolbar. */
	.search {
		position: relative;
		display: inline-flex;
		align-items: center;
		color: var(--banto-text-muted);
	}

	@media (max-width: 480px) {
		.search {
			min-width: 0;
			max-width: 100%;
		}
	}

	.search :global(svg) {
		position: absolute;
		left: var(--banto-space-2);
		pointer-events: none;
	}

	.search-input {
		min-width: 0;
		min-height: var(--banto-control-height-sm);
		height: auto;
		padding-block: 0;
		width: 14em;
		max-width: 100%;
		padding-left: calc(var(--banto-space-2) * 2 + 14px);
		font-size: var(--banto-font-size-sm);
	}

	/* The label's text, for assistive technology only (same clip as .file-input). */
	.search-label {
		position: absolute;
		width: 1px;
		height: 1px;
		padding: 0;
		margin: -1px;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		white-space: nowrap;
		border: 0;
	}

	/* Visually hidden but still clickable through the import button's
	   importFileInput?.click() - a real file input, just not shown itself. */
	.file-input {
		position: absolute;
		width: 1px;
		height: 1px;
		padding: 0;
		margin: -1px;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		white-space: nowrap;
		border: 0;
	}

	/* 768px 前後で折り返した際、主要操作（新規作成）を先頭に維持する
	   (design.md §Phase 4)。 */
	@media (max-width: 48rem) {
		.create-btn {
			order: -1;
		}
	}

	/* Issue #215: same info-tint idiom as the import panel's success/warning/
	   danger variants, but neutral - this isn't an error, just context the
	   user should know about before it's dismissed. */
	.filter-exclusion-notice {
		flex: 0 0 auto;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-3);
		margin: 0 0 var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-primary);
		border-radius: var(--banto-radius-sm);
		background: color-mix(in srgb, var(--banto-primary) 8%, transparent);
		font-size: var(--banto-font-size-md);
	}

	/* #591: the row's "open" button, centred in its narrow column. */
	.open-cell {
		display: inline-flex;
		align-items: center;
	}

	/* Focus lands here only by script (after previous / next replaced the form). */
	.drawer-body:focus {
		outline: none;
	}

	.drawer-body {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	/* #591 stage 2: one Tabs panel's content (the form, or the history). */
	.tab-panel-body {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	/* Issue #215: highlights whichever row was last opened/saved from
	   (`rowClass` -> BantoGrid's `.row` element,
	   packages/grid-svelte/src/BantoGrid.svelte) - same left-accent idiom and
	   `:global()` requirement as audit-log's `.audit-row-selected`
	   (apps/admin-template/src/routes/(app)/audit-log/+page.svelte). */
	:global(.row.resource-row-last-opened) {
		background: color-mix(in srgb, var(--banto-primary) 10%, transparent);
		border-left: 3px solid var(--banto-primary);
	}
</style>
