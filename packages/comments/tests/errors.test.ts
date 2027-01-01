import { describe, expect, it } from 'vitest';
import { conflictCurrent, errorKind, errorMessage } from '../src/core/errors';

/** The shape of `@banto/admin-core`'s `ProviderError`. */
function providerError(body: Record<string, unknown>, message = 'text'): Error {
	return Object.assign(new Error(message), { body });
}

describe('errorKind', () => {
	it.each(['not_found', 'forbidden', 'unauthorized'])('reads %s as unavailable', (kind) => {
		expect(errorKind(providerError({ kind }))).toBe('unavailable');
	});

	it('reads a conflict', () => {
		expect(errorKind(providerError({ kind: 'conflict', message: '' }))).toBe('conflict');
		expect(errorKind({ kind: 'conflict' })).toBe('conflict');
	});

	it('reads everything else as other', () => {
		expect(errorKind(providerError({ kind: 'validation', field_errors: [] }))).toBe('other');
		expect(errorKind(providerError({ kind: 'other', message: 'Failed to fetch' }))).toBe('other');
		expect(errorKind(new Error('offline'))).toBe('other');
		expect(errorKind('text')).toBe('other');
		expect(errorKind(null)).toBe('other');
	});
});

describe('conflictCurrent', () => {
	const current = { id: 3, version: 2, body: 'now' };

	it('answers the comment a conflict carries', () => {
		expect(conflictCurrent(providerError({ kind: 'conflict', current }))).toEqual(current);
	});

	it('answers null without one, or when it is not a comment', () => {
		expect(conflictCurrent(providerError({ kind: 'conflict' }))).toBeNull();
		expect(conflictCurrent(providerError({ kind: 'conflict', current: null }))).toBeNull();
		expect(conflictCurrent(providerError({ kind: 'conflict', current: { id: '3' } }))).toBeNull();
		expect(conflictCurrent(providerError({ kind: 'not_found', current }))).toBeNull();
	});
});

describe('errorMessage', () => {
	const unknown = () => 'unknown';

	it('takes the text of what was thrown', () => {
		expect(errorMessage(new Error('offline'), unknown)).toBe('offline');
		expect(errorMessage({ message: 'plain' }, unknown)).toBe('plain');
		expect(errorMessage('text', unknown)).toBe('text');
	});

	it('falls back when there is none', () => {
		expect(errorMessage(new Error(''), unknown)).toBe('unknown');
		expect(errorMessage({ message: 1 }, unknown)).toBe('unknown');
		expect(errorMessage(undefined, unknown)).toBe('unknown');
	});
});
