/**
 * i18n layer 1 (docs/conventions.md §13): package-level overridable UI string
 * bundle for @banto/charts. One bundle covers every chart component plus the
 * internal `ChartContainer`'s empty-state, mirroring @banto/grid-svelte's
 * `messages.ts` convention - every message is a function (parameterized ones
 * take the relevant arguments, static ones take none) so callers always call
 * `t.key(...)` uniformly; `defaultChartMessages` holds the current Japanese
 * literals verbatim, so passing nothing reproduces today's output exactly.
 */

export interface ChartMessages {
	/** `ChartContainer`'s empty-state message, shown by every chart when it has no data. */
	emptyState?: () => string;

	/** GanttChart tooltip's "start" row label. */
	ganttStart?: () => string;
	/** GanttChart tooltip's "end" row label. */
	ganttEnd?: () => string;
	/** GanttChart tooltip's "progress" row label. */
	ganttProgress?: () => string;
	/** GanttChart's "today" axis marker label. */
	ganttToday?: () => string;

	/** BoxPlot tooltip's "max" row label. */
	boxplotMax?: () => string;
	/** BoxPlot tooltip's "median" row label. */
	boxplotMedian?: () => string;
	/** BoxPlot tooltip's "min" row label. */
	boxplotMin?: () => string;
	/** BoxPlot tooltip's "outliers" row label. */
	boxplotOutliers?: () => string;
	/** BoxPlot tooltip's outlier-count value, given the outlier count. */
	boxplotOutlierCount?: (count: number) => string;

	/** Histogram's series-label/tooltip-row label for the bar series. */
	histogramFrequency?: () => string;
	/** Histogram's series-label for the optional normal-distribution overlay. */
	histogramNormal?: () => string;

	/** ParetoChart's series-label/tooltip-row label for the bar series. */
	paretoValue?: () => string;
	/** ParetoChart's series-label/tooltip-row label for the cumulative-% line. */
	paretoCumulativePct?: () => string;

	/** StackedAreaChart tooltip's running-total row label. */
	stackedAreaTotal?: () => string;

	/** Gauge's hero-value placeholder when `value` is `null`/non-finite. */
	gaugeNoValue?: () => string;

	/** LineChart's zoom-reset button title (hover tooltip). */
	lineResetZoomTitle?: () => string;
	/** LineChart's zoom-reset button label. */
	lineReset?: () => string;

	/**
	 * Accessible name of a selectable mark (`onMarkActivate` given) when the
	 * chart has a single series (and for `PieChart`): `<category>: <value>`.
	 * The value is already passed through the chart's `formatValue`.
	 */
	markLabel?: (category: string, value: string) => string;
	/** Same, for a multi-series `BarChart` (grouped or stacked): the series is named too. */
	markLabelWithSeries?: (category: string, series: string, value: string) => string;

	/** Label of the button that swaps a chart for its table (`tableToggle`); the state is `aria-pressed`. */
	tableToggle?: () => string;
	/** Table view: which rows the page shows. */
	tableRange?: (total: number, from: number, to: number) => string;
	/** Same, while the chart is zoomed: the table still holds all the data. */
	tableRangeZoomed?: (total: number, from: number, to: number) => string;
	tablePrevPage?: () => string;
	tableNextPage?: () => string;
	/** Column header of the horizontal axis / the category. */
	tableCategory?: () => string;
	/** Column headers "series" and "value" (`tableValue` is also `PieChart`'s value column). */
	tableSeries?: () => string;
	tableValue?: () => string;
	/** `ScatterChart`'s column headers. */
	tablePointName?: () => string;
	tableX?: () => string;
	tableY?: () => string;
	/** Table view: the button that stops the updates (state: `aria-pressed`), and the note shown then. */
	tablePause?: () => string;
	tablePaused?: () => string;
	/** `Heatmap`'s column headers (its value column is `tableValue`). */
	tableYCategory?: () => string;
	tableXCategory?: () => string;
	/** `Histogram`'s range column header. */
	tableBin?: () => string;
	/** `BoxPlot`'s column headers (the others are the `boxplot*` labels). */
	tableGroup?: () => string;
	tableQ3?: () => string;
	tableQ1?: () => string;
}

export const defaultChartMessages: Required<ChartMessages> = {
	emptyState: () => 'データがありません',

	ganttStart: () => '開始',
	ganttEnd: () => '終了',
	ganttProgress: () => '進捗',
	ganttToday: () => '今日',

	boxplotMax: () => '最大',
	boxplotMedian: () => '中央値',
	boxplotMin: () => '最小',
	boxplotOutliers: () => '外れ値',
	boxplotOutlierCount: (count) => `${count}件`,

	histogramFrequency: () => '度数',
	histogramNormal: () => '正規分布',

	paretoValue: () => '値',
	paretoCumulativePct: () => '累積%',

	stackedAreaTotal: () => '合計',

	gaugeNoValue: () => '—',

	lineResetZoomTitle: () => 'ズームをリセット',
	lineReset: () => 'リセット',

	markLabel: (category, value) => `${category}: ${value}`,
	markLabelWithSeries: (category, series, value) => `${category}（${series}）: ${value}`,

	tableToggle: () => '表で見る',
	tableRange: (total, from, to) => `全 ${total} 行のうち ${from}〜${to} 行`,
	tableRangeZoomed: (total, from, to) => `全体の ${total} 行のうち ${from}〜${to} 行`,
	tablePrevPage: () => '前のページ',
	tableNextPage: () => '次のページ',
	tableCategory: () => '区分',
	tableSeries: () => '系列',
	tableValue: () => '値',
	tablePointName: () => '名前',
	tableX: () => 'X',
	tableY: () => 'Y',
	tablePause: () => '更新を止める',
	tablePaused: () => '更新を止めています',
	tableYCategory: () => '縦軸の区分',
	tableXCategory: () => '横軸の区分',
	tableBin: () => '範囲',
	tableGroup: () => '群',
	tableQ3: () => '第3四分位',
	tableQ1: () => '第1四分位'
};
