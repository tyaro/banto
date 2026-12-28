import { describe, expect, it } from 'vitest';
import { duplicateOffered, duplicateValues } from './duplicate';

const schema = {
	fields: [
		{ name: 'name', type: 'text' },
		{ name: 'code', type: 'text' },
		{ name: 'secret', type: 'password' },
		{ name: 'files', type: 'file' },
		{ name: 'updatedAt', type: 'date', readonly: true },
		{ name: 'tags', type: 'text' },
		{ name: 'options', type: 'text' },
		{ name: 'note', type: 'text' }
	]
};

const record = {
	id: 7,
	version: 3,
	name: '緑茶',
	code: 'A-1',
	secret: 'x',
	files: ['a'],
	updatedAt: '2026-01-01',
	tags: ['a', 'b'],
	options: { sizes: [1] },
	_label: 'not in the schema'
};

describe('duplicateValues', () => {
	it('keeps only the editable schema fields that may be copied', () => {
		expect(duplicateValues(schema, record, true)).toEqual({
			name: '緑茶',
			code: 'A-1',
			tags: ['a', 'b'],
			options: { sizes: [1] }
		});
	});

	it('leaves out the excluded fields', () => {
		const values = duplicateValues(schema, record, { exclude: ['code', 'tags'] });
		expect(Object.keys(values)).toEqual(['name', 'options']);
	});

	it('leaves out id and version even when the schema lists them', () => {
		const withKeys = { fields: [{ name: 'id' }, { name: 'version' }, { name: 'name' }] };
		expect(duplicateValues(withKeys, record, true)).toEqual({ name: '緑茶' });
	});

	it('copies null, and leaves a missing value to the schema default', () => {
		expect(duplicateValues(schema, { name: null }, true)).toEqual({ name: null });
	});

	it('does not share arrays or objects with the source', () => {
		const values = duplicateValues(schema, record, true);
		(values.tags as string[]).push('c');
		(values.options as { sizes: number[] }).sizes.push(2);
		expect(record.tags).toEqual(['a', 'b']);
		expect(record.options.sizes).toEqual([1]);
	});
});

describe('duplicateOffered', () => {
	it('needs both the definition and the create permission', () => {
		expect(duplicateOffered({ duplicate: true }, { create: true })).toBe(true);
		expect(duplicateOffered({ duplicate: { exclude: [] } }, { create: true })).toBe(true);
		expect(duplicateOffered({ duplicate: true }, { create: false })).toBe(false);
		expect(duplicateOffered({ duplicate: false }, { create: true })).toBe(false);
		expect(duplicateOffered({}, { create: true })).toBe(false);
	});
});
