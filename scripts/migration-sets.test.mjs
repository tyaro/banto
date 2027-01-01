// `scripts/lib/migration-sets.mjs` の単体テスト（verify-architecture の rule
// `foundation-tables-two-sets`、conventions §11、ADR-0042 段 B6c）。
// 実行: node --test scripts/migration-sets.test.mjs
//
// 本物の migration（2 つの組・両方言）が一致することと、片方の組だけを変えたときに
// 検査が落ちることを、本物のファイルに 1 か所ずつ手を入れた写しで確かめる。
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
	compareFoundationTables,
	foundationTables,
	INTENDED_DIFFERENCES,
	JOINER_APP_TABLES,
	OPTIONAL_FOUNDATION_TABLES,
	readBaselineVersions,
	readSchema,
	sameVersionSameContent,
	splitStatements
} from './lib/migration-sets.mjs';

const core = path.join(
	path.dirname(fileURLToPath(import.meta.url)),
	'..',
	'apps/admin-template/core'
);

function filesOf(dir) {
	return fs
		.readdirSync(path.join(core, dir))
		.filter((f) => f.endsWith('.sql'))
		.sort()
		.map((name) => ({ name, sql: fs.readFileSync(path.join(core, dir, name), 'utf8') }));
}

const DIALECTS = [
	['migrations-sqlite', 'migrations-joiner-sqlite'],
	['migrations-postgres', 'migrations-joiner-postgres']
];

/** 末尾に 1 ファイル足した写し。 */
const plus = (files, sql) => [...files, { name: '9999_change.sql', sql }];

/**
 * `name` のファイルの中身を `edit` で書き換えた写し。ファイルが無い・書き換えが当たらないときは
 * 投げる（何も変えていない写しで「落ちない」ことを確かめた気にならない）。
 */
const edited = (files, name, edit) => {
	const target = files.find((file) => file.name === name);
	assert.ok(target, `${name} が無い`);
	const sql = edit(target.sql);
	assert.notEqual(sql, target.sql, `${name} の書き換えが当たっていない`);
	return files.map((file) => (file === target ? { ...file, sql } : file));
};

/**
 * 任意の機能（添付・設定の下書き）の表を狙う試験は、その機能が有効なときだけ走らせる。
 * `pnpm scaffold` で外したアプリでは、両方の組の migration と一緒に
 * `OPTIONAL_FOUNDATION_TABLES` からも消えるので、ここは「外した」と表示して飛ばす
 * （有効かどうかを知る所は scripts/lib/migration-sets.mjs の一覧だけ）。
 */
const whenEnabled = (feature) => ({
	skip: OPTIONAL_FOUNDATION_TABLES.has(feature)
		? false
		: `任意の機能 ${feature} は外してある（scaffold）`
});

// 本物の組に手を入れた写しを比べる。業務の表の一覧は、アプリが設定した `JOINER_APP_TABLES` のまま
// （参加の組に業務の表を足した派生アプリでも、手を入れる前の写しが「食い違い無し」から始まる）。
const compare = (standardFiles, joinerFiles, differences) =>
	compareFoundationTables(readSchema(standardFiles), readSchema(joinerFiles), differences);

/**
 * 「業務の表を許す・許さない」の試験のための、**固定の入力**（本物の migration も、アプリが設定した
 * `JOINER_APP_TABLES` も読まない）。派生アプリが参加の組に業務の表を足し、一覧に名前を書いても、
 * ここの試験の結果は変わらない。土台の表は `settings` の 1 つだけで、許す業務の表は試験が渡す。
 */
const FIXED_SETTINGS = 'CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);\n';
const FIXED_STANDARD = [
	{ name: '0001_settings.sql', sql: FIXED_SETTINGS },
	{ name: '0002_users.sql', sql: 'CREATE TABLE users (id INTEGER PRIMARY KEY);\n' }
];
const FIXED_JOINER = [{ name: '0001_settings.sql', sql: `-- 参加の組\n${FIXED_SETTINGS}` }];
const compareFixed = (standardFiles, joinerFiles, appTables = []) =>
	compareFoundationTables(
		readSchema(standardFiles),
		readSchema(joinerFiles),
		{},
		['settings'],
		appTables
	);

test('本物の 2 つの組は、両方言で土台の表が一致する', () => {
	for (const [standardDir, joinerDir] of DIALECTS) {
		const joiner = readSchema(filesOf(joinerDir));
		assert.deepEqual(compare(filesOf(standardDir), filesOf(joinerDir)), [], joinerDir);
		// 参加の組の表は、必須の土台の表＋有効な任意の機能の表（scaffold で外した機能の表は無い）と、
		// 派生アプリが `JOINER_APP_TABLES` に書いた業務の表（テンプレートでは空）。それ以外は無い。
		assert.deepEqual(
			[...joiner.tables.keys()].sort(),
			[...new Set([...foundationTables(), ...JOINER_APP_TABLES])].sort(),
			joinerDir
		);
		for (const table of ['settings', 'audit_log', 'ui_settings'])
			assert.ok(joiner.tables.has(table), `${joinerDir}: ${table}`);
		assert.deepEqual(joiner.unknown, [], joinerDir);
		// 従来の組は ALTER で足した列も、参加の組は 1 つの CREATE TABLE で持つ。
		assert.deepEqual(
			joiner.tables.get('audit_log').columns.slice(-4),
			['pending_id', 'record_resource', 'record_id', 'actor_uid'],
			joinerDir
		);
	}
});

test('比べる表は、必須の土台の表＋有効な任意の機能の表', () => {
	assert.deepEqual(foundationTables(new Map()), [
		'settings',
		'audit_log',
		'ui_settings',
		'message_overrides',
		'message_languages',
		'machine_tokens',
		'trash'
	]);
	assert.deepEqual(
		foundationTables(
			new Map([
				['attachments', ['attachments']],
				['config-drafts', ['config_drafts', 'config_history']]
			])
		),
		[
			'settings',
			'audit_log',
			'ui_settings',
			'message_overrides',
			'message_languages',
			'machine_tokens',
			'trash',
			'attachments',
			'config_drafts',
			'config_history'
		]
	);
	// 一覧にある任意の機能は、名前を知っているものだけ（足したら、この試験と scaffold の remover も直す）。
	for (const feature of OPTIONAL_FOUNDATION_TABLES.keys())
		assert.ok(['attachments', 'comments', 'config-drafts'].includes(feature), feature);
});

const BASELINES = readBaselineVersions(fs.readFileSync(path.join(core, 'src/db.rs'), 'utf8'));

test('本物の 2 つの組に、基準の範囲で同じ版・同じ中身のファイルは無い', () => {
	// 基準版は db.rs の定数から読める（読めなければ、検査は全部の版を比べる側に倒れる）。
	assert.ok(BASELINES, 'db.rs の基準版の定数が読めない');
	assert.ok(BASELINES.joiner < BASELINES.standard);
	for (const [standardDir, joinerDir] of DIALECTS)
		assert.deepEqual(
			sameVersionSameContent(filesOf(standardDir), filesOf(joinerDir), BASELINES),
			[]
		);
});

test('基準版を db.rs の定数から読む（読めなければ null）', () => {
	const dbRs =
		'/// doc\npub const BASELINE_MIGRATION_VERSION: i64 = 14;\n' +
		'pub const JOINER_BASELINE_MIGRATION_VERSION: i64 = 6;\n';
	assert.deepEqual(readBaselineVersions(dbRs), { standard: 14, joiner: 6 });
	assert.equal(readBaselineVersions('pub const BASELINE_MIGRATION_VERSION: i64 = 14;\n'), null);
	assert.equal(readBaselineVersions(''), null);
});

test('同じ版・同じ中身は、どちらかの基準の内なら断り、両方の基準より後なら許す', () => {
	// 固定の入力（Rust の `a_shared_migration_is_refused_only_within_a_baseline` と同じ対照）。
	const baselines = { standard: 14, joiner: 6 };
	const sql = 'CREATE TABLE downstream_orders (id INTEGER PRIMARY KEY);\n';
	const both = (number) => {
		const file = { name: `${String(number).padStart(4, '0')}_orders.sql`, sql };
		return sameVersionSameContent([file], [file], baselines);
	};
	// 両方の基準より後: 許す（派生アプリが両方の組に足した、同じ業務の migration）。
	assert.deepEqual(both(9001), []);
	assert.deepEqual(both(15), []);
	// 参加の基準の内・参加の基準より後だが従来の基準の内: 断る。
	assert.equal(both(6).length, 1);
	assert.equal(both(7).length, 1);
	assert.equal(both(14).length, 1);
	assert.match(both(7)[0], /0007_orders\.sql（参加の組）と 0007_orders\.sql（従来の組）/);
	// 基準版を渡さない（分からない）ときは、全部の版を比べる。
	const file = { name: '9001_orders.sql', sql };
	assert.equal(sameVersionSameContent([file], [file]).length, 1);
	assert.equal(sameVersionSameContent([file], [file], null).length, 1);
	// 本物の両方言に、基準より後の同じファイルを足した形（レビューの例の 9001）も通る。
	for (const [standardDir, joinerDir] of DIALECTS)
		assert.deepEqual(
			sameVersionSameContent(
				[...filesOf(standardDir), file],
				[...filesOf(joinerDir), file],
				BASELINES
			),
			[]
		);
});

test('同じ版で中身も同じファイルを見つける（番号が違えば同じ中身でもよい）', () => {
	const sql = 'CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);\n';
	const found = sameVersionSameContent(
		[
			{ name: '0001_items.sql', sql: 'CREATE TABLE items (id INTEGER);\n' },
			{ name: '0002_settings.sql', sql }
		],
		[
			{ name: '0001_settings.sql', sql },
			{ name: '0002_base.sql', sql }
		]
	);
	assert.equal(found.length, 1);
	assert.match(found[0], /0002_base\.sql.*0002_settings\.sql/);
});

test('片方の組にだけ足した列・索引を落とす', () => {
	for (const [standardDir, joinerDir] of DIALECTS) {
		const standard = filesOf(standardDir);
		const joiner = filesOf(joinerDir);

		const onlyStandard = compare(
			plus(
				standard,
				'ALTER TABLE audit_log ADD COLUMN extra TEXT;\nCREATE INDEX idx_audit_log_extra ON audit_log(extra);\n'
			),
			joiner
		);
		assert.equal(onlyStandard.length, 2, onlyStandard.join('\n'));
		assert.match(onlyStandard[0], /`audit_log` の column extra が従来の組にだけある/);
		assert.match(onlyStandard[1], /index idx_audit_log_extra が従来の組にだけある/);

		const onlyJoiner = compare(
			standard,
			plus(joiner, 'ALTER TABLE settings ADD COLUMN note TEXT;\n')
		);
		assert.equal(onlyJoiner.length, 1, onlyJoiner.join('\n'));
		assert.match(onlyJoiner[0], /`settings` の column note が参加の組にだけある/);

		// 両方に同じ列を足せば通る（連番は違ってよい）。
		const both = 'ALTER TABLE audit_log ADD COLUMN extra TEXT;\n';
		assert.deepEqual(
			compare(plus(standard, both), [...joiner, { name: '0007_extra.sql', sql: both }]),
			[]
		);
	}
});

test('同じ名前の列・索引の定義の違いを落とす', () => {
	const standard = filesOf('migrations-sqlite');
	const joiner = filesOf('migrations-joiner-sqlite');

	const type = compare(
		standard,
		edited(joiner, '0002_audit_log.sql', (sql) => sql.replace('detail TEXT,', 'detail BLOB,'))
	);
	assert.equal(type.length, 1, type.join('\n'));
	assert.match(type[0], /`audit_log` の column detail の定義が 2 つの組で違う/);

	const generated = compare(
		standard,
		edited(joiner, '0002_audit_log.sql', (sql) =>
			sql.replace("'$.parentId') AS TEXT", "'$.parent') AS TEXT")
		)
	);
	assert.equal(generated.length, 1, generated.join('\n'));
	assert.match(generated[0], /column record_id の定義/);

	const index = compare(
		standard,
		edited(joiner, '0002_audit_log.sql', (sql) =>
			sql.replace(
				'CREATE UNIQUE INDEX idx_audit_log_pending_id',
				'CREATE INDEX idx_audit_log_pending_id'
			)
		)
	);
	assert.equal(index.length, 1, index.join('\n'));
	assert.match(index[0], /index idx_audit_log_pending_id の定義/);
});

test('制約（主キーの列の並び）の違いを落とす', whenEnabled('config-drafts'), () => {
	const constraint = compare(
		filesOf('migrations-sqlite'),
		edited(filesOf('migrations-joiner-sqlite'), '0006_config_drafts.sql', (sql) =>
			sql.replace('PRIMARY KEY (target, version)', 'PRIMARY KEY (version, target)')
		)
	);
	assert.equal(constraint.length, 2, constraint.join('\n'));
	assert.match(constraint.join('\n'), /`config_history` の constraint PRIMARY KEY/);
});

test('空白・改行・コメントの違いは比べない', () => {
	assert.deepEqual(
		compare(
			filesOf('migrations-sqlite'),
			edited(filesOf('migrations-joiner-sqlite'), '0002_audit_log.sql', (sql) =>
				sql.replace('detail TEXT,', 'detail\n  TEXT, -- a comment')
			)
		),
		[]
	);
});

test('PostgreSQL の関数の違いを落とす', () => {
	const found = compare(
		filesOf('migrations-postgres'),
		edited(filesOf('migrations-joiner-postgres'), '0002_audit_log.sql', (sql) =>
			sql.replace('RETURN parsed ->> field_name;', 'RETURN NULL;')
		)
	);
	assert.deepEqual(found, ['関数 `banto_audit_parent_detail` の定義が 2 つの組で違う']);
});

test('列の並びの違いを落とす', () => {
	const found = compare(
		filesOf('migrations-sqlite'),
		edited(filesOf('migrations-joiner-sqlite'), '0002_audit_log.sql', (sql) =>
			sql.replace(
				'  actor_role TEXT,\n  actor_kind TEXT,',
				'  actor_kind TEXT,\n  actor_role TEXT,'
			)
		)
	);
	assert.equal(found.length, 1, found.join('\n'));
	assert.match(found[0], /`audit_log` の列の並びが 2 つの組で違う/);
});

test('参加の組は users を参照しない・業務の表を持たない', () => {
	const standard = filesOf('migrations-sqlite');
	const joiner = filesOf('migrations-joiner-sqlite');

	const reference = compare(
		standard,
		edited(joiner, '0003_ui_settings.sql', (sql) =>
			sql.replace('account_uid TEXT,', 'account_uid TEXT REFERENCES users(account_uid),')
		)
	);
	assert.ok(
		reference.some((p) => /`ui_settings` の column account_uid が `users` を参照/.test(p)),
		reference.join('\n')
	);

	// ここから下は固定の入力（アプリが `JOINER_APP_TABLES` に何を書いていても、結果は同じ）。
	assert.deepEqual(compareFixed(FIXED_STANDARD, FIXED_JOINER), []);
	const business = compareFixed(
		FIXED_STANDARD,
		plus(FIXED_JOINER, 'CREATE TABLE orders (id INTEGER PRIMARY KEY);\n')
	);
	assert.equal(business.length, 1, business.join('\n'));
	assert.match(business[0], /`orders` は土台の表ではない/);

	// 従来の組と**同じ定義**の業務の表（`items`）を参加の組に置いても、落とす
	// （同じ名前の表が従来の組にあるかどうかでは決めない。比べる表は一覧で決める）。
	const items = 'CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL);\n';
	const same = compareFixed(plus(FIXED_STANDARD, items), plus(FIXED_JOINER, items));
	assert.equal(same.length, 1, same.join('\n'));
	assert.match(same[0], /参加の組の表 `items` は土台の表ではない/);
	// 対照: 従来の組にだけある業務の表は見ない。
	assert.deepEqual(compareFixed(plus(FIXED_STANDARD, items), FIXED_JOINER), []);
});

test('参加のアプリが自分で足した業務の表は、JOINER_APP_TABLES に書いたものだけを許す', () => {
	// 固定の入力で確かめる（設定できる `JOINER_APP_TABLES` が空であることを前提にしない。派生アプリが
	// 本物の参加の組に `orders` を足して一覧に書いても、ここの結果は変わらない）。
	const joiner = FIXED_JOINER;
	const withApp = (files, appTables) => compareFixed(FIXED_STANDARD, files, appTables);
	const orders =
		'CREATE TABLE orders (id INTEGER PRIMARY KEY, note TEXT NOT NULL);\n' +
		'CREATE INDEX idx_orders_note ON orders (note);\n';

	// 書いた表は落とさない。書いていない表は今までどおり落とす。
	assert.deepEqual(withApp(plus(joiner, orders), ['orders']), []);
	const unlisted = withApp(plus(joiner, orders), []);
	assert.equal(unlisted.length, 1, unlisted.join('\n'));
	assert.match(unlisted[0], /`orders` は土台の表ではない.*JOINER_APP_TABLES/);

	// 書いた表でも、`users` は参照できない。
	const reference = withApp(
		plus(
			joiner,
			'CREATE TABLE orders (id INTEGER PRIMARY KEY, by_user INTEGER REFERENCES users(id));\n'
		),
		['orders']
	);
	assert.equal(reference.length, 1, reference.join('\n'));
	assert.match(reference[0], /`orders` の column by_user が `users` を参照/);

	// 書いたのに無い表（古くなった記述）は落とす。
	const stale = withApp(joiner, ['orders']);
	assert.equal(stale.length, 1, stale.join('\n'));
	assert.match(stale[0], /JOINER_APP_TABLES に表 `orders` があるが、参加の組に無い/);

	// 土台の表を書いても、2 つの組の突き合わせからは外れない。
	const foundation = withApp(plus(joiner, 'ALTER TABLE settings ADD COLUMN note TEXT;\n'), [
		'settings'
	]);
	assert.ok(
		foundation.some((p) => /`settings` の column note が参加の組にだけある/.test(p)),
		foundation.join('\n')
	);
});

test('設定した JOINER_APP_TABLES は、本物の 2 つの組の両方言と合っている', () => {
	// 一覧は、名前の重なりの無い文字列の配列（テンプレートでは空。派生アプリは業務の表の名前を書く）。
	assert.ok(Array.isArray(JOINER_APP_TABLES));
	for (const name of JOINER_APP_TABLES) assert.match(name, /^\w+$/);
	assert.equal(new Set(JOINER_APP_TABLES).size, JOINER_APP_TABLES.length);

	// レシピの手順（両方言の参加の組に業務の migration を足し、一覧に名前を書く）をした形が通る。
	// 今の設定に 1 つ足した一覧で確かめるので、既に業務の表を足したアプリでも同じに走る。
	const added = 'banto_recipe_check_orders';
	const migration =
		`CREATE TABLE ${added} (id INTEGER PRIMARY KEY, account_uid TEXT NOT NULL);\n` +
		`CREATE INDEX idx_${added}_account_uid ON ${added} (account_uid);\n`;
	for (const [standardDir, joinerDir] of DIALECTS) {
		assert.ok(!readSchema(filesOf(joinerDir)).tables.has(added), joinerDir);
		const run = (joinerFiles, appTables) =>
			compareFoundationTables(
				readSchema(filesOf(standardDir)),
				readSchema(joinerFiles),
				INTENDED_DIFFERENCES,
				foundationTables(),
				appTables
			);
		const files = [...filesOf(joinerDir), { name: '9999_orders.sql', sql: migration }];
		assert.deepEqual(run(files, [...JOINER_APP_TABLES, added]), [], joinerDir);
		// 足したのに書いていない・書いたのに足していない、はどちらも 1 件で落ちる。
		const unlisted = run(files, JOINER_APP_TABLES);
		assert.equal(unlisted.length, 1, unlisted.join('\n'));
		assert.match(unlisted[0], new RegExp(`\`${added}\` は土台の表ではない`));
		const stale = run(filesOf(joinerDir), [...JOINER_APP_TABLES, added]);
		assert.equal(stale.length, 1, stale.join('\n'));
		assert.match(stale[0], new RegExp(`JOINER_APP_TABLES に表 \`${added}\` があるが`));
	}
});

test('必須の土台の表は、どちらの組に欠けても落とす', () => {
	const standard = filesOf('migrations-sqlite');
	const joiner = filesOf('migrations-joiner-sqlite');
	const table = 'CREATE TABLE extra_base (id INTEGER PRIMARY KEY);\n';
	const expected = [...foundationTables(), 'extra_base'];
	const run = (standardFiles, joinerFiles) =>
		compareFoundationTables(
			readSchema(standardFiles),
			readSchema(joinerFiles),
			INTENDED_DIFFERENCES,
			expected
		);
	assert.deepEqual(run(plus(standard, table), plus(joiner, table)), []);
	const noJoiner = run(plus(standard, table), joiner);
	assert.equal(noJoiner.length, 1, noJoiner.join('\n'));
	assert.match(noJoiner[0], /土台の表 `extra_base` が参加の組に無い/);
	const noStandard = run(standard, plus(joiner, table));
	assert.equal(noStandard.length, 1, noStandard.join('\n'));
	assert.match(noStandard[0], /土台の表 `extra_base` が従来の組に無い/);
	const neither = run(standard, joiner);
	assert.equal(neither.length, 2, neither.join('\n'));
});

test('添付の重複判定で最新の一致を引く索引を両方の組に持つ', whenEnabled('attachments'), () => {
	for (const dir of DIALECTS.flat()) {
		const schema = readSchema(filesOf(dir));
		assert.equal(
			schema.indexes.get('idx_attachments_sha256_id')?.definition,
			'CREATE INDEX idx_attachments_sha256_id ON attachments(sha256,id DESC)',
			dir
		);
	}
});

test(
	'片方の組だけ添付の migration を外した形を、両方の向きで落とす',
	whenEnabled('attachments'),
	() => {
		for (const [standardDir, joinerDir] of DIALECTS) {
			const standard = filesOf(standardDir);
			const joiner = filesOf(joinerDir);
			const without = (files, name) => {
				assert.ok(
					files.some((file) => file.name === name),
					`${name} が無い`
				);
				return files.filter(
					(file) => file.name !== name && !file.name.endsWith('_attachments_sha256.sql')
				);
			};

			// 参加の組だけ添付なし（両方言で同じ外し方でも、ファイル名の検査では拾えない形）。
			const joinerOnly = compare(standard, without(joiner, '0005_attachments.sql'));
			assert.equal(joinerOnly.length, 1, joinerOnly.join('\n'));
			assert.match(joinerOnly[0], /土台の表 `attachments` が参加の組に無い/);

			// 従来の組だけ添付なし。
			const standardOnly = compare(without(standard, '0006_attachments.sql'), joiner);
			assert.equal(standardOnly.length, 1, standardOnly.join('\n'));
			assert.match(standardOnly[0], /土台の表 `attachments` が従来の組に無い/);

			// 両方の migration を外しても、一覧に残っていれば落とす（一覧と一緒に外す）。
			const both = compare(
				without(standard, '0006_attachments.sql'),
				without(joiner, '0005_attachments.sql')
			);
			assert.equal(both.length, 2, both.join('\n'));

			// 一覧からだけ外して、参加の組に migration を残した形も落とす。
			const optional = new Map(OPTIONAL_FOUNDATION_TABLES);
			optional.delete('attachments');
			const listOnly = compareFoundationTables(
				readSchema(standard),
				readSchema(joiner),
				INTENDED_DIFFERENCES,
				foundationTables(optional)
			);
			assert.equal(listOnly.length, 1, listOnly.join('\n'));
			assert.match(listOnly[0], /参加の組の表 `attachments` は土台の表ではない/);

			// scaffold が外したあとの形（両方の migration と一覧から外す）は通る。
			assert.deepEqual(
				compareFoundationTables(
					readSchema(without(standard, '0006_attachments.sql')),
					readSchema(without(joiner, '0005_attachments.sql')),
					INTENDED_DIFFERENCES,
					foundationTables(optional)
				),
				[]
			);
		}
	}
);

test('土台の表に触る、読めない形の文は「検査を更新」で落とす', () => {
	const standard = filesOf('migrations-sqlite');
	const joiner = filesOf('migrations-joiner-sqlite');

	const drop = compare(plus(standard, 'ALTER TABLE audit_log DROP COLUMN detail;\n'), joiner);
	assert.equal(drop.length, 1, drop.join('\n'));
	assert.match(drop[0], /従来の組の 9999_change\.sql .*検査を更新/);

	const rename = compare(standard, plus(joiner, 'ALTER TABLE settings RENAME TO app_settings;\n'));
	assert.equal(rename.length, 1, rename.join('\n'));
	assert.match(rename[0], /参加の組の 9999_change\.sql .*検査を更新/);

	// 土台の表に触らない文（従来の組の `users`・業務の表）は見ない。
	assert.deepEqual(
		compare(plus(standard, 'ALTER TABLE users DROP COLUMN display_name;\n'), joiner),
		[]
	);
});

test('古くなった「意図した違い」を落とす', () => {
	const standard = filesOf('migrations-sqlite');
	const joiner = filesOf('migrations-joiner-sqlite');
	const stale = compare(standard, joiner, {
		...INTENDED_DIFFERENCES,
		settings: { joinerOnly: ['column gone'] },
		nothing: { standardOnly: ['column x'] }
	});
	assert.equal(stale.length, 2, stale.join('\n'));
	assert.match(stale[0], /`settings` の column gone は「意図した違い」/);
	assert.match(stale[1], /表 `nothing` があるが、参加の組に無い/);

	// 許可が無ければ、ui_settings の持ち主の列の違いは落ちる。
	const strict = compare(standard, joiner, {});
	assert.deepEqual(strict.map((p) => /(column|constraint|index) \w+/.exec(p)?.[0]).sort(), [
		'column account_uid',
		'column user_id',
		'constraint ui_settings_owner_matches_account',
		'constraint ui_settings_owner_matches_user',
		'index idx_ui_settings_user_id'
	]);
});

test('文の分け方: $$ の中の ; では切らず、コメントは落とす', () => {
	assert.deepEqual(
		splitStatements(
			"-- a; comment\nCREATE FUNCTION f() RETURNS TEXT AS $$ BEGIN RETURN 'a'; END; $$;\n\nCREATE TABLE t (\n  a TEXT -- note;\n);\n"
		),
		["CREATE FUNCTION f()RETURNS TEXT AS $$ BEGIN RETURN 'a'; END; $$", 'CREATE TABLE t(a TEXT)']
	);
});
