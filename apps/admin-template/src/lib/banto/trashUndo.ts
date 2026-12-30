/**
 * The app's one "can this delete be undone?" reading and its one set of
 * "undo" toasts (Issue #1361, trash-design §6, §14.5): `lib/resource/`'s
 * `trashAvailability.ts` and `undoDelete.ts` wired to the session, the
 * provider, the toast store and the texts.
 *
 * Module state, not a screen's: the toast of a delete on the detail page is
 * still there, and its button still works, after the page went back to the
 * list.
 */
import {
	currentSessionScope,
	getDataProvider,
	getSessionController,
	invalidate,
	isCurrentSessionScope,
	type SessionScope
} from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';
import { formatCount } from './i18n';
import { toastStore } from '#lib/toast.svelte.js';
import { createTrashAvailability } from '#lib/resource/trashAvailability.js';
import {
	createUndoDelete,
	type RestoreFailure,
	type UndoKind,
	type UndoOffer
} from '#lib/resource/undoDelete.js';
import { readTrashResources } from './trashAdmin';

/** Read once per login; `uses(resource)` is asked when delete is pressed. */
export const trashAvailability = createTrashAvailability<SessionScope>({
	read: readTrashResources,
	capture: currentSessionScope,
	isCurrent: isCurrentSessionScope
});

function failureText(failure: RestoreFailure): string {
	switch (failure.kind) {
		case 'gone':
			return m['resource.restoreGone']();
		case 'conflict':
			return m['resource.restoreConflict']();
		case 'forbidden':
			return m['resource.restoreForbidden']();
		case 'unknown':
			return m['resource.restoreUnknown']();
		case 'unconfirmed':
			return failure.detail
				? `${m['resource.restoreUnconfirmed']()} (${failure.detail})`
				: m['resource.restoreUnconfirmed']();
		case 'error':
			return m['resource.restoreFailed']({ message: failure.message });
	}
}

/**
 * Is the pointer or the keyboard focus on the toast? `ToastHost` marks each
 * toast with `data-toast-id`.
 */
function toastEngaged(toastId: string): boolean {
	if (typeof document === 'undefined') return false;
	for (const element of document.querySelectorAll<HTMLElement>('[data-toast-id]')) {
		if (element.dataset.toastId !== toastId) continue;
		return element.matches(':hover') || element.contains(document.activeElement);
	}
	return false;
}

const undoDelete = createUndoDelete<SessionScope>({
	toasts: toastStore,
	provider: getDataProvider,
	invalidate,
	isCurrent: isCurrentSessionScope,
	onSessionChange: (listener) => void getSessionController().subscribe(() => listener()),
	engaged: toastEngaged,
	messages: {
		deleted: (kind: UndoKind, count: number) =>
			kind === 'one'
				? m['common.deleted']()
				: m['resource.bulkDeleteDone']({ count: formatCount(count) }),
		undo: () => m['resource.undoDelete'](),
		restored: (kind: UndoKind, count: number) =>
			kind === 'one'
				? m['resource.restored']()
				: m['resource.bulkRestored']({ count: formatCount(count) }),
		failed: failureText
	}
});

/**
 * Show a delete's notice with the "undo" button; `false` when it cannot be
 * offered (the caller then shows its plain notice).
 */
export function offerUndoDelete(input: UndoOffer<SessionScope>): boolean {
	return undoDelete.offer(input);
}
