<script lang="ts">
	/**
	 * Gantt chart (spec §6, roadmap.md M24): one horizontal time-bar per task
	 * against a shared time axis, with optional per-task progress fill and a
	 * "today" marker. Bar geometry comes from the pure, unit-tested
	 * `core/gantt.ts` (fractions of the time domain); this component only maps
	 * those fractions to pixels and lays out one row per task.
	 *
	 * Scope (v1, "やりすぎない"): no dependency arrows between tasks, no drag
	 * editing. Time is epoch-ms internally (`toMs` accepts number/Date/string);
	 * axis/tooltip formatting is delegated to `formatDate` so the caller owns
	 * locale/granularity. Height is derived from `rowHeight` × task count.
	 */
	import { handleMarkKeydown, isKeyboardFocus, onMarkDetached } from './internal/mark-keys';
	import { linearScale } from './core/scale';
	import {
		ganttDomain,
		ganttLayout,
		ganttTimeTicks,
		toMs,
		type GanttTask,
		type GanttSelection
	} from './core/gantt';
	import { seriesColorVar } from './core/color';
	import { tableRowKeys, type TableModel } from './core/table';
	import { leftMarginFor, rightMarginForLastTick, truncateLabel } from './core/labels';
	import { DEFAULT_LABEL_FONT_SIZE, trackFontSize } from './internal/label-font';
	import type { ChartMargin, TooltipRow } from './types';
	import { defaultDateFormat } from './internal/format';
	import ChartContainer from './internal/ChartContainer.svelte';
	import Tooltip from './internal/Tooltip.svelte';
	import { defaultChartMessages, type ChartMessages } from './messages';

	interface Props {
		tasks: GanttTask[];
		/** Opt in to row and bar buttons, in that order for each task. */
		onMarkActivate?: (selection: GanttSelection) => void;
		/** Controlled by the caller. Pass null to clear the highlight. */
		selection?: GanttSelection | null;
		label: string;
		/** Height per task row in px (total chart height is derived from this). */
		rowHeight?: number;
		/** Formats an epoch-ms instant for the time axis and tooltips. */
		formatDate?: (ms: number) => string;
		/**
		 * BCP 47 locale of the default date format (e.g. `'de-DE'`); `formatDate` wins over it.
		 * Omitted: the device's locale. A string `Intl` rejects throws `RangeError`.
		 */
		locale?: string;
		/** Optional "today"/now marker instant (number/Date/string). */
		today?: number | Date | string;
		/** Per-side overrides merged over the defaults (left auto-fits labels). */
		margins?: Partial<ChartMargin>;
		/** i18n layer 1 (docs/conventions.md §13): overrides for this component's visible strings (and `ChartContainer`'s empty-state text). Defaults reproduce today's Japanese output. */
		messages?: Partial<ChartMessages>;
		/** Adds a button below the chart that swaps it for a table of the same data (#1350). Default false. */
		tableToggle?: boolean;
		/** Called when the table view opens or closes. */
		onTableOpenChange?: (open: boolean) => void;
	}

	let {
		tasks,
		onMarkActivate,
		selection,
		label,
		rowHeight = 28,
		formatDate,
		locale,
		today,
		margins,
		messages = {},
		tableToggle = false,
		onTableOpenChange
	}: Props = $props();

	// `messages` is merged with the defaults via `$derived`, so a parent that
	// swaps the bundle later (a locale switch) is followed. Named `msg` (not
	// `t`) because `t` is already this file's per-task local variable name in
	// `tooltipRows` below.
	const msg = $derived({ ...defaultChartMessages, ...messages });

	const DEFAULT_MARGIN: ChartMargin = { top: 24, right: 16, bottom: 24, left: 96 };
	// Task label end <-> plot edge: used for the label's x, its truncation and
	// the margin estimate alike, so a label that sets the margin is never cut.
	const TASK_LABEL_GAP = 10;
	const MIN_TICK_SPACING = 80;
	const BAR_RATIO = 0.6;

	const formatDateValue = $derived(formatDate ?? defaultDateFormat(locale));

	const domain = $derived(ganttDomain(tasks));
	const isEmpty = $derived(tasks.length === 0 || domain === null);
	const bars = $derived(domain ? ganttLayout(tasks, domain) : []);

	// Left margin auto-fits the widest task label so long names aren't clipped.
	// The estimate uses the rendered task-label font (D9-b: read from the first
	// task label, 11px until/unless it can be read).
	let taskFontSize = $state(DEFAULT_LABEL_FONT_SIZE);
	const trackTaskFont = trackFontSize((px) => (taskFontSize = px));
	const MARGIN = $derived.by(() => {
		const m = { ...DEFAULT_MARGIN, ...margins };
		// The last top-axis date tick is middle-anchored at the plot's right edge:
		// half of it overhangs. The domain end stands in for the last tick (its
		// label has the same shape) - the real ticks depend on the inner width,
		// which depends on this margin.
		const base = {
			...m,
			right: Math.max(
				m.right,
				rightMarginForLastTick(domain ? formatDateValue(domain[1]) : '', {
					fontSize: taskFontSize,
					totalWidth: plotWidth
				})
			)
		};
		if (margins?.left !== undefined) return base;
		return {
			...base,
			left: Math.max(
				base.left,
				leftMarginFor(
					tasks.map((t) => t.label),
					{ fontSize: taskFontSize, gap: TASK_LABEL_GAP, totalWidth: plotWidth }
				)
			)
		};
	});

	// Derived total height: header/footer margins + one row per task. Empty
	// charts still get a small box so the "no data" state is visible.
	const height = $derived(
		isEmpty ? 120 : MARGIN.top + MARGIN.bottom + Math.max(1, tasks.length) * rowHeight
	);

	let plotWidth: number = $state(0);

	const metrics = $derived.by(() => {
		const innerLeft = MARGIN.left;
		const innerTop = MARGIN.top;
		const innerWidth = Math.max(0, plotWidth - MARGIN.left - MARGIN.right);
		const innerHeight = Math.max(0, height - MARGIN.top - MARGIN.bottom);
		return {
			innerLeft,
			innerTop,
			innerWidth,
			innerHeight,
			innerRight: innerLeft + innerWidth,
			innerBottom: innerTop + innerHeight
		};
	});

	const timeTicks = $derived.by(() => {
		if (!domain) return [] as number[];
		const maxTicks = Math.max(2, Math.min(8, Math.floor(metrics.innerWidth / MIN_TICK_SPACING)));
		return ganttTimeTicks(domain, maxTicks);
	});

	const timeScale = $derived(
		domain
			? linearScale([domain[0], domain[1]], [metrics.innerLeft, metrics.innerRight])
			: linearScale([0, 1], [metrics.innerLeft, metrics.innerRight])
	);

	function rowY(index: number): number {
		return metrics.innerTop + index * rowHeight;
	}

	const barHeight = $derived(rowHeight * BAR_RATIO);
	const barOffset = $derived((rowHeight - rowHeight * BAR_RATIO) / 2);

	const todayMs = $derived(today === undefined ? null : toMs(today));
	const todayVisible = $derived(
		todayMs !== null && domain !== null && todayMs >= domain[0] && todayMs <= domain[1]
	);

	let pointed = $state<string | null>(null);
	let focused = $state<string | null>(null);
	let stop = $state<{ id: string; bar: boolean } | null>(null);
	const tabIndex = $derived.by(() => {
		const i = tasks.findIndex((task) => task.id === stop?.id);
		return i < 0 ? 0 : 2 * i + Number(stop?.bar);
	});
	const hoveredIndex = $derived(tasks.findIndex((task) => task.id === (pointed ?? focused)));

	function forget(id: string) {
		if (pointed === id) pointed = null;
		if (focused === id) focused = null;
	}

	// A task's instants (ms) and progress as text: the tooltip and the table view share them.
	function progressText(progress: number): string {
		return `${Math.round(progress * 100)}%`;
	}

	function tooltipRows(index: number): TooltipRow[] {
		const t = tasks[index];
		const rows: TooltipRow[] = [
			{ label: msg.ganttStart(), value: formatDateValue(toMs(t.start)) },
			{ label: msg.ganttEnd(), value: formatDateValue(toMs(t.end)) }
		];
		if (Number.isFinite(t.progress ?? NaN))
			rows.push({ label: msg.ganttProgress(), value: progressText(t.progress as number) });
		return rows;
	}

	const tableModel = $derived.by((): TableModel => {
		const format = formatDateValue;
		const list = tasks.map((task) => ({
			id: task.id,
			label: task.label,
			start: toMs(task.start),
			end: toMs(task.end),
			progress: task.progress ?? NaN
		}));
		const withProgress = list.some((task) => Number.isFinite(task.progress));
		const date = (ms: number) => (Number.isFinite(ms) ? format(ms) : '-');
		return {
			columns: [
				{ label: msg.tablePointName() },
				{ label: msg.ganttStart() },
				{ label: msg.ganttEnd() },
				...(withProgress ? [{ label: msg.ganttProgress(), numeric: true }] : [])
			],
			rowCount: list.length,
			rowKey: tableRowKeys(list.map((task) => task.id)),
			row: (i) => {
				const task = list[i];
				const cells = [task.label, date(task.start), date(task.end)];
				if (withProgress)
					cells.push(Number.isFinite(task.progress) ? progressText(task.progress) : '-');
				return cells;
			}
		};
	});

	// The marks leave the DOM with the table: no blur / pointerleave would clear these.
	function handleTableOpen(open: boolean) {
		pointed = null;
		focused = null;
		onTableOpenChange?.(open);
	}
</script>

<div class="banto-gantt">
	<ChartContainer
		interactive={!!onMarkActivate}
		{label}
		{height}
		empty={isEmpty}
		bind:width={plotWidth}
		{messages}
		{tableToggle}
		table={() => tableModel}
		onTableOpenChange={handleTableOpen}
	>
		{#snippet plot()}
			{const m = $derived(metrics)}
			<!-- Time gridlines + top axis ticks. -->
			{#each timeTicks as tick (tick)}
				{const tx = $derived(timeScale(tick))}
				<line x1={tx} x2={tx} y1={m.innerTop} y2={m.innerBottom} class="gridline" />
				<text x={tx} y={m.innerTop - 8} class="tick-label" text-anchor="middle">
					{formatDateValue(tick)}
				</text>
			{/each}

			<!-- Left + bottom axis lines. -->
			<line
				x1={m.innerLeft}
				x2={m.innerLeft}
				y1={m.innerTop}
				y2={m.innerBottom}
				class="axis-line"
			/>
			<line
				x1={m.innerLeft}
				x2={m.innerRight}
				y1={m.innerBottom}
				y2={m.innerBottom}
				class="axis-line"
			/>

			<!-- Task rows: label + bar (+ progress overlay). -->
			{#each bars as bar, bi (tasks[bar.index].id)}
				{const y = $derived(rowY(bar.index) + barOffset)}
				{const bx = $derived(m.innerLeft + bar.startFrac * m.innerWidth)}
				{const bw = $derived(Math.max(1, bar.widthFrac * m.innerWidth))}
				{const color = $derived(seriesColorVar(bar.colorIndex))}
				<!-- Cut with an ellipsis when the margin hit its cap (full text in <title>). -->
				{const full = $derived(tasks[bar.index].label)}
				{const shown = $derived(truncateLabel(full, m.innerLeft - TASK_LABEL_GAP, taskFontSize))}
				<text
					x={m.innerLeft - TASK_LABEL_GAP}
					y={rowY(bar.index) + rowHeight / 2}
					class="task-label"
					text-anchor="end"
					dominant-baseline="middle"
					{@attach bi === 0 ? trackTaskFont : null}
				>
					{shown}{#if shown !== full}<title>{full}</title>{/if}
				</text>
				<rect
					x={bx}
					{y}
					width={bw}
					height={barHeight}
					rx="3"
					fill={color}
					fill-opacity="0.4"
					stroke={color}
					stroke-width="1"
				/>
				{#if bar.progressFrac > 0}
					<rect
						x={bx}
						{y}
						width={Math.max(0, bw * bar.progressFrac)}
						height={barHeight}
						rx="3"
						fill={color}
						fill-opacity="0.9"
					/>
				{/if}
				{const task = $derived(tasks[bar.index])}
				{const rowId = $derived(task.rowId ?? task.id)}
				{#if onMarkActivate}
					{#each [false, true] as isBar (isBar)}
						{const idx = $derived(2 * bi + Number(isBar))}
						{const barId = $derived(isBar ? task.id : null)}
						{const activate = $derived(() => onMarkActivate?.({ rowId, barId }))}
						<rect
							class="mark"
							role="button"
							aria-label={isBar
								? msg.markLabel(
										full,
										tooltipRows(bar.index)
											.map((r) => msg.markLabel(r.label, r.value))
											.join(', ')
									)
								: full}
							aria-pressed={selection?.rowId === rowId && selection.barId === barId}
							tabindex={tabIndex === idx ? 0 : -1}
							data-mark-index={idx}
							x={isBar ? bx : 1}
							y={isBar ? y : rowY(bar.index) + 1}
							width={isBar ? bw : Math.max(1, m.innerRight - 2)}
							height={isBar ? barHeight : Math.max(1, rowHeight - 2)}
							fill="transparent"
							onclick={activate}
							onkeydown={(event) =>
								handleMarkKeydown(
									event,
									idx,
									bars.length * 2,
									activate,
									(next) => (stop = { id: tasks[Math.floor(next / 2)].id, bar: next % 2 === 1 })
								)}
							onfocus={(event) => {
								stop = { id: task.id, bar: isBar };
								if (isKeyboardFocus(event.currentTarget)) focused = task.id;
							}}
							onblur={() => (focused = null)}
							onpointerenter={() => (pointed = task.id)}
							onpointerleave={() => (pointed = null)}
							{@attach (node: Element) => onMarkDetached(node, () => forget(task.id))}
						/>
					{/each}
				{:else}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<rect
						x={m.innerLeft}
						y={rowY(bar.index)}
						width={m.innerWidth}
						height={rowHeight}
						fill="transparent"
						onpointerenter={() => (pointed = task.id)}
						onpointerleave={() => (pointed = null)}
						{@attach (node: Element) => onMarkDetached(node, () => forget(task.id))}
					/>
				{/if}
			{/each}

			<!-- "Today" marker (drawn last, above bars). -->
			{#if todayVisible && todayMs !== null}
				{const tx = $derived(timeScale(todayMs))}
				<line x1={tx} x2={tx} y1={m.innerTop} y2={m.innerBottom} class="today-line" />
				<text x={tx} y={m.innerBottom + 16} class="today-label" text-anchor="middle">
					{msg.ganttToday()}
				</text>
			{/if}
		{/snippet}
		{#snippet overlay()}
			{#if hoveredIndex >= 0}
				<Tooltip
					x={metrics.innerLeft + bars[hoveredIndex].startFrac * metrics.innerWidth}
					y={rowY(hoveredIndex)}
					containerWidth={plotWidth}
					containerHeight={height}
					title={tasks[hoveredIndex].label}
					rows={tooltipRows(hoveredIndex)}
				/>
			{/if}
		{/snippet}
	</ChartContainer>
</div>

<style>
	.banto-gantt {
		width: 100%;
	}

	.mark {
		cursor: pointer;
		outline: none;
	}

	.mark[aria-pressed='true'] {
		stroke: var(--banto-text);
		stroke-width: 2;
	}

	.mark:focus-visible {
		stroke: var(--banto-text);
		stroke-width: 3;
		stroke-dasharray: 4 2;
	}

	.gridline {
		stroke: var(--banto-chart-grid);
		stroke-width: 1;
	}

	.axis-line {
		stroke: var(--banto-chart-axis);
		stroke-width: 1;
	}

	.task-label {
		fill: var(--banto-text);
		font-size: var(--banto-font-size-md);
	}

	.tick-label {
		fill: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		font-variant-numeric: tabular-nums;
	}

	.today-line {
		stroke: var(--banto-chart-axis);
		stroke-width: 1.5;
		stroke-dasharray: 4 3;
		pointer-events: none;
	}

	.today-label {
		fill: var(--banto-text-muted);
		font-size: var(--banto-font-size-xs);
	}
</style>
