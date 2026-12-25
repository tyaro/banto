/**
 * After a failed open: is it because the server no longer has the worker? That is
 * what a page loaded before the app was updated runs into (the URL holds the
 * `pdfjs-dist` version of that page's bundle), and only a reload helps.
 *
 * pdf.js reports a worker it could not load as a plain `Error` whose text changes
 * between its versions, so the URL is asked instead of reading the message.
 */

/** How long the answer may take before the ordinary notice is shown instead. */
export const WORKER_PROBE_TIMEOUT_MS = 5000;

/**
 * pdf.js's errors about the document itself. They come from a running worker, so
 * the worker is not the problem - even if the server has dropped it since and the
 * browser started it from its cache.
 */
export function isDocumentError(error: unknown): boolean {
	const name = (error as { name?: unknown } | null | undefined)?.name;
	return name === 'InvalidPDFException' || name === 'PasswordException';
}

/**
 * `true` only when the server answers that the file is not there: 404 / 410, or a
 * page (`text/html`) in its place - an SPA fallback (`banto-serve`, Tauri's asset
 * protocol, many static hosts) answers any unknown path with `index.html` and
 * 200. No answer (offline, server stopped, refused by the CSP), another status
 * (401, 500, 503, ...) and a timeout are `false`: they say nothing about an
 * update.
 */
export async function isWorkerMissing(url: string, signal: AbortSignal): Promise<boolean> {
	const request = new AbortController();
	const abort = () => request.abort();
	signal.addEventListener('abort', abort);
	const timer = setTimeout(abort, WORKER_PROBE_TIMEOUT_MS);
	try {
		// Past the HTTP cache: the question is what the server has now.
		const response = await fetch(url, { cache: 'no-store', signal: request.signal });
		if (response.status === 404 || response.status === 410) return true;
		return response.ok && /^\s*text\/html\b/i.test(response.headers.get('content-type') ?? '');
	} catch {
		return false;
	} finally {
		clearTimeout(timer);
		signal.removeEventListener('abort', abort);
		// Only the status and the headers were wanted, not the megabyte behind them.
		request.abort();
	}
}
