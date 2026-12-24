/**
 * i18n message bundle for the PDF viewer (conventions §13, layer 1). The package
 * carries no dictionary and no Paraglide: every message is a FUNCTION with a
 * Japanese default, and the app passes a bundle built from its own (Paraglide)
 * keys via the `messages` prop. The glyphs on the buttons are not messages.
 */
export interface PdfViewerMessages {
	/** `aria-label` of the viewer group. */
	viewer?: () => string;
	/** `aria-label` of the toolbar. */
	toolbar?: () => string;
	previousPage?: () => string;
	nextPage?: () => string;
	/** Page position line, e.g. "2 / 10". */
	pageOf?: (page: number, count: number) => string;
	zoomIn?: () => string;
	zoomOut?: () => string;
	/** Visible label of the fit-to-width button. */
	fitWidth?: () => string;
	/** Zoom line; `percent` is relative to fit-to-width (100 = fitted). */
	zoomLevel?: (percent: number) => string;
	/** `aria-label` of the drawn page (the canvas carries no text of its own). */
	pageImage?: (page: number, count: number) => string;
	loading?: () => string;
	/** Notice when the bytes cannot be opened (broken, not a PDF, password-protected). */
	openFailed?: () => string;
	/**
	 * Notice when the bytes could not be opened because the server no longer has
	 * `workerSrc` (the app was updated under this page). The viewer does not reload
	 * by itself: unsaved input would be lost.
	 */
	workerMissing?: () => string;
	/** Notice when the document opened but a page could not be drawn. */
	renderFailed?: () => string;
}

export const defaultPdfViewerMessages: Required<PdfViewerMessages> = {
	viewer: () => 'PDF ビューアー',
	toolbar: () => 'PDF の操作',
	previousPage: () => '前のページ',
	nextPage: () => '次のページ',
	pageOf: (page, count) => `${page} / ${count} ページ`,
	zoomIn: () => '拡大',
	zoomOut: () => '縮小',
	fitWidth: () => '幅に合わせる',
	zoomLevel: (percent) => `${percent}%`,
	pageImage: (page, count) => `PDF の ${page} ページ目（全 ${count} ページ）`,
	loading: () => '読み込み中…',
	openFailed: () => 'PDF を開けません。ファイルが壊れているか、PDF ではありません。',
	workerMissing: () =>
		'PDF を開けません。アプリが更新された可能性があります。入力中の内容を保存してから、画面を再読み込みしてください。',
	renderFailed: () => 'このページを表示できません。'
};
