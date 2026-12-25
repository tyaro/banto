// @vitest-environment jsdom
/**
 * `DraftDateField` commits on a programmatic `change` (#1310): a touch keypad
 * writes the text box and dispatches `input` then `change` while focus stays.
 * The events here are dispatched the same way (`isTrusted` false).
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import DateInput from '../../ui/src/DateInput.svelte';
import DateTimeInput from '../../ui/src/DateTimeInput.svelte';
import TimeInput from '../../ui/src/TimeInput.svelte';
import { createFormDraft } from '../src/draft.svelte';
import type { FieldInputs } from '../src/fieldInputs';
import DraftDateField from '../src/fields/DraftDateField.svelte';
import type { FieldDef } from '../src/types';
import FieldInputsHarness from './FieldInputsHarness.svelte';
import StubDateInput from './StubDateInput.svelte';

beforeAll(() => {
	const proto = HTMLElement.prototype as unknown as Record<string, () => void>;
	proto.showPopover = function () {};
	proto.hidePopover = function () {};
});

afterEach(cleanup);

const due: FieldDef = { name: 'due', label: 'Due', type: 'date', max: '2026-12-31' };

const kinds: { def: FieldDef; typed: string; value: string; late: string; inputs: FieldInputs }[] =
	[
		{
			def: due,
			typed: '2026-11-07',
			value: '2026-11-07',
			late: '2027/1/2',
			inputs: { date: DateInput }
		},
		{
			def: { name: 'at', label: 'At', type: 'time', max: '18:00' },
			typed: '09:30',
			value: '09:30',
			late: '1900',
			inputs: { time: TimeInput }
		},
		{
			def: { name: 'starts', label: 'Starts', type: 'datetime', max: '2026-12-31T18:00' },
			typed: '2026-11-07T09:30',
			value: '2026-11-07T09:30',
			late: '2027/1/2 9:00',
			inputs: { datetime: DateTimeInput }
		}
	];

function setup(def: FieldDef, inputs?: FieldInputs) {
	const draft = createFormDraft({ key: 'k', schema: { fields: [def] } });
	const onCommit = vi.fn();
	render(FieldInputsHarness, { providedInputs: inputs ?? {}, draft, draftDef: def, onCommit });
	const input = screen.getByLabelText(def.label) as HTMLInputElement;
	const outside = screen.getByRole('button', { name: 'Outside' });
	input.focus();
	return { draft, onCommit, input, outside };
}

/**
 * What the keypad does on confirm (TouchKeysHost): write, `input`, `change` in
 * one task. Not `fireEvent`: it renders between the two events.
 */
function confirm(input: HTMLInputElement, text: string) {
	input.value = text;
	input.dispatchEvent(new Event('input', { bubbles: true }));
	input.dispatchEvent(new Event('change', { bubbles: true }));
	flushSync();
}

function leave(outside: HTMLElement) {
	outside.focus();
	flushSync();
}

async function enter(input: HTMLInputElement) {
	await fireEvent.keyDown(input, { key: 'Enter' });
	flushSync();
}

describe.each(kinds)('DraftDateField $def.type: programmatic change', (kind) => {
	const { def, typed, value, late } = kind;

	describe.each([
		['native', undefined],
		['injected', kind.inputs]
	] as const)('%s input', (_, inputs) => {
		it('commits at once; a following Enter and blur do not notify again', async () => {
			const { draft, onCommit, input, outside } = setup(def, inputs);
			confirm(input, typed);
			expect(draft.values[def.name]).toBe(value);
			expect(draft.raw[def.name]).toBeUndefined();
			await enter(input);
			leave(outside);
			expect(onCommit).toHaveBeenCalledExactlyOnceWith(true);
		});

		it('clearing commits null', () => {
			const { draft, onCommit, input, outside } = setup(def, inputs);
			confirm(input, typed);
			confirm(input, '');
			expect(draft.values[def.name]).toBeNull();
			leave(outside);
			expect(onCommit).toHaveBeenCalledTimes(2);
		});

		it('input alone (typing in progress) does not commit', () => {
			const { draft, onCommit, input } = setup(def, inputs);
			void fireEvent.input(input, { target: { value: typed } });
			flushSync();
			expect(draft.values[def.name]).toBeNull();
			expect(onCommit).not.toHaveBeenCalled();
		});
	});

	// The native input only holds canonical text; lenient text is the injected one's.
	it.each(['blur', 'Enter'])(
		'injected: a refused value is notified once through change then %s',
		async (next) => {
			const { draft, onCommit, input, outside } = setup(def, kind.inputs);
			confirm(input, late);
			expect(onCommit).toHaveBeenCalledExactlyOnceWith(false);
			expect(draft.errors[def.name]).toBeDefined();
			if (next === 'Enter') await enter(input);
			leave(outside);
			expect(onCommit).toHaveBeenCalledExactlyOnceWith(false);
			// The component rewrote the text; the error is still shown.
			expect(draft.errors[def.name]).toBeDefined();
		}
	);
});

describe('DraftDateField: retyping the committed value in another form', () => {
	it.each([
		['date', kinds[0]!, '2026/11/7', '2026-11-07'],
		['time', kinds[1]!, '930', '09:30'],
		['datetime', kinds[2]!, '2026/11/7 9:30', '2026-11-07 09:30']
	] as const)('%s: the confirm shows the canonical text again', (_, kind, retyped, shown) => {
		const { onCommit, input, outside } = setup(kind.def, kind.inputs);
		confirm(input, kind.typed);
		expect(input.value).toBe(shown);
		confirm(input, retyped);
		expect(input.value).toBe(shown);
		leave(outside);
		expect(input.value).toBe(shown);
		expect(onCommit).toHaveBeenCalledTimes(2);
	});
});

describe('DraftDateField: what a change does not commit', () => {
	it('a change after another confirm of the same text (Enter, then change)', async () => {
		const { onCommit, input } = setup(due, { date: DateInput });
		void fireEvent.input(input, { target: { value: '2026/1/2' } });
		flushSync();
		await enter(input);
		void fireEvent.change(input);
		expect(onCommit).toHaveBeenCalledExactlyOnceWith(true);
	});

	it('an edit after a refused confirm is notified again', () => {
		const { onCommit, input, outside } = setup(due, { date: DateInput });
		confirm(input, '2027/1/2');
		void fireEvent.input(input, { target: { value: '2027/1/3' } });
		flushSync();
		leave(outside);
		expect(onCommit).toHaveBeenCalledTimes(2);
	});

	it.each([
		['accepted', '2026/11/7', true],
		['refused', '2027/1/2', false]
	])('another field changing after an %s confirm does not notify again', (_, text, valid) => {
		const { draft, onCommit, input, outside } = setup(due, { date: DateInput });
		onCommit.mockImplementation(() => draft.setValue('other', 'x'));
		confirm(input, text);
		draft.setValue('other', 'y');
		leave(outside);
		expect(onCommit).toHaveBeenCalledExactlyOnceWith(valid);
		expect(!draft.errors.due).toBe(valid);
	});

	it('after discard(), the same refused text typed again is notified', async () => {
		for (const finish of ['enter', 'blur']) {
			const { draft, onCommit, input, outside } = setup(due, { date: DateInput });
			confirm(input, '2027/1/2');
			draft.discard();
			flushSync();
			void fireEvent.input(input, { target: { value: '2027/1/2' } });
			flushSync();
			if (finish === 'enter') await enter(input);
			else leave(outside);
			expect(onCommit.mock.calls, finish).toEqual([[false], [false]]);
			cleanup();
		}
	});

	it('another input inside the injected part', () => {
		const { draft, onCommit, input } = setup(due, { date: StubDateInput });
		const year = document.createElement('input');
		input.after(year);
		void fireEvent.input(input, { target: { value: '2026-11-07' } });
		void fireEvent.change(year);
		expect(draft.values.due).toBeNull();
		expect(onCommit).not.toHaveBeenCalled();
	});

	it("the user's own (trusted) change: the native date input fires it mid-typing", () => {
		const { onCommit, input } = setup(due, { date: StubDateInput });
		// jsdom marks the events of its own activation behaviour as trusted.
		const box = document.createElement('input');
		box.type = 'checkbox';
		box.id = input.id;
		input.after(box);
		let trusted = false;
		box.addEventListener('change', (event) => (trusted = event.isTrusted));
		box.click();
		expect(trusted).toBe(true);
		expect(onCommit).not.toHaveBeenCalled();
	});

	it.each([
		['readonly', { ...due, readonly: true }, false],
		['disabled', due, true]
	])('%s', (_, def, disabled) => {
		for (const input of [undefined, StubDateInput]) {
			const draft = createFormDraft({ key: 'k', schema: { fields: [def] } });
			const onCommit = vi.fn();
			render(DraftDateField, { def, draft, onCommit, disabled, input });
			void fireEvent.change(document.querySelector('input#due')!);
			expect(onCommit).not.toHaveBeenCalled();
			cleanup();
		}
	});
});
