/**
 * #1366: a resource's `nav.count` (a view's id) as the navigation entry's
 * count. Made-up definitions on '/settings' (a route every scaffold preset
 * keeps), so the sample resource is not needed.
 */
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Component } from 'svelte';
import type { FormSchema } from '@banto/forms';
import type { FilterState } from '@banto/grid-svelte';

const provider = vi.hoisted(() => ({
	getList: vi.fn(async (_resource: string, _params: unknown) => ({ rows: [], totalCount: 7 }))
}));
const state = vi.hoisted(() => ({ base: '' }));
vi.mock('$app/paths', () => ({
	resolve: (path: string) => `${state.base}/${path}`
}));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	getDataProvider: () => provider
}));

import {
	navBadgeItems,
	navCountEntries,
	navItems,
	navSections,
	resourceNavCount,
	type NavItem
} from './navigation';
import type { AppResourceDefinition, ResourceListView } from './resource/types';

const schema: FormSchema = {
	fields: [
		{ name: 'title', label: 'Title', type: 'text' },
		{ name: 'dueOn', label: 'Due', type: 'date' }
	]
};

let today = '2026-12-31';
const overdue: ResourceListView = {
	id: 'overdue',
	label: () => 'Overdue',
	get filters(): FilterState[] {
		return [{ field: 'dueOn', op: 'lt', value: today }];
	},
	sort: [{ field: 'dueOn', direction: 'asc' }],
	search: 'pump'
};

function resource(overrides: Partial<AppResourceDefinition> = {}): AppResourceDefinition {
	return {
		name: 'inspections',
		label: 'Inspections',
		path: '/settings',
		schema,
		capabilities: { list: true },
		list: { views: [overdue] },
		nav: {
			icon: (() => null) as unknown as Component,
			count: { view: 'overdue', label: (count) => `${count} overdue` }
		},
		...overrides
	} as AppResourceDefinition;
}

afterEach(() => {
	provider.getList.mockClear();
	state.base = '';
	today = '2026-12-31';
	vi.restoreAllMocks();
});

describe('resourceNavCount', () => {
	it('counts the view on the server: its filters and search, limit 0, totalCount', async () => {
		const count = resourceNavCount(resource());
		expect(await count?.read()).toBe(7);
		expect(provider.getList).toHaveBeenCalledExactlyOnceWith('inspections', {
			sort: [],
			filters: [{ field: 'dueOn', op: 'lt', value: '2026-12-31' }],
			search: 'pump',
			pagination: { offset: 0, limit: 0 }
		});
	});

	it('reads the view again on every count (a filters getter gives a new "today")', async () => {
		const count = resourceNavCount(resource());
		await count?.read();
		today = '2027-01-01';
		await count?.read();
		const sent = provider.getList.mock.calls.map(
			([, params]) => (params as { filters: FilterState[] }).filters[0]?.value
		);
		expect(sent).toEqual(['2026-12-31', '2027-01-01']);
	});

	it('links to the view on the server, exactly - under the base path too', () => {
		const count = resourceNavCount(resource());
		expect(count?.href?.()).toBe('/settings?view=overdue&view.strict=server');
		state.base = '/banto';
		expect(count?.href?.()).toBe('/banto/settings?view=overdue&view.strict=server');
	});

	it("is read again by the resource's own changes, with the declared label and interval", () => {
		const count = resourceNavCount(resource());
		expect(count?.resources).toEqual(['inspections']);
		expect(count?.label(3)).toBe('3 overdue');
		expect(count && 'intervalMs' in count).toBe(false);

		const slow = resource();
		(slow.nav as { count: { intervalMs?: number } }).count.intervalMs = 600_000;
		expect(resourceNavCount(slow)?.intervalMs).toBe(600_000);
	});

	it('gives no count without a declaration', () => {
		expect(resourceNavCount(resource({ nav: false }))).toBeUndefined();
		expect(
			resourceNavCount(resource({ nav: { icon: (() => null) as unknown as Component } }))
		).toBeUndefined();
	});

	it.each([
		['a client-only list', { list: { views: [overdue], loadModes: ['client'] as const } }],
		['a view the definition does not have', { list: { views: [] } }],
		[
			'a view with a required argument',
			{ list: { views: [{ ...overdue, filters: [], args: { after: 'required' as const } }] } }
		],
		[
			'a condition on a field the server list has no column for',
			{
				list: {
					views: [{ ...overdue, filters: [{ field: 'category', op: 'eq', value: 'a' }] }]
				}
			}
		]
	])('gives no count, and says why, for %s', (_name, overrides) => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => {});
		expect(resourceNavCount(resource(overrides as Partial<AppResourceDefinition>))).toBeUndefined();
		expect(error).toHaveBeenCalledOnce();
		expect(String(error.mock.calls[0]?.[0])).toMatch(/resource 'inspections': nav\.count /);
		expect(provider.getList).not.toHaveBeenCalled();
	});
});

describe('navCountEntries / navBadgeItems', () => {
	const count = { read: async () => 1, label: (n: number) => `${n}` };
	const added = [
		{ path: '/a', label: () => 'a', icon: 'settings', count, badgeResource: 'a' },
		{ path: '/b', label: () => 'b', icon: 'settings', count, adminOnly: true },
		{ path: '/c', label: () => 'c', icon: 'settings', badgeResource: 'c' }
	] as unknown as NavItem[];

	const paths = (role: 'admin' | 'viewer') =>
		navCountEntries(navSections({ publicViewer: false, role })).map((entry) => entry.path);

	it("an admin-only entry's count is asked for by an admin only", () => {
		navItems.push(...added);
		try {
			expect(paths('admin')).toEqual(['/a', '/b']);
			expect(paths('viewer')).toEqual(['/a']);
		} finally {
			navItems.splice(navItems.length - added.length, added.length);
		}
	});

	it('an entry with a count and a badge resource has its unseen changes not counted', () => {
		expect(navBadgeItems(added).map((item) => item.path)).toEqual(['/c']);
	});
});
