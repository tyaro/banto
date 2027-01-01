/**
 * What the panels below a record's form (`ResourceDetail`'s `after`) hold
 * that was not sent yet - a comment being written, say. The form's leave
 * guard and the drawer's `hasPendingChanges()` count it, so leaving the
 * record asks first; the form's own "unsaved" notice does not (nothing the
 * save button would save).
 *
 * What a panel has SENT and awaits the answer of is `sending`, apart from
 * that: it cannot be called off, so the drawer waits for it, like for the
 * form's own save, instead of offering to discard it.
 *
 * A panel names itself (`source`), so several panels do not clear each other,
 * and says `false` again when it has nothing left or goes away.
 */
import { SvelteMap } from 'svelte/reactivity';

/** The function a panel in `after` is handed. It tells the whole state each time. */
export type SetAfterUnsaved = (source: string, unsaved: boolean, sending?: boolean) => void;

export interface AfterUnsaved {
	set: SetAfterUnsaved;
	/** Some panel holds something unsent, or awaits an answer. Reactive. */
	readonly pending: boolean;
	/** Some panel awaits the answer to what it sent. Reactive. */
	readonly sending: boolean;
	/** The panels are not on screen any more. */
	clear(): void;
	/** The record is gone: nothing is left to lose, now or later. */
	close(): void;
}

export function createAfterUnsaved(): AfterUnsaved {
	/** The panels that hold something; the value: whether it was sent. */
	const sources = new SvelteMap<string, boolean>();
	let closed = false;
	return {
		set(source, unsaved, sending = false) {
			if ((unsaved || sending) && !closed) sources.set(source, sending);
			else sources.delete(source);
		},
		get pending() {
			return sources.size > 0;
		},
		get sending() {
			return [...sources.values()].includes(true);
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
