# レシピ: 親と明細を 1 画面で保存する（受注と受注明細）

作成日: 2026-12-30（#1360。トラックB＝アプリ作者向け）

「受注と受注明細」「日報と作業行」のように、親 1 件と明細 n 行を 1 つの画面で入力し、1 回で保存する形を作る。
banto の見本は「見積（`quotes`）と見積明細（`quote_lines`）」で、これを写して名前を変えるのが一番早い。
汎用の部品ではないので、写した後はアプリのコードとして直す。扱わないもの: 小数・税・採番・締め、明細の CSV 取込、
一括削除、添付。

**見本は `pnpm scaffold` の `full` にしか残らない**。`minimal`・`standard`・`display` で作ったアプリは、banto の
リポジトリを自分のアプリの土台と同じ版で別のフォルダに取ってくる（以下 `../banto-full`）。このレシピのコードへの
参照は、その中のパス（`apps/admin-template/` から）である。

手順は「親を生成 → 見本を写す → 子の表 → 画面の残り → 確かめる」の順。写すと、サービス層・REST・Tauri の試験・
監査・画面の明細の表がそろう。§4〜§7 は、写したコードのどこが何を守っているかの説明で、直すときに読む。

## 1. 親のリソースを生成する

次の欄で作る（見本の欄と名前が合うので、後の置き換えが機械的になる）。`total`（合計）と `lines`（明細）は
ここに書かない。ほかの欄は、動くようになってから足す（§8）。

```json
{
	"label": { "ja": "受注", "en": "Orders" },
	"fields": [
		{ "name": "title", "type": "text", "required": true, "max": 80, "audit": true, "title": true },
		{ "name": "customer", "type": "text", "max": 80, "audit": true },
		{ "name": "orderedOn", "type": "date", "audit": true }
	]
}
```

```bash
pnpm banto add resource orders --fields orders.json
```

生成の仕組みは [add-resource.md](add-resource.md)。

## 2. 見本を写して名前を変える

次をアプリの直下に `copy-quotes.mjs` として置き、`node copy-quotes.mjs ../banto-full` を 1 回実行する（終わったら消す）。
**生成した `orders` のサービス・REST・リソース定義・Tauri の試験は、見本を写したもので置き換わる。** 生成した後に
手で直していたら、先に控える。実行の前に、生成した状態を Git にコミットしておく（結果を差分で読め、やり直せる）。
スクリプトは全部を読んで確かめてから、最後にまとめて書く。見本や区画が見つからなければ、何も書かずに止まる。

```js
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const from = process.argv[2];
const app = 'apps/admin-template';
const rename = (text) =>
	[
		['issuedOn', 'orderedOn'],
		['issued_on', 'ordered_on'],
		['IssuedOn', 'OrderedOn'],
		['Quote', 'Order'],
		['quote', 'order'],
		['QUOTE', 'ORDER'],
		['見積', '受注'],
		['発行日', '受注日'],
		['Issue date', 'Order date']
	].reduce((s, [a, b]) => s.replaceAll(a, b), text);
const read = (path) => readFileSync(path, 'utf8').replaceAll('\r\n', '\n');
const output = new Map(); // 書く内容。途中で止まったら何も書かない
const write = (path, text) => output.set(path, text);
const copy = (path) => write(rename(path), rename(read(join(from, path))));

// 1. 見本のファイル
for (const name of readdirSync(join(from, app, 'src/lib/banto/quotes'))) {
	copy(`${app}/src/lib/banto/quotes/${name}`);
}
for (const path of [
	'core/src/quotes.rs',
	'core/src/quotes/tests.rs',
	'core/src/rest/quotes.rs',
	'core/src/rest/quotes/tests.rs',
	'src/lib/banto/resources/quotes.ts',
	'src/lib/banto/resources/quotes.test.ts'
])
	copy(`${app}/${path}`);
copy('e2e/tests/quotes.spec.ts');

// 2. Tauri の試験は、生成した区画を見本の区画で置き換える
const tests = `${app}/src-tauri/src/tests.rs`;
const sample = read(join(from, tests));
const begin = sample.indexOf('// --- quotes: the line-items sample');
const finish = sample.indexOf('// [scaffold:line-items] end', begin);
const block = sample.slice(begin, finish);
const mine = read(tests);
const start = mine.indexOf('// --- orders: generated');
const end = mine.indexOf('// [banto:add-resource:tauri-tests]');
if (begin < 0 || finish < 0) throw new Error(`見本の ${tests} の区画が見つからない`);
if (start < 0 || end < start) throw new Error(`${tests} の区画が見つからない`);
write(tests, mine.slice(0, start) + rename(block) + mine.slice(end));

// 3. 一覧のコマンドは、明細の無い型を返す
const lib = `${app}/src-tauri/src/lib.rs`;
const listType = 'ListResult<admin_template_core::orders::Order>';
if (!read(lib).includes(listType)) throw new Error(`${lib} の orders_list が見つからない`);
write(lib, read(lib).replace(listType, 'ListResult<admin_template_core::orders::OrderSummary>'));

// 4. 文言（quotes.* を orders.* にして足す。生成した同じキーは上書き）
for (const locale of ['ja', 'en']) {
	const path = `${app}/messages/${locale}.json`;
	const messages = JSON.parse(read(path));
	for (const [key, value] of Object.entries(JSON.parse(read(join(from, path))))) {
		if (key.startsWith('quotes.'))
			messages[rename(key)] = JSON.parse(rename(JSON.stringify(value)));
	}
	write(path, JSON.stringify(messages, null, '\t') + '\n');
}

// 5. ここまで来たら書く
for (const [path, text] of output) {
	mkdirSync(dirname(path), { recursive: true });
	writeFileSync(path, text);
}
```

置き換えは文字の一括置換なので、`order` / `orders` のように**末尾に `s` を付けるだけで複数形になる 1 語**の名前を
前提にしている。`category`、`purchase_order` のような名前は、型（`PurchaseOrder`）・Rust と SQL（`purchase_order`）・
URL（`purchase-orders`）で形が違うので、手で直す。`full` のまま使っているアプリは `node copy-quotes.mjs .` でよい。

生成器が作った配線（`AppResources`・REST の merge・Tauri のコマンドと登録・`verify-architecture` の表・ルート 3 本・
ナビ）は、そのまま使える（サービスの関数の名前と引数が見本と同じ）。

## 3. 子の表の migration（両方言）

生成した `core/migrations-sqlite/NNNN_orders.sql` を**まだどの DB にも当てていない**なら、そのファイルに足す。
`orders` の列に `total INTEGER NOT NULL DEFAULT 0,` を加え、後ろに次を書く。

```sql
CREATE TABLE order_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    description TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    unit_price INTEGER NOT NULL
);

CREATE INDEX idx_order_lines_order_position ON order_lines(order_id, position);
```

`core/migrations-postgres/` の同じ名前のファイルは、`INTEGER` を `BIGINT` に、`id` を
`BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY` にする（`total` も `BIGINT`）。

- **当てた後・配布した後のファイルは 1 文字も変えない**（コメントも）。sqlx が内容を照合し、起動を止める
  （[conventions](../conventions.md) §11）。両方言に新しい番号のファイルを足し、
  `ALTER TABLE orders ADD COLUMN total ... NOT NULL DEFAULT 0;` と `CREATE TABLE order_lines` を書く。今ある行の
  合計は 0、明細は無しから始まる。
- 業務の表は、参加の組（`migrations-joiner-*`）には置かない。
- 金額と数量は整数（`i64`）。小数が要るなら最小の単位（銭など）の整数で持ち、`REAL` は使わない。
- `position` に一意の制約は付けない（並べ替えの途中で重なる）。

## 4. サービス層（`core/src/orders.rs`）

写した `orders.rs` が守っていること。直すときは、この決まりを崩さない。

| 決まり                                                                                                                                                   | 崩すと起きること                                                                                                                      |
| -------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| 親と子の保存・削除は **1 つのトランザクション**。親を先にロックする（SQLite は `BEGIN IMMEDIATE`、PostgreSQL は `FOR UPDATE`）。失敗したら何も書かれない | 明細だけ半分書かれた状態が残る                                                                                                        |
| **版（`version`）は親だけ**が持つ。明細だけの変更でも +1 する                                                                                            | 明細の変更を、ほかの人が 409 にならずに上書きする                                                                                     |
| 更新と削除は **`version` が必須**（無ければ `version` の入力の誤り）                                                                                     | 版の付け忘れが、他の人の明細を黙って消す（items と違い後勝ちにしない）                                                                |
| `lines` が**無い**更新は明細と合計に触らない。`[]` は全部消す。`null` は断る                                                                             | 一覧のセル編集や明細を知らないクライアントが、明細を消す                                                                              |
| 送られた行の `id` は**その親の今の行か**確かめる。別の親の行・無い `id`・同じ `id` 2 回は、同じ 1 つの文言で断る。追加に読み替えない                     | 他の受注の行を書き換える。文言を分けると、行があるかを外に教える                                                                      |
| 合計（`total`）は**サーバーが明細から計算**し、送られた値は使わない                                                                                      | 画面や別のクライアントが好きな合計を書ける                                                                                            |
| 親と子は**同じ時点**のものを読む。`get` は 1 つの SQL 文（LEFT JOIN）、保存の応答と 409 の `current` はロックしたトランザクションの中                    | 古い明細に新しい版が付き、次の保存が 409 にならずに他の人の変更を消す（PostgreSQL は 1 トランザクションでも SELECT ごとに時点が違う） |
| 応答・`get`・409 の `current` に**明細を入れる**。一覧は親だけ（`OrderSummary`）                                                                         | 画面が「明細が無い」と区別できず、追加した行の `id` も分からない                                                                      |
| 行の誤りの名前は `lines.<送った配列の番号>.<欄>`、行数の超過と `id` の誤りは `lines`                                                                     | 画面が誤りを欄の下に出せない                                                                                                          |

上限は定数（`MAX_LINES` = 200、数量 9,999、単価 9,999,999）。合計は `i64` にも JavaScript の正確な整数にも収まる。
200 行の本文は axum の本文の上限の既定値（2 MiB）に十分収まるので、上限を上げる必要はない。行数を大きく増やすなら、
上限の組み合わせで合計があふれないか、本文の大きさと監査の上限（§5）を見直す。SQL は 100 行ずつに分けて
挿入・削除している（古い SQLite の束縛の上限のため）。

## 5. REST と Tauri、監査

- 口は親の 5 つだけ（`orders_list`・`_get`・`_create`・`_update`・`_delete` と `/api/orders/*`）。行ごとの口は
  作らない。読み取りは `viewer` 以上、書き込みは `editor` 以上。両経路で同じにする（conventions §1）。
  生成器が `verify-architecture` の `DUAL_PATH`・`TAURI_READ`・`REST_READ` に足した行は、そのままでよい。
- 生成した `core/src/rest/mod.rs` の対応表の行は、説明なので必要なら直す（`DELETE` は `?version=`）。
- 削除は REST が `?version=N`、Tauri が引数 `version`。
- 監査は**保存 1 回につき 1 件**（行ごとには書かない）。`detail.changes` に、親の欄の差分と明細の差分を並べる。
  明細は `id` を鍵にしたオブジェクトに直してから比べる（配列のままだと全体が 1 つの値になる）ので、
  `/lines/12/quantity` のように出る。親と明細を合わせて 100 件・32 KiB を超えた分は落とし、
  `changesTruncated: true` を付ける。衝突と検証の失敗は監査しない。
- 値を残したくない欄を明細に足すときは、`lines_by_id` に入れない（conventions §6）。
- 機械トークンは受けない（見本のまま）。受けるなら add-resource の「機械トークンを受ける」。

## 6. 画面

`resources/orders.ts` が、定義の `extraKeys` で明細の表（`orders/OrderLines.svelte`）を詳細フォーム
（ページと一覧の引き出し）の欄と保存ボタンの間に差し込む。`extraKeys` の書き方と `onChange` の約束は
[add-resource.md の該当節](add-resource.md#スキーマに欄の無いキーを詳細フォームで扱う任意issue-1360)。
未保存の警告・保存前の検証・409・複製は、ここに書いた関数（`orders/orderLines.ts`）を通して働く。

- **行の値に、画面だけのキーを混ぜない**。未保存の判定は JSON の文字列の比較なので、開閉の状態や一時的な番号を
  混ぜると、何も変えていないのに「変更あり」になる。`{#each}` の鍵は値の外で持つ（見本の `rowKeys`）。
  同じ理由で、値の形（キーの順・型）は読んだものに合わせ、新規の画面で行を全部消したら `undefined` に戻す。
- **409 の後の送り直し**（`rebase`）: 「自分の値」を送るときは、相手の版にもう無い行の `id` を外して新しい行にする。
  そのまま送ると「この親の行ではない」で断られ、保存できなくなる。
- **複製**（`duplicate`）: 行の `id` を外して写す。`total` はサーバーが計算し直す。
- **行の誤り**は、行を追加・削除・並べ替えたら番号を付け直す（`moveLineErrors`）。
- **閲覧者**（保存できない役割）には、値を見せて編集させない（`disabled`）。

グリッド（`BantoGrid`）でなく表の中の入力欄にしたのは、グリッドに行の追加・削除・並べ替えの口が無く、
入力欄の方が Tab での入力・タッチ・幅の狭い画面（1 行を縦に積む）・欄ごとの誤りを素直に書けるためである。
何百行も貼り付けて入力する業務には向かない。

### 手で足す 2 か所

写し終えたら、次の 2 つを手で足す。

1. ブラウザー単体のデモ: `src/lib/banto/setup.ts` に `import { addDemoOrders } from './orders/demoOrders';` を足し、
   `demoDataProvider` を作った直後（`initBanto` の前）に `addDemoOrders(demoDataProvider);` を呼ぶ。デモの
   インメモリの保存先は**子の行の `id` を振らず、合計も計算しない**ので、この包みがサーバーの決まりを真似る。
   デモに出さないなら足さず、`demoOrders.ts`・`demoOrders.test.ts`・`sampleOrders.ts` を消す。
2. `scripts/verify-architecture.mjs` の `RAW_JP_TS_ALLOWLIST` に、見本データの行を足す（画面の文言の検査が、
   日本語の見本データを断るため）。

   ```js
   ['apps/admin-template/src/lib/banto/orders/sampleOrders.ts', '見本データ（受注と明細）'],
   ```

## 7. 試験と確かめ

写した試験が、§4・§5 の決まりを確かめる（`core/src/orders/tests.rs`、`core/src/rest/orders/tests.rs`、
`src-tauri/src/tests.rs` の区画、`orderLines.ts` と `demoOrders.ts` の単体試験）。欄を変えたら試験も直す。
`e2e/tests/orders.spec.ts` は実サーバーに対する画面の試験（409 の 3 つの選択・行の誤り・閲覧者・監査）。

```bash
cargo fmt --all
pnpm format
cargo test -p admin-template-core orders
cargo test -p admin-template orders      # src-tauri（デスクトップのビルドに要るものが入った環境で）
pnpm check
pnpm --filter admin-template exec vitest run orders
pnpm verify:architecture
```

e2e は、画面と `banto-serve` をビルドしてから走らせる。

```bash
pnpm build
cargo build -p admin-template-core --bin banto-serve --features embed-ui
BANTO_E2E_SERVERS=smoke pnpm exec playwright test --config=e2e/playwright.config.ts --project=chromium orders
```

PostgreSQL で使うなら、見本の `core/tests/pg_smoke.rs` の区画（`quotes_on_postgres`）も写して確かめる。
ナビに項目が増えるので、基準画像の試験を使っているアプリは撮り直す。

## 8. 写した後に直す所

欄を足す・名前を変えるときは、次を全部そろえる。型の検査で気づけない所が多い。

| 変えるもの       | 直す場所                                                                                                                                                                                                                                                                                                                                                                  |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 親の欄           | 新しい migration（当てた後なら）、`orders.rs` の行の型（`OrderSummary`・`Order`・`JoinedRow`）・`OrderInput`・検証・`HEADER_COLUMNS`・`SELECT_ROWS`・`SELECT_WITH_LINES`・INSERT と UPDATE・`column_map()`・`order_audit_fields`、`resources/orders.ts` のスキーマと一覧の列、文言、`demoOrders.ts`・`sampleOrders.ts`                                                    |
| 明細の欄         | migration、`orders.rs` の `OrderLine`・`StoredLine`・`JoinedRow`・`SELECT_LINES`・`SELECT_WITH_LINES`・`OrderLineInput`・検証・`line_values`・`lines_by_id`・INSERT と UPDATE、`orderLines.ts`（型・`LINE_FIELDS`・`emptyLine`・検証・`parseLineError`）、`OrderLines.svelte`・`OrderLinesView.svelte`、`resources/orders.ts` の `auditLineLabel`、文言、デモと見本データ |
| 上限（行数・値） | `orders.rs` と `orderLines.ts` の両方の定数                                                                                                                                                                                                                                                                                                                               |
| 文言             | `messages/ja.json`・`en.json` の `orders.*`（「品名」「得意先」などは業務の言葉に合わせる）                                                                                                                                                                                                                                                                               |

## 9. 別の作り方を選ぶとき

- **明細でほかのリソース（商品など）を選ぶ**: 選んだ時点で名前と単価を**行へ写して**保存し、参照の列は
  `product_id ... REFERENCES ... ON DELETE SET NULL` にする。保存済みの受注は、商品の値段が変わっても消されても
  変わらない。参照先だけを持って毎回引くと、過去の受注の金額が変わる。サーバーは参照先があるかを確かめる。
- **合計が要らない**（点検表・作業行など）: `total` の列と型の欄、`total_of`、スキーマの `total`、表の `<tfoot>`、409 の 1 行表示（`linesSummary`）の合計を外す。版・`lines` の扱い・
  `id` の検査はそのまま要る。
- **明細が数千行になる**: この形（全体を 1 回で送って差し替える）は向かない。行ごとの口と行ごとの版を持つ
  別の設計になる。
- **状態と承認を足す**（申請した後は直せない、など）: [approval-workflow.md](approval-workflow.md)。
