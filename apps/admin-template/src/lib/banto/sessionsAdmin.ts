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
import { formatStoredDateTime } from './dateTime';
import { DEMO_SESSIONS } from './providers/demoSessions';
import { getBantoMode } from './setup';

export interface SessionEntry {
	id: string;
	username: string;
	/** The account to end every session of; `null` when it is not one of this app's. */
	accountId: number | null;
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

function demoRefusal(): ProviderError {
	return new ProviderError({ kind: 'other', message: demoModeMessage() });
}

/** Only a login can be ended: a grant would come straight back (design S4). */
export function isRevocable(entry: SessionEntry): boolean {
	return entry.kind === 'account' && !entry.current;
}

export async function listSessions(): Promise<SessionList> {
	const mode = getBantoMode();
	if (mode === 'demo') return structuredClone(DEMO_SESSIONS);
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

/**
 * The confirmation of ending one session: which one (the same user can have
 * several), and that it is not a lock-out.
 */
export function revokeConfirmText(entry: SessionEntry): string {
	return [
		m['settings.sessionsRevokeConfirm']({ username: entry.username }),
		m['settings.sessionsRevokeTarget']({
			at: formatStoredDateTime(entry.startedAt),
			ip: entry.ip ?? m['settings.sessionsUnknown']()
		}),
		m['settings.sessionsNotLockout']()
	].join('\n');
}

/** The confirmation of ending every session of an account: also what it does not reach. */
export function endAllConfirmText(username: string, self: boolean): string {
	const lines = [m['settings.sessionsEndAllConfirm']({ username })];
	if (self) lines.push(m['settings.sessionsEndAllSelf']());
	lines.push(m['settings.sessionsEndAllScope'](), m['settings.sessionsNotLockout']());
	return lines.join('\n');
}
