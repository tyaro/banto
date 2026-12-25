/**
 * Client of the shared views of a list (Issue #1312): the views everyone sees
 * for one resource, stored as ONE value with a revision. Same Tauri/REST split
 * as `messageOverridesAdmin.ts`: the Tauri webview calls `list_views_get` /
 * `list_views_set`, a LAN browser `GET` / `PUT /api/list-views/{resource}`.
 * Reading takes any session; writing takes `admin` (the server decides).
 *
 * The demo build has no server: the value lives in localStorage, through the
 * same provider as the demo's UI settings (revisions and conflicts included).
 *
 * A refused write is a `ProviderError`; a `conflict` carries the value as it is
 * now (`uiSettingConflict` of `@banto/admin-core` reads it).
 */
import { invoke } from '@tauri-apps/api/core';
import {
	createLocalUiSettings,
	getAuthProvider,
	isProviderError,
	ProviderError,
	type ErrorBody,
	type UiSettingSnapshot
} from '@banto/admin-core';
import { CSRF_HEADER, getBantoMode } from './setup';

/** `{ value, revision }`: `value: null` / `"0"` while nothing is shared. */
export type SharedViewsSnapshot = UiSettingSnapshot;

const PATH = '/api/list-views';
/** localStorage key (under the UI settings' own prefix) of the demo build. */
const DEMO_KEY_PREFIX = 'list.shared.';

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

function asSnapshot(body: unknown): SharedViewsSnapshot {
	const { value, revision } = (body ?? {}) as { value?: unknown; revision?: unknown };
	if ((value === null || typeof value === 'string') && typeof revision === 'string') {
		return { value, revision };
	}
	throw new ProviderError({ kind: 'other', message: 'unexpected list-views response' });
}

async function invokeCommand(
	cmd: string,
	args: Record<string, unknown>
): Promise<SharedViewsSnapshot> {
	let body: unknown;
	try {
		body = await invoke(cmd, args);
	} catch (err) {
		if (isProviderError(err)) throw err;
		if (isErrorBody(err)) throw new ProviderError(err);
		const message = err instanceof Error ? err.message : String(err);
		throw new ProviderError({ kind: 'other', message });
	}
	return asSnapshot(body);
}

/** Same token lookup as usersAdmin.ts - see that file's doc comment. */
function currentToken(): string | null {
	const auth = getAuthProvider() as { getToken?: () => string | null };
	return auth.getToken ? auth.getToken() : null;
}

async function httpRequest(
	resource: string,
	method: 'GET' | 'PUT',
	body?: unknown
): Promise<SharedViewsSnapshot> {
	const headers: Record<string, string> = { ...CSRF_HEADER };
	if (body !== undefined) headers['Content-Type'] = 'application/json';
	const token = currentToken();
	if (token) headers.Authorization = `Bearer ${token}`;

	let response: Response;
	try {
		response = await fetch(`${PATH}/${encodeURIComponent(resource)}`, {
			method,
			headers,
			body: body === undefined ? undefined : JSON.stringify(body),
			cache: 'no-store'
		});
	} catch (err) {
		throw new ProviderError({
			kind: 'other',
			message: err instanceof Error ? err.message : String(err)
		});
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
	return asSnapshot(await response.json());
}

export async function getSharedViews(resource: string): Promise<SharedViewsSnapshot> {
	const mode = getBantoMode();
	if (mode === 'tauri') return invokeCommand('list_views_get', { resource });
	if (mode === 'server') return httpRequest(resource, 'GET');
	return createLocalUiSettings().get(DEMO_KEY_PREFIX + resource);
}

/**
 * Store `value` (the `{ version, views }` JSON) while the stored revision is
 * still `ifRevision`. A value without views removes what is stored.
 */
export async function setSharedViews(
	resource: string,
	value: string,
	ifRevision: string
): Promise<SharedViewsSnapshot> {
	const mode = getBantoMode();
	if (mode === 'tauri') {
		return invokeCommand('list_views_set', { resource, value, ifRevision });
	}
	if (mode === 'server') return httpRequest(resource, 'PUT', { value, ifRevision });
	const local = createLocalUiSettings();
	const key = DEMO_KEY_PREFIX + resource;
	const { views } = JSON.parse(value) as { views: unknown[] };
	if (views.length === 0) {
		const removed = await local.remove(key, { ifRevision });
		return { value: null, revision: removed.revision };
	}
	const written = await local.set(key, value, { ifRevision });
	// A conditional write is never superseded.
	return { value, revision: written.revision as string };
}
