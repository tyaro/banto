/**
 * #1360: keys of the record outside the schema (`ResourceExtraKey`), with a
 * small test definition - a `notes` record whose `lines` are rows with an
 * `id`. The steps are the ones `ResourceDetail` takes, in its order, on the
 * same pure functions and a real form store.
 */
import { describe, expect, it } from 'vitest';
import { createFormStore, type FormSchema } from '@banto/forms';
import {
	conflictFields,
	conflictStep,
	defaultConflictChoices,
	inputTypedDuringSave,
	keptEditsOverTheirs,
	missingExtraKeys,
	resendAgainst,
	resolvedValues,
	updateToSend,
	type ConflictExtraKey
} from './conflict';
import { duplicateValues } from './duplicate';
import {
	checkedExtraKeys,
	errorsOfKey,
	extraKeysOf,
	firstKeyWithError,
	shownExtraKeys,
	withKeyErrors
} from './extraKeys';
import { composeEditableValues, editableFieldNames } from './listState';
import type { ResourceExtraKey } from './types';

interface Line {
	id?: number;
	text: string;
	quantity: number;
}

const linesOf = (value: unknown): Line[] => (Array.isArray(value) ? (value as Line[]) : []);

/** The test definition's extra key: everything that knows about rows and ids is here. */
const lines: Pick<ResourceExtraKey, 'key' | 'equals' | 'rebase' | 'duplicate' | 'validate'> = {
	key: 'lines',
	// Key order and a missing `id` on both sides do not matter.
	equals: (a, b) =>
		JSON.stringify(linesOf(a).map((l) => [l.id ?? null, l.text, l.quantity])) ===
		JSON.stringify(linesOf(b).map((l) => [l.id ?? null, l.text, l.quantity])),
	rebase: (mine, theirs) => {
		const kept = new Set(linesOf(theirs).map((line) => line.id));
		return linesOf(mine).map((line) => {
			if (line.id === undefined || kept.has(line.id)) return line;
			const { id: _gone, ...rest } = line;
			return rest;
		});
	},
	duplicate: (value) => linesOf(value).map(({ id: _id, ...rest }) => rest),
	validate: (value) => {
		const errors: Record<string, string> = {};
		const rows = linesOf(value);
		if (rows.length > 3) errors.lines = 'too many';
		rows.forEach((line, at) => {
			if (!(line.quantity > 0)) errors[`lines.${at}.quantity`] = 'must be positive';
		});
		return errors;
	}
};
const extraKeys: ConflictExtraKey[] = [lines];

const schema: FormSchema = {
	fields: [
		{ name: 'title', label: 'title', type: 'text', required: true },
		{ name: 'memo', label: 'memo', type: 'text' },
		{ name: 'total', label: 'total', type: 'number', readonly: true }
	]
};
const names = editableFieldNames(schema);

const loaded = {
	id: 1,
	version: 1,
	title: 'A',
	memo: '',
	total: 5,
	lines: [
		{ id: 11, text: 'a', quantity: 2 },
		{ id: 12, text: 'b', quantity: 3 }
	]
};

describe('conflictStep with a key outside the schema', () => {
	it('asks when the other person changed ONLY the lines - never re-sends on its own', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('title', 'A2');
		const draft = store.submitValues;
		const current = {
			...loaded,
			version: 2,
			total: 9,
			lines: [...loaded.lines, { id: 13, text: 'c', quantity: 4 }]
		};
		const step = conflictStep(schema, {
			fields: names,
			extraKeys,
			form: store.values,
			draft,
			base: loaded,
			current
		});
		expect(step.kind).toBe('ask');
		if (step.kind !== 'ask') return;
		expect(step.fields).toEqual([
			{ field: 'lines', theirs: current.lines, mine: loaded.lines, mineChanged: false }
		]);
		// I did not touch the lines: the per-field view starts on theirs, as for a field.
		expect(defaultConflictChoices(step.fields)).toEqual({ lines: 'theirs' });
		// Without the option the same conflict shows nothing (the old pitfall).
		expect(conflictFields(names, loaded, current, draft)).toEqual([]);
	});

	it('re-sends on its own when only the version moved, lines included as they are', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('lines', [loaded.lines[0], { ...loaded.lines[1], quantity: 9 }]);
		const draft = store.submitValues;
		const current = { ...loaded, version: 2 };
		const step = conflictStep(schema, {
			fields: names,
			extraKeys,
			form: store.values,
			draft,
			base: loaded,
			current
		});
		expect(step.kind).toBe('resend');
		if (step.kind !== 'resend') return;
		expect(step.sent.version).toBe(2);
		expect(step.sent.lines).toEqual(draft.lines);
		expect(step.form.lines).toEqual(draft.lines);
	});

	it('follows the three-way rule of the fields', () => {
		const mine = [{ id: 11, text: 'a', quantity: 7 }, loaded.lines[1]];
		const theirs = [loaded.lines[0]];
		// Only I changed them: not a conflict.
		expect(
			conflictFields(
				names,
				loaded,
				{ ...loaded, version: 2 },
				{ ...loaded, lines: mine },
				extraKeys
			)
		).toEqual([]);
		// Both changed them: listed, and "mine" is the default.
		const both = conflictFields(
			names,
			loaded,
			{ ...loaded, lines: theirs },
			{ ...loaded, lines: mine },
			extraKeys
		);
		expect(both).toEqual([{ field: 'lines', theirs, mine, mineChanged: true }]);
		expect(defaultConflictChoices(both)).toEqual({ lines: 'mine' });
		// Fields come first, in schema order; the extra keys follow.
		const withField = conflictFields(
			names,
			loaded,
			{ ...loaded, memo: 'x', lines: theirs },
			loaded,
			extraKeys
		);
		expect(withField.map((c) => c.field)).toEqual(['memo', 'lines']);
		// `equals` decides: the same rows in another key order are no change.
		const reordered = loaded.lines.map(({ id, text, quantity }) => ({ quantity, text, id }));
		expect(
			conflictFields(names, loaded, { ...loaded, lines: reordered }, loaded, extraKeys)
		).toEqual([]);
	});

	it('does not read a record without the key as an empty one', () => {
		const { lines: _lines, ...row } = loaded;
		const current = { ...row, version: 2 };
		expect(missingExtraKeys(extraKeys, loaded, current)).toEqual(['lines']);
		expect(conflictFields(names, loaded, current, loaded, extraKeys)).toEqual([]);
		const step = conflictStep(schema, {
			fields: names,
			extraKeys,
			form: loaded,
			draft: loaded,
			base: loaded,
			current
		});
		expect(step).toEqual({ kind: 'unreadable' });
		// A form that never had the key (opened from a row without it) compares the fields only.
		expect(missingExtraKeys(extraKeys, row, current)).toEqual([]);
		expect(
			conflictStep(schema, { fields: names, extraKeys, form: row, draft: row, base: row, current })
				.kind
		).toBe('resend');
	});
});

describe('re-sending after the dialog', () => {
	const theirs = [{ id: 12, text: 'b', quantity: 3 }];
	const current = { ...loaded, version: 2, total: 3, lines: theirs };

	it('"mine": the lines they deleted lose their id, and a second conflict is still right', () => {
		const store = createFormStore(schema, loaded);
		const mine = [
			{ id: 11, text: 'a', quantity: 5 },
			{ id: 12, text: 'b', quantity: 3 },
			{ text: 'new', quantity: 1 }
		];
		store.setValue('lines', mine);
		const draft = store.submitValues;
		const fields = conflictFields(names, loaded, current, draft, extraKeys);
		const chosen = resolvedValues(draft, current, fields, { lines: 'mine' }, extraKeys);
		const resent = resendAgainst(schema, {
			form: { ...store.values, ...chosen },
			sent: chosen,
			base: loaded,
			current
		});
		const sentLines = [
			{ text: 'a', quantity: 5 },
			{ id: 12, text: 'b', quantity: 3 },
			{ text: 'new', quantity: 1 }
		];
		expect(resent.sent.lines).toEqual(sentLines);
		expect(resent.sent.version).toBe(2);
		// The form shows what is sent.
		store.values = resent.form;
		expect(store.values.lines).toEqual(sentLines);

		// They save once more (line 12 gone too): the re-send conflicts again.
		const current2 = { ...current, version: 3, total: 0, lines: [] };
		const again = conflictStep(schema, {
			fields: names,
			extraKeys,
			form: store.values,
			draft: resent.sent,
			base: current,
			current: current2
		});
		expect(again.kind).toBe('ask');
		if (again.kind !== 'ask') return;
		expect(again.fields[0]).toMatchObject({ field: 'lines', theirs: [], mineChanged: true });
		const chosen2 = resolvedValues(
			resent.sent,
			current2,
			again.fields,
			{ lines: 'mine' },
			extraKeys
		);
		expect(chosen2.lines).toEqual(sentLines.map(({ text, quantity }) => ({ text, quantity })));
		expect(chosen2.version).toBe(3);
	});

	it('"theirs" per key with my field: their lines go as they are, my title stays', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('title', 'mine');
		store.setValue('lines', [{ id: 11, text: 'a', quantity: 8 }]);
		const draft = store.submitValues;
		const fields = conflictFields(names, loaded, current, draft, extraKeys);
		const chosen = resolvedValues(draft, current, fields, { lines: 'theirs' }, extraKeys);
		const resent = resendAgainst(schema, {
			form: { ...store.values, ...chosen },
			sent: chosen,
			base: loaded,
			current
		});
		expect(resent.sent).toMatchObject({ title: 'mine', lines: theirs, version: 2 });
		expect(resent.form.lines).toEqual(theirs);
		// The readonly `total` nobody edits follows their record (#1353's rule).
		expect(resent.sent.total).toBe(3);
	});

	it('"take theirs": the form is their record and clean; only my other edits stay', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('memo', 'my memo');
		store.setValue('lines', [{ id: 11, text: 'a', quantity: 8 }]);
		const draft = store.submitValues;
		const kept = keptEditsOverTheirs(names, loaded, current, draft, extraKeys);
		// They changed the lines: mine are dropped. They did not change the memo.
		expect(kept).toEqual({ memo: 'my memo' });
		store.reset(current);
		expect(store.isDirty).toBe(false);
		expect(store.values.lines).toEqual(theirs);
		expect(store.values.total).toBe(3);
		store.values = { ...store.values, ...kept };
		expect(store.isDirty).toBe(true);
		// The next save goes against their version, with their lines.
		expect(store.submitValues).toMatchObject({ version: 2, lines: theirs, memo: 'my memo' });
	});

	it('"take theirs" keeps my lines when they changed something else', () => {
		const mine = [{ id: 11, text: 'a', quantity: 8 }];
		const theirRecord = { ...loaded, version: 2, title: 'theirs' };
		const kept = keptEditsOverTheirs(
			names,
			loaded,
			theirRecord,
			{ ...loaded, lines: mine },
			extraKeys
		);
		expect(kept).toEqual({ lines: mine });
	});
});

describe('the form store and a key outside the schema', () => {
	it('is unsaved by content, and clean again when the value is put back', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('lines', [...loaded.lines, { text: 'c', quantity: 1 }]);
		expect(store.isDirty).toBe(true);
		// New arrays and objects with the loaded content.
		store.setValue(
			'lines',
			loaded.lines.map((line) => ({ ...line }))
		);
		expect(store.isDirty).toBe(false);
	});

	it('a saved form keeps nothing as "typed during the save"', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('lines', [{ text: 'c', quantity: 1 }]);
		const sent = updateToSend(schema, {
			form: store.values,
			sent: store.submitValues,
			base: loaded
		});
		expect(sent.lines).toEqual([{ text: 'c', quantity: 1 }]);
		expect(inputTypedDuringSave(store.values, sent, loaded)).toEqual({});
	});

	it('a record read without the key: the part is not drawn and the key is not sent', () => {
		const { lines: _lines, ...row } = loaded;
		const store = createFormStore(schema, row);
		expect(shownExtraKeys(extraKeys, store.values, false)).toEqual([]);
		store.setValue('title', 'B');
		expect(Object.hasOwn(store.submitValues, 'lines')).toBe(false);
		// Nothing to check for a key that is not there.
		const required = [{ key: 'lines', validate: () => ({ lines: 'required' }) }];
		expect(
			checkedExtraKeys(shownExtraKeys(required, store.values, false), store.values, {})
		).toEqual({ errors: {}, valid: true });
		// A create form draws it (nothing is stored yet), an edit form with the key too.
		expect(shownExtraKeys(extraKeys, createFormStore(schema).values, true)).toEqual(extraKeys);
		expect(shownExtraKeys(extraKeys, createFormStore(schema, loaded).values, false)).toEqual(
			extraKeys
		);
	});

	it("the list's cell edit never sends the key", () => {
		expect(composeEditableValues(names, loaded, { title: 'B', lines: [] })).toEqual({
			title: 'B',
			memo: '',
			version: 1
		});
	});
});

describe('duplicate', () => {
	it('copies the key through its own `duplicate`, without ids and without sharing', () => {
		const values = duplicateValues(schema, loaded, true, [lines]);
		expect(values).toEqual({
			title: 'A',
			memo: '',
			lines: [
				{ text: 'a', quantity: 2 },
				{ text: 'b', quantity: 3 }
			]
		});
		expect(loaded.lines[0].id).toBe(11);
		// The copied values are the baseline of the new form.
		expect(createFormStore(schema, values).isDirty).toBe(false);
	});

	it('leaves out a key the source does not have, or that has no `duplicate`', () => {
		const { lines: _lines, ...row } = loaded;
		expect(Object.hasOwn(duplicateValues(schema, row, true, [lines]), 'lines')).toBe(false);
		expect(Object.hasOwn(duplicateValues(schema, loaded, true, [{ key: 'lines' }]), 'lines')).toBe(
			false
		);
		// Without the option nothing changes.
		expect(duplicateValues(schema, loaded, true)).toEqual({ title: 'A', memo: '' });
	});
});

describe('errors of a key outside the schema', () => {
	const bad = { ...loaded, lines: [loaded.lines[0], { text: 'x', quantity: 0 }] };

	it("the check before a save finds them under the server's names and stops the save", () => {
		const checked = checkedExtraKeys([lines], bad, { title: 'required' });
		expect(checked.valid).toBe(false);
		expect(checked.errors).toEqual({ title: 'required', 'lines.1.quantity': 'must be positive' });
		expect(errorsOfKey(checked.errors, 'lines')).toEqual({
			'lines.1.quantity': 'must be positive'
		});
		expect(firstKeyWithError([lines], checked.errors)).toBe(lines);
	});

	it("a valid value clears the old ones (the server's too) and keeps the fields'", () => {
		const errors = { title: 'required', lines: 'too many', 'lines.1.quantity': 'server says no' };
		const checked = checkedExtraKeys([lines], loaded, errors);
		expect(checked).toEqual({ errors: { title: 'required' }, valid: true });
		expect(firstKeyWithError([lines], checked.errors)).toBeUndefined();
		// Nothing to change: the same object, so the store is not written.
		expect(checkedExtraKeys([lines], loaded, checked.errors).errors).toBe(checked.errors);
	});

	it('a create form nobody touched is checked too (the key may be required)', () => {
		const required = [
			{
				key: 'lines',
				validate: (value: unknown): Record<string, string> =>
					linesOf(value).length === 0 ? { lines: 'at least one' } : {}
			}
		];
		const store = createFormStore(schema);
		const shown = shownExtraKeys(required, store.values, true);
		expect(checkedExtraKeys(shown, store.values, {})).toEqual({
			errors: { lines: 'at least one' },
			valid: false
		});
	});

	it('what `rebase` made of the value is what the check before a re-send sees', () => {
		// Valid as typed; fitting it to their record leaves no row.
		const strict = {
			key: 'lines',
			rebase: () => [],
			validate: (value: unknown): Record<string, string> =>
				linesOf(value).length === 0 ? { lines: 'at least one' } : {}
		};
		const store = createFormStore(schema, loaded);
		store.setValue('title', 'A2');
		expect(checkedExtraKeys([strict], store.values, {}).valid).toBe(true);
		const step = conflictStep(schema, {
			fields: names,
			extraKeys: [strict],
			form: store.values,
			draft: store.submitValues,
			base: loaded,
			current: { ...loaded, version: 2 }
		});
		if (step.kind !== 'resend') throw new Error(step.kind);
		expect(step.form.lines).toEqual(step.sent.lines);
		expect(checkedExtraKeys([strict], step.form, {})).toEqual({
			errors: { lines: 'at least one' },
			valid: false
		});
	});

	it('an error under another name still stops the save and shows under the key', () => {
		const odd = [{ key: 'lines', validate: () => ({ quantity: 'no' }) }];
		expect(checkedExtraKeys(odd, loaded, {})).toEqual({ errors: { lines: 'no' }, valid: false });
	});

	it("a change replaces the key's errors with the ones the part says still stand", () => {
		const errors = {
			title: 'required',
			'lines.0.quantity': 'a',
			'lines.2.quantity': 'b',
			linesX: 'other'
		};
		// Default: an edit clears the key's errors.
		expect(withKeyErrors(errors, 'lines')).toEqual({ title: 'required', linesX: 'other' });
		// Row 0 was deleted: the part keeps row 2's error under its new index.
		expect(withKeyErrors(errors, 'lines', { 'lines.1.quantity': 'b', title: 'ignored' })).toEqual({
			title: 'required',
			linesX: 'other',
			'lines.1.quantity': 'b'
		});
		expect(withKeyErrors({ title: 'required' }, 'lines')).toEqual({ title: 'required' });
	});

	it("a store takes the server's errors for the key and drops them like a field's", () => {
		const store = createFormStore(schema, bad);
		store.setServerErrors([{ field: 'lines.1.quantity', message: 'server says no' }]);
		expect(errorsOfKey(store.errors, 'lines')).toEqual({ 'lines.1.quantity': 'server says no' });
		store.setValue('lines', loaded.lines);
		store.errors = { ...withKeyErrors(store.errors, 'lines') };
		expect(store.errors).toEqual({});
	});
});

describe('extraKeysOf', () => {
	const form = (() => {}) as unknown as ResourceExtraKey['form'];
	const key = (name: string): ResourceExtraKey => ({
		key: name,
		label: () => name,
		form,
		summary: String
	});

	it("returns the definition's keys, or none", () => {
		expect(extraKeysOf({ name: 'notes' }, schema)).toEqual([]);
		const keys = [key('lines')];
		expect(extraKeysOf({ name: 'notes', extraKeys: keys }, schema)).toBe(keys);
	});

	it('refuses a key the form already writes', () => {
		for (const name of ['title', 'id', 'version']) {
			expect(() => extraKeysOf({ name: 'notes', extraKeys: [key(name)] }, schema)).toThrow(name);
		}
		expect(() =>
			extraKeysOf({ name: 'notes', extraKeys: [key('lines'), key('lines')] }, schema)
		).toThrow('lines');
	});
});
