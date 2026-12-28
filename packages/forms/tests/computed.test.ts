// @vitest-environment jsdom
/**
 * Computed fields (Issue #1353): `FieldDef.compute` in the store and the form's
 * DOM, `recalculated` for save conflicts, and the places that do not take it.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import BantoForm from '../src/BantoForm.svelte';
import { createFormDraft } from '../src/draft.svelte';
import { assertFormSchema } from '../src/layout';
import { createFormStore, recalculated } from '../src/store.svelte';
import type { FieldDef, FormSchema } from '../src/types';

afterEach(cleanup);

const product = (values: Record<string, unknown>) =>
	typeof values.quantity === 'number' && typeof values.price === 'number'
		? values.quantity * values.price
		: undefined;

const amount: FieldDef = {
	name: 'amount',
	label: '金額',
	type: 'number',
	readonly: true,
	dependsOn: ['quantity', 'price'],
	compute: product
};

// Listed child first: the order must come from `dependsOn`.
const schema: FormSchema = {
	fields: [
		{
			name: 'total',
			label: '合計',
			type: 'number',
			readonly: true,
			dependsOn: ['amount', 'fee'],
			compute: (v) => Number(v.amount) + Number(v.fee)
		},
		{
			name: 'fee',
			label: '送料',
			type: 'number',
			default: 1,
			dependsOn: ['amount'],
			compute: (v) => (v.amount === '' ? undefined : Number(v.amount) >= 1000 ? 0 : 500)
		},
		amount,
		{ name: 'quantity', label: '数量', type: 'number' },
		{ name: 'price', label: '単価', type: 'number' }
	]
};

const loaded = { quantity: 2, price: 100, amount: 999, fee: 7, total: 5 };

describe('FormStore with compute', () => {
	it('computes along the chain when a parent changes', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('quantity', 3);
		expect(store.values).toMatchObject({ amount: 300, fee: 500, total: 800 });
	});

	it('keeps a hand-edited suggestion until its parent changes', () => {
		const store = createFormStore(schema, loaded);
		store.setValue('fee', 42);
		expect(store.values).toMatchObject({ amount: 999, fee: 42, total: 1041 });
		// The same value again is not a change.
		store.setValue('quantity', 2);
		expect(store.values).toMatchObject({ amount: 999, fee: 42 });
		store.setValue('price', 600);
		expect(store.values).toMatchObject({ amount: 1200, fee: 0, total: 1200 });
	});

	it.each([undefined, NaN, Infinity, -Infinity])('empties the field for %s', (result) => {
		const store = createFormStore(
			{
				fields: [
					{ name: 'a', label: 'a', type: 'number' },
					{ name: 'n', label: 'n', type: 'number', dependsOn: ['a'], compute: () => result },
					{ name: 'd', label: 'd', type: 'date', dependsOn: ['a'], compute: () => result }
				]
			},
			{ n: 1, d: '2026-01-01' }
		);
		store.setValue('a', 1);
		expect(store.values).toMatchObject({ n: '', d: null });
	});

	it('empties a computed choice the field does not offer', () => {
		const options = [
			{ value: 'x', label: 'X' },
			{ value: 'y', label: 'Y' }
		];
		const store = createFormStore({
			fields: [
				{ name: 'a', label: 'a', type: 'text' },
				{ name: 's', label: 's', type: 'select', options, dependsOn: ['a'], compute: (v) => v.a },
				{
					name: 'm',
					label: 'm',
					type: 'multiselect',
					options,
					dependsOn: ['a'],
					compute: (v) => [v.a, 'y']
				}
			]
		});
		store.setValue('a', 'x');
		expect(store.values).toMatchObject({ s: 'x', m: ['x', 'y'] });
		store.setValue('a', 'z');
		expect(store.values).toMatchObject({ s: '', m: ['y'] });
	});

	it('computes on opening only the fields whose key is not given, over the default', () => {
		const fresh = createFormStore(schema);
		expect(fresh.values).toMatchObject({ amount: '', fee: '', total: 0 });
		expect(fresh.isDirty).toBe(false);

		const partial = createFormStore(schema, { quantity: 2, price: 100 });
		expect(partial.values).toMatchObject({ amount: 200, fee: 500, total: 700 });
		expect(partial.isDirty).toBe(false);

		expect(createFormStore(schema, loaded).values).toEqual(loaded);
		expect(createFormStore(schema, { ...loaded, amount: undefined }).values.amount).toBeUndefined();
	});

	it('does the same on reset, and nothing on assignment or markClean', () => {
		const store = createFormStore(schema, loaded);
		store.reset({ quantity: 4, price: 100 });
		expect(store.values).toMatchObject({ amount: 400, fee: 500, total: 900 });
		expect(store.isDirty).toBe(false);
		store.reset(loaded);
		expect(store.values).toEqual(loaded);
		store.values = { ...store.values, quantity: 50 };
		store.markClean();
		expect(store.values).toMatchObject({ amount: 999, total: 5 });
	});

	it('clears the error of a field it changes, without touching it', () => {
		const store = createFormStore(schema, loaded);
		store.setServerErrors([
			{ field: 'amount', message: 'no' },
			{ field: 'total', message: 'no' },
			{ field: 'price', message: 'stays' }
		]);
		store.setValue('quantity', 3);
		expect(store.errors).toEqual({ price: 'stays' });
		expect(store.touched).toEqual({});
	});

	it('computes a hidden field and leaves it out of the submit values', () => {
		const store = createFormStore({
			fields: [
				{ name: 'a', label: 'a', type: 'number' },
				{
					name: 'b',
					label: 'b',
					type: 'number',
					visibleWhen: () => false,
					dependsOn: ['a'],
					compute: (v) => Number(v.a) * 2
				}
			]
		});
		store.setValue('a', 4);
		expect(store.values.b).toBe(8);
		expect(store.submitValues).toEqual({ a: 4 });
	});
});

describe('the schema check with compute', () => {
	it.each([undefined, []])('throws for dependsOn %s', (dependsOn) => {
		expect(() => assertFormSchema({ fields: [{ ...amount, dependsOn }] })).toThrow(/dependsOn/);
	});

	it('is not taken by a FormDraft', () => {
		const fields: FieldDef[] = [{ ...amount, dependsOn: undefined }];
		expect(() => createFormDraft({ key: 'computed', schema: { fields } })).toThrow(/compute/);
	});
});

describe('recalculated', () => {
	const saved = { quantity: 2, price: 100, amount: 222, fee: 7, total: 333 };

	it('takes the saved values while the parents are the same', () => {
		const values = { ...saved, amount: 1, total: 2 };
		expect(recalculated(schema, values, saved)).toEqual(saved);
		expect(values.amount).toBe(1);
	});

	it('computes along the chain where a parent differs, leaving suggestions', () => {
		expect(recalculated(schema, { ...saved, quantity: 5 }, saved)).toEqual({
			...saved,
			quantity: 5,
			amount: 500,
			total: 507
		});
		// Only the suggestion differs: the total follows it, the amount does not.
		expect(recalculated(schema, { ...saved, fee: 9 }, saved)).toMatchObject({
			amount: 222,
			fee: 9,
			total: 231
		});
	});

	it('computes a field the saved record does not have', () => {
		const { amount: _amount, ...record } = saved;
		expect(recalculated(schema, { ...record }, record).amount).toBe(200);
	});
});

describe('BantoForm with compute', () => {
	it('shows the computed value as the inputs are typed', async () => {
		const store = createFormStore(schema);
		render(BantoForm, { schema, store, onSubmit: vi.fn() });
		const input = (name: RegExp) => screen.getByLabelText(name) as HTMLInputElement;
		await fireEvent.input(input(/数量/), { target: { value: '3' } });
		await fireEvent.input(input(/単価/), { target: { value: '500' } });
		flushSync();
		expect(input(/金額/).value).toBe('1500');
		expect(input(/金額/).readOnly).toBe(true);
		expect(input(/送料/).value).toBe('0');
		await fireEvent.input(input(/数量/), { target: { value: '' } });
		flushSync();
		expect(input(/金額/).value).toBe('');
	});
});
