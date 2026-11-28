/**
 * Opening an external URL (Issue #1071, ADR-0039): this app's binding, and
 * the capability that is the desktop's second line.
 *
 * The rule itself (schemes, relative URLs, `javascript:` and friends) is
 * tested in `@banto/admin-core` (`tests/externalUrl.test.ts`). Here:
 *
 * - `capabilities/default.json` allows the opener plugin's `open_url` only,
 *   with a scope, and that scope names exactly `EXTERNAL_URL_SCHEMES`. A
 *   broad permission (`opener:default`, `open-path`, `reveal-item-in-dir`)
 *   added by hand fails this file - `src-tauri` is not compiled in the
 *   frontend CI job, so the JSON is read here.
 * - the binding hands the app's `isTauri` / `invoke` and the app's schemes
 *   to admin-core.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import capability from '../../../src-tauri/capabilities/default.json';

const tauri = vi.hoisted(() => ({ isTauri: false, invoke: vi.fn(async () => undefined) }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauri.invoke }));
vi.mock('./environment', () => ({ isTauri: () => tauri.isTauri }));

import { EXTERNAL_URL_SCHEMES, checkExternalUrl, openExternalUrl } from './openExternal';

type Permission = string | { identifier: string; allow?: unknown; deny?: unknown };

const permissions = capability.permissions as Permission[];
const identifier = (p: Permission) => (typeof p === 'string' ? p : p.identifier);
const openerPermissions = permissions.filter((p) => identifier(p).startsWith('opener:'));

/** `"https:"` -> `"https://*"`, `"mailto:"` -> `"mailto:*"`: the scope entry that covers a scheme and nothing else. */
function scopeUrlFor(scheme: string): string {
	return scheme === 'https:' || scheme === 'http:' ? `${scheme}//*` : `${scheme}*`;
}

describe('capabilities/default.json: the opener plugin', () => {
	it('allows open_url only - no opener:default, open-path or reveal-item-in-dir', () => {
		expect(openerPermissions.map(identifier)).toEqual(['opener:allow-open-url']);
	});

	it('gives open_url a scope (a bare "opener:allow-open-url" string has none)', () => {
		const [permission] = openerPermissions;
		expect(typeof permission).toBe('object');
	});

	it('the scope is exactly the schemes this app opens (EXTERNAL_URL_SCHEMES)', () => {
		const [permission] = openerPermissions;
		if (typeof permission !== 'object') throw new Error('opener:allow-open-url has no scope');
		// Only `{ url }` entries: an entry with `path` would open files, one with
		// `app` would choose the program.
		expect(permission.allow).toEqual(EXTERNAL_URL_SCHEMES.map((s) => ({ url: scopeUrlFor(s) })));
		expect(permission.deny).toBeUndefined();
	});

	it('the template opens https only', () => {
		expect(EXTERNAL_URL_SCHEMES).toEqual(['https:']);
	});
});

describe('openExternalUrl (the binding)', () => {
	const open = vi.fn(() => null);

	beforeEach(() => {
		tauri.isTauri = false;
		tauri.invoke.mockClear();
		open.mockClear();
		vi.stubGlobal('window', { open });
	});
	afterEach(() => {
		vi.unstubAllGlobals();
	});

	it('Tauri: goes to the opener plugin, not window.open', async () => {
		tauri.isTauri = true;
		expect(await openExternalUrl('https://example.com/a')).toEqual({
			ok: true,
			url: 'https://example.com/a'
		});
		expect(tauri.invoke).toHaveBeenCalledWith('plugin:opener|open_url', {
			url: 'https://example.com/a'
		});
		expect(open).not.toHaveBeenCalled();
	});

	it('browser: window.open in a new tab with noopener,noreferrer, no invoke', async () => {
		expect(await openExternalUrl('https://example.com/a')).toEqual({
			ok: true,
			url: 'https://example.com/a'
		});
		expect(open).toHaveBeenCalledWith('https://example.com/a', '_blank', 'noopener,noreferrer');
		expect(tauri.invoke).not.toHaveBeenCalled();
	});

	it.each([
		['http://example.com/', 'scheme-not-allowed'],
		['mailto:someone@example.com', 'scheme-not-allowed'],
		['javascript:alert(1)', 'forbidden-scheme'],
		['file:///C:/a.pdf', 'forbidden-scheme'],
		['//evil.example/', 'invalid-url'],
		['/settings', 'invalid-url']
	])('opens nothing for %j (%s), on either path', async (url, reason) => {
		for (const inTauri of [true, false]) {
			tauri.isTauri = inTauri;
			expect(checkExternalUrl(url)).toEqual({ ok: false, reason });
			expect(await openExternalUrl(url)).toEqual({ ok: false, reason });
		}
		expect(tauri.invoke).not.toHaveBeenCalled();
		expect(open).not.toHaveBeenCalled();
	});
});
