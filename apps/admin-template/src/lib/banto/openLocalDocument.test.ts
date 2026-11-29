/**
 * Opening a local PDF (Issue #1071 second half, ADR-0040): this app's
 * binding, and what the desktop configuration must keep true.
 *
 * The text rule of the path is tested in `@banto/admin-core`
 * (`tests/localDocument.test.ts`), the gate in Rust (`banto-core`'s
 * `local_document`, `src-tauri/src/tests/local_documents.rs`). Here:
 *
 * - no capability reaches a document window (label `doc-<n>`): plugin
 *   commands - panel windows, the opener, `core:*` - are refused there;
 * - no capability lets the frontend create windows or webviews itself, so
 *   the command is the only way to a document window;
 * - the main window's CSP does not name the document scheme (the page can
 *   neither frame nor fetch it; it is only ever a window's top-level page);
 * - the binding hands the app's `isTauri` / `invoke` to admin-core.
 *
 * `src-tauri` is not compiled in the frontend CI job, so its files are read
 * here as text / JSON.
 */
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import tauriConf from '../../../src-tauri/tauri.conf.json';

const tauri = vi.hoisted(() => ({
	isTauri: false,
	invoke: vi.fn(async (): Promise<unknown> => ({ result: 'opened' }))
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauri.invoke }));
vi.mock('./environment', () => ({ isTauri: () => tauri.isTauri }));

import { checkLocalDocumentPath, openLocalDocument } from './openLocalDocument';

const srcTauri = (path: string) =>
	fileURLToPath(new URL(`../../../src-tauri/${path}`, import.meta.url));
const rust = readFileSync(srcTauri('src/local_documents.rs'), 'utf8');

function rustConst(name: string): string {
	const found = rust.match(new RegExp(`const ${name}: &str = "([^"]+)";`));
	if (!found) throw new Error(`local_documents.rs has no const ${name}`);
	return found[1];
}

type Permission = string | { identifier: string };
interface Capability {
	windows?: string[];
	webviews?: string[];
	permissions: Permission[];
}

const capabilities: [string, Capability][] = readdirSync(srcTauri('capabilities'))
	.filter((file) => file.endsWith('.json'))
	.map((file) => [file, JSON.parse(readFileSync(srcTauri(`capabilities/${file}`), 'utf8'))]);

/** A capability's window pattern (`*` = any run of characters) as a test. */
function matches(pattern: string, label: string): boolean {
	const source = pattern
		.split('*')
		.map((part) => part.replace(/[.+?^${}()|[\]\\]/g, '\\$&'))
		.join('.*');
	return new RegExp(`^${source}$`).test(label);
}

describe('src-tauri: the document window', () => {
	const prefix = rustConst('WINDOW_LABEL_PREFIX');
	const scheme = rustConst('SCHEME');

	it('is labelled doc-<n> and loads from the banto-doc scheme', () => {
		expect(prefix).toBe('doc-');
		expect(scheme).toBe('banto-doc');
	});

	it.each(capabilities)('%s: no capability reaches a document window', (_file, capability) => {
		const patterns = [...(capability.windows ?? []), ...(capability.webviews ?? [])];
		expect(patterns.length).toBeGreaterThan(0);
		for (const pattern of patterns) {
			for (const label of [`${prefix}1`, `${prefix}42`, prefix]) {
				expect(matches(pattern, label), `"${pattern}" matches "${label}"`).toBe(false);
			}
		}
	});

	it.each(capabilities)(
		'%s: the frontend cannot create windows or webviews itself',
		(_file, capability) => {
			const identifiers = capability.permissions.map((p) =>
				typeof p === 'string' ? p : p.identifier
			);
			for (const identifier of identifiers) {
				expect(identifier).not.toMatch(/^core:(window|webview):(default|allow-create)/);
				expect(identifier).not.toMatch(/allow-create-webview/);
			}
		}
	);

	it("the main window's CSP does not name the document scheme", () => {
		const csp = tauriConf.app.security.csp;
		expect(csp).not.toContain(scheme);
		expect(csp).toContain("default-src 'self'");
		expect(csp).not.toMatch(/frame-src|child-src|object-src/);
	});

	it('the scheme and the command are registered in run()', () => {
		const lib = readFileSync(srcTauri('src/lib.rs'), 'utf8');
		expect(lib).toMatch(
			/register_asynchronous_uri_scheme_protocol\(\s*local_documents::SCHEME,\s*local_documents::handle_request,?\s*\)/
		);
		expect(lib).toMatch(/generate_handler!\[[^\]]*\blocal_document_open,/);
	});
});

describe('openLocalDocument (the binding)', () => {
	beforeEach(() => {
		tauri.isTauri = false;
		tauri.invoke.mockClear();
		tauri.invoke.mockResolvedValue({ result: 'opened' });
	});

	it('Tauri: asks the local_document_open command', async () => {
		tauri.isTauri = true;
		expect(await openLocalDocument('manuals/pump.pdf')).toEqual({
			ok: true,
			path: 'manuals/pump.pdf'
		});
		expect(tauri.invoke).toHaveBeenCalledWith('local_document_open', {
			path: 'manuals/pump.pdf'
		});
	});

	it('Tauri: the folder is not set yet', async () => {
		tauri.isTauri = true;
		tauri.invoke.mockResolvedValue({ result: 'not-configured' });
		expect(await openLocalDocument('a.pdf')).toEqual({ ok: false, reason: 'not-configured' });
	});

	it('a browser: unavailable, no invoke', async () => {
		expect(await openLocalDocument('a.pdf')).toEqual({ ok: false, reason: 'unavailable' });
		expect(tauri.invoke).not.toHaveBeenCalled();
	});

	it.each([
		['../secret.pdf', 'invalid-path'],
		['C:\\docs\\a.pdf', 'invalid-path'],
		['\\\\server\\share\\a.pdf', 'invalid-path'],
		['/etc/a.pdf', 'invalid-path'],
		['file:///C:/docs/a.pdf', 'invalid-path'],
		['a.pdf\u0000.txt', 'invalid-path'],
		['notes.txt', 'not-pdf']
	])('asks nothing for %j (%s), on either path', async (path, reason) => {
		for (const inTauri of [true, false]) {
			tauri.isTauri = inTauri;
			expect(checkLocalDocumentPath(path)).toEqual({ ok: false, reason });
			expect(await openLocalDocument(path)).toEqual({ ok: false, reason });
		}
		expect(tauri.invoke).not.toHaveBeenCalled();
	});
});
