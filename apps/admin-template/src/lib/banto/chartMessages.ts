/**
 * `@banto/charts` `messages` prop from Paraglide (conventions §13, the same
 * layer as `gridMessages()` etc. in i18n.ts). A file of its own so
 * `pnpm scaffold` removes the optional asset by deleting it.
 *
 * Every item is mapped (`Required`): an item left out would show the package's
 * Japanese default under the English locale.
 */
import type { ChartMessages } from '@banto/charts';
import * as m from '#lib/paraglide/messages.js';

export function chartMessages(): Required<ChartMessages> {
	return {
		emptyState: () => m['charts.empty'](),
		ganttStart: () => m['charts.ganttStart'](),
		ganttEnd: () => m['charts.ganttEnd'](),
		ganttProgress: () => m['charts.ganttProgress'](),
		ganttToday: () => m['charts.ganttToday'](),
		boxplotMax: () => m['charts.boxplotMax'](),
		boxplotMedian: () => m['charts.boxplotMedian'](),
		boxplotMin: () => m['charts.boxplotMin'](),
		boxplotOutliers: () => m['charts.boxplotOutliers'](),
		boxplotOutlierCount: (count) => m['charts.boxplotOutlierCount']({ count }),
		histogramFrequency: () => m['charts.histogramFrequency'](),
		histogramNormal: () => m['charts.histogramNormal'](),
		paretoValue: () => m['charts.paretoValue'](),
		paretoCumulativePct: () => m['charts.paretoCumulative'](),
		stackedAreaTotal: () => m['charts.stackedAreaTotal'](),
		gaugeNoValue: () => '—',
		lineResetZoomTitle: () => m['charts.resetZoom'](),
		lineReset: () => m['charts.reset'](),
		markLabel: (category, value) => m['charts.markLabel']({ category, value }),
		markLabelWithSeries: (category, series, value) =>
			m['charts.markLabelWithSeries']({ category, series, value }),
		tableToggle: () => m['charts.tableToggle'](),
		tableRange: (total, from, to) => m['charts.tableRange']({ total, from, to }),
		tableRangeZoomed: (total, from, to) => m['charts.tableRangeZoomed']({ total, from, to }),
		tablePrevPage: () => m['charts.tablePrevPage'](),
		tableNextPage: () => m['charts.tableNextPage'](),
		tableCategory: () => m['charts.tableCategory'](),
		tableSeries: () => m['charts.tableSeries'](),
		tableValue: () => m['charts.tableValue'](),
		tablePointName: () => m['charts.tablePointName'](),
		tableX: () => 'X',
		tableY: () => 'Y',
		tablePause: () => m['charts.tablePause'](),
		tablePaused: () => m['charts.tablePaused'](),
		tableYCategory: () => m['charts.tableYCategory'](),
		tableXCategory: () => m['charts.tableXCategory'](),
		tableBin: () => m['charts.tableBin'](),
		tableGroup: () => m['charts.tableGroup'](),
		tableQ3: () => m['charts.tableQ3'](),
		tableQ1: () => m['charts.tableQ1']()
	};
}
