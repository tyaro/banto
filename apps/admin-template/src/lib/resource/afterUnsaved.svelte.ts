/**
 * What the panels below a record's form (`ResourceDetail`'s `after`) hold
 * that was not sent yet - a comment being written, say. The form's leave
 * guard and the drawer's `hasPendingChanges()` count it, so leaving the
 * record asks first; the form's own "unsaved" notice does not (nothing the
 * save button would save).
 *
 * A panel names itself (`source`), so several panels do not clear each other,
 * and says `false` again when it has nothing left or goes away.
 */
import { SvelteSet } from 'svelte/reactivity';

/** The function a panel in `after` is handed. */
export type SetAfterUnsaved = (source: string, unsaved: boolean) => void;

export interface AfterUnsaved {
	set: SetAfterUnsaved;
	/** Some panel holds something unsent. Reactive. */
	readonly pending: boolean;
	/** The panels are not on screen any more. */
	clear(): void;
	/** The record is gone: nothing is left to lose, now or later. */
	close(): void;
}

export function createAfterUnsaved(): AfterUnsaved {
	const sources = new SvelteSet<string>();
	let closed = false;
	return {
		set(source, unsaved) {
			if (unsaved && !closed) sources.add(source);
			else sources.delete(source);
		},
		get pending() {
			return sources.size > 0;
		},
		clear() {
			sources.clear();
		},
		close() {
			closed = true;
			sources.clear();
		}
	};
}
