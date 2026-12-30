import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { isAdmin } from '#lib/permissions.js';
import { sessionStore } from '#lib/session.svelte.js';

/**
 * `admin`-only page (Issue #1361): the same guard as
 * `routes/(app)/audit-log/+page.ts` (see there for why `await parent()`).
 */
export async function load({ parent }) {
	await parent();
	if (!isAdmin(sessionStore.role)) {
		redirect(307, resolve(`dashboard`));
	}
}
