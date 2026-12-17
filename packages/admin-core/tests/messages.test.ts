import { afterEach, describe, expect, it } from 'vitest';
import { ProviderError } from '../src/errors';
import { defaultAdminCoreMessages, setAdminCoreMessages } from '../src/messages';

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
});
