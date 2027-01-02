/**
 * #711: record search in the command palette - the sources derived from the
 * resource definitions (RBAC, query shape, limit, abort) and the recent
 * records (RBAC at read time, opens the drawer URL).
 */
import { afterEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import type { AppResourceDefinition } from '#lib/resource/types.js';
import { recentRecordCommands, recordSources } from './recordSearch';

const session = vi.hoisted(() => ({ publicViewer: false, role: 'viewer', authDisabled: false }));
const getList = vi.hoisted(() => vi.fn());
const recents = vi.hoisted(() => ({ list: [] as unknown[] }));
vi.mock('./session.svelte', () => ({ sessionStore: session }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => `/${path}` }));
vi.mock('./banto/logout.svelte', () => ({ logoutAndLeave: vi.fn() }));
vi.mock('./banto/logoutNotice', () => ({ notifyLogoutOutcome: vi.fn() }));
vi.mock('./settings.svelte', () => ({ settings: {} }));
vi.mock('./resource/recentRecords', () => ({ loadRecentRecords: () => recents.list }));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	getDataProvider: () => ({ getList }),
	currentSessionScope: () => ({ generation: 1, owner: 'u' }),
	isCurrentSessionScope: () => true
}));

// One resource list for the whole file, so the module graph is loaded once
// (navigation.ts builds `navItems` from it at load): a plain one, one that is
// not listable, an admin-only one, a viewer-public one and one without nav.
vi.mock('./banto/resources', () => {
	const def = (name: string, nav?: Record<string, unknown>, list = true) =>
		({
			name,
			label: `${name} label`,
			path: `/${name}`,
			schema: { fields: [] },
			capabilities: { list },
			nav: nav && { icon: {}, ...nav }
		}) as unknown as AppResourceDefinition;
	return {
		resources: [
			def('a', {}),
			def('nolist', {}, false),
			def('admin', { adminOnly: true }),
			def('pub', { publicViewer: true }),
			def('hidden-nav')
		]
	};
});
// The generated messages and the icon barrel (testing/stubIcons.ts) are
// thousands of modules each: loading them took most of this file's time and it
// timed out. No test here looks at a text or an icon. Of the messages only the
// key used here is given (vitest throws on any other).
vi.mock('#lib/paraglide/messages.js', () => ({
	'commandPalette.groupRecentRecords': () => 'recent records'
}));
vi.mock('@lucide/svelte', async () => (await import('./testing/stubIcons')).stubIcons());

afterEach(() => {
	getList.mockReset();
	vi.mocked(goto).mockReset();
	recents.list = [];
	session.publicViewer = false;
	session.role = 'viewer';
});

describe('recordSources', () => {
	it('makes one source per resource and asks the provider for a few quick-search hits', async () => {
		getList.mockResolvedValue({ rows: [{ id: 7, name: 'Widget' }], totalCount: 1 });
		const [source] = recordSources();
		expect(source.id).toBe('records.a');
		const found = await source.search('wid', new AbortController().signal);
		expect(getList).toHaveBeenCalledWith('a', {
			pagination: { offset: 0, limit: 5 },
			sort: [],
			filters: [],
			search: 'wid'
		});
		expect(found.map((c) => [c.id, c.title, c.group])).toEqual([
			['record.a.7', 'Widget', 'a label']
		]);
	});

	it('opens the list with ?id= (the drawer)', async () => {
		getList.mockResolvedValue({ rows: [{ id: 'x y', name: 'N' }], totalCount: 1 });
		const [found] = await recordSources()[0].search('n', new AbortController().signal);
		await found.run();
		expect(goto).toHaveBeenCalledWith('/a?id=x%20y');
	});

	it('keeps a folded hit: the title need not contain the term as typed (#1357)', async () => {
		const { createInMemoryDataProvider } = await import('@banto/admin-core');
		const data = createInMemoryDataProvider(
			{ a: { rows: [{ id: 1, name: 'アブラ缶' }], foldedFields: ['name'] } },
			{ latencyMs: 0 }
		);
		getList.mockImplementation((resource, params) => data.getList(resource, params));
		const found = await recordSources()[0].search('ｱﾌﾞﾗ', new AbortController().signal);
		expect(found.map((c) => c.title)).toEqual(['アブラ缶']);
	});

	it('drops an answer that arrives after the request was aborted', async () => {
		const controller = new AbortController();
		getList.mockImplementation(async () => {
			controller.abort();
			return { rows: [{ id: 1, name: 'Late' }], totalCount: 1 };
		});
		expect(await recordSources()[0].search('l', controller.signal)).toEqual([]);
	});

	it('RBAC: not listable, hidden nav entries and the viewer-public allowlist are not offered', async () => {
		const visible = () =>
			recordSources()
				.filter((s) => s.visible?.() ?? true)
				.map((s) => s.id.slice('records.'.length));

		session.role = 'viewer';
		expect(visible()).toEqual(['a', 'pub', 'hidden-nav']);
		session.role = 'admin';
		expect(visible()).toEqual(['a', 'admin', 'pub', 'hidden-nav']);
		session.role = 'viewer';
		session.publicViewer = true;
		expect(visible()).toEqual(['pub']);
	});
});

describe('recentRecordCommands', () => {
	it('lists the stored records under the recent heading, skipping unknown resources', async () => {
		recents.list = [
			{ resource: 'a', id: 3, title: 'Three' },
			{ resource: 'gone', id: 1, title: 'Gone' }
		];
		const commands = recentRecordCommands();
		expect(commands.map((c) => [c.id, c.title])).toEqual([['record.a.3', 'Three']]);
		expect(commands[0].group).toBe('recent records');
	});

	it('a recent record of a resource the session cannot read is not visible (follows the session)', async () => {
		recents.list = [{ resource: 'admin', id: 3, title: 'Secret' }];
		const [command] = recentRecordCommands();
		session.role = 'viewer';
		expect(command.visible?.()).toBe(false);
		session.role = 'admin';
		expect(command.visible?.()).toBe(true);
	});
});
