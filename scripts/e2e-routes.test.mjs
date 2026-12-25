/**
 * e2e の spec が開く画面の path に、ルートがあること（#1379）。
 * scaffold が画面を消して spec を残すと、派生先の e2e を流すまで分からないので、静的に確かめる
 * （template-acceptance が本体と、各 preset を適用したコピーの両方で流す）。
 * 見るのは文字列でそのまま書いた path（`goto('/x')`・`tauriUrl('/x')`・`path: '/x'`・`const PATH = '/x'`）
 * だけ。変数で組み立てた path は対象外（見落としはあるが、誤検出はしない）。
 * 依存なし（Node 標準の `node:test` のみ）。
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const e2e = path.join(repoRoot, 'e2e');
const routes = path.join(repoRoot, 'apps/admin-template/src/routes');

/** 生成してから流す suite（`pnpm banto add resource`）は、そのルートが本体に無いので見ない。 */
const GENERATED_SUITES = ['tests-add-resource'];

/** ルートの URL の形（`[id]` は 1 区間の何か）。`(app)` などのグループは URL に出ない。 */
function routePatterns(dir, segments = []) {
	return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
		if (entry.isDirectory()) {
			const segment = /^\(.*\)$/.test(entry.name) ? [] : [entry.name];
			return routePatterns(path.join(dir, entry.name), [...segments, ...segment]);
		}
		// `+page.ts` だけのルート（/settings はカテゴリへ転送する）も画面の URL。
		return /^\+page\.(svelte|ts)$/.test(entry.name) ? [segments] : [];
	});
}

function specFiles(dir) {
	return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
		const full = path.join(dir, entry.name);
		if (entry.isDirectory()) {
			if (GENERATED_SUITES.includes(entry.name) || entry.name.startsWith('test-results')) return [];
			return entry.name === 'playwright-report' ? [] : specFiles(full);
		}
		return entry.name.endsWith('.ts') ? [full] : [];
	});
}

/**
 * smoke は 1 本の spec を全プリセットで使い、消える画面の区間は実行時の `test.skip`（依存の有無）で
 * 飛ばす。その形の path は、依存が無いコピーでは数えない。
 */
const SKIPPED_WITHOUT = {
	'e2e/tests/smoke.spec.ts': {
		'/chart-gallery': '@banto/charts',
		'/items/report': '@banto/report',
		'/panel/': '@banto/dock-svelte'
	}
};

function skippedAtRuntime(rel, url) {
	const rules = Object.entries(SKIPPED_WITHOUT[rel] ?? {});
	const pkg = path.join(repoRoot, 'apps/admin-template/package.json');
	const { dependencies } = JSON.parse(fs.readFileSync(pkg, 'utf8'));
	return rules.some(([prefix, dep]) => url.startsWith(prefix) && !(dep in dependencies));
}

const TARGET =
	/(?:\bgoto\(\s*|\btauriUrl\(\s*|\bpath: |\bconst [A-Z_]*(?:PATH|PICKED) = )(['"`])(\/[^'"`]*)\1/g;

/** 動的な区間に語（窓の名前など）が入るルート。ほかの `[id]` はレコードの番号。 */
const WORD_PARAM_ROUTES = ['panel/[id]'];

/**
 * 動的な区間（`[id]`）に合わせるのは、数字か、変数を埋めた区間だけ（上の表のルートは語も）。
 * どこでも語を合わせると、消えた固定のルート（`/items/report`）が `/items/[id]` に合って見落とす。
 */
function routeExists(patterns, url) {
	const parts = url.split(/[?#]/)[0].split('/').filter(Boolean);
	return patterns.some((route) => {
		const words = WORD_PARAM_ROUTES.includes(route.join('/'));
		return (
			route.length === parts.length &&
			route.every((s, i) => {
				if (parts[i].includes('${')) return true;
				return /^\[.*\]$/.test(s) ? words || /^\d+$/.test(parts[i]) : s === parts[i];
			})
		);
	});
}

test('消えた固定のルートを、動的なルートで有ることにしない', () => {
	const without = [['items'], ['items', '[id]']];
	const full = [...without, ['items', 'report']];
	assert.equal(routeExists(full, '/items/report'), true);
	assert.equal(routeExists(without, '/items/report'), false);
	for (const url of ['/items', '/items?view=low', '/items/1', '/items/${itemId}#x'])
		assert.equal(routeExists(without, url), true, url);
	assert.equal(routeExists(without, '/panel/monthly'), false);
	assert.equal(routeExists([['panel', '[id]']], '/panel/monthly'), true);
});

test('e2e が開く path はすべてルートに実在する', () => {
	const patterns = routePatterns(routes);
	const exists = (url) => routeExists(patterns, url);
	let seen = 0;
	const missing = [];
	for (const file of specFiles(e2e)) {
		for (const [, , url] of fs.readFileSync(file, 'utf8').matchAll(TARGET)) {
			seen++;
			const rel = path.relative(repoRoot, file).replaceAll('\\', '/');
			if (!exists(url) && !skippedAtRuntime(rel, url)) missing.push(`${rel}: ${url}`);
		}
	}
	assert.ok(seen > 0, 'e2e に path が 1 つも見つからない（書き方を変えたらこの試験も直す）');
	assert.deepEqual(missing, [], 'ルートの無い画面を開く e2e が残っている');
});
