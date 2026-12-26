/** The display name of a role (#1346): one place for every screen that shows one. */
import * as m from '#lib/paraglide/messages.js';
import type { Role } from '#lib/permissions.js';

// Functions, not strings: the message is read when the label is shown.
const labels: Record<Role, () => string> = {
	admin: m['role.admin'],
	editor: m['role.editor'],
	viewer: m['role.viewer']
};

/** A role this app does not know (an audit record may hold any text) comes back as is. */
export function roleLabel(role: string): string {
	return Object.hasOwn(labels, role) ? labels[role as Role]() : role;
}
