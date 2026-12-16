import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { messageOverridesEditable } from '#lib/banto/messageOverridesLoader.js';
import { isAdmin } from '#lib/permissions.js';
import { sessionStore } from '#lib/session.svelte.js';

/**
 * `admin`-only page (ADR-0044 decision 6), guarded like
 * `routes/(app)/audit-log/+page.ts`: anyone else is sent to the dashboard
 * rather than shown a 403 screen. `await parent()` first, for the same reason
 * as there - `(app)/+layout.ts` confirms the session `sessionStore` is derived
 * from (Issue #260), and it runs only once the app has started.
 *
 * The same goes for a way of running that has nothing to edit: the demo (no
 * stored overrides, conventions §10) and a build without the override hook.
 * The navigation hides the entry there (`NavItem.available`); this covers a
 * URL opened by hand.
 */
export async function load({ parent }) {
	await parent();
	if (!isAdmin(sessionStore.role) || !messageOverridesEditable()) {
		redirect(307, resolve(`dashboard`));
	}
}
