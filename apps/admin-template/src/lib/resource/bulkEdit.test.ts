import { describe, expect, it, vi } from 'vitest';
import { ProviderError, type ErrorBody, type ListParams } from '@banto/admin-core';
import { createFormStore, type FieldDef, type FormSchema } from '@banto/forms';
import {
	afterBulkEdit,
	assertBulkEdit,
	BULK_EDIT_MAX_ROWS,
	bulkEditChanges,
	bulkEditFailureOf,
	bulkEditFieldsOf,
	bulkEditItems,
	bulkEditItemsFromCapture,
	bulkEditOffered,
	bulkEditSchema,
	isBulkEditEmpty,
	prepareBulkEdit,
	sendBulkEdit,
	splitBulkEditErrors,
	type BulkEditOutcome,
	type BulkEditRequest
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
		const resource = { name: 'tasks', label: 'Tasks', path: '/' as const, schema };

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

const conditions = { sort: [], filters: [] };

function request(part: Partial<BulkEditRequest> = {}): BulkEditRequest {
	return {
		ids: [1, 2],
		allMatching: false,
		capture: new Map([
			[1, 3],
			[2, 4]
		]),
		conditions,
		...part
	};
}

/** `getList` over `rows`, in pages. */
function listOf(rows: Record<string, unknown>[]) {
	return vi.fn(async ({ pagination }: ListParams) => {
		const { offset, limit } = pagination!;
		return { rows: rows.slice(offset, offset + limit), totalCount: rows.length };
	});
}

describe('prepareBulkEdit', () => {
	const canSend = () => true;

	it('takes the versions captured at selection, without reading', async () => {
		const getList = listOf([]);
		await expect(prepareBulkEdit(request(), { getList, canSend })).resolves.toEqual({
			kind: 'ready',
			items: [
				{ id: 1, version: 3 },
				{ id: 2, version: 4 }
			]
		});
		expect(getList).not.toHaveBeenCalled();
	});

	it('refuses a row without a version, no rows and too many', async () => {
		const getList = listOf([]);
		for (const [part, kind] of [
			[{ capture: new Map([[1, 3]]) }, 'versionMissing'],
			[{ ids: [] }, 'noRows']
		] as const) {
			await expect(prepareBulkEdit(request(part), { getList, canSend })).resolves.toEqual({ kind });
		}
		await expect(prepareBulkEdit(request(), { getList, canSend, max: 1 })).resolves.toEqual({
			kind: 'tooMany'
		});
	});

	it('"all matching": reads the rows of the conditions', async () => {
		const rows = [1, 2, 3].map((id) => ({ id, version: id }));
		await expect(
			prepareBulkEdit(request({ allMatching: true }), {
				getList: listOf(rows),
				canSend,
				pageSize: 2
			})
		).resolves.toEqual({
			kind: 'ready',
			items: [1, 2, 3].map((id) => ({ id, version: id }))
		});
	});

	it('"all matching": refuses what cannot be sent', async () => {
		const run = (rows: Record<string, unknown>[], max?: number) =>
			prepareBulkEdit(request({ allMatching: true }), { getList: listOf(rows), canSend, max });
		await expect(run([])).resolves.toEqual({ kind: 'noRows' });
		await expect(run([{ id: 1 }])).resolves.toEqual({ kind: 'versionMissing' });
		await expect(run([{ id: 1, version: 1 }, { id: 2 }])).resolves.toEqual({
			kind: 'versionMissing'
		});
		await expect(
			run(
				[
					{ id: 1, version: 1 },
					{ id: 2, version: 1 }
				],
				1
			)
		).resolves.toEqual({ kind: 'tooMany' });
		await expect(
			run([
				{ id: 1, version: 1 },
				{ id: 1, version: 1 }
			])
		).resolves.toEqual({ kind: 'changed' });
	});

	it('"all matching": a failed read, and a screen that changed during the read', async () => {
		await expect(
			prepareBulkEdit(request({ allMatching: true }), {
				getList: () => Promise.reject(new Error('offline')),
				canSend
			})
		).resolves.toEqual({ kind: 'error', message: 'offline' });
		await expect(
			prepareBulkEdit(request({ allMatching: true }), {
				getList: listOf([{ id: 1, version: 1 }]),
				canSend: () => false
			})
		).resolves.toEqual({ kind: 'stale' });
	});
});

describe('sendBulkEdit', () => {
	const items = [{ id: 1, version: 3 }];
	const changes = { stock: 0 };

	it('sends one request with the counted records', async () => {
		const updateMany = vi.fn(async () => ({ updated: 1, unchanged: 0 }));
		await expect(
			sendBulkEdit(items, changes, { updateMany, canSend: () => true })
		).resolves.toEqual({ kind: 'done', updated: 1, unchanged: 0 });
		expect(updateMany).toHaveBeenCalledTimes(1);
		expect(updateMany).toHaveBeenCalledWith({ kind: 'ids', items, changes });
	});

	it('sends nothing when the session or the list changed', async () => {
		const updateMany = vi.fn();
		await expect(
			sendBulkEdit(items, changes, { updateMany, canSend: () => false })
		).resolves.toEqual({ kind: 'stale' });
		expect(updateMany).not.toHaveBeenCalled();
	});

	it('counts that do not add up to the records sent are not a success', async () => {
		const three = [1, 2, 3].map((id) => ({ id, version: 1 }));
		for (const [updated, unchanged] of [
			[1, 0],
			[4, 0],
			[4, -1],
			[1.5, 1.5],
			[Number.NaN, 3]
		]) {
			const updateMany = vi.fn(async () => ({ updated, unchanged }));
			await expect(
				sendBulkEdit(three, changes, { updateMany, canSend: () => true })
			).resolves.toEqual({ kind: 'unknown' });
			expect(updateMany).toHaveBeenCalledTimes(1);
		}
	});

	it('never sends again when the answer is lost', async () => {
		const updateMany = vi.fn(() => Promise.reject(new TypeError('Failed to fetch')));
		await expect(
			sendBulkEdit(items, changes, { updateMany, canSend: () => true })
		).resolves.toMatchObject({ kind: 'unknown' });
		expect(updateMany).toHaveBeenCalledTimes(1);
	});
});

describe('afterBulkEdit', () => {
	const here = { sessionCurrent: true, sameView: true };
	const moved = { sessionCurrent: true, sameView: false };
	const done: BulkEditOutcome = { kind: 'done', updated: 1, unchanged: 0 };
	const unknown: BulkEditOutcome = { kind: 'unknown' };
	const refused = (reason: 'conflict' | 'validation'): BulkEditOutcome => ({
		kind: 'refused',
		reason,
		message: 'x',
		fieldErrors: []
	});
	const none = { clearSelection: false, reload: false, refreshVersions: false };

	it('a result for an ended session reaches nothing', () => {
		for (const outcome of [done, unknown, refused('conflict'), { kind: 'stale' } as const]) {
			expect(afterBulkEdit(outcome, { sessionCurrent: false, sameView: true })).toEqual({
				...none,
				dialog: 'close',
				say: null
			});
		}
	});

	it('done and unknown close and reload; only the same selection is dropped', () => {
		for (const outcome of [done, unknown]) {
			for (const [screen, clearSelection] of [
				[here, true],
				[moved, false]
			] as const) {
				expect(afterBulkEdit(outcome, screen)).toEqual({
					...none,
					dialog: 'close',
					say: 'toast',
					reload: true,
					clearSelection
				});
			}
		}
	});

	it('a conflict locks the dialog, keeps the selection and reloads', () => {
		expect(afterBulkEdit(refused('conflict'), here)).toEqual({
			...none,
			dialog: 'locked',
			say: 'dialog',
			reload: true,
			refreshVersions: true
		});
		expect(afterBulkEdit(refused('conflict'), moved)).toEqual({
			...none,
			dialog: 'close',
			say: 'toast',
			reload: true
		});
	});

	it('another refusal keeps the dialog while the screen is the same', () => {
		expect(afterBulkEdit(refused('validation'), here)).toEqual({
			...none,
			dialog: 'keep',
			say: 'dialog'
		});
		expect(afterBulkEdit(refused('validation'), moved)).toEqual({
			...none,
			dialog: 'close',
			say: 'toast'
		});
	});

	it('nothing sent: the dialog stays with the reason; no rows also reloads', () => {
		for (const kind of ['stale', 'tooMany', 'versionMissing', 'changed'] as const) {
			expect(afterBulkEdit({ kind }, here)).toEqual({ ...none, dialog: 'locked', say: 'dialog' });
		}
		expect(afterBulkEdit({ kind: 'noRows' }, here)).toEqual({
			...none,
			dialog: 'locked',
			say: 'dialog',
			reload: true,
			clearSelection: true
		});
	});
});

describe('splitBulkEditErrors', () => {
	it('puts errors of shown inputs apart from the rest', () => {
		expect(
			splitBulkEditErrors(
				[
					{ field: 'stock', message: 'a' },
					{ field: 'items', message: 'b' }
				],
				new Set(['stock'])
			)
		).toEqual({ fields: [{ field: 'stock', message: 'a' }], general: ['b'] });
	});
});
