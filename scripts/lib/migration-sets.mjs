/**
 * migration の 2 つの組（従来の組と、参加のアプリ向けの土台だけの組）の、土台の表の定義の突き合わせ
 * （conventions §11、ADR-0042 段 B6a/B6c、Issue #1195）。
 *
 * `scripts/verify-architecture.mjs` の rule `foundation-tables-two-sets` が使う小さな純粋関数。
 *
 * - 従来の組: `migrations-sqlite/`・`migrations-postgres/`（0001〜。`users` と業務の表を含む）
 * - 参加の組: `migrations-joiner-sqlite/`・`migrations-joiner-postgres/`（0001〜。土台の表だけ）
 *
 * 土台の表（settings・audit_log・ui_settings・message_overrides・message_languages・machine_tokens・trash・attachments・record_comments・設定の下書きの 4 表）の定義は 2 つの組に
 * 1 つずつある。連番は組ごとに別で、従来の組は `CREATE TABLE` のあとに `ALTER TABLE … ADD COLUMN` を
 * 重ねているが、参加の組は 1 つの `CREATE TABLE` で書いている。そこで、ファイルの本文ではなく
 * 「migration を順に流した結果の表」を組み立てて比べる:
 *
 * 比べる表は、どちらかの組にある表ではなく、`foundationTables()`（必須の土台の表＋有効な任意の
 * 機能の表）で決める。その表が両方の組にあること・参加の組にそれ以外の表が無いことも確かめる。
 *
 * - **同じ名前の表**の、**同じ名前の列**の定義（型・既定値・生成列の式など、名前のあとの全部）
 * - 同じ名前の表の制約（`PRIMARY KEY (..)`・`CONSTRAINT 名 ..`）
 * - 同じ名前の表の**索引**（名前・UNIQUE・列）
 * - 両方にある列の並び順
 * - 参加の組が作る関数（PostgreSQL の `banto_audit_parent_detail`）
 *
 * 片方にしか無い列・制約・索引は、`INTENDED_DIFFERENCES` に書いたものだけを許す（`ui_settings` の
 * 持ち主の列。従来の組は `users(id)` を指す `user_id`、参加の組は `account_uid`）。それ以外の
 * 片方だけの変更は「土台の表を片方の組にだけ足した」として落とす。
 *
 * 読むのは、この 2 つの組の migration が実際に使っている形の文だけ（`CREATE TABLE`・
 * `ALTER TABLE … ADD COLUMN`・`CREATE [UNIQUE] INDEX`・`CREATE FUNCTION`・データの文）。土台の表に触る
 * 別の形の文（`DROP COLUMN`・`RENAME` など）が現れたら、黙って読み飛ばさずに「検査を更新」で落とす。
 *
 * 依存を足さない文化（conventions §3）に従い Node 標準のみ。SQL の構文解析器ではない。
 */

/**
 * 2 つの組で意図して違えている所。キーは表の名前、値は `standardOnly`・`joinerOnly` の
 * 「種別 名前」（`column <列>`・`constraint <名前>`・`index <名前>`）の一覧。
 * ここに書いたのに実際には無いものも落とす（古くなった許可を残さない）。
 */
export const INTENDED_DIFFERENCES = {
	// 個人別の UI 設定の持ち主（ADR-0042 段 B6a）。従来の組は `users(id)` を指す `user_id`、
	// 参加の組は `users` が無いので証明の `sub`（`account_uid`）。
	ui_settings: {
		standardOnly: [
			'column user_id',
			'constraint ui_settings_owner_matches_user',
			'index idx_ui_settings_user_id'
		],
		joinerOnly: ['column account_uid', 'constraint ui_settings_owner_matches_account']
	}
};

/** どのプリセットでも両方の組にある、必須の土台の表。 */
export const REQUIRED_FOUNDATION_TABLES = [
	'settings',
	'audit_log',
	'ui_settings',
	// 画面の文言の上書き（Issue #1266、ADR-0044）。コアの機能で、scaffold では外さない。
	'message_overrides',
	// 管理者が足した表示言語の一覧（Issue #1266 段階 4、ADR-0044）。上と同じくコアの機能。
	'message_languages',
	'machine_tokens',
	// ごみ箱（Issue #1361）。コアの機能で、scaffold では外さない（リソースが使うかを選ぶ）。
	'trash'
];

/**
 * 任意の機能（`pnpm scaffold` で外せるもの）が両方の組に置く表。キーは scaffold の印の名前。
 *
 * **「どの任意の機能が有効か」を知る所はここだけ**（一致の検査と、その単体テストの両方がここを読む）。
 * scaffold は、機能を外すときに両方の組の migration と一緒に、ここの `[scaffold:<tag>]` の領域も
 * 消す。手で外すときも同じ（migration だけを外すと「土台の表が無い」、ここだけを外すと
 * 「土台の表ではない」で検査が落ちる）。
 */
export const OPTIONAL_FOUNDATION_TABLES = new Map();
// [scaffold:attachments] begin
OPTIONAL_FOUNDATION_TABLES.set('attachments', ['attachments']);
// [scaffold:attachments] end
// [scaffold:comments] begin
OPTIONAL_FOUNDATION_TABLES.set('comments', ['record_comments']);
// [scaffold:comments] end
// [scaffold:config-drafts] begin
OPTIONAL_FOUNDATION_TABLES.set('config-drafts', [
	'config_drafts',
	'config_history',
	'config_locks',
	'config_published'
]);
// [scaffold:config-drafts] end

/**
 * 両方の組にあるはずの表（必須の土台の表＋有効な任意の機能の表）。
 *
 * @param {Map<string, string[]>} optional
 * @returns {string[]}
 */
export function foundationTables(optional = OPTIONAL_FOUNDATION_TABLES) {
	return [...REQUIRED_FOUNDATION_TABLES, ...[...optional.values()].flat()];
}

/**
 * 参加のアプリが、参加の組に**自分で足した業務の表**（ADR-0042 段 B6e）。テンプレートでは空。
 *
 * 参加の組を選んだ派生アプリは、業務の migration を参加の組の基準版の後に足す（DB に流せる
 * `sqlx::migrate!` は 1 本なので、業務の表も同じ組に置く）。その表の名前をここに書く。書いた表は
 * 「土台の表ではない」で落とさず、従来の組とも比べない（`users` を参照しないことは、ほかの表と
 * 同じに確かめる）。ここに書いたのに参加の組に無い表は落とす（古くなった記述を残さない）。
 * 土台の表（上の 2 つの一覧）は、ここに書いても今までどおり 2 つの組で比べる。
 */
export const JOINER_APP_TABLES = [];

/** `-- …` のコメントを落とす（この 2 つの組の migration は、文字列の中に `--` を持たない）。 */
function stripComments(sql) {
	return sql.replace(/--[^\n]*/g, '');
}

/** 文に分ける。`$$ … $$`（PostgreSQL の関数の本体）の中の `;` では切らない。 */
export function splitStatements(sql) {
	const out = [];
	let current = '';
	let inDollar = false;
	const src = stripComments(sql);
	for (let i = 0; i < src.length; i++) {
		if (src.startsWith('$$', i)) {
			inDollar = !inDollar;
			current += '$$';
			i += 1;
		} else if (src[i] === ';' && !inDollar) {
			out.push(current);
			current = '';
		} else {
			current += src[i];
		}
	}
	out.push(current);
	return out.map(normalize).filter((s) => s !== '');
}

/** 空白をまとめ、括弧とカンマの前後の空白を落とす（書き方の違いを比べない）。 */
export function normalize(sql) {
	return sql
		.replace(/\s+/g, ' ')
		.replace(/ ?([(),]) ?/g, '$1')
		.trim();
}

/** 一番外側のカンマで分ける（括弧と `'…'` の中のカンマでは切らない）。 */
function splitTopLevel(body) {
	const out = [];
	let depth = 0;
	let quoted = false;
	let current = '';
	for (const ch of body) {
		if (ch === "'") quoted = !quoted;
		if (!quoted && ch === '(') depth += 1;
		if (!quoted && ch === ')') depth -= 1;
		if (!quoted && depth === 0 && ch === ',') {
			out.push(current);
			current = '';
		} else {
			current += ch;
		}
	}
	out.push(current);
	return out.map((s) => s.trim()).filter((s) => s !== '');
}

function newTable() {
	return { items: new Map(), columns: [] };
}

function addColumn(table, text) {
	const m = /^(\w+)(?: (.*))?$/s.exec(text);
	if (!m) return false;
	table.items.set(`column ${m[1]}`, m[2] ?? '');
	table.columns.push(m[1]);
	return true;
}

/**
 * migration のファイル（番号順）を流した結果の形。
 *
 * @param {{ name: string, sql: string }[]} files
 * @returns {{
 *   tables: Map<string, { items: Map<string, string>, columns: string[] }>,
 *   indexes: Map<string, { table: string, definition: string }>,
 *   functions: Map<string, string>,
 *   unknown: { file: string, statement: string }[]
 * }}
 */
export function readSchema(files) {
	const tables = new Map();
	const indexes = new Map();
	const functions = new Map();
	const unknown = [];
	for (const { name, sql } of files) {
		for (const statement of splitStatements(sql)) {
			let m;
			if ((m = /^CREATE TABLE (\w+)\((.*)\)$/s.exec(statement))) {
				const table = newTable();
				let ok = true;
				for (const item of splitTopLevel(m[2])) {
					const named = /^CONSTRAINT (\w+) /.exec(item);
					if (named) table.items.set(`constraint ${named[1]}`, item);
					else if (/^(PRIMARY KEY|UNIQUE|CHECK|FOREIGN KEY)\b/.test(item))
						table.items.set(`constraint ${item}`, item);
					else ok = addColumn(table, item) && ok;
				}
				if (ok) tables.set(m[1], table);
				else unknown.push({ file: name, statement });
			} else if ((m = /^ALTER TABLE (\w+) (ADD COLUMN .*)$/s.exec(statement))) {
				const table = tables.get(m[1]);
				const parts = splitTopLevel(m[2]);
				if (!table || !parts.every((part) => part.startsWith('ADD COLUMN '))) {
					unknown.push({ file: name, statement });
					continue;
				}
				for (const part of parts) addColumn(table, part.slice('ADD COLUMN '.length));
			} else if ((m = /^CREATE (?:UNIQUE )?INDEX (\w+) ON (\w+)\(.*\)$/s.exec(statement))) {
				indexes.set(m[1], { table: m[2], definition: statement });
			} else if ((m = /^CREATE FUNCTION (\w+)\(/.exec(statement))) {
				functions.set(m[1], statement);
			} else if (/^(INSERT|UPDATE|DELETE) /.test(statement)) {
				// データの文。表の形は変えない。
			} else {
				unknown.push({ file: name, statement });
			}
		}
	}
	return { tables, indexes, functions, unknown };
}

const mentions = (statement, table) => new RegExp(`\\b${table}\\b`).test(statement);

/**
 * 2 つの組を比べる。比べる表は `expected`（必須の土台の表＋有効な任意の機能の表。既定は
 * `foundationTables()`）で決め、どちらかの組にある表を起点にしない:
 *
 * - `expected` の表は**両方の組に**あること（片方の組だけ任意の機能の migration を外した形を落とす）
 * - 参加の組に `expected` に無い表が無いこと（従来の組と同じ定義でも、業務の表は参加の組に置かない）。
 *   ただし `appTables`（参加のアプリが自分で足した業務の表。既定は `JOINER_APP_TABLES`、
 *   テンプレートでは空）に書いた表は許す
 * - `expected` の表の列・制約・索引・列の並びが同じこと（`differences` に書いた違いだけを許す）
 *
 * 従来の組にある `expected` に無い表（`users`・業務の表）は見ない。
 *
 * @param {ReturnType<typeof readSchema>} standard
 * @param {ReturnType<typeof readSchema>} joiner
 * @param {typeof INTENDED_DIFFERENCES} differences
 * @param {string[]} expected
 * @param {string[]} appTables
 * @returns {string[]} 見つけた食い違い（無ければ空）
 */
export function compareFoundationTables(
	standard,
	joiner,
	differences = INTENDED_DIFFERENCES,
	expected = foundationTables(),
	appTables = JOINER_APP_TABLES
) {
	const problems = [];
	const watched = [...new Set([...expected, ...joiner.tables.keys()])];

	for (const { file, statement } of joiner.unknown)
		problems.push(
			`参加の組の ${file} に、この検査が読めない文がある（検査を更新）: ${statement.slice(0, 80)}`
		);
	for (const { file, statement } of standard.unknown)
		if (watched.some((table) => mentions(statement, table)))
			problems.push(
				`従来の組の ${file} に、土台の表に触る、この検査が読めない文がある（検査を更新）: ${statement.slice(0, 80)}`
			);
	for (const [table, { items }] of joiner.tables)
		for (const [key, definition] of items)
			if (/\busers\b/.test(definition))
				problems.push(`参加の組の表 \`${table}\` の ${key} が \`users\` を参照している`);

	for (const name of joiner.tables.keys())
		if (!expected.includes(name) && !appTables.includes(name))
			problems.push(
				`参加の組の表 \`${name}\` は土台の表ではない（業務の表は参加の組に置かない。土台の表や任意の機能の表なら scripts/lib/migration-sets.mjs の一覧に足す。参加の組を選んだアプリが自分で足した業務の表なら、同じファイルの JOINER_APP_TABLES に書く）`
			);
	for (const name of appTables)
		if (!joiner.tables.has(name))
			problems.push(
				`JOINER_APP_TABLES に表 \`${name}\` があるが、参加の組に無い（scripts/lib/migration-sets.mjs の一覧を直す）`
			);

	for (const name of expected) {
		const table = joiner.tables.get(name);
		const other = standard.tables.get(name);
		const missing =
			'に無い（土台の表は両方の組に置く。任意の機能を外すなら、両方の組の migration と scripts/lib/migration-sets.mjs の一覧から一緒に外す）';
		if (!table) problems.push(`土台の表 \`${name}\` が参加の組${missing}`);
		if (!other) problems.push(`土台の表 \`${name}\` が従来の組${missing}`);
		if (!table || !other) continue;
		const allowed = differences[name] ?? {};
		const standardOnly = new Set(allowed.standardOnly ?? []);
		const joinerOnly = new Set(allowed.joinerOnly ?? []);
		const mine = new Map(table.items);
		const theirs = new Map(other.items);
		for (const [index, { table: on, definition }] of joiner.indexes)
			if (on === name) mine.set(`index ${index}`, definition);
		for (const [index, { table: on, definition }] of standard.indexes)
			if (on === name) theirs.set(`index ${index}`, definition);

		for (const [key, definition] of mine) {
			if (!theirs.has(key)) {
				if (!joinerOnly.delete(key))
					problems.push(
						`表 \`${name}\` の ${key} が参加の組にだけある（土台の表を変えるときは両方の組に足す）`
					);
			} else if (theirs.get(key) !== definition) {
				problems.push(
					`表 \`${name}\` の ${key} の定義が 2 つの組で違う（従来: ${theirs.get(key)} ／ 参加: ${definition}）`
				);
			}
		}
		for (const key of theirs.keys())
			if (!mine.has(key) && !standardOnly.delete(key))
				problems.push(
					`表 \`${name}\` の ${key} が従来の組にだけある（土台の表を変えるときは両方の組に足す）`
				);
		for (const key of [...standardOnly, ...joinerOnly])
			problems.push(
				`表 \`${name}\` の ${key} は「意図した違い」に書いてあるが、実際には無いか、両方にある（INTENDED_DIFFERENCES を直す）`
			);

		const shared = (columns, others) => columns.filter((column) => others.includes(column));
		const mineOrder = shared(table.columns, other.columns).join(', ');
		const theirOrder = shared(other.columns, table.columns).join(', ');
		if (mineOrder !== theirOrder)
			problems.push(
				`表 \`${name}\` の列の並びが 2 つの組で違う（従来: ${theirOrder} ／ 参加: ${mineOrder}）`
			);
	}
	for (const table of Object.keys(differences))
		if (!joiner.tables.has(table))
			problems.push(
				`「意図した違い」に表 \`${table}\` があるが、参加の組に無い（INTENDED_DIFFERENCES を直す）`
			);

	for (const [name, definition] of joiner.functions) {
		if (!standard.functions.has(name)) problems.push(`関数 \`${name}\` が参加の組にだけある`);
		else if (standard.functions.get(name) !== definition)
			problems.push(`関数 \`${name}\` の定義が 2 つの組で違う`);
	}
	return problems;
}

/**
 * 2 つの組の基準版を、`core/src/db.rs` の定数（`BASELINE_MIGRATION_VERSION`・
 * `JOINER_BASELINE_MIGRATION_VERSION`）から読む。どちらかが読めなければ `null`
 * （呼び手は、基準版が分からないものとして、全部の版を比べる）。
 *
 * @param {string} dbRs `db.rs` の本文
 * @returns {{ standard: number, joiner: number } | null}
 */
export function readBaselineVersions(dbRs) {
	const read = (name) => {
		const m = new RegExp(`^pub const ${name}: i64 = (\\d+);`, 'm').exec(dbRs);
		return m ? Number(m[1]) : null;
	};
	const standard = read('BASELINE_MIGRATION_VERSION');
	const joiner = read('JOINER_BASELINE_MIGRATION_VERSION');
	return standard === null || joiner === null ? null : { standard, joiner };
}

/**
 * 2 つの組に「同じ版（ファイル名の先頭の番号）で、中身が同じ」ファイルが、**どちらかの組の基準の範囲に**
 * 無いことを確かめる（ADR-0042 段 B6b/B6c）。起動時のリストアは、復元先の DB の `_sqlx_migrations` の行
 * （版と checksum）が、選んだ組の**基準版までの** migration と 1 つでも同じなら「同じ組の DB」と見る。
 * checksum はファイルの中身のハッシュなので、基準の範囲の同じ番号に同じ中身のファイルが並ぶと、別の組の
 * DB を置き換える。
 *
 * 規則（Rust の `joiner_set_tests::shared_within_a_baseline` と同じ）:
 *
 * - 版が**どちらかの組の**基準版以下の一致は断る（その組のアプリの復元が、証拠にする行）。
 * - **両方の**基準版より後の一致は許す（派生アプリが両方の組に足した同じ業務の migration。証拠にしない）。
 *
 * `baselines` を渡さない（基準版が分からない）ときは、全部の版を比べる（緩めない）。
 *
 * @param {{ name: string, sql: string }[]} standardFiles
 * @param {{ name: string, sql: string }[]} joinerFiles
 * @param {{ standard: number, joiner: number } | null} [baselines]
 * @returns {string[]} 基準の範囲の、同じ版・同じ中身の対（無ければ空）
 */
export function sameVersionSameContent(standardFiles, joinerFiles, baselines = null) {
	const version = (name) => Number(/^(\d+)_/.exec(name)?.[1]);
	const limit = baselines ? Math.max(baselines.standard, baselines.joiner) : Infinity;
	const problems = [];
	for (const joiner of joinerFiles)
		for (const standard of standardFiles)
			if (
				version(joiner.name) === version(standard.name) &&
				joiner.sql === standard.sql &&
				version(joiner.name) <= limit
			)
				problems.push(
					`${joiner.name}（参加の組）と ${standard.name}（従来の組）は、同じ版で中身も同じ（基準の範囲では、コメントを 1 行変えるなどして、中身を違える。両方の組の基準版より後の版なら、同じでよい）`
				);
	return problems;
}
