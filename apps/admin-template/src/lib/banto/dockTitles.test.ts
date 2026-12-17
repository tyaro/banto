import { afterEach, describe, expect, it, vi } from 'vitest';
import { createDockLayoutStore, createDockState, type DockLayout } from '@banto/dock-svelte';
import { refreshPanelTitles } from '#lib/banto/dockTitles.js';
import { dockMessages } from '#lib/banto/dockMessages.js';
import { overwriteGetLocale, type Locale } from '#lib/paraglide/runtime.js';

const use = (l: Locale) => overwriteGetLocale(() => l);
const JA = /[\u3040-\u30ff\u4e00-\u9fff]/;
// The test's own table, not the dashboard's registry: the registry changes with what the scaffold
// keeps (charts removed leaves only the list and the memo), and this test is about how titles are
// re-resolved, not about which widgets exist. The ids are the ones a saved layout may carry.
const EN: Record<string, string> = {
	memo: 'Memo',
	spc: 'Process control',
	monthly: 'Monthly',
	priceBuckets: 'Price buckets',
	trend: 'Trend'
};
const lookup = (id: string) => EN[id];

const win = (id: string, title: string, extra: object = {}) => ({
	id,
	title,
	x: 10,
	y: 20,
	width: 300,
	height: 200,
	open: true,
	...extra
});

/** A layout saved in ja: every place a title is stored. */
function savedInJa(): DockLayout {
	return {
		version: 4,
		floating: [
			win('memo', '\u30e1\u30e2', { x: 77 }),
			win('spc', '\u5de5\u7a0b\u7ba1\u7406', {
				open: false,
				dockShare: 1
			}),
			win('custom', '\u81ea\u4f5c')
		],
		docked: {
			type: 'split',
			id: 'root',
			direction: 'row',
			sizes: [0.3, 0.7],
			children: [
				{ type: 'panel', id: 'monthly', title: '\u6708\u5225' },
				{
					type: 'tabs',
					id: 't1',
					activeIndex: 1,
					children: [
						{ type: 'panel', id: 'priceBuckets', title: '\u4fa1\u683c\u5e2f' },
						{ type: 'panel', id: 'extra', title: '追加' }
					]
				}
			]
		},
		autoHidden: [
			{
				node: { type: 'panel', id: 'paretoLike', title: '\u30d1\u30ec\u30fc\u30c8' },
				edge: 'left'
			},
			{
				node: {
					type: 'tabs',
					id: 't2',
					activeIndex: 0,
					children: [{ type: 'panel', id: 'trend', title: 'トレンド' }]
				},
				edge: 'right'
			}
		]
	} as unknown as DockLayout;
}

describe('refreshPanelTitles (#729 review)', () => {
	afterEach(() => use('ja'));

	it('opens a layout saved in ja with English titles and dock action names, keeping geometry', () => {
		use('en');
		const out = refreshPanelTitles(JSON.stringify(savedInJa()), lookup);
		const dock = createDockState();
		expect(dock.hydrate(out)).toBe(true);
		const layout = dock.layout;

		const memo = layout.floating.find((w) => w.id === 'memo')!;
		expect(memo.title).toBe(EN.memo);
		expect(memo.title).not.toMatch(JA);
		expect(memo.x).toBe(77); // geometry kept
		const closed = layout.floating.find((w) => w.id === 'spc')!;
		expect(closed.open).toBe(false);
		expect(closed.dockShare).toBe(1);
		expect(closed.title).not.toMatch(JA);

		const root = layout.docked as {
			sizes: number[];
			children: { id: string; title?: string; children?: { title: string }[] }[];
		};
		expect(root.sizes).toEqual([0.3, 0.7]);
		expect(root.children[0].title).not.toMatch(JA);
		const tabs = root.children[1].children!;
		expect(tabs[0].title).not.toMatch(JA);
		expect(tabs[1].title).toBe('追加'); // unknown id kept
		const hiddenTabs = layout.autoHidden![1].node as { children: { title: string }[] };
		expect(hiddenTabs.children[0].title).not.toMatch(JA);

		// Unknown ids keep what was stored.
		expect(layout.floating.find((w) => w.id === 'custom')!.title).toBe('\u81ea\u4f5c');
		const hidden = layout.autoHidden?.[0];
		expect(hidden?.node.type === 'panel' && hidden.node.title).toBe('\u30d1\u30ec\u30fc\u30c8');

		// The dock's own action names built from the refreshed title are English.
		const t = dockMessages();
		expect(t.panelMenu?.(memo.title)).not.toMatch(JA);
	});

	it('resolves auto-hidden known panels too', () => {
		use('en');
		const layout = savedInJa();
		layout.autoHidden![0].node = { type: 'panel', id: 'spc', title: '\u5de5\u7a0b' };
		const out = JSON.parse(refreshPanelTitles(JSON.stringify(layout), lookup)) as DockLayout;
		expect((out.autoHidden![0].node as { title: string }).title).not.toMatch(JA);
	});

	// #782 PR8b: the places of the regions in the edge bands are saved as a tree of their own.
	it('resolves the titles in the tree of the edge bands` places, and the layout still reads with it', () => {
		const dock = createDockState();
		use('ja');
		expect(
			dock.hydrate(
				JSON.stringify({
					version: 4,
					floating: [],
					docked: {
						type: 'split',
						id: 'root',
						direction: 'row',
						sizes: [0.3, 0.7],
						children: [
							{ type: 'panel', id: 'monthly', title: '\u6708\u5225' },
							{ type: 'panel', id: 'spc', title: '\u5de5\u7a0b\u7ba1\u7406' }
						]
					}
				})
			)
		).toBe(true);
		expect(dock.autoHideRegion('spc')).toBe(true);
		const saved = dock.serialize();
		expect(saved).toMatch(JA);

		use('en');
		const out = refreshPanelTitles(saved, lookup);
		expect(out).not.toMatch(JA);
		const restored = createDockState(out);
		expect(restored.layout.dockedWithAutoHidden).toBeDefined();
		expect(restored.restoreAutoHidden('spc')).toBe(true);
		const root = restored.layout.docked as { sizes: number[]; children: { id: string }[] };
		expect(root.children.map((c) => c.id)).toEqual(['monthly', 'spc']);
		expect(root.sizes).toEqual([0.3, 0.7]);
	});

	it('leaves non-JSON for hydrate to reject', () => {
		expect(refreshPanelTitles('not json', lookup)).toBe('not json');
		expect(refreshPanelTitles('[1]', lookup)).toBe('[1]');
	});
});

describe('a layout saved on a tab that tries a language out (ADR-0044, PR #1289 review)', () => {
	const FR = { code: 'fr', name: 'Français', fallbackLocale: 'en' };
	/** The titles the dock holds while the language is tried out (its texts), by id. */
	const TRIED: Record<string, string> = {
		monthly: 'Mises à jour par mois',
		trend: 'Tendance',
		lowStock: 'Stock le plus bas',
		memo: 'Bloc-notes',
		theirs: 'Le leur'
	};
	const TRIED_TEXT = /Mises|Tendance|Stock le plus bas|Bloc-notes/;
	// What the fallback locale of the tried language (en) would say: not the usual language either.
	const FALLBACK_TEXT = /Monthly update count|Trend|Lowest stock|Memo/;

	/** A page load (the chosen language is `ja`) with a dock in every shape that holds a title. */
	async function tab(options: { trial: boolean }) {
		vi.resetModules();
		const data = new Map<string, string>();
		vi.stubGlobal('localStorage', {
			get length() {
				return data.size;
			},
			clear: () => data.clear(),
			key: (index: number) => [...data.keys()][index] ?? null,
			getItem: (key: string) => data.get(key) ?? null,
			setItem: (key: string, value: string) => void data.set(key, value),
			removeItem: (key: string) => void data.delete(key)
		});
		const runtime = await import('#lib/paraglide/runtime.js');
		const language = await import('./displayLanguage');
		runtime.overwriteGetLocale(() => language.paraglideLocale());
		const m = await import('#lib/paraglide/messages.js');
		const titles = await import('./dockTitles');
		if (options.trial) expect(language.setTrialLanguage(FR)).toBe(true);
		const titleOf = (id: string): string | undefined =>
			id === 'monthly'
				? m['panels.monthly']()
				: id === 'trend'
					? m['panels.trend']()
					: id === 'lowStock'
						? m['panels.lowStock']()
						: id === 'memo'
							? m['panels.memo']()
							: undefined;

		const dock = createDockState();
		const panel = (id: string) => ({ type: 'panel', id, title: TRIED[id] });
		expect(
			dock.hydrate(
				JSON.stringify({
					version: 4,
					// A floating window.
					floating: [
						{ id: 'memo', title: TRIED.memo, x: 10, y: 20, width: 300, height: 200, open: true }
					],
					docked: {
						type: 'split',
						id: 'root',
						direction: 'row',
						sizes: [0.3, 0.3, 0.4],
						children: [
							panel('lowStock'),
							// A tab group, with a panel the app does not define.
							{
								type: 'tabs',
								id: 't1',
								activeIndex: 0,
								children: [panel('monthly'), panel('theirs')]
							},
							panel('trend')
						]
					}
				})
			)
		).toBe(true);
		// Auto-hidden to an edge band (and so in the tree of the bands' places too).
		expect(dock.autoHideRegion('trend')).toBe(true);

		const provider = {
			value: null as string | null,
			get: async () => ({ value: provider.value }),
			set: async (_key: string, value: string) => void (provider.value = value)
		};
		const store = createDockLayoutStore({
			dock,
			settingKey: 'dock.test',
			storageKey: 'banto.dock.test',
			provider: () => titles.savingUsualTitles(provider, titleOf),
			storage: titles.usualTitleStorage(titleOf),
			defaultLayout: () => null,
			debounceMs: 0
		});
		/** The dock reports a settled layout, and the provider's write lands. */
		const save = async () => {
			dock.move('memo', 32, 4, 1200, 800);
			return store.commit(JSON.parse(dock.serialize()), 'user');
		};
		return { language, titles, titleOf, dock, provider, store, save, local: data };
	}
	afterEach(() => void vi.unstubAllGlobals());

	it('both copies get the usual titles - floating, tabs and auto-hidden included - and the dock keeps its own', async () => {
		const { dock, provider, save, local } = await tab({ trial: true });
		expect(dock.serialize()).toMatch(TRIED_TEXT);
		expect(await save()).toBe('saved');

		const copies = [provider.value!, local.get('banto.dock.test')!];
		for (const json of copies) {
			expect(json).not.toMatch(TRIED_TEXT);
			expect(json).not.toMatch(FALLBACK_TEXT);
			const saved = JSON.parse(json) as DockLayout;
			expect(saved.floating[0]).toMatchObject({
				id: 'memo',
				title: 'メモ',
				x: 42,
				y: 24,
				width: 300
			});
			const root = saved.docked as unknown as {
				children: { id: string; title?: string; children?: { id: string; title: string }[] }[];
			};
			expect(root.children[0]).toMatchObject({ id: 'lowStock', title: '在庫の少ない商品' });
			expect(root.children[1].children).toMatchObject([
				{ id: 'monthly', title: '月別更新件数' },
				// Not a panel of the app: nothing to read it from, so it stays as it was given.
				{ id: 'theirs', title: 'Le leur' }
			]);
			expect(saved.autoHidden?.[0].node).toMatchObject({ id: 'trend', title: 'トレンド' });
			expect(JSON.stringify(saved.dockedWithAutoHidden)).toContain('トレンド');
			// It is the same layout otherwise: the dock reads it back.
			expect(createDockState().hydrate(json)).toBe(true);
		}
		// What is on screen is still the tried language's.
		expect(dock.layout.floating[0].title).toBe(TRIED.memo);
	});

	it('still so after the trial ended, while the dock holds the tried titles', async () => {
		const { language, provider, save, local } = await tab({ trial: true });
		language.setTrialLanguage(null);
		expect(await save()).toBe('saved');
		expect(provider.value).not.toMatch(TRIED_TEXT);
		expect(local.get('banto.dock.test')).not.toMatch(TRIED_TEXT);
		expect(provider.value).toContain('メモ');
	});

	it('a tab that tries nothing out saves what the dock reports, through the provider and the storage it was given', async () => {
		const { titles, titleOf, dock, provider, save, local } = await tab({ trial: false });
		expect(titles.savingUsualTitles(provider, titleOf)).toBe(provider);
		expect(titles.usualTitleStorage(titleOf)).toBeUndefined();
		expect(titles.usualPanelTitles('{ "as": "written" }', titleOf)).toBe('{ "as": "written" }');
		expect(await save()).toBe('saved');
		expect(provider.value).toBe(dock.serialize());
		expect(local.get('banto.dock.test')).toBe(dock.serialize());
	});

	it('the wrapped provider keeps `remove` and `sessionGuard` only when the provider has them', async () => {
		const { titles, titleOf } = await tab({ trial: true });
		const bare = { get: async () => ({ value: null }), set: async () => {} };
		const wrapped = titles.savingUsualTitles(bare, titleOf);
		expect(wrapped.remove).toBeUndefined();
		expect(wrapped.sessionGuard).toBeUndefined();
		const remove = vi.fn(async () => {});
		const guard = () => true;
		const full = titles.savingUsualTitles({ ...bare, remove, sessionGuard: () => guard }, titleOf);
		await full.remove?.('k');
		expect(remove).toHaveBeenCalledWith('k');
		expect(full.sessionGuard?.()).toBe(guard);
	});

	it('no storage: the store gets none, as its own default decides', async () => {
		const { titles, titleOf } = await tab({ trial: true });
		vi.stubGlobal('localStorage', undefined);
		expect(titles.usualTitleStorage(titleOf)).toBeNull();
	});
});
