import { describe, expect, it } from 'vitest';
import {
	estimateLabelWidth,
	leftMarginFor,
	leftMarginForTicks,
	rightMarginForTicks,
	rightMarginForLastTick,
	rightMarginForBandLabel,
	fitBandLabels,
	leftMarginForCategoryNames
} from '../src/core/labels';
import { thinCategoryLabels } from '../src/core/ticks-time';
// @ts-expect-error -- Vite ?raw import; this package has no vite/client or node types
import LineChartSrc from '../src/LineChart.svelte?raw';
// @ts-expect-error -- Vite ?raw import; this package has no vite/client or node types
import StackedAreaChartSrc from '../src/StackedAreaChart.svelte?raw';
// @ts-expect-error -- Vite ?raw import; this package has no vite/client or node types
import ComboChartSrc from '../src/ComboChart.svelte?raw';
// @ts-expect-error -- Vite ?raw import; this package has no vite/client or node types
import ScatterChartSrc from '../src/ScatterChart.svelte?raw';
// @ts-expect-error -- Vite ?raw import; this package has no vite/client or node types
import HeatmapSrc from '../src/Heatmap.svelte?raw';
// @ts-expect-error -- Vite ?raw import; this package has no vite/client or node types
import BoxPlotSrc from '../src/BoxPlot.svelte?raw';

describe('estimateLabelWidth', () => {
	it('estimates CJK characters as ~13px each at the 11px tick font', () => {
		// 8 fullwidth kana - the widest real category in the demo data
		// (アップルジュース) must come out around 8 * 13px.
		const width = estimateLabelWidth('アップルジュース', 11);
		expect(width).toBeGreaterThan(96);
		expect(width).toBeLessThan(112);
	});

	it('estimates ASCII narrower than CJK', () => {
		expect(estimateLabelWidth('12345678', 11)).toBeLessThan(
			estimateLabelWidth('アップルジュース', 11)
		);
	});

	it('scales with font size', () => {
		expect(estimateLabelWidth('あ', 22)).toBeCloseTo(estimateLabelWidth('あ', 11) * 2);
	});

	it('returns 0 for empty text', () => {
		expect(estimateLabelWidth('', 11)).toBe(0);
	});
});

describe('leftMarginFor', () => {
	it('fits the longest label plus the gap', () => {
		const margin = leftMarginFor(['緑茶', 'アップルジュース'], { fontSize: 11, gap: 8 });
		expect(margin).toBeGreaterThanOrEqual(
			Math.round(estimateLabelWidth('アップルジュース', 11) + 8)
		);
		expect(margin).toBeLessThanOrEqual(140);
	});

	it('clamps to the minimum for short labels', () => {
		expect(leftMarginFor(['A'], { min: 48 })).toBe(48);
	});

	it('clamps to the maximum for pathological labels', () => {
		expect(leftMarginFor(['あ'.repeat(50)], { max: 140 })).toBe(140);
	});

	it('returns the minimum for an empty label list', () => {
		expect(leftMarginFor([])).toBe(48);
	});
});

describe('rightMarginForLastTick', () => {
	it('reserves half the (middle-anchored) label width plus pad', () => {
		const margin = rightMarginForLastTick('1,000,000', { fontSize: 11, gap: 4 });
		expect(margin).toBeGreaterThanOrEqual(Math.round(estimateLabelWidth('1,000,000', 11) / 2));
	});

	it('never shrinks below the minimum', () => {
		expect(rightMarginForLastTick('1', { min: 16 })).toBe(16);
	});
});

describe('rightMarginForBandLabel (#1047)', () => {
	const opts = { baseRight: 16, left: 48, fontSize: 22 };

	it('keeps the base margin without a measured width or when the label fits in the band', () => {
		expect(rightMarginForBandLabel('2026-11', 6, { ...opts })).toBe(16);
		expect(rightMarginForBandLabel('A', 3, { ...opts, totalWidth: 600 })).toBe(16);
	});

	it('grows so the last label stays inside the svg at a large font on a narrow chart', () => {
		const total = 538;
		const count = 12;
		const right = rightMarginForBandLabel('2026-11', count, { ...opts, totalWidth: total });
		expect(right).toBeGreaterThan(16);
		// Centre of the last band + half the label must not pass the svg edge.
		const step = (total - opts.left - right) / count;
		const centre = total - right - step / 2;
		expect(centre + estimateLabelWidth('2026-11', 22) / 2).toBeLessThanOrEqual(total);
	});

	it('never goes below a larger caller margin and is capped at 40% of the width', () => {
		expect(rightMarginForBandLabel('x', 2, { ...opts, baseRight: 40, totalWidth: 600 })).toBe(40);
		const capped = rightMarginForBandLabel('a very very long category label', 2, {
			...opts,
			totalWidth: 200
		});
		expect(capped).toBeLessThanOrEqual(80);
	});
});

describe('x label thinning on band axes (#1047)', () => {
	it('keeps every label that fits and thins crowded ones so none overlap', () => {
		const centers = Array.from({ length: 12 }, (_, i) => 30 + i * 30);
		const narrow = centers.map(() => 20);
		expect(thinCategoryLabels(centers, narrow)).toHaveLength(12);
		const wide = centers.map(() => 60); // 200% font: labels wider than the step
		const kept = thinCategoryLabels(centers, wide);
		expect(kept.length).toBeLessThan(12);
		expect(kept[0]).toBe(0);
		expect(kept[kept.length - 1]).toBe(11);
		for (let k = 1; k < kept.length; k++) {
			expect(centers[kept[k - 1]] + 30).toBeLessThan(centers[kept[k]] - 30);
		}
	});
});

describe('fitBandLabels (#1047 review)', () => {
	it('keeps the last label, inside the svg, on a 320px chart at 22px with a 12 fullwidth char end label', () => {
		const total = 320;
		const left = 48;
		const count = 12;
		const last = 'あいうえおかきくけこさし';
		const labels = Array.from({ length: count }, (_, i) => (i === count - 1 ? last : `${i + 1}月`));
		const right = rightMarginForBandLabel(last, count, {
			baseRight: 16,
			left,
			totalWidth: total,
			fontSize: 22
		});
		expect(right).toBe(128);
		const step = (total - left - right) / count;
		const centers = labels.map((_, i) => left + step * (i + 0.5));
		const out = fitBandLabels(labels, centers, { fontSize: 22, totalWidth: total });
		const lastOut = out[out.length - 1];
		expect(lastOut.index).toBe(count - 1);
		expect(lastOut.full).toBe(last);
		expect(lastOut.text).not.toBe(last);
		const half = estimateLabelWidth(lastOut.text, 22) / 2;
		expect(centers[count - 1] + half).toBeLessThanOrEqual(total);
		for (const l of out) {
			const w = estimateLabelWidth(l.text, 22) / 2;
			expect(centers[l.index] - w).toBeGreaterThanOrEqual(0);
			expect(centers[l.index] + w).toBeLessThanOrEqual(total);
		}
	});

	it('fits a single label on both sides when the right margin is larger than the left', () => {
		const total = 320;
		const left = 48;
		const label = 'あ'.repeat(20);
		const right = rightMarginForBandLabel(label, 1, {
			baseRight: 16,
			left,
			totalWidth: total,
			fontSize: 22
		});
		expect(right).toBe(128);
		const center = left + (total - left - right) / 2;
		expect(center).toBe(120);
		const out = fitBandLabels([label], [center], { fontSize: 22, totalWidth: total });
		expect(out).toHaveLength(1);
		const half = estimateLabelWidth(out[0].text, 22) / 2;
		expect(center - half).toBeGreaterThanOrEqual(0);
		expect(center + half).toBeLessThanOrEqual(total);
	});

	it('fits two labels when a long last label pushes its centre into the left half', () => {
		const total = 600;
		const left = 48;
		const labels = ['A', 'あ'.repeat(24)];
		const right = rightMarginForBandLabel(labels[1], 2, {
			baseRight: 16,
			left,
			totalWidth: total,
			fontSize: 22
		});
		const step = (total - left - right) / 2;
		const centers = labels.map((_, i) => left + step * (i + 0.5));
		const out = fitBandLabels(labels, centers, { fontSize: 22, totalWidth: total });
		expect(out.length).toBeGreaterThan(0);
		for (const l of out) {
			const w = estimateLabelWidth(l.text, 22) / 2;
			expect(centers[l.index] - w).toBeGreaterThanOrEqual(0);
			expect(centers[l.index] + w).toBeLessThanOrEqual(total);
		}
	});

	it('does not cut labels that fit, and returns nothing for no labels', () => {
		const out = fitBandLabels(['a', 'b', 'c'], [40, 100, 160], { totalWidth: 200 });
		expect(out.map((l) => l.text)).toEqual(['a', 'b', 'c']);
		expect(fitBandLabels([], [], { totalWidth: 200 })).toEqual([]);
	});
});

describe('ComboChart with no data (#1047 review)', () => {
	it('does not call formatX for the last category when there is none', () => {
		expect(ComboChartSrc).toContain('categories.length > 0 ? formatXValue(');
	});
});

describe('Heatmap / ComboChart / BoxPlot use the shared x label handling (#1047)', () => {
	it.each([
		['Heatmap', HeatmapSrc],
		['ComboChart', ComboChartSrc],
		['BoxPlot', BoxPlotSrc]
	])('%s thins labels and reserves the last band label', (_n, src) => {
		expect(src).toContain('fitBandLabels(');
		expect(src).toContain('rightMarginForBandLabel(');
	});
});

describe('leftMarginForTicks', () => {
	it('keeps the base margin when the labels already fit', () => {
		expect(leftMarginForTicks(['0', '50', '100'], 48)).toBe(48);
		expect(leftMarginForTicks(['1,000', '2,000'], 48)).toBe(48);
	});

	it('expands for long labels such as 800,000,000', () => {
		const left = leftMarginForTicks(['0', '400,000,000', '800,000,000'], 48);
		expect(left).toBeGreaterThan(48);
		// the label (estimated) plus the 8px axis gap must fit
		expect(left).toBeGreaterThanOrEqual(estimateLabelWidth('800,000,000') + 8);
	});

	it('accounts for the minus sign of negative numbers', () => {
		const positive = leftMarginForTicks(['100,000,000'], 0);
		const negative = leftMarginForTicks(['-100,000,000'], 0);
		expect(negative).toBeGreaterThan(positive);
	});

	it('measures the formatter output, not the raw number', () => {
		const formatted = [0, 800_000_000].map((n) => (n === 0 ? '0' : `${n / 1e6}M`));
		expect(leftMarginForTicks(formatted, 48)).toBe(48);
		expect(
			leftMarginForTicks(
				[0, 800_000_000].map((n) => n.toLocaleString()),
				48
			)
		).toBeGreaterThan(48);
	});

	it('treats an explicit caller margin as the minimum', () => {
		expect(leftMarginForTicks(['0', '10'], 80)).toBe(80);
		expect(leftMarginForTicks(['800,000,000'], 20)).toBeGreaterThan(20);
	});

	it('returns the base margin for no labels', () => {
		expect(leftMarginForTicks([], 48)).toBe(48);
	});

	// Cap: a pathological label must not squeeze the plot area to zero.
	it('caps a huge label (1e100 via the default formatter) so the plot keeps a width', () => {
		const huge = [0, 1e100].map((n) => n.toLocaleString());
		expect(estimateLabelWidth(huge[1])).toBeGreaterThan(500); // uncapped would be ~900px
		const totalWidth = 380;
		const left = leftMarginForTicks(huge, 48, { totalWidth });
		expect(left).toBeLessThanOrEqual(Math.floor(totalWidth * 0.4));
		expect(left).toBeGreaterThanOrEqual(48);
		const right = 16;
		expect(totalWidth - left - right).toBeGreaterThan(0);
	});

	it('caps at the absolute max when the width is unknown or large', () => {
		const huge = ['1'.repeat(130)];
		expect(leftMarginForTicks(huge, 48)).toBe(140);
		expect(leftMarginForTicks(huge, 48, { totalWidth: 2000 })).toBe(140);
	});

	it('never goes below the base margin, even when the cap would be smaller', () => {
		expect(leftMarginForTicks(['1'.repeat(130)], 80, { totalWidth: 100 })).toBe(80);
		expect(leftMarginForTicks(['0'], 200, { totalWidth: 100 })).toBe(200);
	});

	it('leaves normal cases unchanged by the cap', () => {
		expect(leftMarginForTicks(['0', '50', '100'], 48, { totalWidth: 380 })).toBe(48);
		const labels = ['0', '400,000,000', '800,000,000'];
		expect(leftMarginForTicks(labels, 48, { totalWidth: 380 })).toBe(
			leftMarginForTicks(labels, 48)
		);
	});
});

const SOURCES: Record<string, string> = {
	LineChart: LineChartSrc,
	StackedAreaChart: StackedAreaChartSrc,
	ComboChart: ComboChartSrc,
	ScatterChart: ScatterChartSrc
};

describe('narrow containers (150px) keep a plot area', () => {
	const long = ['1'.repeat(30)];
	const right = 16;

	it('left margin: 30-char labels at width 150 leave innerWidth > 0', () => {
		const left = leftMarginForTicks(long, 48, { totalWidth: 150 });
		expect(left).toBeLessThanOrEqual(Math.floor(150 * 0.45));
		expect(150 - left - right).toBeGreaterThan(0);
		// without the width the absolute cap alone (140px) would collapse the plot
		expect(150 - leftMarginForTicks(long, 48) - right).toBeLessThanOrEqual(0);
	});

	it('right margin: capped by the same policy, never below the base', () => {
		expect(rightMarginForTicks(['0', '100'], 40, { totalWidth: 380 })).toBe(40);
		const r = rightMarginForTicks(long, 16, { totalWidth: 150 });
		expect(r).toBeLessThanOrEqual(67);
		expect(r).toBeGreaterThanOrEqual(16);
		expect(rightMarginForTicks(['1'.repeat(130)], 16)).toBe(140);
		expect(rightMarginForTicks(['1'.repeat(130)], 80, { totalWidth: 100 })).toBe(80);
	});

	it('right margin keeps the previous widest + 12 rule while it fits', () => {
		const labels = ['0.00MPa', '1.20MPa'];
		expect(rightMarginForTicks(labels, 16, { totalWidth: 600 })).toBe(
			Math.max(16, Math.ceil(estimateLabelWidth('1.20MPa') + 12))
		);
	});

	// No component-mount test infra in this package: guard the wiring by source
	// so each chart keeps passing the measured width into the margin policy.
	it.each(['LineChart', 'StackedAreaChart', 'ComboChart', 'ScatterChart'])(
		'%s passes the measured width to the left margin',
		(name) => {
			const src: string = SOURCES[name];
			expect(src).toMatch(/leftMarginForTicks\([\s\S]*?totalWidth: plotWidth/);
			expect(src).toContain('bind:width={plotWidth}');
		}
	);

	it('LineChart passes the measured width to the right margin', () => {
		const src: string = LineChartSrc;
		expect(src).toMatch(/rightMarginForTicks\([\s\S]*?totalWidth: plotWidth/);
	});
});

describe('ScatterChart reserves the last x tick overhang', () => {
	it('uses rightMarginForLastTick on the last x tick label', () => {
		expect(ScatterChartSrc).toContain('rightMarginForLastTick(formatXValue(');
	});

	it('right margin follows the label width and is capped at 40% of a tiny container', () => {
		expect(rightMarginForLastTick('¥250', { fontSize: 16 })).toBeGreaterThan(16);
		expect(rightMarginForLastTick('1'.repeat(60), { fontSize: 16, totalWidth: 100 })).toBe(40);
		expect(rightMarginForLastTick('', { fontSize: 16 })).toBe(16);
	});
});

describe('rightMarginForLastTick at the touch font (16px)', () => {
	it('reserves more than the 16px minimum for a wide last x tick and grows with the font', () => {
		const std = rightMarginForLastTick('2026-11-17', { fontSize: 14 });
		const touch = rightMarginForLastTick('2026-11-17', { fontSize: 16 });
		expect(touch).toBeGreaterThan(16);
		expect(touch).toBeGreaterThan(std);
	});
});

describe('leftMarginForCategoryNames (horizontal bar names)', () => {
	const names = ['オレンジジュース', 'アップルジュース'];

	it('is leftMarginFor up to a 16px label', () => {
		for (const fontSize of [11, 14.86, 16]) {
			for (const totalWidth of [0, 158, 213, 600]) {
				const options = { fontSize, totalWidth };
				expect(leftMarginForCategoryNames(names, options)).toBe(leftMarginFor(names, options));
			}
		}
	});

	it('takes up to 55% of the width for enlarged text', () => {
		expect(leftMarginForCategoryNames(names, { fontSize: 20, totalWidth: 200 })).toBe(95);
		expect(leftMarginForCategoryNames(names, { fontSize: 24, totalWidth: 200 })).toBe(110);
		expect(leftMarginForCategoryNames(names, { fontSize: 30, totalWidth: 200 })).toBe(110);
	});

	it('still stops at the width the longest name needs', () => {
		expect(leftMarginForCategoryNames(['緑茶'], { fontSize: 30, totalWidth: 600 })).toBe(
			leftMarginFor(['緑茶'], { fontSize: 30 })
		);
	});
});
