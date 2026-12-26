/**
 * What a screen says about a failed read, beside its fixed sentence (Issue
 * #1328). These screens stay up, so only text meant for the user goes there.
 */
import { internalErrorId, isProviderError, ProviderError } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';

/**
 * - refused (403 / 401): a fixed sentence about permission or signing in, with
 *   no "check your connection" beside it (the body of a 401 is not a sentence);
 * - an internal error (`storage`) with an ID: the sentence with that ID;
 * - without one (an older server, a provider of the app's own): a fixed
 *   sentence. The body may be the database's own text, and
 *   `ProviderError.message` carries it, so it is not shown;
 * - any other `ProviderError`: its message;
 * - anything else (a thrown exception): `null`, nothing to add.
 */
export function loadFailureDetail(error: unknown): string | null {
	if (!isProviderError(error)) return null;
	if (error.body.kind === 'forbidden') return m['resource.loadErrorForbidden']();
	if (error.body.kind === 'unauthorized') return m['resource.loadErrorUnauthorized']();
	if (error.body.kind === 'storage' && internalErrorId(error.body.message) === null) {
		return m['resource.loadErrorInternal']();
	}
	return error.message;
}

/**
 * `hint` (what to do) followed by the detail, if there is one. A refusal says
 * only why: the hint of the screen is about a failure that a reload may fix.
 */
export function loadFailureDescription(error: unknown, hint: string): string {
	const detail = loadFailureDetail(error);
	if (detail === null) return hint;
	return isRefusal(error) ? detail : `${hint} ${detail}`;
}

/** The server refused the read (403 / 401): the earlier values are not this user's to see. */
export function isRefusal(error: unknown): boolean {
	return (
		isProviderError(error) &&
		(error.body.kind === 'forbidden' || error.body.kind === 'unauthorized')
	);
}

/** What a failed read threw, as the `ProviderError` the failure views take. */
export function toLoadError(error: unknown): ProviderError {
	return isProviderError(error)
		? error
		: new ProviderError({ kind: 'other', message: String(error) });
}

/** The server answered that it failed inside: "check your connection" does not apply. */
export function isInternalFailure(error: unknown): boolean {
	return isProviderError(error) && error.body.kind === 'storage';
}
