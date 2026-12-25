/**
 * The state of a "load once" read as a screen draws it (Issue #1326): a failed
 * read must not look like "0 rows". `ListResource.load()` clears `error` when a
 * read STARTS, so a screen reading it directly would drop the failure (and show
 * the empty numbers) while a reload is in flight.
 */
import type { ListResource, ProviderError } from '@banto/admin-core';

export interface ReadState {
	/** The last SETTLED read's failure: kept while the next read is in flight. */
	readonly error: ProviderError | null;
	/** A read has succeeded at least once (0 rows included). */
	readonly loaded: boolean;
}

/** Call before the first `load()`. */
export function createReadState<T>(
	list: Pick<ListResource<T>, 'rows' | 'loading' | 'error'>
): ReadState {
	// A successful read assigns a new array to `rows`.
	const unread = list.rows;
	let settled: ProviderError | null = null;
	const loaded = $derived(list.rows !== unread);
	const error = $derived.by(() => {
		if (!list.loading) settled = list.error;
		return settled;
	});
	return {
		get error() {
			return error;
		},
		get loaded() {
			return loaded;
		}
	};
}

/**
 * How a screen that keeps older values shows a failed read: `replace` - nothing
 * was ever read, so the failure takes the place of the content; `banner` - the
 * values of an earlier read stay, with the failure said above them.
 */
export function readFailureView(state: ReadState): 'replace' | 'banner' | null {
	if (state.error === null) return null;
	return state.loaded ? 'banner' : 'replace';
}
