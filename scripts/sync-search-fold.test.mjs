/**
 * `sync-search-fold.mjs`（Issue #1357）: 写しを作る・違いを見つける・書き直す。
 * 一時ディレクトリに原本だけを置いて確かめる（リポジトリの実物は `--check` が見る）。
 */
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { COPIES, SOURCE, syncSearchFold } from './sync-search-fold.mjs';

function tempRepo(sourceText) {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'sync-search-fold-'));
	for (const rel of [SOURCE, ...COPIES]) {
		fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
	}
	fs.writeFileSync(path.join(root, SOURCE), sourceText);
	return root;
}

test('写しが無い・違うと check が見つけ、write が直す', (t) => {
	const root = tempRepo('export const A = 1;\n');
	t.after(() => fs.rmSync(root, { recursive: true, force: true }));

	// 無い: check は挙げるだけで、何も書かない。
	assert.deepEqual(syncSearchFold(root, { write: false }), COPIES);
	assert.ok(!fs.existsSync(path.join(root, COPIES[0])));

	// 書く → 同じになる。
	assert.deepEqual(syncSearchFold(root, { write: true }), COPIES);
	assert.deepEqual(syncSearchFold(root, { write: false }), []);
	const copy = fs.readFileSync(path.join(root, COPIES[0]), 'utf8');
	assert.match(copy, /^\/\/ GENERATED - DO NOT EDIT\./);
	assert.ok(copy.endsWith('\n\nexport const A = 1;\n'));

	// 写しを手で直すと見つかる。
	fs.appendFileSync(path.join(root, COPIES[0]), 'export const C = 3;\n');
	assert.deepEqual(syncSearchFold(root, { write: false }), COPIES);

	// 原本を直すと写しが古くなる。
	syncSearchFold(root, { write: true });
	fs.writeFileSync(path.join(root, SOURCE), 'export const A = 2;\n');
	assert.deepEqual(syncSearchFold(root, { write: false }), COPIES);
});

test('CRLF の作業ツリーの写しも同じとみなす', (t) => {
	const root = tempRepo('export const A = 1;\n');
	t.after(() => fs.rmSync(root, { recursive: true, force: true }));
	syncSearchFold(root, { write: true });
	const file = path.join(root, COPIES[0]);
	fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replace(/\n/g, '\r\n'));
	assert.deepEqual(syncSearchFold(root, { write: false }), []);
});
