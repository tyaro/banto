/** Options of {@link pdfjsAssets}. */
export interface PdfjsAssetsOptions {
	/**
	 * URL folder under the app's base path. Default `pdfjs`. The files go one level below, in a folder
	 * named after the pdf.js version (`/pdfjs/<version>/pdf.worker.min.mjs`, `/pdfjs/<version>/cmaps/`,
	 * `/pdfjs/<version>/standard_fonts/`); `pdfjsAssetUrls('/pdfjs/')` of the package builds these URLs.
	 */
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
 * a dev-server middleware, and emitted files in the client build. The files sit
 * in a folder named after the pdf.js version, so a page loaded before an update
 * never gets the worker of another version.
 */
export function pdfjsAssets(options?: PdfjsAssetsOptions): PdfjsAssetsPlugin;

/** Version of the installed `pdfjs-dist` (the folder the files are served under; equals `PDFJS_VERSION` of the package). */
export function pdfjsVersion(): string;

/** URL path under the asset folder, starting with the version folder (`<version>/cmaps/...`) → absolute path of the file in `pdfjs-dist`. */
export function pdfjsAssetFiles(options?: Pick<PdfjsAssetsOptions, 'wasm'>): Map<string, string>;
