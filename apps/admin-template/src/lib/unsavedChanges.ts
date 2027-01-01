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
import { onMount } from 'svelte';
import { beforeNavigate, goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { notify } from '@banto/admin-core';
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

/** A move the user agreed to, from the answer until the router starts it again. */
interface AgreedMove {
	to: string;
}
let agreedMove: AgreedMove | null = null;
/** The navigation the guards are answering right now, and whether it is the agreed one. */
let asked: { navigation: AppNavigation; agreed: boolean } | null = null;
/**
 * Counts what makes an earlier question out of date: every navigation the
 * guards see, and the last guard going away (the page is gone). A question or
 * an agreed move belongs to the count it started at.
 */
let generation = 0;
let mounted = 0;

/** The `isSaving` of every mounted guard. */
const savingChecks = new Set<() => boolean>();

/**
 * While a save or a post is in flight, "discard your changes" would promise too
 * much: what was sent may be stored whatever the user answers. So the question
 * says that instead. With nothing in flight it is the ordinary one.
 */
function isSending(): boolean {
	return [...savingChecks].some((saving) => saving());
}

function leaveMessage(): string {
	return isSending() ? m['unsaved.sendingLeave']() : m['unsaved.confirmLeave']();
}

/** The same choice for closing the desktop window (`(app)/+layout.svelte`). */
export function closeMessage(): string {
	return isSending() ? m['unsaved.sendingClose']() : m['unsaved.confirmClose']();
}

/** How long an agreed Back / Forward may take to arrive before it counts as not started. */
const HISTORY_WALK_MS = 2_000;

/** Called by every guard on the page with the same navigation object; only the first call counts. */
function noteNavigation(navigation: AppNavigation): void {
	if (asked?.navigation === navigation) return;
	generation += 1;
	const to = navigation.to?.url.href;
	asked = { navigation, agreed: to !== undefined && to === agreedMove?.to };
	// ANY navigation uses the agreement up, so it never covers a later, different move.
	agreedMove = null;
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
 * Asks, then makes the held move again - unless something newer happened
 * meanwhile. Another navigation while the dialog is open answers it "stay"
 * (`ConfirmHost`), e.g. a save that finishes and goes back to the list by
 * itself, or the session ending; before the dialog opens and after it is
 * answered there is nothing to answer, so `generation` is compared.
 */
async function askThenGo(to: URL, delta: number | undefined): Promise<void> {
	const own = generation;
	// ConfirmHost's own `beforeNavigate` callback may run after this one for the
	// same navigation, and would answer the question at once: ask after it.
	await Promise.resolve();
	if (generation !== own) return;
	const sending = isSending();
	const leave = await confirmAction({
		title: sending ? m['unsaved.sendingTitle']() : m['unsaved.leaveTitle'](),
		message: leaveMessage(),
		confirmLabel: sending ? m['unsaved.sendingLeaveConfirm']() : m['unsaved.leaveDiscard'](),
		cancelLabel: sending ? m['unsaved.sendingStay']() : m['unsaved.leaveKeep'](),
		danger: true
	});
	if (!leave || generation !== own) return;

	// Neither `goto` nor `history.go` starts the move at once. Until it starts,
	// `canAutoNavigate` is false: a save finishing now must not go to the list.
	const move: AgreedMove = { to: to.href };
	agreedMove = move;
	const release = () => {
		if (agreedMove === move) agreedMove = null;
	};
	try {
		if (delta) {
			// Back / Forward: walk the history again, so its entries stay as they were.
			history.go(delta);
			setTimeout(release, HISTORY_WALK_MS);
		} else {
			await goto(to);
			release();
		}
	} catch (error) {
		console.error('[unsaved] the agreed move failed', error);
		// Still on this page, with the input: say so, and ask again next time.
		if (agreedMove === move) notify('error', m['unsaved.leaveFailed']());
		release();
	}
}

/** Register the page's guard. Call during component initialisation. */
export function guardUnsavedChanges(options: AppUnsavedChangesOptions): UnsavedChangesGuard {
	onMount(() => {
		mounted += 1;
		// One function per guard: two guards may be given the same `isSaving`.
		const saving = () => options.isSaving?.() ?? false;
		savingChecks.add(saving);
		return () => {
			savingChecks.delete(saving);
			mounted -= 1;
			if (mounted > 0) return;
			generation += 1;
			agreedMove = null;
		};
	});
	const guard = guardWith({
		...options,
		beforeNavigate: (callback) =>
			beforeNavigate((navigation) => {
				noteNavigation(navigation);
				callback(navigation);
			}),
		confirm: holdAndAsk,
		message: leaveMessage,
		isForced: isForcedNavigation
	});
	return {
		get pending() {
			return guard.pending;
		},
		get disposed() {
			return guard.disposed;
		},
		get leaving() {
			return guard.leaving || agreedMove !== null;
		},
		get canAutoNavigate() {
			return guard.canAutoNavigate && agreedMove === null;
		}
	};
}
