// @vitest-environment jsdom
/**
 * `messages` is reactive: a parent that swaps the bundle later (a locale
 * switch) gets the new wording without remounting. Each component merges
 * `defaultGridMessages` with `messages` via `$derived`, so a rerender with
 * new props must show the new strings.
 */
import { cleanup, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import BantoGrid from '../src/BantoGrid.svelte';
import ColumnsMenu from '../src/ColumnsMenu.svelte';
import FilterChips from '../src/FilterChips.svelte';
import FilterPopover from '../src/FilterPopover.svelte';
import HeaderCell from '../src/HeaderCell.svelte';
import { GridState } from '../src/state.svelte';
import type { GridColumn } from '../src/types';

beforeAll(() => {
	// jsdom has no ResizeObserver; BantoGrid constructs one on mount.
	globalThis.ResizeObserver = class {
		observe() {}
		unobserve() {}
		disconnect() {}
	};
});

afterEach(cleanup);

interface Row {
	id: number;
	name: string;
}

const columns: GridColumn<Row>[] = [
	{ id: 'name', header: '商品名', accessor: 'name', filterable: true, filterType: 'text' }
];

describe('messages can be swapped after mount', () => {
	it('BantoGrid: the empty-state text follows', async () => {
		const { rerender } = render(BantoGrid<Row>, {
			rows: [],
			columns,
			state: new GridState<Row>(columns),
			getRowId: (row: Row) => row.id,
			messages: { emptyState: () => 'First' }
		});
		expect(screen.getByText('First')).toBeTruthy();
		await rerender({ messages: { emptyState: () => 'Second' } });
		expect(screen.getByText('Second')).toBeTruthy();
		expect(screen.queryByText('First')).toBeNull();
	});

	it('BantoGrid: the heading of the rows without a group value follows', async () => {
		const state = new GridState<Row>(columns);
		state.groupBy = 'name';
		const { container, rerender } = render(BantoGrid<Row>, {
			rows: [{ id: 1, name: null as unknown as string }],
			columns,
			state,
			getRowId: (row: Row) => row.id
		});
		await tick();
		const heading = () => container.querySelector('.group-header-row')?.textContent;
		expect(heading()).toContain('(なし)');
		await rerender({ messages: { groupEmptyLabel: () => '(None)' } });
		expect(heading()).toContain('(None)');
		expect(heading()).not.toContain('(なし)');
	});

	it('BantoGrid: the group without a value stays collapsed when its heading changes', async () => {
		const state = new GridState<Row>(columns);
		state.groupBy = 'name';
		const { container, rerender } = render(BantoGrid<Row>, {
			rows: [
				{ id: 1, name: null as unknown as string },
				{ id: 2, name: '(None)' }
			],
			columns,
			state,
			getRowId: (row: Row) => row.id
		});
		await tick();
		const headings = () =>
			[...container.querySelectorAll('.group-header-row')].map((el) => [
				el.getAttribute('aria-expanded'),
				el.textContent?.includes('(None)')
			]);
		(container.querySelector('.group-header-row') as HTMLElement).click();
		await tick();
		expect(headings()).toEqual([
			['false', false],
			['true', true]
		]);
		await rerender({ messages: { groupEmptyLabel: () => '(None)' } });
		expect(headings()).toEqual([
			['false', true],
			['true', true]
		]);
	});

	it('ColumnsMenu: the button label follows', async () => {
		const { rerender } = render(ColumnsMenu<Row>, {
			state: new GridState<Row>(columns),
			messages: { columnsMenuButton: () => 'Cols-A' }
		});
		expect(screen.getByRole('button', { name: /Cols-A/ })).toBeTruthy();
		await rerender({ messages: { columnsMenuButton: () => 'Cols-B' } });
		expect(screen.getByRole('button', { name: /Cols-B/ })).toBeTruthy();
	});

	it('FilterChips: the group label follows', async () => {
		const state = new GridState<Row>(columns);
		state.setFilter({ field: 'name', op: 'contains', value: 'x' });
		const { rerender } = render(FilterChips<Row>, {
			state,
			messages: { filterChipsLabel: () => 'Chips-A' }
		});
		await tick();
		expect(screen.getByRole('group', { name: 'Chips-A' })).toBeTruthy();
		await rerender({ messages: { filterChipsLabel: () => 'Chips-B' } });
		expect(screen.getByRole('group', { name: 'Chips-B' })).toBeTruthy();
	});

	it('FilterPopover: the apply button and the operator labels follow', async () => {
		const { rerender } = render(FilterPopover<Row>, {
			column: columns[0],
			current: undefined,
			onApply: vi.fn(),
			onClear: vi.fn(),
			onClose: vi.fn(),
			messages: { filterApply: () => 'Apply-A', filterOpContains: () => 'Has-A' }
		});
		expect(screen.getByRole('button', { name: 'Apply-A' })).toBeTruthy();
		expect(screen.getByRole('option', { name: 'Has-A' })).toBeTruthy();
		await rerender({
			messages: { filterApply: () => 'Apply-B', filterOpContains: () => 'Has-B' }
		});
		expect(screen.getByRole('button', { name: 'Apply-B' })).toBeTruthy();
		expect(screen.getByRole('option', { name: 'Has-B' })).toBeTruthy();
	});

	it('HeaderCell: the filter button label follows', async () => {
		const { rerender } = render(HeaderCell<Row>, {
			column: columns[0],
			state: new GridState<Row>(columns),
			width: 120,
			showPriority: false,
			onDragStart: vi.fn(),
			onDragMove: vi.fn(),
			onDragEnd: vi.fn(),
			messages: { filterButtonLabel: () => 'A' }
		});
		expect(screen.getByRole('button', { name: 'A' })).toBeTruthy();
		await rerender({ messages: { filterButtonLabel: () => 'B' } });
		expect(screen.getByRole('button', { name: 'B' })).toBeTruthy();
	});
});
