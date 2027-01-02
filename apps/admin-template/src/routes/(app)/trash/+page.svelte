<script lang="ts">
	/**
	 * ごみ箱（Issue #1361、trash-design §14.6）。`admin` のみ（+page.ts）。
	 *
	 * 一覧は監査ログの画面と同じ、サーバーモードの BantoGrid と
	 * `createSnapshotListResource`。ごみ箱には境界（`asOfId`）が無いので、送った
	 * 値をそのまま返し、読み込みの途中で件数が変わったら失効にして読み直してもらう。
	 * `trash` の知らせ（`invalidate`）で読み直し、読み直しに無い行は選択から外す。
	 *
	 * 「元に戻す」はリソースごとに 1 回の `restoreMany`、「完全に消す」は確認の
	 * あとに 1 回の `purgeTrash`。判断は `trashActions.ts`。環境は見ない（デモかは
	 * provider 層の `isTrashScreenAvailable()` が答え、見本は出さない）。
	 */
	import { tick, untrack } from 'svelte';
	import {
		BantoGrid,
		GridState,
		type GridBulkActionsContext,
		type GridColumn,
		type RowId,
		type SortState
	} from '@banto/grid-svelte';
	import {
		createSnapshotListResource,
		currentSessionScope,
		getDataProvider,
		invalidate,
		isCurrentSessionScope,
		onInvalidate,
		type FilterState
	} from '@banto/admin-core';
	import { PageHeader } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { formatCount, gridMessages } from '#lib/banto/i18n.js';
	import { formatStoredDateTime } from '#lib/banto/dateTime.js';
	import { resources } from '#lib/banto/resources/index.js';
	import {
		isTrashScreenAvailable,
		listTrash,
		purgeTrash,
		readTrashResources,
		type TrashRow
	} from '#lib/banto/trashAdmin.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';
	import {
		captureRows,
		keepListed,
		restoreByResource,
		runPurge,
		TRASH_ACTION_MAX_ROWS,
		type SelectedRows,
		type TrashFailure
	} from './trashActions';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();
	// The session this screen was built for: nothing is sent in another's name.
	const scope = currentSessionScope();
	const available = isTrashScreenAvailable();

	const SEARCH_DEBOUNCE_MS = 250;

	function resourceLabel(name: string): string {
		return resources.find((resource) => resource.name === name)?.label ?? name;
	}

	const columns: GridColumn<TrashRow>[] = [
		{
			id: 'resource',
			header: m['trash.colResource'](),
			accessor: 'resource',
			width: 120,
			sortable: false,
			format: (value) => resourceLabel(String(value))
		},
		// #1357: folded on the server (`banto-admin-services`' trash list).
		{
			id: 'title',
			header: m['trash.colTitle'](),
			accessor: 'title',
			width: 240,
			sortable: false,
			searchFold: true
		},
		{
			id: 'deletedAt',
			header: m['trash.colDeletedAt'](),
			accessor: 'deletedAt',
			width: 220,
			format: (value) => formatStoredDateTime(String(value))
		},
		{
			id: 'deletedBy',
			header: m['trash.colDeletedBy'](),
			accessor: (row) => row.deletedBy ?? '-',
			width: 140,
			sortable: false
		},
		{
			id: 'purgeAfter',
			header: m['trash.colPurgeAfter'](),
			accessor: (row) => row.purgeAfter ?? '-',
			width: 220,
			sortable: false,
			format: (value) => formatStoredDateTime(String(value))
		}
	];

	const gridState = new GridState<TrashRow>(columns);
	gridState.sort = [{ field: 'deletedAt', direction: 'desc' }];

	const list = createSnapshotListResource<TrashRow>(
		async (request, signal) => {
			const answer = await listTrash(
				{
					pagination: request.pagination,
					sort: request.sort,
					filters: request.filters,
					search: request.search
				},
				signal
			);
			// The trash has no boundary: echo the one sent. A changed count then
			// expires the generation.
			return { ...answer, asOfId: request.asOfId ?? 0 };
		},
		{
			params: { sort: gridState.sort },
			// A failed block is said on the page: no toast too.
			notify: false,
			messages: {
				timeout: (ms) => m['resource.loadTimeout']({ seconds: Math.round(ms / 1000) }),
				malformed: () => m['resource.malformedResult']()
			}
		}
	);

	const loadFailure = $derived(list.failures.find((failure) => failure.kind === 'error'));

	let selectedIds: RowId[] = $state([]);
	let selectedRows: SelectedRows = new Map();
	// Set when the list is read again: the selection is checked against the
	// answer once it has arrived.
	let pruneWanted = $state(false);
	let busy = $state(false);
	// The restore's own label; `busy` is also true while the purge asks.
	let restoring = $state(false);
	let destroyed = false;

	function loadedRow(id: number): TrashRow | undefined {
		for (const key of Object.keys(list.rows)) {
			const row = list.rows[Number(key)];
			if (row?.id === id) return row;
		}
		return undefined;
	}

	function select(ids: RowId[]): void {
		selectedRows = captureRows(selectedRows, ids, loadedRow);
	}

	function setSelection(ids: RowId[]): void {
		selectedIds = ids;
		select(ids);
	}

	function reload(): void {
		if (selectedIds.length > 0) pruneWanted = true;
		list.refresh();
	}

	$effect(() => {
		if (!available) return;
		untrack(() => list.ensureRange(0, 100));
		const off = onInvalidate('trash', () => untrack(reload));
		return () => {
			destroyed = true;
			off();
			list.dispose();
		};
	});

	$effect(() => {
		if (!pruneWanted || list.loading) return;
		// A failed read keeps the old rows: check again after the next one.
		if (list.failures.length > 0) return;
		untrack(() => {
			pruneWanted = false;
			setSelection(keepListed(selectedIds, list.rows));
		});
	});

	// --- 検索と絞り込み ----------------------------------------------------
	let searchInput = $state('');
	let resourceFilter = $state('');
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let pageEl: HTMLDivElement | undefined = $state();

	// The resources a record can be in the trash for: what the server says,
	// and the registered ones that use it (an older answer still filters).
	let resourceNames: string[] = $state(
		resources.filter((resource) => resource.trash === true).map((resource) => resource.name)
	);
	$effect(() => {
		if (!available) return;
		void readTrashResources().then(
			(names) => (resourceNames = [...new Set([...untrack(() => resourceNames), ...names])]),
			() => {}
		);
	});

	/** Another question to the server: nothing selected stays, and it starts at the top. */
	function applyQuery(): void {
		setSelection([]);
		pruneWanted = false;
		const scroller = pageEl?.querySelector<HTMLElement>('[role="grid"]');
		if (scroller) scroller.scrollTop = 0;
		const filters: FilterState[] =
			resourceFilter === '' ? [] : [{ field: 'resource', op: 'eq', value: resourceFilter }];
		list.setParams({
			sort: gridState.sort,
			filters,
			search: searchInput.trim() === '' ? undefined : searchInput
		});
	}

	function handleSearchInput(): void {
		clearTimeout(searchTimer);
		searchTimer = setTimeout(applyQuery, SEARCH_DEBOUNCE_MS);
	}
	$effect(() => () => clearTimeout(searchTimer));

	function handleParamsChange(params: { sort: SortState[] }): void {
		if (selectedIds.length > 0) pruneWanted = true;
		list.setParams({ sort: params.sort });
	}

	// --- 元に戻す・完全に消す ----------------------------------------------
	const tooMany = $derived(selectedIds.length > TRASH_ACTION_MAX_ROWS);
	// `aria-disabled`, not `disabled`: a disabled button would drop the focus.
	// Neither while the rows on screen are known to be old (expired, or a read
	// failed): the notice above the list says to reload.
	const stale = $derived(list.expired || list.failures.length > 0);
	const blocked = $derived(busy || list.loading || stale || tooMany);

	const isCurrent = () => isCurrentSessionScope(scope);

	/** The rows the buttons act on, or none when they must not act now. */
	function actionRows(context: GridBulkActionsContext): TrashRow[] {
		if (blocked || context.ids.length === 0) return [];
		select(context.ids);
		return [...selectedRows.values()];
	}

	/** Whether the list is up to date and still holds every one of `ids`. */
	function stillListed(ids: readonly number[]): boolean {
		if (list.loading || stale || pruneWanted) return false;
		return keepListed(ids, list.rows).length === ids.length;
	}

	/** The server's own text, if it sent one, after a sentence that claims no result. */
	function withDetail(text: string, detail: string | undefined): string {
		return detail ? `${text} (${detail})` : text;
	}

	function failureReason(failure: TrashFailure): string {
		switch (failure.kind) {
			case 'gone':
				return m['trash.reasonGone']();
			case 'conflict':
				return m['resource.restoreConflict']();
			case 'forbidden':
				return m['resource.restoreForbidden']();
			case 'unknown':
				return '';
			case 'failed':
				return failure.message;
		}
	}

	/** A button that had the focus is gone with the selection: keep it on the list. */
	async function keepFocus(): Promise<void> {
		await tick();
		const active = document.activeElement;
		if (!destroyed && (!active || active === document.body)) {
			pageEl?.querySelector<HTMLElement>('[role="grid"]')?.focus({ preventScroll: true });
		}
	}

	async function restore(context: GridBulkActionsContext): Promise<void> {
		const rows = actionRows(context);
		const provider = getDataProvider();
		const restoreMany = provider.restoreMany;
		if (rows.length === 0 || !restoreMany || !isCurrent()) return;
		busy = true;
		restoring = true;
		try {
			const outcome = await restoreByResource({
				rows,
				restoreMany: (resource, ids) => restoreMany.call(provider, resource, ids),
				isCurrent
			});
			if (outcome.kind === 'stale') return;
			if (outcome.restored > 0) {
				notify('success', m['trash.restored']({ count: formatCount(outcome.restored) }));
			}
			for (const { resource, count, failure } of outcome.failures) {
				const values = { resource: resourceLabel(resource), count: formatCount(count) };
				notify(
					'error',
					failure.kind === 'unknown'
						? withDetail(m['trash.restoreUnknown'](values), failure.detail)
						: m['trash.restoreFailed']({ ...values, reason: failureReason(failure) })
				);
			}
			const restored = new Set<RowId>(outcome.restoredIds);
			if (!destroyed) setSelection(selectedIds.filter((id) => !restored.has(id)));
			for (const resource of outcome.resources) invalidate(resource);
			invalidate('trash');
		} finally {
			busy = false;
			restoring = false;
			void keepFocus();
		}
	}

	async function purge(context: GridBulkActionsContext): Promise<void> {
		const rows = actionRows(context);
		if (rows.length === 0 || !isCurrent()) return;
		const ids = rows.map((row) => row.id);
		// Before the dialog: nothing else can be pressed while it is open.
		busy = true;
		try {
			const confirmed = await confirmAction({
				title: m['trash.purgeConfirmTitle'](),
				message: m['trash.purgeConfirm']({ count: formatCount(ids.length) }),
				confirmLabel: m['trash.purge'](),
				danger: true
			});
			if (!confirmed || destroyed) return;
			// The list can change under the open dialog. What was confirmed is sent
			// only if it is still on a list known to be current, in full.
			if (isCurrent() && !stillListed(ids)) {
				notify('error', m['trash.purgeListChanged']());
				return;
			}
			const outcome = await runPurge({ ids, purge: purgeTrash, isCurrent });
			if (outcome.kind === 'stale') return;
			if (outcome.kind === 'done') {
				notify('success', m['trash.purged']({ count: formatCount(outcome.count) }));
				if (outcome.attachmentsPending > 0) notify('info', m['trash.purgePending']());
				if (!destroyed) setSelection([]);
				for (const resource of new Set(rows.map((row) => row.resource))) invalidate(resource);
			} else {
				const { failure } = outcome;
				notify(
					'error',
					failure.kind === 'gone'
						? m['trash.purgeGone']()
						: failure.kind === 'forbidden'
							? m['trash.purgeForbidden']()
							: failure.kind === 'failed'
								? m['trash.purgeFailed']({ message: failure.message })
								: withDetail(
										m['trash.purgeUnknown'](),
										failure.kind === 'unknown' ? failure.detail : undefined
									)
				);
			}
			invalidate('trash');
		} finally {
			busy = false;
			void keepFocus();
		}
	}

	const filtered = $derived(list.params.filters.length > 0 || list.params.search !== undefined);
</script>

<div class="page" bind:this={pageEl}>
	<PageHeader hideTitle title={m['trash.nav']()} />

	{#if !available}
		<p class="note">{m['trash.demoNotice']()}</p>
	{:else}
		<p class="note">{m['trash.description']()}</p>
		<details class="more">
			<summary>{m['trash.more']()}</summary>
			<p class="note">{m['trash.purgeAfterNote']()}</p>
			<p class="note">{m['trash.purgeNote']()}</p>
		</details>

		<div class="filters">
			<label>
				<span>{m['trash.searchLabel']()}</span>
				<input
					class="banto-input"
					type="search"
					bind:value={searchInput}
					oninput={handleSearchInput}
				/>
			</label>
			<label>
				<span>{m['trash.colResource']()}</span>
				<select class="banto-input" bind:value={resourceFilter} onchange={applyQuery}>
					<option value="">{m['trash.resourceAll']()}</option>
					{#each resourceNames as name (name)}
						<option value={name}>{resourceLabel(name)}</option>
					{/each}
				</select>
			</label>
			<button type="button" class="banto-btn banto-btn--secondary reload" onclick={reload}>
				{m['common.reload']()}
			</button>
		</div>

		<p class="note" data-testid="trash-count">
			{#if list.totalCount === null}
				{list.failures.length > 0 ? m['trash.notLoaded']() : m['trash.loading']()}
			{:else}
				{m['trash.count']({ count: formatCount(list.totalCount) })}
			{/if}
		</p>

		{#if loadFailure?.kind === 'error'}
			<div class="load-error" role="alert">
				<p>
					<strong>{m['trash.loadError']()}</strong>
					<span>{m['trash.loadErrorDesc']()}</span>
					<span>{loadFailure.error.message}</span>
				</p>
			</div>
		{/if}
		{#if list.expired}
			<div class="load-error" role="alert">
				<p>{m['trash.expired']()}</p>
			</div>
		{/if}

		<section class="grid-wrap">
			<BantoGrid
				mode="server"
				state={gridState}
				label={m['trash.gridLabel']()}
				rows={list.rows}
				totalRows={list.totalCount ?? 0}
				{columns}
				getRowId={(row) => row.id}
				getRowLabel={(row) => row.title}
				messages={gridMessages()}
				selectable
				bind:selectedRowIds={selectedIds}
				onSelectionChange={select}
				onParamsChange={handleParamsChange}
				onVisibleRangeChange={(range) => list.ensureRange(range.start, range.end)}
				{bulkActions}
				empty={!list.loading && list.failures.length === 0 ? emptyList : undefined}
			/>
		</section>
	{/if}
</div>

{#snippet bulkActions(context: GridBulkActionsContext)}
	<button
		type="button"
		class="banto-btn banto-btn--secondary"
		aria-disabled={blocked}
		onclick={() => restore(context)}
	>
		{restoring ? m['trash.busy']() : m['trash.restore']()}
	</button>
	<button
		type="button"
		class="banto-btn banto-btn--danger"
		aria-disabled={blocked}
		onclick={() => purge(context)}
	>
		{m['trash.purge']()}
	</button>
	{#if tooMany}
		<span role="alert">{m['trash.tooMany']({ max: formatCount(TRASH_ACTION_MAX_ROWS) })}</span>
	{/if}
{/snippet}

{#snippet emptyList()}
	{filtered ? m['resource.emptyFilteredTitle']() : m['trash.empty']()}
{/snippet}

<style>
	.page {
		height: calc(100vh - var(--banto-shell-header-height) - 2.5rem);
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
	}

	.note {
		flex: 0 0 auto;
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.filters {
		flex: 0 0 auto;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2) var(--banto-space-4);
	}

	/* The right end of the filter row, also when it wraps. */
	.filters .reload {
		margin-inline-start: auto;
	}

	.more {
		flex: 0 0 auto;
	}

	.more summary {
		width: fit-content;
		cursor: pointer;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.more summary:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: var(--banto-border-width);
	}

	.more .note {
		margin-top: var(--banto-space-1);
	}

	.filters label {
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-2);
		min-width: 0;
		max-width: 100%;
		font-size: var(--banto-font-size-sm);
	}

	.filters .banto-input {
		min-width: 0;
		width: 14em;
		max-width: 100%;
	}

	.load-error {
		flex: 0 0 auto;
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-danger-solid);
		border-radius: var(--banto-radius-sm);
		background: var(--banto-danger-tint);
		color: var(--banto-danger-tint-text);
		font-size: var(--banto-font-size-md);
	}

	.load-error p {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1) var(--banto-space-2);
	}

	/* The page scrolls on a short (narrow) screen; the list keeps a usable height. */
	.grid-wrap {
		flex: 1 0 18rem;
		min-height: 0;
	}
</style>
