/**
 * rename.mjs の一部: banto 本体の保守者向けの AGENTS.md・AGENTS.en.md・CLAUDE.md を、
 * 派生アプリ向けのひな形（docs/templates/）に差し替える（Issue #1339）。
 *
 * 3 ファイルは別々に判定し、手つかずの本体の文書だけを差し替える。「手つかず」は次の両方:
 *   1. 中身が本体の物（`signature` の行がある）
 *   2. git で追跡しているファイルなら、HEAD から変更が無く、そのファイルを変えたコミットが
 *      1 つだけ（履歴を切り離したコピーの最初のコミットのまま。書き換えてコミットした物を
 *      上書きしないため）
 * 本体の文書はよく変わるので、内容のハッシュは持たない。
 *
 * 割り切り: git が無い・追跡していない・コミットが無いときは 1 だけで判定する（見出しを
 * 残した書き換えは見分けられない）。最初のコミットより前の書き換えも見分けられないが、
 * こちらは git から戻せる。banto の履歴ごと clone したコピーは 2 を満たさないので残る
 * （docs/recipes/rename.md の手順は履歴を切り離す）。
 */
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

export const APP_DOCS = [
	{
		target: 'AGENTS.md',
		template: 'docs/templates/AGENTS.app.md',
		signature: /^# AGENTS\.md — Banto で作業する AI エージェント向けの道案内$/m
	},
	{
		target: 'AGENTS.en.md',
		template: 'docs/templates/AGENTS.app.en.md',
		signature: /^# AGENTS\.en\.md — Guide for AI agents working on Banto$/m
	},
	{
		// 見出し（# CLAUDE.md）はどのアプリでも同じなので、本体の本文の行で見分ける。
		target: 'CLAUDE.md',
		template: 'docs/templates/CLAUDE.app.md',
		signature: /^- ドキュメントは2トラック — \*\*保守者向け = `docs\/`\*\*/m
	}
];

/** ひな形（docs/templates/ からの相対リンク）を、ルートに置く形にする。 */
export function renderAppDoc(template, values) {
	return template
		.replaceAll('](../../', '](')
		.replaceAll('](AGENTS.app.en.md)', '](AGENTS.en.md)')
		.replaceAll('](AGENTS.app.md)', '](AGENTS.md)')
		.replace(/\{\{APP_(TITLE|PACKAGE|DESCRIPTION)\}\}/g, (_m, key) => values[key]);
}

/** git で追跡しているファイルが書き換えられていれば、その理由。分からなければ null。 */
function gitModification(repoRoot, rel) {
	const git = (...args) => spawnSync('git', args, { cwd: repoRoot, encoding: 'utf8' });
	if (git('ls-files', '--error-unmatch', '--', rel).status !== 0) return null;
	const diff = git('diff', '--quiet', 'HEAD', '--', rel).status;
	if (diff === 1) return 'コミットしていない変更があります';
	if (diff !== 0) return null;
	const log = git('log', '--format=%H', '--', rel);
	if (log.status !== 0) return null;
	return log.stdout.trim().split('\n').length > 1 ? '最初のコミットより後に変更されています' : null;
}

/**
 * 差し替えて、表示する行を返す。全部を差し替えたら（済んでいたら）ひな形を消し、
 * 1 つでも残したら、手で使えるようにひな形も残す。ひな形が無ければ何もしない。
 */
export function replaceAppDocs({ repoRoot, values, dryRun }) {
	const abs = (rel) => path.join(repoRoot, rel);
	const read = (rel) => fs.readFileSync(abs(rel), 'utf8').replaceAll('\r\n', '\n');
	const docs = APP_DOCS.filter((d) => fs.existsSync(abs(d.template)));
	const messages = [];
	const writes = [];
	let kept = 0;
	for (const doc of docs) {
		const next = renderAppDoc(read(doc.template), values);
		const current = fs.existsSync(abs(doc.target)) ? read(doc.target) : null;
		if (current === next) continue;
		let reason;
		if (current === null) reason = 'ファイルがありません';
		else if (!doc.signature.test(current)) reason = 'banto の文書から書き換えられています';
		else reason = gitModification(repoRoot, doc.target);
		if (reason) {
			kept++;
			messages.push(`  残しました: ${doc.target}（${reason}。ひな形は ${doc.template}）`);
		} else {
			writes.push([doc.target, next]);
			messages.push(`  ${doc.target} ← ${doc.template}`);
		}
	}
	if (docs.length && !kept) {
		messages.push(`  使い終わったひな形を削除: ${docs.map((d) => d.template).join(', ')}`);
	}
	if (!dryRun) {
		for (const [target, content] of writes) fs.writeFileSync(abs(target), content);
		if (!kept) {
			for (const doc of docs) fs.rmSync(abs(doc.template));
			const dir = abs('docs/templates');
			if (fs.existsSync(dir) && fs.readdirSync(dir).length === 0) fs.rmdirSync(dir);
		}
	}
	return messages;
}
