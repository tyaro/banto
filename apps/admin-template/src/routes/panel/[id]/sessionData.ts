/**
 * What a pop-out panel window shows of one login session (Issue #1128,
 * review of PR #1132): the data it read belongs to the session it was read
 * in, and must not be drawn for another one.
 *
 * The window follows its `SessionController` (`+page.svelte`): when the
 * main window logs out and somebody else logs in, the window is "active"
 * again - for another user. A data source that kept its rows through that
 * (`ListResource.load()` keeps the previous rows while it reads, and after a
 * failed read) would show the previous user's rows under the new session.
 * So the source is tied to the session GENERATION (`snapshot.generation`: it
 * changes whenever the session's status, owner or kind does - the same key
 * `routes/(app)/+layout.svelte` rebuilds its page on): asking for another
 * generation disposes the old source and creates an empty one.
 *
 * Plain TypeScript (no runes) so that the rule is unit-tested; the page
 * calls it from an effect. Removed with `routes/panel` by `scripts/scaffold.mjs`.
 */
export interface SessionData<T> {
	/**
	 * The source of session `generation`: the one already held when it was
	 * made for this generation, otherwise a new one (the old one is disposed
	 * first).
	 */
	of(generation: number): T;
	/** No session any more (logged out, the window is going away): the held source is disposed. */
	drop(): void;
}

export function createSessionData<T>(create: () => T, dispose: (value: T) => void): SessionData<T> {
	let held: { generation: number; value: T } | null = null;
	function drop(): void {
		if (held === null) return;
		const { value } = held;
		held = null;
		dispose(value);
	}
	return {
		of(generation) {
			if (held !== null && held.generation === generation) return held.value;
			drop();
			held = { generation, value: create() };
			return held.value;
		},
		drop
	};
}
