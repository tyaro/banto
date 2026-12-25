import { describe, expect, it } from 'vitest';
import type { SessionController, SessionSnapshot } from '@banto/admin-core';
import { createToastStore } from '@banto/ui';
import { watchErrorToastOwner } from './errorToastOwner';

function setup(initial: Partial<SessionSnapshot> = { status: 'unknown' }) {
	let listener: (snapshot: SessionSnapshot) => void = () => {};
	const snap = (part: Partial<SessionSnapshot>) =>
		({ owner: null, identity: null, kind: null, ...part }) as SessionSnapshot;
	const controller = {
		snapshot: snap(initial),
		subscribe: (next: (snapshot: SessionSnapshot) => void) => {
			listener = next;
			return () => {};
		}
	} as unknown as SessionController;
	const store = createToastStore();
	watchErrorToastOwner(controller, store);
	return {
		store,
		commit: (part: Partial<SessionSnapshot>) => listener(snap(part)),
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
