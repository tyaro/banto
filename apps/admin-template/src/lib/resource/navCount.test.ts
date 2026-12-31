import { describe, expect, it } from 'vitest';
import type { FormSchema } from '@banto/forms';
import type { FilterState } from '@banto/grid-svelte';
import { resourceColumns } from './columns';
import {
	assertNavCount,
	navCountListParams,
	navCountProblem,
	serverListFieldIds,
	type NavCountDefinition
} from './navCount';
import { defineResource, type AppResourceDefinition, type ResourceListView } from './types';

const schema: FormSchema = {
	fields: [
		{ name: 'title', label: 'Title', type: 'text' },
		{ name: 'dueOn', label: 'Due', type: 'date' },
		{ name: 'secret', label: 'Secret', type: 'password' },
		{ name: 'scan', label: 'Scan', type: 'file' }
	]
};

const overdue: ResourceListView = {
	id: 'overdue',
	label: () => 'Overdue',
	filters: [{ field: 'dueOn', op: 'lt', value: '2026-12-31' }],
	sort: [{ field: 'dueOn', direction: 'asc' }]
};

function definition(
	overrides: {
		views?: ResourceListView[];
		loadModes?: readonly ('server' | 'client')[];
		view?: string;
	} = {}
): NavCountDefinition {
	return {
		name: 'inspections',
		schema,
		list: {
			views: overrides.views ?? [overdue],
			...(overrides.loadModes ? { loadModes: overrides.loadModes } : {})
		},
		nav: { count: { view: overrides.view ?? 'overdue', label: (count) => `${count} overdue` } }
	};
}

describe('nav.count: what a definition may declare (#1366)', () => {
	it('passes a view whose conditions the server list has columns for', () => {
		expect(navCountProblem(definition())).toBeNull();
		expect(navCountProblem(definition({ loadModes: ['client', 'server'] }))).toBeNull();
		expect(() => assertNavCount(definition())).not.toThrow();
	});

	it('passes a definition without a count, or without a nav entry', () => {
		expect(navCountProblem({ name: 'a', nav: {} })).toBeNull();
		expect(navCountProblem({ name: 'a', nav: false })).toBeNull();
		expect(navCountProblem({ name: 'a' })).toBeNull();
	});

	it.each([
		['a view id the definition does not have', definition({ view: 'late' }), /'late'/],
		[
			'a view with a required argument',
			definition({ views: [{ ...overdue, args: { after: 'required' } }] }),
			/required argument/
		],
		['a client-only list', definition({ loadModes: ['client'] }), /'server' load mode/],
		[
			'a filter on a field the server list has no column for',
			definition({
				views: [{ ...overdue, filters: [{ field: 'category', op: 'eq', value: 'a' }] }]
			}),
			/'category'/
		],
		[
			'a filter on a field that is no column (a file field)',
			definition({
				views: [{ ...overdue, filters: [{ field: 'scan', op: 'is_null', value: null }] }]
			}),
			/'scan'/
		],
		[
			'a sort on a field the server list has no column for',
			definition({ views: [{ ...overdue, sort: [{ field: 'rank', direction: 'asc' }] }] }),
			/'rank'/
		]
	])('refuses %s', (_name, broken, message) => {
		expect(navCountProblem(broken)).toMatch(message);
		expect(navCountProblem(broken)).toMatch(/^resource 'inspections': nav\.count /);
		expect(() => assertNavCount(broken)).toThrow(message);
	});

	it('an optional argument is no obstacle (the count is the view without it)', () => {
		const view = { ...overdue, args: { after: 'optional' as const } };
		expect(navCountProblem(definition({ views: [view] }))).toBeNull();
	});

	it('defineResource throws for a count that cannot work', () => {
		const broken = {
			...definition({ loadModes: ['client'] }),
			path: '/settings',
			label: 'Inspections',
			nav: { icon: (() => null) as never, count: { view: 'overdue', label: () => '' } }
		} as unknown as AppResourceDefinition;
		expect(() => defineResource(broken)).toThrow(/nav\.count needs the 'server' load mode/);
	});

	it('names the columns the list itself derives (id + every field but password and file)', () => {
		const columns = resourceColumns({ schema } as unknown as AppResourceDefinition);
		expect(serverListFieldIds({ schema })).toEqual(columns.map((column) => column.id));
		expect(serverListFieldIds({ schema })).toEqual(['id', 'title', 'dueOn']);
		expect(serverListFieldIds({})).toEqual(['id']);
	});
});

describe('nav.count: what counting a view asks', () => {
	it("sends the view's filters and search, no sort, and no rows", () => {
		expect(navCountListParams({ ...overdue, search: '  pump ' })).toEqual({
			sort: [],
			filters: [{ field: 'dueOn', op: 'lt', value: '2026-12-31' }],
			search: 'pump',
			pagination: { offset: 0, limit: 0 }
		});
		expect(navCountListParams({ id: 'all', label: () => 'All' })).toEqual({
			sort: [],
			filters: [],
			pagination: { offset: 0, limit: 0 }
		});
	});

	it('reads a filters getter on every call (so "today" is built each time)', () => {
		let today = '2026-12-31';
		const view: ResourceListView = {
			id: 'overdue',
			label: () => 'Overdue',
			get filters(): FilterState[] {
				return [{ field: 'dueOn', op: 'lt', value: today }];
			}
		};
		expect(navCountListParams(view).filters[0]?.value).toBe('2026-12-31');
		today = '2027-01-01';
		expect(navCountListParams(view).filters[0]?.value).toBe('2027-01-01');
	});
});
