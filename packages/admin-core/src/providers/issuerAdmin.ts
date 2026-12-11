/**
 * Client for the issuer's admin-only identity API (Issue #1195, ADR-0042
 * "段 B2c で決めたこと"): the apps that joined, the permissions each app
 * delivered, and putting those permissions on / taking them off an account.
 *
 *   GET /api/identity/apps                          -> RegisteredApp[]
 *   GET /api/identity/apps/{aud}/permissions        -> IssuerPermissionEntry[]
 *   PUT /api/identity/accounts/{id}/permissions     -> PermissionDiff
 *       body {kind, permissions, version}: replaces the permissions of ONE
 *       kind only (others stay); `version` is the account's optimistic lock
 *       and is required.
 *
 * Same split as the users admin (the app's `usersAdmin.ts`): `createHttpIssuerAdmin`
 * calls `fetch()` with the bearer token + CSRF header every HTTP provider
 * sends; `createTauriIssuerAdmin` calls `invoke()`. banto ships NO Tauri
 * command for the issuer (a downstream app that is an issuer writes commands
 * that call the same `IssuerAdmin` methods), so the command names are
 * injectable - the defaults are only a suggestion.
 *
 * Errors keep the wire `ErrorBody` shape (`ProviderError`): `validation`
 * (422, field `permissions`; field `kind` for a kind nobody registered),
 * `conflict` (409, the account changed since `version` was read) and
 * `forbidden` (403) reach the caller unchanged.
 */
import { ProviderError, type ErrorBody } from '../errors';

/** Mirrors `banto_admin_services::identity::RegisteredApp` (camelCase on the wire). */
export interface IssuerRegisteredApp {
	/** `<app kind>:<instance id>`. */
	aud: string;
	/** The name the admin screen shows. */
	label: string;
	/** `false`: revoked, or the credential predates the current `igen`. */
	active: boolean;
	createdAt: number;
	credentialAt: number;
}

/** Mirrors `PermissionEntry`: one permission an app delivered. */
export interface IssuerPermissionEntry {
	/** Dotted name; the first segment is the app kind. */
	key: string;
	/** Message keys of the delivering app (the issuer has no such messages: show `key` unless the host maps them). */
	labelKey: string;
	descriptionKey: string;
}

/** Mirrors `PermissionDiff`: what a write changed. Both empty = nothing changed. */
export interface IssuerPermissionDiff {
	added: string[];
	removed: string[];
}

export interface SetAccountPermissionsInput {
	/** The permission-name prefix (the app kind) whose permissions are replaced. */
	kind: string;
	/** ALL permissions of that kind the account should hold afterwards. */
	permissions: string[];
	/** The account's `version` as last read (required; a stale one is a `conflict`). */
	version: number;
}

/** What the screen needs; both factories return it, and a stub implements it in tests/demos. */
export interface IssuerAdminClient {
	listApps(): Promise<IssuerRegisteredApp[]>;
	appPermissions(aud: string): Promise<IssuerPermissionEntry[]>;
	setAccountPermissions(
		accountId: number,
		input: SetAccountPermissionsInput
	): Promise<IssuerPermissionDiff>;
}

/** The permission-name prefix of a key or `aud` (`'wh'` for `wh.stock.read` and `wh:main`). */
export function permissionKind(keyOrAud: string): string {
	const cut = keyOrAud.search(/[.:]/);
	return cut < 0 ? keyOrAud : keyOrAud.slice(0, cut);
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

function toProviderError(err: unknown): ProviderError {
	if (err instanceof ProviderError) return err;
	if (isErrorBody(err)) return new ProviderError(err);
	return new ProviderError({
		kind: 'other',
		message: err instanceof Error ? err.message : String(err)
	});
}

// --- HTTP ---------------------------------------------------------------

export interface HttpIssuerAdminOptions {
	/** The bearer token of the active `AuthProvider` (`createHttpAuthProvider`'s `getToken`). */
	getToken: () => string | null;
	/** Defaults to the global `fetch`. */
	fetch?: typeof fetch;
	/** Prefix of the API paths. Default `''` (same origin). */
	baseUrl?: string;
}

export function createHttpIssuerAdmin(options: HttpIssuerAdminOptions): IssuerAdminClient {
	const base = options.baseUrl ?? '';
	async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
		const headers: Record<string, string> = { 'X-Banto-Client': 'banto' };
		if (body !== undefined) headers['Content-Type'] = 'application/json';
		const token = options.getToken();
		if (token) headers.Authorization = `Bearer ${token}`;
		let response: Response;
		try {
			response = await (options.fetch ?? fetch)(`${base}${path}`, {
				method,
				headers,
				body: body === undefined ? undefined : JSON.stringify(body)
			});
		} catch {
			throw new ProviderError({ kind: 'other', message: 'network error' });
		}
		if (!response.ok) {
			let parsed: unknown;
			try {
				parsed = await response.json();
			} catch {
				throw new ProviderError({
					kind: 'other',
					message: `${response.status} ${response.statusText}`
				});
			}
			if (isErrorBody(parsed)) throw new ProviderError(parsed);
			throw new ProviderError({
				kind: 'other',
				message: `${response.status} ${response.statusText}`
			});
		}
		return (await response.json()) as T;
	}
	return {
		listApps: () => request<IssuerRegisteredApp[]>('GET', '/api/identity/apps'),
		appPermissions: (aud) =>
			request<IssuerPermissionEntry[]>(
				'GET',
				`/api/identity/apps/${encodeURIComponent(aud)}/permissions`
			),
		setAccountPermissions: (accountId, input) =>
			request<IssuerPermissionDiff>(
				'PUT',
				`/api/identity/accounts/${encodeURIComponent(String(accountId))}/permissions`,
				input
			)
	};
}

// --- Tauri --------------------------------------------------------------

/** Names of the downstream's Tauri commands (each calls the matching `IssuerAdmin` method). */
export interface IssuerAdminCommands {
	listApps: string;
	appPermissions: string;
	setAccountPermissions: string;
}

export const DEFAULT_ISSUER_ADMIN_COMMANDS: IssuerAdminCommands = {
	listApps: 'identity_apps_list',
	appPermissions: 'identity_app_permissions',
	setAccountPermissions: 'identity_account_permissions_set'
};

export interface TauriIssuerAdminOptions {
	/** Injected so this module has no `@tauri-apps/api` dependency. */
	invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
	commands?: Partial<IssuerAdminCommands>;
}

export function createTauriIssuerAdmin(options: TauriIssuerAdminOptions): IssuerAdminClient {
	const names = { ...DEFAULT_ISSUER_ADMIN_COMMANDS, ...options.commands };
	async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
		try {
			return (await options.invoke(cmd, args)) as T;
		} catch (err) {
			throw toProviderError(err);
		}
	}
	return {
		listApps: () => call<IssuerRegisteredApp[]>(names.listApps),
		appPermissions: (aud) => call<IssuerPermissionEntry[]>(names.appPermissions, { aud }),
		setAccountPermissions: (id, input) =>
			call<IssuerPermissionDiff>(names.setAccountPermissions, {
				id,
				kind: input.kind,
				permissions: input.permissions,
				version: input.version
			})
	};
}
