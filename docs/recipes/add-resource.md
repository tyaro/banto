# レシピ: CRUD リソースを追加する（items を手本にする正式手順）

> English: [add-resource.en.md](add-resource.en.md)

作成日: 2026-07-18（improvement-plan-2026-07.md P1-3。spec §14 の
「ルート導出方式」の決着に伴う成果物）

対象読者: **アプリ作者（トラックB）と、テンプレート保守者・AI エージェント
（トラックA）の両方**。新しい CRUD リソース（例: `customers`）を追加する
とき、または同梱デモの `items` を自リソースに差し替えるときの唯一の正式
手順。AI にリソース追加を委譲するときは、本レシピをそのまま指示に使う。

## 方式の決定（2026-07-18）

リソースのページは**動的ルート `[resource]` による自動導出ではなく、
`items` のルート一式をコピーして書き換える**方式を正式な規約とする
（spec §14 の未決事項を決着）。理由: テンプレートの「すべては削除可能・
コピーして理解できる」方針（template-scope §1）と整合し、動的ルート化は
利用者が読み解けない魔法を増やすため。

2026-11-13 更新（[ADR-0030](../adr/0030-resource-page.md)）: 動的ルートを採らないのは
そのまま。画面の中身は `lib/resource/` の共通部品（`ResourceListPage`・`ResourceDetail`）に
移ったので、コピーして書くのは**定義 1 つ（`resources/<name>.ts`）とルート 3 本**になった。

## 生成器で足す（`pnpm banto add resource`、Issue #715）

下のチェックリストの手順 1〜8 の定型コードは、生成器が書く。

```bash
pnpm banto add resource orders                       # 必須の name（80 文字まで）だけのリソース
pnpm banto add resource orders --fields orders.json  # フィールド定義を渡す
pnpm banto add resource orders --dry-run             # 何を書くかだけを出す（何も書かない）
```

- `<name>` は snake_case の複数形（`orders`、`purchase_orders`）。テーブル名・URL
  （`/api/<name>`）・Tauri コマンド（`<name>_list` など）・監査の `resource` になる。
  画面のパスは `_` を `-` にしたもの（`/purchase-orders`）。
- **生成物は普通のコード**。再生成・差分の適用はしない（同じ名前でもう一度呼ぶと、既に
  あるファイルを見つけて止まる）。生成した後は手で直す。
- 最後に `cargo fmt --all` と prettier を呼んで整形する（`--no-format` で省ける）。
- 生成した直後に `cargo test`・`pnpm check`・`pnpm verify:architecture` が通る。
- `pnpm scaffold` の後でも使える（items を消す `display` を含む、どのプリセットでも
  アンカーは残る）。migration の番号は、両方言の今の最大の次。

### フィールド定義（JSON）

```json
{
	"label": { "ja": "注文", "en": "Orders" },
	"description": { "ja": "注文を管理します", "en": "Manage orders" },
	"fields": [
		{
			"name": "customerName",
			"type": "text",
			"required": true,
			"max": 80,
			"audit": true,
			"title": true,
			"label": { "ja": "顧客名", "en": "Customer" }
		},
		{
			"name": "quantity",
			"type": "number",
			"required": true,
			"min": 1,
			"max": 9999,
			"audit": true
		},
		{ "name": "note", "type": "textarea", "max": 400 },
		{ "name": "shipped", "type": "checkbox" },
		{ "name": "dueDate", "type": "date" }
	]
}
```

フォームの定義（`FormSchema` の `fields`）と同じキー（`name`・`type`・`required`・`min`・
`max`）を使う。TypeScript の定義をそのまま入力にしないのは、依存を足さずに読めないため
（conventions §3）と、`label` の getter や `validate` の関数からは列の型を決められないため。

| キー            | 意味                                                                                                                                             |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| `fields[].name` | camelCase。列名は snake_case にしたもの。`id`・`updatedAt`・`version` は生成器が必ず付けるので書かない                                           |
| `fields[].type` | `text`・`textarea`（`TEXT NOT NULL`）、`number`（整数。任意なら NULL 可）、`checkbox`（真偽）、`date`（`YYYY-MM-DD` の文字列。任意なら NULL 可） |
| `required`      | 必須（`checkbox` には付けられない）                                                                                                              |
| `min`・`max`    | `number` は値の範囲、`text`・`textarea` の `max` は文字数の上限。Rust の検証とフォームの両方に同じ値が入る（下の「フォームとサービスの検証」）   |
| `audit`         | `true` で、その欄の値を監査の detail に残す。**既定は `false`（残さない）**。下の「監査に残す欄」                                                |
| `title`         | `true` で、その欄の値を監査の `detail.name` に入れる（一覧で行を見分ける名前）。`text` の欄に 1 つだけ。既定は無し                               |
| `searchFold`    | 検索で表記ゆれ（全角半角・かな）を畳むか。`text`・`textarea` の欄だけに書ける。**既定は `true`**、`false` で外す。下の「検索の表記ゆれを畳む」   |
| `label`         | 文字列か `{ "ja", "en" }`。省くと名前から作る（`customerName` → `Customer Name`）。生成した後に `messages/ja.json`・`en.json` で直す             |
| `singular`      | 行の型の名前のもと（省くと複数形から導く: `orders` → `Order`）。導いた名前が予約語や既存の型と重なるときに書く                                   |

欄の外（定義の一番上）には、次のキーも書ける。

| キー            | 意味                                                                                                                             |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `machineTokens` | `true` で、生成する REST の口が機械トークンも受ける。**既定は `false`**。下の「機械トークンを受ける」を読む。                    |
| `trash`         | `true` で、削除した行をごみ箱へ入れ、戻す口を生成する。**既定は `false`**。下の「ごみ箱を使う」を読む。                          |
| `bulkEdit`      | 欄の名前の配列。一覧で選んだ行のその欄を、まとめて同じ値に変える口を生成する。**既定は無し**。下の「まとめて編集を出す」を読む。 |

`select`・`radio`・`reference` などの型は生成しない。生成した後で、手本（items）と
`@banto/forms` を見て足す。

#### 監査に残す欄（`audit`・`title`）

監査の detail に値が出るのは、**`audit: true` を付けた欄だけ**（conventions §6: 既定で
値を記録しない。パスワード・トークン・個人情報の欄を、書き忘れで監査ログに流さないため）。

- 作成・削除の detail は `audit: true` の欄の値、更新の detail はそのうち変わった欄の
  前後の値（`changes`）。`audit` を 1 つも付けなければ、「誰が・いつ・どの id を」だけが
  残り、値は 1 つも残らない。
- `detail.name` は `title: true` を付けた欄の値。付けなければ `name` は入らない。
  `title` を付けた欄は、`audit` を付けなくても値が `detail.name` に出る（明示した欄なので）。
- 生成したサービスでは、残す欄は `<singular>_audit_fields` の 1 か所にあり、3 つの detail
  （`_create_detail`・`_update_detail`・`_delete_detail`）はそこだけから作る。生成した後で
  欄を足すときは、**監査ログを読める全員に見せてよい値か**を決めてからここに足す。
  生成したテスト `audit_details_hold_only_the_fields_marked_for_audit` が、付けていない
  欄の値が 3 つの detail のどれにも出ないことを確かめる。
- フィールド定義を渡さないときの既定（必須の `name` だけ）は、`name` に `audit`・`title`
  の両方が付く。

#### 機械トークンを受ける（`machineTokens`）

定義の一番上に `"machineTokens": true` を書くと、そのリソースの次の口が機械トークン
（[利用方法](leaps-features.md)の #1295。サーバーに `BANTO_MACHINE_TOKENS=1` が要る）も受ける。

| 操作                                                 | 必要なロール |
| ---------------------------------------------------- | ------------ |
| `GET /api/<name>/{id}`、`POST /api/<name>/list`      | viewer 以上  |
| `POST /api/<name>`、`PUT`・`DELETE /api/<name>/{id}` | editor 以上  |

> **注意**: トークンはリソースごとに限定できない。有効にすると、**発行済みのトークンがそのロールの
> まま、この新しいリソースにも使える**。有効にする前に、発行済みのトークンの一覧とロールを確かめ、
> 渡したくない相手のトークンは失効させる。

- 受けるのは生成した `rest/<name>.rs` の許可表 `MACHINE_ROUTES` にある 5 つの口だけ。後から足した口は、
  表に書くまで機械トークンを `401` で断る。
- ロールの判定と監査は、人の操作と同じ。監査の主体は種類 `machine` とトークン名になる。
- 変わるのは REST だけ。画面、DB、Tauri コマンド、トークンの発行は変わらない。
- 省くか `false` なら、生成物はこのキーが無いときと同じ。

生成し直しはできないので、**生成済みのリソースに後から付ける**ときは手で直す。手本は
`machineTokens: true` で生成した `rest/<name>.rs`（リポジトリのコピーに生成して見比べる）。
`rest/items.rs` も同じ共通部品を使っている。

1. 使っている `banto-server` に `routes::machine_tokens::require_auth_or_machine` があることを確かめる
   （無ければ先に依存のタグを上げる）。
2. `core/src/rest/<name>.rs` に `require_auth_or_machine`・`MachineAccess`・`MachineTokens` を import し、
   許可表 `MACHINE_ROUTES`（メソッドと、`.route` に書いた形のままのパスの組）を足す。
3. 読み取りと書き込みの両方の router で、`from_fn_with_state(auth, require_auth)` を
   `from_fn_with_state(MachineAccess { auth, tokens, routes: MACHINE_ROUTES }, require_auth_or_machine)`
   に置き換える。`RoleGuard` の層と `record_write` はそのまま。
4. `<name>_router` と 2 つの router の引数に `tokens: MachineTokens` を足し、要らなくなった
   `require_auth` の import を消す。
5. `core/src/rest/mod.rs` の `resources_router` で、`<name>_router` に次を渡す。

   ```rust
   banto_server::routes::machine_tokens::MachineTokens::from_env(
       &crate::settings::SettingsService::new(resources.db().clone()),
   ),
   ```

6. 生成物の試験 `machine_tokens_follow_their_role_and_stop_when_revoked` を写して足し、`cargo test` を通す。

利用者ごとの権限（`require_permission`）で守る口は、許可表に入れない（機械トークンには権限の一覧が
無く、通らない）。

#### ごみ箱を使う（`trash`）

定義の一番上に `"trash": true` を書くと、そのリソースの削除がごみ箱（#1361）へ入り、あとから戻せる。
ごみ箱の表・保持期間（30 日）・完全に消す操作・管理者のごみ箱の画面はテンプレートに元からあり、
生成したリソースはそれを使う。

| 変わる所 | 内容                                                                                                                                                                         |
| -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| サービス | `with_trash()`・`uses_trash()`、`delete_as(id, version, deleted_by)`（消した行と、ごみ箱の `id`）、`restore(trash_ids)`。今までの `delete_returning_previous` は同じ形で残る |
| REST     | `DELETE /api/<name>/{id}` は `204` のままで、ヘッダー `X-Banto-Trash-Id` が付く。`POST /api/<name>/restore`（`{ trashIds }` → `{ restored }`、editor 以上）が増える          |
| Tauri    | `<name>_delete` が `{ trashId }` を返す。`<name>_restore`（引数 `trashIds`）が増える                                                                                         |
| 配線     | `AppResources::new` の `.with_trash()`、`AppResources::trash_users()` の 1 行、Route table の行、`verify-architecture` の `DUAL_PATH`                                        |
| 画面     | 定義に `trash: true`。1 件の削除で確認が出なくなり、通知に「元に戻す」が出る。消した行は管理者のごみ箱の画面にも並ぶ                                                         |

- ごみ箱へ入れる写しは、実際に消した行から作り、削除と同じトランザクションで入れる。版が古い削除（`409`）や
  無い行の削除（`404`）では、何も入らない。
- 戻した行は、`id`・`version`・`updated_at`・全部の欄が消す前と同じになる。1 回の要求は、全部戻るか、
  何も戻らないかのどちらか。ごみ箱に無い番号は `404`、`id` か一意の値がもう使われていれば `409`、
  写しが今の行の形に合わなければ `422`（`field` は `trashIds`）、空・1,000 件超・同じ番号の重複は `400`。
- 監査は、戻した要求 1 回につき `restore` が 1 行（行の `id` だけ。写しの中身は出さない）。
- ごみ箱の一覧に出る名前は、`title: true` を付けた欄の値。付けた欄が無ければ行の `id` になる
  （ごみ箱の一覧を読めるのは管理者だけ）。
- `machineTokens` と一緒に使える。機械トークンでの削除もごみ箱へ入り、消した人の名前はトークン名になる。
  戻す口は許可表 `MACHINE_ROUTES` に入れていないので、機械トークンには `401` を返す。
- デモ（InMemory）には何も足さない。デモでごみ箱を使うリソースの一覧（`providers/demoTrash.ts`）に名前が
  無いので、デモでは今までどおり確認が出て、すぐに消える。
- 一括削除は生成しない。足すときは、`items` の `bulk_delete_as` と同じく、消した行の写しを同じ
  トランザクションで入れる。
- 省くか `false` なら、生成物はこのキーが無いときと同じ。

あとで行の型を変えると、それより前に消した行の写しは、次のように扱う。

- **欄の名前を変えた・欄を無くした**: 写しにある値の行き先が無いので、任意の欄でも `422` で断り、写しはごみ箱に
  残る（行の型の `#[serde(deny_unknown_fields)]` が決めている。外すと、値を黙って捨てて戻してしまう）。
  前の写しも戻したいときは、新しい欄に `#[serde(alias = "前の名前")]` を付ける。
- **必須の欄を足した**: `422`。`#[serde(default)]` を付ければ、前の写しはその型の既定値で戻る。
- **任意の欄（`Option`）を足した**: 前の写しは空の値で戻る。
- **意味や単位を変えた**（名前と型は同じ）: 見分けられず、前の値のまま戻る。ごみ箱の写しも直す migration を書くか、
  名前も変える。

生成し直しはできないので、**生成済みのリソースや手で書いたリソースをごみ箱に対応させる**ときは手で直す。
手本は `items`（`core/src/items.rs`・`rest/items.rs`・`src-tauri/src/lib.rs` の `items_restore_body`）と、
`"trash": true` で生成したファイル（リポジトリのコピーに生成して見比べる）。触る所は次のとおり。

1. **サービス**（`core/src/<name>.rs`）: `trash: bool` の欄と `with_trash()`・`uses_trash()`。写しを作る
   `trash_entry`（応答と同じ形の JSON、一覧に出す `title`）と、読み戻す `<singular>_from_trash`。行の型には
   `#[serde(deny_unknown_fields)]` を付ける。削除の
   トランザクションの中で、`DELETE ... RETURNING` が返した行を `banto_admin_services::trash` の
   `put_on_sqlite`・`put_on_postgres` で入れる。`restore` は `take_on_sqlite`・`take_on_postgres` で取り出し、
   `id` と `version` をそのままにして `INSERT` する（一意制約に当たれば `409`）。知らせ
   （`ResourceChanged`）は、`<name>` と `trash` の 2 つを送る。
2. **REST**（`core/src/rest/<name>.rs`）: 削除の応答にヘッダー（`trash_wiring::TRASH_ID_HEADER`）、
   書き込みの router に `POST /api/<name>/restore`、成功したときの監査 `restore`。消した人の名前は
   `AuditActor::username` を渡す。機械トークンの許可表には入れない。`rest/mod.rs` の Route table に行を足す。
3. **Tauri**（`src-tauri/src/lib.rs`）: `<name>_delete` の戻り値を `{ trashId }` にし、`<name>_restore` を足して
   `generate_handler!` に登録する。REST と同じロールと監査にする（conventions §1）。
4. **組み立て**: サービスを作る所に `.with_trash()` を足す。`AppResources` に入れたリソースは
   `AppResources::trash_users()` に 1 行、`rest::Services`・`AppState` に欄を持つリソースは
   `trash_wiring.rs` の `TrashWiring::new`（`TrashParts` の欄と、`asked` の 1 行）に足す。ここに名前が
   無いと、`GET /api/trash/resources` に出ず、画面は今までどおり確認を出す。
5. **両経路の検査**: `scripts/verify-architecture.mjs` の `DUAL_PATH` に `<name>_restore` を足す。
6. **フロント**: リソース定義に `trash: true` を足す。
7. **試験**: 生成物の試験（サービス・REST・Tauri）を写して足し、`cargo test` を通す。

生成器が扱わないものは、次のとおり。

- **子の表がある親**（[line-items.md](line-items.md)）: 親の写しに子の行も入れ、戻すときに同じ `id` で
  入れ直す必要がある。生成器は親の行だけを写すので、子の表を持つリソースには使えない（見本の `quotes` も
  ごみ箱を使っていない）。
- **添付を付けるリソース**: ごみ箱にある間は添付を残し（削除の配線で掃除しない）、その間の添付の読み取り・
  アップロード・削除を断る判定が要る。`items` の配線（`attachment_wiring.rs`）を手本にする。
- **完全に消したあとの点検**: 「完全に消す」と自動の掃除は、その時点で見えている添付を消す。消えたことを
  確かめる必要がある業務（個人情報など）では、完全に消したあとに
  [`banto-serve check-attachments`](database-backup.md#添付の食い違いを点検するbanto-serve-check-attachments1333)
  を実行する。

#### まとめて編集を出す（`bulkEdit`）

定義の一番上に `"bulkEdit": ["status", "assignee"]` のように欄の名前（`fields[].name`）を書くと、一覧で選んだ行の
その欄を、1 回の操作で同じ値に変えられる（#1362）。画面（一覧の帯の「まとめて編集」とダイアログ）はテンプレートに
元からあり、生成したリソースはそれを使う。決まりは見本の `items` と同じ（[設計メモ](../design/bulk-edit-design.md)）。

| 変わる所 | 内容                                                                                                                                                           |
| -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| サービス | `bulk_update(&BulkUpdateRequest)`、変えてよい欄だけの型 `<行の型>BulkChanges`、監査の行を作る `<singular>_bulk_update_audit_rows`、上限 `MAX_BULK_UPDATE_ROWS` |
| REST     | `POST /api/<name>/bulk-update`（`{ kind: "ids", items: [{ id, version }], changes }` → `{ updated, unchanged }`、editor 以上）が増える                         |
| Tauri    | `<name>_bulk_update`（引数 `request` は REST の本文と同じ JSON）が増える                                                                                       |
| 配線     | コマンドの登録、Route table の行、`verify-architecture` の `DUAL_PATH`                                                                                         |
| 画面     | 定義に `bulkEdit: [...]`。ダイアログには、書いた順に欄が並ぶ                                                                                                   |

- **一意の値の欄は指定しない**。全部の行に同じ値を入れるので、2 行以上を選ぶと一意制約に当たり、何も変わらずに
  エラーになる。生成器も画面の定義も、一意かどうかは見分けられない。行ごとに違う値を持つはずの欄（名前・番号など）も
  指定しない。
- 要求は、行の `id` と `version`（**版は必須**）、変える欄と値。1〜1,000 行。空・1,000 行超・同じ `id` が 2 回・
  変える欄が 1 つも無い・版の無い行は `400`。
- `bulkEdit` に書いていない欄は、`changes` に入っていれば `400`（`id`・`version`・`updatedAt` や綴りの誤りも）。
  画面の定義を書き換えても、サーバーが受け付ける欄は増えない。
- 1 回の要求は、全部変わるか、何も変わらないかのどちらか。1 行でも版が古い・行が無い（ごみ箱の中も）なら `409`。
  行ごとに「変えた後の姿」を 1 件の更新と同じ関数で検証し、1 行でも落ちれば `422`。変える欄の誤りはその欄の誤りとして、
  ほかの欄が前から規則に外れている行は `items` の誤りとして返し、文に行の `id` を入れる。
- **送らなかった欄は変えない。`null` は「空にする」**で、空にできる欄にだけ使える。

  | 欄の型                         | 送らない | `null`           |
  | ------------------------------ | -------- | ---------------- |
  | 必須の欄（どの型も）、checkbox | 変えない | `400`            |
  | 任意の text・textarea          | 変えない | 空文字にする     |
  | 任意の number・date            | 変えない | 空（NULL）にする |

  文字は 1 件の更新と同じく、前後の空白を除いて入れる。任意の date は空文字でも空になる。

- もう同じ値になっている行は書かない。その行の版・更新日・監査は動かず、応答の `unchanged` に数える。
  版が上がるのは、書いた行だけ。
- 行は `id` の昇順にロックする（2 つの一括の操作が、逆の順で待ち合わないようにする）。自分で一括の操作を足すときも、
  同じ順にそろえる。
- 変更の知らせ（`ResourceChanged`）は、1 行でも書いたときに 1 回。何も書かなければ出さない。
- **監査は、書いた行ごとに 1 行増える**（`action` は `update`。1 件の更新と同じ `detail` に、同じ操作の印
  `bulk: { id, count }` を足す。値が残るのは `audit: true` の欄だけ）。1,000 行の一括編集を 100 回で、監査の保持の
  既定（100,000 行）に届く。よく使うなら、保持の設定を見直す。
- `machineTokens` と一緒に使える。一括更新の口は許可表 `MACHINE_ROUTES` に入れていないので、機械トークンには
  `401` を返す。
- `trash` と一緒に使える。ごみ箱にある行は、無い行と同じく `409` になる。
- デモ（InMemory）には何も足さない。デモのデータを足すときは、種に `bulkUpdate`（変えてよい欄と値の検査）も渡す
  （手本は `resources/items.ts` の `itemsDemoBulkUpdate`）。
- 一括削除（定義の `bulkDelete`）は生成しない。下の「一括削除」の手順で足す。
- 次の指定は、何も書く前に理由を出して断る: 配列でない、空、文字列でない要素、同じ名前が 2 回、`fields` に無い名前、
  生成器が必ず付ける欄（`id`・`updatedAt`・`version`）、`min` と `max` が同じ必須の number（入る値が 1 つしか無い）。
  画面の定義が断る `readonly`・計算項目・`file`・`dependsOn` の欄は、フィールド定義に書けないので出てこない。
- 省けば、生成物はこのキーが無いときと同じ。

生成し直しはできないので、**あとから欄を足す**ときは 3 か所を直す: `core/src/<name>.rs` の `<行の型>BulkChanges`
（欄と、`is_empty`・`sets`・`applied_to`・`differs_from`）、同じファイルの `bulk_update_in_tx!` の `SET` に足す所、
`src/lib/banto/resources/<name>.ts` の `bulkEdit`。**生成済みのリソースや手で書いたリソースに足す**ときは、`items` と、
`"bulkEdit"` つきで生成したファイル（リポジトリのコピーに生成して見比べる）を手本に、上の表の所を手で足す
（下の「一括編集の口」も読む）。

#### フォームとサービスの検証

生成したフォームの定義と Rust の検証は、同じ入力を同じように通す・断る。

- **文字数（`text`・`textarea` の `max`）は UTF-16 の単位で数える**（前後の空白を除いた後）。
  フォーム（`@banto/forms`）が `String.length` で数えるのに合わせ、Rust 側は
  `encode_utf16().count()`。「𠮷」や絵文字は 2 と数える。
- **`date` は実在する日だけ**（`0001-01-01`〜`9999-12-31`）。`2031-02-30` は、フォームでも
  Rust（`banto_core::datetime::is_iso_date`）でも断る。
- **`number` は ±(2^53−1)（`-9007199254740991`〜`9007199254740991`）の整数**。フォームは値を
  JavaScript の number で持ち、この外の整数は丸められてから届くため。`min`・`max` を
  書かなかった側は、この範囲の端がフォームの定義（`Number.MIN_SAFE_INTEGER`・
  `Number.MAX_SAFE_INTEGER`）と Rust の定数の両方に入る。`min`・`max` にこの外の値は書けない。
  これより大きい値（金額の最小単位での合計・外部の 64 bit の ID など）が要る欄は、`text` に
  して文字列で持つ。

#### 名前と長さの制約

次のものは、何も書く前に理由を出して断る。

- **リソース名・列名（`fields[].name` を snake_case にしたもの）は 63 バイトまで**。
  PostgreSQL は識別子を 63 バイトで黙って切り詰めるので、先頭が同じ長い 2 つの列が
  ぶつかる。SQLite に上限は無いが、両方言で同じ名前にする。生成器はインデックスや名前
  つきの制約を作らない（主キーと identity の名前は PostgreSQL が付ける）。
- Rust・SQL（SQLite の全キーワードと PostgreSQL の予約語）の予約語、テンプレートが既に
  使っている名前、生成するコードの変数・関数・クレートと重なる名前（`get`・`values`・
  `sqlx` など）。`"machineTokens": true` のときは `tokens` なども使えない。`"trash": true` の
  ときは、行の型が `RestoreResult` などになる名前と、定数が `MAX_RESTORE_ROWS` などになる欄も使えない。
- **DB が内部で使う列名**（PostgreSQL のシステム列 `tableoid`・`xmin`・`cmin`・`xmax`・
  `cmax`・`ctid`・`oid`、SQLite の行 id の別名 `rowid`・`_rowid_`・`oid`）。引用符では
  避けられないので、予約語とは別に断る。
- **ラベル・説明（リソースと各欄の ja・en）に `{` `}` を含めない**。inlang のメッセージでは
  変数の記号になり、生成する呼び出しは引数を渡さない。
- **生成する名前どうしの重なり**: 行の型・入力の型・サービスの型（`products` に
  `"singular": "products_service"` だと、どちらも `ProductsService`）、生成したコードが
  使う型（`Role`・`Clone` など。単数形から導く名前が当たるときは `singular` を書く）、
  検証の定数（`max` つきの text `code` と number `codeLen` は、どちらも `MAX_CODE_LEN`）、
  TypeScript の定義の名前（`define` → `defineResource`）。
- テンプレートに既にある名前: `src-tauri/src/lib.rs` の同じ名前の関数、`core/src/lib.rs`・
  `core/src/rest/mod.rs` の同じ名前のモジュールや import、`AppResources` の同じ名前の欄、
  `resources/index.ts` の同じ名前の定義。

### 生成するもの

| 層               | ファイル                                                                                      | 内容                                                                                                     |
| ---------------- | --------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| マイグレーション | `core/migrations-sqlite/NNNN_<name>.sql`・`core/migrations-postgres/NNNN_<name>.sql`          | 同じ名前・同じ列で、型だけ方言に合わせる（conventions §11）                                              |
| サービス         | `core/src/<name>.rs`                                                                          | 行と入力の型、検証、`column_map()`、list/get/create/update/delete、監査の detail、単体テスト             |
| REST             | `core/src/rest/<name>.rs`                                                                     | `/api/<name>/*`（読み取りは認証のみ、書き込みは `editor` 以上 + 監査）と、denied を含むテスト            |
| Tauri コマンド   | `src-tauri/src/lib.rs`（追記）                                                                | `<name>_list`・`_get`・`_create`・`_update`・`_delete`（REST と同じ床・同じ監査）と、denied を含むテスト |
| 配線             | `core/src/lib.rs`・`core/src/resources.rs`・`core/src/rest/mod.rs`（追記）                    | モジュールの宣言、`AppResources` の欄、Route table の行、`resources_router` への merge                   |
| 両経路の検査     | `scripts/verify-architecture.mjs`（追記）                                                     | `DUAL_PATH`・`TAURI_READ`・`REST_READ` への分類（conventions §1 の機械検査）                             |
| フロント         | `src/lib/banto/resources/<name>.ts`・`resources/index.ts`（追記）・`src/routes/(app)/<name>/` | ResourcePage の定義（ナビの項目は定義の `nav`）、登録、ルート 3 本                                       |
| メッセージ       | `messages/ja.json`・`messages/en.json`（追記）                                                | `nav.<name>`・`<name>.resourceLabel`・`<name>.field*`                                                    |

`"trash": true` のときは、上の「ごみ箱を使う」の表のとおり、サービス・REST・Tauri コマンド・配線・
両経路の検査・フロントの定義に、ごみ箱へ入れる処理と戻す口が加わる（新しいファイルは増えない）。
`"bulkEdit": [...]` のときは、上の「まとめて編集を出す」の表のとおり、同じ所に一括更新の口が加わる。

版（`version` 列）による楽観ロックは既定で付く（下の「楽観ロック」の手順 1〜4 に当たる。
汎用の画面は行に `version` があれば配線される）。生成しないもの: CSV の取込・一括削除
（どちらも下の節の手順で足す）、デモ（InMemory）のデータ、ダッシュボードのパネル、E2E。

生成したサービスは `rest::Services`・`AppState` に欄を足さず、`AppResources`
（`core/src/resources.rs`）に入る。REST は `rest::resources_router`（`api_router` の隣で
merge される）、Tauri は `state.resources.<name>` から使う。手で書くリソースは、
items と同じ形（`Services`・`AppState` に欄を足す）でも、`AppResources` に足す形でもよい。

### 生成器の差し込み先（アンカー）

既存のファイルへの追記は、`[banto:add-resource:<slot>]` のコメントの位置に行う。
**1 つでも見つからなければ、理由を全部出して何も書かずに止まる。** 消してしまったら、
下の表の場所にコメントを戻す。`trash-users` だけは、`"trash": true` のときにしか探さない。

| ファイル                           | slot                                      | 場所                                                                                           |
| ---------------------------------- | ----------------------------------------- | ---------------------------------------------------------------------------------------------- |
| `core/src/lib.rs`                  | `core-mod`                                | `pub mod resources;` の前                                                                      |
| `core/src/resources.rs`            | `resource-fields`・`resource-init`        | `AppResources` の欄の末尾・`new` の `Self { … }` の末尾                                        |
| `core/src/resources.rs`            | `trash-users`                             | `trash_users` の `vec![…]` の末尾（`"trash": true` のときだけ使う）                            |
| `core/src/rest/mod.rs`             | `route-table`・`rest-mod`・`rest-routers` | モジュール doc の Route table の末尾・`mod` の並び・`resources_router` の `Router::new()` の次 |
| `src-tauri/src/lib.rs`             | `tauri-commands`・`tauri-handlers`        | コマンドの並び（トップレベル）・`generate_handler![…]` の中                                    |
| `src-tauri/src/tests.rs`           | `tauri-tests`                             | ファイルの末尾（`lib.rs` の `mod tests;` が読むテスト）                                        |
| `scripts/verify-architecture.mjs`  | `dual-path`・`tauri-read`・`rest-read`    | `DUAL_PATH`・`TAURI_READ`・`REST_READ` の先頭                                                  |
| `src/lib/banto/resources/index.ts` | `resource-imports`・`resource-list`       | import の並び・`resources` の定義の後                                                          |

生成→ビルドは CI の `Generate resource → check`（`template-acceptance.yml`）が検査する。
`scripts/fixtures/add-resource/orders.json`（5 つの型すべて・必須と任意・`audit`・`title`・
min/max を含む。`bulkEdit` なし）、`sensors.json`（`machineTokens: true` と `bulkEdit`）、`memos.json`（`trash: true` と
`bulkEdit`）、`gauges.json`（3 つとも）と、`bulkEdit` の無い小さな
`probes.json`（`machineTokens` だけ）・`labels.json`（`trash` だけ）・`valves.json`（その 2 つ）で素のコピーに
7 つのリソースを生成し、`pnpm verify:architecture`・
`pnpm --filter admin-template check`・`cargo test`（core と src-tauri）を通し、
`memos`・`gauges` のごみ箱と `memos` の一括更新を PostgreSQL でも動かし（同じフォルダーの `generated_pg.rs`）、最後に
`pnpm build` → `banto-serve` のビルド → `pnpm e2e:add-resource`（`e2e/tests-add-resource/`）で、
最初の管理者でログイン → ナビから `orders` の一覧 → フォームで 1 件作成 → 一覧にその行、までと、
`memos` の 1 件を画面で消す →「元に戻す」→ 一覧に戻る、`memos` の行を選ぶ →「まとめて編集」→ 値が変わる、までを
Playwright で確かめる（この spec は生成後のコピーでだけ動く。ふだんの `pnpm e2e` には入らない）。
アンカーを動かしたら、この検査で崩れが見つかる。

## チェックリスト（実施順）

Rust 側 → フロント側の順に進める。各ステップの「手本」列のファイルを
コピーして書き換えるのが最短。

| #   | ステップ                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | 手本（items の実装）                                                                                                  |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------- |
| 1   | マイグレーション追加（連番 SQL、conventions §11）                                                                                                                                                                                                                                                                                                                                                                                                                        | `apps/admin-template/core/migrations-sqlite/0001_items.sql`（+ Postgres 版を `migrations-postgres/` に）              |
| 2   | サービス層追加（Clone + BantoError + sqlx、tauri/axum 非依存。`column_map()` でソート/フィルタ列をホワイトリスト化 — conventions §2, §6）                                                                                                                                                                                                                                                                                                                                | `apps/admin-template/core/src/items.rs`                                                                               |
| 3   | REST ルート追加（`RoleGuard` + `record_write` で認可・監査 — conventions §1）                                                                                                                                                                                                                                                                                                                                                                                            | `apps/admin-template/core/src/rest/items.rs`（コピーして `rest/<yours>.rs` を作り `rest/mod.rs` に登録）              |
| 4   | Tauri コマンド追加（`require_role` + `audit.record(...)` — REST と**同一の**認可・監査）                                                                                                                                                                                                                                                                                                                                                                                 | `apps/admin-template/src-tauri/src/lib.rs` の `items_*` コマンドと `AppState.items`                                   |
| 5   | **両経路の認可対称テスト**（許可ロールの成功 + denied の記録、REST/Tauri 双方。読み取り系は監査しない — conventions §1）                                                                                                                                                                                                                                                                                                                                                 | `rest/tests.rs` / 各サービスの `#[cfg(test)]`                                                                         |
| 6   | 監査イベントの確認（mutating 操作すべてが `record_write`/`audit.record` を通ること。detail に秘密を入れない — conventions §6）                                                                                                                                                                                                                                                                                                                                           | 同上                                                                                                                  |
| 7   | フロント: リソース定義 + スキーマ登録（`resources/<yours>.ts` に `defineResource({...})` で `AppResourceDefinition` を書き、`resources/index.ts` の配列に追加。ナビは `nav`、一覧の読み込み方（全件を読み込む方式は 20,000 件まで。超えると注記が出る）・列の調整は `list`、CSV 出力（全件を分けて読む）・取込は `csv` で決める。権限は `capabilities` と role から `resourcePermissions` が導く — ADR-0030 §3・§5）                                                     | `apps/admin-template/src/lib/banto/resources/items.ts`・同 `resources/index.ts`                                       |
| 8   | フロント: ルート 3 本（一覧 `<ResourceListPage resource={…}>`・`[id]` と `new` の `<ResourceDetail>` を呼ぶ薄いファイル。ナビ・ページ題・「<label>を新規作成」コマンドは定義から導出されるので `navigation.ts` は触らない。一覧の列はスキーマから導出され、手書きは `list.columns` の `overrides` だけ — M23）                                                                                                                                                           | `apps/admin-template/src/routes/(app)/items/`（`+page.svelte`・`[id]/+page.svelte`・`new/+page.svelte`）              |
| 9   | （必要なら）CSV 取込: 取込の API（`DataProvider` に口が無いので専用のクライアント）を作り、定義の `csv.import` に `run`（行を API の型に直して送る）・`rules`（取込の規則の文言。取込ボタンの title と確認パネルに出る）・`available`（demo では false）を書く。必須列と確認表の列は既定でスキーマの `required` の欄、文字列の id は `idType: 'string'`。取込は `capabilities` の `create` と `edit` を両方持つときだけ出る。ほかにダッシュボードパネル・E2E スモーク1本 | `itemsAdmin.ts` の `importItems`・`items.ts` の `csv.import`・`src/lib/banto/dashboard.ts`・`e2e/tests/smoke.spec.ts` |

create/update/delete の監査 `detail.changes` は変更表用の予約キー。
`[{ field, before, after }]`（秘密の欄は `{ field, masked: true }`）の形で記録する。
別の意味のデータには `changes` 以外のキーを使う。

ブラウザ単体デモ（InMemory）にも出したい場合は
`src/lib/banto/sampleData.ts` に生成データを足す（任意。デモに出さない
機能は conventions §10 の「demo は明示拒否」に従う）。

## items の関与ファイル全量（層別）

`items`（商品）は「一覧・詳細・新規作成・CSVインポート/エクスポート・
ダッシュボード集計」を貫通させたお手本として同梱している
（[template-scope.md §3](../template-scope.md)）。上のチェックリストの「手本」列を
層別に展開した全量は以下のとおり（差し替え・削除の対象もこの表）。

| 層                       | ファイル                                                                                                                      | 内容                                                                                                                                         |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Rust: マイグレーション   | `apps/admin-template/core/migrations-sqlite/0001_items.sql`（+ `migrations-postgres/0001_items.sql`）                         | `items` テーブル定義                                                                                                                         |
| Rust: シード             | `apps/admin-template/core/src/db.rs`（`SEED_ROW_COUNT`・`seed_if_empty`）                                                     | 初回起動時の1,000件デモ投入                                                                                                                  |
| Rust: サービス層         | `apps/admin-template/core/src/items.rs`                                                                                       | `Item`/`ItemInput`/`ItemImportRow`・CRUD・CSVインポート                                                                                      |
| Rust: REST               | `apps/admin-template/core/src/rest/items.rs`                                                                                  | `items` のルーティング（LANブラウザ向け）                                                                                                    |
| Rust: Tauriコマンド      | `apps/admin-template/src-tauri/src/lib.rs`                                                                                    | `items_list`/`items_get`/`items_create`/`items_update`/`items_delete`/`items_bulk_delete`/`items_import`、`AppState.items`                   |
| フロント: リソース定義   | `apps/admin-template/src/lib/banto/resources/items.ts`・同 `resources/index.ts`                                               | `itemsSchema`/`itemsResource` の定義と `resources` 配列への登録（`setup.ts` が `initBanto` へ渡す）                                          |
| フロント: デモデータ     | `apps/admin-template/src/lib/banto/sampleData.ts`                                                                             | ブラウザ単体デモモード（InMemory）用の生成データ                                                                                             |
| フロント: ページ         | `apps/admin-template/src/routes/(app)/items/`                                                                                 | 一覧・詳細・新規の薄いルート（中身は `lib/resource/` の `ResourceListPage`・`ResourceDetail`。CSV 取込も部品が定義の `csv.import` から描く） |
| フロント: CSVインポート  | `apps/admin-template/src/lib/banto/itemsAdmin.ts`                                                                             | バルクインポートAPIクライアント（M15）。`items.ts` の `csv.import.run` から呼ぶ                                                              |
| フロント: ナビ           | `apps/admin-template/src/lib/navigation.ts`                                                                                   | items の項目・ページ題は定義の `nav` と `resource.createTitle` / `editTitle` から導出される（手で足さない。ADR-0030 段 1）                   |
| フロント: ダッシュボード | `apps/admin-template/src/lib/banto/dashboard*.ts`・`src/lib/components/dashboard/`・`src/routes/(app)/dashboard/+page.svelte` | `items` から集計する KPI の帯と、ウィジェットの登録（読み込みは 1 か所）                                                                     |

`admin-template-core`/Tauri/REST の三経路で同一のサービス層を通す構造
（[template-scope.md §2.1](../template-scope.md)）は維持すること。

## 一覧の CSV 出力が保証しないこと

一覧の CSV 出力は条件に合う全件を分けて読み、読む間に行がずれたと分かれば出力しない。ただし
ある一時点の厳密なスナップショットではなく、読み終えた範囲の中で同じ数の行が追加・削除されたり、
行が更新されたりしても検出できない（その時点の正確な控えが要るときはバックアップを使う）。

## 全件が要る処理の書き方（Issue #1324）

合計・帳票・出力・取込先との突き合わせなど、条件に合う**全件**が要る処理は次のとおり書く。

- **`pagination` を省かない。** 上限を設定していないアプリでは省くと全件が返るが、上限（下の節）を
  設定すると、省いた要求はエラーで断られる。
- **全件が要るなら `readAllRows`**（`apps/admin-template/src/lib/resource/exportRows.ts`）で分けて読む。
  結果が `ok` のときだけ行を使う。`changed`（読む間にデータが動いた）と `stopped`（`isActive` が
  `false`）では使わず、要求の失敗は例外で届く。CSV 出力と日報（`routes/(app)/items/report`）が例。
- **画面に出し続ける行**は、1 回で `ROW_READ_LIMIT` まで読み、`rowsTruncated` で超えたと分かれば
  画面で知らせる（`lib/resource/rowLimit.ts`）。
- `readAllRows` はある一時点の写しではない（上の「一覧の CSV 出力が保証しないこと」と同じ限界）。

派生アプリで確かめるときは、一覧を読んでいる箇所を探し、それぞれが `pagination` を渡しているかと、
全件のつもりかを見る。

```bash
# 画面側（DataProvider と一覧の composable）
grep -rnE "getList|createListResource|createSnapshotListResource" src
# Rust 側（サービスを直接呼ぶ所）
grep -rnE "ListParams::default\(\)|pagination: None" src-tauri crates --include=*.rs
```

API を直接呼ぶクライアント（`fetch`・`invoke`）は、上の検索に掛からないので別に見る。

### 一覧の件数の上限（アプリが設定する）

**既定は上限なし。** 設定しないアプリには、`pagination` を省くか大きな `limit` を指定した要求で
大きい応答を作らせ、サーバーに負荷を掛けられる危険が残る。上限はサーバー側（Rust）で、サービスを
組み立てる所（`banto-serve.rs` と `src-tauri/src/lib.rs` の両方）に足す。REST と Tauri の両方に効く。

```rust
let items = ItemsService::new(db.clone())
    .with_events(events.clone())
    .with_max_rows(20_000);
// 監査ログも同じ形（テンプレートの画面は 200 行ずつ読む。CSV 出力は自前の上限で読むので影響しない）
let audit = AuditLogService::new(db).with_max_rows(1_000);
```

- **テンプレートの画面を使うなら、items などの上限は 20,000（`ROW_READ_LIMIT`）以上にする。**
  画面と `readAllRows` は 1 回で 20,000 行まで要求する。
- 超えた要求は切り詰めず、`BadRequest`（REST は 400）で断る。断られたら、呼び出し側で `pagination` を
  指定し、`limit` を上限以下にして分けて読む（`readAllRows` は `pageSize` を上限以下にする）。
- 自分で書いたサービスは `column_map()` に `.max_rows(n)` を付ける（`apply_list_params` が断る）。
  行より先に `COUNT(*)` を流すなら、先に `ColumnMap::check_row_limit` を呼ぶ。

## 検索の表記ゆれを畳む（任意、Issue #1357）

列を指定すると、その列のクイック検索と「含む」「始まる」の絞り込みが、値と検索語の両方を畳んで比べる。
`ｱﾌﾞﾗ`・`あぶら`・`アブラ`、`Ａ１`・`a1` が互いに当たる（[当たる範囲](../design/search-normalization-design.md)の §3）。
`eq`・`in`・`between`・並べ替えは変わらない。見本は `items` の `name`、`quotes` の `title`・`customer`、
ごみ箱の `title`（監査の列はコードと ID なので畳まない）。

**同じ列に、次の 3 つを揃えて付ける**（揃っていないと、サーバーと画面の答えがずれる。一覧の画面は、保存した行が
まだ条件に合うかを列の定義で判定し、server の方式でも同じ）。

| 場所                          | 指定                                                            |
| ----------------------------- | --------------------------------------------------------------- |
| サーバー（`column_map()`）    | `.folded_text_column("name", "name")`（`text_column` の代わり） |
| 画面（定義の `list.columns`） | `name: { searchFold: true }`                                    |
| デモの InMemory（seed）       | `foldedFields: ['name']`                                        |

- **SQLite のプールを自分で作っている場合**（`banto_storage::sqlite::connect`・`Db::connect_sqlite` を通らない）は、
  次の 1 行が要る。無いと、畳む列の検索が `no such function: banto_fold` で失敗する。
  `.after_connect(|conn, _meta| Box::pin(banto_storage::sqlite::register_search_functions(conn)))`
  既に `after_connect` を使っているなら、もう 1 つ足さずに、その中でこの登録も呼ぶ（`after_connect` は 1 つしか持てず、
  後から書いたものが前のものを置き換える）。
- ごみ箱の一覧は、サーバーで `TrashService::new(db).with_folded_search()` と書いたときだけ畳む（既定は畳まない）。見本は
  `core/src/trash_wiring.rs` で付けている。
- 大文字と小文字を同じに扱うのは ASCII と全角の英字だけで、`É` と `é` は別の字になる。
- **大量のデータ向けではない**。索引は使えず、全行を読む（10 万行で数百ミリ秒が目安。SQLite で 2 列のとき。
  PostgreSQL は測っていない）。

### 生成器が作るリソース

`pnpm banto add resource` は、`text`・`textarea` の欄を**既定で畳む**（フィールド定義を渡さないときの `name` も）。
欄ごとに外すには `"searchFold": false` を書く。生成するのはサーバー（`column_map()` の `folded_text_column`）と画面
（定義の `list.columns` の `searchFold: true`）で、デモ（InMemory）のデータは生成しないので `foldedFields` は書かない
（自分でデモのデータを足すときは、同じ列を書く）。単体テストには、畳む欄があれば表記の違う語で当たることの試験
`search_ignores_spelling_variants`、文字の欄がどれも `false` なら当たらないことの試験
`search_does_not_fold_spelling_variants` が入る。ごみ箱の一覧の名前（`title`）は、欄の指定に関係なく、ごみ箱の一覧の
設定（上の `with_folded_search()`）に従う。

生成器は再生成しないので、**生成した後に付ける・外すときは手で直す**。サーバーと画面の両方を変えること。

1. `core/src/<name>.rs` の `column_map()` で、`.folded_text_column(…)`（畳む）と `.text_column(…)`（畳まない）を入れ替える。
2. `src/lib/banto/resources/<name>.ts` の `list.columns` に `<欄>: { searchFold: true }` を足す、または消す。
3. 上の生成した試験を、変えた指定に合わせて直すか消す（試験は特定の 1 欄を見ている）。
4. デモの InMemory の種を自分で足していれば、`foldedFields` も合わせる。

この指定が無かった版の生成器で作ったリソースは、何も変わらない。畳むには 1・2 を足す。

## CSV インポートの列の対応

見出しは、まず列の内部名（`price`）、次に画面の項目名（`価格`）と照合する（どちらも前後の空白を
除いた完全一致）。画面の項目名が同じ項目が複数あるときは、どちらか分からないので項目名では選ばず、
対応の表で選んでもらう（選択肢に内部名を添える）。ID だけは例外で、見出しがちょうど `id` のときしか自動では選ばない（既存のレコードを
上書きするため）。`updatedAt` などの読み取り専用の列は、一致しても取り込まない。

確認の表示の「列の対応を変更」で、CSV の列ごとに取り込み先を選べる（一致しない列があれば最初から
開く）。必須の項目がそろうまで実行できない。

取り込みが誤りなく成功すると、その端末に、ユーザーごと・リソースごとに対応を覚え、見出しの並びが
同じ CSV で次に使う（`lib/resource/csvMappingStore.ts`）。覚えるのは見出しと項目の内部名だけで
10 種類まで。`id` でない見出しに手で選んだ ID は覚えない。同じ端末を何人かで使っても、互いの分は
画面に出ず、消えない。確認の表示で「覚える」を外すとその取り込みでは保存せず、覚えた対応は
「覚えた対応を消して、自動の対応に戻す」で消せる。

保存先はブラウザの localStorage で、秘密を置く場所ではない（同じ端末を操作できる人は読める）。
データの行は保存しないが、見出しの無い CSV では先頭の行が見出しとして扱われ、覚えると残る。

## CSV インポートの文字コード

CSV インポートが読める文字コードは **UTF-8（BOM の有無は問わない）と Shift_JIS（CP932）**。
まず UTF-8 として読み、読めなければ Shift_JIS として読む（そのときは確認の表示にその旨が出る）。
どちらでもないファイル（UTF-16 など）は取り込まない。半角カナのほかに日本語が無い短い Shift_JIS は、
UTF-8 としても正しいバイト列になることがあり、その場合は UTF-8 と読む（確認の表示で文字化けを確かめる）。
文言の CSV（[message-overrides.md](message-overrides.md)）は UTF-8 だけ。

Excel で保存するときは **「CSV UTF-8（コンマ区切り）」を勧める**。「CSV（コンマ区切り）」（Shift_JIS）では、日本語と `"` の
両方を含むセルの内容を Excel が壊して保存することがある（Excel 16.0 build 20625 で確認。例: `改行"と` の `と` が
別の文字になる）。壊れるのは保存のときなので、取り込みの側では直せない。

## 時刻を画面に出す

DB の `datetime('now')` / `now()::text` の値は **UTC** で、SQLite の形にはゾーンの印が無い
（`new Date()` に渡すとローカル時刻と誤読する）。画面では `lib/banto/dateTime.ts` の `formatStoredDateTime` を
列の `format` などで使う（値は変わらず、コピー・CSV は保存された値のまま）。その列を日付の範囲で絞るなら、
サーバーへ渡す `filters` を `localDayFiltersAsStored` に通す（`auditLogAdmin.ts` が例）。暦日だけの列には使わない。

## `sqlx::migrate!` は同一DBに1クレートまで

`apps/admin-template/core/src/db.rs` はアプリ自身のスキーマを
`sqlx::migrate!("./migrations-sqlite")` /
`sqlx::migrate!("./migrations-postgres")` で適用する。`sqlx` の
マイグレーション管理テーブル（`_sqlx_migrations`）は**データベース全体で
1つ**であり、クレートごとにテーブル名を分ける機能は無い。そのため
`_sqlx_migrations` を内部で使う別クレート（自作の共通クレート等）を
**同一プール**に対して併用すると、バージョン番号が衝突して
`MigrateError::VersionMismatch`/`VersionMissing` で必ず失敗する
（空DBへの初回実行から発生する）。回避策は次のどちらか:

- 併用するクレート側を `sqlx::migrate!` ではなく冪等な DDL
  （`CREATE TABLE IF NOT EXISTS`、列追加は存在確認してから
  `ALTER TABLE`）にする
- アプリ側の `db.rs` を冪等 DDL に寄せ、`sqlx::migrate!` を使うクレートを
  1つに絞る

いずれにせよ「同一プールに対して `sqlx::migrate!` を呼ぶクレートは常に
1つまで」を保つこと（[publishing.md](../publishing.md)「消費実績と消費側の手順」で
実際に踏んだ罠）。

## 一覧の絞り込み・並び順の保持（任意、Issue #215）

一覧 → 詳細 → 保存 → 一覧と往復しても絞り込み・並び順・直前に開いた行を
残したい場合は、`@banto/admin-core` の一覧状態 API を使う（手本は
一覧の共通部品 `lib/resource/ResourceListPage.svelte` と、詳細の共通部品
`lib/resource/ResourceDetail.svelte`）。

- 一覧ページは生成時に `const scope = currentSessionScope()` を取り、
  `loadListViewState`/`saveListViewState`/`loadLastOpenedId` などすべてに
  渡す。詳細ページは mount 時に `saveLastOpenedId(scope, resource, id)`、
  保存成功時に `noteLastEditedRecord(scope, …)` を呼ぶ（保存開始前に取った
  `scope` を渡す。保存中にセッションが変わると書かれない）。
- 状態は所有者（ログイン中のアカウント／公開閲覧者）付きで保存され、確定した
  今の所有者にしか復元されない。セッションの確定は SessionController（v2.0.0、
  tyaro/banto#260・ADR-0016）が 1 か所で行い、前提の配線はテンプレートに入っている:
  `(app)/+layout.ts` の `load` が `resolveSettled(getSessionController())` で確認し
  （`none` なら `grantFallback`）、確認できた generation を返す／
  `(app)/+layout.svelte` が世代の変化で再 load してページを作り直す（配線①）／
  `#lib/session.svelte.ts` の `sessionStore` は `controller.snapshot` からの `$derived`／
  ログアウトは `logout()` の後に `resolveSettled()` で確定する（`#lib/banto/logout.svelte.ts`）。
  自前の `AuthProvider` は `resolve()`・`credentialRevision()`・`onCredentialChanged()` を
  実装する（`resolve()` は取得できないときに reject する — `provider.ts` の契約）。
  これを外すと、一覧状態は保存も復元もされないか（所有者が確定しない）、
  セッションが変わっても前の画面が残る（作り直しなし）。

セッション管理の設計は [session-controller-design.md](../design/session-controller-design.md) §6.1。

## 楽観ロック（任意、Issue #638）

2 人が同じレコードを開いて保存したとき、後の保存が先の変更を黙って消さない
ようにするには、items の版（`version`）の仕組みを真似る（手本は
`apps/admin-template/core/src/items.rs` の `check_version`・`VERSION_BUMP`）。

1. migration を新しい連番で足す（SQLite は `version INTEGER NOT NULL DEFAULT 1`、
   PostgreSQL は `BIGINT`。手本は `0011_items_version.sql`）。行の型と全 SELECT・
   RETURNING に `version` を足す。
2. 入力の型に `#[serde(default)] version: Option<i64>` を足す。更新は今の
   トランザクションの中で先に読み（SQLite は `BEGIN IMMEDIATE`、PostgreSQL は
   `FOR UPDATE`）、`Some` で値が違えば `BantoError::Conflict { message, current }`
   （`current` は今のレコード）を返す。同じか `None` なら書き、`version` を +1 する。
   削除も `version` を受けるときは同じように先に読んで比べる。
3. REST（更新は本文、削除は `?version=`）と Tauri（コマンドの任意の引数）の
   両方で同じ判定にする（conventions §1）。衝突した操作は監査に残さない。
4. 監査の差分（`*_update_detail`）の除外に `version` を足す。フォームの項目
   （`schema`）には入れない（一覧・詳細に出さない）。
5. フロントは `update` の `values` に読んだ `version` を入れ、削除は
   `deleteOne(resource, id, { version })`。衝突は `ProviderError` の
   `body.kind === 'conflict'`（`body.current` が相手の最新値）で分かる。

`version` を送らなければ従来どおり上書きになる。

**テンプレートの汎用画面は、行に数値の `version` があれば自動で配線される**
（`lib/resource/`。新しいリソースは手順 1〜4 だけで足りる）:

- **詳細フォーム**（`ResourceDetail`）: 読み込んだレコードの `version` を保存・
  削除で送る。保存に成功したら返ってきた新しい `version` を次の保存の基準にする。
  保存が衝突したら差分のダイアログ（`ConflictDialog`）を出し、相手が変えた欄の
  「相手の値／あなたの値」を並べて「相手の値を採る」（フォームを相手の値にして
  閉じる。相手が変えていない欄の入力は残し、保存はしない）・「自分の値で上書き」・
  「項目ごとに選ぶ」（欄ごとのラジオ）から選ぶ。上書きと項目ごとの保存は相手の
  `version` で送り直すので、その間にまた変わればもう一度ダイアログが出る。
  キャンセルは入力を残して閉じる。相手が変えた欄が画面の欄に無ければ（`version`
  だけが進んだなど）、確認せずに相手の `version` で送り直す。削除が衝突したら
  「他の人が変更したため削除しませんでした」と知らせてフォームを相手の値にする。
- **一覧のセル編集・範囲貼り付け**（`ResourceListPage`）: その行の `version` を
  送る（`composeEditableValues`。readonly の欄は従来どおり送らない）。送る版は
  編集を開いた時点（貼り付けは貼り付けた時点）の行のもので、編集中に SSE の
  再取得で他人の新しい版が画面に届いても、その版では送らない（`CellEdit.baseRow`、
  `rowSaveQueue` の `lock`）。自分の保存の成功で進んだ版だけを追うので、同じ行の
  保存は直列で、2 回目は 1 回目が返した `version` で送る。衝突した行は相手の
  最新値に戻して「他の人が変更したため保存しませんでした」と知らせ（貼り付けは
  件数を 1 回）、入力は入れ直してもらう。同じ行の待っていた保存は送らない。
- **一覧の行の選択**（`ResourceListPage`、#713・#1354）: 一括削除（次の項目）か CSV 出力
  （定義の `csv.export` と閲覧の権限）のどちらかを使える一覧に、先頭のチェックボックスと
  一括操作バーが出る。どちらも使えない一覧には出ない。
- **選択した行だけの CSV 出力**（#1354）: 1 行以上選ぶと、「…」メニューに「選択したN件を
  CSVエクスポート」が足される（削除の権限は要らない）。「CSVエクスポート」（絞り込んだ
  全件）と同じ読み方をして選んだ id の行だけを残すので、並びは一覧のとおりで、値は出力時の
  もの。選んだ後に消えた行・今の条件に合わなくなった行は含めずに件数を知らせ、1 件も
  残らなければファイルを作らない。「該当する全件を選択」の間はこの項目は出ない
  （「CSVエクスポート」と同じになるため）。
- **一覧の一括削除**（`ResourceListPage`、#713）: 次の 3 つがそろう一覧にだけ、一括操作
  バーの「N件を削除」が出る（`bulkDeleteOffered`）。
  リソース定義の `bulkDelete: true`、provider の `deleteMany`、削除の権限
  （詳細画面の削除ボタンと同じ `resourcePermissions` の `delete`）。そろわない一覧には
  このボタンも「該当する全件を選択」も出ない。確認（件数入り）のあと、**`deleteMany` を 1 回だけ**
  呼ぶ（全件成功か全件失敗か。下の「一括削除」の API）。
  - 送る `version` は**行を選んだ時点**のもの（`updateVersionCapture`）。server モードでは
    選んだ行が読み込みの窓から外れるので、削除を押した時点では引けない。自分のセル編集で
    進んだ版だけは追う。版を控えられなかった行があれば、送らずに知らせる。
  - server モードの「該当する全件を選択」（`selectAllMatching`）では、確認の前に
    一覧の条件（グリッドの絞り込み・並び・画面の検索語）で `getList` をページングし、
    該当する行の id と `version` を集めて、その id で消す（`collectMatchingItems`）。
    確認に出す件数は集めた件数。1,000 件を超えるときは確認を出さずに知らせる。
  - 確認の前にセッションを控え、送る直前に比べる（`captureSendGuard`）。ログアウトや
    別のアカウントのログインで替わっていれば送らない。
  - 衝突（`conflict`）は何も消えず、選択を残して再読み込みを促す。判断は
    `lib/resource/bulkDelete.ts` の純関数（流れ全体は `runBulkDelete`）。
- 差分の計算・送り直す値の組み立ては純関数（`lib/resource/conflict.ts`）。
  `createFormResource(…, { handlesConflict: true })` にすると、衝突はトーストせず
  `submit()` の結果の `conflict`（`remove()` は `lastError`）で返る。

## 一括削除（任意、Issue #713）

一覧で選んだ行を、id と `version` で 1 回に消す API。手本は items
（`ItemsService::bulk_delete`・`rest/items.rs` の `items_bulk_delete`・
`src-tauri/src/lib.rs` の `items_bulk_delete_body`）。

1. サービス層に `bulk_delete(&BulkDeleteTarget) -> Vec<id>`（消した id）を足す。
   **1 つのトランザクションで全件成功か全件失敗**にする（SQLite は
   `BEGIN IMMEDIATE`、PostgreSQL は `FOR UPDATE`）。
   - 先に全行を読み、1 件でも無い・`version` が違えば
     `BantoError::Conflict` を返して何も消さない（`version` の無い要素は
     1 件の削除と同じく比べない。フロントは必ず `version` を送る）。
   - 上限は定数にする（items は `MAX_BULK_DELETE_ROWS` = **1,000 件**。id の件数に
     掛かる）。超過・0 件・id の重複は
     `BantoError::BadRequest`（0 件は呼び出し側の不具合として扱い、0 を返さない）。
2. REST は `POST /api/<resource>/bulk-delete`（本文が target、答えは
   `{ deleted }`）、Tauri は `<resource>_bulk_delete`（引数 `target`）。どちらも
   1 件の削除と同じロール床にし、`scripts/verify-architecture.mjs` の
   `DUAL_PATH` に対を足す（conventions §1）。
3. 監査は **1 回につき 1 行**（`action: "bulk_delete"`、`entity_id` なし）。
   detail は `item_bulk_delete_detail` の形にそろえる: `mode`（`ids`）・
   `count`・`ids`（先頭 100 件。超えたら `idsTruncated: true`）。行の値は残さない（`changes` は使わない）。衝突した
   操作は監査しない（1 件の削除と同じ）。denied は `RoleGuard` / `require_role` が残す。
4. 変更の通知（`resource_changed`）は 1 回だけ出す。添付を持つリソースは、消した
   id の分を掃除する（`attachment_wiring::sweep_items_attachments`）。
5. フロントは `DataProvider.deleteMany?.(resource, target)`。**省略可能な
   メソッド**なので、`provider.deleteMany` が無ければ一括削除を出さない。
   http の provider は `POST /api/{resource}/bulk-delete`、
   tauri の provider は `${resource}_bulk_delete` を呼ぶので、手順 2 の名前を守れば
   provider の変更は要らない。衝突は `ProviderError` の `body.kind === 'conflict'`。
   - **HTTP と Tauri の provider は、どのリソースにも `deleteMany` を返す**（リソース名から
     URL・コマンド名を作るだけ）。メソッドがあっても、そのリソースの対応は保証しない。
     手順 1〜4 を済ませたリソースだけ、リソース定義（`lib/banto/resources/<name>.ts`）に
     **`bulkDelete: true`** を書いて明示する（items だけが true）。書かないリソースの一覧には
     一括削除のボタンは出ない（チェックボックスとバーは、CSV 出力のある一覧には出る）。
   - InMemory の provider（デモ・テスト）も `deleteMany` を持つ（同じ契約: id だけ・
     全件成功か全件失敗か・`version` の照合・上限 1,000 件）。
6. テストは両経路に: viewer の denied（403 `forbidden` + `denied` の監査行）、
   成功（監査 1 行）、`version` の衝突で何も消えない、上限の超過。
7. 絞り込んだ全件を消すときは、利用側が一覧の API（`getList`）で id と `version`
   を取ってから、id で消す（確かめた行だけが消え、変わっていれば衝突）。絞り込みの
   条件と件数だけで消す方式は、確認の後に行が入れ替わっても件数が同じなら通って
   しまうので、持たない。

## 一括編集の口（任意、Issue #1362）

選んだレコードに同じ値を入れる口。定義に `bulkEdit` を書き、provider に `updateMany` があり、更新の権限があると、
一覧で行を選んだときの帯に「まとめて編集」が出る（画面は `lib/resource/BulkEditDialog.svelte` が共通で持つので、
リソースごとに作る物は無い）。

- 生成器で作るリソースは、フィールド定義に `"bulkEdit": [...]` を書けば、下のサーバーの口と定義まで出る
  （上の「[まとめて編集を出す](#まとめて編集を出すbulkedit)」）。
- サーバー: `POST /api/<resource>/bulk-update` と `<resource>_bulk_update`。`items` を手本に、変えてよい項目だけの型を作る。
- provider: 省略可能な `DataProvider.updateMany?.(resource, { kind: 'ids', items: [{ id, version }], changes })`。
  版は必須で、応答は `{ updated, unchanged }`。HTTP と Tauri の provider はどのリソースにも返すので、
  メソッドがあっても対応は保証しない。
- 定義: `bulkEdit: ['status']` に、サーバーが受け付ける項目の名前を書く。`readonly`・計算項目・`file`・
  `dependsOn` を持つ項目と、ほかの項目の `dependsOn` が挙げる項目は、定義の時点で例外になる。
  一意の値の項目は定義から分からないので、書かない。
- 失敗: 400・401・403・409・422 は何も変わっていない。500・通信の切断・読めない応答は結果が分からないので、
  読み直し、自動では送り直さない（`lib/resource/bulkEdit.ts` の `bulkEditFailureOf`）。

## レコードの複製（任意、Issue #1359）

リソース定義に `duplicate` を書くと、詳細フォーム（ページと一覧の引き出し）に「複製」ボタンが、
一覧の行に文脈メニュー「編集」「複製」（右クリック・長押し・Shift+F10。編集の権限が無ければ
「編集」は「開く」）が出る。「複製」のボタンとメニューは
新規登録の権限がある人だけ。「複製」は `<path>/new?from=<id>` を開き、元のレコードの保存済みの
値を入れた新規フォームになる。保存するまで登録されず、保存は普通の create（サーバーの変更は
要らない）。items と生成器で足したリソースは `duplicate: true`。

- 引き継がないもの: `id`・`version`・`readonly` の項目・スキーマに無い列・`password` と
  `file`（添付）の項目。これらはスキーマの既定値（`default` など）で開く。
- **重複できない（一意の）項目は `exclude` に書く**:
  `duplicate: { exclude: ['code'] }`。書き忘れると、そのまま保存したときに一意の制約で失敗する。
- 一覧の行では、ブラウザ標準の右クリックメニューが出なくなる。

すでにある派生アプリで有効にするとき（どちらも要る）:

1. リソース定義に `duplicate: true`（または `{ exclude: [...] }`）を足す。
2. `routes/(app)/<resource>/new/+page.svelte` で `?from=` を `copyFrom` に渡す。(app) レイアウトは
   クエリでは画面を作り直さないので、`{#key}` で囲む。

```svelte
<script lang="ts">
	import { page } from '$app/state';
	const from = $derived(page.url.searchParams.get('from'));
</script>

{#key from}
	<ResourceDetail resource={ordersResource} id={null} copyFrom={from} />
{/key}
```

## スキーマに欄の無いキーを詳細フォームで扱う（任意、Issue #1360）

明細行（`lines`）のように、スキーマの欄にできない部分をレコードと一緒に保存するときは、リソース定義の
`extraKeys` に書く。詳細フォーム（ページと一覧の引き出し）が、その値をフォームの値の隣に持ち、欄と保存ボタンの
間に描き、未保存の警告・保存前の検証・409 のダイアログ・複製に加える。中身（行・`id`・合計）を知っているのは
定義に書いた関数と部品だけで、`lib/resource/` は呼ぶだけ。書かないリソースは何も変わらない。

```ts
import QuoteLines from './QuoteLines.svelte';
import QuoteLinesView from './QuoteLinesView.svelte';

export const quotesResource = defineResource({
	// ...
	duplicate: true,
	extraKeys: [
		{
			key: 'lines',
			label: () => m['quotes.lines'](),
			// 編集の部品。props は ExtraKeyFormProps（value・errors・disabled・readOnly・onChange）。
			// readOnly（保存できない人）のときは、入力とボタンを出さず文字で見せる
			form: QuoteLines,
			// 行の内容が同じか（省くと JSON の一致）
			equals: (a, b) => sameLines(a, b),
			// 保存前の検証（409 の後に送り直す直前にも走る）。名前はサーバーと同じ形（`lines` か
			// `lines.1.quantity`）。まだ触っていない新規フォームでは value が undefined
			validate: (value) => lineErrors(value),
			// 409 のダイアログ: 1 行の表示と、開いて見比べる中身
			summary: (value) =>
				m['quotes.linesSummary']({ count: rows(value).length, total: totalOf(value) }),
			detail: QuoteLinesView,
			// 「自分の値」を相手の版に対して送り直すとき: 相手の版にもう無い行の id を外す
			rebase: (mine, theirs) => withoutGoneIds(mine, theirs),
			// 複製: id を外す（省くと、このキーは写さない）
			duplicate: (value) => rows(value).map(({ id: _id, ...rest }) => rest)
		}
	]
});
```

- **編集の部品**（`form`）: `value` を表示し、変えるたびに `onChange(新しい値, 残る誤り)` を呼ぶ（配列や
  オブジェクトは作り直す。その場で書き換えない）。2 つ目の引数は、このキーの誤りのうち**まだ残るもの**を、新しい値での
  名前で渡す（行を消したら後ろの行の番号がずれる）。省くと、このキーの誤りを全部消す。`errors` には、`validate` の
  誤りとサーバーの誤り（`lines.1.quantity`）が名前つきで渡る。**全部を表示する**（欄には出ない）。`disabled` は
  保存中と、保存できない役割（閲覧者）で `true`。値は見せ、編集はさせない。
- **フォーカス**: 保存が誤りで止まり、欄には誤りが無くこのキーにあるとき、部品が `export function focusError()` を
  持っていれば呼ばれる。最初の誤りの入力へ移す。欄にも誤りがあれば、フォームが欄の方へ移す。
- **値の形をそろえる**: 未保存の判定は JSON の一致で見る（`equals` は使わない）。読んだ値と同じキーの順・同じ型で
  持つこと。値は `$state` の proxy で渡るので、写すときは `structuredClone` ではなく `$state.snapshot` か
  スプレッドを使う。
- **409**: 相手がこのキーだけを変えたときもダイアログが出る（自動では送り直さない）。行ごとの混ぜ合わせはせず、
  キーごとに「相手の値／自分の値」を選ぶ。決まりは欄と同じ（相手が変えていなければ出さない。自分が変えていなければ、
  項目ごとの選択は相手の値から始まる）。
- **読めていないキーを空と読まない**: 編集フォームは、読んだレコードにこのキーが無ければ、部品を描かず、キーを
  送らない（サーバーは「送られなければ触らない」にしておく）。409 の `current` にキーが無ければ読み直し、それでも
  無ければ送り直さず、入力を残して知らせる。**`getOne`・409 の `current`・保存の応答は、このキーつきで返す**こと。
  保存の応答に無いと、引き出しを開いたまま続けて保存するとき、足した行に付いた `id` が分からない。そのときはレコードを
  読み直す（1 回余分に読む）。
- **一覧は送らない**: セルの編集と CSV の取り込みは、スキーマの編集できる欄だけを送る。一覧の行にこのキーは要らない。
- **`key`** は、スキーマの欄の名前・`id`・`version` と重ねない（起動時にエラーにする）。スキーマの `dependsOn` には
  書けない（欄の名前だけ）。このキーから決まる値（合計）は、部品の中で計算して見せ、保存の応答の値で置き換える。

親と明細を 1 回で保存するリソースを、migration から画面・試験まで作る手順は [line-items.md](line-items.md)。

## 一覧の共有ビュー（Issue #1312）

一覧の「ビュー」メニューには、定義のビュー（`list.views`）、**共有のビュー**、自分のビューの順に並ぶ。コードは要らない。

- 保存: 管理者は「今の表示を保存…」の「全員で使う」を付けると、共有のビューになる（自分のビューとは別で、同じ名前でもよい。
  共有に同じ名前があれば、確認してから置き換える）。削除も管理者だけ。50 件まで、名前は 60 字まで。
- 利用: `viewer` 以上の全員（閲覧公開・ログイン不要モードを含む）が選べる。`?view=<id>` は定義 → 自分 → 共有の順に探す。
- **閲覧公開の画面にも、共有のビューの名前・絞り込みの値・検索語が見える。** 人に見せたくない値（顧客名・担当者名など）で絞った・検索した
  ビューは共有しない。
- ほかの管理者が先に変えていたときは保存・削除をせず、最新の内容を読み込んで知らせる。
- リソース名に `.` を含む一覧では使えない（サーバーは `[A-Za-z0-9_-]{1,64}` だけを受ける）。
- **リソースごとに読む権限を分ける派生アプリは、REST の `GET /api/list-views/{resource}` と Tauri の `list_views_get` の両方に
  自分の判定を足す**（[conventions.md](../conventions.md)）。

定義のビューの件数をナビの項目に出す（期限切れ 3 件など）には、[nav-count.md](nav-count.md)。

## 一覧のビューに引数を持たせる（任意、Issue #882）

ダッシュボードの印などから「この値で絞った一覧」へリンクしたいとき、定義のビュー（`list.views`）に
**引数**を宣言する。URL は `/items?view=<id>&arg.<名前>=<値>`（items の見本: `price-band`・`low-stock` の `after`）。
URL の文法はこれだけ。汎用の `?filter=` のように条件を組む言語は作らない（条件の形は作者のコードが決める）。

1. ビューに `args`（名前 → `'required' | 'optional'`）と `filtersFor(args)` を書く。名前は `[a-z][A-Za-z0-9]*`。
   `filtersFor` は `filters` の**後ろに足す**条件を返す。値は条件の**値**にだけ使い、項目と演算子は書き手が決める
   （URL は外から来る。長さの上限と制御文字は `lib/resource/listViews.ts` が先に検査する）。
2. 作れない値（知らない区切り・日付でない文字列）は **`null`** を返す。リンクの絞り込みは「全部そろって当たるか、何も当たらないか」で、
   一部だけ当てたり、引数を捨てて普通のビューに落としたりしない。`null`・必須の欠落（`?view=<id>` だけ、を含む）・同じ引数の重複・
   空値・検査を通らない値・その方式の格子に無い列、のどれでも、**今の並べ替え・条件・検索を保ったまま**
   「このリンクの絞り込みを適用できません」と知らせる。
3. `'required'` の引数を持つビューは「ビュー」メニューに出ない（リンクからだけ開く）。`'optional'` だけのビューはメニューに残り、
   メニューからは引数なし（`filters` だけ）で当たる。
4. 適用した後に URL から消すのは `view` と `arg.*` だけ。`id`（詳細のドロワー）などほかのクエリは残る。
5. 条件に使う項目は、**クライアントとサーバーの両方の格子にある実在の列**にする（`toRow` の派生の列はサーバーに無いので、
   サーバーの方式では「適用できない」になる）。サーバーの列は今までどおり ColumnMap の許可リスト（conventions §6）を通る。
6. 集計（ダッシュボード）と一覧の件数を合わせるには、区切りを**定義の 1 か所の表**に置き、集計も `filtersFor` もそこから作る
   （items: `PRICE_BANDS`・`LOW_STOCK_THRESHOLD`）。期間は「この日より後」（その日を含まない）で `after` に載せ、
   `filtersFor` は「次の日以後」の条件（`between`）へ直す。単体は境界の両側（99/100 など）を同じ行に当てて比べる。

## 印刷する（任意、Issue #1367）

1 件の単票と一覧を `@banto/report` で印刷する手順は [print-reports.md](print-reports.md)。

## 状態遷移と承認（任意、Issue #1367）

下書き → 申請 → 承認／差し戻しのように、状態を専用の口でだけ変える手順は [approval-workflow.md](approval-workflow.md)。

## 検証

```bash
pnpm check     # フロント lint/型
cargo test     # サービス層 + REST のテスト（:memory: SQLite）
pnpm e2e       # スモーク（banto-serve 起動、E2E を足した場合）
```

`src-tauri` はサンドボックス環境ではコンパイルできないことがある
（AGENTS.md）。その場合、ステップ4はコードレビュー + 週次の Tauri CI
（improvement-plan P3-2）で担保し、完了報告に「未実行の検証」として明記
する（AGENTS.md「Definition of Done」）。

## やってはいけないこと（conventions.md の該当節）

- 片方の経路（REST or Tauri）だけにコマンドを足す（§1）
- サービス層に axum/tauri/RBAC を持ち込む（§2）
- フロント由来のフィールド名を `ColumnMap` を通さず SQL に使う（§6）
- 監査 detail にパスワード・トークンを入れる（§6）
- コンポーネント CSS に生の色値を書く（§9）

## items を削除する場合

自リソースへの差し替えが済んだら、上表の「手本」列のファイル一式が
削除対象になる（逆向きに辿ればよい）。`attachments` の items デモ配線を
使っている場合は [remove-optional-assets.md](remove-optional-assets.md) の添付の手順が先。
