import { describe, expect, it } from 'vitest';
import { ProviderError, type ErrorBody } from '@banto/admin-core';
import { createFormStore, type FieldDef, type FormSchema } from '@banto/forms';
import {
	assertBulkEdit,
	BULK_EDIT_MAX_ROWS,
	bulkEditChanges,
	bulkEditFailureOf,
	bulkEditFieldsOf,
	bulkEditItems,
	bulkEditItemsFromCapture,
	bulkEditOffered,
	bulkEditSchema,
	isBulkEditEmpty
} from './bulkEdit';
import { defineResource } from './types';

const schema: FormSchema = {
	fields: [
		{ name: 'status', label: 'Status', type: 'select', required: true, default: 'new' },
		{ name: 'memo', label: 'Memo', type: 'text', section: 'more' },
		{ name: 'tags', label: 'Tags', type: 'multiselect' },
		{ name: 'done', label: 'Done', type: 'checkbox' },
		{ name: 'code', label: 'Code', type: 'text', readonly: true },
		{ name: 'total', label: 'Total', type: 'number', dependsOn: ['qty'], compute: () => 1 },
		{ name: 'sum', label: 'Sum', type: 'number', compute: () => 1 },
		{ name: 'city', label: 'City', type: 'select', dependsOn: ['qty'] },
		{ name: 'qty', label: 'Qty', type: 'number' },
		{ name: 'files', label: 'Files', type: 'file' }
	],
	sections: [{ id: 'more', title: 'More' }]
};

const definition = (bulkEdit?: string[]) => ({ name: 'tasks', schema, bulkEdit });

describe('assertBulkEdit', () => {
	it('passes a definition without bulkEdit, and fields that may be set', () => {
		expect(() => assertBulkEdit(definition())).not.toThrow();
		expect(() => assertBulkEdit(definition(['status', 'memo', 'tags', 'done']))).not.toThrow();
	});

	it.each<[string[], RegExp]>([
		[[], /is empty/],
		[['nope'], /'nope', which is not a field/],
		[['memo', 'memo'], /'memo' twice/],
		[['code'], /readonly/],
		[['sum'], /computed/],
		[['total'], /computed/],
		[['city'], /has dependsOn/],
		[['qty'], /the dependsOn of 'total'/],
		[['files'], /file field/]
	])('refuses %j', (names, reason) => {
		expect(() => assertBulkEdit(definition(names))).toThrow(reason);
		expect(() => assertBulkEdit(definition(names))).toThrow("resource 'tasks': bulkEdit");
	});

	it('refuses a name when there is no schema', () => {
		expect(() => assertBulkEdit({ name: 'tasks', bulkEdit: ['memo'] })).toThrow(/not a field/);
	});

	it('runs when a resource is defined', () => {
		const resource = { name: 'tasks', label: 'Tasks', path: '/items' as const, schema };

		expect(() => defineResource({ ...resource, bulkEdit: ['code'] })).toThrow(/readonly/);
		expect(defineResource({ ...resource, bulkEdit: ['memo'] }).bulkEdit).toEqual(['memo']);
	});

	it('gives no fields without bulkEdit', () => {
		expect(bulkEditFieldsOf(definition())).toEqual([]);
	});
});

describe('bulkEditOffered', () => {
	const provider = { updateMany: () => {} };

	it('needs the definition, the provider method and the edit permission', () => {
		expect(bulkEditOffered({ bulkEdit: ['memo'], provider, canEdit: true })).toBe(true);
		expect(bulkEditOffered({ bulkEdit: undefined, provider, canEdit: true })).toBe(false);
		expect(bulkEditOffered({ bulkEdit: [], provider, canEdit: true })).toBe(false);
		expect(bulkEditOffered({ bulkEdit: ['memo'], provider: {}, canEdit: true })).toBe(false);
		expect(bulkEditOffered({ bulkEdit: ['memo'], provider, canEdit: false })).toBe(false);
	});
});

describe('bulkEditSchema', () => {
	const fields = bulkEditFieldsOf(definition(['status', 'memo']));

	it('keeps the definitions without default and section, shown only when chosen', () => {
		const chosen = new Set(['memo']);
		const form = bulkEditSchema(fields, (name) => chosen.has(name));

		expect(form.sections).toBeUndefined();
		expect(form.fields.map((field) => field.name)).toEqual(['status', 'memo']);
		expect(form.fields[0]).toMatchObject({ type: 'select', required: true });
		expect(form.fields[0]).not.toHaveProperty('default');
		expect(form.fields[1]).not.toHaveProperty('section');
		expect(form.fields.map((field) => field.visibleWhen?.({}))).toEqual([false, true]);
		// The resource's own definitions are not touched.
		expect(schema.fields[0].default).toBe('new');
		expect(schema.fields[1].section).toBe('more');
	});

	it('keeps a label getter a getter', () => {
		let locale = 'ja';
		const field: FieldDef = {
			name: 'memo',
			get label() {
				return locale;
			},
			type: 'text'
		};
		const form = bulkEditSchema([field], () => true);
		locale = 'en';

		expect(form.fields[0].label).toBe('en');
	});

	it('starts empty and submits the chosen field only', () => {
		const form = bulkEditSchema(fields, (name) => name === 'memo');
		const store = createFormStore(form);

		expect(store.values).toEqual({ status: '', memo: '' });
		expect(store.submitValues).toEqual({ memo: '' });
	});
});

describe('bulkEditChanges', () => {
	const fields = bulkEditFieldsOf(definition(['status', 'memo', 'tags', 'done']));
	const changes = (chosen: string[], values: Record<string, unknown>) =>
		bulkEditChanges(fields, new Set(chosen), values);

	it('takes the chosen fields only', () => {
		expect(changes(['memo', 'done'], { status: 'x', memo: 'hi', done: false })).toEqual({
			ok: true,
			changes: { memo: 'hi', done: false }
		});
	});

	it('empties an optional field: null, and [] for a multiselect', () => {
		expect(changes(['memo', 'tags'], { memo: '', tags: [] })).toEqual({
			ok: true,
			changes: { memo: null, tags: [] }
		});
		expect(changes(['memo'], {})).toEqual({ ok: true, changes: { memo: null } });
	});

	it('refuses an empty required field and no field at all', () => {
		expect(changes(['status', 'memo'], { status: '', memo: 'a' })).toEqual({
			ok: false,
			reason: 'requiredEmpty',
			fields: ['status']
		});
		expect(changes([], { memo: 'a' })).toEqual({ ok: false, reason: 'noFields' });
		expect(changes(['code'], { code: 'a' })).toEqual({ ok: false, reason: 'noFields' });
	});

	it('counts 0 and false as values', () => {
		expect([0, false].map(isBulkEditEmpty)).toEqual([false, false]);
		expect([undefined, null, '', []].map(isBulkEditEmpty)).toEqual([true, true, true, true]);
	});
});

describe('bulkEditItems', () => {
	it('sends id and version of every record', () => {
		expect(bulkEditItems([{ id: 1, version: 2 }])).toEqual({
			ok: true,
			items: [{ id: 1, version: 2 }]
		});
	});

	it('refuses a record without version, even when none has one', () => {
		expect(bulkEditItems([{ id: 1 }])).toEqual({ ok: false, reason: 'versionMissing' });
		expect(bulkEditItems([{ id: 1, version: 1 }, { id: 2 }])).toEqual({
			ok: false,
			reason: 'versionMissing'
		});
	});

	it('refuses no record and more than the limit', () => {
		expect(bulkEditItems([])).toEqual({ ok: false, reason: 'noRows' });
		const records = Array.from({ length: BULK_EDIT_MAX_ROWS + 1 }, (_, i) => ({
			id: i,
			version: 1
		}));
		expect(bulkEditItems(records.slice(1)).ok).toBe(true);
		expect(bulkEditItems(records)).toEqual({ ok: false, reason: 'tooMany' });
		expect(bulkEditItems(records.slice(0, 2), 1)).toEqual({ ok: false, reason: 'tooMany' });
	});

	it('takes the captured versions of a selection, each id once', () => {
		const capture = new Map([
			[1, 3],
			[2, null]
		]);

		expect(bulkEditItemsFromCapture([1, 1], capture)).toEqual({
			ok: true,
			items: [{ id: 1, version: 3 }]
		});
		for (const ids of [
			[1, 2],
			[1, 9]
		]) {
			expect(bulkEditItemsFromCapture(ids, capture)).toEqual({
				ok: false,
				reason: 'versionMissing'
			});
		}
		expect(bulkEditItemsFromCapture([], capture)).toEqual({ ok: false, reason: 'noRows' });
	});
});

describe('bulkEditFailureOf', () => {
	const of = (body: ErrorBody) => bulkEditFailureOf(new ProviderError(body));

	it.each<[ErrorBody, string]>([
		[{ kind: 'conflict', message: 'x' }, 'conflict'],
		[{ kind: 'bad_request', message: 'x' }, 'badRequest'],
		[{ kind: 'unauthorized' }, 'unauthorized'],
		[{ kind: 'forbidden' }, 'forbidden'],
		[{ kind: 'not_found', resource: 'items', id: '1' }, 'notFound']
	])('%j was refused: nothing changed', (body, reason) => {
		expect(of(body)).toMatchObject({ kind: 'refused', reason, fieldErrors: [] });
	});

	it('keeps the field errors of a validation refusal', () => {
		const field_errors = [{ field: 'stock', message: 'min' }];

		expect(of({ kind: 'validation', field_errors })).toMatchObject({
			kind: 'refused',
			reason: 'validation',
			fieldErrors: field_errors
		});
	});

	it.each<[string, unknown]>([
		['a 500 (storage)', new ProviderError({ kind: 'storage', message: 'x' })],
		['an answer without the error body', new ProviderError({ kind: 'other', message: '502' })],
		[
			'a lost connection',
			new ProviderError({ kind: 'other', message: 'x' }, { networkFailure: 'timeout' })
		],
		['an error that is not the server', new SyntaxError('cut off')],
		['something thrown that is no error', 'boom']
	])('%s is unknown', (_, err) => {
		expect(bulkEditFailureOf(err).kind).toBe('unknown');
	});
});
