#!/usr/bin/env node
/**
 * changelog.d/ の断片を CHANGELOG.md の `[Unreleased]` の末尾へまとめる（#1378）。
 * PR ごとに CHANGELOG.md の同じ場所を書き換えて衝突するのを避けるため、PR は断片を
 * 1 ファイル足し、リリースの準備 PR でまとめる。書き方は changelog.d/README.md。
 * 依存を足さない（Node 標準のみ、conventions §3）。
 *
 * 並び順: 番号の昇順（同じ番号は名前なし → 名前順）、番号の無いものは後ろに名前順。
 * 書式の誤りが 1 つでもあれば、何も書き換えずに exit 1。
 * 途中で止まったとき（CHANGELOG.md を置き換えた後、断片を消し終える前）は、もう一度走らせる:
 * 同じ文が `[Unreleased]` に既にある断片は、足さずに消すだけにする。
 *
 * 実行:
 *   node scripts/changelog-collect.mjs            まとめて断片を消す（README.md は残す）
 *   node scripts/changelog-collect.mjs --check    書式の検査だけ
 *   node scripts/changelog-collect.mjs --check --require-empty
 *                                                 断片が残っていれば exit 1（タグの直前と CI のタグの経路）
 *   node scripts/changelog-collect.mjs --dry-run  足す断片を並び順で表示するだけ
 */
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

export const FRAGMENT_DIR = 'changelog.d';
const CHANGELOG = 'CHANGELOG.md';
/** `<番号>.md`・`<番号>-<名前>.md`。 */
const NUMBERED = /^([1-9]\d*)(?:-([a-z][a-z0-9-]*))?\.md$/;
/** 番号の無いもの（依存の更新など）。 */
const NAMED = /^[a-z][a-z0-9-]*\.md$/;

const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

/** 並び順の比較。 */
export function compareNames(a, b) {
	const x = NUMBERED.exec(a);
	const y = NUMBERED.exec(b);
	if (x && y) return Number(x[1]) - Number(y[1]) || compare(x[2] ?? '', y[2] ?? '');
	if (x) return -1;
	if (y) return 1;
	return compare(a, b);
}

/** UTF-8 として読む。読めなければ null。BOM は残す（書き戻しでバイトを変えない）。 */
function readUtf8(file) {
	try {
		return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(fs.readFileSync(file));
	} catch (e) {
		if (e instanceof TypeError) return null;
		throw e;
	}
}

/** 断片 1 つの書式の誤り（無ければ空の配列）。 */
export function validateFragment(text) {
	if (text.startsWith('\uFEFF')) return ['BOM が付いています（BOM なしの UTF-8 にする）'];
	if (text.includes('\r')) return ['改行が CRLF（または CR）です（LF にする）'];
	const lines = text.replace(/\n+$/, '').split('\n');
	if (lines.every((l) => l.trim() === '')) return ['空です'];
	const errors = [];
	if (!/^- \S/.test(lines[0])) errors.push('1 行目が `- ` で始まる項目ではありません');
	lines.forEach((line, i) => {
		const at = `${i + 1} 行目`;
		if (/^\s*#{1,6}(\s|$)/.test(line)) errors.push(`${at}: 見出しは書けません`);
		else if (line.trim() === '') errors.push(`${at}: 空行は書けません（まとめた一覧の形が崩れる）`);
		else if (i > 0 && !/^(- |\s)/.test(line))
			errors.push(`${at}: 行は \`- \` か字下げで始めてください`);
	});
	return errors;
}

/** changelog.d の断片を読み、並び順で返す。errors は `ファイル: 理由`。 */
export function readFragments(root = ROOT) {
	const dir = path.join(root, FRAGMENT_DIR);
	const fragments = [];
	const errors = [];
	if (!fs.existsSync(dir)) return { fragments, errors };
	const entries = fs
		.readdirSync(dir, { withFileTypes: true })
		.filter((e) => !e.name.startsWith('.') && e.name !== 'README.md')
		.sort((a, b) => compareNames(a.name, b.name));
	for (const entry of entries) {
		const rel = `${FRAGMENT_DIR}/${entry.name}`;
		if (!entry.isFile() || !(NUMBERED.test(entry.name) || NAMED.test(entry.name))) {
			errors.push(
				`${rel}: 名前が規則に合いません（<番号>.md・<番号>-<名前>.md・<名前>.md。名前は英小文字で始める）`
			);
			continue;
		}
		const text = readUtf8(path.join(dir, entry.name));
		const found = text === null ? ['UTF-8 として読めません'] : validateFragment(text);
		if (found.length > 0) errors.push(...found.map((m) => `${rel}: ${m}`));
		else fragments.push({ path: rel, body: text.replace(/\n+$/, '') });
	}
	return { fragments, errors };
}

/** `[Unreleased]` の節の範囲（見出しの位置と、中身の終わり）。無ければ null。 */
function unreleasedRange(changelog) {
	const head = /^## \[Unreleased\][ \t]*$/m.exec(changelog);
	if (!head) return null;
	const start = head.index + head[0].length;
	// 節の終わり: 次の版の見出しか、末尾のリンク定義。
	const next = /^(## |\[[^\]\n]+\]: )/m.exec(changelog.slice(start));
	const end = next ? start + next.index : changelog.length;
	return { index: head.index, end: head.index + changelog.slice(head.index, end).trimEnd().length };
}

/**
 * body がそのまま（行の単位で）`[Unreleased]` にあるか。ほかの版の節は見ない（前の版と
 * 同じ文の断片を落とさない）。続きの字下げの行があれば、別の項目とみなす。
 */
export function isCollected(changelog, body) {
	const range = unreleasedRange(changelog);
	if (!range) return false;
	const section = `${changelog.slice(range.index, range.end)}\n`;
	const block = `\n${body}\n`;
	for (let at = section.indexOf(block); at !== -1; at = section.indexOf(block, at + 1)) {
		if (!/^[ \t]+\S/.test(section.slice(at + block.length))) return true;
	}
	return false;
}

/**
 * `[Unreleased]` の節の末尾に bodies を足した全文を返す。ほかの部分は変えない。
 * 節が無ければ null。
 */
export function insertIntoUnreleased(changelog, bodies) {
	const range = unreleasedRange(changelog);
	if (!range) return null;
	if (bodies.length === 0) return changelog;
	const contentEnd = range.end;
	const before = changelog.slice(0, contentEnd);
	let after = changelog.slice(contentEnd);
	// 直前が見出し（節が空・小見出しだけ）なら空行を挟む。
	const afterHeading = /(^|\n)#[^\n]*$/.test(before);
	if (after.startsWith('\n')) after = after.slice(1);
	if (after !== '' && !after.startsWith('\n')) after = `\n${after}`;
	return `${before}\n${afterHeading ? '\n' : ''}${bodies.join('\n')}\n${after}`;
}

/**
 * まとめる内容を作る（何も書かない）。
 * `{ errors, fragments, collected, changelog }`。collected は `[Unreleased]` に既にある断片
 * （足さずに消すだけ）。断片が 0 個か errors があれば changelog は null。
 */
export function planCollect(root = ROOT) {
	const { fragments, errors } = readFragments(root);
	let changelog = null;
	let collected = [];
	if (errors.length === 0 && fragments.length > 0) {
		const file = path.join(root, CHANGELOG);
		const text = fs.existsSync(file) ? readUtf8(file) : null;
		if (text === null) errors.push(`${CHANGELOG}: 読めません（無いか UTF-8 ではない）`);
		else if (text.includes('\r'))
			errors.push(`${CHANGELOG}: 改行が CRLF（または CR）です（LF にする）`);
		else {
			collected = fragments.filter((f) => isCollected(text, f.body));
			changelog = insertIntoUnreleased(
				text,
				fragments.filter((f) => !collected.includes(f)).map((f) => f.body)
			);
			if (changelog === null) errors.push(`${CHANGELOG}: \`## [Unreleased]\` の節がありません`);
		}
	}
	return { errors, fragments, collected, changelog };
}

function main(argv) {
	const unknown = argv.filter((a) => !['--check', '--dry-run', '--require-empty'].includes(a));
	if (unknown.length > 0) {
		console.error(`[changelog-collect] 知らない引数: ${unknown.join(' ')}`);
		return 1;
	}
	if (argv.includes('--require-empty') && !argv.includes('--check')) {
		console.error('[changelog-collect] --require-empty は --check と一緒に使います');
		return 1;
	}
	const { errors, fragments, collected, changelog } = planCollect();
	if (errors.length > 0) {
		for (const e of errors) console.error(e);
		console.error(`[changelog-collect] ${errors.length} 件の誤り。何も書き換えていません。`);
		return 1;
	}
	if (argv.includes('--require-empty') && fragments.length > 0) {
		for (const f of fragments) console.error(`${f.path}: CHANGELOG.md にまとめていない断片です`);
		console.error(
			`[changelog-collect] 断片が ${fragments.length} 件残っています。タグを打つ前に、まとめ直して版の判定もやり直してください（docs/maintainers.md §3）。`
		);
		return 1;
	}
	if (argv.includes('--check')) {
		console.log(`[changelog-collect] OK: 断片 ${fragments.length} 件。`);
		return 0;
	}
	if (fragments.length === 0) {
		console.log('[changelog-collect] 断片はありません。何もしません。');
		return 0;
	}
	if (argv.includes('--dry-run')) {
		for (const f of fragments) {
			const note = collected.includes(f) ? '（[Unreleased] に既にある。足さずに消す）' : '';
			console.log(`# ${f.path}${note}\n${f.body}`);
		}
		console.log(`[changelog-collect] --dry-run: ${fragments.length} 件（変更しません）。`);
		return 0;
	}
	// 途中で止まっても CHANGELOG.md が半端にならないよう、別名に書いてから置き換える。
	const file = path.join(ROOT, CHANGELOG);
	const tmp = `${file}.tmp`;
	fs.writeFileSync(tmp, changelog);
	fs.renameSync(tmp, file);
	for (const f of fragments) fs.rmSync(path.join(ROOT, f.path));
	for (const f of collected) {
		console.log(
			`[changelog-collect] ${f.path} は [Unreleased] に既にあるので、消すだけにしました。`
		);
	}
	console.log(
		`[changelog-collect] ${fragments.length - collected.length} 件を ${CHANGELOG} の [Unreleased] へまとめました。`
	);
	return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url))
	process.exitCode = main(process.argv.slice(2));
