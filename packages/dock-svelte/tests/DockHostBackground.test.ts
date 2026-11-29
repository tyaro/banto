// @vitest-environment jsdom
//
// DockHost's `background` snippet (Issue #1000 "ワークスペースの背景レイヤー"): the app's decoration
// is the rearmost box of the host, hidden from assistive technology and inert (no pointer, no
// focus), and absent when the prop is omitted.
import { cleanup, render } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import DockHostHarness from './DockHostHarness.svelte';
import { createDockState } from '../src/state.svelte';
import type { DockLayout } from '../src/types';

beforeAll(() => {
	globalThis.ResizeObserver = class {
		observe() {}
		unobserve() {}
		disconnect() {}
	} as unknown as typeof ResizeObserver;
});

afterEach(cleanup);

const layout = (): DockLayout => ({
	version: 4,
	floating: [{ id: 'f', title: 'F', x: 20, y: 20, width: 200, height: 120, open: true }],
	docked: { type: 'panel', id: 'a', title: 'A' }
});

const decoration = createRawSnippet(() => ({
	render: () => '<div data-testid="decoration"><button type="button">never reached</button></div>'
}));

describe('DockHost background', () => {
	it('renders no background box when the prop is omitted', () => {
		const { container } = render(DockHostHarness, { dock: createDockState(layout()) });
		expect(container.querySelector('[data-dock-background]')).toBeNull();
	});

	it('renders the snippet first in the host, aria-hidden and inert', () => {
		const { container } = render(DockHostHarness, {
			dock: createDockState(layout()),
			background: decoration
		});
		const host = container.querySelector('[data-dock-host]')!;
		const box = container.querySelector<HTMLElement>('[data-dock-background]')!;
		expect(box).not.toBeNull();
		// Below every other layer: the layers are all positioned, so DOM order is paint order.
		expect(host.firstElementChild).toBe(box);
		expect(box.getAttribute('aria-hidden')).toBe('true');
		expect(box.hasAttribute('inert')).toBe(true);
		expect(box.querySelector('[data-testid="decoration"]')).not.toBeNull();
	});

	it('keeps the panels outside the background box', () => {
		const { container } = render(DockHostHarness, {
			dock: createDockState(layout()),
			background: decoration
		});
		const box = container.querySelector('[data-dock-background]')!;
		const inputs = [...container.querySelectorAll('input')];
		expect(inputs.length).toBeGreaterThan(0);
		for (const input of inputs) expect(box.contains(input)).toBe(false);
		expect(box.contains(container.querySelector('.floating-layer'))).toBe(false);
	});
});
