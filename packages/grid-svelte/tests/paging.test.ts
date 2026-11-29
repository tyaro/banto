// @vitest-environment jsdom
/**
 * #1070: `pageSize` / `page` - the grid shows one page of the filtered +
 * sorted rows and tells the host (which draws the pager) the counts and
 * when another page is needed. The pure decisions (`core/paging.ts`) first,
 * then the wiring. Same jsdom stubs as BantoGrid.test.ts.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import BantoGrid from '../src/BantoGrid.svelte';
import { clampPage, normalizePageSize, pageCountOf } from '../src/core/paging';
import { GridState } from '../src/state.svelte';
import type { GridColumn } from '../src/types';
import PagingHarness from './PagingHarness.svelte';

beforeAll(() => {
	globalThis.ResizeObserver = class {
		observe() {}
		unobserve() {}
		disconnect() {}
	};
	Object.defineProperty(HTMLElement.prototype, 'clientHeight', {
		configurable: true,
		get() {
			return 400;
		}
	});
	Object.defineProperty(HTMLElement.prototype, 'offsetHeight', {
		configurable: true,
		get() {
			return 32;
		}
	});
});

afterEach(() => {
	cleanup();
	vi.restoreAllMocks();
});

interface Row {
	id: number;
	name: string;
	category: string;
}

const columns: GridColumn<Row>[] = [
	{ id: 'name', header: 'Name', accessor: 'name', filterType: 'text' },
	{ id: 'category', header: 'Category', accessor: 'category', filterType: 'text' }
];

function makeRows(count: number): Row[] {
	return Array.from({ length: count }, (_, i) => ({
		id: i + 1,
		name: `Name ${i + 1}`,
		category: i % 2 === 0 ? 'Odd' : 'Even'
	}));
}

const getRowId = (row: Row) => row.id;

/** The first column's text of every data row in the DOM, in order. */
function shownNames(container: HTMLElement): string[] {
	return [...container.querySelectorAll<HTMLElement>('.row [data-cell-field="name"]')].map(
		(cell) => cell.textContent?.trim() ?? ''
	);
}

function cellAt(container: HTMLElement, rowIndex: number, field: string): HTMLElement {
	return container.querySelector<HTMLElement>(
		`[data-cell-row="${rowIndex}"][data-cell-field="${field}"]`
	)!;
}

function activeDescendant(grid: HTMLElement): HTMLElement {
	const id = grid.getAttribute('aria-activedescendant');
	expect(id).toBeTruthy();
	return document.getElementById(id!)!;
}

describe('core/paging', () => {
	it('normalizePageSize: a whole number of 1 or more, else no paging', () => {
		expect(normalizePageSize(undefined)).toBeNull();
		expect(normalizePageSize(0)).toBeNull();
		expect(normalizePageSize(-5)).toBeNull();
		expect(normalizePageSize(Number.NaN)).toBeNull();
		expect(normalizePageSize(Number.POSITIVE_INFINITY)).toBeNull();
		expect(normalizePageSize(0.5)).toBeNull();
		expect(normalizePageSize(20)).toBe(20);
		expect(normalizePageSize(20.9)).toBe(20);
	});

	it('pageCountOf: 0 pages for no rows, the last page may be short', () => {
		expect(pageCountOf(0, 20)).toBe(0);
		expect(pageCountOf(1, 20)).toBe(1);
		expect(pageCountOf(20, 20)).toBe(1);
		expect(pageCountOf(21, 20)).toBe(2);
		expect(pageCountOf(5, null)).toBe(1);
		expect(pageCountOf(0, null)).toBe(0);
	});

	it('clampPage: into 1..pageCount, 1 when there is no page', () => {
		expect(clampPage(1, 3)).toBe(1);
		expect(clampPage(3, 3)).toBe(3);
		expect(clampPage(4, 3)).toBe(3);
		expect(clampPage(0, 3)).toBe(1);
		expect(clampPage(-2, 3)).toBe(1);
		expect(clampPage(2.7, 3)).toBe(2);
		expect(clampPage(Number.NaN, 3)).toBe(1);
		expect(clampPage(5, 0)).toBe(1);
	});
});

describe('BantoGrid paging (#1070)', () => {
	it('lists everything without pageSize and never reports page info', () => {
		const onPageInfoChange = vi.fn();
		const onPageChange = vi.fn();
		const { container } = render(BantoGrid<Row>, {
			rows: makeRows(5),
			columns,
			getRowId,
			page: 3,
			onPageChange,
			onPageInfoChange
		});
		expect(shownNames(container)).toHaveLength(5);
		expect(onPageInfoChange).not.toHaveBeenCalled();
		expect(onPageChange).not.toHaveBeenCalled();
	});

	it('shows one page of the rows and reports the counts to the host', async () => {
		const { container, component } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId
		});
		expect(shownNames(container)).toEqual(['Name 1', 'Name 2']);
		expect(component.getInfos()).toEqual([{ pageCount: 3, rowCount: 5 }]);
		expect(component.getAsked()).toEqual([]);

		component.setPage(3);
		await tick();
		expect(shownNames(container)).toEqual(['Name 5']);
		// Nothing new to report, and the host's own in-range page is not echoed.
		expect(component.getInfos()).toHaveLength(1);
		expect(component.getAsked()).toEqual([]);
	});

	it('numbers the rows for assistive tech across all pages', async () => {
		const { container, component } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId
		});
		const grid = screen.getByRole('grid');
		// 5 listed rows + the header row, whichever page is shown.
		expect(grid.getAttribute('aria-rowcount')).toBe('6');
		component.setPage(2);
		await tick();
		expect(grid.getAttribute('aria-rowcount')).toBe('6');
		const rowIndices = [...container.querySelectorAll('.row[role="row"]')].map((row) =>
			row.getAttribute('aria-rowindex')
		);
		// Rows 3 and 4 of the list: header = 1, so 4 and 5.
		expect(rowIndices).toEqual(['4', '5']);
	});

	it('applies the page after the sort (filter -> sort -> page)', async () => {
		const state = new GridState<Row>(columns);
		state.toggleSort('name', false);
		state.toggleSort('name', false); // desc
		const { container } = render(PagingHarness, { rows: makeRows(5), columns, getRowId, state });
		expect(shownNames(container)).toEqual(['Name 5', 'Name 4']);
	});

	it('shows the last page and asks the host for it when rows go away', async () => {
		const { container, component, rerender } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId,
			initialPage: 3
		});
		expect(shownNames(container)).toEqual(['Name 5']);

		await rerender({ rows: makeRows(3) });
		expect(shownNames(container)).toEqual(['Name 3']);
		expect(component.getAsked()).toEqual([2]);
		expect(component.getPage()).toBe(2);
		expect(component.getInfos().at(-1)).toEqual({ pageCount: 2, rowCount: 3 });
	});

	it('keeps the page when rows are reloaded and the page is still in range', async () => {
		const { container, component, rerender } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId,
			initialPage: 2
		});
		await rerender({ rows: makeRows(6) });
		expect(shownNames(container)).toEqual(['Name 3', 'Name 4']);
		expect(component.getAsked()).toEqual([]);
	});

	it('clamps a page that is out of range at mount, and one below 1', async () => {
		const { container, component } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId,
			initialPage: 9
		});
		expect(shownNames(container)).toEqual(['Name 5']);
		expect(component.getAsked()).toEqual([3]);

		component.setPage(0);
		await tick();
		expect(shownNames(container)).toEqual(['Name 1', 'Name 2']);
		expect(component.getAsked()).toEqual([3, 1]);
	});

	it('shows the clamped page once to a host that does not answer, without a loop', async () => {
		const { container, component, rerender } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId,
			initialPage: 3,
			follow: false
		});
		await rerender({ rows: makeRows(3) });
		await tick();
		expect(shownNames(container)).toEqual(['Name 3']);
		expect(component.getAsked()).toEqual([2]);
	});

	it('goes back to page 1 when a filter changes, and the counts follow', async () => {
		const state = new GridState<Row>(columns);
		const { container, component } = render(PagingHarness, {
			rows: makeRows(9),
			columns,
			getRowId,
			state,
			initialPage: 2
		});
		expect(shownNames(container)).toEqual(['Name 3', 'Name 4']);

		state.setFilter({ field: 'category', op: 'eq', value: 'Odd' });
		await tick();
		// 5 odd rows -> 3 pages; page 2 would still exist, yet page 1 is asked for, once.
		expect(component.getAsked()).toEqual([1]);
		expect(component.getPage()).toBe(1);
		expect(shownNames(container)).toEqual(['Name 1', 'Name 3']);
		expect(component.getInfos().at(-1)).toEqual({ pageCount: 3, rowCount: 5 });

		component.setPage(3);
		await tick();
		state.clearFilters();
		await tick();
		expect(component.getAsked()).toEqual([1, 1]);
		expect(shownNames(container)).toEqual(['Name 1', 'Name 2']);
		expect(component.getInfos().at(-1)).toEqual({ pageCount: 5, rowCount: 9 });
	});

	it('goes back to page 1 when the sort changes, and asks nothing on page 1', async () => {
		const state = new GridState<Row>(columns);
		const { container, component } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId,
			state,
			initialPage: 2
		});
		// The header itself, as a user sorts (Enter on the column's sort button).
		await fireEvent.keyDown(container.querySelector('.header-row .cell-body')!, { key: 'Enter' });
		expect(component.getAsked()).toEqual([1]);
		expect(shownNames(container)).toEqual(['Name 1', 'Name 2']);

		state.toggleSort('name', false); // desc, already on page 1
		await tick();
		expect(component.getAsked()).toEqual([1]);
		expect(shownNames(container)).toEqual(['Name 5', 'Name 4']);
	});

	it('reports 0 pages when a filter leaves no row, and shows the empty state', async () => {
		const state = new GridState<Row>(columns);
		const { container, component } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId,
			state,
			initialPage: 2
		});
		state.setFilter({ field: 'name', op: 'eq', value: 'nobody' });
		await tick();
		expect(component.getInfos().at(-1)).toEqual({ pageCount: 0, rowCount: 0 });
		expect(component.getPage()).toBe(1);
		expect(container.querySelector('.empty-row')).not.toBeNull();
	});

	it('follows a page size the host changes', async () => {
		const { container, component } = render(PagingHarness, {
			rows: makeRows(5),
			columns,
			getRowId,
			initialPage: 3
		});
		component.setPageSize(4);
		await tick();
		// Page 3 of 2 pages: the last one.
		expect(shownNames(container)).toEqual(['Name 5']);
		expect(component.getAsked()).toEqual([2]);
		expect(component.getInfos().at(-1)).toEqual({ pageCount: 2, rowCount: 5 });

		component.setPageSize(undefined);
		await tick();
		expect(shownNames(container)).toHaveLength(5);
	});

	describe('row selection', () => {
		it('keeps the selected rows across pages', async () => {
			const { component } = render(PagingHarness, {
				rows: makeRows(5),
				columns,
				getRowId,
				selectable: true
			});
			await fireEvent.click(screen.getByRole('checkbox', { name: 'Name 1を選択' }));
			component.setPage(2);
			await tick();
			expect(component.getSelected()).toEqual([1]);
			await fireEvent.click(screen.getByRole('checkbox', { name: 'Name 4を選択' }));
			expect(component.getSelected()).toEqual([1, 4]);

			component.setPage(1);
			await tick();
			expect(
				(screen.getByRole('checkbox', { name: 'Name 1を選択' }) as HTMLInputElement).checked
			).toBe(true);
		});

		it('the header box selects and clears the rows of the page shown only', async () => {
			const { component } = render(PagingHarness, {
				rows: makeRows(5),
				columns,
				getRowId,
				selectable: true
			});
			const all = () =>
				screen.getByRole('checkbox', {
					name: /このページの\d件をすべて選択/
				}) as HTMLInputElement;
			expect(all().getAttribute('aria-label')).toBe('このページの2件をすべて選択（全5件のうち）');

			await fireEvent.click(all());
			expect(component.getSelected()).toEqual([1, 2]);
			expect(all().checked).toBe(true);

			component.setPage(3);
			await tick();
			// Rows are selected, but none of this page: not checked, not mixed.
			expect(all().getAttribute('aria-label')).toBe('このページの1件をすべて選択（全5件のうち）');
			expect(all().checked).toBe(false);
			expect(all().indeterminate).toBe(false);
			await fireEvent.click(all());
			expect(component.getSelected()).toEqual([1, 2, 5]);

			// Clearing acts on this page's rows only.
			await fireEvent.click(all());
			expect(component.getSelected()).toEqual([1, 2]);
		});

		it('still drops a selected row that a filter removes from the list', async () => {
			const state = new GridState<Row>(columns);
			const { component } = render(PagingHarness, {
				rows: makeRows(5),
				columns,
				getRowId,
				state,
				selectable: true
			});
			await fireEvent.click(screen.getByRole('checkbox', { name: 'Name 1を選択' }));
			await fireEvent.click(screen.getByRole('checkbox', { name: 'Name 2を選択' }));
			state.setFilter({ field: 'category', op: 'eq', value: 'Odd' });
			await tick();
			expect(component.getSelected()).toEqual([1]);
		});
	});

	describe('active cell', () => {
		it('moves to the first row of the new page, same column, scrolled to the top', async () => {
			const { container, component } = render(PagingHarness, {
				rows: makeRows(60),
				columns,
				getRowId,
				initialPageSize: 30
			});
			const grid = screen.getByRole('grid');
			await fireEvent.pointerDown(cellAt(container, 1, 'category'));
			grid.scrollTop = 320;
			await fireEvent.scroll(grid);

			component.setPage(2);
			await tick();
			expect(grid.scrollTop).toBe(0);
			const active = activeDescendant(grid);
			expect(active).toBe(cellAt(container, 0, 'category'));
			expect(active.closest('.row')?.textContent).toContain('Name 31');
			// The row drawn outside the window (#1016) is never one of another page.
			expect(container.querySelector('.row.outside-window')).toBeNull();
		});

		it('moves the cursor onto the page when paging is turned on after the mount', async () => {
			const { container, component } = render(PagingHarness, {
				rows: makeRows(30),
				columns,
				getRowId
			});
			// Unpaged first (the harness mounts paged), then paging turned on.
			component.setPageSize(undefined);
			await tick();
			const grid = screen.getByRole('grid');
			await fireEvent.pointerDown(cellAt(container, 3, 'category'));
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 4');

			component.setPageSize(2);
			await tick();
			const active = activeDescendant(grid);
			expect(active).toBe(cellAt(container, 0, 'category'));
			expect(active.closest('.row')?.textContent).toContain('Name 1');
		});

		it('keeps the cursor on the same record when paging is turned off', async () => {
			const { container, component } = render(PagingHarness, {
				rows: makeRows(30),
				columns,
				getRowId,
				initialPageSize: 5,
				initialPage: 2
			});
			const grid = screen.getByRole('grid');
			await fireEvent.pointerDown(cellAt(container, 1, 'category'));
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 7');

			component.setPageSize(undefined);
			await tick();
			const active = activeDescendant(grid);
			expect(active).toBe(cellAt(container, 6, 'category'));
			expect(active.closest('.row')?.textContent).toContain('Name 7');
		});

		it('finds the same record by id when the rows change as paging is turned off', async () => {
			const rows = makeRows(10);
			const { container, component } = render(PagingHarness, {
				rows,
				columns,
				getRowId,
				initialPageSize: 2,
				initialPage: 2
			});
			const grid = screen.getByRole('grid');
			await fireEvent.pointerDown(cellAt(container, 0, 'name'));
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 3');

			// One update: paging off and row 1 gone (the old page offset would land on Name 4).
			component.setPageSize(undefined);
			component.setRows(rows.slice(1));
			await tick();
			const active = activeDescendant(grid);
			expect(active).toBe(cellAt(container, 1, 'name'));
			expect(active.closest('.row')?.textContent).toContain('Name 3');
		});

		it('drops the cursor when the grid switches into server mode from a page', async () => {
			const rows = makeRows(10);
			const { container, rerender } = render(PagingHarness, {
				rows,
				columns,
				getRowId,
				initialPageSize: 2,
				initialPage: 2
			});
			const grid = screen.getByRole('grid');
			await fireEvent.pointerDown(cellAt(container, 0, 'name'));
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 3');

			// Sparse rows: index 0 is not loaded yet (`getRowId(undefined)` would throw).
			const sparse: Row[] = [];
			sparse[5] = rows[5];
			await rerender({ mode: 'server', rows: sparse, totalRows: 10 });
			await tick();
			expect(grid.hasAttribute('aria-activedescendant')).toBe(false);
		});

		it('stays without a cursor when there was none', async () => {
			const { component } = render(PagingHarness, { rows: makeRows(5), columns, getRowId });
			component.setPage(2);
			await tick();
			expect(screen.getByRole('grid').hasAttribute('aria-activedescendant')).toBe(false);
		});

		it('keeps PageDown / PageUp and the arrow keys inside the page', async () => {
			const { container, component } = render(PagingHarness, {
				rows: makeRows(7),
				columns,
				getRowId,
				initialPageSize: 3,
				initialPage: 2
			});
			const grid = screen.getByRole('grid');
			await fireEvent.pointerDown(cellAt(container, 0, 'name'));
			await fireEvent.keyDown(grid, { key: 'PageDown' });
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 6');
			await fireEvent.keyDown(grid, { key: 'ArrowDown' });
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 6');
			await fireEvent.keyDown(grid, { key: 'PageUp' });
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 4');
			await fireEvent.keyDown(grid, { key: 'ArrowUp' });
			expect(activeDescendant(grid).closest('.row')?.textContent).toContain('Name 4');
			expect(component.getAsked()).toEqual([]);
		});

		it('closes an open editor when the page changes', async () => {
			const editable: GridColumn<Row>[] = [
				{ id: 'name', header: 'Name', accessor: 'name', editable: true },
				columns[1]
			];
			const onCellEdit = vi.fn();
			const { container, component } = render(PagingHarness, {
				rows: makeRows(5),
				columns: editable,
				getRowId,
				onCellEdit
			});
			await fireEvent.dblClick(cellAt(container, 0, 'name'));
			expect(container.querySelector('.cell input')).not.toBeNull();
			component.setPage(2);
			await tick();
			expect(container.querySelector('.cell input')).toBeNull();
			expect(onCellEdit).not.toHaveBeenCalled();
		});

		// PR #1080 review: a mouse press on the host's pager blurs the editor
		// BEFORE its click turns the page, so the typed value is already on its
		// way to `onCellEdit` when the page changes. That save is not undone,
		// and its failure must still reach the user although the row (and the
		// editor that would show the error) is on another page.
		async function typeThenPressPager(
			container: HTMLElement,
			component: { setPage: (page: number) => void }
		) {
			const pagerNext = document.createElement('button');
			document.body.append(pagerNext);
			await fireEvent.dblClick(cellAt(container, 0, 'name'));
			const editor = container.querySelector<HTMLInputElement>('.cell input')!;
			editor.focus();
			await fireEvent.input(editor, { target: { value: 'Typed' } });
			// The browser's order for a mouse press on another control.
			pagerNext.focus();
			// A save that settles at once fails here, before the click.
			await tick();
			await fireEvent.click(pagerNext);
			component.setPage(2);
			await tick();
			pagerNext.remove();
		}
		const editableColumns: GridColumn<Row>[] = [
			{ id: 'name', header: 'Name', accessor: 'name', editable: true },
			columns[1]
		];

		it('a pager press after typing saves the typed value (blur comes before the click)', async () => {
			const onCellEdit = vi.fn();
			const { container, component } = render(PagingHarness, {
				rows: makeRows(5),
				columns: editableColumns,
				getRowId,
				onCellEdit
			});
			await typeThenPressPager(container, component);
			expect(onCellEdit).toHaveBeenCalledTimes(1);
			expect(onCellEdit.mock.calls[0][0]).toMatchObject({
				rowId: 1,
				field: 'name',
				value: 'Typed'
			});
			expect(shownNames(container)).toEqual(['Name 3', 'Name 4']);
			expect(container.querySelector('.cell input')).toBeNull();
			expect(screen.queryByRole('alert')).toBeNull();
		});

		it.each([
			[
				'throws at once',
				() => {
					throw new Error('Rejected early');
				}
			],
			['rejects before the click', () => Promise.reject(new Error('Rejected early'))]
		])('keeps a save that %s as a notice when the page changes', async (_label, save) => {
			const onCellEdit = vi.fn(save);
			const { container, component } = render(PagingHarness, {
				rows: makeRows(5),
				columns: editableColumns,
				getRowId,
				getRowLabel: (row: Row) => `Row ${row.id}`,
				onCellEdit
			});
			await typeThenPressPager(container, component);
			expect(onCellEdit).toHaveBeenCalledTimes(1);
			expect(container.querySelector('.cell input')).toBeNull();
			const alert = screen.getByRole('alert');
			expect(alert.textContent).toContain('Rejected early');
			expect(alert.textContent).toContain('Row 1');
			expect(shownNames(container)).toEqual(['Name 3', 'Name 4']);
		});

		it('shows a save that fails after the page moved on, until it is dismissed', async () => {
			let reject!: (error: Error) => void;
			const onCellEdit = vi.fn(() => new Promise<void>((_resolve, fail) => void (reject = fail)));
			const { container, component } = render(PagingHarness, {
				rows: makeRows(5),
				columns: editableColumns,
				getRowId,
				getRowLabel: (row: Row) => `Row ${row.id}`,
				onCellEdit
			});
			await typeThenPressPager(container, component);
			expect(onCellEdit).toHaveBeenCalledTimes(1);
			expect(screen.queryByRole('alert')).toBeNull();

			reject(new Error('Server said no'));
			await tick();
			await tick();
			const alert = screen.getByRole('alert');
			expect(alert.textContent).toContain('Server said no');
			expect(alert.textContent).toContain('Name');
			expect(alert.textContent).toContain('Row 1');
			// The dismiss button sits beside the live region, not in it (#1055).
			expect(alert.querySelector('button')).toBeNull();
			// The page the user moved to is left alone.
			expect(shownNames(container)).toEqual(['Name 3', 'Name 4']);
			expect(component.getPage()).toBe(2);

			// It survives another page change, and goes away only when dismissed.
			component.setPage(3);
			await tick();
			expect(screen.getByRole('alert').textContent).toContain('Server said no');
			await fireEvent.click(screen.getByRole('button', { name: '閉じる' }));
			expect(screen.queryByRole('alert')).toBeNull();
		});

		it('says nothing when the save started before the page change succeeds', async () => {
			let resolve!: () => void;
			const onCellEdit = vi.fn(() => new Promise<void>((done) => void (resolve = done)));
			const { container, component } = render(PagingHarness, {
				rows: makeRows(5),
				columns: editableColumns,
				getRowId,
				onCellEdit
			});
			await typeThenPressPager(container, component);
			resolve();
			await tick();
			await tick();
			expect(screen.queryByRole('alert')).toBeNull();
		});
	});

	describe('where pageSize is ignored', () => {
		it('server mode: lists the rows as given, warns once, reports nothing', async () => {
			const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
			const { container, component, rerender } = render(PagingHarness, {
				rows: makeRows(5),
				columns,
				getRowId,
				mode: 'server',
				totalRows: 5,
				initialPage: 2
			});
			expect(shownNames(container)).toHaveLength(5);
			await rerender({ rows: makeRows(5) });
			expect(warn).toHaveBeenCalledTimes(1);
			expect(warn.mock.calls[0][0]).toContain('pageSize is ignored in server mode');
			expect(component.getInfos()).toEqual([]);
			expect(component.getAsked()).toEqual([]);
		});

		it('groupBy: lists every group, warns once, reports one page', async () => {
			const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
			const state = new GridState<Row>(columns);
			const { container, component } = render(PagingHarness, {
				rows: makeRows(5),
				columns,
				getRowId,
				state,
				initialPage: 2
			});
			state.setGroupBy('category');
			await tick();
			expect(shownNames(container)).toHaveLength(5);
			expect(container.querySelectorAll('.group-header-row')).toHaveLength(2);
			expect(warn).toHaveBeenCalledTimes(1);
			expect(warn.mock.calls[0][0]).toContain('pageSize is ignored while state.groupBy is set');
			expect(component.getInfos().at(-1)).toEqual({ pageCount: 1, rowCount: 5 });
			expect(component.getAsked()).toEqual([1]);

			// Paging comes back with the grouping gone.
			state.setGroupBy(null);
			await tick();
			expect(shownNames(container)).toEqual(['Name 1', 'Name 2']);
			expect(component.getInfos().at(-1)).toEqual({ pageCount: 3, rowCount: 5 });
			expect(warn).toHaveBeenCalledTimes(1);
		});
	});
});
