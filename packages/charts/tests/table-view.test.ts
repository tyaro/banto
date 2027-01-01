// @vitest-environment jsdom
/**
 * The table view (`tableToggle`, #1350): the toggle, what the table says for
 * each chart (the same text as the tooltip), paging and focus.
 */
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { tick } from 'svelte';
import BarChart from '../src/BarChart.svelte';
import LineChart from '../src/LineChart.svelte';
import PieChart from '../src/PieChart.svelte';
import ScatterChart from '../src/ScatterChart.svelte';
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
	a: number | null;
	b: number;
}
const row = (r: unknown) => r as Row;
const rows: Row[] = [
	{ name: 'A', a: 10, b: 1 },
	{ name: 'B', a: 20, b: 2 },
	{ name: 'C', a: 30, b: 3 }
];
const lineProps = {
	data: rows,
	x: (r: unknown) => row(r).name,
	series: [{ id: 'a', label: '系列A', y: (r: unknown) => row(r).a }],
	label: '折れ線',
	tableToggle: true
};
const many = (n: number) =>
	Array.from({ length: n }, (_, i) => ({ name: `r${i}`, a: i, b: i }) as Row);

const toggle = (c: Element) => c.querySelector<HTMLButtonElement>('.table-toggle')!;
async function open(container: Element) {
	await flush();
	await fireEvent.click(toggle(container));
	await flush();
}
const texts = (els: Iterable<Element>) => [...els].map((e) => e.textContent!.trim());
const headers = (c: Element) => texts(c.querySelectorAll('thead th'));
const body = (c: Element) =>
	[...c.querySelectorAll('tbody tr')].map((tr) => texts(tr.querySelectorAll('th, td')));
const range = (c: Element) => c.querySelector('.table-range')!.textContent!.trim();
const pageButtons = (c: Element) => [...c.querySelectorAll<HTMLButtonElement>('.page-button')];
/** Tooltip values at a data index of a LineChart (hover the capture rect). */
async function tooltipValues(container: Element, clientX: number) {
	await fireEvent.pointerMove(container.querySelector('rect[fill="transparent"]')!, { clientX });
	return texts(container.querySelectorAll('.tt-value'));
}

describe('the toggle', () => {
	it('adds nothing without tableToggle', async () => {
		const { container } = render(LineChart, { ...lineProps, tableToggle: false });
		await flush();
		expect(container.querySelector('button')).toBeNull();
		expect(container.querySelector('table')).toBeNull();
		expect(container.querySelector('.banto-linechart')!.children).toHaveLength(1);
	});

	it('sits outside the image, keeps the focus and its element, and swaps back', async () => {
		const onTableOpenChange = vi.fn();
		const { container } = render(LineChart, { ...lineProps, onTableOpenChange });
		await flush();
		const button = toggle(container);
		expect(button.textContent!.trim()).toBe('表で見る');
		expect(button.closest('[role="img"], [role="group"]')).toBeNull();
		expect(button.getAttribute('aria-pressed')).toBe('false');
		expect(button.querySelector('svg')).toBeNull();
		expect(container.querySelector('table')).toBeNull();

		button.focus();
		await open(container);
		expect(toggle(container)).toBe(button);
		expect(document.activeElement).toBe(button);
		expect(button.getAttribute('aria-pressed')).toBe('true');
		expect(container.querySelector('[role="img"]')).toBeNull();
		expect(container.querySelector('svg')).toBeNull();
		expect(onTableOpenChange.mock.calls).toEqual([[true]]);

		const region = container.querySelector('[role="region"]')!;
		expect(region.getAttribute('tabindex')).toBe('0');
		const caption = container.querySelector('caption')!;
		expect(region.getAttribute('aria-labelledby')).toBe(caption.id);
		expect(caption.textContent).toBe('折れ線');
		expect(container.querySelector('[aria-live]')).toBeNull();
		expect(container.querySelectorAll('thead th[scope="col"]')).toHaveLength(2);
		expect(container.querySelectorAll('tbody th[scope="row"]')).toHaveLength(3);

		await fireEvent.click(button);
		await flush();
		expect(container.querySelector('table')).toBeNull();
		expect(container.querySelector('[role="img"] svg')).not.toBeNull();
		expect(onTableOpenChange.mock.calls).toEqual([[true], [false]]);
	});

	it('returns to the chart, reporting once, when tableToggle is withdrawn', async () => {
		const onTableOpenChange = vi.fn();
		const { container, rerender } = render(LineChart, { ...lineProps, onTableOpenChange });
		await open(container);
		onTableOpenChange.mockClear();
		await rerender({ tableToggle: false });
		await flush();
		expect(container.querySelector('table')).toBeNull();
		expect(toggle(container)).toBeNull();
		expect(container.querySelector('[role="img"]')).not.toBeNull();
		expect(onTableOpenChange.mock.calls).toEqual([[false]]);
		await rerender({ tableToggle: true });
		expect(container.querySelector('table')).toBeNull();
	});

	it('keeps the button, and its focus, while the data is empty', async () => {
		const { container, rerender } = render(LineChart, lineProps);
		await flush();
		const button = toggle(container);
		button.focus();
		await rerender({ data: [] });
		await flush();
		expect(toggle(container)).toBe(button);
		expect(document.activeElement).toBe(button);

		await open(container);
		expect(container.querySelector('table')).toBeNull();
		const region = container.querySelector('[role="region"]')!;
		expect(region.textContent!.trim()).toBe('データがありません');
		expect(region.getAttribute('aria-label')).toBe('折れ線');

		button.click();
		await flush();
		expect(document.activeElement).toBe(button);
		expect(container.querySelector('[role="img"]')).not.toBeNull();
	});

	it('follows a swapped message bundle', async () => {
		const { container, rerender } = render(LineChart, lineProps);
		await open(container);
		await rerender({
			messages: {
				tableToggle: () => 'View as table',
				tableCategory: () => 'Category',
				tableRange: (total: number, from: number, to: number) => `${from}-${to}/${total}`
			}
		});
		expect(toggle(container).textContent!.trim()).toBe('View as table');
		expect(headers(container)[0]).toBe('Category');
		expect(range(container)).toBe('1-3/3');
	});
});

describe('LineChart', () => {
	const series = [
		{ id: 'l', label: '左', y: (r: unknown) => row(r).a },
		{ id: 'r', label: '右', y: (r: unknown) => row(r).b, axis: 'right' as const }
	];

	it('says what the tooltip says (right axis formatter)', async () => {
		const { container } = render(LineChart, {
			...lineProps,
			series,
			formatY: (n: number) => `${n}個`,
			formatYRight: (n: number) => `${n}%`,
			formatX: (v: unknown) => `品目${v}`
		});
		await flush();
		const tip = await tooltipValues(container, 100_000);
		expect(tip).toEqual(['30個', '3%']);
		await open(container);
		expect(headers(container)).toEqual(['区分', '左', '右']);
		expect(body(container)[2]).toEqual(['品目C', ...tip]);
	});

	it('passes formatTooltip the series and the data index', async () => {
		const formatTooltip = vi.fn(
			(v: number, s: { id: string; axis: string }, i: number) => `${s.id}:${s.axis}:${i}:${v}`
		);
		const { container } = render(LineChart, { ...lineProps, series, formatTooltip });
		await flush();
		const tip = await tooltipValues(container, 100_000);
		await open(container);
		expect(body(container)[2].slice(1)).toEqual(tip);
		expect(body(container)[1]).toEqual(['B', 'l:left:1:20', 'r:right:1:2']);
	});

	it.each(['join', 'break'] as const)(
		'keeps null, 0 and NaN as gaps=%s draws them',
		async (gaps) => {
			const data = [
				{ name: 'n', a: null, b: 1 },
				{ name: 'z', a: 0, b: 1 },
				{ name: 'x', a: NaN, b: 1 }
			];
			const { container } = render(LineChart, { ...lineProps, data, gaps });
			await flush();
			const tips = [];
			for (const x of [0, 200, 100_000])
				tips.push((await tooltipValues(container, x))[0] ?? undefined);
			await open(container);
			expect(body(container).map((r) => r[1])).toEqual(tips);
			expect(tips[1]).toBe('0');
			expect(tips[2]).toBe('-');
		}
	);

	it('opens on the last page, follows it, and formats only the shown rows', async () => {
		const formatTooltip = vi.fn((v: number) => String(v));
		const { container, rerender } = render(LineChart, {
			...lineProps,
			data: many(1200),
			formatTooltip
		});
		await open(container);
		expect(range(container)).toBe('全 1200 行のうち 1001〜1200 行');
		expect(formatTooltip).toHaveBeenCalledTimes(200);
		await rerender({ data: many(1600) });
		await flush();
		expect(range(container)).toBe('全 1600 行のうち 1501〜1600 行');
	});

	it('keeps the element of a row that stays as data rolls (keys)', async () => {
		const data = many(5);
		const { container, rerender } = render(LineChart, { ...lineProps, data });
		await open(container);
		const before = [...container.querySelectorAll('tbody tr')];
		await rerender({ data: [...data.slice(1), { name: 'r5', a: 5, b: 5 }] });
		await flush();
		const after = [...container.querySelectorAll('tbody tr')];
		expect(after).toHaveLength(5);
		expect(after[0]).toBe(before[1]);
		expect(after[3]).toBe(before[4]);
	});

	it('says the table holds all the data while zoomed', async () => {
		const { container } = render(LineChart, { ...lineProps, data: many(100), zoomable: true });
		await flush();
		await fireEvent.wheel(container.querySelector('rect[fill="transparent"]')!, { deltaY: -100 });
		await open(container);
		expect(range(container)).toBe('全体の 100 行のうち 1〜100 行');
		expect(body(container)).toHaveLength(100);
	});
});

describe('paging buttons', () => {
	const props = { ...lineProps, data: many(600) };

	it('are absent on a single page', async () => {
		const { container } = render(LineChart, lineProps);
		await open(container);
		expect(pageButtons(container)).toHaveLength(0);
	});

	it('use aria-disabled at the ends and do nothing there', async () => {
		const { container } = render(LineChart, props);
		await open(container);
		const [prev, next] = pageButtons(container);
		expect(next.getAttribute('aria-disabled')).toBe('true');
		expect(next.disabled).toBe(false);
		await fireEvent.click(next);
		expect(range(container)).toBe('全 600 行のうち 501〜600 行');
		prev.focus();
		await fireEvent.click(prev);
		expect(range(container)).toBe('全 600 行のうち 1〜500 行');
		expect(document.activeElement).toBe(prev);
		expect(prev.getAttribute('aria-disabled')).toBe('true');
		await fireEvent.click(prev);
		expect(range(container)).toBe('全 600 行のうち 1〜500 行');
	});

	it('announce the rows turned to, once, and never a data update', async () => {
		vi.useFakeTimers();
		try {
			const { container, rerender } = render(LineChart, props);
			toggle(container).click();
			await tick();
			const status = container.querySelector('[role="status"]')!;
			expect(status.textContent).toBe('');
			pageButtons(container)[0].click();
			await tick();
			expect(status.textContent).toBe('全 600 行のうち 1〜500 行');
			await vi.advanceTimersByTimeAsync(1000);
			expect(status.textContent).toBe('');
			await rerender({ data: many(700) });
			expect(range(container)).toContain('全 700 行のうち 1〜500 行');
			expect(status.textContent).toBe('');
		} finally {
			vi.useRealTimers();
		}
	});

	it('stay on the page number when not on the last page', async () => {
		const { container, rerender } = render(LineChart, { ...lineProps, data: many(1200) });
		await open(container);
		await fireEvent.click(pageButtons(container)[0]);
		await rerender({ data: many(2000) });
		await flush();
		expect(range(container)).toBe('全 2000 行のうち 501〜1000 行');
	});

	it.each([
		['one page', many(10)],
		['empty', [] as Row[]]
	])('hand a held focus to the region when the data shrinks to %s', async (_, data) => {
		const { container, rerender } = render(LineChart, props);
		await open(container);
		pageButtons(container)[0].focus();
		await rerender({ data });
		await flush();
		expect(pageButtons(container)).toHaveLength(0);
		expect(document.activeElement).toBe(container.querySelector('[role="region"]'));
	});
});

describe('BarChart', () => {
	const long = 'とても長い区分の名前'.repeat(5);

	it('shows full names and the own value of a stacked segment, as the tooltip', async () => {
		const { container } = render(BarChart, {
			data: [
				{ name: long, a: 10, b: 5 },
				{ name: 'B', a: undefined, b: 2 }
			],
			category: (r: unknown) => row(r).name,
			series: [
				{ id: 'a', label: 'A', value: (r: unknown) => row(r).a },
				{ id: 'b', label: 'B', value: (r: unknown) => row(r).b }
			],
			stacked: true,
			horizontal: true,
			formatValue: (n: number) => `${n}個`,
			label: '棒',
			tableToggle: true
		});
		await flush();
		await fireEvent.pointerEnter(container.querySelectorAll('path.bar')[1]);
		const tip = texts(container.querySelectorAll('.tt-value'));
		expect(tip).toEqual(['5個']);
		await open(container);
		expect(body(container)).toEqual([
			[long, '10個', tip[0]],
			['B', '-', '2個']
		]);
	});

	it('opens on the first page', async () => {
		const { container } = render(BarChart, {
			data: many(600),
			category: (r: unknown) => row(r).name,
			series: [{ id: 'a', label: 'A', value: (r: unknown) => row(r).a }],
			label: '棒',
			tableToggle: true
		});
		await open(container);
		expect(range(container)).toBe('全 600 行のうち 1〜500 行');
	});
});

describe('PieChart', () => {
	it('lists every category with the tooltip text; no slice for a missing value', async () => {
		const { container } = render(PieChart, {
			data: [
				{ name: 'A', a: 1500 },
				{ name: 'B', a: 0 },
				{ name: 'C', a: undefined },
				{ name: 'D', a: -1 }
			],
			category: (r: unknown) => row(r).name,
			value: (r: unknown) => row(r).a,
			locale: 'en-US',
			label: '円',
			tableToggle: true
		});
		await flush();
		await fireEvent.pointerEnter(container.querySelector('path.slice')!);
		const tip = texts(container.querySelectorAll('.tt-value'));
		await open(container);
		expect(headers(container)).toEqual(['区分', '値']);
		expect(body(container)).toEqual([
			['A', tip[0]],
			['B', '0'],
			['C', '-'],
			['D', '-']
		]);
		expect(tip[0]).toBe('1,500');
	});

	it('still lists the values when none of them draws a slice', async () => {
		const data = (a: unknown, b: unknown) => [
			{ name: 'A', a },
			{ name: 'B', a: b }
		];
		const { container, rerender } = render(PieChart, {
			data: data(5, 0),
			category: (r: unknown) => row(r).name,
			value: (r: unknown) => row(r).a,
			label: '円',
			tableToggle: true
		});
		await open(container);
		await rerender({ data: data(0, 0) });
		expect(body(container)).toEqual([
			['A', '0'],
			['B', '0']
		]);
		await rerender({ data: data(0, undefined) });
		expect(body(container)).toEqual([
			['A', '0'],
			['B', '-']
		]);
		await rerender({ data: [] });
		expect(container.querySelector('table')).toBeNull();
		expect(container.querySelector('[role="region"]')!.textContent!.trim()).toBe(
			'データがありません'
		);
	});
});

describe('ScatterChart', () => {
	const props = {
		data: [
			{ name: 'p1', a: 1, b: 2 },
			{ name: 'bad', a: NaN, b: 3 },
			{ name: 'p2', a: 1, b: 4 }
		],
		x: (r: unknown) => row(r).a,
		y: (r: unknown) => row(r).b,
		formatX: (v: unknown) => `x${v}`,
		formatY: (v: unknown) => `y${v}`,
		label: '散布',
		tableToggle: true
	};

	it('lists the drawn points only, as the tooltip says them', async () => {
		const { container } = render(ScatterChart, {
			...props,
			pointLabel: (r: unknown) => row(r).name
		});
		await flush();
		await fireEvent.pointerEnter(container.querySelector('circle.point')!);
		const tip = texts(container.querySelectorAll('.tt-value'));
		await open(container);
		expect(headers(container)).toEqual(['名前', 'X', 'Y']);
		expect(body(container)).toEqual([
			['p1', ...tip],
			['p2', 'x1', 'y4']
		]);
	});

	it('starts with X as the row header without pointLabel', async () => {
		const { container } = render(ScatterChart, props);
		await open(container);
		expect(headers(container)).toEqual(['X', 'Y']);
		expect(texts(container.querySelectorAll('tbody th[scope="row"]'))).toEqual(['x1', 'x1']);
	});
});
