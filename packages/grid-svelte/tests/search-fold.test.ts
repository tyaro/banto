/**
 * `searchFold` against the cases it shares with `banto_core::search_fold::fold`
 * (Issue #1357, `crates/banto-core/testdata/search-fold-parity.json`). The
 * grid-svelte file is a generated copy of the admin-core one (`pnpm check:search-fold`).
 */
import { describe, expect, it } from 'vitest';
import fixture from '../../../crates/banto-core/testdata/search-fold-parity.json';
import { searchFold } from '../src/core/search-fold';

describe('searchFold', () => {
	it('folds the shared cases, and folding again changes nothing', () => {
		expect(fixture.cases.length).toBeGreaterThan(0);
		for (const { input, folded, note } of fixture.cases) {
			expect(searchFold(input), note).toBe(folded);
			expect(searchFold(folded), note).toBe(folded);
		}
	});

	it('answers the shared match table', () => {
		expect(fixture.matches.length).toBeGreaterThan(0);
		for (const { query, value, match, note } of fixture.matches) {
			expect(searchFold(value).includes(searchFold(query)), `${note}: ${query} / ${value}`).toBe(
				match
			);
		}
	});
});
