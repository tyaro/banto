<script lang="ts" generics="TRow">
	/**
	 * Combo (bar + line) chart (spec §6.1 v2 chart types). Bars are always
	 * vertical and grouped when there is more than one bar series (no stacked
	 * mode here - that's `BarChart`'s job); lines are drawn OVER the bars,
	 * sampled at the same band centers as the bars' x positions.
	 *
	 * ONE Y AXIS ONLY (spec §6.4 rule 2): bars and lines share a single
	 * linear y-scale, always zero-baselined because bars are present (same
	 * rule `BarChart` follows). This means every bar series and every line
	 * series plotted here MUST share one unit/magnitude - if a line's values
	 * live on a fundamentally different scale (e.g. a percentage overlaid on a
	 * yen amount), a second axis would be needed and this component does NOT
	 * support that; use two separate charts instead.
	 *
	 * Series color follows the combined index across BOTH arrays: bars take
	 * slots 0..bars.length-1, then lines continue from bars.length onward
	 * (spec rule: "color follows the entity", by position in the caller's
	 * combined series list).
	 */
	import { linearScale, bandScale, niceTicks } from './core/scale';
	import {
		fitBandLabels,
		leftMarginForTicks,
		originLabelsCollide,
		rightMarginForBandLabel,
		thinVerticalLabels
	} from './core/labels';
	import { DEFAULT_LABEL_FONT_SIZE, trackFontSize } from './internal/label-font';
	import { roundedTopBarPath, linePath } from './core/path';
	import { seriesColorVar } from './core/color';
	import {
		getValue,
		toNumber,
		type Accessor,
		type ChartMargin,
		type EventMarker,
		type ThresholdBand,
		type TooltipRow
	} from './types';
	import { defaultNumberFormat } from './internal/format';
	import ChartContainer from './internal/ChartContainer.svelte';
	import Legend from './internal/Legend.svelte';
	import Tooltip from './internal/Tooltip.svelte';
	import { seriesTable } from './core/table';
	import { defaultChartMessages, type ChartMessages } from './messages';

	interface ComboBarSeries<TRow> {
		id: string;
		label: string;
		value: Accessor<TRow>;
	}

	interface ComboLineSeries<TRow> {
		id: string;
		label: string;
		y: Accessor<TRow>;
	}

	interface Props {
		data: TRow[];
		x: Accessor<TRow>;
		bars: ComboBarSeries<TRow>[];
		lines: ComboLineSeries<TRow>[];
		label: string;
		height?: number;
		formatY?: (n: number) => string;
		/**
		 * BCP 47 locale of the default number format (e.g. `'de-DE'`); `formatY` wins over it.
		 * Omitted: the device's locale. A string `Intl` rejects throws `RangeError`.
		 */
		locale?: string;
		formatX?: (v: unknown) => string;
		/** Per-side overrides merged over the defaults below. */
		margins?: Partial<ChartMargin>;
		/** Shaded horizontal threshold/control-limit bands (M13 しきい値バンド). */
		bands?: ThresholdBand[];
		/** Vertical event markers at category indices (M13 注釈). */
		markers?: EventMarker[];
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
		bars,
		lines,
		label,
		height = 240,
		formatY,
		locale,
		formatX,
		margins,
		bands = [],
		markers = [],
		messages = {},
		tableToggle = false,
		onTableOpenChange
	}: Props = $props();

	const t = $derived({ ...defaultChartMessages, ...messages });

	const DEFAULT_MARGIN: ChartMargin = { top: 12, right: 16, bottom: 26, left: 48 };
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
		const left = leftMarginForTicks(
			valueTicks.map((t) => formatYValue(t)),
			m.left,
			{ totalWidth: plotWidth, fontSize: tickFontSize }
		);
		// The last category label is centred in the last band; reserve room so a
		// large font on a narrow chart doesn't clip it (never below `margins.right`).
		const right = rightMarginForBandLabel(
			categories.length > 0 ? formatXValue(categories[categories.length - 1]) : '',
			categories.length,
			{ baseRight: m.right, left, totalWidth: plotWidth, fontSize: tickFontSize }
		);
		return { ...m, left, right };
	});
	const RADIUS = 4;
	const CATEGORY_PADDING = 0.3;

	const formatYValue = $derived(formatY ?? defaultNumberFormat(locale));
	const formatXValue = $derived(formatX ?? ((v: unknown) => String(v ?? '')));

	const categories = $derived(data.map((row) => getValue(row, x)));
	const barMatrix = $derived(data.map((row) => bars.map((s) => toNumber(getValue(row, s.value)))));
	const lineMatrix = $derived(data.map((row) => lines.map((s) => toNumber(getValue(row, s.y)))));

	const isEmpty = $derived(data.length === 0 || (bars.length === 0 && lines.length === 0));

	// The value domain ALWAYS includes 0 (rule 7-equivalent for this chart,
	// same reasoning as BarChart: bars are always present in a combo chart,
	// so a truncated axis would misrepresent bar magnitude).
	const allValues = $derived(
		[...barMatrix.flat(), ...lineMatrix.flat()].filter((v) => Number.isFinite(v))
	);
	const dataMin = $derived(Math.min(0, ...(allValues.length ? allValues : [0])));
	const dataMax = $derived(Math.max(0, ...(allValues.length ? allValues : [1])));
	const valueTicks = $derived(niceTicks(dataMin, dataMax, 5));
	const domainMin = $derived(valueTicks[0]);
	const domainMax = $derived(valueTicks[valueTicks.length - 1]);

	const legendItems = $derived([
		...bars.map((s, i) => ({ id: s.id, label: s.label, colorVar: seriesColorVar(i) })),
		...lines.map((s, i) => ({
			id: s.id,
			label: s.label,
			colorVar: seriesColorVar(bars.length + i)
		}))
	]);

	function plotMetrics(width: number, plotHeight: number) {
		return {
			innerLeft: MARGIN.left,
			innerTop: MARGIN.top,
			innerWidth: Math.max(0, width - MARGIN.left - MARGIN.right),
			innerHeight: Math.max(0, plotHeight - MARGIN.top - MARGIN.bottom)
		};
	}

	let hoveredIndex: number | null = $state(null);

	// Categories are laid out as a uniform band scale, so the band boundary
	// between index i and i+1 is always at a fixed step - no need to search,
	// just floor-divide (mirrors LineChart's `indexFromX`, adapted for bands).
	function indexFromX(localX: number, innerLeft: number, innerWidth: number): number {
		if (data.length === 0) return 0;
		const step = innerWidth / data.length;
		const idx = Math.floor((localX - innerLeft) / step);
		return Math.max(0, Math.min(data.length - 1, idx));
	}

	function handlePointerMove(event: PointerEvent, innerLeft: number, innerWidth: number) {
		const target = event.currentTarget as SVGRectElement;
		const bounds = target.getBoundingClientRect();
		const localX = innerLeft + (event.clientX - bounds.left);
		hoveredIndex = indexFromX(localX, innerLeft, innerWidth);
	}

	// One value as text: the tooltip and the table view share it.
	function valueText(value: number, format: (n: number) => string): string {
		return Number.isFinite(value) ? format(value) : '-';
	}

	function tooltipRows(index: number): TooltipRow[] {
		const barRows = bars.map((s, i) => ({
			label: s.label,
			value: valueText(barMatrix[index][i], formatYValue),
			colorVar: seriesColorVar(i)
		}));
		const lineRows = lines.map((s, i) => ({
			label: s.label,
			value: valueText(lineMatrix[index][i], formatYValue),
			colorVar: seriesColorVar(bars.length + i)
		}));
		return [...barRows, ...lineRows];
	}

	const tableModel = $derived.by(() => {
		const barValues = barMatrix;
		const lineValues = lineMatrix;
		const format = formatYValue;
		const barCount = bars.length;
		return seriesTable({
			x: categories,
			formatX: formatXValue,
			series: [...bars, ...lines],
			cell: (s, r) =>
				valueText(s < barCount ? barValues[r][s] : lineValues[r][s - barCount], format),
			xHeader: t.tableCategory(),
			seriesHeader: t.tableSeries(),
			valueHeader: t.tableValue()
		});
	});

	// The plot leaves the DOM with the table: no pointerleave would clear this.
	function handleTableOpen(open: boolean) {
		hoveredIndex = null;
		onTableOpenChange?.(open);
	}
</script>

<div class="banto-combochart">
	<Legend items={legendItems} />
	<ChartContainer
		{label}
		{height}
		empty={isEmpty}
		bind:width={plotWidth}
		{messages}
		{tableToggle}
		table={() => tableModel}
		tableStartPage="last"
		onTableOpenChange={handleTableOpen}
	>
		{#snippet plot({ width, height: plotHeight })}
			{const m = $derived(plotMetrics(width, plotHeight))}
			{const valueScale = $derived(
				linearScale([domainMin, domainMax], [m.innerTop + m.innerHeight, m.innerTop])
			)}
			{const catScale = $derived(
				bandScale(data.length, [m.innerLeft, m.innerLeft + m.innerWidth], CATEGORY_PADDING)
			)}

			<!-- Threshold bands (drawn first, under the bars/lines). Bands read
			     against the single shared value scale (spec §6.4 rule 2). -->
			{#each bands as band, bi (bi)}
				{const yTop = $derived(valueScale(Math.max(band.from, band.to)))}
				{const yBottom = $derived(valueScale(Math.min(band.from, band.to)))}
				{const bandColor = $derived(band.colorVar ?? 'var(--banto-chart-axis)')}
				<rect
					x={m.innerLeft}
					y={yTop}
					width={m.innerWidth}
					height={Math.max(0, yBottom - yTop)}
					fill={bandColor}
					fill-opacity="0.1"
				/>
				<line
					x1={m.innerLeft}
					x2={m.innerLeft + m.innerWidth}
					y1={yTop}
					y2={yTop}
					class="band-edge"
					stroke={bandColor}
				/>
				<line
					x1={m.innerLeft}
					x2={m.innerLeft + m.innerWidth}
					y1={yBottom}
					y2={yBottom}
					class="band-edge"
					stroke={bandColor}
				/>
				{#if band.label}
					<text x={m.innerLeft + 6} y={yTop + 11} class="band-label" fill={bandColor}>
						{band.label}
					</text>
				{/if}
			{/each}

			<!-- Gridlines + y ticks (shared axis, spec §6.4 rule 2) -->
			<!-- The bottom y label yields to the first category label when a large font makes them meet. -->
			{const xLabels = $derived(categories.map((c) => formatXValue(c)))}
			{const bandLabels = $derived(
				fitBandLabels(
					xLabels,
					xLabels.map((_, i) => catScale.center(i)),
					{ fontSize: tickFontSize, totalWidth: width }
				)
			)}
			{const originCollides = $derived(
				bandLabels.length > 0 &&
					originLabelsCollide(bandLabels[0].text, formatYValue(valueTicks[0] ?? 0), {
						fontSize: tickFontSize,
						xBaseline: 18,
						xOffset: catScale.center(bandLabels[0].index) - m.innerLeft
					})
			)}
			<!-- Y labels thinned by their height when the pane is low (0 and the top kept); gridlines stay at every tick. -->
			{const shownY = $derived(
				new Set(
					thinVerticalLabels(
						valueTicks.map((t) => valueScale(t)),
						tickFontSize
					)
				)
			)}
			{#each valueTicks as tick, ti (tick)}
				<line
					x1={m.innerLeft}
					x2={m.innerLeft + m.innerWidth}
					y1={valueScale(tick)}
					y2={valueScale(tick)}
					class="gridline"
				/>
				<text
					x={m.innerLeft - 8}
					y={valueScale(tick)}
					class="tick-label"
					text-anchor="end"
					dominant-baseline="middle"
					visibility={!shownY.has(ti) || (ti === 0 && originCollides) ? 'hidden' : undefined}
					{@attach ti === 0 ? trackTickFont : null}
				>
					{formatYValue(tick)}
				</text>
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

			<!-- X category labels, thinned when crowded (same `thinCategoryLabels` as BarChart;
			     end labels cut to the svg edge, the last one always kept). -->
			{#each bandLabels as lb (lb.index)}
				<text
					x={catScale.center(lb.index)}
					y={m.innerTop + m.innerHeight + 18}
					class="tick-label"
					text-anchor="middle"
				>
					{lb.text}{#if lb.text !== lb.full}<title>{lb.full}</title>{/if}
				</text>
			{/each}

			<!-- Bars (grouped when > 1 bar series), zero-baselined. -->
			{#each data as _row, catIndex (catIndex)}
				{const catX = $derived(catScale.start(catIndex))}
				{const subScale = $derived(bandScale(bars.length, [catX, catX + catScale.bandwidth], 0))}
				{#each bars as _s, seriesIndex (seriesIndex)}
					{const value = $derived(barMatrix[catIndex][seriesIndex])}
					{const y0 = $derived(valueScale(Math.max(0, value)))}
					{const y1 = $derived(valueScale(Math.min(0, value)))}
					<path
						d={roundedTopBarPath(
							subScale.start(seriesIndex),
							y0,
							subScale.bandwidth,
							Math.max(0, y1 - y0),
							value >= 0 ? RADIUS : 0
						)}
						fill={seriesColorVar(seriesIndex)}
						stroke="var(--banto-surface)"
						stroke-width="2"
						class="bar"
					/>
				{/each}
			{/each}

			<!-- Lines/points drawn OVER the bars, sampled at the band centers. -->
			{#each lines as s, i (s.id)}
				{const points = $derived(
					lineMatrix
						.map((row, idx) => ({ v: row[i], idx }))
						.filter((p) => Number.isFinite(p.v))
						.map((p) => ({ x: catScale.center(p.idx), y: valueScale(p.v) }))
				)}
				<path
					d={linePath(points)}
					fill="none"
					stroke={seriesColorVar(bars.length + i)}
					stroke-width="2"
				/>
				{#each points as p, idx (idx)}
					<circle
						cx={p.x}
						cy={p.y}
						r="3"
						fill={seriesColorVar(bars.length + i)}
						stroke="var(--banto-surface)"
						stroke-width="2"
					/>
				{/each}
			{/each}

			<!-- Event markers (vertical dashed line + label) at category centers. -->
			{#each markers as marker, mi (mi)}
				{#if marker.at >= 0 && marker.at < data.length}
					{const mx = $derived(catScale.center(marker.at))}
					{const markColor = $derived(marker.colorVar ?? 'var(--banto-chart-axis)')}
					<line
						x1={mx}
						x2={mx}
						y1={m.innerTop}
						y2={m.innerTop + m.innerHeight}
						class="marker-line"
						stroke={markColor}
					/>
					{#if marker.label}
						<text
							x={mx}
							y={m.innerTop + 10}
							class="marker-label"
							fill={markColor}
							text-anchor="middle"
						>
							{marker.label}
						</text>
					{/if}
				{/if}
			{/each}

			<!-- Shared crosshair (rule 6): hover anywhere snaps to the nearest category. -->
			{#if hoveredIndex !== null}
				<line
					x1={catScale.center(hoveredIndex)}
					x2={catScale.center(hoveredIndex)}
					y1={m.innerTop}
					y2={m.innerTop + m.innerHeight}
					class="crosshair"
				/>
			{/if}

			<!-- Hover capture surface (pointer-only, see LineChart's hover-surface comment for rationale). -->
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<rect
				x={m.innerLeft}
				y={m.innerTop}
				width={m.innerWidth}
				height={m.innerHeight}
				fill="transparent"
				onpointermove={(event) => handlePointerMove(event, m.innerLeft, m.innerWidth)}
				onpointerleave={() => (hoveredIndex = null)}
			/>
		{/snippet}
		{#snippet overlay({ width, height: plotHeight })}
			{#if hoveredIndex !== null}
				{const m = $derived(plotMetrics(width, plotHeight))}
				{const catScale = $derived(
					bandScale(data.length, [m.innerLeft, m.innerLeft + m.innerWidth], CATEGORY_PADDING)
				)}
				<Tooltip
					x={catScale.center(hoveredIndex)}
					y={m.innerTop}
					containerWidth={width}
					containerHeight={plotHeight}
					title={formatXValue(categories[hoveredIndex])}
					rows={tooltipRows(hoveredIndex)}
				/>
			{/if}
		{/snippet}
	</ChartContainer>
</div>

<style>
	.banto-combochart {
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

	.crosshair {
		stroke: var(--banto-chart-axis);
		stroke-width: 1;
		pointer-events: none;
	}

	.band-edge {
		stroke-width: 1;
		stroke-opacity: 0.5;
		pointer-events: none;
	}

	.band-label {
		font-size: var(--banto-font-size-xs);
		opacity: 0.8;
	}

	.marker-line {
		stroke-width: 1;
		stroke-dasharray: 4 3;
		stroke-opacity: 0.8;
		pointer-events: none;
	}

	.marker-label {
		font-size: var(--banto-font-size-xs);
		opacity: 0.85;
	}

	.tick-label {
		fill: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		font-variant-numeric: tabular-nums;
	}

	.bar {
		cursor: default;
	}
</style>
