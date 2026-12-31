// GENERATED - DO NOT EDIT. A copy of packages/admin-core/src/search-fold.ts
// written by scripts/sync-search-fold.mjs (Issue #1357). Edit that file, then
// run `pnpm sync:search-fold`; CI (`pnpm check:search-fold`) fails when
// this copy differs.

/**
 * Folding of spelling variants for search (Issue #1357,
 * `docs/design/search-normalization-design.md` §3 and §8): the TypeScript side
 * of `banto_core::search_fold::fold` (`crates/banto-core/src/search_fold.rs`),
 * which is where the rules are written down. Both must give the same answer for
 * every string (shared cases:
 * `crates/banto-core/testdata/search-fold-parity.json`). Used by the InMemory
 * provider and the grid's client filter and quick search, for the columns
 * marked to fold.
 *
 * Packages do not import each other (conventions §4), so this file is the one
 * source: `packages/admin-core/src/search-fold.ts` is the original and
 * `scripts/sync-search-fold.mjs` copies it to
 * `packages/grid-svelte/src/core/search-fold.ts` under a "generated" banner.
 * Edit the admin-core file only, then run `pnpm sync:search-fold`; CI fails when
 * the copy differs (`pnpm check:search-fold`).
 *
 * `toLowerCase` and `normalize` are deliberately not used: only ASCII `A`-`Z`
 * change case, and this is not NFKC.
 */

/** The full-width forms of `U+FF61..=U+FF9D`, in code point order. */
const HALF_KANA =
	'。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン';

/** Katakana that compose with `U+3099`, and the composed forms, in the same order. */
const VOICED_FROM = 'カキクケコサシスセソタチツテトハヒフヘホウワヰヱヲヽ';
const VOICED_TO = 'ガギグゲゴザジズゼゾダヂヅデドバビブベボヴヷヸヹヺヾ';

/** The same for `U+309A`. */
const SEMI_VOICED_FROM = 'ハヒフヘホ';
const SEMI_VOICED_TO = 'パピプペポ';

const DAKUTEN = '\u3099';
const HANDAKUTEN = '\u309A';

/** `text` with the spelling variants folded away. Folding a folded string changes nothing. */
export function searchFold(text: string): string {
	let out = '';
	// By code point, so that a surrogate pair stays whole.
	for (const char of text) {
		const mapped = mapWidthAndKana(char);
		if (mapped === DAKUTEN) out = pushMark(out, DAKUTEN, VOICED_FROM, VOICED_TO);
		else if (mapped === HANDAKUTEN) {
			out = pushMark(out, HANDAKUTEN, SEMI_VOICED_FROM, SEMI_VOICED_TO);
		} else out += mapped;
	}
	return out;
}

/** The one-to-one part of the rules. `char` is one code point. */
function mapWidthAndKana(char: string): string {
	const code = char.codePointAt(0)!;
	if (code >= 0xff01 && code <= 0xff5e) return lowerAscii(code - 0xfee0);
	if (code === 0x3000) return ' ';
	if (code >= 0xff61 && code <= 0xff9d) return HALF_KANA.charAt(code - 0xff61);
	if (code === 0xff9e) return DAKUTEN;
	if (code === 0xff9f) return HANDAKUTEN;
	if ((code >= 0x3041 && code <= 0x3096) || code === 0x309d || code === 0x309e) {
		return String.fromCharCode(code + 0x60);
	}
	if (code >= 0x41 && code <= 0x5a) return lowerAscii(code);
	return char;
}

/** The ASCII character `code`, lowercased when it is `A`-`Z`. */
function lowerAscii(code: number): string {
	return String.fromCharCode(code >= 0x41 && code <= 0x5a ? code + 0x20 : code);
}

/**
 * `out` with `mark` joined to its last character when `from` has it, and with
 * the mark appended as it is otherwise. Every base is a single UTF-16 unit.
 */
function pushMark(out: string, mark: string, from: string, to: string): string {
	const index = out === '' ? -1 : from.indexOf(out.charAt(out.length - 1));
	return index < 0 ? out + mark : out.slice(0, -1) + to.charAt(index);
}
