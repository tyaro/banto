/**
 * Error toasts stay until dismissed (#1326), and the toast store outlives a
 * login: drop them when the confirmed user changes (logout, login, another
 * tab logging in as someone else), so one user's failure is not left on
 * screen for the next. An `unknown` snapshot (a session being confirmed
 * again) is no change, and neither is the first confirmed state.
 */
import type { SessionController, SessionSnapshot } from '@banto/admin-core';
import type { ToastStore } from '@banto/ui';

/** Start watching; returns the unsubscribe function (an `$effect` cleanup). */
export function watchErrorToastOwner(
	controller: SessionController,
	store: Pick<ToastStore, 'toasts' | 'dismiss'>
): () => void {
	let user: string | null = null;
	const apply = (snapshot: SessionSnapshot): void => {
		if (snapshot.status === 'unknown') return;
		const next =
			snapshot.status === 'none'
				? 'none'
				: `${snapshot.kind}:${snapshot.owner ?? snapshot.identity?.id ?? ''}`;
		if (user !== null && user !== next) {
			for (const toast of store.toasts.filter((t) => t.kind === 'error')) store.dismiss(toast.id);
		}
		user = next;
	};
	apply(controller.snapshot);
	return controller.subscribe((snapshot) => apply(snapshot));
}
