/**
 * Internal (not exported): is the user who started an operation still the one
 * signed in (#1326)? Error toasts stay until dismissed, so a late failure of
 * one user's request must not be shown to the next.
 *
 * Unlike `isCurrentSessionScope` (the `generation`, which also advances while
 * the SAME session is confirmed again), only a change of the confirmed user
 * counts: logout, login, another account. `unknown` is no change, and neither
 * is the first confirmed state - so without a session (a data provider on its
 * own) nothing is ever held back.
 */
import { untrack } from 'svelte';
import {
	getSessionController,
	type SessionController,
	type SessionSnapshot
} from './sessionController.svelte';

const followed = new WeakMap<SessionController, { changes: number }>();

/**
 * Whose session a confirmed snapshot is. An account without an `accountId` has
 * no owner: its login name can be given to someone else (ADR-0034), so the
 * same name confirmed again counts as another user (the `generation`).
 */
function userKey(snapshot: SessionSnapshot): string {
	if (snapshot.status === 'none') return 'none';
	return snapshot.owner !== null ? `owner:${snapshot.owner}` : `unowned:${snapshot.generation}`;
}

/**
 * The user before the first snapshot seen. `null` (whoever is confirmed first
 * is no change) only at start-up: an `unknown` that is not the initial one
 * (`generation` 0) follows a confirmed state, and without a known owner the
 * next confirmed user cannot be shown to be the same.
 */
function userBefore(snapshot: SessionSnapshot): string | null {
	if (snapshot.previousActiveOwner !== null) return `owner:${snapshot.previousActiveOwner}`;
	return snapshot.status === 'unknown' && snapshot.generation > 0
		? `unowned:${snapshot.generation}`
		: null;
}

function follow(controller: SessionController): { changes: number } {
	let state = followed.get(controller);
	if (state) return state;
	const created = { changes: 0 };
	let user = untrack(() => userBefore(controller.snapshot));
	const apply = (snapshot: SessionSnapshot): void => {
		if (snapshot.status === 'unknown') return;
		const next = userKey(snapshot);
		if (user !== null && user !== next) created.changes += 1;
		user = next;
	};
	// Untracked: a caller's effect (one that runs `load()`) must not come to
	// depend on the session.
	untrack(() => apply(controller.snapshot));
	controller.subscribe(apply);
	followed.set(controller, created);
	state = created;
	return state;
}

/** Call when an operation starts; the answer says whether its toast may still be shown. */
export function captureSessionUser(): () => boolean {
	const state = follow(getSessionController());
	const changes = state.changes;
	return () => state.changes === changes;
}
