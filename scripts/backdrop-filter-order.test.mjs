/**
 * `backdrop-filter` の書く順の検出（scripts/lib/backdrop-filter-order.mjs、verify-architecture の
 * rule `backdrop-filter-order`、conventions §9）のテスト。依存を足さない（Node 標準の `node:test` のみ）。
 *
 * 実行: `node --test scripts/backdrop-filter-order.test.mjs`
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { findBackdropFilterOrder } from './lib/backdrop-filter-order.mjs';

const found = (css) => findBackdropFilterOrder(css).map((h) => `${h.line} ${h.kind}`);

test('違反: -webkit- が無印より後ろ（圧縮で無印が消える）', () => {
	assert.deepEqual(
		found(
			'.a {\n\tbackdrop-filter: var(--b, none);\n\t-webkit-backdrop-filter: var(--b, none);\n}'
		),
		['3 after-standard']
	);
	assert.deepEqual(
		found('.a{backdrop-filter:blur(3px);color:red;-webkit-backdrop-filter:blur(3px)}'),
		['1 after-standard']
	);
});

test('違反: -webkit- だけ', () => {
	assert.deepEqual(found('.a { -webkit-backdrop-filter: none; }'), ['1 no-standard']);
});

test('違反: @media・入れ子の中、離れた 2 つの規則はそれぞれ見る', () => {
	assert.deepEqual(
		found(
			'@media (x) {\n.a { backdrop-filter: none; -webkit-backdrop-filter: none; }\n}\n.b { backdrop-filter: none; }\n.c { -webkit-backdrop-filter: none; }'
		),
		['2 after-standard', '5 no-standard']
	);
});

test('許可: -webkit- が先・無印だけ・別の規則・@supports の条件・コメント・文字列', () => {
	for (const css of [
		'.a { -webkit-backdrop-filter: none; backdrop-filter: none; }',
		'.a { backdrop-filter: none; }',
		'.a { backdrop-filter: none; } .b { -webkit-backdrop-filter: none; backdrop-filter: none }',
		'@supports not ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))) { .a { color: red; } }',
		'.a { backdrop-filter: none; /* -webkit-backdrop-filter: none; */ }',
		".a { backdrop-filter: none; content: '; -webkit-backdrop-filter: none;'; }"
	])
		assert.deepEqual(found(css), [], css);
});
