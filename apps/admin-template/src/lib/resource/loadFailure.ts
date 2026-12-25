/**
 * What a screen says about a failed read, beside its fixed sentence (Issue
 * #1328): the `ProviderError` message - for an internal error that is the
 * sentence with the ID the server logged the failure under. Anything else is
 * shown as `handleExport` shows it (`String(error)`).
 */
import { internalErrorId, isProviderError } from '@banto/admin-core';

export function loadFailureDetail(error: unknown): string {
	return isProviderError(error) ? error.message : String(error);
}

/** The server answered that it failed inside: "check your connection" does not apply. */
export function isInternalFailure(error: unknown): boolean {
	return (
		isProviderError(error) &&
		error.body.kind === 'storage' &&
		internalErrorId(error.body.message) !== null
	);
}
