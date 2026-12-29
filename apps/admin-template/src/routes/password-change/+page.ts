import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { getSessionController, resolveSettled } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';
import { passwordChangeRequired } from '#lib/banto/passwordChange.js';
import { sessionCheckFailed } from '#lib/banto/sessionCheckFailed.js';
import { isBantoReady } from '#lib/banto/setup.js';
import { deferUntilStarted } from '#lib/banto/startupGate.js';

// The forced password change (Issue #1351), outside the (app) group: no shell,
// and nothing of the app is read while the account is marked. The guard is the
// reverse of `(app)/+layout.ts`'s - only a confirmed session that carries the
// mark stays. A session that cannot be verified is the same retryable error
// page as there.
export async function load() {
	deferUntilStarted(isBantoReady(), () => m['app.starting']());
	const result = await resolveSettled(getSessionController(), { cause: 'navigation' });
	if (result.outcome === 'unverified') sessionCheckFailed();
	const snapshot = result.snapshot;
	if (snapshot.status !== 'active') redirect(307, resolve(`login`));
	// The usual entrance: `/`, which `routes/+page.ts` sends on.
	if (!passwordChangeRequired(snapshot.identity)) redirect(307, resolve(`/`));
	// The revision: the change is sent only with the credential confirmed here.
	return { sessionGeneration: snapshot.generation, credentialRevision: result.ticket.revision };
}
