// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Wizard } from '../src/index';

afterEach(cleanup);

function props() {
	return {
		steps: [
			{ id: 'input', label: 'Details' },
			{ id: 'review', label: 'Review' }
		],
		current: 'input',
		messages: { progress: 'Import steps', back: 'Back', advance: 'Next' },
		children: createRawSnippet<[string]>((id) => ({
			render: () =>
				id() === 'input' ? '<input aria-label="Name">' : '<input aria-label="Approval">'
		})),
		onadvance: vi.fn(),
		onback: vi.fn()
	};
}

const button = (name: string) => screen.getByRole<HTMLButtonElement>('button', { name });

describe('Wizard', () => {
	it('lets the owner validate before moving, then focuses each new step', async () => {
		const options = props();
		const { rerender } = render(Wizard, options);
		expect(screen.getByRole('list', { name: 'Import steps' })).toBeTruthy();
		expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
		expect(screen.getByRole('heading')).not.toBe(document.activeElement);
		await fireEvent.click(button('Next'));
		expect(options.onadvance).toHaveBeenCalledWith('input');
		await rerender({ error: 'Enter a name' });
		expect(screen.getByRole('alert').textContent).toBe('Enter a name');
		expect(screen.getByLabelText('Name')).toBeTruthy();
		await rerender({ current: 'review', error: null });
		expect(screen.queryByRole('alert')).toBeNull();
		expect(screen.queryByLabelText('Name')).toBeNull();
		expect(screen.getByRole('heading', { name: 'Review' })).toBe(document.activeElement);
		expect(screen.getAllByRole('listitem').map((el) => el.getAttribute('aria-current'))).toEqual([
			null,
			'step'
		]);
		await fireEvent.click(button('Back'));
		expect(options.onback).toHaveBeenCalledWith('review');
		await rerender({ current: 'input' });
		expect(screen.getByRole('heading', { name: 'Details' })).toBe(document.activeElement);
	});
	it('locks editing and both directions during work and never retries automatically', async () => {
		const options = props();
		const { rerender } = render(Wizard, { ...options, current: 'review', busy: true });
		expect(screen.getByLabelText('Approval').matches(':disabled')).toBe(true);
		expect(button('Next').getAttribute('aria-busy')).toBe('true');
		expect(button('Back').disabled).toBe(true);
		await fireEvent.click(button('Next'));
		await fireEvent.click(button('Back'));
		await rerender({ busy: false, error: 'Check the result', disabled: true });
		expect(button('Next').disabled).toBe(true);
		expect(options.onadvance).not.toHaveBeenCalled();
		expect(options.onback).not.toHaveBeenCalled();
		await rerender({ disabled: false, messages: { ...options.messages, advance: 'Retry' } });
		await fireEvent.click(button('Retry'));
		expect(options.onadvance).toHaveBeenCalledExactlyOnceWith('review');
	});
	it('can hide back and mark an explicit final action without submitting a surrounding form', () => {
		const options = props();
		render(Wizard, {
			...options,
			current: 'review',
			onback: undefined,
			danger: true,
			messages: { ...options.messages, advance: 'Apply' }
		});
		expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
		expect(button('Apply').type).toBe('button');
		expect(button('Apply').classList.contains('banto-btn--danger')).toBe(true);
	});
	it('rejects ambiguous or missing steps', () => {
		const options = props();
		expect(() => render(Wizard, { ...options, current: 'unknown' })).toThrow(/unique steps/);
		expect(() =>
			render(Wizard, { ...options, steps: [options.steps[0], options.steps[0]] })
		).toThrow(/unique steps/);
	});
});
