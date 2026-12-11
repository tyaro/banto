/**
 * Issue #1195 段 B5c (ADR-0042): the monitor behind a joining app's band -
 * when it reads the session's link to the issuer (interval, visibility,
 * activity), that a failed read changes nothing, that an answer of an ended
 * generation (logout, another user, unmount) is never applied, and how the
 * time is kept.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	createIdentityLinkMonitor,
	DEFAULT_IDENTITY_LINK_INTERVAL_MS,
	type IdentityLinkPage
} from '../src/identityLinkMonitor.svelte';
import type { IdentityLinkReading } from '../src/provider';

const INTERVAL = DEFAULT_IDENTITY_LINK_INTERVAL_MS;

/** A `document` stand-in: visibility and the events the monitor listens to. */
function fakePage(): IdentityLinkPage & {
	visibilityState: string;
	fire(type: string): void;
	show(): void;
	hide(): void;
	count(): number;
} {
	const listeners = new Map<string, Set<() => void>>();
	const page = {
		visibilityState: 'visible',
		addEventListener(type: string, listener: () => void) {
			if (!listeners.has(type)) listeners.set(type, new Set());
			listeners.get(type)!.add(listener);
		},
		removeEventListener(type: string, listener: () => void) {
			listeners.get(type)?.delete(listener);
		},
		fire(type: string) {
			for (const l of [...(listeners.get(type) ?? [])]) l();
		},
		show() {
			page.visibilityState = 'visible';
			page.fire('visibilitychange');
		},
		hide() {
			page.visibilityState = 'hidden';
			page.fire('visibilitychange');
		},
		count() {
			let n = 0;
			for (const set of listeners.values()) n += set.size;
			return n;
		}
	};
	return page;
}

interface Call {
	signal: AbortSignal;
	resolve(reading: IdentityLinkReading): void;
	reject(error: unknown): void;
}

/** A reader whose every call is settled by the test. */
function fakeReader() {
	const calls: Call[] = [];
	const read = vi.fn(({ signal }: { signal: AbortSignal }) => {
		return new Promise<IdentityLinkReading>((resolve, reject) => {
			calls.push({ signal, resolve, reject });
		});
	});
	return { read, calls };
}

/** Let the settled promise's continuation run. */
const flush = () => vi.advanceTimersByTimeAsync(0);

const verified = (secs = 5): IdentityLinkReading => ({
	status: 'verified',
	verifiedSecondsAgo: secs
});
const unreachable = (secs: number): IdentityLinkReading => ({
	status: 'unreachable',
	verifiedSecondsAgo: secs
});

beforeEach(() => {
	vi.useFakeTimers();
	vi.setSystemTime(1_000_000_000);
});

afterEach(() => {
	vi.useRealTimers();
});

function setup(extra: { sessionChanged?: (listener: () => void) => () => void } = {}) {
	const page = fakePage();
	const reader = fakeReader();
	const monitor = createIdentityLinkMonitor({ read: reader.read, page, ...extra });
	return { page, monitor, ...reader };
}

describe('createIdentityLinkMonitor', () => {
	it('reads nothing before start, once on start, and shows the answer', async () => {
		const { monitor, read, calls } = setup();
		expect(read).not.toHaveBeenCalled();
		expect(monitor.status).toBeNull();

		monitor.start();
		monitor.start();
		expect(read).toHaveBeenCalledTimes(1);

		calls[0].resolve(unreachable(90));
		await flush();
		expect(monitor.status).toBe('unreachable');
		expect(monitor.verifiedAt).toBe(1_000_000_000 - 90_000);
		monitor.stop();
	});

	it('reads again one interval after the last answer, only if the user did something', async () => {
		const { monitor, read, calls, page } = setup();
		monitor.start();
		calls[0].resolve(verified());
		await flush();

		// Nobody touched the page: the interval alone sends nothing, however long.
		await vi.advanceTimersByTimeAsync(INTERVAL * 5);
		expect(read).toHaveBeenCalledTimes(1);

		// The first thing the user does runs the read that was due.
		page.fire('keydown');
		expect(read).toHaveBeenCalledTimes(2);
		calls[1].resolve(verified());
		await flush();

		// Activity inside the interval does not read early; it reads when due.
		page.fire('pointerdown');
		await vi.advanceTimersByTimeAsync(INTERVAL - 1);
		expect(read).toHaveBeenCalledTimes(2);
		await vi.advanceTimersByTimeAsync(1);
		expect(read).toHaveBeenCalledTimes(3);
		monitor.stop();
	});

	it('sends nothing while hidden, and reads when the tab is looked at again', async () => {
		const { monitor, read, calls, page } = setup();
		monitor.start();
		calls[0].resolve(verified());
		await flush();

		page.fire('keydown');
		page.hide();
		await vi.advanceTimersByTimeAsync(INTERVAL * 3);
		expect(read).toHaveBeenCalledTimes(1);

		page.show();
		expect(read).toHaveBeenCalledTimes(2);

		// Coming back before anything is due reads nothing.
		calls[1].resolve(verified());
		await flush();
		page.hide();
		page.show();
		expect(read).toHaveBeenCalledTimes(2);
		monitor.stop();
	});

	it('started hidden, it waits for the tab to be shown', () => {
		const { monitor, read, page } = setup();
		page.visibilityState = 'hidden';
		monitor.start();
		expect(read).not.toHaveBeenCalled();
		page.show();
		expect(read).toHaveBeenCalledTimes(1);
		monitor.stop();
	});

	it('never doubles a read; refresh during one reads once more after it', async () => {
		const { monitor, read, calls, page } = setup();
		monitor.start();
		page.fire('keydown');
		monitor.refresh();
		monitor.refresh();
		expect(read).toHaveBeenCalledTimes(1);

		calls[0].resolve(verified());
		await flush();
		expect(read).toHaveBeenCalledTimes(2);

		calls[1].resolve(unreachable(10));
		await flush();
		expect(read).toHaveBeenCalledTimes(2);
		expect(monitor.status).toBe('unreachable');

		// With nothing in flight, refresh reads at once, without activity.
		monitor.refresh();
		expect(read).toHaveBeenCalledTimes(3);
		monitor.stop();
	});

	it('a failed read keeps what is shown and the next one is due as usual', async () => {
		const { monitor, read, calls, page } = setup();
		monitor.start();
		calls[0].resolve(unreachable(30));
		await flush();
		const at = monitor.verifiedAt;

		page.fire('keydown');
		await vi.advanceTimersByTimeAsync(INTERVAL);
		calls[1].reject(new Error('unreachable server'));
		await flush();
		expect(monitor.status).toBe('unreachable');
		expect(monitor.verifiedAt).toBe(at);

		page.fire('keydown');
		await vi.advanceTimersByTimeAsync(INTERVAL);
		expect(read).toHaveBeenCalledTimes(3);
		monitor.stop();
	});

	it('follows unreachable -> unverified -> verified -> no link', async () => {
		const { monitor, calls } = setup();
		monitor.start();
		calls[0].resolve(unreachable(120));
		await flush();
		const at = monitor.verifiedAt;

		monitor.refresh();
		calls[1].resolve({ status: 'unverified' });
		await flush();
		// The refusal carries no time: the one already known stays.
		expect(monitor.status).toBe('unverified');
		expect(monitor.verifiedAt).toBe(at);

		monitor.refresh();
		calls[2].resolve(verified(2));
		await flush();
		expect(monitor.status).toBe('verified');
		expect(monitor.verifiedAt).toBe(Date.now() - 2_000);

		monitor.refresh();
		calls[3].resolve({ status: 'none' });
		await flush();
		expect(monitor.status).toBeNull();
		expect(monitor.verifiedAt).toBeNull();
		monitor.stop();
	});

	it('keeps the time while unreachable unless it really moved', async () => {
		const { monitor, calls } = setup();
		monitor.start();
		calls[0].resolve(unreachable(100));
		await flush();
		const at = monitor.verifiedAt;

		// 60 s later the server says 163 s ago: the same moment, 3 s of latency.
		await vi.advanceTimersByTimeAsync(60_000);
		monitor.refresh();
		calls[1].resolve(unreachable(163));
		await flush();
		expect(monitor.verifiedAt).toBe(at);

		// A really different moment replaces it.
		monitor.refresh();
		calls[2].resolve(unreachable(20));
		await flush();
		expect(monitor.verifiedAt).toBe(Date.now() - 20_000);
		monitor.stop();
	});

	it('reset drops the read in flight: the old session never shows on the new one', async () => {
		let changed: () => void = () => {};
		const unsubscribe = vi.fn();
		const { monitor, read, calls } = setup({
			sessionChanged: (listener) => {
				changed = listener;
				return unsubscribe;
			}
		});
		monitor.start();
		calls[0].resolve(unreachable(50));
		await flush();
		expect(monitor.status).toBe('unreachable');

		// A read for the old user is in flight when the user logs out / changes.
		monitor.refresh();
		expect(read).toHaveBeenCalledTimes(2);
		changed();
		expect(monitor.status).toBeNull();
		expect(monitor.verifiedAt).toBeNull();
		expect(calls[1].signal.aborted).toBe(true);
		// The new session is read at once.
		expect(read).toHaveBeenCalledTimes(3);

		// The old answer arrives late - before and after the new one: dropped.
		calls[1].resolve(unreachable(50));
		await flush();
		expect(monitor.status).toBeNull();
		calls[2].resolve(verified(1));
		await flush();
		expect(monitor.status).toBe('verified');
		calls[1].resolve({ status: 'unverified' });
		await flush();
		expect(monitor.status).toBe('verified');

		// The old read's settling scheduled nothing of its own: one timer, one read.
		expect(vi.getTimerCount()).toBe(1);
		monitor.stop();
		expect(unsubscribe).toHaveBeenCalledTimes(1);
	});

	it('stop removes timers and listeners, aborts, and applies nothing afterwards', async () => {
		const { monitor, read, calls, page } = setup();
		monitor.start();
		calls[0].resolve(unreachable(10));
		await flush();
		expect(page.count()).toBe(3);
		expect(vi.getTimerCount()).toBe(1);

		monitor.refresh();
		monitor.stop();
		expect(calls[1].signal.aborted).toBe(true);
		expect(page.count()).toBe(0);
		expect(vi.getTimerCount()).toBe(0);
		expect(monitor.status).toBeNull();

		calls[1].resolve(unreachable(10));
		await flush();
		page.fire('keydown');
		monitor.refresh();
		await vi.advanceTimersByTimeAsync(INTERVAL * 2);
		expect(monitor.status).toBeNull();
		expect(read).toHaveBeenCalledTimes(2);
		expect(vi.getTimerCount()).toBe(0);

		// It can be started again.
		monitor.start();
		expect(read).toHaveBeenCalledTimes(3);
		monitor.stop();
	});

	it('a reader that throws is a failed read', async () => {
		const page = fakePage();
		const read = vi.fn(() => {
			throw new Error('no provider');
		});
		const monitor = createIdentityLinkMonitor({ read, page });
		monitor.start();
		expect(monitor.status).toBeNull();
		expect(vi.getTimerCount()).toBe(1);
		monitor.stop();
	});
});
