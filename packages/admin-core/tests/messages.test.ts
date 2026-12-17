import { afterEach, describe, expect, it, vi } from 'vitest';
import { ProviderError } from '../src/errors';
import { createFormResource } from '../src/form.svelte';
import { onInvalidate } from '../src/invalidate';
import { defaultAdminCoreMessages, setAdminCoreMessages } from '../src/messages';
import type { AuthProvider, DataProvider } from '../src/provider';
import { initBanto } from '../src/registry.svelte';
import { STUB_SESSION } from './stubAuth';

const authProvider: AuthProvider = {
	login: async () => ({ success: true }),
	logout: async () => {},
	...STUB_SESSION
};

afterEach(() => setAdminCoreMessages({}));

describe('setAdminCoreMessages (Issue #1266)', () => {
	it('keeps the Japanese defaults when nothing is set', () => {
		expect(new ProviderError({ kind: 'forbidden' }).message).toBe(
			defaultAdminCoreMessages.forbidden()
		);
		expect(defaultAdminCoreMessages.saved()).toBe('保存しました');
	});

	it('replaces the sentences', () => {
		setAdminCoreMessages({ forbidden: () => 'Not allowed' });
		expect(new ProviderError({ kind: 'forbidden' }).message).toBe('Not allowed');
	});

	it('returns unspecified entries to the defaults', () => {
		setAdminCoreMessages({ forbidden: () => 'Not allowed', conflict: () => 'Conflict' });
		setAdminCoreMessages({ conflict: () => 'Conflict 2' });
		expect(new ProviderError({ kind: 'forbidden' }).message).toBe(
			defaultAdminCoreMessages.forbidden()
		);
		expect(new ProviderError({ kind: 'conflict', message: 'x' }).message).toBe('Conflict 2');
	});

	it('affects errors created after the change, not before', () => {
		const before = new ProviderError({ kind: 'conflict', message: 'x' });
		setAdminCoreMessages({ conflict: () => 'Changed first' });
		const after = new ProviderError({ kind: 'conflict', message: 'x' });
		expect(before.message).toBe(defaultAdminCoreMessages.conflict());
		expect(after.message).toBe('Changed first');
	});

	it.each([
		['create', undefined],
		['update', 7]
	])('a sentence that throws does not fail a %s that went through', async (_name, id) => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		const row = { id: 7, name: 'a' };
		const seen: string[] = [];
		const write = vi.fn(async () => row);
		initBanto({
			dataProvider: {
				create: write,
				update: write,
				deleteOne: async () => {}
			} as unknown as DataProvider,
			authProvider,
			resources: [{ name: 'items', label: 'Items' }],
			notifier: { notify: (kind, message) => seen.push(`${kind}: ${message}`) }
		});
		const broken = () => {
			throw new Error('no translation');
		};
		setAdminCoreMessages({ saved: broken, deleted: broken });

		const form = createFormResource('items', id);
		const refreshed = vi.fn();
		const off = onInvalidate('items', refreshed);
		expect(await form.submit({ name: 'a' })).toEqual({ ok: true, row });
		expect(write).toHaveBeenCalledTimes(1);
		expect(form.lastError).toBeNull();
		expect(refreshed).toHaveBeenCalledTimes(1);
		if (id !== undefined) {
			expect(await form.remove()).toBe(true);
			expect(refreshed).toHaveBeenCalledTimes(2);
		}
		expect(seen).toEqual(
			id === undefined
				? ['success: 保存しました']
				: ['success: 保存しました', 'success: 削除しました']
		);
		expect(warn).toHaveBeenCalled();
		off();
		warn.mockRestore();
	});
});
