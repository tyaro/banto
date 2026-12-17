/**
 * Client for the `admin`-only message-overrides API (Issue #1266, ADR-0044
 * decision 6): the stored rows with their state, saving, and resetting to the
 * standard texts. Same Tauri/REST split as `auditLogAdmin.ts`: the Tauri
 * webview calls `invoke()` (the `message_overrides_list` / `_save` / `_reset`
 * / `_reset_locale` commands, `apps/admin-template/src-tauri/src/lib.rs`), a
 * LAN browser calls `fetch()` against `/api/message-overrides*`
 * (`apps/admin-template/core/src/rest/`), with the same bearer token and CSRF
 * header as the generic providers.
 *
 * The languages an administrator added (ADR-0044 "段階 4") have four calls
 * of their own below (`message_languages_*`, `/api/message-overrides/languages`).
 *
 * The public read the app does while it starts (`GET /api/message-overrides`)
 * is `messageOverridesLoader.ts`, not this module.
 *
 * The demo has no stored overrides (conventions §10): every call rejects
 * there, and the edit screen is not reachable
 * (`messageOverridesEditable()`).
 */
import { invoke } from '@tauri-apps/api/core';
import { getAuthProvider, isProviderError, ProviderError, type ErrorBody } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';
import { demoModeMessage } from './clientText';
import { CSRF_HEADER, getBantoMode } from './setup';
import { BUILD_FINGERPRINT } from './messageOverrides';
import type { MessageOverrideEntry } from './messageOverridesCheck';
import type { MessageOverrideList } from './messageOverridesRows';

/** Mirrors `MessageOverridesSaved`. */
export interface MessageOverridesSaved {
	saved: number;
}

/** Mirrors `MessageOverridesRemoved`: how many rows a reset removed (0 = there was none). */
export interface MessageOverridesRemoved {
	removed: number;
}

const PATH = '/api/message-overrides';

const ERROR_KINDS = new Set([
	'not_found',
	'validation',
	'bad_request',
	'unauthorized',
	'forbidden',
	'conflict',
	'storage',
	'other'
]);

/** Same type guard as auditLogAdmin.ts / usersAdmin.ts (spec §10/§11.1). */
function isErrorBody(value: unknown): value is ErrorBody {
	if (typeof value !== 'object' || value === null) return false;
	const kind = (value as { kind?: unknown }).kind;
	return typeof kind === 'string' && ERROR_KINDS.has(kind);
}

function toProviderError(err: unknown): ProviderError {
	if (isProviderError(err)) return err;
	if (isErrorBody(err)) return new ProviderError(err);
	const message = err instanceof Error ? err.message : String(err);
	return new ProviderError({ kind: 'other', message });
}

async function invokeCommand<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
	try {
		return (await invoke(cmd, args)) as T;
	} catch (err) {
		throw toProviderError(err);
	}
}

/** Same token lookup as usersAdmin.ts - see that file's doc comment. */
function currentToken(): string | null {
	const auth = getAuthProvider() as { getToken?: () => string | null };
	return auth.getToken ? auth.getToken() : null;
}

async function httpRequest<T>(path: string, method: string, body?: unknown): Promise<T> {
	const hasBody = body !== undefined;
	const headers: Record<string, string> = { ...CSRF_HEADER };
	if (hasBody) headers['Content-Type'] = 'application/json';
	const token = currentToken();
	if (token) headers.Authorization = `Bearer ${token}`;

	let response: Response;
	try {
		response = await fetch(path, {
			method,
			headers,
			body: hasBody ? JSON.stringify(body) : undefined,
			// The list must be the stored state, never a cached answer.
			cache: 'no-store'
		});
	} catch {
		throw new ProviderError({ kind: 'other', message: m['messageOverrides.networkError']() });
	}

	if (!response.ok) {
		let errorBody: unknown;
		try {
			errorBody = await response.json();
		} catch {
			errorBody = null;
		}
		if (isErrorBody(errorBody)) throw new ProviderError(errorBody);
		throw new ProviderError({
			kind: 'other',
			message: `${response.status} ${response.statusText}`
		});
	}
	return (await response.json()) as T;
}

function mode(): 'tauri' | 'server' {
	const current = getBantoMode();
	if (current === 'demo') throw new ProviderError({ kind: 'other', message: demoModeMessage() });
	return current;
}

/** Every stored row with its state, and the fingerprint of the server's catalog. */
export async function listMessageOverrides(): Promise<MessageOverrideList> {
	if (mode() === 'tauri') return invokeCommand<MessageOverrideList>('message_overrides_list');
	return httpRequest<MessageOverrideList>(`${PATH}/rows`, 'GET');
}

/**
 * Saves the entries, all or none. A refused save is a `validation`
 * `ProviderError`: one field error per refused entry (`field` =
 * `<locale>/<key>`, `message` = the server's Japanese reason). It names this build's
 * fingerprint: a server of another version refuses the save as a `conflict`.
 *
 * `replaces` (one value per entry: the `revision` of the row that was shown, `null`
 * when there was none) makes the save a `conflict` too when one of those texts
 * has changed since.
 */
export async function saveMessageOverrides(
	entries: readonly MessageOverrideEntry[],
	replaces?: readonly (string | null)[]
): Promise<MessageOverridesSaved> {
	if (mode() === 'tauri') {
		return invokeCommand<MessageOverridesSaved>('message_overrides_save', {
			entries,
			fingerprint: BUILD_FINGERPRINT,
			replaces
		});
	}
	return httpRequest<MessageOverridesSaved>(PATH, 'PUT', {
		entries,
		fingerprint: BUILD_FINGERPRINT,
		replaces
	});
}

/** Resets one text to the standard one. Also works for a key the catalog no longer has. */
export async function resetMessageOverride(
	locale: string,
	key: string
): Promise<MessageOverridesRemoved> {
	if (mode() === 'tauri') {
		return invokeCommand<MessageOverridesRemoved>('message_overrides_reset', { locale, key });
	}
	return httpRequest<MessageOverridesRemoved>(
		`${PATH}/locales/${encodeURIComponent(locale)}/keys/${encodeURIComponent(key)}`,
		'DELETE'
	);
}

/** Resets every text of one locale. */
export async function resetMessageOverridesLocale(
	locale: string
): Promise<MessageOverridesRemoved> {
	if (mode() === 'tauri') {
		return invokeCommand<MessageOverridesRemoved>('message_overrides_reset_locale', { locale });
	}
	return httpRequest<MessageOverridesRemoved>(
		`${PATH}/locales/${encodeURIComponent(locale)}`,
		'DELETE'
	);
}

/** Mirrors `MessageLanguage`: one added language, as stored. */
export interface MessageLanguage {
	code: string;
	/** What the language picker shows: plain text. */
	name: string;
	/** The standard language shown for a text that has no translation. */
	fallbackLocale: string;
	/** Only a published language is served to the screens. */
	published: boolean;
	/** Changes with every write: an update or a removal names the one it saw. */
	revision: string;
	updatedBy: string;
	updatedAt: string;
}

/** Mirrors `MessageLanguageRow`: the language and how far it is translated. */
export interface MessageLanguageRow extends MessageLanguage {
	/** Texts of this language that are served. */
	translated: number;
	/** Keys that can be translated. */
	translatable: number;
	/** Every stored text of this language, also those no screen lists: all of them go with a removal. */
	stored: number;
	/**
	 * Recognises those stored texts: it changes when one is added, removed or
	 * reworded (a save of a text does not change `revision`). A removal names
	 * the one that was shown.
	 */
	textsRevision: string;
}

/** What an update sets: all three, with the `revision` that was shown. */
export interface MessageLanguageUpdate {
	revision: string;
	name: string;
	fallbackLocale: string;
	published: boolean;
}

const LANGUAGES_PATH = `${PATH}/languages`;

/**
 * The added languages, sorted by code. A server that does not use the
 * feature (or an older one) answers `not_found`.
 */
export async function listMessageLanguages(): Promise<MessageLanguageRow[]> {
	const { languages } =
		mode() === 'tauri'
			? await invokeCommand<{ languages: MessageLanguageRow[] }>('message_languages_list')
			: await httpRequest<{ languages: MessageLanguageRow[] }>(LANGUAGES_PATH, 'GET');
	return languages;
}

/**
 * Adds a language; it starts unpublished. A refused one is a `validation`
 * `ProviderError` with `field` = `code` / `name` / `fallbackLocale` and the
 * server's Japanese reason.
 */
export async function addMessageLanguage(
	code: string,
	name: string,
	fallbackLocale: string
): Promise<MessageLanguage> {
	const body = { code, name, fallbackLocale };
	if (mode() === 'tauri') return invokeCommand<MessageLanguage>('message_languages_add', body);
	return httpRequest<MessageLanguage>(LANGUAGES_PATH, 'POST', body);
}

/** Changes a language. A `revision` that is no longer the stored one is a `conflict`. */
export async function updateMessageLanguage(
	code: string,
	update: MessageLanguageUpdate
): Promise<MessageLanguage> {
	if (mode() === 'tauri') {
		return invokeCommand<MessageLanguage>('message_languages_update', { code, ...update });
	}
	return httpRequest<MessageLanguage>(
		`${LANGUAGES_PATH}/${encodeURIComponent(code)}`,
		'PUT',
		update
	);
}

/**
 * Removes a language with all its texts (`removed` = how many). `seen` is the
 * language as the list showed it when the removal was confirmed: when its
 * `revision` or its `textsRevision` is no longer the stored one, it is a
 * `conflict` and nothing is removed.
 */
export async function removeMessageLanguage(
	code: string,
	seen: Pick<MessageLanguageRow, 'revision' | 'textsRevision'>
): Promise<MessageOverridesRemoved> {
	const { revision, textsRevision } = seen;
	if (mode() === 'tauri') {
		return invokeCommand<MessageOverridesRemoved>('message_languages_remove', {
			code,
			revision,
			textsRevision
		});
	}
	const query = `revision=${encodeURIComponent(revision)}&textsRevision=${encodeURIComponent(textsRevision)}`;
	return httpRequest<MessageOverridesRemoved>(
		`${LANGUAGES_PATH}/${encodeURIComponent(code)}?${query}`,
		'DELETE'
	);
}
