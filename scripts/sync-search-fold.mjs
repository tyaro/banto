#!/usr/bin/env node
/**
 * 検索の表記ゆれを畳む関数（`search-fold.ts`）を 1 つの原本から写す（Issue #1357）。
 *
 * `@banto/admin-core`（InMemory）と `@banto/grid-svelte` は互いを import できない
 * （conventions §4）ので、`sync-datetime-core.mjs` と同じ形で、原本を
 * `packages/admin-core/src/search-fold.ts` の 1 つに決め、grid-svelte には「生成物」の
 * 見出しを付けた写しを置く。写しは git に入れる（公開するパッケージの `src` の一部）。
 *
 *   node scripts/sync-search-fold.mjs           写しを書き直す（`pnpm sync:search-fold`）
 *   node scripts/sync-search-fold.mjs --check   写しが原本と違えば exit 1（`pnpm check:search-fold`、CI）
 *
 * 原本を直したら `pnpm sync:search-fold` を走らせて、写しも同じコミットに入れる。
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const SOURCE = 'packages/admin-core/src/search-fold.ts';

export const COPIES = ['packages/grid-svelte/src/core/search-fold.ts'];

const BANNER = `// GENERATED - DO NOT EDIT. A copy of ${SOURCE}
// written by scripts/sync-search-fold.mjs (Issue #1357). Edit that file, then
// run \`pnpm sync:search-fold\`; CI (\`pnpm check:search-fold\`) fails when
// this copy differs.

`;

/** 改行は LF に揃えて比べる（Windows の作業ツリーが CRLF でも同じ結果にする）。 */
const normalize = (text) => text.replace(/\r\n/g, '\n');

/** 原本の本文から写しの本文を作る。 */
export function renderCopy(sourceText) {
	return BANNER + normalize(sourceText);
}

/**
 * `root` の下で写しを確かめる（`write` なら書き直す）。原本と違う（または無い）写しの
 * パスを返す。`write` のときは、書き直したパスを返す。
 */
export function syncSearchFold(root, { write }) {
	const expected = renderCopy(fs.readFileSync(path.join(root, SOURCE), 'utf8'));
	const stale = [];
	for (const rel of COPIES) {
		const file = path.join(root, rel);
		const actual = fs.existsSync(file) ? normalize(fs.readFileSync(file, 'utf8')) : null;
		if (actual === expected) continue;
		stale.push(rel);
		if (write) fs.writeFileSync(file, expected);
	}
	return stale;
}

function main() {
	const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
	const check = process.argv.includes('--check');
	const stale = syncSearchFold(repoRoot, { write: !check });
	if (stale.length === 0) {
		console.log(`[sync-search-fold] OK: 写し ${COPIES.length} 件は原本（${SOURCE}）と同じ。`);
		return;
	}
	if (check) {
		console.error(`[sync-search-fold] 原本（${SOURCE}）と違う写しがある:`);
		for (const rel of stale) console.error(`  - ${rel}`);
		console.error(
			'写しは手で直さない。原本を直して `pnpm sync:search-fold` を走らせ、写しも一緒にコミットする。'
		);
		process.exit(1);
	}
	for (const rel of stale) console.log(`[sync-search-fold] 書き直した: ${rel}`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
