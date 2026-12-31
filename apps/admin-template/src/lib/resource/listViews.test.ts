import { GridState, type GridColumn } from '@banto/grid-svelte';
import { describe, expect, it } from 'vitest';
import {
	SAVED_VIEW_LIMIT,
	VIEW_ARG_PREFIX,
	canSaveListViews,
	cleanViewArgValue,
	hasRequiredViewArg,
	isViewArgName,
	menuViews,
	presetViewFromUrl,
	presetViewLinkRequest,
	serverStrictViewHref,
	VIEW_STRICT_PARAM,
	VIEW_STRICT_SERVER,
	viewFitsFields,
	viewLinkId,
	viewLinkParamNames,
	definitionPinned,
	newSavedViewId,
	parseSavedViews,
	presetViewContent,
	removeSavedView,
	sameViewContent,
	savedViewsKey,
	serializeSavedViews,
	upsertSavedView,
	viewForFields,
	type SavedListView,
	newSharedViewId,
	parseSharedViews,
	sharedViewsSupported
} from './listViews';
import type { ResourceListView } from './types';

const lowStock = {
	sort: [{ field: 'stock', direction: 'asc' as const }],
	filters: [{ field: 'stock', op: 'lt' as const, value: 50 }],
	search: ''
};

function saved(id: string, label: string): SavedListView {
	return { id, label, ...lowStock };
}

describe('savedViewsKey', () => {
	it('builds a UI settings key, or null when the name cannot form one', () => {
		expect(savedViewsKey('items')).toBe('list.views.items');
		expect(savedViewsKey('in ventory')).toBeNull();
		expect(savedViewsKey('x'.repeat(60))).toBeNull();
	});
});

describe('canSaveListViews', () => {
	it('allows real accounts, the local desktop session and the demo session (no kind)', () => {
		expect(canSaveListViews({ status: 'active', kind: 'account' })).toBe(true);
		expect(canSaveListViews({ status: 'active', kind: 'local' })).toBe(true);
		expect(canSaveListViews({ status: 'active', kind: null })).toBe(true);
		expect(canSaveListViews({ status: 'active' })).toBe(true);
	});

	it('refuses grant sessions (public viewer) and anything not active', () => {
		expect(canSaveListViews({ status: 'active', kind: 'publicViewer' })).toBe(false);
		expect(canSaveListViews({ status: 'active', kind: 'someOtherGrant' })).toBe(false);
		expect(canSaveListViews({ status: 'none', kind: 'account' })).toBe(false);
		expect(canSaveListViews({ status: 'unknown', kind: null })).toBe(false);
	});
});

describe('presetViewContent / viewForFields / sameViewContent', () => {
	it('fills missing parts and drops entries on unknown fields', () => {
		const content = presetViewContent({
			id: 'x',
			label: () => 'x',
			filters: [
				{ field: 'stock', op: 'lt', value: 50 },
				{ field: 'category', op: 'eq', value: 'tea' }
			]
		});
		expect(content.sort).toEqual([]);
		expect(content.search).toBe('');
		expect(viewForFields(content, ['id', 'stock']).filters).toEqual([
			{ field: 'stock', op: 'lt', value: 50 }
		]);
	});

	it('compares sort, filters and the trimmed search term', () => {
		expect(sameViewContent(lowStock, { ...lowStock, search: '  ' })).toBe(true);
		expect(sameViewContent(lowStock, { ...lowStock, search: 'tea' })).toBe(false);
		expect(sameViewContent(lowStock, { ...lowStock, sort: [] })).toBe(false);
	});
});

describe('pinned columns in a view (#713)', () => {
	interface Row {
		id: number;
		code: string;
		name: string;
		stock: number;
	}
	// `code` is pinned by the definition.
	const columns: GridColumn<Row>[] = [
		{ id: 'id', header: 'ID', accessor: 'id' },
		{ id: 'code', header: 'Code', accessor: 'code', pinned: 'left' },
		{ id: 'name', header: 'Name', accessor: 'name' },
		{ id: 'stock', header: 'Stock', accessor: 'stock' }
	];
	const fields = columns.map((column) => column.id);
	const defaults = definitionPinned(columns);

	/** What `ResourceListPage` reads from the grid to save / compare. */
	function contentOf(state: GridState<Row>) {
		return { sort: state.sort, filters: state.filters, search: '', pinned: [...state.pinned] };
	}

	/** What `ResourceListPage` does to a grid when a view is applied. */
	function apply(state: GridState<Row>, content: Parameters<typeof viewForFields>[0]): void {
		const view = viewForFields(content, fields, defaults);
		state.sort = [...view.sort];
		state.filters = [...view.filters];
		if (view.pinned) state.pinned = [...view.pinned];
	}

	it('reads the pinned ids of the column definitions', () => {
		expect(defaults).toEqual(['code']);
		expect(definitionPinned([{ id: 'a' }, { id: 'b' }])).toEqual([]);
	});

	it('a saved view keeps the pinned columns through save -> store -> load -> apply', () => {
		const state = new GridState<Row>(columns);
		state.setColumnPinned('code', false);
		state.setColumnPinned('stock', true);
		state.setColumnPinned('name', true);

		const result = upsertSavedView([], 'Stock first', contentOf(state), () => 'my-1');
		if (result.kind === 'limit') throw new Error('unexpected limit');
		const stored = parseSavedViews(serializeSavedViews(result.views));
		expect(stored?.[0]?.pinned).toEqual(['stock', 'name']);

		// A fresh page: the grid starts from the definitions again.
		const next = new GridState<Row>(columns);
		expect(next.pinned).toEqual(['code']);
		apply(next, stored![0]!);

		expect([...next.pinned].sort()).toEqual(['name', 'stock']);
		// Pinned columns lead, in the grid's own column order.
		expect(next.orderedColumns.map((column) => column.id)).toEqual(['name', 'stock', 'id', 'code']);
		expect(next.pinnedCount).toBe(2);
		// ... and the menu's check mark finds the view again.
		expect(sameViewContent(viewForFields(stored![0]!, fields, defaults), contentOf(next))).toBe(
			true
		);
	});

	it('a saved view with nothing pinned unpins the definition-pinned column', () => {
		const state = new GridState<Row>(columns);
		state.setColumnPinned('code', false);
		const result = upsertSavedView([], 'Flat', contentOf(state), () => 'my-1');
		if (result.kind === 'limit') throw new Error('unexpected limit');
		const stored = parseSavedViews(serializeSavedViews(result.views));
		expect(stored?.[0]?.pinned).toEqual([]);

		const next = new GridState<Row>(columns);
		apply(next, stored![0]!);
		expect(next.pinned).toEqual([]);
	});

	it('a view saved before pinning (no `pinned`) applies the column definitions', () => {
		const old = JSON.stringify({
			version: 1,
			views: [{ id: 'my-old', label: 'Old', ...lowStock }]
		});
		const stored = parseSavedViews(old);
		expect(stored).toHaveLength(1);
		expect(stored![0]).not.toHaveProperty('pinned');

		const state = new GridState<Row>(columns);
		state.setColumnPinned('code', false);
		state.setColumnPinned('name', true);
		apply(state, stored![0]!);

		expect(state.pinned).toEqual(['code']);
		expect(state.sort).toEqual(lowStock.sort);
		expect(sameViewContent(viewForFields(stored![0]!, fields, defaults), contentOf(state))).toBe(
			true
		);
	});

	it('a definition view has no `pinned`, so it also applies the column definitions', () => {
		const content = presetViewContent({ id: 'low-stock', label: () => 'Low', ...lowStock });
		expect(content).not.toHaveProperty('pinned');
		expect(viewForFields(content, fields, defaults).pinned).toEqual(['code']);
		// Without the defaults a missing `pinned` stays missing.
		expect(viewForFields(content, fields)).not.toHaveProperty('pinned');
	});

	it('drops pinned ids the grid has no column for, and repeats', () => {
		const content = { ...lowStock, pinned: ['stock', 'gone', 'stock'] };
		expect(viewForFields(content, fields, defaults).pinned).toEqual(['stock']);
		expect(viewForFields(content, ['id', 'name'], []).pinned).toEqual([]);
	});

	it('compares pinned ids as a set', () => {
		const a = { ...lowStock, pinned: ['name', 'stock'] };
		expect(sameViewContent(a, { ...lowStock, pinned: ['stock', 'name'] })).toBe(true);
		expect(sameViewContent(a, { ...lowStock, pinned: ['stock'] })).toBe(false);
		expect(sameViewContent(a, lowStock)).toBe(false);
		expect(sameViewContent({ ...lowStock, pinned: [] }, lowStock)).toBe(false);
	});

	it('drops a stored view whose `pinned` is malformed, keeping the others', () => {
		const raw = JSON.stringify({
			version: 1,
			views: [
				{ id: 'a', label: 'A', ...lowStock, pinned: 'code' },
				{ id: 'b', label: 'B', ...lowStock, pinned: ['code', 1] },
				{ id: 'c', label: 'C', ...lowStock, pinned: ['code', 'code'] }
			]
		});
		expect(parseSavedViews(raw)).toEqual([{ id: 'c', label: 'C', ...lowStock, pinned: ['code'] }]);
	});

	it('overwriting a view by name replaces its pinned columns', () => {
		const first = upsertSavedView([], 'V', { ...lowStock, pinned: ['code'] }, () => 'my-1');
		if (first.kind === 'limit') throw new Error('unexpected limit');
		const second = upsertSavedView(first.views, 'V', { ...lowStock, pinned: [] }, () => 'my-2');
		if (second.kind === 'limit') throw new Error('unexpected limit');
		expect(second.kind).toBe('replaced');
		expect(second.views).toEqual([{ id: 'my-1', label: 'V', ...lowStock, pinned: [] }]);
	});
});

describe('parseSavedViews / serializeSavedViews', () => {
	it('round-trips', () => {
		const views = [saved('my-1', 'Low'), saved('my-2', 'Other')];
		expect(parseSavedViews(serializeSavedViews(views))).toEqual(views);
	});

	it('rejects a value that is not saved views at all', () => {
		expect(parseSavedViews('not json')).toBeUndefined();
		expect(parseSavedViews('[]')).toBeUndefined();
		expect(parseSavedViews(JSON.stringify({ version: 2, views: [] }))).toBeUndefined();
	});

	it('drops malformed entries and repeated ids, keeping the rest', () => {
		const raw = JSON.stringify({
			version: 1,
			views: [
				saved('my-1', 'Low'),
				{ ...saved('my-2', 'Bad op'), filters: [{ field: 'stock', op: 'nope', value: 1 }] },
				{ ...saved('my-3', '   ') },
				{ id: 'my-4', label: 'No search', sort: [], filters: [] },
				saved('my-1', 'Duplicate')
			]
		});
		expect(parseSavedViews(raw)?.map((view) => view.id)).toEqual(['my-1']);
	});
});

describe('upsertSavedView / removeSavedView', () => {
	it('adds a new name at the end with a fresh id and a trimmed name / term', () => {
		const result = upsertSavedView(
			[saved('my-1', 'Low')],
			'  Tea  ',
			{ ...lowStock, search: ' tea ' },
			() => 'my-new'
		);
		expect(result.kind).toBe('added');
		if (result.kind === 'limit') return;
		expect(result.views.map((view) => view.id)).toEqual(['my-1', 'my-new']);
		expect(result.view).toMatchObject({ id: 'my-new', label: 'Tea', search: 'tea' });
	});

	it('overwrites a view with the same name in place', () => {
		const result = upsertSavedView(
			[saved('my-1', 'Low'), saved('my-2', 'Tea')],
			'Low',
			{ sort: [], filters: [], search: 'x' },
			() => 'unused'
		);
		expect(result.kind).toBe('replaced');
		if (result.kind === 'limit') return;
		expect(result.views.map((view) => view.id)).toEqual(['my-1', 'my-2']);
		expect(result.views[0]).toEqual({
			id: 'my-1',
			label: 'Low',
			sort: [],
			filters: [],
			search: 'x'
		});
	});

	it('refuses a new name past the limit (an overwrite still works)', () => {
		const full = Array.from({ length: SAVED_VIEW_LIMIT }, (_, i) => saved(`my-${i}`, `V${i}`));
		expect(upsertSavedView(full, 'New', lowStock, () => 'my-x').kind).toBe('limit');
		expect(upsertSavedView(full, 'V3', lowStock, () => 'my-x').kind).toBe('replaced');
	});

	it('removes by id', () => {
		expect(removeSavedView([saved('my-1', 'A'), saved('my-2', 'B')], 'my-1')).toEqual([
			saved('my-2', 'B')
		]);
	});
});

describe('newSavedViewId', () => {
	it('never returns an id already taken', () => {
		const randoms = [0.5, 0.5, 0.25];
		const id = newSavedViewId(
			[{ ...saved(`my-${(1).toString(36)}${(0.5).toString(36).slice(2, 8)}`, 'A') }],
			() => randoms.shift() ?? 0.75,
			() => 1
		);
		expect(id).toBe(`my-1${(0.25).toString(36).slice(2, 8)}`);
	});
});

describe('view arguments (#882)', () => {
	const view = (extra: Partial<ResourceListView> = {}): ResourceListView => ({
		id: 'v',
		label: () => 'v',
		filters: [{ field: 'stock', op: 'lt', value: 50 }],
		args: { band: 'required', after: 'optional' },
		filtersFor: (args) =>
			args.band === 'bad'
				? null
				: [
						{ field: 'price', op: 'eq', value: args.band },
						...(args.after ? [{ field: 'updatedAt', op: 'gt' as const, value: args.after }] : [])
					],
		...extra
	});
	const q = (text: string) => new URLSearchParams(text);

	it('names: the prefix and the shape', () => {
		expect(VIEW_ARG_PREFIX).toBe('arg.');
		for (const ok of ['band', 'after', 'a1B']) expect(isViewArgName(ok)).toBe(true);
		for (const bad of ['', 'Band', '1a', 'a-b', 'a.b', 'a_b'])
			expect(isViewArgName(bad)).toBe(false);
	});

	it('values: trimmed; empty, long or control characters are refused', () => {
		expect(cleanViewArgValue('  x ')).toBe('x');
		expect(cleanViewArgValue('   ')).toBeNull();
		expect(cleanViewArgValue('a'.repeat(201))).toBeNull();
		expect(cleanViewArgValue('a'.repeat(200))).not.toBeNull();
		expect(cleanViewArgValue('a\nb')).toBeNull();
		expect(cleanViewArgValue('a\u007fb')).toBeNull();
	});

	it('reads the declared names and adds the conditions after the fixed ones', () => {
		const result = presetViewFromUrl(view(), q('view=v&arg.band=1&arg.after=d'))!;
		expect(result.strict).toBe(true);
		expect(result.content.filters.map((f) => f.field)).toEqual(['stock', 'price', 'updatedAt']);
	});

	it('cannot be applied: missing required (also a bare ?view=), repeated, empty, invalid, null', () => {
		expect(presetViewFromUrl(view(), q('view=v'))).toBeNull();
		expect(presetViewFromUrl(view(), q('arg.after=d'))).toBeNull();
		expect(presetViewFromUrl(view(), q('arg.band=1&arg.band=2'))).toBeNull();
		expect(presetViewFromUrl(view(), q('arg.band='))).toBeNull();
		expect(presetViewFromUrl(view(), q('arg.band=1&arg.after=%0A'))).toBeNull();
		expect(presetViewFromUrl(view(), q('arg.band=bad'))).toBeNull();
	});

	it('an optional-only view without arguments applies as a plain view', () => {
		const plain = view({ args: { after: 'optional' } });
		expect(presetViewFromUrl(plain, q('view=v'))).toEqual({
			content: presetViewContent(plain),
			strict: false
		});
		// `arg.*` names the view does not declare are refused (a typo must not widen the link).
		expect(presetViewFromUrl(plain, q('arg.band=1'))).toBeNull();
		expect(presetViewFromUrl(plain, q('arg.afetr=2026-06-02'))).toBeNull();
		expect(presetViewFromUrl(plain, q('arg.after=d&arg.afetr=d'))).toBeNull();
		// Not `arg.*` at all: untouched.
		expect(presetViewFromUrl(plain, q('argx=1&id=3'))?.strict).toBe(false);
	});

	it('the menu leaves out views with a required argument', () => {
		const optionalOnly = view({ id: 'o', args: { after: 'optional' } });
		expect(hasRequiredViewArg(view())).toBe(true);
		expect(menuViews([view(), optionalOnly]).map((v) => v.id)).toEqual(['o']);
	});

	it('a column the grid lacks: not a fit', () => {
		const content = presetViewFromUrl(view(), q('arg.band=1'))!.content;
		expect(viewFitsFields(content, ['stock', 'price'])).toBe(true);
		expect(viewFitsFields(content, ['stock'])).toBe(false);
		const sorted = { sort: [{ field: 'x', direction: 'asc' as const }], filters: [], search: '' };
		expect(viewFitsFields(sorted, [])).toBe(false);
	});

	it('applying a link removes only view, view.strict and arg.*', () => {
		const names = viewLinkParamNames(
			q('id=7&view=v&arg.band=1&arg.band=2&q=z&argx=1&view.strict=server&view.other=1')
		);
		expect(names.sort()).toEqual(['arg.band', 'view', 'view.strict']);
	});
});

describe('a link that opens a view on the server, exactly (#1366)', () => {
	const q = (text: string) => new URLSearchParams(text);
	const view: ResourceListView = {
		id: 'low',
		label: () => 'Low',
		filters: [{ field: 'stock', op: 'lt', value: 50 }],
		sort: [{ field: 'stock', direction: 'asc' }],
		search: 'pump'
	};
	// The client grid has a column the server grid lacks, and the other way round.
	const list = {
		hasServer: true,
		serverFields: ['id', 'name', 'stock'],
		clientFields: ['id', 'name', 'category']
	};
	const content = { filters: view.filters, sort: view.sort, search: 'pump' };

	it('builds <list>?view=<id>&view.strict=server', () => {
		expect(serverStrictViewHref('/base/items', 'low stock')).toBe(
			'/base/items?view=low%20stock&view.strict=server'
		);
		expect(q('view=low&view.strict=server').get(VIEW_STRICT_PARAM)).toBe(VIEW_STRICT_SERVER);
	});

	it('a list shown with the client mode is shown on the server for the visit', () => {
		expect(
			presetViewLinkRequest(view, q('view=low&view.strict=server'), { ...list, mode: 'client' })
		).toEqual({ kind: 'apply', content, strict: true, showServer: true });
	});

	it('a list already on the server only gets the view, whole', () => {
		expect(
			presetViewLinkRequest(view, q('view=low&view.strict=server'), { ...list, mode: 'server' })
		).toEqual({ kind: 'apply', content, strict: true, showServer: false });
	});

	it('refuses when the server list lacks a column of the view - never a narrower view', () => {
		for (const mode of ['client', 'server'] as const) {
			expect(
				presetViewLinkRequest(view, q('view=low&view.strict=server'), {
					...list,
					mode,
					serverFields: ['id', 'name']
				})
			).toEqual({ kind: 'refuse' });
		}
	});

	it('refuses on a list without the server mode, and for any other mark', () => {
		const client = { ...list, mode: 'client' as const };
		expect(
			presetViewLinkRequest(view, q('view=low&view.strict=server'), { ...client, hasServer: false })
		).toEqual({ kind: 'refuse' });
		for (const query of [
			'view=low&view.strict=client',
			'view=low&view.strict=',
			'view=low&view.strict=server&view.strict=server',
			'view=low&view=other&view.strict=server'
		]) {
			expect(presetViewLinkRequest(view, q(query), client)).toEqual({ kind: 'refuse' });
		}
	});

	it('a mark without a view is still a view link (to no view), a URL without either is none', () => {
		expect(viewLinkId(q('view=low&view.strict=server'))).toBe('low');
		expect(viewLinkId(q('view=low'))).toBe('low');
		expect(viewLinkId(q('view.strict=server&id=3'))).toBe('');
		expect(viewLinkId(q('id=3'))).toBeNull();
	});

	it('carries the arguments of the link too, and refuses what they refuse', () => {
		const withArgs: ResourceListView = {
			...view,
			args: { after: 'optional' },
			filtersFor: (args) =>
				args.after === 'bad' ? null : [{ field: 'name', op: 'eq', value: args.after ?? '' }]
		};
		const server = { ...list, mode: 'client' as const };
		const applied = presetViewLinkRequest(
			withArgs,
			q('view=low&view.strict=server&arg.after=x'),
			server
		);
		expect(applied).toMatchObject({ kind: 'apply', strict: true, showServer: true });
		expect(applied.kind === 'apply' && applied.content.filters).toEqual([
			...(view.filters ?? []),
			{ field: 'name', op: 'eq', value: 'x' }
		]);
		expect(
			presetViewLinkRequest(withArgs, q('view=low&view.strict=server&arg.after=bad'), server)
		).toEqual({ kind: 'refuse' });
	});

	it('without the mark the link does what it always did', () => {
		// No arguments: applied loosely to the grid on screen, the mode untouched.
		for (const mode of ['client', 'server'] as const) {
			expect(presetViewLinkRequest(view, q('view=low'), { ...list, mode })).toEqual({
				kind: 'apply',
				content,
				strict: false,
				showServer: false
			});
		}
		// With arguments (#882): whole or not at all, against the grid on screen.
		const withArgs: ResourceListView = {
			...view,
			args: { min: 'required' },
			filtersFor: (args) => [{ field: 'category', op: 'eq', value: args.min ?? '' }]
		};
		expect(
			presetViewLinkRequest(withArgs, q('view=low&arg.min=a'), { ...list, mode: 'server' })
		).toEqual({ kind: 'refuse' });
		expect(
			presetViewLinkRequest({ ...withArgs, filters: [], sort: [] }, q('view=low&arg.min=a'), {
				...list,
				mode: 'client'
			})
		).toMatchObject({ kind: 'apply', strict: true, showServer: false });
	});
});

describe('shared views (Issue #1312)', () => {
	it("accepts only the server's resource names", () => {
		expect(sharedViewsSupported('items')).toBe(true);
		expect(sharedViewsSupported('a'.repeat(64))).toBe(true);
		expect(sharedViewsSupported('a'.repeat(65))).toBe(false);
		expect(sharedViewsSupported('plant.items')).toBe(false);
		expect(sharedViewsSupported('')).toBe(false);
	});

	it('marks a value this build cannot interpret as not writable', () => {
		expect(parseSharedViews(null)).toEqual({ views: [], readable: true });
		for (const value of ['{', '{"version":2,"views":[]}', '[]']) {
			expect(parseSharedViews(value)).toEqual({ views: [], readable: false });
		}
		// A malformed entry is dropped on its own.
		expect(parseSharedViews('{"version":1,"views":[{"id":"shared-x"}]}')).toEqual({
			views: [],
			readable: true
		});
	});

	it('gives shared views their own id prefix', () => {
		expect(newSharedViewId([])).toMatch(/^shared-/);
		expect(newSavedViewId([])).toMatch(/^my-/);
	});
});
