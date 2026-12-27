/**
 * `scripts/rename.mjs` の統合テスト（AD-5 / maintainability-review-2026-07.md §7 追補）。
 * 第三者オンボーディングの第一歩＝「コピー → リネーム」が壊れていないことを
 * 機械で保証する。依存を足さない（Node 標準の `node:test` のみ、conventions §3）。
 *
 * 方式: リポジトリを一時ディレクトリへコピー（重いディレクトリは除外）し、
 * コピー先の `rename.mjs` を実サンプル引数で実行して、ドキュメント（README §1）が
 * 約束する書き換えが実際に起きること・JSON が壊れないこと・旧識別子が残らないことを
 * 検証する。実リポジトリは一切書き換えない。
 *
 * 実行: `node --test scripts/rename.test.mjs`
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { createEditor } from './lib/template-edit.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

// コピーから除外する重い/不要なディレクトリ（ビルド生成物・VCS・スナップショット）。
const SKIP = ['node_modules', '.git', 'target', '.svelte-kit', 'build', 'dist'];
const skip = (src) =>
	SKIP.some((s) => src === path.join(repoRoot, s) || src.includes(`${path.sep}${s}${path.sep}`)) ||
	src.includes('-snapshots');

function copyRepo() {
	const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'banto-rename-'));
	fs.cpSync(repoRoot, tmp, { recursive: true, filter: (src) => !skip(src) });
	return tmp;
}

const SAMPLE = {
	name: 'widget-admin',
	title: 'Widget Admin',
	identifier: 'com.example.widget'
};

test('rename.mjs はサンプル引数で成功し、約束どおりの書き換えを行う', () => {
	const dir = copyRepo();
	try {
		const res = spawnSync(
			process.execPath,
			[
				path.join(dir, 'scripts/rename.mjs'),
				'--name',
				SAMPLE.name,
				'--title',
				SAMPLE.title,
				'--identifier',
				SAMPLE.identifier
			],
			{ cwd: dir, encoding: 'utf8' }
		);
		assert.equal(res.status, 0, `rename.mjs が非0終了:\n${res.stdout}\n${res.stderr}`);

		const readJson = (rel) => JSON.parse(fs.readFileSync(path.join(dir, rel), 'utf8'));

		// ルート package.json の name（--name が -app で終わらないので workspace 名は素の name）。
		assert.equal(readJson('package.json').name, SAMPLE.name);

		// スクリプトのキー `banto` は残る（`pnpm banto add resource` の入口、#1124）。
		assert.equal(readJson('package.json').scripts.banto, 'node scripts/banto.mjs');

		// アプリ package.json の name は `<name>-app`。
		assert.equal(
			readJson('apps/admin-template/package.json').name,
			`${SAMPLE.name}-app`,
			'アプリ package.json の name が <name>-app になっていない'
		);

		// tauri.conf.json の identifier / productName。
		const tauri = readJson('apps/admin-template/src-tauri/tauri.conf.json');
		assert.equal(tauri.identifier, SAMPLE.identifier);
		assert.equal(tauri.productName, SAMPLE.title);
		assert.notEqual(tauri.identifier, 'dev.banto.admin', '旧 identifier が残っている');

		// keyring SERVICE_NAME が identifier に追随（issue #147: 派生アプリ間の
		// 資格情報 namespace 分離）。旧テンプレート既定が残っていないこと。
		const keyring = fs.readFileSync(
			path.join(dir, 'apps/admin-template/src-tauri/src/keyring_store.rs'),
			'utf8'
		);
		assert.match(keyring, new RegExp(`const SERVICE_NAME: &str = "${SAMPLE.identifier}";`));
		assert.doesNotMatch(
			keyring,
			/const SERVICE_NAME: &str = "dev\.banto\.admin-template";/,
			'keyring SERVICE_NAME にテンプレート既定が残っている'
		);

		// ファイアウォールの helper の identifier（ビルド時の定数、ADR-0021 決定 5）が
		// tauri.conf.json の identifier に追随（食い違うと helper が起動されない）。
		const fwElev = fs.readFileSync(path.join(dir, 'apps/admin-template/elev/src/lib.rs'), 'utf8');
		assert.match(fwElev, new RegExp(`pub const IDENTIFIER: &str = "${SAMPLE.identifier}";`));
		assert.doesNotMatch(fwElev, /"dev\.banto\.admin"/, 'helper に旧 identifier が残っている');

		// app.html の <title> が新タイトルに。
		const appHtml = fs.readFileSync(path.join(dir, 'apps/admin-template/src/app.html'), 'utf8');
		assert.match(appHtml, new RegExp(`<title>${SAMPLE.title}</title>`));
		const loginBrand = fs.readFileSync(
			path.join(dir, 'apps/admin-template/src/lib/banto/loginBrand.ts'),
			'utf8'
		);
		assert.match(loginBrand, new RegExp(`name: '${SAMPLE.title}'`));

		// PWA のインストール名（manifest name/short_name + apple-title）も追随。
		const manifest = JSON.parse(
			fs.readFileSync(path.join(dir, 'apps/admin-template/static/manifest.webmanifest'), 'utf8')
		);
		assert.equal(manifest.name, SAMPLE.title);
		assert.equal(manifest.short_name, SAMPLE.title);
		assert.match(appHtml, new RegExp(`apple-mobile-web-app-title" content="${SAMPLE.title}"`));

		// 旧ブランド識別子が主要マニフェストに残っていないこと（回帰の早期検出）。
		assert.doesNotMatch(
			JSON.stringify(tauri),
			/dev\.banto\.admin|"Banto"/,
			'tauri.conf.json に旧ブランドが残っている'
		);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// Header / Sidebar のブランド名を期待する e2e も新しい名前に追随し、旧名が残らない（#1126）。
// header / aside 以外の getByText（ボタン名など）は書き換えない。
function assertHeaderBrandSpecs(dir, title) {
	for (const rel of ['menubar', 'launcher', 'sidebar']) {
		const src = fs.readFileSync(path.join(dir, `e2e/visual/${rel}.spec.ts`), 'utf8');
		assert.ok(
			src.includes(`.getByText('${title}', { exact: true })`),
			`${rel}.spec.ts のブランド名の期待が ${title} になっていない`
		);
		assert.doesNotMatch(src, /getByText\('Banto', \{ exact: true \}\)/);
	}
	const launcher = fs.readFileSync(path.join(dir, 'e2e/visual/launcher.spec.ts'), 'utf8');
	assert.ok(
		launcher.includes("getByText('ドック', { exact: true })"),
		'無関係な getByText を壊した'
	);
}

test('rename.mjs は日本語の --title でも raw-jp-in-app を通し、2 回目のリネームも通る', () => {
	const dir = copyRepo();
	try {
		const run = (title) =>
			spawnSync(
				process.execPath,
				[
					path.join(dir, 'scripts/rename.mjs'),
					'--name',
					SAMPLE.name,
					'--title',
					title,
					'--identifier',
					SAMPLE.identifier
				],
				{ cwd: dir, encoding: 'utf8' }
			);
		const verify = () =>
			spawnSync(process.execPath, ['scripts/verify-architecture.mjs'], {
				cwd: dir,
				encoding: 'utf8'
			});
		const brandPath = path.join(dir, 'apps/admin-template/src/lib/banto/loginBrand.ts');

		for (const title of ['在庫管理', '出荷管理']) {
			const res = run(title);
			assert.equal(
				res.status,
				0,
				`rename.mjs が非0終了:
${res.stdout}
${res.stderr}`
			);
			assert.match(fs.readFileSync(brandPath, 'utf8'), new RegExp(`name: '${title}',`));
			assertHeaderBrandSpecs(dir, title);
			const arch = verify();
			assert.equal(
				arch.status,
				0,
				`verify-architecture が失敗:
${arch.stdout}
${arch.stderr}`
			);
			assert.match(arch.stdout, /✔ \[raw-jp-in-app\]/);
		}
		// Sidebar / Header は名前を直書きせず loginBrand.name を出す。
		for (const f of ['Sidebar', 'Header']) {
			const src = fs.readFileSync(
				path.join(dir, `apps/admin-template/src/lib/components/${f}.svelte`),
				'utf8'
			);
			assert.match(src, /class="brand-name">\{loginBrand\.name\}</);
		}
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs は引用符を含む旧ブランド名を再リネームできる', () => {
	const dir = copyRepo();
	try {
		for (const title of ["O'Brien Admin", 'Widget Next']) {
			const res = spawnSync(
				process.execPath,
				[
					path.join(dir, 'scripts/rename.mjs'),
					'--name',
					SAMPLE.name,
					'--title',
					title,
					'--identifier',
					SAMPLE.identifier
				],
				{ cwd: dir, encoding: 'utf8' }
			);
			assert.equal(res.status, 0, `rename.mjs が非0終了:\n${res.stdout}\n${res.stderr}`);
		}
		const loginBrand = fs.readFileSync(
			path.join(dir, 'apps/admin-template/src/lib/banto/loginBrand.ts'),
			'utf8'
		);
		assert.match(loginBrand, /name: 'Widget Next',/);
		assert.doesNotMatch(loginBrand, /O\\'Brien Admin/);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs は manifest・app.html の名前の特殊文字を正しく扱い、再リネームも通る', () => {
	const dir = copyRepo();
	try {
		const manifestPath = path.join(dir, 'apps/admin-template/static/manifest.webmanifest');
		const htmlPath = path.join(dir, 'apps/admin-template/src/app.html');
		const run = (title) =>
			spawnSync(
				process.execPath,
				[
					path.join(dir, 'scripts/rename.mjs'),
					'--name',
					SAMPLE.name,
					'--title',
					title,
					'--identifier',
					SAMPLE.identifier
				],
				{ cwd: dir, encoding: 'utf8' }
			);
		const readManifest = () => JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
		// 既存の manifest 名に " を含む状態から始める。
		const quoted = 'Field "Lab"';
		const seeded = fs
			.readFileSync(manifestPath, 'utf8')
			.replace(/("name": )"[^"]*"/, `$1${JSON.stringify(quoted)}`)
			.replace(/("short_name": )"[^"]*"/, `$1${JSON.stringify(quoted)}`);
		fs.writeFileSync(manifestPath, seeded);
		assert.equal(readManifest().name, quoted);

		for (const title of ['Plain Name', 'A "B" & <C> \\ D', 'Next Name']) {
			const res = run(title);
			assert.equal(res.status, 0, `rename.mjs が非0終了 (${title}):\n${res.stdout}\n${res.stderr}`);
			const manifest = readManifest();
			assert.equal(manifest.name, title);
			assert.equal(manifest.short_name, title);
			const html = fs.readFileSync(htmlPath, 'utf8');
			const text = title.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
			const attr = text.replaceAll('"', '&quot;');
			assert.ok(html.includes(`<title>${text}</title>`), `title が不正: ${title}`);
			assert.ok(
				html.includes(`name="apple-mobile-web-app-title" content="${attr}"`),
				`apple-title が不正: ${title}`
			);
		}
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs は手で変更したログインブランド名も置き換える', () => {
	const dir = copyRepo();
	try {
		const brandPath = path.join(dir, 'apps/admin-template/src/lib/banto/loginBrand.ts');
		fs.writeFileSync(
			brandPath,
			fs.readFileSync(brandPath, 'utf8').replace("name: 'Banto',", "name: 'Hand Edited',")
		);
		const res = spawnSync(
			process.execPath,
			[
				path.join(dir, 'scripts/rename.mjs'),
				'--name',
				SAMPLE.name,
				'--title',
				SAMPLE.title,
				'--identifier',
				SAMPLE.identifier
			],
			{ cwd: dir, encoding: 'utf8' }
		);
		assert.equal(res.status, 0, `rename.mjs が非0終了:\n${res.stdout}\n${res.stderr}`);
		assert.match(fs.readFileSync(brandPath, 'utf8'), /name: 'Widget Admin',/);
		assertHeaderBrandSpecs(dir, SAMPLE.title);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs --repo は Cargo.toml と全パッケージの repository を書き換える', () => {
	const dir = copyRepo();
	try {
		const repo = 'https://github.com/example/widget-admin';
		const res = spawnSync(
			process.execPath,
			[
				path.join(dir, 'scripts/rename.mjs'),
				'--name',
				SAMPLE.name,
				'--title',
				SAMPLE.title,
				'--identifier',
				SAMPLE.identifier,
				'--repo',
				repo
			],
			{ cwd: dir, encoding: 'utf8' }
		);
		assert.equal(res.status, 0, `--repo が非0終了:\n${res.stdout}\n${res.stderr}`);

		assert.match(
			fs.readFileSync(path.join(dir, 'Cargo.toml'), 'utf8'),
			/example\/widget-admin/,
			'Cargo.toml の repository が書き換わっていない'
		);
		const pkgDir = path.join(dir, 'packages');
		const pkgs = fs
			.readdirSync(pkgDir)
			.filter((d) => fs.existsSync(path.join(pkgDir, d, 'package.json')));
		for (const d of pkgs) {
			const pkg = JSON.parse(fs.readFileSync(path.join(pkgDir, d, 'package.json'), 'utf8'));
			assert.match(
				JSON.stringify(pkg.repository ?? ''),
				/example\/widget-admin/,
				`packages/${d} の repository.url が書き換わっていない`
			);
		}
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('jsonField はトップレベルのキーだけを書き換える（入れ子の同名キー・scripts.banto は不変）', () => {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'banto-jsonfield-'));
	try {
		const src =
			'{\n\t"config": { "name": "banto" },\n\t"name": "banto",\n\t"scripts": { "banto": "node scripts/banto.mjs" }\n}\n';
		fs.writeFileSync(path.join(dir, 'package.json'), src);
		const { jsonField } = createEditor({ repoRoot: dir });
		jsonField('package.json', 'name', 'inventory');
		const out = fs.readFileSync(path.join(dir, 'package.json'), 'utf8');
		assert.equal(out, src.replace('"name": "banto",', '"name": "inventory",'));
		const json = JSON.parse(out);
		assert.equal(json.name, 'inventory');
		assert.equal(json.config.name, 'banto');
		assert.equal(json.scripts.banto, 'node scripts/banto.mjs');
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// 対象の無い `pnpm --filter <名前>` は終了コード 0 で通るので、rename で名前が変わると、CI の
// step が何もせず緑になる。派生アプリで動くものに、実在しない名前が残らないことを見る。
test('rename.mjs の後、--filter の名前は workspace に実在する', () => {
	const dir = copyRepo();
	try {
		renameIn(dir);
		const names = new Set(
			['apps', 'packages'].flatMap((group) =>
				fs
					.readdirSync(path.join(dir, group))
					.map((d) => `${group}/${d}/package.json`)
					.filter((rel) => fs.existsSync(path.join(dir, rel)))
					.map((rel) => JSON.parse(readText(dir, rel)).name)
			)
		);
		// 本体専用（ジョブの `if` でコピー先では走らない）なので、旧アプリ名のままでよい。
		const bantoOnly = ['deploy-demo.yml', 'template-acceptance.yml'];
		for (const f of bantoOnly) {
			assert.match(
				readText(dir, `.github/workflows/${f}`),
				/github\.repository == 'tyaro\/banto'/,
				`${f} が本体専用でなくなった`
			);
		}
		const files = [
			'package.json',
			'e2e/playwright.config.ts',
			...fs
				.readdirSync(path.join(dir, '.github/workflows'))
				.filter((f) => !bantoOnly.includes(f))
				.map((f) => `.github/workflows/${f}`)
		];
		const unknown = files.flatMap((rel) =>
			[
				...readText(dir, rel)
					.replace(/^\s*#.*$/gm, '')
					.matchAll(/(?:--filter[= ]|\bpnpm -F )['"]?([\w@./*-]+)/g)
			]
				.filter((m) => !names.has(m[1]))
				.map((m) => `${rel}: ${m[1]}`)
		);
		assert.deepEqual(
			unknown,
			[],
			'rename 後に対象の無い --filter。ワークフローは working-directory で指定する'
		);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs --dry-run は何も書き換えない', () => {
	const dir = copyRepo();
	try {
		const before = fs.readFileSync(path.join(dir, 'package.json'), 'utf8');
		const res = spawnSync(
			process.execPath,
			[
				path.join(dir, 'scripts/rename.mjs'),
				'--name',
				SAMPLE.name,
				'--title',
				SAMPLE.title,
				'--identifier',
				SAMPLE.identifier,
				'--dry-run'
			],
			{ cwd: dir, encoding: 'utf8' }
		);
		assert.equal(res.status, 0, `--dry-run が非0終了:\n${res.stderr}`);
		const after = fs.readFileSync(path.join(dir, 'package.json'), 'utf8');
		assert.equal(after, before, '--dry-run がファイルを書き換えてしまった');
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// --- AI エージェント向けの文書の差し替え（#1339） ---------------------------

const AGENT_DOCS = ['AGENTS.md', 'AGENTS.en.md', 'CLAUDE.md'];
const TEMPLATES = ['AGENTS.app.md', 'AGENTS.app.en.md', 'CLAUDE.app.md'];

function renameIn(dir, ...extra) {
	const res = spawnSync(
		process.execPath,
		[
			path.join(dir, 'scripts/rename.mjs'),
			'--name',
			SAMPLE.name,
			'--title',
			SAMPLE.title,
			'--identifier',
			SAMPLE.identifier,
			...extra
		],
		{ cwd: dir, encoding: 'utf8' }
	);
	assert.equal(res.status, 0, `rename.mjs が非0終了:\n${res.stdout}\n${res.stderr}`);
	return res.stdout;
}

const readText = (dir, rel) => fs.readFileSync(path.join(dir, rel), 'utf8');
const hasTemplate = (dir, name) => fs.existsSync(path.join(dir, 'docs/templates', name));

function gitIn(dir, ...args) {
	const res = spawnSync(
		'git',
		['-c', 'user.name=test', '-c', 'user.email=test@example.com', ...args],
		{ cwd: dir, encoding: 'utf8' }
	);
	assert.equal(res.status, 0, `git ${args.join(' ')}:\n${res.stderr}`);
}

/** 差し替わった文書の形: アプリ名が入り、相対リンクが全部実在する。 */
function assertAppDoc(dir, rel) {
	const text = readText(dir, rel);
	assert.ok(text.includes(SAMPLE.title), `${rel} にアプリ名が無い`);
	assert.doesNotMatch(text, /\{\{APP_|\]\(\.\.\/|\.app(\.en)?\.md/, `${rel} にひな形の形が残る`);
	const targets = [...text.matchAll(/\]\(([^)#]+)/g)].map((m) => m[1]);
	assert.ok(targets.length > 0, `${rel} にリンクが無い`);
	for (const target of targets) {
		assert.ok(fs.existsSync(path.join(dir, target)), `${rel} のリンク切れ: ${target}`);
	}
}

/** 手順どおり、履歴を切り離して最初のコミットをした状態にする（見るのは 3 つの文書だけ）。 */
function firstCommit(dir) {
	gitIn(dir, 'init', '-q');
	gitIn(dir, 'add', ...AGENT_DOCS);
	gitIn(dir, 'commit', '-qm', 'initial');
}

test('rename.mjs は手つかずの AI 向け文書を派生アプリ向けに差し替え、再実行しても変えない', () => {
	const dir = copyRepo();
	try {
		firstCommit(dir);
		const before = AGENT_DOCS.map((f) => readText(dir, f));
		renameIn(dir, '--dry-run');
		assert.deepEqual(
			AGENT_DOCS.map((f) => readText(dir, f)),
			before,
			'--dry-run が文書を書き換えた'
		);
		for (const t of TEMPLATES) assert.ok(hasTemplate(dir, t), `--dry-run が ${t} を消した`);

		renameIn(dir);
		for (const f of AGENT_DOCS) assertAppDoc(dir, f);
		assert.ok(readText(dir, 'AGENTS.md').includes(`--filter ${SAMPLE.name}-app tauri dev`));
		assert.ok(!fs.existsSync(path.join(dir, 'docs/templates')), 'ひな形が残っている');

		const after = AGENT_DOCS.map((f) => readText(dir, f));
		gitIn(dir, 'commit', '-qam', 'rename');
		const second = renameIn(dir);
		assert.doesNotMatch(second, /AI エージェント向けの文書/);
		assert.deepEqual(
			AGENT_DOCS.map((f) => readText(dir, f)),
			after
		);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs は見出しから書き換えた AGENTS.md を残し、ほかは差し替える', () => {
	const dir = copyRepo();
	try {
		const mine = '# AGENTS.md — 自分で書いた案内\n';
		fs.writeFileSync(path.join(dir, 'AGENTS.md'), mine);
		firstCommit(dir);
		for (let i = 0; i < 2; i++) {
			assert.match(renameIn(dir), /残しました: AGENTS\.md/);
			assert.equal(readText(dir, 'AGENTS.md'), mine);
		}
		assertAppDoc(dir, 'CLAUDE.md');
		assertAppDoc(dir, 'AGENTS.en.md');
		for (const t of TEMPLATES) assert.ok(hasTemplate(dir, t), `${t} が消えた`);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs は git で書き換えが分かる文書を、見出しが本体のままでも残す', () => {
	const dir = copyRepo();
	try {
		firstCommit(dir);
		const append = (f) => fs.appendFileSync(path.join(dir, f), '\n自分の決まり\n');
		append('AGENTS.md'); // コミットした書き換え
		gitIn(dir, 'commit', '-qm', 'edit', 'AGENTS.md');
		append('AGENTS.en.md'); // コミットしていない書き換え
		const mine = [readText(dir, 'AGENTS.md'), readText(dir, 'AGENTS.en.md')];

		const out = renameIn(dir);
		assert.match(out, /残しました: AGENTS\.md/);
		assert.match(out, /残しました: AGENTS\.en\.md/);
		assert.deepEqual([readText(dir, 'AGENTS.md'), readText(dir, 'AGENTS.en.md')], mine);
		assertAppDoc(dir, 'CLAUDE.md');
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs は書き換えの有無を確かめられない文書を残し、最初のコミットの後の再実行で差し替える', () => {
	const dir = copyRepo();
	try {
		// 見出しを残して決まりを書き足した。
		fs.appendFileSync(path.join(dir, 'AGENTS.md'), '\n自分の決まり\n');
		const mine = AGENT_DOCS.map((f) => readText(dir, f));
		const assertKept = (name) => {
			const out = renameIn(dir);
			for (const f of AGENT_DOCS)
				assert.ok(
					out.includes(`残しました: ${f}（書き換えの有無を git で`),
					`${name}: ${f}\n${out}`
				);
			assert.deepEqual(
				AGENT_DOCS.map((f) => readText(dir, f)),
				mine,
				name
			);
			for (const t of TEMPLATES) assert.ok(hasTemplate(dir, t), `${name}: ${t} が消えた`);
		};
		assertKept('git なし');
		gitIn(dir, 'init', '-q');
		assertKept('未追跡');
		gitIn(dir, 'add', ...AGENT_DOCS);
		assertKept('コミットなし');
		gitIn(dir, 'commit', '-qm', 'initial');
		renameIn(dir);
		for (const f of AGENT_DOCS) assertAppDoc(dir, f);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test('rename.mjs は履歴が浅い clone の文書を残す', () => {
	const dir = copyRepo();
	try {
		firstCommit(dir);
		const head = spawnSync('git', ['rev-parse', 'HEAD'], { cwd: dir, encoding: 'utf8' });
		fs.writeFileSync(path.join(dir, '.git/shallow'), head.stdout);
		const before = AGENT_DOCS.map((f) => readText(dir, f));
		assert.match(renameIn(dir), /残しました: AGENTS\.md（履歴が浅い/);
		assert.deepEqual(
			AGENT_DOCS.map((f) => readText(dir, f)),
			before
		);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});
