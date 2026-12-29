/**
 * The password change forms (settings, and the forced change of Issue #1351):
 * the checks done before asking the server, and the mark that sends a session
 * to `routes/password-change`.
 */
import type { Identity } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';

/** Must the account change its password before anything else? A missing value means no. */
export function passwordChangeRequired(identity: Identity | null | undefined): boolean {
	return identity?.passwordChangeRequired === true;
}

/** Why the new password cannot be sent, or `null`. The server checks the rest. */
export function checkNewPassword(newPassword: string, confirmation: string): string | null {
	if (newPassword.length < 8) return m['auth.passwordTooShort']();
	if (newPassword !== confirmation) return m['auth.passwordMismatch']();
	return null;
}
