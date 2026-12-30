import { describe, expect, it, vi } from 'vitest';
import { isProviderError } from '../src/errors';
import { createTauriAuthProvider, createTauriDataProvider } from '../src/providers/tauri';

interface Item {
	id: number;
	name: string;
	price: number;
}

describe('createTauriDataProvider', () => {
	it('getList calls `${resource}_list` with { params }', async () => {
		const invoke = vi
			.fn()
			.mockResolvedValue({ rows: [{ id: 1, name: 'a', price: 10 }], totalCount: 1 });
		const provider = createTauriDataProvider({ invoke });

		const params = { sort: [], filters: [], pagination: { offset: 0, limit: 10 } };
		const result = await provider.getList<Item>('items', params);

		expect(invoke).toHaveBeenCalledWith('items_list', { params });
		expect(result).toEqual({ rows: [{ id: 1, name: 'a', price: 10 }], totalCount: 1 });
	});

	it('getOne calls `${resource}_get` with { id }', async () => {
		const invoke = vi.fn().mockResolvedValue({ id: 1, name: 'a', price: 10 });
		const provider = createTauriDataProvider({ invoke });

		await provider.getOne<Item>('items', 1);

		expect(invoke).toHaveBeenCalledWith('items_get', { id: 1 });
	});

	it('create calls `${resource}_create` with { values }', async () => {
		const invoke = vi.fn().mockResolvedValue({ id: 1, name: 'a', price: 10 });
		const provider = createTauriDataProvider({ invoke });

		await provider.create<Item>('items', { name: 'a', price: 10 });

		expect(invoke).toHaveBeenCalledWith('items_create', { values: { name: 'a', price: 10 } });
	});

	it('update calls `${resource}_update` with { id, values }', async () => {
		const invoke = vi.fn().mockResolvedValue({ id: 1, name: 'a', price: 20 });
		const provider = createTauriDataProvider({ invoke });

		await provider.update<Item>('items', 1, { price: 20 });

		expect(invoke).toHaveBeenCalledWith('items_update', { id: 1, values: { price: 20 } });
	});

	it('deleteOne calls `${resource}_delete` with { id }', async () => {
		const invoke = vi.fn().mockResolvedValue(undefined);
		const provider = createTauriDataProvider({ invoke });

		await provider.deleteOne('items', 1);

		expect(invoke).toHaveBeenCalledWith('items_delete', { id: 1 });
	});

	it('deleteOne with options.version passes `version` to `${resource}_delete` (Issue #638)', async () => {
		const invoke = vi.fn().mockResolvedValue(undefined);
		const provider = createTauriDataProvider({ invoke });

		await provider.deleteOne('items', 1, { version: 3 });

		expect(invoke).toHaveBeenCalledWith('items_delete', { id: 1, version: 3 });
	});

	it('deleteMany calls `${resource}_bulk_delete` with { target } and returns { deleted } (Issue #713)', async () => {
		const invoke = vi.fn().mockResolvedValue({ deleted: 2 });
		const provider = createTauriDataProvider({ invoke });
		const target = {
			kind: 'ids' as const,
			items: [
				{ id: 1, version: 3 },
				{ id: 2, version: 1 }
			]
		};

		await expect(provider.deleteMany?.('items', target)).resolves.toEqual({ deleted: 2 });

		expect(invoke).toHaveBeenCalledWith('items_bulk_delete', { target });
	});

	it('deleteMany keeps a conflict with its current record (Issue #713)', async () => {
		const body = { kind: 'conflict', message: 'changed', current: { id: 2, version: 5 } };
		const invoke = vi.fn().mockRejectedValue(body);
		const provider = createTauriDataProvider({ invoke });
		const target = {
			kind: 'ids' as const,
			items: [
				{ id: 1, version: 3 },
				{ id: 2, version: 1 }
			]
		};

		try {
			await provider.deleteMany?.('items', target);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) expect(err.body).toEqual(body);
		}
		expect(invoke).toHaveBeenCalledWith('items_bulk_delete', { target });
	});

	it('a rejected invoke() carrying a conflict ErrorBody keeps kind "conflict" (Issue #638)', async () => {
		const body = { kind: 'conflict', message: 'changed', current: { id: 1, version: 2 } };
		const invoke = vi.fn().mockRejectedValue(body);
		const provider = createTauriDataProvider({ invoke });

		try {
			await provider.update('items', 1, { version: 1 });
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) expect(err.body).toEqual(body);
		}
	});

	it('rethrows a rejected invoke() carrying an ErrorBody as a ProviderError', async () => {
		const invoke = vi.fn().mockRejectedValue({ kind: 'not_found', resource: 'items', id: '42' });
		const provider = createTauriDataProvider({ invoke });

		try {
			await provider.getOne('items', 42);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) {
				expect(err.body).toEqual({ kind: 'not_found', resource: 'items', id: '42' });
			}
		}
	});

	it('rethrows every ErrorBody kind faithfully', async () => {
		const bodies = [
			{ kind: 'not_found', resource: 'items', id: '1' },
			{ kind: 'validation', field_errors: [{ field: 'name', message: '必須項目です' }] },
			{ kind: 'unauthorized' },
			{ kind: 'forbidden' },
			{ kind: 'storage', message: 'db is locked' },
			{ kind: 'other', message: 'boom' }
		];

		for (const body of bodies) {
			const invoke = vi.fn().mockRejectedValue(body);
			const provider = createTauriDataProvider({ invoke });
			try {
				await provider.getOne('items', 1);
				expect.unreachable('expected a ProviderError to be thrown');
			} catch (err) {
				expect(isProviderError(err)).toBe(true);
				if (isProviderError(err)) expect(err.body).toEqual(body);
			}
		}
	});

	it('wraps a non-conforming rejection as ProviderError kind "other"', async () => {
		const invoke = vi.fn().mockRejectedValue(new Error('network exploded'));
		const provider = createTauriDataProvider({ invoke });

		try {
			await provider.getOne('items', 1);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) {
				expect(err.body.kind).toBe('other');
				expect(err.body).toMatchObject({ kind: 'other', message: 'network exploded' });
			}
		}
	});

	it('wraps a rejected plain string/object without a recognized `kind`', async () => {
		const invoke = vi.fn().mockRejectedValue('plain string failure');
		const provider = createTauriDataProvider({ invoke });

		try {
			await provider.getOne('items', 1);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err))
				expect(err.body).toEqual({ kind: 'other', message: 'plain string failure' });
		}
	});
});

describe('createTauriAuthProvider', () => {
	it('login calls auth_login with the given params', async () => {
		const invoke = vi.fn().mockResolvedValue({ success: true });
		const provider = createTauriAuthProvider({ invoke });

		const result = await provider.login({ username: 'admin', password: 'admin' });

		expect(invoke).toHaveBeenCalledWith('auth_login', { username: 'admin', password: 'admin' });
		expect(result).toEqual({ success: true });
	});

	it('login surfaces a failure result without throwing', async () => {
		const invoke = vi
			.fn()
			.mockResolvedValue({ success: false, error: 'ユーザー名またはパスワードが違います' });
		const provider = createTauriAuthProvider({ invoke });

		const result = await provider.login({ username: 'admin', password: 'wrong' });

		expect(result).toEqual({ success: false, error: 'ユーザー名またはパスワードが違います' });
	});

	it('logout calls auth_logout with no args', async () => {
		const invoke = vi.fn().mockResolvedValue(undefined);
		const provider = createTauriAuthProvider({ invoke });

		await provider.logout();

		expect(invoke).toHaveBeenCalledWith('auth_logout', undefined);
	});

	// v2.0.0 (design §5.4): no check()/getIdentity() - resolve() asks
	// `auth_resolve` once (tauriRevision.test.ts has the revision cases).
	it('has no check()/getIdentity(); resolve() passes the identity and role through (spec M10 RBAC)', async () => {
		const invoke = vi.fn().mockResolvedValue({
			identity: { id: 'owner', name: 'オーナー', role: 'admin' },
			kind: 'account',
			checked: 1,
			current: 1,
			stale: false
		});
		const provider = createTauriAuthProvider({ invoke });

		expect('check' in provider).toBe(false);
		expect('getIdentity' in provider).toBe(false);
		await expect(provider.resolve()).resolves.toMatchObject({
			status: 'active',
			kind: 'account',
			identity: { id: 'owner', name: 'オーナー', role: 'admin' }
		});
		expect(invoke).toHaveBeenCalledWith('auth_resolve', undefined);
	});

	it('resolve() maps a null identity (logged out) to none', async () => {
		const invoke = vi
			.fn()
			.mockResolvedValue({ identity: null, kind: null, checked: 2, current: 2, stale: false });
		const provider = createTauriAuthProvider({ invoke });

		await expect(provider.resolve()).resolves.toMatchObject({ status: 'none' });
	});

	it('a rejected invoke() carrying a forbidden ErrorBody (spec M10 RBAC) rethrows faithfully', async () => {
		const invoke = vi.fn().mockRejectedValue({ kind: 'forbidden' });
		const provider = createTauriDataProvider({ invoke });

		try {
			await provider.deleteOne('users', 1);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) {
				expect(err.body).toEqual({ kind: 'forbidden' });
				expect(err.message).toBe('この操作を行う権限がありません');
			}
		}
	});

	it('status calls auth_status and returns its answer', async () => {
		const invoke = vi.fn().mockResolvedValue({ viewerPublic: false });
		const provider = createTauriAuthProvider({ invoke });

		await expect(provider.status?.()).resolves.toEqual({ viewerPublic: false });
		expect(invoke).toHaveBeenCalledWith('auth_status', undefined);
	});

	it('changePassword calls auth_change_password with camelCase args and returns success', async () => {
		const invoke = vi.fn().mockResolvedValue(undefined);
		const provider = createTauriAuthProvider({ invoke });

		const result = await provider.changePassword?.('old-password', 'new-password1');

		expect(invoke).toHaveBeenCalledWith('auth_change_password', {
			currentPassword: 'old-password',
			newPassword: 'new-password1'
		});
		expect(result).toEqual({ success: true });
	});

	it('changePassword maps a rejected validation ErrorBody to { success: false, error: <first field message> }', async () => {
		const invoke = vi.fn().mockRejectedValue({
			kind: 'validation',
			field_errors: [{ field: 'currentPassword', message: '現在のパスワードが違います' }]
		});
		const provider = createTauriAuthProvider({ invoke });

		const result = await provider.changePassword?.('wrong', 'new-password1');

		expect(result).toEqual({ success: false, error: '現在のパスワードが違います' });
	});
});

describe('passwordChangeRequired (Issue #1351)', () => {
	it('resolve() keeps the mark on the identity', async () => {
		const identity = { id: 'u', name: 'U', permissions: [], passwordChangeRequired: true };
		const invoke = vi
			.fn()
			.mockResolvedValue({ identity, kind: 'account', checked: 1, current: 1, stale: false });
		const provider = createTauriAuthProvider({ invoke });
		await expect(provider.resolve()).resolves.toMatchObject({ status: 'active', identity });
	});
});

describe('createTauriDataProvider trash (Issue #1361)', () => {
	it('deleteOne hands { trashId } to onTrashed and never sends the listener', async () => {
		const invoke = vi.fn().mockResolvedValue({ trashId: 42 });
		const provider = createTauriDataProvider({ invoke });
		const onTrashed = vi.fn();

		await expect(
			provider.deleteOne('items', 1, { version: 3, onTrashed })
		).resolves.toBeUndefined();

		expect(onTrashed).toHaveBeenCalledTimes(1);
		expect(onTrashed).toHaveBeenCalledWith(42);
		expect(invoke).toHaveBeenCalledWith('items_delete', { id: 1, version: 3 });

		await provider.deleteOne('items', 2, { onTrashed });
		expect(invoke).toHaveBeenLastCalledWith('items_delete', { id: 2 });
	});

	it.each([
		['null', null],
		['undefined', undefined],
		['an empty object', {}],
		['a string id', { trashId: '42' }],
		['zero', { trashId: 0 }],
		['negative', { trashId: -1 }],
		['a fraction', { trashId: 1.5 }]
	])('deleteOne succeeds without calling onTrashed: %s', async (_name, answer) => {
		const invoke = vi.fn().mockResolvedValue(answer);
		const provider = createTauriDataProvider({ invoke });
		const onTrashed = vi.fn();

		await expect(provider.deleteOne('items', 1, { onTrashed })).resolves.toBeUndefined();
		expect(onTrashed).not.toHaveBeenCalled();
	});

	it('a throw from onTrashed does not fail the delete', async () => {
		const invoke = vi.fn().mockResolvedValue({ trashId: 7 });
		const provider = createTauriDataProvider({ invoke });

		await expect(
			provider.deleteOne('items', 1, {
				onTrashed: () => {
					throw new Error('listener');
				}
			})
		).resolves.toBeUndefined();
	});

	it('restoreMany calls `${resource}_restore` with { trashIds } and returns { restored }', async () => {
		const invoke = vi.fn().mockResolvedValue({ restored: 2 });
		const provider = createTauriDataProvider({ invoke });

		await expect(provider.restoreMany?.('items', [5, 6])).resolves.toEqual({ restored: 2 });
		expect(invoke).toHaveBeenCalledWith('items_restore', { trashIds: [5, 6] });
	});

	it('restoreMany keeps a not_found as a ProviderError', async () => {
		const invoke = vi.fn().mockRejectedValue({ kind: 'not_found', resource: 'trash', id: '5' });
		const provider = createTauriDataProvider({ invoke });

		try {
			await provider.restoreMany?.('items', [5]);
			expect.unreachable('expected a ProviderError');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) expect(err.body.kind).toBe('not_found');
		}
	});
});
