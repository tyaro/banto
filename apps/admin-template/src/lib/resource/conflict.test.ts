import { describe, expect, it } from 'vitest';
import { conflictOf, createInMemoryDataProvider } from '@banto/admin-core';
import { createFormStore, recalculated, type FormSchema } from '@banto/forms';
import { duplicateValues } from './duplicate';
import { editableFieldNames } from './listState';
import {
	conflictFields,
	defaultConflictChoices,
	inputTypedDuringSave,
	keptEditsOverTheirs,
	lockVersionOf,
	resendAgainst,
	updateToSend,
	resolvedValues,
	sameValue
} from './conflict';

// Issue #638: the pure part of the detail form's conflict dialog.
const fields = ['name', 'price', 'stock'];
const base = { id: 1, name: 'tea', price: 100, stock: 10, version: 1 };

describe('conflictFields', () => {
	it('lists only the fields the other person changed, in field order', () => {
		const current = { ...base, price: 120, stock: 3, version: 2 };
		const draft = { ...base, name: 'green tea', stock: 8 };
		expect(conflictFields(fields, base, current, draft)).toEqual([
			{ field: 'price', theirs: 120, mine: 100, mineChanged: false },
			{ field: 'stock', theirs: 3, mine: 8, mineChanged: true }
		]);
	});

	it('is empty when only the version moved', () => {
		expect(conflictFields(fields, base, { ...base, version: 5 }, base)).toEqual([]);
	});

	it('treats missing and null alike', () => {
		expect(sameValue(undefined, null)).toBe(true);
		expect(sameValue(0, '0')).toBe(false);
	});
});

describe('defaultConflictChoices', () => {
	it('keeps mine where I changed the field, theirs where I did not', () => {
		const current = { ...base, price: 120, stock: 3, version: 2 };
		const draft = { ...base, stock: 8 };
		expect(defaultConflictChoices(conflictFields(fields, base, current, draft))).toEqual({
			price: 'theirs',
			stock: 'mine'
		});
	});
});

describe('resolvedValues', () => {
	const current = { ...base, name: 'their tea', price: 120, version: 7 };
	const draft = { ...base, name: 'my tea', price: 90, stock: 4 };
	const conflicts = conflictFields(fields, base, current, draft);

	it('takes each conflicting field from the chosen side and the version from current', () => {
		expect(resolvedValues(draft, current, conflicts, { name: 'theirs', price: 'mine' })).toEqual({
			...draft,
			name: 'their tea',
			price: 90,
			version: 7
		});
	});

	it('defaults a missing choice to mine (overwrite) and keeps my other edits', () => {
		const values = resolvedValues(draft, current, conflicts, {});
		expect(values).toMatchObject({ name: 'my tea', price: 90, stock: 4, version: 7 });
	});

	it('leaves the version alone when current has none', () => {
		const { version: _drop, ...unversioned } = current;
		expect(resolvedValues(draft, unversioned, conflicts, {}).version).toBe(1);
	});
});

describe('keptEditsOverTheirs', () => {
	it('keeps my edits only on fields the other person did not change', () => {
		const current = { ...base, price: 120, version: 2 };
		const draft = { ...base, name: 'green tea', price: 90 };
		expect(keptEditsOverTheirs(fields, base, current, draft)).toEqual({ name: 'green tea' });
	});
});

describe('two clients on one InMemory provider (Issue #638, end to end)', () => {
	it('the second save conflicts, and the chosen values re-sent with current.version win', async () => {
		const provider = createInMemoryDataProvider(
			{ items: { rows: [{ ...base }] } },
			{ latencyMs: 0 }
		);
		type R = Record<string, unknown>;
		// A and B open the same record.
		const loadedA = await provider.getOne<R>('items', 1);
		const loadedB = await provider.getOne<R>('items', 1);
		// A saves price.
		const savedA = await provider.update<R>('items', 1, { ...loadedA, price: 120 });
		expect(savedA.version).toBe(2);
		// B saves name + price against the version it loaded: refused.
		const draftB = { ...loadedB, name: 'green tea', price: 90 };
		const err = await provider.update<R>('items', 1, draftB).catch((e: unknown) => e);
		const conflict = conflictOf(err);
		expect(conflict?.current).toMatchObject({ price: 120, version: 2 });
		const current = conflict!.current!;
		const conflicts = conflictFields(fields, loadedB, current, draftB);
		expect(conflicts.map((c) => c.field)).toEqual(['price']);
		// B keeps A's price: its own name edit (an unconflicted field) still goes.
		const values = resolvedValues(draftB, current, conflicts, { price: 'theirs' });
		const savedB = await provider.update<R>('items', 1, values);
		expect(savedB).toMatchObject({ name: 'green tea', price: 120, version: 3 });
		// A's next save still carries version 2: refused in turn.
		await expect(provider.update<R>('items', 1, { ...savedA, stock: 1 })).rejects.toMatchObject({
			body: { kind: 'conflict' }
		});
		// A delete with a stale version is refused; with the latest it goes.
		await expect(provider.deleteOne('items', 1, { version: 2 })).rejects.toMatchObject({
			body: { kind: 'conflict' }
		});
		await provider.deleteOne('items', 1, { version: 3 });
	});
});

describe('lockVersionOf', () => {
	it('reads a numeric version only', () => {
		expect(lockVersionOf({ version: 3 })).toBe(3);
		expect(lockVersionOf({ version: '3' })).toBeUndefined();
		expect(lockVersionOf(null)).toBeUndefined();
	});
});

describe('inputTypedDuringSave', () => {
	it('returns only the fields typed during the save', () => {
		expect(inputTypedDuringSave({ name: 'a', price: 5 }, { name: 'a', price: 4 }, {})).toEqual({
			price: 5
		});
	});

	it('never returns the lock version (a stale one must not undo the saved version)', () => {
		// version-only conflict -> auto re-send: the store still held version 1
		// while 2 was sent and 3 came back.
		expect(inputTypedDuringSave({ name: 'a', version: 1 }, { name: 'a', version: 2 }, {})).toEqual(
			{}
		);
		expect(inputTypedDuringSave({ name: 'b', version: 1 }, { name: 'a', version: 2 }, {})).toEqual({
			name: 'b'
		});
	});

	it('compares a field that was not sent (hidden) with the record before the save', () => {
		const sent = { quantity: 3 };
		const before = { quantity: 2, price: 100 };
		expect(inputTypedDuringSave({ quantity: 3, price: 100 }, sent, before)).toEqual({});
		expect(inputTypedDuringSave({ quantity: 3, price: 120 }, sent, before)).toEqual({ price: 120 });
	});
});

describe('computed fields in a conflict (#1353)', () => {
	const schema: FormSchema = {
		fields: [
			{ name: 'quantity', label: 'quantity', type: 'number' },
			{ name: 'price', label: 'price', type: 'number' },
			{
				name: 'amount',
				label: 'amount',
				type: 'number',
				readonly: true,
				dependsOn: ['quantity', 'price'],
				compute: (v) => Number(v.quantity) * Number(v.price)
			}
		]
	};
	const names = editableFieldNames(schema);
	const loaded = { quantity: 2, price: 100, amount: 200, version: 1 };

	it('sends the amount of their price and my quantity, and does not list it', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('quantity', 3);
		const draft = store.submitValues;
		const current = { ...loaded, price: 150, amount: 300, version: 2 };
		const conflicts = conflictFields(names, loaded, current, draft);
		expect(conflicts.map((c) => c.field)).toEqual(['price']);
		const chosen = resolvedValues(draft, current, conflicts, { price: 'theirs' });
		const form = { ...store.values, ...chosen };
		expect(resendAgainst(schema, { form, sent: chosen, base: loaded, current }).sent).toEqual({
			quantity: 3,
			price: 150,
			amount: 450,
			version: 2
		});
		// "Take theirs" keeps my quantity on their record.
		const kept = keptEditsOverTheirs(names, loaded, current, draft);
		expect(recalculated(schema, { ...current, ...kept }, current).amount).toBe(450);
	});

	it('keeps an amount only the other person changed', () => {
		const current = { ...loaded, amount: 180, version: 2 };
		expect(conflictFields(names, loaded, current, loaded)).toEqual([]);
		const chosen = resolvedValues(loaded, current, [], {});
		const args = { form: loaded, sent: chosen, base: loaded, current };
		expect(resendAgainst(schema, args).sent.amount).toBe(180);
	});

	/** The price as a field the user does not edit: hidden, `readonly`, or both. */
	const withPrice = (extra: Partial<FormSchema['fields'][number]>): FormSchema => ({
		fields: schema.fields.map((f) => (f.name === 'price' ? { ...f, ...extra } : f))
	});
	const hidden = { visibleWhen: () => false };

	it.each([
		['hidden and readonly', { ...hidden, readonly: true }],
		['readonly', { readonly: true }]
	])('re-sends without a dialog on their price when it is %s', (_, extra) => {
		const s = withPrice(extra);
		const store = createFormStore(s, loaded);
		store.setValue('quantity', 3);
		const draft = store.submitValues;
		const current = { ...loaded, price: 150, amount: 300, version: 2 };
		expect(conflictFields(editableFieldNames(s), loaded, current, draft)).toEqual([]);
		const sent = resolvedValues(draft, current, [], {});
		const result = resendAgainst(s, { form: store.values, sent, base: loaded, current });
		expect(result.sent).toMatchObject({ quantity: 3, amount: 450 });
		expect('price' in result.sent).toBe(!('visibleWhen' in extra));
		expect(result.form).toMatchObject({ quantity: 3, price: 150, amount: 450 });
	});

	it('uses their hidden price for the chosen values, and when mine is kept', () => {
		const s = withPrice(hidden);
		const store = createFormStore(s, loaded);
		store.setValue('quantity', 3);
		const draft = store.submitValues;
		const current = { quantity: 5, price: 150, amount: 750, version: 2 };
		const conflicts = conflictFields(editableFieldNames(s), loaded, current, draft);
		for (const [choice, quantity] of [
			['mine', 3],
			['theirs', 5]
		] as const) {
			const sent = resolvedValues(draft, current, conflicts, { quantity: choice, price: 'mine' });
			const form = { ...store.values, ...sent };
			const result = resendAgainst(s, { form, sent, base: loaded, current });
			const amount = quantity * 150;
			expect(result.sent).toEqual({ quantity, amount, version: 2 });
			expect(result.form).toMatchObject({ quantity, price: 150, amount });
		}
		// "Take theirs" must not blank the hidden price.
		const kept = keptEditsOverTheirs(['price'], loaded, { ...loaded, quantity: 5 }, draft);
		expect(kept).toStrictEqual({});
	});

	it('sends the amount of the price the server keeps, not of one typed and then hidden', () => {
		const s = withPrice(hidden);
		const form = { ...loaded, quantity: 3, price: 120, amount: 360 };
		const current = { ...loaded, price: 150, amount: 300, version: 2 };
		const sent = { quantity: 3, amount: 360, version: 2 };
		const result = resendAgainst(s, { form, sent, base: loaded, current });
		expect(result.sent.amount).toBe(450);
		// The typed price stays in the form as unsaved input.
		expect(result.form).toMatchObject({ price: 120, amount: 360 });
	});

	it('does the same on a plain update, and keeps the typed price unsaved after it', () => {
		const s: FormSchema = {
			fields: [
				{ name: 'free', label: 'free', type: 'checkbox' },
				...withPrice({ visibleWhen: (v) => !v.free }).fields
			]
		};
		const base = { free: false, ...loaded };
		const store = createFormStore(s, base);
		store.setValue('price', 120);
		store.setValue('quantity', 3);
		const shown = store.submitValues;
		expect(updateToSend(s, { form: store.values, sent: shown, base })).toBe(shown);
		store.setValue('free', true);
		const sent = updateToSend(s, { form: store.values, sent: store.submitValues, base });
		expect(sent).toStrictEqual({ free: true, quantity: 3, amount: 300, version: 1 });
		const saved = { ...base, ...sent, version: 2 };
		const typed = inputTypedDuringSave(store.values, sent, base);
		const after = recalculated(s, { ...saved, ...typed }, saved);
		expect(after).toMatchObject({ price: 120, amount: 360 });
	});

	it('sends a plain update as it is when only a client-only input is hidden', () => {
		const s = withPrice(hidden);
		const { price: _price, ...base } = loaded;
		const store = createFormStore(s, { ...base, price: 120 });
		store.setValue('quantity', 3);
		const sent = store.submitValues;
		expect(updateToSend(s, { form: store.values, sent, base })).toBe(sent);
		expect(sent.amount).toBe(360);
	});

	it('reads an input the record does not have from the form', () => {
		const { price: _price, ...record } = loaded;
		const form = { ...loaded, quantity: 3, amount: 300 };
		const sent = { quantity: 3, amount: 300, version: 1 };
		const result = resendAgainst(schema, { form, sent, base: record, current: record });
		expect(result.sent.amount).toBe(300);
	});

	it('keeps typing during a save on top of a hidden price the server changed', () => {
		const s = withPrice(hidden);
		const sent = { quantity: 2, amount: 200 };
		for (const row of [{ price: 150, amount: 300 }, {}]) {
			const saved: Record<string, unknown> = { ...loaded, ...sent, ...row };
			const form = { ...loaded, quantity: 7, amount: 700 };
			const typed = inputTypedDuringSave(form, sent, loaded);
			expect(typed).toEqual({ quantity: 7, amount: 700 });
			const shown = recalculated(s, { ...saved, ...typed }, saved);
			expect(shown.amount).toBe(7 * Number(saved.price));
		}
	});

	it('computes the amount of a duplicate and leaves the record untouched on edit', () => {
		const source = { ...loaded, amount: 999 };
		const copy = createFormStore(schema, duplicateValues(schema, source, true));
		expect(copy.values.amount).toBe(200);
		expect(copy.isDirty).toBe(false);
		expect(createFormStore(schema, source).values.amount).toBe(999);
	});
});
