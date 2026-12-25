import { ProviderError } from '@banto/admin-core';
import { describe, expect, it } from 'vitest';
import { isInternalFailure, loadFailureDetail } from './loadFailure';

describe('load failure text', () => {
	it('carries the ID of an internal error', () => {
		const error = new ProviderError({ kind: 'storage', message: 'internal error (id: 1a2b3c4d)' });
		expect(loadFailureDetail(error)).toContain('(ID: 1a2b3c4d)');
		expect(isInternalFailure(error)).toBe(true);
	});

	it('shows other failures as they are, without calling them internal', () => {
		const error = new ProviderError({ kind: 'other', message: 'Failed to fetch' });
		expect(loadFailureDetail(error)).toBe('Failed to fetch');
		expect(isInternalFailure(error)).toBe(false);
		expect(loadFailureDetail(new Error('boom'))).toBe('Error: boom');
		expect(isInternalFailure(new Error('boom'))).toBe(false);
	});
});
