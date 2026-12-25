import { afterEach, describe, expect, it, vi } from 'vitest';
import { WORKER_PROBE_TIMEOUT_MS, isDocumentError, isWorkerMissing } from '../src/workerProbe';

afterEach(() => {
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

const answer = (status: number, type: string) =>
	vi.fn(async () => new Response('x', { status, headers: { 'content-type': type } }));
/** A server that never answers; rejects only when aborted, as `fetch` does. */
const silent = () =>
	vi.fn(
		(_url: string, init: RequestInit) =>
			new Promise<Response>((_resolve, reject) => {
				init.signal?.addEventListener('abort', () => reject(new Error('aborted')));
			})
	);
const probe = () => isWorkerMissing('/pdfjs/1.0.0/w.mjs', new AbortController().signal);

describe('isWorkerMissing', () => {
	it.each([
		[404, 'text/plain'],
		[410, 'text/plain'],
		[200, 'text/html; charset=utf-8']
	])('says missing for %i %s', async (status, type) => {
		vi.stubGlobal('fetch', answer(status, type));
		expect(await probe()).toBe(true);
	});

	it.each([
		[200, 'text/javascript; charset=utf-8'],
		[200, 'application/javascript'],
		// A wrong MIME type is a deployment mistake: a reload would not help.
		[200, 'application/octet-stream'],
		[401, 'application/json'],
		[500, 'text/html'],
		[503, 'text/html']
	])('does not say missing for %i %s', async (status, type) => {
		vi.stubGlobal('fetch', answer(status, type));
		expect(await probe()).toBe(false);
	});

	it('asks the server past the cache and does not download the body', async () => {
		const fetch = answer(200, 'text/javascript');
		vi.stubGlobal('fetch', fetch);
		await probe();
		const [url, init] = fetch.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/pdfjs/1.0.0/w.mjs');
		expect(init.cache).toBe('no-store');
		expect(init.signal?.aborted).toBe(true);
	});

	it('does not say missing when the request fails', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => {
				throw new TypeError('Failed to fetch');
			})
		);
		expect(await probe()).toBe(false);
	});

	it('gives up after a while, and when the caller does', async () => {
		vi.useFakeTimers();
		vi.stubGlobal('fetch', silent());
		const timed = probe();
		await vi.advanceTimersByTimeAsync(WORKER_PROBE_TIMEOUT_MS);
		expect(await timed).toBe(false);

		const caller = new AbortController();
		const aborted = isWorkerMissing('/w.mjs', caller.signal);
		caller.abort();
		expect(await aborted).toBe(false);
	});
});

describe('isDocumentError', () => {
	it('knows the errors pdf.js has about the document', () => {
		const named = (name: string) => Object.assign(new Error('x'), { name });
		expect(isDocumentError(named('InvalidPDFException'))).toBe(true);
		expect(isDocumentError(named('PasswordException'))).toBe(true);
		expect(isDocumentError(new Error('Setting up fake worker failed: "x".'))).toBe(false);
		expect(isDocumentError(undefined)).toBe(false);
	});
});
