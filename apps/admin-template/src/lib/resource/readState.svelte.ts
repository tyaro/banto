/**
 * The state of a "load once" read as a screen draws it (Issue #1326): a failed
 * read must not look like "0 rows". `ListResource.load()` clears `error` when a
 * read STARTS, so a screen reading it directly would drop the failure (and show
 * the empty numbers) while a reload is in flight.
 */
import { isProviderError, type ListResource, type ProviderError } from '@banto/admin-core';

export interface ReadState {
	/** The last SETTLED read's failure: kept while the next read is in flight. */
	readonly error: ProviderError | null;
	/**
	 * There are rows to show: a read has succeeded (0 rows included), and none was refused since.
	 * After a refusal (403 / 401) the earlier rows are no longer this user's to see, so this is
	 * `false` until a read succeeds again - whatever the reads in between fail with.
	 */
	readonly loaded: boolean;
	/** Stop following the list. Call from the owner's cleanup. */
	dispose(): void;
}

function isRefusal(error: ProviderError | null): boolean {
	return (
		isProviderError(error) &&
		(error.body.kind === 'forbidden' || error.body.kind === 'unauthorized')
	);
}

/** Call before the first `load()`. */
export function createReadState<T>(
	list: Pick<ListResource<T>, 'rows' | 'loading' | 'error'>
): ReadState {
	// The `rows` not to show. A successful read assigns a new array.
	let hidden = list.rows;
	let settled: ProviderError | null = null;
	const state = $derived.by(() => {
		const rows = list.rows;
		if (!list.loading) {
			settled = list.error;
			if (isRefusal(settled)) hidden = rows;
		}
		return { error: settled, loaded: rows !== hidden };
	});
	// Follow every settled read, also while no screen draws it (the pop-out window during a session
	// recheck): a refusal nobody read would be lost.
	const dispose = $effect.root(() => {
		$effect(() => void state);
	});
	return {
		get error() {
			return state.error;
		},
		get loaded() {
			return state.loaded;
		},
		dispose
	};
}

/**
 * How a screen that keeps older values shows a failed read: `replace` - there is
 * nothing to show (never read, or refused), so the failure takes the place of the
 * content; `banner` - the values of an earlier read stay, with the failure said
 * above them.
 */
export function readFailureView(
	state: Pick<ReadState, 'error' | 'loaded'>
): 'replace' | 'banner' | null {
	if (state.error === null) return null;
	return state.loaded ? 'banner' : 'replace';
}
