/**
 * `searchFold` against the cases it shares with `banto_core::search_fold::fold`
 * (Issue #1357, `crates/banto-core/testdata/search-fold-parity.json`). The
 * grid-svelte file is a generated copy of the admin-core one (`pnpm check:search-fold`).
 */
import { describe, expect, it } from 'vitest';
import fixture from '../../../crates/banto-core/testdata/search-fold-parity.json';
import { searchFold } from '../src/search-fold';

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

	it('leaves a lone surrogate as it is', () => {
		expect(searchFold('\uD800A\uDC00ﾞ')).toBe('\uD800a\uDC00\u3099');
	});

	// Every code point, alone and followed by each mark (as the Rust tests do).
	it('is idempotent for every character', () => {
		const broken: string[] = [];
		for (let code = 0; code <= 0x10ffff; code++) {
			if (code >= 0xd800 && code <= 0xdfff) continue;
			const char = String.fromCodePoint(code);
			for (const mark of ['', '\u3099', '\u309A']) {
				const once = searchFold(char + mark);
				if (searchFold(once) !== once) broken.push(code.toString(16));
			}
		}
		expect(broken).toEqual([]);
	}, 60_000);
});
