#!/usr/bin/env node
/**
 * Windows の配布ビルド（`pnpm --filter admin-template tauri:build:windows`）の成果物の中身を
 * 検査する（Issue #1345。手順は docs/recipes/desktop-distribution.md）。インストーラもアプリも
 * **起動しない**。見るもの:
 *
 * - `target/release/bundle/nsis/` のインストーラがちょうど 1 つで、名前が tauri.conf.json の
 *   productName・version と合う。
 * - インストーラの中に、本体の exe と昇格ヘルパーの exe がある（7-Zip で一覧・取り出し）。
 * - 取り出した本体の exe に、LAN 向けの Web UI（`embed-ui`）が入っている。
 *
 * Web UI の見分け方: Tauri も `frontendDist`（`apps/admin-template/build`）を exe に埋め込むので、
 * 画面の文字列やファイル名があるだけでは証拠にならない。Tauri は brotli で圧縮して埋め込み
 * （`tauri` crate の既定の feature `compression`）、`embed-ui` の rust-embed
 * （`core/src/assets.rs`、`compression` feature なし）はファイルの**生のバイト列**を埋め込む。
 * そこで `build/` の全ファイルが、そのままのバイト列で exe にあることを確かめる。前提の
 * `compression` が外されたら見分けられないので、そのときも失敗にする。
 *
 * 使い方: `node scripts/verify-desktop-bundle.mjs [--target-dir <dir>] [--seven-zip <7z>]`
 * （環境変数 `CARGO_TARGET_DIR`・`SEVEN_ZIP` でも指定できる。既定は `target` と PATH の `7z`）。
 * ビルドと同じ作業ツリーで走らせる（比べる相手が `build/` なので）。
 *
 * 依存を足さない（Node 標準のみ、conventions §3）。
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { readSidecarBase } from './build-fw-elev.mjs';

const APP = 'apps/admin-template';

/** NSIS のインストーラのファイル名（Tauri の命名。配布ビルドは x64 だけ）。 */
export function installerName(productName, version) {
	return `${productName}_${version}_x64-setup.exe`;
}

/** 本体の exe の名前。`mainBinaryName` が無ければ src-tauri の package 名。 */
export function mainExeName(tauriConf, cargoToml) {
	const name =
		tauriConf.mainBinaryName ?? /^\[package\][^[]*?^name\s*=\s*"([^"]+)"/m.exec(cargoToml)?.[1];
	if (!name) throw new Error('src-tauri/Cargo.toml の [package] name が読めない');
	return `${name}.exe`;
}

/** `tauri` の依存が圧縮（`compression`）を残しているか（Web UI の見分け方の前提）。 */
export function tauriCompresses(cargoToml) {
	const line = /^tauri\s*=.*$/m.exec(cargoToml)?.[0];
	if (!line) return false;
	return !/default-features\s*=\s*false/.test(line) || /"compression"/.test(line);
}

/** `7z l -ba -slt` の出力から、書庫の中のパスを読む。 */
export function parseSevenZipList(output) {
	return [...output.matchAll(/^Path = (.*?)\r?$/gm)].map((m) => m[1]);
}

/** ディレクトリの全ファイル（相対パスは `/` 区切り）。 */
export function listFiles(dir, prefix = '') {
	return fs.readdirSync(path.join(dir, prefix), { withFileTypes: true }).flatMap((entry) => {
		const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
		return entry.isDirectory() ? listFiles(dir, rel) : [rel];
	});
}

/** `build/` のうち、exe に生のバイト列が無いファイル。 */
export function missingUiFiles(exe, buildDir) {
	return listFiles(buildDir).filter(
		(rel) => !exe.includes(fs.readFileSync(path.join(buildDir, rel)))
	);
}

/** 7-Zip の呼び出し。試験では差し替える。 */
export function sevenZip(command) {
	const run = (args) => {
		const res = spawnSync(command, args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
		if (res.error) throw new Error(`7-Zip（${command}）を実行できない: ${res.error.message}`);
		if (res.status !== 0) {
			throw new Error(`7-Zip が失敗した（終了コード ${res.status}）: ${res.stderr.trim()}`);
		}
		return res.stdout;
	};
	return {
		list: (archive) => parseSevenZipList(run(['l', '-ba', '-slt', archive])),
		extract: (archive, names, dest) => void run(['e', '-y', `-o${dest}`, archive, ...names])
	};
}

/**
 * 検査の本体。問題を 1 件 1 行の文の配列で返す（空なら合格）。`ok` は合格した内容の説明。
 */
export function verifyBundle({ root, targetDir, archiver }) {
	const appDir = path.join(root, APP);
	const tauriDir = path.join(appDir, 'src-tauri');
	const read = (file) => fs.readFileSync(path.join(tauriDir, file), 'utf8');
	const conf = JSON.parse(read('tauri.conf.json'));
	const cargoToml = read('Cargo.toml');
	const mainExe = mainExeName(conf, cargoToml);
	const helperExe = `${path.posix.basename(readSidecarBase(read('tauri.fw-elev.conf.json')))}.exe`;

	const problems = [];
	const ok = [];
	const nsisDir = path.join(targetDir, 'release/bundle/nsis');
	const expected = installerName(conf.productName, conf.version);
	const installers = fs.existsSync(nsisDir)
		? fs.readdirSync(nsisDir).filter((name) => name.toLowerCase().endsWith('.exe'))
		: [];
	if (installers.length !== 1 || installers[0] !== expected) {
		problems.push(
			`インストーラが「${expected}」の 1 つではない（${nsisDir}: ${installers.join(', ') || '無し'}）`
		);
		return { problems, ok };
	}
	ok.push(`インストーラ: ${expected}`);

	const installer = path.join(nsisDir, expected);
	const entries = archiver.list(installer);
	for (const [label, name] of [
		['本体の exe', mainExe],
		['昇格ヘルパー', helperExe]
	]) {
		if (entries.includes(name)) ok.push(`${label}: ${name}`);
		else problems.push(`インストーラに${label}「${name}」が入っていない`);
	}
	if (!entries.includes(mainExe)) return { problems, ok };

	if (!tauriCompresses(cargoToml)) {
		problems.push(
			'Web UI を検査できない: src-tauri の tauri が圧縮（compression feature）を外している'
		);
		return { problems, ok };
	}
	const buildDir = path.join(appDir, 'build');
	if (!fs.existsSync(path.join(buildDir, 'index.html'))) {
		problems.push(`Web UI を検査できない: ${path.join(buildDir, 'index.html')} が無い`);
		return { problems, ok };
	}
	const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'banto-bundle-'));
	try {
		archiver.extract(installer, [mainExe], temp);
		const missing = missingUiFiles(fs.readFileSync(path.join(temp, mainExe)), buildDir);
		const total = listFiles(buildDir).length;
		if (missing.length > 0) {
			problems.push(
				`本体の exe に LAN 向けの Web UI（embed-ui）が入っていない（build/ の ${total} ファイル中 ${missing.length} が無い。例: ${missing.slice(0, 3).join(', ')}）`
			);
		} else {
			ok.push(`Web UI（embed-ui）: build/ の ${total} ファイル`);
		}
	} finally {
		fs.rmSync(temp, { recursive: true, force: true });
	}
	return { problems, ok };
}

function main(argv) {
	const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
	const options = {
		'--target-dir': process.env.CARGO_TARGET_DIR || path.join(root, 'target'),
		'--seven-zip': process.env.SEVEN_ZIP || '7z'
	};
	for (let i = 0; i < argv.length; i += 2) {
		if (!(argv[i] in options) || argv[i + 1] === undefined) {
			throw new Error(`引数が読めない: ${argv[i]}`);
		}
		options[argv[i]] = argv[i + 1];
	}
	const { problems, ok } = verifyBundle({
		root,
		targetDir: path.resolve(options['--target-dir']),
		archiver: sevenZip(options['--seven-zip'])
	});
	for (const line of ok) console.log(`ok: ${line}`);
	for (const line of problems) console.error(`verify-desktop-bundle: ${line}`);
	if (problems.length > 0) process.exitCode = 1;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	try {
		main(process.argv.slice(2));
	} catch (error) {
		console.error(`verify-desktop-bundle: ${error.message}`);
		process.exitCode = 1;
	}
}
