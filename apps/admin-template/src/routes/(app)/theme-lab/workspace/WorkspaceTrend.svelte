<script lang="ts">
	/**
	 * The trend of the workspace background demo (Issue #1000): a line chart of generic, fixed
	 * values (no feed, no timer, no real equipment), to see that a trend is read the same with and
	 * without a picture behind the windows. Its own file so `pnpm scaffold` can drop it together
	 * with `@banto/charts` and keep the rest of the demo (scripts/scaffold.mjs `removeCharts`).
	 */
	import { LineChart } from '@banto/charts';
	import * as m from '#lib/paraglide/messages.js';
	import { chartMessages } from '#lib/banto/chartMessages.js';

	// Fixed values: two smooth curves, the same on every load.
	const points = Array.from({ length: 24 }, (_, i) => ({
		t: i,
		a: Math.round((50 + 18 * Math.sin(i / 3.2)) * 10) / 10,
		b: Math.round((42 + 9 * Math.cos(i / 4.5)) * 10) / 10
	}));
</script>

<div class="trend" data-testid="workspace-bg-trend">
	<LineChart
		messages={chartMessages()}
		data={points}
		x={(row) => row.t}
		series={[
			{ id: 'a', label: m['themeLab.workspace.trend.seriesA'](), y: (row) => row.a },
			{ id: 'b', label: m['themeLab.workspace.trend.seriesB'](), y: (row) => row.b }
		]}
		label={m['themeLab.workspace.trend.aria']()}
		height={140}
		formatY={(n) => n.toFixed(0)}
	/>
</div>

<style>
	.trend {
		align-self: stretch;
		min-width: 0;
	}
</style>
