/**
 * `scripts/scaffold.mjs` の軽量テスト（scaffold-presets-plan §7.3）。
 * 依存を足さない（Node 標準の `node:test` のみ、conventions §3）。
 *
 * 対話モード（`--interactive`）は人間向けの UX なので厚くテストしない。
 * ここでは「入力を作る」部分だけを、pipe された stdin で実プロセスを起動して
 * 軽く確認する。`--dry-run` を必ず併用するため実リポジトリには一切書き込まない
 * （removers はファイルを読むだけなので実 repoRoot に対して実行して安全）。
 * 実際に適用するテスト（再実行安全・パターンのずれ）は、一時ディレクトリへの
 * コピーで走らせる（rename.test.mjs と同じ方式）。
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import vm from 'node:vm';
import * as prettier from 'prettier';
import {
	createEditor,
	dropBlock,
	tidyEditedRegion,
	tidyForPrettier,
	tidyWindow
} from './lib/template-edit.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const scaffold = path.join(repoRoot, 'scripts/scaffold.mjs');

function run(args, input) {
	return spawnSync(process.execPath, [scaffold, ...args], {
		cwd: repoRoot,
		encoding: 'utf8',
		input
	});
}

test('--preset bogus は非0終了する（ガード）', () => {
	const res = run(['--preset', 'bogus'], '');
	assert.notEqual(res.status, 0, 'bogus プリセットが成功してしまった');
	assert.match(res.stderr, /エラー/);
});

test('--interactive と --preset の併用はエラー', () => {
	const res = run(['--interactive', '--preset', 'minimal'], '');
	assert.notEqual(res.status, 0);
	assert.match(res.stderr, /同時に指定できません/);
});

test('--interactive --dry-run はプリセット選択（1=minimal）を pipe stdin から読み、計画を表示する', () => {
	const res = run(['--interactive', '--dry-run'], '1\n');
	assert.equal(res.status, 0, `非0終了:\n${res.stdout}\n${res.stderr}`);
	assert.match(
		res.stdout,
		/削除する資産: charts, dock, glass, controlRoom, commandPalette, attachments, report, tree/
	);
});

test('--interactive --dry-run は custom（5）で資産ごとの残す/削除を pipe stdin から読む', () => {
	// charts/dock は残す(Y)、それ以外（glass/controlRoom/commandPalette/attachments/report/tree/configDrafts/touchKeys/pdfViewer/lineItems/comments）は
	// 削除する(n)。custom で聞かれるのは**オプション資産13種だけ**（display の items/画面削除は
	// 一括適用なので個別トグルの対象外 — scaffold.mjs の `CUSTOM_TOGGLEABLE`）。
	const res = run(['--interactive', '--dry-run'], '5\nY\nY\nn\nn\nn\nn\nn\nn\nn\nn\nn\nn\nn\n');
	assert.equal(res.status, 0, `非0終了:\n${res.stdout}\n${res.stderr}`);
	assert.match(
		res.stdout,
		/削除する資産: glass, controlRoom, commandPalette, attachments, report, tree, configDrafts, touchKeys, pdfViewer, lineItems, comments/
	);
});

test('--interactive --dry-run は display（4）を選べる', () => {
	const res = run(['--interactive', '--dry-run'], '4\n');
	assert.equal(res.status, 0, `非0終了:\n${res.stdout}\n${res.stderr}`);
	assert.match(res.stdout, /足す工程: displayDefaults/);
});

test('--interactive は確認で n を選ぶと変更せずに正常終了する', () => {
	const res = run(['--interactive'], '1\nn\n');
	assert.equal(res.status, 0, `非0終了:\n${res.stdout}\n${res.stderr}`);
	assert.match(res.stdout, /中止しました/);
	// --dry-run を付けていないため書き込みが走り得る経路だが、n で中止したので
	// 「適用しました」やファイル編集ログは出てこないはず。
	assert.doesNotMatch(res.stdout, /適用しました/);
});

// display プリセット（docs/design/display-preset-plan.md §3.2、Issue #190）の計画テスト。
// `--dry-run --strict` は「pristine な出荷ツリーで全アンカーが一致すること」の
// 機械検査そのものなので、アンカーがドリフトすればここで落ちる（
// template-acceptance.yml の presets ジョブが実際に適用する前の軽量ガード）。
test('--preset display --dry-run --strict が全アンカー一致で通り、削除と追加の両方を計画する', () => {
	const res = run(['--preset', 'display', '--dry-run', '--strict'], '');
	assert.equal(res.status, 0, `非0終了:\n${res.stdout}\n${res.stderr}`);
	// minimal の13資産 + display 固有の3 remover、そして唯一の「足す」工程。
	assert.match(
		res.stdout,
		/削除する資産: charts, dock, glass, controlRoom, commandPalette, attachments, report, tree, configDrafts, touchKeys, pdfViewer, lineItems, comments, items, adminPages, dashboard/
	);
	assert.match(res.stdout, /足す工程: displayDefaults/);
	// display の「足す」側の要（plan §3.2）。どれが欠けても表示専用アプリとして
	// 起動しないので、計画に出ていることをキーとなる4点で確かめる。
	assert.match(res.stdout, /monitor ページ配置/);
	assert.match(res.stdout, /FIRST_BOOT_SETTINGS に display の既定を設定/);
	assert.match(res.stdout, /KIOSK_DEFAULT を true に/);
	assert.match(res.stdout, /banto\.i18n を raw に/);
});

test('--preset minimal|standard|full|display は --dry-run --strict で全て通る', () => {
	for (const preset of ['minimal', 'standard', 'full', 'display']) {
		const res = run(['--preset', preset, '--dry-run', '--strict'], '');
		assert.equal(
			res.status,
			0,
			`preset ${preset} が --strict で失敗:\n${res.stdout}\n${res.stderr}`
		);
	}
});

test('--strict と --interactive の併用はエラー', () => {
	const res = run(['--interactive', '--strict'], '');
	assert.notEqual(res.status, 0);
	assert.match(res.stderr, /--strict は --preset 専用/);
});

// packages/ と scaffold の同期トリップワイヤ（maintenance-review-2026-08 H-1 の再発防止）。
// 新しいパッケージを足したら、(a) remover を書いて ORDER に登録する、
// (b) コア扱いにする、(c) 「scaffold は触れない」除外として本テストに理由付きで
// 追記する、のいずれかを明示的に選ばない限り CI が落ちる。
// tree（#143-144 追加時）が scaffold から漏れて minimal でもデモが残った実例への対策。
test('packages/ の全パッケージが scaffold の判断（remover / コア / 除外）に登録されている', () => {
	// コア（常在。scaffold は触れない前提のパッケージ）
	const CORE = new Set(['admin-core', 'forms', 'theme', 'grid-svelte', 'ui']);
	// 資産 → 対応パッケージ（アプリ内資産のみの glass/commandPalette はパッケージ無し）
	// touch-keys-svelte（ADR-0036、#937 T7）は `/ui-demo` のカードとして配線したので、remover（touchKeys）を持つ。
	// pdf-viewer-svelte（ADR-0041、#1189 PR2）も同じ（remover は pdfViewer）。
	// comments（#1365）は `items` の詳細の下のパネルとして配線した（remover は comments。サーバー側も外す）。
	const ASSET_PACKAGES = new Set([
		'charts',
		'dock-svelte',
		'attachments',
		'comments',
		'report',
		'tree-svelte',
		'touch-keys-svelte',
		'pdf-viewer-svelte'
	]);
	// 意図的な除外（レシピのみ・未配線。scaffold.mjs 冒頭 doc と plan §3 の決定）。
	// image-assets（ADR-0020 §6）もアプリが依存しない未配線のオプションで、外すアプリ側の配線が無い。
	// パッケージ本体は他の remover と同じく同梱のまま（消すと docs の参照が rule docs-package-refs に落ちる）。
	const EXCLUDED = new Set(['scan-wedge', 'image-assets']);

	const source = fs.readFileSync(path.join(repoRoot, 'scripts/scaffold.mjs'), 'utf8');
	const dirs = fs
		.readdirSync(path.join(repoRoot, 'packages'), { withFileTypes: true })
		.filter((e) => e.isDirectory())
		.map((e) => e.name);
	for (const dir of dirs) {
		assert.ok(
			CORE.has(dir) || ASSET_PACKAGES.has(dir) || EXCLUDED.has(dir),
			`packages/${dir} が scaffold の判断に未登録です。remover を追加して ORDER に登録するか、` +
				`本テストの CORE / EXCLUDED に理由付きで追記してください（scaffold-presets-plan §5）`
		);
		// 資産パッケージは remover 側の実在も確認（テスト表と scaffold 本体の両建てドリフト防止）
		if (ASSET_PACKAGES.has(dir)) {
			// REMOVERS のキーは camelCase（touch-keys-svelte → touchKeys）。
			const asset = dir.replace(/-svelte$/, '').replace(/-([a-z])/g, (_, c) => c.toUpperCase());
			assert.match(
				source,
				new RegExp(`\\b${asset}: remove`),
				`scripts/scaffold.mjs の REMOVERS に '${asset}' が見つかりません（packages/${dir} 用）`
			);
		}
	}
});

// PRESETS / ORDER / REMOVERS の三者一致（display で工程が3倍に増えたので、
// 「ORDER に載せ忘れた工程は黙って実行されない」事故を機械で止める）。
// `--dry-run` の計画出力を一次情報にする（scaffold.mjs を import せずに済む —
// あのモジュールはトップレベルで引数を解析し process.exit するため）。
test('各プリセットの全工程が ORDER に載っていて、計画出力に現れる', () => {
	const EXPECTED = {
		minimal: [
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
			'comments'
		],
		standard: ['attachments', 'report', 'tree', 'touchKeys', 'pdfViewer', 'lineItems', 'comments'],
		full: [],
		display: [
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
		]
	};
	for (const [preset, steps] of Object.entries(EXPECTED)) {
		const res = run(['--preset', preset, '--dry-run'], '');
		assert.equal(res.status, 0, `preset ${preset} が失敗:\n${res.stdout}\n${res.stderr}`);
		for (const step of steps)
			assert.ok(
				res.stdout.includes(`\n# ${step}\n`),
				`preset ${preset} の計画に工程 '${step}' が出ていません（ORDER への登録漏れ？）`
			);
		if (steps.length === 0) assert.match(res.stdout, /削除する資産: なし/);
	}
});

// --- 削除系の「見つからない」の扱い（#325 PR2） -------------------------------
//
// 削除系（drop / cutRegion / cutEnd / removeMessageKeys）は、見つからないと
// `null`（適用済み）を返す。これだけだと、テンプレート側の書き方が変わって
// パターンがずれたときも「適用済み」として黙って先へ進み、消したファイルへの
// import が残るツリーでも `--dry-run` が緑になる（SvelteKit 3 の `$lib` → `#lib`
// で実際に起きた）。工程の印（その工程が消すファイル）がまだ在る＝初回適用なら
// 失敗にし、印が既に無い＝再実行なら適用済みのまま、を確かめる。

function tmpTree(files) {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'banto-template-edit-'));
	for (const [rel, content] of Object.entries(files)) {
		fs.mkdirSync(path.dirname(path.join(dir, rel)), { recursive: true });
		fs.writeFileSync(path.join(dir, rel), content);
	}
	return dir;
}

/** console.error を黙らせて `fn` を走らせる（失敗の報告は failures で見る）。 */
function quiet(fn) {
	const original = console.error;
	console.error = () => {};
	try {
		return fn();
	} finally {
		console.error = original;
	}
}

test('editRemoval: 印が在る（初回適用）のに削除パターンが無ければ失敗にする', () => {
	const dir = tmpTree({ 'a.ts': 'keep\n', 'marker.ts': '' });
	try {
		const editor = createEditor({ repoRoot: dir, dryRun: true });
		editor.beginStep('marker.ts');
		quiet(() => editor.editRemoval('a.ts', 'drop', (s) => dropBlock(s, 'gone\n')));
		assert.equal(editor.failures, 1);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('editRemoval: 印が既に無い（再実行）なら見つからない＝適用済み（--strict では失敗）', () => {
	const dir = tmpTree({ 'a.ts': 'keep\n' });
	try {
		const editor = createEditor({ repoRoot: dir, dryRun: true });
		editor.beginStep('marker.ts');
		editor.editRemoval('a.ts', 'drop', (s) => dropBlock(s, 'gone\n'));
		assert.equal(editor.failures, 0);
		assert.match(editor.changes.join('\n'), /適用済み/);

		const strict = createEditor({ repoRoot: dir, dryRun: true, strict: true });
		strict.beginStep('marker.ts');
		quiet(() => strict.editRemoval('a.ts', 'drop', (s) => dropBlock(s, 'gone\n')));
		assert.equal(strict.failures, 1);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('editRemoval: 初回適用の判定は工程の開始時に固定し、途中で印を消しても変わらない', () => {
	const dir = tmpTree({ 'a.ts': 'drop me\nkeep\n', 'marker.ts': '' });
	try {
		const editor = createEditor({ repoRoot: dir });
		editor.beginStep('marker.ts');
		editor.editRemoval('a.ts', 'drop 1', (s) => dropBlock(s, 'drop me\n'));
		editor.removeFile('marker.ts', '印を削除');
		// 同じ工程の続き: 印は消えたが初回適用のまま＝見つからなければ失敗。
		quiet(() => editor.editRemoval('a.ts', 'drop 2', (s) => dropBlock(s, 'gone\n')));
		assert.equal(editor.failures, 1);
		assert.equal(fs.readFileSync(path.join(dir, 'a.ts'), 'utf8'), 'keep\n');

		// 2 回目の適用（印が無い）は全部適用済みで通る。
		const again = createEditor({ repoRoot: dir });
		again.beginStep('marker.ts');
		again.editRemoval('a.ts', 'drop 1', (s) => dropBlock(s, 'drop me\n'));
		assert.equal(again.failures, 0);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('editRemoval: 工程が始まっていない／印が null の工程では投げる', () => {
	const dir = tmpTree({ 'a.ts': 'keep\n' });
	try {
		const editor = createEditor({ repoRoot: dir, dryRun: true });
		assert.throws(() => editor.editRemoval('a.ts', 'drop', (s) => dropBlock(s, 'x')), /beginStep/);
		editor.beginStep(null);
		assert.throws(() => editor.editRemoval('a.ts', 'drop', (s) => dropBlock(s, 'x')), /beginStep/);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// 実リポジトリのコピーで、scaffold.mjs 全体としての振る舞いを確かめる
// （rename.test.mjs と同じコピー方式。実リポジトリは書き換えない）。
const SKIP = ['node_modules', '.git', 'target', '.svelte-kit', 'build', 'dist'];
const skip = (src) =>
	SKIP.some((s) => src === path.join(repoRoot, s) || src.includes(`${path.sep}${s}${path.sep}`)) ||
	// 基準画像は大きいので除くが、control-room の 5 枚だけは残す（scaffold が削除する対象なので、
	// --strict の「削除対象が存在しません」にならないように）。ディレクトリ自体は残す。
	(/-snapshots[\\/]/.test(src) && !src.includes('control-room'));

function copyRepo() {
	const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'banto-scaffold-'));
	fs.cpSync(repoRoot, tmp, { recursive: true, filter: (src) => !skip(src) });
	return tmp;
}

function runIn(dir, args, input) {
	return spawnSync(process.execPath, [path.join(dir, 'scripts/scaffold.mjs'), ...args], {
		cwd: dir,
		encoding: 'utf8',
		input
	});
}

test('削除パターンがずれていると、--strict なしの --dry-run でも失敗する', () => {
	const dir = copyRepo();
	try {
		// ダッシュボードの登録の `[scaffold:charts]` の領域を 1 つ、scaffold が知らない書き方に変える
		// （SvelteKit 3 の移行で `$lib` → `#lib` になったのと同じ種類のずれ）。領域は 2 つあるので、
		// 「1 つでも当たれば成功」だと見逃す。数の突き合わせ（cutEveryMarked）で落ちること。
		const widgets = path.join(dir, 'apps/admin-template/src/lib/banto/dashboardWidgets.ts');
		const before = fs.readFileSync(widgets, 'utf8');
		const from = `// [scaffold:charts] begin\nimport `;
		assert.ok(
			before.includes(from),
			'テストの前提（登録の charts の import の領域）が見つからない'
		);
		fs.writeFileSync(widgets, before.replace(from, `// [scaffold:chart] begin\nimport `));

		const res = runIn(dir, ['--preset', 'minimal', '--dry-run']);
		assert.notEqual(res.status, 0, `ずれを見逃して成功した:\n${res.stdout}\n${res.stderr}`);
		assert.match(
			res.stderr,
			/登録: チャートのウィジェット（import と行）除去 — 期待したパターンが見つかりません/
		);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('minimal と display は 2 回適用しても成功する（再実行安全）', () => {
	for (const preset of ['minimal', 'display']) {
		const dir = copyRepo();
		try {
			const first = runIn(dir, ['--preset', preset]);
			assert.equal(first.status, 0, `${preset} 1 回目が失敗:\n${first.stdout}\n${first.stderr}`);
			const header = fs.readFileSync(
				path.join(dir, 'apps/admin-template/src/lib/components/Header.svelte'),
				'utf8'
			);
			assert.doesNotMatch(header, /\.search-pill|\.search-icon-only|\[scaffold:commandPalette\]/);
			assert.match(header, /\.user-trigger \{/);
			// 1 回目の生成物で、items 専用の名前の残り方を見る（#1137）。display は items を外すので
			// 残ると clippy の未使用の警告になる。minimal は items を外さないので exports_dir が残る。
			const tauriSrc = path.join(dir, 'apps/admin-template/src-tauri/src');
			for (const name of ['lib.rs', 'tests.rs']) {
				const body = fs.readFileSync(path.join(tauriSrc, name), 'utf8');
				if (preset === 'display') {
					assert.doesNotMatch(
						body,
						/\bListResult\b/,
						`display: ${name} に ListResult が残っている（#1137）`
					);
					assert.doesNotMatch(
						body,
						/\bexports_dir\b/,
						`display: ${name} に exports_dir が残っている（#1137）`
					);
				} else {
					assert.match(
						body,
						/\bexports_dir\b/,
						`minimal: ${name} から exports_dir が消えている（#1137）`
					);
				}
			}
			const second = runIn(dir, ['--preset', preset]);
			assert.equal(second.status, 0, `${preset} 2 回目が失敗:\n${second.stdout}\n${second.stderr}`);
			assert.doesNotMatch(second.stdout, /^ {2}✔/m, `${preset} 2 回目に変更が出た`);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

test('添付を外すプリセットでは rest/attachments.rs が消え、mod.rs に余る import も残らない', () => {
	const rest = 'apps/admin-template/core/src/rest';
	for (const preset of ['minimal', 'standard', 'display']) {
		const dir = copyRepo();
		try {
			const res = runIn(dir, ['--preset', preset, '--strict']);
			assert.equal(res.status, 0, `${preset} が失敗:\n${res.stdout}\n${res.stderr}`);
			assert.ok(
				!fs.existsSync(path.join(dir, rest, 'attachments.rs')),
				`${preset}: rest/attachments.rs が残っている（mod を消したのに実体が孤児になる）`
			);
			// 孤児ファイルが残っていないこと: 消した attachment_wiring を参照する .rs が無い。
			const orphans = fs
				.readdirSync(path.join(dir, rest))
				.filter((f) => f.endsWith('.rs'))
				.filter((f) =>
					fs.readFileSync(path.join(dir, rest, f), 'utf8').includes('crate::attachment_wiring')
				);
			assert.deepEqual(orphans, [], `${preset}: 削除済みの attachment_wiring を参照するファイル`);
			// attachments.rs だけが使っていた import（余ると -D warnings で落ちる）
			const mod = fs.readFileSync(path.join(dir, rest, 'mod.rs'), 'utf8');
			for (const unused of [
				'use axum::body::Bytes;',
				'use axum::response::Response;',
				'use serde::Deserialize;',
				'BantoError, ListParams',
				'Path, Query, State'
			])
				assert.ok(!mod.includes(unused), `${preset}: mod.rs に余る import が残っている: ${unused}`);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

test('添付を外すと items/[id] は ResourceDetail だけの薄いルートになる（ADR-0030 段 3）', () => {
	const dir = copyRepo();
	try {
		const newRoute = path.join(dir, 'apps/admin-template/src/routes/(app)/items/new/+page.svelte');
		const newRouteBefore = fs.readFileSync(newRoute, 'utf8');
		const res = runIn(dir, ['--preset', 'standard', '--strict']);
		assert.equal(res.status, 0, `standard が失敗:\n${res.stdout}\n${res.stderr}`);
		const edit = fs.readFileSync(
			path.join(dir, 'apps/admin-template/src/routes/(app)/items/[id]/+page.svelte'),
			'utf8'
		);
		for (const gone of ['attachments', 'AttachmentsPanel', '[scaffold:', 'snippet after'])
			assert.ok(!edit.includes(gone), `items/[id] に残っている: ${gone}`);
		assert.ok(
			edit.includes('\t<ResourceDetail resource={itemsResource} {id} />\n</div>'),
			`ResourceDetail が自己終了タグになっていない:\n${edit}`
		);
		// 新規作成のルートは添付と無関係なので変わらない。
		assert.equal(fs.readFileSync(newRoute, 'utf8'), newRouteBefore);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('帳票を外すと items の一覧から日報の import と actions snippet が消える（ADR-0030 段 4・5）', () => {
	const dir = copyRepo();
	try {
		const res = runIn(dir, ['--preset', 'standard', '--strict']);
		assert.equal(res.status, 0, `standard が失敗:\n${res.stdout}\n${res.stderr}`);
		const list = fs.readFileSync(
			path.join(dir, 'apps/admin-template/src/routes/(app)/items/+page.svelte'),
			'utf8'
		);
		for (const gone of [
			'FileText',
			'items/report',
			"m['items.report']",
			'[scaffold:',
			'snippet actions',
			"from '$app/navigation'",
			"from '$app/paths'"
		])
			assert.ok(!list.includes(gone), `items の一覧に残っている: ${gone}`);
		// CSV 取込は段 5 で部品の `csv.import` へ移ったので、ルートは部品を呼ぶだけになる。
		assert.ok(
			list.includes('<ResourceListPage resource={itemsResource}></ResourceListPage>\n'),
			`ResourceListPage の呼び出しが整っていない:\n${list}`
		);
		// import の区間を消した後に空白だけの行が残らない（prettier 整合）。
		assert.ok(
			list.includes(
				"import ResourceListPage from '#lib/resource/ResourceListPage.svelte';\n</script>\n"
			),
			'日報の import を消した跡が整っていない'
		);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('編集対象の一覧（verify-architecture の入力）に既知のファイルが含まれる', async () => {
	const { collectScaffoldTouchedFiles, listScaffoldPresets } =
		await import('./lib/scaffold-touched.mjs');
	// 一覧は scaffold の PRESETS から得る（手書きの複製は無い）。既知の 4 つは必ず含む。
	const presets = listScaffoldPresets(repoRoot);
	for (const known of ['minimal', 'standard', 'full', 'display'])
		assert.ok(presets.includes(known), `--list-presets に ${known} が無い`);
	const { edited, removed } = collectScaffoldTouchedFiles(repoRoot);
	assert.ok(edited.includes('apps/admin-template/vite.config.ts'), 'vite.config.ts が無い');
	assert.ok(removed.includes('crates/banto-attachments'), '削除対象が REMOVED に出ていない');
	assert.notEqual(run(['--preset', 'minimal', '--list-touched'], '').status, 0, '--dry-run 専用');
});

test('--list-banto-only は removeBantoReleaseOnly の消す path と一致する（check-doc-links が使う一覧）', () => {
	const listed = run(['--list-banto-only'], '').stdout.split(/\r?\n/).filter(Boolean);
	assert.ok(listed.includes('fixtures/external-consumer'));
	// 報告先が banto のままの SECURITY.md・CONTRIBUTING.md を派生アプリに残さない（#1340）。
	assert.ok(listed.includes('SECURITY.md'));
	assert.ok(listed.includes('CONTRIBUTING.md'));
	const plan = run(['--preset', 'minimal', '--dry-run'], '').stdout;
	for (const p of listed) assert.ok(plan.includes(p), `計画に ${p} が無い`);
});

// --- 派生アプリに本体専用の物を残さない（#1335） -------------------------------

const WORKFLOWS = '.github/workflows';
const readRepo = (rel) =>
	fs.readFileSync(path.join(repoRoot, rel), 'utf8').replaceAll('\r\n', '\n');

/** `jobs:` 直下のジョブごとの本文。 */
function jobsOf(yml) {
	const body = yml.slice(yml.indexOf('\njobs:\n') + '\njobs:\n'.length);
	return body.split(/^(?= {2}[\w-]+:\n)/m).filter((s) => /^ {2}[\w-]+:\n/.test(s));
}

test('本体専用のワークフローは scaffold が消し、消さないコピーでも走らない（#1335）', () => {
	const listed = run(['--list-banto-only'], '').stdout.split(/\r?\n/).filter(Boolean);
	for (const name of ['deploy-demo', 'template-acceptance', 'external-consumer', 'codeql'])
		assert.ok(listed.includes(`${WORKFLOWS}/${name}.yml`), `${name}.yml が一覧に無い`);
	for (const rel of listed.filter((p) => p.startsWith(`${WORKFLOWS}/`))) {
		const jobs = jobsOf(readRepo(rel));
		assert.ok(jobs.length > 0, `${rel}: ジョブを読めない`);
		for (const job of jobs) {
			// needs を持つジョブは、前のジョブが飛べば一緒に飛ぶ。
			if (/^ {4}needs:/m.test(job)) continue;
			assert.match(
				job,
				/^ {4}if:.*(\n {6}.*)*?github\.repository == 'tyaro\/banto'/m,
				`${rel}: ${job.split('\n')[0].trim()} に本体だけで走る if が無い`
			);
		}
	}
	// 残るワークフローは、Pages への公開も tyaro/banto の固定も持たない。
	for (const name of fs.readdirSync(path.join(repoRoot, WORKFLOWS))) {
		const rel = `${WORKFLOWS}/${name}`;
		if (listed.includes(rel)) continue;
		const code = readRepo(rel).replace(/^\s*#.*$/gm, '');
		assert.doesNotMatch(code, /actions\/deploy-pages|tyaro\/banto(?![\w-])/, rel);
	}
});

test('Git 管理のファイルに、開発機の絶対パスが無い（#1335）', () => {
	const res = spawnSync('git', ['ls-files', '-z'], { cwd: repoRoot, encoding: 'utf8' });
	assert.equal(res.status, 0, res.stderr);
	// 設定は、ドライブ文字で始まるパスを一切持たない。ほかのコードは、開発機の形（D:\develop\…、
	// 実在しそうな利用者のフォルダ）だけを見る（テストの `C:\Program Files`・`C:\Users\me` 等は正当）。
	// 文書（.md）は例示があるので対象外。
	const config = /^(\.claude|\.github|\.vscode)\/|(^|\/)package\.json$/;
	const anyDrive = /(?<![A-Za-z])[A-Za-z]:(\\{1,2}|\/(?!\/))[A-Za-z]/;
	const devMachine = /(?<![A-Za-z])[A-Za-z]:[\\/]+(develop[\\/]|Users[\\/]+(?!Public\b)\w{3,})/;
	const hits = [];
	for (const file of res.stdout.split('\0')) {
		if (!/\.(json|toml|ya?ml|[cm]?[jt]s|svelte|rs|ps1|sh|cmd|bat|nsh)$/.test(file)) continue;
		if (file === 'scripts/scaffold.test.mjs') continue;
		if ((config.test(file) ? anyDrive : devMachine).test(readRepo(file))) hits.push(file);
	}
	assert.deepEqual(hits, []);
});

test('どのプリセットでも、banto の報告先と、消えた SECURITY.md・CONTRIBUTING.md への案内を残さない（#1340）', () => {
	for (const preset of ['minimal', 'standard', 'full', 'display']) {
		const dir = copyRepo();
		try {
			const res = runIn(dir, ['--preset', preset, '--strict']);
			assert.equal(res.status, 0, `${preset} が失敗:\n${res.stdout}\n${res.stderr}`);
			for (const rel of ['SECURITY.md', 'CONTRIBUTING.md'])
				assert.ok(!fs.existsSync(path.join(dir, rel)), `${preset}: ${rel}`);
			for (const rel of ['README.md', 'README.en.md'])
				assert.doesNotMatch(
					fs.readFileSync(path.join(dir, rel), 'utf8'),
					/SECURITY\.md|security\/advisories|CONTRIBUTING\.md|参加のしかた|## Contributing/,
					`${preset}: ${rel}`
				);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

/** SECURITY.md・CONTRIBUTING.md・README を書き換えたコピーに standard を適用し、結果と適用後の読み取りを渡す。 */
function withContactDocs(edits, check) {
	const dir = copyRepo();
	try {
		const read = (rel) => fs.readFileSync(path.join(dir, rel), 'utf8');
		for (const [rel, edit] of Object.entries(edits))
			fs.writeFileSync(path.join(dir, rel), edit(read(rel)));
		const before = Object.fromEntries(
			['SECURITY.md', 'CONTRIBUTING.md', 'README.md', 'README.en.md', 'package.json'].map((rel) => [
				rel,
				read(rel)
			])
		);
		check(runIn(dir, ['--preset', 'standard']), before, read, dir);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
}
const BANTO_REPORT = 'https://github.com/tyaro/banto/security/advisories/new';

test('SECURITY.md が本体のままで、書き換えた README がそこを指すなら、何も変えずに止める（#1340）', () => {
	const own = '# My App\n\n報告先は [SECURITY.md](SECURITY.md)。\n';
	withContactDocs({ 'README.md': () => own }, (res, before, read) => {
		assert.equal(res.status, 1, res.stdout);
		assert.match(res.stderr, /README\.md が SECURITY\.md を指しています/);
		for (const [rel, text] of Object.entries(before)) assert.equal(read(rel), text, rel);
	});
});

test('SECURITY.md を指さない、書き換えた README は変えない（#1340）', () => {
	const own = '# My App\n';
	withContactDocs({ 'README.md': () => own }, (res, _before, read, dir) => {
		assert.equal(res.status, 0, `${res.stdout}\n${res.stderr}`);
		assert.equal(read('README.md'), own);
		assert.ok(!fs.existsSync(path.join(dir, 'SECURITY.md')));
	});
});

test('書き換えた SECURITY.md は README の案内ごと残し、banto の報告先が残っていれば知らせる（#1340）', () => {
	const cases = [
		['自分の報告先だけ', () => '# Security\n\n報告先: security@example.com\n', false],
		['表示の文字列だけ', (s) => s.replace('Security タブの', '下の'), true],
		['日本語の側だけ', (s) => s.replace(BANTO_REPORT, 'https://example.com/report'), true]
	];
	for (const [name, edit, warns] of cases)
		withContactDocs({ 'SECURITY.md': edit }, (res, before, read) => {
			assert.equal(res.status, 0, `${name}: ${res.stdout}\n${res.stderr}`);
			assert.equal(read('SECURITY.md'), before['SECURITY.md'], name);
			for (const rel of ['README.md', 'README.en.md']) {
				const notice = before[rel].split('\n').find((line) => line.includes('[SECURITY.md]'));
				assert.ok(read(rel).split('\n').includes(notice), `${name}: ${rel}`);
				assert.doesNotMatch(read(rel), /CONTRIBUTING\.md/, `${name}: ${rel}`);
			}
			assert.equal(/警告: SECURITY\.md に banto の報告先/.test(res.stderr), warns, name);
		});
});

test('書き換えた CONTRIBUTING.md は README の案内ごと残し、SECURITY.md だけを消す（#1340）', () => {
	const cases = [
		['自分の窓口だけ', '# Contributing\n\nissues@example.com へ。\n', false],
		['banto の窓口が残る', '# Contributing\n\nhttps://github.com/tyaro/banto/issues へ。\n', true]
	];
	for (const [name, own, warns] of cases)
		withContactDocs({ 'CONTRIBUTING.md': () => own }, (res, _before, read, dir) => {
			assert.equal(res.status, 0, `${name}: ${res.stdout}\n${res.stderr}`);
			assert.equal(read('CONTRIBUTING.md'), own, name);
			assert.ok(!fs.existsSync(path.join(dir, 'SECURITY.md')), name);
			for (const rel of ['README.md', 'README.en.md']) {
				assert.match(read(rel), /\[CONTRIBUTING\.md\]/, `${name}: ${rel}`);
				assert.doesNotMatch(read(rel), /SECURITY\.md/, `${name}: ${rel}`);
			}
			assert.equal(/警告: CONTRIBUTING\.md に banto の報告先/.test(res.stderr), warns, name);
		});
});

test('残す CONTRIBUTING.md が、消す SECURITY.md を指すなら、何も変えずに止める（#1340）', () => {
	const edit = (s) => s.replace('個人で保守しています', '社内で保守しています');
	withContactDocs({ 'CONTRIBUTING.md': edit }, (res, before, read) => {
		assert.equal(res.status, 1, res.stdout);
		assert.match(res.stderr, /CONTRIBUTING\.md が SECURITY\.md を指しています/);
		for (const [rel, text] of Object.entries(before)) assert.equal(read(rel), text, rel);
	});
});

test('報告先だけを書き換えた CONTRIBUTING.md に changelog.d/ への案内が残るなら、何も変えずに止める（#1340）', () => {
	const own = (s) => s.replaceAll('github.com/tyaro/banto', 'github.com/me/my-app');
	const docs = { 'SECURITY.md': own, 'CONTRIBUTING.md': own };
	withContactDocs(docs, (res, before, read, dir) => {
		assert.equal(res.status, 1, res.stdout);
		assert.match(res.stderr, /CONTRIBUTING\.md が changelog\.d を指しています/);
		for (const [rel, text] of Object.entries(before)) assert.equal(read(rel), text, rel);
		assert.ok(fs.existsSync(path.join(dir, 'changelog.d/README.md')));
	});
	// 案内の通りに日本語・英語の両方から消せば、両方の文書を残して通る。
	const noLink = (s) => own(s).replaceAll('[changelog.d/](changelog.d/README.md)', 'CHANGELOG.md');
	withContactDocs({ ...docs, 'CONTRIBUTING.md': noLink }, (res, before, read, dir) => {
		assert.equal(res.status, 0, `${res.stdout}\n${res.stderr}`);
		for (const rel of ['SECURITY.md', 'CONTRIBUTING.md']) assert.equal(read(rel), before[rel], rel);
		assert.ok(!fs.existsSync(path.join(dir, 'changelog.d')));
	});
});

test('チャートと dock を外す minimal では、ダッシュボードの登録・KPI・ページにその参照（未使用警告の元）が残らない', () => {
	// #716 W1: ページはチャートを import しない。チャートは登録の行 + 部品のファイルで、
	// scaffold は `[scaffold:charts]` / `[scaffold:dock]` の領域と部品を消す。
	// W2: 残るのは、登録の順に 1 列で積む表示（DashboardWidgetStack）と、コアだけで描く一覧のウィジェット。
	const dir = copyRepo();
	try {
		const res = runIn(dir, ['--preset', 'minimal', '--strict']);
		assert.equal(res.status, 0, `minimal が失敗:\n${res.stdout}\n${res.stderr}`);
		const app = path.join(dir, 'apps/admin-template/src');
		const read = (rel) => fs.readFileSync(path.join(app, rel), 'utf8');
		const files = {
			page: read('routes/(app)/dashboard/+page.svelte'),
			widgets: read('lib/banto/dashboardWidgets.ts'),
			widgetsTest: read('lib/banto/dashboardWidgets.test.ts'),
			kpis: read('lib/banto/dashboardKpis.ts'),
			strip: read('lib/components/DashboardKpiStrip.svelte')
		};
		for (const [name, src] of Object.entries(files)) {
			for (const gone of [
				'@banto/charts',
				'@banto/dock-svelte',
				'components/dashboard/charts',
				'] begin',
				'] end'
			])
				assert.ok(!src.includes(gone), `${name} に ${gone} が残っている`);
		}
		for (const gone of [
			'<DockHost',
			'<PageViewMenu',
			'dockPanel',
			'provideDashboardMemoPane',
			'dashboardLayout.js',
			'DashboardWidgetFrame',
			'DraftSettleDialog',
			'page-measure"',
			'.page-measure',
			'.dock-wrapper',
			'.dock-panel',
			'.dock-status',
			'dockShown'
		])
			assert.ok(!files.page.includes(gone), `ページに ${gone} が残っている`);
		assert.match(files.page, /\.page \{/);
		for (const gone of ['MonthlyWidget', 'MemoWidget', "id: 'monthly'", "id: 'memo'"])
			assert.ok(!files.widgets.includes(gone), `登録に ${gone} が残っている`);
		// W2: 残る登録は一覧（grid-svelte = コア）だけ。ページはそれを 1 列で積む。
		assert.deepEqual(
			[...files.widgets.matchAll(/\bid: '([^']+)'/g)].map((found) => found[1]),
			['lowStock'],
			'登録に残る id が一覧だけでない'
		);
		assert.ok(
			files.page.includes(
				'<DashboardWidgetStack widgets={stackWidgets} {data} {onDrill} {select} />'
			),
			'「積む」表示が消えた'
		);
		// #882 C2: 選択の帯は charts を import しないので残る（選ぶウィジェットが無いので出ない）。
		assert.ok(files.page.includes('<DashboardSelectionBar'), '選択の帯が消えた');
		for (const kept of [
			'DashboardWidgetStack.svelte',
			'DashboardWidgetFrame.svelte',
			'LowStockWidget.svelte'
		])
			assert.ok(
				fs.existsSync(path.join(app, 'lib/components/dashboard', kept)),
				`${kept} が消えた`
			);
		for (const gone of ['dashboardLayout.ts', 'dashboardLayout.test.ts'])
			assert.ok(!fs.existsSync(path.join(app, 'lib/banto', gone)), `${gone} が残っている`);
		// #1000: 背景レイヤーの見本（DockHost を使う）は dock と一緒に消え、/theme-lab にリンクが残らない。
		assert.ok(
			!fs.existsSync(path.join(app, 'routes/(app)/theme-lab/workspace')),
			'背景レイヤーの見本のルートが残っている'
		);
		assert.ok(
			!fs.existsSync(path.join(dir, 'e2e/demo/workspace-background.spec.ts')),
			'背景レイヤーの demo の spec が残っている'
		);
		assert.ok(
			!fs.existsSync(path.join(dir, 'e2e/demo/control-room-zoom.spec.ts')),
			'表示倍率 200% の demo の spec が残っている'
		);
		const lab = read('routes/(app)/theme-lab/+page.svelte');
		for (const gone of ['themeLab.workspace', 'theme-lab/workspace', '[scaffold:dock]', 'resolve('])
			assert.ok(!lab.includes(gone), `/theme-lab に ${gone} が残っている`);
		for (const locale of ['ja', 'en'])
			assert.ok(
				!fs
					.readFileSync(path.join(dir, `apps/admin-template/messages/${locale}.json`), 'utf8')
					.includes('themeLab.workspace.'),
				`messages/${locale}.json に themeLab.workspace.* が残っている`
			);
		for (const gone of ['updatesByMonth', 'sparkline: '])
			assert.ok(!files.kpis.includes(gone), `KPI の定義に ${gone} が残っている`);
		assert.ok(!files.strip.includes('<Sparkline'), 'KPI の帯に Sparkline の描画が残っている');
		assert.ok(
			!fs.existsSync(path.join(app, 'lib/components/dashboard/charts')),
			'部品が残っている'
		);
		assert.ok(
			!fs.existsSync(path.join(app, 'lib/components/dashboard/MemoWidget.svelte')),
			'メモの部品が残っている'
		);
		// 残るもの: 登録（ページが引く）、KPI の帯と値、データの読み込み。
		assert.ok(files.widgets.includes('export const DASHBOARD_WIDGETS'), '登録の公開が消えた');
		assert.ok(files.page.includes('<DashboardKpiStrip {data} {filter} />'), 'KPI の帯が消えた');
		assert.ok(files.kpis.includes('data.stats.stockTotal'), 'KPI の値が消えた');
		// #882 D3: 在庫少のリンクは期間つきで残る（チャートの印と違い、charts に依存しない）。
		assert.ok(files.kpis.includes("drill: { kind: 'lowStock' }"), '在庫少のリンクが消えた');
		assert.ok(files.strip.includes('drillHref('), 'KPI のリンクの期間の組み立てが消えた');
		assert.ok(
			fs.existsSync(path.join(app, 'lib/banto/dashboardDrill.ts')),
			'ドリルダウンの URL の組み立てが消えた'
		);
		assert.ok(!files.widgets.includes('onMarkActivate'), '登録に印の配線が残っている');
		assert.ok(
			fs.existsSync(path.join(app, 'lib/banto/dashboardData.svelte.ts')),
			'読み込みが消えた'
		);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('charts だけを外して dock を残すと、背景レイヤーの見本はトレンドの窓だけを失う（#1000）', () => {
	// 見本（/theme-lab/workspace）は dock の資産だが、トレンドの窓だけが `@banto/charts` を使う。
	// custom で charts だけ外したとき、ページと demo の spec に charts の参照が残らず、一覧と入力は残る。
	const dir = copyRepo();
	try {
		const answers = ['5', 'n', ...Array(12).fill('Y'), 'y'].join('\n') + '\n';
		const res = runIn(dir, ['--interactive'], answers);
		assert.equal(res.status, 0, `charts だけの削除が失敗:\n${res.stdout}\n${res.stderr}`);
		assert.match(res.stdout, /削除する資産: charts\n/);
		const demo = path.join(dir, 'apps/admin-template/src/routes/(app)/theme-lab/workspace');
		const page = fs.readFileSync(path.join(demo, '+page.svelte'), 'utf8');
		const spec = fs.readFileSync(path.join(dir, 'e2e/demo/workspace-background.spec.ts'), 'utf8');
		assert.ok(
			!fs.existsSync(path.join(demo, 'WorkspaceTrend.svelte')),
			'トレンドの部品が残っている'
		);
		for (const gone of ['WorkspaceTrend', '[scaffold:charts]', "'trend'", 'panel.trend'])
			assert.ok(!page.includes(gone), `見本のページに ${gone} が残っている`);
		for (const gone of ['workspace-bg-trend', '[scaffold:charts]', 'トレンド'])
			assert.ok(!spec.includes(gone), `demo の spec に ${gone} が残っている`);
		for (const kept of ['<BantoGrid', "id: 'list'", "id: 'form'", '<WorkspaceBackground'])
			assert.ok(page.includes(kept), `見本のページから ${kept} が消えた`);
		for (const kept of ['workspace-bg-grid', 'onOpaqueSurface', 'PRESETS'])
			assert.ok(spec.includes(kept), `demo の spec から ${kept} が消えた`);
		assert.ok(!spec.endsWith('\n\n'), 'demo の spec の末尾に空行が残っている');
		for (const locale of ['ja', 'en']) {
			const messages = JSON.parse(
				fs.readFileSync(path.join(dir, `apps/admin-template/messages/${locale}.json`), 'utf8')
			);
			const keys = Object.keys(messages).filter((k) => k.startsWith('themeLab.workspace.'));
			assert.ok(keys.includes('themeLab.workspace.panel.list'), `${locale}: 一覧の文言が消えた`);
			assert.deepEqual(
				keys.filter((k) => k.includes('trend')),
				[],
				`messages/${locale}.json にトレンドの文言が残っている`
			);
		}
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('ガラスを外すプリセットでは AppearanceSection に vibrancy 専用の import が残らない', () => {
	// 残ると生成物の `pnpm lint`（--max-warnings=0）が未使用警告で落ちる。
	const section = 'apps/admin-template/src/routes/(app)/settings/AppearanceSection.svelte';
	for (const preset of ['minimal', 'display']) {
		const dir = copyRepo();
		try {
			const res = runIn(dir, ['--preset', preset, '--strict']);
			assert.equal(res.status, 0, `${preset} が失敗:\n${res.stdout}\n${res.stderr}`);
			const src = fs.readFileSync(path.join(dir, section), 'utf8');
			for (const unused of [
				"import { createUserNotify } from '#lib/banto/errorToastOwner.js';",
				'const notify = createUserNotify();',
				"import { errorMessage, tauri } from './shared';"
			])
				assert.ok(!src.includes(unused), `${preset}: 余る import が残っている: ${unused}`);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

// control-room（#1000）は glass と同じ ThemePreset の 2 行・設定画面の選択肢・コマンドパレットの
// 項目を触る。glass だけ・control-room だけ・両方・別々の実行のどれでも、置換パターンが一致して
// 同じ結果になること（custom の対話で、パレットは残して commands.ts も実際に編集させる）。
const SETTINGS_APPEARANCE =
	'apps/admin-template/src/routes/(app)/settings/AppearanceSection.svelte';

/** custom の回答（OPTIONAL_ASSETS の順: charts, dock, glass, controlRoom, パレット, …）。n=外す。 */
function customAnswers({ glass, controlRoom }) {
	const keep = (removed) => (removed ? 'n' : 'Y');
	const answers = ['5', 'Y', 'Y', keep(glass), keep(controlRoom), ...Array(9).fill('Y'), 'y'];
	return answers.join('\n') + '\n';
}

function readIn(dir, rel) {
	try {
		return fs.readFileSync(path.join(dir, rel), 'utf8');
	} catch {
		return ''; // パレットや画面ごと消えたプリセットではファイルが無い
	}
}

/**
 * app.html の初回描画のスクリプト（最初の <script>）を取り出して実行し、保存値ごとの
 * data-banto-preset を返す。ThemePreset とは別の許可リストなので、外した語の保存値が
 * 'standard' に落ちることを実行で確かめる（テキストの有無だけでは式の壊れを見逃す）。
 */
function firstPaintPreset(dir, stored) {
	const html = readIn(dir, 'apps/admin-template/src/app.html');
	const m = /<script>\n([\s\S]*?)<\/script>/.exec(html);
	assert.ok(m, 'app.html の初回描画のスクリプトが見つからない');
	const documentElement = { dataset: {}, lang: '' };
	vm.runInNewContext(m[1], {
		document: {
			documentElement,
			querySelector: () => ({ content: JSON.stringify({ fallback: 'ja', locales: ['ja'] }) })
		},
		localStorage: { getItem: (key) => (key === 'banto.preset' ? stored : null) },
		matchMedia: () => ({ matches: false }),
		JSON
	});
	return documentElement.dataset.bantoPreset;
}

function assertFirstPaint(dir, sel, where) {
	assert.equal(firstPaintPreset(dir, 'glass'), sel.glass ? 'standard' : 'glass', where);
	assert.equal(
		firstPaintPreset(dir, 'control-room'),
		sel.controlRoom ? 'standard' : 'control-room',
		where
	);
	assert.equal(firstPaintPreset(dir, 'standard'), 'standard', where);
	assert.equal(firstPaintPreset(dir, 'bogus'), 'standard', where);
	assert.equal(firstPaintPreset(dir, null), 'standard', where);
	if (sel.glass && sel.controlRoom) {
		const html = readIn(dir, 'apps/admin-template/src/app.html');
		assert.ok(!html.includes("getItem('banto.preset')"), `${where}: 使わない保存値の読みが残る`);
	}
}

function expectedUnion({ glass, controlRoom }) {
	const parts = ['standard', ...(glass ? [] : ['glass']), ...(controlRoom ? [] : ['control-room'])];
	return {
		type: `export type ThemePreset = ${parts.map((p) => `'${p}'`).join(' | ')};`,
		guard: `return ${parts.map((p) => `value === '${p}'`).join(' || ')};`
	};
}

function assertBackgroundSpec(bgSpec, sel, where) {
	assert.equal(
		bgSpec.includes('Glass: the body of a window stays opaque'),
		!sel.glass,
		`${where}: spec の Glass 固有の試験`
	);
	assert.equal(bgSpec.includes('[scaffold:glass]'), !sel.glass, `${where}: spec の glass の印`);
	const presets = /const PRESETS = \[([^\]]*)\] as const;/.exec(bgSpec)?.[1];
	assert.equal(
		presets,
		[
			"'standard'",
			...(sel.glass ? [] : ["'glass'"]),
			...(sel.controlRoom ? [] : ["'control-room'"])
		].join(', '),
		`${where}: spec の PRESETS`
	);
	for (const kept of [
		'the image loads behind the windows',
		'the list is read on an opaque surface',
		'the trend is read on an opaque surface'
	])
		assert.ok(bgSpec.includes(kept), `${where}: spec から ${kept} が消えた`);
}

function assertThemeState(dir, sel, where) {
	const index = readIn(dir, 'packages/theme/src/index.ts');
	const want = expectedUnion(sel);
	assert.ok(index.includes(want.type), `${where}: ThemePreset の union が違う`);
	assert.ok(index.includes(want.guard), `${where}: isThemePreset が違う`);
	const exists = (rel) => fs.existsSync(path.join(dir, rel));
	assert.equal(exists('packages/theme/src/css/banto-control-room.css'), !sel.controlRoom, where);
	assert.equal(exists('packages/theme/tests/control-room.test.ts'), !sel.controlRoom, where);
	assert.equal(
		readIn(dir, 'packages/theme/src/css/banto.css').includes("@import './banto-control-room.css';"),
		!sel.controlRoom,
		where
	);
	const section = readIn(dir, SETTINGS_APPEARANCE);
	assert.equal(section.includes("value: 'control-room'"), !sel.controlRoom, where);
	assert.equal(section.includes("value: 'glass'"), !sel.glass, where);
	assert.equal(section.includes("preset.value === 'control-room'"), !sel.controlRoom, where);
	const commands = readIn(dir, 'apps/admin-template/src/lib/commands.ts');
	assert.equal(commands.includes('theme.preset.controlRoom'), !sel.controlRoom, where);
	assert.equal(commands.includes('theme.preset.glass'), !sel.glass, where);
	// 配列の終わりに余計なカンマが残らない
	assert.ok(!/\},\n\t\];/.test(commands), `${where}: commands.ts の末尾に余るカンマ`);
	assert.ok(!/\},\n\t\];/.test(section), `${where}: AppearanceSection の末尾に余るカンマ`);
	const lab = readIn(dir, 'apps/admin-template/src/routes/(app)/theme-lab/+page.svelte');
	assert.equal(lab.includes('presetOptions'), !sel.controlRoom, where);
	const labTest = readIn(dir, 'apps/admin-template/src/lib/themeLab.test.ts');
	assert.equal(labTest.includes('banto-control-room.css'), !sel.controlRoom, where);
	assertFirstPaint(dir, sel, where);
	// glass を外した木に、banto-glass.css を前提にした試験が残らない
	const labSpec = readIn(dir, 'e2e/demo/theme-lab.spec.ts');
	assert.equal(labSpec.includes('glass shell:'), !sel.glass, where);
	// glass→Standard の 3 本（グリッドの役割・ブラー・モーダル）は glass と運命を共にする
	for (const name of [
		'glass shell: the grid in the Standard preview',
		'glass shell: the Standard preview has no blur',
		'glass shell: the modal of the Standard preview has no blur'
	])
		assert.equal(labSpec.includes(name), !sel.glass, `${where}: ${name}`);
	// control-room + glass の共用区画（と、その中の試験）は、どちらかを外すと消える
	assert.equal(
		labSpec.includes('control-room + glass'),
		!sel.glass && !sel.controlRoom,
		`${where}: 共用区画`
	);
	assert.equal(
		labSpec.includes('Control Room in the preview has no blur either'),
		!sel.glass && !sel.controlRoom,
		`${where}: 共用試験`
	);
	assert.equal(labSpec.includes('control-room: the preview is dark'), !sel.controlRoom, where);
	// 背景レイヤーの見本の spec（dock を残す組み合わせ）: 外したプリセットの試験と PRESETS の名前は消え、
	// ほかの試験（standard の loop・背景の基本）は残る。
	// dock ごと外した minimal / display では spec 自体が無い。
	const bgSpec = readIn(dir, 'e2e/demo/workspace-background.spec.ts');
	if (bgSpec) assertBackgroundSpec(bgSpec, sel, where);
	assert.equal(
		exists('packages/theme/tests/glass-boundary.test.ts'),
		!sel.glass,
		`${where}: glass-boundary.test.ts`
	);
	// control-room を残して glass だけ外したとき、control-room.test.ts は消えた banto-glass.css を読まない
	if (!sel.controlRoom)
		assert.equal(
			readIn(dir, 'packages/theme/tests/control-room.test.ts').includes('banto-glass.css'),
			!sel.glass,
			`${where}: control-room.test.ts が glass の CSS を読む`
		);
	// visual: control-room の 5 本の区画と基準画像 5 枚は control-room と運命を共にする
	const visual = readIn(dir, 'e2e/visual/visual.spec.ts');
	assert.equal(visual.includes('control-room'), !sel.controlRoom, `${where}: visual の区画`);
	assert.equal(
		visual.includes('type Page'),
		!sel.controlRoom,
		`${where}: visual の Page 型の import`
	);
	const snaps = path.join(dir, 'e2e/visual/visual.spec.ts-snapshots');
	const roomShots = (fs.existsSync(snaps) ? fs.readdirSync(snaps) : []).filter((f) =>
		f.includes('control-room')
	);
	assert.equal(roomShots.length, sel.controlRoom ? 0 : 5, `${where}: control-room の基準画像`);
	const contrast = readIn(dir, 'packages/theme/tests/contrast.test.ts');
	assert.equal(contrast.includes('banto-glass.css'), !sel.glass, where);
}

test('control-room と glass は、片方だけ・両方のどれでも置換が一致し、再実行しても変わらない', () => {
	const combos = [
		{ glass: false, controlRoom: true },
		{ glass: true, controlRoom: false },
		{ glass: true, controlRoom: true }
	];
	for (const sel of combos) {
		const dir = copyRepo();
		try {
			const where = `glass=${sel.glass} controlRoom=${sel.controlRoom}`;
			const first = runIn(dir, ['--interactive'], customAnswers(sel));
			assert.equal(first.status, 0, `${where} 1 回目が失敗:\n${first.stdout}\n${first.stderr}`);
			assertThemeState(dir, sel, where);
			const second = runIn(dir, ['--interactive'], customAnswers(sel));
			assert.equal(second.status, 0, `${where} 2 回目が失敗:\n${second.stdout}\n${second.stderr}`);
			assert.doesNotMatch(second.stdout, /^ {2}✔/m, `${where} 2 回目に変更が出た`);
			assertThemeState(dir, sel, `${where} (2 回目)`);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

test('glass と control-room を別々の実行で外しても（どちらが先でも）両方を一緒に外した結果と同じになる', () => {
	const glassOnly = { glass: true, controlRoom: false };
	const roomOnly = { glass: false, controlRoom: true };
	for (const order of [
		[glassOnly, roomOnly],
		[roomOnly, glassOnly]
	]) {
		const dir = copyRepo();
		try {
			for (const sel of order) {
				const res = runIn(dir, ['--interactive'], customAnswers(sel));
				assert.equal(res.status, 0, `別々の実行が失敗:\n${res.stdout}\n${res.stderr}`);
			}
			assertThemeState(dir, { glass: true, controlRoom: true }, '別々の実行');
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

test('control-room を外す minimal / display では、CSS・union の語・選択肢が残らない', () => {
	for (const preset of ['minimal', 'display']) {
		const dir = copyRepo();
		try {
			const res = runIn(dir, ['--preset', preset, '--strict']);
			assert.equal(res.status, 0, `${preset} が失敗:\n${res.stdout}\n${res.stderr}`);
			assertThemeState(dir, { glass: true, controlRoom: true }, preset);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

// --- 生成先の整形（prettier --check が通ること） ------------------------------
//
// template-acceptance は format を見ないので、scaffold が文字列で外した縫い目の空行・末尾カンマ・
// 折り返しのずれは気づかれなかった。scaffold が書き換えたファイルは、リポジトリの prettier 設定で
// 整形済みでなければならない（`pnpm format:check` が派生先で通る）。

/** scaffold が書き換えたファイル（コピー元と中身が違うもの）のうち、prettier の整形とずれるものを返す。 */
async function prettierViolations(dir) {
	const bad = [];
	const walk = (d) =>
		fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => {
			const p = path.join(d, e.name);
			return e.isDirectory() ? walk(p) : [p];
		});
	for (const file of walk(dir)) {
		const rel = path.relative(dir, file);
		const orig = path.join(repoRoot, rel);
		if (!fs.existsSync(orig)) continue; // scaffold が足したファイルは雛形側で整形を担保する
		const text = fs.readFileSync(file, 'utf8');
		const origText = fs.readFileSync(orig, 'utf8');
		if (text === origText) continue;
		// tidyForPrettier は縫い目だけを直す前提。整形済みの元に当てて変わるなら、縫い目でない所
		// （template literal の中の Rust の末尾カンマ・全角を含む行の幅など）まで書き換えている。
		if (tidyForPrettier(rel, origText) !== origText)
			bad.push(`${rel}（tidy が整形済みの元を変える）`);
		// 設定とパーサーは元の位置から引く（コピー先には node_modules が無くプラグインを解決できない）。
		const info = await prettier.getFileInfo(orig);
		if (info.ignored || !info.inferredParser) continue;
		const config = await prettier.resolveConfig(orig);
		if (!(await prettier.check(text, { ...config, filepath: orig }))) bad.push(rel);
	}
	return bad;
}

test('scaffold が書き換えたファイルは prettier の整形を満たす（minimal / standard / display）', async () => {
	for (const preset of ['minimal', 'standard', 'display']) {
		const dir = copyRepo();
		try {
			const res = runIn(dir, ['--preset', preset, '--strict']);
			assert.equal(res.status, 0, `${preset} が失敗:\n${res.stdout}\n${res.stderr}`);
			assert.deepEqual(await prettierViolations(dir), [], `${preset} の生成先が整形とずれている`);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

test('glass だけ・control-room だけを外した生成先も prettier の整形を満たす', async () => {
	for (const sel of [
		{ glass: true, controlRoom: false },
		{ glass: false, controlRoom: true }
	]) {
		const dir = copyRepo();
		try {
			const res = runIn(dir, ['--interactive'], customAnswers(sel));
			assert.equal(res.status, 0, `失敗:\n${res.stdout}\n${res.stderr}`);
			assert.deepEqual(
				await prettierViolations(dir),
				[],
				`${JSON.stringify(sel)} の生成先が整形とずれている`
			);
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

// PDF の表示（#1189 PR2）: custom で pdfViewer だけを外す。`/ui-demo` の 3 領域と `vite.config.ts` の
// 2 領域が消え、隣の touch-keys のカードは残り、生成先は整形を満たす（縫い目の空行が残らない）。
test('pdfViewer だけを外すと、/ui-demo と vite.config から PDF の配線だけが消える', async () => {
	const dir = copyRepo();
	try {
		const answers = ['5', ...Array(10).fill('Y'), 'n', 'Y', 'Y', 'y'].join('\n') + '\n';
		const res = runIn(dir, ['--interactive'], answers);
		assert.equal(res.status, 0, `pdfViewer だけの削除が失敗:\n${res.stdout}\n${res.stderr}`);
		assert.match(res.stdout, /削除する資産: pdfViewer\n/);
		const app = path.join(dir, 'apps/admin-template');
		const read = (rel) => fs.readFileSync(path.join(app, rel), 'utf8');
		const page = read('src/routes/(app)/ui-demo/+page.svelte');
		for (const gone of ['PdfViewer', 'pdfViewer', 'openPdf', '[scaffold:pdf-viewer]', '$app/paths'])
			assert.ok(!page.includes(gone), `/ui-demo に ${gone} が残っている`);
		for (const kept of ['[scaffold:touch-keys] begin', '<TouchKeysHost', '<CommandPalette'])
			assert.ok(page.includes(kept), `/ui-demo から ${kept} が消えた`);
		const vite = read('vite.config.ts');
		for (const gone of ['pdfjsAssets', 'pdf-viewer'])
			assert.ok(!vite.includes(gone), `vite.config.ts に ${gone} が残っている`);
		assert.ok(vite.includes('tailwindcss(),'), 'vite.config.ts の plugins が壊れた');
		assert.ok(!read('package.json').includes('pdf-viewer'), '依存が残っている');
		for (const locale of ['ja', 'en']) {
			const keys = Object.keys(JSON.parse(read(`messages/${locale}.json`)));
			assert.deepEqual(
				keys.filter((key) => /^(uiDemo\.)?pdfViewer\./.test(key)),
				[],
				`messages/${locale}.json に文言が残っている`
			);
			assert.ok(keys.includes('uiDemo.touchKeys.desc'), `messages/${locale}.json が壊れた`);
		}
		for (const rel of [
			'apps/admin-template/src/lib/banto/pdfViewerMessages.ts',
			'apps/admin-template/static/ui-demo',
			'scripts/make-ui-demo-pdfs.mjs',
			'e2e/tests/pdf-viewer.spec.ts'
		])
			assert.ok(!fs.existsSync(path.join(dir, rel)), `${rel} が残っている`);
		assert.ok(
			fs.existsSync(path.join(dir, 'packages/pdf-viewer-svelte/package.json')),
			'パッケージ本体が消えた'
		);
		assert.deepEqual(await prettierViolations(dir), [], '生成先が整形とずれている');
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// 見本の PDF は 2 つのファイルだけを消す（#1192 のレビュー）。`static/ui-demo/` は派生アプリが
// ほかの見本や画像を置ける場所なので、関係の無いファイルとそのフォルダは残す。
test('pdfViewer を外しても、static/ui-demo に置いたほかのファイルは残る', () => {
	const dir = copyRepo();
	try {
		const demo = path.join(dir, 'apps/admin-template/static/ui-demo');
		fs.writeFileSync(path.join(demo, 'logo.png'), 'not ours');
		fs.writeFileSync(path.join(demo, 'pdf/manual.pdf'), 'not ours');
		fs.mkdirSync(path.join(demo, 'images'));
		fs.writeFileSync(path.join(demo, 'images/photo.jpg'), 'not ours');
		const answers = ['5', ...Array(10).fill('Y'), 'n', 'Y', 'Y', 'y'].join('\n') + '\n';
		const res = runIn(dir, ['--interactive'], answers);
		assert.equal(res.status, 0, `pdfViewer だけの削除が失敗:\n${res.stdout}\n${res.stderr}`);
		for (const gone of ['pdf/sample.pdf', 'pdf/cjk-no-embed.pdf'])
			assert.ok(!fs.existsSync(path.join(demo, gone)), `${gone} が残っている`);
		for (const kept of ['logo.png', 'pdf/manual.pdf', 'images/photo.jpg'])
			assert.equal(
				fs.readFileSync(path.join(demo, kept), 'utf8'),
				'not ours',
				`${kept} が消えた（または書き換わった）`
			);
		assert.match(res.stdout, /static\/ui-demo\/pdf: .*ほかのファイルがあるので残す: manual\.pdf/);

		// もう一度走らせても（PDF は消えた後）、残したファイルに触らない。
		const again = runIn(dir, ['--interactive'], answers);
		assert.equal(again.status, 0, `2 回目が失敗:\n${again.stdout}\n${again.stderr}`);
		assert.ok(fs.existsSync(path.join(demo, 'pdf/manual.pdf')), '2 回目で manual.pdf が消えた');
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// 添付の PDF の「開く」（#1355）は、添付と PDF の表示の両方が要る。片方だけ外しても壊れず、
// 何度走らせても落ちない。
const ATTACHMENT_PDF_FILES = [
	'apps/admin-template/src/lib/components/AttachmentPdfDialog.svelte',
	'apps/admin-template/src/lib/banto/attachmentPdf.ts',
	'apps/admin-template/src/lib/banto/attachmentPdf.test.ts'
];

/** `--interactive` の custom で、`removed` の番目（0 始まり）の資産だけを外す回答。 */
function onlyRemove(removed) {
	const keep = Array.from({ length: 13 }, (_, i) => (i === removed ? 'n' : 'Y'));
	return ['5', ...keep, 'y'].join('\n') + '\n';
}

for (const [asset, index, other] of [
	['pdfViewer', 10, 'attachments'],
	['attachments', 5, 'pdfViewer']
]) {
	test(`${asset} だけを外すと、添付の PDF を開く部品が消え、${other} は残る（#1355）`, async () => {
		const dir = copyRepo();
		try {
			const res = runIn(dir, ['--interactive'], onlyRemove(index));
			assert.equal(res.status, 0, `${asset} だけの削除が失敗:\n${res.stdout}\n${res.stderr}`);
			assert.match(res.stdout, new RegExp(`削除する資産: ${asset}\n`));
			for (const rel of ATTACHMENT_PDF_FILES)
				assert.ok(!fs.existsSync(path.join(dir, rel)), `${rel} が残っている`);
			const app = path.join(dir, 'apps/admin-template/src/routes/(app)');
			const panel = path.join(app, 'items/ItemAttachments.svelte');
			const demo = fs.readFileSync(path.join(app, 'ui-demo/+page.svelte'), 'utf8');
			if (asset === 'pdfViewer') {
				const source = fs.readFileSync(panel, 'utf8');
				for (const gone of ['AttachmentPdfDialog', 'pdfItem', '[scaffold:pdf-viewer] begin'])
					assert.ok(!source.includes(gone), `ItemAttachments に ${gone} が残っている`);
				assert.ok(source.includes('<AttachmentsPanel'), '添付のパネルが消えた');
			} else {
				assert.ok(!fs.existsSync(panel), 'ItemAttachments.svelte が残っている');
				assert.ok(demo.includes('<PdfViewer'), '/ui-demo の PDF の見本が消えた');
			}
			assert.deepEqual(await prettierViolations(dir), [], '生成先が整形とずれている');

			// もう一度走らせても、もう一方を後から外しても落ちない。
			const again = runIn(dir, ['--interactive'], onlyRemove(index));
			assert.equal(again.status, 0, `2 回目が失敗:\n${again.stdout}\n${again.stderr}`);
			const later = runIn(dir, ['--interactive'], onlyRemove(asset === 'pdfViewer' ? 5 : 10));
			assert.equal(later.status, 0, `後からの ${other} の削除が失敗:\n${later.stdout}`);
			assert.ok(!fs.existsSync(panel), 'ItemAttachments.svelte が残っている');
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	});
}

// items の詳細の下のパネル（添付・コメント。#1365）は、詳細ページの `after` と一覧のドロワーの `detailAfter` の
// 1 つの snippet に並ぶ。片方だけ外すと、もう片方と snippet が残る。両方外すと、どちらの順でも snippet ごと消える。
const ITEM_PANELS = {
	attachments: {
		index: 5,
		component: 'ItemAttachments',
		dependency: '@banto/attachments',
		files: ['attachmentsAdmin.ts', 'attachmentsClient.ts', 'attachmentsMessages.ts']
	},
	comments: {
		index: 12,
		component: 'ItemComments',
		dependency: '@banto/comments',
		files: [
			'commentsAdmin.ts',
			'commentsAdmin.test.ts',
			'commentsMessages.ts',
			'commentsMessages.test.ts'
		]
	}
};
for (const [first, second] of [
	['attachments', 'comments'],
	['comments', 'attachments']
]) {
	test(`${first} だけを外すと items のパネルは ${second} だけになり、続けて外すと snippet ごと消える（#1365）`, async () => {
		const dir = copyRepo();
		try {
			const app = path.join(dir, 'apps/admin-template');
			const read = (rel) => fs.readFileSync(path.join(app, rel), 'utf8');
			const detail = 'src/routes/(app)/items/[id]/+page.svelte';
			const list = 'src/routes/(app)/items/+page.svelte';
			const gone = ITEM_PANELS[first];
			const kept = ITEM_PANELS[second];

			const res = runIn(dir, ['--interactive'], onlyRemove(gone.index));
			assert.equal(res.status, 0, `${first} だけの削除が失敗:\n${res.stdout}\n${res.stderr}`);
			assert.match(res.stdout, new RegExp(`削除する資産: ${first}\n`));
			const route = `src/routes/(app)/items/${gone.component}.svelte`;
			assert.ok(!fs.existsSync(path.join(app, route)), `${route} が残っている`);
			for (const file of gone.files)
				assert.ok(!fs.existsSync(path.join(app, 'src/lib/banto', file)), `${file} が残っている`);
			assert.ok(fs.existsSync(path.join(app, `src/routes/(app)/items/${kept.component}.svelte`)));
			for (const file of kept.files)
				assert.ok(fs.existsSync(path.join(app, 'src/lib/banto', file)), `${file} が消えた`);
			for (const [rel, snippet] of [
				[detail, '{#snippet after(panel)}'],
				[list, '{#snippet detailAfter(panel)}']
			]) {
				const source = read(rel);
				for (const left of [gone.component, `[scaffold:${first}]`])
					assert.ok(!source.includes(left), `${rel} に ${left} が残っている`);
				for (const needed of [snippet, `<${kept.component} `, `import ${kept.component} from`])
					assert.ok(source.includes(needed), `${rel} から ${needed} が消えた:\n${source}`);
			}
			const dependencies = JSON.parse(read('package.json')).dependencies;
			assert.ok(!(gone.dependency in dependencies), `${gone.dependency} の依存が残っている`);
			assert.ok(kept.dependency in dependencies, `${kept.dependency} の依存が消えた`);
			for (const locale of ['ja', 'en']) {
				const keys = Object.keys(JSON.parse(read(`messages/${locale}.json`)));
				assert.ok(
					!keys.some((key) => key.startsWith(`${first}.`)),
					`${locale}: ${first}.* が残っている`
				);
				assert.ok(
					keys.some((key) => key.startsWith(`${second}.`)),
					`${locale}: ${second}.* が消えた`
				);
			}
			// コアの口（`after` の `setUnsaved`）は、どちらを外しても残る。
			assert.ok(fs.existsSync(path.join(app, 'src/lib/resource/afterUnsaved.svelte.ts')));
			assert.deepEqual(await prettierViolations(dir), [], '生成先が整形とずれている');

			const later = runIn(dir, ['--interactive'], onlyRemove(kept.index));
			assert.equal(
				later.status,
				0,
				`後からの ${second} の削除が失敗:\n${later.stdout}\n${later.stderr}`
			);
			const detailSource = read(detail);
			assert.ok(
				detailSource.includes('\t<ResourceDetail resource={itemsResource} {id} />\n</div>'),
				`ResourceDetail が自己終了タグになっていない:\n${detailSource}`
			);
			for (const source of [detailSource, read(list)])
				for (const left of [
					'snippet after',
					'snippet detailAfter',
					'ItemAttachments',
					'ItemComments'
				])
					assert.ok(!source.includes(left), `両方外した後に ${left} が残っている:\n${source}`);
			assert.deepEqual(await prettierViolations(dir), [], '両方外した生成先が整形とずれている');
		} finally {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	});
}

test('tidyForPrettier: 縫い目の空行・末尾カンマ・1 行に収まる配列/ユニオンを整える', () => {
	// 整形済みの入力には触れない。
	assert.equal(tidyForPrettier('a.ts', 'a\n\nb\n'), 'a\n\nb\n');
	// 空行の二重化・ブロック末尾/先頭の空行・ファイル末尾の空行。
	assert.equal(tidyForPrettier('a.ts', 'f() {\n\n\ta;\n\n\n}\n\n'), 'f() {\n\ta;\n}\n');
	// 末尾カンマ（間に印のコメントが挟まっていても）。
	assert.equal(tidyForPrettier('a.mjs', '[\n\ta,\n\t// end\n]\n'), '[\n\ta\n\t// end\n]\n');
	// 収まる配列/ユニオンは 1 行へ。
	assert.equal(
		tidyForPrettier('a.ts', "export type A =\n\t'aaa' | 'b';\nconst x = [\n\t'a',\n\t'b'\n];\n"),
		"export type A = 'aaa' | 'b';\nconst x = ['a', 'b'];\n"
	);
	// 収まらないものは折ったまま。
	const long = `x = [\n${Array.from({ length: 12 }, (_, i) => `\t'item-number-${i}'`).join(',\n')}\n];\n`;
	assert.equal(tidyForPrettier('a.ts', long), long);
	// 全角は幅 2 で数える（文字数では 100 に収まっても、prettier は折ったままにする）。
	const wide = `const x = [\n${Array.from({ length: 8 }, () => "\t'在庫の棚卸準備'").join(',\n')}\n];\n`;
	assert.equal(tidyForPrettier('a.ts', wide), wide);
	// 空になったコンポーネントは 1 行へ。自己終了タグの子や入れ子は巻き込まない。
	assert.equal(tidyForPrettier('a.svelte', '<A x={1}>\n</A>\n'), '<A x={1}></A>\n');
	const nested = '<Menu>\n\t<MenuItem />\n</Menu>\n';
	assert.equal(tidyForPrettier('a.svelte', nested), nested);
	// Rust など prettier の対象外は触らない（rustfmt は末尾カンマを要る）。
	assert.equal(tidyForPrettier('a.rs', 'f(a,\n\n)\n\n'), 'f(a,\n\n)\n\n');
});

// --- 後処理は編集した所の近くだけに当てる ---------------------------------------

test('tidyEditedRegion: 縫い目から離れた template literal の配列風テキスト・末尾カンマは変えない', () => {
	const far = "const tpl = `\ncolumns: [\n\t'lot',\n\t'count'\n]\nfn(a,\n)\n`;\n";
	const filler = Array.from({ length: 30 }, (_, i) => `const v${i} = ${i};`).join('\n') + '\n';
	const seam = "const list = [\n\t'a',\n\t'b',\n\t'drop'\n];\n";
	const before = far + filler + seam + filler;
	const dir = tmpTree({ 'a.ts': before });
	try {
		const editor = createEditor({ repoRoot: dir, tidy: true });
		editor.beginStep('marker.ts');
		quiet(() => editor.editRemoval('a.ts', 'drop', (s) => dropBlock(s, "\t'drop'\n")));
		const out = fs.readFileSync(path.join(dir, 'a.ts'), 'utf8');
		// 縫い目（配列の末尾カンマ・1 行化）は整う。
		assert.ok(out.includes("const list = ['a', 'b'];\n"), out);
		// 縫い目から離れた所は元のまま。
		assert.ok(out.startsWith(far + filler), out.slice(0, 120));
		assert.ok(out.endsWith(filler));
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('tidyWindow: 変わった範囲を行の境目に揃えて前後に広げる・変化なしは null', () => {
	assert.equal(tidyWindow('a\nb\n', 'a\nb\n'), null);
	const lines = Array.from({ length: 40 }, (_, i) => `l${i}`);
	const before = lines.join('\n') + '\n';
	const after = lines.filter((_, i) => i !== 20).join('\n') + '\n';
	const w = tidyWindow(before, after, 3);
	assert.deepEqual(after.slice(w.start, w.end).split('\n').slice(0, -1), [
		...lines.slice(17, 20),
		...lines.slice(21, 25)
	]);
	// ファイル末尾に掛かる編集は、窓が末尾まで届く（末尾改行の整えはそのときだけ）。
	const tail = tidyWindow('a\nb\nc\n', 'a\nb\n', 3);
	assert.equal(tail.end, 'a\nb\n'.length);
	// 窓が末尾に掛からなければ、離れた所の余分な末尾改行は触れない。
	assert.equal(
		tidyEditedRegion('a.ts', 'x\n' + lines.join('\n') + '\n\n', 'y\n' + lines.join('\n') + '\n\n'),
		'y\n' + lines.join('\n') + '\n\n'
	);
});

test('tidyEditedRegion: 窓の中・縫い目のすぐ近くの複数行の template literal は一字一句変えない', () => {
	const tpl = "const tpl = `\nA\n\n\nB,\n}\nx = [\n\t'a',\n\t'b'\n]\nfn(a,\n)\n`;\n";
	const before = 'const gone = 1;\nconst keep = 2;\n' + tpl + 'const z = 3;\n';
	const after = 'const keep = 2;\n' + tpl + 'const z = 3;\n';
	assert.equal(tidyEditedRegion('a.ts', before, after), after);
	// 縫い目そのもの（直前の配列）は整うが、template literal は触らない。
	const seamBefore = "const list = [\n\t'a',\n\t'drop'\n];\n" + tpl;
	const seamAfter = "const list = [\n\t'a',\n];\n" + tpl;
	assert.equal(tidyEditedRegion('a.ts', seamBefore, seamAfter), "const list = ['a'];\n" + tpl);
});

test('tidyForPrettier: ${} の入れ子・コメント・引用符の中のバッククォートを含む template literal も変えない', () => {
	const nested =
		"const a = `\nx ${fn({ k: '}' }, `in\n\n\ner ${1}`)}\n\n\n[\n\t'a',\n\t'b'\n]\n`;\n" +
		'// `not a literal\nconst b = \'`\' + "`";\n/* ` */\n';
	assert.equal(tidyForPrettier('a.ts', nested), nested);
	assert.equal(
		tidyForPrettier('a.svelte', '<p title={`a\n\n\nb`}>x</p>\n'),
		'<p title={`a\n\n\nb`}>x</p>\n'
	);
	// template literal の外は従来どおり整う。
	assert.equal(
		tidyForPrettier('a.ts', 'a\n\n\n\nconst t = `x\n\n\ny`;\n'),
		'a\n\nconst t = `x\n\n\ny`;\n'
	);
});

test('tidyForPrettier: 閉じのない template literal・NUL を含む入力はそのまま返す', () => {
	const open = 'a\n\n\n\nconst t = `x ${1\n\n\n';
	assert.equal(tidyForPrettier('a.ts', open), open);
	const open2 = 'a\n\n\n\nconst t = `x\n';
	assert.equal(tidyForPrettier('a.ts', open2), open2);
	const nul = 'a\n\n\n\nb\0\n';
	assert.equal(tidyForPrettier('a.ts', nul), nul);
	// `${ }` の中の正規表現（`}` を含む）で範囲を取り違えない: 正規表現を飛ばし、literal は守る。
	const lit = "`${/}/.test('}') ? `x\n\n\nz` : ''}`";
	assert.equal(
		tidyForPrettier('a.ts', `a\n\n\n\nconst f = () => ${lit};\n`),
		`a\n\nconst f = () => ${lit};\n`
	);
	// キーワードの後の正規表現（`typeof /}/`）も飛ばす。`)` の後など見分けられない `/` は諦める。
	const kw = 'a\n\n\n\nconst a = `${typeof /}/ && "`"}\n\n\nraw\n\'`;\n';
	assert.equal(tidyForPrettier('a.ts', kw), kw.replace('a\n\n\n\n', 'a\n\n'));
	const paren = 'a\n\n\n\nconst a = `${(x) / 2}\n\n\nraw`;\n';
	assert.equal(tidyForPrettier('a.ts', paren), paren);
	// 行の中で閉じない正規表現（と見なした `/`）は読み取れないので、そのまま返す。
	const unclosed = 'a\n\n\n\nconst f = `${(/x\n}`;\n';
	assert.equal(tidyForPrettier('a.ts', unclosed), unclosed);
});

test('tidyEditedRegion: `${ }` の中の割り算・正規表現があっても、窓がまたぐ literal を変えない', () => {
	const pad = Array.from({ length: 20 }, (_, i) => `line${i}`).join('\n');
	for (const expr of ['6 / 2', "s.replace(/[{}]/g, '')"]) {
		const before = `const a = \`${pad}\nX\n\n\nY \${${expr}}\`;\nconst drop = 1;\nconst b = \`${pad}\nP\n\n\nQ\`;\n`;
		const after = before.replace('const drop = 1;\n', '');
		assert.equal(tidyEditedRegion('a.ts', before, after), after, expr);
	}
	// 全文を読み取れない（閉じない正規表現）なら、窓の中だけでも整えない。
	const bad = `const a = \`${pad}\nX\n\n\nY \${(/x\n}\`;\nconst drop = 1;\nconst b = \`${pad}\nP\n\n\nQ\`;\n`;
	const badAfter = bad.replace('const drop = 1;\n', '');
	assert.equal(tidyEditedRegion('a.ts', bad, badAfter), badAfter);
});

test('src-tauri の lib.rs・tests.rs で、items 専用の `ListResult` と `exports_dir` が items 区画の外に出ていない（#1137）', () => {
	// display は items を外す。items 区画の外に items 専用の名前が残ると、外した後に
	// clippy の未使用の警告になる。実際に scaffold を当てると重いので、静的に確かめる。
	// minimal は items を外さない（素のテンプレートで使われていることは cargo が見ている）。
	const dir = 'apps/admin-template/src-tauri/src';
	const outside = (file) => {
		const src = fs.readFileSync(path.join(repoRoot, dir, file), 'utf8');
		// `// [scaffold:items] begin` … `end`（インデント付きも含む）を全部除く
		return src.replace(
			/^[ \t]*\/\/ \[scaffold:items\] begin\r?\n[\s\S]*?^[ \t]*\/\/ \[scaffold:items\] end\r?\n/gm,
			''
		);
	};
	const lib = outside('lib.rs');
	const tests = outside('tests.rs');
	for (const [name, body] of [
		['lib.rs', lib],
		['tests.rs', tests]
	]) {
		assert.doesNotMatch(
			body,
			/exports_dir/,
			`${name}: exports_dir が items 区画の外に残っている。display（items を外す）の後に clippy の未使用の警告になる（#1137）`
		);
	}
	// これは早期警報にすぎない: lib.rs で区画の外に `ListResult` が出るのは import の 1 行だけで、
	// scaffold.mjs の swapText の置換元の文字列がずれたら早く知らせる。置換が実際に効くことは、
	// 「minimal と display は 2 回適用しても成功する」が生成物で見ている。
	// 完全な経路で書いた行（`banto_core::ListResult<…>`。明細行の作例や、生成器が足すリソースの
	// `<name>_list`）は import に頼らないので、items を外しても未使用にも未解決にもならない。
	const lines = lib
		.split('\n')
		.filter((l) => /\bListResult\b/.test(l) && !/\bbanto_core::ListResult\b/.test(l));
	const script = fs.readFileSync(scaffold, 'utf8');
	for (const line of lines) {
		assert.ok(
			script.includes(line.trim()),
			`lib.rs の items 区画の外に ListResult を使う行が残っている: ${line.trim()}。` +
				`scaffold.mjs の swapText が外さないと、display の後に clippy の未使用の警告になる（#1137）`
		);
	}
	assert.ok(lines.length >= 1, 'lib.rs の banto_core の import の行が見つからない（検査のずれ）');
});

// レコードのコメント（#1365）: custom で comments だけを外す。migration（両方の組・両方言）・判定の配線・
// REST・Tauri のコマンド・検査の表・PostgreSQL の確認・クレートが消え、`[scaffold:comments]` の印も
// 残らない。添付（別のオプション）と `items` はそのまま。
test('comments だけを外すと、コメントの配線だけが消え、添付と items は残る（#1365）', () => {
	const dir = copyRepo();
	try {
		const res = runIn(dir, ['--interactive'], onlyRemove(12));
		assert.equal(res.status, 0, `comments だけの削除が失敗:\n${res.stdout}\n${res.stderr}`);
		assert.match(res.stdout, /削除する資産: comments\n/);
		const app = 'apps/admin-template';
		for (const gone of [
			`${app}/core/migrations-sqlite/0027_record_comments.sql`,
			`${app}/core/migrations-postgres/0027_record_comments.sql`,
			`${app}/core/migrations-joiner-sqlite/0012_record_comments.sql`,
			`${app}/core/migrations-joiner-postgres/0012_record_comments.sql`,
			`${app}/core/src/comment_wiring.rs`,
			`${app}/core/src/comment_wiring`,
			`${app}/core/src/rest/comments.rs`,
			`${app}/core/src/rest/tests/comments.rs`,
			`${app}/src-tauri/src/tests/comments.rs`,
			'crates/banto-comments'
		])
			assert.ok(!fs.existsSync(path.join(dir, gone)), `${gone} が残っている`);
		for (const rel of [
			'Cargo.toml',
			`${app}/core/Cargo.toml`,
			`${app}/core/src/lib.rs`,
			`${app}/core/src/rest/mod.rs`,
			`${app}/core/src/rest/tests.rs`,
			`${app}/core/src/bin/banto-serve.rs`,
			`${app}/core/src/joiner_set_tests.rs`,
			`${app}/core/tests/pg_smoke.rs`,
			`${app}/src-tauri/src/lib.rs`
		])
			assert.doesNotMatch(
				fs.readFileSync(path.join(dir, rel), 'utf8'),
				/banto[-_]comments|comment_wiring|comments_(?:list|create|update|delete|api_router)|record_comments|\/api\/comments|scaffold:comments/,
				`${rel} にコメントの残り物がある`
			);
		// 表の一覧は、説明の文に名前が残るだけ（登録が消える）。
		assert.doesNotMatch(
			fs.readFileSync(path.join(dir, 'scripts/lib/migration-sets.mjs'), 'utf8'),
			/OPTIONAL_FOUNDATION_TABLES\.set\('comments'|scaffold:comments/,
			'migration-sets.mjs にコメントの表の登録が残っている'
		);
		// src-tauri の試験には、コマンドの名前の一覧（`COMMENTS_COMMANDS_CALLED`。登録されていなくてよい）だけが残る。
		assert.doesNotMatch(
			fs.readFileSync(path.join(dir, `${app}/src-tauri/src/tests.rs`), 'utf8'),
			/mod comments;|CommentsService|scaffold:comments/,
			'src-tauri/src/tests.rs にコメントの残り物がある'
		);
		// 検査の表からも消える（rule `comment-guard` は、配線のファイルが無ければ自分で飛ぶ）。
		assert.doesNotMatch(
			fs.readFileSync(path.join(dir, 'scripts/verify-architecture.mjs'), 'utf8'),
			/comments_(?:list|create|update|delete)'|'[A-Z]+ \/api\/comments|scaffold:comments|banto-comments\/src/,
			'verify-architecture にコメントの分類が残っている'
		);
		// 添付と items はそのまま。
		assert.ok(fs.existsSync(path.join(dir, `${app}/core/src/attachment_wiring.rs`)));
		assert.ok(fs.existsSync(path.join(dir, `${app}/core/src/items.rs`)));
		assert.ok(fs.existsSync(path.join(dir, 'crates/banto-attachments')));
		// 2 回目は何も変えない。
		const again = runIn(dir, ['--interactive'], onlyRemove(12));
		assert.equal(again.status, 0, `2 回目が失敗:\n${again.stdout}\n${again.stderr}`);
		assert.doesNotMatch(again.stdout, /^ {2}✔/m, '2 回目に変更が出た');
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// 明細行の作例（#1360）: custom で lineItems だけを外す。`quotes` の migration・サービス層・REST・
// Tauri のコマンド・検査の表・PostgreSQL の確認・画面（定義・部品・ルート・デモの包み・文言）が消え、`[scaffold:line-items]` の印も残らない。
// `items`（別の作例）と、生成器の差し込み先（`[banto:add-resource:*]`）は残る。
test('lineItems だけを外すと、quotes の配線だけが消え、items と生成器のアンカーは残る（#1360）', () => {
	const dir = copyRepo();
	try {
		const res = runIn(dir, ['--interactive'], onlyRemove(11));
		assert.equal(res.status, 0, `lineItems だけの削除が失敗:\n${res.stdout}\n${res.stderr}`);
		assert.match(res.stdout, /削除する資産: lineItems\n/);
		const app = 'apps/admin-template';
		for (const gone of [
			`${app}/core/migrations-sqlite/0025_quotes.sql`,
			`${app}/core/migrations-postgres/0025_quotes.sql`,
			`${app}/core/src/quotes.rs`,
			`${app}/core/src/quotes`,
			`${app}/core/src/rest/quotes.rs`,
			`${app}/core/src/rest/quotes`,
			`${app}/src/lib/banto/resources/quotes.ts`,
			`${app}/src/lib/banto/resources/quotes.test.ts`,
			`${app}/src/lib/banto/quotes`,
			`${app}/src/routes/(app)/quotes`,
			'e2e/tests/quotes.spec.ts',
			'e2e/demo/quotes.spec.ts'
		])
			assert.ok(!fs.existsSync(path.join(dir, gone)), `${gone} が残っている`);
		for (const rel of [
			`${app}/core/src/lib.rs`,
			`${app}/core/src/resources.rs`,
			`${app}/core/src/rest/mod.rs`,
			`${app}/core/tests/pg_smoke.rs`,
			`${app}/src-tauri/src/lib.rs`,
			`${app}/src-tauri/src/tests.rs`,
			'scripts/verify-architecture.mjs'
		]) {
			const body = fs.readFileSync(path.join(dir, rel), 'utf8');
			assert.doesNotMatch(body, /quote|line-items/i, `${rel} に作例の残り物がある`);
			assert.match(body, /\[banto:add-resource:|pg_smoke/, `${rel} の生成器のアンカーが消えた`);
		}
		// 画面の側: 登録・デモの包み・文言。
		for (const rel of [
			`${app}/src/lib/banto/resources/index.ts`,
			`${app}/src/lib/banto/setup.ts`,
			`${app}/messages/ja.json`,
			`${app}/messages/en.json`
		])
			assert.doesNotMatch(
				fs.readFileSync(path.join(dir, rel), 'utf8'),
				/quotes|line-items|nav\.quotes/i,
				`${rel} に作例の残り物がある`
			);
		// e2e: 主要ナビの一覧と axe の走査。
		for (const rel of ['e2e/visual/menubar.spec.ts', 'e2e/visual/a11y.spec.ts'])
			assert.doesNotMatch(
				fs.readFileSync(path.join(dir, rel), 'utf8'),
				/quotes|見積/,
				`${rel} に作例の残り物がある`
			);
		// 別の作例（items）はそのまま。
		assert.ok(fs.existsSync(path.join(dir, `${app}/core/src/items.rs`)));
		// 2 回目は何も変えない。
		const again = runIn(dir, ['--interactive'], onlyRemove(11));
		assert.equal(again.status, 0, `2 回目が失敗:\n${again.stdout}\n${again.stderr}`);
		assert.doesNotMatch(again.stdout, /^ {2}✔/m, '2 回目に変更が出た');
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});
