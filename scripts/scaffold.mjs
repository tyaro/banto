#!/usr/bin/env node
/**
 * プリセット・スキャフォールド（improvement-plan-2026-07.md P4-9 /
 * docs/design/scaffold-presets-plan.md）。
 *
 * Banto をコピーした直後に、選んだプリセットで**不要なオプション資産を削除**
 * する。テンプレート本体は「全部入り（full）」で出荷され、スキャフォールドは
 * 「引く」だけ（＝資産を足すことは一切しない。plan §7.1 の ship-full/remove-only
 * 決定）。コア（auth/RBAC/audit/settings/backup/CSV/shell）には一切触れない。
 *
 * プリセット（✓＝残す / ✗＝削除。plan §3）:
 *   - minimal  … コアのみ（charts/dock/glass/controlRoom/commandPalette/attachments/report/tree/configDrafts/touchKeys/pdfViewer/lineItems/comments を全削除）
 *   - standard … ダッシュボード体験を残す（attachments/report/tree/touchKeys/pdfViewer/lineItems/comments を削除。configDrafts は残す）
 *   - full     … 何も削除しない（検証のみ）
 *   - display  … 表示専用アプリ（カンバン/常設ダッシュボード/展示デモ）。
 *                minimal が外すもの全部 + items デモリソース一式 + users /
 *                audit-log **画面** + /dashboard を外し、`/monitor` を足して
 *                既定値を反転する（docs/design/display-preset-plan.md §3.2、Issue #190）。
 *   ※ scan-wedge は現状レシピのみ・未配線なので scaffold は一切触れない（plan §3）。
 *     image-assets（ADR-0020 §6）も同じく未配線（アプリが依存しない）なので触れない。
 *     pdf-viewer-svelte（ADR-0041）は `/ui-demo` のカードとして配線したので、remover（pdfViewer）を持つ。
 *     packages/comments（#1365）は `items` の詳細の下のパネルとして配線したので、remover（comments）が画面側も外す。
 *
 * 各資産の削除は docs/recipes/remove-optional-assets.md（旧 README「3. オプション
 * 資産の削除」）の手動手順を 1 対 1 で自動化した
 * 単一の remover 関数に閉じる。プリセットは「どの remover を呼ぶか」の集合。
 * 編集エンジン（現在値を読んで置換・再実行安全・`--dry-run`・見つからない
 * パターンは明示的失敗）は rename.mjs と共有する scripts/lib/template-edit.mjs。
 * 依存は足さない（Node 標準のみ、conventions §3 / ADR-0002）。
 *
 * **display だけは「引く」に加えて「足す」工程を持つ**（plan §2 原則 1 の
 * 範囲内: 足すのは①既にテンプレート本体にあるトグルの**既定値の反転**と、
 * ②`scripts/lib/templates/display/` に置いた**雛形ファイルの複製**だけで、
 * scaffold 出力にしか存在しないロジックは作らない）。この工程は
 * `applyDisplayDefaults()` に閉じ、他の remover と同じ編集エンジンを通るので
 * `--dry-run` の計画表示も `--strict` の扱いも removers と同一になる。
 *
 * **全プリセット共通（full を含む）で、banto 本体のリリース検証専用のもの
 * （外部利用 fixture 一式 #271・CHANGELOG の断片の仕組み #1378）を除去する**（`removeBantoReleaseOnly()`）。
 * fixture は `github:tyaro/banto#<sha>` を取りに行く banto 本体の検証で、派生
 * アプリには意味が無い（派生側の SHA は tyaro/banto に無い）うえ、crates/ を
 * 減らすプリセットでは verify:architecture の fixture 検査と食い違う。資産の
 * 選択（`toRemove`）とは独立した工程なので、計画表示では `# bantoReleaseOnly`
 * として常に出る。
 *
 * 使い方:
 *   node scripts/scaffold.mjs --preset minimal|standard|full|display [--dry-run]
 *   node scripts/scaffold.mjs --interactive|-i [--dry-run]
 *
 * `--interactive`（plan §7.3）は人間に対話でプリセット（または個別資産の
 * 残す/削除）を選ばせた上で、`--preset` と**全く同じ削除ロジック**
 * （`toRemove` の Set → ORDER に沿った remover 呼び出し）を実行する。
 * 依存を足さない文化に従い Node 標準の `node:readline/promises` のみを使う
 * （新規依存なし、conventions §3 / ADR-0002）。
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import readline from 'node:readline/promises';
import { createEditor, dropBlock, swap, cut, cutToEnd } from './lib/template-edit.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

/**
 * 窓口が banto 本体の文書（#1340）。残すと、派生アプリの問題の報告が banto へ届いてしまう。
 * - sha256: 本体の文書（改行は LF）のハッシュ。同じなら手つかずなので消し、違えば派生アプリの文書とみなして残す。
 *   文書を変えたらここも直す（scaffold.test.mjs が違いを検出する）。
 * - contact: 書き換えた文書に残っていれば警告する、banto の窓口。
 * - notices: README にある文書への案内。文書と一緒に消す。
 */
const BANTO_CONTACT_DOCS = [
	{
		path: 'SECURITY.md',
		sha256: '5b28a596e7eeb58e791001a24f341c5040d8c6566b3442c1e4bf978309fe0e99',
		contact: 'github.com/tyaro/banto/security/advisories',
		notices: [
			{
				path: 'README.md',
				text: `## セキュリティ\n\n脆弱性は公開の Issue に書かず、[SECURITY.md](SECURITY.md) の手順で非公開で知らせてください。\n\n`
			},
			{
				path: 'README.en.md',
				text: `Report vulnerabilities privately, not in a public issue: see [SECURITY.md](SECURITY.md).\n\n`
			}
		]
	},
	{
		path: 'CONTRIBUTING.md',
		sha256: 'c5cdd4ca3e385e1fd439bfabce8cb81ef79a0fb899c8351d8d555b2e395c8011',
		contact: 'github.com/tyaro/banto/issues',
		notices: [
			{
				path: 'README.md',
				text: `## 参加のしかた\n\n不具合の報告・要望は Issue へ。プルリクエストは、先に Issue で相談してください。詳しくは [CONTRIBUTING.md](CONTRIBUTING.md)。\n\n`
			},
			{
				path: 'README.en.md',
				text: `## Contributing\n\nBug reports and requests are welcome as issues; please discuss a pull request in an issue first. See\n[CONTRIBUTING.md](CONTRIBUTING.md).\n\n`
			}
		]
	}
];

/**
 * banto 本体のリリース検証専用で、全プリセットが除去するもの（#271）。
 * `removeBantoReleaseOnly()` はこの一覧だけを消す。`--list-banto-only` で出すので、
 * scripts/check-doc-links.mjs は派生先で「消えた先を指す相対リンク」を許せる
 * （一覧を手書きで複製しない）。dir は末尾の `/` なし。
 */
const BANTO_RELEASE_ONLY = [
	{
		kind: 'dir',
		path: 'fixtures/external-consumer',
		label: '外部利用 fixture 削除（banto 本体専用）'
	},
	{
		kind: 'file',
		path: '.github/workflows/external-consumer.yml',
		label: 'external-consumer ワークフロー削除（banto 本体専用）'
	},
	{
		kind: 'file',
		path: 'scripts/external-fixture-set-ref.mjs',
		label: 'fixture の ref 書き換えスクリプト削除（banto 本体専用）'
	},
	{
		kind: 'file',
		path: 'scripts/external-fixture-set-ref.test.mjs',
		label: 'fixture の ref 書き換えスクリプトのテスト削除（banto 本体専用）'
	},
	// ライブデモの公開（BASE_PATH が /banto 固定）とテンプレート自体の受け入れ（#1335）。
	{
		kind: 'file',
		path: '.github/workflows/deploy-demo.yml',
		label: 'deploy-demo ワークフロー削除（banto 本体専用）'
	},
	{
		kind: 'file',
		path: '.github/workflows/template-acceptance.yml',
		label: 'template-acceptance ワークフロー削除（banto 本体専用）'
	},
	{
		kind: 'file',
		path: '.github/workflows/codeql.yml',
		label: 'codeql ワークフロー削除（banto 本体専用）'
	},
	// 窓口が banto 本体の文書（#1340、BANTO_CONTACT_DOCS）。
	{
		kind: 'file',
		path: 'SECURITY.md',
		label: 'SECURITY.md 削除（報告先が banto 本体。派生アプリは自分の報告先で書く）'
	},
	{
		kind: 'file',
		path: 'CONTRIBUTING.md',
		label: 'CONTRIBUTING.md 削除（窓口が banto 本体。派生アプリは自分の方針で書く）'
	},
	// CHANGELOG の断片（#1378）。中身は banto 本体の変更の記録で、まとめるのは本体のリリース手順。
	{
		kind: 'dir',
		path: 'changelog.d',
		label: 'CHANGELOG の断片を削除（banto 本体専用）'
	},
	{
		kind: 'file',
		path: 'scripts/changelog-collect.mjs',
		label: 'CHANGELOG の断片をまとめるスクリプト削除（banto 本体専用）'
	},
	{
		kind: 'file',
		path: 'scripts/changelog-collect.test.mjs',
		label: 'CHANGELOG の断片をまとめるスクリプトのテスト削除（banto 本体専用）'
	}
];

// --- 引数 -------------------------------------------------------------------

/** minimal が外すオプション資産（display はこれを全部含む）。 */
const OPTIONAL_ASSETS = [
	'charts',
	'dock',
	'glass',
	'controlRoom',
	'commandPalette',
	'attachments',
	'report',
	'tree',
	// 設定の下書き → 反映 → 元に戻す（Issue #938）。画面を持たないサーバー側の配線だけ。
	// minimal・display は外し、standard・full は残す（config-draft-publish-design §10・§12 の 11）。
	'configDrafts',
	// タッチ向けの画面内キー（Issue #937 T7）。`/ui-demo` のカードとその配線だけ（パッケージは残す）。
	// full だけが残す（touch-keypad-design §4.2・§16）。
	'touchKeys',
	// PDF の表示（Issue #1189）。`/ui-demo` のカードとその配線だけ（パッケージは残す）。
	// full だけが残す（ADR-0041）。
	'pdfViewer',
	// 明細行（ヘッダー + 明細の親子入力）の作例（Issue #1360）。見積 `quotes` と明細 `quote_lines`。
	// full だけが残す（standard は実アプリの出発点で、見本の表を DB に残さない）。
	'lineItems',
	// レコードのコメント（Issue #1365）。サーバー側の配線（表・判定・REST・Tauri のコマンド）。
	// full だけが残す（添付と同じ。record-comments-design §5）。
	'comments'
];

const PRESETS = {
	// 値 = 削除する資産の集合（残すものは書かない）。
	minimal: [...OPTIONAL_ASSETS],
	standard: ['attachments', 'report', 'tree', 'touchKeys', 'pdfViewer', 'lineItems', 'comments'],
	full: [],
	// display だけ「デモ資産」（items / 管理画面 / ダッシュボード）にも及ぶ。
	// 末尾の `displayDefaults` は唯一の「足す」工程（ファイル冒頭 doc 参照）。
	display: [...OPTIONAL_ASSETS, 'items', 'adminPages', 'dashboard', 'displayDefaults']
};

function usage(code) {
	console.log(
		'使い方: node scripts/scaffold.mjs --preset minimal|standard|full|display [--dry-run] [--strict]\n' +
			'       node scripts/scaffold.mjs --interactive|-i [--dry-run]\n' +
			'  minimal     … コアのみ（全オプション資産を削除）\n' +
			'  standard    … dock/charts/コマンドパレット/Glass/control-room・設定の下書きを残し、添付・帳票・ツリー・\n' +
			'                画面内キー・PDF の表示の見本を削除\n' +
			'  full        … オプション資産を何も削除しない（banto 本体専用の検証\n' +
			'                fixture の除去だけ。全プリセット共通）\n' +
			'  display     … 表示専用アプリ: minimal の削除 + items デモ一式 + users/audit-log/ごみ箱の画面\n' +
			'                + /dashboard を削除し、/monitor・初回起動シード・キオスク既定・\n' +
			'                i18n raw を入れる（docs/design/display-preset-plan.md）\n' +
			'  --interactive/-i … プリセット（または資産ごとの残す/削除）を対話で選ぶ。\n' +
			'                      --preset とは併用不可\n' +
			'  --strict    … pristine コピー専用: 「適用済み扱い」をアンカードリフトとして失敗にする\n' +
			'                （再実行安全性が消えるため通常運用では付けない。CI の受け入れ検査用）'
	);
	process.exit(code);
}

function fail(message) {
	console.error(`エラー: ${message}`);
	process.exit(1);
}

function parseArgs(argv) {
	const args = { dryRun: false, interactive: false, strict: false };
	for (let i = 0; i < argv.length; i++) {
		const arg = argv[i];
		if (arg === '--preset') {
			args.preset = argv[++i];
			if (args.preset === undefined) fail('--preset に値がありません');
		} else if (arg === '--dry-run') args.dryRun = true;
		else if (arg === '--strict') args.strict = true;
		else if (arg === '--list-touched') args.listTouched = true;
		else if (arg === '--list-presets') args.listPresets = true;
		else if (arg === '--list-banto-only') args.listBantoOnly = true;
		else if (arg === '--interactive' || arg === '-i') args.interactive = true;
		else if (arg === '--help' || arg === '-h') usage(0);
		else fail(`不明な引数: ${arg}`);
	}
	return args;
}

const args = parseArgs(process.argv.slice(2));
// 内部用（scripts/lib/scaffold-touched.mjs）。プリセット名を手書きで複製させず、
// PRESETS のキーをそのまま出して終了する。
if (args.listPresets) {
	for (const name of Object.keys(PRESETS)) console.log(name);
	process.exit(0);
}
// 内部用（scripts/check-doc-links.mjs）。派生先で消える banto 本体専用の path を出して終了する。
if (args.listBantoOnly) {
	for (const e of BANTO_RELEASE_ONLY) console.log(e.path);
	process.exit(0);
}
if (args.interactive && args.preset)
	fail('--interactive と --preset は同時に指定できません（どちらか一方を選んでください）');
if (args.interactive && args.strict)
	fail('--strict は --preset 専用です（CI の pristine コピー検査用。対話モードでは使えません）');
if (!args.interactive && !args.preset) usage(1);
if (args.listTouched && !args.dryRun) fail('--list-touched は --dry-run 専用です（内部用）');
if (args.preset && !Object.prototype.hasOwnProperty.call(PRESETS, args.preset))
	fail(
		`--preset は ${Object.keys(PRESETS).join(' / ')} のいずれかを指定してください: ${args.preset}`
	);

// --- 編集エンジン -----------------------------------------------------------

const editor = createEditor({ repoRoot, dryRun: args.dryRun, strict: args.strict, tidy: true });
const { addFile, beginStep, editFile, editRemoval, removeFile, removeDir, removeDirIfEmpty } =
	editor;

// 削除系（cutRegion / drop / cutEnd / removeMessageKeys）は editRemoval を通す。
// 見つからないときは、工程の印（STEP_MARKERS）がまだ在る＝初回適用なら失敗、
// 印が既に無い＝再実行なら適用済み（template-edit.mjs の editRemoval）。

/** 連続領域を start..end（両端含む）で削除。短い一意アンカーで巨大ブロックを消す。 */
function cutRegion(rel, label, start, end) {
	editRemoval(rel, label, (s) => cut(s, start, end));
}
/** 1 ブロック（行や連続領域）を丸ごと削除（冪等・初回適用で見つからなければ失敗）。 */
function drop(rel, label, block) {
	editRemoval(rel, label, (s) => dropBlock(s, block));
}
/** marker から EOF までを削除（末尾は単一改行に整える・冪等）。章末の付録ブロック向け。 */
function cutEnd(rel, label, marker) {
	editRemoval(rel, label, (s) => cutToEnd(s, marker));
}
/** from → to へ冪等に置換（どちらも無ければ失敗）。 */
function swapText(rel, label, from, to) {
	editFile(rel, label, (s) => swap(s, from, to));
}
/** apps/admin-template/package.json から workspace 依存 1 行を削除。 */
function removeAppDep(dep) {
	drop(APP_PKG, `dependency ${dep} を除去`, `    "${dep}": "workspace:*",\n`);
}

/**
 * `// [scaffold:<tag>] begin` … `// [scaffold:<tag>] end` で挟まれた領域を
 * **1つ**削除する（display-preset-plan.md D1-d のマーカー方式）。
 *
 * アンカーに直前の改行と `indent` を含めるので、(1) 同じファイル内の
 * インデント違いのマーカーを取り違えない（`\n// …` は列0のマーカーにしか
 * 当たらない）、(2) 削除後に空白だけの行が残らない（rustfmt/prettier 整合）。
 * 同じ tag/indent の領域が複数あるファイルでは、**出現順に 1 回ずつ**呼ぶ
 * （`cut` は最初の一致を消すので、n 回呼べば n 個が上から順に消える）。
 */
function cutMarked(rel, label, tag, indent = '') {
	cutRegion(rel, label, `\n${indent}// [scaffold:${tag}] begin`, `// [scaffold:${tag}] end`);
}

/**
 * ファイルの中の `[scaffold:<tag>]` の領域を**全部**、1 回の編集で削除する（#716 W1）。
 * 印は script の `// [scaffold:<tag>] begin` … `// [scaffold:<tag>] end` と、markup の
 * `<!-- [scaffold:<tag>] begin -->` … `<!-- [scaffold:<tag>] end -->`、CSS のブロックコメントに対応する。
 *
 * `cutMarked` を領域の数だけ呼ぶ形との違いは、**見つかった領域の数を `expected` と突き合わせる**こと。
 * `--dry-run` は書き込まないので、`cutMarked` を 2 回呼んでも 2 回とも同じ（最初の）領域に当たり、
 * 領域が 1 つ減っていても気付けない。こちらは数が合わなければ「期待したパターンが見つかりません」で落ちる
 * （領域を足した・消した・印を書き換えたのに scaffold を直していない、というずれを拾う）。
 * 1 つも無ければ `null`（再実行なら適用済み / 初回適用・`--strict` では失敗）。
 * 削除後に空行が重ならないよう、印の直前の改行から end の印までを消す（`cutMarked` と同じ）。
 * 領域の直前に空行を置かないこと（置くと、前後の空行が 2 行つながって prettier が落ちる）。
 */
function cutEveryMarked(rel, label, tag, expected) {
	const mark = `(?://|<!--|/\\*) \\[scaffold:${tag}\\]`;
	const region = new RegExp(`\\n[\\t ]*${mark} begin[\\s\\S]*?${mark} end(?: -->| \\*/)?`, 'g');
	editRemoval(rel, label, (s) => {
		const found = s.match(region)?.length ?? 0;
		if (found === 0) return null;
		if (found !== expected) return undefined;
		return s.replace(region, '');
	});
}

/**
 * `messages/{ja,en}.json` から**キー接頭辞**でメッセージを取り除く
 * （`prefix` そのもの、または `prefix + '.'` で始まるキー）。
 *
 * 辞書は「1行1キー・2スペース・キー順保持」の prettier 整形なので、
 * JSON としてパース→フィルタ→`JSON.stringify(…, null, 2)` で往復しても
 * バイト等価になる（本リポジトリで検証済み）。行単位の正規表現より安全で、
 * 末尾要素のカンマ問題も起きない。
 * 1件も消えなければ `null`（再実行なら適用済み / 初回適用・`--strict` では失敗）。
 */
function removeMessageKeys(rel, label, prefixes, keep = []) {
	const keepSet = new Set(keep);
	const matches = (key) =>
		!keepSet.has(key) && prefixes.some((p) => key === p || key.startsWith(`${p}.`));
	editRemoval(rel, label, (s) => {
		const before = JSON.parse(s);
		const after = Object.fromEntries(Object.entries(before).filter(([key]) => !matches(key)));
		if (Object.keys(after).length === Object.keys(before).length) return null;
		return `${JSON.stringify(after, null, 2)}\n`;
	});
}

/**
 * `messages/{ja,en}.json` に 1 キーを `anchor` の**直前**へ挿入する
 * （キー順を保つための位置指定。`removeMessageKeys` と同じ往復整形）。
 * 既に同じ値で在れば `null`（適用済み）、`anchor` が無ければ `undefined`（失敗）。
 */
function addMessageKey(rel, label, anchor, key, value) {
	editFile(rel, label, (s) => {
		const before = JSON.parse(s);
		if (before[key] === value) return null;
		if (!(anchor in before)) return undefined;
		const after = {};
		for (const [k, v] of Object.entries(before)) {
			if (k === anchor) after[key] = value;
			if (k !== key) after[k] = v;
		}
		return `${JSON.stringify(after, null, 2)}\n`;
	});
}

/** `scripts/lib/templates/` の雛形を読む（display の「足す」工程の素材）。 */
function readTemplate(templateRel) {
	const abs = path.join(repoRoot, 'scripts/lib/templates', templateRel);
	try {
		return fs.readFileSync(abs, 'utf8');
	} catch {
		return fail(`雛形 scripts/lib/templates/${templateRel} が見つかりません`);
	}
}

/** 雛形を**新規ファイル**として置く（既存があれば衝突として失敗）。 */
function copyTemplate(templateRel, destRel, label) {
	addFile(destRel, label, readTemplate(templateRel));
}

/**
 * 雛形で**既存ファイルを丸ごと差し替える**（内容が既に一致していれば適用済み）。
 * 「削除してから作る」にすると `--dry-run`（実際には消さない）で衝突扱いに
 * なってしまうため、1つの冪等な編集として表現する。
 */
function copyTemplateOver(templateRel, destRel, label) {
	const content = readTemplate(templateRel);
	editFile(destRel, label, (s) => (s === content ? null : content));
}

// --- パス定数 ---------------------------------------------------------------

const APP = 'apps/admin-template';
const APP_PKG = `${APP}/package.json`;
const VITE = `${APP}/vite.config.ts`;
const DASH = `${APP}/src/routes/(app)/dashboard/+page.svelte`;
const DASH_LIB = `${APP}/src/lib/banto/dashboard.ts`;
// #716 W1: ダッシュボードの登録（ウィジェット・KPI）と、それを描く部品。
const DASH_WIDGETS = `${APP}/src/lib/banto/dashboardWidgets.ts`;
const DASH_WIDGETS_TEST = `${APP}/src/lib/banto/dashboardWidgets.test.ts`;
const DASH_KPI_STRIP = `${APP}/src/lib/components/DashboardKpiStrip.svelte`;
const DASH_WIDGET_DIR = `${APP}/src/lib/components/dashboard`;
const TREE_PAGE = `${APP}/src/routes/(app)/tree/+page.svelte`;
const LAYOUT = `${APP}/src/routes/(app)/+layout.svelte`;
const HEADER = `${APP}/src/lib/components/Header.svelte`;
// settings-split refactor (choiapp-feedback-2026-09 §3): the glass/vibrancy
// UI removeGlass() edits below live in the 外観 (appearance) category's own
// section component, not in +page.svelte itself anymore.
const SETTINGS_APPEARANCE = `${APP}/src/routes/(app)/settings/AppearanceSection.svelte`;
const ITEMS = `${APP}/src/routes/(app)/items/+page.svelte`;
const ITEM_EDIT = `${APP}/src/routes/(app)/items/[id]/+page.svelte`;
const APP_CSS = `${APP}/src/app.css`;
const THEME_INDEX = 'packages/theme/src/index.ts';
const APP_HTML = `${APP}/src/app.html`;
const THEME_CSS = 'packages/theme/src/css/banto.css';
const VERIFY_ARCH = 'scripts/verify-architecture.mjs';
const REST_MOD = `${APP}/core/src/rest/mod.rs`;
const REST_ITEMS = `${APP}/core/src/rest/items.rs`;
const REST_TESTS = `${APP}/core/src/rest/tests.rs`;
const BANTO_SERVE = `${APP}/core/src/bin/banto-serve.rs`;
const LIB_RS = `${APP}/src-tauri/src/lib.rs`;
const TAURI_TESTS = `${APP}/src-tauri/src/tests.rs`;
const WS_CARGO = 'Cargo.toml';
const CORE_CARGO = `${APP}/core/Cargo.toml`;
const TAURI_CARGO = `${APP}/src-tauri/Cargo.toml`;
// display プリセット（items / adminPages / dashboard / displayDefaults）の対象。
const NAV = `${APP}/src/lib/navigation.ts`;
const NAV_ICONS = `${APP}/src/lib/components/navIcons.ts`;
const I18N = `${APP}/src/lib/banto/i18n.ts`;
const MSG_JA = `${APP}/messages/ja.json`;
const MSG_EN = `${APP}/messages/en.json`;
const CORE_LIB = `${APP}/core/src/lib.rs`;
const PG_SMOKE = `${APP}/core/tests/pg_smoke.rs`;
const LINE_ITEMS_SERVICE = `${APP}/core/src/quotes.rs`;
const COMMENT_WIRING = `${APP}/core/src/comment_wiring.rs`;
const CORE_DB = `${APP}/core/src/db.rs`;
const CORE_STARTUP = `${APP}/core/src/startup.rs`;
const CORE_JOINER_TESTS = `${APP}/core/src/joiner_set_tests.rs`;
// ごみ箱の配線（Issue #1361）。ごみ箱の表と口は全プリセットに残り、items・添付に触れる所だけを印で外す。
const TRASH_WIRING = `${APP}/core/src/trash_wiring.rs`;
const COMMENT_CLEANUP_TESTS = `${APP}/core/src/comment_wiring/cleanup_tests.rs`;
const REST_COMMENTS_TESTS = `${APP}/core/src/rest/tests/comments.rs`;
const REST_TRASH_TESTS = `${APP}/core/src/rest/tests/trash.rs`;
const MIGRATION_SETS = 'scripts/lib/migration-sets.mjs';
const FIRST_BOOT = `${APP}/core/src/first_boot.rs`;
const SETUP_TS = `${APP}/src/lib/banto/setup.ts`;
const RESOURCES_INDEX = `${APP}/src/lib/banto/resources/index.ts`;
const SETTINGS_STORE = `${APP}/src/lib/settings.svelte.ts`;
const ROOT_PAGE_TS = `${APP}/src/routes/+page.ts`;
const LOGIN = `${APP}/src/routes/login/+page.svelte`;
const THEME_LAB = `${APP}/src/routes/(app)/theme-lab/+page.svelte`;
const UI_DEMO = `${APP}/src/routes/(app)/ui-demo/+page.svelte`;
const CHART_MESSAGES = `${APP}/src/lib/banto/chartMessages.ts`;
const TOUCH_KEYS_MESSAGES = `${APP}/src/lib/banto/touchKeysMessages.ts`;
const PDF_VIEWER_MESSAGES = `${APP}/src/lib/banto/pdfViewerMessages.ts`;
const ATTACHMENT_PDF_FILES = [
	`${APP}/src/lib/components/AttachmentPdfDialog.svelte`,
	`${APP}/src/lib/banto/attachmentPdf.ts`,
	`${APP}/src/lib/banto/attachmentPdf.test.ts`
];
const ROOT_PKG = 'package.json';
const PLAYWRIGHT_CONFIG = 'e2e/playwright.config.ts';
const E2E_SMOKE = 'e2e/tests/smoke.spec.ts';
const CI_WORKFLOW = '.github/workflows/ci.yml';

// --- removers（docs/recipes/remove-optional-assets.md の手動手順の 1 対 1 自動化） ---

/**
 * `@banto/charts`（SVGチャート）。remove-optional-assets.md「`@banto/charts`」。
 * ダッシュボードのチャートのウィジェット（登録の行と部品のファイル）・KPI の Sparkline の描画・
 * @banto/charts 依存を外す。`dashboard.ts` は KPI の帯が `computeStatTiles` を使うため残す
 * （未使用の集計エクスポートはビルドを壊さない）。
 *
 * #716 W1（downstream-requests-2026-11-plan §4.13）: ダッシュボードのページ（+page.svelte）は
 * `@banto/charts` を import しない。チャートは `dashboardWidgets.ts` の登録（1 ウィジェット =
 * 登録 1 件 + 部品 1 ファイル）で、ここは「登録の行と部品のファイルを消す」だけ:
 *   - `dashboardWidgets.ts` の `[scaffold:charts]` の領域（部品の import と、ウィジェットの行）
 *   - `components/dashboard/charts/`（チャートのウィジェットの部品。ディレクトリごと）
 *   - KPI の Sparkline（`DashboardKpiStrip.svelte` の import と描画。どちらも `[scaffold:charts]` の領域）
 * ページの markup を文字列で切り取らないので、ページを変えても型紙はずれない。チャートの
 * ウィジェットを足すときは、登録の行を `[scaffold:charts]` の領域の中に、部品を
 * `components/dashboard/charts/` に置くこと（領域の外に置くと、外した後に参照が残る）。
 * dock を残して charts だけ外すと、dock には一覧（在庫の少ない商品）とメモが残る（既定の配置は登録に
 * 在るものだけで組み、dock の高さも 1 行ぶんになる。`dashboardLayout.ts`）。
 *
 * 積立エリア/ガントなどの見本は dashboard ではなく `/chart-gallery`
 * （デモ専用ルート。navigation.ts / navIcons.ts / messages の `chartGallery.*` 込み）に
 * あり、ここで丸ごと外す。
 * charts 除去後に `@banto/charts` 参照が一切残らないことが不変条件（残ると
 * `Cannot find module '@banto/charts'` / 未定義コンポーネント / 暗黙 any でチェックが赤くなる）。
 */
function removeCharts() {
	// 登録: 部品の import と、ウィジェットの行。
	cutEveryMarked(DASH_WIDGETS, '登録: チャートのウィジェット（import と行）除去', 'charts', 2);
	removeDir(`${DASH_WIDGET_DIR}/charts`, 'チャートのウィジェットの部品 削除');
	// 登録の単体テストのうち、チャートのウィジェット・Sparkline を名指しするもの。
	cutEveryMarked(DASH_WIDGETS_TEST, '登録のテスト: チャートのウィジェットの検査 除去', 'charts', 1);
	// KPI の帯の Sparkline の描画（標準のタイルは値を持たない。作者が足す欄は残り、帯は数字だけを描く）。
	cutEveryMarked(DASH_KPI_STRIP, 'KPI の帯: Sparkline の import と描画 除去', 'charts', 2);
	cutEveryMarked(
		'e2e/visual/reflow-200.spec.ts',
		'reflow-200.spec: 途中の月の注記の試験を除去',
		'charts',
		1
	);
	// /chart-gallery（チャート見本。デモ専用ルート）: ルート・ナビ行・union の語・
	// アイコン・文言キーを外す。`@banto/charts` と dashboard.ts の M24 集計に依存するので
	// charts と運命を共にする（display は charts も外すので /chart-gallery は常に先に消える）。
	removeDir(`${APP}/src/routes/(app)/chart-gallery`, 'chart-gallery 画面削除');
	drop(
		NAV,
		'nav: /chart-gallery 行除去',
		`	{
		path: '/chart-gallery',
		labelKey: 'nav.chartGallery',
		icon: 'chart-gallery',
		demoOnly: true,
		group: 'nav.group.demo'
	},
`
	);
	swapText(
		NAV,
		'nav: DemoNavIconKey から chart-gallery 除去',
		`DemoNavIconKey = 'ui-demo' | 'chart-gallery' | 'theme-lab';`,
		`DemoNavIconKey = 'ui-demo' | 'theme-lab';`
	);
	swapText(
		NAV,
		'nav: DemoNavLabelKey から nav.chartGallery 除去',
		`DemoNavLabelKey = 'nav.uiDemo' | 'nav.chartGallery' | 'nav.themeLab';`,
		`DemoNavLabelKey = 'nav.uiDemo' | 'nav.themeLab';`
	);
	drop(
		NAV_ICONS,
		'navIcons: ChartColumn import 除去',
		`import { ChartColumn } from '@lucide/svelte';
`
	);
	drop(
		NAV_ICONS,
		'navIcons: chart-gallery エントリ除去',
		`	'chart-gallery': ChartColumn,
`
	);
	// 「見本」グループの試験（demo）はチャート見本のリンクを 1 つの項目として使う。残る /theme-lab に替える。
	const groups = 'e2e/demo/menubar-groups.spec.ts';
	swapText(
		groups,
		'menubar-groups.spec: 使う見本をテーマを試すに',
		`'チャート見本'`,
		`'テーマを試す'`
	);
	swapText(
		groups,
		'menubar-groups.spec: 遷移先を /theme-lab に',
		`\\/chart-gallery$`,
		`\\/theme-lab$`
	);
	drop(
		'e2e/demo/nav-group.spec.ts',
		'nav-group.spec: 一覧からチャート見本を除去',
		`\t\t'チャート見本',\n`
	);
	drop(
		'e2e/demo/nav-group.spec.ts',
		'nav-group.spec: dock のチャート見本の確認を除去',
		`\tawait expect(main.getByRole('link', { name: 'チャート見本' })).toBeVisible();\n`
	);
	// /theme-lab（テーマを試すデモ専用ルート）はチャート見本の部分だけを charts と
	// 一緒に外す（ページ本体は charts なしでも使えるので残す）。ThemeLabCharts.svelte
	// と、ページの import・チャートの節（`[scaffold:charts]` の印で挟む）・文言キーを消す。
	cutMarked(THEME_LAB, 'theme-lab: ThemeLabCharts import 除去', 'charts', '	');
	cutRegion(
		THEME_LAB,
		'theme-lab: チャートの節除去',
		`
				<!-- [scaffold:charts] begin -->`,
		`<!-- [scaffold:charts] end -->`
	);
	removeFile(
		`${APP}/src/routes/(app)/theme-lab/ThemeLabCharts.svelte`,
		'ThemeLabCharts.svelte 削除'
	);
	removeFile(CHART_MESSAGES, 'chartMessages.ts 削除');
	removeFile(`${APP}/src/lib/banto/chartMessages.test.ts`, 'chartMessages.test.ts 削除');
	removeFile('e2e/visual/chart-messages.spec.ts', 'e2e/visual/chart-messages.spec.ts 削除');
	// axe の走査（#1343）: チャート見本の 2 画面、チャートの描画待ち、印を選んだダッシュボードの走査。
	cutEveryMarked('e2e/visual/a11y.spec.ts', 'a11y.spec: チャートの走査を除去', 'charts', 3);
	// チャートの画面・印だけを試す spec（#1379）と、visual.spec のチャート見本・印を選んだダッシュボード。
	removeFile('e2e/visual/chart-marks.spec.ts', 'e2e/visual/chart-marks.spec.ts 削除');
	removeFile('e2e/demo/chart-table.spec.ts', 'e2e/demo/chart-table.spec.ts 削除');
	removeFile('e2e/visual/chart-label-font.spec.ts', 'e2e/visual/chart-label-font.spec.ts 削除');
	cutEveryMarked('e2e/visual/visual.spec.ts', 'visual.spec: チャートの撮影を除去', 'charts', 4);
	cutEveryMarked(
		'e2e/visual/page-titles.spec.ts',
		'page-titles.spec: チャート見本を除去',
		'charts',
		1
	);
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(file, `${label}: charts.* / chartGallery.* / nav.chartGallery キー除去`, [
			'charts',
			'chartGallery',
			'nav.chartGallery',
			'themeLab.charts',
			'themeLab.workspace.panel.trend',
			'themeLab.workspace.trend'
		]);
	// #1000: 背景レイヤーの見本（/theme-lab/workspace。dock の資産）のトレンドの窓だけを charts と
	// 一緒に外す（一覧と入力の窓は残る）。WorkspaceTrend.svelte と、ページの `[scaffold:charts]` の
	// 領域 3 つ（import・floating の定義・snippet の分岐）、文言キー（上の 2 つの接頭辞）を消す。
	// demo の spec のトレンドの試験（`[scaffold:charts]` の領域 1 つ）も外す。dock を先に外した後
	// （ディレクトリも spec も無い）は、どれも適用済みの扱いになる。
	cutEveryMarked(
		`${APP}/src/routes/(app)/theme-lab/workspace/+page.svelte`,
		'背景レイヤーの見本: トレンドの窓除去',
		'charts',
		3
	);
	cutEveryMarked(
		'e2e/demo/workspace-background.spec.ts',
		'e2e 背景レイヤーの見本: トレンドの試験除去',
		'charts',
		1
	);
	removeFile(
		`${APP}/src/routes/(app)/theme-lab/workspace/WorkspaceTrend.svelte`,
		'WorkspaceTrend.svelte 削除'
	);
	// dashboard.ts（stat タイル用に残すが M24 集計だけは `@banto/charts` の GanttTask に
	// 依存するので切り離す）。GanttTask import と M24 セクション（EOFまで）を外す。
	drop(
		DASH_LIB,
		'dashboard.ts: GanttTask import 除去',
		`import type { GanttTask } from '@banto/charts';
`
	);
	cutEnd(DASH_LIB, 'dashboard.ts: M24 集計セクション(EOFまで)除去', `// --- M24 chart demo data`);
	removeAppDep('@banto/charts');
}

/**
 * `@banto/dock-svelte`（ダッシュボードのドッキング）。remove-optional-assets.md「`@banto/dock-svelte`」。
 * ダッシュボードの Dock 配線一式・メモのウィジェット・popout.ts（admin-core の `createPanelPopOut` の束ね。
 * ADR-0037。src-tauri の plugin の登録・依存・capability は手作業で外す。レシピ参照）・@banto/dock-svelte 依存に
 * 加え、pop-out 先の `routes/panel/[id]`（登録と dock のアイコンに依存）も削除。
 *
 * #716 W1・W2（downstream-requests-2026-11-plan §4.13）: ダッシュボードのページ（+page.svelte）は、dock に
 * 要るものを `[scaffold:dock]` の印で挟んである（import・script・表示メニュー・幅の計測・dock・
 * メモを閉じるときの確認・snippet）。ここはその領域を切り取るだけで、ページの中身を文字列で当てない。
 * 切り取った後に残るのは、登録の順に 1 列で積む表示（`DashboardWidgetStack.svelte`。W2、§4.13.7 の a）で、
 * 登録に残ったウィジェット（チャートと一覧）を全部出す。登録（`dashboardWidgets.ts`）からは
 * メモのウィジェット（部品の import と行）を消す（下書きと保存の配線がページの dock の領域にあるため）。
 * 既定の配置・dock の高さ・保存値の確かめ（`dashboardLayout.ts`）は dock と一緒に消える。
 * 幅の計測と dock 専用の CSS も対応するマークアップと一緒に外す。
 */
/**
 * e2e/demo/control-room-zoom.spec.ts（#1000: 表示倍率 200% の試験）は control-room のプリセットと
 * 背景レイヤーの見本（dock）の両方を前提にする。どちらを外しても成り立たないので、先に外れた
 * 側で消す（両方外すときの 2 回目は、既に無いので strict でも失敗させない）。
 */
function removeControlRoomZoomSpec() {
	const rel = 'e2e/demo/control-room-zoom.spec.ts';
	if (fs.existsSync(path.join(repoRoot, rel))) removeFile(rel, `${rel} 削除`);
}

/**
 * `/tree/workspace-dock`（3 ペインの dock 版の画面）だけを試す e2e（#1379）。この画面は tree と dock の
 * どちらを外しても無くなるので、先に外れた側で消す（`removeControlRoomZoomSpec` と同じ扱い）。
 */
function removeTreeDockE2e() {
	for (const rel of [
		'e2e/demo/dock-layout-commit.spec.ts',
		'e2e/visual/three-pane-workspace-dock.spec.ts'
	])
		if (fs.existsSync(path.join(repoRoot, rel))) removeFile(rel, `${rel} 削除`);
	const visual = path.join(repoRoot, 'e2e/visual/visual.spec.ts');
	if (fs.existsSync(visual) && fs.readFileSync(visual, 'utf8').includes('[scaffold:tree-dock]'))
		cutEveryMarked(
			'e2e/visual/visual.spec.ts',
			'visual.spec: dock の 3 ペインを除去',
			'tree-dock',
			1
		);
}

function removeDock() {
	// script 2 領域、markup 5 領域（表示メニュー / 幅の計測 / dock / メモ確認 / snippet）、CSS 1 領域。
	cutEveryMarked(DASH, 'dashboard: dock の配線と CSS 除去', 'dock', 8);
	// #1379: pop-out の窓（/panel。dock と一緒に消える）と、dock が前提の試験。
	removeFile('e2e/visual/panel-window-sr.spec.ts', 'e2e/visual/panel-window-sr.spec.ts 削除');
	// #1350: charts も外す構成では、この spec は removeCharts が丸ごと消している。
	if (fs.existsSync(path.join(repoRoot, 'e2e/demo/chart-table.spec.ts'))) {
		cutEveryMarked(
			'e2e/demo/chart-table.spec.ts',
			'chart-table.spec: pop-out の窓の試験を除去',
			'dock',
			1
		);
	}
	cutEveryMarked(
		'e2e/visual/message-trial.spec.ts',
		'message-trial.spec: /panel の試験を除去',
		'dock',
		1
	);
	cutEveryMarked(
		'e2e/visual/menubar.spec.ts',
		'menubar.spec: dock の表示メニューの試験を除去',
		'dock',
		3
	);
	// W2: 既定の配置・dock の高さ・保存キー・保存値の確かめ。dock の型を import する。
	removeFile(`${APP}/src/lib/banto/dashboardLayout.ts`, 'dashboardLayout.ts 削除');
	removeFile(`${APP}/src/lib/banto/dashboardLayout.test.ts`, 'dashboardLayout.test.ts 削除');
	// ペインの中身を描く枠（`DashboardWidgetFrame.svelte`）は「積む」表示も使うので残す。
	// 登録: メモのウィジェット（下書きと保存はページの dock の配線が持つので、dock と一緒に消える）。
	cutEveryMarked(DASH_WIDGETS, '登録: メモのウィジェット（import と行）除去', 'dock', 2);
	removeFile(`${DASH_WIDGET_DIR}/MemoWidget.svelte`, 'MemoWidget.svelte 削除');
	cutEveryMarked(DASH_WIDGETS_TEST, '登録のテスト: メモのウィジェットの検査 除去', 'dock', 1);
	// #729: dock の文言（DockMessages）を paraglide の `dock.*` から作る橋。dock と一緒に消える
	// （/tree/workspace-dock も同じ関数を使うが、そのルートは下で消える）。
	removeFile(`${APP}/src/lib/banto/dockMessages.ts`, 'dockMessages.ts 削除');
	removeFile(`${APP}/src/lib/banto/dockMessages.test.ts`, 'dockMessages.test.ts 削除');
	// 保存済みレイアウトの title を今の言語で解決し直す（dock の validate フック）。
	removeFile(`${APP}/src/lib/banto/dockTitles.ts`, 'dockTitles.ts 削除');
	removeFile(`${APP}/src/lib/banto/dockTitles.test.ts`, 'dockTitles.test.ts 削除');
	// dock の文言 / 3 ペイン dock の visual は dock が無いと成り立たない。
	removeFile('e2e/visual/dock-i18n.spec.ts', 'e2e/visual/dock-i18n.spec.ts 削除');
	// #791 K4: ダッシュボードの dock（`[data-dock-host]`）の保存を見る demo の spec。dock と一緒に消える。
	removeFile(
		'e2e/demo/dashboard-layout-commit.spec.ts',
		'e2e/demo/dashboard-layout-commit.spec.ts 削除'
	);
	// #1043: ダッシュボードの dock でドラッグのガイドと slide-out の重なりを見る demo の spec。同上。
	removeFile(
		'e2e/demo/dock-guides-on-screen.spec.ts',
		'e2e/demo/dock-guides-on-screen.spec.ts 削除'
	);
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(file, `${label}: dock.* キー除去`, ['dock']);
	// #432 PR-10 / #435 PR-11 / #663 ①-C: メモ pane の draft・Ctrl+S・表示メニューの配線は、ページの
	// `[scaffold:dock]` の領域に入っている（上で切り取り済み）。shortcuts.ts・PageViewMenu 自体は
	// シェルの汎用の口としてコアに残る。
	removeFile(`${APP}/src/lib/components/PanelIcon.svelte`, 'PanelIcon.svelte 削除');
	removeFile(`${APP}/src/lib/banto/popout.ts`, 'popout.ts 削除');
	removeFile(`${APP}/src/lib/banto/popout.test.ts`, 'popout.test.ts 削除');
	removeFile(`${APP}/src/lib/banto/dockEscape.ts`, 'dockEscape.ts 削除');
	removeFile(`${APP}/src/lib/banto/dockEscape.test.ts`, 'dockEscape.test.ts 削除');
	removeFile(`${APP}/src/lib/banto/dashboardMemo.svelte.ts`, 'dashboardMemo.svelte.ts 削除');
	removeFile(`${APP}/src/lib/banto/dashboardMemo.test.ts`, 'dashboardMemo.test.ts 削除');
	removeFile(`${APP}/src/lib/banto/settlePrompt.svelte.ts`, 'settlePrompt.svelte.ts 削除');
	removeFile(`${APP}/src/lib/banto/settlePrompt.test.ts`, 'settlePrompt.test.ts 削除');
	removeFile(`${APP}/src/lib/components/DashboardMemoField.svelte`, 'DashboardMemoField 削除');
	removeFile(`${APP}/src/lib/components/DraftSettleDialog.svelte`, 'DraftSettleDialog 削除');
	removeDir(`${APP}/src/routes/panel`, 'pop-out panel ルート削除');
	// #663 ④ PR-6: 3 ペインの dock 版デモ（`ThreePaneDock`）。tree 配下なので tree を消せばルートごと消えるが、
	// dock だけ消すときは、このルートと /tree の索引のリンクカード・文言キーを外す（tree の見本 /tree/workspace は残る）。
	removeDir(`${APP}/src/routes/(app)/tree/workspace-dock`, '3 ペイン dock 版デモルート削除');
	drop(
		TREE_PAGE,
		'tree デモ: dock 版へのリンクカード除去',
		`\t<SurfaceCard\n\t\ttitle={m['tree.workspaceDock.linkTitle']()}\n\t\tdescription={m['tree.workspaceDock.linkHint']()}\n\t>\n` +
			`\t\t<a class="banto-btn banto-btn--secondary" href={resolve('tree/workspace-dock')}>\n` +
			`\t\t\t{m['tree.workspaceDock.linkOpen']()}\n\t\t</a>\n\t</SurfaceCard>\n\n`
	);
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(file, `${label}: tree.workspaceDock.* キー除去`, ['tree.workspaceDock']);
	// #1000: ワークスペースの背景レイヤーの見本（`DockHost` の `background` に `@banto/ui` の
	// `WorkspaceBackground` を渡す）。/theme-lab 配下のルート 1 つ（見本の SVG ごと）と、/theme-lab の
	// リンクカード（import と markup の `[scaffold:dock]` の領域 2 つ）・文言キー・demo の spec を外す。
	// `WorkspaceBackground` 自体は `@banto/ui`（コア）の部品なので残る。
	removeDir(`${APP}/src/routes/(app)/theme-lab/workspace`, '背景レイヤーの見本ルート削除');
	cutEveryMarked(THEME_LAB, 'theme-lab: 背景レイヤーの見本へのリンク除去', 'dock', 2);
	removeFile('e2e/demo/workspace-background.spec.ts', 'e2e/demo/workspace-background.spec.ts 削除');
	removeControlRoomZoomSpec();
	// #1379: ダッシュボードの上に自前の dock を載せる 3 本（と harness）。dock が無いと成り立たない。
	for (const rel of [
		'e2e/demo/dock-persistent-focus.spec.ts',
		'e2e/demo/dock-persistent-scroll.spec.ts',
		'e2e/demo/dock-tab-strip-overflow.spec.ts',
		'e2e/demo/dock-harness.ts'
	])
		removeFile(rel, `${rel} 削除`);
	removeTreeDockE2e();
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(file, `${label}: themeLab.workspace.* キー除去`, ['themeLab.workspace']);
	removeAppDep('@banto/dock-svelte');
	// dock-svelte は .svelte.ts を持つので optimizeDeps.exclude（issue #150 / ADR-0007）に
	// も載っている。依存を外すと verify:architecture の optimizedeps-svelte-source が
	// 「不要なのに登録」で落ちるため、exclude 行も外す（末尾要素ではないので行ごと）。
	drop(VITE, 'vite: optimizeDeps.exclude から dock-svelte 除去', `\t\t\t'@banto/dock-svelte',\n`);
}

/**
 * ThemePreset の union と isThemePreset から 1 つのプリセット名を外す（glass / control-room 共用）。
 *
 * 2 つの remover が同じ 2 行を触るので、**どちらが先に適用済みでも**（glass だけ・
 * control-room だけ・両方・別々の実行）一致するよう、固定の置換前後ではなく
 * 「`'standard'` に続く `| 'glass'` / `| 'control-room'` の並び」から該当の 1 つだけを取る。
 * ドリフト注意: packages/theme/src/index.ts の宣言の書き方を変えたらこの 2 つの正規表現も更新する。
 */
function dropPresetToken(name) {
	const union = /(export type ThemePreset = 'standard')((?: \| '(?:glass|control-room)')*);/;
	const guard = /(return value === 'standard')((?: \|\| value === '(?:glass|control-room)')*);/;
	const uTok = ` | '${name}'`;
	const gTok = ` || value === '${name}'`;
	editFile(THEME_INDEX, `ThemePreset / isThemePreset から '${name}' 除去`, (s) => {
		const u = union.exec(s);
		const g = guard.exec(s);
		if (!u || !g) return undefined;
		const hasU = u[2].includes(uTok);
		const hasG = g[2].includes(gTok);
		if (!hasU && !hasG) return null;
		if (hasU !== hasG) return undefined;
		return s
			.replace(union, (_, head, rest) => `${head}${rest.replace(uTok, '')};`)
			.replace(guard, (_, head, rest) => `${head}${rest.replace(gTok, '')};`);
	});
}

/**
 * dock を先に外すと spec ごと無い（REMOVERS の順は dock が glass / control-room より前）。--strict は
 * 「ファイルが無い」を失敗にするので、無いときは呼ばずに通す。
 */
function workspaceBackgroundSpecExists() {
	return fs.existsSync(path.join(repoRoot, 'e2e/demo/workspace-background.spec.ts'));
}

/**
 * e2e/demo/workspace-background.spec.ts の `PRESETS` の 1 行から 1 つのプリセット名を外す
 * （glass / control-room 共用。どちらが先でも、別々の実行でも一致する）。残る名前の loop の試験は
 * そのまま走る。ファイルが無ければ（dock ごと外した）適用済み扱い。
 * ドリフト注意: spec の `const PRESETS = [...] as const;` の書き方を変えたらこの正規表現も更新する。
 */
function dropSpecPreset(name) {
	const line = /const PRESETS = \[([^\]]*)\] as const;/;
	editRemoval(
		'e2e/demo/workspace-background.spec.ts',
		`workspace-background.spec: PRESETS から '${name}' 除去`,
		(s) => {
			const m = line.exec(s);
			if (!m) return undefined;
			const tok = `'${name}'`;
			const names = m[1]
				.split(',')
				.map((x) => x.trim())
				.filter(Boolean);
			if (!names.includes(tok)) return null;
			const rest = names.filter((n) => n !== tok).join(', ');
			return s.replace(line, () => `const PRESETS = [${rest}] as const;`);
		}
	);
}

/**
 * app.html の初回描画のスクリプト（`banto.preset` の保存値を `data-banto-preset` に写す部分）から
 * 1 つのプリセット名を外す。ThemePreset / isThemePreset とは別の許可リストなので、残すと
 * 外したあとも localStorage の保存値が初回描画で属性に付き、残った CSS で効いてしまう。
 * dropPresetToken と同じく、glass だけ・control-room だけ・両方・別々の実行のどれでも一致する。
 * 語が 1 つも残らなくなったら、保存値を読む `var preset` ごと消して常に 'standard' にする。
 * ドリフト注意: app.html の該当 2 文の書き方を変えたらこの正規表現も更新する。
 */
function dropAppHtmlPreset(name) {
	const stmt =
		/(\t*)(?:var preset = localStorage\.getItem\('banto\.preset'\);\n\t*)?document\.documentElement\.dataset\.bantoPreset =\s*(?:((?:preset === '[a-z-]+'(?: \|\| )?)+) \? preset : )?'standard';\n/;
	editFile(APP_HTML, `app.html の初回描画の許可リストから '${name}' 除去`, (s) => {
		const m = stmt.exec(s);
		if (!m) return undefined;
		const names = m[2] ? [...m[2].matchAll(/'([a-z-]+)'/g)].map((x) => x[1]) : [];
		if (!names.includes(name)) return null;
		const rest = names.filter((n) => n !== name);
		const ind = m[1];
		// prettier は 1 行が幅 100（タブ = 2）に収まれば 1 行、溢れれば `=` の後ろで折る。
		const assign = 'document.documentElement.dataset.bantoPreset =';
		const expr = `${rest.map((n) => `preset === '${n}'`).join(' || ')} ? preset : 'standard';`;
		const oneLine = `${ind}${assign} ${expr}`;
		const out =
			rest.length === 0
				? `${ind}document.documentElement.dataset.bantoPreset = 'standard';\n`
				: `${ind}var preset = localStorage.getItem('banto.preset');\n` +
					(oneLine.replace(/\t/g, '  ').length <= 100
						? `${oneLine}\n`
						: `${ind}${assign}\n${ind}\t${expr}\n`);
		return s.replace(stmt, () => out);
	});
}

/**
 * 配列リテラルの 1 要素（`item`、末尾のカンマを含まない文字列）を取り除く。
 * 要素が途中なら `<indent>item,\n`、末尾なら直前のカンマごと消す（prettier は末尾カンマを付けない）。
 * 隣の要素が先に外れていても（末尾になっていても）一致する。
 */
function dropListItem(rel, label, item, indent) {
	editRemoval(rel, label, (s) => {
		const mid = `${indent}${item},\n`;
		if (s.includes(mid)) return s.replace(mid, '');
		const last = `,\n${indent}${item}\n`;
		if (s.includes(last)) return s.replace(last, '\n');
		return null;
	});
}

/**
 * Glass テーマ + Windows vibrancy（M12）。remove-optional-assets.md「Glassテーマ + Windows vibrancy」。
 * banto-glass.css / ThemePreset の 'glass' / 設定画面のプリセット選択肢を外し、
 * 併せて本物のガラス感（Windows Acrylic）= vibrancy も外す。
 * src-tauri（lib.rs / Cargo）は本サンドボックスでは非コンパイル（コードレビュー担保）。
 */
function removeGlass() {
	// --- visual 系の e2e（#1379） ---
	// 組の片側は dark/glass。glass が無いと Standard で表示されるので、組と試験名を使えるテーマに合わせる。
	swapText(
		'e2e/visual/theme.ts',
		'visual: FULL_MATRIX から glass を除去',
		`,\n\t{ theme: 'light', preset: 'glass' },\n\t{ theme: 'dark', preset: 'glass' }\n];`,
		`\n];`
	);
	swapText(
		'e2e/visual/theme.ts',
		'visual: DIAGONAL_MATRIX の dark を standard に',
		`{ theme: 'light', preset: 'standard' },\n\t{ theme: 'dark', preset: 'glass' }\n];`,
		`{ theme: 'light', preset: 'standard' },\n\t{ theme: 'dark', preset: 'standard' }\n];`
	);
	// ガラス調そのものを確かめる試験。
	cutEveryMarked('e2e/visual/launcher.spec.ts', 'launcher.spec: glass の試験除去', 'glass', 2);
	cutEveryMarked(
		'e2e/visual/ui-overlays.spec.ts',
		'ui-overlays.spec: glass の試験除去',
		'glass',
		1
	);
	// tree か dock を先に外していればファイルごと無い（removeTreeDockE2e）。
	const treeDockSpec = 'e2e/visual/three-pane-workspace-dock.spec.ts';
	if (fs.existsSync(path.join(repoRoot, treeDockSpec)))
		cutEveryMarked(treeDockSpec, 'three-pane-workspace-dock.spec: glass の試験除去', 'glass', 1);

	// --- テーマパッケージ ---
	dropPresetToken('glass');
	dropAppHtmlPreset('glass');
	// 背景レイヤーの見本の demo の spec（dock を残したとき）: Glass 固有の試験と PRESETS の glass。
	if (workspaceBackgroundSpecExists()) {
		cutEveryMarked(
			'e2e/demo/workspace-background.spec.ts',
			'workspace-background.spec: glass の試験除去',
			'glass',
			1
		);
		dropSpecPreset('glass');
	}
	drop(THEME_CSS, 'banto-glass.css の @import 除去', `@import './banto-glass.css';\n`);
	removeFile('packages/theme/src/css/banto-glass.css', 'banto-glass.css 削除');

	// --- 設定画面: プリセット選択肢 + vibrancy 配線 ---
	// settings-split refactor（choiapp-feedback-2026-09 §3）で、これらは
	// +page.svelte から外観カテゴリの AppearanceSection.svelte へ移った
	// （SETTINGS_APPEARANCE）。
	// ドリフト注意: i18n キー化で label が `m['settings.presetGlass']()` になった。
	// プリセット選択肢 markup を変えたらこのパターンも更新すること（残ると
	// ThemePreset から 'glass' を外した後 `Type '"glass"' is not assignable
	// to type '"standard"'` でチェックが赤くなる）。
	dropListItem(
		SETTINGS_APPEARANCE,
		'プリセット選択肢からガラス除去',
		`{ value: 'glass', label: m['settings.presetGlass']() }`,
		'\t\t'
	);
	drop(
		SETTINGS_APPEARANCE,
		'vibrancy import 除去',
		`\timport { applyVibrancy, getVibrancyStatus, type VibrancyStatus } from '#lib/banto/vibrancy.js';\n`
	);
	drop(SETTINGS_APPEARANCE, 'Sparkles アイコン import 除去', `\t\tSparkles,\n`);
	// ドリフト注意: 下の vibrancy ロジック/カードだけが使っていた import。残ると
	// `pnpm lint`（--max-warnings=0）が未使用警告で落ちる。import 行を変えたらここも更新。
	drop(
		SETTINGS_APPEARANCE,
		'createUserNotify import 除去（vibrancy 専用）',
		`\timport { createUserNotify } from '#lib/banto/errorToastOwner.js';\n`
	);
	drop(
		SETTINGS_APPEARANCE,
		'vibrancy の失敗を出す notify 除去',
		`\n\t// Silent once the user this screen was built for is gone (#1326).\n\tconst notify = createUserNotify();\n`
	);
	drop(
		SETTINGS_APPEARANCE,
		'errorMessage/tauri import 除去（vibrancy 専用）',
		`\timport { errorMessage, tauri } from './shared';\n`
	);
	cutRegion(
		SETTINGS_APPEARANCE,
		'vibrancy 状態/ロジック除去',
		`\t// --- M12: window vibrancy`,
		`\t\t\tapplyingVibrancy = false;\n\t\t}\n\t}`
	);
	cutRegion(
		SETTINGS_APPEARANCE,
		'ウィンドウ効果カード(markup)除去',
		`\t{#if tauri && isAdmin(sessionStore.role) && vibrancyStatus?.supported}`,
		`\t{/if}`
	);
	removeFile(`${APP}/src/lib/banto/vibrancy.ts`, 'vibrancy.ts 削除');
	// コマンドパレットを残すとき、`settings.setThemePreset('glass')` が型エラーになるので外す
	// （パレットごと消えるときは対象ファイルが無く適用済み扱い）。
	dropListItem(
		`${APP}/src/lib/commands.ts`,
		'コマンド theme.preset.glass 除去',
		`{
			id: 'theme.preset.glass',
			title: m['commandPalette.presetGlass'](),
			group: themeGroup,
			keywords: ['glass', 'preset'],
			run: () => settings.setThemePreset('glass')
		}`,
		'		'
	);
	// e2e/demo の theme-lab: glass を前提とする試験（グリッドの役割・ブラーと背景画像・モーダルの 3 本。
	// 残ると banto-glass.css 前提で落ちる）。control-room との共用区画は、どちらの remover が先でも
	// 1 度だけ消える（cutSharedThemeLabTests）。
	cutSharedThemeLabTests();
	cutRegion(
		THEME_LAB_SPEC,
		'e2e theme-lab: glass の試験除去',
		`\n\n// The same boundary for glass:`,
		`await expect(dialog).toHaveCSS('backdrop-filter', 'none');\n});`
	);
	// control-room.test.ts の中の、banto-glass.css も読む検査（plate クラスが glass に無いこと・glass の
	// grid の opt-out が同じ境界で止まること）。control-room を残して glass だけ外すと、消えたファイルを
	// 読んで落ちる（control-room を先に外した実行では、ファイルごと無い＝適用済み）。
	swapText(
		'packages/theme/tests/control-room.test.ts',
		'control-room.test: plate クラスの検査から glass の読みを除去',
		`		expect(base).not.toContain('banto-title-plate');
		expect(
			readFileSync(new URL('../src/css/banto-glass.css', import.meta.url), 'utf8')
		).not.toContain('banto-title-plate');
`,
		`		expect(base).not.toContain('banto-title-plate');
`
	);
	cutRegion(
		'packages/theme/tests/control-room.test.ts',
		'control-room.test: glass の grid の opt-out の検査除去',
		`\n\n\tit('the glass grid opt-out stops at the same boundary'`,
		`\t\t]);\n\t});`
	);
	// glass の境界の単体試験（banto-glass.css を読むので、CSS と一緒に外す）
	removeFile('packages/theme/tests/glass-boundary.test.ts', 'glass-boundary.test.ts 削除');
	// theme の contrast.test.ts: banto-glass.css を読む検査一式（消えたファイルを読んで落ちる）。
	// 一式の中の helper（over / AREAS / GRID ほか）は、ほかの describe では使われない。
	cutRegion(
		'packages/theme/tests/contrast.test.ts',
		'contrast.test: glass の検査除去',
		`\n\n/*\n * Glass (banto-glass.css) does not redefine`,
		`\t\t\tGLASS_TIMEOUT\n\t\t);\n\t}\n});`
	);
	// src-tauri（lib.rs / Cargo）は removeGlassSrcTauri() で別途実行（非コンパイル）。
}

const THEME_LAB_SPEC = 'e2e/demo/theme-lab.spec.ts';

/** control-room の基準画像（visual.spec.ts の control-room 区画の 5 本）。 */
const CONTROL_ROOM_SNAPSHOTS = [
	'dashboard-control-room-1440x900-visual-linux.png',
	'dashboard-launcher-control-room-1440x900-visual-linux.png',
	'theme-lab-control-room-modal-1440x900-visual-linux.png',
	'theme-lab-control-room-round-1440x2000-visual-linux.png',
	'theme-lab-control-room-sharp-1440x2000-visual-linux.png'
];

/**
 * theme-lab.spec.ts の「control-room + glass」共用区画（glass の殻の中の Control Room 見本）。
 * glass を外すときも control-room を外すときも消す。**どちらが先に走っても 1 度だけ消える**よう、
 * 区画が無ければ適用済み（`editFile` の `null`）として静かに通す。`editRemoval` を使わないのは、
 * 先に走った工程が消すので、後の工程が「初回適用」でも区画が無いのが正常だから（工程の印では振り分けられない）。
 * 始まりが在って終わりが無ければ構造が変わったので失敗にする（`cut`）。
 */
let sharedThemeLabTestsCut = false;
function cutSharedThemeLabTests() {
	// 同じ実行で glass と control-room を両方外すときの 2 回目。--strict は「適用済み」を失敗にするので、
	// 1 度やったらもうやらない。
	if (sharedThemeLabTestsCut) return;
	sharedThemeLabTestsCut = true;
	editFile(THEME_LAB_SPEC, 'e2e theme-lab: control-room + glass の共用試験除去', (s) =>
		cut(
			s,
			`\n\n// ---- control-room + glass (asset boundary:`,
			`// ---- end control-room + glass ----`
		)
	);
}

/**
 * control-room テーマ（Issue #1000）。remove-optional-assets.md「control-room テーマ」。
 * banto-control-room.css / ThemePreset の 'control-room' / 設定画面とコマンドパレットの選択肢 /
 * /theme-lab のプリセット切替と、control-room だけを検査するテストを外す。
 *
 * 残すもの（無害・編集を減らすため）: packages/ui の部品と Header.svelte の
 * `[data-banto-preset='control-room']` セレクタ（属性が付かない限り当たらない）、
 * theme-lab 内部の LabPreset 型と角の変数、メッセージ辞書のキー。
 * glass と同じく e2e/visual の基準画像は触らない。
 */
function removeControlRoom() {
	// --- テーマパッケージ ---
	dropPresetToken('control-room');
	dropAppHtmlPreset('control-room');
	if (workspaceBackgroundSpecExists()) dropSpecPreset('control-room');
	drop(
		THEME_CSS,
		'banto-control-room.css の @import 除去',
		`@import './banto-control-room.css';\n`
	);
	removeFile('packages/theme/src/css/banto-control-room.css', 'banto-control-room.css 削除');
	removeFile('packages/theme/tests/control-room.test.ts', 'control-room.test.ts 削除');
	removeControlRoomZoomSpec();

	// --- 設定画面: プリセット選択肢 + スウォッチ ---
	// スウォッチは `preset.value === 'control-room'` と比べるので、union から外れると
	// 型が合わなくなる（TS2367）。素のスウォッチに戻す。
	dropListItem(
		SETTINGS_APPEARANCE,
		'プリセット選択肢から control-room 除去',
		`{ value: 'control-room', label: m['settings.presetControlRoom']() }`,
		'\t\t'
	);
	swapText(
		SETTINGS_APPEARANCE,
		'プリセットのスウォッチを素の形に戻す',
		`\t\t\t\t\t<!-- control-room: the swatch carries the preset itself (with a
					     data-theme, so the roles re-derive there) and shows its real colours. -->
					<span
						class="preset-preview"
						data-preset={preset.value}
						data-theme={preset.value === 'control-room' ? 'dark' : undefined}
						data-banto-preset={preset.value === 'control-room' ? 'control-room' : undefined}
						aria-hidden="true"
					></span>
`,
		`\t\t\t\t\t<span class="preset-preview" data-preset={preset.value} aria-hidden="true"></span>\n`
	);

	// --- コマンドパレット（残っている場合。パレットごと消えるときは対象ファイルが無く適用済み扱い） ---
	dropListItem(
		`${APP}/src/lib/commands.ts`,
		'コマンド theme.preset.controlRoom 除去',
		`{
			id: 'theme.preset.controlRoom',
			title: m['commandPalette.presetControlRoom'](),
			group: themeGroup,
			keywords: ['control room', 'control-room', 'preset'],
			run: () => settings.setThemePreset('control-room')
		}`,
		'\t\t'
	);

	// --- /theme-lab: プリセット切替（control-room が無ければ選択肢が 1 つになるので外す） ---
	drop(
		THEME_LAB,
		'theme-lab: プリセットの切替除去',
		`\t\t\t\t\t<div class="knob">
						<span id="theme-lab-preset-label">{m['themeLab.preset.label']()}</span>
						<SegmentedControl
							options={presetOptions}
							bind:value={preset}
							name="theme-lab-preset"
							labelledby="theme-lab-preset-label"
						/>
						<span class="hint">{m['themeLab.preset.hint']()}</span>
					</div>

`
	);
	drop(
		THEME_LAB,
		'theme-lab: presetOptions 除去',
		`\tconst presetOptions: SegmentedOption<LabPreset>[] = $derived([
		{ value: 'standard', label: m['themeLab.preset.standard']() },
		{ value: 'control-room', label: m['themeLab.preset.controlRoom']() }
	]);
`
	);
	// themeLab.test.ts: control-room の CSS を ?raw で読む describe と、その import
	drop(
		`${APP}/src/lib/themeLab.test.ts`,
		'themeLab.test: control-room の CSS import 除去',
		`import rawControlRoomCss from '../../../../packages/theme/src/css/banto-control-room.css?raw';\n`
	);
	drop(
		`${APP}/src/lib/themeLab.test.ts`,
		'themeLab.test: CONTROL_ROOM_* import 除去',
		`\tCONTROL_ROOM_CORNERS,\n\tCONTROL_ROOM_SELECTOR,\n`
	);
	// ドリフト注意: 下の describe だけが使っていた import。残ると lint（--max-warnings=0）が落ちる。
	drop(`${APP}/src/lib/themeLab.test.ts`, 'themeLab.test: labRadii import 除去', `\tlabRadii,\n`);
	cutEnd(
		`${APP}/src/lib/themeLab.test.ts`,
		'themeLab.test: control-room の describe 除去',
		`\n// control-room preset (Issue #1000): the corner variants`
	);
	// e2e/demo の theme-lab: control-room の 2 本と、glass との共用区画（glass→Standard の 3 本は残す）
	cutSharedThemeLabTests();
	cutRegion(
		THEME_LAB_SPEC,
		'e2e theme-lab: control-room の試験除去',
		`\n\n// control-room preset (Issue #1000): the lab scopes it`,
		`await expect(shellPlate).toHaveCSS('clip-path', /polygon/);\n});`
	);
	// visual: control-room の基準画像 5 本の区画（境界コメントから終端コメントまで）と、その PNG
	cutRegion(
		'e2e/visual/visual.spec.ts',
		'visual: control-room の 5 本除去',
		`\n\n// ---- control-room (asset boundary:`,
		`// ---- end control-room ----`
	);
	// 5 本が使う型（`Locator` と `Page` は control-room の区画の helper だけが使う。残ると lint の未使用警告）
	swapText(
		'e2e/visual/visual.spec.ts',
		'visual: Locator / Page 型の import 除去（control-room 専用）',
		`import { expect, test, type Locator, type Page } from '@playwright/test';`,
		`import { expect, test } from '@playwright/test';`
	);
	for (const name of CONTROL_ROOM_SNAPSHOTS) {
		removeFile(`e2e/visual/visual.spec.ts-snapshots/${name}`, `基準画像 ${name} 削除`);
	}
}

/**
 * コマンドパレット（Ctrl+K、M16）。remove-optional-assets.md「コマンドパレット」。
 * CommandPalette.svelte / commandPalette.svelte.ts / commands.ts を削除し、
 * (app)/+layout.svelte と Header.svelte からの参照を外す。
 */
function removeCommandPalette() {
	// layout: import・Ctrl+K・パレット描画
	drop(
		LAYOUT,
		'CommandPalette import 除去',
		`\timport CommandPalette from '#lib/components/CommandPalette.svelte';\n`
	);
	drop(
		LAYOUT,
		'commandPaletteStore import 除去',
		`\timport { commandPaletteStore } from '#lib/commandPalette.svelte.js';\n`
	);
	// #435 PR-11: Ctrl+K はアプリの shortcut dispatcher（`#lib/shortcuts.ts`）の command。
	// dispatcher 自体はページの command（ダッシュボードの Ctrl+S）のためにコアに残し、
	// パレットの command の登録と、その ownerLayer を探すための host だけを外す。
	swapText(
		LAYOUT,
		'shortcuts import からパレットの command を除去',
		`\timport { appShortcuts, commandPaletteCommand } from '#lib/shortcuts.js';\n`,
		`\timport { appShortcuts } from '#lib/shortcuts.js';\n`
	);
	cutRegion(
		LAYOUT,
		'Ctrl+K（パレットの command）の登録除去',
		`\t// Ctrl+K / Cmd+K (spec M16): a global toggle registered here (the app`,
		`\t\t\t])\n\t\t)\n\t);\n\n`
	);
	swapText(
		LAYOUT,
		'handleKeydown からパレット参照を除去',
		`\t\tif (event.key === 'Escape' && overlayOpen && !commandPaletteStore.open) {`,
		`\t\tif (event.key === 'Escape' && overlayOpen) {`
	);
	// 最近使った項目の所有者掃除（#258）: パレットと一緒に recentCommands.ts を消すため配線も外す。
	drop(
		LAYOUT,
		'recentCommands import 除去',
		`	import { watchRecentCommandOwner } from '#lib/recentCommands.js';
`
	);
	drop(
		LAYOUT,
		'パレット履歴の所有者掃除 $effect 除去',
		`	// Command palette history is per user (#258): dropped on a confirmed
	// \`none\`, and another owner's entry dropped once an owner is confirmed
	// (the same hygiene the controller does for the list view state). The
	// owner check on read is the safety boundary; this only avoids lingering.
	$effect(() => untrack(() => watchRecentCommandOwner(sessionController)));

`
	);
	drop(
		LAYOUT,
		'CommandPalette 描画除去',
		`{#if commandPaletteStore.open}\n` +
			`\t<!-- The host only lets the Ctrl+K command find the palette's dialog (its\n` +
			`\t     \`ownerLayer\`); \`display: contents\` keeps it out of the layout. -->\n` +
			`\t<div class="palette-host" bind:this={paletteHost}>\n\t\t<CommandPalette />\n\t</div>\n{/if}\n\n`
	);
	drop(LAYOUT, 'パレットの host の CSS 除去', `\t.palette-host {\n\t\tdisplay: contents;\n\t}\n\n`);

	// header: import・検索ピル/アイコンボタン
	drop(
		HEADER,
		'commandPaletteStore import 除去',
		`\timport { commandPaletteStore } from '#lib/commandPalette.svelte.js';\n`
	);
	drop(
		HEADER,
		'shortcuts import 除去（検索ピルの鍵帽の表示だけが使う）',
		`\timport { appShortcuts, COMMAND_PALETTE_SHORTCUT } from '#lib/shortcuts.js';\n`
	);
	drop(
		HEADER,
		'lucide から Search 除去',
		`		Search,
`
	);
	// キオスク表示（display-preset-plan.md D1-b）で検索ピルは `{#if !settings.kiosk}`
	// 分岐に入った。パレットを外すときは分岐ごと消し、`{:else}` 側（全画面ボタン）
	// だけを `{#if settings.kiosk}` として残す。
	swapText(
		HEADER,
		'検索ピル/コマンドパレット起動ボタン除去',
		`{#if !settings.kiosk}
		<button
			type="button"
			class="search-pill"
			title={m['shell.openCommandPalette']()}
			onclick={() => commandPaletteStore.show()}
		>
			<Search size={16} aria-hidden="true" />
			<span>{m['shell.searchPlaceholder']()}</span>
			<!-- The dispatcher's key, as the platform writes it (Ctrl+K / ⌘K, #435). -->
			<kbd>{appShortcuts.format(COMMAND_PALETTE_SHORTCUT)}</kbd>
		</button>
		<div class="search-icon-only">
			<IconButton
				label={showBar
					? m['shell.openCommandPaletteWithShortcut']({
							label: m['shell.openCommandPalette'](),
							shortcut: appShortcuts.format(COMMAND_PALETTE_SHORTCUT)
						})
					: m['shell.openCommandPalette']()}
				icon={Search}
				onclick={() => commandPaletteStore.show()}
			/>
		</div>
	{:else}
`,
		`{#if settings.kiosk}
`
	);

	cutEveryMarked(HEADER, '検索ピルとアイコンボタンの CSS 除去', 'commandPalette', 1);

	// 「標準の文言で開き直す」コマンド（ADR-0044 決定 9）の試験。URL での指定は残る。
	cutEveryMarked(
		'e2e/visual/message-overrides-edit.spec.ts',
		'message-overrides-edit.spec: 検索欄のコマンドの試験を除去',
		'commandPalette',
		1
	);
	// 「試し表示を終了」コマンド（ADR-0044「試し表示」）の試験。帯の「終了」ボタンは残る。
	cutEveryMarked(
		'e2e/visual/message-trial.spec.ts',
		'message-trial.spec: 検索欄のコマンドの試験を除去',
		'commandPalette',
		1
	);

	cutEveryMarked(
		'e2e/tests-public-viewer/public-viewer.spec.ts',
		'public-viewer.spec: パレットの確認を除去',
		'commandPalette',
		1
	);
	cutEveryMarked(
		'e2e/visual/visual.spec.ts',
		'visual.spec: パレットの撮影を除去',
		'commandPalette',
		1
	);
	// パレットを開く・検索の枠（パレットの入口）を見る試験（#1379）。
	cutEveryMarked(
		'e2e/visual/launcher.spec.ts',
		'launcher.spec: パレットの試験を除去',
		'commandPalette',
		1
	);
	cutEveryMarked(
		'e2e/visual/menubar.spec.ts',
		'menubar.spec: パレットのボタンの確認を除去',
		'commandPalette',
		1
	);
	cutEveryMarked(
		'e2e/visual/reflow-200.spec.ts',
		'reflow-200.spec: 検索の枠の試験を除去',
		'commandPalette',
		1
	);
	removeFile(`${APP}/src/lib/components/CommandPalette.svelte`, 'CommandPalette.svelte 削除');
	removeFile(`${APP}/src/lib/commandPalette.svelte.ts`, 'commandPalette.svelte.ts 削除');
	removeFile(`${APP}/src/lib/commands.ts`, 'commands.ts 削除');
	removeFile(`${APP}/src/lib/commands.test.ts`, 'commands.test.ts 削除');
	// レコード検索（#711）: パレット専用。最近開いたレコードの記録（resource/recentRecords.ts）と
	// recordTitle は ResourceDetail が使う core 側なので残す。
	removeFile(`${APP}/src/lib/recordSearch.ts`, 'recordSearch.ts 削除');
	removeFile(`${APP}/src/lib/recordSearch.test.ts`, 'recordSearch.test.ts 削除');
	removeFile(`${APP}/src/lib/recentCommands.ts`, 'recentCommands.ts 削除');
	removeFile(`${APP}/src/lib/recentCommands.test.ts`, 'recentCommands.test.ts 削除');
}

/** items も同じ適用で外すか（main が選択から設定する。removeAttachmentsRestModImports 参照）。 */
let removingItems = false;

/**
 * rest/*.rs は `use super::*` で mod.rs の import を使う。`rest/attachments.rs` だけが
 * 使っていた import は、残すと unused import 警告になり、派生アプリの
 * `-D warnings` ビルドが落ちるので一緒に外す。items も同じ適用で外す（display）ときは、
 * items 側の `removeItemsFromRestModImports()` が同じ行を（より広く）消す。先にここで
 * 消すとそちらのアンカーが無くなって失敗するので、何もしない。
 */
function removeAttachmentsRestModImports() {
	if (removingItems) return;
	drop(REST_MOD, 'rest: use axum::body::Bytes 除去', `use axum::body::Bytes;\n`);
	swapText(
		REST_MOD,
		'rest: axum::extract から Query 除去',
		`use axum::extract::{Path, Query, State};`,
		`use axum::extract::{Path, State};`
	);
	drop(REST_MOD, 'rest: use axum::response::Response 除去', `use axum::response::Response;\n`);
	swapText(
		REST_MOD,
		'rest: banto_core から BantoError 除去',
		`use banto_core::{BantoError, ListParams, ListResult};`,
		`use banto_core::{ListParams, ListResult};`
	);
	drop(REST_MOD, 'rest: use serde::Deserialize 除去', `use serde::Deserialize;\n`);
}

/**
 * 添付の PDF を画面の中で開く部品（#1355）。添付と PDF の表示の両方が要るので、どちらの remover も消す。
 * 両方を同じ実行で外すときの 2 回目と、片方を先に外したコピーでは、既に無いので何もしない
 * （`--strict` でも失敗させない。`removeControlRoomZoomSpec` と同じ扱い）。
 */
function removeAttachmentPdfFiles() {
	for (const rel of ATTACHMENT_PDF_FILES)
		if (fs.existsSync(path.join(repoRoot, rel))) removeFile(rel, `${path.basename(rel)} 削除`);
}

/**
 * items の詳細の下のパネル（添付・コメント）を 1 つ外す。パネルは 1 つの snippet（詳細ページの `after`、
 * 一覧のドロワーの `detailAfter`）の中に、資産ごとの `<!-- [scaffold:<tag>] -->` の印で並ぶ。
 * 自分の領域を消し、**snippet が空になったら snippet ごと消す**（最後のパネルを外した remover が消す。
 * どの順で外しても同じ結果になる）。`<ResourceDetail>` の中身が無くなったら自己終了タグにする。
 * どれも同じ 1 回の編集で行う（`--dry-run` は編集を積み重ねずに各編集を元のファイルへ当てるので、
 * 段に分けると後の段が見つからない）。
 */
function cutItemPanel(rel, label, tag, snippet) {
	const mark = `<!-- \\[scaffold:${tag}\\]`;
	const region = new RegExp(`\\n[\\t ]*${mark} begin -->[\\s\\S]*?${mark} end -->`, 'g');
	const empty = new RegExp(`\\n[\\t ]*\\{#snippet ${snippet}\\(panel\\)\\}\\s*\\{/snippet\\}`);
	editRemoval(rel, label, (s) => {
		const found = s.match(region)?.length ?? 0;
		if (found === 0) return null;
		if (found !== 1) return undefined;
		return s
			.replace(region, '')
			.replace(empty, '')
			.replace(/(<ResourceDetail\b[^<>\n]*[^<>\n/])>\n[\t ]*<\/ResourceDetail>/, '$1 />');
	});
}

/**
 * 添付ファイル（`@banto/attachments` + items 添付デモ、M20）。remove-optional-assets.md「添付ファイル機能」。
 * remove-optional-assets.md の 6 ステップ順（依存の少ない順）で外す。src-tauri（lib.rs / Cargo）は
 * 非コンパイル・コードレビュー担保。rest/tests.rs（`cargo test` 対象）も併せて
 * 更新し、全プリセットで `cargo test` が緑になるようにする。
 */
function removeAttachments() {
	// (1) フロント: items/[id] の薄いルートと items の一覧（#591 のドロワー）にある AttachmentsPanel の
	// 配線と import。どちらも `[scaffold:attachments]` の印で挟んである（ADR-0030 §9）。パネルは
	// コメントと同じ snippet の中に並ぶので、`cutItemPanel` で外す。
	cutMarked(ITEM_EDIT, 'AttachmentsPanel import 除去', 'attachments', '\t');
	cutItemPanel(ITEM_EDIT, 'AttachmentsPanel（after snippet）除去', 'attachments', 'after');
	cutMarked(ITEMS, 'items 一覧の添付パネル import 除去', 'attachments', '\t');
	cutItemPanel(
		ITEMS,
		'items 一覧のドロワーの添付パネル（detailAfter snippet）除去',
		'attachments',
		'detailAfter'
	);
	// items の resource 定義（#714 F2）: `file` 欄と、その欄だけが使う 3 つの import。
	// 欄の前のカンマごと消す（最後の要素になるので、残すと prettier の整形とずれる）。
	const ITEMS_RESOURCE = `${APP}/src/lib/banto/resources/items.ts`;
	cutMarked(ITEMS_RESOURCE, 'items 資産定義の添付 import 除去', 'attachments');
	cutRegion(
		ITEMS_RESOURCE,
		'items 資産定義の file 欄（添付）除去',
		',\n\t\t// [scaffold:attachments] begin',
		'// [scaffold:attachments] end'
	);
	removeFile(`${APP}/src/routes/(app)/items/ItemAttachments.svelte`, 'ItemAttachments.svelte 削除');
	removeAttachmentPdfFiles();

	// (2) フロント: アプリ側クライアント/アダプタ
	removeFile(`${APP}/src/lib/banto/attachmentsClient.ts`, 'attachmentsClient.ts 削除');
	removeFile(`${APP}/src/lib/banto/attachmentsAdmin.ts`, 'attachmentsAdmin.ts 削除');
	removeFile(`${APP}/src/lib/banto/attachmentsAdmin.test.ts`, 'attachmentsAdmin.test.ts 削除');
	removeFile(`${APP}/src/lib/banto/attachmentsMessages.ts`, 'attachmentsMessages.ts 削除');
	removeFile(
		`${APP}/src/lib/banto/attachmentsMessages.test.ts`,
		'attachmentsMessages.test.ts 削除'
	);
	removeFile(
		'e2e/visual/attachments-messages.spec.ts',
		'e2e/visual/attachments-messages.spec.ts 削除'
	);
	for (const rel of [MSG_JA, MSG_EN])
		removeMessageKeys(rel, `${path.basename(rel)}: attachments.* キー除去`, ['attachments']);

	// (3) バックエンド: REST ルータ + items からの delete_for_record / 依存
	//   rest/mod.rs
	cutRegion(
		REST_MOD,
		'rest: Route table の attachments 行除去（doc）',
		'//! | POST   | `/api/attachments/list`',
		'//! | DELETE | `/api/attachments/{id}` | -              | 204 (editor+)           |'
	);
	drop(
		REST_MOD,
		'rest: banto_attachments use 除去',
		`use banto_attachments::{AttachmentMeta, AttachmentsService, NewAttachment, MAX_ATTACHMENT_BYTES};\n`
	);
	drop(REST_MOD, 'rest: mod attachments 除去', `mod attachments;\n`);
	drop(REST_MOD, 'rest: use attachments_router 除去', `use attachments::attachments_router;\n`);
	// mod を消したら実体も消す。残すと、下で消す crate::attachment_wiring を参照する
	// コンパイル対象外の孤児ファイルになる。
	removeFile(`${APP}/core/src/rest/attachments.rs`, 'rest/attachments.rs 削除');
	removeAttachmentsRestModImports();
	cutRegion(
		REST_MOD,
		'rest: ATTACHMENT_BODY_LIMIT_SLACK_BYTES 除去',
		'/// Slack added on top of `banto_attachments::MAX_ATTACHMENT_BYTES` for',
		'const ATTACHMENT_BODY_LIMIT_SLACK_BYTES: usize = 1024 * 1024;'
	);
	drop(
		REST_MOD,
		'rest: Services 構造体の attachments フィールド除去',
		`    pub attachments: AttachmentsService,\n`
	);
	// api_router 冒頭の `let Services { … } = services;` destructure から
	// attachments を外す（M-13 で位置引数→構造体化）。backup と、コアなので
	// 残る system_info に挟んで一意指定する（8スペースの裸 `attachments,` を
	// より深いインデント行の部分文字列として拾わないため。lib.rs の AppState
	// リテラルと同じ配慮）。
	swapText(
		REST_MOD,
		'rest: api_router destructure の attachments 除去',
		`        backup,\n        attachments,\n        system_info,`,
		`        backup,\n        system_info,`
	);
	drop(
		REST_MOD,
		'rest: items_router への attachments 引数除去',
		`            attachments.clone(),\n`
	);
	drop(
		REST_MOD,
		'rest: attachments_router の合流除去',
		`        .merge(attachments_router(
            attachments,
            crate::attachment_wiring::AttachmentParents::new(items, resources),
            audit,
            auth.clone(),
            events,
        ))
`
	);
	// `Services.resources` は添付の親の判定（AttachmentParents、Issue #1129）だけが読む。
	// 欄そのものはコア（`AppResources`）なので残し、destructure では捨てる
	// （束縛を残すと unused variable で `-D warnings` が落ちる）。
	swapText(
		REST_MOD,
		'rest: api_router destructure の resources を読み捨てに',
		`        metrics,\n        resources,\n    } = services;`,
		`        metrics,\n        resources: _,\n    } = services;`
	);
	editFile(REST_MOD, 'rest: 添付除去後に items_router の clone を外す', (s) => {
		// display の再実行では items_router 自体を既に除去している。
		if (!s.includes('items_router(')) return args.strict ? undefined : null;
		return swap(s, `            items.clone(),\n`, `            items,\n`);
	});
	//   rest/items.rs（ItemsWriteState.attachments / 両 fn の引数 / delete_for_record）
	drop(
		REST_ITEMS,
		'rest/items: attachments フィールド/引数除去',
		`    attachments: AttachmentsService,\n`
	);
	drop(REST_ITEMS, 'rest/items: attachments 実引数除去', `        attachments,\n`);
	cutRegion(
		REST_ITEMS,
		'rest/items: items_delete の delete_for_record 除去',
		`    // M20 unit C demo wiring (attachments-plan §3.8): sweep up any attachments left`,
		`        None => crate::attachment_wiring::sweep_item_attachments(&state.attachments, id).await,\n    };`
	);
	// display の再実行では rest/items.rs 自体が削除済みなので editFile が
	// 適用済みとして扱う。残る lib.rs ではコマンド区画だけが消えるため、下でガードする。
	swapText(
		REST_ITEMS,
		'rest/items: items_delete の添付 sweep を None に',
		`let detail = crate::items::item_delete_detail(&deleted.item, sweep);`,
		`let detail = crate::items::item_delete_detail(&deleted.item, None);`
	);
	//   一括削除（#713）の添付の掃除も同じく外す（detail の sweep は None に）。
	cutRegion(
		REST_ITEMS,
		'rest/items: items_bulk_delete の添付 sweep 除去',
		`    // Bulk twin of the items_delete sweep (attachments-plan §3.8): remove the`,
		`            crate::attachment_wiring::sweep_items_attachments(&state.attachments, &deleted.ids)\n                .await\n        }\n    };`
	);
	swapText(
		REST_ITEMS,
		'rest/items: items_bulk_delete の添付 sweep を None に',
		`crate::items::item_bulk_delete_detail(&target, &deleted.ids, sweep);`,
		`crate::items::item_bulk_delete_detail(&target, &deleted.ids, None);`
	);
	//   core の共通部品（item 削除の掃除 + 監査 detail。REST/Tauri の両方から使う）
	drop(CORE_LIB, 'core/lib.rs: pub mod attachment_wiring 除去', `pub mod attachment_wiring;\n`);
	removeFile(`${APP}/core/src/attachment_wiring.rs`, 'core/src/attachment_wiring.rs 削除');
	//   ごみ箱の配線（Issue #1361）: 完全に消すときの添付の片付け（use・片付けの関数・TrashParts の
	//   フィールド・片付けの一覧の 4 か所）と、両サーバー・試験が TrashParts へ渡す添付のサービス。
	//   添付を外したアプリの「完全に消す」は、ごみ箱の行だけを消す（片付けるものが無い）。
	cutEveryMarked(TRASH_WIRING, 'trash_wiring: 添付の片付け除去', 'attachments', 4);
	cutEveryMarked(
		REST_TRASH_TESTS,
		'rest/tests/trash: TrashParts の attachments 除去',
		'attachments',
		1
	);
	cutMarked(
		BANTO_SERVE,
		'banto-serve: TrashParts の attachments 除去',
		'attachments',
		'            '
	);
	cutMarked(LIB_RS, 'lib.rs: TrashParts の attachments 除去', 'attachments', '                ');
	cutMarked(
		TAURI_TESTS,
		'tests.rs: trash_for_tests の attachments 除去',
		'attachments',
		'        '
	);
	//   コメントの試験（Issue #1365）が TrashParts と items_router へ渡す添付のサービス。
	//   コメントを先に外していれば、ファイルごと無い（editFile が適用済みとして扱う）。
	cutEveryMarked(
		COMMENT_CLEANUP_TESTS,
		'comment_wiring/cleanup_tests: TrashParts の attachments 除去',
		'attachments',
		1
	);
	cutEveryMarked(
		REST_COMMENTS_TESTS,
		'rest/tests/comments: TrashParts・items_router の attachments 除去',
		'attachments',
		2
	);
	//   添付のファイルを実際に消す試験（items と添付の両方を使う）。
	drop(
		CORE_LIB,
		'core/lib.rs: mod trash_wiring_tests 除去',
		`#[cfg(test)]\nmod trash_wiring_tests;\n`
	);
	removeFile(`${APP}/core/src/trash_wiring_tests.rs`, 'core/src/trash_wiring_tests.rs 削除');
	// CI は --test pg_attachments を指定するため、ターゲット自体は残す。
	cutEnd(
		`${APP}/core/tests/pg_attachments.rs`,
		'pg_attachments: 添付専用の PostgreSQL 試験を除去',
		'//! Issue #208: attachment storage on PostgreSQL is per database'
	);
	swapText(
		`${APP}/core/src/pg_restore_target/restore.rs`,
		'添付なしの構成では添付を含む隔離復元を拒否',
		`    let url = format!("postgres://127.0.0.1:{}/{}", target.port, target.database);
    banto_attachments::base_dir_for_target(&url, true, Some(root))
        .map_err(|_| "復元先の添付フォルダーを決定できません")`,
		`    let _ = (target, root);
    Err("添付を含むバックアップはこの構成で復元できません")`
	);
	//   startup.rs（Issue #1162）: バックアップへ渡す添付フォルダ。両エントリ（banto-serve・
	//   src-tauri）と rest/tests.rs はこの関数を呼ぶだけなので、ここを `None` にすれば、
	//   バックアップは今までどおり DB だけになる（crate への参照もここ 1 か所）。
	swapText(
		CORE_STARTUP,
		'startup: sqlite_attachments_dir を None に',
		`    Some(banto_attachments::sqlite_base_dir(db_path))\n`,
		`    let _ = db_path;\n    None\n`
	);
	//   添付つきのバックアップ/リストアの往復テスト（実 AttachmentsService を使う）
	removeFile(
		`${APP}/core/tests/backup_attachments_sqlite.rs`,
		'core/tests/backup_attachments_sqlite.rs 削除'
	);
	//   rest/tests.rs（cargo test 対象。api_router の attachments 引数除去に追随）
	removeAttachmentsFromRestTests();
	//   添付の点検（#1333）: サブコマンド・モジュール・実プロセスの試験
	drop(CORE_LIB, 'core/lib.rs: pub mod attachment_check 除去', `pub mod attachment_check;\n`);
	removeFile(`${APP}/core/src/attachment_check.rs`, 'core/src/attachment_check.rs 削除');
	removeFile(
		`${APP}/core/tests/banto_serve_check_attachments.rs`,
		'core/tests/banto_serve_check_attachments.rs 削除'
	);
	cutEveryMarked(BANTO_SERVE, 'banto-serve: check-attachments 除去', 'attachments-check', 2);
	cutRegion(
		BANTO_SERVE,
		'banto-serve: check-attachments の doc 除去',
		'//! ## Checking the attachments',
		'//! start does. Details: `admin_template_core::attachment_check` (Issue #1333).\n//!\n'
	);
	drop(
		BANTO_SERVE,
		'banto-serve: check-attachments の USAGE 除去',
		`  banto-serve check-attachments
      BANTO_DB の DB と添付ファイルの食い違いを数えて id を表示します。読み取りだけで、何も変えません。
      終了コード: 0 = 食い違い無し、1 = 点検できない、2 = 引数の誤り、3 = 食い違いあり。
`
	);
	//   banto-serve.rs（AttachmentsService の構築 + api_router 実引数）
	drop(
		BANTO_SERVE,
		'banto-serve: AttachmentsService use 除去',
		`use banto_attachments::AttachmentsService;\n`
	);
	cutRegion(
		BANTO_SERVE,
		'banto-serve: AttachmentsService 構築除去',
		`    // M20 attachments (spec docs/design/attachments-plan.md §3.3): base_dir is the`,
		`    let attachments = AttachmentsService::new(db.clone(), attachments_base_dir);`
	);
	swapText(
		BANTO_SERVE,
		'banto-serve: PostgreSQL のバックアップは添付なしで残す',
		`                attachments: pg_backup_attachments,`,
		`                attachments: None,`
	);
	swapText(
		BANTO_SERVE,
		'banto-serve: Services リテラルから attachments 除去',
		`        backup,\n        attachments,\n        system_info,`,
		`        backup,\n        system_info,`
	);

	// (4) 依存: @banto/attachments + crates/banto-attachments を workspace から外す
	removeAppDep('@banto/attachments');
	drop(
		WS_CARGO,
		'workspace: members から banto-attachments 除去',
		`  "crates/banto-attachments",\n`
	);
	drop(
		WS_CARGO,
		'workspace: dependencies から banto-attachments 除去',
		`banto-attachments = { path = "crates/banto-attachments" }\n`
	);
	cutRegion(
		CORE_CARGO,
		'core: banto-attachments 依存除去',
		'# M20 attachments (spec docs/design/attachments-plan.md §3.1, unit B): `rest.rs`',
		'banto-attachments = { workspace = true }'
	);
	// postgres feature（V2 PR2）は banto-attachments/postgres を含む。依存を外した
	// 以上この参照も消さないと `feature includes banto-attachments/postgres, but
	// banto-attachments is not a dependency` で cargo が manifest 解析に失敗する。
	drop(
		CORE_CARGO,
		'core: postgres feature の banto-attachments 参照除去',
		`  "banto-attachments/postgres",\n`
	);
	cutRegion(
		TAURI_CARGO,
		'src-tauri: banto-attachments 依存除去',
		'# M20 attachments (spec docs/design/attachments-plan.md §3.1, unit B): `AppState`',
		'banto-attachments = { workspace = true }'
	);
	removeDir('crates/banto-attachments', 'crates/banto-attachments 削除');

	// (5) マイグレーション（他テーブルから参照されないため単独で外せる）。
	//     V2 で SQLite/Postgres の2系統に分かれたため両方から削除する。
	//     表と重複検出用の索引を、従来の組と参加の組から一緒に外す（#1297）。
	for (const dialect of ['sqlite', 'postgres']) {
		for (const migration of [
			`migrations-${dialect}/0006_attachments.sql`,
			`migrations-${dialect}/0021_attachments_sha256.sql`,
			`migrations-joiner-${dialect}/0005_attachments.sql`,
			`migrations-joiner-${dialect}/0010_attachments_sha256.sql`
		]) {
			removeFile(`${APP}/core/${migration}`, `${migration} 削除`);
		}
	}
	//     参加の組の試験（core/src/joiner_set_tests.rs）の、添付の表を使う部分。
	cutEveryMarked(CORE_JOINER_TESTS, 'core: 参加の組の試験の添付の部分を除去', 'attachments', 1);
	//     一致の検査が比べる表の一覧（「どの任意の機能が有効か」を知る唯一の所）からも外す。
	//     検査と、その単体テスト（scripts/migration-sets.test.mjs）の両方がこの一覧を読む。
	cutEveryMarked(MIGRATION_SETS, 'verify: 土台の表の一覧から添付の表を除去', 'attachments', 1);

	// (6) アーキテクチャ検査（pnpm verify:architecture）の attachments 参照を外す。
	//     rule 8 の DUAL_PATH/REST_READ/TAURI_READ/DESKTOP_ONLY と rule 9 の
	//     NewAttachment 検査（削除済みクレートを read するとクラッシュ）を除去。
	removeAttachmentsFromVerifyArch();

	// src-tauri lib.rs（非コンパイル・コードレビュー担保）
	removeAttachmentsFromLibRs();
}

/**
 * rest/tests.rs（`admin-template-core` の `cargo test` 対象）から attachments を外す。
 * `api_router` から attachments 引数が消えるのに追随しないと、削除済みクレート
 * `banto_attachments` を参照するテストがコンパイルできず `cargo test` が赤くなる。
 * 除去箇所は次のとおり（M20 ブロックは crate ごと消えるので丸ごと・他は false positive）:
 *   (a) M20 attachments テストブロック（独自の実サービス+tempdir）を章マーカー間で。
 *   (b) `unused_attachments_service` ヘルパ + doc コメント。
 *   (c) 各ルータビルダの `unused_attachments_service(...)` 宣言（6箇所）。
 *   (d) backup ヘルパ（M17 テストで生存）の実 `AttachmentsService::new(...)` 宣言。
 *   (e) 各ルータヘルパの `Services { … }` リテラルの `attachments,`（backup, と system_info, の間、全て8スペース）。
 * `PathBuf` import は `unused_backup_service` が使うため残す。
 */
function removeAttachmentsFromRestTests() {
	// (a) M20 テストブロックを章マーカー間で丸ごと削除（他の attachments, 参照より
	//     先に消すことで、残る api_router 実引数がビルダの分だけになる）。
	//     かつては `cutEnd`（マーカーから EOF まで）だったが、M20 章の**後ろ**に
	//     追記された章（Issue #189 の 閲覧公開スイート）まで巻き添えで消していた。
	//     終端マーカーを置いて範囲を閉じる（tests.rs の該当コメント参照）。
	cutRegion(
		REST_TESTS,
		'rest/tests: M20 attachments テストブロック除去',
		'\n\n// --- M20: attachments',
		'// Keep any new section strictly outside the pair.'
	);
	// (b) unused_attachments_service ヘルパ + doc コメント（直前の空行ごと）を除去。
	drop(
		REST_TESTS,
		'rest/tests: unused_attachments_service ヘルパ除去',
		`\n/// An \`AttachmentsService\` for router helpers that never exercise\n/// \`/api/attachments/*\` - same "never actually written to" reasoning as\n/// [\`unused_backup_service\`]. Tests that DO exercise attachments use\n/// [\`router_with_role_tokens_and_attachments\`] instead, which points at\n/// a real, writable temp directory.\nfn unused_attachments_service(db: banto_storage::Db) -> AttachmentsService {\n    AttachmentsService::new(db, PathBuf::from("unused-in-tests").join("attachments"))\n}\n`
	);
	// (c) ビルダの unused_attachments_service 宣言（6箇所を dropBlock が一括除去）。
	drop(
		REST_TESTS,
		'rest/tests: unused_attachments_service 宣言除去',
		`    let attachments = unused_attachments_service(pool.clone());\n`
	);
	drop(
		REST_TESTS,
		'rest/tests: 機械トークンの items 連携テストの添付を除去',
		`            unused_attachments_service(db.clone()),\n`
	);
	// (d) backup ヘルパの実 AttachmentsService 宣言（M17 テストで生き残るヘルパ内）。
	drop(
		REST_TESTS,
		'rest/tests: backup ヘルパの添付親 fixture 除去',
		`    // The template accepts attachments only for existing items. These IDs
    // are used by the attachment routes below; other tests use returned IDs.
    for id in [1_i64, 7, 42] {
        sqlx::query("INSERT INTO items (id, name, price, stock, updated_at) VALUES (?, ?, 1, 1, '2026-11-15')")
            .bind(id)
            .bind(format!("fixture item {id}"))
            .execute(&pool)
            .await
            .expect("seed attachment parent");
    }
`
	);
	drop(
		REST_TESTS,
		'rest/tests: backup ヘルパの実 attachments 宣言除去',
		`    let attachments = AttachmentsService::new(db.clone(), dir.path().join("attachments"));\n`
	);
	// (e) 各ルータヘルパの `Services { … }` リテラル（M-13 で位置引数→構造体化）から
	//     attachments フィールドを除去。全リテラルが 8スペース field 一段で揃うので、
	//     backup と（コアなので残る）system_info に挟んで前後行込みで一意指定する
	//     一つの swap で足りる（swap は全出現を置換）。深いインデント行の部分文字列
	//     として拾わないための前後行アンカーでもある。
	swapText(
		REST_TESTS,
		'rest/tests: Services リテラルから attachments 除去',
		`        backup,\n        attachments,\n        system_info,`,
		`        backup,\n        system_info,`
	);
}

/**
 * 帳票デモ（`@banto/report` + 日報デモ、M19）。remove-optional-assets.md「帳票デモ」。
 * DB/バックエンド配線を持たない最小デモなので、items 一覧の日報ボタン（`actions` snippet）・
 * ルート/ライブラリ・@banto/report 依存 + print CSS だけで外せる。
 */
function removeReport() {
	// items の一覧の薄いルート（ADR-0030 段 4）: import と `actions` snippet の 2 か所を
	// `[scaffold:report]` の印で挟んである。別々の区間なので 2 回の削除で外す
	// （どちらも元のファイルに対して単独で当たるので、--dry-run でも 2 回目が見つかる）。
	// `actions` を消すと ResourceListPage は追加の操作を描かず、ルートは部品の呼び出しだけになる
	// （CSV 取込は段 5 で部品の `csv.import` へ移った）。
	cutMarked(ITEMS, 'items 一覧の日報の import 除去', 'report', '\t');
	cutRegion(
		ITEMS,
		'items 一覧の日報ボタン（actions snippet）除去',
		`\t<!-- [scaffold:report] begin -->`,
		// 開始は行頭から（前の行の改行を残し、次の区画が開きタグの行に繋がらないようにする）。
		`<!-- [scaffold:report] end -->\n`
	);
	removeDir(`${APP}/src/routes/(app)/items/report`, 'items/report ルート削除');
	removeDir(`${APP}/src/lib/banto/reports`, 'lib/banto/reports 削除');
	for (const rel of [MSG_JA, MSG_EN])
		removeMessageKeys(rel, `${path.basename(rel)}: report.* キー除去`, ['report']);
	removeFile('e2e/visual/report-messages.spec.ts', 'e2e/visual/report-messages.spec.ts 削除');
	cutMarked(
		'e2e/visual/document-title.spec.ts',
		'document-title.spec: 日報への移動を除去',
		'report',
		'\t'
	);
	drop(
		APP_CSS,
		'app.css: @banto/report/print.css の @import 除去',
		`@import '@banto/report/print.css';\n`
	);
	cutRegion(
		APP_CSS,
		'app.css: 帳票用 @media print ブロック除去',
		`@media print {\n\tbody.banto-report-active`,
		`\tbody.banto-report-active .shell main {\n\t\tpadding: 0;\n\t}\n}`
	);
	removeAppDep('@banto/report');
}

// --- verify-architecture.mjs helper -----------------------------------------

function removeAttachmentsFromVerifyArch() {
	// rule 1: サービス層検査の対象ディレクトリ（削除済みでも walk は無害だが明示的に外す）
	drop(
		VERIFY_ARCH,
		'verify: 対象ディレクトリから banto-attachments/src 除去',
		`\t\t'crates/banto-attachments/src',\n`
	);
	// rule 8: 両経路対称マニフェストの attachments エントリ
	drop(
		VERIFY_ARCH,
		'verify: DUAL_PATH の attachments_upload 除去',
		`\t\t{ tauri: 'attachments_upload', rest: 'POST /api/attachments', role: 'Editor' },\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: DUAL_PATH の attachments_delete 除去',
		`\t\t{ tauri: 'attachments_delete', rest: 'DELETE /api/attachments/{id}', role: 'Editor' }\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: DESKTOP_ONLY の attachments_open_folder 除去',
		`\t\t'attachments_open_folder',\n`
	);
	drop(VERIFY_ARCH, 'verify: TAURI_READ の attachments_list 除去', `\t\t'attachments_list',\n`);
	drop(
		VERIFY_ARCH,
		'verify: TAURI_READ の attachments_read_body 除去',
		`\t\t'attachments_read_body',\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: TAURI_READ の attachments_read_thumbnail 除去',
		`\t\t'attachments_read_thumbnail',\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: REST_READ の attachments download 除去',
		`\t\t'GET /api/attachments/{id}/download',\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: REST_READ の attachments thumbnail 除去',
		`\t\t'GET /api/attachments/{id}/thumbnail',\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: REST_READ の attachments list 除去',
		`\t\t'POST /api/attachments/list'\n`
	);
	// rule 9: NewAttachment の mime 検査（削除済みクレートを read するのでブロックごと外す）
	cutRegion(
		VERIFY_ARCH,
		'verify: rule9 の NewAttachment mime 検査除去',
		'\t// A) `NewAttachment` は mime フィールドを持たない。',
		"'NewAttachment に mime フィールド — クライアント申告 MIME は受け取らない（§6、判定は detect_mime のマジックバイトのみ）'\n\t\t);"
	);
}

// --- src-tauri lib.rs helpers（非コンパイル・コードレビュー担保） -----------

function removeAttachmentsFromLibRs() {
	drop(
		LIB_RS,
		'lib.rs: banto_attachments use 除去',
		`use banto_attachments::{AttachmentMeta, AttachmentsService, NewAttachment};\n`
	);
	drop(
		LIB_RS,
		'lib.rs: attachment_wiring use 除去',
		`use admin_template_core::attachment_wiring::{attachment_audit_detail, sweep_item_attachments};\n`
	);
	cutRegion(
		LIB_RS,
		'lib.rs: AppState の attachments/attachments_dir フィールド除去',
		`    /// File/image attachments (spec \`docs/design/attachments-plan.md\` §3, M20 unit`,
		`    attachments_dir: PathBuf,`
	);
	cutRegion(
		LIB_RS,
		'lib.rs: items_delete の delete_for_record 除去',
		`    // M20 unit C demo wiring (spec docs/design/attachments-plan.md §3.8): sweep up`,
		`        None => sweep_item_attachments(&state.attachments, id).await,\n    };`
	);
	// 添付を外しても削除した item の値は監査 detail に残す。
	editFile(LIB_RS, 'lib.rs: items_delete の添付 sweep を None に', (s) => {
		// display の再実行では items コマンド自体が既に消えている。
		if (!s.includes('async fn items_delete_body(')) return args.strict ? undefined : null;
		return swap(
			s,
			`admin_template_core::items::item_delete_detail(&deleted.item, sweep);`,
			`admin_template_core::items::item_delete_detail(&deleted.item, None);`
		);
	});
	//   一括削除（#713）の添付の掃除も同じく外す。
	cutRegion(
		LIB_RS,
		'lib.rs: items_bulk_delete の添付 sweep 除去',
		`    // Bulk twin of the items_delete sweep (spec docs/design/attachments-plan.md §3.8):`,
		`            admin_template_core::attachment_wiring::sweep_items_attachments(\n                &state.attachments,\n                &deleted.ids,\n            )\n            .await\n        }\n    };`
	);
	editFile(LIB_RS, 'lib.rs: items_bulk_delete の添付 sweep を None に', (s) => {
		// display の再実行では items コマンド自体が既に消えている。
		if (!s.includes('async fn items_bulk_delete_body(')) return args.strict ? undefined : null;
		return swap(
			s,
			`admin_template_core::items::item_bulk_delete_detail(&target, &deleted.ids, sweep);`,
			`admin_template_core::items::item_bulk_delete_detail(&target, &deleted.ids, None);`
		);
	});
	drop(
		LIB_RS,
		'lib.rs: start_embedded_server の attachments 引数除去',
		`    attachments: AttachmentsService,\n`
	);
	// start_embedded_server 内 `let services = Services { … };` リテラルの
	// attachments フィールド（8スペースの裸 `attachments,`、M-13 で位置引数→構造体化）。
	// 16スペースの AppState リテラル行の部分文字列にならないよう前後行込みで指定する
	// （backup, と、コアなので残る system_info, の間）。
	swapText(
		LIB_RS,
		'lib.rs: Services リテラルから attachments 除去',
		`        backup,\n        attachments,\n        system_info,`,
		`        backup,\n        system_info,`
	);
	drop(
		LIB_RS,
		'lib.rs: server_apply の attachments 実引数除去',
		`                state.attachments.clone(),\n`
	);
	drop(
		LIB_RS,
		'lib.rs: setup の attachments 実引数除去',
		`                    attachments.clone(),\n`
	);
	cutRegion(
		LIB_RS,
		'lib.rs: AppState 構築の attachments 除去',
		`            // M20 attachments (spec docs/design/attachments-plan.md §3.3): same`,
		`            let attachments = AttachmentsService::new(db.clone(), attachments_dir.clone());`
	);
	drop(
		LIB_RS,
		'lib.rs: AppState 構築リテラルの attachments/attachments_dir 除去',
		`                attachments,\n                attachments_dir,\n`
	);
	cutRegion(
		LIB_RS,
		'lib.rs: attachments コマンド一式除去',
		`// --- M20: attachments --------------------------------------------------------`,
		`    #[cfg(not(target_os = "windows"))]\n    {\n        Ok(OpenFolderResult {\n            opened: false,\n            path,\n        })\n    }\n}`
	);
	drop(
		LIB_RS,
		'lib.rs: invoke_handler の attachments コマンド登録除去',
		`            attachments_list,\n            attachments_read_thumbnail,\n            attachments_read_body,\n            attachments_upload,\n            attachments_delete,\n            attachments_open_folder,\n`
	);
	cutRegion(
		TAURI_TESTS,
		'tests.rs: test app_state の attachments 除去',
		`        attachments: AttachmentsService::new(
            pool,`,
		`        attachments_dir: PathBuf::from("unused-in-tests").join("attachments"),`
	);
	drop(
		TAURI_TESTS,
		'tests.rs: test app_state_with_tempdir の attachments 除去',
		`        attachments: AttachmentsService::new(pool, dir.path().join("attachments")),
        attachments_dir: dir.path().join("attachments"),
`
	);
	// test の attachments コマンドテスト（M-5、upload/delete の _body を叩く2本）を
	// マーカーごと丸ごと除去。attachments_*_body は上の M20 コマンド cutRegion で
	// 消えるので、テスト側もここで消さないと未定義シンボル参照で cargo test が赤くなる。
	// マーカーは tests.rs の末尾付近にあり、cutRegion は両端のマーカー行だけを含めて外す。
	cutRegion(
		TAURI_TESTS,
		'tests.rs: test の M20 attachments コマンドテスト除去',
		`// --- M20: attachments command tests -----------------------------------`,
		`// --- end M20 attachments command tests ---------------------------------`
	);
}

function removeVibrancyFromLibRs() {
	cutRegion(
		LIB_RS,
		'lib.rs: vibrancy 型/ヘルパ/コマンド除去',
		`/// Settings key for the desktop vibrancy toggle (spec M12): a GLOBAL`,
		`    Ok(VibrancyStatus { enabled, supported })\n}`
	);
	cutRegion(
		LIB_RS,
		'lib.rs: 起動時の vibrancy 再適用除去',
		`            // M12: re-apply the persisted vibrancy (Windows Acrylic) choice`,
		`                            "banto: メインウィンドウが見つからないため、起動時のAcrylic効果の適用をスキップしました"\n                        ),\n                    }\n                }\n            }`
	);
	drop(
		LIB_RS,
		'lib.rs: invoke_handler の vibrancy コマンド登録除去',
		`            vibrancy_apply,\n            vibrancy_status,\n`
	);
}

function removeWindowVibrancyDeps() {
	cutRegion(
		WS_CARGO,
		'workspace: window-vibrancy 依存除去',
		'# Desktop-only (spec M12 Glass theme): real window translucency (Windows',
		'window-vibrancy = "0.8"'
	);
	cutRegion(
		TAURI_CARGO,
		'src-tauri: window-vibrancy 依存除去',
		'# Real window translucency for the glass theme (spec M12): Windows Acrylic',
		'window-vibrancy = { workspace = true }'
	);
}

// removeGlass の src-tauri 部分を差し込む（上の関数定義後に本体を確定）。
function removeGlassSrcTauri() {
	removeVibrancyFromLibRs();
	removeWindowVibrancyDeps();
}

// --- tree（ツリービュー・デモ、M-review 2026-08）----------------------------
//
// docs/recipes/remove-optional-assets.md「ツリーデモ」手順 1〜4 の 1 対 1 自動化。
// DB/バックエンド配線を持たない最小デモなので、フロントのみで完結する。
// packages/tree-svelte 本体は同梱のまま（他 remover と同方針: パッケージは
// 残しても他に影響しない）。

function removeTree() {
	// axe の走査（#1343）: 消える /tree を開く項目。
	cutEveryMarked('e2e/visual/a11y.spec.ts', 'a11y.spec: /tree の走査を除去', 'tree', 1);
	// #1379: /tree/workspace を開く spec と撮影。
	removeFile(
		'e2e/visual/three-pane-workspace.spec.ts',
		'e2e/visual/three-pane-workspace.spec.ts 削除'
	);
	cutEveryMarked('e2e/visual/visual.spec.ts', 'visual.spec: 3 ペインの撮影を除去', 'tree', 1);
	cutEveryMarked('e2e/visual/page-titles.spec.ts', 'page-titles.spec: /tree を除去', 'tree', 1);
	// メニューバーの試験は主要ナビの全項目を数える。
	swapText(
		'e2e/visual/menubar.spec.ts',
		'menubar.spec: MAIN_LINKS からツリービュー除去',
		`'ツリービュー', `,
		``
	);
	swapText(
		'e2e/visual/menubar.spec.ts',
		'menubar.spec: MAIN_PATHS から /tree 除去',
		`'/tree', `,
		``
	);
	// dock の文言の試験は 2 画面を回す。dock を残すコピーではダッシュボードだけにする（dock を先に外すと
	// spec ごと無い）。
	const dockI18n = 'e2e/visual/dock-i18n.spec.ts';
	if (fs.existsSync(path.join(repoRoot, dockI18n)))
		swapText(
			dockI18n,
			'dock-i18n.spec: /tree/workspace-dock を除去',
			`, '/tree/workspace-dock']`,
			`]`
		);
	removeTreeDockE2e();

	// (1) デモルートとサンプルデータ
	removeDir(`${APP}/src/routes/(app)/tree`, 'tree デモルート削除');
	removeFile(`${APP}/src/lib/banto/treeSample.ts`, 'treeSample.ts 削除');

	// (2) ナビゲーション（union とアイコンマップは型で連結しているため対で外す）
	//     union は「自分の1語だけ」を drop する — 同じ行を後続の remover
	//     （display の items / adminPages / dashboard）も縮めるので、行全体を
	//     アンカーにすると再実行が壊れる。
	drop(NAV, 'nav: NavIconKey union から tree 除去', `'tree' | `);
	drop(NAV, 'nav: NavLabelKey union から nav.tree 除去', `'nav.tree' | `);
	drop(
		NAV,
		'nav: navItems の /tree 行除去',
		`\t{ path: '/tree', labelKey: 'nav.tree', icon: 'tree' },\n`
	);
	drop(NAV_ICONS, 'navIcons: ListTree import 除去', `ListTree, `);
	drop(NAV_ICONS, 'navIcons: tree エントリ除去', `\ttree: ListTree,\n`);

	// (3) i18n ブリッジ（treeMessages はファイル末尾の章なので EOF まで削除）と文言キー
	drop(
		I18N,
		'i18n: TreeMessages import 除去',
		`import type { TreeMessages } from '@banto/tree-svelte';\n`
	);
	cutEnd(I18N, 'i18n: treeMessages() 除去', '/**\n * `@banto/tree-svelte` `messages` prop:');
	cutRegion(
		`${APP}/messages/ja.json`,
		'messages/ja: nav.tree + tree.* キー除去',
		`,\n  "nav.tree": "ツリービュー"`,
		`"tree.demo.none": "（なし）"`
	);
	cutRegion(
		`${APP}/messages/en.json`,
		'messages/en: nav.tree + tree.* キー除去',
		`,\n  "nav.tree": "Tree view"`,
		`"tree.demo.none": "(none)"`
	);

	// (4) 依存
	removeAppDep('@banto/tree-svelte');
	// tree-svelte も .svelte.ts を持つので optimizeDeps.exclude（issue #150 / ADR-0007）
	// に載っている。exclude の末尾は @banto/ui（常に残る）なので tree-svelte は末尾要素では
	// なく、行ごと外せる（trailingComma:none のまま prettier 準拠が保たれる）。
	drop(VITE, 'vite: optimizeDeps.exclude から tree-svelte 除去', `\t\t\t'@banto/tree-svelte',\n`);
}

// --- 設定の下書き → 反映 → 元に戻す（Issue #938）-----------------------------
//
// docs/design/config-draft-publish-design.md §10 の「派生アプリが使わないとき」を 1 対 1 で
// 自動化する。テンプレートは画面を持たない（ルート・ナビ・文言キーは無い）ので、外すのは
// サーバー側の配線だけ: migration `0016`（両方言）、REST の載せ（`config_router`）、Tauri の
// コマンド、起動時の `open_config_drafts`、verify-architecture の分類、それぞれの試験。
// 全部 `[scaffold:config-drafts]` の印で囲んであるので、ファイルごとに領域の数を突き合わせて
// まとめて消す（数が合わなければ「見つかりません」で落ちる＝印を足した・消したのに
// ここを直していない）。
//
// 残す物: クレートの中の実装（`banto-admin-services` の `config_drafts`、`banto-server` の
// `config_drafts_router`、`@banto/admin-core` の読み口）と、verify-architecture の読み取り
// （scripts/lib/config-drafts-gates.mjs。配線が無ければ何も見ない）。依存として残るだけで、
// アプリからの参照は無くなる。
//
// **順序の前提**: `items` より前に走る（ORDER）。display は items のあとで `rest/tests.rs` や
// `src-tauri` の同じファイルを縮めるが、領域は重ならない。
function removeConfigDrafts() {
	// (1) 表: まだ DB を作っていないアプリ向け（作った後に外すなら、表は残して (2) 以降だけ）。
	removeFile(
		`${APP}/core/migrations-sqlite/0016_config_drafts.sql`,
		'migrations-sqlite/0016_config_drafts.sql 削除'
	);
	removeFile(
		`${APP}/core/migrations-postgres/0016_config_drafts.sql`,
		'migrations-postgres/0016_config_drafts.sql 削除'
	);
	//     参加のアプリ向けの土台だけの組（ADR-0042 段 B6c）の同じ 4 表と、その試験の部分。
	removeFile(
		`${APP}/core/migrations-joiner-sqlite/0006_config_drafts.sql`,
		'migrations-joiner-sqlite/0006_config_drafts.sql 削除'
	);
	removeFile(
		`${APP}/core/migrations-joiner-postgres/0006_config_drafts.sql`,
		'migrations-joiner-postgres/0006_config_drafts.sql 削除'
	);
	cutEveryMarked(
		CORE_JOINER_TESTS,
		'core: 参加の組の試験の設定の下書きの部分を除去',
		'config-drafts',
		1
	);
	//     一致の検査が比べる表の一覧（scripts/lib/migration-sets.mjs）からも外す。
	cutEveryMarked(
		MIGRATION_SETS,
		'verify: 土台の表の一覧から設定の下書きの表を除去',
		'config-drafts',
		1
	);

	// (2) コア: 対象の登録と起動時の用意（`config_targets`・`open_config_drafts`）。
	cutEveryMarked(CORE_LIB, 'core: 設定の対象の登録と open_config_drafts 除去', 'config-drafts', 1);

	// (3) REST: Route table の行・説明・import・`config_drafts_access` と `config_router`。
	cutEveryMarked(REST_MOD, 'rest: /api/config の Route table・説明・配線除去', 'config-drafts', 4);
	cutEveryMarked(
		REST_TESTS,
		'rest/tests: mod config_drafts と全ルートの試験の /api/config 除去',
		'config-drafts',
		2
	);
	removeFile(`${APP}/core/src/rest/tests/config_drafts.rs`, 'rest/tests/config_drafts.rs 削除');
	cutEveryMarked(
		BANTO_SERVE,
		'banto-serve: 設定の下書きの用意と /api/config の合流除去',
		'config-drafts',
		2
	);
	cutEveryMarked(PG_SMOKE, 'pg_smoke: 設定の下書きの確認除去', 'config-drafts', 2);

	// (4) Tauri: import・AppState の欄・コマンド 14 個・起動時の用意・埋め込みサーバーへの受け渡し・
	//     invoke_handler の登録。
	cutEveryMarked(LIB_RS, 'lib.rs: config_* コマンドと配線除去', 'config-drafts', 10);
	cutEveryMarked(
		TAURI_TESTS,
		'tests.rs: 設定の下書きの試験の配線除去（mod・対象つきのサービス・AppState の欄）',
		'config-drafts',
		4
	);
	removeFile(
		`${APP}/src-tauri/src/tests/config_drafts.rs`,
		'src-tauri/src/tests/config_drafts.rs 削除'
	);

	// (5) アーキテクチャ検査（rule 8）: DUAL_PATH の 9 対・ROLE_READ の 5 対・TAURI_READ・REST_READ。
	cutEveryMarked(
		VERIFY_ARCH,
		'verify: 設定の下書きの分類（DUAL_PATH・ROLE_READ・TAURI_READ・REST_READ）除去',
		'config-drafts',
		4
	);
}

// --- 明細行（ヘッダー + 明細の親子入力）の作例（Issue #1360）-------------------
//
// docs/recipes/remove-optional-assets.md の「明細行の作例」を 1 対 1 で自動化する。見積（`quotes`）と
// 見積明細（`quote_lines`）を 1 回の保存でまとめて書く見本（画面つき）:
// migration `0025`（両方言。標準の組だけ。業務の表なので参加の組には無い）、サービス層
// （`core/src/quotes.rs` とその試験）、REST（`core/src/rest/quotes.rs` とその試験）、`AppResources` の欄、
// Tauri のコマンド 5 つ、verify-architecture の分類、PostgreSQL の確認（`pg_smoke`）。画面の側は
// リソース定義（`resources/quotes.ts`）とその登録、`lib/banto/quotes/`（明細の表・純粋な関数・
// デモの包み）、`routes/(app)/quotes/`、デモの包みを掛ける `setup.ts` の区画、文言（`quotes.*`・
// `nav.quotes`）。ナビの項目は定義から導くので、navigation.ts には足していない。
// 既存のファイルへ足した所は全部 `[scaffold:line-items]` の印で囲んであるので、ファイルごとに
// 領域の数を突き合わせてまとめて消す（数が合わなければ「見つかりません」で落ちる）。
//
// `items` には依存しない（明細は品名と単価を自分で持つ）。`AppResources`（`pnpm banto add resource` が
// 足すリソースと同じ置き場）に載せてあり、`items` の区画と領域は重ならないので、`items` を
// 外すプリセット（display）でも残すプリセットでも同じ手順で外れる。
//
// 消せるのは DB を作る前だけ（`0025` を当てた DB で migration のファイルを消すと、sqlx が起動を止める）。
function removeLineItems() {
	// (1) 表（両方言）。
	removeFile(
		`${APP}/core/migrations-sqlite/0025_quotes.sql`,
		'migrations-sqlite/0025_quotes.sql 削除'
	);
	removeFile(
		`${APP}/core/migrations-postgres/0025_quotes.sql`,
		'migrations-postgres/0025_quotes.sql 削除'
	);

	// (2) コア: サービス層とその試験、モジュールの宣言、`AppResources` の欄と初期化。
	removeFile(LINE_ITEMS_SERVICE, 'core/src/quotes.rs 削除');
	removeDir(`${APP}/core/src/quotes`, 'core/src/quotes/（サービス層の試験）削除');
	cutEveryMarked(CORE_LIB, 'core: mod quotes 除去', 'line-items', 1);
	cutEveryMarked(
		`${APP}/core/src/resources.rs`,
		'core: AppResources の quotes の欄と初期化を除去',
		'line-items',
		2
	);

	// (3) REST: ルートとその試験、Route table の行・mod・`resources_router` への合流。
	removeFile(`${APP}/core/src/rest/quotes.rs`, 'core/src/rest/quotes.rs 削除');
	removeDir(`${APP}/core/src/rest/quotes`, 'core/src/rest/quotes/（REST の試験）削除');
	cutEveryMarked(REST_MOD, 'rest: /api/quotes の Route table・mod・配線除去', 'line-items', 3);
	//     PostgreSQL の確認（表の掃除・呼び出し・本体）。
	cutEveryMarked(PG_SMOKE, 'pg_smoke: 明細行の作例の確認除去', 'line-items', 3);

	// (4) Tauri: コマンド 5 つと invoke_handler の登録、その試験。
	cutEveryMarked(LIB_RS, 'lib.rs: quotes_* コマンドと登録除去', 'line-items', 2);
	cutEveryMarked(TAURI_TESTS, 'tests.rs: quotes_* コマンドの試験除去', 'line-items', 1);

	// (5) アーキテクチャ検査（rule 8）: DUAL_PATH の 3 対・TAURI_READ の 2 つ・REST_READ の 2 つ。
	cutEveryMarked(
		VERIFY_ARCH,
		'verify: 明細行の作例の分類（DUAL_PATH・TAURI_READ・REST_READ・見本データの許可）除去',
		'line-items',
		4
	);

	// (6) 画面: リソース定義と登録、作例の部品、ルート、デモの包み、文言。
	cutEveryMarked(
		RESOURCES_INDEX,
		'resources: quotesResource の import と登録を除去',
		'line-items',
		2
	);
	cutEveryMarked(SETUP_TS, 'setup: デモの見積の包みを除去', 'line-items', 2);
	removeFile(`${APP}/src/lib/banto/resources/quotes.ts`, 'resources/quotes.ts 削除');
	removeFile(`${APP}/src/lib/banto/resources/quotes.test.ts`, 'resources/quotes.test.ts 削除');
	removeDir(`${APP}/src/lib/banto/quotes`, 'lib/banto/quotes/（明細の表・デモの包み）削除');
	removeDir(`${APP}/src/routes/(app)/quotes`, 'routes/(app)/quotes/ 削除');
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(file, `${label}: quotes.* / nav.quotes キー除去`, ['quotes', 'nav.quotes']);

	// (7) e2e: 実サーバーと demo の spec、axe の走査の 1 件、メニューバーの試験の一覧。
	removeFile('e2e/tests/quotes.spec.ts', 'e2e/tests/quotes.spec.ts 削除');
	removeFile('e2e/demo/quotes.spec.ts', 'e2e/demo/quotes.spec.ts 削除');
	cutEveryMarked('e2e/visual/a11y.spec.ts', 'a11y.spec: 見積の走査を除去', 'line-items', 1);
	//     メニューバーの試験は主要ナビの全項目を数える。
	const menubar = 'e2e/visual/menubar.spec.ts';
	swapText(menubar, 'menubar.spec: MAIN_LINKS から見積除去', `'見積', `, ``);
	swapText(menubar, 'menubar.spec: MAIN_PATHS から /quotes 除去', `'/quotes', `, ``);
}

// --- レコードのコメント（Issue #1365）----------------------------------------
//
// docs/recipes/remove-optional-assets.md の「レコードのコメント」を 1 対 1 で自動化する。
// 画面: `items` の詳細ページと一覧のドロワーの、添付の下のパネル（`ItemComments.svelte`）、アプリ側の
// クライアントと文言（`commentsAdmin.ts`・`commentsMessages.ts`・`comments.*`）、依存（`@banto/comments`）。
// サーバー: migration（標準 `0027`・参加の組 `0012`、両方言）、
// 判定の配線（`core/src/comment_wiring.rs` とその試験）、REST（`core/src/rest/comments.rs` と
// その試験）、Tauri のコマンド 4 つと `AppState` の欄、verify-architecture の分類、PostgreSQL の確認
// （`pg_smoke`）、依存（`banto-comments`。クレートごと外す）。既存のファイルへ足した所は全部
// `[scaffold:comments]` の印で囲んであるので、ファイルごとに領域の数を突き合わせてまとめて消す。
// verify-architecture の rule `comment-guard` は、配線のファイルが無ければ自分で飛ぶ。
//
// 親の判定が `items` を読むので、`items` より前に走らせる（display）。添付には依存しない。
// 消せるのは DB を作る前だけ（`0027` を当てた DB で migration のファイルを消すと、sqlx が起動を止める）。
function removeComments() {
	// (0) フロント: items の詳細ページと一覧のドロワーのパネル（添付と同じ snippet の中。`cutItemPanel`）と
	//     import、アプリ側のクライアント・文言、依存。`lib/resource/` の `setUnsaved` の口は、コアなので残る。
	cutMarked(ITEM_EDIT, 'ItemComments import 除去', 'comments', '\t');
	cutItemPanel(ITEM_EDIT, 'コメントのパネル（after snippet）除去', 'comments', 'after');
	cutMarked(ITEMS, 'items 一覧のコメントのパネル import 除去', 'comments', '\t');
	cutItemPanel(
		ITEMS,
		'items 一覧のドロワーのコメントのパネル（detailAfter snippet）除去',
		'comments',
		'detailAfter'
	);
	removeFile(`${APP}/src/routes/(app)/items/ItemComments.svelte`, 'ItemComments.svelte 削除');
	for (const name of ['commentsAdmin', 'commentsMessages']) {
		removeFile(`${APP}/src/lib/banto/${name}.ts`, `${name}.ts 削除`);
		removeFile(`${APP}/src/lib/banto/${name}.test.ts`, `${name}.test.ts 削除`);
	}
	removeFile('e2e/visual/comments-messages.spec.ts', 'e2e/visual/comments-messages.spec.ts 削除');
	for (const rel of [MSG_JA, MSG_EN])
		removeMessageKeys(rel, `${path.basename(rel)}: comments.* キー除去`, ['comments']);
	removeAppDep('@banto/comments');

	// (1) 表（両方言・両方の組）と、一致の検査が比べる表の一覧、参加の組の試験の部分。
	for (const [set, file] of [
		['migrations-sqlite', '0027_record_comments.sql'],
		['migrations-postgres', '0027_record_comments.sql'],
		['migrations-joiner-sqlite', '0012_record_comments.sql'],
		['migrations-joiner-postgres', '0012_record_comments.sql']
	])
		removeFile(`${APP}/core/${set}/${file}`, `${set}/${file} 削除`);
	cutEveryMarked(MIGRATION_SETS, 'verify: 土台の表の一覧からコメントの表を除去', 'comments', 1);
	cutEveryMarked(CORE_JOINER_TESTS, 'core: 参加の組の試験のコメントの部分を除去', 'comments', 1);

	// (2) コア: 判定の配線とその試験、モジュールの宣言。
	removeFile(COMMENT_WIRING, 'core/src/comment_wiring.rs 削除');
	removeDir(`${APP}/core/src/comment_wiring`, 'core/src/comment_wiring/（配線の試験）削除');
	cutEveryMarked(CORE_LIB, 'core: mod comment_wiring 除去', 'comments', 1);
	//     親が消えるときの掃除（設計 §4.4）: ごみ箱の配線（片付けの関数 2 つ・TrashParts のフィールド・
	//     片付けの一覧・取り残しの一覧の 4 か所）、items の削除が掃除へ渡す `db()`・`events()`、
	//     REST の削除と一括削除の呼び出し。外したあとの「完全に消す」は、コメントを見ない。
	cutEveryMarked(TRASH_WIRING, 'trash_wiring: コメントの片付け除去', 'comments', 4);
	cutEveryMarked(`${APP}/core/src/items.rs`, 'items: コメントの掃除へ渡す口除去', 'comments', 1);
	cutEveryMarked(REST_ITEMS, 'rest/items: 削除・一括削除のコメントの掃除除去', 'comments', 4);
	cutEveryMarked(REST_TRASH_TESTS, 'rest/tests/trash: TrashParts の comments 除去', 'comments', 1);
	//     添付の試験の中の TrashParts。添付を先に外していれば、試験ごと無い（`--dry-run` は
	//     消さないので、素の木ではここも数える）。
	if (fs.existsSync(path.join(repoRoot, `${APP}/core/src/attachment_wiring.rs`))) {
		cutEveryMarked(
			`${APP}/core/src/trash_wiring_tests.rs`,
			'trash_wiring_tests: TrashParts の comments 除去',
			'comments',
			1
		);
		cutEveryMarked(
			`${APP}/core/tests/pg_attachments.rs`,
			'pg_attachments: TrashParts の comments 除去',
			'comments',
			1
		);
	}

	// (3) REST: ルートとその試験、Route table の行・mod・`comments_api_router`、サーバーへの合流。
	removeFile(`${APP}/core/src/rest/comments.rs`, 'core/src/rest/comments.rs 削除');
	removeFile(`${APP}/core/src/rest/tests/comments.rs`, 'core/src/rest/tests/comments.rs 削除');
	cutEveryMarked(REST_MOD, 'rest: /api/comments の Route table・mod・配線除去', 'comments', 3);
	cutEveryMarked(
		REST_TESTS,
		'rest/tests: mod comments と全ルートの試験の /api/comments 除去',
		'comments',
		2
	);
	cutEveryMarked(
		BANTO_SERVE,
		'banto-serve: /api/comments の合流と TrashParts の comments 除去',
		'comments',
		2
	);
	//     PostgreSQL の確認（表の掃除・呼び出し・本体）。
	cutEveryMarked(PG_SMOKE, 'pg_smoke: コメントの確認除去', 'comments', 3);

	// (4) Tauri: AppState の欄・埋め込みサーバーへの合流・コマンド 4 つ・起動時の用意・
	//     invoke_handler の登録、削除と一括削除のコメントの掃除・TrashParts の comments、その試験。
	cutEveryMarked(LIB_RS, 'lib.rs: comments_* コマンドと配線除去', 'comments', 10);
	cutEveryMarked(
		TAURI_TESTS,
		'tests.rs: コメントの試験の配線除去（mod・AppState の欄・trash_for_tests）',
		'comments',
		4
	);
	removeFile(`${APP}/src-tauri/src/tests/comments.rs`, 'src-tauri/src/tests/comments.rs 削除');

	// (5) アーキテクチャ検査: rule 8 の分類（DUAL_PATH・ROLE_READ・TAURI_READ・REST_READ）と、
	//     rule 1 の対象ディレクトリ。
	cutEveryMarked(
		VERIFY_ARCH,
		'verify: コメントの分類（DUAL_PATH・ROLE_READ・TAURI_READ・REST_READ）除去',
		'comments',
		4
	);
	drop(
		VERIFY_ARCH,
		'verify: 対象ディレクトリから banto-comments/src 除去',
		`\t\t'crates/banto-comments/src',\n`
	);

	// (6) 依存: crates/banto-comments を workspace から外す。postgres feature の参照も消す
	//     （依存の無いクレートの feature を指すと、cargo が manifest の解析で落ちる）。
	drop(WS_CARGO, 'workspace: members から banto-comments 除去', `  "crates/banto-comments",\n`);
	drop(
		WS_CARGO,
		'workspace: dependencies から banto-comments 除去',
		`banto-comments = { path = "crates/banto-comments" }\n`
	);
	cutRegion(
		CORE_CARGO,
		'core: banto-comments 依存除去',
		'# Record comments (Issue #1365): `comment_wiring` and `rest/comments.rs`.',
		'banto-comments = { workspace = true }\n'
	);
	drop(
		CORE_CARGO,
		'core: postgres feature の banto-comments 参照除去',
		`  "banto-comments/postgres",\n`
	);
	removeDir('crates/banto-comments', 'crates/banto-comments 削除');
}

// --- タッチ向けの画面内キー（Issue #937 T7）----------------------------------
//
// docs/design/touch-keypad-design.md §16 と docs/recipes/remove-optional-assets.md の
// 「`@banto/touch-keys-svelte`」を 1 対 1 で自動化する。テンプレートの配線は `/ui-demo` の
// カード 1 枚だけ（ルートのレイアウトにホストは置いていない。ナビも変わらない）:
// `+page.svelte` の 2 つの領域（script の import と状態、markup のカードとホスト。grid の見本と、
// grid のエディタへの `resolve`・`onconfirm` の配線（#964 W1）もこの中。どちらも
// `[scaffold:touch-keys]` の印で囲む）、Paraglide の束（`touchKeysMessages.ts`）、文言キー
// （`touchKeys.*` と `uiDemo.touchKeys.*`）、アプリの依存、demo の e2e（2 本）。
//
// 残す物: パッケージ本体（`packages/touch-keys-svelte`。他の remover と同じ）と、その
// ブラウザーの fixture・CI のジョブ（アプリに依らず、パッケージだけで走る）。`.svelte.ts` を
// 持たないので、`optimizeDeps.exclude` には元から載っていない（conventions §14）。
function removeTouchKeys() {
	// (1) /ui-demo のカード（script と markup の 2 領域）と Paraglide の束
	cutEveryMarked(UI_DEMO, 'ui-demo: TouchKeysHost のカードと import・状態を除去', 'touch-keys', 2);
	removeFile(TOUCH_KEYS_MESSAGES, 'touchKeysMessages.ts 削除');

	// (2) 文言キー（盤の文言とカードの文言）
	for (const rel of [MSG_JA, MSG_EN])
		removeMessageKeys(rel, `${path.basename(rel)}: touchKeys.* / uiDemo.touchKeys.* キー除去`, [
			'touchKeys',
			'uiDemo.touchKeys'
		]);

	// (3) 依存
	removeAppDep('@banto/touch-keys-svelte');

	// (4) demo の e2e（カードが無いと落ちる。display は後でディレクトリごと消す）
	removeFile('e2e/demo/touch-keys.spec.ts', 'e2e/demo/touch-keys.spec.ts 削除');
	removeFile('e2e/demo/touch-keys-grid.spec.ts', 'e2e/demo/touch-keys-grid.spec.ts 削除');
}

// --- PDF の表示（Issue #1189 PR2）----------------------------------------------
//
// ADR-0041 と docs/recipes/remove-optional-assets.md の「`@banto/pdf-viewer-svelte`」を
// 1 対 1 で自動化する。テンプレートの配線は `/ui-demo` のカード 1 枚と、添付の PDF の「開く」
// （#1355。`ItemAttachments.svelte` の `[scaffold:pdf-viewer]` の 3 領域と
// `removeAttachmentPdfFiles()` の 3 ファイル、`e2e/tests/smoke.spec.ts` の場面 8d）の 2 つ
// （ナビは変わらない）。`/ui-demo` の側は `+page.svelte` の 3 つの領域（script の import と状態、markup のカード、カードの外に置いた
// ダイアログ）、`vite.config.ts` の 2 つの領域（pdf.js の worker・CMap・標準フォントを配る
// プラグイン `pdfjsAssets()` の import と登録）。どれも `[scaffold:pdf-viewer]` の印で囲む。
// ほかに、Paraglide の束（`pdfViewerMessages.ts`）、文言キー（`pdfViewer.*` と
// `uiDemo.pdfViewer.*`）、アプリの依存、見本の PDF（`static/ui-demo/pdf` の 2 つのファイルだけ）とそれを作る
// スクリプト、CSP の下での e2e（`e2e/tests/pdf-viewer.spec.ts`）。
//
// 残す物: パッケージ本体（`packages/pdf-viewer-svelte`。他の remover と同じ）。`.svelte.ts` を
// 持たないので、`optimizeDeps.exclude` には元から載っていない（conventions §14）。
// プラグインを外すと、ビルドの出力から `pdfjs/`（約 3.6 MB）も無くなる。
function removePdfViewer() {
	// (1) /ui-demo のカード（script・カード・ダイアログの 3 領域）と Paraglide の束
	cutEveryMarked(UI_DEMO, 'ui-demo: PdfViewer のカードと import・状態を除去', 'pdf-viewer', 3);
	removeFile(PDF_VIEWER_MESSAGES, 'pdfViewerMessages.ts 削除');
	// 添付の「開く」（#1355）。添付を外していれば ItemAttachments.svelte ごと無い。
	// 添付の部品（パネル）の「開く」の受け口は残る（渡さなければ出ない）。
	const itemAttachments = `${APP}/src/routes/(app)/items/ItemAttachments.svelte`;
	if (fs.existsSync(path.join(repoRoot, itemAttachments)))
		cutEveryMarked(itemAttachments, '添付の PDF を開く配線の除去', 'pdf-viewer', 3);
	removeAttachmentPdfFiles();

	// (2) pdf.js のファイルを配るプラグイン（import と登録の 2 領域）
	cutEveryMarked(VITE, 'vite.config: pdfjsAssets() の import と登録を除去', 'pdf-viewer', 2);

	// (3) 文言キー（部品の文言とカードの文言）
	for (const rel of [MSG_JA, MSG_EN])
		removeMessageKeys(rel, `${path.basename(rel)}: pdfViewer.* / uiDemo.pdfViewer.* キー除去`, [
			'pdfViewer',
			'uiDemo.pdfViewer'
		]);

	// (4) 依存
	removeAppDep('@banto/pdf-viewer-svelte');

	// (5) 見本の PDF と、それを作るスクリプト
	// 消すのは banto が置いた 2 つのファイルだけ。`static/ui-demo/` は派生アプリがほかの見本や
	// 画像を置ける場所なので、フォルダごとは消さない（空になったときだけ片付ける）。
	const pdfDir = `${APP}/static/ui-demo/pdf`;
	for (const name of ['sample.pdf', 'cjk-no-embed.pdf'])
		removeFile(`${pdfDir}/${name}`, `static/ui-demo/pdf/${name}（見本の PDF）削除`);
	removeDirIfEmpty(pdfDir, 'static/ui-demo/pdf の片付け');
	removeDirIfEmpty(`${APP}/static/ui-demo`, 'static/ui-demo の片付け');
	removeFile('scripts/make-ui-demo-pdfs.mjs', 'scripts/make-ui-demo-pdfs.mjs 削除');

	// (6) CSP の下での e2e（カードが無いと落ちる）
	removeFile('e2e/tests/pdf-viewer.spec.ts', 'e2e/tests/pdf-viewer.spec.ts 削除');
}

// --- items（デモリソース一式、display プリセット専用）------------------------
//
// docs/design/display-preset-plan.md §3.2 / template-scope §3。items は長らく「コア」
// 扱いだったが、実体は**差し替え前提のデモリソース**なので display で
// 丸ごと外せるように再分類した（docs/recipes/add-resource.md「items の関与ファイル
// 全量（層別）」の表と1対1）。
//
// 実装方針: 巨大な items 区画には PR-D1 が `// [scaffold:items] begin/end`
// マーカーを入れてある（Rust 3ファイル + src-tauri + フロント 2ファイル）ので、
// ここは `cutMarked` をマーカーの出現順に呼ぶだけ。マーカーの無い小さな参照
// （import 1行・union 1語・マニフェスト行）だけ drop/swap で個別に外す。
//
// **順序の前提**: ORDER で attachments より後に走る。attachments remover が
// rest/mod.rs・src-tauri・verify-architecture の attachments 行を先に外して
// いることを前提にしたアンカー（DESKTOP_ONLY の末尾整形）が1箇所ある。
// display は必ず attachments も外すので、この前提は常に成立する。

function removeItems() {
	// (1) Rust: サービス層 + REST ルータ + マイグレーション
	removeFile(`${APP}/core/src/items.rs`, 'core/items.rs 削除');
	removeFile(REST_ITEMS, 'core/rest/items.rs 削除');
	removeFile(
		`${APP}/core/migrations-sqlite/0001_items.sql`,
		'migrations-sqlite/0001_items.sql 削除'
	);
	removeFile(
		`${APP}/core/migrations-postgres/0001_items.sql`,
		'migrations-postgres/0001_items.sql 削除'
	);
	removeFile(
		`${APP}/core/migrations-sqlite/0009_items_updated_at_index.sql`,
		'migrations-sqlite/0009_items_updated_at_index.sql 削除'
	);
	removeFile(
		`${APP}/core/migrations-postgres/0009_items_updated_at_index.sql`,
		'migrations-postgres/0009_items_updated_at_index.sql 削除'
	);
	// 0011 は items に version 列を足す（#638 の楽観ロック）。0001 を外すと
	// ALTER TABLE items が失敗するので一緒に外す。
	removeFile(
		`${APP}/core/migrations-sqlite/0011_items_version.sql`,
		'migrations-sqlite/0011_items_version.sql 削除'
	);
	removeFile(
		`${APP}/core/migrations-postgres/0011_items_version.sql`,
		'migrations-postgres/0011_items_version.sql 削除'
	);
	cutMarked(CORE_LIB, 'core/lib.rs: pub mod items 除去', 'items');
	// ごみ箱の配線（Issue #1361）: items を「ごみ箱を使うリソース」に数える所（use・TrashParts の
	// フィールド・一覧の 1 行）。外したあとの `GET /api/trash/resources` は、足したリソースだけを答える。
	cutEveryMarked(TRASH_WIRING, 'trash_wiring: items の登録除去', 'items', 3);
	cutEveryMarked(REST_TRASH_TESTS, 'rest/tests/trash: items の確認除去', 'items', 2);

	// db.rs: 列0のマーカー2つ（SEED_ROW_COUNT / デモ seed 生成一式）と
	// インデント4のマーカー2つ（seed 呼び出し / seed テスト）を出現順に。
	cutMarked(CORE_DB, 'db.rs: SEED_ROW_COUNT 除去', 'items');
	cutMarked(CORE_DB, 'db.rs: デモ seed 生成一式除去', 'items');
	cutMarked(CORE_DB, 'db.rs: run_migrations_and_seed の seed 呼び出し除去', 'items', '    ');
	cutMarked(CORE_DB, 'db.rs: デモ seed テスト除去', 'items', '    ');

	// rest/mod.rs: 列0が4つ（Route table doc 行 / use crate::items / mod items /
	// use items_router）、インデント4が1つ（Services のフィールド）、
	// インデント8が2つ（destructure / merge）。
	cutMarked(REST_MOD, 'rest: Route table の items 行除去（doc）', 'items');
	cutMarked(REST_MOD, 'rest: use crate::items 除去', 'items');
	cutMarked(REST_MOD, 'rest: mod items 除去', 'items');
	cutMarked(REST_MOD, 'rest: use items_router 除去', 'items');
	cutMarked(REST_MOD, 'rest: Services の items フィールド除去', 'items', '    ');
	cutMarked(REST_MOD, 'rest: api_router destructure の items 除去', 'items', '        ');
	cutMarked(REST_MOD, 'rest: items_router の合流除去', 'items', '        ');
	removeItemsFromRestModImports();

	// rest/tests.rs: 列0が3つ（items テスト本体 / M14 の items ステップ /
	// 閲覧公開の items シナリオ）、インデント4が1つ（ログインなしの試験の
	// items の読み書きの確認）。共有ヘルパの items 宣言と `Services` リテラルは
	// マーカー外なので drop/swap で外す。
	// `rest/tests.rs` は `use super::*;` で mod.rs の import を借りている。
	// `removeItemsFromRestModImports()` がそこを絞るので、テストだけが使う
	// `StatusCode` / `ListParams` / `Role` はここで直接 import に移す（同時に、
	// items 一覧テスト専用だったフィルタ/ソート型の import を落とす）。
	swapText(
		REST_TESTS,
		'rest/tests: テスト専用 import を直接 import に移す',
		`use axum::http::Request as HttpRequest;\nuse banto_core::{BantoError, FilterOp, FilterState, Pagination, SortDirection, SortState};`,
		`use axum::http::{Request as HttpRequest, StatusCode};\nuse banto_core::{BantoError, ListParams};\nuse crate::users::Role;`
	);
	cutMarked(REST_TESTS, 'rest/tests: items テストブロック除去', 'items');
	cutMarked(REST_TESTS, 'rest/tests: ログインなしの試験の items 確認除去', 'items', '    ');
	cutMarked(REST_TESTS, 'rest/tests: M14 の items 監査ステップ除去', 'items');
	cutMarked(REST_TESTS, 'rest/tests: 閲覧公開の items シナリオ除去', 'items');
	drop(
		REST_TESTS,
		'rest/tests: ルータヘルパの ItemsService 宣言除去（pool）',
		`    let items = ItemsService::new(pool.clone()).with_events(tx.clone());\n`
	);
	drop(
		REST_TESTS,
		'rest/tests: ルータヘルパの ItemsService 宣言除去（db）',
		`    let items = ItemsService::new(db.clone()).with_events(tx.clone());\n`
	);
	// `Services { … }` リテラルの先頭フィールド。直前行ごと指定して、より深い
	// インデントの `items,` を部分文字列として拾わないようにする（attachments
	// remover の同型 swap と同じ配慮）。
	swapText(
		REST_TESTS,
		'rest/tests: Services リテラルから items 除去',
		`Services {\n        items,\n`,
		`Services {\n`
	);

	// banto-serve.rs（LAN 配信バイナリ。マーカー不要な3行）
	drop(
		BANTO_SERVE,
		'banto-serve: ItemsService use 除去',
		`use admin_template_core::items::ItemsService;\n`
	);
	drop(
		BANTO_SERVE,
		'banto-serve: ItemsService 構築除去',
		`    let items = ItemsService::new(db.clone())\n        .with_events(events.clone())\n        .with_trash();\n`
	);
	cutMarked(BANTO_SERVE, 'banto-serve: TrashParts の items 除去', 'items', '            ');
	swapText(
		BANTO_SERVE,
		'banto-serve: Services リテラルから items 除去',
		`let services = Services {\n        items,\n`,
		`let services = Services {\n`
	);

	// (2) src-tauri（非コンパイル・コードレビュー担保）
	removeItemsFromLibRs();

	// (3) フロント: ルート・リソース定義・デモデータ・ナビ
	removeDir(`${APP}/src/routes/(app)/items`, 'items ルート一式削除');
	// The two users of csvFile (audit-log and message-overrides) are also removed by display.
	cutEveryMarked(
		`${APP}/src/lib/banto/auditLogAdmin.test.ts`,
		'auditLogAdmin.test: 監査 CSV の保存先の試験を除去',
		'audit-csv',
		1
	);
	removeFile(`${APP}/src/lib/banto/csvFile.ts`, 'csvFile.ts 削除');
	removeFile(`${APP}/src/lib/banto/itemsAdmin.ts`, 'itemsAdmin.ts 削除');
	removeFile(`${APP}/src/lib/banto/resources/items.ts`, 'resources/items.ts 削除');
	removeFile(`${APP}/src/lib/banto/resources/items.test.ts`, 'resources/items.test.ts 削除');
	removeFile(`${APP}/src/lib/banto/setup.items.test.ts`, 'setup.items.test.ts 削除');
	removeFile(`${APP}/src/lib/banto/sampleData.ts`, 'sampleData.ts 削除');
	// dashboard.ts は丸ごと items 集計（ファイル冒頭の D1-d メモ参照）。charts/dock
	// remover が先に `@banto/charts` 参照を外しているので、ここで消して問題ない。
	removeFile(DASH_LIB, 'dashboard.ts（items 集計）削除');

	cutMarked(RESOURCES_INDEX, 'resources: itemsResource import 除去', 'items');
	swapText(
		RESOURCES_INDEX,
		'resources: 登録配列を空に',
		`// D1-d note (display-preset-plan.md, Issue #190 prep): the future \`items\`\n// remover needs a \`swapText\` here, not a \`cutRegion\` delete - \`resources\`\n// must still be a valid (possibly empty) array afterwards:\n//   \`[itemsResource]\` -> \`[]\`\nexport const resources: AppResourceDefinition[] = [itemsResource];`,
		`export const resources: AppResourceDefinition[] = [];`
	);
	drop(
		SETUP_TS,
		'setup: sampleItems import 除去',
		`import { sampleItems } from './sampleData';\nimport { itemsDemoBulkUpdate } from './resources/items';\n`
	);
	swapText(
		SETUP_TS,
		'setup: デモ provider の items シード除去',
		`createInMemoryDataProvider({\n\t\t// \`name\` only, like the server's \`ColumnMap::folded_text_column\` (Issues #555, #1357):\n\t\t// \`updatedAt\` is a date stored as text, not free text.\n\t\t// #1361: the demo's items go to a trash too, so "undo" works here\n\t\t// (\`providers/demoTrash.ts\` lists the resources seeded with \`trash\`).\n\t\titems: {\n\t\t\trows: sampleItems,\n\t\t\tsearchFields: ['name'],\n\t\t\tfoldedFields: ['name'],\n\t\t\ttrash: true,\n\t\t\tbulkUpdate: itemsDemoBulkUpdate\n\t\t}\n\t})`,
		`createInMemoryDataProvider({})`
	);
	swapText(
		SETUP_TS,
		'setup: doc コメントの items 参照を更新',
		` * - \`resources/items.ts\` + \`resources/index.ts\` — resource definitions and\n *   registration (**the files you replace**, docs/recipes/add-resource.md)`,
		` * - \`resources/index.ts\` — resource definitions and registration\n *   (docs/recipes/add-resource.md。display プリセットは items デモを外した\n *   空配列から始まる)`
	);

	// ナビの items 項目は `resources` から導出される（ADR-0030 §8）ので、navigation.ts /
	// navIcons.ts への items の編集は無い（ルート・定義・辞書を消すだけ）。
	// grid の空状態だけ items 辞書を借りていた（パッケージ既定の日本語に戻す）。
	drop(
		I18N,
		'i18n: grid emptyState の items キー参照除去',
		`\t\temptyState: () => m['items.list.empty'](),\n`
	);
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(file, `${label}: items.* / nav.items キー除去`, ['items', 'nav.items']);

	// (4) アーキテクチャ検査のマニフェスト（rule 8）
	removeItemsFromVerifyArch();

	// (5) e2e（display は items/users を叩くシナリオが全滅するので組み替える）
	replaceE2eForDisplay();
}

/**
 * `rest/mod.rs` の共有 import を、items（と先に外れた attachments）が消えた
 * 後の実使用に合わせて絞る。`rest/{items,attachments}.rs` が `use super::*;`
 * で借りていた分が丸ごと不要になるため、放置すると unused_imports 警告が
 * 大量に出る（`cargo clippy -- -D warnings` を回す派生アプリで赤になる）。
 */
function removeItemsFromRestModImports() {
	drop(REST_MOD, 'rest: axum::body::Bytes import 除去', `use axum::body::Bytes;\n`);
	drop(REST_MOD, 'rest: axum::extract import 除去', `use axum::extract::{Path, Query, State};\n`);
	drop(REST_MOD, 'rest: axum::http import 除去', `use axum::http::{HeaderMap, StatusCode};\n`);
	drop(REST_MOD, 'rest: axum::response::Response import 除去', `use axum::response::Response;\n`);
	drop(REST_MOD, 'rest: axum::routing import 除去', `use axum::routing::{get, post};\n`);
	swapText(
		REST_MOD,
		'rest: axum::Json import 除去',
		`use axum::{Json, Router};`,
		`use axum::Router;`
	);
	drop(
		REST_MOD,
		'rest: banto_core import 除去',
		`use banto_core::{BantoError, ListParams, ListResult};\n`
	);
	swapText(
		REST_MOD,
		'rest: banto_server::routes の items/attachments 専用ヘルパ除去',
		`use banto_server::routes::{\n    audit_log_router, audit_logout_middleware, backups_router, extra_auth_router, record_write,\n    require_role_at_least, system_info_router, ui_settings_router, users_router, AuditActor,\n    LogoutAuditState, MetricsProbe, RoleGuard,\n};`,
		`use banto_server::routes::{\n    audit_log_router, audit_logout_middleware, backups_router, extra_auth_router,\n    system_info_router, ui_settings_router, users_router, LogoutAuditState, MetricsProbe,\n};`
	);
	swapText(
		REST_MOD,
		'rest: banto_server の require_auth/ApiError 除去',
		`use banto_server::{\n    auth_routes, require_auth, require_banto_client_header, sse_route, ApiError, AuthState,\n    GrantRegistry, GrantSpec, ServerEvent,\n};`,
		`use banto_server::{\n    auth_routes, require_banto_client_header, sse_route, AuthState, GrantRegistry, GrantSpec,\n    ServerEvent,\n};`
	);
	drop(REST_MOD, 'rest: serde::Deserialize import 除去', `use serde::Deserialize;\n`);
	drop(REST_MOD, 'rest: serde_json::json import 除去', `use serde_json::json;\n`);
	swapText(
		REST_MOD,
		'rest: users の Role import 除去',
		`use crate::users::{Role, UsersService};`,
		`use crate::users::UsersService;`
	);
}

/** `src-tauri/src/lib.rs` と `tests.rs` の items 区画（マーカー15箇所）を出現順に外す。 */
function removeItemsFromLibRs() {
	// ListResult を使うのは items_list（items 区画）だけ（#1137: 未使用 import の clippy 警告）
	swapText(
		LIB_RS,
		'lib.rs: banto_core import から ListResult 除去',
		`use banto_core::{BantoError, FieldError, ListParams, ListResult};`,
		`use banto_core::{BantoError, FieldError, ListParams};`
	);
	// 列0（3）: use・items_* コマンド群・items_export_csv_to_folder
	cutMarked(LIB_RS, 'lib.rs: items use 除去', 'items');
	cutMarked(LIB_RS, 'lib.rs: items_* コマンド群除去', 'items');
	cutMarked(LIB_RS, 'lib.rs: items_export_csv_to_folder 除去', 'items');
	// インデント4（2）: AppState フィールド・start_embedded_server 引数
	cutMarked(LIB_RS, 'lib.rs: AppState の items フィールド除去', 'items', '    ');
	cutMarked(LIB_RS, 'lib.rs: start_embedded_server の items 引数除去', 'items', '    ');
	cutMarked(TAURI_TESTS, 'tests.rs: test の M15 CSV import 章除去', 'items');
	cutMarked(TAURI_TESTS, 'tests.rs: test の items_delete 監査テスト除去', 'items');
	// インデント8（1）: start_embedded_server の Services リテラル
	cutMarked(LIB_RS, 'lib.rs: Services リテラルから items 除去', 'items', '        ');
	// インデント12（2）: setup の ItemsService 構築・invoke_handler 登録
	cutMarked(LIB_RS, 'lib.rs: setup の ItemsService 構築除去', 'items', '            ');
	cutMarked(LIB_RS, 'lib.rs: invoke_handler の items コマンド登録除去', 'items', '            ');
	cutMarked(TAURI_TESTS, 'tests.rs: test app_state の items 除去', 'items', '        ');
	cutMarked(
		TAURI_TESTS,
		'tests.rs: test app_state_with_tempdir の items 除去',
		'items',
		'        '
	);
	// tests.rs（4）: M15 テスト章・items_delete 監査テスト（列0）と、
	//                test app_state / app_state_with_tempdir（インデント8）
	// （順序は出現順に依らない。cutMarked は同じインデントの最初のマーカーを外す）
	// インデント16（2）: server_apply の実引数・AppState 構築リテラル
	cutMarked(LIB_RS, 'lib.rs: server_apply の items 実引数除去', 'items', '                ');
	cutMarked(LIB_RS, 'lib.rs: AppState 構築リテラルの items 除去', 'items', '                ');
	// ごみ箱の配線（Issue #1361）: setup の TrashParts（インデント16の 3 つ目）と、
	// tests.rs の trash_for_tests（インデント8の 3 つ目）。
	cutMarked(LIB_RS, 'lib.rs: TrashParts の items 除去', 'items', '                ');
	cutMarked(TAURI_TESTS, 'tests.rs: trash_for_tests の items 除去', 'items', '        ');
	// インデント20（1）: setup の start_embedded_server 実引数
	cutMarked(LIB_RS, 'lib.rs: setup の items 実引数除去', 'items', '                    ');
}

/** `verify:architecture` rule 8 のマニフェストから items のエントリを外す。 */
function removeItemsFromVerifyArch() {
	drop(
		VERIFY_ARCH,
		'verify: DUAL_PATH の items 7対除去',
		`\t\t{ tauri: 'items_create', rest: 'POST /api/items', role: 'Editor' },\n` +
			`\t\t{ tauri: 'items_update', rest: 'PUT /api/items/{id}', role: 'Editor' },\n` +
			`\t\t{ tauri: 'items_delete', rest: 'DELETE /api/items/{id}', role: 'Editor' },\n` +
			`\t\t{ tauri: 'items_bulk_delete', rest: 'POST /api/items/bulk-delete', role: 'Editor' },\n` +
			`\t\t// Issue #1362: 選んだ行の項目をまとめて変える（機械トークンは不可）。\n` +
			`\t\t{ tauri: 'items_bulk_update', rest: 'POST /api/items/bulk-update', role: 'Editor' },\n` +
			`\t\t// Issue #1361: ごみ箱から戻す（消せる人は戻せる。機械トークンは不可）。\n` +
			`\t\t{ tauri: 'items_restore', rest: 'POST /api/items/restore', role: 'Editor' },\n` +
			`\t\t{ tauri: 'items_import', rest: 'POST /api/items/import', role: 'Editor' },\n`
	);
	// DESKTOP_ONLY の**末尾要素**（カンマ無し）なので、直前の行のカンマごと外して
	// trailingComma:none を保つ（prettier 準拠）。前の行が何かに依存しない形。
	editFile(VERIFY_ARCH, 'verify: DESKTOP_ONLY の items_export_csv_to_folder 除去', (s) => {
		const withComma = `,\n\t\t'items_export_csv_to_folder'\n`;
		if (s.includes(withComma)) return s.replace(withComma, '\n');
		if (!s.includes(`'items_export_csv_to_folder'`)) return null; // 適用済み
		return undefined; // 末尾要素でなくなった＝構造が変わった
	});
	drop(
		VERIFY_ARCH,
		'verify: TAURI_READ の items_get/items_list 除去',
		`\t\t'items_get',\n\t\t'items_list',\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: REST_READ の GET /api/items/{id} 除去',
		`\t\t'GET /api/items/{id}',\n`
	);
	drop(
		VERIFY_ARCH,
		'verify: REST_READ の POST /api/items/list 除去',
		`\t\t'POST /api/items/list',\n`
	);
}

/**
 * e2e を display 向けに組み替える。
 *
 * 同梱の3スイートはいずれも items / users 画面（とダッシュボード）を前提に
 * している: `tests/smoke.spec.ts`（items CRUD/CSV/添付/ユーザー管理）、
 * `tests-public-viewer/`（`/items` の読み取り専用確認）、`visual/`（items /
 * users / dashboard のスクリーンショットと axe-core）。display ではその画面が
 * 存在しないので、**1シナリオのスモークだけを残す**:
 *   「まっさらな DB で未ログインの `/` が `/monitor` に着く」
 * ＝ 初回起動シード（viewer_public）+ 合成 viewer + `/monitor` の結線確認。
 * ビジュアル回帰はベースライン画像ごと外す（派生アプリが自分の画面で
 * 撮り直すもので、テンプレートの画像を引き継ぐ意味が無い）。
 */
function replaceE2eForDisplay() {
	copyTemplateOver(
		'display/smoke.spec.ts',
		E2E_SMOKE,
		'e2e: スモークを display の1シナリオに差し替え'
	);
	removeDir('e2e/tests-public-viewer', 'e2e: 閲覧公開スイート削除');
	// 元の smoke と閲覧公開だけが使う helper（/items を開く）。
	removeFile('e2e/tests/session-check-outage.ts', 'e2e: セッション確認の失敗の helper 削除');
	removeDir('e2e/visual', 'e2e: ビジュアル回帰 + axe-core スイート削除');
	removeDir('e2e/tests-add-resource', 'e2e: リソース生成の確認スイート削除（#715）');
	// items の画面を使う（#1345）。project は下の public-viewer / visual の区間と一緒に外れる。
	removeDir('e2e/cross-browser', 'e2e: Firefox / WebKit の基本の流れ削除');
	// demo スイートは `../visual/theme` を import し、project も webServer も下で外れる。
	// 残すと生成物の `pnpm check`（e2e の型検査）が落ちる。
	removeDir('e2e/demo', 'e2e: デモビルドのスイート削除（visual に依存・project は外れる）');
	removeFile('.github/workflows/visual-baselines.yml', 'CI: visual-baselines ワークフロー削除');

	// playwright.config.ts: 先頭の doc コメントを display 版に差し替える
	// （3スイート前提の説明が丸ごと嘘になるため）。
	editFile(PLAYWRIGHT_CONFIG, 'playwright: 先頭の doc コメントを display 版に', (s) => {
		const NEW_DOC =
			`/**\n` +
			` * Playwright config（display プリセット）。\n` +
			` *\n` +
			` * project は \`chromium\`（testDir \`./tests\`）の1つだけ。テンプレート同梱の\n` +
			` * \`public-viewer\` / \`visual\` スイートは items・users・ダッシュボードの画面を\n` +
			` * 前提にしていたため display では外してある（\`scripts/scaffold.mjs\`）。\n` +
			` *\n` +
			` * \`webServer\` は \`banto-serve --features embed-ui\` を**直接**起動する\n` +
			` * （\`cargo run\` ではない）。実行前に次の2つを済ませておくこと:\n` +
			` *   pnpm --filter admin-template build\n` +
			` *   cargo build -p admin-template-core --bin banto-serve --features embed-ui\n` +
			` *\n` +
			` * DB は毎回まっさらな一時ディレクトリに作る。display のスモークは\n` +
			` * 「初回起動シードが効いて未ログインでも \`/monitor\` に着く」ことを見るので、\n` +
			` * 前回の残骸を再利用すると前提が崩れる。\n` +
			` */\n`;
		if (s.startsWith(NEW_DOC)) return null;
		const end = s.indexOf(' */\n');
		if (!s.startsWith(`/**\n * Playwright config for Banto's E2E suites`) || end === -1)
			return undefined;
		return NEW_DOC + s.slice(end + ' */\n'.length);
	});
	swapText(
		PLAYWRIGHT_CONFIG,
		'playwright: chromium project のコメントを整理',
		`\t\t// M18 smoke suite (unchanged behavior): explicit testDir so adding the\n\t\t// \`visual\` project below can never pull tests/visual/*.spec.ts into the\n\t\t// wrong project or vice versa.\n`,
		`\t\t// display スモーク（1シナリオ）。\n`
	);

	// playwright.config.ts: project 2つ（public-viewer / visual）と、その
	// webServer エントリ（2つ目の banto-serve / vite preview）を、**直前の
	// カンマごと**まとめて外す（残る要素が配列の末尾になるので trailingComma:none
	// を保つ）。どちらも「残す要素の直後 … 配列の最後の要素の終わり」の1領域。
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: public-viewer / visual / visual-ui project 除去',
		`,\n\t\t// Viewer-public mode (Issue #189)`,
		`baseURL: VISUAL_BASE_URL\n\t\t\t}\n\t\t}`
	);
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: 2つ目の banto-serve / vite preview webServer 除去',
		`,\n\t\t{\n\t\t\t// Second banto-serve for the \`public-viewer\` project`,
		`\t\t\tstdout: 'pipe'\n\t\t}`
	);
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: public-viewer 用の定数/DB パス除去',
		`// \`public-viewer\` project (viewer-public-plan.md §3.1-8, Issue #189)`,
		`const PUBLIC_VIEWER_BASE_URL = \`http://127.0.0.1:\${PUBLIC_VIEWER_PORT}\`;\n\n`
	);
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: demo の webServer エントリ除去',
		`,\n\t\t{\n\t\t\t// Demo BUILD stand-in for the \`demo\` project`,
		`\t\t\tenv: { VITE_BANTO_DEMO: '1' }\n\t\t}`
	);
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: demo 用の定数除去',
		`// \`demo\` project (Issue #553)`,
		`const DEMO_BASE_URL = \`http://127.0.0.1:\${DEMO_PORT}\`;\n\n`
	);
	swapText(
		PLAYWRIGHT_CONFIG,
		'playwright: selectWebServers の visual / demo の URL 対応を除去',
		`\t\tvisual: VISUAL_BASE_URL,\n\t\tdemo: DEMO_BASE_URL,\n\t\t'public-viewer': PUBLIC_VIEWER_BASE_URL,\n\t\t'public-viewer-login': PUBLIC_VIEWER_LOGIN_BASE_URL,\n`,
		``
	);
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: visual 用の定数除去',
		`// \`visual\` project (browser demo mode, vite preview`,
		`const VISUAL_BASE_URL = \`http://127.0.0.1:\${VISUAL_PORT}\`;\n\n`
	);
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: public-viewer 用 DB パス除去',
		`// Same temp dir (one teardown removes both), separate file`,
		`const publicViewerDbPath = path.join(dbDir, 'banto-e2e-public-viewer.sqlite3');\n`
	);

	// 最初の管理者（ADR-0034 §7）: テンプレートのスモークは、サーバーの起動前に
	// `banto-serve create-admin` で作ったアカウントでログインする。display のスモークは
	// 「アカウントが 1 つも無い新しい DB で、初回起動シードの公開閲覧だけで `/monitor` に着く」
	// ことを見るので、その配線ごと外して `banto-serve` をそのまま起動する。
	swapText(
		PLAYWRIGHT_CONFIG,
		'playwright: スモークのサーバーを banto-serve の直接起動に戻す',
		`\t\t\t// \`create-admin\` on the fresh database, then the server (see\n\t\t\t// \`serveWithFirstAdmin\`): scenario 1 logs in as that account.\n\t\t\tcommand: serveWithFirstAdmin,\n`,
		`\t\t\tcommand: bantoServeBin,\n`
	);
	swapText(
		PLAYWRIGHT_CONFIG,
		'playwright: スモークのサーバーから最初の管理者の環境変数を除去',
		`\t\t\t\tBANTO_DB: dbPath,\n\t\t\t\t...FIRST_ADMIN_ENV\n`,
		`\t\t\t\tBANTO_DB: dbPath\n`
	);
	cutRegion(
		PLAYWRIGHT_CONFIG,
		'playwright: 最初の管理者の配線（定数）除去',
		`\n// First administrator (see the doc comment above)`,
		`// End of the first-administrator wiring.\n`
	);
	drop(
		PLAYWRIGHT_CONFIG,
		'playwright: first-admin の import 除去',
		`import { E2E_ADMIN } from './first-admin';\n`
	);
	removeFile('e2e/first-admin.ts', 'e2e: 最初の管理者の helper 削除（display は使わない）');
	removeFile(
		'e2e/serve-with-first-admin.mjs',
		'e2e: create-admin してから起動するラッパー削除（display は使わない）'
	);

	// ルート package.json のスクリプトと ci.yml のステップ
	drop(
		ROOT_PKG,
		'root package.json: e2e:visual スクリプト除去',
		`    "e2e:visual": "playwright test --config=e2e/playwright.config.ts --project=visual",\n`
	);
	drop(
		ROOT_PKG,
		'root package.json: e2e:visual-ui スクリプト除去',
		`    "e2e:visual-ui": "playwright test --config=e2e/playwright.config.ts --project=visual-ui",\n`
	);
	drop(
		ROOT_PKG,
		'root package.json: e2e:add-resource スクリプト除去',
		`    "e2e:add-resource": "playwright test --config=e2e/playwright.config.ts --project=add-resource",\n`
	);
	drop(
		ROOT_PKG,
		'root package.json: e2e:public-viewer スクリプト除去',
		`    "e2e:public-viewer": "playwright test --config=e2e/playwright.config.ts --project=public-viewer --project=public-viewer-login",\n`
	);
	drop(
		ROOT_PKG,
		'root package.json: e2e:cross-browser スクリプト除去',
		`    "e2e:cross-browser": "playwright test --config=e2e/playwright.config.ts --project=cross-firefox --project=cross-webkit",\n`
	);
	cutRegion(
		CI_WORKFLOW,
		'ci: e2e-cross-browser ジョブ除去',
		`  # Firefox と WebKit で基本の流れだけを確かめる`,
		`          name: playwright-test-results-cross-browser\n          path: e2e/test-results/\n          retention-days: 3\n\n`
	);
	cutRegion(
		CI_WORKFLOW,
		'ci: 閲覧公開 e2e ステップ除去',
		`      # Viewer-public mode (Issue #189)`,
		`        run: pnpm e2e:public-viewer\n\n`
	);
	// demo スイート（e2e/demo）も project も上で外すので、スクリプトも外す。
	drop(
		ROOT_PKG,
		'root package.json: e2e:demo スクリプト除去',
		`    "e2e:demo": "playwright test --config=e2e/playwright.config.ts --project=demo",\n`
	);
	// ci.yml の e2e-visual ジョブは visual と demo の 2 スイートだけを走らせるので、
	// 両方を外す display ではジョブごと外す（手順だけ外すと中身の無いジョブが残る）。
	cutRegion(
		CI_WORKFLOW,
		'ci: e2e-visual ジョブ（ビジュアル回帰 + axe-core・デモビルド）除去',
		`  e2e-visual:\n`,
		`          name: playwright-test-results-visual\n          path: |\n            e2e/test-results/\n            e2e/test-results-ui/\n            e2e/test-results-demo/\n          retention-days: 3\n\n`
	);
}

// --- adminPages（users / audit-log / trash の「画面」だけ外す）----------------------
//
// display-preset-plan.md §3.2。**サービス層 / REST / Tauri コマンドは残す** —
// 表示専用アプリでもユーザー管理・監査ログの機能自体は裏に必要（LAN で誰かが
// ログインして設定を変える導線）で、画面を戻したくなったらルートを足すだけで
// 済む escape hatch を保つため。`auditLogAdmin.ts` は設定画面（監査ログの保持
// ポリシー）が使い続けるので残し、`usersAdmin.ts` は参照元が消えるので外す。

function removeAdminPages() {
	removeDir(`${APP}/src/routes/(app)/users`, 'users 画面削除');
	removeDir(`${APP}/src/routes/(app)/audit-log`, 'audit-log 画面削除');
	removeFile(`${APP}/src/lib/banto/usersAdmin.ts`, 'usersAdmin.ts 削除（参照元なし）');
	removeFile(`${APP}/src/lib/banto/usersAdmin.test.ts`, 'usersAdmin.test.ts 削除（参照元なし）');
	removeFile(
		`${APP}/src/lib/banto/providers/demoUsers.ts`,
		'demoUsers.ts 削除（usersAdmin.ts だけが使う見本）'
	);

	removeFile(`${APP}/src/lib/banto/auditLogLabels.ts`, 'auditLogLabels.ts 削除（参照元なし）');
	removeFile(
		`${APP}/src/lib/banto/auditLogLabels.test.ts`,
		'auditLogLabels.test.ts 削除（参照元なし）'
	);

	drop(
		NAV,
		'nav: navItems の /users 行除去',
		`\t{ path: '/users', labelKey: 'nav.users', icon: 'users', adminOnly: true },\n`
	);
	drop(
		NAV,
		'nav: navItems の /audit-log 行除去',
		`\t{ path: '/audit-log', labelKey: 'nav.auditLog', icon: 'audit-log', adminOnly: true },\n`
	);
	drop(NAV, 'nav: NavIconKey union から users/audit-log 除去', `'users' | 'audit-log' | `);
	drop(
		NAV,
		'nav: NavLabelKey union から nav.users/nav.auditLog 除去',
		`'nav.users' | 'nav.auditLog' | `
	);
	drop(NAV_ICONS, 'navIcons: Users/ScrollText import 除去', `Users, ScrollText, `);
	drop(NAV_ICONS, 'navIcons: users エントリ除去', `\tusers: Users,\n`);
	drop(NAV_ICONS, 'navIcons: audit-log エントリ除去', `\t'audit-log': ScrollText,\n`);

	// 画面の文言の編集画面（#1266、ADR-0044）。display は `banto.i18n` が "raw" で、文言の差し替え口が
	// 入らないので、この画面は開けない。画面・ナビの項目・画面だけが使うモジュールを外す。起動時の読み込み
	// （messageOverrides.ts・messageOverridesLoader.ts）とサーバー側は残す（docs/recipes/message-overrides.md §4）。
	removeDir(`${APP}/src/routes/(app)/message-overrides`, 'message-overrides 画面削除');
	for (const name of [
		'messageOverridesAdmin',
		'messageOverridesCheck',
		'messageOverridesCsv',
		'messageOverridesLanguages',
		'messageOverridesRows'
	]) {
		removeFile(`${APP}/src/lib/banto/${name}.ts`, `${name}.ts 削除（参照元なし）`);
		removeFile(`${APP}/src/lib/banto/${name}.test.ts`, `${name}.test.ts 削除（参照元なし）`);
	}
	cutEveryMarked(NAV, 'nav: message-overrides の import と項目を除去', 'message-overrides', 2);
	cutEveryMarked(
		`${APP}/src/lib/navigation.test.ts`,
		'navigation.test: message-overrides の項目の試験を除去',
		'message-overrides',
		1
	);

	// ごみ箱の画面（#1361）。items を外す display ではごみ箱に何も入らない。サーバー側（表・口・掃除）と
	// `trashAdmin.ts`（削除の「元に戻す」が同じファイルの `readTrashResources` を使う）は残す。
	removeDir(`${APP}/src/routes/(app)/trash`, 'trash 画面削除');
	cutEveryMarked(NAV, 'nav: ごみ箱の import と項目を除去', 'trash-screen', 2);
	cutEveryMarked(
		`${APP}/src/lib/navigation.test.ts`,
		'navigation.test: ごみ箱の項目の試験を除去',
		'trash-screen',
		2
	);

	// 文言キー。`audit.*` は設定画面（保持ポリシーの表示）が 4 キーだけ使い
	// 続けるので、それらを除いて外す。
	const KEEP_AUDIT = [
		'audit.retentionDaysValue',
		'audit.retentionRowsValue',
		'audit.retentionRowsUnlimited',
		'audit.retentionUnlimited'
	];
	// 試し表示の帯（MessageTrialBand.svelte、ADR-0044「試し表示」）はシェルに残る（差し替え口の無い display では
	// 何も描かない）。帯の文言は `messageOverrides.` で始まるので、その分だけ残す。帯にキーを足したらここにも足す。
	const KEEP_TRIAL_BAND = [
		'messageOverrides.trialRegion',
		'messageOverrides.trialBand',
		'messageOverrides.trialEnd',
		'messageOverrides.trialFailed',
		'messageOverrides.trialReload',
		'messageOverrides.trialEndedGone',
		'messageOverrides.trialEndedMismatch',
		'messageOverrides.trialDismiss',
		'messageOverrides.trialLeaving'
	];
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(
			file,
			`${label}: users.* / audit.*（設定画面が使う4キーを除く）/ messageOverrides.*（試し表示の帯の9キーを除く）/ trash.* / nav キー除去`,
			['users', 'audit', 'messageOverrides', 'trash', 'nav.users', 'nav.auditLog'],
			[...KEEP_AUDIT, ...KEEP_TRIAL_BAND]
		);
}

// --- dashboard（/dashboard を外し、ホームを /monitor に向ける）--------------
//
// display-preset-plan.md §3.3: dock / charts / items 集計を失ったダッシュボードを
// 残す価値が無いので、ページごと外して `/monitor` をホームにする。
// `/monitor` の実体（ナビ項目・ページ・文言）は次の `applyDisplayDefaults()` が
// 足す — ここは「外す」と「リダイレクト先の付け替え」だけ。

function removeDashboard() {
	removeDir(`${APP}/src/routes/(app)/dashboard`, 'dashboard 画面削除');
	// #716 W1・W3: ページだけが使う登録（ウィジェット・KPI）・データの読み込み・共有の期間・部品。items の集計
	// （dashboard.ts、removeItems が消す）に依存するので、ページと一緒に外す。
	for (const name of [
		'dashboardWidgets.ts',
		'dashboardWidgets.test.ts',
		'dashboardKpis.ts',
		'dashboardData.svelte.ts',
		'dashboardData.svelte.test.ts',
		'dashboardDrill.ts',
		'dashboardDrill.test.ts',
		'dashboardPeriod.ts',
		'dashboardPeriod.test.ts'
	])
		removeFile(`${APP}/src/lib/banto/${name}`, `${name} 削除`);
	removeFile(DASH_KPI_STRIP, 'DashboardKpiStrip.svelte 削除');
	removeFile(
		`${APP}/src/lib/components/BackupReminder.svelte`,
		'BackupReminder.svelte（ダッシュボードのお知らせ）削除'
	);
	removeDir(DASH_WIDGET_DIR, 'ダッシュボードのウィジェットの部品 削除');
	swapText(
		ROOT_PAGE_TS,
		'routes/+page.ts: ルートのリダイレクト先を /monitor に',
		`// The root path only dispatches: guests to /login, users to /dashboard\n// (the (app) layout guard handles the auth check).\nexport function load(): never {\n\tredirect(307, resolve(\`dashboard\`));\n}`,
		`// The root path only dispatches: guests to /login, users to /monitor\n// (the (app) layout guard handles the auth check).\nexport function load(): never {\n\tredirect(307, resolve(\`monitor\`));\n}`
	);
	// login ページの goto は全箇所とも同じ式（swap は全出現を置換する）。
	// kit 3 の `resolve()` はルート ID で型付けされるので、`monitor` は
	// `applyDisplayDefaults()` が置く `(app)/monitor` が在って初めて型が通る
	// （check は display の全工程を適用した後に走る）。
	swapText(
		LOGIN,
		'login: ログイン後の遷移先を /monitor に',
		`goto(resolve(\`dashboard\`))`,
		`goto(resolve(\`monitor\`))`
	);
	for (const [file, label] of [
		[MSG_JA, 'messages/ja'],
		[MSG_EN, 'messages/en']
	])
		removeMessageKeys(file, `${label}: dashboard.* / panels.* キー除去`, ['dashboard', 'panels']);
}

// --- display の「足す」工程 --------------------------------------------------
//
// 冒頭 doc のとおり、ここが scaffold 唯一の additions。足すのは2種類だけ:
//   (a) **テンプレート本体に既にあるトグルの既定値の反転**
//       （`FIRST_BOOT_SETTINGS` / `KIOSK_DEFAULT` / `banto.i18n`）。
//   (b) **`scripts/lib/templates/display/` の雛形の複製**（`/monitor` ページ）
//       と、それを繋ぐ最小の配線（ナビ1行 + 文言キー1つ）。
// 出力にしか無いロジックは作らない（plan §2 原則 1）。冪等性・`--strict` の
// 扱いは removers と同じ（`swap` は「置換後の値が在る＝適用済み」、`addFile` は
// 「同内容で既存＝適用済み」）。

function applyDisplayDefaults() {
	// (a) 既定値の反転 -------------------------------------------------------
	// 初回起動シード（新しい DB の最初の起動で 1 回だけ書かれる。seed 済みの印
	// `first_boot.seeded` が無いときに書く。D1-a、ADR-0034 §5）。
	// キー文字列は crates/banto-admin-services/src/settings.rs の
	// KEY_* 定数と一致させること。
	swapText(
		FIRST_BOOT,
		'first_boot: FIRST_BOOT_SETTINGS に display の既定を設定',
		`pub const FIRST_BOOT_SETTINGS: &[(&str, &str)] = &[];`,
		`pub const FIRST_BOOT_SETTINGS: &[(&str, &str)] = &[\n` +
			`    ("auth.disabled", "true"),\n` +
			`    ("auth.disabled_role", "admin"),\n` +
			`    ("server.viewer_public", "true"),\n` +
			`    ("server.enabled", "true"),\n` +
			`    ("server.bind", "0.0.0.0"),\n` +
			`];`
	);
	// 空 const 前提のユニットテストを、新しい既定を検証する形に置き換える。
	swapText(
		FIRST_BOOT,
		'first_boot: 既定シードのテストを display 版に',
		`    async fn seed_first_boot_settings_writes_no_setting_with_todays_empty_const() {\n` +
			`        let settings = service().await;\n` +
			`        let wrote = seed_first_boot_settings(&settings).await.unwrap();\n` +
			`        assert!(wrote);\n` +
			`        assert_eq!(settings.get("server.viewer_public").await.unwrap(), None);\n` +
			`    }`,
		// ADR-0034 §10（C1）: 実 migration（0001〜0015）を当てた DB で、display の既定が
		// 入り、公開閲覧が有効になる（`service()` は `db::migrate_memory`）。
		`    async fn seed_first_boot_settings_writes_the_display_defaults() {\n` +
			`        let settings = service().await;\n` +
			`        let wrote = seed_first_boot_settings(&settings).await.unwrap();\n` +
			`        assert!(wrote);\n` +
			`        let server = settings.server_config().await.unwrap();\n` +
			`        assert!(server.enabled);\n` +
			`        assert!(server.viewer_public);\n` +
			`        assert_eq!(server.bind, "0.0.0.0");\n` +
			`        assert!(settings.auth_config().await.unwrap().disabled);\n` +
			`    }`
	);
	// キオスクシェル（D1-b。サイドバー折り畳み既定 + ヘッダのコンパクト化 +
	// 全画面ボタン）。
	swapText(
		SETTINGS_STORE,
		'settings: KIOSK_DEFAULT を true に',
		`export const KIOSK_DEFAULT = false;`,
		`export const KIOSK_DEFAULT = true;`
	);
	// i18n opt-out（D1-c。conventions §13）。`raw-jp-in-app` と
	// `check-i18n-nonempty` が自身をスキップする。
	swapText(APP_PKG, 'package.json: banto.i18n を raw に', `"i18n": "keys"`, `"i18n": "raw"`);

	// (b) /monitor -----------------------------------------------------------
	copyTemplate(
		'display/monitor/+page.svelte',
		`${APP}/src/routes/(app)/monitor/+page.svelte`,
		'monitor ページ配置'
	);
	// ナビは dashboard 行を置き換える（アイコンキーも dashboard → monitor に
	// 改名して LayoutDashboard を流用する）。`publicViewer: true` が
	// `(app)/+layout.ts` のガードの着地点（＝合成 viewer のホーム）になる。
	swapText(
		NAV,
		'nav: /dashboard 行を /monitor に置換',
		`\t{ path: '/dashboard', labelKey: 'nav.dashboard', icon: 'dashboard', publicViewer: true },\n`,
		`\t{ path: '/monitor', labelKey: 'nav.monitor', icon: 'monitor', publicViewer: true },\n`
	);
	swapText(
		NAV,
		'nav: NavIconKey union を monitor に',
		`NavIconKey = 'dashboard' | `,
		`NavIconKey = 'monitor' | `
	);
	swapText(
		NAV,
		'nav: NavLabelKey union を nav.monitor に',
		`'nav.dashboard' | `,
		`'nav.monitor' | `
	);
	swapText(
		NAV,
		'nav: publicViewer の doc コメントを更新',
		`\t * public-viewer session. Template default: \`/dashboard\` and \`/items\`.`,
		`\t * public-viewer session. display preset default: \`/monitor\` only.`
	);
	swapText(
		NAV_ICONS,
		'navIcons: dashboard エントリを monitor に改名',
		`\tdashboard: LayoutDashboard,\n`,
		`\tmonitor: LayoutDashboard,\n`
	);
	// 文言キーは1つだけ足す（`banto.i18n = "raw"` でもナビのラベルは Paraglide
	// 経由のまま = サイドバー/ページタイトルの解決経路を変えない）。
	addMessageKey(MSG_JA, 'messages/ja: nav.monitor 追加', 'nav.settings', 'nav.monitor', 'モニター');
	addMessageKey(MSG_EN, 'messages/en: nav.monitor 追加', 'nav.settings', 'nav.monitor', 'Monitor');
}

// --- 実行 -------------------------------------------------------------------

// --- banto 本体専用のもの（全プリセット共通で除去、#271） --------------------
//
// 外部利用 fixture（fixtures/external-consumer/）と、それを流すワークフロー・
// ref 書き換えスクリプト。banto 本体のリリース検証（docs/upgrading.md §8.2）に
// しか使わない。verify-architecture の rule `external-consumer-fixture` は
// fixture が無ければ対象外としてスキップする。
// ライブデモの公開とテンプレートの受け入れのワークフロー（#1335）も本体だけのもの。
// CHANGELOG の断片の仕組み（#1378）も同じで、ci.yml の step はスクリプトが無ければ飛ぶ。
function removeBantoReleaseOnly() {
	const keptDocs = keptContactDocs();
	// 資産の区間の外なので、削除系の drop ではなく置き換えで消す。
	swapText(
		'package.json',
		'root package.json: changelog スクリプト除去',
		`    "changelog:check": "node scripts/changelog-collect.mjs --check",\n` +
			`    "changelog:collect": "node scripts/changelog-collect.mjs",\n`,
		''
	);
	for (const doc of BANTO_CONTACT_DOCS) {
		if (keptDocs.has(doc.path)) continue;
		// 残すと、無い文書へ誘導する。
		for (const { path: rel, text } of doc.notices)
			swapText(rel, `${rel}: ${doc.path} への案内を除去（banto 本体専用）`, text, '');
	}
	for (const e of BANTO_RELEASE_ONLY) {
		if (keptDocs.has(e.path)) continue;
		if (e.kind === 'dir') removeDir(e.path, e.label);
		else removeFile(e.path, e.label);
	}
}

/**
 * 窓口の文書（BANTO_CONTACT_DOCS）のうち、残すものの path（#1340）。書き込みの前に呼ぶ。
 * - 本体のまま: 消す。ただし残る文書（書き換えた README など）がまだそれを指していれば、リンクが切れるので何も変えずに止める。
 * - 書き換え済み: README の案内ごと残す。banto の報告先が残っていれば知らせる。
 *   ほかの本体専用のもの（changelog.d/ など）へのリンクが残っていれば、同じく何も変えずに止める
 *   （check-doc-links は派生アプリでこのリンク切れを許すので、ここで見つける）。
 */
function keptContactDocs() {
	const read = (rel) => {
		const abs = path.join(repoRoot, rel);
		return fs.existsSync(abs) ? fs.readFileSync(abs, 'utf8').replaceAll('\r\n', '\n') : null;
	};
	const kept = new Set();
	const removed = [];
	for (const doc of BANTO_CONTACT_DOCS) {
		const body = read(doc.path);
		if (body === null) continue;
		if (crypto.createHash('sha256').update(body).digest('hex') === doc.sha256) {
			removed.push(doc);
			continue;
		}
		kept.add(doc.path);
		console.log(`${doc.path} は書き換え済みなので、README の案内と一緒に残します。`);
		if (body.includes(doc.contact))
			console.warn(
				`警告: ${doc.path} に banto の報告先（${doc.contact}）が残っています。` +
					'アプリの問題の報告が banto へ届かないか、日本語・英語の両方を確かめてください。'
			);
	}
	for (const doc of removed) {
		const linking = [...doc.notices, ...[...kept].map((rel) => ({ path: rel, text: '' }))]
			.filter(({ path: rel, text }) => read(rel)?.replace(text, '').includes(doc.path))
			.map((n) => n.path);
		if (linking.length > 0)
			fail(
				`${linking.join('・')} が ${doc.path} を指していますが、${doc.path} は banto の報告先のままなので消す対象です。` +
					`${doc.path} を自分のアプリの内容に書き換えるか、${linking.join('・')} の案内を消してから、もう一度実行してください（何も変更していません）。`
			);
	}
	const goneToo = BANTO_RELEASE_ONLY.map((e) => e.path).filter(
		(p) => !BANTO_CONTACT_DOCS.some((d) => d.path === p) && fs.existsSync(path.join(repoRoot, p))
	);
	for (const rel of kept) {
		const links = [...read(rel).matchAll(/\]\((?:\.\/)?([^)#\s]+)/g)].map((m) => m[1]);
		const broken = goneToo.filter((p) => links.some((l) => l === p || l.startsWith(`${p}/`)));
		if (broken.length > 0)
			fail(
				`${rel} が ${broken.join('・')} を指していますが、banto 本体専用なので消す対象です。` +
					`${rel} からその案内（日本語・英語の両方）を消してから、もう一度実行してください（何も変更していません）。`
			);
	}
	return kept;
}

const REMOVERS = {
	charts: removeCharts,
	dock: removeDock,
	glass: () => {
		removeGlass();
		removeGlassSrcTauri();
	},
	controlRoom: removeControlRoom,
	commandPalette: removeCommandPalette,
	attachments: removeAttachments,
	report: removeReport,
	tree: removeTree,
	configDrafts: removeConfigDrafts,
	touchKeys: removeTouchKeys,
	pdfViewer: removePdfViewer,
	lineItems: removeLineItems,
	comments: removeComments,
	// display 専用（PRESETS.display からのみ選ばれる）。
	items: removeItems,
	adminPages: removeAdminPages,
	dashboard: removeDashboard,
	displayDefaults: applyDisplayDefaults
};

// 前半（オプション資産）は remove-optional-assets.md の資産並び順。remover 間はテキスト領域が
// 独立なので順序非依存。
//
// 後半（display 専用）は**順序依存**なので、この並びを崩さないこと:
//   - `items` は attachments / report / tree より後（それらが items のファイル
//     やマニフェスト行を先に触るアンカーを持つ）。configDrafts も items より前に置く
//     （同じ Rust のファイルを触るが、印の領域は重ならない）。touchKeys も items より前
//     （display の e2e の置き換えが `e2e/demo` を丸ごと消す前に、自分の spec を消す）。pdfViewer も同じ並び
//     （touchKeys の後。`/ui-demo` の印の領域は重ならない）。lineItems も items より前
//     （同じ Rust のファイルを触るが、印の領域は重ならない。`items` には依存しない）。
//     comments も items より前（印の領域は重ならない。添付の remover のアンカーとも重ならない）。
//   - `adminPages` / `dashboard` は `items` より後（navigation.ts の union を
//     順番に縮めていくため）。
//   - `displayDefaults` は最後（縮み切った union に /monitor を足す）。
const ORDER = [
	'charts',
	'dock',
	'glass',
	'controlRoom',
	'commandPalette',
	'attachments',
	'report',
	'tree',
	'configDrafts',
	'touchKeys',
	'pdfViewer',
	'lineItems',
	'comments',
	'items',
	'adminPages',
	'dashboard',
	'displayDefaults'
];

/**
 * 各工程の「適用済みか」を判定する印（template-edit.mjs の `beginStep`）。
 * **その工程自身が消すファイル/ディレクトリ**を選ぶ（消さないものを選ぶと
 * 2 回目の適用も初回適用と判定されて落ちる。scaffold.test.mjs の再実行テスト）。
 * 印がまだ在れば初回適用で、削除パターン（drop / cutRegion / cutEnd /
 * removeMessageKeys）が見つからなければ失敗にする。印が既に無ければ再実行で、
 * 見つからない＝適用済み。印は工程の開始時に 1 度だけ見るので、工程の途中で
 * 消してもその工程の判定は変わらない。
 *
 * displayDefaults は「足す」工程で削除系の編集を持たない（swap / addFile /
 * addMessageKey だけで書く）ので印は `null`。印が `null` の工程で削除系を呼ぶと
 * editRemoval が投げる（共通工程の bantoReleaseOnly も同じ）。足す工程に
 * 削除系が要るようになったら、その工程が消す印をここに足すこと。
 */
const STEP_MARKERS = {
	charts: `${APP}/src/lib/components/dashboard/charts`,
	dock: `${APP}/src/lib/components/dashboard/MemoWidget.svelte`,
	glass: 'packages/theme/src/css/banto-glass.css',
	controlRoom: 'packages/theme/src/css/banto-control-room.css',
	commandPalette: `${APP}/src/lib/components/CommandPalette.svelte`,
	attachments: 'crates/banto-attachments',
	report: `${APP}/src/lib/banto/reports`,
	tree: `${APP}/src/lib/banto/treeSample.ts`,
	configDrafts: `${APP}/core/migrations-sqlite/0016_config_drafts.sql`,
	touchKeys: TOUCH_KEYS_MESSAGES,
	pdfViewer: PDF_VIEWER_MESSAGES,
	lineItems: LINE_ITEMS_SERVICE,
	comments: COMMENT_WIRING,
	items: `${APP}/core/src/items.rs`,
	adminPages: `${APP}/src/lib/banto/usersAdmin.ts`,
	dashboard: `${APP}/src/routes/(app)/dashboard`,
	displayDefaults: null
};

/** `--interactive` の custom モードで個別トグルできる資産（オプション資産だけ）。 */
const CUSTOM_TOGGLEABLE = OPTIONAL_ASSETS;

/** ORDER のうち「足す」工程（削除ではない）。表示を分けるためだけの集合。 */
const ADDITIONS = new Set(['displayDefaults']);

/** 選択内容を「削除 … / 追加 …」の1〜2行にまとめる（--dry-run と本適用で共用）。 */
function describeSelection(toRemove) {
	const picked = ORDER.filter((a) => toRemove.has(a));
	if (picked.length === 0) return '削除する資産: なし（full 相当。検証のみ）';
	const removed = picked.filter((a) => !ADDITIONS.has(a));
	const added = picked.filter((a) => ADDITIONS.has(a));
	const lines = [];
	if (removed.length > 0) lines.push(`削除する資産: ${removed.join(', ')}`);
	if (added.length > 0)
		lines.push(`足す工程: ${added.join(', ')}（既定値の反転 + /monitor の雛形）`);
	return lines.join('\n');
}

// --- 対話モード（--interactive/-i）-----------------------------------------
//
// ここで作るのは `toRemove`（削除する資産の Set）だけ。それ以降は --preset と
// 完全に同じ削除ループ・report・次のステップ表示を共有する（plan §7.3 の
// 「対話は入力を作るだけ、削除ロジックは単一」という要件）。

const PRESET_DESCRIPTIONS = {
	minimal:
		'コアのみ（charts/dock/Glass/control-room/コマンドパレット/添付/帳票/ツリー/画面内キー・PDF の表示の見本・明細行の作例・コメントを全削除）',
	standard:
		'dock+charts+パレット+Glass+control-room 同梱（添付・帳票・ツリー・画面内キー・PDF の表示の見本・明細行の作例・コメントを削除）',
	full: '全オプション同梱（何も削除しない）',
	display:
		'表示専用（minimal + items デモ/users・audit-log 画面/ダッシュボードを削除、' +
		'/monitor・初回起動シード・キオスク・i18n raw を追加）'
};

/**
 * readline インターフェースを 1 行ずつ読む `ask()` を作る。
 *
 * 注意: `rl.question()`（readline/promises 標準 API）は使わない。pipe された
 * 非 TTY stdin では「複数行が 1 チャンクで届く」→ readline が 'line' イベントを
 * 同期的に連続発火 → 2 問目以降の `question()` がリスナー登録前に流れた
 * 'line' を取りこぼして**永久に停止する**、という既知の挙動があるため
 * （このスクリプトの手動検証で再現・確認済み）。async イテレータ
 * （`rl[Symbol.asyncIterator]()`）はキューイングされるためこの問題が無く、
 * TTY・pipe どちらでも同じコードで安全に動く。モジュールは引き続き
 * `node:readline/promises` のみ（新規依存なし、conventions §3）。
 * 入力が尽きた（EOF）場合は `null` を返す。
 */
function makeAsk(rl) {
	const lines = rl[Symbol.asyncIterator]();
	return async function ask(query) {
		process.stdout.write(query);
		const { value, done } = await lines.next();
		return done ? null : value;
	};
}

/** EOF（入力が尽きた）を明示的な失敗として扱う。 */
function failOnEof(value) {
	if (value === null)
		fail('対話入力が途中で終了しました（EOF）。パイプ入力の行数を確認してください');
	return value;
}

async function promptPreset(ask) {
	console.log(
		'どのプリセットを適用しますか？\n' +
			`  1) minimal  … ${PRESET_DESCRIPTIONS.minimal}\n` +
			`  2) standard … ${PRESET_DESCRIPTIONS.standard}\n` +
			`  3) full     … ${PRESET_DESCRIPTIONS.full}\n` +
			`  4) display  … ${PRESET_DESCRIPTIONS.display}\n` +
			`  5) custom   … オプション資産（${CUSTOM_TOGGLEABLE.length}種）を個別に選ぶ\n` +
			'              ※ custom で選べるのはオプション資産だけです。display の\n' +
			'                items/画面削除・追加は一括適用なので 4) を選んでください'
	);
	const byNumber = { 1: 'minimal', 2: 'standard', 3: 'full', 4: 'display', 5: 'custom' };
	const byName = new Set(['minimal', 'standard', 'full', 'display', 'custom']);
	for (;;) {
		const answer = failOnEof(await ask('番号または名前を入力してください [1-5]: ')).trim();
		if (byNumber[answer]) return byNumber[answer];
		if (byName.has(answer)) return answer;
		console.log(`入力が正しくありません: ${answer}`);
	}
}

/** [Y/n]（デフォルト Yes）を読む。空入力/y/yes は true、n/no は false。 */
async function promptYesDefaultYes(ask, question) {
	for (;;) {
		const answer = failOnEof(await ask(`${question} [Y/n]: `))
			.trim()
			.toLowerCase();
		if (answer === '' || answer === 'y' || answer === 'yes') return true;
		if (answer === 'n' || answer === 'no') return false;
		console.log(`入力が正しくありません: ${answer}`);
	}
}

/** [y/N]（デフォルト No）を読む。空入力/n/no は false、y/yes は true。 */
async function promptYesDefaultNo(ask, question) {
	for (;;) {
		const answer = failOnEof(await ask(`${question} [y/N]: `))
			.trim()
			.toLowerCase();
		if (answer === '' || answer === 'n' || answer === 'no') return false;
		if (answer === 'y' || answer === 'yes') return true;
		console.log(`入力が正しくありません: ${answer}`);
	}
}

async function promptCustomToRemove(ask) {
	const toRemove = new Set();
	console.log('オプション資産ごとに残す/削除を選んでください（Enter で既定＝残す）:');
	for (const asset of CUSTOM_TOGGLEABLE) {
		const keep = await promptYesDefaultYes(ask, `  ${asset} を残しますか?`);
		if (!keep) toRemove.add(asset);
	}
	return toRemove;
}

/**
 * 対話フロー全体（プリセット選択 → 必要なら custom → 確認）を一つの
 * readline インターフェースで進める。pipe された stdin でも取りこぼしが
 * 起きないよう、途中で `createInterface` を作り直さない（`makeAsk` 参照）。
 * `--dry-run` のときは確認を省き、そのまま toRemove を返す（既存の
 * dry-run 経路＝変更を書かない、をそのまま通す）。
 */
async function resolveInteractive() {
	if (!process.stdin.isTTY) {
		// pipe された stdin でも行単位で読めるのでそのまま動くが、TTY が無い
		// 環境（CI 等）では対話の意図が伝わりにくいので一言添える。
		console.log(
			'（標準入力がターミナルではありません。パイプ入力で対話に応答します。\n' +
				'  自動化する場合は --preset を使ってください。）'
		);
	}
	const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
	const ask = makeAsk(rl);
	try {
		const choice = await promptPreset(ask);
		const toRemove =
			choice === 'custom' ? await promptCustomToRemove(ask) : new Set(PRESETS[choice]);

		console.log(describeSelection(toRemove));

		if (args.dryRun) return toRemove;

		const confirmed = await promptYesDefaultNo(ask, '適用しますか?');
		if (!confirmed) {
			console.log('中止しました（変更はありません）。');
			process.exit(0);
		}
		return toRemove;
	} finally {
		rl.close();
	}
}

async function main() {
	const toRemove = args.preset ? new Set(PRESETS[args.preset]) : await resolveInteractive();

	console.log(
		`${args.preset ? `プリセット '${args.preset}' を適用` : '選択した内容を適用'}${args.dryRun ? '（--dry-run: 変更しません）' : ''}\n` +
			`${describeSelection(toRemove)
				.split('\n')
				.map((line) => `  ${line}`)
				.join('\n')}\n`
	);

	// 資産の選択とは独立に、全プリセット共通で最初に走らせる。
	console.log('# bantoReleaseOnly');
	beginStep(null);
	removeBantoReleaseOnly();

	removingItems = toRemove.has('items');
	for (const asset of ORDER) {
		if (!toRemove.has(asset)) continue;
		console.log(`# ${asset}`);
		beginStep(STEP_MARKERS[asset]);
		REMOVERS[asset]();
	}

	if (editor.report(args.dryRun ? '\n--dry-run: 以下を適用します\n' : '\n適用しました\n')) {
		process.exit(1);
	}

	// 内部用（verify-architecture の scaffold-acceptance-paths）。触ったパスを機械可読で
	// 出す。`--dry-run` 専用で、通常の出力・挙動は変えない。
	if (args.listTouched) {
		for (const rel of [...editor.touched].sort()) console.log(`TOUCHED ${rel}`);
		for (const rel of [...editor.removed].sort()) console.log(`REMOVED ${rel}`);
		// `process.exit()` で終えない: 出力は数十 KB あり、パイプの読み手が遅いと書き切る前に切れる。
		return;
	}

	console.log(`
次のステップ:
  1. pnpm install（削除した依存の反映）
  2. 検証: pnpm --filter admin-template check / build / cargo check
  ${toRemove.size === 0 ? '' : '3. 削除で不活性になった未使用 CSS セレクタ等は警告として残ることがあります（ビルドは緑）。\n  '}注: src-tauri（lib.rs / Cargo）はこのサンドボックスではコンパイルできないため、
  そのコード整合はコードレビューで担保します（docs/conventions.md）。attachments の
  除去は apps/admin-template/core/src/rest/tests.rs にも及ぶため、全プリセットで
  \`cargo test -p admin-template-core\` は緑を維持します。${
		toRemove.has('displayDefaults')
			? `

display の既定（docs/design/display-preset-plan.md §3.2）:
  - 初回起動シード: auth.disabled / auth.disabled_role=admin / server.viewer_public /
    server.enabled / server.bind=0.0.0.0 を、settings テーブルが空のときだけ書き込む
    （apps/admin-template/core/src/first_boot.rs で調整できます）
  - キオスクシェル既定 ON（設定画面「外観」で戻せます）
  - package.json の banto.i18n = "raw"（UI 文言の直書きを許可。conventions §13）
  - ホームは /monitor（src/routes/(app)/monitor/+page.svelte を書き換えて使います）
  - e2e はシナリオ1本のスモークのみ。ビジュアル回帰スイートは外れています`
			: ''
	}`);
}

await main();
