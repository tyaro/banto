/**
 * `scripts/verify-desktop-bundle.mjs` のテスト（Issue #1345）。
 * 実行: `node --test scripts/verify-desktop-bundle.test.mjs`（ビルドも 7-Zip も要らない。
 * 書庫の一覧と取り出しは差し替える）。
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
	installerName,
	mainExeName,
	parseSevenZipList,
	tauriCompresses,
	verifyBundle
} from './verify-desktop-bundle.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const INSTALLER = 'テスト アプリ_1.2.3_x64-setup.exe';
const HTML = '<!doctype html><title>app</title>';
const SCRIPT = 'export const screen = "items";';
const CARGO = '[package]\nname = "my-app"\n\n[dependencies]\ntauri = { version = "2" }\n';

/** 一時ディレクトリに、検査が読むファイルと偽のインストーラを置く。 */
function fixture(t, { installers = [INSTALLER], cargo = CARGO } = {}) {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'banto-bundle-test-'));
	t.after(() => fs.rmSync(root, { recursive: true, force: true }));
	const write = (rel, content) => {
		const file = path.join(root, rel);
		fs.mkdirSync(path.dirname(file), { recursive: true });
		fs.writeFileSync(file, content);
	};
	const tauri = 'apps/admin-template/src-tauri';
	write(
		`${tauri}/tauri.conf.json`,
		JSON.stringify({ productName: 'テスト アプリ', version: '1.2.3' })
	);
	write(`${tauri}/tauri.fw-elev.conf.json`, '{"bundle":{"externalBin":["binaries/my-helper"]}}');
	write(`${tauri}/Cargo.toml`, cargo);
	write('apps/admin-template/build/index.html', HTML);
	write('apps/admin-template/build/_app/immutable/app.js', SCRIPT);
	for (const name of installers) write(`target/release/bundle/nsis/${name}`, 'x');
	return root;
}

function verify(root, { entries = ['my-app.exe', 'my-helper.exe'], exe = HTML + SCRIPT } = {}) {
	const archiver = {
		list: () => entries,
		extract: (_archive, names, dest) => fs.writeFileSync(path.join(dest, names[0]), `MZ${exe}MZ`)
	};
	return verifyBundle({ root, targetDir: path.join(root, 'target'), archiver }).problems;
}

test('そろっていれば問題なし', (t) => {
	assert.deepEqual(verify(fixture(t)), []);
});

test('インストーラが無い・名前が違う・2 つあるときは落ちる', (t) => {
	for (const installers of [[], ['old_1.0.0_x64-setup.exe'], [INSTALLER, 'old.exe']]) {
		const problems = verify(fixture(t, { installers }));
		assert.equal(problems.length, 1);
		assert.match(
			problems[0],
			/インストーラが「テスト アプリ_1\.2\.3_x64-setup\.exe」の 1 つではない/
		);
	}
});

test('昇格ヘルパー・本体が無いときは、欠けている名前を言う', (t) => {
	const root = fixture(t);
	assert.deepEqual(verify(root, { entries: ['my-app.exe'] }), [
		'インストーラに昇格ヘルパー「my-helper.exe」が入っていない'
	]);
	assert.deepEqual(verify(root, { entries: ['my-helper.exe'] }), [
		'インストーラに本体の exe「my-app.exe」が入っていない'
	]);
});

test('exe に build/ の生のバイト列が無ければ落ちる（圧縮して埋めた Tauri の分は数えない）', (t) => {
	const problems = verify(fixture(t), { exe: '/index.html/_app/immutable/app.js' });
	assert.equal(problems.length, 1);
	assert.match(problems[0], /embed-ui.*2 ファイル中 2 が無い/);
});

test('tauri が圧縮を外していたら、合格にしない', (t) => {
	const cargo = CARGO.replace('version = "2"', 'version = "2", default-features = false');
	assert.match(verify(fixture(t, { cargo }))[0], /compression/);
});

test('7-Zip の一覧を読む', () => {
	assert.deepEqual(
		parseSevenZipList('Path = my-app.exe\r\nSize = 1\r\n\r\nPath = $PLUGINSDIR\\a.dll\r\n'),
		['my-app.exe', '$PLUGINSDIR\\a.dll']
	);
});

test('リポジトリの設定から、名前と前提が読める（rename の後も同じ読み方）', () => {
	const dir = path.join(repoRoot, 'apps/admin-template/src-tauri');
	const conf = JSON.parse(fs.readFileSync(path.join(dir, 'tauri.conf.json'), 'utf8'));
	const cargo = fs.readFileSync(path.join(dir, 'Cargo.toml'), 'utf8');
	assert.match(mainExeName(conf, cargo), /^[\w-]+\.exe$/);
	assert.ok(installerName(conf.productName, conf.version).endsWith('_x64-setup.exe'));
	assert.equal(tauriCompresses(cargo), true);
});
