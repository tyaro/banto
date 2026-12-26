import { test } from 'node:test';
import assert from 'node:assert/strict';
import { checkMetadata, findDocMismatches } from './check-rust-version.mjs';

const pkg = (name, rust_version) => ({ id: name, name, version: '1.0.0', rust_version });
const run = (member, ...deps) =>
	checkMetadata({ packages: [member, ...deps], workspace_members: [member.id] });

test('依存が求める版が宣言以下なら合格', () => {
	assert.deepEqual(
		run(pkg('app', '1.95'), pkg('a', '1.95.0'), pkg('b', '1.70'), pkg('c', null)),
		[]
	);
});

test('宣言より新しい版を求める依存は、crate と版を出して落とす', () => {
	const errors = run(pkg('app', '1.95'), pkg('a', '1.96'), pkg('b', '1.100'), pkg('c', '1.95.1'));
	assert.equal(errors.length, 3);
	assert.match(errors[0], /^b 1\.0\.0 は Rust 1\.100 を求める（宣言は 1\.95）$/);
});

test('宣言の無いワークスペースの crate は落とす', () => {
	assert.match(run(pkg('app', null), pkg('a', '1.96'))[0], /app: rust-version の宣言が無い/);
});

test('ワークスペースの crate の宣言が食い違えば落とす', () => {
	const errors = checkMetadata({
		packages: [pkg('app', '1.95'), pkg('core', '1.96')],
		workspace_members: ['app', 'core']
	});
	assert.deepEqual(errors, ['ワークスペースの crate の rust-version が揃っていない（1.95、1.96）']);
});

test('文書の版の記述は、宣言と違うものだけを返す', () => {
	const text =
		'Rust 1.95 以上 / Rust 1.95 or later / | Rust       | 1.94 以上 | / **Rust** 1.96 or newer';
	assert.deepEqual(findDocMismatches(text, '1.95'), ['1.94', '1.96']);
	assert.deepEqual(findDocMismatches('Rust を入れる。edition 2021', '1.95'), []);
});
