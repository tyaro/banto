<script lang="ts" generics="TRow">
	/**
	 * Heatmap (spec §6.1 v2 chart types): two categorical axes (x, y), one
	 * numeric value per (x, y) cell, encoded as a SEQUENTIAL (single-hue,
	 * low = close to the surface -> high = most contrast) color ramp
	 * (`SEQ_RAMP` = the --banto-chart-seq-N tokens, spec §6.4 rule 9) - never the categorical
	 * `seriesColorVar` slots, since a cell's color here is a magnitude, not an
	 * entity. Category order on both axes is FIRST-APPEARANCE order in `data`
	 * (see `core/heatmap.ts`); callers wanting a specific order (e.g. a fixed
	 * weekday sequence) control it by pre-sorting `data`.
	 */
	import { bandScale } from './core/scale';
	import { heatmapGrid, heatmapCellKey } from './core/heatmap';
	import { sequentialColor, SEQ_RAMP } from './core/color';
	import {
		fitBandLabels,
		leftMarginFor,
		rightMarginForBandLabel,
		truncateLabel
	} from './core/labels';
	import { DEFAULT_LABEL_FONT_SIZE, trackFontSize } from './internal/label-font';
	import type { Accessor, ChartMargin } from './types';
	import { defaultNumberFormat } from './internal/format';
	import ChartContainer from './internal/ChartContainer.svelte';
	import Tooltip from './internal/Tooltip.svelte';
	import type { TableModel } from './core/table';
	import { defaultChartMessages, type ChartMessages } from './messages';

	interface Props {
		data: TRow[];
		x: Accessor<TRow>;
		y: Accessor<TRow>;
		value: Accessor<TRow>;
		label: string;
		height?: number;
		formatValue?: (n: number) => string;
		/**
		 * BCP 47 locale of the default number format (e.g. `'de-DE'`); `formatValue` wins over it.
		 * Omitted: the device's locale. A string `Intl` rejects throws `RangeError`.
		 */
		locale?: string;
		ramp?: string[];
		/** i18n layer 1 (docs/conventions.md §13): overrides forwarded to `ChartContainer`'s empty-state text. Defaults reproduce today's Japanese output. */
		messages?: Partial<ChartMessages>;
		/** Adds a button below the chart that swaps it for a table of the same data (#1350). Default false. */
		tableToggle?: boolean;
		/** Called when the table view opens or closes. */
		onTableOpenChange?: (open: boolean) => void;
	}

	let {
		data,
		x,
		y,
		value,
		label,
		height = 260,
		formatValue,
		locale,
		ramp,
		messages = {},
		tableToggle = false,
		onTableOpenChange
	}: Props = $props();

	const t = $derived({ ...defaultChartMessages, ...messages });

	const formatValueDisplay = $derived(formatValue ?? defaultNumberFormat(locale));
	const rampColors = $derived(ramp ?? [...SEQ_RAMP]);

	const grid = $derived(heatmapGrid(data, x, y, value));
	const isEmpty = $derived(grid.xCats.length === 0 || grid.yCats.length === 0);

	// The estimate uses the rendered tick font (D9-b: read from the first y
	// category label, 11px until/unless it can be read).
	// Measured container width (bound from ChartContainer) so the margin cap can
	// be relative to it (40%), same as LineChart.
	let plotWidth: number = $state(0);
	let tickFontSize = $state(DEFAULT_LABEL_FONT_SIZE);
	const trackTickFont = trackFontSize((px) => (tickFontSize = px));
	const MARGIN = $derived.by((): ChartMargin => {
		const left = leftMarginFor(grid.yCats, { fontSize: tickFontSize, totalWidth: plotWidth });
		// The last x label is centred in the last cell column; reserve room so a
		// large font on a narrow chart doesn't clip it. (Heatmap has no `margins`
		// prop, so the base is the fixed 16.)
		const right = rightMarginForBandLabel(
			String(grid.xCats[grid.xCats.length - 1] ?? ''),
			grid.xCats.length,
			{ baseRight: 16, left, totalWidth: plotWidth, fontSize: tickFontSize }
		);
		return { top: 8, right, bottom: 26, left };
	});

	function plotMetrics(width: number, plotHeight: number) {
		return {
			innerLeft: MARGIN.left,
			innerTop: MARGIN.top,
			innerWidth: Math.max(0, width - MARGIN.left - MARGIN.right),
			innerHeight: Math.max(0, plotHeight - MARGIN.top - MARGIN.bottom)
		};
	}

	let hovered: { xIndex: number; yIndex: number } | null = $state(null);

	function cellValue(xIndex: number, yIndex: number): number | undefined {
		return grid.cells.get(heatmapCellKey(grid.xCats[xIndex], grid.yCats[yIndex]));
	}

	// The drawn cells only (long form), row by row as the chart lays them out.
	const tableModel = $derived.by((): TableModel => {
		const format = formatValueDisplay;
		const cells: { x: string; y: string; value: number }[] = [];
		for (const yCat of grid.yCats) {
			for (const xCat of grid.xCats) {
				const v = grid.cells.get(heatmapCellKey(xCat, yCat));
				if (v !== undefined) cells.push({ x: xCat, y: yCat, value: v });
			}
		}
		return {
			columns: [
				{ label: t.tableYCategory() },
				{ label: t.tableXCategory() },
				{ label: t.tableValue(), numeric: true }
			],
			rowCount: cells.length,
			rowKey: (i) => JSON.stringify([cells[i].y, cells[i].x]),
			row: (i) => [cells[i].y, cells[i].x, format(cells[i].value)]
		};
	});

	// The plot leaves the DOM with the table: no pointerleave would clear this.
	function handleTableOpen(open: boolean) {
		hovered = null;
		onTableOpenChange?.(open);
	}
</script>

<div class="banto-heatmap">
	<ChartContainer
		{label}
		{height}
		empty={isEmpty}
		bind:width={plotWidth}
		{messages}
		{tableToggle}
		table={() => tableModel}
		onTableOpenChange={handleTableOpen}
	>
		{#snippet plot({ width, height: plotHeight })}
			{const m = $derived(plotMetrics(width, plotHeight))}
			{const xScale = $derived(
				bandScale(grid.xCats.length, [m.innerLeft, m.innerLeft + m.innerWidth], 0)
			)}
			{const yScale = $derived(
				bandScale(grid.yCats.length, [m.innerTop, m.innerTop + m.innerHeight], 0)
			)}

			<!-- Cells: sequential single-hue encoding (rule 5), 1px surface-color gap between cells via stroke. -->
			{#each grid.yCats as _yCat, yIndex (yIndex)}
				{#each grid.xCats as _xCat, xIndex (xIndex)}
					{const v = $derived(cellValue(xIndex, yIndex))}
					{#if v !== undefined}
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<rect
							x={xScale.start(xIndex)}
							y={yScale.start(yIndex)}
							width={xScale.bandwidth}
							height={yScale.bandwidth}
							fill={sequentialColor(v, grid.min, grid.max, rampColors)}
							stroke={hovered && hovered.xIndex === xIndex && hovered.yIndex === yIndex
								? 'var(--banto-text)'
								: 'var(--banto-surface)'}
							stroke-width={hovered && hovered.xIndex === xIndex && hovered.yIndex === yIndex
								? 1.5
								: 1}
							class="cell"
							onpointerenter={() => (hovered = { xIndex, yIndex })}
							onpointerleave={() => (hovered = null)}
						/>
					{/if}
				{/each}
			{/each}

			<!-- Y labels (left), X labels (bottom, thinned when crowded). -->
			{#each grid.yCats as yCat, i (i)}
				<!-- Cut with an ellipsis when the margin hit its cap (full text in <title>). -->
				{const shown = $derived(truncateLabel(yCat, m.innerLeft - 8, tickFontSize))}
				<text
					x={m.innerLeft - 8}
					y={yScale.center(i)}
					class="tick-label"
					text-anchor="end"
					dominant-baseline="middle"
					{@attach i === 0 ? trackTickFont : null}
				>
					{shown}{#if shown !== yCat}<title>{yCat}</title>{/if}
				</text>
			{/each}
			<!-- End labels are cut to the room left to the svg edge (full text in <title>);
			     the last one is always kept. -->
			{#each fitBandLabels( grid.xCats.map( (c) => String(c) ), grid.xCats.map( (_, i) => xScale.center(i) ), { fontSize: tickFontSize, totalWidth: width } ) as lb (lb.index)}
				<text
					x={xScale.center(lb.index)}
					y={m.innerTop + m.innerHeight + 16}
					class="tick-label"
					text-anchor="middle"
				>
					{lb.text}{#if lb.text !== lb.full}<title>{lb.full}</title>{/if}
				</text>
			{/each}
		{/snippet}
		{#snippet overlay({ width, height: plotHeight })}
			{#if hovered}
				{const m = $derived(plotMetrics(width, plotHeight))}
				{const xScale = $derived(
					bandScale(grid.xCats.length, [m.innerLeft, m.innerLeft + m.innerWidth], 0)
				)}
				{const yScale = $derived(
					bandScale(grid.yCats.length, [m.innerTop, m.innerTop + m.innerHeight], 0)
				)}
				{const v = $derived(cellValue(hovered.xIndex, hovered.yIndex))}
				{#if v !== undefined}
					<Tooltip
						x={xScale.center(hovered.xIndex)}
						y={yScale.center(hovered.yIndex)}
						containerWidth={width}
						containerHeight={plotHeight}
						rows={[
							{
								label: `${grid.yCats[hovered.yIndex]} / ${grid.xCats[hovered.xIndex]}`,
								value: formatValueDisplay(v)
							}
						]}
					/>
				{/if}
			{/if}
		{/snippet}
	</ChartContainer>
	{#if !isEmpty}
		<div class="ramp-legend">
			<span class="ramp-label">{formatValueDisplay(grid.min)}</span>
			<span
				class="ramp-bar"
				style:background={`linear-gradient(to right, ${rampColors.join(', ')})`}
			></span>
			<span class="ramp-label">{formatValueDisplay(grid.max)}</span>
		</div>
	{/if}
</div>

<style>
	.banto-heatmap {
		width: 100%;
	}

	.cell {
		cursor: default;
	}

	.tick-label {
		fill: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		font-variant-numeric: tabular-nums;
	}

	.ramp-legend {
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		padding: var(--banto-space-2) var(--banto-space-1) 0;
	}

	.ramp-label {
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		font-variant-numeric: tabular-nums;
		flex: 0 0 auto;
	}

	.ramp-bar {
		flex: 1 1 auto;
		height: 8px;
		border-radius: 4px;
		max-width: 160px;
	}
</style>
