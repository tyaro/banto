/**
 * Vite plugin that serves the pdf.js files `PdfViewer` needs from the app's own
 * origin (ADR-0041 "worker・CMap・標準フォントの配り方"): the worker, the CMaps and
 * the standard fonts, read from the `pdfjs-dist` this package depends on.
 *
 * - `vite dev`: a middleware answers `<base>/<dir>/...` from `node_modules`.
 * - `vite build`: the same files are emitted into the client output as
 *   `<dir>/...` (fixed names, no hash), so `adapter-static`, `banto-serve`
 *   (embed-ui) and the Tauri bundle ship them like any other static file.
 *
 * Nothing is copied into the source tree and nothing is fetched from a CDN, so
 * the files always match the installed `pdfjs-dist` and the CSP stays
 * `script-src 'self'`. The licence files travel with them.
 *
 * Plain JavaScript on purpose: `vite.config.ts` loads this through Node, and
 * Node does not strip types from files under `node_modules`. Node built-ins
 * only; `pdfjs-dist` is located on disk, never imported (the one importer stays
 * `src/pdfjs.ts`).
 */
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

const require = createRequire(import.meta.url);

/** Folders of `pdfjs-dist` served as they are. `wasm`/`iccs` only when asked for (CSP `'wasm-unsafe-eval'`). */
const FOLDERS = ['cmaps', 'standard_fonts'];
const WASM_FOLDERS = ['wasm', 'iccs'];

const CONTENT_TYPES = {
	'.mjs': 'text/javascript; charset=utf-8',
	'.wasm': 'application/wasm'
};

/**
 * The files to serve: URL path under the asset folder → absolute path on disk.
 * Exported for apps that do not build with Vite (copy these into the static
 * folder in a build script instead).
 *
 * @param {{ wasm?: boolean }} [options]
 * @returns {Map<string, string>}
 */
export function pdfjsAssetFiles(options = {}) {
	const root = path.dirname(require.resolve('pdfjs-dist/package.json'));
	const files = new Map([
		['pdf.worker.min.mjs', path.join(root, 'build', 'pdf.worker.min.mjs')],
		['LICENSE', path.join(root, 'LICENSE')]
	]);
	for (const folder of options.wasm ? [...FOLDERS, ...WASM_FOLDERS] : FOLDERS) {
		const dir = path.join(root, folder);
		for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
			if (entry.isFile()) files.set(`${folder}/${entry.name}`, path.join(dir, entry.name));
		}
	}
	for (const [name, file] of files) {
		if (!fs.existsSync(file)) throw new Error(`pdfjs-dist: ${name} not found at ${file}`);
	}
	return files;
}

/** `'/pdfjs/'`, `'pdfjs'`, `'assets/pdfjs'` → `'pdfjs'`, `'assets/pdfjs'`. */
function normalizeDir(dir) {
	const parts = String(dir).split('/').filter(Boolean);
	if (parts.length === 0 || parts.some((part) => part === '.' || part === '..'))
		throw new Error(`pdfjsAssets: invalid dir ${JSON.stringify(dir)}`);
	return parts.join('/');
}

/**
 * @param {{ dir?: string, wasm?: boolean }} [options]
 *   `dir`: URL folder under the app's base path (default `pdfjs`).
 *   `wasm`: also serve `wasm/` and `iccs/` (default false).
 */
export function pdfjsAssets(options = {}) {
	const dir = normalizeDir(options.dir ?? 'pdfjs');
	const files = pdfjsAssetFiles(options);
	/** URL prefixes the dev middleware answers (with and without the base path). */
	let prefixes = [`/${dir}/`];
	let serverBuild = false;

	return {
		name: 'banto:pdfjs-assets',

		configResolved(config) {
			serverBuild = Boolean(config.build?.ssr);
			const base = typeof config.base === 'string' ? config.base : '/';
			if (base.startsWith('/') && base !== '/')
				prefixes = [`${base.replace(/\/+$/, '')}/${dir}/`, `/${dir}/`];
		},

		configureServer(server) {
			server.middlewares.use((req, res, next) => {
				if (req.method !== 'GET' && req.method !== 'HEAD') return next();
				let pathname;
				try {
					pathname = decodeURIComponent((req.url ?? '').split(/[?#]/, 1)[0]);
				} catch {
					return next();
				}
				const prefix = prefixes.find((p) => pathname.startsWith(p));
				// Only names from the list: the request path never reaches the file system.
				const file = prefix === undefined ? undefined : files.get(pathname.slice(prefix.length));
				if (file === undefined) return next();
				res.statusCode = 200;
				res.setHeader(
					'Content-Type',
					CONTENT_TYPES[path.extname(file)] ?? 'application/octet-stream'
				);
				res.setHeader('Cache-Control', 'no-cache');
				if (req.method === 'HEAD') return res.end();
				fs.createReadStream(file)
					.on('error', (error) => next(error))
					.pipe(res);
			});
		},

		generateBundle() {
			// Client output only: the server (SSR / prerender) build never serves them.
			const consumer = this.environment?.config?.consumer;
			if (consumer === undefined ? serverBuild : consumer !== 'client') return;
			for (const [name, file] of files)
				this.emitFile({ type: 'asset', fileName: `${dir}/${name}`, source: fs.readFileSync(file) });
		}
	};
}
