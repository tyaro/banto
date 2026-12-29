/**
 * The `admin`-only list of logged-in sessions and the forced logouts
 * (Issue #1363): REST `/api/sessions` and `POST /api/users/{id}/end-sessions`,
 * Tauri `sessions_list` / `sessions_revoke` / `users_end_sessions`. Shared by
 * the settings card and the users screen, so it does not depend on
 * `usersAdmin.ts` (the display preset drops that file).
 *
 * Plain `vite dev`/`vite preview` has no session store: the list answers with
 * fixed sample rows, the writes are refused (conventions §10, as on the other
 * administration screens).
 */
import { getAuthProvider, getSessionController, ProviderError } from '@banto/admin-core';
import type { TauriAuthProvider } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';
import { httpRequest, invokeCommand } from './adminTransport';
import { demoModeMessage } from './clientText';
import { getBantoMode } from './setup';

export interface SessionEntry {
	id: string;
	username: string;
	displayName: string;
	role: string;
	/** `account`, or a grant kind (`device_…`, …). */
	kind: string;
	/** `YYYY-MM-DD HH:MM:SS`, UTC. */
	startedAt: string;
	lastActiveAt: string;
	remembered: boolean;
	ip: string | null;
	/** The session that asked for the list. */
	current: boolean;
}

export interface SessionList {
	sessions: SessionEntry[];
	publicViewers: number;
}

/** One account's id by user name: what the end-all route needs. */
export interface UserRef {
	id: number;
	username: string;
}

/** Fixed rows for the demo: stable screens and visual baselines. */
const DEMO_LIST: SessionList = {
	sessions: [
		{
			id: 'demo-1',
			username: 'sato',
			displayName: '佐藤 花子',
			role: 'admin',
			kind: 'account',
			startedAt: '2026-05-20 08:45:00',
			lastActiveAt: '2026-05-20 09:10:00',
			remembered: true,
			ip: '192.168.1.20',
			current: false
		},
		{
			id: 'demo-2',
			username: 'suzuki',
			displayName: '鈴木 一郎',
			role: 'editor',
			kind: 'account',
			startedAt: '2026-05-20 08:00:00',
			lastActiveAt: '2026-05-20 08:30:00',
			remembered: false,
			ip: null,
			current: false
		}
	],
	publicViewers: 0
};

function demoRefusal(): ProviderError {
	return new ProviderError({ kind: 'other', message: demoModeMessage() });
}

/** Only a login can be ended: a grant would come straight back (design S4). */
export function isRevocable(entry: SessionEntry): boolean {
	return entry.kind === 'account' && !entry.current;
}

export async function listSessions(): Promise<SessionList> {
	const mode = getBantoMode();
	if (mode === 'demo') return structuredClone(DEMO_LIST);
	if (mode === 'tauri') return invokeCommand<SessionList>('sessions_list');
	return httpRequest<SessionList>('/api/sessions', { method: 'GET' });
}

export async function revokeSession(id: string): Promise<void> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoRefusal();
	if (mode === 'tauri') return invokeCommand<void>('sessions_revoke', { id });
	return httpRequest<void>(`/api/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

/**
 * The accounts of this app, to find a row's account id. Rejects in an app
 * without the users routes (one that joined an issuer): it has no end-all.
 */
export async function listUserRefs(): Promise<UserRef[]> {
	const mode = getBantoMode();
	if (mode === 'demo') {
		return [
			{ id: 2, username: 'sato' },
			{ id: 3, username: 'suzuki' }
		];
	}
	if (mode === 'tauri') return invokeCommand<UserRef[]>('users_list');
	return httpRequest<UserRef[]>('/api/users', { method: 'GET' });
}

/**
 * End every session of the account `id`. With `self`, the current one is kept
 * by the server: the desktop answers the window slot's new `seq`, which the
 * auth provider takes as `changePassword` does. The session is then confirmed
 * again - kept, it stays; cut because the account was changed meanwhile, this
 * reaches `none` and the screen goes to the login page.
 */
export async function endUserSessions(id: number, self: boolean): Promise<void> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoRefusal();
	if (mode === 'tauri') {
		const auth = getAuthProvider() as TauriAuthProvider;
		await auth.runSessionCommand('users_end_sessions', { id });
	} else {
		await httpRequest(`/api/users/${id}/end-sessions`, { method: 'POST' });
	}
	if (self) await getSessionController().resolve({ cause: 'signal' });
}

/** The confirmation of the two operations; each says it is not a lock-out. */
export function revokeConfirmText(username: string): string {
	return [m['settings.sessionsRevokeConfirm']({ username }), m['settings.sessionsNotLockout']()].join(
		'\n'
	);
}

export function endAllConfirmText(username: string, self: boolean): string {
	const lines = [m['settings.sessionsEndAllConfirm']({ username })];
	if (self) lines.push(m['settings.sessionsEndAllSelf']());
	lines.push(m['settings.sessionsNotLockout']());
	return lines.join('\n');
}
