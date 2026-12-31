// @vitest-environment jsdom
/**
 * BantoForm when a submit stops on errors (Issue #1349): focus on the first
 * invalid field in display order, `aria-required`, the error as the control's
 * description and the count read from a polite live region.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import BantoForm from '../src/BantoForm.svelte';
import { createFormStore } from '../src/store.svelte';
import type { FieldDef, FormSchema } from '../src/types';
import StubDateInput from './StubDateInput.svelte';

beforeEach(() => {
	vi.useFakeTimers();
});
afterEach(() => {
	cleanup();
	vi.useRealTimers();
});

const option = [{ value: 'a', label: 'A' }];
const client = { list: async () => [], upload: vi.fn(), remove: vi.fn() };

/** One required field of each type. */
const typed: Record<string, Partial<FieldDef>> = {
	text: { type: 'text' },
	textarea: { type: 'textarea' },
	number: { type: 'number' },
	password: { type: 'password' },
	select: { type: 'select', options: option },
	radio: { type: 'radio', options: option },
	multiselect: { type: 'multiselect', options: option },
	checkbox: { type: 'checkbox', validate: (v) => (v ? null : '必須項目です') },
	date: { type: 'date' },
	time: { type: 'time' },
	datetime: { type: 'datetime' },
	reference: { type: 'reference', search: async () => [], resolve: async () => null },
	file: { type: 'file', file: { client, resource: 'items' } as never }
};

function schemaOf(...names: string[]): FormSchema {
	return {
		fields: names.map((name) => ({
			name,
			label: name,
			required: true,
			...typed[name]
		})) as FieldDef[]
	};
}

async function submit() {
	await fireEvent.click(screen.getByRole('button', { name: '保存' }));
	await vi.advanceTimersByTimeAsync(200);
}

const fieldOf = (container: HTMLElement, name: string) =>
	container.querySelector<HTMLElement>(`[data-field="${name}"]`)!;
const controlOf = (container: HTMLElement, name: string) =>
	fieldOf(container, name).querySelector<HTMLElement>('input:not([hidden]), select, textarea') ??
	fieldOf(container, name).querySelector<HTMLElement>('button')!;
const live = (container: HTMLElement) =>
	container.querySelector('[data-form-announcement]')!.textContent!.trim();

describe('BantoForm: a submit that stops on errors (#1349)', () => {
	it.each(Object.keys(typed))('focuses the invalid %s field', async (name) => {
		const schema = schemaOf(name);
		const { container } = render(BantoForm, {
			schema,
			store: createFormStore(schema),
			onSubmit: vi.fn(),
			fileParentId: null
		});
		await submit();
		const control = controlOf(container, name);
		expect(document.activeElement).toBe(control);
		// The error is the description of the control, or of its group.
		const error = fieldOf(container, name).querySelector('p.error')!;
		const described = control.closest('[aria-describedby]')!;
		expect(described.getAttribute('aria-describedby')!.split(' ')).toContain(error.id);
	});

	it('takes the first invalid field in display order, not in schema order', async () => {
		const schema: FormSchema = {
			sections: [
				{ id: 'one', title: '1' },
				{ id: 'two', title: '2' }
			],
			fields: [
				{ name: 'later', label: 'later', type: 'text', required: true, section: 'two' },
				{ name: 'first', label: 'first', type: 'text', required: true, section: 'one' }
			]
		};
		const { container } = render(BantoForm, {
			schema,
			store: createFormStore(schema),
			onSubmit: vi.fn()
		});
		await submit();
		expect(document.activeElement).toBe(controlOf(container, 'first'));
	});

	it('passes over a disabled control, and throws nothing when none can be focused', async () => {
		const schema: FormSchema = {
			fields: [
				{ name: 'fixed', label: 'fixed', type: 'select', readonly: true, required: true },
				{ name: 'name', label: 'name', type: 'text', required: true }
			]
		};
		const { container, unmount } = render(BantoForm, {
			schema,
			store: createFormStore(schema),
			onSubmit: vi.fn()
		});
		await submit();
		expect(document.activeElement).toBe(controlOf(container, 'name'));
		unmount();

		const only: FormSchema = { fields: [schema.fields[0]] };
		const second = render(BantoForm, {
			schema: only,
			store: createFormStore(only),
			onSubmit: vi.fn()
		});
		await submit();
		expect(live(second.container)).toBe('入力内容の誤りが1件あります');
	});

	it('focuses the text box of an injected input', async () => {
		const schema = schemaOf('date');
		render(BantoForm, {
			schema,
			store: createFormStore(schema),
			onSubmit: vi.fn(),
			fieldInputs: { date: StubDateInput }
		});
		expect(screen.getByTestId('stub-date').getAttribute('aria-required')).toBe('true');
		await submit();
		expect(document.activeElement).toBe(screen.getByTestId('stub-date'));
	});

	it('marks required controls with aria-required, never the native required', () => {
		const schema = schemaOf(...Object.keys(typed));
		const { container } = render(BantoForm, {
			schema,
			store: createFormStore(schema),
			onSubmit: vi.fn()
		});
		expect(container.querySelector('[required]')).toBeNull();
		for (const name of Object.keys(typed)) {
			const field = fieldOf(container, name);
			if (name === 'multiselect' || name === 'file') {
				// A group and a button take no `aria-required`: the group says it in words.
				expect(field.querySelector('[aria-required]')).toBeNull();
				const ids = field.querySelector('fieldset')!.getAttribute('aria-describedby')!;
				expect(document.getElementById(ids.split(' ')[0])!.textContent).toBe('入力必須');
			} else if (name === 'checkbox') {
				// Unchecked is a valid value of a required checkbox (see the next test).
				expect(field.querySelector('[aria-required]')).toBeNull();
			} else {
				expect(field.querySelectorAll('[aria-required="true"]')).toHaveLength(1);
			}
		}
	});

	// NVDA does not read the description of a plain `group`: the control the
	// focus moves to has to carry it (#1349).
	it.each(['multiselect', 'file'] as const)(
		'says required, help and error on the first control of a %s',
		async (type) => {
			const schema = schemaOf(type);
			schema.fields[0].help = 'ヘルプ';
			if (type === 'multiselect') {
				schema.fields[0].options = [
					{ value: 'a', label: 'A' },
					{ value: 'b', label: 'B' }
				];
			}
			const { container } = render(BantoForm, {
				schema,
				store: createFormStore(schema),
				onSubmit: vi.fn()
			});
			const said = (element: Element) =>
				(element.getAttribute('aria-describedby') ?? '')
					.split(' ')
					.map((id) => document.getElementById(id)?.textContent?.trim());
			const first = fieldOf(container, type).querySelector(
				'input[type="checkbox"], button.choose'
			)!;
			expect(said(first).slice(0, 2)).toEqual(['入力必須', 'ヘルプ']);
			await submit();
			expect(document.activeElement).toBe(first);
			expect(said(first)).toEqual(['入力必須', 'ヘルプ', '必須項目です']);
			// Not repeated on the other choices.
			expect(
				[...fieldOf(container, type).querySelectorAll('input[type="checkbox"]')].map((box) =>
					box.hasAttribute('aria-describedby')
				)
			).toEqual(type === 'multiselect' ? [true, false] : []);
		}
	);

	it('submits a required checkbox left unchecked, and does not call it required', async () => {
		const schema: FormSchema = {
			fields: [{ name: 'active', label: 'active', type: 'checkbox', required: true }]
		};
		const onSubmit = vi.fn();
		render(BantoForm, { schema, store: createFormStore(schema, { active: false }), onSubmit });
		expect(screen.getByRole('checkbox').hasAttribute('aria-required')).toBe(false);
		await submit();
		expect(onSubmit).toHaveBeenCalledWith({ active: false });
	});

	it('does not read a count that was fixed before it is read', async () => {
		const schema = schemaOf('text', 'number');
		const store = createFormStore(schema);
		const { container } = render(BantoForm, { schema, store, onSubmit: vi.fn() });
		await fireEvent.click(screen.getByRole('button', { name: '保存' }));
		store.errors = {};
		await vi.advanceTimersByTimeAsync(200);
		expect(live(container)).toBe('');
	});

	it('keeps error ids apart between two forms', async () => {
		const schema = schemaOf('text');
		const forms = [1, 2].map(() =>
			render(BantoForm, { schema, store: createFormStore(schema), onSubmit: vi.fn() })
		);
		for (const button of screen.getAllByRole('button', { name: '保存' })) {
			await fireEvent.click(button);
		}
		const ids = [...document.querySelectorAll('p.error')].map((p) => p.id);
		expect(new Set(ids).size).toBe(forms.length);
	});

	it('reads the count politely, again on the next failure, and no error is an alert', async () => {
		const schema = schemaOf('text', 'number');
		const { container } = render(BantoForm, {
			schema,
			store: createFormStore(schema),
			onSubmit: vi.fn(),
			formMessages: { invalidCount: (count: number) => `errors: ${count}` }
		});
		const region = container.querySelector('[data-form-announcement]')!;
		expect(region.getAttribute('aria-live')).toBe('polite');
		await submit();
		expect(live(container)).toBe('errors: 2');
		await fireEvent.click(screen.getByRole('button', { name: '保存' }));
		// Emptied first, so the same words are a change again.
		expect(live(container)).toBe('');
		await vi.advanceTimersByTimeAsync(200);
		expect(live(container)).toBe('errors: 2');
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('does the same for field errors the server answers with', async () => {
		const schema = schemaOf('text', 'textarea');
		const store = createFormStore(schema, { text: 'a', textarea: 'b' });
		const { container } = render(BantoForm, {
			schema,
			store,
			onSubmit: async () => {
				store.setServerErrors([{ field: 'textarea', message: 'taken' }]);
			}
		});
		await submit();
		expect(document.activeElement).toBe(controlOf(container, 'textarea'));
		expect(live(container)).toBe('入力内容の誤りが1件あります');
	});

	it('does not pull focus from outside the form when the answer arrives late', async () => {
		const schema = schemaOf('text');
		const store = createFormStore(schema, { text: 'a' });
		const outside = document.body.appendChild(document.createElement('button'));
		render(BantoForm, {
			schema,
			store,
			onSubmit: async () => {
				outside.focus();
				store.setServerErrors([{ field: 'text', message: 'taken' }]);
			}
		});
		await submit();
		expect(document.activeElement).toBe(outside);
		outside.remove();
	});

	it('leaves the values and the dirty state as they were', async () => {
		const schema = schemaOf('text', 'date');
		const store = createFormStore(schema);
		render(BantoForm, { schema, store, onSubmit: vi.fn() });
		const before = JSON.stringify(store.values);
		await submit();
		expect(JSON.stringify(store.values)).toBe(before);
		expect(store.isDirty).toBe(false);
	});
});
