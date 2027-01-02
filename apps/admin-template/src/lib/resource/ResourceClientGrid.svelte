<script lang="ts">
	/**
	 * クライアントモード (spec §4.1, M2-M4): fetch the whole dataset once
	 * (limit large enough to cover the demo) and let BantoGrid do client-side
	 * sort/filter/paging/grouping under virtualization.
	 *
	 * Rendered by ResourceListPage (ADR-0030 stage 4; formerly items'
	 * ItemsClientGrid) as one side of an `{#if}`, so the load-mode switch can
	 * fully mount/unmount whichever side is inactive: `createListResource`
	 * subscribes to `onInvalidate(<resource>)` in its constructor, so keeping
	 * both this and ResourceServerGrid always alive at the parent level would
	 * leave two live subscriptions (and two in-flight resources) at once.
	 * A plain `{#if}` in the parent already destroys this component (running
	 * the `$effect` cleanup below) when the switch flips to server.
	 */
	import {
		BantoGrid,
		GridState,
		searchRows,
		type CellEdit,
		type GridBulkActionsContext,
		type GridColumn,
		type RowId
	} from '@banto/grid-svelte';
	import type { Snippet } from 'svelte';
	import { createListResource, invalidate } from '@banto/admin-core';
	import * as m from '#lib/paraglide/messages.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import { gridMessages } from '#lib/banto/i18n.js';
	import { LoadingState } from '@banto/ui';
	import { ROW_READ_LIMIT, rowsTruncated } from './rowLimit';
	import type { ResourceRow } from './types';
	import ResourceLoadError from './ResourceLoadError.svelte';
	import { createReadState } from './readState.svelte';

	interface Props {
		/** The resource name (`createListResource` / `invalidate`). */
		resource: string;
		/** The resource's label, for the loading message. */
		label: string;
		columns: GridColumn<ResourceRow>[];
		/**
		 * Owned by the parent page (ResourceListPage) so its shared group-by
		 * <select> can call `state.setGroupBy(...)` directly (spec §4.3
		 * wiring pattern, same as ResourceServerGrid's own externally-owned
		 * GridState for reading sort/filters).
		 */
		state: GridState<ResourceRow>;
		/**
		 * The definition's `list.client.toRow` (e.g. a synthetic grouping
		 * field): every fetched row goes through it before BantoGrid sees it.
		 * Saves are still published as the raw rows, so it re-derives.
		 */
		toRow?: (row: ResourceRow) => ResourceRow;
		/**
		 * #555 (3): the page's quick-search term. Narrows the rows handed to
		 * BantoGrid to those where a text column (`filterType` text) contains
		 * it, case-insensitively - the client side of `ListParams.search`.
		 */
		search?: string;
		onRowClick: (row: ResourceRow) => void;
		/** #1359: the page's row menu. Omitted = the browser's own context menu. */
		onRowContextMenu?: (row: ResourceRow, position: { x: number; y: number }) => void;
		onCellEdit: (edit: CellEdit<ResourceRow>) => Promise<ResourceRow>;
		onRangePaste: (
			edits: CellEdit<ResourceRow>[],
			info: { skipped: number }
		) => Promise<ResourceRow[]>;
		/**
		 * Issue #215: forwarded straight to BantoGrid's own `rowClass` prop so
		 * the parent page can highlight the row it was last opened/saved from
		 * (the round trip's "work position" marker) - same passthrough as
		 * `columns`/`state` above, no grid-mode-specific logic here.
		 */
		rowClass?: (row: ResourceRow) => string | undefined;
		/**
		 * Issue #284: lets the page's save queue read the row as currently
		 * displayed (publishSaved-updated) at SEND time. Called with a lookup on
		 * mount and `undefined` on teardown.
		 */
		/** Called each time a load of the rows finishes (the page uses it after a bulk delete conflict). */
		onLoadSettled?: (outcome: { ok: boolean }) => void;
		registerCurrentRow?: (
			lookup: ((rowId: string | number) => ResourceRow | undefined) | undefined
		) => void;
		/**
		 * #591: lets the page's drawer find the previous / next row in the
		 * order on screen (BantoGrid's `adjacentRow`). Called with a lookup on
		 * mount and `undefined` on teardown.
		 */
		registerAdjacentRow?: (
			lookup: ((rowId: string | number, delta: number) => ResourceRow | undefined) | undefined
		) => void;
		/** #713: BantoGrid's row selection, owned by the page (it runs the bulk action). */
		selectable?: boolean;
		selectedRowIds?: RowId[];
		/** Called on every selection change, while the rows are still loaded. */
		onSelectionChange?: (ids: RowId[]) => void;
		bulkActions?: Snippet<[GridBulkActionsContext]>;
		/** Shown in place of the grid's plain "no data" text once a load has settled without error. */
		empty?: Snippet;
		/** #1325: offered beside the truncation notice when the resource has a server mode. */
		onSwitchToServer?: () => void;
	}

	let {
		resource,
		label,
		columns,
		state: gridState,
		toRow,
		search,
		onRowClick,
		onRowContextMenu,
		onCellEdit,
		onRangePaste,
		rowClass,
		registerCurrentRow,
		onLoadSettled,
		registerAdjacentRow,
		selectable = false,
		selectedRowIds = $bindable([]),
		onSelectionChange,
		bulkActions,
		empty,
		onSwitchToServer
	}: Props = $props();

	// The resource name is fixed for this instance (the page remounts per route).
	// svelte-ignore state_referenced_locally
	const name = resource;

	const list = createListResource<ResourceRow>(name, {
		initialParams: { pagination: { offset: 0, limit: ROW_READ_LIMIT } },
		// A failure is said above the grid (`ResourceLoadError`): no toast too.
		notify: false
	});

	// #1326: after a refused read (403 / 401) the earlier rows are not drawn.
	const read = createReadState(list);
	const readRows = $derived(read.loaded ? list.rows : []);

	$effect(() => {
		void list.load();
		return () => {
			read.dispose();
			list.dispose();
		};
	});

	const rows = $derived(searchRows(toRow ? readRows.map(toRow) : readRows, search, columns));

	// #1325: search, filters, sort and group totals below only see the rows read.
	const truncated = $derived(read.loaded && rowsTruncated(list.totalCount, list.rows.length));

	// Publish confirmed saves before allowing another edit (spec §4.5).
	// Replace by ID only: a changed query may have removed or moved the row.
	// Invalidation is synchronous with publication, superseding older GETs.
	function publishSaved(saved: ResourceRow[]): void {
		if (saved.length === 0) return;
		// #1326: rows hidden after a refusal stay hidden - a new array would look
		// like a successful read to `createReadState`. The read below brings them back.
		if (read.loaded) {
			const byId = new Map(saved.map((row) => [row.id, row]));
			list.rows = list.rows.map((row) => byId.get(row.id) ?? row);
		}
		invalidate(name);
	}

	// #1328: kept while a reload runs (`load()` clears `error` as it starts), so
	// the banner and its button stay put until the answer is in.
	let shownError: typeof list.error = $state(null);
	$effect(() => {
		if (!list.loading) shownError = list.error;
	});

	let wasLoading = false;
	$effect(() => {
		const loading = list.loading;
		if (wasLoading && !loading) onLoadSettled?.({ ok: list.error === null });
		wasLoading = loading;
	});

	$effect(() => {
		registerCurrentRow?.((rowId) => readRows.find((row) => row.id === rowId));
		return () => registerCurrentRow?.(undefined);
	});

	let grid: ReturnType<typeof BantoGrid<ResourceRow>> | undefined = $state();
	$effect(() => {
		registerAdjacentRow?.((rowId, delta) => grid?.adjacentRow(rowId, delta));
		return () => registerAdjacentRow?.(undefined);
	});

	async function handleCellEdit(edit: CellEdit<ResourceRow>): Promise<void> {
		publishSaved([await onCellEdit(edit)]);
	}

	async function handleRangePaste(
		edits: CellEdit<ResourceRow>[],
		info: { skipped: number }
	): Promise<void> {
		publishSaved(await onRangePaste(edits, info));
	}
</script>

<!-- The status region is always there (empty on a normal list), so the notice
     is announced when it appears. -->
<p class={['note', truncated && 'note--truncated']}>
	{#if !truncated && !(shownError && !read.loaded)}
		{m['resource.rowCount']({ count: formatCount(list.totalCount) })}
	{/if}
	<span role="status">
		{#if truncated}{m['resource.truncatedList']({
				total: formatCount(list.totalCount),
				shown: formatCount(list.rows.length)
			})}{/if}
	</span>
	{#if truncated && onSwitchToServer}
		<button type="button" class="banto-btn banto-btn--ghost" onclick={onSwitchToServer}>
			{m['resource.switchToServer']()}
		</button>
	{/if}
</p>

{#if shownError}
	<ResourceLoadError error={shownError} onReload={() => void list.load()} />
{/if}

{#if list.loading && list.rows.length === 0}
	<div class="loading">
		<LoadingState label={m['resource.loadingData']({ resource: label })} />
	</div>
{:else}
	<div class="grid-wrap">
		<BantoGrid
			bind:this={grid}
			{rows}
			{columns}
			state={gridState}
			messages={gridMessages()}
			label={m['resource.gridLabel']({ resource: label })}
			getRowId={(row) => row.id}
			{onRowClick}
			{onRowContextMenu}
			onCellEdit={handleCellEdit}
			onRangePaste={handleRangePaste}
			{rowClass}
			{selectable}
			bind:selectedRowIds
			{onSelectionChange}
			{bulkActions}
			empty={!list.loading && list.error === null ? empty : undefined}
		/>
	</div>
{/if}

<style>
	.note {
		flex: 0 0 auto;
		margin: 0 0 var(--banto-space-3);
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.note--truncated {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-warning);
		border-radius: var(--banto-radius-sm);
		background: color-mix(in srgb, var(--banto-warning) 8%, transparent);
		color: var(--banto-text);
	}

	.loading {
		flex: 1;
		display: grid;
		place-items: center;
		color: var(--banto-text-muted);
	}

	.grid-wrap {
		flex: 1;
		min-height: 0;
	}
</style>
