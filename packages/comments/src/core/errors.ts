/**
 * What a rejection of `CommentsClient` means, read by shape: the package
 * imports nothing but `svelte`, so `@banto/admin-core`'s `ProviderError`
 * (`{ body: { kind, ... } }`) is not imported. A bare `{ kind }` is read the
 * same way.
 */
import type { CommentRow } from '../types';

/**
 * - `unavailable`: the record or the comment cannot be read or written by this
 *   session (`not_found`, `forbidden`, `unauthorized`).
 * - `conflict`: the comment is at another version.
 * - `other`: everything else, a failed connection included.
 */
export type ErrorKind = 'unavailable' | 'conflict' | 'other';

function errorBody(err: unknown): Record<string, unknown> | null {
	if (!err || typeof err !== 'object') return null;
	const body = (err as { body?: unknown }).body;
	if (body && typeof body === 'object' && 'kind' in body) return body as Record<string, unknown>;
	return 'kind' in err ? (err as Record<string, unknown>) : null;
}

export function errorKind(err: unknown): ErrorKind {
	switch (errorBody(err)?.kind) {
		case 'not_found':
		case 'forbidden':
		case 'unauthorized':
			return 'unavailable';
		case 'conflict':
			return 'conflict';
		default:
			return 'other';
	}
}

/** The comment as it is now, when a `conflict` carries it. */
export function conflictCurrent(err: unknown): CommentRow | null {
	const body = errorBody(err);
	if (body?.kind !== 'conflict') return null;
	const current = body.current as Partial<CommentRow> | null | undefined;
	if (
		!current ||
		typeof current !== 'object' ||
		typeof current.id !== 'number' ||
		typeof current.version !== 'number' ||
		typeof current.body !== 'string'
	) {
		return null;
	}
	return current as CommentRow;
}

/** The text of a rejection, or `unknown()` when it has none. */
export function errorMessage(err: unknown, unknown: () => string): string {
	if (
		err &&
		typeof err === 'object' &&
		'message' in err &&
		typeof (err as { message: unknown }).message === 'string' &&
		(err as { message: string }).message !== ''
	) {
		return (err as { message: string }).message;
	}
	if (typeof err === 'string' && err !== '') return err;
	return unknown();
}
