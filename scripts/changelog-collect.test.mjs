/**
 * `changelog-collect.mjs`（#1378）: 並び順・差し込みの位置・書式の誤りで何も書かないこと。
 * 一時ディレクトリにスクリプトのコピーを置き、CLI として走らせる。
 */
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./changelog-collect.mjs', import.meta.url));
const REAL_CHANGELOG = fileURLToPath(new URL('../CHANGELOG.md', import.meta.url));

const CHANGELOG = '# Changelog\n\n## [Unreleased]\n\n- old\n\n## [1.0.0] - 2026-01-01\n\n- first\n';

function tempRepo(t, fragments, changelog = CHANGELOG) {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'changelog-collect-'));
	t.after(() => fs.rmSync(root, { recursive: true, force: true }));
	fs.mkdirSync(path.join(root, 'scripts'));
	fs.mkdirSync(path.join(root, 'changelog.d'));
	fs.copyFileSync(SCRIPT, path.join(root, 'scripts/changelog-collect.mjs'));
	fs.writeFileSync(path.join(root, 'CHANGELOG.md'), changelog);
	fs.writeFileSync(path.join(root, 'changelog.d/README.md'), '# 書き方\n');
	for (const [name, text] of Object.entries(fragments)) {
		fs.writeFileSync(path.join(root, 'changelog.d', name), text);
	}
	return root;
}

function run(root, ...args) {
	return spawnSync(process.execPath, [path.join(root, 'scripts/changelog-collect.mjs'), ...args], {
		encoding: 'utf8'
	});
}

const changelogOf = (root) => fs.readFileSync(path.join(root, 'CHANGELOG.md'), 'utf8');
const filesOf = (root) => fs.readdirSync(path.join(root, 'changelog.d')).sort();

test('番号の昇順・番号なしは後ろに名前順で末尾に足し、断片だけを消す', (t) => {
	const root = tempRepo(t, {
		'zeta.md': '- zeta\n',
		'100.md': '- 100\n',
		'9-b.md': '- 9b\n',
		'9.md': '- 9\n  - **消費側への注意**: 注意\n',
		'9-a.md': '- 9a\n\n',
		'deps.md': '- deps'
	});
	const res = run(root);
	assert.equal(res.status, 0, res.stderr);
	assert.equal(
		changelogOf(root),
		CHANGELOG.replace(
			'- old\n',
			'- old\n- 9\n  - **消費側への注意**: 注意\n- 9a\n- 9b\n- 100\n- deps\n- zeta\n'
		)
	);
	assert.deepEqual(filesOf(root), ['README.md']);

	// 再実行しても変わらない。
	const after = changelogOf(root);
	assert.equal(run(root).status, 0);
	assert.equal(changelogOf(root), after);
});

test('[Unreleased] が空でも空行で区切る（次の版がある・無い）', (t) => {
	const empty = '## [Unreleased]\n\n## [1.0.0]\n';
	const root = tempRepo(t, { '1.md': '- a\n' }, empty);
	assert.equal(run(root).status, 0);
	assert.equal(changelogOf(root), '## [Unreleased]\n\n- a\n\n## [1.0.0]\n');

	const last = tempRepo(t, { '1.md': '- a\n' }, '## [Unreleased]\n');
	assert.equal(run(last).status, 0);
	assert.equal(changelogOf(last), '## [Unreleased]\n\n- a\n');
});

test('--check と --dry-run は何も書き換えない', (t) => {
	const root = tempRepo(t, { '1.md': '- a\n' });
	for (const flag of ['--check', '--dry-run']) {
		const res = run(root, flag);
		assert.equal(res.status, 0, res.stderr);
		assert.equal(changelogOf(root), CHANGELOG);
		assert.deepEqual(filesOf(root), ['1.md', 'README.md']);
	}
	assert.match(run(root, '--dry-run').stdout, /# changelog\.d\/1\.md\n- a/);
	assert.equal(run(root, '--dryrun').status, 1);
	assert.equal(changelogOf(root), CHANGELOG);
});

test('書式の誤りはファイル名と理由を出し、正しい断片があっても何も書かない', (t) => {
	const bad = {
		'2.md': 'a\n',
		'3.md': '## 見出し\n- a\n',
		'4.md': '\n',
		'5.md': '- a\r\n',
		'6.md': '- a\n\n- b\n',
		'7.md': '- a\n続き\n',
		'8_x.md': '- a\n',
		'README-2.md': '- a\n',
		'10.txt': '- a\n'
	};
	const root = tempRepo(t, { '1.md': '- ok\n', ...bad });
	for (const args of [[], ['--check'], ['--dry-run']]) {
		const res = run(root, ...args);
		assert.equal(res.status, 1);
		for (const name of Object.keys(bad)) assert.ok(res.stderr.includes(`changelog.d/${name}: `));
		assert.ok(!res.stderr.includes('changelog.d/1.md'));
		assert.equal(changelogOf(root), CHANGELOG);
		assert.equal(filesOf(root).length, Object.keys(bad).length + 2);
	}
});

test('[Unreleased] が無い・CHANGELOG が CRLF なら止まり、断片を残す', (t) => {
	for (const changelog of ['## [1.0.0]\n\n- first\n', CHANGELOG.replaceAll('\n', '\r\n')]) {
		const root = tempRepo(t, { '1.md': '- a\n' }, changelog);
		const res = run(root);
		assert.equal(res.status, 1);
		assert.match(res.stderr, /^CHANGELOG\.md: /);
		assert.equal(changelogOf(root), changelog);
		assert.deepEqual(filesOf(root), ['1.md', 'README.md']);
	}
});

test('断片が 0 個なら何もせず成功する', (t) => {
	const root = tempRepo(t, {}, 'no section\n');
	assert.equal(run(root).status, 0);
	assert.equal(run(root, '--check').status, 0);
	assert.equal(changelogOf(root), 'no section\n');
});

test('[Unreleased] に同じ文がある断片は、足しも消しもせずに止まる', (t) => {
	const files = { '1.md': '- a\n  - 詳しく\n', '2.md': '- b\n' };
	const collected = CHANGELOG.replace('- old\n', '- old\n- a\n  - 詳しく\n- b\n');
	const cases = [
		// 中断の残り: CHANGELOG.md を置き換えた直後と、1 件だけ消した後。
		[files, collected, ['1.md', '2.md']],
		[{ '2.md': files['2.md'] }, collected, ['2.md']],
		// 別の PR の、たまたま同じ文の新しい断片。ほかの正しい断片も足さない。
		[{ '2000.md': '- old\n', '3.md': '- c\n' }, CHANGELOG, ['2000.md']]
	];
	for (const [fragments, changelog, reported] of cases) {
		const root = tempRepo(t, fragments, changelog);
		for (const args of [[], ['--check'], ['--dry-run']]) {
			const res = run(root, ...args);
			assert.equal(res.status, 1);
			for (const name of Object.keys(fragments)) {
				assert.equal(res.stderr.includes(`changelog.d/${name}: 同じ文が`), reported.includes(name));
			}
			assert.equal(changelogOf(root), changelog);
			assert.deepEqual(filesOf(root), [...Object.keys(fragments), 'README.md'].sort());
		}
	}
});

test('同じ文の断片どうしは、どちらも足す', (t) => {
	const root = tempRepo(t, { '1.md': '- a\n', '2.md': '- a\n' });
	assert.equal(run(root).status, 0);
	assert.equal(changelogOf(root), CHANGELOG.replace('- old\n', '- old\n- a\n- a\n'));
});

test('前の版と同じ文・一部だけ同じ項目は、同じ文とみなさない', (t) => {
	const root = tempRepo(t, { '1.md': '- first\n', '2.md': '- old\n  - 続き\n', '3.md': '- ol\n' });
	assert.equal(run(root).status, 0);
	assert.equal(
		changelogOf(root),
		CHANGELOG.replace('- old\n', '- old\n- first\n- old\n  - 続き\n- ol\n')
	);
	const longer = CHANGELOG.replace('- old\n', '- old\n  - 続き\n');
	const short = tempRepo(t, { '1.md': '- old\n' }, longer);
	assert.equal(run(short).status, 0);
	assert.equal(changelogOf(short), longer.replace('  - 続き\n', '  - 続き\n- old\n'));
});

test('--check --require-empty は断片が残っていれば止まり、何も書き換えない', (t) => {
	const root = tempRepo(t, { '1.md': '- a\n' });
	const res = run(root, '--check', '--require-empty');
	assert.equal(res.status, 1);
	assert.match(res.stderr, /^changelog\.d\/1\.md: /);
	assert.equal(changelogOf(root), CHANGELOG);
	assert.deepEqual(filesOf(root), ['1.md', 'README.md']);
	assert.equal(run(root, '--require-empty').status, 1);
	assert.deepEqual(filesOf(root), ['1.md', 'README.md']);
	assert.equal(run(root).status, 0);
	assert.equal(run(root, '--check', '--require-empty').status, 0);
});

test('今の CHANGELOG.md の実物でも、[Unreleased] の末尾に足すだけで他は変えない', (t) => {
	const real = fs.readFileSync(REAL_CHANGELOG, 'utf8');
	const root = tempRepo(t, { '1.md': '- added-by-test\n' }, real);
	const res = run(root);
	assert.equal(res.status, 0, res.stderr);
	const out = changelogOf(root);
	const at = out.indexOf('- added-by-test\n');
	assert.ok(at > out.indexOf('\n## [Unreleased]\n'));
	assert.match(out.slice(at), /^- added-by-test\n\n## \[\d/);
	// 足した行（と、節が空のときの空行）を除くと元と同じ。
	const removed = out.replace(
		real.includes('## [Unreleased]\n\n## [') ? '\n- added-by-test\n' : '- added-by-test\n',
		''
	);
	assert.equal(removed, real);
});
