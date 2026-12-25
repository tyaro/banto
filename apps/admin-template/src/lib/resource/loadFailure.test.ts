import { ProviderError } from '@banto/admin-core';
import { describe, expect, it } from 'vitest';
import * as m from '#lib/paraglide/messages.js';
import { isInternalFailure, loadFailureDescription, loadFailureDetail } from './loadFailure';

const HINT = 'try again';

describe('load failure text', () => {
	it('carries the ID of an internal error', () => {
		const error = new ProviderError({ kind: 'storage', message: 'internal error (id: 1a2b3c4d)' });
		expect(loadFailureDetail(error)).toContain('(ID: 1a2b3c4d)');
		expect(loadFailureDescription(error, HINT)).toMatch(/^try again .*\(ID: 1a2b3c4d\)$/);
		expect(isInternalFailure(error)).toBe(true);
	});

	it.each([
		'UNIQUE constraint failed: secret_table.code',
		// Not exactly the server's sentence: the rest may be anything.
		'internal error (id: 1a2b3c4d) near "secret_table"',
		'internal error (id: secret_table)'
	])('does not show the text of an internal error without an ID: %s', (message) => {
		const error = new ProviderError({ kind: 'storage', message });
		expect(loadFailureDetail(error)).toBe(m['resource.loadErrorInternal']());
		expect(loadFailureDescription(error, HINT)).not.toContain('secret_table');
		expect(isInternalFailure(error)).toBe(true);
	});

	it('shows the failures written for the user', () => {
		const other = new ProviderError({ kind: 'other', message: 'Failed to fetch' });
		expect(loadFailureDescription(other, HINT)).toBe('try again Failed to fetch');
		expect(isInternalFailure(other)).toBe(false);
		const forbidden = new ProviderError({ kind: 'forbidden' });
		expect(loadFailureDetail(forbidden)).toBe(forbidden.message);
		expect(isInternalFailure(forbidden)).toBe(false);
	});

	it('adds nothing for an exception that is not a ProviderError', () => {
		expect(loadFailureDescription(new Error('boom'), HINT)).toBe(HINT);
		expect(loadFailureDetail('boom')).toBeNull();
		expect(isInternalFailure(new Error('boom'))).toBe(false);
	});
});
