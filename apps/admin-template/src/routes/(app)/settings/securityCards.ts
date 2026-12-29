/**
 * Which cards of the security category this session sees. The category itself
 * is shown when any of them is (`+layout.ts`), and `security/+page.ts` hands
 * the answer to the page, so it does not change while the session is being
 * confirmed again (Issue #1363: ending one's own other sessions).
 */
import { isAdmin, type Role } from '#lib/permissions.js';

export interface SecurityViewer {
	tauri: boolean;
	role: Role;
	authDisabled: boolean;
	publicViewer: boolean;
}

export interface SecurityCards {
	/** Login-not-required mode and its settings: the desktop app only. */
	authMode: boolean;
	/** The logged-in sessions (Issue #1363): administrators, desktop or LAN. */
	sessions: boolean;
}

export function securityCards(viewer: SecurityViewer): SecurityCards {
	return {
		// ESCAPE HATCH (spec M11, `auth_config_apply`'s Rust doc comment): while
		// login-not-required mode is on, any role may still reach it - otherwise a
		// synthetic session below `admin` could never turn auth back on.
		authMode: viewer.tauri && (isAdmin(viewer.role) || viewer.authDisabled),
		sessions: isAdmin(viewer.role) && !viewer.publicViewer
	};
}
