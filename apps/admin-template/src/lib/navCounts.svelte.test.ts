/**
 * Issue #1366: when the store behind the navigation's counts asks (start,
 * notices, interval + visibility + activity), that reads never overlap and
 * a stuck one does not stop the rest, what an answer may change, and that
 * nothing of an ended session, an ended registration or a stopped store is
 * ever applied. Same fakes as admin-core's `identityLinkMonitor.test.ts`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { invalidate, ProviderError, type SessionScope } from '@banto/admin-core';
import type { AppPath } from '#lib/appPath.js';
import {
	createNavCountStore,
	DEFAULT_NAV_COUNT_INTERVAL_MS,
	DEFAULT_NAV_COUNT_TIMEOUT_MS,
	MAX_UNSETTLED_NAV_COUNT_READS,
	MIN_NAV_COUNT_INTERVAL_MS,
	NAV_COUNT_NOTICE_DELAY_MS,
	type NavCount,
	type NavCountEntry,
	type NavCountPage
} from './navCounts.svelte';

const INTERVAL = DEFAULT_NAV_COUNT_INTERVAL_MS;
const TIMEOUT = DEFAULT_NAV_COUNT_TIMEOUT_MS;
const NOTICE = NAV_COUNT_NOTICE_DELAY_MS;

const A = '/a' as AppPath;
const B = '/b' as AppPath;
const C = '/c' as AppPath;

/** A `document` stand-in: visibility and the events the store listens to. */
function fakePage(): NavCountPage & {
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

/** The session controller's part the store uses. */
function fakeSession() {
	let generation = 1;
	let established = true;
	const listeners = new Set<() => void>();
	return {
		scope: (): SessionScope => ({ generation, owner: `acct:${generation}` }),
		isCurrent: (scope: SessionScope) => scope.generation === generation,
		established: () => established,
		subscribe(listener: () => void) {
			listeners.add(listener);
			return () => listeners.delete(listener);
		},
		/** Logout (`false`) or another user (`true`). */
		change(next = true) {
			generation += 1;
			established = next;
			for (const l of [...listeners]) l();
		},
		/** A snapshot change that keeps the generation (a re-confirmation). */
		touch() {
			for (const l of [...listeners]) l();
		},
		/** The generation moved but the listener was not told yet. */
		changeSilently() {
			generation += 1;
		},
		listeners: () => listeners.size
	};
}

interface Call {
	resolve(count: unknown): void;
	reject(error: unknown): void;
}

/** A `read` whose every call is settled by the test. */
function fakeReader() {
	const calls: Call[] = [];
	const read = vi.fn(
		() =>
			new Promise<number>((resolve, reject) => {
				calls.push({ resolve: resolve as (count: unknown) => void, reject });
			})
	);
	return { read, calls };
}

function entry(
	path: AppPath,
	extra: Partial<NavCount> = {}
): NavCountEntry & {
	read: ReturnType<typeof fakeReader>['read'];
	calls: Call[];
} {
	const reader = fakeReader();
	return {
		path,
		count: { read: reader.read, label: (count) => `${count}`, ...extra },
		...reader
	};
}

/** Let the settled promise's continuation run. */
const flush = () => vi.advanceTimersByTimeAsync(0);

/** Unique per test: the invalidate bus is module-wide. */
let seq = 0;
const resourceName = () => `nav-count-test-${++seq}`;

function setup(extra: { timeoutMs?: number; dev?: boolean } = {}) {
	const page = fakePage();
	const session = fakeSession();
	const store = createNavCountStore({ page, session, dev: false, ...extra });
	return { page, session, store };
}

beforeEach(() => {
	vi.useFakeTimers();
	vi.setSystemTime(1_000_000_000);
});

afterEach(() => {
	vi.useRealTimers();
	vi.restoreAllMocks();
});

describe('createNavCountStore', () => {
	describe('start', () => {
		it('reads nothing before start, then every entry once, one after another', async () => {
			const { store } = setup();
			const a = entry(A);
			const b = entry(B);
			const c = entry(C);
			expect(store.count(A)).toBe(0);
			expect(a.read).not.toHaveBeenCalled();

			store.start([a, b, c]);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(b.read).not.toHaveBeenCalled();

			a.calls[0].resolve(3);
			await flush();
			expect(store.count(A)).toBe(3);
			expect(b.read).toHaveBeenCalledTimes(1);
			expect(c.read).not.toHaveBeenCalled();

			b.calls[0].resolve(0);
			await flush();
			expect(store.count(B)).toBe(0);
			expect(c.read).toHaveBeenCalledTimes(1);

			c.calls[0].resolve(120);
			await flush();
			expect(store.count(C)).toBe(120);
			expect(a.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it('started while hidden: reads when the tab is shown', async () => {
			const { store, page } = setup();
			const a = entry(A);
			page.visibilityState = 'hidden';
			store.start([a]);
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			expect(a.read).not.toHaveBeenCalled();
			page.show();
			expect(a.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it('a second start with the same entries starts nothing twice', async () => {
			const { store, page, session } = setup();
			const a = entry(A, { resources: [resourceName()] });
			store.start([a]);
			const listeners = page.count();
			store.start([a]);
			store.start([a]);
			expect(page.count()).toBe(listeners);
			expect(session.listeners()).toBe(1);
			expect(a.read).toHaveBeenCalledTimes(1);
			a.calls[0].resolve(1);
			await flush();
			expect(a.read).toHaveBeenCalledTimes(1);
			// One interval timer, not three.
			expect(vi.getTimerCount()).toBe(1);
			store.stop();
			expect(vi.getTimerCount()).toBe(0);
			expect(page.count()).toBe(0);
			expect(session.listeners()).toBe(0);
		});
	});

	describe('the interval', () => {
		it('sends nothing without activity, then reads at the next activity', async () => {
			const { store, page } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();

			await vi.advanceTimersByTimeAsync(INTERVAL * 3);
			expect(a.read).toHaveBeenCalledTimes(1);

			page.fire('keydown');
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('activity before the interval ends: reads when it ends, not before', async () => {
			const { store, page } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();

			page.fire('pointerdown');
			await vi.advanceTimersByTimeAsync(INTERVAL - 1);
			expect(a.read).toHaveBeenCalledTimes(1);
			await vi.advanceTimersByTimeAsync(1);
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('activity counts once per entry: the next interval needs new activity', async () => {
			const { store, page } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();
			page.fire('keydown');
			await vi.advanceTimersByTimeAsync(INTERVAL);
			a.calls[1].resolve(2);
			await flush();
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('hidden: sends nothing even after activity; one read when shown', async () => {
			const { store, page } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();

			page.fire('keydown');
			page.hide();
			await vi.advanceTimersByTimeAsync(INTERVAL * 4);
			expect(a.read).toHaveBeenCalledTimes(1);

			page.show();
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(1);
			await flush();
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('default 5 min; shorter than 1 min is raised to 1 min; an invalid value is the default', async () => {
			const { store, page } = setup();
			const usual = entry(A);
			const short = entry(B, { intervalMs: 5_000 });
			const broken = entry(C, { intervalMs: Number.NaN });
			const negative = entry('/d' as AppPath, { intervalMs: -1 });
			const long = entry('/e' as AppPath, { intervalMs: INTERVAL * 2 });
			const all = [usual, short, broken, negative, long];
			store.start(all);
			for (const e of all) {
				e.calls[0].resolve(1);
				await flush();
			}
			const reads = () => all.map((e) => e.read.mock.calls.length);

			page.fire('keydown');
			await vi.advanceTimersByTimeAsync(MIN_NAV_COUNT_INTERVAL_MS - 1);
			expect(reads()).toEqual([1, 1, 1, 1, 1]);
			await vi.advanceTimersByTimeAsync(1);
			expect(reads()).toEqual([1, 2, 1, 1, 1]);
			short.calls[1].resolve(1);
			await flush();

			await vi.advanceTimersByTimeAsync(INTERVAL - MIN_NAV_COUNT_INTERVAL_MS - 1);
			expect(reads()).toEqual([1, 2, 1, 1, 1]);
			await vi.advanceTimersByTimeAsync(1);
			expect(usual.read).toHaveBeenCalledTimes(2);
			usual.calls[1].resolve(1);
			await flush();
			broken.calls[1].resolve(1);
			await flush();
			negative.calls[1].resolve(1);
			await flush();
			expect(reads()).toEqual([2, 2, 2, 2, 1]);
			store.stop();
		});

		it('a clock that jumps back neither stalls nor bursts reads', async () => {
			const { store, page } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();

			vi.setSystemTime(1_000_000_000 - 24 * 3_600_000);
			page.fire('keydown');
			expect(a.read).toHaveBeenCalledTimes(1);
			await vi.advanceTimersByTimeAsync(INTERVAL);
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(2);
			await flush();

			vi.setSystemTime(1_000_000_000 + 24 * 3_600_000);
			page.fire('keydown');
			expect(a.read).toHaveBeenCalledTimes(2);
			await vi.advanceTimersByTimeAsync(INTERVAL);
			expect(a.read).toHaveBeenCalledTimes(3);
			store.stop();
		});
	});

	describe('notices', () => {
		it('collects 1 s of changes into one read of that entry only, without activity', async () => {
			const { store } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			const b = entry(B, { resources: [resourceName()] });
			const c = entry(C);
			store.start([a, b, c]);
			for (const e of [a, b, c]) {
				e.calls[0].resolve(1);
				await flush();
			}

			invalidate(resource);
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE - 1);
			invalidate(resource);
			expect(a.read).toHaveBeenCalledTimes(1);
			await vi.advanceTimersByTimeAsync(1);
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(5);
			await flush();
			expect(store.count(A)).toBe(5);
			await vi.advanceTimersByTimeAsync(NOTICE * 3);
			expect(a.read).toHaveBeenCalledTimes(2);
			expect(b.read).toHaveBeenCalledTimes(1);
			expect(c.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it("a reconnect's resync reads too", async () => {
			const { store } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();
			invalidate(resource, 'resync');
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('hidden: only remembered; one read when shown', async () => {
			const { store, page } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();

			page.hide();
			for (let i = 0; i < 5; i += 1) {
				invalidate(resource);
				await vi.advanceTimersByTimeAsync(NOTICE * 2);
			}
			expect(a.read).toHaveBeenCalledTimes(1);

			page.show();
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(2);
			await flush();
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('a notice also restarts the interval from that read', async () => {
			const { store, page } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();

			await vi.advanceTimersByTimeAsync(INTERVAL - NOTICE);
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(1);
			await flush();
			page.fire('keydown');
			await vi.advanceTimersByTimeAsync(INTERVAL - 1);
			expect(a.read).toHaveBeenCalledTimes(2);
			await vi.advanceTimersByTimeAsync(1);
			expect(a.read).toHaveBeenCalledTimes(3);
			store.stop();
		});
	});

	describe('one at a time', () => {
		it('a trigger for the entry being read gives one more read after it', async () => {
			const { store, page } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);

			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			page.fire('keydown');
			expect(a.read).toHaveBeenCalledTimes(1);

			a.calls[0].resolve(1);
			await flush();
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(2);
			await flush();
			expect(a.read).toHaveBeenCalledTimes(2);
			expect(store.count(A)).toBe(2);
			store.stop();
		});

		it('never two reads in flight across entries', async () => {
			const { store } = setup();
			const ra = resourceName();
			const rb = resourceName();
			const a = entry(A, { resources: [ra] });
			const b = entry(B, { resources: [rb] });
			store.start([a, b]);
			a.calls[0].resolve(1);
			await flush();
			b.calls[0].resolve(1);
			await flush();

			invalidate(rb);
			invalidate(ra);
			await vi.advanceTimersByTimeAsync(NOTICE);
			// In the order they asked.
			expect(b.read).toHaveBeenCalledTimes(2);
			expect(a.read).toHaveBeenCalledTimes(1);
			b.calls[1].resolve(1);
			await flush();
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('an entry that waits for activity does not hold up a notice of another', async () => {
			const { store } = setup();
			const resource = resourceName();
			const a = entry(A);
			const b = entry(B, { resources: [resource], intervalMs: INTERVAL * 4 });
			store.start([a, b]);
			a.calls[0].resolve(1);
			await flush();
			b.calls[0].resolve(1);
			await flush();

			await vi.advanceTimersByTimeAsync(INTERVAL);
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(b.read).toHaveBeenCalledTimes(2);
			store.stop();
		});
	});

	describe('the deadline', () => {
		it('a read that never settles is given up: the next entry goes on, the late answer is dropped', async () => {
			const { store } = setup();
			const a = entry(A);
			const b = entry(B);
			store.start([a, b]);

			await vi.advanceTimersByTimeAsync(TIMEOUT - 1);
			expect(b.read).not.toHaveBeenCalled();
			await vi.advanceTimersByTimeAsync(1);
			expect(b.read).toHaveBeenCalledTimes(1);

			a.calls[0].resolve(9);
			await flush();
			expect(store.count(A)).toBe(0);
			// The late answer must not end B's read either.
			b.calls[0].resolve(4);
			await flush();
			expect(store.count(B)).toBe(4);
			store.stop();
		});

		it('keeps the count shown, and reads the entry once at its next trigger', async () => {
			const { store, page } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(7);
			await flush();

			// The second read hangs; triggers keep arriving meanwhile.
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(2);
			for (let i = 0; i < 4; i += 1) {
				invalidate(resource);
				page.fire('keydown');
				await vi.advanceTimersByTimeAsync(NOTICE * 2);
			}
			expect(a.read).toHaveBeenCalledTimes(2);

			await vi.advanceTimersByTimeAsync(TIMEOUT);
			// Given up, but still running somewhere: the notices do not send another.
			expect(a.read).toHaveBeenCalledTimes(2);
			expect(store.count(A)).toBe(7);
			a.calls[1].resolve(99);
			await flush();
			// Dropped; and what piled up meanwhile is ONE read.
			expect(store.count(A)).toBe(7);
			expect(a.read).toHaveBeenCalledTimes(3);
			a.calls[2].resolve(8);
			await flush();
			expect(store.count(A)).toBe(8);
			expect(a.read).toHaveBeenCalledTimes(3);
			store.stop();
		});

		it('a read that never returns: notices do not stack requests; the interval adds one; settled, notices read again', async () => {
			const { store, page } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			// B only shows that A's stuck read holds nobody else up.
			const b = entry(B, { intervalMs: INTERVAL * 100 });
			store.start([a, b]);
			await vi.advanceTimersByTimeAsync(TIMEOUT);
			b.calls[0].resolve(1);
			await flush();
			expect(store.count(B)).toBe(1);
			expect(a.read).toHaveBeenCalledTimes(1);

			// Less than one interval of changes and activity: nothing more is sent.
			for (let i = 0; i < 20; i += 1) {
				invalidate(resource, i % 2 ? 'resync' : 'change');
				page.fire('keydown');
				await vi.advanceTimersByTimeAsync(NOTICE * 2);
			}
			expect(a.read).toHaveBeenCalledTimes(1);

			// The interval (with activity) still gets through, so it never stops for good... (40 s of it passed above.)
			await vi.advanceTimersByTimeAsync(INTERVAL - NOTICE * 40);
			expect(a.read).toHaveBeenCalledTimes(2);
			// ...one per interval, whatever the notices do. This one hangs too.
			await vi.advanceTimersByTimeAsync(TIMEOUT);
			for (let i = 0; i < 20; i += 1) {
				invalidate(resource);
				page.fire('keydown');
				await vi.advanceTimersByTimeAsync(NOTICE * 2);
			}
			expect(a.read).toHaveBeenCalledTimes(2);
			await vi.advanceTimersByTimeAsync(INTERVAL - NOTICE * 40);
			expect(a.read).toHaveBeenCalledTimes(3);
			a.calls[2].resolve(6);
			await flush();
			expect(store.count(A)).toBe(6);

			// Two are still stuck: a notice waits.
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(3);
			a.calls[0].reject(new Error('late'));
			await flush();
			expect(a.read).toHaveBeenCalledTimes(3);
			// The last one settles: the waiting notice is read, once, and none is applied late.
			a.calls[1].resolve(77);
			await flush();
			expect(store.count(A)).toBe(6);
			expect(a.read).toHaveBeenCalledTimes(4);
			a.calls[3].resolve(2);
			await flush();
			expect(store.count(A)).toBe(2);

			// Back to normal: a notice reads after 1 s.
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(5);
			store.stop();
		});

		it('never more than the limit of one path are left unsettled; one settling lets it read again', async () => {
			const { store, page } = setup();
			const a = entry(A);
			let n = 0;
			const b = entry(B, { read: async () => ++n });
			store.start([a, b]);
			await vi.advanceTimersByTimeAsync(TIMEOUT);
			for (let i = 0; i < 10; i++) {
				page.fire('keydown');
				await vi.advanceTimersByTimeAsync(INTERVAL + TIMEOUT);
			}
			expect(a.read).toHaveBeenCalledTimes(MAX_UNSETTLED_NAV_COUNT_READS);
			// The others are not held up.
			expect(store.count(B)).toBeGreaterThan(5);

			page.fire('keydown');
			a.calls[0].resolve(9);
			await flush();
			expect(store.count(A)).toBe(0);
			expect(a.read).toHaveBeenCalledTimes(MAX_UNSETTLED_NAV_COUNT_READS + 1);
			a.calls.at(-1)!.resolve(4);
			await flush();
			expect(store.count(A)).toBe(4);
			store.stop();
		});

		it('reads dropped by a session change, an ended registration or stop count toward the limit', async () => {
			const { store, session } = setup();
			const a = entry(A);
			store.start([a]);
			session.change();
			store.start([a]);
			expect(a.read).toHaveBeenCalledTimes(2);
			store.start([]);
			store.start([a]);
			expect(a.read).toHaveBeenCalledTimes(3);
			store.stop();
			store.start([a]);
			session.change();
			store.start([a]);
			expect(a.read).toHaveBeenCalledTimes(MAX_UNSETTLED_NAV_COUNT_READS);

			a.calls[1].resolve(7);
			await flush();
			expect(store.count(A)).toBe(0);
			expect(a.read).toHaveBeenCalledTimes(4);
			a.calls[3].resolve(6);
			await flush();
			expect(store.count(A)).toBe(6);
			store.stop();
		});

		it('a new session reads an entry whose earlier read is still stuck', async () => {
			const { store, session } = setup();
			const a = entry(A);
			store.start([a]);
			await vi.advanceTimersByTimeAsync(TIMEOUT);
			session.change();
			store.start([a]);
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[0].resolve(9);
			a.calls[1].resolve(3);
			await flush();
			expect(store.count(A)).toBe(3);
			store.stop();
		});

		it('with no trigger meanwhile, the next read is the interval after the deadline (activity needed)', async () => {
			const { store, page } = setup({ timeoutMs: 2_000 });
			const a = entry(A);
			store.start([a]);
			await vi.advanceTimersByTimeAsync(2_000);
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			expect(a.read).toHaveBeenCalledTimes(1);
			page.fire('keydown');
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});
	});

	describe('answers', () => {
		it('zero removes the count', async () => {
			const { store } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(2);
			await flush();
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			a.calls[1].resolve(0);
			await flush();
			expect(store.count(A)).toBe(0);
			store.stop();
		});

		it.each([
			['negative', -1],
			['a fraction', 1.5],
			['NaN', Number.NaN],
			['Infinity', Number.POSITIVE_INFINITY],
			['not a safe integer', Number.MAX_SAFE_INTEGER + 1],
			['a string', '4'],
			['nothing', undefined]
		])('%s is a failed read: the count shown stays', async (_name, answer) => {
			const { store } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(2);
			await flush();
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			a.calls[1].resolve(answer);
			await flush();
			expect(store.count(A)).toBe(2);
			store.stop();
		});

		it.each(['forbidden', 'unauthorized'] as const)('%s removes that count only', async (kind) => {
			const { store } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			const b = entry(B);
			store.start([a, b]);
			a.calls[0].resolve(2);
			await flush();
			b.calls[0].resolve(3);
			await flush();
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			a.calls[1].reject(new ProviderError({ kind }));
			await flush();
			expect(store.count(A)).toBe(0);
			expect(store.count(B)).toBe(3);
			store.stop();
		});

		it('any other failure keeps the count, and the next read is one interval later', async () => {
			const { store, page } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(2);
			await flush();
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			a.calls[1].reject(
				new ProviderError({ kind: 'other', message: 'down' }, { networkFailure: 'network' })
			);
			await flush();
			expect(store.count(A)).toBe(2);

			page.fire('keydown');
			await vi.advanceTimersByTimeAsync(INTERVAL - 1);
			expect(a.read).toHaveBeenCalledTimes(2);
			await vi.advanceTimersByTimeAsync(1);
			expect(a.read).toHaveBeenCalledTimes(3);
			a.calls[2].reject(new ProviderError({ kind: 'storage', message: 'x' }));
			await flush();
			expect(store.count(A)).toBe(2);
			store.stop();
		});

		it('a read that throws synchronously is a failed read and the next entry goes on', async () => {
			const { store } = setup();
			const a = entry(A, {
				read: () => {
					throw new Error('boom');
				}
			});
			const b = entry(B);
			store.start([a, b]);
			expect(b.read).toHaveBeenCalledTimes(1);
			b.calls[0].resolve(1);
			await flush();
			expect(store.count(A)).toBe(0);
			expect(store.count(B)).toBe(1);
			store.stop();
		});

		it('dev build: only the first failure is written to the console', async () => {
			const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
			const { store } = setup({ dev: true });
			const a = entry(A);
			const b = entry(B);
			store.start([a, b]);
			a.calls[0].reject(new Error('first'));
			await flush();
			b.calls[0].resolve(-3);
			await flush();
			expect(warn).toHaveBeenCalledTimes(1);
			expect(String(warn.mock.calls[0][0])).toContain('/a');
			store.stop();
		});

		it('production build: nothing is written, and a refusal is not a failure to report', async () => {
			const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
			const quiet = setup({ dev: false });
			const a = entry(A);
			quiet.store.start([a]);
			a.calls[0].reject(new Error('x'));
			await flush();
			quiet.store.stop();

			const loud = setup({ dev: true });
			const b = entry(B);
			loud.store.start([b]);
			b.calls[0].reject(new ProviderError({ kind: 'forbidden' }));
			await flush();
			loud.store.stop();
			expect(warn).not.toHaveBeenCalled();
		});
	});

	describe('sessions', () => {
		it('a new generation removes every count, drops the late answer and reads again with the new list', async () => {
			const { store, session } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			const b = entry(B);
			store.start([a, b]);
			a.calls[0].resolve(2);
			await flush();
			b.calls[0].resolve(3);
			await flush();
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(2);

			session.change();
			expect(store.count(A)).toBe(0);
			expect(store.count(B)).toBe(0);
			expect(a.read).toHaveBeenCalledTimes(2);
			store.start([a, b]);
			// The new session's reads start with its list; the old read is not waited for.
			expect(a.read).toHaveBeenCalledTimes(3);

			a.calls[1].resolve(50);
			await flush();
			expect(store.count(A)).toBe(0);
			expect(b.read).toHaveBeenCalledTimes(1);

			a.calls[2].resolve(4);
			await flush();
			expect(store.count(A)).toBe(4);
			expect(b.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('logged out: removes every count and asks nothing until a session is back', async () => {
			const { store, session, page } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(2);
			await flush();

			session.change(false);
			expect(store.count(A)).toBe(0);
			page.fire('keydown');
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			expect(a.read).toHaveBeenCalledTimes(1);

			session.change(true);
			store.start([a]);
			expect(a.read).toHaveBeenCalledTimes(2);
			store.stop();
		});

		it('logged out: a change, a resync, a new entry and a shown tab send nothing; login reads each once', async () => {
			const { store, session, page } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			const b = entry(B);
			store.start([a]);
			a.calls[0].resolve(2);
			await flush();

			session.change(false);
			invalidate(resource);
			await vi.advanceTimersByTimeAsync(NOTICE);
			invalidate(resource, 'resync');
			await vi.advanceTimersByTimeAsync(NOTICE);
			store.start([a, b]);
			page.hide();
			page.show();
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(b.read).not.toHaveBeenCalled();
			expect(store.count(A)).toBe(0);

			session.change(true);
			store.start([a, b]);
			a.calls[1].resolve(5);
			await flush();
			b.calls[0].resolve(1);
			await flush();
			expect(store.count(A)).toBe(5);
			expect(a.read).toHaveBeenCalledTimes(2);
			expect(b.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it('started before a session is established: nothing is sent until it is', async () => {
			const { store, session } = setup();
			session.change(false);
			const a = entry(A);
			store.start([a]);
			await vi.advanceTimersByTimeAsync(INTERVAL);
			expect(a.read).not.toHaveBeenCalled();
			session.change(true);
			store.start([a]);
			expect(a.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it("the previous session's list is never read for the new session, whatever asks", async () => {
			const { store, session, page } = setup();
			const resource = resourceName();
			const adminOnly = entry(A, { resources: [resource] });
			const everyone = entry(B);
			store.start([adminOnly, everyone]);
			adminOnly.calls[0].resolve(2);
			await flush();
			everyone.calls[0].resolve(3);
			await flush();

			// admin -> viewer: the controller tells the store before the shell has the new list.
			session.change();
			invalidate(resource);
			page.fire('keydown');
			page.hide();
			page.show();
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			page.fire('keydown');
			expect(adminOnly.read).toHaveBeenCalledTimes(1);
			expect(everyone.read).toHaveBeenCalledTimes(1);

			store.start([everyone]);
			expect(everyone.read).toHaveBeenCalledTimes(2);
			everyone.calls[1].resolve(4);
			await flush();
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(store.count(B)).toBe(4);
			expect(store.count(A)).toBe(0);
			expect(adminOnly.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it('a list handed over before the listener was told is the new session’s', async () => {
			const { store, session } = setup();
			const a = entry(A);
			const b = entry(B);
			store.start([a, b]);
			session.changeSilently();
			store.start([b]);
			expect(b.read).toHaveBeenCalledTimes(1);
			session.touch();
			b.calls[0].resolve(1);
			await flush();
			expect(store.count(B)).toBe(1);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(b.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it('a snapshot change that keeps the generation changes nothing', async () => {
			const { store, session } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(2);
			await flush();
			session.touch();
			expect(store.count(A)).toBe(2);
			expect(a.read).toHaveBeenCalledTimes(1);
			store.stop();
		});

		it('checks the generation itself before applying and before sending', async () => {
			const { store, session, page } = setup();
			const a = entry(A);
			const b = entry(B);
			store.start([a, b]);
			// Not told yet: the answer of the old session is still not applied.
			session.changeSilently();
			a.calls[0].resolve(2);
			await flush();
			expect(store.count(A)).toBe(0);
			expect(b.read).not.toHaveBeenCalled();
			// ...and both entries are read for the new one, once it hands over its list.
			store.start([a, b]);
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(1);
			await flush();
			b.calls[0].resolve(1);
			await flush();
			expect(store.count(A)).toBe(1);

			// Before sending: a due read finds the generation moved.
			await vi.advanceTimersByTimeAsync(INTERVAL);
			session.changeSilently();
			page.fire('keydown');
			expect(store.count(A)).toBe(0);
			expect(store.count(B)).toBe(0);
			store.stop();
		});
	});

	describe('registrations', () => {
		it('a path that is gone loses its count; a new one is read; one that stays is not read again', async () => {
			const { store } = setup();
			const a = entry(A);
			const b = entry(B);
			store.start([a, b]);
			a.calls[0].resolve(2);
			await flush();
			b.calls[0].resolve(3);
			await flush();

			const c = entry(C);
			// The same path with a rebuilt definition is the same registration.
			const a2 = entry(A);
			store.start([a2, c]);
			expect(store.count(A)).toBe(2);
			expect(store.count(B)).toBe(0);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(a2.read).not.toHaveBeenCalled();
			expect(c.read).toHaveBeenCalledTimes(1);
			c.calls[0].resolve(6);
			await flush();
			expect(store.count(C)).toBe(6);
			store.stop();
		});

		it('same session: gone while being read, the late answer returns, the path comes back', async () => {
			const { store, session } = setup();
			const a = entry(A);
			const b = entry(B);
			store.start([a, b]);
			expect(a.read).toHaveBeenCalledTimes(1);

			// The role changed; the session's generation did not.
			store.start([b]);
			// The next entry goes on without waiting for the dropped read.
			expect(b.read).toHaveBeenCalledTimes(1);

			a.calls[0].resolve(41);
			await flush();
			expect(store.count(A)).toBe(0);

			const again = entry(A);
			store.start([again, b]);
			expect(session.listeners()).toBe(1);
			b.calls[0].resolve(1);
			await flush();
			// A new registration is read afresh.
			expect(again.read).toHaveBeenCalledTimes(1);
			expect(store.count(A)).toBe(0);
			again.calls[0].resolve(5);
			await flush();
			expect(store.count(A)).toBe(5);
			store.stop();
		});

		it('the late answer of an earlier registration never lands on the one that came back', async () => {
			const { store } = setup();
			const a = entry(A);
			store.start([a]);
			store.start([]);
			const again = entry(A);
			store.start([again]);
			expect(again.read).toHaveBeenCalledTimes(1);

			// The earlier registration's answer arrives while the new one is in flight.
			a.calls[0].resolve(41);
			await flush();
			expect(store.count(A)).toBe(0);
			again.calls[0].resolve(5);
			await flush();
			expect(store.count(A)).toBe(5);
			// One interval timer: the dropped answer armed nothing.
			expect(vi.getTimerCount()).toBe(1);
			store.stop();
		});

		it('gone while waiting: the waiting read, its interval and its notices are cancelled', async () => {
			const { store, page } = setup();
			const resource = resourceName();
			const a = entry(A);
			const b = entry(B, { resources: [resource] });
			store.start([a, b]);
			// B waits behind A.
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();
			expect(b.read).not.toHaveBeenCalled();

			invalidate(resource);
			page.fire('keydown');
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			expect(b.read).not.toHaveBeenCalled();
			store.stop();
		});

		it('a notice collected for a registration that ended reads nothing', async () => {
			const { store } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();
			invalidate(resource);
			store.start([]);
			await vi.advanceTimersByTimeAsync(NOTICE * 2);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(vi.getTimerCount()).toBe(0);
			store.stop();
		});

		it('changed resources of a path that stays are followed', async () => {
			const { store } = setup();
			const before = resourceName();
			const after = resourceName();
			const a = entry(A, { resources: [before] });
			store.start([a]);
			a.calls[0].resolve(1);
			await flush();
			const a2 = entry(A, { resources: [after] });
			store.start([a2]);

			invalidate(before);
			await vi.advanceTimersByTimeAsync(NOTICE);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(a2.read).not.toHaveBeenCalled();
			invalidate(after);
			await vi.advanceTimersByTimeAsync(NOTICE);
			// The replaced definition is the one called.
			expect(a2.read).toHaveBeenCalledTimes(1);
			store.stop();
		});
	});

	describe('stop', () => {
		it('removes every timer, subscription, listener and count; nothing is applied after it', async () => {
			const { store, page, session } = setup();
			const resource = resourceName();
			const a = entry(A, { resources: [resource] });
			const b = entry(B, { resources: [resource] });
			store.start([a, b]);
			a.calls[0].resolve(2);
			await flush();
			invalidate(resource);
			expect(b.read).toHaveBeenCalledTimes(1);

			store.stop();
			expect(store.count(A)).toBe(0);
			expect(vi.getTimerCount()).toBe(0);
			expect(page.count()).toBe(0);
			expect(session.listeners()).toBe(0);

			b.calls[0].resolve(8);
			await flush();
			invalidate(resource);
			page.fire('keydown');
			session.change();
			await vi.advanceTimersByTimeAsync(INTERVAL * 2);
			expect(store.count(B)).toBe(0);
			expect(a.read).toHaveBeenCalledTimes(1);
			expect(b.read).toHaveBeenCalledTimes(1);
			expect(vi.getTimerCount()).toBe(0);
			store.stop();
		});

		it('start after stop begins again', async () => {
			const { store, page } = setup();
			const a = entry(A);
			store.start([a]);
			a.calls[0].resolve(2);
			await flush();
			store.stop();
			store.start([a]);
			expect(store.count(A)).toBe(0);
			expect(a.read).toHaveBeenCalledTimes(2);
			a.calls[1].resolve(3);
			await flush();
			expect(store.count(A)).toBe(3);
			expect(page.count()).toBe(3);
			store.stop();
		});
	});

	it('without a page: counts as visible, and the interval alone sends nothing', async () => {
		const session = fakeSession();
		const store = createNavCountStore({ page: null, session, dev: false });
		const a = entry(A);
		store.start([a]);
		expect(a.read).toHaveBeenCalledTimes(1);
		a.calls[0].resolve(1);
		await flush();
		await vi.advanceTimersByTimeAsync(INTERVAL * 3);
		expect(a.read).toHaveBeenCalledTimes(1);
		store.stop();
	});
});
