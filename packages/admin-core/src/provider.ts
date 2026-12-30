/**
 * DataProvider/AuthProvider/Notifier contracts (spec §3.2, §3.3, §3.4).
 * UI-agnostic: no Svelte imports here.
 */
import type { ListParams, ListResult } from './types';

/**
 * Options of `DataProvider.deleteOne` (Issue #638). `version` is the
 * optimistic-lock check: the record's `version` as the caller last read it.
 * A different current version rejects with a `conflict` `ProviderError` and
 * deletes nothing; left out, the delete overwrites as before. A resource
 * without a `version` ignores it.
 */
export interface DeleteOneOptions {
	version?: number;
	/**
	 * Called once, before `deleteOne` resolves, when the backend moved the
	 * record to the trash and said under which trash id (Issue #1361,
	 * trash-design §5): the id `restoreMany` takes to bring it back. Not called
	 * when no id arrived (a resource without the trash, an older server, a
	 * provider that does not know the option, a cross-origin answer whose
	 * header cannot be read) - the delete has succeeded either way. A throw
	 * from it is swallowed: it never turns a finished delete into a failure.
	 */
	onTrashed?(trashId: number): void;
}

/** One record of an id-based `DataProvider.deleteMany` (Issue #713). */
export interface DeleteManyItem {
	id: string | number;
	/**
	 * The record's `version` as the caller last read it (the optimistic-lock
	 * check of `DeleteOneOptions.version`). Always send it for a resource that
	 * has one: left out, that record is deleted without the check.
	 */
	version?: number;
}

/**
 * What `DataProvider.deleteMany` deletes (Issue #713).
 *
 * - `ids`: exactly these records. One stale `version`, or one record that is
 *   already gone, rejects the whole call.
 *
 * There is deliberately no "everything the filter matches" target: a count
 * confirmed by the user cannot tell that one row left the filter and another
 * entered it. To delete a whole filtered result, list the rows first (`getList`)
 * and send their ids and versions here: only the rows that were shown are
 * deleted, and any change since is a conflict.
 */
export type DeleteManyTarget = { kind: 'ids'; items: DeleteManyItem[] };

/** Options of `DataProvider.deleteMany`. None yet; the parameter is reserved. */
export type DeleteManyOptions = Record<string, never>;

/** Result of `DataProvider.deleteMany`: how many records were deleted. */
export interface DeleteManyResult {
	deleted: number;
	/**
	 * The trash ids of the deleted records, in the order they were asked for
	 * (Issue #1361): present only when the backend moved them to the trash.
	 * What a backend sent is passed on as it is - check the shape before use.
	 */
	trashIds?: number[];
}

/**
 * One record of an id-based `DataProvider.updateMany` (Issue #1362). Unlike
 * `DeleteManyItem` the `version` is required: there is no unchecked
 * (last write wins) bulk update.
 */
export interface UpdateManyItem {
	id: string | number;
	/** The record's `version` as the caller last read it. */
	version: number;
}

/**
 * What `DataProvider.updateMany` changes (Issue #1362): `changes` is set on
 * exactly the records named. Only the fields present in `changes` change;
 * `null` empties an optional field. As with `DeleteManyTarget` there is no
 * "everything the filter matches" kind: list the rows and send their ids and
 * versions.
 */
export type UpdateManyRequest = {
	kind: 'ids';
	items: UpdateManyItem[];
	changes: Record<string, unknown>;
};

/**
 * Result of `DataProvider.updateMany`: how many records were written, and how
 * many already had the values and were left alone. The two add up to the
 * number of records asked for.
 */
export interface UpdateManyResult {
	updated: number;
	unchanged: number;
}

/** Result of `DataProvider.restoreMany` (Issue #1361): how many records came back. */
export interface RestoreManyResult {
	restored: number;
}

/**
 * Backend-agnostic CRUD abstraction. Implementations throw `ProviderError`.
 *
 * Optimistic locking (Issue #638) rides on the existing shapes: `update`
 * carries the read `version` inside `values` (absent = overwrite, as
 * before), `deleteOne` in its optional `options`.
 */
export interface DataProvider {
	getList<T>(resource: string, params: ListParams): Promise<ListResult<T>>;
	getOne<T>(resource: string, id: string | number): Promise<T>;
	create<T>(resource: string, values: Record<string, unknown>): Promise<T>;
	update<T>(resource: string, id: string | number, values: Record<string, unknown>): Promise<T>;
	deleteOne(resource: string, id: string | number, options?: DeleteOneOptions): Promise<void>;
	/**
	 * Delete many records in one all-or-nothing request (Issue #713).
	 * OPTIONAL: a provider may not have it, so check `provider.deleteMany`
	 * before offering the operation.
	 *
	 * The method being there does NOT guarantee that the resource supports it:
	 * the HTTP and Tauri providers return `deleteMany` for every resource (they
	 * only build the route / command name from the resource name). An app states
	 * the resources whose backend implements it explicitly - the template's
	 * resource definition has `bulkDelete: true` - and offers the operation only
	 * for those.
	 *
	 * Rejects with a `conflict` `ProviderError` and deletes nothing when the
	 * target no longer is what the caller saw: `body.current` is the first
	 * stale record (absent when a record is already gone). An empty target, a
	 * repeated id or one over the server's limit is `bad_request`.
	 */
	deleteMany?(
		resource: string,
		target: DeleteManyTarget,
		options?: DeleteManyOptions
	): Promise<DeleteManyResult>;
	/**
	 * Set the same values on many records in one all-or-nothing request (Issue
	 * #1362). OPTIONAL, like `deleteMany`: check `provider.updateMany` first,
	 * and the method being there does not say the resource's backend implements
	 * it (the HTTP and Tauri providers build the route / command name from the
	 * resource name) - an app names the resources and fields itself (the
	 * template's resource definition has `bulkEdit`).
	 *
	 * Rejects and changes nothing: `conflict` when a record is stale
	 * (`body.current`) or gone, `validation` when a record would not pass the
	 * rules of a single update, `bad_request` for an empty, repeated or
	 * over-limit target, empty `changes` or a field that cannot be set.
	 *
	 * Any other rejection (a `storage` / `other` `ProviderError`, a lost
	 * connection, an answer that cannot be read) does NOT say that nothing
	 * changed: the records may have been written. Read them again; do not send
	 * the request again on its own.
	 */
	updateMany?(resource: string, request: UpdateManyRequest): Promise<UpdateManyResult>;
	/**
	 * Bring deleted records back from the trash in one all-or-nothing request
	 * (Issue #1361, trash-design §5). `trashIds` are the ids a delete reported
	 * (`DeleteOneOptions.onTrashed`, `DeleteManyResult.trashIds`), not record ids.
	 * OPTIONAL, like `deleteMany`: check `provider.restoreMany` first, and the
	 * method being there does not say the resource's backend has the trash (the
	 * HTTP and Tauri providers build the route / command name from the resource
	 * name).
	 *
	 * Rejects and restores nothing: `not_found` (`resource: 'trash'`) for an id
	 * that is not in the trash (already restored, or purged), `conflict` when a
	 * record with the same key exists, `bad_request` for an empty list, a
	 * repeated id or one over the limit.
	 */
	restoreMany?(resource: string, trashIds: number[]): Promise<RestoreManyResult>;
}

export interface Identity {
	/**
	 * The login name (the REST / Tauri convention: the account's `username`;
	 * a grant's fixed id). For display and for "which account" lookups. NOT
	 * an owner key: a name can be given to a new account - use `accountId`.
	 */
	id: string;
	name: string;
	/**
	 * The account's never-reused id (ADR-0034 §1, Issue #790; the server's
	 * `users.account_uid`, a random value assigned when the account is
	 * created). `sessionOwnerKey` keys an account on it (`acct:<accountId>`),
	 * so a new account with a retired account's name - or with its row id
	 * after a backup was restored - does not get the old one's saved state.
	 * Not a secret, and never an input to authorization.
	 *
	 * Present for an account session; absent for a grant session and the
	 * Tauri auth-disabled `local` session (their owner is the kind). An
	 * `AuthProvider` whose account identities leave it out gets a `null`
	 * owner: nothing per-owner is saved or restored (fail closed).
	 */
	accountId?: string;
	/**
	 * Spec M10 RBAC: the account's role (`'admin' | 'editor' | 'viewer'`,
	 * lowercase, matching `admin_template_core::users::Role::as_str`/the
	 * Tauri `Identity`/REST `/api/auth/identity` wire shape). Optional here
	 * so this generic contract stays usable by an `AuthProvider` that has no
	 * concept of roles at all — callers that care (this app's
	 * `#lib/permissions.ts`) must treat a missing/unrecognized value as the
	 * least-privileged role (fail closed), not assume it is always present.
	 */
	role?: string;
	/**
	 * The session's kind as the ISSUER reports it (ADR-0017; the REST
	 * `GET /api/auth/identity` body): a grant kind (`'publicViewer'`, an
	 * app's `'commissioning'`, ...) or `'account'`. Never inferred from an
	 * account id or role - a real account can also have the username
	 * `public`. Missing means the issuer does not report it (the Tauri
	 * provider sends the kind on `ResolvedAuth.kind` instead); the
	 * controller then falls back to the provider's kind, then `'account'`
	 * (`kindOfResolvedAuth`).
	 */
	kind?: string;
	/**
	 * The session's per-user permissions (Issue #697, e.g.
	 * `equipment.operate`), separate from `role` and never derived from it.
	 * For hiding what the user cannot do only - the server decides. Optional
	 * like `role`: a missing value means none (fail closed). A grant session
	 * never has any.
	 */
	permissions?: string[];
	/**
	 * The account must change its password before it may do anything else
	 * (Issue #1351): the server refuses every other request, and
	 * `permissions` is empty meanwhile. Present (`true`) only while the mark is
	 * set; a missing value means not required (an issuer that does not know
	 * the mark leaves it out). The screen sends such a session to its password
	 * change page - the server is what enforces it.
	 */
	passwordChangeRequired?: boolean;
}

/**
 * Which credential an `AuthProvider` answer is about (Issue #260,
 * docs/design/session-controller-design.md §5.2, I-23). OPAQUE: compare two values
 * with `===` only - never parse, order or do arithmetic on them. A provider
 * builds it from its own internal counters (HTTP: a counter of its own token
 * writes and cross-tab `storage` events; Tauri: the max `seq` observed from
 * the Rust session slot plus a local counter).
 */
export type CredentialRevision = string & { readonly __brand: 'CredentialRevision' };

/**
 * The kind of a session (design §5.1, ADR-0017): `'account'` (a login),
 * `'local'` (the Tauri auth-disabled mode's synthetic session), or a grant
 * kind - `'publicViewer'` (LAN viewer-public) and whatever kinds an app
 * registers on its server (e.g. `'commissioning'`). A grant kind is the SAME
 * string on the wire (`/api/auth/grant/{kind}`, `status().grants`,
 * `identity.kind`) and here; there is no translation table.
 */
export type SessionKind = 'account' | 'publicViewer' | 'local' | (string & {});

/**
 * One round-trip answer about the current session (`AuthProvider.resolve`,
 * design §2.1/§5.2):
 * - `checked`: the revision read on entry - the credential this answer
 *   validated;
 * - `current`: the revision after this call's OWN clearing of a revoked
 *   credential (equal to `checked` when it cleared nothing). So
 *   `current !== checked` iff this call cleared the credential it checked.
 */
export type ResolvedAuth =
	| { status: 'none'; checked: CredentialRevision; current: CredentialRevision }
	| {
			status: 'active';
			checked: CredentialRevision;
			current: CredentialRevision;
			identity: Identity;
			kind?: SessionKind;
	  };

/** Result of `login`. `superseded` (Issue #260): see `AuthProvider.login`. */
export interface AuthOperationResult {
	success: boolean;
	error?: string;
	/**
	 * The credentials were accepted, but the credential this operation
	 * started from was replaced before it could store its own (another
	 * login/logout finished first, here or in another tab). Nothing was
	 * stored; `success` is `false`. Absent means `false`.
	 */
	superseded?: boolean;
	/**
	 * Why a joining app (ADR-0042) could not log anybody in - the `kind` of
	 * the login's `503` (stage B5a), so the login screen can word it itself
	 * (`error` holds the server's words). Absent for every other failure: a
	 * wrong password, a lockout, an own account's `503`.
	 */
	errorKind?: IdentityRefusalKind;
}

/**
 * Why a joining app (ADR-0042 stage B5a) refused: the issuer was not reached
 * (`identity_unreachable`: try again later), or it answered and the answer
 * could not be verified (`identity_unverified`: tell an administrator). Not
 * `ErrorBody` kinds - only the login's and the identity route's `503` carry
 * them.
 */
export type IdentityRefusalKind = 'identity_unreachable' | 'identity_unverified';

/** `value` as an `IdentityRefusalKind`, or `undefined`. */
export function identityRefusalKind(value: unknown): IdentityRefusalKind | undefined {
	return value === 'identity_unreachable' || value === 'identity_unverified' ? value : undefined;
}

/**
 * Where a joining app's users are managed (`GET /api/auth/status`
 * `userManagement`, ADR-0042 stage B5a): a name to show and, optionally, an
 * `http(s)` URL a person opens. Present only when the app configured it.
 */
export interface UserManagement {
	name: string;
	url?: string;
}

/**
 * `value` as a `UserManagement`, or `undefined`. The server already checks
 * these; they are checked again here because the URL becomes a link: a
 * non-empty `name`, and a `url` kept only when it parses as `http:` /
 * `https:` without credentials (anything else is dropped, the name stays).
 */
export function parseUserManagement(value: unknown): UserManagement | undefined {
	if (typeof value !== 'object' || value === null) return undefined;
	const { name, url } = value as { name?: unknown; url?: unknown };
	if (typeof name !== 'string' || name.trim() === '') return undefined;
	if (typeof url !== 'string') return { name };
	let parsed: URL;
	try {
		parsed = new URL(url);
	} catch {
		return { name };
	}
	const web = parsed.protocol === 'https:' || parsed.protocol === 'http:';
	if (!web || parsed.username !== '' || parsed.password !== '') return { name };
	return { name, url };
}

/**
 * One reading of the current session's link to the issuer
 * (`AuthProvider.identityLink`, ADR-0042 stage B5a/B5c):
 * - `none`: no session, or one that has no such link (an own account, a
 *   grant, an app that does not share its users);
 * - `verified`: the last review ended with a verified answer;
 * - `unreachable`: the issuer is not reached and the session passes on its
 *   last assertion - permission changes have not arrived;
 * - `unverified`: the issuer's answer could not be verified, so the server
 *   refuses this session's requests until one can be.
 *
 * `verifiedSecondsAgo` is the time since the issuer last vouched for the
 * session, on the server's monotonic clock.
 */
export type IdentityLinkReading =
	| { status: 'none' }
	| { status: 'verified' | 'unreachable'; verifiedSecondsAgo: number }
	| { status: 'unverified' };

/** Authentication abstraction used by the route guard and login page. */
export interface AuthProvider {
	/**
	 * Log in. Issue #260 (#259, I-7): a provider that tracks a
	 * `credentialRevision` stores the new credential only if the revision is
	 * still the one read when this call started; otherwise it stores nothing
	 * and resolves `{ success: false, superseded: true }`.
	 */
	login(params: Record<string, unknown>): Promise<AuthOperationResult>;
	/**
	 * Log out. Issue #260 (I-7, I-10): clears only the credential this call
	 * started from (compare-and-set) and reports the change through
	 * `onCredentialChanged`. Callers do not act on its completion: they
	 * confirm the session afterwards (`resolveSettled`), which decides
	 * whether this tab has no session now - another login may have finished
	 * meanwhile (S-51).
	 */
	logout(): Promise<void>;

	/**
	 * What the login page can know before any session exists. Optional so
	 * pre-existing `AuthProvider` implementations stay valid: the login page
	 * only calls this via `authProvider.status?.()`.
	 *
	 * There is no `initialized` in it since v8.0.0 (ADR-0034 §5): an app has
	 * no first-run setup - a new database is usable as it is, without an
	 * account - so the login page is always the login form.
	 *
	 * `grants` (ADR-0017) reports, per grant kind, whether this server would
	 * issue it to this client right now - i.e. whether `enterGrant(kind)`
	 * below can currently succeed (`grants.publicViewer` for LAN
	 * viewer-public, viewer-public-plan §3.1-2/-6). A missing map or a
	 * missing kind reads as `false` (fail closed - no entry); the HTTP
	 * provider fills `{}` when the response has none.
	 *
	 * `userManagement` (ADR-0042 stage B5a): where this app's users are
	 * managed - only an app that joined an issuer AND configured it has one.
	 */
	status?(): Promise<{ grants?: Record<string, boolean>; userManagement?: UserManagement }>;

	/**
	 * The current session's link to the issuer (ADR-0042 stage B5c; see
	 * `IdentityLinkReading`), for `createIdentityLinkMonitor`. REJECTS when
	 * that could not be read (unreachable, a `500`, a malformed answer) or
	 * when the credential changed while the request was in flight. It never
	 * clears the credential and never reports through `onCredentialChanged`:
	 * ending a session stays `resolve`'s.
	 *
	 * Optional and implemented by the HTTP provider only (`GET
	 * /api/auth/identity`, which slides the session's idle window like any
	 * request - the monitor therefore reads only while the user is active).
	 * A Tauri app that joins an issuer supplies its own reader.
	 */
	identityLink?(options?: { signal?: AbortSignal }): Promise<IdentityLinkReading>;

	/**
	 * Change the current session's password.
	 *
	 * `options.expectRevision` (Issue #1351): the credential the caller's
	 * screen was confirmed with (`SessionTicket.revision`). When the provider
	 * no longer holds that one - another user logged in from another tab,
	 * even if this tab has not been told yet - nothing is sent and the answer
	 * is `{ success: false, superseded: true }` without `error`: the typed
	 * passwords were meant for another account. Confirm the session again. An
	 * implementation without revisions may ignore it.
	 */
	changePassword?(
		current: string,
		next: string,
		options?: { expectRevision?: CredentialRevision }
	): Promise<{ success: boolean; error?: string; superseded?: boolean }>;

	/**
	 * Obtain a credential-less grant session of `kind` (ADR-0017; the
	 * generalization of LAN viewer-public, viewer-public-plan §2.1-2.2 /
	 * ADR-0012, whose kind is `'publicViewer'`): no credentials, no bearer
	 * token on the request, and the identity/role is whatever the SERVER
	 * registered for that kind - never chosen here. Resolves
	 * `{ success: true }` and leaves the provider holding that session's
	 * token on success; resolves `{ success: false }` on any failure (404
	 * for a kind the server does not register, 403 when the kind's condition
	 * does not hold for this client, a network error) without throwing -
	 * callers (`grantFallback` in the `(app)` route guard) then leave the
	 * confirmed `none` as it is.
	 *
	 * Issue #260 (#259, design §5.2, S-20/S-52): the minted token is stored
	 * only while the credential revision is still `options.expectRevision`
	 * (default: the revision when this call started) AND no token is stored.
	 * Otherwise nothing is stored and it resolves
	 * `{ success: false, superseded: true }` - another session was
	 * established meanwhile; the caller must re-check it rather than fall
	 * back to `/login`.
	 *
	 * Optional and implemented ONLY by the HTTP provider
	 * (`createHttpAuthProvider`): the Tauri window has no LAN-facing surface
	 * for this (M11's desktop synthetic session already covers "no login in
	 * this window"), and the plain-browser demo provider has no backend to
	 * call. Both leave this undefined = unsupported (`grantFallback` then
	 * returns the `none` unchanged), same convention as `changePassword`
	 * being absent on a provider that doesn't need it.
	 */
	enterGrant?(
		kind: SessionKind,
		options?: { expectRevision?: CredentialRevision }
	): Promise<{ success: boolean; superseded?: boolean }>;

	/**
	 * Issue #260 (design §2.1/§5.2): the current session in ONE round trip,
	 * tagged with which credential it is about. Resolves
	 * `{ status: 'none' }` only when that is established (no credential, or
	 * the backend confirmed it invalid - revoked, role changed, ...) and
	 * `{ status: 'active', identity }` for a valid one. REJECTS when the
	 * backend could not answer (a `500`, unreachable, a malformed answer) -
	 * with `StaleAnswerError` when the answer is about a credential that
	 * changed while it was in flight (a state-changing operation was still
	 * pending when it arrived, or the backend reported it stale).
	 *
	 * A `none` for a credential that was sent clears that credential with
	 * compare-and-set; the clear is NOT reported through
	 * `onCredentialChanged` but carried in the answer (`current !== checked`).
	 * A rejection never advances the revision (I-19). `signal` is the
	 * caller's per-request abort (a provider that cannot abort may ignore
	 * it).
	 *
	 * Required since v2.0.0 (with `credentialRevision`/`onCredentialChanged`,
	 * design §5.2 - the SessionController only ever asks this). A pre-#260
	 * provider with only `check()`/`getIdentity()` can be wrapped in
	 * `adaptLegacyAuthProvider` as a migration scaffold (see what it does NOT
	 * guarantee there).
	 */
	resolve(options?: { signal?: AbortSignal }): Promise<ResolvedAuth>;

	/**
	 * Issue #260 (I-23): the revision of the credential this provider holds
	 * now. Opaque - compare with `===` only. Never exposes the credential
	 * (token) itself.
	 */
	credentialRevision(): CredentialRevision;

	/**
	 * Issue #260 (I-19): subscribe to credential changes. Called - only when
	 * the revision actually changed - from the continuation that received a
	 * state-changing operation's response (login/logout/
	 * changePassword/enterGrant), on a cross-tab `storage` change of
	 * the credential, and when a state-changing operation got no response.
	 * NOT called for `resolve()`'s own clearing or for a `resolve()`
	 * rejection. Returns the unsubscribe function.
	 */
	onCredentialChanged(listener: () => void): () => void;
}

/**
 * The pre-#260 `AuthProvider` shape (no `resolve`/`credentialRevision`/
 * `onCredentialChanged`) - what `adaptLegacyAuthProvider` accepts.
 * `check()`/`getIdentity()` exist only here since v2.0.0 (design §5.4):
 * `check()` resolves `false` only when the session is established invalid
 * and rejects when it could not be checked; `getIdentity()` resolves `null`
 * only when there is no session and rejects when the identity could not be
 * fetched. Grants (ADR-0017, v3.0.0) have no legacy form: an adapted
 * provider has no `enterGrant`, so `grantFallback` leaves a `none` as it is.
 */
export interface LegacyAuthProvider {
	login(params: Record<string, unknown>): Promise<{ success: boolean; error?: string }>;
	logout(): Promise<void>;
	check(): Promise<boolean>;
	getIdentity(): Promise<Identity | null>;
	status?(): Promise<{ grants?: Record<string, boolean> }>;
	changePassword?(current: string, next: string): Promise<{ success: boolean; error?: string }>;
}

/**
 * An `AuthProvider` with the three Issue #260 methods. Since v2.0.0 they are
 * required by `AuthProvider` itself, so this is the same type (kept as an
 * alias for code written against v1.8).
 */
export type StandardAuthProvider = AuthProvider;

export type NotificationKind = 'success' | 'error' | 'info' | 'warning';

/**
 * Toast/notification sink, wired by the app (e.g. to a toast store). The app
 * calls `notify(kind, message)` directly for in-tab toasts; a server can also
 * push a toast to every connected client by broadcasting a
 * `ServerEvent::Notice { level, message }` (see `connectEvents`, which bridges
 * `notice` -> `notify`). `level` maps to `NotificationKind` when it is one of
 * the four kinds, else falls back to `'info'`.
 */
export interface Notifier {
	notify(kind: NotificationKind, message: string): void;
}
