// @vitest-environment jsdom
/**
 * Dependent choices (Issue #1353): `dependsOn` / `optionsFor` in the store,
 * the form's DOM, a reference field, and the places that do not take them.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import BantoForm from '../src/BantoForm.svelte';
import { createFormDraft } from '../src/draft.svelte';
import { assertFormSchema, optionsOf } from '../src/layout';
import { createFormStore } from '../src/store.svelte';
import type { FieldDef, FieldOption, FormSchema, ReferenceOption } from '../src/types';

type PopoverElement = HTMLElement & { showPopover(): void; hidePopover(): void };

beforeAll(() => {
	const proto = HTMLElement.prototype as unknown as PopoverElement;
	proto.showPopover = function (this: HTMLElement) {
		this.style.display = 'block';
	};
	proto.hidePopover = function () {};
});
afterEach(cleanup);

async function settled(): Promise<void> {
	await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

const subs = [
	{ group: 'a', value: 1, label: '一' },
	{ group: 'a', value: 2, label: '二' },
	{ group: 'b', value: 2, label: '二' },
	{ group: 'b', value: 3, label: '三' }
];
const unique = (list: FieldOption[]) => [...new Map(list.map((o) => [o.value, o])).values()];
const choices = (values: Record<string, unknown>) => subs.filter((s) => s.group === values.group);

const group: FieldDef = {
	name: 'group',
	label: '大分類',
	type: 'select',
	options: [
		{ value: 'a', label: 'A' },
		{ value: 'b', label: 'B' }
	]
};

function choiceField(name: string, type: 'select' | 'radio' | 'multiselect'): FieldDef {
	return {
		name,
		label: name,
		type,
		dependsOn: ['group'],
		options: unique(subs),
		optionsFor: choices
	};
}

const schema: FormSchema = {
	fields: [
		group,
		choiceField('sub', 'select'),
		choiceField('pick', 'radio'),
		choiceField('many', 'multiselect'),
		{ name: 'memo', label: 'memo', type: 'text' }
	]
};

const start = { group: 'a', sub: 1, pick: 2, many: [1, 2] };

describe('FormStore with dependsOn', () => {
	it('keeps a value still offered, empties the rest, and trims a multiselect', () => {
		const store = createFormStore(schema, start);
		store.setValue('group', 'b');
		expect(store.values.sub).toBe('');
		expect(store.values.pick).toBe(2);
		expect(store.values.many).toEqual([2]);
		expect(store.isDirty).toBe(true);
	});

	it('compares the type too: the string of a number both parents offer is emptied', () => {
		const kept = createFormStore(schema, { ...start, sub: 2 });
		kept.setValue('group', 'b');
		expect(kept.values.sub).toBe(2);
		const emptied = createFormStore(schema, { ...start, sub: '2' });
		emptied.setValue('group', 'b');
		expect(emptied.values.sub).toBe('');
	});

	it('works down a chain, whatever the field order, and empties each type', () => {
		const chain: FormSchema = {
			fields: [
				{ name: 'grandchild', label: 'g', type: 'reference', dependsOn: ['child'] },
				{ name: 'date', label: 'd', type: 'date', dependsOn: ['child'] },
				{ name: 'flag', label: 'f', type: 'checkbox', dependsOn: ['child'] },
				{ name: 'text', label: 't', type: 'text', dependsOn: ['child'], default: 'x' },
				{
					name: 'fixed',
					label: 'x',
					type: 'radio',
					dependsOn: ['child'],
					options: [{ value: 'y', label: 'y' }]
				},
				choiceField('child', 'select'),
				{ ...group }
			]
		};
		const store = createFormStore(chain, {
			group: 'a',
			child: 1,
			grandchild: 9,
			date: '2026-01-01',
			flag: true,
			text: 'typed',
			fixed: 'y'
		});
		store.setValue('group', 'b');
		expect(store.values).toEqual({
			group: 'b',
			child: '',
			grandchild: null,
			date: null,
			flag: false,
			text: '',
			// No `optionsFor`: a value in `options` stays.
			fixed: 'y'
		});
	});

	it('leaves a grandchild alone when the child stays', () => {
		const chain: FormSchema = {
			fields: [
				group,
				choiceField('child', 'select'),
				{ name: 'grandchild', label: 'g', type: 'reference', dependsOn: ['child'] }
			]
		};
		const store = createFormStore(chain, { group: 'a', child: 2, grandchild: 9 });
		store.setValue('group', 'b');
		expect(store.values).toEqual({ group: 'b', child: 2, grandchild: 9 });
	});

	it('empties hidden and readonly dependents too', () => {
		const store = createFormStore(
			{
				fields: [
					group,
					{ ...choiceField('hidden', 'select'), visibleWhen: () => false },
					{ ...choiceField('locked', 'select'), readonly: true }
				]
			},
			{ group: 'a', hidden: 1, locked: 1 }
		);
		store.setValue('group', 'b');
		expect(store.values).toMatchObject({ hidden: '', locked: '' });
	});

	it('does nothing when the same value is set again', () => {
		const many: FormSchema = {
			fields: [
				{ name: 'tags', label: 't', type: 'multiselect', options: [{ value: 1, label: '1' }] },
				{ name: 'note', label: 'n', type: 'text', dependsOn: ['tags'] },
				group,
				choiceField('sub', 'select')
			]
		};
		const store = createFormStore(many, { tags: [1], note: 'keep', group: 'a', sub: 3 });
		store.setValue('tags', [1]);
		store.setValue('group', 'a');
		expect(store.values).toMatchObject({ note: 'keep', sub: 3 });
		expect(store.isDirty).toBe(false);
		store.setValue('tags', []);
		expect(store.values.note).toBe('');
	});

	it('changes nothing on load, reset, markClean or direct assignment', () => {
		const stale = { group: 'a', sub: 3, pick: 3, many: [3] };
		const store = createFormStore(schema, stale);
		expect(store.values).toMatchObject(stale);
		store.reset(stale);
		store.markClean();
		expect(store.values).toMatchObject(stale);
		expect(store.errors).toEqual({});
		store.values = { ...store.values, group: 'b', sub: 1 };
		expect(store.values).toMatchObject({ sub: 1, many: [3] });
	});

	it('drops the error of an emptied field only, without touching or validating', () => {
		const store = createFormStore(
			{
				fields: [
					group,
					{ ...choiceField('sub', 'select'), required: true },
					{ ...choiceField('pick', 'radio'), required: true }
				]
			},
			{ group: 'a', sub: 1, pick: 2 }
		);
		store.setServerErrors([
			{ field: 'sub', message: 'bad sub' },
			{ field: 'pick', message: 'bad pick' }
		]);
		store.setValue('group', 'b');
		expect(store.errors).toEqual({ pick: 'bad pick' });
		expect(store.touched).toEqual({});
	});
});

describe('the schema check', () => {
	const of = (...fields: FieldDef[]) => ({ fields });
	const text = (name: string, dependsOn: string[]): FieldDef => ({
		name,
		label: name,
		type: 'text',
		dependsOn
	});

	it('throws for an unknown name, itself, a cycle and a file field', () => {
		expect(() => createFormStore(of(text('a', ['nope'])))).toThrow(/'nope', which no field has/);
		expect(() => assertFormSchema(of(text('a', ['a'])))).toThrow(/cycle \(a -> a\)/);
		expect(() => assertFormSchema(of(text('a', ['b']), text('b', ['a'])))).toThrow(
			/cycle \(a -> b -> a\)/
		);
		const file: FieldDef = {
			name: 'f',
			label: 'f',
			type: 'file',
			dependsOn: ['a'],
			file: { resource: 'r', client: {} as never }
		};
		expect(() => assertFormSchema(of(text('a', []), file))).toThrow(/takes no `dependsOn`/);
	});

	it('a FormDraft takes neither dependsOn nor optionsFor', () => {
		expect(() => createFormDraft({ key: 'k', schema })).toThrow(/does not take `dependsOn`/);
		expect(() =>
			createFormDraft({
				key: 'k',
				schema: of({ name: 's', label: 's', type: 'select', optionsFor: () => [] })
			})
		).toThrow(/optionsFor/);
	});

	it('optionsOf solves the choices', () => {
		expect(optionsOf(choiceField('s', 'select'), { group: 'b' }).map((o) => o.value)).toEqual([
			2, 3
		]);
		expect(optionsOf(group, {})).toBe(group.options);
	});
});

describe('BantoForm with dependsOn', () => {
	const mount = (initial: Record<string, unknown>) => {
		const store = createFormStore(schema, initial);
		render(BantoForm, { schema, store, onSubmit: vi.fn() });
		return store;
	};
	const sub = () => screen.getByLabelText('sub') as HTMLSelectElement;
	const shown = () => sub().selectedOptions[0]?.textContent?.trim() ?? null;
	const offered = () => [...sub().options].slice(1).map((o) => o.value);

	it('swaps the choices and shows what the store holds, keeping the number type', async () => {
		const store = mount(start);
		await settled();
		expect([offered(), shown()]).toEqual([['1', '2'], '一']);

		await fireEvent.change(screen.getByLabelText('大分類'), { target: { value: 'b' } });
		await settled();
		expect(offered()).toEqual(['2', '3']);
		expect(sub().value).toBe('');
		expect(shown()).toBe('選択してください');
		expect(screen.queryAllByRole('radio').map((r) => (r as HTMLInputElement).checked)).toEqual([
			true,
			false
		]);

		await fireEvent.change(sub(), { target: { value: '3' } });
		expect(store.values.sub).toBe(3);

		// A kept value moves to another position and stays selected.
		store.setValue('sub', 2);
		store.setValue('group', 'a');
		await settled();
		expect([store.values.sub, sub().value, shown()]).toEqual([2, '2', '二']);
	});

	it('shows no other choice for a stored value that is not offered', async () => {
		const store = mount({ group: 'a', sub: 3 });
		await settled();
		expect([store.values.sub, sub().selectedIndex]).toEqual([3, -1]);
		store.values = { ...store.values, group: 'b' };
		await settled();
		expect([sub().value, shown()]).toEqual(['3', '三']);
		store.values = { ...store.values, group: 'a' };
		await settled();
		expect([store.values.sub, sub().selectedIndex]).toEqual([3, -1]);
	});

	it('keeps the controls and the focus while another field is typed in', async () => {
		mount(start);
		await settled();
		const option = sub().options[1];
		const radio = screen.getAllByRole('radio')[0];
		const memo = screen.getByLabelText('memo');
		memo.focus();
		await fireEvent.input(memo, { target: { value: 'x' } });
		await settled();
		expect(sub().options[1]).toBe(option);
		expect(screen.getAllByRole('radio')[0]).toBe(radio);
		expect(document.activeElement).toBe(memo);
	});
});

describe('a reference that depends on another field', () => {
	const people: Record<string, ReferenceOption[]> = {
		a: [{ value: 1, label: '青木' }],
		b: [{ value: 2, label: '馬場' }]
	};
	const mount = (search: NonNullable<FieldDef['search']>) => {
		const referenced: FormSchema = {
			fields: [
				group,
				{ name: 'owner', label: 'owner', type: 'reference', dependsOn: ['group'], search }
			]
		};
		const store = createFormStore(referenced, { group: 'a' });
		render(BantoForm, { schema: referenced, store, onSubmit: vi.fn() });
		return store;
	};
	const box = () => screen.getByRole('combobox', { name: 'owner' });
	const texts = () =>
		screen.queryAllByRole('option', { name: /青木|馬場/ }).map((o) => o.textContent?.trim());

	it('gets the values, and searches again when the parent is set from code', async () => {
		const search = vi.fn(async (_q: string, _s: AbortSignal, values?: Record<string, unknown>) => [
			...people[String(values?.group)]
		]);
		const store = mount(search);
		box().focus();
		await fireEvent.keyDown(box(), { key: 'ArrowDown' });
		await settled();
		expect(texts()).toEqual(['青木']);

		store.setValue('group', 'b');
		await settled();
		expect(texts()).toEqual(['馬場']);
		expect(search).toHaveBeenCalledTimes(2);
	});

	it('drops the late answer of the old parent', async () => {
		const answers: Array<(options: ReferenceOption[]) => void> = [];
		const signals: AbortSignal[] = [];
		const store = mount((_q, signal) => {
			signals.push(signal);
			return new Promise((resolve) => answers.push(resolve));
		});
		box().focus();
		await fireEvent.keyDown(box(), { key: 'ArrowDown' });
		store.setValue('group', 'b');
		await settled();
		expect(signals[0].aborted).toBe(true);
		answers[0](people.a);
		await settled();
		expect(texts()).toEqual([]);
		answers[1](people.b);
		await settled();
		expect(texts()).toEqual(['馬場']);
	});
});
