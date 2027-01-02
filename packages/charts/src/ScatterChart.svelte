<script lang="ts" generics="TRow">
	/**
	 * Scatter chart (spec §6): single series of x/y points. Points render at
	 * 60% opacity by default (helps overlapping points stay legible in dense
	 * datasets) with an 8px-diameter mark, meeting rule 3's >= 8px hover-target
	 * minimum without a separate invisible hit-circle.
	 */
	import { linearScale, niceTicks } from './core/scale';
	import {
		leftMarginForFirstLabel,
		leftMarginForTicks,
		originLabelsCollide,
		rightMarginForLastTick,
		thinValueLabels,
		thinVerticalLabels,
		placeEdgeLabel
	} from './core/labels';
	import { DEFAULT_LABEL_FONT_SIZE, trackFontSize } from './internal/label-font';
	import { seriesColorVar } from './core/color';
	import { getValue, toNumber, type Accessor, type ChartMargin } from './types';
	import ChartContainer from './internal/ChartContainer.svelte';
	import Tooltip from './internal/Tooltip.svelte';
	import { defaultChartMessages, type ChartMessages } from './messages';
	import { tableRowKeys, type TableModel } from './core/table';

	interface Props {
		data: TRow[];
		x: Accessor<TRow>;
		y: Accessor<TRow>;
		pointLabel?: (row: TRow) => string;
		label: string;
		height?: number;
		formatX?: (v: unknown) => string;
		formatY?: (v: unknown) => string;
		/** Per-side overrides merged over the defaults below. */
		margins?: Partial<ChartMargin>;
		/** i18n layer 1 (docs/conventions.md §13): overrides for the table view and `ChartContainer`'s empty-state text. Defaults are Japanese. */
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
		pointLabel,
		label,
		height = 240,
		formatX,
		formatY,
		margins,
		messages = {},
		tableToggle = false,
		onTableOpenChange
	}: Props = $props();

	const t = $derived({ ...defaultChartMessages, ...messages });

	const DEFAULT_MARGIN: ChartMargin = { top: 12, right: 16, bottom: 28, left: 48 };
	// Left margin auto-expands to fit the y tick labels (never below the
	// caller's/default left margin, so labels that already fit are unchanged).
	// Measured container width (bound from ChartContainer) so the margin cap can
	// be relative to it, same as LineChart/StackedAreaChart.
	let plotWidth: number = $state(0);
	// Rendered y-tick font (D9-b: read from the first y tick label, 11px
	// until/unless it can be read) so the estimate follows the rem tokens.
	let tickFontSize = $state(DEFAULT_LABEL_FONT_SIZE);
	const trackTickFont = trackFontSize((px) => (tickFontSize = px));
	const MARGIN = $derived.by(() => {
		const m = { ...DEFAULT_MARGIN, ...margins };
		return {
			...m,
			// The last x tick is middle-anchored: half of it overhangs the plot.
			right: Math.max(
				m.right,
				rightMarginForLastTick(formatXValue(xTicks[xTicks.length - 1] ?? 0), {
					totalWidth: plotWidth,
					fontSize: tickFontSize
				})
			),
			// The first x tick is middle-anchored on the plot's left edge: half of it
			// overhangs to the left, as do the y labels.
			left: Math.max(
				leftMarginForTicks(
					yTicks.map((t) => formatYValue(t)),
					m.left,
					{ totalWidth: plotWidth, fontSize: tickFontSize }
				),
				margins?.left ??
					leftMarginForFirstLabel(formatXValue(xTicks[0] ?? 0), {
						totalWidth: plotWidth,
						fontSize: tickFontSize
					})
			)
		};
	});
	const POINT_RADIUS = 4;
	const HOVER_RADIUS = 6;

	const formatXValue = $derived(formatX ?? ((v: unknown) => String(v ?? '')));
	const formatYValue = $derived(formatY ?? ((v: unknown) => String(v ?? '')));

	interface Sample {
		row: TRow;
		xValue: number;
		yValue: number;
		/** Position in `data` (invalid rows are left out of the samples). */
		index: number;
	}

	const samples = $derived.by(() => {
		const result: Sample[] = [];
		for (const [index, row] of data.entries()) {
			const xValue = toNumber(getValue(row, x));
			const yValue = toNumber(getValue(row, y));
			if (Number.isFinite(xValue) && Number.isFinite(yValue))
				result.push({ row, xValue, yValue, index });
		}
		return result;
	});

	const isEmpty = $derived(samples.length === 0);

	const xTicks = $derived(
		isEmpty
			? [0, 1]
			: niceTicks(
					Math.min(...samples.map((s) => s.xValue)),
					Math.max(...samples.map((s) => s.xValue)),
					5
				)
	);
	const yTicks = $derived(
		isEmpty
			? [0, 1]
			: niceTicks(
					Math.min(...samples.map((s) => s.yValue)),
					Math.max(...samples.map((s) => s.yValue)),
					5
				)
	);

	function plotMetrics(width: number, plotHeight: number) {
		return {
			innerLeft: MARGIN.left,
			innerTop: MARGIN.top,
			innerWidth: Math.max(0, width - MARGIN.left - MARGIN.right),
			innerHeight: Math.max(0, plotHeight - MARGIN.top - MARGIN.bottom)
		};
	}

	let hoveredIndex: number | null = $state(null);

	// Drawn points only, formatted as in the tooltip.
	const tableModel = $derived.by((): TableModel => {
		const points = samples;
		// Names are data: taken now, so a row changed later does not rename a paused one.
		const names = pointLabel ? points.map((s) => pointLabel(s.row)) : null;
		const formatPointX = formatXValue;
		const formatPointY = formatYValue;
		const rowKey = tableRowKeys(
			points.map((s) => s.xValue),
			(i) => points[i].index
		);
		return {
			columns: [
				...(names ? [{ label: t.tablePointName() }] : []),
				{ label: t.tableX(), numeric: true },
				{ label: t.tableY(), numeric: true }
			],
			rowCount: points.length,
			rowKey,
			row: (i) => {
				const s = points[i];
				const xy = [formatPointX(s.xValue), formatPointY(s.yValue)];
				return names ? [names[i], ...xy] : xy;
			}
		};
	});

	// The points leave the DOM with the table: no pointerleave would clear this.
	function handleTableOpen(open: boolean) {
		hoveredIndex = null;
		onTableOpenChange?.(open);
	}
</script>

<div class="banto-scatterchart">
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
				linearScale(
					[xTicks[0], xTicks[xTicks.length - 1]],
					[m.innerLeft, m.innerLeft + m.innerWidth]
				)
			)}
			{const yScale = $derived(
				linearScale(
					[yTicks[0], yTicks[yTicks.length - 1]],
					[m.innerTop + m.innerHeight, m.innerTop]
				)
			)}

			<!-- X labels thinned by their drawn widths (first and last kept); gridlines stay at every tick. -->
			{const xPlace = $derived(
				xTicks.map((t) => placeEdgeLabel(formatXValue(t), xScale(t), tickFontSize, width))
			)}
			{const shownXIdx = $derived(
				thinValueLabels(
					xPlace.map((p) => p.text),
					xPlace.map((p) => p.centre),
					{ fontSize: tickFontSize }
				)
			)}
			{const shownX = $derived(new Set(shownXIdx.map((i) => xTicks[i])))}
			{const firstShownX = $derived(shownXIdx.length > 0 ? Math.min(...shownXIdx) : undefined)}
			<!-- The bottom y label yields to the first x label when a large font makes them meet. -->
			{const originCollides = $derived(
				firstShownX !== undefined &&
					originLabelsCollide(xPlace[firstShownX].text, formatYValue(yTicks[0] ?? 0), {
						fontSize: tickFontSize,
						xBaseline: 16,
						xAnchor: xPlace[firstShownX].anchor,
						xOffset: xScale(xTicks[firstShownX]) - m.innerLeft
					})
			)}
			<!-- Y labels thinned by their height when the pane is low (0 and the top kept); gridlines stay at every tick. -->
			{const shownY = $derived(
				new Set(
					thinVerticalLabels(
						yTicks.map((t) => yScale(t)),
						tickFontSize
					)
				)
			)}
			{#each yTicks as tick, ti (tick)}
				<line
					x1={m.innerLeft}
					x2={m.innerLeft + m.innerWidth}
					y1={yScale(tick)}
					y2={yScale(tick)}
					class="gridline"
				/>
				<text
					x={m.innerLeft - 8}
					y={yScale(tick)}
					class="tick-label"
					text-anchor="end"
					dominant-baseline="middle"
					visibility={!shownY.has(ti) || (ti === 0 && originCollides) ? 'hidden' : undefined}
					{@attach ti === 0 ? trackTickFont : null}
				>
					{formatYValue(tick)}
				</text>
			{/each}
			{#each xTicks as tick, ti (tick)}
				<line
					x1={xScale(tick)}
					x2={xScale(tick)}
					y1={m.innerTop}
					y2={m.innerTop + m.innerHeight}
					class="gridline"
				/>
				{#if shownX.has(tick)}
					<text
						x={xScale(tick)}
						y={m.innerTop + m.innerHeight + 16}
						class="tick-label"
						text-anchor={xPlace[ti].anchor}
					>
						{xPlace[ti].text}{#if xPlace[ti].text !== xPlace[ti].full}<title>
								{xPlace[ti].full}
							</title>{/if}
					</text>
				{/if}
			{/each}

			<line
				x1={m.innerLeft}
				x2={m.innerLeft}
				y1={m.innerTop}
				y2={m.innerTop + m.innerHeight}
				class="axis-line"
			/>
			<line
				x1={m.innerLeft}
				x2={m.innerLeft + m.innerWidth}
				y1={m.innerTop + m.innerHeight}
				y2={m.innerTop + m.innerHeight}
				class="axis-line"
			/>

			{#each samples as sample, i (i)}
				<!-- Per-mark hover highlight/tooltip (rule 6); pointer-only, see LineChart's hover-surface comment for rationale. -->
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<circle
					cx={xScale(sample.xValue)}
					cy={yScale(sample.yValue)}
					r={hoveredIndex === i ? HOVER_RADIUS : POINT_RADIUS}
					fill={seriesColorVar(0)}
					fill-opacity="0.6"
					class="point"
					class:hovered={hoveredIndex === i}
					onpointerenter={() => (hoveredIndex = i)}
					onpointerleave={() => (hoveredIndex = null)}
				/>
			{/each}
		{/snippet}
		{#snippet overlay({ width, height: plotHeight })}
			{#if hoveredIndex !== null}
				{const m = $derived(plotMetrics(width, plotHeight))}
				{const xScale = $derived(
					linearScale(
						[xTicks[0], xTicks[xTicks.length - 1]],
						[m.innerLeft, m.innerLeft + m.innerWidth]
					)
				)}
				{const yScale = $derived(
					linearScale(
						[yTicks[0], yTicks[yTicks.length - 1]],
						[m.innerTop + m.innerHeight, m.innerTop]
					)
				)}
				{const sample = $derived(samples[hoveredIndex])}
				{const rows = $derived([
					{ label: 'X', value: formatXValue(sample.xValue) },
					{ label: 'Y', value: formatYValue(sample.yValue) }
				])}
				<Tooltip
					x={xScale(sample.xValue)}
					y={yScale(sample.yValue)}
					containerWidth={width}
					containerHeight={plotHeight}
					title={pointLabel ? pointLabel(sample.row) : undefined}
					{rows}
				/>
			{/if}
		{/snippet}
	</ChartContainer>
</div>

<style>
	.banto-scatterchart {
		width: 100%;
	}

	.gridline {
		stroke: var(--banto-chart-grid);
		stroke-width: 1;
	}

	.axis-line {
		stroke: var(--banto-chart-axis);
		stroke-width: 1;
	}

	.tick-label {
		fill: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		font-variant-numeric: tabular-nums;
	}

	.point {
		cursor: default;
		transition: r 0.1s ease;
	}
</style>
