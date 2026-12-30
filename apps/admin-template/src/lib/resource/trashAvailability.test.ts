import { describe, expect, it, vi } from 'vitest';
import {
	createTrashAvailability,
	deleteConfirmSkipped,
	deleteUndoable,
	pressedByPointer,
	deleteFate
} from './trashAvailability';

/** A read whose answer the test hands over when it chooses. */
function deferred<T>() {
	let resolve!: (value: T) => void;
	let reject!: (reason: unknown) => void;
	const promise = new Promise<T>((res, rej) => {
		resolve = res;
		reject = rej;
	});
	return { promise, resolve, reject };
}

/** A session whose "scope" is a number the test bumps at a change of login. */
function session() {
	const state = { login: 1 };
	return {
		state,
		capture: () => state.login,
		isCurrent: (scope: number) => scope === state.login
	};
}

const settled = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

describe('createTrashAvailability (#1361)', () => {
	it('says no before the answer arrives and yes for the resources it names', async () => {
		const answer = deferred<string[]>();
		const login = session();
		const trash = createTrashAvailability({ read: () => answer.promise, ...login });

		expect(trash.uses('items')).toBe(false);
		trash.prime();
		expect(trash.uses('items')).toBe(false);
		answer.resolve(['items']);
		await settled();
		expect(trash.uses('items')).toBe(true);
		expect(trash.uses('quotes')).toBe(false);
	});

	it('reads once per login, however often it is primed', async () => {
		const read = vi.fn(async () => ['items']);
		const login = session();
		const trash = createTrashAvailability({ read, ...login });
		trash.prime();
		trash.prime();
		await settled();
		trash.prime();
		expect(read).toHaveBeenCalledTimes(1);

		login.state.login = 2;
		trash.prime();
		expect(read).toHaveBeenCalledTimes(2);
	});

	it('says no for a resource whose delete reported no trash id, until the next login', async () => {
		const read = vi.fn(async () => ['items', 'orders']);
		const login = session();
		const trash = createTrashAvailability({ read, ...login });
		trash.prime();
		await settled();
		trash.distrust('items');
		expect(trash.uses('items')).toBe(false);
		expect(trash.uses('orders')).toBe(true);
		trash.prime();
		await settled();
		expect(trash.uses('items')).toBe(false);

		login.state.login = 2;
		trash.prime();
		await settled();
		expect(trash.uses('items')).toBe(true);
	});

	it('a failed read means no, and is not asked again in the same login', async () => {
		const read = vi.fn(async (): Promise<string[]> => {
			throw new Error('404');
		});
		const trash = createTrashAvailability({ read, ...session() });
		trash.prime();
		await settled();
		expect(trash.uses('items')).toBe(false);
		trash.prime();
		expect(read).toHaveBeenCalledTimes(1);
	});

	it('a read that throws at once means no', () => {
		const trash = createTrashAvailability({
			read: () => {
				throw new Error('not ready');
			},
			...session()
		});
		expect(() => trash.prime()).not.toThrow();
		expect(trash.uses('items')).toBe(false);
	});

	it('drops the answer when the login changes, before anyone asks again', async () => {
		const login = session();
		const trash = createTrashAvailability({ read: async () => ['items'], ...login });
		trash.prime();
		await settled();
		expect(trash.uses('items')).toBe(true);

		login.state.login = 2;
		expect(trash.uses('items')).toBe(false);
	});

	it("does not use an earlier login's answer that arrives late", async () => {
		const first = deferred<string[]>();
		const second = deferred<string[]>();
		const answers = [first, second];
		const login = session();
		const trash = createTrashAvailability({
			read: () => answers.shift()!.promise,
			...login
		});

		trash.prime();
		login.state.login = 2;
		trash.prime();
		// The first login's server had the trash; the second one's has not answered.
		first.resolve(['items']);
		await settled();
		expect(trash.uses('items')).toBe(false);

		second.resolve([]);
		await settled();
		expect(trash.uses('items')).toBe(false);
	});

	it("an earlier login's late failure does not erase the current answer", async () => {
		const first = deferred<string[]>();
		const second = deferred<string[]>();
		const answers = [first, second];
		const login = session();
		const trash = createTrashAvailability({
			read: () => answers.shift()!.promise,
			...login
		});
		trash.prime();
		login.state.login = 2;
		trash.prime();
		second.resolve(['items']);
		await settled();
		first.reject(new Error('late'));
		await settled();
		expect(trash.uses('items')).toBe(true);
	});
});

describe('deleteConfirmSkipped (#1361)', () => {
	const all = {
		available: true,
		resourceOptIn: true as boolean | undefined,
		provider: { restoreMany: async () => ({ restored: 1 }) } as { restoreMany?: unknown },
		unsaved: false,
		byPointer: true
	};

	it('is skipped only when every condition holds', () => {
		expect(deleteConfirmSkipped(all)).toBe(true);
	});

	it.each([
		['the answer does not name the resource', { ...all, available: false }],
		['the definition does not opt in', { ...all, resourceOptIn: undefined }],
		['the definition says false', { ...all, resourceOptIn: false }],
		['the provider cannot restore', { ...all, provider: {} }],
		['restoreMany is not a function', { ...all, provider: { restoreMany: true } }],
		['the form has unsaved input', { ...all, unsaved: true }],
		['the press came from the keyboard', { ...all, byPointer: false }]
	])('is kept when %s', (_name, input) => {
		expect(deleteConfirmSkipped(input)).toBe(false);
	});

	it('a click without a pointer press (Enter, Space, assistive technology) has detail 0', () => {
		expect(pressedByPointer({ detail: 1 })).toBe(true);
		expect(pressedByPointer({ detail: 2 })).toBe(true);
		expect(pressedByPointer({ detail: 0 })).toBe(false);
	});

	it('deleteUndoable does not look at the form', () => {
		expect(deleteUndoable({ ...all })).toBe(true);
		expect(deleteUndoable({ ...all, available: false })).toBe(false);
		expect(deleteUndoable({ ...all, resourceOptIn: undefined })).toBe(false);
		expect(deleteUndoable({ ...all, provider: {} })).toBe(false);
	});
});

describe('deleteFate', () => {
	const provider = { restoreMany: () => {} };
	it('promises a restore only when the delete is known to be undoable', () => {
		expect(deleteFate({ available: true, resourceOptIn: true, provider })).toBe('restorable');
	});
	it('says it is gone only for a resource without the trash', () => {
		expect(deleteFate({ available: false, resourceOptIn: undefined, provider })).toBe(
			'irreversible'
		);
		expect(deleteFate({ available: false, resourceOptIn: false, provider })).toBe('irreversible');
	});
	it('says nothing when it cannot tell', () => {
		expect(deleteFate({ available: false, resourceOptIn: true, provider })).toBe('unknown');
		expect(deleteFate({ available: true, resourceOptIn: undefined, provider })).toBe('unknown');
		expect(deleteFate({ available: true, resourceOptIn: true, provider: {} })).toBe('unknown');
	});
});
