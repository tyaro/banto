/**
 * Loading the page again after a trial of an added language ended with its
 * session (`messageTrial.ts`, ADR-0044 "試し表示"). The texts are already gone
 * from the memory and the screen is hidden (`messageTrial().status` is
 * `leaving`, the root layout's work); this only replaces what is still on
 * screen, and the wait does not show it again.
 *
 * It waits - at most {@link TRIAL_RELOAD_MAX_MS} - until
 * - the session is confirmed (`confirming()` is `false`): a reload recreates
 *   the session controller, and with it the record of a change of user that
 *   is confirmed meanwhile (`routes/+error.svelte`);
 * - the logout's own sequence is over (`logout.svelte.ts`);
 * - no navigation is in flight (`navigationSettled.svelte.ts`).
 *
 * Apart from `messageTrial.ts` because it reads SvelteKit's navigation state:
 * `messageOverridesLoader.ts` loads it only for a tab that tries a language
 * out, and hands it over.
 */
import { isLeavingForLogin } from './logout.svelte';
import { isNavigationSettled } from './navigationSettled.svelte';

export const TRIAL_RELOAD_POLL_MS = 50;
export const TRIAL_RELOAD_MAX_MS = 10_000;

export async function reloadWhenSettled(confirming: () => boolean): Promise<void> {
	for (
		let waited = 0;
		waited < TRIAL_RELOAD_MAX_MS && (confirming() || isLeavingForLogin() || !isNavigationSettled());
		waited += TRIAL_RELOAD_POLL_MS
	) {
		await new Promise((resolve) => setTimeout(resolve, TRIAL_RELOAD_POLL_MS));
	}
	location.reload();
}
