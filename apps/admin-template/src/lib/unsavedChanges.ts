/**
 * App-side wiring for `@banto/forms`'s unsaved-changes guard (spec §7,
 * issue #214). Pages call `guardUnsavedChanges({ isDirty, isSaving })`
 * during component init; this binds the parts the package cannot know:
 * SvelteKit's `beforeNavigate`, the Paraglide prompt text (conventions §13)
 * and which navigations are forced.
 *
 * Forced = the target is the login screen. Every path there means the
 * session is ending or already gone - logout (`Header.svelte` /
 * `commands.ts` log out and confirm `none` first, then `goto('/login')`),
 * `ownerChangePolicy: 'relogin'` (`#lib/banto/ownerChange.ts`), or the
 * `(app)` guard redirecting a session it confirmed `none` (Issue #260) after
 * a `refreshAll()`. Holding the user on a page whose
 * session is gone would only strand them, so those never prompt. (A
 * redirect that happens INSIDE a navigation never reaches `beforeNavigate`
 * at all - SvelteKit skips it while navigating.)
 *
 * **The question is the app's own dialog** (`confirmAction`), not
 * `window.confirm`. `beforeNavigate` must answer before it returns, so a move
 * that needs an answer is cancelled first; when the user agrees, the same move
 * is made again and let through ({@link askThenGo}). Reload / tab close stay
 * with the browser's prompt (nothing else is allowed there), and so does a
 * move that unloads the page (a link out of the app).
 *
 * The desktop window close is not a router navigation; `(app)/+layout.svelte`
 * covers it with `guardWindowClose` (`#lib/banto/windowCloseGuard.ts`).
 */
import { beforeNavigate, goto } from '$app/navigation';
import { resolve } from '$app/paths';
import {
	guardUnsavedChanges as guardWith,
	type LeaveNavigation,
	type UnsavedChangesGuard
} from '@banto/forms';
import { confirmAction } from '#lib/confirm.svelte.js';
import * as m from '#lib/paraglide/messages.js';

/** True for navigations that must never be held back (see module doc comment). */
export function isForcedNavigation(navigation: LeaveNavigation): boolean {
	const pathname = navigation.to?.url.pathname;
	const login = resolve('login');
	return pathname === login || pathname === `${login}/`;
}

export interface AppUnsavedChangesOptions {
	/** The draft differs from what was loaded or last saved. */
	isDirty: () => boolean;
	/** A save is in flight (leaving could drop it). */
	isSaving?: () => boolean;
}

/** What SvelteKit's navigation has besides the part `@banto/forms` reads. */
type AppNavigation = LeaveNavigation & { willUnload?: boolean; delta?: number };

/**
 * Where the user agreed to go, until the move made again arrives. ANY next
 * navigation uses it up, so an agreement never covers a later, different move.
 */
let agreedTo: string | null = null;
/** The navigation the guards are answering right now, and whether it is the agreed one. */
let asked: { navigation: AppNavigation; agreed: boolean } | null = null;

/** Called by every guard on the page with the same navigation object; only the first call counts. */
function noteNavigation(navigation: AppNavigation): void {
	if (asked?.navigation === navigation) return;
	const to = navigation.to?.url.href;
	asked = { navigation, agreed: to !== undefined && to === agreedTo };
	agreedTo = null;
}

/** The guard's synchronous `confirm`: `false` holds the move while the dialog asks. */
function holdAndAsk(message: string): boolean {
	if (!asked) return window.confirm(message);
	const { navigation, agreed } = asked;
	if (agreed) return true;
	if (navigation.willUnload || !navigation.to) return window.confirm(message);
	void askThenGo(navigation.to.url, navigation.type === 'popstate' ? navigation.delta : undefined);
	return false;
}

/**
 * Asks, then makes the held move again. Another navigation while the dialog is
 * open answers it "stay" (`ConfirmHost`) - e.g. a save that finishes and goes
 * back to the list by itself, or the session ending.
 */
async function askThenGo(to: URL, delta: number | undefined): Promise<void> {
	// ConfirmHost's own `beforeNavigate` callback may run after this one for the
	// same navigation, and would answer the question at once: ask after it.
	await Promise.resolve();
	const leave = await confirmAction({
		title: m['unsaved.leaveTitle'](),
		message: m['unsaved.confirmLeave'](),
		confirmLabel: m['unsaved.leaveDiscard'](),
		cancelLabel: m['unsaved.leaveKeep'](),
		danger: true
	});
	if (!leave) return;
	agreedTo = to.href;
	// Back / Forward: walk the history again, so its entries stay as they were.
	if (delta) history.go(delta);
	else await goto(to);
}

/** Register the page's guard. Call during component initialisation. */
export function guardUnsavedChanges(options: AppUnsavedChangesOptions): UnsavedChangesGuard {
	return guardWith({
		...options,
		beforeNavigate: (callback) =>
			beforeNavigate((navigation) => {
				noteNavigation(navigation);
				callback(navigation);
			}),
		confirm: holdAndAsk,
		message: () => m['unsaved.confirmLeave'](),
		isForced: isForcedNavigation
	});
}
