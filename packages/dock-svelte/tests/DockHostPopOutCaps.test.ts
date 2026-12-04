// @vitest-environment jsdom
//
// `DockCapabilities.popOut` (#1127): hides only the pop-out button (⧉) of a pane. `undock` keeps
// governing floating inside the screen; the default (no `popOut`) is today's behaviour, i.e. the
// button follows `undock`. Covers the docked panel, the docked tab and the floating window.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import DockHostHarness from './DockHostHarness.svelte';
import { createDockState } from '../src/state.svelte';
import { resolveCapabilities } from '../src/core/policy';
import type { DockCapabilities } from '../src/core/policy';
import type { DockLayout } from '../src/types';

const original = globalThis.ResizeObserver;
beforeAll(() => {
	globalThis.ResizeObserver = class {
		observe() {}
		unobserve() {}
		disconnect() {}
	} as unknown as typeof ResizeObserver;
});
afterAll(() => {
	globalThis.ResizeObserver = original;
});
afterEach(cleanup);

const layout = (): DockLayout => ({
	version: 4,
	floating: [{ id: 'f', title: 'F', x: 0, y: 0, width: 300, height: 200, open: true }],
	docked: {
		type: 'split',
		id: 's',
		direction: 'row',
		sizes: [0.5, 0.5],
		children: [
			{ type: 'panel', id: 'a', title: 'A' },
			{
				type: 'tabs',
				id: 'g',
				activeIndex: 0,
				children: [
					{ type: 'panel', id: 'b', title: 'B' },
					{ type: 'panel', id: 'c', title: 'C' }
				]
			}
		]
	}
});

const popOutButton = (title: string) =>
	screen.queryByRole('button', { name: `${title}を別ウィンドウで開く` });

function mount(capabilities?: (id: string) => DockCapabilities | undefined) {
	const onPopOut = vi.fn();
	render(DockHostHarness, { dock: createDockState(layout()), capabilities, onPopOut });
	return onPopOut;
}

describe('DockCapabilities.popOut', () => {
	it('resolves to true by default and follows arrange:false', () => {
		expect(resolveCapabilities({ capabilities: undefined, clamp: undefined }, 'a').popOut).toBe(
			true
		);
		expect(
			resolveCapabilities({ capabilities: () => ({ popOut: false }), clamp: undefined }, 'a').popOut
		).toBe(false);
		expect(
			resolveCapabilities({ arrange: false, capabilities: undefined, clamp: undefined }, 'a').popOut
		).toBe(false);
	});

	it('default: every pane with undock shows the button (unchanged)', () => {
		mount();
		for (const t of ['A', 'B', 'F']) expect(popOutButton(t)).not.toBeNull();
	});

	it('popOut:false hides the button on a panel, a tab and a floating window', () => {
		mount((id) => (['a', 'b', 'f'].includes(id) ? { popOut: false } : undefined));
		for (const t of ['A', 'B', 'F']) expect(popOutButton(t)).toBeNull();
	});

	it('popOut:false on one pane leaves the others', () => {
		const onPopOut = mount((id) => (id === 'a' ? { popOut: false } : undefined));
		expect(popOutButton('A')).toBeNull();
		popOutButton('F')?.click();
		expect(onPopOut).toHaveBeenCalledTimes(1);
	});

	it('popOut:false keeps undock (floating) allowed: close button and move stay', () => {
		const caps = (id: string) => (id === 'f' ? { popOut: false } : undefined);
		mount(caps);
		expect(screen.getByRole('dialog', { name: 'F' })).toBeTruthy();
		expect(resolveCapabilities({ capabilities: caps, clamp: undefined }, 'f').undock).toBe(true);
	});

	it('undock:false still hides the button even when popOut is true', () => {
		mount(() => ({ undock: false, popOut: true }));
		for (const t of ['A', 'B', 'F']) expect(popOutButton(t)).toBeNull();
	});
});
