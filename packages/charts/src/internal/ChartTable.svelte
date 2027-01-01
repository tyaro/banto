<script lang="ts">
	/**
	 * The table view of a chart (#1350): takes the chart's place at the same
	 * `height`, scrolls inside it and pages long data. Only the shown page's rows
	 * are built. Data updates are never announced; only turning a page is, once.
	 *
	 * Once the data changed while open, a button offers to stop the updates: the
	 * table then keeps the model (a snapshot), the label and the height of that moment.
	 */
	import { untrack } from 'svelte';
	import {
		nextTablePage,
		tablePageCount,
		tablePageRange,
		tablePageSize,
		type TableModel
	} from '../core/table';
	import type { ChartMessages } from '../messages';

	interface Props {
		model: TableModel;
		label: string;
		height: number;
		startPage: 'first' | 'last';
		/** The chart shows only part of the data (zoomed): say the table holds all of it. */
		zoomed: boolean;
		messages: Required<ChartMessages>;
	}

	let { model, label, height, startPage, zoomed, messages: t }: Props = $props();

	const uid = $props.id();
	const captionId = `${uid}-caption`;

	const live = $derived({ model, label, zoomed, height });
	let paused = $state.raw<typeof live | null>(null);
	const shown = $derived(paused ?? live);
	// In the name itself: NVDA does not read a region's description when it is entered.
	const name = $derived(paused ? `${shown.label} - ${t.tablePaused()}` : shown.label);

	// Stays true once set, so a focused button never vanishes.
	let changed = $state(false);
	const opened = untrack(() => model);
	$effect.pre(() => {
		if (model !== opened) changed = true;
	});

	// Not the chart's own `empty`: values that draw nothing (a pie of zeros) are still listed.
	const empty = $derived(shown.model.rowCount === 0);

	const pageSize = $derived(tablePageSize(shown.model.columns.length));
	const pageCount = $derived(tablePageCount(shown.model.rowCount, pageSize));

	// Seeds only: the effect below owns later changes.
	let seenCount = untrack(() => pageCount);
	let page = $state(untrack(() => (startPage === 'last' ? seenCount - 1 : 0)));
	const current = $derived(Math.min(page, pageCount - 1));

	const range = $derived(tablePageRange(current, pageSize, shown.model.rowCount));
	const rangeText = $derived(
		(shown.zoomed ? t.tableRangeZoomed : t.tableRange)(shown.model.rowCount, range[0] + 1, range[1])
	);
	const rows = $derived.by(() => {
		const result: { key: string; cells: string[] }[] = [];
		for (let i = range[0]; i < range[1]; i++) {
			result.push({ key: shown.model.rowKey(i), cells: shown.model.row(i) });
		}
		return result;
	});

	let region: HTMLElement | undefined = $state();
	let prevButton: HTMLButtonElement | undefined = $state();
	let nextButton: HTMLButtonElement | undefined = $state();

	$effect.pre(() => {
		const count = pageCount;
		if (count === seenCount) return;
		page = nextTablePage(
			untrack(() => page),
			seenCount,
			count,
			untrack(() => startPage) === 'last'
		);
		seenCount = count;
	});

	// Runs before the DOM update that removes the pager: move a focus it holds.
	$effect.pre(() => {
		if (!empty && pageCount > 1) return;
		untrack(() => {
			const focused = document.activeElement;
			if (focused && (focused === prevButton || focused === nextButton)) region?.focus();
		});
	});

	function go(step: number) {
		const target = current + step;
		if (target < 0 || target >= pageCount) return;
		page = target;
		if (region) region.scrollTop = 0;
		turnedTo = rangeText;
	}

	// What the live region says: the rows of a page the user turned to. Not the
	// range itself, which changes with every update; emptied again once spoken.
	let turnedTo = $state('');
	$effect(() => {
		if (!turnedTo) return;
		const timer = setTimeout(() => (turnedTo = ''), 1000);
		return () => clearTimeout(timer);
	});
</script>

<div class="chart-table" style:min-height={`${shown.height}px`}>
	<!-- The scroll area is a Tab stop so the keyboard can scroll it. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div
		bind:this={region}
		class="table-scroll"
		role="region"
		tabindex="0"
		aria-label={empty ? name : undefined}
		aria-labelledby={empty ? undefined : captionId}
	>
		{#if empty}
			<div class="empty-state">{t.emptyState()}</div>
		{:else}
			<table>
				<caption id={captionId}>{name}</caption>
				<thead>
					<tr>
						{#each shown.model.columns as column, c (c)}
							<th scope="col" class={{ numeric: column.numeric }}>{column.label}</th>
						{/each}
					</tr>
				</thead>
				<tbody>
					{#each rows as row (row.key)}
						<tr>
							{#each row.cells as cell, c (c)}
								{#if c === 0}
									<th scope="row" class={{ numeric: shown.model.columns[c]?.numeric }}>{cell}</th>
								{:else}
									<td class={{ numeric: shown.model.columns[c]?.numeric }}>{cell}</td>
								{/if}
							{/each}
						</tr>
					{/each}
				</tbody>
			</table>
		{/if}
	</div>
	{#if !empty || changed}
		<div class="table-pager">
			<!-- Paragraphs: NVDA runs plain spans together, flex items or not. -->
			{#if !empty}
				<p class="table-range">{rangeText}</p>
			{/if}
			{#if paused}
				<p class="table-paused">{t.tablePaused()}</p>
			{/if}
			{#if changed}
				<button
					type="button"
					class="pause-button"
					aria-pressed={paused !== null}
					onclick={() => (paused = paused ? null : live)}
				>
					{t.tablePause()}
				</button>
			{/if}
			{#if !empty && pageCount > 1}
				<button
					bind:this={prevButton}
					type="button"
					class="page-button"
					aria-disabled={current === 0}
					onclick={() => go(-1)}
				>
					{t.tablePrevPage()}
				</button>
				<button
					bind:this={nextButton}
					type="button"
					class="page-button"
					aria-disabled={current === pageCount - 1}
					onclick={() => go(1)}
				>
					{t.tableNextPage()}
				</button>
			{/if}
		</div>
	{/if}
	<div class="turned-to" role="status">{turnedTo}</div>
</div>

<style>
	.chart-table {
		position: relative;
		display: flex;
		flex-direction: column;
		width: 100%;
	}

	/* Room for the header and two rows (or one and a horizontal scrollbar), even when a
	   wrapped pager or a short chart leaves less: the box then grows past `height`. A `0px` basis, not `flex: 1`
	   (`0%` of a height that is not set would size it to the whole table). */
	.table-scroll {
		position: relative;
		flex: 1 1 0px;
		min-height: calc(3 * (1lh + 2 * var(--banto-space-1) + var(--banto-border-width)));
		overflow: auto;
		font-size: var(--banto-font-size-sm);
	}

	/* Drawn outside the box: the sticky header row would cover an inset outline. */
	.table-scroll:focus-visible,
	.page-button:focus-visible,
	.pause-button:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary-hover);
		outline-offset: 0;
	}

	.empty-state {
		height: 100%;
		display: grid;
		place-items: center;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-md);
	}

	table {
		width: 100%;
		border-collapse: separate;
		border-spacing: 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text);
	}

	/* Visually hidden, still read: the caption names the table and the region. */
	caption,
	.turned-to {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}

	th,
	td {
		padding: var(--banto-space-1) var(--banto-space-2);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		text-align: left;
		font-weight: normal;
		/* One line each: a wrapped sticky header could cover every row of a low table. */
		white-space: nowrap;
	}

	thead th {
		position: sticky;
		top: 0;
		background: var(--banto-surface-raised, var(--banto-surface));
		color: var(--banto-text-muted);
	}

	.numeric {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}

	.table-pager {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2);
		padding-top: var(--banto-space-1);
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.table-pager > button:first-of-type {
		margin-left: auto;
	}

	.table-range,
	.table-paused {
		margin: 0;
	}

	.table-range {
		font-variant-numeric: tabular-nums;
	}

	.page-button,
	.pause-button {
		min-height: var(--banto-control-height-sm, 28px);
		padding: var(--banto-space-1) var(--banto-space-2);
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text);
		background: var(--banto-surface-raised, var(--banto-surface));
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius);
		cursor: pointer;
	}

	.table-paused {
		color: var(--banto-text);
	}

	.pause-button[aria-pressed='true'] {
		color: var(--banto-on-solid);
		background: var(--banto-primary-solid);
		border-color: var(--banto-primary-solid);
	}

	.page-button[aria-disabled='true'] {
		color: var(--banto-text-muted);
		cursor: default;
		opacity: 0.6;
	}
</style>
