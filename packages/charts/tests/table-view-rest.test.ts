// @vitest-environment jsdom
/**
 * The table view of the other eight charts (#1350): the same text as the
 * tooltip, and stopping the updates of an open table.
 */
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import BarChart from '../src/BarChart.svelte';
import BoxPlot from '../src/BoxPlot.svelte';
import ComboChart from '../src/ComboChart.svelte';
import GanttChart from '../src/GanttChart.svelte';
import Heatmap from '../src/Heatmap.svelte';
import Histogram from '../src/Histogram.svelte';
import LineChart from '../src/LineChart.svelte';
import ParetoChart from '../src/ParetoChart.svelte';
import PieChart from '../src/PieChart.svelte';
import RadarChart from '../src/RadarChart.svelte';
import ScatterChart from '../src/ScatterChart.svelte';
import StackedAreaChart from '../src/StackedAreaChart.svelte';
import { installChartDom, type ChartDomHandle } from '../src/testing';

let dom: ChartDomHandle;
beforeAll(() => {
	dom = installChartDom();
});
afterAll(() => dom.restore());
afterEach(cleanup);

const flush = () => new Promise((r) => setTimeout(r, 0));

interface Row {
	name: string;
	a: number | undefined;
	b: number;
}
const row = (r: unknown) => r as Row;
const name = (r: unknown) => row(r).name;
const a = (r: unknown) => row(r).a;
const b = (r: unknown) => row(r).b;
const many = (n: number, from = 0) =>
	Array.from({ length: n }, (_, i) => ({ name: `r${i + from}`, a: i + from, b: 1 }) as Row);
const long = 'とても長い区分の名前'.repeat(5);
const rows: Row[] = [
	{ name: long, a: 10, b: 1 },
	// undefined is missing; `null` would be read (and drawn) as 0.
	{ name: 'B', a: undefined, b: -2 }
];

const toggle = (c: Element) => c.querySelector<HTMLButtonElement>('.table-toggle')!;
const pause = (c: Element) => c.querySelector<HTMLButtonElement>('.pause-button');
async function open(container: Element) {
	await flush();
	await fireEvent.click(toggle(container));
	await flush();
}
const texts = (els: Iterable<Element>) => [...els].map((e) => e.textContent!.trim());
const headers = (c: Element) => texts(c.querySelectorAll('thead th'));
const body = (c: Element) =>
	[...c.querySelectorAll('tbody tr')].map((tr) => texts(tr.querySelectorAll('th, td')));
const range = (c: Element) =>
	c.querySelector('.table-range')!.textContent!.replace(/\s+/g, ' ').trim();
const pageButtons = (c: Element) => [...c.querySelectorAll<HTMLButtonElement>('.page-button')];
const tipValues = (c: Element) => texts(c.querySelectorAll('.tt-value'));
const tipTitle = (c: Element) => c.querySelector('.tt-title')?.textContent!.trim();
const capture = (c: Element) => c.querySelector('rect[fill="transparent"]')!;
/** The chart draws its marks once measured. */
async function hover(c: Element, selector: string, index = 0) {
	await flush();
	await fireEvent.pointerEnter(c.querySelectorAll(selector)[index]);
}

const comboProps = {
	data: rows,
	x: name,
	bars: [{ id: 'p', label: '棒', value: a }],
	lines: [{ id: 'q', label: '線', y: b }],
	formatY: (n: number) => `${n}個`,
	label: '複合',
	tableToggle: true
};

describe('ComboChart', () => {
	it('lists bars then lines with the tooltip text', async () => {
		const { container } = render(ComboChart, comboProps);
		await flush();
		await fireEvent.pointerMove(capture(container), { clientX: 0 });
		const tip = tipValues(container);
		expect(tip).toEqual(['10個', '1個']);
		await open(container);
		expect(headers(container)).toEqual(['区分', '棒', '線']);
		expect(body(container)).toEqual([
			[long, ...tip],
			['B', '-', '-2個']
		]);
	});

	it('counts bars and lines towards the long form, and opens at the end', async () => {
		const bars = Array.from({ length: 20 }, (_, i) => ({ id: `${i}`, label: `棒${i}`, value: a }));
		const { container } = render(ComboChart, {
			...comboProps,
			data: many(30),
			bars,
			lines: [{ id: 'l', label: '線', y: b }]
		});
		await open(container);
		expect(headers(container)).toEqual(['区分', '系列', '値']);
		expect(range(container)).toBe('全 630 行のうち 501〜630 行');
	});
});

describe('StackedAreaChart', () => {
	const series = (n: number) =>
		Array.from({ length: n }, (_, i) => ({ id: `${i}`, label: `系${i}`, y: i === 0 ? a : b }));
	const props = (n: number) => ({
		data: rows,
		x: name,
		series: series(n),
		formatY: (v: number) => `${v}t`,
		label: '面',
		tableToggle: true
	});

	it('adds the total of the tooltip as a column', async () => {
		const { container } = render(StackedAreaChart, props(2));
		await flush();
		await fireEvent.pointerMove(capture(container), { clientX: 0 });
		const tip = tipValues(container);
		expect(tip).toEqual(['10t', '1t', '11t']);
		await open(container);
		expect(headers(container)).toEqual(['区分', '系0', '系1', '合計']);
		expect(body(container)[0]).toEqual([long, ...tip]);
		expect(body(container)[1][1]).toBe('-');
	});

	it('does not count the total towards the 20 series', async () => {
		const { container } = render(StackedAreaChart, props(20));
		await open(container);
		expect(headers(container)).toHaveLength(22);
		expect(body(container)).toHaveLength(2);
	});

	it('ends each x with a total row in the long form (21 series)', async () => {
		const { container } = render(StackedAreaChart, props(21));
		await open(container);
		expect(headers(container)).toEqual(['区分', '系列', '値']);
		expect(body(container)).toHaveLength(44);
		expect(body(container)[21]).toEqual([long, '合計', '30t']);
		expect(body(container)[22]).toEqual(['B', '系0', '-']);
	});

	it('totals values of mixed signs, in the tooltip and the table', async () => {
		const { container } = render(StackedAreaChart, {
			data: [
				{ k: 'A', p: 3, n: -2 },
				{ k: 'B', p: undefined, n: -2 }
			],
			x: (r: unknown) => (r as { k: string }).k,
			series: [
				{ id: 'p', label: 'p', y: (r: unknown) => (r as { p?: number }).p },
				{ id: 'n', label: 'n', y: (r: unknown) => (r as { n: number }).n }
			],
			formatY: (n: number) => String(n),
			label: '面',
			tableToggle: true
		});
		await flush();
		await fireEvent.pointerMove(capture(container), { clientX: 0 });
		const tip = tipValues(container);
		expect(tip).toEqual(['3', '-2', '1']);
		await open(container);
		expect(body(container)).toEqual([
			['A', ...tip],
			['B', '-', '-2', '-2']
		]);
	});
});

describe('RadarChart', () => {
	it('lists the axes with the tooltip text', async () => {
		const { container } = render(RadarChart, {
			data: rows,
			axis: name,
			series: [
				{ id: 'a', label: 'A', value: a },
				{ id: 'b', label: 'B', value: b }
			],
			formatValue: (n: number) => `${n}点`,
			label: 'レーダー',
			tableToggle: true
		});
		await hover(container, 'circle.vertex');
		const tip = tipValues(container);
		const title = tipTitle(container);
		await open(container);
		expect(headers(container)).toEqual(['区分', 'A', 'B']);
		expect(body(container)).toEqual([
			[title, ...tip],
			['B', '-', '-2点']
		]);
		expect(title).toBe(long);
	});
});

describe('Heatmap', () => {
	const cell = (y: string, x: string, v: number | undefined) => ({ y, x, v });
	const props = {
		data: [
			cell(long, 'x1', 1),
			cell(long, 'x2', undefined),
			cell('y2', 'x1', 0),
			cell('y2', 'x2', 3)
		],
		x: (r: unknown) => (r as { x: string }).x,
		y: (r: unknown) => (r as { y: string }).y,
		value: (r: unknown) => (r as { v: number | undefined }).v,
		formatValue: (n: number) => `${n}回`,
		label: 'ヒート',
		tableToggle: true
	};

	it('lists the drawn cells, keyed by both categories', async () => {
		const { container, rerender } = render(Heatmap, props);
		await hover(container, 'rect.cell');
		const tip = tipValues(container);
		await open(container);
		expect(headers(container)).toEqual(['縦軸の区分', '横軸の区分', '値']);
		expect(body(container)).toEqual([
			[long, 'x1', tip[0]],
			['y2', 'x1', '0回'],
			['y2', 'x2', '3回']
		]);
		const before = [...container.querySelectorAll('tbody tr')];
		await rerender({ data: props.data.slice(2) });
		await flush();
		const after = [...container.querySelectorAll('tbody tr')];
		expect(after).toEqual([before[1], before[2]]);
	});
});

describe('Histogram', () => {
	it('lists each bin as the tooltip says it, without the normal curve', async () => {
		const { container } = render(Histogram, {
			values: [1, 2, 2, 9, NaN],
			binCount: 4,
			normalCurve: true,
			formatValue: (n: number) => `${n}mm`,
			label: '度数',
			tableToggle: true
		});
		await hover(container, 'path.bar');
		const title = tipTitle(container);
		const tip = tipValues(container);
		await open(container);
		expect(headers(container)).toEqual(['範囲', '度数']);
		expect(body(container)[0]).toEqual([title, ...tip]);
		expect(body(container).reduce((sum, r) => sum + Number(r[1]), 0)).toBe(4);
	});
});

describe('ParetoChart', () => {
	it('lists the sorted items with the tooltip text', async () => {
		const { container } = render(ParetoChart, {
			items: [
				{ label: 'small', value: 1 },
				{ label: long, value: 3 }
			],
			formatValue: (n: number) => `${n}件`,
			label: 'パレート',
			tableToggle: true
		});
		await hover(container, 'path.bar');
		const tip = tipValues(container);
		await open(container);
		expect(headers(container)).toEqual(['区分', '値', '累積%']);
		expect(body(container)).toEqual([
			[long, ...tip],
			['small', '1件', '100%']
		]);
	});
});

describe('BoxPlot', () => {
	const props = {
		groups: [
			{ label: long, values: [1, 2, 3, 4, 100] },
			{ label: 'none', values: [NaN] }
		],
		formatValue: (n: number) => `${n}g`,
		label: '箱',
		tableToggle: true
	};

	it('lists the five numbers and outliers as the tooltip says them', async () => {
		const { container } = render(BoxPlot, props);
		await hover(container, 'g.box-group');
		const tip = tipValues(container);
		expect(tip).toEqual(['100g', '4g', '3g', '2g', '1g', '1件']);
		await open(container);
		expect(headers(container)).toEqual([
			'群',
			'最大',
			'第3四分位',
			'中央値',
			'第1四分位',
			'最小',
			'外れ値'
		]);
		expect(body(container)).toEqual([
			[long, ...tip],
			['none', '-', '-', '-', '-', '-', '-']
		]);
	});

	it('lists the groups of a chart that draws no box', async () => {
		const { container } = render(BoxPlot, { ...props, groups: [props.groups[1]] });
		await open(container);
		expect(body(container)).toHaveLength(1);
	});
});

describe('GanttChart', () => {
	const day = (d: number) => new Date(2027, 0, d);
	const props = {
		tasks: [
			{ id: '1', label: long, start: day(1), end: day(5), progress: 0.5 },
			{ id: '2', label: 'B', start: day(2), end: day(3) }
		],
		formatDate: (ms: number) => `d${new Date(ms).getDate()}`,
		label: '工程',
		tableToggle: true
	};

	it('says what the tooltip says, "-" without progress', async () => {
		const { container } = render(GanttChart, props);
		await flush();
		await fireEvent.pointerEnter(capture(container));
		const tip = tipValues(container);
		await open(container);
		expect(headers(container)).toEqual(['名前', '開始', '終了', '進捗']);
		expect(body(container)).toEqual([
			[long, ...tip],
			['B', 'd2', 'd3', '-']
		]);
	});

	it('has no progress column when no task has progress', async () => {
		const { container } = render(GanttChart, { ...props, tasks: [props.tasks[1]] });
		await open(container);
		expect(headers(container)).toEqual(['名前', '開始', '終了']);
	});

	it('shows "-" for a date it cannot read, even when nothing is drawn', async () => {
		const { container } = render(GanttChart, {
			...props,
			tasks: [{ id: 'x', label: 'X', start: 'nope', end: 'nope' }]
		});
		await open(container);
		expect(body(container)).toEqual([['X', '-', '-']]);
	});

	it('keeps the height of the moment the updates stopped', async () => {
		const { container, rerender } = render(GanttChart, props);
		await open(container);
		const table = () => container.querySelector<HTMLElement>('.chart-table')!;
		const before = table().style.minHeight;
		await rerender({ tasks: [props.tasks[0]] });
		await fireEvent.click(pause(container)!);
		await rerender({ tasks: [] });
		await flush();
		expect(table().style.minHeight).not.toBe(before);
		expect(body(container)).toHaveLength(1);
		expect(table().style.minHeight).toBe('76px');
	});
});

describe('stopping the updates', () => {
	const lineProps = {
		data: many(3),
		x: name,
		series: [{ id: 'a', label: 'A', y: a }],
		label: '折れ線',
		tableToggle: true
	};

	it('offers the button only once the data changed, and keeps it', async () => {
		const { container, rerender } = render(LineChart, lineProps);
		await open(container);
		expect(pause(container)).toBeNull();
		const data = many(4);
		await rerender({ data });
		await flush();
		const button = pause(container)!;
		expect(button.textContent!.trim()).toBe('更新を止める');
		expect(button.getAttribute('aria-pressed')).toBe('false');
		await rerender({ data: [] });
		await flush();
		expect(pause(container)).toBe(button);
		expect(container.querySelector('[aria-live]')).toBeNull();
	});

	it('resumes on the live data, on the last page if it was there, and reopens running', async () => {
		const { container, rerender } = render(LineChart, { ...lineProps, data: many(600) });
		await open(container);
		await rerender({ data: many(600, 1) });
		const note = () => container.querySelector('.table-paused')?.textContent;
		const button = pause(container)!;
		button.focus();
		await fireEvent.click(button);
		expect(button.getAttribute('aria-pressed')).toBe('true');
		expect(range(container)).toBe('全 600 行のうち 501〜600 行');
		expect(note()).toBe('更新を止めています');
		await rerender({ data: many(1200) });
		expect(range(container)).toBe('全 600 行のうち 501〜600 行');
		expect(note()).toBe('更新を止めています');
		expect(body(container).at(-1)).toEqual(['r600', '600']);
		expect(document.activeElement).toBe(button);
		await fireEvent.click(button);
		await flush();
		expect(range(container)).toBe('全 1200 行のうち 1001〜1200 行');
		expect(note()).toBeUndefined();
		expect(body(container).at(-1)).toEqual(['r1199', '1,199']);
		expect(document.activeElement).toBe(button);

		await fireEvent.click(button);
		await fireEvent.click(toggle(container));
		await open(container);
		expect(pause(container)).toBeNull();
		expect(range(container)).toBe('全 1200 行のうち 1001〜1200 行');
	});

	it('keeps the name of the stopped data, on every page, and says it is stopped', async () => {
		const { container, rerender } = render(LineChart, {
			...lineProps,
			label: '設備A',
			data: many(600)
		});
		await open(container);
		await rerender({ data: many(600, 1) });
		const region = container.querySelector('[role="region"]')!;
		const described = () =>
			document.getElementById(region.getAttribute('aria-describedby') ?? '')?.textContent;
		expect(described()).toBeUndefined();
		await fireEvent.click(pause(container)!);
		expect(described()).toBe('更新を止めています');

		await rerender({ label: '設備B', data: many(600, 1000) });
		expect(container.querySelector('caption')!.textContent).toBe('設備A');
		await fireEvent.click(container.querySelector('.page-button')!);
		expect(container.querySelector('caption')!.textContent).toBe('設備A');
		expect(body(container)[0]).toEqual(['r1', '1']);

		await fireEvent.click(pause(container)!);
		expect(container.querySelector('caption')!.textContent).toBe('設備B');
		expect(body(container)[0]).toEqual(['r1000', '1,000']);
		expect(described()).toBeUndefined();
	});

	it('keeps a stopped table when the data is cleared', async () => {
		const { container, rerender } = render(LineChart, lineProps);
		await open(container);
		await rerender({ data: many(4) });
		await fireEvent.click(pause(container)!);
		await rerender({ data: [] });
		await flush();
		expect(body(container)).toHaveLength(4);
		await fireEvent.click(pause(container)!);
		expect(container.querySelector('table')).toBeNull();
		expect(pause(container)).not.toBeNull();
	});

	// 600 rows; stop on the first page (or move there), then move to a page that
	// was never formatted and read the values of the moment of stopping.
	const format = (n: unknown) => `v${n}`;
	const later = vi.fn((n: unknown) => `w${n}`);
	const cases = [
		{
			chart: 'LineChart',
			component: LineChart,
			props: { x: name, series: [{ id: 'a', label: 'A', y: a }], formatY: format },
			next: { series: [{ id: 'z', label: 'Z', y: b }], formatY: later },
			// opens on the last page
			first: 0,
			last: ['r599', 'v599'],
			start: ['r0', 'v0']
		},
		{
			chart: 'BarChart',
			component: BarChart,
			props: { category: name, series: [{ id: 'a', label: 'A', value: a }], formatValue: format },
			next: { series: [{ id: 'z', label: 'Z', value: b }], formatValue: later },
			first: 1,
			last: ['r599', 'v599'],
			start: ['r0', 'v0']
		},
		{
			chart: 'PieChart',
			component: PieChart,
			props: { category: name, value: a, formatValue: format },
			next: { value: b, formatValue: later },
			first: 1,
			last: ['r599', 'v599'],
			start: ['r0', 'v0']
		},
		{
			chart: 'ScatterChart',
			component: ScatterChart,
			props: { x: a, y: a, pointLabel: name, formatX: format, formatY: format },
			next: { y: b, pointLabel: () => 'renamed', formatX: later, formatY: later },
			first: 1,
			last: ['r599', 'v599', 'v599'],
			start: ['r0', 'v0', 'v0']
		}
	];

	it.each(cases)('$chart: an unread page keeps the stopped values', async (c) => {
		const data = many(600);
		const Chart = c.component as unknown as typeof LineChart;
		const { container, rerender } = render(Chart, {
			data,
			label: c.chart,
			tableToggle: true,
			...c.props
		} as never);
		await open(container);
		await rerender({ data: [...data] });
		await flush();
		await fireEvent.click(pause(container)!);
		for (const row of data) row.a = -1;
		await rerender({ data: [{ name: 'new', a: 7, b: 7 }], ...c.next } as never);
		await flush();
		later.mockClear();
		const [prev, nextPage] = pageButtons(container);
		await fireEvent.click(c.first === 0 ? prev : nextPage);
		await flush();
		if (c.first === 0) expect(body(container)[0]).toEqual(c.start);
		else expect(body(container).at(-1)).toEqual(c.last);
		expect(later).not.toHaveBeenCalled();
		await fireEvent.click(pause(container)!);
		await flush();
		expect(body(container)).toHaveLength(1);
	});

	it('is offered by a chart of the other kind too', async () => {
		const { container, rerender } = render(ComboChart, comboProps);
		await open(container);
		expect(pause(container)).toBeNull();
		await rerender({ data: [] });
		await flush();
		expect(container.querySelector('table')).toBeNull();
		expect(pause(container)).not.toBeNull();
	});
});
