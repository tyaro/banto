/**
 * Read-only sample sessions for the plain-browser demo (Issue #1363,
 * conventions §10). Only `sessionsAdmin.ts` imports this, and only in `demo`
 * mode. Its own accounts: the display preset keeps this and drops
 * `demoUsers.ts`.
 */
import type { SessionList, UserRef } from '../sessionsAdmin';

export const DEMO_SESSION_USERS: UserRef[] = [
	{ id: 2, username: 'sato' },
	{ id: 3, username: 'suzuki' }
];

/** Fixed values: the screen and its visual baselines stay stable. */
export const DEMO_SESSIONS: SessionList = {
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
