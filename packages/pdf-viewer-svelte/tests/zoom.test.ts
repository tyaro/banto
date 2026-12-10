import { describe, expect, it } from 'vitest';
import {
	DEFAULT_ZOOM_STEPS,
	FIT_WIDTH_ZOOM,
	MAX_CANVAS_PIXELS,
	MAX_CANVAS_SIDE,
	canZoomIn,
	canZoomOut,
	canvasSize,
	nearestZoomStep,
	normalizeZoomSteps,
	zoomIn,
	zoomOut,
	zoomPercent
} from '../src/core/zoom';

describe('normalizeZoomSteps', () => {
	it('defaults to 0.5x - 3x with fit-to-width among the steps', () => {
		const steps = normalizeZoomSteps(undefined);
		expect(steps).toEqual([...DEFAULT_ZOOM_STEPS]);
		expect(steps[0]).toBe(0.5);
		expect(steps.at(-1)).toBe(3);
		expect(steps).toContain(FIT_WIDTH_ZOOM);
	});

	it('sorts, drops duplicates and unusable values, and always adds fit-to-width', () => {
		expect(normalizeZoomSteps([2, 0.5, 2, Number.NaN, -1, 0, 4])).toEqual([0.5, 1, 2, 4]);
	});

	it('falls back to the defaults when nothing usable is given', () => {
		expect(normalizeZoomSteps([])).toEqual([...DEFAULT_ZOOM_STEPS]);
		expect(normalizeZoomSteps([Number.NaN, -2])).toEqual([...DEFAULT_ZOOM_STEPS]);
	});
});

describe('nearestZoomStep', () => {
	it('snaps a free value to the closest step', () => {
		expect(nearestZoomStep(1.1, undefined)).toBe(1);
		expect(nearestZoomStep(1.2, undefined)).toBe(1.25);
		expect(nearestZoomStep(10, undefined)).toBe(3);
		expect(nearestZoomStep(0.01, undefined)).toBe(0.5);
	});

	it('takes the lower step on a tie and fit-to-width for unusable input', () => {
		expect(nearestZoomStep(1.75, undefined)).toBe(1.5);
		expect(nearestZoomStep(Number.NaN, undefined)).toBe(FIT_WIDTH_ZOOM);
		expect(nearestZoomStep(0, undefined)).toBe(FIT_WIDTH_ZOOM);
		expect(nearestZoomStep(-2, undefined)).toBe(FIT_WIDTH_ZOOM);
	});
});

describe('zoomIn / zoomOut', () => {
	it('walks every default step up and stops at the top', () => {
		const seen = [0.5];
		for (let i = 0; i < 10; i++) seen.push(zoomIn(seen.at(-1)!, undefined));
		expect(seen.slice(0, 7)).toEqual([0.5, 0.75, 1, 1.25, 1.5, 2, 3]);
		expect(seen.at(-1)).toBe(3);
	});

	it('walks every default step down and stops at the bottom', () => {
		const seen = [3];
		for (let i = 0; i < 10; i++) seen.push(zoomOut(seen.at(-1)!, undefined));
		expect(seen.slice(0, 7)).toEqual([3, 2, 1.5, 1.25, 1, 0.75, 0.5]);
		expect(seen.at(-1)).toBe(0.5);
	});

	it('moves from the nearest step when the value is off the grid', () => {
		expect(zoomIn(1.1, undefined)).toBe(1.25);
		expect(zoomOut(1.1, undefined)).toBe(0.75);
	});

	it('uses custom steps', () => {
		expect(zoomIn(1, [1, 2, 4])).toBe(2);
		expect(zoomIn(4, [1, 2, 4])).toBe(4);
		expect(zoomOut(1, [1, 2, 4])).toBe(1);
	});

	it('reports whether a further step exists', () => {
		expect(canZoomIn(2, undefined)).toBe(true);
		expect(canZoomIn(3, undefined)).toBe(false);
		expect(canZoomOut(0.75, undefined)).toBe(true);
		expect(canZoomOut(0.5, undefined)).toBe(false);
		expect(canZoomIn(1, [1])).toBe(false);
		expect(canZoomOut(1, [1])).toBe(false);
	});
});

describe('zoomPercent', () => {
	it('rounds to a whole percent', () => {
		expect(zoomPercent(1)).toBe(100);
		expect(zoomPercent(0.75)).toBe(75);
		expect(zoomPercent(1 / 3)).toBe(33);
	});
});

describe('canvasSize', () => {
	// A4 portrait in PDF points.
	const a4 = { pageWidth: 595, pageHeight: 842 };

	it('fits the page to the width at zoom 1', () => {
		const size = canvasSize({ ...a4, containerWidth: 800, zoom: 1, devicePixelRatio: 1 })!;
		expect(size.cssWidth).toBeCloseTo(800);
		expect(size.cssHeight).toBeCloseTo((800 * 842) / 595);
		expect(size.pixelWidth).toBe(800);
		expect(size.renderScale).toBeCloseTo(800 / 595);
	});

	it('scales the size on screen with the zoom factor', () => {
		const size = canvasSize({ ...a4, containerWidth: 800, zoom: 2, devicePixelRatio: 1 })!;
		expect(size.cssWidth).toBeCloseTo(1600);
		expect(size.pixelWidth).toBe(1600);
	});

	it('multiplies the backing store, not the size on screen, by the pixel ratio', () => {
		const size = canvasSize({ ...a4, containerWidth: 400, zoom: 1, devicePixelRatio: 2 })!;
		expect(size.cssWidth).toBeCloseTo(400);
		expect(size.pixelWidth).toBe(800);
		expect(size.pixelHeight).toBe(Math.floor(((400 * 842) / 595) * 2));
		expect(size.renderScale).toBeCloseTo((400 / 595) * 2);
	});

	it('lowers the density, keeping the size on screen, past the pixel limit', () => {
		const size = canvasSize({ ...a4, containerWidth: 2000, zoom: 3, devicePixelRatio: 2 })!;
		expect(size.cssWidth).toBeCloseTo(6000);
		expect(size.pixelWidth * size.pixelHeight).toBeLessThanOrEqual(MAX_CANVAS_PIXELS);
		// Still close to the limit (not needlessly blurry) and the aspect ratio is kept.
		expect(size.pixelWidth * size.pixelHeight).toBeGreaterThan(MAX_CANVAS_PIXELS * 0.99);
		expect(size.pixelWidth / size.pixelHeight).toBeCloseTo(595 / 842, 2);
		expect(size.renderScale).toBeCloseTo(size.pixelWidth / 595, 2);
	});

	it('keeps both sides under the side limit for a very tall or wide page', () => {
		const tall = canvasSize({
			pageWidth: 100,
			pageHeight: 10_000,
			containerWidth: 1000,
			zoom: 1,
			devicePixelRatio: 1
		})!;
		expect(tall.pixelHeight).toBeLessThanOrEqual(MAX_CANVAS_SIDE);
		expect(tall.pixelHeight).toBeGreaterThan(MAX_CANVAS_SIDE - 2);
		expect(tall.pixelWidth).toBeLessThanOrEqual(MAX_CANVAS_SIDE);
		expect(tall.cssHeight).toBeCloseTo(100_000);
		expect(tall.renderScale).toBeCloseTo(tall.pixelHeight / 10_000, 3);

		const wide = canvasSize({
			pageWidth: 10_000,
			pageHeight: 100,
			containerWidth: 20_000,
			zoom: 3,
			devicePixelRatio: 2
		})!;
		expect(wide.pixelWidth).toBeLessThanOrEqual(MAX_CANVAS_SIDE);
		expect(wide.pixelHeight).toBeLessThanOrEqual(MAX_CANVAS_SIDE);
		expect(wide.pixelWidth).toBeGreaterThan(MAX_CANVAS_SIDE - 2);
		expect(wide.cssWidth).toBeCloseTo(60_000);
	});

	it('honours a custom side limit', () => {
		const size = canvasSize({
			pageWidth: 100,
			pageHeight: 400,
			containerWidth: 100,
			zoom: 1,
			devicePixelRatio: 1,
			maxSide: 200
		})!;
		expect(size.pixelHeight).toBe(200);
		expect(size.pixelWidth).toBe(50);
	});

	it('honours a custom pixel limit', () => {
		const size = canvasSize({
			pageWidth: 100,
			pageHeight: 100,
			containerWidth: 1000,
			zoom: 1,
			devicePixelRatio: 1,
			maxPixels: 250_000
		})!;
		expect(size.pixelWidth).toBe(500);
		expect(size.pixelHeight).toBe(500);
		expect(size.cssWidth).toBe(1000);
	});

	it('treats an unusable pixel ratio as 1', () => {
		for (const ratio of [0, -1, Number.NaN])
			expect(
				canvasSize({ ...a4, containerWidth: 595, zoom: 1, devicePixelRatio: ratio })!.pixelWidth
			).toBe(595);
	});

	it('answers null when there is nothing to draw on or with', () => {
		expect(canvasSize({ ...a4, containerWidth: 0, zoom: 1, devicePixelRatio: 1 })).toBeNull();
		expect(canvasSize({ ...a4, containerWidth: 800, zoom: 0, devicePixelRatio: 1 })).toBeNull();
		expect(
			canvasSize({
				pageWidth: 0,
				pageHeight: 842,
				containerWidth: 800,
				zoom: 1,
				devicePixelRatio: 1
			})
		).toBeNull();
		expect(
			canvasSize({ ...a4, containerWidth: Number.NaN, zoom: 1, devicePixelRatio: 1 })
		).toBeNull();
	});
});
