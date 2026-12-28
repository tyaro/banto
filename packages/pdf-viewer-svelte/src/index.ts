/**
 * `@banto/pdf-viewer-svelte` — draws PDF bytes inside the page (ADR-0041).
 * Optional: the template app wires it in a removable way (template-scope §3).
 *
 * `PdfViewer` takes an `ArrayBuffer` and draws one page at a time on a canvas
 * with pdf.js: page turning, zoom steps relative to fit-to-width, sharp on
 * dense displays, redrawn when its width changes. Reading the bytes and
 * authentication stay with the caller, and so do the URLs of the pdf.js worker,
 * CMaps and standard fonts (served from the app's own origin; `pdfjsAssetUrls`
 * builds them for the files the `./vite` plugin serves).
 *
 * This is the only `@banto/*` package with a runtime dependency (`pdfjs-dist`).
 */
export { default as PdfViewer } from './PdfViewer.svelte';
export { defaultPdfViewerMessages, type PdfViewerMessages } from './messages';
export { PDFJS_VERSION, pdfjsAssetUrls, type PdfAssetUrls } from './pdfjs';
export {
	normalizePageCount,
	clampPage,
	canGoPrevious,
	canGoNext,
	previousPage,
	nextPage
} from './core/pages';
export {
	DEFAULT_ZOOM_STEPS,
	FIT_WIDTH_ZOOM,
	MAX_CANVAS_PIXELS,
	MAX_CANVAS_SIDE,
	normalizeZoomSteps,
	nearestZoomStep,
	zoomIn,
	zoomOut,
	canZoomIn,
	canZoomOut,
	zoomPercent,
	canvasSize,
	type CanvasSizeInput,
	type CanvasSize
} from './core/zoom';
