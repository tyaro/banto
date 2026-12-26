#!/usr/bin/env node
/**
 * Rust の最低版（`rust-version`）の検査（#1341）。依存は足さない（Node 標準のみ）。
 *
 * ワークスペースの crate が宣言する `rust-version` より新しい版を、依存 crate が
 * `cargo metadata` で求めていたら落とす（依存の更新で宣言が古くなるのを見つける）。
 * 見るのは依存の**宣言**だけで、自分のコードがその版で通るかまでは見ない。
 *
 * README などの記述と宣言の突き合わせは `check:versions` が `findDocMismatches` で行う。
 */
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const parts = (v) => `${v}.0.0`.split('.', 3).map(Number);
const compare = (a, b) => {
	const [x, y] = [parts(a), parts(b)];
	return x[0] - y[0] || x[1] - y[1] || x[2] - y[2];
};

/** `cargo metadata` の出力を調べ、失敗の文の配列を返す（空なら合格）。 */
export function checkMetadata({ packages, workspace_members: memberIds }) {
	const isMember = new Set(memberIds);
	const members = packages.filter((p) => isMember.has(p.id));
	const errors = members
		.filter((p) => !p.rust_version)
		.map((p) => `${p.name}: rust-version の宣言が無い（rust-version.workspace = true を書く）`);
	const versions = [...new Set(members.flatMap((p) => p.rust_version ?? []))].sort(compare);
	const declared = versions[0];
	if (!declared) return errors;
	if (versions.length > 1) {
		errors.push(`ワークスペースの crate の rust-version が揃っていない（${versions.join('、')}）`);
	}
	const newer = packages
		.filter((p) => !isMember.has(p.id) && p.rust_version)
		.filter((p) => compare(p.rust_version, declared) > 0)
		.sort((a, b) => compare(b.rust_version, a.rust_version));
	for (const p of newer) {
		errors.push(`${p.name} ${p.version} は Rust ${p.rust_version} を求める（宣言は ${declared}）`);
	}
	return errors;
}

/** 文書の「Rust X.Y 以上 / or later」のうち、宣言と違うものを返す。 */
export function findDocMismatches(text, declared) {
	const pattern = /Rust\**[\s|]*(\d+\.\d+(?:\.\d+)?)\s*(?:以上|or (?:later|newer))/g;
	return [...text.matchAll(pattern)].map((m) => m[1]).filter((v) => compare(v, declared) !== 0);
}

if (path.resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
	// --all-features: 既定で off の feature が引く依存も対象にする。
	const json = execFileSync('cargo', ['metadata', '--format-version', '1', '--all-features'], {
		cwd: path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..'),
		encoding: 'utf8',
		maxBuffer: 256 * 1024 * 1024
	});
	const errors = checkMetadata(JSON.parse(json));
	for (const e of errors) console.error(`  ✗ ${e}`);
	if (errors.length > 0) {
		console.error('\n対処は docs/maintainers.md「Rust の最低版」。');
		process.exit(1);
	}
	console.log('✔ rust-version: 依存が求める版は、宣言した版以下');
}
