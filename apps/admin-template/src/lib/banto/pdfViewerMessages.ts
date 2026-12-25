/**
 * `@banto/pdf-viewer-svelte` `messages` prop from Paraglide (conventions §13,
 * the same layer as `gridMessages()` etc. in i18n.ts). A file of its own so
 * `pnpm scaffold` removes the optional asset by deleting it
 * (docs/recipes/remove-optional-assets.md, ADR-0041).
 *
 * Every item of `PdfViewerMessages` is mapped: an item left out would show the
 * package's Japanese default under the English locale. The glyphs on the
 * buttons are not messages and stay in the package.
 */
import type { PdfViewerMessages } from '@banto/pdf-viewer-svelte';
import * as m from '#lib/paraglide/messages.js';

export function pdfViewerMessages(): Required<PdfViewerMessages> {
	return {
		viewer: () => m['pdfViewer.viewer'](),
		toolbar: () => m['pdfViewer.toolbar'](),
		previousPage: () => m['pdfViewer.previousPage'](),
		nextPage: () => m['pdfViewer.nextPage'](),
		pageOf: (page, count) => m['pdfViewer.pageOf']({ page, count }),
		zoomIn: () => m['pdfViewer.zoomIn'](),
		zoomOut: () => m['pdfViewer.zoomOut'](),
		fitWidth: () => m['pdfViewer.fitWidth'](),
		zoomLevel: (percent) => m['pdfViewer.zoomLevel']({ percent }),
		pageImage: (page, count) => m['pdfViewer.pageImage']({ page, count }),
		loading: () => m['pdfViewer.loading'](),
		openFailed: () => m['pdfViewer.openFailed'](),
		workerMissing: () => m['pdfViewer.workerMissing'](),
		renderFailed: () => m['pdfViewer.renderFailed']()
	};
}
