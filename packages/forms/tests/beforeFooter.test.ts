// @vitest-environment jsdom
/**
 * `BantoForm`'s `beforeFooter` snippet (Issue #1360): drawn between the fields
 * and the footer row, told when the form is disabled, and absent from the DOM
 * when it is not given.
 */
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { createFormStore } from '../src/store.svelte';
import type { FormSchema } from '../src/types';
import BeforeFooterHarness from './BeforeFooterHarness.svelte';

afterEach(cleanup);

const schema: FormSchema = {
	fields: [{ name: 'title', label: 'Title', type: 'text', required: true }]
};

/** The form's markup without what differs between two mounts (ids, scoped class hashes). */
function shape(form: Element): string {
	const copy = form.cloneNode(true) as Element;
	const comments = document.createNodeIterator(copy, NodeFilter.SHOW_COMMENT);
	for (let node = comments.nextNode(); node; node = comments.nextNode())
		node.parentNode?.removeChild(node);
	return copy.innerHTML
		.replace(/\b(id|for|aria-describedby)="[^"]*"/g, '$1')
		.replace(/svelte-[a-z0-9]+/g, 'svelte');
}

describe('BantoForm beforeFooter', () => {
	it('is drawn between the fields and the footer row', () => {
		const { container } = render(BeforeFooterHarness, {
			schema,
			store: createFormStore(schema),
			withSlot: true
		});
		const form = container.querySelector('form')!;
		const children = [...form.children];
		const extra = screen.getByTestId('extra');
		const at = children.indexOf(extra);
		expect(at).toBeGreaterThan(-1);
		expect(children[at - 1].classList.contains('grid')).toBe(true);
		expect(children[at + 1].classList.contains('footer')).toBe(true);
		expect(extra.dataset.disabled).toBe('false');
	});

	it('is told that the form is disabled (submitting / read-only)', () => {
		render(BeforeFooterHarness, {
			schema,
			store: createFormStore(schema),
			withSlot: true,
			submitting: true
		});
		expect(screen.getByTestId('extra').dataset.disabled).toBe('true');
		expect((screen.getByLabelText('Line') as HTMLInputElement).disabled).toBe(true);
	});

	it('adds nothing to the form when it is not given', () => {
		const without = render(BeforeFooterHarness, { schema, store: createFormStore(schema) });
		const plain = shape(without.container.querySelector('form')!);
		cleanup();
		const withSlot = render(BeforeFooterHarness, {
			schema,
			store: createFormStore(schema),
			withSlot: true
		});
		const form = withSlot.container.querySelector('form')!;
		screen.getByTestId('extra').remove();
		expect(shape(form)).toBe(plain);
		// Fields, footer, announcement: no wrapper for the missing snippet.
		expect([...form.children].map((el) => el.className.replace(/\s*svelte-\S+/g, ''))).toEqual([
			'grid',
			'footer',
			'announcement'
		]);
	});

	it('keeps values outside the schema in the store: dirty by content, sent on submit', () => {
		const store = createFormStore(schema, {
			title: 'A',
			lines: [{ id: 1, quantity: 2 }]
		});
		expect(store.isDirty).toBe(false);
		store.setValue('lines', [{ id: 1, quantity: 3 }]);
		expect(store.isDirty).toBe(true);
		expect(store.submitValues.lines).toEqual([{ id: 1, quantity: 3 }]);
		// A new array with the same content: not a change.
		store.setValue('lines', [{ id: 1, quantity: 2 }]);
		expect(store.isDirty).toBe(false);
	});
});
