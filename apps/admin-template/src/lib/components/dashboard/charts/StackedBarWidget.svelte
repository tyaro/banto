<script lang="ts">
	/** Dashboard widget `stackedBar`: the top categories' stock stacked by price band (dashboardWidgets.ts, #716 W1). */
	import { BarChart } from '@banto/charts';
	import { stockByCategoryPriceBand } from '#lib/banto/dashboard.js';
	import * as m from '#lib/paraglide/messages.js';
	import { settings } from '#lib/settings.svelte.js';
	import { chartMessages } from '#lib/banto/chartMessages.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import type { DashboardWidgetProps } from '#lib/banto/dashboardWidgets.js';
	import ChartFit from './ChartFit.svelte';

	let { data, height }: DashboardWidgetProps = $props();

	const categoryPriceBand = $derived(stockByCategoryPriceBand(data.rows));
</script>

<!-- Horizontal (#1348): under vertical bars a narrow chart dropped most category names, and
     shortening them left names that could not be read. -->
<ChartFit {height}>
	{#snippet children(chartHeight)}
		<BarChart
			messages={chartMessages()}
			tableToggle={!settings.kiosk}
			data={categoryPriceBand}
			category={(row) => row.category}
			series={[
				{ id: 'low', label: m['dashboard.priceBandLow'](), value: (row) => row.low },
				{ id: 'mid', label: m['dashboard.priceBandMid'](), value: (row) => row.mid },
				{ id: 'high', label: m['dashboard.priceBandHigh'](), value: (row) => row.high }
			]}
			stacked
			horizontal
			label={m['dashboard.stackedBarAria']()}
			height={chartHeight}
			formatValue={(n) => formatCount(n)}
		/>
	{/snippet}
</ChartFit>
