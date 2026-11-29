import { describe, expect, it, vi } from 'vitest';
// The text rule's cases, shared with the Rust gate (`banto-core`'s
// `check_relative_path` reads the same file).
import fixture from '../../../crates/banto-core/testdata/local-document-paths.json';
import {
	MAX_LOCAL_DOCUMENT_PATH_BYTES,
	OPEN_LOCAL_DOCUMENT_COMMAND,
	checkLocalDocumentPath,
	openLocalDocument
} from '../src/localDocument';

type Case = { path: string; expect: 'ok' | 'invalid-path' | 'not-pdf' };
const cases = fixture.cases as Case[];

describe('checkLocalDocumentPath', () => {
	it('the shared fixture still has its cases', () => {
		expect(cases.length).toBeGreaterThan(80);
		for (const expected of ['ok', 'invalid-path', 'not-pdf']) {
			expect(cases.some((c) => c.expect === expected)).toBe(true);
		}
	});

	it.each(cases)('$expect for $path (same answer as the Rust rule)', ({ path, expect: want }) => {
		const got = checkLocalDocumentPath(path);
		expect(got.ok ? 'ok' : got.reason).toBe(want);
		if (got.ok) expect(got.path).toBe(path);
	});

	it.each([undefined, null, 1, {}, ['a.pdf'], new String('a.pdf')])(
		'refuses a non-string (%j)',
		(value) => {
			expect(checkLocalDocumentPath(value)).toEqual({ ok: false, reason: 'invalid-path' });
		}
	);

	it('refuses a path over the byte limit, counted in UTF-8', () => {
		const ascii = `${'a'.repeat(MAX_LOCAL_DOCUMENT_PATH_BYTES - 4)}.pdf`;
		expect(checkLocalDocumentPath(ascii).ok).toBe(true);
		expect(checkLocalDocumentPath(`a${ascii}`)).toEqual({ ok: false, reason: 'invalid-path' });
		// 3 bytes per character: under the limit in characters, over it in bytes.
		const wide = `${'あ'.repeat(400)}.pdf`;
		expect(wide.length).toBeLessThan(MAX_LOCAL_DOCUMENT_PATH_BYTES);
		expect(checkLocalDocumentPath(wide)).toEqual({ ok: false, reason: 'invalid-path' });
	});

	it('does not decode percent-encoding: the text is passed on as it is', () => {
		// `%2e%2e` is a folder literally named so; the Rust side finds no such
		// folder. It is never turned into `..` on either side.
		expect(checkLocalDocumentPath('%2e%2e/secret.pdf')).toEqual({
			ok: true,
			path: '%2e%2e/secret.pdf'
		});
	});
});

describe('openLocalDocument', () => {
	// `rest` rather than a default value: `undefined` is one of the answers tested.
	const tauri = (...answer: [unknown?]) => ({
		isTauri: () => true,
		invoke: vi.fn(async () => (answer.length === 0 ? { result: 'opened' } : answer[0]))
	});

	it('Tauri: asks the command with the checked path', async () => {
		const options = tauri();
		expect(await openLocalDocument('manuals/pump.pdf', options)).toEqual({
			ok: true,
			path: 'manuals/pump.pdf'
		});
		expect(options.invoke).toHaveBeenCalledTimes(1);
		expect(options.invoke).toHaveBeenCalledWith(OPEN_LOCAL_DOCUMENT_COMMAND, {
			path: 'manuals/pump.pdf'
		});
		expect(OPEN_LOCAL_DOCUMENT_COMMAND).toBe('local_document_open');
	});

	it('Tauri: an app that named the command differently passes it', async () => {
		const options = { ...tauri(), command: 'my_document_open' };
		await openLocalDocument('a.pdf', options);
		expect(options.invoke).toHaveBeenCalledWith('my_document_open', { path: 'a.pdf' });
	});

	it.each(cases.filter((c) => c.expect !== 'ok'))(
		'asks nothing for a refused path ($path)',
		async ({ path, expect: want }) => {
			const options = tauri();
			expect(await openLocalDocument(path, options)).toEqual({ ok: false, reason: want });
			expect(options.invoke).not.toHaveBeenCalled();
		}
	);

	it.each([
		'not-configured',
		'root-unavailable',
		'not-found',
		'not-pdf',
		'too-large',
		'invalid-path'
	])('Tauri: the command\'s refusal "%s" comes back as the reason', async (code) => {
		expect(await openLocalDocument('a.pdf', tauri({ result: code }))).toEqual({
			ok: false,
			reason: code
		});
	});

	it.each([undefined, null, 'opened', {}, { result: 'something-new' }, { result: 1 }])(
		'Tauri: an answer it does not know (%j) is open-failed, not success',
		async (answer) => {
			expect(await openLocalDocument('a.pdf', tauri(answer))).toEqual({
				ok: false,
				reason: 'open-failed',
				error: answer
			});
		}
	);

	it('Tauri: a rejected invoke (no session, an older app without the command) is open-failed', async () => {
		const error = { code: 'unauthorized' };
		const options = {
			isTauri: () => true,
			invoke: vi.fn(async () => {
				throw error;
			})
		};
		expect(await openLocalDocument('a.pdf', options)).toEqual({
			ok: false,
			reason: 'open-failed',
			error
		});
	});

	it('a browser: unavailable, and nothing is asked', async () => {
		const invoke = vi.fn(async () => ({ result: 'opened' }));
		expect(await openLocalDocument('a.pdf')).toEqual({ ok: false, reason: 'unavailable' });
		expect(await openLocalDocument('a.pdf', { isTauri: () => false, invoke })).toEqual({
			ok: false,
			reason: 'unavailable'
		});
		expect(invoke).not.toHaveBeenCalled();
	});

	it('Tauri without an invoke: unavailable', async () => {
		expect(await openLocalDocument('a.pdf', { isTauri: () => true })).toEqual({
			ok: false,
			reason: 'unavailable'
		});
	});

	it('a browser still answers the path refusal first', async () => {
		expect(await openLocalDocument('../a.pdf')).toEqual({ ok: false, reason: 'invalid-path' });
		expect(await openLocalDocument('a.txt')).toEqual({ ok: false, reason: 'not-pdf' });
	});
});
