import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { messageOverridesEditable } from '#lib/banto/messageOverridesLoader.js';
import { isAdmin } from '#lib/permissions.js';
import { sessionStore } from '#lib/session.svelte.js';

/**
 * `admin`-only page, guarded exactly like the edit screen it belongs to
 * (`../+page.ts`): anyone else, the demo and a build without the override
 * hook are sent to the dashboard.
 */
export async function load({ parent }) {
	await parent();
	if (!isAdmin(sessionStore.role) || !messageOverridesEditable()) {
		redirect(307, resolve(`dashboard`));
	}
}
