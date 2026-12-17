/**
 * Trying an added language out before - or after - it is published
 * (Issue #1266, ADR-0044 "段階 4 で決めたこと（試し表示）"): an administrator
 * sees the whole app in that language, **on this tab only**.
 *
 * - **The choice** is one more value of the tab's choice of texts
 *   (`messageOverridesLoader.ts`): `?banto-messages=try:<code>`, kept in the
 *   tab's `sessionStorage` and taken out of the URL. Standard texts, a trial
 *   and "as usual" exclude each other; `?banto-messages=custom` ends it.
 * - **The texts belong to the session that was allowed to read them**
 *   ({@link startMessageTrial}), while the app starts and within
 *   {@link MESSAGE_TRIAL_TIMEOUT_MS} for all of it:
 *   1. the session is confirmed (the session controller) BEFORE anything is
 *      read, and only a signed-in session the administrator's routes accept
 *      reads at all;
 *   2. the texts are read through those routes ({@link loadTrial}), next to
 *      the ordinary public read. Which rows are used follows the server's
 *      delivery ({@link selectTrial}): the answer is for this build's
 *      fingerprint, and only rows the server would serve
 *      ({@link isServedStatus}) of that one language;
 *   3. the server confirms the session once more, and the texts are shown
 *      only if it is the same session (generation and owner) and still
 *      allowed - checked and shown without an `await` in between. Otherwise
 *      they are dropped, never shown.
 * - **Nothing is stored**: the texts, the language and its fallback live in
 *   this page's memory (`setMessageOverrides`, `setTrialLanguage`). Not the
 *   stored copy, not `banto.locale` or its hint, not the account's
 *   `ui.locale`, not the record of an unsaved choice.
 * - **When it cannot be shown**: not signed in, not an administrator, or
 *   another session by the time the texts are there -> the trial is over,
 *   silently, and the page opens as usual (texts in preparation never reach
 *   anybody else). The language is gone, or the server's texts are for
 *   another build -> over, and the reason is told once. No connection, a
 *   session that cannot be confirmed, out of time -> the page opens as usual
 *   and offers to reload or to end; the choice stays.
 * - **It ends with that session**: this module follows the session controller
 *   itself (`subscribe`), whatever screen is shown. The trial goes on only
 *   while the session is confirmed, the same and still allowed. A logout, an
 *   expired session, another user, the same user without the administrator's
 *   role, or a session that is being confirmed again (`unknown`) end it at
 *   once: the texts leave the memory synchronously, so what is rendered from
 *   then on has none of them, the tab forgets the choice, and the page is
 *   loaded again - once, when the session is confirmed and the logout's
 *   sequence and any navigation are over (`messageTrialReload.ts`). What is
 *   still on screen has the texts until then, so the state is `leaving` from
 *   that very call and the root layout hides the screen (and shows a notice
 *   in the usual texts) until the page is loaded again. A trial
 *   that could not be read shows nothing; its choice is forgotten as soon as
 *   a confirmed session is not the one that may read it.
 *
 * The band every screen shows meanwhile is `MessageTrialBand.svelte`.
 * Does not import the edit screen's modules: an app without that screen
 * (`scripts/scaffold.mjs`) keeps this file.
 */
import {
	getAuthProvider,
	getSessionController,
	resolveSettled,
	type SessionController,
	type SessionSnapshot
} from '@banto/admin-core';
import { invoke } from '@tauri-apps/api/core';
import { isAddedLanguageCode, setTrialLanguage } from './displayLanguage';
import { CSRF_HEADER } from './environment';
import {
	setMessageOverrides,
	type AddedLanguage,
	type MessageOverrideDelivery
} from './messageOverrides';
import { isAdmin, parseRole } from '../permissions';

/** How long the start of the app waits for a trial - confirming the session twice and the read, together (the ordinary read: about 2 s). */
export const MESSAGE_TRIAL_TIMEOUT_MS = 5000;

const TRIAL_PREFIX = 'try:';

/** The tab's choice of texts that tries `code` out (`messageOverridesLoader.ts`). */
export function trialChoice(code: string): `try:${string}` {
	return `${TRIAL_PREFIX}${code}`;
}

/** The code a choice tries out; `null` when it is not a trial or the code is not shaped like an added language's. */
export function trialCodeOf(choice: string | null): string | null {
	if (choice === null || !choice.startsWith(TRIAL_PREFIX)) return null;
	const code = choice.slice(TRIAL_PREFIX.length);
	return isAddedLanguageCode(code) ? code : null;
}

/**
 * Whether a stored row in this state is part of what the screen is served.
 * Mirrors `MessageOverrideStatus::is_served`
 * (`crates/banto-admin-services/src/message_overrides.rs`) - the one place the
 * screen repeats that rule; change both together.
 */
export function isServedStatus(status: unknown): boolean {
	return status === 'active' || status === 'sourceChanged';
}

/** What a trial's read ended in. */
export type TrialResult =
	| {
			readonly kind: 'shown';
			readonly language: AddedLanguage;
			readonly texts: Record<string, string>;
	  }
	/** Not signed in, or not an administrator. */
	| { readonly kind: 'denied' }
	/** The language does not exist (any more), or the server has no added languages. */
	| { readonly kind: 'gone' }
	/** The server's texts are for other keys / placeholders than this build's. */
	| { readonly kind: 'mismatch' }
	/** No connection, an error, an answer that cannot be read, or out of time. */
	| { readonly kind: 'failed' };

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * Picks what a trial of `code` shows from the administrator's two lists
 * (`{ languages: [...] }` and `{ fingerprint, rows: [...] }`), by the rules of
 * the public delivery: nothing unless the rows are for this build's
 * `fingerprint`, and only the served rows of that language - never another
 * language's. Whether the language is published does not matter here.
 */
export function selectTrial(
	code: string,
	fingerprint: string,
	languages: unknown,
	list: unknown
): TrialResult {
	if (!isRecord(languages) || !Array.isArray(languages.languages)) return { kind: 'failed' };
	if (!isRecord(list) || typeof list.fingerprint !== 'string' || !Array.isArray(list.rows)) {
		return { kind: 'failed' };
	}
	const found: unknown = languages.languages.find(
		(language: unknown) => isRecord(language) && language.code === code
	);
	if (!isRecord(found)) return { kind: 'gone' };
	const { name, fallbackLocale } = found;
	if (typeof name !== 'string' || typeof fallbackLocale !== 'string') return { kind: 'failed' };
	if (list.fingerprint !== fingerprint) return { kind: 'mismatch' };
	const texts: Record<string, string> = {};
	for (const row of list.rows as unknown[]) {
		if (!isRecord(row) || row.locale !== code || !isServedStatus(row.status)) continue;
		if (typeof row.key !== 'string' || typeof row.text !== 'string') return { kind: 'failed' };
		texts[row.key] = row.text;
	}
	return { kind: 'shown', language: { code, name, fallbackLocale }, texts };
}

/**
 * Why a read was refused, from what it rejected with: an HTTP status
 * (`{ status }`, {@link readFromServer}) or the error body of a Tauri command
 * (`{ kind }`).
 */
function refusal(error: unknown): 'denied' | 'gone' | 'failed' {
	if (!isRecord(error)) return 'failed';
	const { status, kind } = error;
	if (status === 401 || status === 403 || kind === 'unauthorized' || kind === 'forbidden') {
		return 'denied';
	}
	// No such route / command answer: a server that has no added languages.
	if (status === 404 || kind === 'not_found') return 'gone';
	return 'failed';
}

export interface LoadTrialOptions {
	readonly code: string;
	/** This build's fingerprint. */
	readonly fingerprint: string;
	/** The administrator's list of languages. Rejects with `{ status }` or `{ kind }`. */
	readonly readLanguages: () => Promise<unknown>;
	/** The administrator's list of stored rows. Rejects the same way. */
	readonly readRows: () => Promise<unknown>;
	readonly timeoutMs?: number;
}

/** Reads what a trial of `code` shows. Never rejects, and answers within the limit. */
export async function loadTrial(options: LoadTrialOptions): Promise<TrialResult> {
	let timer: ReturnType<typeof setTimeout> | undefined;
	const limit = new Promise<'late'>((done) => {
		timer = setTimeout(() => done('late'), options.timeoutMs ?? MESSAGE_TRIAL_TIMEOUT_MS);
	});
	try {
		const reads = Promise.allSettled([
			(async () => options.readLanguages())(),
			(async () => options.readRows())()
		]);
		const answers = await Promise.race([reads, limit]);
		if (answers === 'late') return { kind: 'failed' };
		const refused = answers.flatMap((answer) =>
			answer.status === 'rejected' ? [refusal(answer.reason)] : []
		);
		// "Not allowed" first: then nothing else about the language is told.
		for (const kind of ['denied', 'gone', 'failed'] as const) {
			if (refused.includes(kind)) return { kind };
		}
		const [languages, list] = answers.map((answer) =>
			answer.status === 'fulfilled' ? answer.value : undefined
		);
		return selectTrial(options.code, options.fingerprint, languages, list);
	} catch {
		return { kind: 'failed' };
	} finally {
		clearTimeout(timer);
	}
}

/** One GET of an administrator's route, with the credential the app's providers use. */
async function readFromServer(path: string): Promise<unknown> {
	const headers: Record<string, string> = { ...CSRF_HEADER };
	const auth = getAuthProvider() as { getToken?: () => string | null };
	const token = auth.getToken?.() ?? null;
	if (token) headers.Authorization = `Bearer ${token}`;
	const response = await fetch(path, { headers, cache: 'no-store' });
	if (!response.ok)
		throw Object.assign(new Error(`${response.status}`), { status: response.status });
	return response.json();
}

/** What this page knows about the tab's trial ({@link onMessageTrialChange} tells when it changes). */
export type MessageTrialState =
	| { readonly status: 'off' }
	/** The page shows the language. */
	| { readonly status: 'on'; readonly code: string; readonly name: string }
	/** The texts could not be read: the page shows the usual ones, the tab still remembers the trial. */
	| { readonly status: 'failed'; readonly code: string }
	/** The trial was ended while the app started, and why. */
	| { readonly status: 'ended'; readonly code: string; readonly reason: 'gone' | 'mismatch' }
	/**
	 * The trial was showing the language and its session ended: the texts are
	 * already gone from the memory, but what is on screen still has them until
	 * the page is loaded again (`messageTrialReload.ts`). The root layout hides
	 * the screen for as long as this lasts. Only a reload leaves it.
	 */
	| { readonly status: 'leaving' };

/**
 * The confirmed session a trial belongs to: `SessionSnapshot`'s `generation`
 * and `owner`, and the login name for a session without an owner.
 */
interface TrialHolder {
	readonly generation: number;
	readonly owner: string | null;
	readonly id: string | null;
}

function holderOf(snapshot: SessionSnapshot): TrialHolder {
	return {
		generation: snapshot.generation,
		owner: snapshot.owner,
		id: snapshot.identity?.id ?? null
	};
}

let state: MessageTrialState = { status: 'off' };
/** The texts the page shows without the trial (`null` = the standard ones): put back when it ends. */
let usual: MessageOverrideDelivery['overrides'] | null = null;
/** Makes the tab forget the trial (`messageOverridesLoader.ts` owns the tab's choice). */
let forgetChoice: () => void = () => {};
/** Loads the page again once a trial that was shown is over ({@link StartMessageTrialOptions.reload}). */
let reloadPage: TrialReload = () => location.reload();
/**
 * The session that was allowed to read: confirmed BEFORE the read. `null`
 * while no session could be confirmed (a trial that could not be read).
 */
let holder: TrialHolder | null = null;
/** Ends the watch of the session ({@link watch}). */
let stopWatching: () => void = () => {};
const stateListeners = new Set<() => void>();

function setState(next: MessageTrialState): void {
	state = next;
	for (const listener of [...stateListeners]) {
		try {
			listener();
		} catch {
			// One broken listener must not stop the others.
		}
	}
}

/** This page's trial ({@link MessageTrialState}). */
export function messageTrial(): MessageTrialState {
	return state;
}

/** Calls `listener` after every change of {@link messageTrial} (the band). Returns the way to stop. */
export function onMessageTrialChange(listener: () => void): () => void {
	stateListeners.add(listener);
	return () => {
		stateListeners.delete(listener);
	};
}

/**
 * Whether the session of `snapshot` may read what a trial shows. Mirrors the
 * guards of the two reads - `RoleGuard { min: Role::Admin }`
 * (`banto-server`'s `routes/message_overrides.rs`) and
 * `require_role(.., Role::Admin, ..)` of the Tauri twins: a role floor, no
 * per-user permission. The desktop app's no-login session (`kind: 'local'`)
 * passes with the role that mode gives it, as it does there. The role is read
 * as `session.svelte.ts` reads it (`parseRole`: anything unknown is a viewer).
 * The server decides; this only keeps a session it would refuse from asking.
 */
function mayTry(snapshot: SessionSnapshot): boolean {
	return snapshot.status === 'active' && isAdmin(parseRole(snapshot.identity));
}

/** Whether `snapshot` is still the session `of`, and still allowed. */
function heldBy(of: TrialHolder, snapshot: SessionSnapshot): boolean {
	return mayTry(snapshot) && snapshot.generation === of.generation && snapshot.owner === of.owner;
}

/**
 * Whether `snapshot` is the user of `of`, and still allowed - for a trial
 * that could not be read, where only the tab's choice is kept: the same user
 * confirmed again after an `unknown` (a new generation) keeps it. Two
 * sessions without an owner are told apart by the login name, as the
 * controller does.
 */
function sameUser(of: TrialHolder, snapshot: SessionSnapshot): boolean {
	return (
		mayTry(snapshot) &&
		snapshot.owner === of.owner &&
		(of.owner !== null || (snapshot.identity?.id ?? null) === of.id)
	);
}

/**
 * Loads the page again after a trial that was shown ended. `confirming` says
 * whether the session is being confirmed right now: wait for that
 * (`messageTrialReload.ts`).
 */
export type TrialReload = (confirming: () => boolean) => void | Promise<void>;

export interface StartMessageTrialOptions extends Partial<LoadTrialOptions> {
	readonly code: string;
	readonly fingerprint: string;
	readonly mode: 'tauri' | 'server';
	/** The texts the page uses without the trial, once the ordinary read decided them. */
	readonly usual: Promise<MessageOverrideDelivery['overrides'] | null>;
	/** Makes the tab forget the trial. */
	readonly forget: () => void;
	/** Loads the page again once a trial that was shown is over. Default: at once. */
	readonly reload?: TrialReload;
	/** The session controller. Default: the app's. */
	readonly controller?: SessionController;
}

/**
 * The start-up step of a tab that tries `code` out (see the module doc):
 * confirms the session, reads, waits for the ordinary read (`usual`), confirms
 * the session again and shows the language on top of the usual texts - or
 * ends the trial. Everything together takes at most `timeoutMs`; an answer
 * that comes later changes nothing. Never rejects.
 */
export async function startMessageTrial(options: StartMessageTrialOptions): Promise<void> {
	const { code, mode } = options;
	const controller = options.controller ?? getSessionController();
	stopWatching();
	forgetChoice = options.forget;
	reloadPage = options.reload ?? (() => location.reload());
	holder = null;
	const timeoutMs = options.timeoutMs ?? MESSAGE_TRIAL_TIMEOUT_MS;
	const startedAt = Date.now();
	const left = () => Math.max(0, timeoutMs - (Date.now() - startedAt));
	let timer: ReturnType<typeof setTimeout> | undefined;
	const limit = new Promise<'late'>((done) => {
		timer = setTimeout(() => done('late'), timeoutMs);
	});
	const settle = (next: MessageTrialState): void => {
		if (next.status === 'off' || next.status === 'ended') options.forget();
		setState(next);
		if (next.status === 'on' || next.status === 'failed') watch(controller);
	};
	const failed: MessageTrialState = { status: 'failed', code };
	try {
		// 1. Who is asking, before anything is read.
		const first = await Promise.race([
			resolveSettled(controller, { deadlineMs: timeoutMs }),
			limit
		]);
		if (first === 'late' || first.outcome !== 'confirmed') return settle(failed);
		if (!mayTry(first.snapshot)) return settle({ status: 'off' });
		holder = holderOf(first.snapshot);

		const read = await Promise.race([
			Promise.all([
				loadTrial({
					code,
					fingerprint: options.fingerprint,
					timeoutMs: left(),
					readLanguages:
						options.readLanguages ??
						(mode === 'tauri'
							? () => invoke<unknown>('message_languages_list')
							: () => readFromServer('/api/message-overrides/languages')),
					readRows:
						options.readRows ??
						(mode === 'tauri'
							? () => invoke<unknown>('message_overrides_list')
							: () => readFromServer('/api/message-overrides/rows'))
				}),
				options.usual.catch(() => null)
			]),
			limit
		]);
		if (read === 'late') return settle(failed);
		const [result, usualTexts] = read;
		usual = usualTexts;
		if (result.kind === 'failed') return settle(failed);
		if (result.kind !== 'shown') {
			return settle(
				result.kind === 'denied'
					? { status: 'off' }
					: { status: 'ended', code, reason: result.kind }
			);
		}

		// 2. Still the same session, and still allowed? The server is asked again.
		const second = await Promise.race([resolveSettled(controller, { deadlineMs: left() }), limit]);
		// No `await` from here to the end: what is checked is what the texts are shown to.
		if (second === 'late' || second.outcome !== 'confirmed') return settle(failed);
		const now = controller.snapshot;
		if (now.status === 'unknown' || !controller.isCurrent(second.ticket)) return settle(failed);
		if (!heldBy(holder, now)) return settle({ status: 'off' });
		try {
			// The texts first, so the language that is then resolved finds them.
			const shown = { ...usual, [code]: result.texts };
			setMessageOverrides(shown);
			// The texts go along for `withUsualLanguage` (what leaves the page is read without them).
			if (setTrialLanguage(result.language, { usual, shown })) {
				return settle({ status: 'on', code, name: result.language.name.trim() || code });
			}
		} catch {
			// As if it could not be read at all.
		}
		setMessageOverrides(usual);
		setTrialLanguage(null);
		settle(failed);
	} catch {
		if (state.status !== 'on') settle(failed);
	} finally {
		clearTimeout(timer);
	}
}

/**
 * Follows the session from now on (`controller.subscribe`: synchronously with
 * every change, on any screen). A trial that could not be read is checked
 * against the session as it is right now too.
 */
function watch(controller: SessionController): void {
	stopWatching();
	const unsubscribe = controller.subscribe((snapshot) => sessionChanged(controller, snapshot));
	stopWatching = () => {
		stopWatching = () => {};
		unsubscribe();
	};
	if (state.status === 'failed') sessionChanged(controller, controller.snapshot);
}

function sessionChanged(controller: SessionController, snapshot: SessionSnapshot): void {
	if (state.status === 'on') {
		// Anything but "the same session, confirmed and allowed" ends it - a
		// session that is being confirmed (`unknown`) included.
		if (holder !== null && heldBy(holder, snapshot)) return;
		if (!finish({ status: 'leaving' })) return;
		const reload = reloadPage;
		try {
			Promise.resolve(reload(() => controller.snapshot.status === 'unknown')).catch(() => {});
		} catch {
			// The texts are gone from the memory either way.
		}
		return;
	}
	// Nothing of the language is on screen: only the tab's choice is at stake,
	// and a session that is being confirmed decides nothing about it.
	if (state.status !== 'failed' || snapshot.status === 'unknown') return;
	if (holder === null && mayTry(snapshot)) {
		// No session could be confirmed while the app started: the first one
		// that may read is the one the choice stays with.
		holder = holderOf(snapshot);
		return;
	}
	if (holder !== null && sameUser(holder, snapshot)) return;
	endMessageTrial();
}

/**
 * Ends the trial on this page without loading anything: the usual texts and
 * language are back for everything rendered from now on, the tab forgets the
 * trial and the session is no longer followed. What is already on screen
 * keeps its texts, so the page is then loaded again - `true` says that this
 * is needed (the page was showing the language). A page that is already
 * leaving stays so (`false`: its reload is already under way).
 */
export function endMessageTrial(): boolean {
	return finish({ status: 'off' });
}

/**
 * {@link endMessageTrial}, ending in `next`: `off`, or `leaving` for a trial
 * that was shown and whose session ended (the screen is hidden until the page
 * is loaded again). A trial that was not shown always ends in `off`.
 */
function finish(next: MessageTrialState): boolean {
	if (state.status === 'leaving') return false;
	const shown = state.status === 'on';
	const remembered = state.status === 'on' || state.status === 'failed';
	stopWatching();
	holder = null;
	if (shown) {
		setMessageOverrides(usual);
		setTrialLanguage(null);
	}
	if (remembered) forgetChoice();
	if (shown && next.status === 'leaving') setState(next);
	else if (state.status !== 'off') setState({ status: 'off' });
	return shown;
}
