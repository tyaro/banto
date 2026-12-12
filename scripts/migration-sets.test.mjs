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
	INTENDED_DIFFERENCES,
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

/** `name` のファイルの中身を `edit` で書き換えた写し。 */
const edited = (files, name, edit) =>
	files.map((file) => (file.name === name ? { ...file, sql: edit(file.sql) } : file));

const compare = (standardFiles, joinerFiles, differences) =>
	compareFoundationTables(readSchema(standardFiles), readSchema(joinerFiles), differences);

test('本物の 2 つの組は、両方言で土台の表が一致する', () => {
	for (const [standardDir, joinerDir] of DIALECTS) {
		const joiner = readSchema(filesOf(joinerDir));
		assert.deepEqual(compare(filesOf(standardDir), filesOf(joinerDir)), [], joinerDir);
		assert.deepEqual(
			[...joiner.tables.keys()].sort(),
			[
				'attachments',
				'audit_log',
				'config_drafts',
				'config_history',
				'config_locks',
				'config_published',
				'settings',
				'ui_settings'
			],
			joinerDir
		);
		assert.deepEqual(joiner.unknown, [], joinerDir);
		// 従来の組は ALTER で足した列も、参加の組は 1 つの CREATE TABLE で持つ。
		assert.deepEqual(
			joiner.tables.get('audit_log').columns.slice(-4),
			['pending_id', 'record_resource', 'record_id', 'actor_uid'],
			joinerDir
		);
	}
});

test('本物の 2 つの組に、同じ版・同じ中身のファイルは無い', () => {
	for (const [standardDir, joinerDir] of DIALECTS)
		assert.deepEqual(sameVersionSameContent(filesOf(standardDir), filesOf(joinerDir)), []);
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

	const constraint = compare(
		standard,
		edited(joiner, '0006_config_drafts.sql', (sql) =>
			sql.replace('PRIMARY KEY (target, version)', 'PRIMARY KEY (version, target)')
		)
	);
	assert.equal(constraint.length, 2, constraint.join('\n'));
	assert.match(constraint.join('\n'), /`config_history` の constraint PRIMARY KEY/);

	// 空白・改行・コメントの違いは比べない。
	assert.deepEqual(
		compare(
			standard,
			edited(joiner, '0005_attachments.sql', (sql) =>
				sql.replace('mime          TEXT    NOT NULL,', 'mime TEXT\n  NOT NULL, -- a comment')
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

	const business = compare(
		standard,
		plus(joiner, 'CREATE TABLE orders (id INTEGER PRIMARY KEY);\n')
	);
	assert.equal(business.length, 1, business.join('\n'));
	assert.match(business[0], /`orders` が従来の組に無い/);

	// scaffold が従来の組からだけ添付の表を外した形。
	const removed = compare(
		standard.filter((file) => file.name !== '0006_attachments.sql'),
		joiner
	);
	assert.equal(removed.length, 1, removed.join('\n'));
	assert.match(removed[0], /`attachments` が従来の組に無い/);
});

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
