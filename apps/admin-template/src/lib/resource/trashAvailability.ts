/**
 * "Can a delete of this resource be undone?" - known BEFORE the delete
 * (Issue #1361, trash-design §6). The confirmation of a single delete is left
 * out only when it can; finding out after the delete would be too late (a
 * delete with neither a confirmation nor an "undo").
 *
 * The answer of the backend ("which resources' deletes go to the trash") is
 * read once per login and belongs to that login: it is dropped when the
 * session changes, and an answer that arrives for an earlier login is not
 * used. No endpoint (an older server), a failure, another shape, or an answer
 * that has not arrived yet all mean "no".
 *
 * Pure and UI-agnostic; `lib/banto/trashUndo.ts` wires it to the session and
 * the provider.
 */

export interface TrashAvailabilityDeps<Scope> {
	/** The resources whose deletes go to the trash. Any rejection means "none". */
	read: () => Promise<readonly string[]>;
	/** `currentSessionScope`. */
	capture: () => Scope;
	/** `isCurrentSessionScope`. */
	isCurrent: (scope: Scope) => boolean;
}

export interface TrashAvailability {
	/**
	 * Start the one read of the current login, unless it was started already.
	 * Call it when a screen that offers a delete opens - never before a login.
	 */
	prime(): void;
	/** Does the answer read for the CURRENT login name `resource`? Ask at the press. */
	uses(resource: string): boolean;
	/**
	 * A delete of `resource` succeeded but no trash id reached this screen (a
	 * proxy that treats the two answers differently; one that hides the header
	 * altogether is caught by the read). It cannot offer "undo", so `uses` says "no" for the rest of this login and the
	 * confirmation is back.
	 */
	distrust(resource: string): void;
}

export function createTrashAvailability<Scope>(
	deps: TrashAvailabilityDeps<Scope>
): TrashAvailability {
	// The login the read below was started for, and its answer (`null`: not
	// arrived, or failed).
	let scope: Scope | null = null;
	let primed = false;
	let resources: Set<string> | null = null;
	// Only the latest read may write.
	let latest = 0;

	return {
		prime(): void {
			if (primed && scope !== null && deps.isCurrent(scope)) return;
			const ticket = ++latest;
			primed = true;
			scope = deps.capture();
			resources = null;
			let reading: Promise<readonly string[]>;
			try {
				reading = deps.read();
			} catch {
				return;
			}
			reading.then(
				(answer) => {
					// An earlier login's answer, arriving after the next read started.
					if (ticket !== latest) return;
					resources = new Set(answer);
				},
				() => {
					// "No trash": the confirmation stays, as before.
				}
			);
		},
		uses(resource: string): boolean {
			return (
				primed &&
				resources !== null &&
				scope !== null &&
				deps.isCurrent(scope) &&
				resources.has(resource)
			);
		},
		distrust(resource: string): void {
			if (scope !== null && deps.isCurrent(scope)) resources?.delete(resource);
		}
	};
}

/**
 * Is the confirmation of a single delete left out (trash-design §6, §14.5)?
 * Only when ALL of these hold at the press - otherwise the dialog is shown,
 * as before:
 * - the backend's answer names the resource (`available`);
 * - the resource definition opts in (`trash: true`);
 * - the provider can restore (`restoreMany`; it is optional);
 * - the form has nothing unsaved. Undo brings back the record as it was
 *   saved: unsaved input and files not yet sent would be lost without a word;
 * - the button was pressed with a pointer. The "undo" toast is at the end of
 *   the document and goes after a while: from the keyboard (or a screen
 *   reader) it may be out of reach in time, so those presses are confirmed.
 */
export function deleteConfirmSkipped(input: {
	available: boolean;
	resourceOptIn: boolean | undefined;
	provider: { restoreMany?: unknown };
	unsaved: boolean;
	byPointer: boolean;
}): boolean {
	return deleteUndoable(input) && !input.unsaved && input.byPointer;
}

/**
 * Was the button pressed with a mouse, pen or finger? A `click` made by Enter,
 * Space or assistive technology has `detail` 0 (no pointer press to count).
 */
export function pressedByPointer(event: { detail: number }): boolean {
	return event.detail > 0;
}

/**
 * What the confirmation may say about getting the record back. `unknown` says
 * nothing: the definition opts in but the backend's answer is not there (not
 * arrived, failed, an older server), or the two disagree - neither promise
 * would be known to hold. `irreversible` is about this screen ("cannot be undone
 * from this screen"): for a definition without the trash, `available` is also
 * false when the answer was never read, and the server may keep the record.
 */
export type DeleteFate = 'restorable' | 'irreversible' | 'unknown';

export function deleteFate(input: Parameters<typeof deleteUndoable>[0]): DeleteFate {
	if (deleteUndoable(input)) return 'restorable';
	return input.resourceOptIn !== true && !input.available ? 'irreversible' : 'unknown';
}

/** The three conditions of `deleteConfirmSkipped` that are about the trash. */
export function deleteUndoable(input: {
	available: boolean;
	resourceOptIn: boolean | undefined;
	provider: { restoreMany?: unknown };
}): boolean {
	return (
		input.available &&
		input.resourceOptIn === true &&
		typeof input.provider.restoreMany === 'function'
	);
}
