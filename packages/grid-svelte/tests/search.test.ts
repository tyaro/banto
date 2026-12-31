/**
 * The client-mode quick search (Issue #555): `searchRows` against the cases
 * shared with banto-storage's SQL (SQLite + PostgreSQL) and the InMemory
 * provider (`crates/banto-storage/testdata/list-search-parity.json`). The
 * text columns are the ones whose `filterType` is text (the default).
 */
import { describe, expect, it } from 'vitest';
import foldFixture from '../../../crates/banto-storage/testdata/list-search-fold-parity.json';
import searchFixture from '../../../crates/banto-storage/testdata/list-search-parity.json';
import { filterRows } from '../src/core/filter';
import { searchableColumns, searchRows } from '../src/core/search';
import type { FilterState, GridColumn } from '../src/types';

interface SearchRow {
	id: number;
	name: string;
	note: string | null;
	price: number;
	day: string | null;
}

const fixture = searchFixture as {
	textFields: string[];
	rows: SearchRow[];
	cases: { name: string; search: string | null; filters?: FilterState[]; expectedIds: number[] }[];
};

const columns: GridColumn<SearchRow>[] = [
	{ id: 'id', header: 'ID', accessor: 'id', filterType: 'number' },
	{ id: 'name', header: 'Name', accessor: 'name' },
	{ id: 'note', header: 'Note', accessor: (row) => row.note, filterType: 'text' },
	{ id: 'price', header: 'Price', accessor: 'price', filterType: 'number' },
	{ id: 'day', header: 'Day', accessor: 'day', filterType: 'date' }
];

describe('searchRows: the shared parity fixture', () => {
	it('looks in exactly the fixture text fields', () => {
		expect(searchableColumns(columns).map((column) => column.id)).toEqual(fixture.textFields);
	});

	for (const { name, search, filters, expectedIds } of fixture.cases) {
		it(name, () => {
			const filtered = filterRows(fixture.rows, filters ?? [], columns);
			const ids = searchRows(filtered, search ?? undefined, columns).map((row) => row.id);
			expect(ids).toEqual(expectedIds);
		});
	}

	it('returns the same array for a blank term', () => {
		expect(searchRows(fixture.rows, '  ', columns)).toBe(fixture.rows);
	});
});

describe('searchFold columns: the shared parity fixture (#1357)', () => {
	type Row = Record<string, unknown>;
	const fold = foldFixture as {
		textFields: string[];
		foldedFields: string[];
		rows: Row[];
		cases: {
			name: string;
			search: string | null;
			filters?: FilterState[];
			expectedIds: number[];
		}[];
	};
	// The fixture's columns: its text fields, and a number column for every other key.
	const foldColumns: GridColumn<Row>[] = Object.keys(fold.rows[0]).map((field) => ({
		id: field,
		header: field,
		accessor: field,
		filterType: fold.textFields.includes(field) ? 'text' : 'number',
		searchFold: fold.foldedFields.includes(field)
	}));

	it('looks in exactly the fixture text fields', () => {
		expect(searchableColumns(foldColumns).map((column) => column.id)).toEqual(fold.textFields);
	});

	for (const { name, search, filters, expectedIds } of fold.cases) {
		it(name, () => {
			const filtered = filterRows(fold.rows, filters ?? [], foldColumns);
			const ids = searchRows(filtered, search ?? undefined, foldColumns).map((row) => row.id);
			expect(ids).toEqual(expectedIds);
		});
	}

	const spelled = [
		{ id: 1, name: 'É ｱ' },
		{ id: 2, name: null }
	];
	const nameColumn = (searchFold?: boolean): GridColumn<Row>[] => [
		{ id: 'name', header: 'Name', accessor: 'name', searchFold }
	];
	const found = (columns: GridColumn<Row>[], term: string) => [
		searchRows<Row>(spelled, term, columns).map((row) => row.id),
		filterRows<Row>(spelled, [{ field: 'name', op: 'contains', value: term }], columns).map(
			(row) => row.id
		)
	];

	it('leaves an unmarked column as it was, and reverses it when marked', () => {
		expect(found(nameColumn(), 'é')).toEqual([[1], [1]]);
		expect(found(nameColumn(true), 'é')).toEqual([[], []]);
		expect(found(nameColumn(), 'ア')).toEqual([[], []]);
		expect(found(nameColumn(true), 'ア')).toEqual([[1], [1]]);
	});

	it('matches NULL with an empty contains only on an unmarked column', () => {
		const empty: FilterState[] = [{ field: 'name', op: 'contains', value: '' }];
		expect(filterRows<Row>(spelled, empty, nameColumn())).toHaveLength(2);
		expect(filterRows<Row>(spelled, empty, nameColumn(true))).toHaveLength(1);
	});
});
