/**
 * "Undo" on the notice of a delete (Issue #1361, trash-design §6, §14.5): the
 * decisions, kept out of the screens so they can be tested without one.
 *
 * A delete that reported trash ids shows its "deleted" toast with an "undo"
 * button for `UNDO_TOAST_MS`. Pressing it sends ONE `DataProvider.restoreMany`
 * with every id of that delete, reloads what the delete had reloaded and says
 * how it went.
 *
 * The offer lives here, not in the screen that deleted: the detail page goes
 * back to the list right after a delete, and the button must still work.
 * It belongs to the session that deleted - a restore sent after a change of
 * user would run in the next one's name:
 * - no toast when the session is no longer the one the delete was sent in;
 * - the toast goes when the session changes;
 * - the button asks again right before the request, and a restore whose
 *   answer arrives after a change says nothing.
 *
 * Pure and UI-agnostic; `lib/banto/trashUndo.ts` wires it to the toast store,
 * the provider, the session and the texts.
 */
import { isNetworkError, isProviderError } from '@banto/admin-core';

/** How long the toast with the "undo" button stays. */
export const UNDO_TOAST_MS = 10_000;

/**
 * The longest it stays while the pointer or the keyboard focus is on it (so
 * it does not vanish under a press that is about to land). Bounded: on a touch
 * screen "hover" can stick to the last thing tapped.
 */
export const UNDO_TOAST_MAX_MS = 30_000;

/** How often an expired toast that is still in use is looked at again. */
const UNDO_TOAST_RECHECK_MS = 1_000;

/**
 * The trash ids of a delete of `count` records, or `null` when what arrived
 * cannot be used: not an array, an entry that is not a positive integer, a
 * repeated id, or not exactly one id per deleted record. `null` means no
 * "undo" - never a partial one.
 */
export function validTrashIds(value: unknown, count: unknown): number[] | null {
	if (!Array.isArray(value) || value.length === 0 || value.length !== count) return null;
	const ids: number[] = [];
	for (const entry of value) {
		if (typeof entry !== 'number' || !Number.isSafeInteger(entry) || entry <= 0) return null;
		if (ids.includes(entry)) return null;
		ids.push(entry);
	}
	return ids;
}

export type RestoreFailure =
	/** `not_found`: already restored, or purged. */
	| { kind: 'gone' }
	/** `conflict`: a record with the same key exists. */
	| { kind: 'conflict' }
	| { kind: 'forbidden' }
	/** The server could not be reached: the restore may or may not have run. */
	| { kind: 'unknown' }
	/** It answered, but not that every record came back. */
	| { kind: 'unconfirmed'; detail?: string }
	| { kind: 'error'; message: string };

/** Does the answer say that all `count` records came back (it is all or nothing)? */
export function restoredAll(answer: unknown, count: number): boolean {
	return (
		typeof answer === 'object' &&
		answer !== null &&
		(answer as { restored?: unknown }).restored === count
	);
}

/**
 * What a failed `restoreMany` means for the user. `other` is what an answer
 * without the server's error body becomes (a gateway's timeout page, a lost
 * desktop call): whether the request ran is not known. A server may also
 * refuse with it and say why, so its text goes along. An error that is not
 * the server's at all (a successful answer cut off or unreadable while its
 * body was read) says nothing about the outcome either.
 */
export function restoreFailureOf(err: unknown): RestoreFailure {
	if (isNetworkError(err)) return { kind: 'unknown' };
	if (isProviderError(err)) {
		if (err.body.kind === 'not_found') return { kind: 'gone' };
		if (err.body.kind === 'conflict') return { kind: 'conflict' };
		if (err.body.kind === 'forbidden') return { kind: 'forbidden' };
		if (err.body.kind === 'other') return { kind: 'unconfirmed', detail: err.message };
		return { kind: 'error', message: err.message };
	}
	return { kind: 'unconfirmed' };
}

export interface UndoMessages {
	/** The delete's own notice (`one`: a single delete; `many`: a bulk delete of `count`). */
	deleted: (kind: UndoKind, count: number) => string;
	undo: () => string;
	restored: (kind: UndoKind, count: number) => string;
	failed: (failure: RestoreFailure) => string;
}

export type UndoKind = 'one' | 'many';

interface ToastSink {
	push(
		kind: 'success' | 'error',
		message: string,
		options?: { action?: { label: string; onAction: () => void }; durationMs?: number }
	): string;
	dismiss(id: string): void;
}

export interface UndoDeleteDeps<Scope> {
	toasts: ToastSink;
	/** The provider NOW (`getDataProvider()`): asked at the offer and again at the press. */
	provider: () => {
		restoreMany?: (resource: string, trashIds: number[]) => Promise<unknown>;
	};
	/** Reload what a delete of `resource` reloads. */
	invalidate: (resource: string) => void;
	/** `isCurrentSessionScope`. */
	isCurrent: (scope: Scope) => boolean;
	/** Call `listener` after every change of the session. Asked for once, at the first offer. */
	onSessionChange: (listener: () => void) => void;
	/** Is the pointer or the keyboard focus on this toast? */
	engaged: (toastId: string) => boolean;
	messages: UndoMessages;
}

export interface UndoOffer<Scope> {
	resource: string;
	/** Checked ids (`validTrashIds`) of ONE delete. */
	trashIds: readonly number[];
	/** The session the delete was sent in (`currentSessionScope()` at the send). */
	scope: Scope;
	kind: UndoKind;
}

export interface UndoDelete<Scope> {
	/**
	 * Show the delete's notice with the "undo" button. `false` (nothing shown)
	 * when it cannot be offered - the session changed since the delete was
	 * sent, the provider cannot restore, there is no id - and the caller shows
	 * its plain notice instead.
	 */
	offer(input: UndoOffer<Scope>): boolean;
}

export function createUndoDelete<Scope>(deps: UndoDeleteDeps<Scope>): UndoDelete<Scope> {
	interface Shown {
		scope: Scope;
		timer: ReturnType<typeof setTimeout> | undefined;
		pressed: boolean;
	}
	const shown = new Map<string, Shown>();
	let following = false;

	function close(toastId: string): void {
		const entry = shown.get(toastId);
		if (!entry) return;
		clearTimeout(entry.timer);
		shown.delete(toastId);
		deps.toasts.dismiss(toastId);
	}

	/** The session changed: the offers of any other session go, unused. */
	function dropStale(): void {
		for (const [toastId, entry] of [...shown]) {
			if (!deps.isCurrent(entry.scope)) close(toastId);
		}
	}

	async function restore(input: UndoOffer<Scope>): Promise<void> {
		const provider = deps.provider();
		const restoreMany = provider.restoreMany;
		if (typeof restoreMany !== 'function') return;
		const count = input.trashIds.length;
		let answer: unknown;
		try {
			answer = await restoreMany.call(provider, input.resource, [...input.trashIds]);
		} catch (err) {
			// Answered for someone who is gone: say nothing to the next one.
			if (!deps.isCurrent(input.scope)) return;
			const failure = restoreFailureOf(err);
			// The list may no longer be what is on screen (someone restored or
			// purged it; the request may have gone through): show what is there.
			if (failure.kind !== 'forbidden' && failure.kind !== 'error') deps.invalidate(input.resource);
			deps.toasts.push('error', deps.messages.failed(failure));
			return;
		}
		if (!deps.isCurrent(input.scope)) return;
		deps.invalidate(input.resource);
		if (!restoredAll(answer, count)) {
			deps.toasts.push('error', deps.messages.failed({ kind: 'unconfirmed' }));
			return;
		}
		deps.toasts.push('success', deps.messages.restored(input.kind, count));
	}

	return {
		offer(input: UndoOffer<Scope>): boolean {
			if (input.trashIds.length === 0) return false;
			if (!deps.isCurrent(input.scope)) return false;
			if (typeof deps.provider().restoreMany !== 'function') return false;
			if (!following) {
				following = true;
				deps.onSessionChange(dropStale);
			}

			const entry: Shown = { scope: input.scope, timer: undefined, pressed: false };
			const toastId = deps.toasts.push(
				'success',
				deps.messages.deleted(input.kind, input.trashIds.length),
				{
					// The store does not time it out: `expire` below does, so the toast
					// can wait for a pointer or a focus that is on it.
					durationMs: 0,
					action: {
						label: deps.messages.undo(),
						onAction: () => {
							// One request per offer, however often the button fires.
							if (entry.pressed) return;
							entry.pressed = true;
							clearTimeout(entry.timer);
							shown.delete(toastId);
							// Right before the request: not in another session's name.
							if (!deps.isCurrent(entry.scope)) return;
							void restore(input);
						}
					}
				}
			);
			shown.set(toastId, entry);

			const startedAt = Date.now();
			const expire = (): void => {
				if (!shown.has(toastId)) return;
				const waited = Date.now() - startedAt;
				if (waited < UNDO_TOAST_MAX_MS && deps.engaged(toastId)) {
					entry.timer = setTimeout(
						expire,
						Math.min(UNDO_TOAST_RECHECK_MS, UNDO_TOAST_MAX_MS - waited)
					);
					return;
				}
				close(toastId);
			};
			entry.timer = setTimeout(expire, UNDO_TOAST_MS);
			return true;
		}
	};
}
