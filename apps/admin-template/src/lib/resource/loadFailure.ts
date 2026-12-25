/**
 * What a screen says about a failed read, beside its fixed sentence (Issue
 * #1328). These screens stay up, so only text meant for the user goes there.
 */
import { internalErrorId, isProviderError } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';

/**
 * - an internal error (`storage`) with an ID: the sentence with that ID;
 * - without one (an older server, a provider of the app's own): a fixed
 *   sentence. The body may be the database's own text, and
 *   `ProviderError.message` carries it, so it is not shown;
 * - any other `ProviderError`: its message;
 * - anything else (a thrown exception): `null`, nothing to add.
 */
export function loadFailureDetail(error: unknown): string | null {
	if (!isProviderError(error)) return null;
	if (error.body.kind === 'storage' && internalErrorId(error.body.message) === null) {
		return m['resource.loadErrorInternal']();
	}
	return error.message;
}

/** `hint` (what to do) followed by the detail, if there is one. */
export function loadFailureDescription(error: unknown, hint: string): string {
	const detail = loadFailureDetail(error);
	return detail === null ? hint : `${hint} ${detail}`;
}

/** The server answered that it failed inside: "check your connection" does not apply. */
export function isInternalFailure(error: unknown): boolean {
	return isProviderError(error) && error.body.kind === 'storage';
}
