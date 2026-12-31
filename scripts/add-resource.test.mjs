/**
 * `pnpm banto add resource`（scripts/banto.mjs・scripts/lib/add-resource*.mjs）のテスト。
 * 依存を足さない（Node 標準の `node:test` のみ、conventions §3）。
 *
 * 実リポジトリは書き換えない。適用するテストは一時ディレクトリへのコピーで走らせる
 * （scaffold.test.mjs と同じ方式）。生成した Rust・フロントが実際にビルドできることは
 * ここでは見ない（`cargo test`・`pnpm check` の役目。docs/recipes/add-resource.md）。
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import {
	AddResourceError,
	applyPlan,
	insertAtAnchor,
	planAddResource
} from './lib/add-resource.mjs';
import { MAX_IDENTIFIER_BYTES, normalizeSpec, singularOf } from './lib/add-resource-names.mjs';
import { restRs, serviceRs } from './lib/add-resource-rust.mjs';
import { resourceTs } from './lib/add-resource-frontend.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const APP = 'apps/admin-template';

const SKIP = ['node_modules', '.git', 'target', '.svelte-kit', 'build', 'dist'];
const skip = (src) =>
	SKIP.some((s) => src === path.join(repoRoot, s) || src.includes(`${path.sep}${s}${path.sep}`)) ||
	src.includes('-snapshots');

function copyRepo() {
	const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'banto-add-resource-'));
	fs.cpSync(repoRoot, tmp, { recursive: true, filter: (src) => !skip(src) });
	return tmp;
}

function withCopy(run) {
	const dir = copyRepo();
	try {
		return run(dir);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
}

const read = (dir, file) => fs.readFileSync(path.join(dir, file), 'utf8');

/** 生成器が触りうる場所の全ファイルの内容（「何も書いていない」の比較用）。 */
function snapshot(dir) {
	const files = new Map();
	const walk = (rel) => {
		for (const entry of fs.readdirSync(path.join(dir, rel), { withFileTypes: true })) {
			const child = `${rel}/${entry.name}`;
			if (entry.isDirectory()) walk(child);
			else files.set(child, read(dir, child));
		}
	};
	walk(APP);
	walk('scripts');
	return files;
}

/** 今の migration の最大の番号に `offset` を足した 4 桁（テンプレートが migration を足しても崩れないように）。 */
function migrationNumber(dir, offset) {
	const numbers = fs
		.readdirSync(path.join(dir, `${APP}/core/migrations-sqlite`))
		.map((file) => Number(file.match(/^(\d+)_/)?.[1] ?? 0));
	return String(Math.max(...numbers) + offset).padStart(4, '0');
}

const ORDERS = {
	label: { ja: '注文', en: 'Orders' },
	fields: [
		{ name: 'customerName', type: 'text', required: true, max: 80, audit: true, title: true },
		{ name: 'quantity', type: 'number', required: true, min: 1, audit: true },
		{ name: 'weight', type: 'number' },
		{ name: 'shipped', type: 'checkbox' },
		{ name: 'dueDate', type: 'date' }
	]
};

const withField = (field) => () => normalizeSpec('orders', { fields: [field] });

// --- 名前とフィールド定義の検証 ---

test('リソース名は snake_case だけを受け付け、使えない名前は理由つきで断る', () => {
	for (const bad of ['Orders', 'purchase-orders', '1orders', 'orders_', '', 'a__b'])
		assert.throws(() => normalizeSpec(bad), AddResourceError, `"${bad}" が通った`);
	// テンプレートが使っている名前・予約語・生成するコードの変数名。
	assert.throws(() => normalizeSpec('items'), /既に使っています/);
	assert.throws(() => normalizeSpec('users'), /既に使っています/);
	assert.throws(() => normalizeSpec('type'), /予約語/);
	assert.throws(() => normalizeSpec('sqlite_orders'), /sqlite_/);
	assert.throws(() => normalizeSpec('values'), /予約語|変数名/);
	assert.throws(() => normalizeSpec('between'), /予約語/);
	assert.throws(() => normalizeSpec('verbose'), /予約語/);
	// 単数形が予約語・既存の型と重なるときは "singular" を促す。
	assert.throws(() => normalizeSpec('types'), /"singular"/);
	assert.throws(() => normalizeSpec('roles'), /"singular"/);
	assert.equal(
		normalizeSpec('roles', { singular: 'job_role', fields: ORDERS.fields }).rowType,
		'JobRole'
	);
});

test('DB のシステム列名と、ラベル・説明の波括弧は断る', () => {
	for (const bad of ['xmin', 'ctid', 'rowid'])
		assert.throws(
			() => normalizeSpec('orders', { fields: [{ name: bad, type: 'text' }] }),
			/DB が内部で使う列名/,
			`"${bad}" が通った`
		);
	assert.throws(
		() =>
			normalizeSpec('orders', {
				label: { ja: '注文', en: 'Orders {code}' },
				fields: [{ name: 'code', type: 'text' }]
			}),
		/波括弧/
	);
	assert.throws(
		() =>
			normalizeSpec('orders', {
				fields: [{ name: 'code', type: 'text', label: { ja: 'コード}', en: 'Code' } }]
			}),
		/波括弧/
	);
	assert.throws(
		() =>
			normalizeSpec('orders', {
				description: { ja: '説明', en: '{x}' },
				fields: [{ name: 'code', type: 'text' }]
			}),
		/波括弧/
	);
});

test('名前から型・パス・キーの名前を導く', () => {
	const spec = normalizeSpec('purchase_orders', ORDERS);
	assert.equal(spec.kebab, 'purchase-orders');
	assert.equal(spec.camel, 'purchaseOrders');
	assert.equal(spec.singular, 'purchase_order');
	assert.equal(spec.rowType, 'PurchaseOrder');
	assert.equal(spec.inputType, 'PurchaseOrderInput');
	assert.equal(spec.serviceType, 'PurchaseOrdersService');
	assert.deepEqual(
		spec.fields.map((field) => field.column),
		['customer_name', 'quantity', 'weight', 'shipped', 'due_date']
	);
	assert.equal(spec.titleField.name, 'customerName');
	assert.equal(spec.editField.name, 'customerName');
	// ラベルを書かなかった欄は列名から作る。
	assert.deepEqual(spec.fields[0].label, { ja: 'Customer Name', en: 'Customer Name' });
	assert.equal(singularOf('categories'), 'category');
	assert.equal(singularOf('boxes'), 'box');
	assert.equal(singularOf('stock'), 'stock');
});

test('フィールド定義の誤りは、欄の位置つきで断る', () => {
	assert.throws(withField({ name: 'customer_name', type: 'text' }), /fields\[0\]\.name/);
	assert.throws(withField({ name: 'id', type: 'number' }), /必ず付ける欄/);
	assert.throws(withField({ name: 'version', type: 'number' }), /必ず付ける欄/);
	assert.throws(withField({ name: 'order', type: 'text' }), /予約語/);
	// SQLite・PostgreSQL の予約語は、引用符なしで書く生成物が構文エラーになるので断る。
	for (const word of ['between', 'escape', 'autoincrement', 'analyse', 'verbose'])
		assert.throws(withField({ name: word, type: 'text' }), /予約語/, `"${word}" が通った`);
	assert.throws(withField({ name: 'status', type: 'select' }), /生成できません/);
	assert.throws(withField({ name: 'note', type: 'text', min: 1 }), /min は number/);
	assert.throws(withField({ name: 'done', type: 'checkbox', required: true }), /checkbox/);
	assert.throws(withField({ name: 'count', type: 'number', min: 5, max: 1 }), /min が max/);
	assert.throws(
		withField({ name: 'count', type: 'number', options: [] }),
		/"options" は使えません/
	);
	assert.throws(() => normalizeSpec('orders', { fields: [] }), /1 つ以上/);
	assert.throws(
		() =>
			normalizeSpec('orders', {
				fields: [
					{ name: 'note', type: 'text' },
					{ name: 'note', type: 'textarea' }
				]
			}),
		/重なっています/
	);
	assert.throws(() => normalizeSpec('orders', { fields: ORDERS.fields, extra: 1 }), /"extra"/);
});

// --- 検索の表記ゆれを畳む欄（#1357） ---

test('searchFold は text・textarea の真偽値だけで、既定は畳む', () => {
	const spec = normalizeSpec('orders', {
		fields: [
			{ name: 'title', type: 'text' },
			{ name: 'note', type: 'textarea', searchFold: true },
			{ name: 'code', type: 'text', searchFold: false },
			{ name: 'count', type: 'number' },
			{ name: 'done', type: 'checkbox' },
			{ name: 'due', type: 'date' }
		]
	});
	assert.deepEqual(
		spec.fields.map((field) => field.searchFold),
		[true, true, false, false, false, false]
	);
	// 定義を渡さないときの `name` も畳む。
	assert.equal(normalizeSpec('orders').fields[0].searchFold, true);
	for (const type of ['number', 'checkbox', 'date'])
		for (const searchFold of [true, false])
			assert.throws(
				withField({ name: 'count', type, searchFold }),
				/fields\[0\]\.searchFold は text・textarea の欄にだけ/
			);
	for (const searchFold of ['false', 0, null])
		assert.throws(
			withField({ name: 'note', type: 'text', searchFold }),
			/fields\[0\]\.searchFold は true か false/
		);
});

test('searchFold の既定・false・混在で、column_map・画面の定義・生成する試験が変わる', () => {
	const generate = (fields) => {
		const spec = normalizeSpec('orders', { fields });
		return { service: serviceRs(spec), screen: resourceTs(spec) };
	};
	const title = { name: 'title', type: 'text', max: 1 };
	const code = { name: 'code', type: 'textarea' };
	const count = { name: 'count', type: 'number' };
	const off = (field) => ({ ...field, searchFold: false });

	const folded = generate([title, code, count]);
	assert.match(folded.service, /\.folded_text_column\("title", "title"\)/);
	assert.match(folded.service, /\.folded_text_column\("code", "code"\)/);
	assert.match(folded.service, /\.column\("count", "count"\)/);
	assert.match(folded.service, /async fn search_ignores_spelling_variants\(\)/);
	assert.doesNotMatch(folded.service, /search_does_not_fold/);
	assert.match(
		folded.screen,
		/list: \{\n\t\tcolumns: \{\n\t\t\ttitle: \{ searchFold: true \},\n\t\t\tcode: \{ searchFold: true \}\n\t\t\}\n\t\},\n/
	);

	const plain = generate([off(title), off(code), count]);
	assert.match(plain.service, /\.text_column\("title", "title"\)/);
	assert.match(plain.service, /\.text_column\("code", "code"\)/);
	assert.doesNotMatch(plain.service, /\.folded_text_column\(/);
	assert.match(plain.service, /async fn search_does_not_fold_spelling_variants\(\)/);
	assert.doesNotMatch(plain.service, /search_ignores_spelling_variants/);
	assert.doesNotMatch(plain.screen, /searchFold|\n\tlist: \{/);

	const mixed = generate([off(title), code]);
	assert.match(mixed.service, /\.text_column\("title", "title"\)/);
	assert.match(mixed.service, /\.folded_text_column\("code", "code"\)/);
	// 試験が書き込むのは、畳む欄。
	assert.match(mixed.service, /input\.code = "ｱ"\.to_string\(\);/);
	assert.match(mixed.screen, /columns: \{\n\t\t\tcode: \{ searchFold: true \}\n\t\t\}/);

	// 文字の欄が無ければ、試験も指定も出さない。
	const none = generate([count]);
	assert.doesNotMatch(none.service, /spelling_variants|folded_text_column\(/);
	assert.doesNotMatch(none.screen, /searchFold|\n\tlist: \{/);
});

// --- 監査に残す欄（conventions §6: 既定で値を記録しない） ---

test('監査の detail に出るのは audit: true の欄だけで、name は title: true の欄だけ', () => {
	const fields = [
		{ name: 'customerName', type: 'text', audit: true, title: true },
		{ name: 'apiToken', type: 'text' },
		{ name: 'memo', type: 'textarea' },
		{ name: 'pinCode', type: 'number' },
		{ name: 'quantity', type: 'number', audit: true },
		{ name: 'flagged', type: 'checkbox' },
		{ name: 'birthDate', type: 'date' }
	];
	const spec = normalizeSpec('orders', { fields });
	assert.deepEqual(
		spec.fields.filter((field) => field.audit).map((field) => field.name),
		['customerName', 'quantity']
	);
	assert.equal(spec.titleField.name, 'customerName');

	const service = serviceRs(spec);
	// 許可リストは 1 か所（`order_audit_fields`）で、書いてあるのは audit: true の欄だけ。
	const allowList = service.match(
		/fn order_audit_fields\(order: &Order\)[^{]*\{([\s\S]*?)\n\}\n/
	)[1];
	assert.deepEqual(
		[...allowList.matchAll(/"(\w+)": order\.(\w+),/g)].map((m) => [m[1], m[2]]),
		[
			['customerName', 'customer_name'],
			['quantity', 'quantity']
		]
	);
	// 作成・更新・削除の 3 つとも、その許可リストだけから作る（行の全体を diff に渡さない）。
	assert.equal(service.match(/order_audit_fields\(/g).length, 1 + 4);
	assert.doesNotMatch(service, /serde_json::to_value\((before|after)\)/);
	for (const detail of ['create', 'update', 'delete'])
		assert.match(
			service,
			new RegExp(
				`pub fn order_${detail}_detail\\([^{]*\\{[\\s\\S]*?order_audit_fields[\\s\\S]*?"name": (order|after)\\.customer_name, "changes": changes`
			)
		);
	// 生成した Rust のテストが、監査対象外の値が 3 つの detail に出ないことを確かめる。
	assert.match(service, /fn audit_details_hold_only_the_fields_marked_for_audit\(\)/);
	assert.match(service, /let audited: \[&str; 2\] = \["customerName", "quantity"\];/);
	for (const hidden of ['api_token', 'memo'])
		for (const side of ['before', 'after'])
			assert.ok(service.includes(`"\\"audit-${side}-${hidden}\\"",`), `${side} ${hidden}`);
	assert.ok(!service.includes('"\\"audit-before-customer_name\\"",'), 'title の値は name に出る');

	// 何も付けなければ、値は 1 つも残らない（name も入れない）。
	const bare = normalizeSpec('orders', {
		fields: fields.map(({ name, type }) => ({ name, type }))
	});
	assert.equal(bare.titleField, null);
	const bareService = serviceRs(bare);
	assert.match(bareService, /let _ = order;\n {4}serde_json::json!\(\{\}\)/);
	assert.doesNotMatch(bareService, /"name": /);
	assert.match(bareService, /let audited: \[&str; 0\] = \[\];/);
	assert.match(bareService, /order_create_detail\(&before\), None::<&str>\)/);

	// title は text の欄に 1 つだけ。audit・title は真偽値。
	assert.throws(withField({ name: 'memo', type: 'textarea', title: true }), /title は text/);
	assert.throws(withField({ name: 'count', type: 'number', title: true }), /title は text/);
	assert.throws(withField({ name: 'note', type: 'text', audit: 'yes' }), /audit は true か false/);
	assert.throws(
		() =>
			normalizeSpec('orders', {
				fields: [
					{ name: 'code', type: 'text', title: true },
					{ name: 'label', type: 'text', title: true }
				]
			}),
		/"title" を付けられる欄は 1 つだけ/
	);
	// フィールド定義を渡さないときの既定（name だけ）は、生成器が決めた表示名なので残す。
	const fallback = normalizeSpec('orders');
	assert.equal(fallback.titleField.name, 'name');
	assert.equal(fallback.fields[0].audit, true);
});

// --- PostgreSQL の識別子の長さ ---

test('変換後のテーブル名・列名が 63 バイトを超えたら断る（PostgreSQL は黙って切り詰める）', () => {
	const fields = [{ name: 'note', type: 'text' }];
	assert.equal(MAX_IDENTIFIER_BYTES, 63);
	assert.equal(normalizeSpec('a'.repeat(63), { fields }).name.length, 63);
	assert.throws(() => normalizeSpec('a'.repeat(64), { fields }), /64 バイト.*上限（63 バイト）/);
	// 列名は snake_case にした後の長さで見る（camelCase の 62 文字が 64 バイトになる）。
	const camel = `${'a'.repeat(20)}B${'c'.repeat(20)}D${'e'.repeat(20)}`;
	assert.equal(camel.length, 62);
	assert.throws(withField({ name: camel, type: 'text' }), /64 バイト.*上限（63 バイト）/);
	const fits = normalizeSpec('orders', { fields: [{ name: camel.slice(0, 61), type: 'text' }] });
	assert.equal(fits.fields[0].column.length, 63);
	// 先頭 63 バイトが同じ 2 つの列（再レビューで通っていた定義）。
	assert.throws(
		() =>
			normalizeSpec('orders', {
				fields: [
					{ name: `${'a'.repeat(69)}x`, type: 'text' },
					{ name: `${'a'.repeat(69)}y`, type: 'text' }
				]
			}),
		/fields\[0\]\.name.*70 バイト/
	);
});

// --- 生成する名前どうしの衝突 ---

test('コンパイルできない Rust・TypeScript になる名前の重なりは、生成前に断る', () => {
	const fields = [{ name: 'note', type: 'text' }];
	// 行の型とサービスの型がどちらも ProductsService。
	assert.throws(
		() => normalizeSpec('products', { singular: 'products_service', fields }),
		/"ProductsService" が重なります（行の型 と サービスの型）/
	);
	assert.equal(normalizeSpec('products', { singular: 'product', fields }).rowType, 'Product');
	// 生成したコードが import・定義する型、prelude のトレイト（隠すと `.clone()` が解決できない）。
	for (const singular of ['write_state', 'delete_query', 'api_error', 'clone', 'serialize'])
		assert.throws(
			() => normalizeSpec('orders', { singular, fields }),
			/生成したコードが使う型と重なります/,
			`singular: ${singular}`
		);
	// リソース名・単数形が、生成した関数の呼ぶ関数やクレートを隠す。
	for (const name of ['get', 'post', 'middleware', 'record_write'])
		assert.throws(() => normalizeSpec(name, { fields }), /変数名と重なります/, name);
	assert.throws(() => normalizeSpec('logs', { singular: 'record_ok', fields }), /変数名と重なり/);
	for (const name of ['sqlx', 'serde_json', 'chrono'])
		assert.throws(() => normalizeSpec(name, { fields }), /クレートの名前と重なります/, name);
	// 検証の定数: text の code（max つき）と number の codeLen（max つき）は、どちらも MAX_CODE_LEN。
	assert.throws(
		() =>
			normalizeSpec('orders', {
				fields: [
					{ name: 'code', type: 'text', max: 8 },
					{ name: 'codeLen', type: 'number', max: 8 }
				]
			}),
		/"MAX_CODE_LEN" が重なります（欄 "code" と 欄 "codeLen"）/
	);
	assert.throws(
		withField({ name: 'safeInteger', type: 'number', max: 8 }),
		/"MAX_SAFE_INTEGER" が重なります/
	);
	// TypeScript: `define` だと定義の名前が import の defineResource と重なる。
	assert.throws(() => normalizeSpec('define', { fields }), /"defineResource" が重なります/);
});

test('Object.prototype の名前の欄（constructor など）でも、テストの値は自前のものを使う', () => {
	const spec = normalizeSpec('orders', {
		fields: [
			{ name: 'constructor', type: 'number', required: true },
			{ name: 'toString', type: 'text' },
			{ name: 'valueOf', type: 'checkbox' },
			{ name: 'hasOwnProperty', type: 'date' }
		]
	});
	const rest = restRs(spec);
	// 作成の本文と、更新の本文（最初の text の欄 toString だけを書き換える）。
	assert.ok(
		rest.includes(
			'json!({ "constructor": 1, "toString": "Sample", "valueOf": false, "hasOwnProperty": "2031-02-03" })'
		)
	);
	assert.ok(
		rest.includes(
			'json!({ "constructor": 1, "toString": "Changed", "valueOf": false, "hasOwnProperty": "2031-02-03" })'
		)
	);
	assert.doesNotMatch(rest, /function |\[native code\]/);
	assert.doesNotMatch(serviceRs(spec), /function |\[native code\]/);
});

// --- フォームとサービスの検証をそろえる ---

test('文字数・日付・整数の範囲は、フォーム（@banto/forms）と同じ意味で Rust 側も見る', () => {
	const spec = normalizeSpec('orders', {
		fields: [
			{ name: 'code', type: 'text', max: 1 },
			{ name: 'quantity', type: 'number', required: true },
			{ name: 'weight', type: 'number', min: 0 },
			{ name: 'dueDate', type: 'date' }
		]
	});
	const service = serviceRs(spec);
	const schema = resourceTs(spec);

	// 文字数: フォームは `str.trim().length`（UTF-16 の単位）。「𠮷」は 2。
	assert.match(service, /trimmed\.encode_utf16\(\)\.count\(\) > MAX_CODE_LEN/);
	assert.doesNotMatch(service, /chars\(\)\.count\(\)/);
	assert.equal('𠮷'.trim().length, 2);

	// 日付: 形だけでなく実在日（フォームの isIsoDate と同じ判定の banto_core::datetime）。
	assert.match(service, /if !banto_core::datetime::is_iso_date\(value\)/);
	assert.doesNotMatch(service, /\nfn is_iso_date/);
	// 生成したテストの「検証で落ちる入力」も、形は合っているが実在しない日。
	assert.match(
		serviceRs(normalizeSpec('orders', { fields: [{ name: 'dueDate', type: 'date' }] })),
		/input\.due_date = Some\("2031-02-30"\.to_string\(\)\);/
	);

	// 整数: 書かなかった側も ±(2^53−1)。Rust の定数とフォームの min/max が同じ値。
	assert.equal(spec.fields[1].min, Number.MIN_SAFE_INTEGER);
	assert.equal(spec.fields[1].max, Number.MAX_SAFE_INTEGER);
	assert.match(service, /const MIN_SAFE_INTEGER: i64 = -9_007_199_254_740_991;/);
	assert.match(service, /const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;/);
	assert.equal(-9_007_199_254_740_991, Number.MIN_SAFE_INTEGER);
	assert.equal(9_007_199_254_740_991, Number.MAX_SAFE_INTEGER);
	assert.match(service, /let value = input\.quantity;\s+if value < MIN_SAFE_INTEGER \{/);
	assert.match(service, /else if value > MAX_SAFE_INTEGER \{/);
	// 生成したテストは、上限の 1 つ上（2^53）が検証で落ちることを確かめる。
	assert.match(service, /input\.quantity = 9007199254740992;/);
	assert.match(service, /const MIN_WEIGHT: i64 = 0;/);
	assert.match(service, /if value < MIN_WEIGHT \{[\s\S]*?else if value > MAX_SAFE_INTEGER \{/);
	assert.match(
		schema,
		/name: 'quantity',[\s\S]*?min: Number\.MIN_SAFE_INTEGER,\n\t\t\tmax: Number\.MAX_SAFE_INTEGER,/
	);
	assert.match(schema, /name: 'weight',[\s\S]*?min: 0,\n\t\t\tmax: Number\.MAX_SAFE_INTEGER,/);
	// 範囲の外の min・max は断る（丸められた値が定数になるのを防ぐ）。
	assert.throws(
		withField({ name: 'count', type: 'number', max: 2 ** 53 }),
		/9007199254740991 の整数/
	);
	assert.throws(withField({ name: 'count', type: 'number', min: -(2 ** 53) }), /の整数で書いて/);
	assert.throws(withField({ name: 'count', type: 'number', max: 1.5 }), /の整数で書いて/);
	assert.equal(
		normalizeSpec('orders', { fields: [{ name: 'count', type: 'number', max: 2 ** 53 - 1 }] })
			.fields[0].max,
		Number.MAX_SAFE_INTEGER
	);
});

// --- アンカーへの差し込み ---

test('insertAtAnchor: before はアンカーの直前に、字下げごと差し込む', () => {
	const problems = [];
	const out = insertAtAnchor(
		'a\n    // [banto:add-resource:x]\nb\n',
		{ file: 'f', slot: 'x', text: '    one\n    two' },
		problems
	);
	assert.equal(out, 'a\n    one\n    two\n    // [banto:add-resource:x]\nb\n');
	assert.deepEqual(problems, []);
});

test('insertAtAnchor: listAfter は後ろに要素が続くときだけ末尾にカンマを足す', () => {
	const problems = [];
	const empty = insertAtAnchor(
		'[\n\t// [banto:add-resource:x]\n]);\n',
		{ file: 'f', slot: 'x', mode: 'listAfter', text: "\t'a',\n\t'b'" },
		problems
	);
	assert.equal(empty, "[\n\t// [banto:add-resource:x]\n\t'a',\n\t'b'\n]);\n");
	const followed = insertAtAnchor(
		"[\n\t// [banto:add-resource:x]\n\t'z'\n]\n",
		{ file: 'f', slot: 'x', mode: 'listAfter', text: "\t'a'" },
		problems
	);
	assert.equal(followed, "[\n\t// [banto:add-resource:x]\n\t'a',\n\t'z'\n]\n");
	assert.deepEqual(problems, []);
});

test('insertAtAnchor: アンカーが無い・2 つあるときは内容を変えず、理由を残す', () => {
	const problems = [];
	const none = 'a\nb\n';
	assert.equal(insertAtAnchor(none, { file: 'f.rs', slot: 'x', text: 't' }, problems), none);
	const twice = '// [banto:add-resource:x]\n// [banto:add-resource:x]\n';
	assert.equal(insertAtAnchor(twice, { file: 'g.rs', slot: 'x', text: 't' }, problems), twice);
	assert.equal(problems.length, 2);
	assert.match(problems[0], /f\.rs: アンカー .* が見つかりません/);
	assert.match(problems[1], /g\.rs: アンカー .* が 2 か所/);
});

test('insertAtAnchor: CRLF のファイルは CRLF のまま返す', () => {
	const out = insertAtAnchor(
		'a\r\n// [banto:add-resource:x]\r\n',
		{ file: 'f', slot: 'x', text: 'one\ntwo' },
		[]
	);
	assert.equal(out, 'a\r\none\r\ntwo\r\n// [banto:add-resource:x]\r\n');
});

// --- テンプレートのコピーへの生成 ---

test('テンプレートのコピーに生成し、2 つ目のリソースも続けて足せる', () => {
	withCopy((dir) => {
		const number = migrationNumber(dir, 1);
		const plan = planAddResource(dir, 'orders', ORDERS);
		assert.deepEqual(
			plan.created.map(({ file }) => file),
			[
				`${APP}/core/migrations-sqlite/${number}_orders.sql`,
				`${APP}/core/migrations-postgres/${number}_orders.sql`,
				`${APP}/core/src/orders.rs`,
				`${APP}/core/src/rest/orders.rs`,
				`${APP}/src/lib/banto/resources/orders.ts`,
				`${APP}/src/routes/(app)/orders/+page.svelte`,
				`${APP}/src/routes/(app)/orders/[id]/+page.svelte`,
				`${APP}/src/routes/(app)/orders/new/+page.svelte`
			]
		);
		assert.deepEqual(
			plan.edited.map(({ file }) => file).sort(),
			[
				`${APP}/core/src/lib.rs`,
				`${APP}/core/src/resources.rs`,
				`${APP}/core/src/rest/mod.rs`,
				`${APP}/messages/en.json`,
				`${APP}/messages/ja.json`,
				`${APP}/src-tauri/src/lib.rs`,
				`${APP}/src-tauri/src/tests.rs`,
				`${APP}/src/lib/banto/resources/index.ts`,
				'scripts/verify-architecture.mjs'
			].sort()
		);
		// 計画しただけでは何も書かない。
		assert.equal(fs.existsSync(path.join(dir, `${APP}/core/src/orders.rs`)), false);

		applyPlan(dir, plan);

		// 両方言の migration は同じ名前で、型だけが違う（conventions §11）。
		const sqlite = read(dir, `${APP}/core/migrations-sqlite/${number}_orders.sql`);
		const postgres = read(dir, `${APP}/core/migrations-postgres/${number}_orders.sql`);
		assert.match(sqlite, /id INTEGER PRIMARY KEY AUTOINCREMENT/);
		assert.match(sqlite, /shipped INTEGER NOT NULL DEFAULT 0/);
		assert.match(sqlite, /weight INTEGER,/);
		assert.match(sqlite, /version INTEGER NOT NULL DEFAULT 1/);
		assert.match(postgres, /id BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY/);
		assert.match(postgres, /shipped BOOLEAN NOT NULL DEFAULT FALSE/);
		assert.match(postgres, /quantity BIGINT NOT NULL/);
		assert.match(postgres, /version BIGINT NOT NULL DEFAULT 1/);

		// 両経路: REST は RoleGuard、Tauri は require_role で同じ床（editor）。denied のテストも両方に。
		const rest = read(dir, `${APP}/core/src/rest/orders.rs`);
		assert.match(rest, /min: Role::Editor/);
		assert.match(rest, /recorded_as_denied/);
		const tauri = read(dir, `${APP}/src-tauri/src/lib.rs`);
		for (const verb of ['list', 'get', 'create', 'update', 'delete'])
			assert.match(tauri, new RegExp(`#\\[tauri::command\\]\\nasync fn orders_${verb}\\(`));
		assert.match(tauri, /require_role\(state, Role::Editor, "orders"\)/);
		const tauriTests = read(dir, `${APP}/src-tauri/src/tests.rs`);
		assert.match(tauriTests, /async fn orders_viewer_writes_are_forbidden_and_recorded_as_denied/);
		assert.match(
			tauriTests,
			/async fn a_pending_password_change_is_refused_by_the_orders_commands\(\) \{\n/
		);
		assert.match(tauri, /\n {12}orders_delete,\n {12}\/\/ \[banto:add-resource:tauri-handlers\]/);

		const restMod = read(dir, `${APP}/core/src/rest/mod.rs`);
		assert.match(restMod, /\/\/! \| DELETE \| `\/api\/orders\/\{id\}` \| - \| 204 \(editor\+\) \|/);
		assert.match(restMod, /\nmod orders;\n\/\/ \[banto:add-resource:rest-mod\]/);
		assert.match(restMod, /\.merge\(orders::orders_router\(/);
		assert.match(read(dir, `${APP}/core/src/lib.rs`), /\npub mod orders;\n/);
		assert.match(
			read(dir, `${APP}/core/src/resources.rs`),
			/pub orders: crate::orders::OrdersService,/
		);

		// verify-architecture の分類（片方の経路だけに足すと CI が落ちる仕組み）にも足す。
		const verify = read(dir, 'scripts/verify-architecture.mjs');
		assert.match(
			verify,
			/\{ tauri: 'orders_delete', rest: 'DELETE \/api\/orders\/\{id\}', role: 'Editor' \},\n/
		);
		assert.match(verify, /'orders_get',\n\t\t'orders_list',\n/);
		assert.match(verify, /'GET \/api\/orders\/\{id\}',\n\t\t'POST \/api\/orders\/list',\n/);

		// フロント: 定義・登録・メッセージ（ja・en）。ナビは定義の nav から導かれる。
		const index = read(dir, `${APP}/src/lib/banto/resources/index.ts`);
		assert.match(index, /import \{ ordersResource \} from '\.\/orders';/);
		assert.match(index, /resources\.push\(ordersResource\);/);
		const definition = read(dir, `${APP}/src/lib/banto/resources/orders.ts`);
		assert.match(definition, /name: 'orders',\n\tpath: '\/orders',/);
		assert.match(definition, /label: \(\) => m\['nav\.orders'\]\(\)/);
		// #1359: 複製は有効で生成し、`new` ページは `?from=` を渡して作り直す。
		assert.match(definition, /\n\tduplicate: true,\n/);
		const newPage = read(dir, `${APP}/src/routes/(app)/orders/new/+page.svelte`);
		assert.match(newPage, /page\.url\.searchParams\.get\('from'\)/);
		assert.match(newPage, /\{#key from\}[^]*copyFrom=\{from\}[^]*\{\/key\}/);
		for (const locale of ['ja', 'en']) {
			const messages = JSON.parse(read(dir, `${APP}/messages/${locale}.json`));
			assert.equal(messages['nav.orders'], locale === 'ja' ? '注文' : 'Orders');
			assert.equal(messages['orders.resourceLabel'], locale === 'ja' ? '注文' : 'Orders');
			assert.equal(messages['orders.fieldCustomerName'], 'Customer Name');
			assert.ok(messages['orders.fieldUpdatedAt']);
		}

		// 同じ名前でもう一度は、既にあるファイルを見つけて止まる。
		assert.throws(() => planAddResource(dir, 'orders', ORDERS), /既にあります/);
		// テンプレートに既にある名前（Tauri 側の関数・モジュール・AppResources の欄・定義）と
		// 重なるときも、理由を並べて止まる。
		assert.throws(
			() => planAddResource(dir, 'orders', ORDERS),
			(err) =>
				/生成する関数と同じ名前が既にあります（[^）]*orders_create_body/.test(err.message) &&
				/core\/src\/lib\.rs: モジュールか import の名前 `orders`/.test(err.message) &&
				/`AppResources` に `orders` の欄が既にあります/.test(err.message) &&
				/`ordersResource` が既にあります/.test(err.message)
		);

		// アンカーは残っているので、次のリソースを続けて足せる（番号は次へ）。
		const second = planAddResource(dir, 'invoices');
		assert.equal(
			second.created[0].file,
			`${APP}/core/migrations-sqlite/${migrationNumber(dir, 1)}_invoices.sql`
		);
		applyPlan(dir, second);
		const verifyAfter = read(dir, 'scripts/verify-architecture.mjs');
		assert.match(verifyAfter, /'invoices_get',\n\t\t'invoices_list',\n\t\t'orders_get',/);
		assert.match(
			read(dir, `${APP}/core/src/resources.rs`),
			/pub orders: [^\n]+\n {4}pub invoices: [^\n]+\n {4}\/\/ \[banto:add-resource:resource-fields\]/
		);
	});
});

test('machineTokens は真偽値だけで、既定は無効', () => {
	const fields = ORDERS.fields;
	assert.equal(normalizeSpec('orders', ORDERS).machineTokens, false);
	assert.equal(normalizeSpec('orders', { fields, machineTokens: true }).machineTokens, true);
	for (const bad of ['true', 1, null, {}])
		assert.throws(
			() => normalizeSpec('orders', { fields, machineTokens: bad }),
			/"machineTokens" は true か false で書いてください。/,
			JSON.stringify(bad)
		);
	// 有効のときだけ import する型と、行の型の名前が重なる。
	assert.equal(normalizeSpec('machine_accesses', { fields }).rowType, 'MachineAccess');
	assert.throws(
		() => normalizeSpec('machine_accesses', { fields, machineTokens: true }),
		/"MachineAccess" は生成したコードが使う型と重なります/
	);
	// 有効のときだけ使う引数・関数の名前と、リソース名が重なる（無効なら今までどおり使える）。
	for (const name of ['tokens', 'require_auth_or_machine']) {
		assert.equal(normalizeSpec(name, { fields }).name, name);
		assert.throws(
			() => normalizeSpec(name, { fields, machineTokens: true }),
			/"machineTokens": true で生成するコードの変数名と重なります/,
			name
		);
	}
});

test('machineTokens は REST の生成物と router の差し込みだけを変え、無効なら何も変えない', () => {
	withCopy((dir) => {
		const contents = (plan) =>
			new Map([...plan.created, ...plan.edited].map(({ file, content }) => [file, content]));
		const plain = contents(planAddResource(dir, 'orders', ORDERS));
		const off = contents(planAddResource(dir, 'orders', { ...ORDERS, machineTokens: false }));
		assert.deepEqual(off, plain);
		const rest = `${APP}/core/src/rest/orders.rs`;
		const restMod = `${APP}/core/src/rest/mod.rs`;
		assert.doesNotMatch(plain.get(rest), /machine|MACHINE|bmt_/i);
		assert.match(plain.get(rest), /use banto_server::\{require_auth, ApiError, AuthState\};/);

		const on = contents(planAddResource(dir, 'orders', { ...ORDERS, machineTokens: true }));
		assert.deepEqual(
			[...on.keys()].filter((file) => on.get(file) !== plain.get(file)).sort(),
			[restMod, rest].sort()
		);
		assert.match(
			on.get(rest),
			new RegExp(
				[
					'const MACHINE_ROUTES: &\\[\\(&str, &str\\)\\] = &\\[',
					'    \\("GET", "/api/orders/\\{id\\}"\\),',
					'    \\("PUT", "/api/orders/\\{id\\}"\\),',
					'    \\("DELETE", "/api/orders/\\{id\\}"\\),',
					'    \\("POST", "/api/orders"\\),',
					'    \\("POST", "/api/orders/list"\\),',
					'\\];'
				].join('\n')
			)
		);
		// read と write の両方の router が、許可表つきの認証を使う。
		assert.equal(on.get(rest).match(/routes: MACHINE_ROUTES,/g).length, 2);
		assert.doesNotMatch(on.get(rest), /from_fn_with_state\(auth, require_auth\)/);
		// items のファイルには依存しない（display プリセットで消える）。
		assert.doesNotMatch(on.get(rest), /items/);
		assert.match(
			on.get(restMod),
			/MachineTokens::from_env\(\n\s*&crate::settings::SettingsService::new\(resources\.db\(\)\.clone\(\)\),/
		);
	});
});

test('machineTokens が有効なリソースと無効なリソースは同居できる', () => {
	withCopy((dir) => {
		applyPlan(dir, planAddResource(dir, 'orders', ORDERS));
		applyPlan(dir, planAddResource(dir, 'sensors', { ...ORDERS, machineTokens: true }));
		const restMod = read(dir, `${APP}/core/src/rest/mod.rs`);
		assert.match(restMod, /orders::orders_router\(\s*resources\.orders\.clone\(\),\s*audit\.clone/);
		assert.match(
			restMod,
			/sensors::sensors_router\(\s*resources\.sensors\.clone\(\),\s*banto_server::routes::machine_tokens::MachineTokens::from_env/
		);
		assert.doesNotMatch(read(dir, `${APP}/core/src/rest/orders.rs`), /MACHINE_ROUTES/);
		assert.match(read(dir, `${APP}/core/src/rest/sensors.rs`), /MACHINE_ROUTES/);
	});
});

test('trash は真偽値だけで、既定は無効', () => {
	const fields = ORDERS.fields;
	assert.equal(normalizeSpec('orders', ORDERS).trash, false);
	assert.equal(normalizeSpec('orders', { fields, trash: false }).trash, false);
	assert.equal(normalizeSpec('orders', { fields, trash: true }).trash, true);
	for (const bad of ['true', 1, null, {}])
		assert.throws(
			() => normalizeSpec('orders', { fields, trash: bad }),
			/"trash" は true か false で書いてください。/,
			JSON.stringify(bad)
		);
	// machineTokens とは別々に効く。
	const both = normalizeSpec('orders', { fields, trash: true, machineTokens: true });
	assert.deepEqual([both.trash, both.machineTokens], [true, true]);
});

test('trash のときだけ使う名前との重なりは、有効のときだけ断る', () => {
	const fields = [{ name: 'note', type: 'text' }];
	// 有効のときだけ import・定義する型と、行の型の名前が重なる（無効なら今までどおり使える）。
	for (const [name, type] of [
		['restore_results', 'RestoreResult'],
		['restore_requests', 'RestoreRequest'],
		['delete_results', 'DeleteResult'],
		['trash_entries', 'TrashEntry'],
		['trashed_rows', 'TrashedRow']
	]) {
		const singular = name === 'trash_entries' ? { singular: 'trash_entry' } : {};
		assert.equal(normalizeSpec(name, { ...singular, fields }).rowType, type);
		assert.throws(
			() => normalizeSpec(name, { ...singular, fields, trash: true }),
			new RegExp(`"${type}" は生成したコードが使う型と重なります`),
			name
		);
	}
	// 行の型から導く `Deleted<行の型>` が、サービスの型と同じ名前になる。
	const clash = { singular: 'foos_service', fields };
	assert.equal(normalizeSpec('deleted_foos', clash).serviceType, 'DeletedFoosService');
	assert.throws(
		() => normalizeSpec('deleted_foos', { ...clash, trash: true }),
		/"DeletedFoosService" が重なります（サービスの型 と 削除の結果の型）/
	);
	// 有効のときだけ持つ定数と、欄から導く定数が重なる。
	for (const [field, constant] of [
		[{ name: 'restoreRows', type: 'number', max: 8 }, 'MAX_RESTORE_ROWS'],
		[{ name: 'restoreAuditIds', type: 'text', max: 8 }, null]
	]) {
		const spec = { fields: [...fields, field] };
		assert.equal(normalizeSpec('orders', spec).trash, false);
		if (constant === null)
			assert.equal(normalizeSpec('orders', { ...spec, trash: true }).trash, true);
		else
			assert.throws(
				() => normalizeSpec('orders', { ...spec, trash: true }),
				new RegExp(`"${constant}" が重なります`)
			);
	}
	// ごみ箱のコードは単数形・リソース名を局所変数に使わないので、その変数と同じ名前でも通る。
	for (const singular of ['removed', 'row', 'trash_id', 'deleted', 'restored'])
		assert.equal(normalizeSpec('orders', { singular, fields, trash: true }).singular, singular);
});

test('trash は無効なら何も変えず、有効ならサービス・REST・Tauri・対応表・定義を変える', () => {
	withCopy((dir) => {
		const contents = (plan) =>
			new Map([...plan.created, ...plan.edited].map(({ file, content }) => [file, content]));
		const plain = contents(planAddResource(dir, 'orders', ORDERS));
		const off = contents(planAddResource(dir, 'orders', { ...ORDERS, trash: false }));
		assert.deepEqual(off, plain);
		const service = `${APP}/core/src/orders.rs`;
		const rest = `${APP}/core/src/rest/orders.rs`;
		const restMod = `${APP}/core/src/rest/mod.rs`;
		const resources = `${APP}/core/src/resources.rs`;
		const tauriLib = `${APP}/src-tauri/src/lib.rs`;
		const tauriTests = `${APP}/src-tauri/src/tests.rs`;
		const definition = `${APP}/src/lib/banto/resources/orders.ts`;
		assert.doesNotMatch(plain.get(service), /trash|restore/i);
		assert.doesNotMatch(plain.get(rest), /trash|restore/i);
		assert.doesNotMatch(plain.get(definition), /trash/);

		const on = contents(planAddResource(dir, 'orders', { ...ORDERS, trash: true }));
		assert.deepEqual(
			[...on.keys()].filter((file) => on.get(file) !== plain.get(file)).sort(),
			[
				service,
				rest,
				restMod,
				resources,
				tauriLib,
				tauriTests,
				definition,
				'scripts/verify-architecture.mjs'
			].sort()
		);

		// サービス: 写しは DELETE が返した行から、削除と同じトランザクションで入れる（両方言）。
		const svc = on.get(service);
		assert.match(svc, /pub fn with_trash\(mut self\) -> Self/);
		assert.match(svc, /pub fn uses_trash\(&self\) -> bool/);
		assert.match(svc, /pub async fn delete_as\(/);
		assert.match(svc, /pub async fn restore\(&self, trash_ids: &\[i64\]\)/);
		assert.match(svc, /put_on_sqlite\(&mut tx, RESOURCE, deleted_by, &entries\)/);
		assert.match(svc, /put_on_postgres\(&mut tx, RESOURCE, deleted_by, &entries\)/);
		assert.match(svc, /take_on_sqlite, sql, trash_ids\)/);
		assert.match(svc, /take_on_postgres,\n/);
		// 今までの形の削除は残り、delete_as を呼ぶ。
		assert.match(
			svc,
			/pub async fn delete_returning_previous\(\s*&self,\s*id: i64,\s*expected_version: Option<i64>,\s*\) -> Result<Order, BantoError> \{\s*self\.delete_as\(id, expected_version, None\)/
		);
		// 戻す INSERT は id・version まで含む全部の列（ORDERS は 8 欄 + id・updated_at・version）。
		const insert = svc.match(/"INSERT INTO orders \(id, ([^)]*)\) VALUES \(([^)]*)\)"/);
		assert.ok(insert, '戻す INSERT が無い');
		assert.match(insert[1], /^customer_name, .*, updated_at, version$/);
		assert.equal(insert[2].split(', ').length, ORDERS.fields.length + 3);
		// 一覧に出す名前は title: true の欄。
		assert.match(svc, /title: row\.customer_name\.clone\(\),/);
		// items のファイルには依存しない（display プリセットで消える）。
		for (const file of [service, rest]) assert.doesNotMatch(on.get(file), /items/);

		// REST: 削除は 204 のままヘッダーを足し、戻す口は書き込みの router に入る。
		assert.match(on.get(rest), /crate::trash_wiring::TRASH_ID_HEADER/);
		assert.match(on.get(rest), /\.delete_as\(id, query\.version, Some\(&actor\.username\)\)/);
		assert.match(on.get(rest), /\.route\("\/api\/orders\/restore", post\(orders_restore\)\)/);
		assert.doesNotMatch(on.get(rest), /MACHINE_ROUTES/);
		assert.match(on.get(restMod), /\| POST {3}\| `\/api\/orders\/restore` \| `\{ trashIds \}` \|/);

		// 差し込み: with_trash()、trash_users の 1 行、Tauri のコマンドと登録、対応表、定義。
		assert.match(
			on.get(resources),
			/orders: crate::orders::OrdersService::new\(db\.clone\(\)\)\n\s+\.with_events\(events\.clone\(\)\)\n\s+\.with_trash\(\),/
		);
		assert.match(
			on.get(resources),
			/\("orders", self\.orders\.uses_trash\(\)\),\n\s+\/\/ \[banto:add-resource:trash-users\]/
		);
		assert.doesNotMatch(plain.get(resources), /self\.orders\.uses_trash/);
		assert.match(
			on.get(tauriLib),
			/async fn orders_restore\(\s*state: State<'_, AppState>,\s*trash_ids: Vec<i64>,/
		);
		assert.match(on.get(tauriLib), /\n {12}orders_restore,\n/);
		assert.match(
			on.get(tauriLib),
			/-> Result<Option<admin_template_core::orders::DeleteResult>, BantoError>/
		);
		assert.match(on.get(tauriTests), /orders_restore_body\(&state, vec!\[1\]\)/);
		assert.match(
			on.get('scripts/verify-architecture.mjs'),
			/\{ tauri: 'orders_restore', rest: 'POST \/api\/orders\/restore', role: 'Editor' \},?\n/
		);
		assert.match(on.get(definition), /\n\ttrash: true,\n/);

		// title の欄が無いリソースは、行の id を一覧の名前にする。
		const untitled = { fields: [{ name: 'note', type: 'text' }], trash: true };
		assert.match(
			contents(planAddResource(dir, 'notes', untitled)).get(`${APP}/core/src/notes.rs`),
			/title: row\.id\.to_string\(\),/
		);

		// trash-users のアンカーが無いテンプレートでも、trash を使わないリソースは今までどおり生成できる。
		const full = path.join(dir, resources);
		fs.writeFileSync(
			full,
			fs.readFileSync(full, 'utf8').replace('[banto:add-resource:trash-users]', '[removed]')
		);
		assert.deepEqual(
			contents(planAddResource(dir, 'orders', ORDERS)).get(service),
			plain.get(service)
		);
		assert.throws(
			() => planAddResource(dir, 'orders', { ...ORDERS, trash: true }),
			/resources\.rs: アンカー .*trash-users.* が見つかりません/
		);
	});
});

test('trash と machineTokens は併用でき、有効なリソースと無効なリソースは同居できる', () => {
	withCopy((dir) => {
		applyPlan(dir, planAddResource(dir, 'orders', ORDERS));
		applyPlan(dir, planAddResource(dir, 'memos', { ...ORDERS, trash: true }));
		applyPlan(dir, planAddResource(dir, 'gauges', { ...ORDERS, trash: true, machineTokens: true }));
		const resources = read(dir, `${APP}/core/src/resources.rs`);
		assert.match(
			resources,
			/\("memos", self\.memos\.uses_trash\(\)\),\n\s+\("gauges", self\.gauges\.uses_trash\(\)\),\n\s+\/\/ \[banto:add-resource:trash-users\]/
		);
		assert.doesNotMatch(resources, /"orders"/);
		assert.match(
			resources,
			/orders: crate::orders::OrdersService::new\(db\.clone\(\)\)\n\s+\.with_events\(events\.clone\(\)\),/
		);
		assert.doesNotMatch(read(dir, `${APP}/core/src/orders.rs`), /trash/i);
		assert.doesNotMatch(read(dir, `${APP}/core/src/rest/orders.rs`), /trash|restore/i);

		// 併用: 機械トークンは削除までで、戻す口は許可表に入らない（試験も出る）。
		const gauges = read(dir, `${APP}/core/src/rest/gauges.rs`);
		const routes = gauges.match(/const MACHINE_ROUTES: &\[\(&str, &str\)\] = &\[\n([\s\S]*?)\];/);
		assert.ok(routes, 'MACHINE_ROUTES が無い');
		assert.match(routes[1], /\("DELETE", "\/api\/gauges\/\{id\}"\)/);
		assert.doesNotMatch(routes[1], /restore/);
		assert.match(gauges, /\.route\("\/api\/gauges\/restore", post\(gauges_restore\)\)/);
		assert.match(gauges, /async fn a_machine_token_deletes_into_the_trash_but_cannot_restore\(\)/);
		// 機械トークンを使わないリソースには、その試験を出さない。
		const memos = read(dir, `${APP}/core/src/rest/memos.rs`);
		assert.doesNotMatch(memos, /machine|MACHINE/i);
		assert.match(
			memos,
			/async fn a_viewer_cannot_restore_and_the_refusal_is_recorded_as_denied\(\)/
		);
		assert.match(
			read(dir, `${APP}/core/src/rest/mod.rs`),
			/gauges::gauges_router\(\s*resources\.gauges\.clone\(\),\s*banto_server::routes::machine_tokens::MachineTokens::from_env/
		);
	});
});

// --- bulkEdit（#1362）: まとめて変えてよい欄 ---

test('bulkEdit は欄の名前の配列だけで、既定は無し。誤りは生成の前に断る', () => {
	const fields = ORDERS.fields;
	assert.equal(normalizeSpec('orders', ORDERS).bulkEdit, null);
	// 書いた順の欄を返す（画面はこの順に出す）。
	assert.deepEqual(
		normalizeSpec('orders', { fields, bulkEdit: ['shipped', 'quantity'] }).bulkEdit.map(
			(field) => field.name
		),
		['shipped', 'quantity']
	);
	const bad = (bulkEdit, message) =>
		assert.throws(
			() => normalizeSpec('orders', { fields, bulkEdit }),
			(error) => error instanceof AddResourceError && message.test(error.message),
			JSON.stringify(bulkEdit)
		);
	// 配列でない。
	for (const value of ['quantity', true, null, { quantity: true }, 1])
		bad(value, /"bulkEdit" は、まとめて変えてよい欄の名前の配列で書いてください/);
	// 空。
	bad([], /"bulkEdit" が空です/);
	// 文字列でない。
	bad(['quantity', 1], /bulkEdit\[1\] は欄の名前（文字列）で書いてください（今の値: 1）/);
	bad([{ name: 'quantity' }], /bulkEdit\[0\] は欄の名前（文字列）/);
	bad([null], /bulkEdit\[0\] は欄の名前（文字列）/);
	// 重複。
	bad(['quantity', 'shipped', 'quantity'], /"bulkEdit" に "quantity" が 2 回あります/);
	// 無い欄（列名で書いた・綴りの誤り）。
	bad(
		['customer_name'],
		/bulkEdit\[0\] の "customer_name" は "fields" にありません（書ける名前: customerName, /
	);
	bad(['shipped', 'qty'], /bulkEdit\[1\] の "qty" は "fields" にありません/);
	// 使えない欄: 生成器が必ず付ける固定の列（画面の assertBulkEdit は readonly の updatedAt を断る）。
	for (const name of ['id', 'updatedAt', 'version'])
		bad([name], new RegExp(`bulkEdit\\[0\\] の "${name}" は生成器が必ず付ける欄`));
	// 値が 1 つしか無い必須の number。任意なら「空にする」があるので通る。
	const single = (required) => ({
		fields: [{ name: 'level', type: 'number', required, min: 3, max: 3 }],
		bulkEdit: ['level']
	});
	assert.throws(() => normalizeSpec('orders', single(true)), /入る値が 1 つしかありません/);
	assert.equal(normalizeSpec('orders', single(false)).bulkEdit.length, 1);
	// trash・machineTokens とは別々に効く。
	const all = normalizeSpec('orders', {
		fields,
		bulkEdit: ['quantity'],
		trash: true,
		machineTokens: true
	});
	assert.deepEqual([all.bulkEdit.length, all.trash, all.machineTokens], [1, true, true]);
});

test('bulkEdit のときだけ使う名前との重なりは、指定したときだけ断る', () => {
	const fields = [{ name: 'note', type: 'text' }];
	const bulkEdit = ['note'];
	// 指定したときだけ定義する型と、行の型の名前が重なる（無ければ今までどおり使える）。
	for (const [name, type] of [
		['bulk_update_items', 'BulkUpdateItem'],
		['bulk_update_requests', 'BulkUpdateRequest'],
		['bulk_update_results', 'BulkUpdateResult'],
		['bulk_updateds', 'BulkUpdated']
	]) {
		assert.equal(normalizeSpec(name, { fields }).rowType, type);
		assert.throws(
			() => normalizeSpec(name, { fields, bulkEdit }),
			new RegExp(`"${type}" は生成したコードが使う型と重なります`),
			name
		);
	}
	// 指定したときだけ持つ定数と、欄から導く定数が重なる。
	for (const [field, constant] of [
		[{ name: 'bulkUpdateRows', type: 'number', max: 8 }, 'MAX_BULK_UPDATE_ROWS'],
		[{ name: 'bulkUpdateChunk', type: 'text', max: 8 }, null]
	]) {
		const spec = { fields: [...fields, field] };
		assert.equal(normalizeSpec('orders', spec).bulkEdit, null);
		if (constant === null)
			assert.equal(normalizeSpec('orders', { ...spec, bulkEdit }).bulkEdit.length, 1);
		else
			assert.throws(
				() => normalizeSpec('orders', { ...spec, bulkEdit }),
				new RegExp(`"${constant}" が重なります`)
			);
	}
	// 一括編集のコードは単数形・リソース名を局所変数に使わないので、その変数と同じ名前でも通る。
	for (const singular of ['row', 'entry', 'changes', 'updated', 'written', 'bulk'])
		assert.equal(normalizeSpec('orders', { singular, fields, bulkEdit }).singular, singular);
});

test('bulkEdit は無ければ何も変えず、あればサービス・REST・Tauri・対応表・定義を変える', () => {
	withCopy((dir) => {
		const contents = (plan) =>
			new Map([...plan.created, ...plan.edited].map(({ file, content }) => [file, content]));
		const plain = contents(planAddResource(dir, 'orders', ORDERS));
		const service = `${APP}/core/src/orders.rs`;
		const rest = `${APP}/core/src/rest/orders.rs`;
		const restMod = `${APP}/core/src/rest/mod.rs`;
		const tauriLib = `${APP}/src-tauri/src/lib.rs`;
		const tauriTests = `${APP}/src-tauri/src/tests.rs`;
		const definition = `${APP}/src/lib/banto/resources/orders.ts`;
		const architecture = 'scripts/verify-architecture.mjs';
		for (const file of [service, rest, definition])
			assert.doesNotMatch(plain.get(file), /bulk/i, file);
		for (const file of [restMod, tauriLib, tauriTests, architecture])
			assert.doesNotMatch(plain.get(file), /orders_bulk|orders\/bulk/, file);

		const spec = { ...ORDERS, bulkEdit: ['shipped', 'quantity', 'weight', 'dueDate'] };
		const on = contents(planAddResource(dir, 'orders', spec));
		assert.deepEqual(
			[...on.keys()].filter((file) => on.get(file) !== plain.get(file)).sort(),
			[service, rest, restMod, tauriLib, tauriTests, definition, architecture].sort()
		);
		// 足すだけ: 指定が無いときの行は、どのファイルでも全部そのまま残る。
		for (const [file, content] of on) {
			const lines = new Set(content.split('\n'));
			const missing = plain
				.get(file)
				.split('\n')
				.filter((line) => !lines.has(line));
			assert.deepEqual(missing, [], file);
		}

		// サービス: 変えてよい欄だけの型。必須の欄は null を断り、任意の欄は null（空にする）と欠落を分ける。
		const svc = on.get(service);
		const changes = svc.match(/pub struct OrderBulkChanges \{\n([\s\S]*?)\n\}/);
		assert.ok(changes, 'OrderBulkChanges が無い');
		assert.deepEqual(
			changes[1]
				.split('\n')
				.filter((line) => line.includes('pub '))
				.map((line) => line.trim()),
			[
				'pub quantity: Option<i64>,',
				'pub weight: Option<Option<i64>>,',
				'pub shipped: Option<bool>,',
				'pub due_date: Option<Option<String>>,'
			]
		);
		assert.match(
			svc,
			/#\[serde\(rename_all = "camelCase", deny_unknown_fields\)\]\npub struct OrderBulkChanges/
		);
		assert.match(
			svc,
			/#\[serde\(deny_unknown_fields\)\]\npub struct BulkUpdateItem \{\n {4}pub id: i64,\n {4}pub version: i64,\n\}/
		);
		assert.match(svc, /pub const MAX_BULK_UPDATE_ROWS: usize = 1_000;/);
		// 版は必ず比べ、行ごとに変えた後の姿を 1 件の更新と同じ関数で検証し、変わる行だけ書く。
		assert.match(svc, /check_version\(Some\(entry\.version\), row\)\?;/);
		assert.match(svc, /validate_input\(&changes\.applied_to\(row\)\)/);
		assert.match(svc, /if changes\.differs_from\(row\) \{\n\s+to_write\.push\(row\.id\);/);
		// ロックは ID の昇順（両方言）。
		assert.match(svc, /sorted\.sort_unstable_by_key\(\|entry\| entry\.id\);/);
		assert.match(svc, /select\.push\("\) ORDER BY id"\)\.push\(\$lock\);/);
		assert.match(
			svc,
			/"BEGIN ISOLATION LEVEL READ COMMITTED",\n\s+sqlx::Postgres,\n\s+" FOR UPDATE",/
		);
		// SET に入るのは指定した欄だけ（名前の欄は SQL に出ない）。
		const update = svc.match(/QueryBuilder::new\("UPDATE orders SET "\);\n([\s\S]*?)update\n/);
		assert.ok(update, '一括の UPDATE が無い');
		assert.deepEqual(
			[...update[1].matchAll(/update\.push\("(\w+) = "\)/g)].map((match) => match[1]),
			['quantity', 'weight', 'shipped', 'due_date']
		);
		// 変更の知らせは書いたときに 1 回。
		assert.match(svc, /if !updated\.changed\.is_empty\(\) \{\n\s+self\.notify_changed\(\);/);
		// 監査は書いた行ごとに、1 件の更新と同じ detail に一括の印を足す。
		assert.match(svc, /pub fn order_bulk_update_audit_rows\(/);
		assert.match(
			svc,
			/let mut detail = order_update_detail\(before, after\);\n\s+detail\["bulk"\] = bulk\.clone\(\);/
		);
		// items のファイルには依存しない（display プリセットで消える）。
		for (const file of [service, rest]) assert.doesNotMatch(on.get(file), /items::|ItemBulk/);

		// REST: 書き込みの router（editor 以上）に入り、監査はまとめて書く。
		assert.match(
			on.get(rest),
			/\.route\("\/api\/orders\/bulk-update", post\(orders_bulk_update\)\)\n\s+\.with_state\(state\)/
		);
		assert.match(
			on.get(rest),
			/banto_server::routes::record_writes\(&state\.audit, &actor, "update", "orders", rows\)/
		);
		assert.doesNotMatch(on.get(rest), /MACHINE_ROUTES/);
		assert.match(
			on.get(restMod),
			/\| POST {3}\| `\/api\/orders\/bulk-update` \| `\{ kind: "ids", items: \[\{ id, version \}\], changes: \{ quantity\?, weight\?, shipped\?, dueDate\? \} \}` \|/
		);

		// Tauri: 同じ要求を同じ関数で読み、record_writes_as で書く。登録と対応表にも入る。
		assert.match(
			on.get(tauriLib),
			/async fn orders_bulk_update\(\s*state: State<'_, AppState>,\s*request: serde_json::Value,/
		);
		assert.match(
			on.get(tauriLib),
			/let actor = require_role\(state, Role::Editor, "orders"\)\.await\?;\n\s+let request = admin_template_core::orders::BulkUpdateRequest::from_value\(request\)\?;/
		);
		assert.match(
			on.get(tauriLib),
			/banto_server::routes::record_writes_as\(\s*&state\.audit,\s*Some\(&actor\.actor\),\s*"tauri",\s*"update",\s*"orders",/
		);
		assert.match(on.get(tauriLib), /\n {12}orders_bulk_update,\n/);
		assert.match(
			on.get(tauriTests),
			/orders_bulk_update_body\(\s*&state,\s*orders_bulk_update_request\(&\[\(1, 1\)\]/
		);
		assert.match(
			on.get(architecture),
			/\{ tauri: 'orders_bulk_update', rest: 'POST \/api\/orders\/bulk-update', role: 'Editor' \},?\n/
		);
		// 定義: 書いた順（画面に出る順）。
		assert.match(
			on.get(definition),
			/\n\tbulkEdit: \['shipped', 'quantity', 'weight', 'dueDate'\],\n/
		);

		// 生成する試験: 指定外の欄・版なし・null の読み分け・1,000 行の上限。
		assert.match(
			svc,
			/"changes": \{ "quantity": 2, "weight": 2, "shipped": true, "dueDate": "2031-03-04", "customerName": "Sample" \} \}\),/
		);
		assert.match(svc, /assert_eq!\(changes\.weight, Some\(None\)\);/);
		assert.match(svc, /"quantity: null is not a value: \{result:\?\}"/);
		assert.match(svc, /async fn bulk_update_takes_exactly_the_limit_and_refuses_the_rest\(\)/);
		assert.match(
			svc,
			/async fn bulk_update_empties_a_field_on_null_and_leaves_an_absent_one_alone\(\)/
		);
		assert.match(
			on.get(rest),
			/async fn a_viewer_cannot_bulk_update_and_the_refusal_is_recorded_as_denied\(\)/
		);
		assert.doesNotMatch(on.get(rest), /a_machine_token_cannot_bulk_update/);

		// 全部の欄を指定したリソース: 「指定外の欄」の試験は、固定の列で代える。
		const every = { fields: [{ name: 'done', type: 'checkbox' }], bulkEdit: ['done'] };
		const flags = contents(planAddResource(dir, 'flags', every));
		assert.match(
			flags.get(`${APP}/core/src/rest/flags.rs`),
			/json!\(\{ "done": true, "id": 2 \}\)/
		);
		// 検証の規則が 1 つも無いので、規則の試験は出さない。
		assert.doesNotMatch(
			flags.get(`${APP}/core/src/flags.rs`),
			/bulk_update_checks_each_row_with_the_rules/
		);
	});
});

test('bulkEdit は trash・machineTokens と併用でき、機械トークンは一括更新を呼べない', () => {
	withCopy((dir) => {
		const bulkEdit = ['quantity', 'shipped'];
		applyPlan(dir, planAddResource(dir, 'orders', ORDERS));
		applyPlan(dir, planAddResource(dir, 'notes', { ...ORDERS, bulkEdit }));
		applyPlan(dir, planAddResource(dir, 'memos', { ...ORDERS, bulkEdit, trash: true }));
		applyPlan(dir, planAddResource(dir, 'sensors', { ...ORDERS, bulkEdit, machineTokens: true }));
		applyPlan(
			dir,
			planAddResource(dir, 'gauges', { ...ORDERS, bulkEdit, trash: true, machineTokens: true })
		);
		// 指定の無いリソースには何も出ない。
		assert.doesNotMatch(read(dir, `${APP}/core/src/orders.rs`), /bulk/i);
		assert.doesNotMatch(read(dir, `${APP}/core/src/rest/orders.rs`), /bulk/i);

		for (const name of ['notes', 'memos', 'sensors', 'gauges']) {
			const rest = read(dir, `${APP}/core/src/rest/${name}.rs`);
			assert.match(
				rest,
				new RegExp(`\\.route\\("/api/${name}/bulk-update", post\\(${name}_bulk_update\\)\\)`)
			);
			assert.match(read(dir, `${APP}/core/src/${name}.rs`), /pub async fn bulk_update\(/);
			assert.match(
				read(dir, `${APP}/src-tauri/src/lib.rs`),
				new RegExp(`\\n {12}${name}_bulk_update,\\n`)
			);
		}
		// 機械トークン: 一括更新は許可表に入らず、断られる試験が出る。
		for (const name of ['sensors', 'gauges']) {
			const rest = read(dir, `${APP}/core/src/rest/${name}.rs`);
			const routes = rest.match(/const MACHINE_ROUTES: &\[\(&str, &str\)\] = &\[\n([\s\S]*?)\];/);
			assert.ok(routes, 'MACHINE_ROUTES が無い');
			assert.doesNotMatch(routes[1], /bulk/);
			assert.match(rest, /async fn a_machine_token_cannot_bulk_update\(\)/);
		}
		for (const name of ['notes', 'memos'])
			assert.doesNotMatch(
				read(dir, `${APP}/core/src/rest/${name}.rs`),
				/a_machine_token_cannot_bulk_update/
			);
		// ごみ箱: ごみ箱にある行は「無い行」として 409 になる試験が出る。戻す口もそのまま。
		for (const name of ['memos', 'gauges']) {
			assert.match(
				read(dir, `${APP}/core/src/${name}.rs`),
				/for gone in \[i64::MAX, trashed\.id\]/
			);
			assert.match(
				read(dir, `${APP}/core/src/rest/${name}.rs`),
				new RegExp(`\\.route\\("/api/${name}/restore", post\\(${name}_restore\\)\\)`)
			);
			assert.match(
				read(dir, `${APP}/src/lib/banto/resources/${name}.ts`),
				/\n\ttrash: true,\n\t\/\/ #1362[\s\S]*?\n\tbulkEdit: \['quantity', 'shipped'\],\n/
			);
		}
		assert.match(read(dir, `${APP}/core/src/notes.rs`), /for gone in \[i64::MAX\]/);
		// 対応表: 5 つのリソースの行が並び、最後の要素にカンマが付かない（prettier）。
		const architecture = read(dir, 'scripts/verify-architecture.mjs');
		assert.equal(
			(architecture.match(/_bulk_update', rest: 'POST \/api\/\w+\/bulk-update'/g) ?? []).length,
			5
		);
	});
});

test('アンカーが 1 つでも欠けていれば、全部の理由を出して何も書かない', () => {
	withCopy((dir) => {
		// 2 つのファイルからアンカーを消す（1 つ目で止まらず、両方を報告すること）。
		for (const [file, slot] of [
			[`${APP}/core/src/rest/mod.rs`, 'rest-routers'],
			[`${APP}/src-tauri/src/lib.rs`, 'tauri-handlers']
		]) {
			const full = path.join(dir, file);
			const before = fs.readFileSync(full, 'utf8');
			const after = before.replace(`[banto:add-resource:${slot}]`, '[removed]');
			assert.notEqual(after, before, `${file} に ${slot} のアンカーが無い`);
			fs.writeFileSync(full, after);
		}
		const before = snapshot(dir);

		assert.throws(
			() => planAddResource(dir, 'orders', ORDERS),
			(err) => {
				assert.ok(err instanceof AddResourceError);
				assert.match(err.message, /何も書いていません/);
				assert.match(err.message, /rest\/mod\.rs: アンカー .*rest-routers.* が見つかりません/);
				assert.match(err.message, /src-tauri\/src\/lib\.rs: アンカー .*tauri-handlers/);
				return true;
			}
		);
		assert.deepEqual(snapshot(dir), before, '止まったのにファイルが変わっている');

		// CLI も同じ理由を出して 1 で終わり、何も書かない。
		const res = spawnSync(
			process.execPath,
			[path.join(dir, 'scripts/banto.mjs'), 'add', 'resource', 'orders', '--no-format'],
			{ cwd: dir, encoding: 'utf8' }
		);
		assert.equal(res.status, 1, `${res.stdout}\n${res.stderr}`);
		assert.match(res.stderr, /何も書いていません/);
		assert.deepEqual(snapshot(dir), before, 'CLI が止まったのにファイルが変わっている');
	});
});

test('CLI: --dry-run は計画だけを出し、何も書かない。既定は name だけのリソース', () => {
	withCopy((dir) => {
		const before = snapshot(dir);
		const banto = path.join(dir, 'scripts/banto.mjs');
		const dry = spawnSync(process.execPath, [banto, 'add', 'resource', 'orders', '--dry-run'], {
			cwd: dir,
			encoding: 'utf8'
		});
		assert.equal(dry.status, 0, `${dry.stdout}\n${dry.stderr}`);
		assert.match(dry.stdout, /作る予定: .*core\/src\/orders\.rs/);
		assert.match(dry.stdout, /何も書いていません/);
		assert.deepEqual(snapshot(dir), before);

		const bad = spawnSync(process.execPath, [banto, 'add', 'resource', 'Orders'], {
			cwd: dir,
			encoding: 'utf8'
		});
		assert.equal(bad.status, 1);
		assert.match(bad.stderr, /snake_case/);
		assert.deepEqual(snapshot(dir), before);

		const res = spawnSync(process.execPath, [banto, 'add', 'resource', 'orders', '--no-format'], {
			cwd: dir,
			encoding: 'utf8'
		});
		assert.equal(res.status, 0, `${res.stdout}\n${res.stderr}`);
		const service = read(dir, `${APP}/core/src/orders.rs`);
		assert.match(
			service,
			/pub struct OrderInput \{\n {4}#\[serde\(default\)\]\n {4}pub name: String,/
		);
		assert.match(service, /const MAX_NAME_LEN: usize = 80;/);
	});
});

// このテストはテンプレートそのもの（scaffold 前）にプリセットを当てる。scaffold 済みの派生アプリ
// でも ci.yml はこのファイルを流すので、本体専用の fixture が無ければ飛ばす（#1335）。
const PRISTINE = fs.existsSync(path.join(repoRoot, 'fixtures/external-consumer'));

test(
	'scaffold のどのプリセットの後でも、全部のアンカーが残っていて生成できる',
	{ skip: !PRISTINE },
	() => {
		for (const preset of ['minimal', 'standard', 'full', 'display']) {
			withCopy((dir) => {
				const res = spawnSync(
					process.execPath,
					[path.join(dir, 'scripts/scaffold.mjs'), '--preset', preset],
					{ cwd: dir, encoding: 'utf8' }
				);
				assert.equal(res.status, 0, `scaffold ${preset} が失敗:\n${res.stdout}\n${res.stderr}`);
				// display は items の migration（0001・0009・0011）を消すが、番号は最大の次のまま。
				const number = migrationNumber(dir, 1);
				const plan = planAddResource(dir, 'orders', ORDERS);
				assert.equal(
					plan.created[0].file,
					`${APP}/core/migrations-sqlite/${number}_orders.sql`,
					`${preset}: migration の番号`
				);
				applyPlan(dir, plan);
				if (preset === 'display')
					assert.equal(fs.existsSync(path.join(dir, `${APP}/core/src/items.rs`)), false);
				assert.match(
					read(dir, `${APP}/src/lib/banto/resources/index.ts`),
					/resources\.push\(ordersResource\);/
				);
			});
		}
	}
);
