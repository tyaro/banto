import { afterEach, describe, expect, it, vi } from 'vitest';
import {
	DEFAULT_EXTERNAL_URL_SCHEMES,
	OPEN_URL_COMMAND,
	checkExternalUrl,
	openExternalUrl
} from '../src/externalUrl';

describe('checkExternalUrl', () => {
	it('accepts https by default and answers the normalised href', () => {
		expect(DEFAULT_EXTERNAL_URL_SCHEMES).toEqual(['https:']);
		expect(checkExternalUrl('https://example.com/parts?id=1#a')).toEqual({
			ok: true,
			url: 'https://example.com/parts?id=1#a'
		});
	});

	it('accepts an upper-case scheme and host, normalised', () => {
		expect(checkExternalUrl('HTTPS://Example.COM/Path')).toEqual({
			ok: true,
			url: 'https://example.com/Path'
		});
	});

	it('drops surrounding whitespace: what is opened is the parsed URL', () => {
		expect(checkExternalUrl('  https://example.com/a \n')).toEqual({
			ok: true,
			url: 'https://example.com/a'
		});
	});

	it.each(['http://example.com/', 'mailto:someone@example.com', 'tel:+81-3-0000-0000'])(
		'refuses %s unless its scheme is allowed',
		(url) => {
			expect(checkExternalUrl(url)).toEqual({ ok: false, reason: 'scheme-not-allowed' });
		}
	);

	it('takes more schemes from allowedSchemes, whatever their case or colon', () => {
		const allowedSchemes = ['https:', 'HTTP', ' mailto: '];
		expect(checkExternalUrl('http://example.com/', { allowedSchemes })).toEqual({
			ok: true,
			url: 'http://example.com/'
		});
		expect(checkExternalUrl('mailto:someone@example.com', { allowedSchemes })).toEqual({
			ok: true,
			url: 'mailto:someone@example.com'
		});
		expect(checkExternalUrl('tel:+81', { allowedSchemes })).toEqual({
			ok: false,
			reason: 'scheme-not-allowed'
		});
	});

	it('allowedSchemes replaces the default: https is refused when not listed', () => {
		expect(checkExternalUrl('https://example.com/', { allowedSchemes: ['mailto:'] })).toEqual({
			ok: false,
			reason: 'scheme-not-allowed'
		});
	});

	it.each([
		'javascript:alert(1)',
		'JavaScript:alert(1)',
		'JAVASCRIPT:alert(1)',
		'  javascript:alert(1)',
		'\u0001javascript:alert(1)',
		'java\tscript:alert(1)',
		'java\nscript:alert(1)',
		'java\r\nscript:alert(1)',
		'javascript://example.com/%0aalert(1)',
		'vbscript:msgbox(1)',
		'data:text/html,<script>alert(1)</script>',
		'DATA:text/html;base64,PHNjcmlwdD4=',
		'blob:https://example.com/0c2f8f6e-0000-4000-8000-000000000000',
		'file:///C:/Windows/System32/calc.exe',
		'FILE://server/share/a.pdf'
	])('always refuses %j', (url) => {
		expect(checkExternalUrl(url)).toEqual({ ok: false, reason: 'forbidden-scheme' });
		// Naming the scheme in allowedSchemes does not open it up.
		const allowedSchemes = ['https:', 'javascript:', 'vbscript:', 'data:', 'blob:', 'file:'];
		expect(checkExternalUrl(url, { allowedSchemes })).toEqual({
			ok: false,
			reason: 'forbidden-scheme'
		});
	});

	it.each([
		'//evil.example/path',
		'/settings',
		'./a.pdf',
		'../a.pdf',
		'a.pdf',
		'example.com',
		'www.example.com/path',
		'?q=1',
		'#top',
		'\\\\server\\share',
		'https://',
		'https:///',
		'',
		'   '
	])('refuses %j: not an absolute URL', (url) => {
		expect(checkExternalUrl(url)).toEqual({ ok: false, reason: 'invalid-url' });
		expect(checkExternalUrl(url, { allowedSchemes: ['https:', 'http:'] })).toEqual({
			ok: false,
			reason: 'invalid-url'
		});
	});

	it.each([undefined, null, 1, {}, new URL('https://example.com/')])(
		'refuses a non-string (%j)',
		(value) => {
			expect(checkExternalUrl(value)).toEqual({ ok: false, reason: 'invalid-url' });
		}
	);

	it('a Windows path parses as a URL with a one-letter scheme, and is refused by the scheme', () => {
		expect(checkExternalUrl('C:\\docs\\a.pdf')).toEqual({
			ok: false,
			reason: 'scheme-not-allowed'
		});
	});
});

describe('openExternalUrl', () => {
	afterEach(() => {
		vi.unstubAllGlobals();
	});

	it('Tauri: invokes the opener plugin with the normalised URL only', async () => {
		const invoke = vi.fn(async () => undefined);
		const open = vi.fn();
		const result = await openExternalUrl(' HTTPS://Example.com/a ', {
			isTauri: () => true,
			invoke,
			open
		});
		expect(result).toEqual({ ok: true, url: 'https://example.com/a' });
		expect(invoke).toHaveBeenCalledTimes(1);
		expect(invoke).toHaveBeenCalledWith(OPEN_URL_COMMAND, { url: 'https://example.com/a' });
		expect(OPEN_URL_COMMAND).toBe('plugin:opener|open_url');
		expect(open).not.toHaveBeenCalled();
	});

	it('browser: opens the normalised URL and never calls invoke', async () => {
		const invoke = vi.fn(async () => undefined);
		const open = vi.fn();
		const result = await openExternalUrl('https://example.com/a', {
			isTauri: () => false,
			invoke,
			open
		});
		expect(result).toEqual({ ok: true, url: 'https://example.com/a' });
		expect(open).toHaveBeenCalledWith('https://example.com/a');
		expect(invoke).not.toHaveBeenCalled();
	});

	it('browser default: window.open in a new tab with noopener,noreferrer', async () => {
		const windowOpen = vi.fn(() => null);
		vi.stubGlobal('window', { open: windowOpen });
		const result = await openExternalUrl('https://example.com/a');
		expect(result).toEqual({ ok: true, url: 'https://example.com/a' });
		expect(windowOpen).toHaveBeenCalledWith(
			'https://example.com/a',
			'_blank',
			'noopener,noreferrer'
		);
	});

	it.each([
		['javascript:alert(1)', 'forbidden-scheme'],
		['file:///etc/passwd', 'forbidden-scheme'],
		['http://example.com/', 'scheme-not-allowed'],
		['//evil.example/', 'invalid-url'],
		['/settings', 'invalid-url']
	])('opens nothing for %j (%s), on either path', async (url, reason) => {
		for (const tauri of [true, false]) {
			const invoke = vi.fn(async () => undefined);
			const open = vi.fn();
			const result = await openExternalUrl(url, { isTauri: () => tauri, invoke, open });
			expect(result).toEqual({ ok: false, reason });
			expect(invoke).not.toHaveBeenCalled();
			expect(open).not.toHaveBeenCalled();
		}
	});

	it('passes allowedSchemes through to the check', async () => {
		const invoke = vi.fn(async () => undefined);
		const result = await openExternalUrl('mailto:someone@example.com', {
			isTauri: () => true,
			invoke,
			allowedSchemes: ['https:', 'mailto:']
		});
		expect(result).toEqual({ ok: true, url: 'mailto:someone@example.com' });
		expect(invoke).toHaveBeenCalledWith(OPEN_URL_COMMAND, { url: 'mailto:someone@example.com' });
	});

	it('Tauri: a rejected invoke (e.g. outside the capability scope) is open-failed, not a throw', async () => {
		const error = new Error('Not allowed to open url https://example.com/');
		const result = await openExternalUrl('https://example.com/', {
			isTauri: () => true,
			invoke: vi.fn(async () => {
				throw error;
			})
		});
		expect(result).toEqual({ ok: false, reason: 'open-failed', error });
	});

	it('browser: a throwing open is open-failed', async () => {
		const error = new Error('blocked');
		const result = await openExternalUrl('https://example.com/', {
			open: () => {
				throw error;
			}
		});
		expect(result).toEqual({ ok: false, reason: 'open-failed', error });
	});

	it('Tauri without invoke is unavailable: it does not fall back to window.open', async () => {
		const open = vi.fn();
		const result = await openExternalUrl('https://example.com/', { isTauri: () => true, open });
		expect(result).toEqual({ ok: false, reason: 'unavailable' });
		expect(open).not.toHaveBeenCalled();
	});

	it('no window (SSR) is unavailable', async () => {
		vi.stubGlobal('window', undefined);
		expect(await openExternalUrl('https://example.com/')).toEqual({
			ok: false,
			reason: 'unavailable'
		});
	});
});
