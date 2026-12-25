import { describe, expect, it } from 'vitest';
import type { SessionController, SessionSnapshot } from '@banto/admin-core';
import { createToastStore } from '@banto/ui';
import { createUserNotify, watchErrorToastOwner } from './errorToastOwner';

function setup(initial: Partial<SessionSnapshot> = { status: 'unknown' }) {
	const listeners: ((snapshot: SessionSnapshot) => void)[] = [];
	const snap = (part: Partial<SessionSnapshot>) =>
		({
			owner: null,
			identity: null,
			kind: null,
			generation: 0,
			previousActiveOwner: null,
			...part
		}) as SessionSnapshot;
	const controller = {
		snapshot: snap(initial),
		subscribe: (next: (snapshot: SessionSnapshot) => void) => {
			listeners.push(next);
			return () => {};
		}
	} as unknown as SessionController;
	const store = createToastStore();
	watchErrorToastOwner(controller, store);
	return {
		store,
		controller,
		commit: (part: Partial<SessionSnapshot>) => {
			(controller as { snapshot: SessionSnapshot }).snapshot = snap(part);
			for (const listener of listeners) listener(controller.snapshot);
		},
		messages: () => store.toasts.map((toast) => toast.message)
	};
}

const alice = { status: 'active', owner: 'acct:alice', kind: 'account' } as const;
const bob = { status: 'active', owner: 'acct:bob', kind: 'account' } as const;

describe('watchErrorToastOwner (#1326)', () => {
	it.each([
		['logout', { status: 'none' } as const],
		['another user', bob]
	])('drops error toasts on %s, and only errors', (_name, next) => {
		const t = setup(alice);
		t.store.push('error', 'alice failed');
		t.store.push('info', 'note');
		t.commit(next);
		expect(t.messages()).toEqual(['note']);
	});

	it('drops an error left on the login screen when someone logs in', () => {
		const t = setup({ status: 'none' });
		t.store.push('error', 'late failure of the previous user');
		t.commit(bob);
		expect(t.messages()).toEqual([]);
	});

	it('keeps errors over a re-confirmation of the same user and the first confirmation', () => {
		const t = setup();
		t.store.push('error', 'startup');
		t.commit(alice);
		t.commit({ status: 'unknown' });
		t.commit(alice);
		expect(t.messages()).toEqual(['startup']);
	});
});

describe('an account without an accountId (no owner)', () => {
	const unowned = (generation: number) =>
		({
			status: 'active',
			kind: 'account',
			identity: { id: 'shared' },
			generation
		}) as Partial<SessionSnapshot>;

	it('the same login name confirmed again is another user', () => {
		const t = setup(unowned(1));
		const notify = createUserNotify(t.controller, (kind, text) => void t.store.push(kind, text));
		t.store.push('error', 'on screen');
		t.commit({ status: 'unknown', generation: 2 });
		t.commit(unowned(3));
		notify('error', 'late');
		expect(t.messages()).toEqual([]);
	});

	it('a commit that changes nothing is no change', () => {
		const t = setup(unowned(1));
		t.store.push('error', 'on screen');
		t.commit(unowned(1));
		expect(t.messages()).toEqual(['on screen']);
	});
});

describe('watching from a session being confirmed again', () => {
	it.each([
		['another user', bob, []],
		['the same user', alice, ['on screen']]
	])('%s', (_name, next, expected) => {
		const t = setup({ status: 'unknown', previousActiveOwner: 'acct:alice' });
		t.store.push('error', 'on screen');
		t.commit(next);
		expect(t.messages()).toEqual(expected);
	});
});

it('watching from an account without an accountId being confirmed again: anyone next is another user', () => {
	const t = setup({ status: 'unknown', generation: 2 });
	t.store.push('error', 'on screen');
	t.commit(bob);
	expect(t.messages()).toEqual([]);
});

describe('createUserNotify (#1326)', () => {
	function held(t: ReturnType<typeof setup>) {
		return createUserNotify(t.controller, (kind, message) => void t.store.push(kind, message));
	}

	it.each([
		['logout', { status: 'none' } as const],
		['another user', bob]
	])('says nothing after %s, neither errors nor successes', (_name, next) => {
		const t = setup(alice);
		const notify = held(t);
		t.commit(next);
		notify('error', 'late failure');
		notify('success', 'late save');
		expect(t.messages()).toEqual([]);
	});

	it('stays silent when the same user logs in again after a logout', () => {
		const t = setup(alice);
		const notify = held(t);
		t.commit({ status: 'none' });
		t.commit(alice);
		notify('error', 'late failure');
		expect(t.messages()).toEqual([]);
	});

	it('speaks over a re-confirmation of the same user, and for the user of now', () => {
		const t = setup(alice);
		const notify = held(t);
		t.commit({ status: 'unknown' });
		notify('error', 'while unknown');
		t.commit(alice);
		notify('error', 'after');
		t.commit(bob);
		held(t)('error', 'bob failed');
		expect(t.messages()).toEqual(['bob failed']);
	});

	it('the first confirmation is no change', () => {
		const t = setup();
		const notify = held(t);
		t.commit(alice);
		notify('error', 'startup');
		expect(t.messages()).toEqual(['startup']);
	});
});
