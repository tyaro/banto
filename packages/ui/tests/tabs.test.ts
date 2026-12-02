// @vitest-environment jsdom
/**
 * @banto/ui Tabs and SegmentedControl (Issue #556): the ARIA wiring of the
 * tabs (tablist / tab / tabpanel, aria-selected, aria-controls), the roving
 * tabindex and arrow / Home / End keys (mirrored in RTL, disabled tabs
 * skipped, manual activation), and the segmented control's native radios in
 * a named radiogroup. The look is the theme's CSS and the visual suite's.
 *
 * Document tabs (Issue #1114): closable / dirty tabs - the one close route
 * (close button, Delete, the exported `requestClose`), the app's asynchronous
 * confirmation (cancel, a rejected save, stale requests), the next selection
 * and where focus goes, the IME guard, and the ARIA of the close button and
 * the unsaved mark.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SegmentedControl, type SegmentedOption, type TabItem } from '../src/index';
import CustomIcon from './fixtures/CustomIcon.svelte';
import DocTabsHarness from './fixtures/DocTabsHarness.svelte';
import TabsHarness from './fixtures/TabsHarness.svelte';

afterEach(cleanup);

const TABS: TabItem[] = [
	{ id: 'a', label: 'Alpha' },
	{ id: 'b', label: 'Beta' },
	{ id: 'c', label: 'Gamma' }
];

describe('Tabs', () => {
	it('wires tablist / tab / tabpanel and shows only the selected panel', () => {
		render(TabsHarness, { tabs: TABS });
		const list = screen.getByRole('tablist', { name: 'Sections' });
		const tabs = screen.getAllByRole('tab');
		expect(tabs).toHaveLength(3);
		expect(list.contains(tabs[0])).toBe(true);
		// Default: the first enabled tab.
		expect(tabs[0].getAttribute('aria-selected')).toBe('true');
		expect(tabs[1].getAttribute('aria-selected')).toBe('false');
		const panel = screen.getByRole('tabpanel');
		expect(panel.id).toBe(tabs[0].getAttribute('aria-controls'));
		expect(panel.getAttribute('aria-labelledby')).toBe(tabs[0].id);
		expect(panel.textContent).toContain('Panel a');
		// Every tab's aria-controls resolves, the hidden panels are empty.
		for (const tab of tabs) {
			const controlled = document.getElementById(tab.getAttribute('aria-controls') ?? '');
			expect(controlled?.getAttribute('role')).toBe('tabpanel');
		}
		expect(screen.queryByText('Panel b')).toBeNull();
	});

	it('writes the fallback tab back to the bound value without onchange', async () => {
		const onchange = vi.fn();
		const view = render(TabsHarness, { tabs: TABS, onchange });
		// No value yet: the first enabled tab is shown and bound.
		expect(screen.getByTestId('value').textContent).toBe('a');
		// The selected tab becomes disabled: the next shown tab is bound.
		await view.rerender({ tabs: [{ ...TABS[0], disabled: true }, TABS[1], TABS[2]], onchange });
		expect(screen.getByRole('tabpanel').textContent).toContain('Panel b');
		expect(screen.getByTestId('value').textContent).toBe('b');
		expect(onchange).not.toHaveBeenCalled();
	});

	it('keeps one tab in the Tab order (the selected one)', () => {
		render(TabsHarness, { tabs: TABS, value: 'b' });
		const tabs = screen.getAllByRole('tab');
		expect(tabs.map((tab) => tab.getAttribute('tabindex'))).toEqual(['-1', '0', '-1']);
	});

	it('selects on click and reports the new id', async () => {
		const onchange = vi.fn();
		render(TabsHarness, { tabs: TABS, onchange });
		await fireEvent.click(screen.getByRole('tab', { name: 'Gamma' }));
		expect(onchange).toHaveBeenCalledWith('c');
		expect(screen.getByTestId('value').textContent).toBe('c');
		expect(screen.getByRole('tabpanel').textContent).toContain('Panel c');
	});

	it('moves and selects with the arrow keys, wrapping, and Home / End', async () => {
		render(TabsHarness, { tabs: TABS });
		const [alpha, beta, gamma] = screen.getAllByRole('tab');
		alpha.focus();
		await fireEvent.keyDown(alpha, { key: 'ArrowRight' });
		expect(document.activeElement).toBe(beta);
		expect(beta.getAttribute('aria-selected')).toBe('true');
		await fireEvent.keyDown(beta, { key: 'End' });
		expect(document.activeElement).toBe(gamma);
		await fireEvent.keyDown(gamma, { key: 'ArrowRight' });
		expect(document.activeElement).toBe(alpha);
		await fireEvent.keyDown(alpha, { key: 'ArrowLeft' });
		expect(document.activeElement).toBe(gamma);
		await fireEvent.keyDown(gamma, { key: 'Home' });
		expect(document.activeElement).toBe(alpha);
		expect(screen.getByTestId('value').textContent).toBe('a');
	});

	it('mirrors the arrow keys when the tablist is right-to-left', async () => {
		render(TabsHarness, { tabs: TABS });
		screen.getByRole('tablist').style.direction = 'rtl';
		const [alpha, beta] = screen.getAllByRole('tab');
		alpha.focus();
		await fireEvent.keyDown(alpha, { key: 'ArrowLeft' });
		expect(document.activeElement).toBe(beta);
	});

	it('skips a disabled tab and never selects it', async () => {
		render(TabsHarness, {
			tabs: [TABS[0], { ...TABS[1], disabled: true }, TABS[2]]
		});
		const [alpha, beta, gamma] = screen.getAllByRole('tab');
		expect(beta.getAttribute('aria-disabled')).toBe('true');
		alpha.focus();
		await fireEvent.keyDown(alpha, { key: 'ArrowRight' });
		expect(document.activeElement).toBe(gamma);
		await fireEvent.click(beta);
		expect(beta.getAttribute('aria-selected')).toBe('false');
		expect(screen.getByTestId('value').textContent).toBe('c');
	});

	it('manual activation moves focus only; Enter / click selects', async () => {
		render(TabsHarness, { tabs: TABS, activation: 'manual' });
		const [alpha, beta] = screen.getAllByRole('tab');
		alpha.focus();
		await fireEvent.keyDown(alpha, { key: 'ArrowRight' });
		expect(document.activeElement).toBe(beta);
		expect(beta.getAttribute('aria-selected')).toBe('false');
		expect(beta.getAttribute('tabindex')).toBe('0');
		// A native button turns Enter into a click.
		await fireEvent.click(beta);
		expect(beta.getAttribute('aria-selected')).toBe('true');
	});
});

describe('Tabs keepMounted', () => {
	it('draws the unselected panels (hidden) only with keepMounted', () => {
		const view = render(TabsHarness, { tabs: TABS, keepMounted: true });
		const panels = view.container.querySelectorAll<HTMLElement>('[role="tabpanel"]');
		expect(panels.length).toBe(TABS.length);
		expect(panels[0].hidden).toBe(false);
		expect(panels[1].hidden).toBe(true);
		expect(panels[1].textContent).toContain(`Panel ${TABS[1].id}`);
	});

	it('leaves unselected panels empty by default', () => {
		const view = render(TabsHarness, { tabs: TABS });
		const panels = view.container.querySelectorAll<HTMLElement>('[role="tabpanel"]');
		expect(panels[1].hidden).toBe(true);
		expect(panels[1].textContent?.trim()).toBe('');
	});
});

describe('Tabs hideSingleTab (#659)', () => {
	const ONE: TabItem[] = [{ id: 'a', label: 'Alpha' }];

	it('draws no tablist / tab and a plain panel for a single tab', () => {
		const { container } = render(TabsHarness, { tabs: ONE, hideSingleTab: true });
		expect(screen.queryByRole('tablist')).toBeNull();
		expect(screen.queryByRole('tab')).toBeNull();
		expect(screen.queryByRole('tabpanel')).toBeNull();
		const panel = container.querySelector('.banto-tabs__panel');
		expect(panel).not.toBeNull();
		for (const attr of ['role', 'tabindex', 'id', 'aria-labelledby', 'hidden']) {
			expect(panel?.hasAttribute(attr)).toBe(false);
		}
		expect(panel?.textContent).toContain('Panel a');
		expect(screen.getByTestId('value').textContent).toBe('a');
	});

	it('keeps the usual markup for a single tab without hideSingleTab', () => {
		render(TabsHarness, { tabs: ONE });
		expect(screen.getByRole('tablist')).toBeTruthy();
		expect(screen.getAllByRole('tab')).toHaveLength(1);
		expect(screen.getByRole('tabpanel').getAttribute('tabindex')).toBe('0');
	});

	it('keeps the usual markup for two or more tabs with hideSingleTab', () => {
		render(TabsHarness, { tabs: TABS, hideSingleTab: true });
		expect(screen.getByRole('tablist')).toBeTruthy();
		expect(screen.getAllByRole('tab')).toHaveLength(3);
		expect(screen.getByRole('tabpanel').getAttribute('tabindex')).toBe('0');
	});

	it('switches when the tabs go from two to one and back', async () => {
		const view = render(TabsHarness, { tabs: TABS.slice(0, 2), hideSingleTab: true });
		expect(screen.getByRole('tablist')).toBeTruthy();
		await view.rerender({ tabs: [TABS[1]], hideSingleTab: true });
		expect(screen.queryByRole('tablist')).toBeNull();
		expect(screen.getByTestId('value').textContent).toBe('b');
		expect(view.container.querySelector('.banto-tabs__panel')?.textContent).toContain('Panel b');
		await view.rerender({ tabs: TABS.slice(0, 2), hideSingleTab: true });
		expect(screen.getAllByRole('tab')).toHaveLength(2);
	});

	it('keeps the remaining panel element and its content across 2 -> 1 -> 2', async () => {
		const two = TABS.slice(0, 2);
		const view = render(TabsHarness, { tabs: two, hideSingleTab: true });
		const panel = view.container.querySelector('.banto-tabs__panel:not([hidden])');
		const input = screen.getByTestId('field-a') as HTMLInputElement;
		await fireEvent.input(input, { target: { value: 'typed' } });
		await view.rerender({ tabs: [TABS[0]], hideSingleTab: true });
		expect(view.container.querySelector('.banto-tabs__panel')).toBe(panel);
		expect(screen.getByTestId('field-a')).toBe(input);
		expect(input.value).toBe('typed');
		await view.rerender({ tabs: two, hideSingleTab: true });
		expect(view.container.querySelector('.banto-tabs__panel:not([hidden])')).toBe(panel);
		expect(screen.getByTestId('field-a')).toBe(input);
		expect(input.value).toBe('typed');
	});

	it('keeps a lone disabled tab hidden and unrendered', () => {
		const { container } = render(TabsHarness, {
			tabs: [{ id: 'x', label: 'X', disabled: true }],
			hideSingleTab: true
		});
		const panel = container.querySelector('.banto-tabs__panel');
		expect(panel?.hasAttribute('hidden')).toBe(true);
		expect(screen.queryByText('Panel x')).toBeNull();
	});
});

describe('Tabs document tabs (#1114)', () => {
	// Three documents with the same name: only the id tells them apart.
	const DOCS: TabItem[] = [
		{ id: 'd1', label: 'Sheet', closable: true },
		{ id: 'd2', label: 'Sheet', closable: true },
		{ id: 'd3', label: 'Sheet', closable: true }
	];
	const NAMED: TabItem[] = [
		{ id: 'a', label: 'Alpha', closable: true },
		{ id: 'b', label: 'Beta', closable: true, dirty: true },
		{ id: 'c', label: 'Gamma' }
	];

	/** A confirmation the test answers later. */
	function deferred(): {
		confirmClose: ReturnType<typeof vi.fn<(id: string) => Promise<boolean>>>;
		resolve: (ok: boolean) => void;
		reject: (error: Error) => void;
	} {
		let resolve!: (ok: boolean) => void;
		let reject!: (error: Error) => void;
		const confirmClose = vi.fn(
			(_id: string) =>
				new Promise<boolean>((res, rej) => {
					resolve = res;
					reject = rej;
				})
		);
		return { confirmClose, resolve: (ok) => resolve(ok), reject: (error) => reject(error) };
	}

	const tabIds = (): string[] => screen.getAllByRole('tab').map((tab) => tab.id.split('-tab-')[1]);
	const tabOf = (id: string): HTMLElement =>
		screen.getAllByRole('tab').find((tab) => tab.id.endsWith(`-tab-${id}`)) as HTMLElement;
	const selectedId = (): string => screen.getByTestId('value').textContent ?? '';
	/** The close buttons in visual order (their CSS `order`), paired with the tab before each. */
	function closeButtonOf(id: string): HTMLElement {
		const order = Number(tabOf(id).style.order) + 1;
		const button = Array.from(
			document.querySelectorAll<HTMLElement>('.banto-doc-tabs__close')
		).find((close) => Number(close.style.order) === order);
		if (!button) throw new Error(`no close button for ${id}`);
		return button;
	}

	describe('markup and ARIA', () => {
		it('leaves tabs without closable / dirty exactly as before', () => {
			const { container } = render(TabsHarness, { tabs: TABS });
			expect(container.querySelector('.banto-doc-tabs')).toBeNull();
			const list = screen.getByRole('tablist');
			expect(list.className).toBe('banto-tabs');
			expect(Array.from(list.children).every((child) => child.getAttribute('role') === 'tab')).toBe(
				true
			);
			expect(list.children).toHaveLength(3);
			expect(screen.queryAllByRole('button')).toHaveLength(0);
			for (const tab of screen.getAllByRole('tab')) {
				expect(tab.hasAttribute('aria-keyshortcuts')).toBe(false);
				expect(tab.hasAttribute('style')).toBe(false);
				expect(tab.children).toHaveLength(0);
			}
		});

		it('names the close button after its tab and keeps it out of the tab and the tablist', () => {
			render(DocTabsHarness, { initial: NAMED });
			const list = screen.getByRole('tablist', { name: 'Documents' });
			// The tablist owns nothing but tabs.
			expect(Array.from(list.children).map((child) => child.getAttribute('role'))).toEqual([
				'tab',
				'tab',
				'tab'
			]);
			const close = screen.getByRole('button', { name: 'Alpha を閉じる' });
			expect(close.closest('[role="tab"]')).toBeNull();
			expect(list.contains(close)).toBe(false);
			expect(close.parentElement).toBe(list.parentElement);
			expect(close.getAttribute('tabindex')).toBe('-1');
			expect(close.getAttribute('type')).toBe('button');
			// Drawn right after its tab.
			expect(close).toBe(closeButtonOf('a'));
			// Only closable tabs get a button and the shortcut.
			expect(document.querySelectorAll('.banto-doc-tabs__close')).toHaveLength(2);
			expect(tabOf('a').getAttribute('aria-keyshortcuts')).toBe('Delete');
			expect(tabOf('c').hasAttribute('aria-keyshortcuts')).toBe(false);
			// The roving tabindex is the tabs' alone.
			expect(screen.getAllByRole('tab').map((tab) => tab.getAttribute('tabindex'))).toEqual([
				'0',
				'-1',
				'-1'
			]);
		});

		it('puts the unsaved state in the names of the tab and its close button', () => {
			render(DocTabsHarness, { initial: NAMED });
			const dirty = screen.getByRole('tab', { name: /^Beta\s*未保存$/ });
			expect(dirty).toBe(tabOf('b'));
			expect(dirty.querySelector('.banto-tabs__dirty')?.getAttribute('aria-hidden')).toBe('true');
			expect(screen.getByRole('button', { name: 'Beta を閉じる（未保存）' })).toBe(
				closeButtonOf('b')
			);
			// A clean tab carries neither.
			expect(screen.getByRole('tab', { name: 'Alpha' })).toBe(tabOf('a'));
			expect(tabOf('a').querySelector('.banto-tabs__dirty')).toBeNull();
		});

		it('marks a dirty tab that cannot be closed without the document-tabs frame', () => {
			const { container } = render(TabsHarness, {
				tabs: [{ id: 'a', label: 'Alpha', dirty: true }, TABS[1]]
			});
			expect(container.querySelector('.banto-doc-tabs')).toBeNull();
			expect(screen.getByRole('tab', { name: /^Alpha\s*未保存$/ })).toBeTruthy();
		});

		it("takes the app's text through messages", () => {
			render(DocTabsHarness, {
				initial: NAMED,
				messages: {
					tabClose: (label) => `Close ${label}`,
					tabCloseUnsaved: (label) => `Close ${label} (unsaved)`,
					tabUnsaved: () => 'unsaved'
				}
			});
			expect(screen.getByRole('button', { name: 'Close Alpha' })).toBeTruthy();
			expect(screen.getByRole('button', { name: 'Close Beta (unsaved)' })).toBeTruthy();
			expect(screen.getByRole('tab', { name: /^Beta\s*unsaved$/ })).toBeTruthy();
		});
	});

	describe('closing and the next selection', () => {
		it('closes at once without confirmClose, and a click on the button does not select', async () => {
			const onclose = vi.fn();
			const onchange = vi.fn();
			render(DocTabsHarness, { initial: DOCS, onclose, onchange });
			expect(selectedId()).toBe('d1');
			await fireEvent.click(closeButtonOf('d2'));
			await tick();
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d2');
			// Same names: the id decides which one went.
			expect(tabIds()).toEqual(['d1', 'd3']);
			// Another tab was closed: the selection stays, nothing is reported.
			expect(selectedId()).toBe('d1');
			expect(onchange).not.toHaveBeenCalled();
		});

		it('selects the next tab when the selected one closes, before onclose', async () => {
			const calls: string[] = [];
			render(DocTabsHarness, {
				initial: DOCS,
				value: 'd2',
				onchange: (id: string) => calls.push(`change:${id}`),
				onclose: (id: string) => calls.push(`close:${id}`)
			});
			await fireEvent.click(closeButtonOf('d2'));
			await tick();
			expect(calls).toEqual(['change:d3', 'close:d2']);
			expect(selectedId()).toBe('d3');
			expect(tabIds()).toEqual(['d1', 'd3']);
			expect(screen.getByRole('tabpanel').textContent).toContain('Panel d3');
		});

		it('selects the previous tab when the last one closes', async () => {
			const onchange = vi.fn();
			render(DocTabsHarness, { initial: DOCS, value: 'd3', onchange });
			await fireEvent.click(closeButtonOf('d3'));
			await tick();
			expect(onchange).toHaveBeenCalledExactlyOnceWith('d2');
			expect(selectedId()).toBe('d2');
		});

		it('skips disabled tabs when it picks the next selection', async () => {
			render(DocTabsHarness, {
				initial: [DOCS[0], DOCS[1], { ...DOCS[2], disabled: true }],
				value: 'd2'
			});
			await fireEvent.click(closeButtonOf('d2'));
			await tick();
			// The next one is disabled: the previous enabled tab.
			expect(selectedId()).toBe('d1');
		});

		it('closes the last tab without reporting a selection', async () => {
			const onchange = vi.fn();
			const view = render(DocTabsHarness, { initial: [DOCS[0]], onchange });
			expect(await view.component.requestClose('d1')).toBe(true);
			expect(screen.queryByRole('tab')).toBeNull();
			expect(onchange).not.toHaveBeenCalled();
			expect(selectedId()).toBe('');
		});

		it('refuses a tab that is not closable or not there', async () => {
			const onclose = vi.fn();
			const confirmClose = vi.fn(() => true);
			const view = render(DocTabsHarness, { initial: NAMED, onclose, confirmClose });
			expect(await view.component.requestClose('c')).toBe(false);
			expect(await view.component.requestClose('nope')).toBe(false);
			expect(confirmClose).not.toHaveBeenCalled();
			expect(onclose).not.toHaveBeenCalled();
		});
	});

	describe("the app's confirmation", () => {
		it('keeps the tab when the app cancels', async () => {
			const onclose = vi.fn();
			const onchange = vi.fn();
			const confirmClose = vi.fn(() => false);
			const view = render(DocTabsHarness, { initial: DOCS, onclose, onchange, confirmClose });
			expect(await view.component.requestClose('d1')).toBe(false);
			expect(confirmClose).toHaveBeenCalledExactlyOnceWith('d1');
			expect(onclose).not.toHaveBeenCalled();
			expect(onchange).not.toHaveBeenCalled();
			expect(tabIds()).toEqual(['d1', 'd2', 'd3']);
			expect(selectedId()).toBe('d1');
		});

		it('keeps the tab when the confirmation rejects (a failed save)', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d1');
			pending.reject(new Error('save failed'));
			// Swallowed: the promise resolves false, it does not reject.
			await expect(result).resolves.toBe(false);
			expect(onclose).not.toHaveBeenCalled();
			expect(tabIds()).toEqual(['d1', 'd2', 'd3']);
			// The tab can be asked again afterwards.
			const again = view.component.requestClose('d1');
			pending.resolve(true);
			await expect(again).resolves.toBe(true);
			expect(pending.confirmClose).toHaveBeenCalledTimes(2);
		});

		it('closes once an asynchronous confirmation says yes', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d1');
			await tick();
			// Nothing happens while the app is asking.
			expect(onclose).not.toHaveBeenCalled();
			expect(tabIds()).toEqual(['d1', 'd2', 'd3']);
			pending.resolve(true);
			await expect(result).resolves.toBe(true);
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d1');
			expect(selectedId()).toBe('d2');
		});

		it('treats anything but true as a refusal', async () => {
			const onclose = vi.fn();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: (() => undefined) as unknown as () => boolean
			});
			expect(await view.component.requestClose('d1')).toBe(false);
			expect(onclose).not.toHaveBeenCalled();
		});

		it('joins a second request for a tab that is being confirmed (one prompt)', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: pending.confirmClose
			});
			const first = view.component.requestClose('d1');
			const second = view.component.requestClose('d1');
			await fireEvent.click(closeButtonOf('d1'));
			await fireEvent.keyDown(tabOf('d1'), { key: 'Delete' });
			expect(pending.confirmClose).toHaveBeenCalledTimes(1);
			pending.resolve(true);
			await expect(first).resolves.toBe(true);
			await expect(second).resolves.toBe(true);
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d1');
		});

		it('confirms different tabs independently', async () => {
			const onclose = vi.fn();
			const resolvers = new Map<string, (ok: boolean) => void>();
			const confirmClose = (id: string): Promise<boolean> =>
				new Promise((resolve) => resolvers.set(id, resolve));
			const view = render(DocTabsHarness, { initial: DOCS, value: 'd2', onclose, confirmClose });
			const first = view.component.requestClose('d1');
			const third = view.component.requestClose('d3');
			resolvers.get('d3')?.(true);
			await expect(third).resolves.toBe(true);
			resolvers.get('d1')?.(false);
			await expect(first).resolves.toBe(false);
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d3');
			expect(tabIds()).toEqual(['d1', 'd2']);
			expect(selectedId()).toBe('d2');
		});
	});

	describe('stale requests', () => {
		it('does not close when the tab left while the app was confirming', async () => {
			const onclose = vi.fn();
			const onchange = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				onchange,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d1');
			view.component.setTabs([DOCS[1], DOCS[2]]);
			await tick();
			// The fallback picked the first remaining tab; the old answer must not touch it.
			expect(selectedId()).toBe('d2');
			pending.resolve(true);
			await expect(result).resolves.toBe(false);
			expect(onclose).not.toHaveBeenCalled();
			expect(onchange).not.toHaveBeenCalled();
			expect(tabIds()).toEqual(['d2', 'd3']);
			expect(selectedId()).toBe('d2');
		});

		it('does not close a tab that came back under the same id', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d1');
			view.component.setTabs([DOCS[1], DOCS[2]]);
			await tick();
			// Opened again (another document under the same id) before the answer.
			view.component.setTabs([DOCS[1], DOCS[2], { id: 'd1', label: 'Reopened', closable: true }]);
			await tick();
			pending.resolve(true);
			await expect(result).resolves.toBe(false);
			expect(onclose).not.toHaveBeenCalled();
			expect(tabIds()).toEqual(['d2', 'd3', 'd1']);
			// A new request for it is a new confirmation.
			const again = view.component.requestClose('d1');
			pending.resolve(true);
			await expect(again).resolves.toBe(true);
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d1');
		});

		it('does not close a tab that stopped being closable', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d1');
			view.component.setTabs([{ ...DOCS[0], closable: false }, DOCS[1], DOCS[2]]);
			await tick();
			pending.resolve(true);
			await expect(result).resolves.toBe(false);
			expect(onclose).not.toHaveBeenCalled();
		});

		it('does not close the selected document when the whole list was replaced', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d1');
			const other: TabItem[] = [
				{ id: 'x1', label: 'Sheet', closable: true },
				{ id: 'x2', label: 'Sheet', closable: true }
			];
			view.component.setTabs(other);
			await tick();
			expect(selectedId()).toBe('x1');
			pending.resolve(true);
			await expect(result).resolves.toBe(false);
			expect(onclose).not.toHaveBeenCalled();
			expect(tabIds()).toEqual(['x1', 'x2']);
			expect(selectedId()).toBe('x1');
		});

		it('still closes when other tabs changed but the asked one stayed', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				value: 'd2',
				onclose,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d2');
			// d3 goes, a new tab arrives: the next selection is decided on the list as it is now.
			view.component.setTabs([DOCS[0], DOCS[1], { id: 'd4', label: 'Sheet', closable: true }]);
			await tick();
			pending.resolve(true);
			await expect(result).resolves.toBe(true);
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d2');
			expect(selectedId()).toBe('d4');
		});

		it('does nothing after the component is gone', async () => {
			const onclose = vi.fn();
			const pending = deferred();
			const view = render(DocTabsHarness, {
				initial: DOCS,
				onclose,
				confirmClose: pending.confirmClose
			});
			const result = view.component.requestClose('d1');
			view.unmount();
			pending.resolve(true);
			await expect(result).resolves.toBe(false);
			expect(onclose).not.toHaveBeenCalled();
		});
	});

	describe('keyboard', () => {
		it('Delete on a closable tab takes the same route as the close button', async () => {
			const onclose = vi.fn();
			const confirmClose = vi.fn(() => true);
			render(DocTabsHarness, { initial: DOCS, onclose, confirmClose });
			const tab = tabOf('d1');
			tab.focus();
			const notPrevented = await fireEvent.keyDown(tab, { key: 'Delete' });
			expect(notPrevented).toBe(false);
			await tick();
			await tick();
			expect(confirmClose).toHaveBeenCalledExactlyOnceWith('d1');
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d1');
			expect(tabIds()).toEqual(['d2', 'd3']);
		});

		it('Delete closes the focused tab under manual activation, not the selected one', async () => {
			const onclose = vi.fn();
			render(DocTabsHarness, { initial: DOCS, activation: 'manual', onclose });
			const first = tabOf('d1');
			first.focus();
			await fireEvent.keyDown(first, { key: 'ArrowRight' });
			expect(document.activeElement).toBe(tabOf('d2'));
			await fireEvent.keyDown(tabOf('d2'), { key: 'Delete' });
			await tick();
			await tick();
			expect(onclose).toHaveBeenCalledExactlyOnceWith('d2');
			// The selection was another tab: it stays, and focus goes back to it.
			expect(selectedId()).toBe('d1');
			expect(document.activeElement).toBe(tabOf('d1'));
		});

		it.each([
			['isComposing', { key: 'Delete', isComposing: true }],
			['keyCode 229', { key: 'Delete', keyCode: 229 }],
			['Process key with keyCode 229', { key: 'Process', keyCode: 229 }],
			['a held key (repeat)', { key: 'Delete', repeat: true }],
			['Ctrl+Delete', { key: 'Delete', ctrlKey: true }],
			['Shift+Delete', { key: 'Delete', shiftKey: true }]
		])('does not close on %s', async (_name, init) => {
			const onclose = vi.fn();
			const confirmClose = vi.fn(() => true);
			render(DocTabsHarness, { initial: DOCS, onclose, confirmClose });
			const tab = tabOf('d1');
			tab.focus();
			await fireEvent.keyDown(tab, init);
			await tick();
			await tick();
			expect(confirmClose).not.toHaveBeenCalled();
			expect(onclose).not.toHaveBeenCalled();
			expect(tabIds()).toEqual(['d1', 'd2', 'd3']);
		});

		it('ignores Delete on a tab that is not closable', async () => {
			const onclose = vi.fn();
			render(DocTabsHarness, { initial: NAMED, value: 'c', onclose });
			const tab = tabOf('c');
			tab.focus();
			const notPrevented = await fireEvent.keyDown(tab, { key: 'Delete' });
			expect(notPrevented).toBe(true);
			await tick();
			expect(onclose).not.toHaveBeenCalled();
		});

		it('keeps the arrow keys on the tabs (close buttons are not stops)', async () => {
			render(DocTabsHarness, { initial: DOCS });
			const first = tabOf('d1');
			first.focus();
			await fireEvent.keyDown(first, { key: 'ArrowRight' });
			expect(document.activeElement).toBe(tabOf('d2'));
			await fireEvent.keyDown(tabOf('d2'), { key: 'End' });
			expect(document.activeElement).toBe(tabOf('d3'));
			expect(selectedId()).toBe('d3');
		});
	});

	describe('focus after a close', () => {
		/** Closes `id` by the pointer (focus lands on the button first) or by Delete on the tab. */
		async function closeBy(how: 'pointer' | 'keyboard', id: string): Promise<void> {
			if (how === 'pointer') {
				const button = closeButtonOf(id);
				button.focus();
				await fireEvent.click(button);
			} else {
				const tab = tabOf(id);
				tab.focus();
				await fireEvent.keyDown(tab, { key: 'Delete' });
			}
			await tick();
			await tick();
		}

		describe.each(['pointer', 'keyboard'] as const)('by %s', (how) => {
			it('moves to the newly selected tab when the selected one closes', async () => {
				render(DocTabsHarness, { initial: DOCS, value: 'd2' });
				await closeBy(how, 'd2');
				expect(tabIds()).toEqual(['d1', 'd3']);
				expect(selectedId()).toBe('d3');
				expect(document.activeElement).toBe(tabOf('d3'));
				expect(tabOf('d3').getAttribute('tabindex')).toBe('0');
			});

			it('moves to the previous tab when the last one closes', async () => {
				render(DocTabsHarness, { initial: DOCS, value: 'd3' });
				await closeBy(how, 'd3');
				expect(selectedId()).toBe('d2');
				expect(document.activeElement).toBe(tabOf('d2'));
			});

			it('hideSingleTab: moves into the remaining panel when the list drops to one tab', async () => {
				render(DocTabsHarness, { initial: [DOCS[0], DOCS[1]], value: 'd1', hideSingleTab: true });
				await closeBy(how, 'd1');
				expect(screen.queryByRole('tablist')).toBeNull();
				expect(document.activeElement).toBe(screen.getByTestId('field-d2'));
			});

			it('hideSingleTab: focuses the panel itself when it has no focusable control', async () => {
				const { container } = render(DocTabsHarness, {
					initial: [DOCS[0], DOCS[1]],
					value: 'd1',
					hideSingleTab: true,
					bare: true
				});
				await closeBy(how, 'd1');
				const panel = container.querySelector<HTMLElement>('.banto-tabs__panel:not([hidden])');
				expect(panel).not.toBeNull();
				expect(document.activeElement).toBe(panel);
			});

			it('hideSingleTab: keeps tabindex="0" when a tab is added while the panel holds focus', async () => {
				const view = render(DocTabsHarness, {
					initial: [DOCS[0], DOCS[1]],
					value: 'd1',
					hideSingleTab: true,
					bare: true
				});
				await closeBy(how, 'd1');
				const panel = view.container.querySelector<HTMLElement>('.banto-tabs__panel:not([hidden])');
				expect(document.activeElement).toBe(panel);
				view.component.setTabs([DOCS[1], DOCS[2]]);
				await tick();
				expect(panel?.getAttribute('tabindex')).toBe('0');
				await fireEvent.blur(panel as HTMLElement);
				expect(panel?.getAttribute('tabindex')).toBe('0');
			});

			it.each(['hidden-input', 'inert', 'hidden-attr'] as const)(
				'hideSingleTab: skips unreachable controls (%s) and focuses the next visible one',
				async (lead) => {
					render(DocTabsHarness, {
						initial: [DOCS[0], DOCS[1]],
						value: 'd1',
						hideSingleTab: true,
						lead
					});
					await closeBy(how, 'd1');
					expect(document.activeElement).toBe(screen.getByTestId('field-d2'));
				}
			);

			it("moves to the app's empty-state control when no tab is left", async () => {
				render(DocTabsHarness, { initial: [DOCS[0]] });
				await closeBy(how, 'd1');
				expect(screen.queryByRole('tab')).toBeNull();
				expect(document.activeElement).toBe(screen.getByTestId('empty'));
			});

			it('waits for the confirmation, then moves', async () => {
				const pending = deferred();
				render(DocTabsHarness, {
					initial: DOCS,
					value: 'd1',
					confirmClose: pending.confirmClose
				});
				await closeBy(how, 'd1');
				expect(tabIds()).toEqual(['d1', 'd2', 'd3']);
				pending.resolve(true);
				await tick();
				await tick();
				await tick();
				expect(tabIds()).toEqual(['d2', 'd3']);
				expect(selectedId()).toBe('d2');
				expect(document.activeElement).toBe(tabOf('d2'));
			});
		});

		it('moves to the selected tab when another tab was closed from the tab row', async () => {
			render(DocTabsHarness, { initial: DOCS, value: 'd1' });
			await closeBy('pointer', 'd3');
			expect(selectedId()).toBe('d1');
			expect(document.activeElement).toBe(tabOf('d1'));
		});

		it('leaves focus alone when the app asked from outside the tabs', async () => {
			const view = render(DocTabsHarness, { initial: DOCS, value: 'd1' });
			const outside = screen.getByTestId('outside');
			outside.focus();
			expect(await view.component.requestClose('d1')).toBe(true);
			expect(selectedId()).toBe('d2');
			expect(document.activeElement).toBe(outside);
		});

		it("moves to the selected tab when focus was in the closing tab's panel", async () => {
			const view = render(DocTabsHarness, { initial: DOCS, value: 'd1' });
			screen.getByTestId('field-d1').focus();
			expect(await view.component.requestClose('d1')).toBe(true);
			expect(selectedId()).toBe('d2');
			expect(document.activeElement).toBe(tabOf('d2'));
		});

		it('leaves focus in the panel when another tab is closed from there', async () => {
			const view = render(DocTabsHarness, { initial: DOCS, value: 'd1' });
			const field = screen.getByTestId('field-d1');
			field.focus();
			expect(await view.component.requestClose('d3')).toBe(true);
			expect(document.activeElement).toBe(field);
		});

		it('hideSingleTab: a shortcut closing the last document from its panel moves to the empty-state control', async () => {
			const view = render(DocTabsHarness, {
				initial: [DOCS[0]],
				value: 'd1',
				hideSingleTab: true
			});
			screen.getByTestId('field-d1').focus();
			expect(await view.component.requestClose('d1')).toBe(true);
			await tick();
			expect(document.activeElement).toBe(screen.getByTestId('empty'));
		});

		it('leaves focus on another input the user moved to while the app was confirming', async () => {
			let answer: (ok: boolean) => void = () => {};
			const view = render(DocTabsHarness, {
				initial: DOCS,
				value: 'd1',
				confirmClose: () => new Promise<boolean>((resolve) => (answer = resolve))
			});
			const tab = tabOf('d1');
			tab.focus();
			const result = view.component.requestClose('d1');
			const outside = screen.getByTestId('outside');
			outside.focus();
			answer(true);
			expect(await result).toBe(true);
			await tick();
			expect(document.activeElement).toBe(outside);
		});

		it('still moves to the selected tab when focus stayed in the tab row while confirming', async () => {
			let answer: (ok: boolean) => void = () => {};
			const view = render(DocTabsHarness, {
				initial: DOCS,
				value: 'd1',
				confirmClose: () => new Promise<boolean>((resolve) => (answer = resolve))
			});
			tabOf('d1').focus();
			const result = view.component.requestClose('d1');
			answer(true);
			expect(await result).toBe(true);
			await tick();
			expect(document.activeElement).toBe(tabOf('d2'));
		});

		it('does not move focus when the close was cancelled', async () => {
			render(DocTabsHarness, { initial: DOCS, confirmClose: () => false });
			const tab = tabOf('d1');
			tab.focus();
			await fireEvent.keyDown(tab, { key: 'Delete' });
			await tick();
			await tick();
			expect(document.activeElement).toBe(tab);
			expect(tabIds()).toEqual(['d1', 'd2', 'd3']);
		});
	});
});

describe('SegmentedControl', () => {
	const OPTIONS: SegmentedOption<'s' | 'c'>[] = [
		{ value: 's', label: 'Standard', icon: CustomIcon },
		{ value: 'c', label: 'Compact' }
	];

	it('is a named radiogroup of native radios sharing a name', () => {
		render(SegmentedControl, { options: OPTIONS, value: 'c', name: 'density', label: 'Density' });
		const group = screen.getByRole('radiogroup', { name: 'Density' });
		const radios = screen.getAllByRole('radio') as HTMLInputElement[];
		expect(radios).toHaveLength(2);
		expect(radios.every((radio) => group.contains(radio) && radio.name === 'density')).toBe(true);
		expect(screen.getByRole('radio', { name: 'Compact' })).toHaveProperty('checked', true);
		expect(screen.getByRole('radio', { name: 'Standard' })).toHaveProperty('checked', false);
		expect(screen.getByTestId('custom-icon').getAttribute('aria-hidden')).toBe('true');
	});

	it('can be named by a visible heading', () => {
		const heading = document.createElement('h4');
		heading.id = 'heading';
		heading.textContent = 'Dock position';
		document.body.append(heading);
		render(SegmentedControl, { options: OPTIONS, name: 'pos', labelledby: 'heading' });
		expect(screen.getByRole('radiogroup', { name: 'Dock position' })).toBeTruthy();
		heading.remove();
	});

	it('reports the choice the user made', async () => {
		const onchange = vi.fn();
		render(SegmentedControl, { options: OPTIONS, value: 's', name: 'd', label: 'D', onchange });
		await fireEvent.click(screen.getByRole('radio', { name: 'Compact' }));
		expect(onchange).toHaveBeenCalledWith('c');
		expect(screen.getByRole('radio', { name: 'Compact' })).toHaveProperty('checked', true);
	});

	it('disables every segment when asked', () => {
		render(SegmentedControl, { options: OPTIONS, name: 'd', label: 'D', disabled: true });
		const radios = screen.getAllByRole('radio') as HTMLInputElement[];
		expect(radios.every((radio) => radio.disabled)).toBe(true);
	});
});
