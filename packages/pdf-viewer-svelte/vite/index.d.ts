/** Options of {@link pdfjsAssets}. */
export interface PdfjsAssetsOptions {
	/** URL folder under the app's base path. Default `pdfjs` (`/pdfjs/pdf.worker.min.mjs`, `/pdfjs/cmaps/`, `/pdfjs/standard_fonts/`). */
	dir?: string;
	/** Also serve `wasm/` and `iccs/` (for `wasmUrl` / `iccUrl`; the CSP then needs `'wasm-unsafe-eval'`). Default false. */
	wasm?: boolean;
}

/** A Vite plugin (structurally Vite's `Plugin`; declared without importing `vite`). */
export interface PdfjsAssetsPlugin {
	name: string;
}

/**
 * Serves the pdf.js worker, CMaps and standard fonts from the app's own origin:
 * a dev-server middleware, and emitted files in the client build.
 */
export function pdfjsAssets(options?: PdfjsAssetsOptions): PdfjsAssetsPlugin;

/** URL path under the asset folder → absolute path of the file in `pdfjs-dist`. */
export function pdfjsAssetFiles(options?: Pick<PdfjsAssetsOptions, 'wasm'>): Map<string, string>;
