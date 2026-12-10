/**
 * The one place that touches `pdfjs-dist` (ADR-0041). pdf.js is loaded with a
 * dynamic `import()` on first use, so an app that never shows a PDF never
 * downloads it, and a bundler splits it into its own chunk.
 *
 * Every URL comes from the caller. The package never guesses where the worker,
 * the CMaps or the standard fonts are served from, so the app can serve them
 * from its own origin (CSP `script-src 'self'`, no CDN).
 */
// Only the version string ends up in the bundle (a named JSON import), next to
// the code that asks for the files: the two cannot disagree.
import { version } from 'pdfjs-dist/package.json';

export type PdfjsModule = typeof import('pdfjs-dist');

/** Version of the `pdfjs-dist` this build of the app was bundled with (the `<version>` folder of the URLs). */
export const PDFJS_VERSION: string = version;

/** Where the app serves the pdf.js files it copied from `pdfjs-dist`. */
export interface PdfAssetUrls {
	/** URL of `pdfjs-dist/build/pdf.worker.min.mjs`. Required: pdf.js parses in a worker. */
	workerSrc: string;
	/**
	 * URL of the folder holding `pdfjs-dist/cmaps/`. Needed for CJK PDFs that do
	 * not embed their fonts. A missing trailing slash is added.
	 */
	cMapUrl?: string;
	/** URL of the folder holding `pdfjs-dist/standard_fonts/` (PDFs that use the 14 standard fonts without embedding them). */
	standardFontDataUrl?: string;
	/**
	 * URL of the folder holding `pdfjs-dist/wasm/` (JPEG 2000 / JBIG2 decoders and
	 * colour management). Leave it out to keep WebAssembly off: a CSP without
	 * `'wasm-unsafe-eval'` refuses it anyway.
	 */
	wasmUrl?: string;
	/** URL of the folder holding `pdfjs-dist/iccs/` (used only together with `wasmUrl`). */
	iccUrl?: string;
}

let pending: Promise<PdfjsModule> | null = null;

/** Loads pdf.js once. A failed load is not cached, so the next document retries. */
export function loadPdfjs(): Promise<PdfjsModule> {
	pending ??= import('pdfjs-dist').catch((error: unknown) => {
		pending = null;
		throw error;
	});
	return pending;
}

const folder = (url: string | undefined): string | undefined =>
	url === undefined || url === '' ? undefined : url.endsWith('/') ? url : `${url}/`;

/**
 * The URLs of the files the `pdfjsAssets()` Vite plugin serves, for the folder
 * it serves them under (its `dir`, default `pdfjs`): pass `'/pdfjs/'`, or
 * `` `${resolve('/')}pdfjs/` `` under a base path. Spread the result into
 * `PdfViewer`.
 *
 * The files live in a folder named after the pdf.js version
 * (`/pdfjs/<version>/pdf.worker.min.mjs`), and the version here is the one this
 * bundle was built with. So a page that was loaded before the app was updated
 * keeps asking for the worker of its own version and never pairs old pdf.js
 * code with a new worker (pdf.js refuses that pair). If the server no longer
 * has the old folder, the request fails and the viewer shows its load error.
 *
 * `wasm: true` adds `wasmUrl` and `iccUrl` (serve them with
 * `pdfjsAssets({ wasm: true })`; the CSP then needs `'wasm-unsafe-eval'`).
 */
export function pdfjsAssetUrls(base: string, options: { wasm?: boolean } = {}): PdfAssetUrls {
	const root = `${folder(base) ?? '/'}${PDFJS_VERSION}/`;
	return {
		workerSrc: `${root}pdf.worker.min.mjs`,
		cMapUrl: `${root}cmaps/`,
		standardFontDataUrl: `${root}standard_fonts/`,
		...(options.wasm ? { wasmUrl: `${root}wasm/`, iccUrl: `${root}iccs/` } : {})
	};
}

/**
 * `getDocument` parameters for one byte array. `bytes` must be a copy the caller
 * no longer needs: pdf.js transfers it to the worker and the buffer is detached.
 */
export function documentParameters(bytes: Uint8Array, urls: PdfAssetUrls) {
	const wasmUrl = folder(urls.wasmUrl);
	return {
		data: bytes,
		cMapUrl: folder(urls.cMapUrl),
		cMapPacked: true,
		standardFontDataUrl: folder(urls.standardFontDataUrl),
		wasmUrl,
		iccUrl: wasmUrl === undefined ? undefined : folder(urls.iccUrl),
		useWasm: wasmUrl !== undefined
	};
}
