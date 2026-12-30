import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ProviderError } from '@banto/admin-core';
import {
	UNDO_TOAST_MAX_MS,
	UNDO_TOAST_MS,
	createUndoDelete,
	restoreFailureOf,
	validTrashIds,
	type RestoreFailure,
	type UndoDeleteDeps
} from './undoDelete';

interface ShownToast {
	id: string;
	kind: string;
	message: string;
	durationMs?: number;
	action?: { label: string; onAction: () => void };
}

/** A toast store that keeps what is shown and lets the test press the button as often as it likes. */
function toastStore() {
	const shown: ShownToast[] = [];
	let next = 1;
	return {
		shown,
		push(
			kind: 'success' | 'error',
			message: string,
			options?: { action?: ShownToast['action']; durationMs?: number }
		): string {
			const id = `toast-${next++}`;
			shown.push({ id, kind, message, ...options });
			return id;
		},
		dismiss(id: string): void {
			const index = shown.findIndex((toast) => toast.id === id);
			if (index >= 0) shown.splice(index, 1);
		}
	};
}

function networkError(): ProviderError {
	return new ProviderError({ kind: 'other', message: 'offline' }, { networkFailure: 'network' });
}

function setup(overrides: Partial<UndoDeleteDeps<number>> = {}) {
	const toasts = toastStore();
	const session = { login: 1, listeners: [] as (() => void)[] };
	const restored: { resource: string; trashIds: number[] }[] = [];
	const invalidated: string[] = [];
	const engaged = { value: false };
	const provider = {
		restoreMany: vi.fn(async (resource: string, trashIds: number[]) => {
			restored.push({ resource, trashIds });
			return { restored: trashIds.length };
		})
	};
	const deps: UndoDeleteDeps<number> = {
		toasts,
		provider: () => provider,
		invalidate: (resource) => invalidated.push(resource),
		isCurrent: (scope) => scope === session.login,
		onSessionChange: (listener) => session.listeners.push(listener),
		engaged: () => engaged.value,
		messages: {
			deleted: (kind, count) => (kind === 'one' ? 'deleted' : `deleted ${count}`),
			undo: () => 'undo',
			restored: (kind, count) => (kind === 'one' ? 'restored' : `restored ${count}`),
			failed: (failure: RestoreFailure) =>
				failure.kind === 'error' ? `failed: ${failure.message}` : failure.kind
		},
		...overrides
	};
	const changeLogin = (): void => {
		session.login += 1;
		for (const listener of session.listeners) listener();
	};
	return {
		undo: createUndoDelete(deps),
		toasts,
		session,
		provider,
		restored,
		invalidated,
		engaged,
		changeLogin
	};
}

const one = { resource: 'items', trashIds: [42], scope: 1, kind: 'one' as const };
const many = { resource: 'items', trashIds: [5, 6, 7], scope: 1, kind: 'many' as const };

beforeEach(() => {
	vi.useFakeTimers();
});
afterEach(() => {
	vi.useRealTimers();
});

describe('validTrashIds (#1361)', () => {
	it('takes exactly one positive integer per deleted record', () => {
		expect(validTrashIds([5, 6], 2)).toEqual([5, 6]);
		expect(validTrashIds([1], 1)).toEqual([1]);
	});

	it.each([
		['missing', undefined, 2],
		['not an array', { 0: 5, length: 1 }, 1],
		['empty', [], 0],
		['fewer than deleted', [5], 2],
		['more than deleted', [5, 6, 7], 2],
		['a string', [5, '6'], 2],
		['zero', [0, 6], 2],
		['negative', [-5, 6], 2],
		['a fraction', [5.5, 6], 2],
		['NaN', [Number.NaN, 6], 2],
		['repeated', [5, 5], 2],
		['a count that is not a number', [5], '1']
	])('refuses %s', (_name, value, count) => {
		expect(validTrashIds(value, count)).toBeNull();
	});
});

describe('restoreFailureOf (#1361)', () => {
	it('tells the failures apart', () => {
		expect(
			restoreFailureOf(new ProviderError({ kind: 'not_found', resource: 'trash', id: '5' }))
		).toEqual({ kind: 'gone' });
		expect(restoreFailureOf(new ProviderError({ kind: 'conflict', message: 'dup' }))).toEqual({
			kind: 'conflict'
		});
		expect(restoreFailureOf(new ProviderError({ kind: 'forbidden' }))).toEqual({
			kind: 'forbidden'
		});
		expect(restoreFailureOf(networkError())).toEqual({ kind: 'unknown' });
		// A gateway's timeout page has no error body: not a known failure.
		expect(
			restoreFailureOf(new ProviderError({ kind: 'other', message: '504 Gateway Timeout' }))
		).toEqual({ kind: 'unconfirmed', detail: '504 Gateway Timeout' });
		expect(restoreFailureOf(new ProviderError({ kind: 'storage', message: 'disk' }))).toEqual({
			kind: 'error',
			message: 'storage error: disk'
		});
		// A successful answer that could not be read: the restore may have run.
		expect(restoreFailureOf(new SyntaxError('Unexpected end of JSON input'))).toEqual({
			kind: 'unconfirmed'
		});
	});
});

describe('createUndoDelete (#1361)', () => {
	it('shows the delete notice with the button, and pressing it restores once, reloads and says so', async () => {
		const { undo, toasts, restored, invalidated } = setup();
		expect(undo.offer(one)).toBe(true);
		expect(toasts.shown).toHaveLength(1);
		expect(toasts.shown[0]).toMatchObject({ kind: 'success', message: 'deleted' });
		expect(toasts.shown[0].action?.label).toBe('undo');

		toasts.shown[0].action!.onAction();
		await vi.runAllTimersAsync();
		expect(restored).toEqual([{ resource: 'items', trashIds: [42] }]);
		expect(invalidated).toEqual(['items']);
		expect(toasts.shown.at(-1)).toMatchObject({ kind: 'success', message: 'restored' });
	});

	it('a bulk delete restores every id in ONE request and says how many', async () => {
		const { undo, toasts, restored } = setup();
		undo.offer(many);
		expect(toasts.shown[0].message).toBe('deleted 3');
		toasts.shown[0].action!.onAction();
		await vi.runAllTimersAsync();
		expect(restored).toEqual([{ resource: 'items', trashIds: [5, 6, 7] }]);
		expect(toasts.shown.at(-1)!.message).toBe('restored 3');
	});

	it.each([[{ restored: 0 }], [{ restored: 2 }], [undefined], [{}]])(
		'does not claim success for the answer %o to 3 ids',
		async (answer) => {
			const { undo, toasts, invalidated } = setup({
				provider: () => ({ restoreMany: async () => answer })
			});
			undo.offer(many);
			toasts.shown[0].action!.onAction();
			await vi.runAllTimersAsync();
			expect(toasts.shown.at(-1)).toMatchObject({ kind: 'error', message: 'unconfirmed' });
			expect(invalidated).toEqual(['items']);
		}
	);

	it('sends one request however often the button fires', async () => {
		const { undo, toasts, provider } = setup();
		undo.offer(one);
		const press = toasts.shown[0].action!.onAction;
		press();
		press();
		await vi.runAllTimersAsync();
		press();
		await vi.runAllTimersAsync();
		expect(provider.restoreMany).toHaveBeenCalledTimes(1);
	});

	it('offers nothing when the session is no longer the one the delete was sent in', () => {
		const { undo, toasts, session } = setup();
		session.login = 2;
		expect(undo.offer(one)).toBe(false);
		expect(toasts.shown).toEqual([]);
	});

	it('offers nothing when the provider cannot restore, or there is no id', () => {
		const { undo, toasts } = setup({ provider: () => ({}) });
		expect(undo.offer(one)).toBe(false);
		expect(toasts.shown).toEqual([]);
		expect(setup().undo.offer({ ...one, trashIds: [] })).toBe(false);
	});

	it('takes the toast away when the session changes', () => {
		const { undo, toasts, changeLogin } = setup();
		undo.offer(one);
		undo.offer(many);
		changeLogin();
		expect(toasts.shown).toEqual([]);
	});

	it('keeps the toast when the session reports a change that is not one', () => {
		const { undo, toasts, session } = setup();
		undo.offer(one);
		for (const listener of session.listeners) listener();
		expect(toasts.shown).toHaveLength(1);
	});

	it('a button kept from before a change of session sends nothing', async () => {
		const { undo, toasts, session, provider } = setup();
		undo.offer(one);
		const press = toasts.shown[0].action!.onAction;
		// The session changed and nothing told the offers (the last line of defence).
		session.login = 2;
		press();
		await vi.runAllTimersAsync();
		expect(provider.restoreMany).not.toHaveBeenCalled();
		expect(toasts.shown.filter((toast) => toast.message !== 'deleted')).toEqual([]);
	});

	it('says nothing when the session changes while the restore is on its way', async () => {
		let finish!: () => void;
		const { undo, toasts, session, invalidated } = setup({
			provider: () => ({
				restoreMany: () => new Promise<unknown>((resolve) => (finish = () => resolve({})))
			})
		});
		undo.offer(one);
		toasts.shown[0].action!.onAction();
		toasts.dismiss(toasts.shown[0].id);
		session.login = 2;
		finish();
		await vi.runAllTimersAsync();
		expect(toasts.shown).toEqual([]);
		expect(invalidated).toEqual([]);
	});

	it('says nothing when the session changes while a failing restore is on its way', async () => {
		let fail!: () => void;
		const { undo, toasts, session } = setup({
			provider: () => ({
				restoreMany: () =>
					new Promise<unknown>((_resolve, reject) => (fail = () => reject(networkError())))
			})
		});
		undo.offer(one);
		toasts.shown[0].action!.onAction();
		toasts.dismiss(toasts.shown[0].id);
		session.login = 2;
		fail();
		await vi.runAllTimersAsync();
		expect(toasts.shown).toEqual([]);
	});

	it.each([
		[
			'gone',
			new ProviderError({ kind: 'not_found', resource: 'trash', id: '42' }),
			'gone',
			['items']
		],
		['conflict', new ProviderError({ kind: 'conflict', message: 'dup' }), 'conflict', ['items']],
		['forbidden', new ProviderError({ kind: 'forbidden' }), 'forbidden', []],
		// Unknown outcome: no claim either way, and the list is read again.
		['a lost connection', networkError(), 'unknown', ['items']],
		['an unreadable answer', new SyntaxError('cut off'), 'unconfirmed', ['items']],
		[
			'a refusal of the server',
			new ProviderError({ kind: 'bad_request', message: 'boom' }),
			'failed: boom',
			[]
		]
	])('a restore that fails with %s says so as an error', async (_name, err, text, reloaded) => {
		const { undo, toasts, invalidated } = setup({
			provider: () => ({
				restoreMany: async () => {
					throw err;
				}
			})
		});
		undo.offer(one);
		toasts.shown[0].action!.onAction();
		await vi.runAllTimersAsync();
		expect(toasts.shown.at(-1)).toMatchObject({ kind: 'error', message: text });
		expect(invalidated).toEqual(reloaded);
	});

	it('goes after 10 seconds, and not before', () => {
		const { undo, toasts } = setup();
		undo.offer(one);
		// The store itself never times it out.
		expect(toasts.shown[0].durationMs).toBe(0);
		vi.advanceTimersByTime(UNDO_TOAST_MS - 1);
		expect(toasts.shown).toHaveLength(1);
		vi.advanceTimersByTime(1);
		expect(toasts.shown).toEqual([]);
	});

	it('stays while the pointer or the focus is on it, then goes; never past the limit', () => {
		const { undo, toasts, engaged } = setup();
		undo.offer(one);
		engaged.value = true;
		vi.advanceTimersByTime(UNDO_TOAST_MS + 3_000);
		expect(toasts.shown).toHaveLength(1);
		engaged.value = false;
		vi.advanceTimersByTime(1_000);
		expect(toasts.shown).toEqual([]);

		undo.offer(one);
		engaged.value = true;
		vi.advanceTimersByTime(UNDO_TOAST_MAX_MS - 1);
		expect(toasts.shown).toHaveLength(1);
		vi.advanceTimersByTime(1);
		expect(toasts.shown).toEqual([]);
	});

	it('a pressed toast is not touched by its timer afterwards', async () => {
		const { undo, toasts } = setup();
		undo.offer(one);
		toasts.shown[0].action!.onAction();
		await vi.advanceTimersByTimeAsync(UNDO_TOAST_MAX_MS * 2);
		// The offer's toast is the store's to close after a press; the result stays.
		expect(toasts.shown.at(-1)).toMatchObject({ message: 'restored' });
	});

	it('asks to follow the session once, at the first offer', () => {
		const { undo, session } = setup();
		expect(session.listeners).toHaveLength(0);
		undo.offer(one);
		undo.offer(many);
		expect(session.listeners).toHaveLength(1);
	});
});
