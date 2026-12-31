/**
 * Mirrors `crates/banto-core/src/error.rs` `ErrorBody` exactly: a `kind` tag
 * field with snake_case variant names, so provider errors can flow to/from
 * Rust unchanged once `TauriDataProvider` lands in Phase B.
 */

import { adminCoreMessage } from './messages';

export interface FieldError {
	field: string;
	message: string;
}

export type ErrorBody =
	| { kind: 'not_found'; resource: string; id: string }
	| { kind: 'validation'; field_errors: FieldError[] }
	/**
	 * Client-caused malformed request that is not per-field validation (an
	 * unknown filter column, a bad `in` operand, etc.) - HTTP 400. Mirrors
	 * `crates/banto-core/src/error.rs`'s `BantoError::BadRequest` /
	 * `ErrorBody::BadRequest`. Distinct from `validation` (422, form field
	 * errors) and `other` (500, a real server failure).
	 */
	| { kind: 'bad_request'; message: string }
	| { kind: 'unauthorized' }
	/**
	 * Spec M10 RBAC: the caller is authenticated but their role does not
	 * permit this action (e.g. a `viewer` calling a mutating endpoint, or a
	 * non-`admin` calling a `/api/users`/`users_*` route). Mirrors
	 * `crates/banto-core/src/error.rs`'s `BantoError::Forbidden` /
	 * `ErrorBody::Forbidden` exactly (no extra fields) - distinct from
	 * `unauthorized` (no/invalid session at all).
	 */
	| { kind: 'forbidden' }
	/**
	 * Issue #638 optimistic lock: the record changed since it was read (the
	 * `version` sent with an update / delete is not the current one) - HTTP
	 * 409. Mirrors `crates/banto-core/src/error.rs`'s `BantoError::Conflict` /
	 * `ErrorBody::Conflict`. `current` is the record as it is now, in the
	 * resource's own wire shape (absent when the server had none to send).
	 */
	| { kind: 'conflict'; message: string; current?: unknown }
	| { kind: 'storage'; message: string }
	| { kind: 'other'; message: string };

/**
 * The correlation id in a `storage` body's message (Issue #1328), or `null`.
 * The server writes the failure's text to its stderr under the same id
 * (`crates/banto-core/src/error.rs` `report_internal`).
 */
export function internalErrorId(message: string): string | null {
	return /^internal error \(id: ([0-9a-f]{8})\)$/.exec(message)?.[1] ?? null;
}

function describe(body: ErrorBody): string {
	switch (body.kind) {
		case 'not_found':
			return `resource not found: ${body.resource}/${body.id}`;
		// The server writes each `message` for the user, and a toast of an
		// operation with no form (a delete) has only this text to say why. A
		// form's save does not toast it: it shows `field_errors` under the fields.
		case 'validation': {
			// A body from the wire is only checked by its `kind`, so this must not
			// throw on one without the list or with a `message` that is not text.
			const fieldErrors = Array.isArray(body.field_errors) ? body.field_errors : [];
			const reasons = fieldErrors
				.map((error: { message?: unknown } | null) => error?.message)
				.filter((message) => typeof message === 'string' && message.trim() !== '');
			return reasons.length > 0 ? reasons.join(' / ') : 'validation failed';
		}
		case 'bad_request':
			return body.message;
		case 'unauthorized':
			return 'unauthorized';
		// Same convention as 'unauthorized' above (a plain describe() string,
		// not necessarily what a UI shows directly) except this one IS the
		// user-facing message the RBAC-gated pages/usersAdmin.ts toast
		// verbatim via `ProviderError.message` — a `forbidden` is always the
		// direct result of a role check the user can understand ("you're not
		// allowed to do that"), unlike 'unauthorized', which normally never
		// reaches a toast at all (it triggers a redirect to /login instead).
		case 'forbidden':
			return adminCoreMessage('forbidden');
		// Like 'forbidden': a toast may show it as is ("someone else changed
		// it first"), so it is the user-facing text, not the server's message.
		case 'conflict':
			return adminCoreMessage('conflict');
		// Issue #1328: the server keeps an internal failure's text and sends
		// `internal error (id: 1a2b3c4d)`. Show our own sentence with that id,
		// so the user can quote it and the operator can find the record. A
		// message without an id (an older server) is shown as before.
		case 'storage': {
			const id = internalErrorId(body.message);
			return id === null
				? `storage error: ${body.message}`
				: `${adminCoreMessage('internalError')} (ID: ${id})`;
		}
		case 'other':
			return body.message;
	}
}

/**
 * Why a request never got an answer from the server (Issue #637): `'network'`
 * - `fetch` rejected (unreachable, connection refused/reset, DNS);
 * `'timeout'` - the request's own deadline expired first. Carried on a
 * `ProviderError` as `networkFailure`, never as an `ErrorBody` kind: a new
 * kind would break every consumer's exhaustive `switch (body.kind)`. The
 * body stays `{ kind: 'other', message }` as before.
 */
export type NetworkFailure = 'network' | 'timeout';

/** Thrown by DataProvider/AuthProvider implementations; carries the wire-shaped `ErrorBody`. */
export class ProviderError extends Error {
	readonly body: ErrorBody;
	/** Set only when the server never answered (see `NetworkFailure`, `isNetworkError`). */
	readonly networkFailure?: NetworkFailure;

	constructor(body: ErrorBody, options?: { networkFailure?: NetworkFailure }) {
		super(describe(body));
		this.name = 'ProviderError';
		this.body = body;
		if (options?.networkFailure) this.networkFailure = options.networkFailure;
	}
}

export function isProviderError(error: unknown): error is ProviderError {
	return error instanceof ProviderError;
}

/**
 * Did this request fail because the server could not be reached (a `fetch`
 * rejection or a timeout, Issue #637)? `false` for every answer the server
 * gave - a `4xx`/`5xx` is the server speaking - and for a request the caller
 * aborted itself. Read `error.networkFailure` for which of the two it was.
 */
export function isNetworkError(
	error: unknown
): error is ProviderError & { readonly networkFailure: NetworkFailure } {
	return error instanceof ProviderError && error.networkFailure !== undefined;
}

export function notFound(resource: string, id: string | number): ProviderError {
	return new ProviderError({ kind: 'not_found', resource, id: String(id) });
}

export function validation(fieldErrors: FieldError[]): ProviderError {
	return new ProviderError({ kind: 'validation', field_errors: fieldErrors });
}

/**
 * `AuthProvider.resolve()` rejected because its answer is about a credential
 * that changed while it was in flight (Issue #260, design §5.2/§5.3, I-23):
 * a state-changing operation (login/logout/changePassword) was still
 * pending when the answer arrived, or the backend reported the session slot
 * re-bound during the check. Distinct from a `ProviderError` (the backend
 * could not answer): the caller should ask again, not report a failure.
 */
export class StaleAnswerError extends Error {
	constructor(
		message = 'the session answer is stale: the credential changed while it was in flight'
	) {
		super(message);
		this.name = 'StaleAnswerError';
	}
}

export function isStaleAnswerError(error: unknown): error is StaleAnswerError {
	return error instanceof StaleAnswerError;
}
