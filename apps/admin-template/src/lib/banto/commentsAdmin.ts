/**
 * Client of the record comments (`docs/design/record-comments-design.md` §4.3),
 * in the shape `@banto/comments`' `CommentsPanel` takes. Same Tauri/REST split
 * as `attachmentsAdmin.ts`: the Tauri webview calls the `comments_*` commands
 * (`src-tauri/src/lib.rs`), a LAN browser `/api/comments`
 * (`core/src/rest/comments.rs`). The demo build has no server and refuses
 * every call; `isCommentsAvailable()` says so, and the panel is not mounted.
 *
 * A refused call is a `ProviderError` with the server's body as it came: the
 * `current` of a `conflict` (the comment as it is now) is what the panel shows
 * next to the text being edited.
 */
import { invoke } from '@tauri-apps/api/core';
import type { CommentPage, CommentRow, CommentsClient } from '@banto/comments';
import {
	getAuthProvider,
	isProviderError,
	onInvalidate,
	ProviderError,
	type ErrorBody
} from '@banto/admin-core';
import { demoModeMessage, networkErrorMessage } from './clientText';
import { CSRF_HEADER, getBantoMode } from './setup';

const PATH = '/api/comments';
/** What `resource_changed` names when a comment was written, edited or deleted. */
const COMMENTS_RESOURCE = 'comments';

/** `false` in the demo build: the caller leaves the panel out. */
export function isCommentsAvailable(): boolean {
	return getBantoMode() !== 'demo';
}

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

function isErrorBody(value: unknown): value is ErrorBody {
	if (typeof value !== 'object' || value === null) return false;
	const kind = (value as { kind?: unknown }).kind;
	return typeof kind === 'string' && ERROR_KINDS.has(kind);
}

async function invokeCommand<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
	try {
		return (await invoke(cmd, args)) as T;
	} catch (err) {
		if (isProviderError(err)) throw err;
		if (isErrorBody(err)) throw new ProviderError(err);
		const message = err instanceof Error ? err.message : String(err);
		throw new ProviderError({ kind: 'other', message });
	}
}

/** Same token lookup as usersAdmin.ts - see that file's doc comment. */
function currentToken(): string | null {
	const auth = getAuthProvider() as { getToken?: () => string | null };
	return auth.getToken ? auth.getToken() : null;
}

async function httpRequest<T>(
	path: string,
	method: 'GET' | 'POST' | 'PUT' | 'DELETE',
	body?: unknown
): Promise<T> {
	const headers: Record<string, string> = { ...CSRF_HEADER };
	if (body !== undefined) headers['Content-Type'] = 'application/json';
	const token = currentToken();
	if (token) headers.Authorization = `Bearer ${token}`;

	let response: Response;
	try {
		response = await fetch(path, {
			method,
			headers,
			body: body === undefined ? undefined : JSON.stringify(body),
			cache: 'no-store'
		});
	} catch {
		throw new ProviderError({ kind: 'other', message: networkErrorMessage() });
	}
	if (!response.ok) {
		let errorBody: unknown;
		try {
			errorBody = await response.json();
		} catch {
			errorBody = null;
		}
		if (isErrorBody(errorBody)) throw new ProviderError(errorBody);
		throw new ProviderError({
			kind: 'other',
			message: `${response.status} ${response.statusText}`
		});
	}
	if (response.status === 204) return undefined as T;
	return (await response.json()) as T;
}

function demoModeError(): ProviderError {
	return new ProviderError({ kind: 'other', message: demoModeMessage() });
}

/** `viewer`+: the newest 50 comments of one record, or the 50 older than `before`. */
export async function listComments(
	resource: string,
	resourceId: string,
	before?: number
): Promise<CommentPage> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoModeError();
	if (mode === 'tauri') {
		return invokeCommand('comments_list', { resource, resourceId, before: before ?? null });
	}
	const query = new URLSearchParams({ resource, resourceId });
	if (before !== undefined) query.set('before', String(before));
	return httpRequest(`${PATH}?${query}`, 'GET');
}

/** `editor`+ who may edit the record. */
export async function createComment(
	resource: string,
	resourceId: string,
	body: string
): Promise<CommentRow> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoModeError();
	if (mode === 'tauri') return invokeCommand('comments_create', { resource, resourceId, body });
	return httpRequest(PATH, 'POST', { resource, resourceId, body });
}

/** The writer only. A `version` that is not the current one: `conflict`. */
export async function updateComment(
	id: number,
	body: string,
	version: number
): Promise<CommentRow> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoModeError();
	if (mode === 'tauri') return invokeCommand('comments_update', { id, version, body });
	return httpRequest(`${PATH}/${id}`, 'PUT', { version, body });
}

/** The writer or an `admin`. A `version` that is not the current one: `conflict`. */
export async function deleteComment(id: number, version: number): Promise<void> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoModeError();
	if (mode === 'tauri') return invokeCommand('comments_delete', { id, version });
	return httpRequest(`${PATH}/${id}?version=${version}`, 'DELETE');
}

export const commentsClient: CommentsClient = {
	list: listComments,
	create: createComment,
	update: updateComment,
	remove: deleteComment
};

/**
 * Calls `changed` whenever the comments of a `parentResource` record may
 * differ from what is shown: a comment changed anywhere (the event names no
 * record), the parent resource changed (the record may be in the trash now,
 * which hides its comments), or the change stream came back (`resync`).
 * Returns the function that stops it.
 */
export function followComments(
	parentResource: string,
	changed: () => void,
	subscribe: typeof onInvalidate = onInvalidate
): () => void {
	const stops = [COMMENTS_RESOURCE, parentResource].map((name) => subscribe(name, () => changed()));
	return () => stops.forEach((stop) => stop());
}
