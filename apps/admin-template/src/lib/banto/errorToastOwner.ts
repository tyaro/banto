/**
 * Error toasts stay until dismissed (#1326), and the toast store outlives a
 * login: one user's failure must not be left on (or arrive on) the next
 * one's screen.
 *
 * - `watchErrorToastOwner` drops the error toasts already shown when the
 *   confirmed user changes (logout, login, another tab logging in as someone
 *   else).
 * - `createUserNotify` is the `notify` of a screen or an operation: it says
 *   nothing once the user it was created for is gone, so a request that fails
 *   (or succeeds) late stays silent.
 *
 * Both share one judgment: an `unknown` snapshot (a session being confirmed
 * again) is no change, and neither is the first confirmed state.
 */
import {
	getSessionController,
	notify,
	type SessionController,
	type SessionSnapshot
} from '@banto/admin-core';
import type { ToastStore } from '@banto/ui';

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

/** Call `onChange` each time the confirmed user changes; returns the unsubscribe function. */
function followUser(controller: SessionController, onChange: () => void): () => void {
	let user = userBefore(controller.snapshot);
	const apply = (snapshot: SessionSnapshot): void => {
		if (snapshot.status === 'unknown') return;
		const next = userKey(snapshot);
		if (user !== null && user !== next) onChange();
		user = next;
	};
	apply(controller.snapshot);
	return controller.subscribe((snapshot) => apply(snapshot));
}

/** Start watching; returns the unsubscribe function (an `$effect` cleanup). */
export function watchErrorToastOwner(
	controller: SessionController,
	store: Pick<ToastStore, 'toasts' | 'dismiss'>
): () => void {
	return followUser(controller, () => {
		for (const toast of store.toasts.filter((t) => t.kind === 'error')) store.dismiss(toast.id);
	});
}

/** How many times the confirmed user has changed, per controller (followed from the first use on). */
const userChanges = new WeakMap<SessionController, { count: number }>();

/**
 * `notify` for the user signed in NOW. A screen that is rebuilt per user
 * calls this once when it is initialised; a part that outlives a login (the
 * command palette) calls it when an operation starts. Not for notices that
 * are about the change of user itself or about the app (logout result, login,
 * server notices, connection).
 */
export function createUserNotify(
	controller: SessionController = getSessionController(),
	send: typeof notify = notify
): typeof notify {
	let changes = userChanges.get(controller);
	if (!changes) {
		const created = { count: 0 };
		followUser(controller, () => (created.count += 1));
		userChanges.set(controller, created);
		changes = created;
	}
	const state = changes;
	const held = state.count;
	return (kind, message) => {
		if (state.count === held) send(kind, message);
	};
}
