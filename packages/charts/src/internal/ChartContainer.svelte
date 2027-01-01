<script lang="ts">
	/**
	 * Shared chart shell (spec §6.2): measures the container width via
	 * `bind:clientWidth` (a plain reactive binding is enough per spec - no
	 * separate ResizeObserver wiring needed), sets up an SVG whose `viewBox`
	 * exactly matches the rendered pixel size (so the coordinate space used by
	 * `plot` is 1:1 with real pixels, with no scale distortion), and hosts an
	 * absolutely-positioned HTML `overlay` snippet for tooltips (spec rule 6).
	 *
	 * Accessibility (spec rule 8): the root gets `role={interactive ? 'group' : 'img'}` and the
	 * required `label` prop as `aria-label`. With `tableToggle` a button below
	 * the chart swaps the root for a table of the same data (#1350,
	 * `ChartTable`). The button is a sibling of the root: children of an image
	 * may not be read.
	 * With `interactive` (the chart's marks are selectable, `onMarkActivate`
	 * given) the root is a `role="group"` instead, since an image may not
	 * contain operable children; the `aria-label` stays.
	 */
	import type { Snippet } from 'svelte';
	import { untrack } from 'svelte';
	import type { TableModel } from '../core/table';
	import { defaultChartMessages, type ChartMessages } from '../messages';
	import ChartTable from './ChartTable.svelte';

	export interface PlotMetrics {
		width: number;
		height: number;
	}

	interface Props {
		label: string;
		height?: number;
		empty?: boolean;
		/** Marks are operable (`onMarkActivate`): root role `group` instead of `img`. */
		interactive?: boolean;
		plot: Snippet<[PlotMetrics]>;
		overlay?: Snippet<[PlotMetrics]>;
		/**
		 * Optional read-out of the measured container width. Charts that keep
		 * their scale/path math in script-level `$derived` (e.g. `LineChart`'s
		 * zoom/decimation pipeline) bind this so the width lives in component
		 * state rather than only inside the `plot` snippet scope. Purely an
		 * output - charts that don't need it simply omit the binding.
		 */
		width?: number;
		/** i18n layer 1 (docs/conventions.md §13): overrides for this component's visible strings. Defaults are Japanese. */
		messages?: Partial<ChartMessages>;
		/** Offer the table view (a toggle button below the chart). Needs `table`. */
		tableToggle?: boolean;
		/** Builds the chart's data as a table; called only while the table is shown. */
		table?: () => TableModel;
		/** Page the table opens on. */
		tableStartPage?: 'first' | 'last';
		/** The chart shows only part of the data (zoomed). */
		tableZoomed?: boolean;
		onTableOpenChange?: (open: boolean) => void;
	}

	let {
		label,
		height = 240,
		empty = false,
		interactive = false,
		plot,
		overlay,
		width = $bindable(0),
		messages = {},
		tableToggle = false,
		table,
		tableStartPage = 'first',
		tableZoomed = false,
		onTableOpenChange
	}: Props = $props();

	// `messages` is merged with the defaults via `$derived`, so a parent that
	// swaps the bundle later (a locale switch) is followed.
	const t = $derived({ ...defaultChartMessages, ...messages });

	let open = $state(false);

	function setOpen(next: boolean) {
		open = next;
		onTableOpenChange?.(next);
	}

	// The toggle was withdrawn while the table was shown: back to the chart.
	$effect.pre(() => {
		if (tableToggle) return;
		untrack(() => {
			if (open) setOpen(false);
		});
	});
</script>

{#if tableToggle && open && table}
	<ChartTable
		model={table()}
		{label}
		{height}
		startPage={tableStartPage}
		zoomed={tableZoomed}
		messages={t}
	/>
{:else}
	<div
		class="chart-container"
		role={interactive ? 'group' : 'img'}
		aria-label={label}
		style:height={`${height}px`}
		bind:clientWidth={width}
	>
		{#if empty}
			<div class="empty-state">{t.emptyState()}</div>
		{:else if width > 0}
			<svg class="chart-svg" viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none">
				{@render plot({ width, height })}
			</svg>
			{#if overlay}
				{@render overlay({ width, height })}
			{/if}
		{/if}
	</div>
{/if}
<!-- Kept while `empty`: a focused button must not vanish when a filter empties the data. -->
{#if tableToggle && table}
	<div class="table-toggle-row">
		<button type="button" class="table-toggle" aria-pressed={open} onclick={() => setOpen(!open)}>
			{t.tableToggle()}
		</button>
	</div>
{/if}

<style>
	.chart-container {
		position: relative;
		width: 100%;
	}

	.chart-svg {
		display: block;
		width: 100%;
		height: 100%;
	}

	.empty-state {
		height: 100%;
		display: grid;
		place-items: center;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-md);
	}

	.table-toggle-row {
		display: flex;
		padding-top: var(--banto-space-1);
	}

	/* The small control height: a finger can hit it under the touch density. */
	.table-toggle {
		min-height: var(--banto-control-height-sm, 28px);
		padding: var(--banto-space-1) var(--banto-space-2);
		font-size: var(--banto-font-size-sm);
		line-height: 1;
		color: var(--banto-text);
		background: var(--banto-surface-raised, var(--banto-surface));
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius);
		cursor: pointer;
	}

	.table-toggle:hover {
		border-color: var(--banto-chart-axis);
	}

	.table-toggle[aria-pressed='true'] {
		color: var(--banto-on-solid);
		background: var(--banto-primary-solid);
		border-color: var(--banto-primary-solid);
	}

	.table-toggle:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary-hover);
		outline-offset: var(--banto-border-width);
	}
</style>
