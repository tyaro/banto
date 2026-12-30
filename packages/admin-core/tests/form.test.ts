import { describe, expect, it } from 'vitest';
import { ProviderError, validation } from '../src/errors';
import { createFormResource } from '../src/form.svelte';
import type { AuthProvider, DataProvider } from '../src/provider';
import { initBanto } from '../src/registry.svelte';
import { STUB_SESSION } from './stubAuth';

const authProvider: AuthProvider = {
	login: async () => ({ success: true }),
	logout: async () => {},
	...STUB_SESSION
};

function unusedProvider(overrides: Partial<DataProvider> = {}): DataProvider {
	return {
		getList: async () => ({ rows: [], totalCount: 0 }),
		getOne: async () => {
			throw new Error('unused');
		},
		create: async () => {
			throw new Error('unused');
		},
		update: async () => {
			throw new Error('unused');
		},
		deleteOne: async () => {},
		...overrides
	};
}

describe('createFormResource', () => {
	it('load() with no id sets empty initialValues', async () => {
		initBanto({
			dataProvider: unusedProvider(),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }]
		});
		const form = createFormResource('items');
		await form.load();
		expect(form.initialValues).toEqual({});
	});

	it('load() with an id fetches the row via getOne', async () => {
		initBanto({
			dataProvider: unusedProvider({ getOne: async <T>() => ({ id: 1, name: 'a' }) as T }),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }]
		});
		const form = createFormResource('items', 1);
		await form.load();
		expect(form.initialValues).toEqual({ id: 1, name: 'a' });
	});

	it('load() catches a not-found error without throwing', async () => {
		initBanto({
			dataProvider: unusedProvider(),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }]
		});
		const form = createFormResource('items', 999);
		await form.load();
		expect(form.initialValues).toBeNull();
		expect(form.error?.body.kind).toBe('other'); // unusedProvider's getOne throws a plain Error
	});

	it('submit() calls create when there is no id and notifies success', async () => {
		const seen: { kind: string; message: string }[] = [];
		const created = { id: 1, name: 'a' };
		initBanto({
			dataProvider: unusedProvider({ create: async <T>() => created as T }),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});

		const form = createFormResource('items');
		const result = await form.submit({ name: 'a' });

		expect(result).toEqual({ ok: true, row: created });
		expect(seen).toEqual([{ kind: 'success', message: '保存しました' }]);
	});

	it('submit() calls update when an id is present', async () => {
		let calledWith: unknown;
		initBanto({
			dataProvider: unusedProvider({
				update: async <T>(
					_resource: string,
					id: string | number,
					values: Record<string, unknown>
				) => {
					calledWith = { id, values };
					return { id, ...values } as T;
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }]
		});

		const form = createFormResource('items', 42);
		await form.submit({ name: 'b' });
		expect(calledWith).toEqual({ id: 42, values: { name: 'b' } });
	});

	it('submit() surfaces field errors on validation failure without throwing', async () => {
		initBanto({
			dataProvider: unusedProvider({
				create: async () => {
					throw validation([{ field: 'name', message: '必須項目です' }]);
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }]
		});

		const form = createFormResource('items');
		const result = await form.submit({ name: '' });
		expect(result).toEqual({
			ok: false,
			fieldErrors: [{ field: 'name', message: '必須項目です' }]
		});
	});

	it('submit() notifies and returns empty fieldErrors for non-validation errors', async () => {
		const seen: { kind: string; message: string }[] = [];
		initBanto({
			dataProvider: unusedProvider({
				create: async () => {
					throw new Error('network down');
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});

		const form = createFormResource('items');
		const result = await form.submit({ name: 'a' });
		expect(result).toEqual({ ok: false, fieldErrors: [] });
		expect(seen).toEqual([{ kind: 'error', message: 'Error: network down' }]);
	});

	it('submit() uses submitErrorMessage for a non-validation failure (Issue #637)', async () => {
		const seen: { kind: string; message: string }[] = [];
		const lost = new ProviderError(
			{ kind: 'other', message: 'サーバーに接続できません' },
			{ networkFailure: 'network' }
		);
		initBanto({
			dataProvider: unusedProvider({
				create: async () => {
					throw lost;
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});

		const form = createFormResource('items', undefined, {
			submitErrorMessage: (err) => (err === lost ? 'could not save' : 'other')
		});
		expect(await form.submit({ name: 'a' })).toEqual({ ok: false, fieldErrors: [] });
		expect(form.saving).toBe(false);
		expect(seen).toEqual([{ kind: 'error', message: 'could not save' }]);
	});

	it('submit() reports field errors, not submitErrorMessage, for validation', async () => {
		const seen: string[] = [];
		initBanto({
			dataProvider: unusedProvider({
				create: async () => {
					throw validation([{ field: 'name', message: '必須項目です' }]);
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (_kind, message) => seen.push(message) }
		});
		const form = createFormResource('items', undefined, { submitErrorMessage: () => 'x' });
		expect((await form.submit({ name: '' })).ok).toBe(false);
		expect(seen).toEqual([]);
	});

	it('remove() deletes, notifies, and returns true; false without an id', async () => {
		const seen: { kind: string; message: string }[] = [];
		let deletedId: unknown;
		initBanto({
			dataProvider: unusedProvider({
				deleteOne: async (_resource, id) => {
					deletedId = id;
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});

		const withoutId = createFormResource('items');
		expect(await withoutId.remove()).toBe(false);

		const withId = createFormResource('items', 7);
		expect(await withId.remove()).toBe(true);
		expect(deletedId).toBe(7);
		expect(seen).toEqual([{ kind: 'success', message: '削除しました' }]);
	});

	it('remove() without options passes undefined to the provider, as before', async () => {
		const calls: unknown[][] = [];
		initBanto({
			dataProvider: unusedProvider({
				deleteOne: async (...args) => {
					calls.push(args);
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }]
		});
		const options = { version: 3 };
		await createFormResource('items', 7).remove();
		await createFormResource('items', 7).remove(options);
		expect(calls).toEqual([
			['items', 7, undefined],
			['items', 7, { version: 3 }]
		]);
		expect(calls[1][2]).toBe(options);
	});

	it('remove({ silentSuccess }) leaves the success toast to the caller and keeps it from the provider (Issue #1361)', async () => {
		const seen: { kind: string; message: string }[] = [];
		const calls: unknown[] = [];
		const onTrashed = (): void => {};
		initBanto({
			dataProvider: unusedProvider({
				deleteOne: async (_resource, _id, options) => {
					calls.push(options);
					options?.onTrashed?.(42);
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});

		const form = createFormResource('items', 7);
		expect(await form.remove({ version: 2, silentSuccess: true, onTrashed })).toBe(true);
		expect(seen).toEqual([]);
		expect(calls).toEqual([{ version: 2, onTrashed }]);
		expect(calls[0]).not.toHaveProperty('silentSuccess');

		// `false` is the default: the toast is back.
		expect(await form.remove({ silentSuccess: false })).toBe(true);
		expect(seen).toEqual([{ kind: 'success', message: '削除しました' }]);
	});

	it('remove({ silentSuccess }) still toasts a failure', async () => {
		const seen: { kind: string; message: string }[] = [];
		initBanto({
			dataProvider: unusedProvider({
				deleteOne: async () => {
					throw new ProviderError({ kind: 'forbidden' });
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});
		expect(await createFormResource('items', 7).remove({ silentSuccess: true })).toBe(false);
		expect(seen).toEqual([{ kind: 'error', message: 'この操作を行う権限がありません' }]);
	});
});

describe('createFormResource optimistic-lock conflict (Issue #638)', () => {
	const conflictError = (current?: unknown) =>
		new ProviderError({ kind: 'conflict', message: 'changed', current });

	it('submit() returns the conflict with `current` and no toast when the caller handles it', async () => {
		const seen: { kind: string; message: string }[] = [];
		initBanto({
			dataProvider: unusedProvider({
				update: async () => {
					throw conflictError({ id: 1, name: 'theirs', version: 3 });
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});
		const form = createFormResource('items', 1, { handlesConflict: true });
		const result = await form.submit({ name: 'mine', version: 2 });
		expect(result).toEqual({
			ok: false,
			fieldErrors: [],
			conflict: { current: { id: 1, name: 'theirs', version: 3 } }
		});
		expect(form.lastError?.body.kind).toBe('conflict');
		expect(seen).toEqual([]);
	});

	it('a conflict without an object `current` reports `current: undefined`', async () => {
		initBanto({
			dataProvider: unusedProvider({
				update: async () => {
					throw conflictError('not a row');
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: () => {} }
		});
		const form = createFormResource('items', 1, { handlesConflict: true });
		const result = await form.submit({ version: 1 });
		expect(result).toEqual({ ok: false, fieldErrors: [], conflict: { current: undefined } });
	});

	it('without handlesConflict a conflict is toasted and still returned', async () => {
		const seen: { kind: string; message: string }[] = [];
		initBanto({
			dataProvider: unusedProvider({
				update: async () => {
					throw conflictError();
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});
		const form = createFormResource('items', 1);
		const result = await form.submit({ version: 1 });
		expect(result.ok).toBe(false);
		expect(result.ok === false && result.conflict).toEqual({ current: undefined });
		expect(seen).toHaveLength(1);
		expect(seen[0]?.kind).toBe('error');
	});

	it('remove() passes the version and leaves a conflict in lastError without a toast', async () => {
		const seen: { kind: string; message: string }[] = [];
		const calls: unknown[] = [];
		initBanto({
			dataProvider: unusedProvider({
				deleteOne: async (_resource, id, options) => {
					calls.push({ id, options });
					throw conflictError({ id, version: 9 });
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push({ kind, message }) }
		});
		const form = createFormResource('items', 4, { handlesConflict: true });
		expect(await form.remove({ version: 8 })).toBe(false);
		expect(calls).toEqual([{ id: 4, options: { version: 8 } }]);
		expect(form.lastError?.body.kind).toBe('conflict');
		expect(seen).toEqual([]);
	});

	it('a successful submit clears the last failure', async () => {
		let fail = true;
		initBanto({
			dataProvider: unusedProvider({
				update: async <T>(_r: string, _id: string | number, values: Record<string, unknown>) => {
					if (fail) throw conflictError();
					return values as T;
				}
			}),
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: () => {} }
		});
		const form = createFormResource('items', 1, { handlesConflict: true });
		await form.submit({ version: 1 });
		expect(form.lastError).not.toBeNull();
		fail = false;
		await form.submit({ version: 2 });
		expect(form.lastError).toBeNull();
	});
});
