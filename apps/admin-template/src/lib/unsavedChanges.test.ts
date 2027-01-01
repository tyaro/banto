/**
 * The gaps around the leave dialog, where no question is open for `ConfirmHost`
 * to answer: before it opens, and from "leave" until the router starts the move
 * again. The router, the dialog and `onMount` are fakes the test steps through;
 * the guard is the real `@banto/forms` one. The flow in a browser is
 * e2e/visual/unsaved-leave.spec.ts.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LeaveNavigation } from '@banto/forms';

const fake = vi.hoisted(() => ({
	callbacks: [] as ((navigation: unknown) => void)[],
	unmounts: [] as (() => void)[],
	questions: [] as ((leave: boolean) => void)[],
	gotos: [] as { to: string; fail: () => void }[],
	titles: [] as { title: string; message: string; confirmLabel: string }[],
	notify: vi.fn()
}));

vi.mock('svelte', async (original) => ({
	...(await original<typeof import('svelte')>()),
	onMount: (run: () => () => void) => void fake.unmounts.push(run())
}));
vi.mock('$app/navigation', () => ({
	beforeNavigate: (callback: (navigation: unknown) => void) => void fake.callbacks.push(callback),
	goto: (to: URL) =>
		new Promise<void>((_, reject) =>
			fake.gotos.push({ to: to.pathname, fail: () => reject(new Error('not started')) })
		)
}));
vi.mock('@banto/admin-core', () => ({ notify: fake.notify }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => `/${path}` }));
vi.mock('#lib/confirm.svelte.js', () => ({
	confirmAction: (options: (typeof fake.titles)[number]) => {
		fake.titles.push(options);
		return new Promise<boolean>((resolve) => fake.questions.push(resolve));
	}
}));

import { closeMessage, guardUnsavedChanges } from './unsavedChanges';
import * as m from '#lib/paraglide/messages.js';

const url = (path: string) => new URL(path, 'http://app.test');
const settle = () => new Promise<void>((resolve) => setImmediate(resolve));
const walk = vi.fn();

/** One navigation through every guard; returns whether it was held. */
function navigate(to: string, extra: { type?: string; delta?: number } = {}): boolean {
	let held = false;
	const navigation = {
		type: 'link',
		from: { url: url('/items/1') },
		to: { url: url(to) },
		complete: new Promise<void>(() => {}),
		cancel: () => (held = true),
		...extra
	} as LeaveNavigation;
	fake.callbacks.forEach((callback) => callback(navigation));
	return held;
}

function mountGuard() {
	const form = { dirty: true };
	const guard = guardUnsavedChanges({ isDirty: () => form.dirty });
	return { form, guard };
}

function unmountAll(): void {
	fake.unmounts.splice(0).forEach((unmount) => unmount());
	fake.callbacks.length = 0;
}

beforeEach(() => vi.stubGlobal('history', { go: walk }));
afterEach(() => {
	unmountAll();
	fake.questions.length = 0;
	fake.titles.length = 0;
	fake.gotos.length = 0;
	walk.mockReset();
	fake.notify.mockReset();
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

describe('leaving with unsaved input', () => {
	it('asks once for several guards, then makes the agreed move once', async () => {
		const { guard } = mountGuard();
		mountGuard();
		expect(navigate('/settings')).toBe(true);
		await settle();
		expect(fake.questions).toHaveLength(1);
		fake.questions[0](true);
		await settle();
		expect(fake.gotos.map((move) => move.to)).toEqual(['/settings']);
		expect(navigate('/settings')).toBe(false);
		expect(guard.canAutoNavigate).toBe(false);
		// Used up: the same target asks again.
		expect(navigate('/settings')).toBe(true);
	});

	it('does not offer to discard what is being sent, whichever guard is sending', async () => {
		mountGuard();
		const sending = { now: true };
		guardUnsavedChanges({ isDirty: () => false, isSaving: () => sending.now });
		expect(closeMessage()).toBe(m['unsaved.sendingClose']());
		navigate('/settings');
		await settle();
		expect(fake.titles[0]).toMatchObject({
			title: m['unsaved.sendingTitle'](),
			message: m['unsaved.sendingLeave'](),
			confirmLabel: m['unsaved.sendingLeaveConfirm']()
		});

		// Answered: only the unsent input is left, and that can be discarded.
		sending.now = false;
		expect(closeMessage()).toBe(m['unsaved.confirmClose']());
		navigate('/settings');
		await settle();
		expect(fake.titles[1]).toMatchObject({
			title: m['unsaved.leaveTitle'](),
			message: m['unsaved.confirmLeave'](),
			confirmLabel: m['unsaved.leaveDiscard']()
		});

		// A guard that is gone no longer counts.
		sending.now = true;
		unmountAll();
		expect(closeMessage()).toBe(m['unsaved.confirmClose']());
	});

	it('does not ask about a move that a newer one replaced before the dialog opened', async () => {
		mountGuard();
		expect(navigate('/settings')).toBe(true);
		expect(navigate('/login')).toBe(false);
		await settle();
		expect(fake.questions).toHaveLength(0);
		expect(fake.gotos).toHaveLength(0);
	});

	it.each(['/login', '/items'])(
		'does not make the agreed move when a newer one (%s) started right after the answer',
		async (newer) => {
			const { form } = mountGuard();
			navigate('/settings');
			await settle();
			fake.questions[0](true);
			form.dirty = false;
			expect(navigate(newer)).toBe(false);
			await settle();
			expect(fake.gotos).toHaveLength(0);
		}
	);

	it('does not make the agreed move after the page has gone', async () => {
		mountGuard();
		navigate('/settings');
		await settle();
		unmountAll();
		fake.questions[0](true);
		await settle();
		expect(fake.gotos).toHaveLength(0);
	});

	it.each([
		['a link', {}],
		['Back', { type: 'popstate', delta: -1 }]
	])(
		'%s: a save that finishes before the agreed move starts does not go elsewhere',
		async (_, by) => {
			const { form, guard } = mountGuard();
			navigate('/settings', by);
			await settle();
			expect(guard.canAutoNavigate).toBe(true);
			fake.questions[0](true);
			await settle();
			// The save's answer: the form is clean, the move has not started yet.
			form.dirty = false;
			expect(guard.canAutoNavigate).toBe(false);
			expect(guard.leaving).toBe(true);
			expect(navigate('/settings', by)).toBe(false);
			expect(guard.canAutoNavigate).toBe(false);
		}
	);

	it.each([
		['goto', {}],
		['history.go', { type: 'popstate', delta: -1 }]
	])('says so and forgets the agreement when `%s` fails', async (_, by) => {
		const unhandled = vi.fn();
		process.on('unhandledRejection', unhandled);
		const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
		walk.mockImplementation(() => {
			throw new Error('not started');
		});
		try {
			const { guard } = mountGuard();
			navigate('/settings', by);
			await settle();
			fake.questions[0](true);
			await settle();
			fake.gotos[0]?.fail();
			await settle();
			await settle();
			expect(unhandled).not.toHaveBeenCalled();
			expect(logged).toHaveBeenCalledOnce();
			expect(fake.notify).toHaveBeenCalledExactlyOnceWith('error', expect.any(String));
			expect(guard.canAutoNavigate).toBe(true);
			// The same move asks again.
			expect(navigate('/settings', by)).toBe(true);
			await settle();
			expect(fake.questions).toHaveLength(2);
		} finally {
			process.off('unhandledRejection', unhandled);
			logged.mockRestore();
		}
	});

	it('forgets the agreement when a history walk never arrives', async () => {
		vi.useFakeTimers({ toFake: ['setTimeout'] });
		const { guard } = mountGuard();
		const back = { type: 'popstate', delta: -1 };
		navigate('/items', back);
		await settle();
		fake.questions[0](true);
		await settle();
		expect(walk).toHaveBeenCalledExactlyOnceWith(-1);
		expect(guard.canAutoNavigate).toBe(false);
		vi.advanceTimersByTime(2_000);
		expect(guard.canAutoNavigate).toBe(true);
		expect(navigate('/items', back)).toBe(true);
	});
});
