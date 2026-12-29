/**
 * axe の走査（`e2e/visual/a11y.spec.ts` の `PAGES`）が開く path に、画面のルートがあること。
 * scaffold が画面を消して項目を残すと、派生先の CI の e2e まで行かないと分からないので、
 * 静的に確かめる（template-acceptance が本体と、各 preset を適用したコピーの両方で流す）。
 * 依存なし（Node 標準の `node:test` のみ）。
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const spec = path.join(repoRoot, 'e2e/visual/a11y.spec.ts');
const routes = path.join(repoRoot, 'apps/admin-template/src/routes');

// display の preset は e2e/visual ごと消す。
const skip = !fs.existsSync(path.dirname(spec));

test('a11y.spec.ts の PAGES の path はすべてルートに実在する', { skip }, () => {
	const source = fs.readFileSync(spec, 'utf8');
	const list = /\nconst PAGES\b[^\n]*\[\n([\s\S]*?)\n\];/.exec(source);
	assert.ok(list, 'PAGES の宣言が見つからない（書き方を変えたらこの試験も直す）');
	const paths = [...list[1].matchAll(/\bpath: '([^']*)'/g)].map((m) => m[1]);
	const entries = [...list[1].matchAll(/\bheading: '/g)];
	assert.ok(paths.length > 0, 'PAGES に path が 1 つも無い');
	assert.equal(paths.length, entries.length, "path が `path: '...'` の形でない項目がある");
	const missing = paths.filter((p) => {
		// 数字の区間はレコードの番号（`/quotes/1` のルートは `quotes/[id]`）。語は合わせない。
		const route = p.replace(/\/\d+(?=\/|$)/g, '/[id]');
		// `+page.ts` だけのルート（/settings はカテゴリへ転送する）も画面の URL。
		return !['(app)', ''].some((g) =>
			['+page.svelte', '+page.ts'].some((f) => fs.existsSync(path.join(routes, g, route, f)))
		);
	});
	assert.deepEqual(missing, [], 'ルートの無い画面を走査する項目が残っている');
});
