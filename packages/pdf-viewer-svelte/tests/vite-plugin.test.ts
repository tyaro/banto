/**
 * The Vite plugin that serves the pdf.js files (ADR-0041 §6): the list of files,
 * the dev-server middleware and the build output. Runs against the real
 * `pdfjs-dist` on disk, with stand-ins for Vite's server and plugin context.
 */
import { describe, expect, it } from 'vitest';
import { pdfjsAssetFiles, pdfjsAssets, type PdfjsAssetsOptions } from '../vite/index.js';

interface Emitted {
	type: string;
	fileName: string;
	source: Uint8Array;
}
type Middleware = (
	req: { method: string; url: string },
	res: {
		statusCode: number;
		setHeader(name: string, value: string): void;
		end(): void;
	},
	next: () => void
) => void;
interface Hooks {
	name: string;
	configResolved(config: { base: string; build: { ssr: boolean } }): void;
	configureServer(server: { middlewares: { use(fn: Middleware): void } }): void;
	generateBundle(this: {
		environment?: { config: { consumer: string } };
		emitFile(file: Emitted): void;
	}): void;
}

const plugin = (options?: PdfjsAssetsOptions): Hooks => pdfjsAssets(options) as unknown as Hooks;

function emitted(hooks: Hooks, consumer?: string): string[] {
	const names: string[] = [];
	hooks.generateBundle.call({
		environment: consumer === undefined ? undefined : { config: { consumer } },
		emitFile: (file) => {
			expect(file.type).toBe('asset');
			expect(file.source.byteLength).toBeGreaterThan(0);
			names.push(file.fileName);
		}
	});
	return names;
}

/** One HEAD/GET-less request through the middleware: what it answered, or that it passed. */
function request(hooks: Hooks, url: string, method = 'HEAD') {
	let middleware: Middleware | undefined;
	hooks.configureServer({ middlewares: { use: (fn) => (middleware = fn) } });
	const result = { passed: false, ended: false, status: 0, headers: {} as Record<string, string> };
	middleware!(
		{ method, url },
		{
			set statusCode(value: number) {
				result.status = value;
			},
			setHeader: (name, value) => (result.headers[name.toLowerCase()] = value),
			end: () => (result.ended = true)
		},
		() => (result.passed = true)
	);
	return result;
}

describe('pdfjsAssetFiles', () => {
	it('lists the worker, the CMaps, the standard fonts and the licence files', () => {
		const files = pdfjsAssetFiles();
		for (const name of [
			'pdf.worker.min.mjs',
			'LICENSE',
			'cmaps/UniJIS-UTF16-H.bcmap',
			'cmaps/LICENSE',
			'standard_fonts/FoxitDingbats.pfb',
			'standard_fonts/LICENSE_FOXIT'
		])
			expect(files.has(name), name).toBe(true);
		expect([...files.keys()].some((name) => /^(wasm|iccs)\//.test(name))).toBe(false);
	});

	it('adds wasm/ and iccs/ only when asked for', () => {
		const names = [...pdfjsAssetFiles({ wasm: true }).keys()];
		expect(names.some((name) => name.startsWith('wasm/'))).toBe(true);
		expect(names.some((name) => name.startsWith('iccs/'))).toBe(true);
	});
});

describe('pdfjsAssets: build', () => {
	it('emits every file into the client output under the folder', () => {
		const hooks = plugin();
		hooks.configResolved({ base: '/', build: { ssr: false } });
		const names = emitted(hooks, 'client');
		expect(names).toHaveLength(pdfjsAssetFiles().size);
		expect(names).toContain('pdfjs/pdf.worker.min.mjs');
		expect(names).toContain('pdfjs/cmaps/UniJIS-UTF16-H.bcmap');
		expect(names.every((name) => name.startsWith('pdfjs/'))).toBe(true);
	});

	it('emits nothing in a server build', () => {
		const server = plugin();
		server.configResolved({ base: '/', build: { ssr: false } });
		expect(emitted(server, 'server')).toEqual([]);

		// Vite without the environment API: `build.ssr` tells the two builds apart.
		const ssr = plugin();
		ssr.configResolved({ base: '/', build: { ssr: true } });
		expect(emitted(ssr)).toEqual([]);
		const client = plugin();
		client.configResolved({ base: '/', build: { ssr: false } });
		expect(emitted(client)).toContain('pdfjs/LICENSE');
	});

	it('uses the given folder, and refuses one that leaves the output', () => {
		const hooks = plugin({ dir: '/assets/pdfjs/' });
		hooks.configResolved({ base: '/', build: { ssr: false } });
		expect(emitted(hooks, 'client')).toContain('assets/pdfjs/pdf.worker.min.mjs');
		expect(() => pdfjsAssets({ dir: '../pdfjs' })).toThrow();
		expect(() => pdfjsAssets({ dir: '' })).toThrow();
	});
});

describe('pdfjsAssets: dev server', () => {
	it('answers a listed file with its content type', () => {
		const hooks = plugin();
		hooks.configResolved({ base: '/', build: { ssr: false } });
		const worker = request(hooks, '/pdfjs/pdf.worker.min.mjs?v=1');
		expect(worker).toMatchObject({ passed: false, ended: true, status: 200 });
		expect(worker.headers['content-type']).toBe('text/javascript; charset=utf-8');
		const cmap = request(hooks, '/pdfjs/cmaps/UniJIS-UTF16-H.bcmap');
		expect(cmap.status).toBe(200);
		expect(cmap.headers['content-type']).toBe('application/octet-stream');
	});

	it('passes everything that is not a listed file', () => {
		const hooks = plugin();
		hooks.configResolved({ base: '/', build: { ssr: false } });
		for (const url of [
			'/',
			'/pdfjs/',
			'/pdfjs/missing.mjs',
			'/pdfjs/../package.json',
			'/pdfjs/%2e%2e/package.json',
			'/pdfjs/cmaps/../../package.json',
			'/pdfjs/%E0%A4%A',
			'/other/pdf.worker.min.mjs'
		])
			expect(request(hooks, url).passed, url).toBe(true);
		expect(request(hooks, '/pdfjs/pdf.worker.min.mjs', 'POST').passed).toBe(true);
	});

	it('answers under the base path too', () => {
		const hooks = plugin();
		hooks.configResolved({ base: '/banto/', build: { ssr: false } });
		expect(request(hooks, '/banto/pdfjs/LICENSE').status).toBe(200);
		expect(request(hooks, '/pdfjs/LICENSE').status).toBe(200);
	});
});
