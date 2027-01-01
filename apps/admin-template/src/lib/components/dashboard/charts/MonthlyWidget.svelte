<script lang="ts">
	/** Dashboard widget `monthly`: updates per month, as an area line (dashboardWidgets.ts, #716 W1). */
	import { LineChart } from '@banto/charts';
	import { updatesByMonth } from '#lib/banto/dashboard.js';
	import { completeMonths } from '#lib/banto/dashboardPeriod.js';
	import { formatLocale } from '#lib/banto/displayLanguage.js';
	import * as m from '#lib/paraglide/messages.js';
	import { settings } from '#lib/settings.svelte.js';
	import { chartMessages } from '#lib/banto/chartMessages.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import type { DashboardWidgetProps } from '#lib/banto/dashboardWidgets.js';
	import ChartFit from './ChartFit.svelte';

	let { data, height }: DashboardWidgetProps = $props();

	// An unfinished month would read as a sudden drop: it is left off the line and said below.
	const trend = $derived(completeMonths(updatesByMonth(data.rows), data.range));
	const partialNote = $derived.by(() => {
		if (trend.partial.length === 0) return '';
		const months = new Intl.ListFormat(formatLocale()).format(trend.partial);
		return trend.excluded
			? m['dashboard.monthPartialExcluded']({ months })
			: m['dashboard.monthPartialIncluded']({ months });
	});
</script>

<ChartFit {height}>
	{#snippet children(chartHeight)}
		<LineChart
			messages={chartMessages()}
			tableToggle={!settings.kiosk}
			data={trend.months}
			x={(row) => row.month}
			series={[{ id: 'count', label: m['dashboard.seriesUpdates'](), y: (row) => row.count }]}
			area
			includeY={[0]}
			label={m['dashboard.monthlyAria']()}
			height={chartHeight}
			formatY={(n) => formatCount(n)}
		/>
		<!-- Inside ChartFit: its height is taken from the chart's, so the pane does not overflow. -->
		{#if partialNote}
			<p class="partial-note" data-partial-note>{partialNote}</p>
		{/if}
	{/snippet}
</ChartFit>

<style>
	.partial-note {
		margin: var(--banto-space-1) 0 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-xs);
	}
</style>
