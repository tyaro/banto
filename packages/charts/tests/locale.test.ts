// @vitest-environment jsdom
/**
 * `locale` sets the grouping of every chart's DEFAULT formats. Omitted keeps
 * the device's locale; a caller's formatter wins. `de-DE` groups with "." so
 * the difference shows whatever the machine's locale is.
 */
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import BarChart from '../src/BarChart.svelte';
import BoxPlot from '../src/BoxPlot.svelte';
import ComboChart from '../src/ComboChart.svelte';
import GanttChart from '../src/GanttChart.svelte';
import Gauge from '../src/Gauge.svelte';
import Heatmap from '../src/Heatmap.svelte';
import Histogram from '../src/Histogram.svelte';
import LineChart from '../src/LineChart.svelte';
import ParetoChart from '../src/ParetoChart.svelte';
import PieChart from '../src/PieChart.svelte';
import RadarChart from '../src/RadarChart.svelte';
import StackedAreaChart from '../src/StackedAreaChart.svelte';
import { installChartDom, type ChartDomHandle } from '../src/testing';

let dom: ChartDomHandle;
beforeAll(() => {
	dom = installChartDom({ width: 800 });
});
afterAll(() => dom.restore());
afterEach(cleanup);

const flush = () => new Promise((r) => setTimeout(r, 0));

interface Row {
	name: string;
	v: number;
}
const rows: Row[] = [
	{ name: 'a', v: 1500 },
	{ name: 'b', v: 3000 }
];
const name = (r: Row) => r.name;
const v = (r: Row) => r.v;
const series = [{ id: 's', label: 's', value: v, y: v }];
const custom = () => 'custom';

/** Everything a chart says: drawn text, tooltip text and the marks' accessible names. */
async function shownText(chart: unknown, props: Record<string, unknown>): Promise<string> {
	const { container } = render(chart as Component<Record<string, unknown>>, props);
	await flush();
	for (const hit of container.querySelectorAll('.hit, .vertex-hit, circle')) {
		await fireEvent.pointerEnter(hit);
		if (container.querySelector('.banto-chart-tooltip, [role="tooltip"]')) break;
	}
	await flush();
	const names = Array.from(container.querySelectorAll('[aria-label]'), (e) =>
		e.getAttribute('aria-label')
	);
	return `${container.textContent} ${names.join(' ')}`;
}

const cases: [string, unknown, Record<string, unknown>, string][] = [
	['BarChart', BarChart, { data: rows, category: name, series }, 'formatValue'],
	['BoxPlot', BoxPlot, { groups: [{ label: 'g', values: [1000, 2000, 3000] }] }, 'formatValue'],
	['ComboChart', ComboChart, { data: rows, x: name, bars: series, lines: [] }, 'formatY'],
	['Gauge', Gauge, { value: 1500, min: 0, max: 3000 }, 'formatValue'],
	['Heatmap', Heatmap, { data: rows, x: name, y: () => 'y', value: v }, 'formatValue'],
	['Histogram', Histogram, { values: [1000, 1500, 2000, 3000] }, 'formatValue'],
	['LineChart', LineChart, { data: rows, x: name, series }, 'formatY'],
	['ParetoChart', ParetoChart, { items: [{ label: 'a', value: 3000 }] }, 'formatValue'],
	[
		'PieChart',
		PieChart,
		{ data: rows, category: name, value: v, onMarkActivate: () => {} },
		'formatValue'
	],
	[
		'RadarChart',
		RadarChart,
		{ data: [...rows, { name: 'c', v: 2000 }], axisKey: name, series },
		'formatValue'
	],
	['StackedAreaChart', StackedAreaChart, { data: rows, x: name, series }, 'formatY']
];

/** A four-digit number as this machine writes it, and as de-DE writes it. */
const GERMAN = /[1-3]\.\d{3}/;
const DEVICE = new RegExp(
	[1000, 1500, 2000, 2500, 3000].map((n) => n.toLocaleString().replace('.', '\\.')).join('|')
);

describe.each(cases)('%s: default number format', (_title, chart, data, formatterProp) => {
	const props = { label: 'l', ...data };

	it('follows `locale`', async () => {
		expect(await shownText(chart, { ...props, locale: 'de-DE' })).toMatch(GERMAN);
	});

	it("keeps the device's locale without `locale`", async () => {
		expect(await shownText(chart, props)).toMatch(DEVICE);
	});

	it('is replaced by the caller’s formatter', async () => {
		const text = await shownText(chart, {
			...props,
			locale: 'de-DE',
			[formatterProp]: custom
		});
		expect(text).toContain('custom');
		expect(text).not.toMatch(GERMAN);
	});
});

describe('Histogram: counts', () => {
	it('follow `locale` even with a formatter for the bin edges', async () => {
		const text = await shownText(Histogram, {
			label: 'h',
			values: Array.from({ length: 1500 }, () => 5),
			locale: 'de-DE',
			formatValue: custom
		});
		expect(text).toMatch(GERMAN);
	});
});

describe('GanttChart: default date format', () => {
	const props = {
		label: 'g',
		tasks: [{ id: 't', label: 'task', start: '2026-01-05', end: '2026-01-25' }]
	};
	const german = /\d{1,2}\.\d{1,2}\.2026/;

	it('follows `locale`', async () => {
		expect(await shownText(GanttChart, { ...props, locale: 'de-DE' })).toMatch(german);
	});

	it("keeps the device's locale without `locale`", async () => {
		// The first axis tick is the domain's start.
		const day = new Date(Date.parse('2026-01-05')).toLocaleDateString();
		expect(await shownText(GanttChart, props)).toContain(day);
	});

	it('is replaced by `formatDate`', async () => {
		const text = await shownText(GanttChart, { ...props, locale: 'de-DE', formatDate: custom });
		expect(text).toContain('custom');
		expect(text).not.toMatch(german);
	});
});
