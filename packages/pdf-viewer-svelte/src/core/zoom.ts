/**
 * Zoom steps and canvas sizing for the viewer (no IO, no DOM).
 *
 * Zoom is a factor on "fit to width": 1 draws the page exactly as wide as the
 * place it sits in, 2 twice as wide (the viewer then scrolls). The viewer only
 * moves between fixed steps, so the buttons are enough and no number is typed.
 */

/** Default steps: 0.5x to 3x of the fitted width. */
export const DEFAULT_ZOOM_STEPS: readonly number[] = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];

/** "Fit to width". Always a step, whatever the caller passes. */
export const FIT_WIDTH_ZOOM = 1;

/**
 * Upper bound of the canvas area in device pixels (16.7 million, 4096 x 4096).
 * Browsers refuse or blank a canvas past their own limit, and the limit is lower
 * on mobile WebViews; past this the page is drawn at a lower density instead.
 */
export const MAX_CANVAS_PIXELS = 4096 * 4096;

/**
 * Upper bound of one canvas side in device pixels. Browsers also cap each side,
 * not only the area: Safari / iOS WebKit allow 16384, Chrome and Firefox 32767.
 * 16384 is the lowest common one, so a very tall or wide page (a long receipt,
 * a drawing strip) stays drawable at a lower density instead of coming out blank.
 */
export const MAX_CANVAS_SIDE = 16384;

/** Steps closer than this are the same step (float noise from callers). */
const EPSILON = 1e-6;

/**
 * Usable steps from caller input: finite and positive, ascending, without
 * duplicates, and always containing {@link FIT_WIDTH_ZOOM}. Empty or unusable
 * input gives the defaults.
 */
export function normalizeZoomSteps(steps: readonly number[] | undefined): number[] {
	const usable = (steps ?? []).filter((s) => Number.isFinite(s) && s > 0);
	const sorted = [...(usable.length > 0 ? usable : DEFAULT_ZOOM_STEPS), FIT_WIDTH_ZOOM].sort(
		(a, b) => a - b
	);
	return sorted.filter((s, i) => i === 0 || s - sorted[i - 1] > EPSILON);
}

/** The step nearest to `zoom` (the lower one on a tie). Unusable input gives fit-to-width. */
export function nearestZoomStep(zoom: number, steps: readonly number[] | undefined): number {
	if (!Number.isFinite(zoom) || zoom <= 0) return FIT_WIDTH_ZOOM;
	const list = normalizeZoomSteps(steps);
	let best = list[0];
	for (const s of list) if (Math.abs(s - zoom) < Math.abs(best - zoom) - EPSILON) best = s;
	return best;
}

/** The next larger step, or the current step when there is none. */
export function zoomIn(zoom: number, steps: readonly number[] | undefined): number {
	const list = normalizeZoomSteps(steps);
	const current = nearestZoomStep(zoom, list);
	return list.find((s) => s > current + EPSILON) ?? current;
}

/** The next smaller step, or the current step when there is none. */
export function zoomOut(zoom: number, steps: readonly number[] | undefined): number {
	const list = normalizeZoomSteps(steps);
	const current = nearestZoomStep(zoom, list);
	// Not `findLast`: an app compiling this source with an ES2022 `lib` must still type-check.
	for (let i = list.length - 1; i >= 0; i--) if (list[i] < current - EPSILON) return list[i];
	return current;
}

export function canZoomIn(zoom: number, steps: readonly number[] | undefined): boolean {
	return zoomIn(zoom, steps) > nearestZoomStep(zoom, steps) + EPSILON;
}

export function canZoomOut(zoom: number, steps: readonly number[] | undefined): boolean {
	return zoomOut(zoom, steps) < nearestZoomStep(zoom, steps) - EPSILON;
}

/** Zoom as a whole percent for the label (1 -> 100). */
export function zoomPercent(zoom: number): number {
	return Math.round(zoom * 100);
}

export interface CanvasSizeInput {
	/** Page width at scale 1 (PDF points, already rotated). */
	pageWidth: number;
	/** Page height at scale 1. */
	pageHeight: number;
	/** Width of the place the page is drawn in, in CSS pixels. */
	containerWidth: number;
	/** Factor on fit-to-width. */
	zoom: number;
	/** `window.devicePixelRatio`. Unusable values count as 1. */
	devicePixelRatio: number;
	/** Canvas area limit in device pixels. Default {@link MAX_CANVAS_PIXELS}. */
	maxPixels?: number;
	/** Canvas side limit in device pixels. Default {@link MAX_CANVAS_SIDE}. */
	maxSide?: number;
}

export interface CanvasSize {
	/** Scale to ask pdf.js for: PDF points to device pixels. */
	renderScale: number;
	/** Canvas backing store size (`canvas.width` / `canvas.height`). */
	pixelWidth: number;
	pixelHeight: number;
	/** Size on screen (CSS pixels). */
	cssWidth: number;
	cssHeight: number;
}

/**
 * Canvas size for one page: the backing store is `devicePixelRatio` times the
 * size on screen so the page stays sharp on dense displays, and the density
 * drops (never the size on screen) when the area would pass `maxPixels` or
 * one side would pass `maxSide`.
 * Returns null when nothing can be drawn (no width yet, a degenerate page).
 */
export function canvasSize(input: CanvasSizeInput): CanvasSize | null {
	const { pageWidth, pageHeight, containerWidth, zoom } = input;
	if (![pageWidth, pageHeight, containerWidth, zoom].every((n) => Number.isFinite(n) && n > 0))
		return null;
	const ratio =
		Number.isFinite(input.devicePixelRatio) && input.devicePixelRatio > 0
			? input.devicePixelRatio
			: 1;
	const maxPixels =
		input.maxPixels !== undefined && Number.isFinite(input.maxPixels) && input.maxPixels > 0
			? input.maxPixels
			: MAX_CANVAS_PIXELS;
	const maxSide =
		input.maxSide !== undefined && Number.isFinite(input.maxSide) && input.maxSide > 0
			? input.maxSide
			: MAX_CANVAS_SIDE;

	const cssScale = (containerWidth / pageWidth) * zoom;
	const cssWidth = pageWidth * cssScale;
	const cssHeight = pageHeight * cssScale;
	const area = cssWidth * ratio * cssHeight * ratio;
	const byArea = area > maxPixels ? ratio * Math.sqrt(maxPixels / area) : ratio;
	// The longer side decides: neither side may pass `maxSide`.
	const longSide = Math.max(cssWidth, cssHeight);
	const density = Math.min(byArea, maxSide / longSide);
	return {
		renderScale: cssScale * density,
		pixelWidth: Math.max(1, Math.floor(cssWidth * density)),
		pixelHeight: Math.max(1, Math.floor(cssHeight * density)),
		cssWidth,
		cssHeight
	};
}
