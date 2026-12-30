/**
 * The check of an `updateMany` answer (Issue #1362), shared by the HTTP and
 * Tauri providers.
 */
import { isNetworkError, ProviderError, type ErrorBody } from '../errors';
import type { UpdateManyResult } from '../provider';

/** An answer that does not say what happened: neither success nor a refusal. */
export function unreadableUpdateMany(): ProviderError {
	return new ProviderError({ kind: 'other', message: 'unreadable answer to updateMany' });
}

function isCount(value: unknown): value is number {
	return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

/**
 * `answer` as `{ updated, unchanged }` for a request of `sent` records, or a
 * thrown `unreadableUpdateMany()`: the request is all or nothing, so the two
 * counts add up to `sent`.
 */
export function updateManyAnswer(answer: unknown, sent: number): UpdateManyResult {
	if (typeof answer !== 'object' || answer === null) throw unreadableUpdateMany();
	const { updated, unchanged } = answer as { updated?: unknown; unchanged?: unknown };
	if (!isCount(updated) || !isCount(unchanged) || updated + unchanged !== sent) {
		throw unreadableUpdateMany();
	}
	return { updated, unchanged };
}

/** The kinds that say "refused, nothing changed", with the status REST sends each with. */
const REFUSAL_STATUS: Partial<Record<ErrorBody['kind'], number>> = {
	bad_request: 400,
	unauthorized: 401,
	forbidden: 403,
	not_found: 404,
	conflict: 409,
	validation: 422
};

/** Does a refusal carry what its kind promises? The wire is only checked by `kind` elsewhere. */
function isCompleteRefusal(body: ErrorBody): boolean {
	const wire = body as Record<string, unknown>;
	switch (body.kind) {
		case 'validation':
			return (
				Array.isArray(wire.field_errors) &&
				wire.field_errors.length > 0 &&
				wire.field_errors.every(
					(entry: unknown) =>
						typeof entry === 'object' &&
						entry !== null &&
						typeof (entry as Record<string, unknown>).field === 'string' &&
						typeof (entry as Record<string, unknown>).message === 'string'
				)
			);
		case 'conflict':
		case 'bad_request':
			return typeof wire.message === 'string';
		case 'not_found':
			return typeof wire.resource === 'string' && typeof wire.id === 'string';
		default:
			return true;
	}
}

/**
 * What a failed `updateMany` rejects with. A caller takes a refusal as
 * "nothing changed", so `error` is passed on as one only when its body is
 * complete and - over HTTP, where `status` is the answer's - the status is the
 * one that kind is sent with. A `502` with a `conflict` body, or a
 * `validation` without its field errors, is `unreadableUpdateMany()`: it does
 * not say what happened. `storage`, `other` and a lost connection never were a
 * refusal and pass unchanged.
 */
export function updateManyFailure(error: unknown, status?: number): ProviderError {
	if (!(error instanceof ProviderError)) return unreadableUpdateMany();
	if (isNetworkError(error)) return error;
	const expected = REFUSAL_STATUS[error.body.kind];
	if (expected === undefined) return error;
	if (status !== undefined && status !== expected) return unreadableUpdateMany();
	return isCompleteRefusal(error.body) ? error : unreadableUpdateMany();
}
