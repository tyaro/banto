/**
 * Trying an added language out before - or after - it is published
 * (Issue #1266, ADR-0044 "段階 4 で決めたこと（試し表示）"): an administrator
 * sees the whole app in that language, **on this tab only**.
 *
 * - **The choice** is one more value of the tab's choice of texts
 *   (`messageOverridesLoader.ts`): `?banto-messages=try:<code>`, kept in the
 *   tab's `sessionStorage` and taken out of the URL. Standard texts, a trial
 *   and "as usual" exclude each other; `?banto-messages=custom` ends it.
 * - **The texts** are read through the administrator's routes while the app
 *   starts ({@link loadTrial}, at most {@link MESSAGE_TRIAL_TIMEOUT_MS}), next
 *   to the ordinary public read. Which rows are used follows the server's
 *   delivery ({@link selectTrial}): the answer is for this build's
 *   fingerprint, and only rows the server would serve
 *   ({@link isServedStatus}) of that one language.
 * - **Nothing is stored**: the texts, the language and its fallback live in
 *   this page's memory (`setMessageOverrides`, `setTrialLanguage`). Not the
 *   stored copy, not `banto.locale` or its hint, not the account's
 *   `ui.locale`, not the record of an unsaved choice.
 * - **When it cannot be shown** ({@link startMessageTrial}): not signed in or
 *   not an administrator -> the trial is over, silently, and the page opens
 *   as usual (texts in preparation never reach anybody else). The language is
 *   gone, or the server's texts are for another build -> over, and the reason
 *   is told once. No connection / out of time -> the page opens as usual and
 *   offers to reload or to end; the choice stays.
 * - **It ends with the session** ({@link trialSessionEnded},
 *   {@link endMessageTrial}): a logout, an expired session or another user.
 *   The texts leave the memory at once, so what is rendered from then on
 *   (the login screen) has none of them; the caller then reloads the page.
 *
 * The band every screen shows meanwhile is `MessageTrialBand.svelte`.
 * Does not import the edit screen's modules: an app without that screen
 * (`scripts/scaffold.mjs`) keeps this file.
 */
import { getAuthProvider } from '@banto/admin-core';
import { invoke } from '@tauri-apps/api/core';
import { isAddedLanguageCode, setTrialLanguage } from './displayLanguage';
import { CSRF_HEADER } from './environment';
import {
	setMessageOverrides,
	type AddedLanguage,
	type MessageOverrideDelivery
} from './messageOverrides';

/** How long the start of the app waits for the texts of a trial (the ordinary read: about 2 s). */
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

/** What this page knows about the tab's trial (fixed while the app starts; `off` again once it ended). */
export type MessageTrialState =
	| { readonly status: 'off' }
	/** The page shows the language. */
	| { readonly status: 'on'; readonly code: string; readonly name: string }
	/** The texts could not be read: the page shows the usual ones, the tab still remembers the trial. */
	| { readonly status: 'failed'; readonly code: string }
	/** The trial was ended while the app started, and why. */
	| { readonly status: 'ended'; readonly code: string; readonly reason: 'gone' | 'mismatch' };

let state: MessageTrialState = { status: 'off' };
/** The texts the page shows without the trial (`null` = the standard ones): put back when it ends. */
let usual: MessageOverrideDelivery['overrides'] | null = null;
/** Makes the tab forget the trial (`messageOverridesLoader.ts` owns the tab's choice). */
let forgetChoice: () => void = () => {};
/** The user of the first confirmed session after the start: the one the trial belongs to. */
let trialOwner: string | null | undefined;

/** This page's trial ({@link MessageTrialState}). */
export function messageTrial(): MessageTrialState {
	return state;
}

export interface StartMessageTrialOptions extends Partial<LoadTrialOptions> {
	readonly code: string;
	readonly fingerprint: string;
	readonly mode: 'tauri' | 'server';
	/** The texts the page uses without the trial, once the ordinary read decided them. */
	readonly usual: Promise<MessageOverrideDelivery['overrides'] | null>;
	/** Makes the tab forget the trial. */
	readonly forget: () => void;
}

/**
 * The start-up step of a tab that tries `code` out: reads, waits for the
 * ordinary read (`usual`), and shows the language on top of its texts - or
 * ends the trial (see the module doc). Never rejects.
 */
export async function startMessageTrial(options: StartMessageTrialOptions): Promise<void> {
	const { code, mode } = options;
	forgetChoice = options.forget;
	trialOwner = undefined;
	const [result, usualTexts] = await Promise.all([
		loadTrial({
			code,
			fingerprint: options.fingerprint,
			timeoutMs: options.timeoutMs,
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
	]);
	usual = usualTexts;
	if (result.kind === 'failed') {
		state = { status: 'failed', code };
		return;
	}
	if (result.kind === 'shown') {
		try {
			// The texts first, so the language that is then resolved finds them.
			setMessageOverrides({ ...usual, [code]: result.texts });
			if (setTrialLanguage(result.language)) {
				state = { status: 'on', code, name: result.language.name.trim() || code };
				return;
			}
		} catch {
			// As if it could not be read at all.
		}
		setMessageOverrides(usual);
		setTrialLanguage(null);
		state = { status: 'failed', code };
		return;
	}
	options.forget();
	state =
		result.kind === 'denied' ? { status: 'off' } : { status: 'ended', code, reason: result.kind };
}

/**
 * Whether the session the trial belongs to is over, given the session
 * controller's snapshot: confirmed signed out, or another user than the first
 * one confirmed on this page. `unknown` (being confirmed) decides nothing.
 * Always `false` without a trial.
 */
export function trialSessionEnded(snapshot: {
	readonly status: 'unknown' | 'none' | 'active';
	readonly owner: string | null;
}): boolean {
	if (state.status !== 'on' && state.status !== 'failed') return false;
	if (snapshot.status === 'unknown') return false;
	if (snapshot.status === 'none') return true;
	if (trialOwner === undefined) trialOwner = snapshot.owner;
	return snapshot.owner !== trialOwner;
}

/**
 * Ends the trial on this page without loading anything: the tab forgets it and
 * the usual texts and language are back for everything rendered from now on.
 * What is already on screen keeps its texts, so the caller reloads the page -
 * `true` says that this is needed (the page was showing the language).
 */
export function endMessageTrial(): boolean {
	const shown = state.status === 'on';
	if (state.status === 'on' || state.status === 'failed') forgetChoice();
	if (shown) {
		setMessageOverrides(usual);
		setTrialLanguage(null);
	}
	state = { status: 'off' };
	return shown;
}
