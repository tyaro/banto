/**
 * `HttpDataProvider`/`HttpAuthProvider` (spec §3.2, §3.3, §11.1): map
 * `DataProvider`/`AuthProvider` calls onto `fetch()` against
 * `admin-template-core::rest`'s route table, so a LAN browser client talks
 * to the exact same service layer/DB the Tauri webview does.
 *
 * Route table (`apps/admin-template/core/src/rest.rs`'s doc comment is the
 * source of truth):
 * - `getList`   -> `POST {base}/api/{resource}/list` with `ListParams` body
 * - `getOne`    -> `GET {base}/api/{resource}/{id}`
 * - `create`    -> `POST {base}/api/{resource}` with the values body
 * - `update`    -> `PUT {base}/api/{resource}/{id}` with the values body
 * - `deleteOne` -> `DELETE {base}/api/{resource}/{id}`, expects `204`
 *   (`?version=N` when `options.version` is given, Issue #638). The answer's
 *   `X-Banto-Trash-Id` header, when it is a positive integer, goes to
 *   `options.onTrashed` (Issue #1361)
 * - `deleteMany` -> `POST {base}/api/{resource}/bulk-delete` with the target
 *   body, answers `{ deleted }` (Issue #713; plus `trashIds` from a resource
 *   with the trash, Issue #1361)
 * - `updateMany` -> `POST {base}/api/{resource}/bulk-update` with the request
 *   body, answers `{ updated, unchanged }` (Issue #1362)
 * - `restoreMany` -> `POST {base}/api/{resource}/restore` with `{ trashIds }`,
 *   answers `{ restored }` (Issue #1361)
 *
 * Every request carries `X-Banto-Client: banto` (spec §11.2's CSRF
 * mitigation, `banto_server::csrf`) and, once logged in,
 * `Authorization: Bearer <token>`. No dependency on `@tauri-apps/api` or any
 * particular fetch global - both are injectable so this module (and its
 * tests) run with a mocked `fetchFn` and no real network.
 */
import type {
	AuthOperationResult,
	AuthProvider,
	CredentialRevision,
	DataProvider,
	DeleteManyResult,
	DeleteManyTarget,
	DeleteOneOptions,
	Identity,
	IdentityLinkReading,
	RestoreManyResult,
	UpdateManyRequest,
	UpdateManyResult,
	IdentityRefusalKind,
	ResolvedAuth,
	UserManagement
} from '../provider';
import { identityRefusalKind, parseUserManagement } from '../provider';
import type { ListParams, ListResult } from '../types';
import { ProviderError, StaleAnswerError, type ErrorBody, type NetworkFailure } from '../errors';
import { adminCoreMessage } from '../messages';
import { updateManyAnswer, updateManyFailure } from './updateManyAnswer';

const CLIENT_HEADER_NAME = 'X-Banto-Client';
const CLIENT_HEADER_VALUE = 'banto';

const ERROR_KINDS = new Set([
	'not_found',
	'validation',
	'bad_request',
	'unauthorized',
	'forbidden',
	'conflict',
	'storage',
	'other'
]);

/** Type guard: does `value` look like a wire `ErrorBody` (spec §10/§11.1)? */
function isErrorBody(value: unknown): value is ErrorBody {
	if (typeof value !== 'object' || value === null) return false;
	const kind = (value as { kind?: unknown }).kind;
	return typeof kind === 'string' && ERROR_KINDS.has(kind);
}

/** Parse a non-2xx `Response` into a `ProviderError`; an unparseable body maps to `kind: 'other'` with the HTTP status line. */
async function errorFromResponse(response: Response): Promise<ProviderError> {
	let body: unknown;
	try {
		body = await response.json();
	} catch (error) {
		// An abort while reading is the request's own timeout / caller abort,
		// not "an unparseable body": let `guardedFetch` classify it.
		if (isAbortError(error)) throw error;
		return new ProviderError({
			kind: 'other',
			message: `${response.status} ${response.statusText}`
		});
	}
	if (isErrorBody(body)) return new ProviderError(body);
	return new ProviderError({ kind: 'other', message: `${response.status} ${response.statusText}` });
}

/**
 * The text of a login the server refused with a non-2xx (`POST
 * /api/auth/login`'s `429` / `503`). Like `errorFromResponse`, but a body
 * whose `kind` this build does not know still gives its own `message`: an
 * app that shares its users (ADR-0042) answers `503` with
 * `identity_unreachable` / `identity_unverified`, and the login screen must
 * show the server's words, not `503 Service Unavailable`. Those kinds are
 * NOT `ErrorBody` kinds (a new one would break every consumer's exhaustive
 * `switch (body.kind)`), so they are read here only.
 */
async function loginRefusal(
	response: Response
): Promise<{ error: string; errorKind?: IdentityRefusalKind }> {
	const fallback = `${response.status} ${response.statusText}`;
	let body: unknown;
	try {
		body = await response.json();
	} catch {
		return { error: fallback };
	}
	if (isErrorBody(body)) return { error: new ProviderError(body).message };
	if (typeof body === 'object' && body !== null) {
		const { kind, message } = body as { kind?: unknown; message?: unknown };
		if (typeof kind === 'string' && typeof message === 'string' && message !== '') {
			// Stage B5c: the two kinds a joining app answers with are handed on
			// (`errorKind`), so the login screen can word them itself.
			const errorKind = identityRefusalKind(kind);
			return errorKind ? { error: message, errorKind } : { error: message };
		}
	}
	return { error: fallback };
}

/** The server never answered (Issue #637): same body as ever, marked `networkFailure`. */
function networkError(failure: NetworkFailure = 'network'): ProviderError {
	return new ProviderError(
		{ kind: 'other', message: adminCoreMessage('networkError') },
		{ networkFailure: failure }
	);
}

/**
 * The caller aborted the request itself (`resolve({ signal })`): the same
 * body a failed `resolve()` always had, but NOT marked as a network failure
 * - nothing was learned about the connection.
 */
function callerAbortedError(): ProviderError {
	return new ProviderError({ kind: 'other', message: adminCoreMessage('networkError') });
}

/** Default deadline of a `createHttpDataProvider` request (Issue #637). */
export const DEFAULT_REQUEST_TIMEOUT_MS = 20_000;

/**
 * Default deadline of `identityLink()`: above what the server waits for the
 * issuer's re-check (10 s x 4 round trips = 40 s) and a little above the
 * monitor's own 50 s, so the monitor's deadline decides first.
 */
export const DEFAULT_IDENTITY_LINK_HTTP_TIMEOUT_MS = 55_000;

/**
 * What one request learned about the connection (Issue #637), reported to
 * `onRequestResult`. `ok: true` - the server answered, whatever the status
 * (a `4xx`/`5xx` is still an answer). `ok: false` - it never did
 * (`failure` says why). `startedAt` is `Date.now()` when the request was
 * sent, so a listener can discard an answer older than what it already
 * knows (`createConnectionMonitor` does). A request the caller aborted is
 * not reported.
 */
export type HttpRequestResult =
	{ ok: true; startedAt: number } | { ok: false; failure: NetworkFailure; startedAt: number };

interface GuardOptions {
	/** `<= 0`, `NaN` or `Infinity` disables the deadline. */
	timeoutMs: number;
	/** The caller's own signal: aborting it aborts the request too, unmarked and unreported. */
	signal?: AbortSignal;
	onResult?: (result: HttpRequestResult) => void;
}

function isAbortError(error: unknown): boolean {
	return (
		typeof error === 'object' &&
		error !== null &&
		(error as { name?: unknown }).name === 'AbortError'
	);
}

function report(onResult: GuardOptions['onResult'], result: HttpRequestResult): void {
	if (!onResult) return;
	try {
		onResult(result);
	} catch {
		// A listener must not turn the request's own outcome into its error.
	}
}

/**
 * `fetchFn(url, init)` followed by `read(response)` under one deadline
 * (Issue #637). The deadline covers the body too: a server that sends
 * headers and then stalls is as unreachable as one that never answers.
 *
 * Abort precedence: whichever of the deadline and the caller's signal fired
 * FIRST decides - `'timeout'` becomes `networkError('timeout')` (reported),
 * the caller's becomes `callerAbortedError()` (not reported). Combining the
 * two does not use `AbortSignal.any` (missing from older WebViews/Safari):
 * the caller's signal is forwarded to an own `AbortController` by a
 * listener that is removed when the request settles. With the deadline off,
 * `init` is passed through unchanged (its own `signal`, if any, included).
 *
 * `read` errors pass through unchanged and count as "the server answered",
 * except an `AbortError` raised by this request's own abort while reading.
 */
async function guardedFetch<T>(
	fetchFn: typeof fetch,
	url: string,
	init: globalThis.RequestInit,
	guard: GuardOptions,
	read: (response: Response) => Promise<T>
): Promise<T> {
	const startedAt = Date.now();
	const external = guard.signal;
	let abortedBy: 'timeout' | 'caller' | null = null;
	let effectiveInit = init;
	let cleanup = (): void => {};
	if (guard.timeoutMs > 0 && Number.isFinite(guard.timeoutMs)) {
		const controller = new AbortController();
		const abort = (by: 'timeout' | 'caller'): void => {
			if (abortedBy === null) abortedBy = by;
			controller.abort();
		};
		const timer = setTimeout(() => abort('timeout'), guard.timeoutMs);
		const onExternalAbort = (): void => abort('caller');
		if (external?.aborted) abort('caller');
		else external?.addEventListener('abort', onExternalAbort, { once: true });
		effectiveInit = { ...init, signal: controller.signal };
		cleanup = () => {
			clearTimeout(timer);
			external?.removeEventListener('abort', onExternalAbort);
		};
	}
	const abortCause = (): 'timeout' | 'caller' | null =>
		abortedBy ?? (external?.aborted ? 'caller' : null);

	try {
		let response: Response;
		try {
			response = await fetchFn(url, effectiveInit);
		} catch {
			const cause = abortCause();
			if (cause === 'caller') throw callerAbortedError();
			const failure: NetworkFailure = cause === 'timeout' ? 'timeout' : 'network';
			report(guard.onResult, { ok: false, failure, startedAt });
			throw networkError(failure);
		}
		try {
			const value = await read(response);
			report(guard.onResult, { ok: true, startedAt });
			return value;
		} catch (error) {
			// Only the abort itself is re-labelled: anything else `read` threw
			// (a `StaleAnswerError`, a malformed JSON body) is its own answer.
			const cause = isAbortError(error) ? abortCause() : null;
			if (cause === 'caller') throw callerAbortedError();
			if (cause === 'timeout') {
				report(guard.onResult, { ok: false, failure: 'timeout', startedAt });
				throw networkError('timeout');
			}
			report(guard.onResult, { ok: true, startedAt });
			throw error;
		}
	} finally {
		cleanup();
	}
}

/**
 * `POST /api/auth/change-password` responds `422` with
 * `{kind:'validation',field_errors}` for bad input (spec §8.2, same
 * convention as `items_create`'s validation errors).
 * `changePassword` below surfaces the FIRST field error's message as a plain
 * `{success:false,error}` result instead of throwing, matching
 * `createTauriAuthProvider`'s equivalent mapping.
 */
function firstValidationMessage(err: ProviderError): string {
	if (err.body.kind === 'validation' && err.body.field_errors.length > 0) {
		return err.body.field_errors[0].message;
	}
	return err.message;
}

function headersFor(token: string | null, hasBody: boolean): Record<string, string> {
	const headers: Record<string, string> = { [CLIENT_HEADER_NAME]: CLIENT_HEADER_VALUE };
	if (hasBody) headers['Content-Type'] = 'application/json';
	if (token) headers.Authorization = `Bearer ${token}`;
	return headers;
}

export interface HttpDataProviderOptions {
	/** Prefixed to every request path, e.g. `http://192.168.1.5:8721`. Defaults to `''` (same-origin). */
	baseUrl?: string;
	/** Shares the bearer token with whichever `AuthProvider` logged in (typically `createHttpAuthProvider`'s `getToken`). */
	getToken: () => string | null;
	fetchFn?: typeof fetch;
	/**
	 * Deadline of each request, body included (Issue #637). Default
	 * `DEFAULT_REQUEST_TIMEOUT_MS` (20 s); `0` disables it. On expiry the
	 * request rejects with a `ProviderError` whose `networkFailure` is
	 * `'timeout'` (`isNetworkError` is true).
	 */
	timeoutMs?: number;
	/**
	 * Hears what each request learned about the connection (Issue #637) -
	 * e.g. `createConnectionMonitor().reportRequest`. The provider knows
	 * nothing about who listens. Must not throw (a throw is swallowed).
	 */
	onRequestResult?: (result: HttpRequestResult) => void;
}

interface RequestInit {
	method: string;
	body?: unknown;
	/** `deleteOne` expects `204 No Content`: skip `response.json()` and resolve `undefined`. */
	expectNoContent?: boolean;
	/** With `expectNoContent`: sees the successful response (its headers). A throw is swallowed. */
	onNoContent?: (response: Response) => void;
	/** Sees the status of an answer that is not a 2xx, before its body is read. */
	onRefused?: (status: number) => void;
}

/** The header a `204` delete carries when the record went to the trash (`TRASH_ID_HEADER`, Issue #1361). */
const TRASH_ID_HEADER = 'X-Banto-Trash-Id';

/**
 * The trash id of a delete's answer, or `null`: no header (a resource without
 * the trash, an older server, a cross-origin answer that does not expose it)
 * or anything but a positive integer in plain digits.
 */
function trashIdOf(response: Response): number | null {
	const raw = response.headers?.get(TRASH_ID_HEADER);
	if (typeof raw !== 'string' || !/^[1-9][0-9]*$/.test(raw.trim())) return null;
	const id = Number(raw.trim());
	return Number.isSafeInteger(id) ? id : null;
}

/** `DataProvider` backed by `fetch()` against the embedded REST server (spec §11.1). */
export function createHttpDataProvider(options: HttpDataProviderOptions): DataProvider {
	const baseUrl = options.baseUrl ?? '';
	const fetchFn = options.fetchFn ?? fetch;
	const timeoutMs = options.timeoutMs ?? DEFAULT_REQUEST_TIMEOUT_MS;

	async function request<T>(path: string, init: RequestInit): Promise<T> {
		const hasBody = init.body !== undefined;
		return guardedFetch(
			fetchFn,
			`${baseUrl}${path}`,
			{
				method: init.method,
				headers: headersFor(options.getToken(), hasBody),
				body: hasBody ? JSON.stringify(init.body) : undefined
			},
			{ timeoutMs, onResult: options.onRequestResult },
			async (response) => {
				if (!response.ok) {
					init.onRefused?.(response.status);
					throw await errorFromResponse(response);
				}
				if (init.expectNoContent) {
					try {
						init.onNoContent?.(response);
					} catch {
						// The request has succeeded: what a listener does with the
						// answer cannot fail it.
					}
					return undefined as T;
				}
				return (await response.json()) as T;
			}
		);
	}

	return {
		getList<T>(resource: string, params: ListParams): Promise<ListResult<T>> {
			return request<ListResult<T>>(`/api/${resource}/list`, { method: 'POST', body: params });
		},

		getOne<T>(resource: string, id: string | number): Promise<T> {
			return request<T>(`/api/${resource}/${id}`, { method: 'GET' });
		},

		create<T>(resource: string, values: Record<string, unknown>): Promise<T> {
			return request<T>(`/api/${resource}`, { method: 'POST', body: values });
		},

		update<T>(resource: string, id: string | number, values: Record<string, unknown>): Promise<T> {
			return request<T>(`/api/${resource}/${id}`, { method: 'PUT', body: values });
		},

		deleteOne(resource: string, id: string | number, options?: DeleteOneOptions): Promise<void> {
			const version = options?.version;
			const query = version === undefined ? '' : `?version=${encodeURIComponent(String(version))}`;
			return request<void>(`/api/${resource}/${id}${query}`, {
				method: 'DELETE',
				expectNoContent: true,
				onNoContent: (response) => {
					const onTrashed = options?.onTrashed;
					if (!onTrashed) return;
					const trashId = trashIdOf(response);
					if (trashId !== null) onTrashed(trashId);
				}
			});
		},

		// Issue #713: a POST, not a DELETE with a body (some clients/proxies
		// drop one). A resource whose server has no such route answers 404/405.
		deleteMany(resource: string, target: DeleteManyTarget): Promise<DeleteManyResult> {
			return request<DeleteManyResult>(`/api/${resource}/bulk-delete`, {
				method: 'POST',
				body: target
			});
		},

		// Issue #1362. A resource whose server has no such route answers 404/405.
		async updateMany(resource: string, body: UpdateManyRequest): Promise<UpdateManyResult> {
			const sent = body.items.length;
			let answer: unknown;
			let refused: number | undefined;
			try {
				answer = await request<unknown>(`/api/${resource}/bulk-update`, {
					method: 'POST',
					body,
					onRefused: (status) => (refused = status)
				});
			} catch (error) {
				// Also a 2xx whose body is not JSON (the parser's own error).
				throw updateManyFailure(error, refused);
			}
			return updateManyAnswer(answer, sent);
		},

		// Issue #1361. A resource whose server has no such route answers 404/405.
		restoreMany(resource: string, trashIds: number[]): Promise<RestoreManyResult> {
			return request<RestoreManyResult>(`/api/${resource}/restore`, {
				method: 'POST',
				body: { trashIds }
			});
		}
	};
}

export interface HttpAuthProviderOptions {
	baseUrl?: string;
	fetchFn?: typeof fetch;
	/**
	 * Web storage key the bearer token is kept under (`sessionStorage`, or
	 * `localStorage` with Remember me). Default `'banto.auth.token'`. Not used
	 * with `storage: 'memory'`.
	 */
	storageKey?: string;
	/**
	 * Where the bearer token is kept (Issue #838). A closed choice - the
	 * compare-and-set of #260 relies on how the provider itself reads and
	 * hears about its store, so the store is not injectable.
	 * - `'web'` (default): `sessionStorage`, or `localStorage` with Remember
	 *   me, under `storageKey`; other tabs' changes arrive as `storage` events.
	 * - `'memory'`: a variable inside this provider only. `localStorage` and
	 *   `sessionStorage` are never read or written and no `storage` listener
	 *   is added, so the token is gone on reload and is not shared with other
	 *   tabs or with another app on the same origin. `login()` always sends
	 *   `remember: false` (a `remember: true` is not an error - it is just not
	 *   honoured), so the server does not keep a long-lived session for a
	 *   token this document forgets on reload.
	 */
	storage?: 'web' | 'memory';
	/**
	 * Deadline of `resolve()`'s request (Issue #637). Default `0` (off): the
	 * `SessionController` already gives every probe its own deadline and
	 * aborts it through `resolve({ signal })`. A positive value combines
	 * with that signal (whichever fires first decides, as in
	 * `HttpDataProviderOptions.timeoutMs`).
	 */
	resolveTimeoutMs?: number;
	/**
	 * Hears what `resolve()`'s request learned about the connection (Issue
	 * #637), as `HttpDataProviderOptions.onRequestResult`. Only `resolve()`
	 * reports: it is the session check the controller repeats while the
	 * server cannot answer, and its `401` is an answer too. A `resolve()`
	 * without a stored token sends nothing and reports nothing.
	 */
	onRequestResult?: (result: HttpRequestResult) => void;
	/**
	 * Deadline of `identityLink()`'s request, body included (ADR-0042 stage
	 * B5c). Default `DEFAULT_IDENTITY_LINK_HTTP_TIMEOUT_MS` (55 s); `<= 0`
	 * turns it off. It combines with the caller's `signal` (whichever fires
	 * first decides): `createIdentityLinkMonitor` aborts a read after its own
	 * deadline (50 s), which fires first, and this one is for a caller that
	 * passes no signal. Both sit above what the server waits for the issuer's
	 * re-check (`request_timeout` 10 s x 4 = 40 s by default): if the app
	 * changed `request_timeout`, change this and the monitor's `timeoutMs`
	 * with it.
	 */
	identityLinkTimeoutMs?: number;
}

const DEFAULT_STORAGE_KEY = 'banto.auth.token';

/** `LoginResult.error` when a login was superseded (Issue #260). */

/** Does `value` look like a wire `Identity` (`GET /api/auth/identity`'s 200 body)? */
function isIdentity(value: unknown): value is Identity {
	if (typeof value !== 'object' || value === null) return false;
	const { id, name } = value as { id?: unknown; name?: unknown };
	return typeof id === 'string' && typeof name === 'string';
}

/** What `createHttpAuthProvider` returns: an `AuthProvider` whose token can be read and whose `identityLink` is always there. */
export type HttpAuthProvider = AuthProvider & {
	getToken(): string | null;
	identityLink(options?: { signal?: AbortSignal }): Promise<IdentityLinkReading>;
};

/**
 * `AuthProvider` backed by `fetch()` against `/api/auth/*` (spec §11.1/
 * §11.2/M11). The bearer token returned by a successful login is normally
 * kept in `sessionStorage` (cleared on logout, and when `resolve()` confirms
 * the session invalid - a `401` or a `200 null`, Issue #241 - so a
 * stale/revoked token does not linger in storage). When
 * `login()`'s `params.remember` is `true` (spec M11 "LAN Remember me"), the
 * token is kept in `localStorage` instead, so it survives a browser/tab
 * restart - `getToken()` checks `localStorage` first, then falls back to
 * `sessionStorage`, and `setToken()` always clears whichever storage it did
 * NOT just write to, so a token never ends up duplicated in both at once.
 * The returned object exposes `getToken()` beyond the plain `AuthProvider`
 * interface so `createHttpDataProvider`/`createSseEventProvider` can share
 * the same token without a second source of truth.
 *
 * Issue #838: with `storage: 'memory'` the token lives in a variable of this
 * provider instead - web storage is never touched and no `storage` listener
 * is added. Everything below works the same within the one document; there
 * is no cross-tab part.
 *
 * Issue #260 (docs/design/session-controller-design.md §5.2): the provider keeps a
 * `credentialRevision()` - an in-memory counter that advances on every
 * change it makes to the stored token and on every cross-tab `storage`
 * event for `storageKey` - and:
 * - `resolve()` answers the session with ONE `GET /api/auth/identity`;
 * - every token write is compare-and-set against the revision the
 *   operation started from (`login`/`logout`, and
 *   `enterGrant`'s `expectRevision`, #259) AND the stored token read
 *   when it started (PR #264 review P2: another tab's write is visible in
 *   `localStorage` before its `storage` event advances the revision here) -
 *   an operation overtaken by another login/logout (here or in another tab)
 *   writes nothing;
 * - `onCredentialChanged` listeners hear every revision change except
 *   `resolve()`'s own clearing, which its answer carries instead.
 */
export function createHttpAuthProvider(options: HttpAuthProviderOptions = {}): HttpAuthProvider {
	return buildHttpAuthProvider(options).provider;
}

/**
 * Internal (not exported from the package): {@link createHttpAuthProvider}
 * plus `adoptToken`, the one way a token enters the provider from outside a
 * login / grant of its own. Only `createPanelSessionAuthProvider`
 * (`panelSession.ts`, Issue #1128) uses it, with `storage: 'memory'`: the
 * token a panel window is handed by the main window. `adoptToken` replaces
 * (or, with `null`, drops) the held token, advances the revision and tells
 * the `onCredentialChanged` listeners when the token actually changed, and
 * answers whether it did. An operation in flight is overtaken like by any
 * other credential change (its compare-and-set no longer matches).
 */
export function buildHttpAuthProvider(options: HttpAuthProviderOptions = {}): {
	provider: HttpAuthProvider;
	adoptToken(token: string | null): boolean;
} {
	const baseUrl = options.baseUrl ?? '';
	const fetchFn = options.fetchFn ?? fetch;
	const storageKey = options.storageKey ?? DEFAULT_STORAGE_KEY;
	// A closed choice (Issue #838): only a missing `storage` means `'web'`. A
	// typo or an explicit `null` (from JS or a JSON config) must not silently
	// fall back to writing the token to web storage.
	const storage: unknown = options.storage === undefined ? 'web' : options.storage;
	if (storage !== 'web' && storage !== 'memory') {
		throw new Error(`createHttpAuthProvider: unknown storage ${JSON.stringify(storage)}`);
	}
	const inMemory = storage === 'memory';
	/** The token with `storage: 'memory'` (Issue #838). Unused with `'web'`. */
	let memoryToken: string | null = null;

	/** The revision counter (I-23): `${counter}.0` is the opaque value handed out. */
	let counter = 0;
	const listeners = new Set<() => void>();
	/**
	 * The token `resolve()` last confirmed a session for, and the revision it
	 * answered with. Another tab can replace the shared token before its
	 * `storage` event moves the revision here; comparing the token as well
	 * tells (`changePassword`'s `expectRevision`).
	 */
	let confirmed: { revision: CredentialRevision; token: string } | null = null;

	function revisionOf(value: number): CredentialRevision {
		return `${value}.0` as CredentialRevision;
	}

	function emitCredentialChanged(): void {
		for (const listener of [...listeners]) listener();
	}

	// Another tab changed the shared (Remember me) token (#257): only events
	// for this provider's key count - `key === null` is `localStorage.clear()`,
	// which removes it too. Not reported for this tab's own writes (browsers
	// fire `storage` only in OTHER documents). `'memory'` shares nothing with
	// other tabs, so it does not listen (Issue #838).
	if (!inMemory && typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
		window.addEventListener('storage', (event) => {
			const key = (event as { key?: string | null }).key;
			if (key !== storageKey && key !== null) return;
			counter += 1;
			emitCredentialChanged();
		});
	}

	function getToken(): string | null {
		if (inMemory) return memoryToken;
		return localStorage.getItem(storageKey) ?? sessionStorage.getItem(storageKey);
	}

	/** `remember` picks the storage a non-null `token` is written to; a `null` token clears BOTH storages regardless of `remember` (logout/expiry must never leave a stale copy behind in the other one). With `storage: 'memory'` there is one place and `remember` means nothing. */
	function setToken(token: string | null, remember = false): void {
		if (inMemory) {
			memoryToken = token || null;
			return;
		}
		if (token) {
			if (remember) {
				localStorage.setItem(storageKey, token);
				sessionStorage.removeItem(storageKey);
			} else {
				sessionStorage.setItem(storageKey, token);
				localStorage.removeItem(storageKey);
			}
		} else {
			localStorage.removeItem(storageKey);
			sessionStorage.removeItem(storageKey);
		}
	}

	/**
	 * `setToken` and advance the revision if the stored token actually
	 * changed. Returns whether it did. Callers decide whether to notify.
	 */
	function writeToken(token: string | null, remember = false): boolean {
		const before = getToken();
		setToken(token, remember);
		if (getToken() === before) return false;
		counter += 1;
		return true;
	}

	/** What a token-writing operation compares against when it writes. */
	interface OperationStart {
		revision: CredentialRevision;
		/** `getToken()` when the operation started. */
		token: string | null;
	}

	/**
	 * Record an operation's start: the revision (or the caller's
	 * `expectRevision`) and the stored token, both read NOW.
	 */
	function startOperation(expectRevision?: CredentialRevision): OperationStart {
		return { revision: expectRevision ?? revisionOf(counter), token: getToken() };
	}

	/**
	 * Compare-and-set write (Issue #260, I-7): store `token` only while the
	 * revision is still the start's AND the stored token is still the one
	 * read at the start, and notify when the stored token changed. Returns
	 * whether both matched.
	 *
	 * The token condition (PR #264 review P2) closes the window in which
	 * another tab already rewrote the shared `localStorage` token but its
	 * `storage` event (which is what advances the revision here) has not
	 * been delivered yet: the revision alone would still match and this
	 * stale operation would overwrite - or, for a logout, delete - the other
	 * tab's token.
	 */
	function writeTokenIfUnchanged(
		start: OperationStart,
		token: string | null,
		remember = false
	): boolean {
		if (revisionOf(counter) !== start.revision) return false;
		if (getToken() !== start.token) return false;
		if (writeToken(token, remember)) emitCredentialChanged();
		return true;
	}

	function headers(hasBody: boolean): Record<string, string> {
		return headersFor(getToken(), hasBody);
	}

	/**
	 * Clear the stored token only if it is still `token` (compare-and-clear).
	 * A confirmation that arrives after the user logged in again must not wipe
	 * the NEW token - the answer is about the token that was checked. Returns
	 * whether it cleared (the revision then advanced).
	 */
	function clearTokenIfCurrent(token: string): boolean {
		if (getToken() !== token) return false;
		return writeToken(null);
	}

	function adoptToken(token: string | null): boolean {
		if (!writeToken(token)) return false;
		emitCredentialChanged();
		return true;
	}

	const provider: HttpAuthProvider = {
		async login(params: Record<string, unknown>): Promise<AuthOperationResult> {
			const start = startOperation();
			// Issue #838: `remember` also selects the server's session lifetime.
			// A token kept in memory is gone on reload, so it never asks for the
			// long one. `'web'` sends `params` as they are.
			const sent = inMemory ? { ...params, remember: false } : params;
			let response: Response;
			try {
				response = await fetchFn(`${baseUrl}/api/auth/login`, {
					method: 'POST',
					headers: headers(true),
					body: JSON.stringify(sent)
				});
			} catch {
				return { success: false, error: adminCoreMessage('networkError') };
			}
			if (!response.ok) {
				return { success: false, ...(await loginRefusal(response)) };
			}
			const body = (await response.json()) as { success: boolean; error?: string; token?: string };
			if (body.success && body.token) {
				// Issue #260 (S-40): a login/logout that finished while this one
				// was in flight (here or in another tab) wins - do not overwrite.
				if (!writeTokenIfUnchanged(start, body.token, params.remember === true)) {
					return { success: false, error: adminCoreMessage('loginSuperseded'), superseded: true };
				}
			}
			return { success: body.success, error: body.error };
		},

		/**
		 * `POST /api/auth/logout` with the token held when the logout started
		 * (Issue #260), then clear the stored token - even when the request
		 * failed, since the goal is "this client no longer considers itself
		 * logged in" - but only if no other login/logout changed it meanwhile
		 * (S-21: a login that finished during the logout keeps its token -
		 * including another tab's whose `storage` event has not arrived yet).
		 */
		async logout(): Promise<void> {
			const start = startOperation();
			try {
				await fetchFn(`${baseUrl}/api/auth/logout`, {
					method: 'POST',
					headers: headersFor(start.token, false)
				});
			} catch {
				// Network failure on logout still clears the local token below.
			}
			writeTokenIfUnchanged(start, null);
		},

		/**
		 * Issue #260 (design §2.1, decision 3): ONE `GET /api/auth/identity`
		 * for the token held on entry. `200` with an identity -> `active`;
		 * `200 null` (no token, or a revoked one - a role change included) or
		 * `401` -> `none`, clearing THAT token if it is still stored
		 * (compare-and-set; carried in `current`, not notified); anything else
		 * (a `500`, unreachable, a malformed body) rejects with a
		 * `ProviderError` and changes nothing.
		 */
		async resolve(resolveOptions?: { signal?: AbortSignal }): Promise<ResolvedAuth> {
			const checked = revisionOf(counter);
			const token = getToken();
			if (!token) return { status: 'none', checked, current: checked };
			return guardedFetch(
				fetchFn,
				`${baseUrl}/api/auth/identity`,
				{
					method: 'GET',
					headers: headersFor(token, false),
					signal: resolveOptions?.signal
				},
				{
					timeoutMs: options.resolveTimeoutMs ?? 0,
					signal: resolveOptions?.signal,
					onResult: options.onRequestResult
				},
				async (response): Promise<ResolvedAuth> => {
					// Freshness audit of #266 (P3-3, S-105): another tab may have
					// replaced the shared token while this request was in flight, its
					// `storage` event not delivered yet (so the revision has not moved).
					// The answer is about the OLD token: not an answer about what is
					// stored now - reject it as stale (the Tauri `stale` twin; the
					// controller asks again without touching `verification`).
					if (getToken() !== token) throw new StaleAnswerError();
					const none = (): ResolvedAuth => ({
						status: 'none',
						checked,
						current: clearTokenIfCurrent(token) ? revisionOf(counter) : checked
					});
					if (response.status === 401) return none();
					if (!response.ok) throw await errorFromResponse(response);
					let body: unknown;
					try {
						body = await response.json();
					} catch (error) {
						// An abort is not a malformed body: `guardedFetch` classifies it.
						if (isAbortError(error)) throw error;
						body = undefined;
					}
					if (body === null) return none();
					if (!isIdentity(body)) {
						throw new ProviderError({
							kind: 'other',
							message: `${response.status} ${response.statusText}`
						});
					}
					confirmed = { revision: checked, token };
					return { status: 'active', checked, current: checked, identity: body };
				}
			);
		},

		credentialRevision(): CredentialRevision {
			return revisionOf(counter);
		},

		onCredentialChanged(listener: () => void): () => void {
			listeners.add(listener);
			return () => {
				listeners.delete(listener);
			};
		},

		/**
		 * ADR-0042 stage B5c: ONE `GET /api/auth/identity` for the token held on
		 * entry, read for its `identityLink` only. `200` with a link ->
		 * `verified` / `unreachable`; `200` without one, `200 null`, `401` or no
		 * token -> `none`; `503` with `identity_unverified` -> `unverified`.
		 * Anything else rejects, and so does an answer about a token that was
		 * replaced meanwhile. Unlike `resolve` it clears nothing.
		 *
		 * The request, body included, runs under a deadline
		 * (`identityLinkTimeoutMs`) and the caller's `signal`: a connection or
		 * a body that stalls rejects instead of pending for ever. It reports
		 * nothing to `onRequestResult` (only `resolve()` does).
		 */
		async identityLink(linkOptions?: { signal?: AbortSignal }): Promise<IdentityLinkReading> {
			const token = getToken();
			if (!token) return { status: 'none' };
			return guardedFetch(
				fetchFn,
				`${baseUrl}/api/auth/identity`,
				// The signal is here too: with the deadline off, `init` goes through as it is.
				{ method: 'GET', headers: headersFor(token, false), signal: linkOptions?.signal },
				{
					timeoutMs: options.identityLinkTimeoutMs ?? DEFAULT_IDENTITY_LINK_HTTP_TIMEOUT_MS,
					signal: linkOptions?.signal
				},
				async (response) => {
					let body: unknown;
					try {
						body = await response.json();
					} catch (error) {
						if (isAbortError(error)) throw error;
						body = undefined;
					}
					if (getToken() !== token) throw new StaleAnswerError();
					if (response.status === 401) return { status: 'none' };
					const malformed = (): ProviderError =>
						new ProviderError({
							kind: 'other',
							message: `${response.status} ${response.statusText}`
						});
					if (!response.ok) {
						const kind =
							typeof body === 'object' && body !== null
								? (body as { kind?: unknown }).kind
								: undefined;
						if (response.status === 503 && kind === 'identity_unverified') {
							return { status: 'unverified' };
						}
						throw isErrorBody(body) ? new ProviderError(body) : malformed();
					}
					if (body === null) return { status: 'none' };
					if (!isIdentity(body)) throw malformed();
					const link = (body as { identityLink?: unknown }).identityLink;
					if (link === undefined || link === null) return { status: 'none' };
					const { state, verifiedSecondsAgo } = link as {
						state?: unknown;
						verifiedSecondsAgo?: unknown;
					};
					if (
						(state !== 'verified' && state !== 'unreachable') ||
						typeof verifiedSecondsAgo !== 'number' ||
						!Number.isFinite(verifiedSecondsAgo) ||
						verifiedSecondsAgo < 0
					) {
						throw malformed();
					}
					return { status: state, verifiedSecondsAgo };
				}
			);
		},

		async status(): Promise<{
			grants: Record<string, boolean>;
			userManagement?: UserManagement;
		}> {
			let response: Response;
			try {
				response = await fetchFn(`${baseUrl}/api/auth/status`, {
					method: 'GET',
					headers: headers(false)
				});
			} catch {
				// No server reachable: no grants - an unreachable server cannot
				// issue one. (The login form then fails with a clear network
				// error of its own.)
				return { grants: {} };
			}
			if (!response.ok) return { grants: {} };
			const body = (await response.json()) as {
				grants?: Record<string, boolean>;
				userManagement?: unknown;
			};
			// A response without `grants` (ADR-0017) means no kind is available:
			// `{}` here so every caller reads `status().grants[kind] === true`
			// without re-deriving the "absent means off" rule itself.
			const grants = body.grants ?? {};
			// ADR-0042 stage B5a: only a joining app that configured it has one.
			const userManagement = parseUserManagement(body.userManagement);
			return userManagement ? { grants, userManagement } : { grants };
		},

		async changePassword(
			current: string,
			next: string,
			changeOptions?: { expectRevision?: CredentialRevision }
		): Promise<{ success: boolean; error?: string; superseded?: boolean }> {
			const token = getToken();
			const expected = changeOptions?.expectRevision;
			if (
				expected !== undefined &&
				(revisionOf(counter) !== expected ||
					confirmed?.revision !== expected ||
					confirmed.token !== token)
			) {
				return { success: false, superseded: true };
			}
			let response: Response;
			try {
				response = await fetchFn(`${baseUrl}/api/auth/change-password`, {
					method: 'POST',
					headers: headersFor(token, true),
					body: JSON.stringify({ currentPassword: current, newPassword: next })
				});
			} catch {
				return { success: false, error: adminCoreMessage('networkError') };
			}
			// Freshness audit of #266 (P3-4, S-106): a `401` means the session
			// this change was sent with is no longer valid - clear THAT token
			// (compare-and-set) and report it, as the Tauri provider does for an
			// `unauthorized` `change_own_password`.
			if (response.status === 401 && token !== null && clearTokenIfCurrent(token)) {
				emitCredentialChanged();
			}
			if (!response.ok) {
				const err = await errorFromResponse(response);
				return { success: false, error: firstValidationMessage(err) };
			}
			return { success: true };
		},

		/**
		 * `POST /api/auth/grant/{kind}` (ADR-0017; viewer-public is
		 * `kind: 'publicViewer'`, viewer-public-plan §2.1/§3.1-2, ADR-0012): no
		 * request body, no bearer token required - the CSRF `X-Banto-Client`
		 * header is still added (every request needs it) but never
		 * `Authorization`, since `getToken()` is null before this call
		 * succeeds. On success the returned token is stored the same way a
		 * normal login's is (`setToken`, `remember: false` - sessionStorage
		 * only, viewer-public-plan §3.1-6 "Remember me は適用しない"). Never
		 * throws: a 404 (unregistered kind), a 403 (the kind's condition does
		 * not hold) or a network failure all resolve `{ success: false }` so
		 * the route guard keeps its confirmed `none`.
		 *
		 * Issue #260 (#259, S-20/S-52): stored only while the revision is still
		 * `expectRevision` (default: the revision when this call started) AND
		 * no token is stored - checked both when this call starts and right
		 * before the write, with or without `expectRevision` (PR #264 review
		 * P2 / re-review P1). A grant is only ever requested for "no
		 * credential at all": a token already present at the start - e.g.
		 * another tab's, written after the caller's `resolve()`/ticket but
		 * before its `storage` event advanced the revision here - means
		 * `{ success: false, superseded: true }` without a request, and so does
		 * one that appears while the request is in flight. The caller then
		 * confirms that token (`grantFallback` runs `resolveSettled()`, whose
		 * `resolve()` clears a revoked one, within its bounded retry loop).
		 */
		async enterGrant(
			kind: string,
			grantOptions?: { expectRevision?: CredentialRevision }
		): Promise<{ success: boolean; superseded?: boolean }> {
			const start = startOperation(grantOptions?.expectRevision);
			if (start.token !== null) return { success: false, superseded: true };
			let response: Response;
			try {
				response = await fetchFn(`${baseUrl}/api/auth/grant/${encodeURIComponent(kind)}`, {
					method: 'POST',
					headers: headersFor(null, false)
				});
			} catch {
				return { success: false };
			}
			if (!response.ok) return { success: false };
			const body = (await response.json()) as { success: boolean; token?: string };
			if (!body.success || !body.token) return { success: false };
			// `start.token` is null here: the write needs the revision to match
			// AND `getToken() === null`.
			if (!writeTokenIfUnchanged(start, body.token, false)) {
				return { success: false, superseded: true };
			}
			return { success: true };
		},

		getToken
	};
	return { provider, adoptToken };
}
