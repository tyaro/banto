/**
 * When the page is loaded again after a trial of an added language ended with
 * its session (`messageTrial.ts`): not while the session is being confirmed,
 * a logout is leaving for the login screen or a navigation is in flight - and
 * in any case after 10 s, once.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const app = vi.hoisted(() => ({ leaving: false, settled: true }));
vi.mock('./logout.svelte', () => ({ isLeavingForLogin: () => app.leaving }));
vi.mock('./navigationSettled.svelte', () => ({ isNavigationSettled: () => app.settled }));

const reload = vi.fn();

beforeEach(() => {
	vi.useFakeTimers();
	app.leaving = false;
	app.settled = true;
	reload.mockReset();
	vi.stubGlobal('location', { reload });
});
afterEach(() => {
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

describe('reloadWhenSettled', () => {
	it('at once when nothing is going on', async () => {
		const { reloadWhenSettled } = await import('./messageTrialReload');
		await reloadWhenSettled(() => false);
		expect(reload).toHaveBeenCalledTimes(1);
	});

	it('waits for the session to be confirmed, the logout to leave and the navigation to end', async () => {
		const { reloadWhenSettled, TRIAL_RELOAD_POLL_MS } = await import('./messageTrialReload');
		let confirming = true;
		app.leaving = true;
		app.settled = false;
		const done = reloadWhenSettled(() => confirming);
		for (const step of [() => (confirming = false), () => (app.leaving = false)]) {
			await vi.advanceTimersByTimeAsync(TRIAL_RELOAD_POLL_MS * 4);
			expect(reload).not.toHaveBeenCalled();
			step();
		}
		await vi.advanceTimersByTimeAsync(TRIAL_RELOAD_POLL_MS * 4);
		expect(reload).not.toHaveBeenCalled();
		app.settled = true;
		await vi.advanceTimersByTimeAsync(TRIAL_RELOAD_POLL_MS);
		await done;
		expect(reload).toHaveBeenCalledTimes(1);
	});

	it('does not wait for ever: after 10 s the page is loaded again anyway, once', async () => {
		const { reloadWhenSettled, TRIAL_RELOAD_MAX_MS } = await import('./messageTrialReload');
		expect(TRIAL_RELOAD_MAX_MS).toBe(10_000);
		const done = reloadWhenSettled(() => true);
		await vi.advanceTimersByTimeAsync(TRIAL_RELOAD_MAX_MS - 1);
		expect(reload).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(1);
		await done;
		await vi.advanceTimersByTimeAsync(TRIAL_RELOAD_MAX_MS);
		expect(reload).toHaveBeenCalledTimes(1);
	});
});
