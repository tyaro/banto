// #782: properties of where panes come back, over generated trees and steps (fast-check,
// ADR-0033). What holds for every tree and every order.
//
// PR5 changed what the first half is about. A pane HIDDEN from the dock (`dismiss`) remembers no
// place: `show` docks it at its place in the default layout (`core/defaultPlace.ts`; here the
// default layout of a state is the tree it starts with, `newDock`). The properties of "the
// remembered docked place" of PR1 that were about hide / show are rewritten as properties of the
// default place (the first four `describe`s). A pane FLOATED out of the tree (`undockPanel`)
// still goes back to where it was (`hasHome` / `dockBack`) until PR6: the properties and the
// known failures of the slots are kept for floats in the last `describe`s.
//
// Each property runs with a fixed seed (`SEED`) and a fixed number of cases, so a run is the same
// every time. A failure prints the seed, the shrunk recipe, and - from `failCase` - the tree and
// the steps as text. To look for more cases: `DOCK_PROPERTY_RUNS=5000 DOCK_PROPERTY_SEED=1 pnpm
// --filter @banto/dock-svelte test place-properties`.
//
// A known failure is marked `it.fails` with the issue and the smallest case found, and has its
// case pinned as an ordinary `it.fails` below the property. When one starts to pass, vitest
// reports it: take the mark off then. None is left: the 4 of the edge bands (2 by hide / show, 2
// by floats) pass since #782 PR8b put the bands on the shadow tree, and the 14 by floats that
// #782 PR6 passed are ordinary cases too.
import * as fc from 'fast-check';
import { describe, expect, it, vi } from 'vitest';
import { autoHiddenPanelIds, regionPanelIds } from '../src/core/autohide';
import { collectPanelIds, findNode, findParent, removePanel } from '../src/core/tree';
import { validateDockLayout } from '../src/core/validate';
import { projectShadow, sameDocked, type ShadowNode } from '../src/core/shadow';
import { shadowStateOf, type DockState } from '../src/state.svelte';
import type { DockNode } from '../src/types';
import {
	EDGES,
	badSizes,
	buildTree,
	dockedIds,
	expectAllDocked,
	failCase,
	floatedIds,
	hiddenIds,
	loadedFresh,
	newDock,
	opRecipe,
	permutations,
	runOps,
	runStep,
	runSteps,
	treeDiff,
	splitTreeRecipe,
	treeRecipe,
	treeText,
	type OpKind,
	type OpRecipe,
	type TreeRecipe
} from './fixtures/dock-properties';
import { shapeOf } from './fixtures/visibility-sim';

// The package has no Node types (`tsconfig.json`'s `types`): read the environment untyped.
const env =
	(globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env ?? {};
const SEED = Number(env.DOCK_PROPERTY_SEED ?? 782);
const RUNS = Number(env.DOCK_PROPERTY_RUNS ?? 0);
// With the usual number of cases each property takes well under a second; a search with more
// (`DOCK_PROPERTY_RUNS`) needs longer than vitest's 5 seconds.
if (RUNS) vi.setConfig({ testTimeout: 600_000 });
const params = (numRuns: number): fc.Parameters<unknown> => ({
	seed: SEED,
	numRuns: RUNS || numRuns
});

const ops = (min: number, max: number): fc.Arbitrary<OpRecipe[]> =>
	fc.array(opRecipe, { minLength: min, maxLength: max });

const shapeText = (node: DockNode | null): string => JSON.stringify(shapeOf(node));

/** `tree` without the panes that are not in `ids` (`removePanel`, in any order: the same tree). */
const without = (tree: DockNode, ids: string[]): DockNode | null =>
	collectPanelIds(tree)
		.filter((id) => !ids.includes(id))
		.reduce<DockNode | null>((root, id) => removePanel(root, id), tree);

/**
 * The docked tree after `steps` - which end with every pane back -, checked for sizes that do
 * not add up, and for every pane of `tree` being back in the dock exactly once (a pane left
 * floating, hidden or in a band, or docked twice, would let orders look the same by being wrong
 * the same way).
 */
const treeAfter = (tree: DockNode, steps: string[], allDocked = true): DockNode | null => {
	const dock = runSteps(tree, steps);
	if (allDocked) expectAllDocked(dock, collectPanelIds(tree), tree, steps);
	const docked = dock.layout.docked;
	const bad = badSizes(docked);
	if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
	return docked;
};

const panel = (id: string): DockNode => ({ type: 'panel', id, title: id.toUpperCase() });
const split = (id: string, direction: 'row' | 'column', sizes: number[], children: DockNode[]) =>
	({ type: 'split', id, direction, sizes, children }) as DockNode;
const tabs = (id: string, ids: string[]) =>
	({ type: 'tabs', id, activeIndex: 0, children: ids.map(panel) }) as DockNode;
const even = (n: number): number[] => Array.from({ length: n }, () => 1 / n);
const row = (ids: string[]): DockNode => split('s1', 'row', even(ids.length), ids.map(panel));

describe('hidden panes come back at their default place, in any order (#782 PR5 property 1)', () => {
	it('panes hidden and shown in any sequence: the tree is always the default tree without the panes still hidden', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(2, 14), (recipe, recipes) => {
				const tree = buildTree(recipe);
				const dock = newDock(tree);
				const steps: string[] = [];
				for (const op of recipes) {
					steps.push(...runOps(dock, [op], ['hide', 'show']));
					const expected = without(tree, dockedIds(dock));
					if (shapeText(dock.layout.docked) !== shapeText(expected)) {
						failCase(tree, steps, `${treeText(dock.layout.docked)} is not ${treeText(expected)}`);
					}
					const bad = badSizes(dock.layout.docked);
					if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
				}
			}),
			params(300)
		);
	});

	// The decision of 2026-11-22 (#782, 3): the order panes are shown in does not matter.
	it('2 to 4 panes hidden, shown in every order: the default shape each time', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(2, 5), (recipe, out) => {
				const tree = buildTree(recipe);
				const before = newDock(tree);
				const steps = runOps(before, out, ['hide']);
				const hidden = hiddenIds(before);
				fc.pre(hidden.length >= 2 && hidden.length <= 4);
				for (const order of permutations(hidden)) {
					const all = [...steps, ...order.map((id) => `+${id}`)];
					const shape = shapeText(treeAfter(tree, all));
					if (shape !== shapeText(tree)) failCase(tree, all, `${shape} is not the default shape`);
				}
			}),
			params(300)
		);
	});

	it('pinned: row[a, b, c], every pane hidden, shown in every order -> row[a, b, c]', () => {
		const tree = split('s1', 'row', [0.2, 0.3, 0.5], ['a', 'b', 'c'].map(panel));
		for (const order of permutations(['a', 'b', 'c'])) {
			const steps = ['-a', '-b', '-c', ...order.map((id) => `+${id}`)];
			expect(shapeOf(treeAfter(tree, steps)), steps.join(' ')).toEqual({ row: ['a', 'b', 'c'] });
		}
	});

	// The place is the default one; of the size only one number is kept (the share the pane held
	// when it was hidden). So the sizes come back exactly when the panes are shown in the reverse
	// of the order they were hidden in, and are what those shares give in any other order.
	it('shown in the reverse of the order hidden: the tree as it was, sizes too', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(1, 6), (recipe, out) => {
				const tree = buildTree(recipe);
				const dock = newDock(tree);
				const steps = runOps(dock, out, ['hide']);
				for (const id of hiddenIds(dock).reverse()) steps.push(`+${id}`);
				const diff = treeDiff(treeAfter(tree, steps), tree);
				if (diff) failCase(tree, steps, diff);
			}),
			params(300)
		);
	});

	// #939: the shares say more than "last hidden, first shown" (`shareAmongHidden`).
	// One split, 2 to 4 of its panes hidden one after the other, shown in every order: the sizes
	// too. (Panes of nested splits hidden until a split is gone are not covered: the share a pane
	// keeps is of the split it was in when it was hidden.)
	it('panes of one split hidden, shown in every order: the tree as it was, sizes too (#939)', async () => {
		const ids = ['a', 'b', 'c', 'd', 'e', 'f'];
		const rowCase = fc.integer({ min: 3, max: 6 }).chain((n) =>
			fc.record({
				weights: fc.array(fc.integer({ min: 1, max: 20 }), { minLength: n, maxLength: n }),
				order: fc.shuffledSubarray(ids.slice(0, n), {
					minLength: 2,
					maxLength: Math.min(4, n - 1)
				}),
				column: fc.boolean()
			})
		);
		await fc.assert(
			fc.property(rowCase, ({ weights, order, column }) => {
				const total = weights.reduce((x, y) => x + y, 0);
				const tree = split(
					's1',
					column ? 'column' : 'row',
					weights.map((w) => w / total),
					ids.slice(0, weights.length).map(panel)
				);
				const hide = order.map((id) => `-${id}`);
				for (const back of permutations(order)) {
					const all = [...hide, ...back.map((id) => `+${id}`)];
					const diff = treeDiff(treeAfter(tree, all), tree);
					if (diff) failCase(tree, all, diff);
				}
			}),
			params(200)
		);
	});

	// Cross-review of #940: a tab hidden while its group was still in the split keeps the share the
	// group had THEN; the group left the split with its last tab, after the sibling in between.
	it('pinned: row[tabs[a, b] .2, c .5, r .3], -a -r -b, shown in every order: .2 / .5 / .3 (#939)', () => {
		const tree = split(
			's1',
			'row',
			[0.2, 0.5, 0.3],
			[tabs('t1', ['a', 'b']), panel('c'), panel('r')]
		);
		const first = treeAfter(tree, ['-a', '-r', '-b', '+a'], false);
		const sizes = first?.type === 'split' ? first.sizes : [];
		[2 / 7, 5 / 7].forEach((v, i) => expect(sizes[i]).toBeCloseTo(v, 9));
		for (const hide of permutations(['a', 'r', 'b']))
			for (const back of permutations(['a', 'r', 'b'])) {
				const all = [...hide.map((id) => `-${id}`), ...back.map((id) => `+${id}`)];
				const after = treeAfter(tree, all);
				const now = after?.type === 'split' ? after.sizes : [];
				[0.2, 0.5, 0.3].forEach((v, i) => expect(now[i], all.join(' ')).toBeCloseTo(v, 9));
			}
	});

	it('a tab group and panes of one split hidden in any order, shown in any order: the sizes (#939)', async () => {
		const ids = ['a', 'b', 'x', 'y', 'z'];
		const mixed = fc.record({
			weights: fc.array(fc.integer({ min: 1, max: 20 }), { minLength: 5, maxLength: 5 }),
			hide: fc.shuffledSubarray(ids, { minLength: 2, maxLength: 5 }),
			seed: fc.array(fc.nat(), { minLength: 5, maxLength: 5 })
		});
		await fc.assert(
			fc.property(mixed, ({ weights, hide, seed }) => {
				const total = weights.reduce((x, y) => x + y, 0);
				// row[tabs[a, b], x, c, y, z]: c stays.
				const tree = split(
					's1',
					'row',
					weights.map((w) => w / total),
					[tabs('t1', ['a', 'b']), panel('x'), panel('c'), panel('y'), panel('z')]
				);
				const back = hide
					.map((id, i) => ({ id, key: seed[i] }))
					.sort((p, q) => p.key - q.key || (p.id < q.id ? -1 : 1))
					.map((p) => p.id);
				const all = [...hide.map((id) => `-${id}`), ...back.map((id) => `+${id}`)];
				const after = treeAfter(tree, all);
				const want = tree.type === 'split' ? tree.sizes : [];
				const now = after?.type === 'split' ? after.sizes : [];
				if (now.length !== want.length || now.some((v, i) => Math.abs(v - want[i]) > 1e-9))
					failCase(tree, all, `sizes ${JSON.stringify(now)}`);
			}),
			params(300)
		);
	});

	// Codex P2 on #940: a share kept inside a nested split is not a share of the split around it.
	it('pinned: row[column[a .4, b .6] .2, c .3, d .5], -a -c -b +c +b +a: the column is .4 / .6 again (#939)', () => {
		const tree = split(
			's1',
			'row',
			[0.2, 0.3, 0.5],
			[split('s2', 'column', [0.4, 0.6], ['a', 'b'].map(panel)), panel('c'), panel('d')]
		);
		expect(treeDiff(treeAfter(tree, ['-a', '-c', '-b', '+c', '+b', '+a']), tree)).toBeNull();
	});

	// The same over generated cases: a row with a nested column, the column's panes and some of the
	// row's hidden in any order with the column's LAST pane hidden after the others of the column,
	// shown so that the column comes back by that pane first - the order a share is known for.
	it('a nested split hidden as a whole among its siblings: the inner shares stay (#939)', async () => {
		const nested = fc.record({
			outer: fc.array(fc.integer({ min: 1, max: 20 }), { minLength: 4, maxLength: 4 }),
			inner: fc.array(fc.integer({ min: 1, max: 20 }), { minLength: 2, maxLength: 2 }),
			// Where among the hides of c / d's sibling `c` the two of the column go, and the order back.
			hide: fc.shuffledSubarray(['a', 'c', 'e'], { minLength: 3 }),
			back: fc.shuffledSubarray(['c', 'e', 'b'], { minLength: 3 })
		});
		await fc.assert(
			fc.property(nested, ({ outer, inner, hide, back }) => {
				const sum = (xs: number[]) => xs.reduce((x, y) => x + y, 0);
				const tree = split(
					's1',
					'row',
					outer.map((w) => w / sum(outer)),
					[
						split(
							's2',
							'column',
							inner.map((w) => w / sum(inner)),
							['a', 'b'].map(panel)
						),
						panel('c'),
						panel('d'),
						panel('e')
					]
				);
				// b last (the column leaves the row with it); a comes back last, into the column.
				const all = [...hide.map((id) => `-${id}`), '-b', ...back.map((id) => `+${id}`), '+a'];
				const diff = treeDiff(treeAfter(tree, all), tree);
				if (diff) failCase(tree, all, diff);
			}),
			params(200)
		);
	});

	it('pinned: row[a .2, b .3, c .5], a then b hidden: +b +a and +a +b are both .2 / .3 / .5 (#939)', () => {
		const tree = split('s1', 'row', [0.2, 0.3, 0.5], ['a', 'b', 'c'].map(panel));
		expect(treeDiff(treeAfter(tree, ['-a', '-b', '+b', '+a']), tree)).toBeNull();
		// a held .2 of row[a, b, c], b .375 of row[b, c] - .3 of the row with a: a first takes .2 of
		// what it shares with c (2 / 7 of row[a, c]), then b .3.
		const first = treeAfter(tree, ['-a', '-b', '+a'], false);
		const sizes = first?.type === 'split' ? first.sizes : [];
		[2 / 7, 5 / 7].forEach((v, i) => expect(sizes[i]).toBeCloseTo(v, 9));
		expect(treeDiff(treeAfter(tree, ['-a', '-b', '+a', '+b']), tree)).toBeNull();
	});
});

describe('showing a pane changes nothing else (#782 PR5 property 2)', () => {
	const showsOnly = (trees: fc.Arbitrary<TreeRecipe>, kinds: OpKind[]) =>
		fc.property(trees, ops(2, 10), (recipe, recipes) => {
			const tree = buildTree(recipe);
			const dock = newDock(tree);
			const steps = runOps(dock, recipes, kinds);
			for (const id of hiddenIds(dock)) {
				const before = dock.layout.docked;
				const where = dock.show(id);
				steps.push(`+${id}`);
				// Every pane of the default tree has a default sibling docked: never floating.
				if (where !== 'docked') failCase(tree, steps, `${id} was shown ${where}`);
				const bad = badSizes(dock.layout.docked);
				if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
				// The tree without the pane shown is the tree before: the others keep their places
				// (a pane moved to an outer edge, into a tab group, beside another) and their ratios.
				const diff = treeDiff(removePanel(dock.layout.docked, id), before);
				if (diff) failCase(tree, steps, `the rest changed: ${diff}`);
			}
			expect(hiddenIds(dock)).toEqual([]);
		});

	it('after panes were hidden and docked panes moved (beside another, into a tab group, to an outer edge): the pane shown is docked, the rest is as it was', async () => {
		await fc.assert(showsOnly(treeRecipe, ['hide', 'hide', 'move', 'tab', 'edge']), params(300));
	});

	it('the same with panes floated and docked back in between', async () => {
		await fc.assert(
			showsOnly(treeRecipe, ['hide', 'hide', 'move', 'tab', 'edge', 'float', 'back']),
			params(300)
		);
	});

	// Was KNOWN FAILURE 1 of PR1 (a hidden pane shown floating once its neighbours were moved to
	// outer edges): a default sibling is always found, wherever it was moved to.
	it('pinned: row[a, b, c, d, e], a, b and c hidden, d moved to the right edge and e to the left: every pane back in the dock', () => {
		const tree = row(['a', 'b', 'c', 'd', 'e']);
		const dock = runSteps(tree, ['-a', '-b', '-c', 'd>>right', 'e>>left', '+a', '+b', '+c']);
		expectAllDocked(dock, ['a', 'b', 'c', 'd', 'e'], tree, []);
		// Each on its default side of its nearest default sibling: c before d, then b, then a.
		expect(shapeOf(dock.layout.docked)).toEqual({ row: ['e', 'a', 'b', 'c', 'd'] });
	});

	// What the default place does NOT promise: once panes were moved, the order panes are shown in
	// can matter - each goes beside the nearest default sibling docked at that moment.
	it('pinned: row[a, b, c, d], b and c hidden, d moved below a: the order matters', () => {
		const tree = row(['a', 'b', 'c', 'd']);
		const steps = ['-b', '-c', 'd>a:bottom'];
		// b beside a (its nearest), then c beside b.
		expect(shapeOf(treeAfter(tree, [...steps, '+b', '+c']))).toEqual({
			column: [{ row: ['a', 'b', 'c'] }, 'd']
		});
		// c beside d (its nearest), then b beside a.
		expect(shapeOf(treeAfter(tree, [...steps, '+c', '+b']))).toEqual({
			column: [{ row: ['a', 'b'] }, { row: ['c', 'd'] }]
		});
	});

	// Nor that a pane moved to an outer edge stays the outermost (PR1's property 3, kept for floats
	// below): a pane whose default place is outside of it comes back outside of it.
	it('pinned: row[a, column[b, c]], a hidden, b moved to the left edge: a is shown to the left of b and c', () => {
		const tree = split('s1', 'row', even(2), [
			panel('a'),
			split('s2', 'column', even(2), [panel('b'), panel('c')])
		]);
		expect(shapeOf(treeAfter(tree, ['-a', 'b>>left', '+a']))).toEqual({
			row: ['a', { row: ['b', 'c'] }]
		});
	});

	// Was the case of #780 for hide / show: c, moved beside d, stays there - in every order.
	it('pinned (#780 as hide / show): column[row[a, b, c], d, e], a, b and e hidden, c moved to the right of d', () => {
		const tree = split('s1', 'column', even(3), [
			split('s2', 'row', [0.2, 0.3, 0.5], [panel('a'), panel('b'), panel('c')]),
			panel('d'),
			panel('e')
		]);
		const shapes = new Set(
			permutations(['a', 'b', 'e']).map((order) =>
				shapeText(treeAfter(tree, ['-a', '-b', '-e', 'c>d:right', ...order.map((id) => `+${id}`)]))
			)
		);
		// c is in a row with d now: a and b join that row on their default side of c, e goes below d.
		expect([...shapes]).toEqual([JSON.stringify({ row: [{ column: ['d', 'e'] }, 'a', 'b', 'c'] })]);
	});
});

describe('a docked pane that leaves the layout (#743, #782 PR5 property 3)', () => {
	it('the hidden panes shown in any order: the default shape without the pane that left', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(1, 3), fc.nat({ max: 6 }), (recipe, out, pick) => {
				const tree = buildTree(recipe);
				const before = newDock(tree);
				const steps = runOps(before, out, ['hide']);
				const docked = dockedIds(before);
				fc.pre(docked.length >= 2);
				const gone = docked[pick % docked.length];
				const expected = removePanel(tree, gone);
				for (const order of permutations(hiddenIds(before))) {
					const dock = runSteps(tree, steps);
					// An assignment made from today's layout (`ThreePaneDock`'s `syncPanels`).
					dock.layout = { ...dock.layout, docked: removePanel(dock.layout.docked, gone) };
					for (const id of order) runStep(dock, `+${id}`);
					const all = [...steps, `(${gone} leaves)`, ...order.map((h) => `+${h}`)];
					expectAllDocked(
						dock,
						collectPanelIds(tree).filter((id) => id !== gone),
						tree,
						all
					);
					const bad = badSizes(dock.layout.docked);
					if (bad.length > 0) failCase(tree, all, `bad sizes ${bad.join(', ')}`);
					if (shapeText(dock.layout.docked) !== shapeText(expected)) {
						failCase(tree, all, `${treeText(dock.layout.docked)} is not ${treeText(expected)}`);
					}
				}
			}),
			params(300)
		);
	});
});

describe('a region in an edge band and hidden panes (#739, #782 PR5 property 4)', () => {
	const bandRoundTrip = (restoreLast: boolean) =>
		fc.property(treeRecipe, ops(1, 3), fc.nat({ max: 6 }), (recipe, out, pick) => {
			const tree = buildTree(recipe);
			const dock = newDock(tree);
			const steps = runOps(dock, out, ['hide']);
			const docked = dockedIds(dock);
			fc.pre(docked.length >= 2);
			const id = docked[pick % docked.length];
			fc.pre(dock.autoHideRegion(id));
			steps.push(`(${id} to its band)`);
			const restore = () => {
				expect(dock.restoreAutoHidden(id), 'restoreAutoHidden').toBe(true);
				steps.push(`(${id} back from its band)`);
			};
			if (!restoreLast) restore();
			// In the reverse of the order hidden: the sizes come back too.
			for (const h of hiddenIds(dock).reverse()) {
				runStep(dock, `+${h}`);
				steps.push(`+${h}`);
			}
			if (restoreLast) restore();
			expectAllDocked(dock, collectPanelIds(tree), tree, steps);
			const bad = badSizes(dock.layout.docked);
			if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
			const diff = treeDiff(dock.layout.docked, tree);
			if (diff) failCase(tree, steps, diff);
		});

	it('a region auto-hidden to a band and put back, then the hidden panes shown: the tree is as it was', async () => {
		await fc.assert(bandRoundTrip(false), params(300));
	});

	// Was a KNOWN FAILURE until #782 PR8b: the hidden panes shown while the region is in its band.
	// The region's place is its tombstone in the shadow tree now - a hidden pane shown meanwhile
	// lands beside it, in default order -, and a share counts the region in its band as there.
	// Smallest case: the pinned one below.
	it('the hidden panes shown first, then the region put back from its band', async () => {
		await fc.assert(bandRoundTrip(true), params(300));
	});
	it('(pinned) row[column[a, b], c], a hidden, b to its band, a shown, b put back', () => {
		const tree = split('s1', 'row', even(2), [
			split('s2', 'column', even(2), [panel('a'), panel('b')]),
			panel('c')
		]);
		const dock = runSteps(tree, ['-a']);
		expect(dock.autoHideRegion('b')).toBe(true);
		runStep(dock, '+a');
		expect(dock.restoreAutoHidden('b')).toBe(true);
		// row[a, b, c]: b goes back beside c (where it was when a was hidden), not below a.
		expect(shapeOf(dock.layout.docked)).toEqual(shapeOf(tree));
	});
});

describe('saving and loading changes nothing (#782 property 5)', () => {
	it('serialize / hydrate between any two steps, into the same state and into a new one made from the saved text (given the default layout again): the tree, and the tree with every hidden pane shown and back in the dock, are the same as without the save', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(1, 8), fc.nat({ max: 8 }), (recipe, recipes, cut) => {
				const tree = buildTree(recipe);
				const plain = newDock(tree);
				// Not `float`: a floated pane's remembered place is not saved, by design.
				const steps = runOps(plain, recipes, ['hide', 'hide', 'show', 'move', 'tab', 'edge']);
				const at = cut % (steps.length + 1);
				// Two ways to save and load: back into the same state (`@`), and into a new state
				// made from the saved text alone (`@@`: only the default layout is given again),
				// which then goes on with the rest of the steps.
				const saved = [...steps.slice(0, at), '@', ...steps.slice(at)];
				const savedNew = [...steps.slice(0, at), '@@', ...steps.slice(at)];
				const same = runSteps(tree, saved);
				const fresh = newDock(tree);
				for (const step of steps.slice(0, at)) runStep(fresh, step);
				const reloaded = loadedFresh(fresh);
				for (const step of steps.slice(at)) runStep(reloaded, step);
				const variants: [string[], DockState][] = [
					[saved, same],
					[savedNew, reloaded]
				];
				for (const [text, dock] of variants) {
					const diff = treeDiff(dock.layout.docked, plain.layout.docked);
					if (diff) failCase(tree, text, `not as without the save: ${diff}`);
					if (hiddenIds(dock).join() !== hiddenIds(plain).join()) {
						failCase(tree, text, `hidden panes ${hiddenIds(dock)} != ${hiddenIds(plain)}`);
					}
				}
				// Then every hidden pane shown.
				for (const id of hiddenIds(plain)) {
					runStep(plain, `+${id}`);
					for (const [text, dock] of variants) {
						runStep(dock, `+${id}`);
						text.push(`+${id}`);
					}
				}
				for (const [text, dock] of variants) {
					expectAllDocked(dock, collectPanelIds(tree), tree, text);
					const diff = treeDiff(dock.layout.docked, plain.layout.docked);
					if (diff) failCase(tree, text, `not as without the save: ${diff}`);
				}
			}),
			params(300)
		);
	});

	// Was KNOWN FAILURE (pinned) of PR1: a pane shown floating, saved or not.
	it('pinned: row[a, b, c], a hidden, b moved to the left edge, c hidden, a and c shown: every pane back in the dock', () => {
		const tree = row(['a', 'b', 'c']);
		const dock = runSteps(tree, ['-a', 'b>>left', '-c', '+a', '+c']);
		expectAllDocked(dock, ['a', 'b', 'c'], tree, []);
		expect(shapeOf(dock.layout.docked)).toEqual({ row: ['a', 'b', 'c'] });
	});

	// Was KNOWN FAILURE (pinned) of PR1: `a`, moved into c's tab group and hidden, opened floating
	// after a load. Its default place is beside the column, saved or not.
	it("pinned: row[a, column[b, c]], b hidden, a moved into c's tab group and hidden, saved and loaded", () => {
		const tree = split('s1', 'row', even(2), [
			panel('a'),
			split('s2', 'column', even(2), [panel('b'), panel('c')])
		]);
		const steps = ['-b', 'a>c:center', '-a'];
		const plain = treeAfter(tree, [...steps, '+b', '+a']);
		const loaded = treeAfter(tree, [...steps, '@', '+b', '+a']);
		expect(treeDiff(loaded, plain)).toBeNull();
		expect(shapeOf(plain)).toEqual(shapeOf(tree));
	});
});

// ----- floated panes: the remembered place (`hasHome`) -----------------------------------------
//
// The properties PR1 wrote for hide / show, for panes floated out (`~x`) and docked back to where
// they were (`^x`). The place is the pane's tombstone in the shadow tree since #782 PR6 (floating
// out, docking back, `dockExisting*`, drops and resizes are done on S), which passes the known
// failures PR1 found - kept below as ordinary cases, each with what it was.

/**
 * Float 2 to 4 panes (`out`), then run `moves` (steps of `moveKinds`), then dock the floated
 * panes back in every order: the tree is the same for all of them.
 */
const sameInAnyBackOrder = (
	trees: fc.Arbitrary<TreeRecipe>,
	outKinds: OpKind[],
	moveKinds: OpKind[],
	maxMoves: number,
	allDocked = true
) =>
	fc.property(trees, ops(2, 5), ops(0, maxMoves), (recipe: TreeRecipe, out, moves) => {
		const tree = buildTree(recipe);
		const before = newDock(tree);
		const steps = [...runOps(before, out, outKinds), ...runOps(before, moves, moveKinds)];
		const floated = floatedIds(before);
		fc.pre(floated.length >= 2 && floated.length <= 4);
		const [first, ...rest] = permutations(floated).map((order) => [
			...steps,
			...order.map((id) => `^${id}`)
		]);
		const expected = treeAfter(tree, first, allDocked);
		for (const other of rest) {
			const diff = treeDiff(treeAfter(tree, other, allDocked), expected);
			if (diff) {
				failCase(tree, other, `not as docked back ${first.slice(steps.length).join(' ')}: ${diff}`);
			}
		}
	});

/** The trees after `steps` and then the floated panes `floated` docked back in every order, as text. */
const inEveryBackOrder = (tree: DockNode, steps: string[], floated: string[]): string[] => [
	...new Set(
		permutations(floated).map((order) =>
			treeText(treeAfter(tree, [...steps, ...order.map((id) => `^${id}`)]))
		)
	)
];

describe('floated panes: the order they are docked back in does not matter (#782 property 1, floats)', () => {
	it('panes floated, docked back in any order (#733)', async () => {
		await fc.assert(sameInAnyBackOrder(treeRecipe, ['float'], [], 0), params(300));
	});

	it('then docked panes moved to an outer edge (dockExistingAtEdge), trees without tab groups (#777, #781): the same tree in every order', async () => {
		await fc.assert(
			sameInAnyBackOrder(splitTreeRecipe, ['float'], ['edge'], 2, false),
			params(300)
		);
	});

	// Was a KNOWN FAILURE until #782 PR6 (PR1's 1, by floats): when the panes next to the floated ones are all moved to
	// outer edges, their places are gone ("back" is not offered) - so the property above holds by
	// every order being wrong the same way. Smallest case: the pinned one below.
	it('the same, every pane back in the dock', async () => {
		await fc.assert(sameInAnyBackOrder(splitTreeRecipe, ['float'], ['edge'], 2), params(300));
	});
	it('pinned: row[a, b, c, d, e], a, b and c floated, d moved to the right edge and e to the left', () => {
		const tree = row(['a', 'b', 'c', 'd', 'e']);
		const dock = runSteps(tree, ['~a', '~b', '~c', 'd>>right', 'e>>left', '^a', '^b', '^c']);
		expectAllDocked(dock, ['a', 'b', 'c', 'd', 'e'], tree, []);
	});

	// Was a KNOWN FAILURE until #782 PR6 (PR1's 2, by floats): a pane moved out of its tab group to an outer edge is
	// still what its floated tab mate goes back to, when that mate is docked back before the panes
	// of the split around. Smallest case: the pinned one below.
	it('then docked panes moved to an outer edge, trees with tab groups', async () => {
		await fc.assert(sameInAnyBackOrder(treeRecipe, ['float'], ['edge'], 2, false), params(300));
	});
	it('pinned: row[a, tabs[b, c], d], b and d floated, c moved to the left edge', () => {
		const tree = split('s1', 'row', even(3), [panel('a'), tabs('t1', ['b', 'c']), panel('d')]);
		expect(inEveryBackOrder(tree, ['~b', '~d', 'c>>left'], ['b', 'd'])).toHaveLength(1);
	});

	// Was a KNOWN FAILURE until #782 PR6 (#780, decided in #782: passes with PR6): a pane moved beside another docked
	// pane with `dockExisting`. By hide / show this no longer arises (PR5); by floats it does.
	it('#780: then docked panes moved beside another (dockExisting at a side)', async () => {
		await fc.assert(sameInAnyBackOrder(splitTreeRecipe, ['float'], ['move'], 2), params(300));
	});
	it('#780 (pinned): the case of the issue', () => {
		const tree = split('s1', 'column', even(3), [
			split('s2', 'row', [0.2, 0.3, 0.5], [panel('a'), panel('b'), panel('c')]),
			panel('d'),
			panel('e')
		]);
		// What #782 decided is right, in every order: column[row[a, b], row[d, c], e] - c stays
		// beside d. Sizes: the column in thirds, a : b as they were (0.2 : 0.3), d and c half each.
		const expected = split('s1', 'column', even(3), [
			split('s2', 'row', [0.4, 0.6], [panel('a'), panel('b')]),
			split('s3', 'row', [0.5, 0.5], [panel('d'), panel('c')]),
			panel('e')
		]);
		const steps = ['~a', '~b', '~e', 'c>d:right'];
		for (const order of permutations(['a', 'b', 'e'])) {
			const all = [...steps, ...order.map((id) => `^${id}`)];
			const diff = treeDiff(treeAfter(tree, all), expected);
			if (diff) failCase(tree, all, diff);
		}
	});
	it('#780 (pinned): row[a, b, c, d], a and c floated, b moved to the left of d', () => {
		const tree = row(['a', 'b', 'c', 'd']);
		expect(inEveryBackOrder(tree, ['~a', '~c', 'b>d:left'], ['a', 'c'])).toHaveLength(1);
	});

	// Was a KNOWN FAILURE until #782 PR6 (PR1's, by floats): the pane between two floated ones moved into a tab group -
	// the two come back in the order they are docked back.
	it("then docked panes moved into another pane's tab group (dockExisting center)", async () => {
		await fc.assert(sameInAnyBackOrder(splitTreeRecipe, ['float'], ['tab'], 2), params(300));
	});
	it("pinned: row[a, b, c, d], a and c floated, b moved into d's tab group", () => {
		const tree = row(['a', 'b', 'c', 'd']);
		expect(inEveryBackOrder(tree, ['~a', '~c', 'b>d:center'], ['a', 'c'])).toHaveLength(1);
	});

	// Was a KNOWN FAILURE until #782 PR6 (PR1's, by floats): a pane moved to an outer edge and then floated itself, with
	// a pane floated before the move.
	it('edge moves between the floats (a moved pane may be floated after)', async () => {
		await fc.assert(
			sameInAnyBackOrder(splitTreeRecipe, ['float', 'float', 'edge'], [], 0),
			params(300)
		);
	});
	it('pinned: row[a, b, c], a floated, b moved to the left edge, b floated', () => {
		const tree = row(['a', 'b', 'c']);
		expect(inEveryBackOrder(tree, ['~a', 'b>>left', '~b'], ['a', 'b'])).toHaveLength(1);
	});

	// Was a KNOWN FAILURE until #782 PR6 (PR1's, by floats): a slot's size is clamped to 5% (`core/slot.ts`'s
	// `MIN_SHARE`), so a pane under 5% of its split comes back at 5% or at its own size by the order.
	// A hidden pane's `dockShare` is not clamped (the reverse order is exact: property 1 above).
	it('pinned: a pane under 5% of its split, floated with a sibling', () => {
		const weights = [1, 1, 3, 4, 4, 4, 4];
		const ids = ['a', 'b', 'c', 'd', 'e', 'f', 'g'];
		const tree = split(
			's1',
			'row',
			weights.map((w) => w / 21),
			ids.map(panel)
		);
		expect(inEveryBackOrder(tree, ['~a', '~b'], ['a', 'b'])).toHaveLength(1);
	});
});

describe('floated panes: out and back is the tree as it was (#782 property 2, floats)', () => {
	it('floated, then docked back in any order', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(1, 6), ops(6, 6), (recipe, out, back) => {
				const tree = buildTree(recipe);
				const dock = newDock(tree);
				const steps = runOps(dock, out, ['float']);
				steps.push(...runOps(dock, back, ['back']));
				// Whatever is still out comes back in the order it left.
				for (const id of floatedIds(dock)) steps.push(`^${id}`);
				const diff = treeDiff(treeAfter(tree, steps), tree);
				if (diff) failCase(tree, steps, diff);
			}),
			params(300)
		);
	});
});

describe('floated panes: a pane moved to an outer edge stays there (#782 property 3, floats)', () => {
	/** Why `id` is not the root split's child at `edge`, or `null`. */
	const notAtEdge = (root: DockNode | null, id: string, edge: string): string | null => {
		const direction = edge === 'left' || edge === 'right' ? 'row' : 'column';
		if (root?.type !== 'split' || root.direction !== direction)
			return `the root is not a ${direction}`;
		const at = edge === 'left' || edge === 'top' ? 0 : root.children.length - 1;
		return root.children[at].id === id ? null : `${id} is not the root's ${edge} child`;
	};

	const staysAtEdge = (trees: fc.Arbitrary<TreeRecipe>) =>
		fc.property(
			trees,
			ops(1, 4),
			fc.nat({ max: 6 }),
			fc.constantFrom(...EDGES),
			(recipe, out, pick, edge) => {
				const tree = buildTree(recipe);
				const before = newDock(tree);
				const steps = runOps(before, out, ['float']);
				const docked = dockedIds(before);
				fc.pre(docked.length >= 2);
				const id = docked[pick % docked.length];
				steps.push(`${id}>>${edge}`);
				for (const order of permutations(floatedIds(before))) {
					const all = [...steps, ...order.map((h) => `^${h}`)];
					const why = notAtEdge(treeAfter(tree, all), id, edge);
					if (why) failCase(tree, all, `${why}: ${treeText(treeAfter(tree, all))}`);
				}
			}
		);

	it('panes floated at any depth, one docked pane moved to an edge, docked back in any order: trees without tab groups (#777, #781)', async () => {
		await fc.assert(staysAtEdge(splitTreeRecipe), params(300));
	});

	// Was a KNOWN FAILURE until #782 PR6 (PR1's, by floats; the same case as property 1's with tab groups): the floated
	// tab mate of the moved pane comes back to it at the edge, not to the place of their group.
	it('the same with tab groups', async () => {
		await fc.assert(staysAtEdge(treeRecipe), params(300));
	});
	it('pinned: row[a, tabs[b, c], d], a and b floated, c moved to the left edge', () => {
		const tree = split('s1', 'row', even(3), [panel('a'), tabs('t1', ['b', 'c']), panel('d')]);
		const root = treeAfter(tree, ['~a', '~b', 'c>>left', '^a', '^b']);
		expect(notAtEdge(root, 'c', 'left')).toBeNull();
	});
});

describe('hidden and floated panes together (#782 PR6)', () => {
	/** Hide and float panes of a tree (2 to 4 out), and the steps that bring each back. */
	const mixedOut = (recipe: TreeRecipe, out: OpRecipe[]) => {
		const tree = buildTree(recipe);
		const before = newDock(tree);
		const steps = runOps(before, out, ['hide', 'float']);
		const back = [
			...hiddenIds(before).map((id) => `+${id}`),
			...floatedIds(before).map((id) => `^${id}`)
		];
		return { tree, steps, back };
	};

	// The default place is worked out on the shadow tree: the place of a floated pane is a default
	// sibling that is there, so a hidden pane shown first lands beside it, in default order.
	it('shown and docked back in any order: the shape of the default tree', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(2, 5), (recipe, out) => {
				const { tree, steps, back } = mixedOut(recipe, out);
				fc.pre(back.length >= 2 && back.length <= 4);
				for (const order of permutations(back)) {
					const all = [...steps, ...order];
					const got = treeAfter(tree, all);
					if (shapeText(got) !== shapeText(tree)) failCase(tree, all, treeText(got));
				}
			}),
			params(300)
		);
	});

	// Review of PR #863: after floats, hides and shows are mixed, "back" gives the old order AND
	// the old sizes. The tombstone of `a` gives way to `b` as it took from it (`removeFromShadow`
	// and its reverse), so it holds what it held.
	it('pinned: row[a .2, b .3, c .5], a floated, b hidden and shown, a docked back: the tree as it was, sizes too', () => {
		const tree = split('s1', 'row', [0.2, 0.3, 0.5], [panel('a'), panel('b'), panel('c')]);
		const dock = runSteps(tree, ['~a', '-b', '+b']);
		// While `a` is out, `b` and `c` are as they were to each other.
		const shown = split('s1', 'row', [0.375, 0.625], [panel('b'), panel('c')]);
		expect(treeDiff(dock.layout.docked, shown)).toBeNull();
		runStep(dock, '^a');
		expect(treeDiff(dock.layout.docked, tree)).toBeNull();
	});

	// The order PR5 pinned as row[b, a, c] (the float did not count the hidden pane): the default
	// order now. The sizes are not the old ones: `b` was hidden at .3 of the row of three and is
	// shown at .3 of what shows (`b` and `c`); `a` and `c` stay 2 : 5 to each other.
	it('pinned: row[a .2, b .3, c .5], b hidden, a floated, b shown, a docked back: the old order', () => {
		const tree = split('s1', 'row', [0.2, 0.3, 0.5], [panel('a'), panel('b'), panel('c')]);
		const dock = runSteps(tree, ['-b', '~a', '+b']);
		const shown = split('s1', 'row', [0.3, 0.7], [panel('b'), panel('c')]);
		expect(treeDiff(dock.layout.docked, shown)).toBeNull();
		runStep(dock, '^a');
		const back = split(
			's1',
			'row',
			[14 / 64, 15 / 64, 35 / 64],
			[panel('a'), panel('b'), panel('c')]
		);
		expect(treeDiff(dock.layout.docked, back)).toBeNull();
	});

	// Found with `DOCK_PROPERTY_RUNS=4000 DOCK_PROPERTY_SEED=7`: `e` is shown beside the place of
	// `d` (floated) in a column whose only child that shows is not one of its default siblings. Its
	// default share is then taken against the place - not the whole of what shows (sizes [1, 0]).
	it('pinned: a pane shown beside a place, in a split where no default sibling shows', () => {
		const tree = split('s1', 'row', even(4), [
			panel('a'),
			panel('b'),
			panel('c'),
			split('s2', 'column', [0.5, 0.5], [panel('d'), panel('e')])
		]);
		const steps = ['a>e:bottom', '-b', '~d', 'a>e:center', '-c', '-e', '+b', '+c', '+e'];
		const docked = treeAfter(tree, steps, false);
		expect(shapeText(docked)).toBe('{"column":["e",{"row":["a","b","c"]}]}');
		expect(docked?.type === 'split' && docked.sizes.every((size) => size > 0.1)).toBe(true);
	});

	it('pinned: column[row[a, b, c], d, e], c moved beside d with a floated and b hidden: both back in the row they left, in either order', () => {
		const tree = split('s1', 'column', even(3), [
			split('s2', 'row', [0.2, 0.3, 0.5], [panel('a'), panel('b'), panel('c')]),
			panel('d'),
			panel('e')
		]);
		// `b` was hidden at .375 of what showed of its row (`b` and `c`): what it takes of the row.
		const expected = split('s1', 'column', even(3), [
			split('s2', 'row', [0.625, 0.375], [panel('a'), panel('b')]),
			split('gen-0', 'row', [0.5, 0.5], [panel('d'), panel('c')]),
			panel('e')
		]);
		for (const back of [
			['^a', '+b'],
			['+b', '^a']
		]) {
			const all = ['~a', '-b', 'c>d:right', ...back];
			const diff = treeDiff(treeAfter(tree, all), expected);
			if (diff) failCase(tree, all, diff);
		}
	});
});

describe('floated panes: shares are kept (#782 property 4, floats)', () => {
	// #782 PR7: where the floated panes land, and with what share, is the rule of an assignment
	// from outside (below, and `shadow-rebuild.test.ts`) - not the tree without the pane any more.
	it('a docked pane that leaves the layout: the floated panes all go back docked, the sizes are sound (#743)', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(1, 3), fc.nat({ max: 6 }), (recipe, out, pick) => {
				const tree = buildTree(recipe);
				const before = newDock(tree);
				const steps = runOps(before, out, ['float']);
				const docked = dockedIds(before);
				fc.pre(docked.length >= 2);
				const gone = docked[pick % docked.length];
				for (const order of permutations(floatedIds(before))) {
					const dock = runSteps(tree, steps);
					// An assignment made from today's layout (`ThreePaneDock`'s `syncPanels`).
					dock.layout = { ...dock.layout, docked: removePanel(dock.layout.docked, gone) };
					for (const id of order) runStep(dock, `^${id}`);
					const all = [...steps, `(${gone} leaves)`, ...order.map((h) => `^${h}`)];
					expectAllDocked(
						dock,
						collectPanelIds(tree).filter((id) => id !== gone),
						tree,
						all
					);
					const bad = badSizes(dock.layout.docked);
					if (bad.length > 0) failCase(tree, all, `bad sizes ${bad.join(', ')}`);
				}
			}),
			params(300)
		);
	});

	const bandRoundTrip = (restoreLast: boolean) =>
		fc.property(treeRecipe, ops(1, 3), fc.nat({ max: 6 }), (recipe, out, pick) => {
			const tree = buildTree(recipe);
			const dock = newDock(tree);
			const steps = runOps(dock, out, ['float']);
			const docked = dockedIds(dock);
			fc.pre(docked.length >= 2);
			const id = docked[pick % docked.length];
			fc.pre(dock.autoHideRegion(id));
			steps.push(`(${id} to its band)`);
			const floated = floatedIds(dock);
			const restore = () => {
				expect(dock.restoreAutoHidden(id), 'restoreAutoHidden').toBe(true);
				steps.push(`(${id} back from its band)`);
			};
			if (!restoreLast) restore();
			for (const h of floated) {
				runStep(dock, `^${h}`);
				steps.push(`^${h}`);
			}
			if (restoreLast) restore();
			expectAllDocked(dock, collectPanelIds(tree), tree, steps);
			const bad = badSizes(dock.layout.docked);
			if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
			const diff = treeDiff(dock.layout.docked, tree);
			if (diff) failCase(tree, steps, diff);
		});

	it('a region auto-hidden to a band and put back, then the floated panes docked back: the tree is as it was (#739)', async () => {
		await fc.assert(bandRoundTrip(false), params(300));
	});

	// Was a KNOWN FAILURE until #782 PR8b (PR1's, by floats): the floated panes docked back while
	// the region is in its band. The region comes back at the share its tombstone holds in the
	// shadow tree, not by the `size` of a slot (#739).
	it('the floated panes docked back first, then the region put back from its band', async () => {
		await fc.assert(bandRoundTrip(true), params(300));
	});
	it('(pinned) row[a, b, c], a floated, b to its band, a docked back, b put back', () => {
		const tree = row(['a', 'b', 'c']);
		const dock = runSteps(tree, ['~a']);
		expect(dock.autoHideRegion('b')).toBe(true);
		runStep(dock, '^a');
		expect(dock.restoreAutoHidden('b')).toBe(true);
		expect(treeDiff(dock.layout.docked, tree)).toBeNull();
	});
});

describe('the generators (#782 PR1)', () => {
	it('make a valid tree of 3 to 7 panes, splits 1 to 3 deep', async () => {
		const depthOf = (n: DockNode): number =>
			n.type === 'split' ? 1 + Math.max(...n.children.map(depthOf)) : 0;
		const seen = new Set<string>();
		await fc.assert(
			fc.property(treeRecipe, (recipe) => {
				const tree = buildTree(recipe);
				expect(badSizes(tree)).toEqual([]);
				expect(dockedIds(newDock(tree))).toHaveLength(recipe.panels);
				expect(depthOf(tree)).toBeGreaterThanOrEqual(1);
				expect(depthOf(tree)).toBeLessThanOrEqual(3);
				// The state takes it as it is (nothing normalized away).
				expect(treeDiff(newDock(tree).layout.docked, tree)).toBeNull();
				seen.add(JSON.stringify(shapeOf(tree)));
			}),
			params(300)
		);
		expect(seen.size).toBeGreaterThan(100);
	});
});

// #782 PR7: the docked tree changed from outside (`dock.layout = ...`, made with `core/tree.ts` on
// the docked tree: what `ThreePaneDock`'s `syncPanels` and an app's own assignment do) while panes
// are floated. No guess is made of what the assignment moved (owner's decision of 2026-11-23): a
// floated pane goes back into the split / tab group it was in when that is still in the tree (by
// its id), else to its default place. No pane is lost, and the sizes stay sound.
describe('floated panes: assignments from outside in between (#782 PR7)', () => {
	const OUTSIDE: OpKind[] = ['drop', 'assign', 'assignTab'];

	it('docked panes removed and moved by assignments: every floated pane goes back docked, the sizes are sound', async () => {
		await fc.assert(
			fc.property(treeRecipe, ops(1, 4), ops(1, 3), ops(0, 2), (recipe, out, outside, more) => {
				const tree = buildTree(recipe);
				const dock = newDock(tree);
				const steps = [
					...runOps(dock, out, ['float']),
					...runOps(dock, outside, OUTSIDE),
					...runOps(dock, more, ['float', 'move', 'edge', ...OUTSIDE])
				];
				const floated = floatedIds(dock);
				fc.pre(floated.length >= 1);
				for (const id of floated) {
					runStep(dock, `^${id}`);
					steps.push(`^${id}`);
				}
				const left = floated.filter((id) => !dockedIds(dock).includes(id));
				if (left.length > 0) failCase(tree, steps, `not back docked: ${left.join(', ')}`);
				if (dock.layout.floating.length > 0) failCase(tree, steps, 'a window is left');
				const bad = badSizes(dock.layout.docked);
				if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
			}),
			params(300)
		);
	});

	it('with a region in an edge band meanwhile: no pane is lost, the sizes are sound', async () => {
		await fc.assert(
			fc.property(
				treeRecipe,
				ops(1, 3),
				ops(0, 2),
				fc.nat({ max: 6 }),
				ops(1, 3),
				(recipe, out, outside, pick, inBand) => {
					const tree = buildTree(recipe);
					const all = collectPanelIds(tree);
					const dock = newDock(tree);
					const steps = [...runOps(dock, out, ['float']), ...runOps(dock, outside, OUTSIDE)];
					const docked = dockedIds(dock);
					fc.pre(docked.length >= 2);
					const region = docked[pick % docked.length];
					fc.pre(dock.autoHideRegion(region));
					steps.push(`(${region} to its band)`);
					// Assignments while it is there (they do not touch the band: the layout is spread).
					steps.push(...runOps(dock, inBand, OUTSIDE));
					const banded = autoHiddenPanelIds(dock.layout);
					for (const id of banded) {
						if (dock.isAutoHidden(id) && dock.restoreAutoHidden(id)) steps.push(`(${id} back)`);
					}
					for (const id of floatedIds(dock)) {
						runStep(dock, `^${id}`);
						steps.push(`^${id}`);
					}
					// Every pane is in the layout once at most - docked, or a floating window whose
					// place is gone - and the ones the assignments removed are nowhere.
					const here = [...dockedIds(dock), ...dock.layout.floating.map((w) => w.id)];
					const twice = here.filter((id, i) => here.indexOf(id) !== i);
					if (twice.length > 0) failCase(tree, steps, `twice: ${twice.join(', ')}`);
					const removed = new Set(steps.filter((x) => x[0] === '!').map((x) => x.slice(1)));
					const lost = all.filter((id) => !removed.has(id) && !here.includes(id));
					if (lost.length > 0) failCase(tree, steps, `lost: ${lost.join(', ')}`);
					const bad = badSizes(dock.layout.docked);
					if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
					if (!validateDockLayout(JSON.parse(dock.serialize())).ok)
						failCase(tree, steps, 'the layout does not load again');
				}
			),
			params(300)
		);
	});

	it('a floated pane goes back into the split / tab group it was in when that is still in the tree', async () => {
		const seen = { there: 0, gone: 0 };
		await fc.assert(
			fc.property(treeRecipe, ops(1, 4), ops(1, 3), (recipe, out, outside) => {
				const tree = buildTree(recipe);
				const dock = newDock(tree);
				const steps = [...runOps(dock, out, ['float'])];
				// The container each floated pane is in, in S, before anything is assigned.
				const homes = new Map<string, string>();
				const note = (node: ShadowNode | null): void => {
					if (!node || node.type === 'panel') return;
					for (const child of node.children) {
						if (child.type === 'panel' && child.away) homes.set(child.id, node.id);
						note(child);
					}
				};
				note(shadowStateOf(dock).shadow);
				steps.push(...runOps(dock, outside, OUTSIDE));
				const floated = floatedIds(dock);
				fc.pre(floated.length >= 1);
				// As the tree is right after the assignments: the panes whose container is still
				// there go back first (a default place may make a container again with its id).
				const still = new Set(
					floated.filter((id) => {
						const home = homes.get(id);
						return home !== undefined && findNode(dock.layout.docked, home) !== null;
					})
				);
				for (const id of [...floated].sort((x, y) => Number(still.has(y)) - Number(still.has(x)))) {
					const home = homes.get(id);
					const there = still.has(id);
					runStep(dock, `^${id}`);
					steps.push(`^${id}`);
					if (!there) {
						seen.gone++;
						continue;
					}
					seen.there++;
					const now = findParent(dock.layout.docked, id)?.id;
					if (now !== home) failCase(tree, steps, `${id} is in ${now}, not in ${home}`);
				}
				if (dock.layout.floating.length > 0) failCase(tree, steps, 'a window is left');
				const bad = badSizes(dock.layout.docked);
				if (bad.length > 0) failCase(tree, steps, `bad sizes ${bad.join(', ')}`);
			}),
			params(300)
		);
		// Both happen: the container still there, and gone (the default place).
		expect(seen.there).toBeGreaterThan(50);
		expect(seen.gone).toBeGreaterThan(20);
	});
});

// #782 PR8d: the `collapsed` flag of a docked region (a band, #663 ③-B) is held by the shadow
// tree S - the one of a region that is the only child of its split of S that shows too. What
// holds for every tree and every order of steps: the docked tree is what S shows, flags and all,
// and a step changes the flag of the regions it is about only.
describe('collapsed regions over floats, edge bands and hidden panes (#782 PR8d)', () => {
	type Flags = Map<string, string | null>;
	/** The collapsed regions of a docked tree: id -> the id of the split each is a child of. */
	const flagsOf = (
		node: DockNode | null,
		parent: string | null = null,
		into: Flags = new Map()
	): Flags => {
		if (node === null) return into;
		if (node.type === 'split') node.children.forEach((c) => flagsOf(c, node.id, into));
		else if (node.collapsed === true) into.set(node.id, parent);
		return into;
	};
	/** The regions of a docked tree that can be collapsed (a pane or a tab group that is a split's child), by id. */
	const regionsOf = (node: DockNode | null): string[] =>
		node?.type === 'split'
			? node.children.flatMap((c) => (c.type === 'split' ? regionsOf(c) : [c.id]))
			: [];
	/** The ids a step on the pane `id` is about in `docked`: the pane, and its tab group with its tabs. */
	const about = (docked: DockNode | null, id: string): string[] => {
		const group = findParent(docked, id);
		return group?.type === 'tabs' ? [id, group.id, ...group.children.map((c) => c.id)] : [id];
	};
	type Kind =
		'float' | 'back' | 'hide' | 'show' | 'band' | 'restore' | 'collapse' | 'save' | 'move';
	const KINDS: Kind[] = [
		'float',
		'back',
		'hide',
		'show',
		'band',
		'restore',
		'collapse',
		'save',
		'move'
	];
	// The steps that take a pane out of its place (a move does, and puts it somewhere else).
	const OUT: Kind[] = ['float', 'hide', 'band', 'move'];

	/** One step of `kinds` on `dock`: its text, what it is, and the ids it is about; `null` when none can run. */
	const step = (
		dock: DockState,
		op: OpRecipe,
		kinds: Kind[]
	): { text: string; kind: Kind; ids: string[] } | null => {
		const docked = dockedIds(dock);
		const regions = regionsOf(dock.layout.docked);
		const able = kinds.filter((kind) =>
			kind === 'float' || kind === 'hide' || kind === 'band' || kind === 'move'
				? docked.length > 1
				: kind === 'back'
					? floatedIds(dock).length > 0
					: kind === 'show'
						? hiddenIds(dock).length > 0
						: kind === 'restore'
							? dock.autoHidden.length > 0
							: kind === 'collapse'
								? regions.length > 0
								: true
		);
		if (able.length === 0) return null;
		const kind = able[op.kind % able.length];
		const pick = (ids: string[]): string => ids[op.i % ids.length];
		const before = dock.layout.docked;
		if (kind === 'float' || kind === 'hide') {
			const id = pick(docked);
			const text = `${kind === 'float' ? '~' : '-'}${id}`;
			runStep(dock, text);
			return { text, kind, ids: about(before, id) };
		}
		if (kind === 'move') {
			// To a side of another pane that shows (the pane of a band is no target of a drop).
			const id = pick(docked);
			const others = docked.filter((d) => d !== id);
			const target = others[op.j % others.length];
			const text = `${id}>${target}:${EDGES[op.r % EDGES.length]}`;
			runStep(dock, text);
			return { text, kind, ids: [...about(before, id), ...about(dock.layout.docked, id)] };
		}
		if (kind === 'band') {
			const id = pick(docked);
			const done = dock.autoHideRegion(id);
			return { text: `band ${id}${done ? '' : ' (refused)'}`, kind, ids: about(before, id) };
		}
		if (kind === 'back' || kind === 'show') {
			const id = pick(kind === 'back' ? floatedIds(dock) : hiddenIds(dock));
			const text = `${kind === 'back' ? '^' : '+'}${id}`;
			runStep(dock, text);
			return { text, kind, ids: about(dock.layout.docked, id) };
		}
		if (kind === 'restore') {
			const entry = dock.autoHidden[op.i % dock.autoHidden.length];
			const panes = regionPanelIds(entry.node);
			dock.restoreAutoHidden(entry.node.id);
			return {
				text: `restore ${entry.node.id}`,
				kind,
				ids: [entry.node.id, ...panes.flatMap((id) => about(dock.layout.docked, id))]
			};
		}
		if (kind === 'collapse') {
			const id = pick(regions);
			const to = !dock.isDockedCollapsed(id);
			dock.setDockedCollapsed(id, to);
			return { text: `${to ? 'collapse' : 'expand'} ${id}`, kind, ids: [id] };
		}
		runStep(dock, '@');
		return { text: '@', kind, ids: [] };
	};

	/** Why the flags `after` a step are not what the flags `before` it and the step say, or `null`. */
	const wrongFlags = (
		before: Flags,
		after: Flags,
		docked: DockNode | null,
		kind: Kind,
		ids: string[]
	): string | null => {
		const mine = new Set(ids);
		for (const id of after.keys()) {
			if (!before.has(id) && !mine.has(id)) return `${id} is collapsed by a step on ${ids[0]}`;
		}
		for (const [id, parent] of before) {
			if (after.has(id) || mine.has(id)) continue;
			// A pane that leaves may leave a band with nothing open beside it: the region is in
			// another split now (its own showed one child and folded, or shows it alone), or every
			// region left beside it was a band (`normalizeCollapsed`). Nothing else expands a band.
			const now = findParent(docked, id);
			const beside = now?.type === 'split' ? now.children.filter((c) => c.id !== id) : [];
			const left =
				OUT.includes(kind) &&
				((now?.id ?? null) !== parent || beside.every((c) => before.has(c.id)));
			if (!left) return `${id} is expanded by a step on ${ids[0] ?? 'nothing'}`;
		}
		return null;
	};

	/** Does S hold a band on the only child showing of one of its splits (what the docked tree alone held before PR8d)? */
	const holdsLone = (node: ShadowNode | null, flags: Flags): boolean => {
		if (node?.type !== 'split') return false;
		const shown = node.children.filter((c) => projectShadow(c) !== null);
		const only = shown.length === 1 ? projectShadow(shown[0]) : null;
		if (only && flags.has(only.id)) return true;
		return node.children.some((c) => holdsLone(c, flags));
	};

	it('S shows the docked tree with its flags, and a step changes the flags of its own regions only', async () => {
		const seen = { kept: 0, alone: 0, held: 0 };
		await fc.assert(
			fc.property(treeRecipe, ops(4, 24), (recipe, recipes) => {
				const tree = buildTree(recipe);
				const dock = newDock(tree);
				const steps: string[] = [];
				for (const op of recipes) {
					const before = flagsOf(dock.layout.docked);
					const done = step(dock, op, KINDS);
					if (done === null) continue;
					steps.push(done.text);
					const { shadow } = shadowStateOf(dock);
					if (!sameDocked(projectShadow(shadow), dock.layout.docked)) {
						failCase(tree, steps, `S shows ${JSON.stringify(projectShadow(shadow))}`);
					}
					const after = flagsOf(dock.layout.docked);
					const wrong = wrongFlags(before, after, dock.layout.docked, done.kind, done.ids);
					if (wrong) failCase(tree, steps, wrong);
					for (const id of before.keys()) if (after.has(id)) seen.kept++;
					if (before.size > after.size && OUT.includes(done.kind)) seen.alone++;
					if (holdsLone(shadow, after)) seen.held++;
				}
			}),
			params(1000)
		);
		// All of it happens: bands kept over the steps, bands left alone, and bands beside a place.
		if (!RUNS) {
			expect(seen.kept).toBeGreaterThan(500);
			expect(seen.alone).toBeGreaterThan(20);
			expect(seen.held).toBeGreaterThan(50);
		}
	});

	it('panes out and back in any order: the bands of the regions they were not in are as they were', async () => {
		let cases = 0;
		await fc.assert(
			fc.property(
				treeRecipe,
				ops(1, 4),
				ops(1, 4),
				ops(0, 3),
				ops(8, 8),
				(recipe, first, out, then, back) => {
					const tree = buildTree(recipe);
					const dock = newDock(tree);
					const steps: string[] = [];
					const run = (recipes: OpRecipe[], kinds: Kind[]): string[] =>
						recipes.flatMap((op) => {
							const done = step(dock, op, kinds);
							if (done === null) return [];
							steps.push(done.text);
							return done.ids;
						});
					run(first, ['collapse']);
					const start = dock.layout.docked;
					const moved = new Set(run(out, ['float', 'band']));
					// Bands made while panes are out: beside a place, some of them.
					run(then, ['collapse']);
					const held = flagsOf(dock.layout.docked);
					for (const id of run(back, ['back', 'restore'])) moved.add(id);
					for (const id of floatedIds(dock)) {
						runStep(dock, `^${id}`);
						steps.push(`^${id}`);
						for (const x of about(dock.layout.docked, id)) moved.add(x);
					}
					for (const entry of [...dock.autoHidden]) {
						dock.restoreAutoHidden(entry.node.id);
						steps.push(`restore ${entry.node.id}`);
						for (const id of regionPanelIds(entry.node))
							for (const x of about(dock.layout.docked, id)) moved.add(x);
					}
					// Every pane is back where it was (the order does not matter) ...
					const diff = treeDiff(dock.layout.docked, start);
					if (diff) failCase(tree, steps, diff);
					// ... and a region no pane left or came back into is a band exactly when it was
					// one while they were out.
					const now = flagsOf(dock.layout.docked);
					for (const id of regionsOf(dock.layout.docked)) {
						if (moved.has(id)) continue;
						if (now.has(id) !== held.has(id)) {
							failCase(tree, steps, `${id}: ${held.has(id) ? 'was' : 'was not'} a band while out`);
						}
					}
					if (held.size > 0) cases++;
				}
			),
			params(500)
		);
		if (!RUNS) expect(cases).toBeGreaterThan(100);
	});

	it('saved and loaded with a band beside the place of a pane in an edge band: the band and the place are kept', () => {
		// row[column[a, b], c, d]: `b` to an edge band, then `a` - the only child of its column
		// that shows - collapsed beside `c` and `d`. The saved tree holds the flag and the place.
		const dock = newDock(
			split('s', 'row', even(3), [
				split('k', 'column', even(2), [panel('a'), panel('b')]),
				panel('c'),
				panel('d')
			])
		);
		expect(dock.autoHideRegion('b')).toBe(true);
		dock.setDockedCollapsed('a', true);
		const fresh = loadedFresh(dock);
		expect(fresh.isDockedCollapsed('a')).toBe(true);
		expect(sameDocked(projectShadow(shadowStateOf(fresh).shadow), fresh.layout.docked)).toBe(true);
		expect(fresh.restoreAutoHidden('b')).toBe(true);
		expect(shapeOf(fresh.layout.docked)).toEqual({ row: [{ column: ['a', 'b'] }, 'c', 'd'] });
		expect(fresh.isDockedCollapsed('a')).toBe(true);
	});

	// Cross-review of PR #879: what #782 PR8b / PR8c saved - `version: 4`, the flag on `docked`
	// only, not in the tree of the bands - reads the same.
	it('a layout saved before PR8d (no flag in the tree of the bands) loads with the band, the place and the shares', () => {
		const dock = newDock(
			split('s', 'row', even(3), [
				split('k', 'column', [0.38, 0.62], [panel('a'), panel('b')]),
				panel('c'),
				panel('d')
			])
		);
		expect(dock.autoHideRegion('b')).toBe(true);
		dock.setDockedCollapsed('a', true);
		const saved = JSON.parse(dock.serialize()) as Record<string, unknown>;
		const strip = (node: unknown): unknown => {
			if (Array.isArray(node)) return node.map(strip);
			if (typeof node !== 'object' || node === null) return node;
			const out: Record<string, unknown> = {};
			for (const [key, value] of Object.entries(node))
				if (key !== 'collapsed') out[key] = strip(value);
			return out;
		};
		expect(JSON.stringify(saved.dockedWithAutoHidden)).toContain('"collapsed":true');
		const old = { ...saved, dockedWithAutoHidden: strip(saved.dockedWithAutoHidden) };
		expect(JSON.stringify(saved.docked)).toContain('"collapsed":true');
		const fresh = newDock(panel('z'));
		expect(fresh.hydrate(JSON.stringify(old))).toBe(true);
		expect(fresh.isDockedCollapsed('a')).toBe(true);
		expect(fresh.restoreAutoHidden('b')).toBe(true);
		expect(shapeOf(fresh.layout.docked)).toEqual({ row: [{ column: ['a', 'b'] }, 'c', 'd'] });
		expect(fresh.isDockedCollapsed('a')).toBe(true);
		const column = findNode(fresh.layout.docked, 'k');
		expect(column?.type === 'split' && column.sizes[0]).toBeCloseTo(0.38, 9);
	});
});
