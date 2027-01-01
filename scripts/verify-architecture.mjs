#!/usr/bin/env node
/**
 * アーキテクチャ規約の機械検査（improvement-plan-2026-07.md P3-5）。
 * docs/conventions.md のうち「機械で検査可能な不変条件」を CI で強制する。
 * 依存を足さない文化（conventions §3）に従い Node 標準ライブラリのみ。
 *
 * 検査する規約（違反 = exit 1。各ルールの根拠は conventions.md の該当節）:
 *   1. §2 サービス層は tauri/axum を知らない
 *      … core/src（rest/ と bin/ を除く）と banto-{core,storage,attachments}
 *        に `use axum` / `use tauri` がないこと
 *   2. §4 パッケージ間 import ゼロ … packages/星/src に `from '@banto/...'` がない
 *   3. §5 パッケージはアプリ固有 import を持たない … 同上に `$lib` / `#lib`
 *      （SvelteKit 3 の subpath imports）からの import がない
 *      加えて素の import 指定子（相対パスでも `svelte`・`svelte/*` でもないもの）が
 *      無いこと（rule `package-bare-imports`、ADR-0018 §5）。依存を宣言できない
 *      （empty-deps）のに `@lucide/svelte` 等を import すると、モノレポでは
 *      admin-template の依存が巻き上げで見えて通り、依存を持たない派生アプリでだけ
 *      壊れる。`$app/`・`@tauri-apps/`・`#lib` もここで落ちる。コメントは除いて検査。
 *      例外は `PACKAGE_DEPENDENCY_ALLOWLIST`（ADR つきの実行時の依存。宣言した
 *      パッケージの、決めたファイルからだけ import できる）
 *   4. §7 {@html} は許可リストの2箇所のみ
 *   5. §9 コンポーネント CSS に生の色値を書かない
 *      … packages（theme を除く）の .svelte <style> ブロックに hex/rgb()/hsl()
 *        がない（コメントは除去してから検査。許可リストは理由付きで下記）
 *   6. §4 パッケージの dependencies / peerDependencies は空
 *      （例外は `PACKAGE_DEPENDENCY_ALLOWLIST` の 1 件: `@banto/pdf-viewer-svelte` の
 *      `pdfjs-dist`、ADR-0041。許した依存が宣言から消えても落ちる）
 *   7. ドキュメント整合性: docs/・README・AGENTS・CLAUDE の `@banto/*` 参照が
 *      実在パッケージのみ（conventions の不変条件ではなくドキュメントと実装の
 *      ドリフト対策。実在しない `@banto/grid-core` 等の掲載を防ぐ）
 *   8. §1 REST/Tauri 両経路対称 … mutating 操作が両経路に存在するかを
 *      DUAL_PATH マニフェスト + 完全性チェックで担保（片側だけ足すのを捕捉）。
 *      maintainability-review-2026-07.md CR-1。ロール床（CR-6）と、ユーザーへ個別に
 *      付ける権限のガード（PERMISSION_PAIRS、Issue #697）も両経路で照合する。
 *      設定の下書き（Issue #938）の口とコマンドは、床と権限をアプリの配線の
 *      `ConfigDraftsAccess { .. }` から読み、対の両端が同じ役目であることも見る
 *      （scripts/lib/config-drafts-gates.mjs、テストあり）
 *   9. §6 セキュリティ不変条件（grep 可能なもの、CR-2）:
 *      NewAttachment に mime フィールド無し / settings_get·set は Admin 対称
 *  10. §13 app 層コンポーネントに生の日本語リテラルが無い
 *      … apps/admin-template/src の .svelte（生成物 paraglide/ を除く）に
 *        コメント外の語構成日本語（ひらがな/カタカナ/CJK）が無いこと
 *  11. §11 マイグレーション方言のファイル名対称 … migrations-{sqlite,postgres}/
 *      のファイル名/連番が1対1（片系統だけ足すと該当 backend で静かに欠落）。
 *      中身の型差は §11 の意図的分岐でレビュー担保。ADR-0008。
 *      11b: クレートの試験が持つ設定の下書きの表の写し（3 つ）が、
 *      `0016_config_drafts.sql`（両方言）と一致する（Issue #938）
 *      11c: migration の 2 つの組（従来の組と、参加のアプリ向けの土台だけの組
 *      `migrations-joiner-*`）で、土台の表の列・制約・索引の定義が一致し、同じ版・同じ中身の
 *      ファイルが無い（ADR-0042 段 B6c。scripts/lib/migration-sets.mjs、テストあり）
 *  12. §6 CSP 2定義のディレクティブ単位一致 … security_headers.rs の const と
 *      tauri.conf.json の app.security.csp が connect-src の IPC 差分を除き一致。
 *      ADR-0008
 *  13. 外部利用 fixture（fixtures/external-consumer/、#271）の対象の漏れ …
 *      packages/ のうち .svelte.ts を持つもの ⊆ fixture の dependencies ∩
 *      +page.svelte の import、fixture の optimizeDeps.exclude = その集合、
 *      crates/ の全 crate = fixture の rust/Cargo.toml の banto の Git 依存、
 *      npm と Cargo の ref が 1 つに揃っていること、fixture の Vite／Svelte 系の
 *      範囲指定が apps/admin-template/package.json と文字列で一致すること
 *  14. scaffold が編集するファイル（全プリセットの `--dry-run --list-touched`）⊆
 *      template-acceptance.yml の push / pull_request 両方の paths の glob。
 *      足し忘れると受け入れ CI が走らず、アンカー切れが静かに潜伏する。ADR-0008
 *  15. §9 文字サイズと枠線幅の生値を書かない（theme-dimension-tokens.md §7 D8）
 *      … packages/星/src（theme を含む。トークン定義はカスタムプロパティなので
 *        対象外になる）と apps/admin-template/src の .svelte <style> と .css で、
 *        font-size / font と border・outline 系の幅に生の絶対値が無いこと。
 *        余白は見ない。判定は scripts/lib/raw-dimensions.mjs（テストあり）
 *  17. §1 添付の upload・読み取り・削除は親の判定（attachment_wiring のガード）を通る
 *      … REST（core/src/rest）と Tauri（src-tauri/src/lib.rs）が
 *        AttachmentsService の list_for_record / read_body / read_thumbnail を
 *        直接呼ばず、upload の前に uploadable_attachment_parent を、delete の前に
 *        deletable_attachment を呼ぶこと（Issue #1129）
 *  16. §4 app 層の `lib/resource/`（リソースの画面の共通部品、ADR-0030）はオプションの
 *      資産を import しない … `@banto/*` はコアのパッケージだけ、`#lib`・相対の import は
 *      scaffold のどれかのプリセットが消すファイルを指さない（後者は banto 本体だけ）
 *  18. §3・§4 `crates/banto-identity`（ADR-0042）は純粋な部品 … 依存は名前を挙げた一覧だけ、
 *      src に unsafe・ファイル・通信・時計なし。`ed25519-dalek` を直接引くのはこの crate だけ。
 *      この crate に依存してよいのは banto-admin-services・banto-server の optional な依存だけ
 *  20. §1 レコードのコメントの読み書きは判定（comment_wiring の 5 つの関数）を通る
 *      … REST（core/src/rest）と Tauri（src-tauri/src/lib.rs）が CommentsService の
 *        list_for_record / get / create / update / delete を直接呼ばず、`CommentCaller` は
 *        各経路の `fn comment_caller` だけが作ること（Issue #1365）
 *  19. §9 `backdrop-filter` は `-webkit-` を先、無印を後ろに書く … 逆だと本番ビルドの圧縮が無印を
 *      捨て、Chromium・Firefox でぼかしが消える。対象は 15 と同じ。判定は
 *      scripts/lib/backdrop-filter-order.mjs（テストあり）
 *
 * 許可リストへの追加は「設計判断としてコード内コメントで正当化されている」
 * ことを条件とし、理由をここに1行で書く（レビュー対象）。
 */
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { readI18nMode } from './lib/i18n-mode.mjs';
import { collectScaffoldTouchedFiles } from './lib/scaffold-touched.mjs';
import { findRawDimensions } from './lib/raw-dimensions.mjs';
import { findBackdropFilterOrder } from './lib/backdrop-filter-order.mjs';
import {
	checkPermissionGuards,
	collectRestPermissionGuards,
	collectTauriPermissionGuards,
	findSseHandlersWithoutPermission
} from './lib/permission-guards.mjs';
import {
	ATTACHMENT_CALLER_BUILDER,
	attachmentCallerLiteralsOutsideBuilder,
	callerLiteralsOutsideBuilder,
	countCallerBuilders,
	directServiceCalls,
	directAttachmentDeleteCalls,
	directAttachmentUploadCalls,
	countAttachmentCallerBuilders,
	withoutTestModules
} from './lib/attachment-caller.mjs';
import { collectConfigDraftsGates } from './lib/config-drafts-gates.mjs';
import {
	compareFoundationTables,
	readSchema,
	readBaselineVersions,
	sameVersionSameContent
} from './lib/migration-sets.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

/** conventions §7: {@html} を書いてよいファイル（全エスケープ済み出力のみ）。 */
/**
 * 実行時の依存を持ってよいパッケージ（conventions §3 の「足す」側の例外。ADR が要る）。
 * rule 6（empty-deps）と rule 3 の `package-bare-imports` の両方がここを見る。
 *   - `dependencies` は、ここに書いた名前とちょうど同じであること（増えても減っても落ちる。
 *     外したのに項目が残る、を防ぐ）。`peerDependencies` は例外なく空。
 *   - その依存を import できるのは `importers` のファイルだけ（依存に触る所を 1 か所に保つ）。
 * 項目を足すのは、ADR で代替案と増加量を比べてから。小さく保つ。
 */
const PACKAGE_DEPENDENCY_ALLOWLIST = new Map([
	[
		// ADR-0041: PDF の解釈と描画（pdf.js）。自前では持てない大きさと攻撃面で、複数の下流が使う。
		'packages/pdf-viewer-svelte',
		{ dependencies: ['pdfjs-dist'], importers: ['packages/pdf-viewer-svelte/src/pdfjs.ts'] }
	]
]);

/** `file` が `spec` を import してよいか（`PACKAGE_DEPENDENCY_ALLOWLIST` の importers と依存名で判定）。 */
function isAllowlistedDependencyImport(file, spec) {
	for (const { dependencies, importers } of PACKAGE_DEPENDENCY_ALLOWLIST.values()) {
		if (!importers.includes(file)) continue;
		if (dependencies.some((dep) => spec === dep || spec.startsWith(`${dep}/`))) return true;
	}
	return false;
}

const HTML_ALLOWLIST = new Set([
	// 自前エンジン renderHtml の出力のみ（html.ts が全 text/attribute をエスケープ）
	'packages/report/src/ReportView.svelte',
	// qrcode クレート生成の SVG（LAN 接続 QR と到達確認の URL の QR。後者も LanReachCheckPanel へ渡す snippet としてこのファイルで描く）。settings-split refactor で
	// +page.svelte から ConnectivitySection.svelte へ移動（choiapp-feedback-2026-09 §3）。
	'apps/admin-template/src/routes/(app)/settings/ConnectivitySection.svelte'
]);

/** conventions §9: 生の色値を許可するファイルと、その根拠。 */
const RAW_COLOR_ALLOWLIST = new Map([
	// 印刷 CSS はテーマ非依存の白地・黒文字固定（帳票の再現性優先、
	// template-scope §3 / report-plan §3.4）
	['packages/report/src/ReportView.svelte', new Set(['#ffffff'])]
]);

/**
 * conventions §9（寸法）: 文字サイズ・枠線幅の生値を許可するファイルと、その値・根拠。
 * 小さく保つ。`0`・`em`・`%`・`var(--banto-*)`・border 系の `3px`/`4px`（強調の縁＝
 * 部品の形）は検査側で許可済みなので、ここには書かない。項目ごとに理由を書き、
 * 対象のファイルにも理由のコメントを置く。使われなくなった値は違反として報告する。
 */
const RAW_DIMENSION_ALLOWLIST = new Map([
	// 印刷 CSS はテーマ非依存（帳票の再現性優先。print.css 冒頭のコメント、report-plan §3.4）。
	// 紙の上の大きさを pt で固定し、罫線も画面のトークン（密度や上書き）に追従させない。
	['packages/report/src/print.css', { values: ['11pt', '1px'], reason: '印刷はテーマ非依存' }],
	// display プリセットの scaffold だけが置くファイル（雛形は scripts/lib/templates/display/
	// monitor/+page.svelte。banto 本体には無い）。壁掛け表示の大きな時刻は画面の幅に追従する
	// 部品の形で、文字サイズの段に入れない（雛形にも理由のコメントあり）。
	[
		'apps/admin-template/src/routes/(app)/monitor/+page.svelte',
		{ values: ['3rem', '12vw', '7rem'], reason: '表示盤の時刻は画面幅に追従する部品の形' }
	]
]);

/**
 * conventions §13: app 層コンポーネントに生の日本語リテラルを許可するファイル
 * と、その根拠。文言はキー経由（Paraglide messages）で持つのが原則で、例外は
 * 「設計判断としてコード内コメントで正当化されている」ことを条件に追加する。
 * 現状なし。
 */
const RAW_JP_ALLOWLIST = new Set([]);

/**
 * 同じ検査を `.ts`（試験を除く）にも掛けたときの許可（Issue #1266 段階 4）。.svelte だけを
 * 見ていたため、`*Admin.ts` やデモ provider が作る固定文が見逃されていた。ここに載せるのは
 * 画面に出る文言ではなく、**見本データ・データ上の識別子・検索語**だけ。理由を必ず書く。
 */
const RAW_JP_TS_ALLOWLIST = new Map([
	['apps/admin-template/src/lib/banto/sampleData.ts', '見本データ（items の行）'],
	// [scaffold:line-items] begin
	['apps/admin-template/src/lib/banto/quotes/sampleQuotes.ts', '見本データ（見積と明細）'],
	// [scaffold:line-items] end
	['apps/admin-template/src/lib/banto/treeSample.ts', '見本データ（ツリー）'],
	['apps/admin-template/src/lib/banto/providers/demoUsers.ts', '見本データ（デモのユーザー）'],
	['apps/admin-template/src/lib/banto/providers/demoAuditLog.ts', '見本データ（デモの監査ログ）'],
	['apps/admin-template/src/lib/banto/providers/demoSessions.ts', '見本データ（デモのセッション）'],
	['apps/admin-template/src/lib/banto/providers/demo.ts', 'デモのアカウント名（見本データ）'],
	[
		'apps/admin-template/src/lib/banto/dashboard.ts',
		'曜日はデータ上の識別子（表示は chart-gallery の weekdayLabel が表示言語へ直す）'
	],
	[
		'apps/admin-template/src/lib/banto/loginBrand.ts',
		'アプリ名（`pnpm rename --title` が書く。名前は訳さない。§13）'
	],
	['apps/admin-template/src/lib/commands.ts', 'コマンドパレットの検索語（keywords。表示はしない）'],
	['apps/admin-template/src/routes/(app)/tree/workspace/workspaceSample.ts', '見本データ（作業台）']
]);

let failures = 0;
const results = [];

function fail(rule, file, detail) {
	failures++;
	results.push(`  ✗ [${rule}] ${file}${detail ? ` — ${detail}` : ''}`);
}

function pass(rule, summary) {
	results.push(`  ✔ [${rule}] ${summary}`);
}

/** D1-c (display-preset-plan.md, Issue #190 prep): opt-out スキップの報告。 */
function skip(rule, reason) {
	results.push(`  − [${rule}] スキップ（${reason}）`);
}

function* walk(dir, exts) {
	const abs = path.join(repoRoot, dir);
	if (!fs.existsSync(abs)) return;
	for (const entry of fs.readdirSync(abs, { withFileTypes: true })) {
		const rel = path.join(dir, entry.name);
		if (entry.isDirectory()) {
			if (entry.name === 'node_modules' || entry.name === '.svelte-kit') continue;
			yield* walk(rel, exts);
		} else if (exts.some((ext) => entry.name.endsWith(ext))) {
			yield rel.split(path.sep).join('/');
		}
	}
}

const read = (rel) => fs.readFileSync(path.join(repoRoot, rel), 'utf8');

/** 全プリセットの scaffold dry-run は重いので 1 回だけ回す（rule 14・16 が共用）。 */
let scaffoldTouchedCache = null;
const scaffoldTouched = () => (scaffoldTouchedCache ??= collectScaffoldTouchedFiles(repoRoot));

// --- 1. サービス層は tauri/axum を知らない（conventions §2） ----------------

{
	const rule = 'service-layer';
	let checked = 0;
	const dirs = [
		'apps/admin-template/core/src',
		'crates/banto-core/src',
		'crates/banto-storage/src',
		'crates/banto-attachments/src',
		'crates/banto-comments/src',
		'crates/banto-admin-services/src'
	];
	for (const dir of dirs) {
		for (const file of walk(dir, ['.rs'])) {
			// rest/ は REST の wiring 層（axum を使うのが仕事）、bin/ はサーバ起動。
			if (file.includes('/rest/') || file.includes('/bin/')) continue;
			checked++;
			const src = read(file);
			const match = src.match(/^\s*use (axum|tauri)\b/m);
			if (match) fail(rule, file, `\`use ${match[1]}\` はサービス層に持ち込まない`);
		}
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, `サービス層 ${checked} ファイルに axum/tauri 依存なし`);
}

// --- 2+3. パッケージの import 検査（conventions §4 / §5） --------------------

{
	let checked = 0;
	for (const file of walk('packages', ['.ts', '.svelte'])) {
		if (!file.includes('/src/')) continue;
		checked++;
		const src = read(file);
		if (/from\s+['"]@banto\//.test(src))
			fail('no-cross-package', file, 'パッケージ間 import は禁止（§4）');
		// `$lib` は SvelteKit 2 まで、`#lib` は SvelteKit 3 の subpath imports（#325）。
		// `import x from` / `import '...'` / `import('...')` のどれでも捕まえる。
		if (/\b(?:from|import)\s*\(?\s*['"](?:\$lib|#lib)['"/]/.test(src))
			fail('no-app-import', file, 'アプリ固有 import は禁止（§5）— client 注入にする');
	}
	if (!results.some((r) => r.includes('[no-cross-package]')))
		pass('no-cross-package', `packages ${checked} ファイルに @banto/* import なし`);
	if (!results.some((r) => r.includes('[no-app-import]')))
		pass('no-app-import', `packages に $lib / #lib import なし`);
}

// --- 2b. パッケージの素の import は svelte だけ（ADR-0018 §5） ---------------

/**
 * ソースから import 指定子を取り出す。コメント（ブロック・行・HTML）は
 * 先に除く。`from '…'`（import/export）・副作用 `import '…'`・動的 `import('…')` を拾う。
 * 行コメントは行頭か空白の直後の `//` だけを対象にし、`'https://…'` のような文字列は壊さない。
 */
function importSpecifiers(src) {
	const code = src
		.replace(/<!--[\s\S]*?-->/g, '')
		.replace(/\/\*[\s\S]*?\*\//g, '')
		.replace(/(^|\s)\/\/[^\n]*/g, '$1');
	const specs = [];
	for (const m of code.matchAll(
		/(?:(?<![\w@$.'"])from\s*|(?<![\w@$.])import\s*\(?\s*)['"]([^'"\n]+)['"]/g
	))
		specs.push(m[1]);
	return specs;
}

/** 許可: 相対パス、`svelte`、`svelte/*`。 */
const isAllowedPackageImport = (spec) =>
	spec.startsWith('./') ||
	spec.startsWith('../') ||
	spec === 'svelte' ||
	spec.startsWith('svelte/');

{
	const rule = 'package-bare-imports';
	// 対策の対策: 規則が実際に違反を捕まえる／コメントを無視することを毎回確かめる
	// （正規表現が黙って空振りして「違反ゼロ」になるのを防ぐ）。
	const bad = importSpecifiers(
		[
			"import { Inbox } from '@lucide/svelte';",
			"import '$app/navigation';",
			"const t = await import('@tauri-apps/api/core');",
			"export { x } from '#lib/foo';"
		].join('\n')
	).filter((spec) => !isAllowedPackageImport(spec));
	const ok = importSpecifiers(
		[
			"import type { Snippet } from 'svelte';",
			"import { tick } from 'svelte/internal';",
			"import x from './x.svelte';",
			"// import { Inbox } from '@lucide/svelte';",
			"/* import y from '$app/state'; */",
			'<!-- import z from "@tauri-apps/api"; -->',
			'const u = "https://example.com/a";'
		].join('\n')
	).filter((spec) => !isAllowedPackageImport(spec));
	if (bad.length !== 4 || ok.length !== 0)
		fail(
			rule,
			'scripts/verify-architecture.mjs',
			`自己検査に失敗（違反サンプル ${bad.length}/4 件検出、無害サンプル ${ok.length}/0 件誤検出）— importSpecifiers を見直す`
		);

	let checked = 0;
	for (const file of walk('packages', ['.ts', '.svelte'])) {
		if (!file.includes('/src/')) continue;
		checked++;
		for (const spec of importSpecifiers(read(file))) {
			if (isAllowedPackageImport(spec)) continue;
			if (isAllowlistedDependencyImport(file, spec)) continue;
			fail(
				rule,
				file,
				`素の import \`${spec}\` — packages/*/src は \`svelte\`・\`svelte/*\`・相対パスしか import できない（依存は空、ADR-0018 §5。例外は PACKAGE_DEPENDENCY_ALLOWLIST）`
			);
		}
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, `packages ${checked} ファイルの素の import は svelte / svelte/* のみ`);
}

// --- 4. {@html} 許可リスト（conventions §7） ---------------------------------

{
	const rule = 'html-allowlist';
	let found = 0;
	for (const dir of ['packages', 'apps/admin-template/src']) {
		for (const file of walk(dir, ['.svelte'])) {
			if (!read(file).includes('{@html')) continue;
			found++;
			if (!HTML_ALLOWLIST.has(file))
				fail(
					rule,
					file,
					'{@html} の新規使用 — conventions §7 の条件を満たすならこのスクリプトの許可リストへ理由付きで追加'
				);
		}
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, `{@html} は許可済み ${found} 箇所のみ`);
}

// --- 5. 生の色値（conventions §9。theme パッケージは集約先なので対象外） ----

{
	const rule = 'raw-colors';
	let checkedBlocks = 0;
	for (const file of walk('packages', ['.svelte'])) {
		if (!file.includes('/src/') || file.startsWith('packages/theme/')) continue;
		const src = read(file);
		const allowed = RAW_COLOR_ALLOWLIST.get(file) ?? new Set();
		for (const block of src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
			checkedBlocks++;
			const css = block[1].replace(/\/\*[\s\S]*?\*\//g, '');
			for (const hit of css.matchAll(/#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(/g)) {
				if (allowed.has(hit[0])) continue;
				fail(rule, file, `生の色値 \`${hit[0]}\` — --banto-* トークンを使う（§9）`);
			}
		}
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, `package コンポーネント ${checkedBlocks} <style> ブロックに未許可の生色値なし`);
}

// --- 6. パッケージの依存は空（conventions §4） -------------------------------

{
	const rule = 'empty-deps';
	for (const dir of fs.readdirSync(path.join(repoRoot, 'packages'))) {
		const rel = `packages/${dir}/package.json`;
		if (!fs.existsSync(path.join(repoRoot, rel))) continue;
		const pkg = JSON.parse(read(rel));
		const allowed = PACKAGE_DEPENDENCY_ALLOWLIST.get(`packages/${dir}`)?.dependencies ?? [];
		const declared = Object.keys(pkg.dependencies ?? {});
		const extra = declared.filter((name) => !allowed.includes(name));
		const missing = allowed.filter((name) => !declared.includes(name));
		if (extra.length > 0)
			fail(
				rule,
				rel,
				allowed.length > 0
					? `dependencies は許可リストの ${allowed.join(', ')} だけであること（§3・§4）: ${extra.join(', ')}`
					: `dependencies は空であること（§4）: ${extra.join(', ')}`
			);
		if (missing.length > 0)
			fail(
				rule,
				rel,
				`許可リストの依存 ${missing.join(', ')} が dependencies に無い — もう使わないなら PACKAGE_DEPENDENCY_ALLOWLIST から外す`
			);
		if (pkg.peerDependencies && Object.keys(pkg.peerDependencies).length > 0)
			fail(
				rule,
				rel,
				`peerDependencies は空であること（§4）: ${Object.keys(pkg.peerDependencies).join(', ')}`
			);
	}
	for (const dir of PACKAGE_DEPENDENCY_ALLOWLIST.keys())
		if (!fs.existsSync(path.join(repoRoot, dir, 'package.json')))
			fail(rule, dir, 'PACKAGE_DEPENDENCY_ALLOWLIST の項目のパッケージが無い — 項目を外す');
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(
			rule,
			`全パッケージの dependencies/peerDependencies が空（ADR つきの例外 ${PACKAGE_DEPENDENCY_ALLOWLIST.size} 件を除く）`
		);
}

// --- 7. docs 内の @banto/* 参照は実在パッケージのみ（ドキュメント整合性） ----

{
	const rule = 'docs-package-refs';
	// 実在パッケージ名は packages/*/package.json から動的取得（追加/改名に自動追従）。
	const realPackages = new Set();
	for (const dir of fs.readdirSync(path.join(repoRoot, 'packages'))) {
		const rel = `packages/${dir}/package.json`;
		if (!fs.existsSync(path.join(repoRoot, rel))) continue;
		realPackages.add(JSON.parse(read(rel)).name);
	}
	// 「存在しないパッケージ」を意図的にスコープ付きで名指しする場合のみ許可（理由付き）。
	// 作らないと決めた grid-core/dock-core はスコープ無しで書くこと。
	const DOCS_PACKAGE_REF_ALLOWLIST = new Set([]);
	const docFiles = [
		'README.md',
		'README.en.md',
		'AGENTS.md',
		'CLAUDE.md',
		...walk('docs', ['.md'])
	];
	let checkedRefs = 0;
	for (const file of docFiles) {
		if (!fs.existsSync(path.join(repoRoot, file))) continue;
		const src = read(file);
		for (const m of src.matchAll(/@banto\/[a-z0-9-]+/g)) {
			const ref = m[0];
			checkedRefs++;
			if (realPackages.has(ref) || DOCS_PACKAGE_REF_ALLOWLIST.has(ref)) continue;
			fail(
				rule,
				file,
				`実在しないパッケージ参照 \`${ref}\` — packages/ に無い。存在しないことを述べたいならスコープ無し（例: \`grid-core\`）で書くか、意図的なら許可リストへ理由付きで追加`
			);
		}
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, `docs/README/AGENTS/CLAUDE の @banto/* 参照 ${checkedRefs} 件すべて実在`);
}

// --- 8. REST/Tauri 両経路対称（conventions §1、maintainability-review CR-1） ---
//
// このテンプレートの背骨の不変条件（§1）: mutating 操作は REST 経路と Tauri
// 経路の両方で同一の認可・監査を通す。AI が「片方の経路にだけ mutating
// コマンドを足す」ミスをしても、従来は落ちる検査が一つも無かった（しかも
// src-tauri はこのサンドボックスでコンパイルできず実行でも気づけない）。
//
// 自動対応は不可（REST ハンドラ名と Tauri コマンド名は食い違い、mutating でも
// desktop-only が多数、POST でも *_list は読み取り）。そこで下の DUAL_PATH
// マニフェストで対応を明示し、**完全性チェック**で自己強制する: 新しい
// コマンド/ルートを分類に足さない限り CI が落ちる → 片側追加を必ず捕捉する。
//
// アンカーは信頼できる2つの一次情報のみ:
//   - Tauri: src-tauri/src/lib.rs のトップレベル `#[tauri::command] fn 名`
//   - REST : rest/mod.rs モジュール doc の「Route table」（§1 が対応表と
//            指定する成果物。実ルート宣言との同期は下の doc-sync で担保）
//
// 分類はリポジトリ所有者が確認済み（maintainability-review-2026-07.md §3、
// 2026-07-21）。desktop-only / read の判断を変えるときはここを更新する。
{
	const rule = 'two-path-symmetry';

	// mutating な dual-path 操作: REST と Tauri の両方に存在しなければならない。
	// rest は "METHOD /path"（クエリ文字列は除く）。backups の復元系は経路が
	// 非対称（Tauri は stage→再起動適用、REST は from-upload/from-existing）
	// なので、2つの REST ルートを同一 Tauri コマンドに対応させる（所有者確認済み）。
	// `role` は期待するロール床（CR-6, 2026-07-22）。宣言した対だけロール床の
	// 対称も照合する（下記 (e)）。auth 系（公開 / 認証のみで resource ロール床が
	// 無い）は role を付けず、存在チェックのみ対象にする。
	const DUAL_PATH = [
		// `pnpm banto add resource` が新しいリソースの対をこの下に足す（下の TAURI_READ・
		// REST_READ も同じ。docs/recipes/add-resource.md）。
		// [banto:add-resource:dual-path]
		// [scaffold:line-items] begin
		// 明細行の作例（Issue #1360）。明細だけの口は無いので、親の 3 つの書き込みが全部。
		{ tauri: 'quotes_create', rest: 'POST /api/quotes', role: 'Editor' },
		{ tauri: 'quotes_update', rest: 'PUT /api/quotes/{id}', role: 'Editor' },
		{ tauri: 'quotes_delete', rest: 'DELETE /api/quotes/{id}', role: 'Editor' },
		// [scaffold:line-items] end
		{ tauri: 'auth_login', rest: 'POST /api/auth/login' },
		{ tauri: 'auth_logout', rest: 'POST /api/auth/logout' },
		{ tauri: 'auth_change_password', rest: 'POST /api/auth/change-password' },
		{ tauri: 'items_create', rest: 'POST /api/items', role: 'Editor' },
		{ tauri: 'items_update', rest: 'PUT /api/items/{id}', role: 'Editor' },
		{ tauri: 'items_delete', rest: 'DELETE /api/items/{id}', role: 'Editor' },
		{ tauri: 'items_bulk_delete', rest: 'POST /api/items/bulk-delete', role: 'Editor' },
		// Issue #1362: 選んだ行の項目をまとめて変える（機械トークンは不可）。
		{ tauri: 'items_bulk_update', rest: 'POST /api/items/bulk-update', role: 'Editor' },
		// Issue #1361: ごみ箱から戻す（消せる人は戻せる。機械トークンは不可）。
		{ tauri: 'items_restore', rest: 'POST /api/items/restore', role: 'Editor' },
		{ tauri: 'items_import', rest: 'POST /api/items/import', role: 'Editor' },
		// Issue #1361: ごみ箱の行を完全に消す（管理者だけ。機械トークンは不可）。
		{ tauri: 'trash_purge', rest: 'POST /api/trash/purge', role: 'Admin' },
		{ tauri: 'users_create', rest: 'POST /api/users', role: 'Admin' },
		{ tauri: 'users_update', rest: 'PUT /api/users/{id}', role: 'Admin' },
		{ tauri: 'users_delete', rest: 'DELETE /api/users/{id}', role: 'Admin' },
		{ tauri: 'users_reset_password', rest: 'POST /api/users/{id}/reset-password', role: 'Admin' },
		{ tauri: 'users_set_disabled', rest: 'PUT /api/users/{id}/disabled', role: 'Admin' },
		{
			tauri: 'users_set_must_change_password',
			rest: 'PUT /api/users/{id}/must-change-password',
			role: 'Admin'
		},
		// Issue #1363: 利用者の分のセッションを全部切る・一覧の 1 件を切る。
		{ tauri: 'users_end_sessions', rest: 'POST /api/users/{id}/end-sessions', role: 'Admin' },
		{ tauri: 'sessions_revoke', rest: 'DELETE /api/sessions/{id}', role: 'Admin' },
		{ tauri: 'ui_settings_set', rest: 'PUT /api/ui-settings/{key}', role: 'Viewer' },
		{ tauri: 'ui_settings_delete', rest: 'DELETE /api/ui-settings/{key}', role: 'Viewer' },
		{ tauri: 'login_notice_set', rest: 'PUT /api/login-notice', role: 'Admin' },
		// Issue #1312: 一覧の共有ビューの保存（管理者だけ）。
		{ tauri: 'list_views_set', rest: 'PUT /api/list-views/{resource}', role: 'Admin' },
		// Issue #1266（ADR-0044 決定 6）: 画面の文言の上書きの保存と、標準へ戻す 2 つ（管理者だけ）。
		{ tauri: 'message_overrides_save', rest: 'PUT /api/message-overrides', role: 'Admin' },
		{
			tauri: 'message_overrides_reset',
			rest: 'DELETE /api/message-overrides/locales/{locale}/keys/{key}',
			role: 'Admin'
		},
		{
			tauri: 'message_overrides_reset_locale',
			rest: 'DELETE /api/message-overrides/locales/{locale}',
			role: 'Admin'
		},
		{
			tauri: 'message_languages_add',
			rest: 'POST /api/message-overrides/languages',
			role: 'Admin'
		},
		{
			tauri: 'message_languages_update',
			rest: 'PUT /api/message-overrides/languages/{code}',
			role: 'Admin'
		},
		{
			tauri: 'message_languages_remove',
			rest: 'DELETE /api/message-overrides/languages/{code}',
			role: 'Admin'
		},
		{ tauri: 'audit_config_apply', rest: 'PUT /api/audit-log/config', role: 'Admin' },
		{ tauri: 'machine_tokens_issue', rest: 'POST /api/machine-tokens', role: 'Admin' },
		{ tauri: 'machine_tokens_revoke', rest: 'DELETE /api/machine-tokens/{id}', role: 'Admin' },
		{ tauri: 'audit_log_export', rest: 'POST /api/audit-log/export', role: 'Admin' },
		{ tauri: 'backups_create', rest: 'POST /api/backups', role: 'Admin' },
		{ tauri: 'backups_config_set', rest: 'PUT /api/backups/config', role: 'Admin' },
		{ tauri: 'postgres_backups_create', rest: 'POST /api/postgres-backups', role: 'Admin' },
		{ tauri: 'backups_stage_restore', rest: 'POST /api/backups/restore', role: 'Admin' },
		{ tauri: 'backups_stage_restore', rest: 'POST /api/backups/{fileName}/restore', role: 'Admin' },
		{ tauri: 'backups_cancel_restore', rest: 'DELETE /api/backups/pending-restore', role: 'Admin' },
		{ tauri: 'backups_delete', rest: 'DELETE /api/backups/{fileName}', role: 'Admin' },
		{ tauri: 'postgres_backups_delete', rest: 'DELETE /api/postgres-backups/{id}', role: 'Admin' },
		// [scaffold:config-drafts] begin
		// 設定の下書き → 反映 → 元に戻す（Issue #938）の書き込み 9 つ。`role` は、アプリの配線の
		// `ConfigDraftsAccess { .. }`（rest/mod.rs の `config_drafts_access`）から読んだ床と照合する
		// （下の (e)。scripts/lib/config-drafts-gates.mjs）。ガードを権限に差し替えたら、
		// `PERMISSION_PAIRS` にも対を足す。
		{ tauri: 'config_lock_acquire', rest: 'POST /api/config/{target}/lock', role: 'Admin' },
		{ tauri: 'config_lock_extend', rest: 'PUT /api/config/{target}/lock', role: 'Admin' },
		{ tauri: 'config_lock_release', rest: 'DELETE /api/config/{target}/lock', role: 'Admin' },
		{ tauri: 'config_draft_put', rest: 'PUT /api/config/{target}/draft', role: 'Admin' },
		{ tauri: 'config_draft_rebase', rest: 'POST /api/config/{target}/draft/rebase', role: 'Admin' },
		{ tauri: 'config_draft_discard', rest: 'DELETE /api/config/{target}/draft', role: 'Admin' },
		{ tauri: 'config_publish', rest: 'POST /api/config/{target}/publish', role: 'Admin' },
		{ tauri: 'config_revert', rest: 'POST /api/config/{target}/revert', role: 'Admin' },
		{ tauri: 'config_unlock', rest: 'POST /api/config/{target}/unlock', role: 'Admin' },
		// [scaffold:config-drafts] end
		// [scaffold:comments] begin
		// レコードのコメント（Issue #1365）の書き込み 3 つ。床の先の判定は comment_wiring（rule 20）。
		{ tauri: 'comments_create', rest: 'POST /api/comments', role: 'Editor' },
		{ tauri: 'comments_update', rest: 'PUT /api/comments/{id}', role: 'Editor' },
		{ tauri: 'comments_delete', rest: 'DELETE /api/comments/{id}', role: 'Editor' },
		// [scaffold:comments] end
		{ tauri: 'attachments_upload', rest: 'POST /api/attachments', role: 'Editor' },
		{ tauri: 'attachments_delete', rest: 'DELETE /api/attachments/{id}', role: 'Editor' }
	];

	// ロール床を照合したい読み取り系の対（CR-6）。読み取りは rule 8 の存在対称の
	// 対象外（TAURI_READ/REST_READ）だが、ロール床の非対称は起こりうる — 実際
	// `audit_config_get`（Tauri=Viewer / REST=Admin）が非対称だった。
	const ROLE_READ = [
		{ tauri: 'audit_config_get', rest: 'GET /api/audit-log/config', role: 'Admin' },
		{ tauri: 'backups_status', rest: 'GET /api/backups/status', role: 'Admin' },
		{ tauri: 'backups_config_get', rest: 'GET /api/backups/config', role: 'Admin' },
		{ tauri: 'machine_tokens_list', rest: 'GET /api/machine-tokens', role: 'Admin' },
		// Issue #1363: ログイン中のセッションの一覧は管理者だけ。
		{ tauri: 'sessions_list', rest: 'GET /api/sessions', role: 'Admin' },
		{ tauri: 'audit_log_list', rest: 'POST /api/audit-log/list', role: 'Admin' },
		{ tauri: 'system_info', rest: 'GET /api/system/info', role: 'Admin' },
		// Issue #1266: 上書きの一覧（状態つき）は管理者だけ。配信用の読み取りは認証なしなので対象外。
		{ tauri: 'message_overrides_list', rest: 'GET /api/message-overrides/rows', role: 'Admin' },
		{
			tauri: 'message_languages_list',
			rest: 'GET /api/message-overrides/languages',
			role: 'Admin'
		},
		// [scaffold:config-drafts] begin
		// Issue #938: 設定の下書きの読み取り 5 つ（「読む」のガード。床は DUAL_PATH の 9 つと同じ読み方）。
		{ tauri: 'config_list', rest: 'GET /api/config', role: 'Admin' },
		{ tauri: 'config_get', rest: 'GET /api/config/{target}', role: 'Admin' },
		{ tauri: 'config_diff', rest: 'GET /api/config/{target}/diff', role: 'Admin' },
		{ tauri: 'config_history_list', rest: 'GET /api/config/{target}/history', role: 'Admin' },
		{
			tauri: 'config_history_get',
			rest: 'GET /api/config/{target}/history/{version}',
			role: 'Admin'
		},
		// [scaffold:config-drafts] end
		// [scaffold:comments] begin
		// Issue #1365: レコードのコメントの一覧（viewer 以上。閲覧公開には配線が出さない）。
		{ tauri: 'comments_list', rest: 'GET /api/comments', role: 'Viewer' },
		// [scaffold:comments] end
		// Issue #1312: 一覧の共有ビューの読み取り（viewer 以上）。
		{ tauri: 'list_views_get', rest: 'GET /api/list-views/{resource}', role: 'Viewer' },
		// Issue #1361: ごみ箱を使うリソースの名前（viewer 以上）と、ごみ箱の一覧（管理者だけ）。
		{ tauri: 'trash_resources', rest: 'GET /api/trash/resources', role: 'Viewer' },
		{ tauri: 'trash_list', rest: 'POST /api/trash/list', role: 'Admin' },
		// Issue #697: the app's permission catalog (admin only, both paths).
		{ tauri: 'permissions_catalog', rest: 'GET /api/permissions', role: 'Admin' }
	];

	// ユーザーへ個別に付ける権限のガードの対（Issue #697、user-permissions-plan §5）。
	// ロール床（`role`）とは別の軸で、`{ tauri, rest, permission }` の `permission` は
	// 両経路のガードに書く式（`require_permission(&state, <式>, …)` /
	// `PermissionGuard { permission: <式>, … }`、空白・先頭の `&`・末尾の `.clone()` は無視）。
	// 宣言の両端が同じ式であること、そして宣言していない権限のガードが無いこと（片方の経路
	// だけに足すミス）を (f) で照合する。テンプレートは権限を登録しないので空。派生アプリが
	// 権限で守るコマンド・ルートを足すときに、ここへ対を足す。判定は
	// scripts/lib/permission-guards.mjs（テストあり）。
	const PERMISSION_PAIRS = [];

	// REST-only（Tauri 側に対を持たないのが正しい mutating ルート）。
	// `POST /api/auth/grant/{kind}` は、登録済みの種類（grant）の固定 identity の
	// セッションを、資格情報を持たないクライアントに発行する口（ADR-0017。
	// 閲覧公開はその 1 種類）。Tauri ウィンドウに「grant に入る」という操作は
	// 存在せず（M11 ログイン不要モードは `auth_config_apply` の設定で入る別機構）、
	// 同名の Tauri コマンドを足すのは誤りなので REST のみとする。
	// desktop-only の鏡像として、ここに分類することで rule 8 (c) を通す。
	// `POST /api/reach-check`（Issue #219 段階 1、lan-reach-check-design.md §5.2）は、
	// 管理者の画面が発行した使い捨てのトークンで「別の端末から届いた」ことを記録する
	// 口。Tauri のウィンドウに「別の端末として到達する」操作は存在せず、対の Tauri
	// コマンドを作るとこのPC自身からのアクセスを確認として扱う誤りになるので REST のみ。
	// セッションは発行しない（ロール床の照合の対象外）。
	const REST_ONLY = new Set(['POST /api/auth/grant/{kind}', 'POST /api/reach-check']);

	// desktop-only（OS/ローカル統合。REST を持たないのが正しい、§1 の対称対象外）。
	const DESKTOP_ONLY = new Set([
		'vibrancy_apply',
		'autologin_enable',
		'autologin_disable',
		'server_apply',
		// Issue #219 PR-C2: makes a one-time reach-check token (memory only, not
		// audited - lan-reach-check-design D8). Only this PC's administrator
		// issues; no REST twin by design (§5.1).
		'reach_check_issue',
		// Issue #219 stage 2 (ADR-0021 decision 12): adds/removes this PC's
		// firewall rule through the UAC-elevated helper (admin, audited as
		// `firewall_change`). The firewall is this PC's - no REST twin.
		'firewall_rule_change',
		'settings_set',
		'auth_config_apply',
		// Issue #1169: takes a backup file the administrator picked on this PC into
		// `backups/` (admin, audited as `import`). LAN gets the file to the server with
		// `POST /api/backups/restore`, which reserves the restore directly; this is the
		// desktop's pair of that upload and has no REST twin (the picked file is local
		// to this PC, and a LAN client has no need to put a file in `backups/` first).
		'backups_import',
		// Issue #1071 / ADR-0040: shows a PDF of this PC's documents folder in a
		// window of the app (any role, a read - not audited). A browser has no
		// local folder to show, so there is no REST twin by design.
		'local_document_open',
		// Issue #1071: the settings screen's documents folder (`documents.dir`), admin,
		// audited like `settings_set` (the key only). Desktop-only - no REST route writes
		// `settings`, so a LAN client cannot move the folder. `documents_dir_get` is in
		// TAURI_READ below.
		'documents_dir_set',
		// pop-out のパネルの窓を開くコマンドは、ここには無い（ADR-0037）。plugin
		// `banto-tauri-panel` の `open`（`plugin:banto-tauri-panel|open`。開いている窓の id を返す `list`、窓を閉じる `close` も同じ）で、lib.rs の
		// トップレベルのコマンドではないので rule 8 の走査に入らない。データを書かず監査も無い
		// desktop-only の操作（旧 `panel_open` と同じ分類）で、REST の対は作らない。
		// Local save of a snapshot already audited by audit_log_export (#1298).
		'audit_log_save_csv',
		'backups_open_folder',
		'attachments_open_folder',
		'items_export_csv_to_folder'
	]);

	// 読み取り系（list/get/status。§1 により両経路とも監査せず、対称強制の対象外）。
	const TAURI_READ = new Set([
		// [banto:add-resource:tauri-read]
		// [scaffold:line-items] begin
		'quotes_get',
		'quotes_list',
		// [scaffold:line-items] end
		// [scaffold:comments] begin
		'comments_list',
		// [scaffold:comments] end
		'attachments_list',
		'attachments_read_body',
		'attachments_read_thumbnail',
		'audit_config_get',
		'backups_status',
		'backups_config_get',
		'machine_tokens_list',
		'audit_log_list',
		'auth_check',
		'auth_config_get',
		'auth_identity',
		'auth_resolve',
		'auth_status',
		'backups_list',
		'postgres_backups_list',
		'backups_pending',
		// Issue #1071: reads `documents.dir` for the settings screen (admin, like
		// `settings_get`). Desktop-only by nature - no REST twin.
		'documents_dir_get',
		// Issue #219 PR-B: reads this PC's Windows Firewall (admin, like
		// server_status). Desktop-only by nature - no REST twin.
		'firewall_rule_status',
		'items_get',
		'items_list',
		'list_views_get',
		'login_notice_get',
		// Issue #1266: the texts in use (no session, like `login_notice_get`) and the
		// admin's list (role floor in ROLE_READ).
		'message_languages_list',
		'message_overrides_get',
		'message_overrides_list',
		'ping',
		// Issue #219 PR-C2: the reach check of the live listener (admin, like
		// server_status). Desktop-only by nature - no REST twin.
		'reach_check_status',
		'server_status',
		// Issue #1363: the sessions of the embedded server (admin; REST twin in ROLE_READ).
		'sessions_list',
		'system_info',
		'settings_get',
		// Issue #1361: the trash (REST twins and role floors in ROLE_READ).
		'trash_list',
		'trash_resources',
		'ui_settings_get',
		// [scaffold:config-drafts] begin
		'config_list',
		'config_get',
		'config_diff',
		'config_history_list',
		'config_history_get',
		// [scaffold:config-drafts] end
		'users_list',
		// Issue #697: the permission catalog (admin; REST twin in ROLE_READ).
		'permissions_catalog',
		'vibrancy_status'
	]);

	// 読み取り系 REST ルート（GET と、body を使うため POST の *_list）。
	const REST_READ = new Set([
		// Issue #1330: 生存・準備の確認（監視・リバースプロキシ向け。認証もヘッダーも無い読み取り。
		// デスクトップは同じプロセス内なので Tauri の対は持たない）。
		'GET /api/health',
		'GET /api/health/ready',
		// [banto:add-resource:rest-read]
		// [scaffold:line-items] begin
		'GET /api/quotes/{id}',
		'POST /api/quotes/list',
		// [scaffold:line-items] end
		// [scaffold:comments] begin
		'GET /api/comments',
		// [scaffold:comments] end
		'GET /api/auth/status',
		'GET /api/machine-tokens',
		'GET /api/sessions',
		'GET /api/list-views/{resource}',
		'GET /api/login-notice',
		'GET /api/message-overrides',
		'GET /api/message-overrides/languages',
		'GET /api/message-overrides/rows',
		'GET /api/auth/check',
		'GET /api/auth/identity',
		'GET /api/events',
		'GET /api/items/{id}',
		'GET /api/users',
		'GET /api/permissions',
		'GET /api/ui-settings/{key}',
		// [scaffold:config-drafts] begin
		'GET /api/config',
		'GET /api/config/{target}',
		'GET /api/config/{target}/diff',
		'GET /api/config/{target}/history',
		'GET /api/config/{target}/history/{version}',
		// [scaffold:config-drafts] end
		'GET /api/audit-log/config',
		'GET /api/system/info',
		// Issue #1361: ごみ箱（Tauri の対とロール床は ROLE_READ）。
		'GET /api/trash/resources',
		'POST /api/trash/list',
		'GET /api/backups',
		'GET /api/backups/status',
		'GET /api/backups/config',
		'GET /api/postgres-backups',
		'GET /api/backups/{fileName}',
		'GET /api/backups/pending-restore',
		'GET /api/attachments/{id}/download',
		'GET /api/attachments/{id}/thumbnail',
		'POST /api/items/list',
		'POST /api/audit-log/list',
		'POST /api/attachments/list'
	]);

	// --- 一次情報のパース ---
	// Tauri: トップレベルのコマンド。tests は #[tauri::command] を付けないので混入しない。
	const tauriLib = 'apps/admin-template/src-tauri/src/lib.rs';
	const tauriCmds = new Set();
	if (fs.existsSync(path.join(repoRoot, tauriLib))) {
		const src = read(tauriLib);
		for (const m of src.matchAll(
			/#\[tauri::command\][^\n]*\n\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)/g
		))
			tauriCmds.add(m[1]);
	}

	// REST: rest/mod.rs の Route table（doc）。METHOD + path（クエリ除去）。
	const restRoutes = new Set();
	for (const line of read('apps/admin-template/core/src/rest/mod.rs').split('\n')) {
		const m = line.match(/^\/\/!\s*\|\s*(GET|POST|PUT|PATCH|DELETE)\s*\|\s*`([^`]+)`/);
		if (m) restRoutes.add(`${m[1]} ${m[2].split('?')[0].trim()}`);
	}

	// 実ルート宣言（doc-sync 用）: app rest/ + banto-server の .route("path")。
	// 存在確認だけなので test 由来の重複は無害（1件あれば足りる）。
	// ドメイン非依存のルータは theme C PR-C4（docs/template-scope.md §7 移行順
	// ④）で `banto-server` に移設済み。実装がどちらのクレートにあっても
	// Route table（doc）との同期とロール床の対称は同じように検査する。
	const restRouterDirs = ['apps/admin-template/core/src/rest', 'crates/banto-server/src'];
	const declaredPaths = new Set();
	for (const dir of restRouterDirs) {
		for (const file of walk(dir, ['.rs'])) {
			for (const m of read(file).matchAll(/\.route\(\s*"([^"]+)"/g)) declaredPaths.add(m[1]);
		}
	}

	// --- チェック ---
	// (a) マニフェストの両端が実在すること。
	for (const { tauri, rest } of DUAL_PATH) {
		if (!tauriCmds.has(tauri))
			fail(rule, tauriLib, `dual-path 操作の Tauri コマンド \`${tauri}\` が見つからない`);
		if (!restRoutes.has(rest))
			fail(
				rule,
				'rest/mod.rs',
				`dual-path 操作の REST ルート \`${rest}\` が Route table に無い（片側だけ変更した可能性）`
			);
	}
	// (b) Tauri 完全性: 全コマンドが dual-path / desktop-only / read のいずれか。
	const dualTauri = new Set(DUAL_PATH.map((d) => d.tauri));
	for (const cmd of tauriCmds) {
		if (dualTauri.has(cmd) || DESKTOP_ONLY.has(cmd) || TAURI_READ.has(cmd)) continue;
		fail(
			rule,
			tauriLib,
			`未分類の Tauri コマンド \`${cmd}\` — REST とペアにして DUAL_PATH に足すか、desktop-only / read に分類（§1 両経路対称）`
		);
	}
	// (c) REST 完全性: 全ルートが dual-path / read / rest-only のいずれか。
	const dualRest = new Set(DUAL_PATH.map((d) => d.rest));
	for (const route of restRoutes) {
		if (dualRest.has(route) || REST_READ.has(route) || REST_ONLY.has(route)) continue;
		fail(
			rule,
			'rest/mod.rs',
			`未分類の REST ルート \`${route}\` — Tauri コマンドとペアにして DUAL_PATH に足すか REST_READ / REST_ONLY に分類（§1 両経路対称）`
		);
	}
	// (d) doc-sync: Route table の各 path が実際の .route() 宣言に存在すること。
	for (const route of restRoutes) {
		const p = route.split(' ')[1];
		if (!declaredPaths.has(p))
			fail(
				rule,
				'rest/mod.rs',
				`Route table の \`${p}\` に対応する .route() 宣言が見当たらない（doc と実装のドリフト）`
			);
	}

	// 設定の下書き（Issue #938）のガード: (e) のロールの床と (f) の権限のガードの両方が使う。
	// 配線していないアプリ（scaffold の minimal・display）では全部が空になる。
	const configRouterFile = 'crates/banto-server/src/routes/config_drafts.rs';
	const configGates = collectConfigDraftsGates({
		appSources: [...walk('apps/admin-template/core/src/rest', ['.rs'])]
			.filter((file) => !/\/tests(?:\.rs$|\/)/.test(file))
			.map((file) => read(file)),
		routerSrc: fs.existsSync(path.join(repoRoot, configRouterFile)) ? read(configRouterFile) : '',
		libSrc: fs.existsSync(path.join(repoRoot, tauriLib)) ? read(tauriLib) : '',
		pairs: [...DUAL_PATH, ...ROLE_READ],
		routes: restRoutes
	});

	// (e) ロール床の対称（CR-6, 2026-07-22 / maintainability-review CR-6）。
	// rule 8 の (a)〜(d) は「両経路に在るか」までで、**同じロール床か**は見ない
	// （＝ `audit_config_get` の Tauri=Viewer / REST=Admin 非対称を素通しした）。
	// ここは DUAL_PATH / ROLE_READ に宣言した期待ロールに対し、Tauri 実装
	// （`require_role(&state, Role::X, …)`。thin wrapper は `<cmd>_body` に委譲する
	// ため _body フォールバックを持つ）と REST 実装（その route を束ねる
	// `RoleGuard { min: Role::X }`。無ければ `require_auth` のみ = Viewer 床）の
	// 双方が宣言と一致するか照合する。`src-tauri` はコンパイルできないため静的解析。
	if (fs.existsSync(path.join(repoRoot, tauriLib))) {
		const libSrc = read(tauriLib);
		// Tauri: 全 async fn → その本体で最初に現れる require_role の Role。
		// `require_role_with_permissions`（同じ床に加えてセッションの権限を返す。添付のコマンド、
		// Issue #1140）も同じ床として読む。
		const tauriRoles = {};
		for (const seg of libSrc.split(/\basync fn /).slice(1)) {
			const nm = seg.match(/^(\w+)/);
			if (!nm) continue;
			const rm = seg.match(
				/require_role(?:_with_permissions)?\(\s*&?\s*state\s*,\s*Role::(\w+)\s*,/
			);
			tauriRoles[nm[1]] = rm ? rm[1] : null;
		}
		const tauriRoleOf = (cmd) => tauriRoles[cmd] ?? tauriRoles[`${cmd}_body`] ?? null;

		// REST: "METHOD /path" → ロール床。各 `fn *_router` 本体（rustfmt 済みなので
		// 関数の閉じ括弧は行頭 `}`）から RoleGuard の min（無ければ require_auth=Auth）を取り、
		// その本体内の `.route("path", <verbs>(...))` の各メソッドに割り当てる。
		// 走査先は上の doc-sync (d) と同じ2ディレクトリ: ドメイン非依存のルータは
		// `banto-server`（theme C PR-C4, docs/template-scope.md §7 移行順 ④）、
		// アプリ固有の `items`/`attachments` はアプリの `rest/` にある。ロール床は
		// どちらに実装があっても同一でなければならない。
		const restRouteRole = {};
		for (const file of restRouterDirs.flatMap((dir) => [...walk(dir, ['.rs'])])) {
			for (const fnM of read(file).matchAll(/\bfn \w+_router\b[\s\S]*?\n\}/g)) {
				const body = fnM[0];
				const minM = body.match(/min:\s*Role::(\w+)/);
				const role = minM ? minM[1] : /require_auth\b/.test(body) ? 'Auth' : 'Public';
				for (const chunk of body.split('.route(').slice(1)) {
					const pathM = chunk.match(/^\s*"([^"]+)"/);
					if (!pathM) continue;
					const p = pathM[1].split('?')[0].trim();
					const methodsSeg = chunk.split(/\.with_state|\.layer|\.route\(/)[0];
					for (const vm of methodsSeg.matchAll(/\b(get|post|put|delete)\s*\(/g))
						restRouteRole[`${vm[1].toUpperCase()} ${p}`] = role;
				}
			}
		}

		// 設定の下書き（Issue #938）: `/api/config/*` の床は `config_drafts_router` の本体に無く、
		// アプリの配線の `ConfigDraftsAccess { .. }` で決まる（上の読み方だと `require_auth` だけ＝
		// Viewer と読んでしまう）。口とコマンドの役目を読み、リテラルのガードから床を上書きする。
		// 対の両端が同じ役目であることもここで見る（判定は scripts/lib/config-drafts-gates.mjs）。
		for (const [route, role] of configGates.restRoles) restRouteRole[route] = role;
		for (const [fn, role] of configGates.tauriRoles) tauriRoles[fn] = role;
		for (const problem of configGates.problems) fail(rule, tauriLib, problem);

		// `require_auth` のみ（RoleGuard 無し）は最下位ロール = Viewer 床と同値。
		const normRole = (r) => (r === 'Auth' ? 'Viewer' : r);
		const roleChecks = [...DUAL_PATH.filter((d) => d.role), ...ROLE_READ];
		for (const { tauri, rest, role } of roleChecks) {
			const want = normRole(role);
			const tr = tauriRoleOf(tauri);
			const rr = restRouteRole[rest] ?? null;
			if (normRole(tr) !== want || normRole(rr) !== want)
				fail(
					rule,
					tauriLib,
					`ロール床の非対称/不一致 \`${tauri}\` ⇔ \`${rest}\`: 期待=${role} / Tauri=${tr ?? '不明'} / REST=${rr ?? '不明'}（§1 両経路で同一の認可、CR-6）`
				);
		}
	}

	// (f) 権限のガードの対称（Issue #697）。ロール床 (e) と同じ静的解析で、
	// PERMISSION_PAIRS に宣言した対が両経路とも同じ権限を見ていること、宣言の無い
	// 権限のガードが無いことを照合する（判定は scripts/lib/permission-guards.mjs）。
	if (fs.existsSync(path.join(repoRoot, tauriLib))) {
		const tauriGuards = collectTauriPermissionGuards(read(tauriLib));
		const restGuards = new Map();
		for (const file of restRouterDirs.flatMap((dir) => [...walk(dir, ['.rs'])])) {
			for (const [route, permission] of collectRestPermissionGuards(read(file)))
				restGuards.set(route, permission);
			// アプリ独自の SSE（#935）: 層だけでは、開いた後に外れた権限で配信が続く。
			for (const { route, handler } of findSseHandlersWithoutPermission(read(file)))
				fail(
					rule,
					file,
					`SSE の \`${route}\`（${handler}）は権限の層の内側で sse_response を呼ぶのに SseContext::require_permission / reauthorize_with を呼んでいない（開いた後に権限が外れても配信が続く。docs/recipes/app-sse-stream.md、§4.3.1）`
				);
		}
		// 設定の下書きのガードを権限にしたアプリ: 口とコマンドの権限を、リテラルから足す。
		for (const [route, permission] of configGates.restPermissions)
			restGuards.set(route, permission);
		for (const [fn, permission] of configGates.tauriPermissions) tauriGuards.set(fn, permission);
		for (const problem of checkPermissionGuards({
			tauriGuards,
			restGuards,
			pairs: PERMISSION_PAIRS
		}))
			fail(rule, tauriLib, problem);
	}

	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(
			rule,
			`両経路対称: dual-path ${DUAL_PATH.length} 対（ロール床照合 ${DUAL_PATH.filter((d) => d.role).length} + read ${ROLE_READ.length}、権限のガード ${PERMISSION_PAIRS.length} 対）+ Tauri ${tauriCmds.size} コマンド / REST ${restRoutes.size} ルート（うち rest-only ${REST_ONLY.size}）を分類済み`
		);
}

// --- 9. §6 セキュリティ不変条件（grep 可能なもの、CR-2） ------------------
//
// §6 の不変条件のうち、静的テキストで確実に・低誤検知で検査できるものだけを
// 機械化する（順序依存やセマンティックなもの＝body limit の順序・監査 detail に
// 秘密を入れない等はレビュー/テスト担保のまま）。
{
	const rule = 'security-invariants';

	// A) `NewAttachment` は mime フィールドを持たない。MIME はクライアント申告を
	//    受け取らず、`detect_mime`（image::guess_format と `%PDF-` のマジックバイト）でのみ
	//    判定する（§6）。mime フィールドの再導入 = 申告 MIME を受け取る退行。
	const attFile = 'crates/banto-attachments/src/lib.rs';
	const attSrc = read(attFile);
	const structM = attSrc.match(/pub struct NewAttachment\s*\{([^}]*)\}/);
	if (!structM)
		fail(rule, attFile, 'struct NewAttachment が見つからない（検査の前提が変わった — 検査を更新）');
	else if (/(^|[\s,])mime\s*:/.test(structM[1]))
		fail(
			rule,
			attFile,
			'NewAttachment に mime フィールド — クライアント申告 MIME は受け取らない（§6、判定は detect_mime のマジックバイトのみ）'
		);

	// B) `settings_get` と `settings_set` は同一ロール（Admin）でゲートする。
	//    「同一ストアでも権限の非対称を作らない」（§6）。任意 key を読めるのは
	//    書けるのと同格の権限。ui_settings（viewer 可・自名前空間）は別コマンドで
	//    対象外。
	const libFile = 'apps/admin-template/src-tauri/src/lib.rs';
	const libSrc = read(libFile);
	const settingsRoleOf = (fnName) => {
		const m = libSrc.match(
			new RegExp(
				`async fn ${fnName}\\b[\\s\\S]{0,600}?require_role\\(\\s*&state\\s*,\\s*Role::(\\w+)\\s*,\\s*"settings"`
			)
		);
		return m ? m[1] : null;
	};
	const getRole = settingsRoleOf('settings_get');
	const setRole = settingsRoleOf('settings_set');
	if (getRole !== 'Admin' || setRole !== 'Admin' || getRole !== setRole)
		fail(
			rule,
			libFile,
			`settings_get(${getRole ?? '不明'}) と settings_set(${setRole ?? '不明'}) は同一 Admin ゲートであること（§6 権限の非対称を作らない）`
		);

	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, 'NewAttachment に mime 無し / settings_get·set は Admin 対称');
}

// --- 10. app 層コンポーネントの生日本語リテラル（conventions §13） ----------
//
// UI 文言はキー経由（Paraglide messages）で持ち、生の日本語を app 層の .svelte
// コンポーネントに直書きしない（§13、ADR-0005）。§9 の生色値
// 検査と同型: コメントを除去した本文に「語を構成する」日本語（ひらがな・
// カタカナ・CJK。区切り「・」等の句読点は翻訳対象の文言ではないので範囲外）が
// 無いことを grep で担保する。生成物（paraglide/）と辞書（messages/*.json＝
// .svelte ではない）は対象外。i18n は app 層のみ（§13）なので packages は見ない。
{
	const rule = 'raw-jp-in-app';
	const APP_PKG = 'apps/admin-template/package.json';
	const i18nMode = readI18nMode(path.join(repoRoot, APP_PKG));
	if (i18nMode === 'raw') {
		// D1-c (display-preset-plan.md, Issue #190 prep): app 層は preset
		// ごとに opt-out できる。`@banto/*` パッケージ側は messages 注入方式の
		// まま不変 — このスキップは apps/admin-template/src の検査だけに効く。
		skip(rule, `${APP_PKG} banto.i18n = "raw"`);
	} else {
		// 語を構成する日本語のみ（句読点・記号は除く）＝翻訳対象の「文言」を狙い撃つ。
		const JP = /[぀-ゟ゠-ヺー-ヿ一-鿿]/;
		// コメント除去（raw-colors と同じ割り切り）。行コメントの `//` は `http://`
		// を誤除去しないよう直前が `:` でない場合のみ落とす。
		const stripComments = (src) =>
			src
				.replace(/<!--[\s\S]*?-->/g, '')
				.replace(/\/\*[\s\S]*?\*\//g, '')
				.replace(/(^|[^:])\/\/.*$/gm, '$1');
		let checked = 0;
		// `.ts` も見る（試験は除く）。`.svelte` だけだと `*Admin.ts` の固定文を見逃す（#1266）。
		for (const file of walk('apps/admin-template/src', ['.svelte', '.ts'])) {
			if (file.includes('/paraglide/')) continue; // 生成物
			if (file.endsWith('.test.ts')) continue;
			if (RAW_JP_ALLOWLIST.has(file)) continue;
			if (file.endsWith('.ts') && RAW_JP_TS_ALLOWLIST.has(file)) continue;
			checked++;
			const lines = stripComments(read(file)).split('\n');
			for (let i = 0; i < lines.length; i++) {
				if (JP.test(lines[i]))
					fail(
						rule,
						file,
						`生の日本語リテラル（${i + 1} 行目）— messages キーに置き Paraglide 経由 \`m['...']()\` で参照する（§13）`
					);
			}
		}
		if (!results.some((r) => r.includes(`[${rule}]`)))
			pass(rule, `app 層 ${checked} 個の .svelte / .ts に生の日本語リテラルなし`);
	}
}

// --- 11. dev optimizer から .svelte.ts ソース配布パッケージを除外（issue #150 / ADR-0007）
//
// ソース配布された `.svelte.ts`（runes モジュール）は、派生アプリでは node_modules
// 実体になり Vite dev の依存オプティマイザが preprocess 無しで svelte.compileModule に
// 渡すため `import type` 等で 500 になる（ADR-0007）。対策として admin-template の
// vite.config.ts の optimizeDeps.exclude に列挙するが、新しい .svelte.ts 同梱パッケージを
// 足したときに列挙を忘れると静かに再発する。ここで「admin-template が依存し .svelte.ts を
// src/ に持つ @banto/*」= exclude リストの一致を機械検査する（scaffold の packages 同期
// トリップワイヤと同型）。
{
	const rule = 'optimizedeps-svelte-source';
	const APP_PKG = 'apps/admin-template/package.json';
	const VITE = 'apps/admin-template/vite.config.ts';
	// admin-template が依存する @banto/* のうち、src/ に .svelte.ts を持つもの。
	const deps = Object.keys(JSON.parse(read(APP_PKG)).dependencies ?? {}).filter((d) =>
		d.startsWith('@banto/')
	);
	const needsExclude = deps
		.filter((d) => {
			const pkgDir = `packages/${d.slice('@banto/'.length)}/src`;
			return [...walk(pkgDir, ['.svelte.ts'])].length > 0;
		})
		.sort();
	// vite.config.ts の optimizeDeps.exclude 配列に載っている @banto/* を抽出。
	const viteSrc = read(VITE);
	const excludeBlock = viteSrc.match(/exclude:\s*\[([^\]]*)\]/s)?.[1] ?? '';
	const excluded = [...excludeBlock.matchAll(/'(@banto\/[^']+)'/g)].map((m) => m[1]).sort();
	const missing = needsExclude.filter((d) => !excluded.includes(d));
	const extra = excluded.filter((d) => !needsExclude.includes(d));
	for (const d of missing)
		fail(
			rule,
			VITE,
			`${d} は .svelte.ts をソース配布するのに optimizeDeps.exclude 未登録（issue #150 の再発。派生アプリの dev が 500 になる）`
		);
	for (const d of extra)
		fail(
			rule,
			VITE,
			`${d} は .svelte.ts を持たないのに optimizeDeps.exclude に登録（不要。削除するかコメントで理由を明記）`
		);
	if (missing.length === 0 && extra.length === 0)
		pass(
			rule,
			`optimizeDeps.exclude が .svelte.ts ソース配布 ${needsExclude.length} パッケージと一致`
		);
}

// --- rule 11: マイグレーション方言のファイル名対称（conventions §11、ADR-0008） -
// SQLite と Postgres の2系統マイグレーションは歩調同期。中身は byte 別物でよい
// （db.rs の型分岐 = 意図的）が、ファイル名/連番は一致必須。片系統だけに足すと
// その backend のスキーマが静かに欠落する（各 sqlx::migrate! はディレクトリ独立、
// PG CI は smoke のみで捕捉しない = 「静かに壊れる」）。本検査はファイル名/連番の
// 対称のみ — 同名ペア内の型差は §11 の意図的分岐でレビュー担保。
{
	const rule = 'migration-dialect-parity';
	const base = 'apps/admin-template/core';
	const listSql = (d) => {
		const abs = path.join(repoRoot, base, d);
		if (!fs.existsSync(abs)) return null;
		return fs
			.readdirSync(abs)
			.filter((f) => f.endsWith('.sql'))
			.sort();
	};
	const sq = listSql('migrations-sqlite');
	const pg = listSql('migrations-postgres');
	if (!sq || !pg) {
		fail(
			rule,
			base,
			'migrations-sqlite/ か migrations-postgres/ が見つからない（検査の前提が変わった — 本検査を更新）'
		);
	} else {
		const onlySq = sq.filter((f) => !pg.includes(f));
		const onlyPg = pg.filter((f) => !sq.includes(f));
		for (const f of onlySq)
			fail(
				rule,
				`${base}/migrations-sqlite/${f}`,
				'postgres 側に対応ファイルが無い — 片系統だけにマイグレーションを足した（§11: 方言2系統は歩調同期。中身は byte 別物でよいがファイル名/連番は一致させる）'
			);
		for (const f of onlyPg)
			fail(rule, `${base}/migrations-postgres/${f}`, 'sqlite 側に対応ファイルが無い（同上、§11）');
		if (onlySq.length === 0 && onlyPg.length === 0)
			pass(
				rule,
				`方言2系統のマイグレーション ${sq.length} 本がファイル名一致（同名ペア内の型差は §11 の意図的分岐でレビュー担保。本検査はファイル名/連番の対称のみ）`
			);
	}
	// 参加のアプリ向けの土台だけの組（ADR-0042 段 B6c）も、方言 2 系統のファイル名を揃える。
	// 組そのものが無いコピー（派生アプリが組ごと外した）では見ない。片方だけあるのは落とす。
	const joinerSq = listSql('migrations-joiner-sqlite');
	const joinerPg = listSql('migrations-joiner-postgres');
	if (joinerSq || joinerPg) {
		const before = results.length;
		for (const f of (joinerSq ?? []).filter((f) => !(joinerPg ?? []).includes(f)))
			fail(
				rule,
				`${base}/migrations-joiner-sqlite/${f}`,
				'postgres 側（migrations-joiner-postgres/）に対応ファイルが無い（§11: 方言2系統は歩調同期）'
			);
		for (const f of (joinerPg ?? []).filter((f) => !(joinerSq ?? []).includes(f)))
			fail(
				rule,
				`${base}/migrations-joiner-postgres/${f}`,
				'sqlite 側（migrations-joiner-sqlite/）に対応ファイルが無い（§11: 方言2系統は歩調同期）'
			);
		if (results.length === before)
			pass(
				rule,
				`参加の組（migrations-joiner-*）の方言2系統のマイグレーション ${joinerSq.length} 本がファイル名一致`
			);
	}
}

// --- rule 11b: 設定の下書きの表の写し（conventions §11、Issue #938） ---------------
// 表はアプリが持つ（`0016_config_drafts.sql`、両方言）。クレートの試験は migration を
// 持たないので、同じ `CREATE TABLE` を写して持つ（`banto-attachments` の「MUST be kept in
// sync」と同じ流儀）。写しは 3 つあり、手で揃えると片方だけ変えても試験は通ってしまう
// （写しに対して通るだけ）ので、ここで本物と突き合わせる。比べるのは `config_*` の 4 表の
// 本文（コメントと空白は無視）。migration かクレートが無いコピー（scaffold の minimal・
// display、クレートを git 依存にした派生アプリ）では飛ばす。
{
	const rule = 'config-drafts-ddl-copies';
	const base = 'apps/admin-template/core';
	const name = '0016_config_drafts.sql';
	const copies = [
		['migrations-sqlite', 'crates/banto-admin-services/src/config_drafts/tests.rs'],
		['migrations-sqlite', 'crates/banto-server/src/routes/config_drafts/tests.rs'],
		['migrations-postgres', 'crates/banto-admin-services/src/config_drafts/cases.rs']
	];
	const exists = (rel) => fs.existsSync(path.join(repoRoot, rel));
	const tables = (src) => {
		const out = new Map();
		for (const m of src
			.replace(/--[^\n]*/g, '')
			.matchAll(/CREATE TABLE (config_\w+) \(([\s\S]*?)\n[\t ]*\)/g))
			out.set(m[1], m[2].replace(/\s+/g, ' ').trim());
		return out;
	};
	let compared = 0;
	for (const [dialect, copy] of copies) {
		const migration = `${base}/${dialect}/${name}`;
		if (!exists(migration) || !exists(copy)) continue;
		compared += 1;
		const real = tables(read(migration));
		const copied = tables(read(copy));
		if (real.size !== 4)
			fail(rule, migration, `config_* の表が 4 つではない（${real.size}）— 本検査を更新`);
		for (const [table, body] of real) {
			if (!copied.has(table))
				fail(rule, copy, `表 \`${table}\` の写しが無い（${migration} と揃える、§11）`);
			else if (copied.get(table) !== body)
				fail(
					rule,
					copy,
					`表 \`${table}\` の写しが ${migration} と違う（列・型・既定値を揃える、§11）`
				);
		}
		for (const table of copied.keys())
			if (!real.has(table)) fail(rule, copy, `表 \`${table}\` が ${migration} に無い（§11）`);
	}
	if (compared === 0) skip(rule, '設定の下書きの migration か、写しを持つクレートが無い');
	else if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, `設定の下書きの表の写し ${compared} つが migration（両方言）と一致`);
}

// --- rule 11c: 土台の表の定義が 2 つの組で一致（conventions §11、ADR-0042 段 B6c） --
// migration の組は 2 つある: 従来の組（`migrations-sqlite/`・`migrations-postgres/`）と、参加の
// アプリ向けの土台だけの組（`migrations-joiner-sqlite/`・`migrations-joiner-postgres/`。`users` が
// 無い）。リリース済みの従来の組は追記のみで、`ui_settings`・`auth.disabled` の既定が `users` に
// 依るので、土台の側だけを取り出せない。そこで土台の表（settings・audit_log・ui_settings・
// message_overrides・message_languages・machine_tokens・trash・attachments・設定の下書きの 4 表）の定義が 2 か所にある。片方の組にだけ列や索引を足すと、
// その組のアプリだけが静かに壊れる（サービス層は 1 つで、両方の組の DB に同じ SQL を流す）。
// ここで、migration を順に流した結果の「同じ名前の表・列・索引」を方言ごとに突き合わせる。比べる表は
// 一覧（必須の土台の表＋有効な任意の機能の表）で決め、両方の組にあること・参加の組にそれ以外が無いことも見る
// （連番は比べない。判定は scripts/lib/migration-sets.mjs、テストあり）。
// あわせて、2 つの組に「同じ版で中身も同じ」ファイルが、どちらかの組の基準の範囲に無いことを確かめる
// （起動時のリストアは、基準版までの版と checksum の一致で「同じ組の DB」と見分けるため。ADR-0042 段 B6b。
// 両方の基準版より後の一致は、派生アプリの業務の migration として許す。基準版は db.rs の定数から読み、
// 読めなければ全部の版を比べる）。
// 参加の組が無いコピー（派生アプリが組ごと外した）では飛ばす。
{
	const rule = 'foundation-tables-two-sets';
	const base = 'apps/admin-template/core';
	const filesOf = (dir) => {
		const abs = path.join(repoRoot, base, dir);
		if (!fs.existsSync(abs)) return null;
		return fs
			.readdirSync(abs)
			.filter((f) => f.endsWith('.sql'))
			.sort()
			.map((name) => ({ name, sql: read(`${base}/${dir}/${name}`) }));
	};
	const dialects = [
		['migrations-sqlite', 'migrations-joiner-sqlite'],
		['migrations-postgres', 'migrations-joiner-postgres']
	];
	let compared = 0;
	let tableCount = 0;
	const before = results.length;
	const dbRs = `${base}/src/db.rs`;
	const baselines = fs.existsSync(path.join(repoRoot, dbRs))
		? readBaselineVersions(read(dbRs))
		: null;
	for (const [standardDir, joinerDir] of dialects) {
		const standardFiles = filesOf(standardDir);
		const joinerFiles = filesOf(joinerDir);
		if (!standardFiles || !joinerFiles) continue;
		compared += 1;
		const joiner = readSchema(joinerFiles);
		tableCount = joiner.tables.size;
		for (const problem of compareFoundationTables(readSchema(standardFiles), joiner))
			fail(rule, `${base}/${joinerDir}`, `${problem}（§11）`);
		for (const problem of sameVersionSameContent(standardFiles, joinerFiles, baselines))
			fail(rule, `${base}/${joinerDir}`, `${problem}（§11）`);
	}
	if (compared === 0) skip(rule, '参加の組（migrations-joiner-*）か従来の組が無い');
	else if (results.length === before)
		pass(
			rule,
			`参加の組の土台の表 ${tableCount} つの列・制約・索引が従来の組と一致（${compared} 方言。基準の範囲に、同じ版・同じ中身のファイルも無い）`
		);
}

// --- rule 12: CSP 2定義のディレクティブ単位一致（conventions §6、ADR-0008） ------
// Content-Security-Policy は LAN サーバ（security_headers.rs の const）と Tauri
// webview（tauri.conf.json の app.security.csp）の2箇所に別形式で定義される。
// 唯一の意図的差分は connect-src（Tauri は IPC 用に ipc: http://ipc.localhost を
// 追加。banto-server の TAURI_IPC_CONNECT_SRC）。他は全ディレクティブ一致必須。
// src-tauri は非コンパイルなので、片方だけ緩める編集は静かに XSS/exfil 面を広げる
// （= 背骨 + 静かに壊れる + AI が踏みやすい）。文字列としての完全一致は
// apps/admin-template/core/tests/tauri_window_csp.rs（cargo test）が別に確かめる。
{
	const rule = 'csp-two-definitions';
	const SERVER = 'crates/banto-server/src/security_headers.rs';
	const TAURI = 'apps/admin-template/src-tauri/tauri.conf.json';
	// Tauri 側が connect-src に追加してよい source（§6 の唯一の意図的差分）。
	const CONNECT_SRC_TAURI_EXTRA = ['ipc:', 'http://ipc.localhost'];

	// "name 'a' b; …" → Map(name -> sorted sources[])。source 集合をソートして
	// 順不同で比較する。
	const parseDirectives = (csp) => {
		const map = new Map();
		for (const part of csp.split(';')) {
			const tokens = part.trim().split(/\s+/).filter(Boolean);
			if (tokens.length === 0) continue;
			const [name, ...sources] = tokens;
			map.set(name, sources.sort());
		}
		return map;
	};

	const serverSrc = read(SERVER);
	// const 文字列を取り出し、Rust の行継続（`\` + 改行 + 先頭空白）を畳んで
	// 実行時文字列を復元する。
	const m = serverSrc.match(/CONTENT_SECURITY_POLICY: &str = "([\s\S]*?)";/);
	const tauriCsp = JSON.parse(read(TAURI))?.app?.security?.csp;

	if (!m || typeof tauriCsp !== 'string') {
		fail(
			rule,
			!m ? SERVER : TAURI,
			'CSP 定義が抽出できない（const 名か JSON パスが変わった — 本検査を更新）'
		);
	} else {
		const server = parseDirectives(m[1].replace(/\\\r?\n\s*/g, ''));
		const tauri = parseDirectives(tauriCsp);
		const names = new Set([...server.keys(), ...tauri.keys()]);
		let mismatches = 0;
		for (const name of names) {
			const s = server.get(name);
			const t = tauri.get(name);
			if (!s || !t) {
				mismatches++;
				fail(
					rule,
					!s ? SERVER : TAURI,
					`ディレクティブ ${name} が片方の CSP にしか無い（§6: connect-src 以外は両定義一致）`
				);
			} else if (name === 'connect-src') {
				// tauri 側 = server 側 ∪ {ipc:, http://ipc.localhost}。
				const expected = [...new Set([...s, ...CONNECT_SRC_TAURI_EXTRA])].sort();
				if (t.join(' ') !== expected.join(' ')) {
					mismatches++;
					fail(
						rule,
						TAURI,
						`connect-src が「server ∪ {ipc:, http://ipc.localhost}」と不一致（§6 の唯一の許容差分。server=[${s.join(' ')}] tauri=[${t.join(' ')}]）`
					);
				}
			} else if (s.join(' ') !== t.join(' ')) {
				mismatches++;
				fail(
					rule,
					TAURI,
					`ディレクティブ ${name} が2定義で不一致（§6: 片方だけ緩めると防御が崩れる。server=[${s.join(' ')}] tauri=[${t.join(' ')}]）`
				);
			}
		}
		if (mismatches === 0)
			pass(
				rule,
				`CSP 2定義（security_headers.rs / tauri.conf.json）が ${names.size} ディレクティブで一致（connect-src の IPC 差分のみ許容、§6）`
			);
	}
}

// --- rule 13: 外部利用 fixture の対象の漏れ（#271、docs/upgrading.md §8） ------
// .github/workflows/external-consumer.yml は fixtures/external-consumer/ を Git 依存で
// 導入して dev 起動・check・build・cargo check する。検証の対象（`.svelte.ts` を
// ソース配布するパッケージ・公開 crate）を手書きの一覧にすると、新しいパッケージ／
// crate を足したときに fixture が追随せず、#150 型の壊れを素通しする。ここで
// workspace から機械的に洗い出した集合と fixture を突き合わせる。公開 crate は
// `crates/*`（`apps/*` はアプリ固有で対象外。docs/publishing.md のタグ運用規約）。
{
	const rule = 'external-consumer-fixture';
	const FIX = 'fixtures/external-consumer';
	const FIX_PKG = `${FIX}/package.json`;
	const FIX_PAGE = `${FIX}/src/routes/+page.svelte`;
	const FIX_VITE = `${FIX}/vite.config.ts`;
	const FIX_CARGO = `${FIX}/rust/Cargo.toml`;
	const listDirs = (dir) =>
		fs
			.readdirSync(path.join(repoRoot, dir), { withFileTypes: true })
			.filter((e) => e.isDirectory())
			.map((e) => e.name)
			.sort();
	const missingFiles = [FIX_PKG, FIX_PAGE, FIX_VITE, FIX_CARGO].filter(
		(f) => !fs.existsSync(path.join(repoRoot, f))
	);
	if (!fs.existsSync(path.join(repoRoot, FIX))) {
		// scaffold した派生アプリでは fixture ごと除去される（banto 本体のリリース
		// 検証専用。scripts/scaffold.mjs の removeBantoReleaseOnly）。
		pass(rule, `対象外（${FIX} が無い — banto 本体専用の fixture。scaffold で除去済み）`);
	} else if (missingFiles.length > 0) {
		for (const f of missingFiles)
			fail(rule, f, 'fixture のファイルが無い（検査の前提が変わった — 本検査を更新）');
	} else {
		let problems = 0;
		const bad = (file, detail) => {
			problems++;
			fail(rule, file, detail);
		};

		// --- npm: packages/* のうち src/ に .svelte.ts を持つもの ---
		const svelteTs = listDirs('packages')
			.filter((d) => fs.existsSync(path.join(repoRoot, 'packages', d, 'package.json')))
			.filter((d) => [...walk(`packages/${d}/src`, ['.svelte.ts'])].length > 0)
			.map((d) => JSON.parse(read(`packages/${d}/package.json`)).name)
			.sort();
		const fixDeps = JSON.parse(read(FIX_PKG)).dependencies ?? {};
		const bantoDeps = Object.keys(fixDeps).filter((d) => d.startsWith('@banto/'));
		const imports = new Set(
			[...read(FIX_PAGE).matchAll(/from\s+'(@banto\/[^'/]+)'/g)].map((m) => m[1])
		);
		const excludeBlock = read(FIX_VITE).match(/exclude:\s*\[([^\]]*)\]/s)?.[1] ?? '';
		const excluded = [...excludeBlock.matchAll(/'(@banto\/[^']+)'/g)].map((m) => m[1]).sort();
		for (const name of svelteTs) {
			if (!bantoDeps.includes(name))
				bad(FIX_PKG, `${name} は .svelte.ts をソース配布するのに fixture の dependencies に無い`);
			if (!imports.has(name))
				bad(
					FIX_PAGE,
					`${name} は .svelte.ts をソース配布するのに +page.svelte が import していない（ブラウザがモジュールグラフを読まない）`
				);
			if (!excluded.includes(name))
				bad(FIX_VITE, `${name} が fixture の optimizeDeps.exclude に無い（#150 / ADR-0007）`);
		}
		for (const name of excluded.filter((d) => !svelteTs.includes(d)))
			bad(FIX_VITE, `${name} は .svelte.ts を持たないのに fixture の optimizeDeps.exclude にある`);

		// --- npm の ref: すべて github:tyaro/banto#<ref>&path:packages/<実在> ---
		const npmRefs = new Set();
		const pkgNames = new Map(
			listDirs('packages')
				.filter((d) => fs.existsSync(path.join(repoRoot, 'packages', d, 'package.json')))
				.map((d) => [JSON.parse(read(`packages/${d}/package.json`)).name, d])
		);
		for (const dep of bantoDeps) {
			const m = String(fixDeps[dep]).match(/^github:tyaro\/banto#([^&]+)&path:packages\/(.+)$/);
			if (!m) {
				bad(FIX_PKG, `${dep} が github:tyaro/banto#<ref>&path:packages/<x> の形でない`);
				continue;
			}
			npmRefs.add(m[1]);
			if (pkgNames.get(dep) !== m[2])
				bad(FIX_PKG, `${dep} の path:packages/${m[2]} が packages/ の実体と一致しない`);
		}

		// --- Rust: crates/* の全 crate = fixture の banto の Git 依存 ---
		const crates = listDirs('crates')
			.filter((d) => fs.existsSync(path.join(repoRoot, 'crates', d, 'Cargo.toml')))
			.map(
				(d) =>
					read(`crates/${d}/Cargo.toml`).match(/^\[package\][^[]*?^name\s*=\s*"([^"]+)"/ms)?.[1]
			)
			.filter(Boolean)
			.sort();
		const cargoDeps = new Map(
			[
				...read(FIX_CARGO).matchAll(
					/^([\w-]+)\s*=\s*\{[^}\n]*git\s*=\s*"https:\/\/github\.com\/tyaro\/banto\.git"[^}\n]*\}/gm
				)
			].map((m) => [m[1], m[0].match(/\b(?:rev|tag)\s*=\s*"([^"]*)"/)?.[1]])
		);
		for (const c of crates.filter((c) => !cargoDeps.has(c)))
			bad(FIX_CARGO, `公開 crate ${c}（crates/）が fixture の Git 依存に無い`);
		for (const c of [...cargoDeps.keys()].filter((c) => !crates.includes(c)))
			bad(FIX_CARGO, `${c} は crates/ に無い（公開対象外か名前の誤り）`);
		const cargoRefs = new Set(cargoDeps.values());
		if (cargoRefs.has(undefined))
			bad(
				FIX_CARGO,
				'banto の Git 依存に rev / tag = "..." が無いものがある（set-ref が書き換えられない）'
			);

		// --- ref が npm・Cargo で 1 つに揃っている ---
		const refs = new Set([...npmRefs, ...cargoRefs].filter(Boolean));
		if (refs.size > 1)
			bad(
				FIX,
				`npm と Cargo の ref が揃っていない（${[...refs].join(', ')}）— node scripts/external-fixture-set-ref.mjs <ref> で揃える`
			);

		// --- Vite／Svelte 系の版が admin-template と揃っている ---
		// fixture は「admin-template と同じ組み合わせ」で外部利用を確かめるもの
		// （docs/upgrading.md §8.3 の表）。片方だけ上げると、検証した組み合わせと
		// 派生アプリの基準がずれる。範囲指定は**文字列のまま一致**を求める（`^` の
		// 有無・下限の違いも不一致）。`^8.3.0` と `8.3.0` は解決される版が違いうる
		// ので、正規化して同一視すると「同じ範囲」の保証が崩れる。
		const SYNCED_TOOLCHAIN = [
			'svelte',
			'@sveltejs/kit',
			'vite',
			'@sveltejs/vite-plugin-svelte',
			'@sveltejs/adapter-static',
			'svelte-check',
			'typescript'
		];
		const TEMPLATE_PKG = 'apps/admin-template/package.json';
		const rangesOf = (rel) => {
			const pkg = JSON.parse(read(rel));
			return { ...(pkg.dependencies ?? {}), ...(pkg.devDependencies ?? {}) };
		};
		const appRanges = rangesOf(TEMPLATE_PKG);
		const fixRanges = rangesOf(FIX_PKG);
		for (const name of SYNCED_TOOLCHAIN) {
			const a = appRanges[name];
			const f = fixRanges[name];
			if (a === undefined && f === undefined) continue;
			if (a === undefined || f === undefined)
				bad(
					f === undefined ? FIX_PKG : TEMPLATE_PKG,
					`${name} が片方にしか無い（admin-template=${a ?? 'なし'}、fixture=${f ?? 'なし'}）`
				);
			else if (a !== f)
				bad(
					FIX_PKG,
					`${name} の範囲指定が admin-template と違う（admin-template=${a}、fixture=${f}）— 同じ文字列に揃える`
				);
		}

		if (problems === 0)
			pass(
				rule,
				`fixture が .svelte.ts ソース配布 ${svelteTs.length} パッケージ（import・exclude とも）と公開 crate ${crates.length} 個を網羅、Vite／Svelte 系 ${SYNCED_TOOLCHAIN.length} 件の範囲が admin-template と一致（ref ${[...refs].join(', ')}）`
			);
	}
}

// --- rule 14: scaffold が触るファイルと template-acceptance の paths の一致（ADR-0008）
// scripts/scaffold.mjs は字面（アンカー）でアプリ側のファイルを編集する。template-
// acceptance.yml はそのファイルを `paths` に手書きで列挙し、変わった PR でだけ受け入れ
// CI を走らせる。足し忘れると、アプリ側の変更でアンカーが壊れても受け入れ CI が走らず
// 静かに壊れる（#122 と 8730373 で再発。maintenance-review-2026-10 R-3 で
// vite.config.ts の抜けを実際に検出）。編集対象は手書きせず、全プリセットの
// `--dry-run --list-touched` から scaffold 自身に出させ、push / pull_request の両方の
// `paths` のどれかの glob に一致することを検査する。削除だけの対象（removeFile /
// removeDir）はアンカーが無いので対象外。この検査自体は frontend ジョブで毎回走る。
{
	const rule = 'scaffold-acceptance-paths';
	const WF = '.github/workflows/template-acceptance.yml';
	// banto 本体だけで走らせる。派生アプリにも scaffold.mjs と受け入れ WF は残るが、
	// 利用者が scaffold の編集対象（display の monitor 画面など）を書き換えると全プリセットの
	// dry-run が失敗し、paths と無関係な編集でこの検査が落ちる。本体の目印は2つ:
	// banto 本体専用の fixture（scaffold の共通 cleanup が消す。rule 13 と同じ目印）と、
	// ルート package.json の name が `banto` のまま（rename.mjs が書き換える）。
	const rootName = JSON.parse(read('package.json')).name;
	if (
		!fs.existsSync(path.join(repoRoot, 'scripts/scaffold.mjs')) ||
		!fs.existsSync(path.join(repoRoot, WF)) ||
		!fs.existsSync(path.join(repoRoot, 'fixtures/external-consumer')) ||
		rootName !== 'banto'
	) {
		pass(
			rule,
			`対象外（banto 本体専用 — scaffold 済み・rename 済みの派生アプリ、または scaffold.mjs / ${WF} が無い）`
		);
	} else {
		// `on:` 直下の `push:` / `pull_request:` の `paths:` 配下の `- '...'` 行だけを読む。
		const pathsOf = {};
		let trigger = null;
		let inPaths = false;
		for (const line of read(WF).split(/\r?\n/)) {
			if (/^\S/.test(line)) trigger = null; // `on:` 外のトップレベルキー
			const t = /^ {2}(\w+):\s*$/.exec(line);
			if (t) {
				trigger = t[1];
				inPaths = false;
				continue;
			}
			if (trigger && /^ {4}paths:\s*$/.test(line)) {
				inPaths = true;
				pathsOf[trigger] = [];
				continue;
			}
			if (inPaths) {
				const m = /^ {6}- '([^']+)'/.exec(line);
				if (m) pathsOf[trigger].push(m[1]);
				else if (/^ {0,4}\S/.test(line)) inPaths = false;
			}
		}
		// glob は `**`（`/` を越える）と `*`（越えない）だけ。
		const globToRe = (g) =>
			new RegExp(
				`^${g
					.split('**')
					.map((part) =>
						part
							.split('*')
							.map((s) => s.replace(/[.+?^${}()|[\]\\]/g, '\\$&'))
							.join('[^/]*')
					)
					.join('.*')}$`
			);
		const { edited } = scaffoldTouched();
		let problems = 0;
		for (const kind of ['push', 'pull_request']) {
			const globs = pathsOf[kind];
			if (!globs || globs.length === 0) {
				problems++;
				fail(rule, WF, `${kind} の paths を読めない（検査の前提が変わった — 本検査を更新）`);
				continue;
			}
			const res = globs.map(globToRe);
			const missing = edited.filter((f) => !res.some((re) => re.test(f)));
			if (missing.length > 0) {
				problems++;
				fail(
					rule,
					WF,
					`${kind} の paths に、scaffold が編集するファイルが無い: ${missing.join(', ')}（受け入れ CI が走らず、アンカー切れが潜伏する）`
				);
			}
		}
		if (problems === 0)
			pass(
				rule,
				`scaffold が編集する ${edited.length} ファイル（全プリセット）が、${WF} の push / pull_request 両方の paths に含まれる`
			);
	}
}

// --- 15. 文字サイズと枠線幅の生値（conventions §9、theme-dimension-tokens.md D8） --
//
// 寸法トークンへの移行（PR-2〜PR-6d）が終わった範囲＝packages 全体と
// apps/admin-template/src を対象にする。余白は誤検知が多いので見ない（D8-b）。
// 判定（何を生値とみなし何を許可するか）は scripts/lib/raw-dimensions.mjs に置き、
// scripts/raw-dimensions.test.mjs で違反する例・許可される例を固定している。
// 属性（SVG の font-size="…"）・style 属性・style: ディレクティブ・.ts の中の CSS は見ない。

{
	const rule = 'raw-dimensions';
	let checkedBlocks = 0;
	const sources = [
		...[...walk('packages', ['.svelte', '.css'])].filter((f) => f.includes('/src/')),
		...walk('apps/admin-template/src', ['.svelte', '.css'])
	];
	for (const file of sources) {
		if (file.includes('/paraglide/')) continue; // 生成物
		const src = read(file);
		const entry = RAW_DIMENSION_ALLOWLIST.get(file);
		const allowed = new Set(entry?.values ?? []);
		const used = new Set();
		const blocks = file.endsWith('.css')
			? [{ css: src, offset: 0 }]
			: [...src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => ({
					css: m[1],
					offset: src.slice(0, m.index + m[0].indexOf('>') + 1).split('\n').length - 1
				}));
		for (const { css, offset } of blocks) {
			checkedBlocks++;
			for (const hit of findRawDimensions(css)) {
				if (allowed.has(hit.raw)) {
					used.add(hit.raw);
					continue;
				}
				fail(
					rule,
					file,
					`${hit.line + offset} 行目 \`${hit.prop}\` の生値 \`${hit.raw}\` — ${
						hit.prop.startsWith('font')
							? '--banto-font-size-*（xs/sm/md/base/lg/xl）'
							: '--banto-border-width / --banto-border-width-strong'
					} を使う（§9）`
				);
			}
		}
		for (const value of allowed)
			if (!used.has(value))
				fail(rule, file, `許可リストの \`${value}\` がもう使われていない — 許可リストから外す`);
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(
			rule,
			`packages・admin-template の ${checkedBlocks} スタイル（<style>・.css）に未許可の文字サイズ・枠線幅の生値なし`
		);
}

// --- 16. lib/resource/ はオプションの資産を import しない（conventions §4、ADR-0030 §9） --
//
// `apps/admin-template/src/lib/resource/` はリソースの画面の共通部品（app 層）。どのプリセットでも
// 残るので、オプション（添付・帳票・コマンドパレット…）や items のデモを import すると、それを
// 外したコピーで壊れる。差し込みはルートの snippet（`after`・`actions`）で行う。
// (a) `@banto/*` はコアのパッケージだけ（conventions §4 のコアの列挙。どの環境でも検査する）。
// (b) `#lib/…`・相対の import は、scaffold のどれかのプリセットが消すファイルを指さない。
//     消す対象は全プリセットの `--dry-run --list-touched` から scaffold 自身に出させる（手書きの
//     一覧はドリフトする）。banto 本体だけで走らせる（rule 14 と同じ目印。派生アプリでは消した
//     ファイルへの import は型検査が落とす）。
{
	const rule = 'resource-no-optional';
	const DIR = 'apps/admin-template/src/lib/resource';
	const CORE_PACKAGES = new Set(['admin-core', 'grid-svelte', 'forms', 'theme', 'ui']);
	const stripExt = (p) => p.replace(/\.(?:svelte\.ts|svelte\.js|svelte|ts|js|mjs)$/, '');
	/** import 指定子 → リポジトリ相対の対象（拡張子なし）。app の外を指すものは null。 */
	const targetOf = (file, spec) => {
		if (spec.startsWith('#lib/'))
			return stripExt(`apps/admin-template/src/lib/${spec.slice('#lib/'.length)}`);
		if (spec.startsWith('./') || spec.startsWith('../'))
			return stripExt(path.posix.join(path.posix.dirname(file), spec));
		return null;
	};
	/** 対象が消えるファイル（またはその下）か。`removed` はリポジトリ相対のファイル／ディレクトリ。 */
	const hitsRemoved = (target, removed) =>
		removed.some((r) => stripExt(r) === target || target.startsWith(`${r}/`));
	// 対策の対策: 照合が黙って空振りしないことを毎回確かめる。
	const sampleRemoved = [
		'apps/admin-template/src/lib/banto/attachmentsAdmin.ts',
		'apps/admin-template/src/routes/(app)/items'
	];
	const sampleFile = `${DIR}/X.svelte`;
	const selfOk =
		hitsRemoved(targetOf(sampleFile, '#lib/banto/attachmentsAdmin.js'), sampleRemoved) &&
		hitsRemoved(targetOf(sampleFile, '../../routes/(app)/items/itemRow.js'), sampleRemoved) &&
		!hitsRemoved(targetOf(sampleFile, '#lib/banto/attachmentsAdminX.js'), sampleRemoved) &&
		!hitsRemoved(targetOf(sampleFile, './permissions'), sampleRemoved);
	if (!selfOk)
		fail(
			rule,
			'scripts/verify-architecture.mjs',
			'自己検査に失敗 — targetOf / hitsRemoved を見直す'
		);

	const files = [...walk(DIR, ['.ts', '.svelte'])];
	const rootName = JSON.parse(read('package.json')).name;
	const upstream =
		fs.existsSync(path.join(repoRoot, 'scripts/scaffold.mjs')) &&
		fs.existsSync(path.join(repoRoot, 'fixtures/external-consumer')) &&
		rootName === 'banto';
	const removed = upstream ? scaffoldTouched().removed : [];
	let imports = 0;
	for (const file of files) {
		for (const spec of importSpecifiers(read(file))) {
			imports++;
			const pkg = /^@banto\/([^/]+)/.exec(spec);
			if (pkg && !CORE_PACKAGES.has(pkg[1])) {
				fail(
					rule,
					file,
					`\`${spec}\` — lib/resource/ はコアのパッケージだけを import する（§4）。オプションはルートの snippet で差し込む`
				);
				continue;
			}
			const target = targetOf(file, spec);
			if (target && hitsRemoved(target, removed))
				fail(
					rule,
					file,
					`\`${spec}\` — scaffold のプリセットが消すファイルを import している（§4）。ルートの snippet で差し込む`
				);
		}
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(
			rule,
			`lib/resource/ の ${files.length} ファイル（import ${imports} 件）はコアのパッケージだけを使い、${
				upstream
					? `scaffold が消す ${removed.length} 件のファイルを指さない`
					: '（scaffold が消すファイルの照合は banto 本体だけ）'
			}`
		);
}

// --- 17. 添付の upload・読み取り・削除は親の判定を通る（conventions §1、Issue #1129） ----
//
// 添付の id は連番なので、ロールの床だけで読ませると「親のレコードを見られない人」
// にも添付が読める。upload も、ロールの床と親の実在確認だけでは、編集できない
// レコードにファイルを付けられる。親の判定は `attachment_wiring` の 3 つのフック
// （authorize_attachment_upload / authorize_attachment_read /
// authorize_attachment_delete）にあり、両経路は同じモジュールのガード
// （uploadable_attachment_parent / list_attachments / read_attachment_body /
// read_attachment_thumbnail / deletable_attachment）だけを通してそれを呼ぶ。
// ここは、どちらかの経路が AttachmentsService を直接呼んでガードを
// 迂回していないことを静的に見る（`src-tauri` はコンパイルできないため）。
// フックに渡す `AttachmentCaller`（呼んだ人の名前・ロール・権限キー、Issue #1140）は、
// 各経路の `fn attachment_caller` 1 つだけが作る。口ごとにその場で作ると、片方の経路や
// 1 つの口だけが権限キーを渡し忘れても型では止まらない
// （判定は scripts/lib/attachment-caller.mjs、テストあり）。
// upload は `AttachmentsService::upload` を直接呼ばず、配線層の `upload_attachment`
// （保存 → 親をもう一度見る → 親が無ければ取り消す）を通す（Issue #1361）。保存の間に親が
// ごみ箱へ入った添付を、片方の経路だけが残さないように。
// 添付を外したアプリ（scaffold）では attachment_wiring.rs が無いので飛ばす。
{
	const rule = 'attachment-guard';
	const wiringFile = 'apps/admin-template/core/src/attachment_wiring.rs';
	if (!fs.existsSync(path.join(repoRoot, wiringFile))) {
		skip(rule, 'attachment_wiring.rs が無い（添付を外したアプリ）');
	} else {
		const stripComments = (src) => src.replace(/\/\/[^\n]*/g, '');
		const wiring = stripComments(read(wiringFile));
		// フックの定義と、ガードからの呼び出しの両方があること（定義 1 + 呼び出し 1 以上）。
		for (const hook of [
			'authorize_attachment_upload',
			'authorize_attachment_read',
			'authorize_attachment_delete'
		]) {
			const uses = wiring.match(new RegExp(`\\b${hook}\\s*\\(`, 'g')) ?? [];
			if (uses.length < 2)
				fail(
					rule,
					wiringFile,
					`フック \`${hook}\` の定義か、ガードからの呼び出しが無い（検査の前提が変わったなら検査を更新）`
				);
		}
		// 読み取りの 3 つは先頭に並べる（下の直接呼び出しの文言が slice(1, 4) で引く）。
		const GUARDS = [
			'uploadable_attachment_parent',
			'list_attachments',
			'read_attachment_body',
			'read_attachment_thumbnail',
			'deletable_attachment',
			'delete_attachment',
			'upload_attachment'
		];
		const restFile = 'apps/admin-template/core/src/rest/attachments.rs';
		const tauriFile = 'apps/admin-template/src-tauri/src/lib.rs';
		const pathFiles = [
			...[...walk('apps/admin-template/core/src/rest', ['.rs'])].filter(
				(file) => !/\/tests(?:\.rs$|\/)/.test(file.replaceAll('\\', '/'))
			),
			...(fs.existsSync(path.join(repoRoot, tauriFile)) ? [tauriFile] : [])
		];
		for (const file of pathFiles) {
			const src = stripComments(read(file));
			// 読み取りの直接呼び出し（`state.attachments.read_body(id)` など。rustfmt の改行も拾う）。
			for (const m of src.matchAll(
				/\battachments\s*\.\s*(list_for_record|read_body|read_thumbnail)\s*\(/g
			))
				fail(
					rule,
					file,
					`AttachmentsService::${m[1]} を直接呼んでいる — attachment_wiring のガード（${GUARDS.slice(1, 4).join(' / ')}）を通す（§1、親の判定を迂回しない）`
				);
			// 削除は `AttachmentsService::delete` を直接呼ばず、配線層の `delete_attachment`
			// （delete → 監査の detail → 削除後のフック）を通す（Issue #1141）。
			if (directAttachmentDeleteCalls(withoutTestModules(src)) > 0)
				fail(
					rule,
					file,
					'AttachmentsService::delete を直接呼んでいる — attachment_wiring::delete_attachment を通す（§1、削除後のフック after_attachment_delete が両経路で走るように）'
				);
			// upload は `AttachmentsService::upload` を直接呼ばず、配線層の `upload_attachment`
			// （保存 → 親の再検査 → 取り消し）を通す（Issue #1361）。
			if (directAttachmentUploadCalls(withoutTestModules(src)) > 0)
				fail(
					rule,
					file,
					'AttachmentsService::upload を直接呼んでいる — attachment_wiring::upload_attachment を通す（§1、保存のあとで親をもう一度見て、親が消されていれば取り消す）'
				);
			// upload・削除: 同じ関数の中で、先にそのガードを呼んでいること。
			for (const seg of src.split(/\bfn /).slice(1)) {
				for (const [method, guard, what] of [
					['upload', 'uploadable_attachment_parent', 'upload も親で判定する'],
					['delete', 'deletable_attachment', '削除も親で判定する']
				]) {
					// どちらも配線層の関数（`upload_attachment`・`delete_attachment`）を呼ぶ位置で見る
					// （直接呼びは上で別に落とす）。
					const at = seg.search(
						method === 'delete' ? /\bdelete_attachment\s*\(/ : /\bupload_attachment\s*\(/
					);
					if (at < 0) continue;
					const guardAt = seg.search(new RegExp(`\\b${guard}\\s*\\(`));
					if (guardAt < 0 || guardAt > at)
						fail(
							rule,
							file,
							`\`fn ${seg.match(/^\w+/)?.[0] ?? '?'}\` が ${guard} を呼ぶ前に ${method}_attachment を呼んでいる（§1、${what}）`
						);
				}
			}
		}
		// 両経路がガードを全部使っていること（片方だけ素通しにしない）。
		for (const file of [restFile, tauriFile]) {
			if (!fs.existsSync(path.join(repoRoot, file))) continue;
			const src = stripComments(read(file));
			for (const guard of GUARDS)
				if (!new RegExp(`\\b${guard}\\s*\\(`).test(src))
					fail(rule, file, `ガード \`${guard}\` を呼んでいない（§1、両経路で同じ親の判定）`);
		}
		// `AttachmentCaller { … }` を書くのは、各経路の `fn attachment_caller` だけ
		// （配線層は作らない。試験のモジュールは自分で作ってよい）。
		const literalFail = (file, fnName) =>
			fail(
				rule,
				file,
				`${fnName ? `\`fn ${fnName}\`` : '関数の外'} が \`AttachmentCaller { … }\` を直接作っている — この経路の \`fn ${ATTACHMENT_CALLER_BUILDER}\` を通す（§1、呼んだ人の名前・ロール・権限キーを両経路の全部の口で同じに渡す）`
			);
		for (const fnName of attachmentCallerLiteralsOutsideBuilder(withoutTestModules(wiring)))
			literalFail(wiringFile, fnName);
		// `fn attachment_caller` の中で作ってよいのは、その 2 つの経路のファイルだけ。
		// 別の REST モジュールが同名のローカル関数を作っても通さない。
		for (const file of pathFiles)
			for (const fnName of attachmentCallerLiteralsOutsideBuilder(
				withoutTestModules(stripComments(read(file))),
				{ allowBuilder: file === restFile || file === tauriFile }
			))
				literalFail(file, fnName);
		for (const file of [restFile, tauriFile]) {
			if (!fs.existsSync(path.join(repoRoot, file))) continue;
			const builders = countAttachmentCallerBuilders(withoutTestModules(stripComments(read(file))));
			if (builders !== 1)
				fail(
					rule,
					file,
					`\`AttachmentCaller\` を作る \`fn ${ATTACHMENT_CALLER_BUILDER}\` が ${builders} 個（経路ごとに 1 つ。検査の前提が変わったなら検査を更新）`
				);
		}
		if (!results.some((r) => r.includes(`[${rule}]`)))
			pass(
				rule,
				`添付の upload・読み取り 3 経路・削除は REST / Tauri とも attachment_wiring のガード（${GUARDS.length} つ）を通り、AttachmentCaller は各経路の ${ATTACHMENT_CALLER_BUILDER} だけが作る`
			);
	}
}

// --- 20. §1 レコードのコメントの読み書きは判定を通る（Issue #1365） ------------
//
// コメントは親のレコードにぶら下がる。誰が読めるか・書けるか・直せるか・消せるか（親の判定、
// 書いた本人の判定、閲覧公開には出さないこと、409 の `current` を返してよい相手）は、
// `comment_wiring` の 5 つの関数（list_comments / create_comment / update_comment /
// delete_comment / 衝突の答えの answer_conflict）が決める。ここは、どちらかの経路が CommentsService を直接呼んでそれを
// 迂回していないことを見る。判定に渡す `CommentCaller`（名前・ロール・権限キー・本人の UID・
// 閲覧公開かどうか）は、各経路の `fn comment_caller` 1 つだけが作る（添付の rule 17 と同じ決まり。
// 判定は scripts/lib/attachment-caller.mjs、テストあり）。
// 親が消えるときの掃除（設計 §4.4）も同じ: 経路とごみ箱の配線は `delete_for_record` を直接呼ばず、
// `comment_wiring` の `sweep_record_comments`（経路は、その上の `sweep_items_comments`）を通す。
// 直接呼ぶと、失敗したときの扱い（削除は成功のまま・取り残しの掃除へ知らせる）がその経路でだけ欠ける。
// コメントを外したアプリ（scaffold）では comment_wiring.rs が無いので飛ばす。
{
	const rule = 'comment-guard';
	const wiringFile = 'apps/admin-template/core/src/comment_wiring.rs';
	if (!fs.existsSync(path.join(repoRoot, wiringFile))) {
		skip(rule, 'comment_wiring.rs が無い（コメントを外したアプリ）');
	} else {
		const stripComments = (src) => src.replace(/\/\/[^\n]*/g, '');
		const wiring = stripComments(read(wiringFile));
		// フックの定義と、配線からの呼び出しの両方があること（定義 1 + 呼び出し 1 以上）。
		for (const hook of [
			'validate_comment_parent',
			'authorize_comment_read',
			'authorize_comment_write'
		]) {
			const uses = wiring.match(new RegExp(`\\b${hook}\\s*\\(`, 'g')) ?? [];
			if (uses.length < 2)
				fail(
					rule,
					wiringFile,
					`フック \`${hook}\` の定義か、配線からの呼び出しが無い（検査の前提が変わったなら検査を更新）`
				);
		}
		const GUARDS = [
			'list_comments',
			'create_comment',
			'update_comment',
			'delete_comment',
			'answer_conflict'
		];
		const CALLER = 'CommentCaller';
		const BUILDER = 'comment_caller';
		// ごみ箱を通らない削除のあとの掃除。両経路が同じ関数を呼ぶ。
		const PARENT_SWEEP = 'sweep_items_comments';
		const restFile = 'apps/admin-template/core/src/rest/comments.rs';
		const tauriFile = 'apps/admin-template/src-tauri/src/lib.rs';
		const pathFiles = [
			...[...walk('apps/admin-template/core/src/rest', ['.rs'])].filter(
				(file) => !/\/tests(?:\.rs$|\/)/.test(file.replaceAll('\\', '/'))
			),
			...(fs.existsSync(path.join(repoRoot, tauriFile)) ? [tauriFile] : [])
		];
		for (const file of pathFiles) {
			const src = withoutTestModules(stripComments(read(file)));
			for (const method of directServiceCalls(src, 'comments', [
				'list_for_record',
				'get',
				'create',
				'update',
				'delete'
			]))
				fail(
					rule,
					file,
					`CommentsService::${method} を直接呼んでいる — comment_wiring の関数（${GUARDS.join(' / ')}）を通す（§1、親・本人の判定を迂回しない）`
				);
			// 受け手の名前によらず見る（経路は添付の `delete_for_record` も直接は呼ばない）。
			if (/\.\s*delete_for_record\s*\(/.test(src))
				fail(
					rule,
					file,
					`\`delete_for_record\` を直接呼んでいる — 親が消えるときのコメントの掃除は comment_wiring の \`${PARENT_SWEEP}\` を通す（§1、設計 §4.4）`
				);
			// `CommentCaller { … }` を書くのは、各経路の `fn comment_caller` だけ。
			for (const fnName of callerLiteralsOutsideBuilder(src, CALLER, BUILDER, {
				allowBuilder: file === restFile || file === tauriFile
			}))
				fail(
					rule,
					file,
					`${fnName ? `\`fn ${fnName}\`` : '関数の外'} が \`${CALLER} { … }\` を直接作っている — この経路の \`fn ${BUILDER}\` を通す（§1、本人の UID・閲覧公開かどうかを全部の口で同じに渡す）`
				);
		}
		// ごみ箱の配線も、配線の関数を通す。
		const trashFile = 'apps/admin-template/core/src/trash_wiring.rs';
		if (
			fs.existsSync(path.join(repoRoot, trashFile)) &&
			directServiceCalls(stripComments(read(trashFile)), 'comments', ['delete_for_record']).length >
				0
		)
			fail(
				rule,
				trashFile,
				'`CommentsService::delete_for_record` を直接呼んでいる — comment_wiring の `sweep_record_comments` を通す（設計 §4.4）'
			);
		// 親（見本は items）を消す口が、両経路とも掃除を呼ぶこと。片方だけだと、その経路で消した
		// レコードのコメントが残る。items を外したアプリ（display）ではどちらにも無い。
		const deleters = ['apps/admin-template/core/src/rest/items.rs', tauriFile].filter((file) =>
			fs.existsSync(path.join(repoRoot, file))
		);
		const sweeping = deleters.filter(
			(file) =>
				(
					withoutTestModules(stripComments(read(file))).match(
						new RegExp(`\\b${PARENT_SWEEP}\\s*\\(`, 'g')
					) ?? []
				).length >= 2
		);
		const deletesItems = (file) =>
			/\bbulk_delete_as\s*\(/.test(withoutTestModules(stripComments(read(file))));
		for (const file of deleters)
			if (deletesItems(file) && !sweeping.includes(file))
				fail(
					rule,
					file,
					`items の削除と一括削除の両方が \`${PARENT_SWEEP}\` を呼んでいない（§1、設計 §4.4。ごみ箱を通らない削除でコメントが残る）`
				);
		for (const fnName of callerLiteralsOutsideBuilder(withoutTestModules(wiring), CALLER, BUILDER))
			fail(
				rule,
				wiringFile,
				`${fnName ? `\`fn ${fnName}\`` : '関数の外'} が \`${CALLER} { … }\` を直接作っている（配線層は作らない）`
			);
		// 両経路が 5 つの関数を全部使い、`fn comment_caller` を 1 つずつ持つこと。
		for (const file of [restFile, tauriFile]) {
			if (!fs.existsSync(path.join(repoRoot, file))) continue;
			const src = withoutTestModules(stripComments(read(file)));
			for (const guard of GUARDS)
				if (!new RegExp(`\\b${guard}\\s*\\(`).test(src))
					fail(rule, file, `\`${guard}\` を呼んでいない（§1、両経路で同じ判定）`);
			const builders = countCallerBuilders(src, CALLER, BUILDER);
			if (builders !== 1)
				fail(
					rule,
					file,
					`\`${CALLER}\` を作る \`fn ${BUILDER}\` が ${builders} 個（経路ごとに 1 つ。検査の前提が変わったなら検査を更新）`
				);
			// 本人の UID は監査の主体（`AuditActor::attribute` の結果）から取る。要求からは読まない。
			const builder = src.split(/\bfn /).find((seg) => seg.startsWith(`${BUILDER}<`)) ?? '';
			if (!/\buid:\s*(?:\w+\.)*actor\s*\.\s*uid\b/.test(builder))
				fail(
					rule,
					file,
					`\`fn ${BUILDER}\` の \`uid\` が監査の主体（\`actor.uid\`）から取られていない（§1、本人の決め方を経路ごとに変えない。ADR-0034・ADR-0042 の追記）`
				);
		}
		if (!results.some((r) => r.includes(`[${rule}]`)))
			pass(
				rule,
				`コメントの読み書きは REST / Tauri とも comment_wiring の関数（${GUARDS.length} つ）を通り、${CALLER} は各経路の ${BUILDER} だけが作る（本人の UID は監査の主体から）`
			);
	}
}

// --- 18. banto-identity は純粋な部品で、コアから依存されない（conventions §3・§4、ADR-0042 §1・§2） --
//
// - `crates/banto-identity` の依存は、名前を挙げたものだけ（tokio・axum・sqlx・tauri を足さない。
//   増やすときは ADR とこの一覧を直す）。src は unsafe・ファイル・通信・時計に触らない。
// - 署名の crate `ed25519-dalek` を直接の依存に持つのは `banto-identity` だけ。
// - `banto-identity` に依存してよいのは `banto-admin-services`・`banto-server` だけで、
//   `optional = true`（既定で off の feature `identity` の内側）に限る。コアは依存しない。

{
	const rule = 'identity-pure';
	const IDENTITY = 'crates/banto-identity';
	const IDENTITY_DEPS = ['ed25519-dalek', 'serde', 'serde_json', 'sha2', 'thiserror'];
	const MAY_USE_IDENTITY = ['crates/banto-admin-services', 'crates/banto-server'];
	if (!fs.existsSync(path.join(repoRoot, IDENTITY, 'Cargo.toml'))) {
		skip(rule, `${IDENTITY} が無い（派生アプリ）`);
	} else {
		/** `[dependencies]`・`[dev-dependencies]`・`[build-dependencies]`・target ごとの表の、依存の名前。 */
		const depNames = (toml) => {
			const names = [];
			let inDeps = false;
			for (const line of toml.split(/\r?\n/)) {
				const table = line.match(/^\s*\[([^\]]+)\]/);
				if (table) inDeps = /(^|\.)(dev-|build-)?dependencies$/.test(table[1].trim());
				else if (inDeps) {
					const dep = line.match(/^\s*([A-Za-z0-9_-]+)\s*(=|\.)/);
					if (dep) names.push({ name: dep[1], line });
				}
			}
			return names;
		};
		const manifest = `${IDENTITY}/Cargo.toml`;
		const own = depNames(read(manifest)).map((d) => d.name);
		for (const name of own.filter((n) => !IDENTITY_DEPS.includes(n)))
			fail(
				rule,
				manifest,
				`依存 ${name} は一覧に無い（純粋な部品に依存を足すなら ADR-0042 と一覧を直す）`
			);
		for (const name of IDENTITY_DEPS.filter((n) => !own.includes(n)))
			fail(rule, manifest, `一覧の依存 ${name} が宣言に無い（一覧から消す）`);

		let sources = 0;
		for (const file of walk(`${IDENTITY}/src`, ['.rs'])) {
			sources++;
			const src = read(file);
			const hit = src.match(
				/\bunsafe\s*(\{|fn|impl)|\bstd::(fs|net|env|process)\b|\b(SystemTime|Instant)\b|^\s*use (tokio|axum|sqlx|tauri)\b/m
			);
			if (hit) fail(rule, file, `\`${hit[0].trim()}\` は純粋な部品に持ち込まない（ADR-0042 §1）`);
		}
		if (!/^#!\[forbid\(unsafe_code\)\]/m.test(read(`${IDENTITY}/src/lib.rs`)))
			fail(rule, `${IDENTITY}/src/lib.rs`, '`#![forbid(unsafe_code)]` が無い');

		const manifests = ['Cargo.toml'];
		for (const dir of ['crates', 'apps/admin-template'])
			for (const d of fs.readdirSync(path.join(repoRoot, dir), { withFileTypes: true }))
				if (d.isDirectory() && fs.existsSync(path.join(repoRoot, dir, d.name, 'Cargo.toml')))
					manifests.push(`${dir}/${d.name}/Cargo.toml`);
		for (const file of manifests.filter((f) => f !== manifest)) {
			for (const { name, line } of depNames(read(file))) {
				if (name === 'ed25519-dalek')
					fail(
						rule,
						file,
						'`ed25519-dalek` を直接の依存に持つのは banto-identity だけ（ADR-0042 §1）'
					);
				if (name !== 'banto-identity') continue;
				if (file === 'Cargo.toml') continue; // [workspace.dependencies] の宣言
				if (!MAY_USE_IDENTITY.some((dir) => file === `${dir}/Cargo.toml`))
					fail(
						rule,
						file,
						'banto-identity に依存してよいのは banto-admin-services・banto-server だけ（§4）'
					);
				else if (!/optional\s*=\s*true/.test(line))
					fail(
						rule,
						file,
						'banto-identity は `optional = true`（feature `identity` の内側）で引く'
					);
			}
		}
		if (!results.some((r) => r.includes(`[${rule}]`)))
			pass(
				rule,
				`banto-identity の依存は ${IDENTITY_DEPS.length} 個の一覧どおり、src ${sources} ファイルに unsafe・IO・時計なし、ほかの ${manifests.length - 1} の Cargo.toml からの依存は規約どおり`
			);
	}
}

// --- 19. backdrop-filter は -webkit- を先に書く（conventions §9） ---------------------

{
	const rule = 'backdrop-filter-order';
	let checked = 0;
	const sources = [
		...[...walk('packages', ['.svelte', '.css'])].filter((f) => f.includes('/src/')),
		...walk('apps/admin-template/src', ['.svelte', '.css'])
	];
	for (const file of sources) {
		const src = read(file);
		const blocks = file.endsWith('.css')
			? [{ css: src, offset: 0 }]
			: [...src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => ({
					css: m[1],
					offset: src.slice(0, m.index + m[0].indexOf('>') + 1).split('\n').length - 1
				}));
		for (const { css, offset } of blocks) {
			checked++;
			for (const hit of findBackdropFilterOrder(css))
				fail(
					rule,
					file,
					`${hit.line + offset} 行目 \`-webkit-backdrop-filter\` ${
						hit.kind === 'after-standard'
							? 'が無印より後ろ — 本番ビルドの圧縮が無印を捨てる。`-webkit-` を先に書く（§9）'
							: 'だけがある — 無印の `backdrop-filter` を後ろに足す（§9）'
					}`
				);
		}
	}
	if (!results.some((r) => r.includes(`[${rule}]`)))
		pass(rule, `packages・admin-template の ${checked} スタイルの backdrop-filter は無印が後ろ`);
}

// --- 結果 -------------------------------------------------------------------

console.log('verify:architecture — docs/conventions.md の機械検査\n');
for (const line of results) console.log(line);
if (failures > 0) {
	console.error(
		`\n${failures} 件の違反。意図的な例外なら、正当化コメントをコードに書いた上で本スクリプトの許可リストに理由付きで追加してください。`
	);
	process.exit(1);
}
console.log('\nすべて通過');
