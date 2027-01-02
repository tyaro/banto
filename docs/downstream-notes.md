# 下流の追従メモ（版ごと）

> 本書は日本語のみ（[upgrading.md](upgrading.md) と同じく英訳なし）。

## 対象読者と位置づけ

- **読者**: banto-industrial・temp-scada など、banto の派生アプリの保守者。
- **位置づけ**: 版ごとの正は [CHANGELOG.md](../CHANGELOG.md) の「消費側への注意」と
  [upgrading.md](upgrading.md)。本書には、**特定の下流に固有の注意・確かめ方・置き換えられる
  自前実装**を版ごとに残す（CHANGELOG に書くほど一般的でないもの、または宛先がはっきりしているもの）。
- **更新の決まり**: リリースのたびに、その版の節を足す（新しい版が上）。下流へ伝え終えたかどうかの
  状態は書かない。

## v17.1.0

CHANGELOG [17.1.0] を正とする。DB の変更は無い。`@banto/*` を使うアプリは、タグより先に Svelte を 5.62 以降へ上げる。手順は [upgrading.md 例 34](upgrading.md#例-34-v1701--v1710svelte-の最低版と帳票の余白など)。

- **自前のトレイ常駐を持つデスクトップアプリ**。`banto-desktop-tray`（窓を戻す・× で隠す・終了の確認）に置き換えられる。手順は [tray-resident](recipes/tray-resident.md)。
- **終了の後始末の入口が複数あるアプリ**（トレイの「終了」と OS のサインアウトなど）。自前の「1 回だけ」の仕組みは `banto-exit-once` に置き換えられる。トレイの部品を使うなら、その中で使われている。
- **ドックの配置を自前で保存し直しているアプリ**。再読み込みの直前の変更は `createDockLayoutStore` が送るようになった（#1524）。保存の成功と、先に送信中だった書き込みとの順番は保証しないので、確実に残す必要があるなら自前の保存の確認は外さない。
- **帳票を印刷するアプリ**。余白が 12mm になり、A4 縦で文字の幅が 162mm から 186mm に広がる。用紙に合わせて改行や改ページを調整していたものは、印刷の見本で見直す。
- **確かめていないもの**: 本物のインストーラーでの上書き、実際のプリンター、WebView2 での題名の読み上げ。

## v17.0.1

CHANGELOG [17.0.1] を正とする。修正はテンプレート側だけで、依存のタグを上げるだけでは直らない。手順は [upgrading.md 例 33](upgrading.md#例-33-v1700--v1701画面ごとの題名と読み上げ)。

- **テンプレートから作ったアプリ（題名が全画面で同じもの）**。SvelteKit は移動のたびに `document.title` を読ませるので、題名が変わらないと 2 回目の移動から何も読まれない（#1518）。テンプレートを使わない SvelteKit のアプリも、全画面の題名が同じなら同じことが起きる。
- **自分で `<svelte:head><title>` を持つ画面があるアプリ**。取り込むと、ルートのレイアウトの題名に上書きされ得る。その画面のルートを `documentTitle.ts` の `OWN_TITLE` に足す。
- **確かめ方**: サイドバーで**画面名の違う画面**へ 2 回以上移り、タブの題名が変わること、NVDA が画面名を読むこと。ナビの件数を使うアプリは、その一覧を開いたまま件数を押し、項目名と件数が読まれること。独自の `<title>` を持つ画面は、その題名のままであること。
- **直っていない所**: 画面名が同じ画面どうしの移動（設定の中のページ、一覧とレポート）は、題名が同じなので読まれない。

## v17.0.0

CHANGELOG [17.0.0] を正とする。依存のタグを上げるだけなら DB の変更は無い。検証エラーの `message` が、固定の文からサーバーの理由に変わる。手順は [upgrading.md 例 32](upgrading.md#例-32-v1600--v1700検証の理由の通知とコメントまとめて編集など)。

### 自分のリソースに「まとめて編集」を足す（#1362）

- **これから生成するリソース**: フィールド定義に `"bulkEdit": ["status"]` のように、まとめて変えてよい欄の名前を書く
  （既定は無し。書かなければ生成物は今までと同じ）。一覧の「まとめて編集」・サーバーの口・監査まで出る。
  決まりは[レシピ](recipes/add-resource.md#まとめて編集を出すbulkedit)にある。
- **コピーしたテンプレートに生成する下流は、先に取り込む**: 画面と provider（`lib/resource/bulkEdit.ts`・
  `BulkEditDialog.svelte`・`ResourceListPage.svelte`・`lib/resource/types.ts`、`@banto/admin-core` の `updateMany`）、
  監査をまとめて書く口（`banto-server` の `routes::record_writes`・`record_writes_as`）、`core/Cargo.toml` の `uuid`。
  どれかが無いと、生成したコードがコンパイルできないか、口はあっても画面にボタンが出ない。
- **`src-tauri/src/tests.rs` を写した下流**: `called_by_its_resources_own_test` の末尾の一覧に `"_bulk_update"` を足す。
  古いままだと、`bulkEdit` つきで生成したあとに
  `a_pending_password_change_is_refused_by_every_command_but_the_named_ones` が「`<name>_bulk_update` を呼んでいない」と落ちる
  （生成した試験は呼んでいる。見つけ方だけの問題）。
- **一意の値の欄は指定しない**。全部の行に同じ値を入れるので、一意制約に当たって何も変わらない。
- **監査が増える**: 書いた行ごとに `update` が 1 行入る。1,000 行の一括編集を 100 回で、保持の既定（100,000 行）に届く。
  現場でよく使うなら、保持の日数と行数を見直す。記録ごとの履歴で `detail.bulk.id` が同じ行は、同じ操作で変わった行。
- **機械用トークンでは呼べない**（`machineTokens` つきのリソースでも `401`）。装置から多くの行を変えるなら、
  1 件の更新を使うか、許可表に自分で足す（足すなら、監査が行ごとに増えることを見込む）。
- **生成済みのリソース・手で書いたリソース**: 生成し直しはできない。`items` と、`"bulkEdit"` つきで生成したファイルを
  手本に手で足す。何もしなければ、今までどおり「まとめて編集」は出ない。

## v16.0.0

CHANGELOG [16.0.0] を正とする。`UsersService` を使う下流は migration 0022〜0024 が必須で、依存のタグを上げるだけで、エラーのトーストと内部エラーの応答の文が変わる。手順は [upgrading.md 例 31](upgrading.md#例-31-v1510--v1600アカウントの無効化ごみ箱などと既定の動きの変更)。

### 自分のリソースをごみ箱に入れる（#1361）

- **これから生成するリソース**: 定義に `"trash": true` を書く（既定は無効。書かなければ生成物は今までと同じ）。
  使うには、先に下の項の migration・ごみ箱の口・画面を取り込み、`core/src/resources.rs` の `trash_users()` に
  目印 `// [banto:add-resource:trash-users]` を置く。目印が無いと、ごみ箱を使う生成だけが止まる。
- **生成済みのリソース・手で書いたリソース**: 生成し直しはできない。手で直す所の一覧は
  [レシピ](recipes/add-resource.md#ごみ箱を使うtrash)にある。何もしなければ、削除は今までどおり。
- **子の表がある親と、添付を付けるリソース**は、生成したままでは足りない（レシピの「生成器が扱わないもの」）。
- **`items` を手本に自分のリソースをごみ箱に入れた下流**: 行の型に `#[serde(deny_unknown_fields)]` を付ける。
  付けないと、任意の欄の名前を変えたあとで前に消した行を戻したとき、その値が黙って失われる。
- **試験をコピーした下流**: ごみ箱を使うリソースの一覧を固定値で比べていた試験を直した
  （`core/src/rest/tests/trash.rs`・`core/src/trash_wiring_tests.rs`・`src-tauri/src/tests.rs`・`src-tauri/src/tests/trash.rs`）。
  古いままだと、ごみ箱を使うリソースを足したときに落ちる。

### ごみ箱の画面の取り込み（#1361）

- **写すもの**（コピーしたテンプレート）: `src/routes/(app)/trash/`（全部）、`src/lib/banto/trashAdmin.ts`・
  `adminTransport.ts`、`src/lib/navigation.ts` の目印 `trash-screen`、`messages/ja.json`・`en.json` の `trash.*` と
  監査の言葉、`src/routes/(app)/audit-log/+page.svelte`、`src/lib/resource/ResourceHistory.svelte`・`auditTarget.ts`。
  サーバー側はごみ箱の口（下の項）があれば足りる。
- **独自の `DataProvider` を使う下流は確かめる**: `GET /api/trash/resources` を聞くサーバーと、DELETE を送る
  サーバーが同じで（`restoreMany` も同じごみ箱へ戻す）、`deleteOne` が `onTrashed` まで実装していること。
  別のサーバーへ DELETE を送る provider や、番号を捨てる provider だと、確認を省いた削除に「元に戻す」が出ない。

### 削除のトーストの「元に戻す」（#1361）

削除のトーストに「元に戻す」が付いた（#1361）。ごみ箱の画面（`/trash`）も入った（上の「ごみ箱の画面の取り込み」）。

- **`@banto/admin-core` だけを使う下流（A）**。足しただけで、何もしなくても壊れない。`DeleteOneOptions.onTrashed?`・
  `DeleteManyResult.trashIds?`・`DataProvider.restoreMany?`・`FormResource.remove` の `silentSuccess?` はどれも省略可能。
  **`DataProvider` を自作している下流**は、`restoreMany` も `onTrashed` も実装しなくてよい（実装しなければ
  「元に戻す」が出ず、確認もトーストも今のまま）。`deleteOne` の戻り値は `Promise<void>` のまま。
  `createInMemoryDataProvider` のごみ箱は `InMemorySeed.trash: true` を付けたリソースだけで、付けなければ削除の答えも
  `create` の採番も今までと同じ。
- **テンプレートをコピーした下流（B）で、「元に戻す」を使う場合**。次を取り込む。
  - 新しいファイル: `src/lib/resource/trashAvailability.ts`・`src/lib/resource/undoDelete.ts`・
    `src/lib/banto/trashAdmin.ts`・`src/lib/banto/trashUndo.ts`・`src/lib/banto/providers/demoTrash.ts`（と各 `*.test.ts`）。
  - 書き換えたファイル: `src/lib/resource/ResourceDetail.svelte`（削除の流れ）・`ResourceListPage.svelte`（一括削除の
    トースト、答えを読むきっかけ）・`bulkDelete.ts`（`done` に `trashIds`）・`types.ts`（`trash?: boolean`）、
    `src/lib/banto/resources/items.ts`（`trash: true`）、`src/lib/banto/setup.ts`（デモのシードに `trash: true`）、
    `messages/ja.json`・`en.json`（`resource.deleteConfirmUnsaved`・`resource.undoDelete`・`resource.restored`・
    `resource.bulkRestored`・`resource.restoreGone`・`resource.restoreConflict`・`resource.restoreForbidden`・
    `resource.restoreUnknown`・`resource.restoreFailed`）。
  - 自分のリソースで使うには、サーバー側でそのリソースをごみ箱に入れて `GET /api/trash/resources` に出し
    （下の「自分のリソースをごみ箱に入れている下流」の項）、リソースの定義に `trash: true` を足す。デモでも動かすなら、`setup.ts` のシードと `demoTrash.ts` の
    一覧にそのリソースを足す。
- **取り込まない場合**は、今のまま動く（確認が出て、「削除しました」だけが出る）。サーバーだけ新しく画面が古い組でも、
  画面だけ新しくサーバーが古い組でも、削除は成功する。後者は `GET /api/trash/resources` が 404 になるので、確認が出る。
- **見本の `items` の動き**。詳細フォームの「削除」は、保存していない入力が無く、マウスやタッチで押したなら確認を出さずに消し、トーストの
  「元に戻す」（10 秒）で戻す。入力が残っているとき・キーボードや支援技術で押したとき・一括削除・ごみ箱を使わないリソースは、今までどおり確認が出る。
  自分の e2e が items の削除で確認のダイアログを待っているなら、直す。
- **別オリジンから API を呼ぶ下流（CORS を自前で足している）**。削除の応答のヘッダー `X-Banto-Trash-Id` を
  `Access-Control-Expose-Headers` に入れる。入れないと、ブラウザーの画面はヘッダーを読めず、1 件の削除は今までどおり
  確認が出て、「元に戻す」は出ない（一括削除は本文の `trashIds` なので出る）。画面は `GET /api/trash/resources` の応答に
  付く同じヘッダー（値は `0`）を読めるかで見分ける。**この口を自分で書いている下流は、応答に `X-Banto-Trash-Id: 0` を
  付ける**（付けないと確認が省かれないだけ）。テンプレートのサーバーに CORS の設定は無い。
- **トーストの要素の目印**。「元に戻す」のトーストは、ポインターやフォーカスが上にある間は消えない。その判定に
  `@banto/ui` の `ToastHost` が各トーストに付ける `data-toast-id` を使う。`ToastHost` を自作に差し替えている下流は、
  同じ属性を付ける（付けなければ、10 秒で消えるだけ）。

### `storage_error` の文字列の並び（#1328）

`banto_storage::storage_error` が作る `BantoError::Storage` の文字列で、DB のコードの位置が変わった（#1328）。

- v15.1.0 までは `error returned from database: (code: N) <文>`、v16.0.0 からは `error returned from database: <文> (code N)`
  （コードが先頭から末尾へ移り、`code:` のコロンが無くなった）。
- **Rust でこの文字列を `starts_with`・`ends_with` などで見分けている下流**は、`contains` に直すか、文字列を作る前の
  条件（`sqlx::Error` のコードや `banto_storage` の判定の関数）を先に読む形に直す。文の並びは今後も変わり得るので、
  文字列の位置に頼らない。

### ごみ箱の口と掃除（#1361）

ごみ箱の口（使えるリソース・一覧・完全に消す）と掃除が入った（#1361）。画面は上の「ごみ箱の画面の取り込み」。

- **`banto-serve.rs`・`src-tauri/src/lib.rs` を書き換えている下流**。`TrashWiring::new(TrashParts { .. })` を 1 つ作り、
  `rest::trash_api_router(trash, audit, auth)` を `api_router` の隣に足し、`trash.clone().run(events.subscribe())` を
  1 回だけ動かす（`banto-serve` は `tokio::spawn`、デスクトップは `tauri::async_runtime::spawn`）。`run` を動かさないと、
  起動時と削除のあとの掃除が走らない（一覧を開いたときの掃除だけになる）。Tauri は `AppState` に `trash` を持ち、
  `trash_resources`・`trash_list`・`trash_purge` を `invoke_handler` に足す。
- **期限切れの行は、自動で消える**。ごみ箱に入って 30 日を過ぎた行は、次の掃除（起動時・ごみ箱の一覧を読む前・
  ごみ箱へ行が入ったあとで前の掃除から 1 時間以上）で、添付と一緒に完全に消える。戻せない。30 日は
  クレートの定数（`banto_admin_services::trash::RETENTION_DAYS`）で、アプリからは変えられない。変える必要があれば Issue で知らせる。
- **自分のリソースをごみ箱に入れている下流**。`GET /api/trash/resources` に出すには、`TrashWiring::new` の一覧
  （手で書いたリソース）か `AppResources::trash_users()`（生成器で足したリソース）に 1 行足す。足さなくても
  一覧・完全に消す・掃除はそのリソースの行に効く（表 `trash` を見るだけ）。出ないのは「元に戻す」を出すかどうかを
  画面が決めるための名前だけ。
- **添付以外にレコードにぶら下がるものがある下流**（別の表のファイルなど）。完全に消すときに片付けるのは添付だけ。
  ほかのものは `trash_wiring.rs` の片付けの一覧（`sweeps`）に、何度呼んでも同じ結果になる処理を足す。
- **監査の種類に `purge` が増えた**。主体の無い行（掃除）がある。監査の画面の言葉は「ごみ箱の画面の取り込み」に含まれる。
- **機械トークン**は、ごみ箱の 3 つの口を呼べない（401）。

### ごみ箱にある親の添付（#1361）

ごみ箱にある親の添付を読めない・消せないようにし、アップロードのあとで親をもう一度見るようにした（#1361）。

- **添付の口を自分で書いている・書き換えた下流**。upload は `state.attachments.upload(..)` を直接呼ばず、`attachment_wiring::upload_attachment(&attachments, &parents, NewAttachment { .. })` に差し替える（`uploadable_attachment_parent` のあと。REST と Tauri の両方）。直接呼んだままだと `verify:architecture` の `attachment-guard` が落ちる。答えは今までと同じ `AttachmentMeta` で、保存の間に親が消されたときだけ、存在しない親と同じ 404 になる（成功の監査は書かない）。
- **`validate_attachment_parent` を書き換えた下流**。upload のあとにもう一度呼ばれるようになった。読むだけで、呼ぶ人によらず同じ答えを返すこと（「業務の表に行があるか」だけを見る）。親が無いときは `NotFound` を返すこと（ほかの誤りでは、添付を残して成功にする）。
- **ごみ箱の判定は足さなくてよい**。ごみ箱にある親かどうかは、ガードが `resource`・`resource_id` で表 `trash` を見て決める。自分のリソースをごみ箱に入れる（`put_on_sqlite` の `resource` に添付の `resource` と同じ名前、`resource_id` に同じ文字列を渡す）と、その添付にも同じ判定が効く。フック（`authorize_attachment_*`）は、ごみ箱にある親については呼ばれない。
- **ごみ箱を使わないアプリ**は、読み取りと削除の答えは変わらない（判定のたびに `trash` を 1 回読むだけ。表が無いと 500 になるので、土台の migration は入れておく）。アップロードの再検査はごみ箱を使わなくても効く。保存の間に親が消されたアップロードは、今までは親なしの添付を残して成功していたが、404 になって添付は残らない。
- **`banto-serve check-attachments`** は、ごみ箱にある親（消している途中も）を「親の記録が無い」に数えない。

### 見本の `items` の削除（#1361）

見本の `items` の削除がごみ箱へ入るようになり、戻す口が増えた（#1361）。画面は上の「削除のトーストの「元に戻す」」と「ごみ箱の画面の取り込み」。

- **テンプレートの `items` をそのまま使っている下流**。消した行は表 `trash` に残る。完全に消す口と自動の掃除、画面も同じ版に入っている（上の節）。ごみ箱を使わないなら、`banto-serve.rs`・`src-tauri/src/lib.rs` の `ItemsService` から `.with_trash()` を外して取り込む（外せば、削除の動きと答えは今までどおり）。
- **自分のリソースの削除**は変わらない。ごみ箱に入れるのは、サービスの削除に写しを足したリソースだけ（`items.rs` の `delete_as`・`bulk_delete_as`・`restore` が見本）。入れるリソースは、行の `id` を使い回さないこと（`AUTOINCREMENT`・`IDENTITY`）。
- **削除の応答を読むコード**。1 件は `204` のまま（ヘッダー `X-Banto-Trash-Id` が付く）、Tauri の `items_delete` は `{ trashId }`、一括は `trashIds` が付く。読み飛ばしてよい。自前で CORS を足しているなら、ヘッダーを `Access-Control-Expose-Headers` に入れる。
- **監査の種類に `restore` が増えた**。監査の画面の言葉は「ごみ箱の画面の取り込み」に含まれる（取り込まなければ生の文字列で出る）。

### ごみ箱の土台と migration（#1361）

ごみ箱の土台（#1361）。表 `trash` が増える。見本の `items` の削除がこの表を使う（上の節）。

- **migration をコピーする**。標準の組は `0026_trash.sql`、参加の組（`migrations-joiner-*`）は `0011_trash.sql`（どちらも SQLite・PostgreSQL）。自分の migration が同じ番号を使っているなら、取り込む側の番号を自分の最大の次に変える。ごみ箱のコードを取り込むと、起動時の掃除とごみ箱の一覧がこの表を読むので、ごみ箱を使わないアプリも入れておく。
- **`scripts/lib/migration-sets.mjs` を取り込んでいる下流**。土台の表の一覧に `trash` が入ったので、migration を入れないと `verify:architecture` の `foundation-tables-two-sets` が「土台の表が無い」で落ちる。
- **`trash` という名前の表・リソースを既に持っている下流**。migration が衝突する。先に相談する（表の名前を変える案を出す）。
- **バックアップ**。必須の表には入れていないので、この migration より前のバックアップも今までどおり戻せる。

### セッションの一覧と強制ログアウト（#1363）

ログイン中のセッションの一覧と強制ログアウトの口と画面（#1363）。DB の変更は無い。

- **画面**（コピーしたテンプレートを取り込むとき）。`lib/banto/sessionsAdmin.ts`・`sessionsCard.svelte.ts`・`sessionKind.ts`、`routes/(app)/settings/SessionsCard.svelte`・`securityCards.ts`、`settings/+layout.ts`・`security/`、`users/+page.svelte`、`lib/resource/auditChanges.ts`、`audit-log/+page.svelte`、`messages/`（`settings.sessions*`・`settings.sessionKind*`・`users.endSessionsDesc`・`audit.*` の 3 件）。`@banto/admin-core` も同じ版に上げる（`TauriAuthProvider.runSessionCommand` を使う）。
  - 設定 > セキュリティは、LAN の管理者にも出るようになる。セキュリティに自前のカードを足しているなら、`securityCards.ts` で出し分ける（今までの条件はデスクトップ版の認証モードのカードだけに残る）。
  - 「全端末をログアウト」の対象は、行の `accountId` で決める（利用者名で引かない）。共通認証の参加のアプリのセッションと登録端末は `accountId` が `null` で、カードはこのボタンを出さない（一覧と 1 件だけ）。

- **REST**。`users_router` を載せていれば、タグを上げるだけで `POST /api/users/{id}/end-sessions` が付く。一覧（`GET /api/sessions`）と 1 件の失効（`DELETE /api/sessions/{id}`）は、`banto_server::routes::sessions_router(audit, auth)` を自分のルーターに merge する（テンプレートの `api_router` にならう）。共通認証の参加のアプリも `sessions_router` は載せられる。
- **Tauri**。アプリのコードなので、テンプレートの `sessions_list`・`sessions_revoke`・`users_end_sessions`（と `_body`・`users_end_sessions_as`・`EndSessionsResult`）を写し、`generate_handler!` に足す。一覧と 1 件の失効は内蔵サーバーの `AuthState`（`rest_auth`）に対して呼ぶ。自分の分を全部切ったときに窓を残すのは、新しい世代が「コマンドを確かめたときの世代 + 1」のときだけにする（`EndUserSessions::rebind_for`。世代を読み直して合わせない）。加えて、認証したときの slot の `seq` が変わっていないことも条件にする（途中でログアウトして入り直した窓は、同じ人・同じ世代でも別のセッション）。テンプレートの `rebind_own_session` にまとめ、既存の `change_own_password` も使うように直したので、写しているならそちらも取り込む（`Caller` の `session_seq`、`session_allowing_password_change` の 3 つ目の値）。`scripts/verify-architecture.mjs` を写しているなら、対の表に 3 つの行が要る。
- **自前の経路でセッションを作っている下流**。`AuthState::issue_account_token`・`issue_token` で作ったセッションは、一覧の接続元（`ip`）が `null` になる。
- **接続元の扱い**。`ip` はメモリにだけあり、管理者の一覧にだけ出る。監査・ログ・DB には書かない。自前のコードで一覧の中身を記録するときも、同じにする。

### アカウントの無効化・最終ログイン・パスワード変更の強制（#1351）

アカウントの無効化と再有効化、最終ログインの記録、パスワード変更の強制（#1351）。`users` に列が増えるので、`UsersService` を使う下流は先に migration を入れる。

- **migration をコピーする**。標準の組の `0022_users_disabled_at.sql`（SQLite・PostgreSQL。`users.disabled_at`、NULL 可）と `0023_users_last_login_at.sql`（同じく `users.last_login_at`、NULL 可）と `0024_users_must_change_password.sql`（同じく `users.must_change_password`、NOT NULL、既定は偽）。入れずにクレートだけ上げると、`list_users`・`verify`・`get_by_username`・`has_admin` などの SELECT が「列が無い」で失敗する。`0022`〜`0024` を自分の業務の表で使っているなら、自分の番号は変えず、取り込む側の番号を変える。参加用の組（`migrations-joiner-*`）には `users` が無いので足すものは無い。
- **1 つの DB を複数のサーバーで使っているなら、先に全部止める**（PostgreSQL の共有など）。「古い版は新しい DB を開けない」の検査は起動のときだけ働く。動いたままの古い版は `disabled_at` を見ないので、無効にした人がそこからログインし直せてしまう。手順は次のとおり。
  1. その DB を使う古い版のプロセス（`banto-serve`・デスクトップ版の内蔵サーバー）を、全部止める。
  2. バックアップを取り、新しい版を 1 つ起動して migration を適用する。
  3. ほかも新しい版だけを起動する。古い版が残っていないことを確かめる。
  4. 試しに 1 人を無効にし、どのサーバーからもログインできないことを確かめてから、運用で使い始める。
- **古い版へ戻すとき**。古い版は migration を適用した DB を開けないので、全部止めてから、適用する前のバックアップへ復元することになる。無効化・変更の強制は消え、更新後に変えたパスワードや失効させた機械用トークンもバックアップの時点へ戻る。古い版を普通に起動すると、止め直すまでの間、無効にした人がログインできる。**外から届かない状態で起動し、制限を付け直して確かめてから再開する**（手順は [upgrading.md 例 31](upgrading.md#例-31-v1510--v1600アカウントの無効化ごみ箱などと既定の動きの変更)の「旧版へ戻すとき」）。もう一度上げた後に、無効化をやり直す。
- **デスクトップ側の照合（`current_session` 相当）**。`UsersService::get_by_username` でアカウントを読み直している実装は、直さなくても無効なアカウントを「いない」と扱う（`get_by_username` が無効な行を返さなくなった）。`users` を自前の SQL で読み直しているなら、`disabled_at IS NULL` を条件に足す。
- **デスクトップのログイン**。`UsersService::verify` を呼んでいる所は、そのままで無効なアカウントを断る（応答はパスワード違いと同じ）。監査に理由を残すなら `verify_login` に替え、`LoginCheck::AccountDisabled` のときに `login_failed` の detail へ `login_failed_account_disabled_detail()`（`{ "reason": "account_disabled" }`）を渡す。自動ログインの経路も同じ。LAN 側は `audited_credential_verifier` を使っていれば対応済み。
- **Tauri コマンド `users_set_disabled`**。REST の `PUT /api/users/{id}/disabled` は `users_router` に入っているので、タグを上げれば使える。デスクトップ側はアプリのコードなので、テンプレートの `users_set_disabled`・`users_set_disabled_body`（`src-tauri/src/lib.rs`）を写し、`generate_handler!` に足す。中身は `banto_server::routes::set_user_disabled` を呼び、返った `audit` を記録するだけ。`scripts/verify-architecture.mjs` を写しているなら、対の表に `users_set_disabled` の行が要る。
- **管理者を数える自前の SQL**。「管理者が 1 人以上いるか」「最後の管理者か」を `users` への自前の SQL で決めている所は、`UsersService::has_admin` に替えるか、`disabled_at IS NULL` を条件に足す。無効な管理者を数えたままだと、ログインできる管理者がいなくなる操作を通してしまう。
- **`UserSummary` を Rust で組み立てている・`..` なしで分解している下流**。項目 `disabled_at`・`last_login_at`・`must_change_password` が増えたので、コンパイルが落ちる。`disabled_at: None`・`last_login_at: None`・`must_change_password: false` を足す。
- **最終ログインの記録**。LAN（`audited_credential_verifier`）と共通認証の発行元（`IssuerService::login`）は、タグを上げれば記録する。デスクトップのログインはアプリのコードなので、テンプレートの `login_body` と起動時の自動ログインにならい、パスワードの確かめが通った所で `UsersService::record_login_or_warn(id)` を呼ぶ（書けなくてもログインは通り、標準エラーに警告を出す）。`verify`・`verify_login` は記録しない。記録は `version`・`updated_at`・`auth_epoch` を動かさない。一覧の `lastLoginAt` は、記録が無ければ `null`（列を足す前のログインは分からない）。
- **画面**。ユーザー管理の「状態」の列と無効化の操作、監査ログの表示はコピーしたテンプレートのコードなので、要るアプリは changelog の「B」の画面のファイルと文言の鍵を取り込む。一覧の「最終ログイン」の列も同じ（記録が無い行は「記録なし」）。`UserSummary` を TypeScript で組み立てている所には `disabledAt: null`・`lastLoginAt: null` を足す。
- **パスワード変更の強制（LAN 側）**。`user_auth_state` で `AuthState` を作っていれば、タグを上げるだけで効く。`AuthState::new` で自分で組み立てていても、`users_router` に渡していれば、そこで判定が取り付く。`users_router` を使わず自前の口で印を付けるなら `.with_password_change_reader(banto_server::routes::user_password_change_reader(users))` を足す（足さないと、印があっても判定されない）。印のあるセッションは、`check`・`identity`・`change-password`・ログアウトのほかで `403`（`kind: password_change_required`）を受ける。自前のルートで `AuthState::authenticate`・`authenticate_with_permissions` を呼んでいる所は、印のあるセッションに `Err(BantoError::Forbidden)` が返る（通さない）。`revalidate`・`revalidate_with_permissions` は `Ok(None)` を返し、開いているストリームは閉じる。
- **`LoginOutcome` を `_` なしで `match` している下流**。`banto_server::LoginOutcome` と `banto_admin_services::identity::LoginOutcome` に `PasswordChangeRequired` が増えたので、コンパイルが落ちる。前者はログインを断る枝（文は `LOGIN_PASSWORD_CHANGE_REQUIRED_MESSAGE`）、後者は証明を出さない枝に足す。
- **共通認証を使っている下流は、参加のアプリを先に上げる**。発行元は、印のあるアカウントのログインに `{ "result": "password_change_required" }` と答える。古い参加のアプリはこの答えを知らず、「応答を確かめられない」と断って運用への知らせを出す（ログインは通らない）。印を使い始めるのは、参加のアプリを全部上げた後にする。参加のアプリにはパスワードを変える口が無いので、本人は発行元のアプリで変える。
- **デスクトップ側（`current_session`・`require_role` 相当と Tauri コマンド）**。アプリのコードなので、タグを上げるだけでは効かない。テンプレートの `src-tauri/src/lib.rs` から次を写す。
  1. `mod password_change_gate`（`Gated`・`PasswordChangeMark`）と、`AuthIo` の `password_change_required`。
  2. セッションの照合。`read_session_source` はアカウントの行より**先に** `UsersService::password_change_required(id)` を読む（順を入れ替えない。後から付いた印は、行の `auth_epoch` の違いで失効として捕まる）。`gated_session_at` が照合の結果と印を `Gated` にして返し、`current_session_at` が `Gated::enforce` で断る。これで `current_session`・`authorized_session`・`require_role`・`require_role_with_permissions`・`require_permission`・`require_config`・`session_permissions` を通るコマンドは、印のあるセッションに `BantoError::Forbidden` を返す（監査の `denied` は作らない）。自前のコマンドがこれらの入口を通っていれば、コマンドごとに直す所は無い。`state.auth` を直接読んでいる自前のコマンドがあれば、入口を通すように直す。
  3. 通す口。`auth_check`・`auth_change_password` は `session_allowing_password_change`、`auth_identity` は `displayed_session`、`auth_resolve` は `resolve_body` を通す。`auth_logout` はセッションを確かめない。ほかのコマンドを足さない。
  4. `Identity` の `passwordChangeRequired`（真のときだけ出る。印の間は `permissions` を空にし、権限は読まない）。`auth_identity` と `auth_resolve` の応答に付く。
  5. コマンド `users_set_must_change_password`・`users_set_must_change_password_body`（`banto_server::routes::set_user_must_change_password` を呼び、返った `audit` を記録する）を写し、`generate_handler!` に足す。`users_create`・`users_reset_password` には省略できる引数 `mustChangePassword` を足し、`create_user_with_password_change`・`reset_password_with_password_change` と、監査の `user_create_detail_with_password_change`・`user_password_reset_detail` に替える。`scripts/verify-architecture.mjs` を写しているなら、対の表に `users_set_must_change_password` の行が要る。
  6. 試験。テンプレートの `tests.rs` の `a_pending_password_change_is_refused_by_every_command_but_the_named_ones` は、`generate_handler!` の一覧をソースから拾い、通す口のほかが全部断られることを確かめる。自前のコマンドを足したら、本体を呼ぶ一覧（`call_the_commands_a_test_can_call`）か、呼べないコマンドの一覧に入れる（入れないと落ちる）。`pnpm banto add resource` で足したリソースは、生成された試験 `a_pending_password_change_is_refused_by_the_<名前>_commands` があれば一覧に入れなくてよい。この版より前に足したリソースにはこの試験が無いので、生成器の出力（`scripts/lib/add-resource-rust.mjs` の `tauriTests`）にならって足す。
  ログイン不要モードのセッションはアカウントが無いので、影響しない。自動ログインは、印のあるアカウントでもセッションを作るが、使えるのは通す口だけ（`autologin_enable` も断る）。`banto://event` の中継は、`setup()` の中のループを `forward_events` に替える（`app.manage` の後で始める）。セッションが無い間（ログイン画面）と印のある間は届かず、後からも送られない。ログイン画面で知らせを受けていた下流は、別の経路を用意する。
- **パスワード変更の強制の画面**。コピーしたテンプレートのコードなので、次を取り込む（取り込むまで、印のある人には、サーバーに断られた画面が出る）。
  1. `src/routes/password-change/`（`+page.ts`・`+page.svelte`）と、`src/lib/banto/passwordChange.ts`・`src/lib/banto/sessionCheckFailed.ts`・`src/lib/components/PasswordChangeFields.svelte`・`src/lib/components/AuthFrame.svelte`。ログイン画面は枠を `AuthFrame` に移した（ブランドの列を自分で直している下流は、そちらへ移す）。
  2. `src/routes/(app)/+layout.ts` に、セッションを確かめた直後の `redirect` を足す。
  3. **`(app)` の外に自前のルートがあるなら**、そのルートにはこの切り替えが効かない。アカウントのセッションでデータを読むルートは、`identity.passwordChangeRequired` のときに読まず、変更画面へ送るか案内を出す（テンプレートの `routes/panel/[id]` にならう）。
  4. ユーザー管理・監査ログの画面と、`messages/{ja,en}.json` の文言の鍵（changelog の「B」）。作成と再設定のチェックは初めからオンなので、画面からユーザーを作る試験は、そのアカウントを続けて使うならチェックを外す。
  5. **独自の `AuthProvider` を使っているなら**、`changePassword` の省略できる 3 つ目の引数 `{ expectRevision }` を照合する。今の資格が、画面が確かめたときの版（`resolve()` の `current`）と違えば、要求を出さずに `{ success: false, superseded: true }` を返す。無視しても型は通るが、別のタブで別の人がログインした直後に、前の人の入力がその人の資格で送られることがある。`createHttpAuthProvider` と Tauri の provider は照合する。
- **切れないもの**。無効にした人が発行した機械トークンは、発行者に結び付いていないので残る。要らなければ別に失効させる。パスワードなしで入る端末・公開の閲覧も、アカウントを使っていないので影響しない。無効にする前のバックアップへ復元すると、無効化は戻る（復元の後にやり直す）。
- **確かめ方（変更の強制）**: 管理者で `PUT /api/users/{id}/must-change-password`（`{"mustChangePassword": true}`）を呼び、その人のセッションが切れること、ログインし直すと `GET /api/auth/identity` に `passwordChangeRequired: true` が付き、ほかの口が `403`（`password_change_required`）になること、`POST /api/auth/change-password` の後は同じセッションで使えること、監査に `require_password_change` が残ること。
- **確かめ方**: 管理者で `PUT /api/users/{id}/disabled`（`{"disabled": true}`）を呼び、その人の LAN とデスクトップのセッションが次の操作で切れること、ログインがパスワード違いと同じ応答で断られること、監査に `disable` と、理由つきの `login_failed` が残ること。`{"disabled": false}` で戻し、前のセッションは戻らず、新しいログインは通ること。

## v15.1.0

CHANGELOG [15.1.0] を正とする。DB の変更は無く、依存のタグを上げるだけなら直すコードは無い。手順は [upgrading.md 例 30](upgrading.md#例-30-v1500--v1510一覧の共有ビューと盤の日付の確定)。

- **`@sveltejs/kit` を 3.5.3 以降に上げる下流**。テンプレートの `src/hooks.client.ts` を一緒に取り込む。無いと、一覧画面が読み込み中や 500 のまま止まることがある。確かめ方は、一覧画面を直接開いて再読み込みを 20 回ほど繰り返すこと。
- **タッチの盤を使う下流**。`DraftDateField` の日付・時刻・日時は、盤の「確定」で値が決まる。盤の確定に合わせて欄を blur する自前の処理を入れているなら、外せる。カレンダーで選ばせる欄は、これまでどおり `data-touch-keys="off"` を勧める（[touch-keys.md](recipes/touch-keys.md)）。
- **一覧の共有ビューを取り込む下流**。閲覧公開の画面にも、ビューの名前・絞り込みの値・検索語が見える。顧客名や担当者名で絞ったビューは共有しない。リソース名に `.` を含む一覧では使えない。

## v15.0.0

[利用側の業務アプリの要望に対応する機能の使い方](recipes/v15-features.md)を参照。
端末・機械は個別に有効化する。人のログインは再起動をまたがない。
機械トークンの表と添付の検索用索引を追加するため、標準の 0020・0021 と共通認証参加用の 0009・0010 が下流の migration と重ならないか確認する。
独自リソースに機械のアクセスを認める場合は、items の対象経路と認可・監査の試験を参照する。

## v14.0.0

CHANGELOG [14.0.0] を正とする。**major** だが、直すコードがあるのは下の最初の 2 つに当てはまる下流だけ。言語の追加の取り込みは任意で、依存のタグを上げるだけなら画面も DB も変わらない。手順は [upgrading.md 例 28](upgrading.md#例-28-v1320--v1400表示言語の追加と英語表示の修正)。

- **`@banto/grid-svelte` のグループの `key` を自分のコードで扱う下流**。値が空のグループの `GroupEntry.key` が `"(なし)"` から `EMPTY_GROUP_KEY` に変わった。`"(なし)"` と比べている・`toggleGroup` や `collapsedGroups` に渡している所を替える（コンパイルでは分からないので、`(なし)` を grep する）。
- **Rust で `MessageOverrideList` を組み立てている・`..` なしで分解している下流**。項目 `texts_revisions` が増えたので、コンパイルが落ちる。`BTreeMap::new()` を足すか、`..` を付ける。
- **表示言語を足せるようにするアプリ**。画面・サーバー・migration を一組で取り込む。従来の組の `0019`・参加の組の `0008` を自分の業務の表で使っているアプリは、**自分の番号を変えず、取り込む側の番号を変える**。`messageOverrides.ts` と `vite/messageOverrides.ts` は一緒に取り込む。
- **自分の画面で `getLocale()` を書式に使っているアプリ**。追加した言語では補完用の言語を返すので、`formatLocale()` に替える。言語の切り替えを自分で作っているなら `switchLanguage(code)` を呼ぶ。
- **認証なしで読める口の中身が増える**。`with_languages()` のサービスでは、`GET /api/message-overrides` が公開した言語の `code`・`name`・`fallbackLocale` を返す。言語の名前に、公開して困る内容を付けない。
- **英語表示を使うアプリ**。画面側の固定文の修正と、表の「(なし)」の修正は、言語の追加と別に取り込める。
- **確かめ方**: 管理者で言語を足し、試し表示で画面全体がその言語になること。公開して別のブラウザーの設定の「表示言語」で選べること。非公開にすると補完用の言語で開くこと。削除すると、選択肢からも訳からも消えること。

## v13.2.0

CHANGELOG [13.2.0] を正とする。取り込みは任意で、依存のタグを上げるだけなら何も変わらない。手順は [upgrading.md 例 27](upgrading.md#例-27-v1311--v1320画面の文言の変更と英語表示の修正)。

- **画面の文言の変更（#1266）を使うアプリ**。画面・サーバー・migration を一組で取り込む。従来の組の `0018`・参加の組の `0007` を自分の業務の表で使っているアプリは、**自分の番号を変えず、取り込む側の番号を変える**。
- **自分の Vite の設定を持つアプリ**。`messageOverrides()` は `paraglideVitePlugin` の後ろに置く。Paraglide の版が違って生成コードの形が想定と違うと、ビルドが止まる（[message-overrides.md](recipes/message-overrides.md) 1 節）。
- **認証なしで読める口が 1 つ増える**。`GET /api/message-overrides` はログイン前の画面のために、変えた文言と照合値を返す。変えた文言に、公開して困る内容を書かない。
- **英語表示を使うアプリ**。ユーザー管理・監査ログの表、添付、日報、グラフの修正は、文言の変更と別に取り込める。
- **確かめ方**: 管理者で文言を 1 件変え、ログイン前の画面を含めて別のブラウザーで出ること。標準へ戻すと元の文言に戻ること。

## v13.1.1

CHANGELOG [13.1.1] を正とする。修正はテンプレート側だけで、依存のタグを上げるだけでは直らない。

- **日英の切り替えを持つ、テンプレートから作ったアプリ**。`locale.ts` と `(app)/+layout.ts` を一緒に取り込む（`syncLocaleFromProvider` が世代の引数を取るようになった、#1264・#1265）。新しい `locale.ts` は `@banto/forms` の `hasUnsavedChanges`、`@banto/admin-core` の `uiSettingConflict`、テンプレートの `src/lib/banto/navigationSettled.svelte.ts` を使うので、古い版から写したアプリはこれらがあることを先に確かめる。
- **確かめ方**: 2 台（または 2 つのブラウザー）で同じアカウントの言語を別々にして、片方を再読み込みしても `ui.locale` が書き換わらないこと。英語表示でユーザー管理の新規作成を空のまま送信し、エラー文言が英語になること（#1267）。

## v13.1.0

- **banto-industrial / Hub、temp-scada など独自のダッシュボードを持つアプリ**。別窓の NVDA 読み上げ修正を取り込む場合は、元の窓のフォーカス戻し、別窓の見出しへのフォーカス、Windows の `Builder::wait_for_ready` と `banto://panel-ready` の通知を一緒に取り込む（#1224、#1225）。プラグインの待機設定は既定で無効。[別窓のレシピ](recipes/panel-windows.md) を参照。
- **PostgreSQL で稼働する下流**。管理者が「設定 → データ管理」で DB と添付を一組でバックアップできる。導入する場合は画面とサーバーの配線を取り込み、保存先・DB 識別子・PostgreSQL ツールを設定する。[バックアップ運用](recipes/database-backup.md#postgresql-利用時のバックアップ運用) に、保管内容の検査、隔離復元、候補作成の手順がある。本番切替は保留中。

## v13.0.0

- **参加アプリの認証方式の保存（#1212）**。v12.0.0 で `without_local_accounts()` のサービスを使っている場合、
  ログインを必須にする保存を `JoinerRole::admin_login_probe` で作った probe の `require_login` に移す。
  ログイン必須のまま自動ログイン設定だけを変えるフォームも、認証設定全体を保存するなら管理者の資格を再入力して同じ probe を通す。参加側の REST・Tauri・CLI 共通の手順は
  [参加のレシピ §3](recipes/join-shared-identity.md#3-ログイン無しで始まり発行元のログインに切り替える)。
- ログイン無しモードの権限だけを変更する場合は、従来の `set_auth_disabled_permissions` で保存できる。管理者の資格の再入力は不要。
- Tauri の identity コマンドは `AuthState::authenticate_external_with_link` を 1 回呼び、そのセッション・権限・
  接続状態を応答に使う。切断時も復旧時も REST と同じ照合結果で帯を更新できる。

## v12.0.0

CHANGELOG [12.0.0] を正とする。**major**（`banto-admin-services`・`banto-server` の公開の型に、網羅の `match` や
struct リテラルを書いているソースを壊す追加がある。[upgrading.md 例 23](upgrading.md)）。

- **共通の利用者管理（#1195、ADR-0042）の部品を足した**。新しい crate `banto-identity` と、既定で off の
  feature `identity`（`banto-admin-services`・`banto-server`）、参加の migration の組。**テンプレートのアプリは
  今の組のままで、既存の migration・既存の DB は変わらない**。使わなければ、下の「ソースを直す所」だけが要る。
- **ソースを直す所（破壊的）**:
  - **監査の `actor_uid`**: `AuditActor` に公開フィールド `uid` が増え、`AuditActor::account` は `(username, id, uid, role)`、
    `ActorSession` に `account_uid`、`AuditEntry` に `actor_uid`、`AuditLogEntry` に `actor_uid`。struct リテラルは
    `uid: None`・`actor_uid: None` を足す。**migration `0017_audit_log_actor_uid.sql`（両方言）を、自分の migration を
    持つアプリは取り込む**（取り込まないと監査の書き込みが失敗する）。既存の行は NULL のまま。
  - **`UiSettingsOwner::Subject(String)`**: 網羅の `match` に腕を足す（テンプレートの `config_editor_of` も同じ）。
    従来の組・従来の DB の `acct:<users.id>` の挙動は変わらない。
  - **`banto_server::LoginOutcome`** に `IdentityUnreachable`・`IdentityUnverified` が増える（網羅の `match` に腕を足す。
    自前のアカウントのアプリでは出ない）。
  - `JoinerConfig::new` が `AuditLogService` を取る（feature `identity` で参加のアプリを書いたときだけ）。
- **後回しにしたこと（#1212）**: 参加のログインへの切り替えの前の「運用の管理者がこのアプリに入れる」確かめを
  コードで強制する口と、Tauri 向けの権限と接続の状態を 1 組で返す公開の口は、**まだ無い**。テンプレートに参加の配線が
  無く試験を置けないため、下流が参加の配線を書く段で着手する。それまで手順（下）は配線の側で守る。

- **参加のアプリへの切り替え（#1195、ADR-0042）**。手順の全量は
  [join-shared-identity.md](recipes/join-shared-identity.md)（日・英）。テンプレートは参加の配線を持たないので、
  下の全部が下流の作業になる。
  - **migration**: 参加には `core/migrations-joiner-sqlite/`・`-postgres/` の組を写し、`db.rs` の `MIGRATION_SET` を
    `MigrationSet::Joiner` にする（`migrate!` の向き先はこの定数で決まる）。下流が足した業務の migration は基準版
    （6）の後に足し、表の名前を `scripts/lib/migration-sets.mjs` の `JOINER_APP_TABLES` に書く。土台の表を変える
    ときは両方の組に足す（一致の検査が見る一覧は同じファイル）。
  - **既存の DB は持ち越さない**: 参加の組の新しい DB へ移す。従来の DB を向けた起動は migration の検査で止まり、
    違う組の DB への復元は断られる。
  - **従来の DB のまま参加に切り替えると、個人の UI 設定（ドックの配置）の保存は 500 になる**。移すときは、
    `acct:<users.id>` の行を、**確認済みの旧アカウント↔発行元の `account_uid` の対応**で `sub:<account_uid>` へ
    写す（レシピの SQL）。**同じ名前だけでは引き継がない**。対応が確かめられない旧設定は、古い DB のファイルを
    残して保全する。
  - **発行元で消えた人の UI 設定の行は残る**。消すなら `DELETE FROM ui_settings WHERE owner = 'sub:<account_uid>'`。
  - **参加のアプリもログイン無しモードを持つ**: 新しい DB は `auth.disabled=true`・`auth.disabled_role=admin` で
    始まる。発行元のログインへ切り替える保存は `SettingsService::without_local_accounts()` で行い、保存の前に
    配線が 2 つを確かめる: 発行元（設定があり、確かめられる応答が返る）と、**少なくとも 1 人の運用の管理者が、
    切り替えた後と同じ経路（同じ `aud`・ロールと権限の一覧）でこのアプリに新しくログインでき、このアプリの
    管理の権限を持つこと**。「発行元は応答するが、このアプリでは管理者でない」なら保存しない（ローカルの
    `has_admin` の確かめが無いので、誰も設定を戻せなくなる）。ヘッドレスは起動の前に自分の CLI で切り替える
    （`create-admin` は無い）。`auth.disabled=true` へ戻す手順も持っておく。
  - **編集中の設定の下書きは、切り替えの前に反映するか解除しておく**: ロックの持ち主は文字列で比べるので、
    旧 `acct:`（とログイン無しの `local`）のロックは新しい `sub:` に引き継がれない。下書きの本体は残る。
  - **Tauri の配線（下流が書く）**:
    - UI 設定の持ち主は、発行元が確かめたセッションの `sub` で `UiSettingsOwner::Subject` を作る。`sub` が
      無ければ断る（名前や `Local`・共用へ落とさない）。
    - identity のコマンドは、**権限と `identityLink` を同じ時点の値で返す**。公開の `AuthState::identity_link` は
      呼んだ時点の値で、照合と別に読むと**どちらの順でも**ずれる（照合の後に読むと、復旧で古い権限と `verified` が
      並んで帯が誤って消える。先に読むと、正常 → 初めてのタイムアウトで `verified` のまま通り、切断の始まりを
      見逃す）。**照合と同じ記録から権限と接続の状態を返す公開の口が要る（今は無い）**。それまで、この 2 つの口の
      組み合わせで identity の読み取りを作らない。
    - **`JoinerConfig::request_timeout` を変えたら**、`createIdentityLinkMonitor` の `timeoutMs`（既定 50 秒）と
      HTTP の provider の `identityLinkTimeoutMs`（既定 55 秒）も `request_timeout × 4` ＋余裕に合わせる
      （読み直しの間隔 60 秒より短く）。
  - **外すもの**: デモの seed（`items`）、アカウントの口（`users_router`・`extra_auth_router`。`status` は
    `joiner_auth_status_router`）、`create-admin`。`Startup.users` は `None`（`Option` に合わせる）。
  - 参加のセッションは、REST の設定の下書きを編集できる（編集者は `sub:<account_uid>`）。

## v11.7.0

CHANGELOG [11.7.0] を正とする。

- **画面の中で PDF を描くオプションのパッケージ `@banto/pdf-viewer-svelte` を足した（#1189、ADR-0041）**。足すだけで、使わなければ何も変わらない。
  - **入れ方**: 他の `@banto/*` と同じ git タグ＋ `path:` 指定（例: `github:tyaro/banto#v11.7.0&path:packages/pdf-viewer-svelte`）。
    実行時の依存として **`pdfjs-dist`（Apache-2.0）が一緒に入る**（`@banto/*` で唯一）。
  - **worker・CMap・標準フォントは自分の配信元から配る**（CDN は使わない）。Vite のプラグイン
    `pdfjsAssets()`（`@banto/pdf-viewer-svelte/vite`）を `vite.config.ts` の `plugins` に足すと、`/pdfjs/<pdfjs-dist の版>/` に出る。
    コンポーネント側は `pdfjsAssetUrls('/pdfjs/')`（`resolve('/')` を前に付ける書き方はレシピを見る）で URL を作る。
    URL に版が入るのは、更新前から開いていた画面が新しい版の worker と組み合わさって開けなくなるのを防ぐため。
  - **CSP は変えなくてよい**（`banto-serve` の CSP の下の e2e で確かめ済み）。
  - **`@napi-rs/canvas` を入れない設定を勧める**: pnpm のワークスペースのルートの `package.json` に
    `{ "pnpm": { "ignoredOptionalDependencies": ["@napi-rs/canvas"] } }` を足す（Node で描くときだけ使う大きなネイティブのバイナリで、ブラウザーでは要らない）。
  - **`banto-serve` で配るアプリでは WebAssembly（`wasmUrl`）は使えない**: `'wasm-unsafe-eval'` が CSP で許されていないため。
    `wasmUrl` を渡さなければ pdf.js は WebAssembly なしで動く（JPEG 2000・JBIG2 の復号などに使うだけ）。自前のサーバーで CSP を決めているアプリだけ `pdfjsAssets({ wasm: true })` で配れる。
  - テンプレートから作ったアプリ（`full`）は、ビルドの出力に `pdfjs/<版>/`（約 3.5 MB）が増え、`/ui-demo` の基準画像が変わる。
    `pnpm scaffold --preset minimal|standard|display` は見本と一緒に外す。WebView2 とタッチの実機は下流で確かめる。
  - 詳細は [pdf-viewer.md](recipes/pdf-viewer.md)。

## v11.6.0

CHANGELOG [11.6.0] を正とする。

- **`banto-serve backup --out <path>` で、アプリを起動せずにバックアップをファイルへ書き出せる（#1176）**。足すだけで、今までの呼び方はそのまま動く。
  - **終了コード**: 0 = 作成、1 = 失敗、2 = 引数の誤り。
  - 出力先が既にあれば上書きしない。ハードリンクを作れないファイルシステム（exFAT など）の出力先は断るので、内蔵ディスクへ書き出してから手でコピーする。
  - migration は適用しない。DB が無ければエラーにする（新しい DB は作らない）。
  - 監査に `backup` を `cli` で 1 行残す。PostgreSQL は明示エラーにする。
  - 公開 API は追加のみ: `BackupService::create_to`・`BackupService::unsupported_on_postgres`・`admin_template_core::offline_backup`。
  - **派生アプリが `banto-serve` を自前の bin で包んでいる場合**は、この新しいサブコマンドを取り込める。
    詳細は [database-backup.md](recipes/database-backup.md) の「アプリを起動せずにファイルへ書き出す」。
- **ログイン不要モードのバックアップのリストアを断るときの文言を直した（#1177）**。挙動は同じ（断る）で、案内だけが、
  取り込みでは使えない `create-admin` から、「バックアップを作った側で先に管理者を作ってログイン必須に切り替え、
  バックアップを作り直す」に変わった。移す手順は [database-backup.md](recipes/database-backup.md) に足した。
- **`serde_json` の勧告（RUSTSEC-2026-0649・0650・0659）と yank 済みの `serde` を、lock の更新で解消した**。
  派生アプリは `cargo update -p serde_json -p serde` を実行し、`cargo audit` で確かめる。

## v11.5.0

CHANGELOG [11.5.0] を正とする。

- **デスクトップ版で、任意の場所のバックアップファイルを取り込める（#1169）**。足すだけで、今までの呼び方はそのまま動く。
  - **新しい Tauri コマンド `backups_import`**（admin。監査の action は `import`、resource は `backups`）。
    `src-tauri/src/lib.rs` を取り込んでいるアプリは、コマンドの登録と、設定 → データの「ファイルから取り込む」を取り込む。
  - **`banto_admin_services::backup::BackupService::import_from_bytes`** と **`MAX_BACKUP_UPLOAD_BYTES`**（256 MiB。
    LAN のアップロードと同じ上限）が増えた。整合性・必須の表・マイグレーション履歴・埋め込み添付を検査してから保存する。
  - **予約ファイル名を大小文字を区別せずに照合する**: `list` は大小違いの `restore-pending` を一覧に出さず、`read`・
    `stage_restore_from_file` は断る。大小違いの名前でバックアップを置いていたアプリは、名前を変える。
  - **`src-tauri` の `percent_decode`・`required_header_field` を、添付（M20）の区画の外へ移した**。`backups_import` が
    使うため、添付を外す構成でも残す。`lib.rs` を区画単位で外している派生アプリは、この 2 つを消さない。
  - **置き換えられる自前実装**: 派生アプリが同じもの（任意の場所のバックアップの取り込み）を `apps/` に作っていれば、
    上流のものに置き換えられる。
    置き換えるときは、自前のコマンド（同じ名前 `backups_import` なら特に）と画面のボタンを外し、二重に登録しない。
    上流のものには自前の版と違う点がある: 256 MiB を超えるファイルは読む前に断る、保存先のフォルダにハードリンクを
    作れなければ（exFAT など）取り込みを断り「フォルダを開く」から手でコピーするよう案内する、取り込む前に
    整合性・マイグレーション履歴まで検査する。手で置く手順は [database-backup.md](recipes/database-backup.md) にある。

## v11.4.0

CHANGELOG [11.4.0] を正とする。

- **内蔵バックアップに添付ファイルが入る（#1162）**。足すだけで、今までの呼び方はそのまま動く（その場合は今までどおり DB だけ。
  ただし、添付を 1 件以上含むバックアップは、添付フォルダを渡していない配線では予約も適用も断る。下の「断る場合」）。
  - **配線を足す**: 自分で `BackupService` を組み立てているアプリ（banto-industrial の各アプリ）は、添付を使うなら
    `BackupService::new(..).with_migrations(..).with_attachments_dir(<添付フォルダ>)` と、起動時の
    `apply_pending_restore_at_startup_with_attachments(db_path, manifest, Some(<添付フォルダ>))` に替える。
    添付フォルダは `AttachmentsService::new` に渡しているのと同じもの（SQLite は `banto_attachments::sqlite_base_dir(db_path)`）。
    テンプレートを取り込んだアプリは `startup::sqlite_attachments_dir` ごと取り込めばよい。
    替えなければ、添付の行がある DB のバックアップは一覧に「添付を含まない」と出る。
  - **バックアップのファイルが大きくなる**: 添付の合計の分だけ増える。保存先の空き容量と、世代の残し方を見直す。
    LAN のブラウザからのアップロード（256 MB まで）・ダウンロード（全体をメモリに読む）の上限は変えていない。超えるものは
    サーバの `backups/<DBファイル名>/` に直接置いて「このバックアップからリストア」を使う。
  - **古いバックアップは添付を戻さない**: この版より前に取ったバックアップ（一覧に「添付を含まない」）は、今までどおり
    DB だけを戻し、添付フォルダには触らない。
  - **作成が失敗することがある**: 添付の行はあるのに実体が無い・サイズや SHA-256 が違うと、その回のバックアップは失敗する
    （一覧に出ない。監査ログに `backup`・結果 `failed`）。実体を手で消した・別の所へ移した DB では、先に行を片付ける。
  - **リストアは添付フォルダを入れ替える**: 適用のとき、`attachments` の隣に `attachments.restore-staging`・
    `attachments.restore-old` を一時的に作る（終われば消える）。今の DB と添付が食い違っていて適用前の自動バックアップに
    添付を入れられないときは、`attachments.pre-restore-<日時>` に今の添付のコピーが残る。
  - **断る場合（予約は残り、今の DB と添付には触らない）**: ① 添付を 1 件以上含むバックアップを、添付フォルダを渡していない
    配線（今までの `apply_pending_restore_at_startup`、`with_attachments_dir` なしの `BackupService`）で戻そうとしたとき。
    ② DB と同じフォルダの直下に、自分の DB（と `-wal`・`-shm`・`-journal`・`*.lock`）以外の SQLite ファイル（先頭が
    `SQLite format 3` のもの。名前は問わない）か、中身を読めないファイルがあるとき。同じフォルダの DB は添付フォルダを
    共有するので、片方のリストアがもう片方の添付を入れ替えてしまう。**DB のフォルダに別の SQLite ファイル（自前の DB・
    DB のコピー）を置いているアプリは、置き場所を別のフォルダに変える。**
  - **後片付けが終わるまで予約できない**: 前回のリストアの後片付けが終わっていない間（`backups/<DB名>/restore-in-progress` が残っている間）は、
    `stage_restore_from_file`・`stage_restore_from_bytes` が理由付きのエラーを返す（再起動で続きを行う）。
  - **添付フォルダの、行の無いものは移される**: 今の DB の `attachments` の行が指さないもの（行の無い実体、ほかの名前の
    ファイル、サブフォルダ）は、適用のときに消さずに `attachments.pre-restore-<日時>` へ移す（移せなければ適用しない）。
    添付フォルダに自前のファイルを置いているアプリは、リストアのたびにそれが移されるので、置き場所を変える。
  - **起動時の適用のエラーの型が変わった**: `apply_pending_restore_at_startup_with_attachments` は
    `Result<_, StartupRestoreError>` を返す。`NotApplied` は今までどおりログに出して起動を続けてよい。
    **`Unrecovered`（`err.must_stop_startup()` が真）のときは起動を止める**（添付フォルダを入れ替えた後で元に戻せず、
    DB と添付が食い違っている。印と `attachments.restore-old` は残っていて、次の起動が巻き戻す）。テンプレートの
    `banto-serve` と Tauri の `run()` が見本。今までの `apply_pending_restore_at_startup` の戻り値は `BantoError` のまま。
  - **型の欄が増えた**: `BackupInfo`・`PendingRestoreInfo` に `attachment_count`（JSON は `attachmentCount`）、
    `AppliedRestoreInfo` に `restored_attachment_count`。構造体リテラルで作っている所と、`..` の無い分解パターンは
    欄を足す（ソース互換の例外。既存の関数の呼び出しは変更不要）。`banto_server::routes::record_failed_as` が増えた。
  - migration は増えない。PostgreSQL は今までどおり対象外。旧版のバイナリは、この版で取ったバックアップも DB として
    リストアできる（埋め込みの表が DB に残るだけで、添付は戻らない）。
  - **バイナリの切り戻しと、バックアップからの復旧は分けて考える**: 旧版は埋め込みの添付を展開しないので、旧版の機能
    だけでは添付込みの復旧にならない（戻した DB と残った添付フォルダが別の時点になりうる）。上げる前にアプリを止めて
    同じ時点の DB ファイルと `attachments` フォルダを一緒にコピーして残しておくか、添付入りのバックアップはこの版で
    DB と添付を一緒に戻してから旧版へ切り戻す。

## v11.3.2

CHANGELOG [11.3.2] を正とする。固有の追従作業は無い（依存のタグを上げるだけ）。

- 依存の警告（#1158）: 上流は自身のロックファイルで、eslint 経由の `cross-spawn`・`minimatch` の勧告と、yank 済み・unsound の crate（`sha2`・`rustix`・`pin-project-lite`）を解消した。派生アプリの依存は自身のマニフェストとロックファイルで決まるので、タグを上げても派生アプリの警告は消えない。上流のロックファイルを丸ごと写さず、自分の側で該当する依存を更新してロックファイルを解決し直し、`pnpm audit`・`cargo audit` で消えたことを確かめる。

## v11.3.1

CHANGELOG [11.3.1] を正とする。固有の追従作業は無い（依存のタグを上げるだけ）。

- ピッカー（`watchAnchoredPopover`）を使う画面: 長い値の入った狭い入力欄からキーボードでピッカーを開いても、開いた直後に閉じなくなる（#1153）。

## v11.3.0

CHANGELOG [11.3.0] の消費側への注意を正とする。以下は下流向けの補足（宛先があるものは見出しに書く）。

- **派生アプリからの要請 #1144**: この版に入った。
  - `detect_mime` が先頭 `%PDF-` の本体を `application/pdf` と判定する。これまでは `application/octet-stream`。`application/octet-stream` を前提に「一般のファイル」と扱うコード（アイコンの出し分けなど）は `application/pdf` も扱うよう見直す。
  - 既存の行の mime は変わらない（移行しない）。v11.3.0 より前にアップロードした PDF は `application/octet-stream` のまま。拡張子での判定を残すならそのため。
  - ダウンロードは引き続き `Content-Disposition: attachment`。PDF はサムネイルの対象外。
  - admin-template を取り込んだアプリは `getAttachmentBlob(meta)` を使える。CSP の `connect-src 'self'` が `blob:` の fetch を拒むため、pdf.js などにはこちらで Blob を渡す。
  - migration は増えない（v11.2.0 の DB はそのまま）。capability・CSP も変わらない。旧版（v11.2.0）のバイナリで同じ DB を開ける。ただし v11.3.0 の間に登録した PDF の行の mime は `application/pdf` のまま戻らない（旧版のダウンロードも保存済みの mime を `Content-Type` に使う）。

## v11.2.0

CHANGELOG [11.2.0] の消費側への注意を正とする。以下は下流向けの補足（宛先があるものは見出しに書く）。

- **派生アプリからの要請 #1140・#1141**: 2 件ともこの版に入った。
  - **#1140**: `attachment_wiring::AttachmentCaller` に `permissions: &SessionPermissions` が増えた。`AttachmentCaller { … }` を構造体リテラルで作っている所は欄を足す（`&SessionPermissions::none()` 等）。権限キーで親のレコードの可否を決めるリソースは、両経路のガードを触らずフックだけで判定できる。Tauri の添付の 5 コマンドは、照合の間にスロットが付け替わると `Unauthorized`。
  - **#1141**: 削除の後のフック `after_attachment_delete` と入口 `delete_attachment` が増えた。経路で `state.attachments.delete(..)` を直接呼んでいたら `delete_attachment` に差し替える（`attachment-guard` で落ちる）。両経路に手で足していた削除後の後始末はフックへ移せる（ベストエフォート。完了・再試行は保証しない）。
  - migration は増えない（v11.1.0 の DB はそのまま）。capability・CSP も変わらない。旧版（v11.1.0）のバイナリで同じ DB を開ける。テンプレートを取り込んだアプリをソースから戻すときは、テンプレートの変更と依存のタグを一緒に戻す（依存だけ v11.1.0 にすると `recheck_role_at_least_with_permissions` が無くてビルドできない）。

## v11.1.0

CHANGELOG [11.1.0] の消費側への注意を正とする。以下は下流向けの補足（宛先があるものは見出しに書く）。

- **banto-industrial の Hub（要請 #1122・#1127・#1128）**: 3 件ともこの版に入った。いずれも足すか直すだけで、hook を使わない構成の既定の動きは変わらない。
  - **#1122**（`banto-tauri-panel`）: `on_window_created` を使う `open` が、窓を hook と `navigate` の前に登録する。最初の読み込みが失敗した窓の id が `list` に残らない。API の変更はないが、hook の利用者に見える挙動は変わる: hook と `navigate` の実行中の窓の id も `list` に載る（載ったことを「準備完了」とみなさない）。準備中の同じ id への `open` は `Err`（`panel <id> is still opening`）。
  - **#1127**（`@banto/dock-svelte`）: パネルの caps `popOut: false` で、そのパネルの ⧉ だけを出さない（`undock` は変わらない）。
  - **#1128**（`@banto/admin-core`・`banto-tauri-panel`）: `sharePanelSession` と `createPanelSessionAuthProvider`、plugin `open` の `fragment` で、HTTP の origin に開くパネルの窓へセッションを渡せる。手順は [recipes/panel-windows.md](recipes/panel-windows.md)。実機（Windows 11 の WebView2、`tauri dev`）で窓をまたぐ `BroadcastChannel` の到達と `fragment` の受け渡し、hook の経路を確かめた（#757）。Hub の HTTP のログインとの連携（ログアウト・別の利用者での再ログイン・メインの窓の再読み込み）と配布版は、banto では確かめていない（下流で確かめる）。
  - migration は増えない（v11.0.0 の DB はそのまま）。capability・CSP も変わらない。
- **テンプレートを取り込む下流**: #1129 で `Services` に `resources` が増える。添付先を足したアプリは 3 つの認可フックを書き換える（CHANGELOG の消費側への注意 1）。

## v11.0.0

CHANGELOG [11.0.0] の移行の手順・消費側への注意と、upgrading の例 22 を正とする。以下は下流向けの補足
（宛先があるものは見出しに書く）。

- **banto-industrial の Hub（#1394、`createDockLayoutStore` の `load()` の失敗）**: 失敗（`provider()` が投げた・`get` が reject・例外）のとき、
  既定では今の表示・localStorage の写し・基準・待っている書き込みに触らなくなった（今までは「保存値なし」と同じに扱い、
  既定で上書きしていた。major の理由）。失敗は新しい任意の `onLoadError(error)` で 1 回知らされる（再試行はしない）。
  - **失敗のときは表示を残し、`onLoadError` で知らせる。** 読み込みの前や途中に利用者が変えた配置は、そのまま書かれる。
  - **`userWinsOverLoad: true`** の使いどころ: 答えが届くまでの間に利用者が配置を変えられる画面（Hub）で、利用者の操作を
    provider の答えで巻き戻したくないとき。`load()` を始めてから答えが届くまでの間に利用者の変更があれば、答えを捨てて
    利用者の配置を残し、そのまま書く。既定は `false`（今までどおり provider の値が勝つ）。
  - **読み込み中の操作を許す画面では、`onLoadError` で既定に戻さない。** 予約済みの書き込みがあると、表示だけ既定に戻り、
    予約した変更が保存されて表示と保存値がずれる。今の表示を残して知らせるだけにする。
    読み込み中に操作させない画面だけが、`onLoadError` の中で `target.layout = target.defaultLayout` を入れてよい。
  - **`resetLayout()`・`replaceLayout(…, { commit: 'reset' })` は使わない**（保存値を既定で上書き・削除するので、GET が一時的に
    失敗しただけで保存済みの配置を失う）。
  - 正は [packages/dock-svelte/README.md「配置の保存」の「読み込み」](../packages/dock-svelte/README.md)。
  - migration は増えない（v10.4.0 の DB はそのまま）。capability・CSP も変わらない。
- **SCAN-monitor・temp-scada**: `createDockLayoutStore` を使わなければ版上げだけ。

## v10.4.0

CHANGELOG [10.4.0] の移行の手順・消費側への注意と、upgrading の例 21 を正とする。以下は下流向けの補足
（宛先があるものは見出しに書く）。

- **SCAN-monitor（文書タブの要請、#1114）**: `@banto/ui` の `Tabs` に文書タブの任意機能（`TabItem` の `closable`・`dirty`、
  `Tabs` の `confirmClose`・`onclose`・`emptyFocus`・`messages`、`requestClose(id)`）を足した。使い方は
  [packages/ui/README.md「文書タブ」](../packages/ui/README.md#文書タブtabs-の閉じる操作未保存1114)、見本は
  `/ui-demo/document-tabs`（`tabsMessages` を `messages` に渡す）。追加のみで、タグを上げるだけなら追従は不要。
  migration は増えない（v10.3.0 の DB はそのまま）。capability・CSP も変わらない。
- **未確認（下流の実機で確かめてほしい）**:
  - WKWebView（macOS の Tauri）での IME: 変換中のキー（`isComposing`・`keyCode` 229）を閉じる操作にしていないが、
    実機の WKWebView での変換確定の Enter・Delete は未確認。
  - `display: contents` の tablist の、支援技術（VoiceOver・NVDA など）での読み。閉じるボタンを tablist の外に置き
    CSS の `order` で並べているので、読む順と見た目の順が合っているかを確かめる。
- **banto-industrial・temp-scada**: 文書タブを使わなければ版上げだけ。

## v10.3.0

CHANGELOG [10.3.0] の移行の手順・消費側への注意と、upgrading の例 20 を正とする。以下は下流向けの補足
（宛先があるものは見出しに書く）。

- **`Builder` の型の書き方（banto-industrial・temp-scada に共通）**: `banto-tauri-panel` の `Builder` が型引数 `R` を持つ
  ようになり、`build` は型引数を受けなくなった。`.plugin(Builder::new()...build())` は推論されるので変更不要。
  `Builder` を型として書いている所は `Builder<tauri::Wry>`、`build::<tauri::Wry>()` は `Builder::<tauri::Wry>::new()...build()`。
  capability は増えず、コマンドの引数・戻り値も変わらない。migration は増えない（v10.2.0 の DB はそのまま）。
- **banto-industrial（Hub の pop-out）**: パネルの窓の URL を決める口 `Builder::url`・`url_on_main_origin` と、窓を作った
  直後・最初の読み込みの前に手を入れる口 `Builder::on_window_created` は、Hub の pop-out で使う口。使い方は
  [recipes/panel-windows.md](recipes/panel-windows.md)。外の origin のパネルの窓は IPC を使わない前提なので、capability は不要。
  口の経路（`about:blank` → 口 → navigate、証明書 pin が最初の読み込みに間に合うこと、口が失敗したとき窓が残らないこと）の
  実機は Hub 側（banto-industrial#1281）で確かめる。
- **temp-scada**: pop-out を使っていなければ版上げだけ（`Builder` の型の書き方も当たらない）。

## v10.2.0

CHANGELOG [10.2.0] の移行の手順・消費側への注意 5 項目と、upgrading の例 19 を正とする。以下は下流向けの補足
（banto-industrial・temp-scada に共通。宛先があるものは見出しに書く）。どちらもまだ v9.1.1 なので、
先に下の v10.0.0・v10.1.0 の節を済ませる（v10.2.0 までまとめて上げてもよい。その場合も 3 つの節を順に確かめる）。

- **`ThemePreset` の網羅**: `'control-room'` が増えた。`switch` を網羅している・`Record<ThemePreset, …>` を書いている所は
  型エラーになるので、`'control-room'` の分を足す（control-room を出さないアプリは `standard` と同じ扱いでよい）。
- **見出しの `<span>`（#1092）**: `SurfaceCard` の見出しの `<h2>`、`Modal`・`Drawer` の見出しの `<h3>` の中に `<span>` が
  1 つ増えた。見た目・読み上げは同じ。見出しを子セレクタで指している自前の CSS と、DOM のスナップショット・`innerHTML` を
  見ている試験だけ直す。文字・ロール・名前で探している E2E はそのまま通る。
- **入れ子のプリセット（#1092・#1094）**: glass の画面の中に、別の `data-banto-preset` を付けた要素を置いていれば、
  その中の grid の面とぼかしが変わる（直る）ので基準画像を作り直す。入れ子にしていなければ変わらない。
- **tauri 2.13（#1105）**: 自前の `Cargo.lock`・`package.json` を持つ下流は、tauri の Rust の crate と npm の
  `@tauri-apps/api`・`@tauri-apps/cli` の major・minor を一緒に上げる（tauri の CLI がずれを断る）。Cargo の範囲指定は
  `"2"` のままなので、上げずに今の組のまま留まることもできる。`local_documents.rs` を写して `webview2-com`・`windows-core` を
  直接の依存にした下流は、0.39・0.62 のままにする（webview2-com の最新 0.39.1 が windows-core 0.62 のため。
  版がずれると crate が二重に入る）。
- **control-room（#1000）→ 監視用の部品を持つ下流（temp-scada・banto-industrial）**: 手順と責任分担は
  [recipes/control-room-downstream.md](recipes/control-room-downstream.md) が正。要点だけ:
  - Banto が持つのは配色・枠・発光のテーマ、公開の装飾クラス `.banto-title-plate`、汎用 UI 部品の見た目まで。
    状態ランプ・監視数値・状態の集計・対象の選択やクリックの通知・設備図やキャンバスの背景は下流の部品で、
    その部品が Banto のトークンと装飾クラスを**使う**。Banto から下流への依存は足さない。
  - 状態の色は v10.1.0 の状態の段のトークン（`--banto-<段>`・`-fill`・`-tint`）で示し、装飾のシアン・発光を
    状態の意味に使わない。control-room でも状態色は暗いテーマのまま。色だけに頼らず、状態名・アイコンを併記する。
  - 明暗の設定に関係なく常に濃色。自前の部品が `data-theme` の `light` を前提に値を直書きしていれば、トークンに寄せる。
  - 入れ子のプリセットの境界で止まるのは装飾だけ。面や文字の役割色まで戻すには `data-theme` も付ける。
    角のトークン（`--banto-radius-*`）と `color-scheme` は戻らない。
  - control-room も背景レイヤーも**試作**で、トークンの名前・props の名前・見た目は変わることがある。
    名前を広く使う前に、下流の側で 1 か所（自前の CSS の変数など）にまとめておく。
- **`WorkspaceBackground`（#1095）→ dock に監視画面を載せる下流**: `DockHost` の `background` に渡す。画像はアプリが配る
  （Banto は実設備の画像を同梱しない）。SCADA のキャンバス・設備図の背景は下流のもので、このレイヤーは触れない。
  一覧・入力・トレンドの描画面・ダイアログは不透明な面（`--banto-surface-overlay`）の上に置く。`ThreePaneDock` にはまだ口が無い。
- **scaffold で作った下流**: control-room はオプション資産 `controlRoom`（`minimal`・`display` が外す）。外したアプリには
  `applyPreset('control-room')` と `ThemePreset` の `'control-room'` が無い。生成先が `prettier --check` を通る修正
  （#1100・#1101）は、これから生成するツリーに効く。

## v10.1.0

CHANGELOG [10.1.0] の移行の手順・消費側への注意 7 項目と、upgrading の例 18 を正とする。以下は下流向けの補足
（banto-industrial・temp-scada に共通。宛先があるものは見出しに書く）。

- **#1075（grid の件数・集計の書き方）**: 既定が端末のロケールから 'ja' に変わる。日本語で表示する画面は見た目が同じ。
  英語などに切り替えられる画面でグループ化・集計を使っていれば、`messages.formatNumber` を渡す
  （`i18n.ts` を写している下流は `gridMessages()` を写し直せば入る）。
- **#1080（閉じた後に失敗した保存の知らせ）**: インライン編集の `onCellEdit` が reject しうる grid（PLC・タグへの書き込みを
  セルから行う一覧など）は、確定した直後に別のセルを開く・行が消える、の後で失敗すると、表の下に `role="alert"` の
  知らせが出る。自前のトースト・エラー表示と二重にならないか、`[role="alert"]` を数える E2E が外れないかを確かめる。
- **#1074（Glass）**: Glass を使う画面の visual の基準画像は作り直す（状態の文字色がわずかに変わる）。標準は変わらない。
- **`Required<GridMessages>`・`Required<UiMessages>`** を使っていれば、増えたキーを足す
  （grid 4 つ・ui の `pagination*` 10 個。CHANGELOG [10.1.0] A の「移行注意」）。
- **#1068・#1069・#1070 → 設備監視画面を検討している下流**（要請元）: 自前の黄の段・ランプの色は
  `--banto-caution*`・`--banto-<state>-fill` に、`rowClass` と自前の CSS で塗っている行の地は `rowTone` に、
  自前のページ送りは `Pagination` と `BantoGrid` の `pageSize` に置き換えられる。状態と段の対応・ランプの部品は
  下流が持つ（#1000 の分担どおり）。`-fill` は上に文字を載せない表示専用。ページ表示は client モードだけで、
  server モードの履歴は provider で切って `Pagination`（総数が分からなければ `pageCount` を省いて `hasNext`）を外で組む。
- **#1071 → 同上**（対策資料の PDF・部品手配のリンク）: 自前で opener・shell 系の plugin を足している下流は、
  `openExternalUrl`（既定は `https:` だけ）と `openLocalDocument`（資料のフォルダの中の `.pdf` だけ）に寄せられる。
  capability は scope つきの `opener:allow-open-url` だけにし、`opener:default`・`open-path` は入れない。
  自前の `Cargo.lock` には `tauri-plugin-opener` の系統で crate が 33 増える（Windows のビルドに入るのは 2 つ）。
  `local_documents.rs` を写すなら、Windows 限定の `webview2-com` 0.39・`windows-core` 0.62 を、下流の tauri・wry が
  引いている版に合わせて足す（版がずれると crate が二重に入る）。資料のフォルダの書き込み権限は運用で絞る（ADR-0040 §8）。
  Linux（WebKitGTK）では PDF は表示されない。
- **Tauri のコマンドを写す下流**: `local_document_open`・`documents_dir_get`・`documents_dir_set` を写したら、
  `scripts/verify-architecture.mjs` の一覧も写す（写さないと `pnpm verify:architecture` が落ちる）。

## v10.0.0

CHANGELOG [10.0.0] の移行の手順・消費側への注意 13 項目と、upgrading の例 17 を正とする。以下は下流向けの補足。

- **#1027 の `app.html` の「読み込み中」**と、それを消すルート layout・`hooks.server.ts` も下流に取り込む
  （CHANGELOG に案内あり）。
- **capability**: `banto-tauri-panel:allow-list`・`banto-tauri-panel:allow-close` を足す。
- **dock**: `DockLayoutStore` を自前で実装・モックしていれば `commit` の戻り値を Promise にする。
  `createPanelPopOut` に `storage` を渡し、`connect()` は dock のレイアウトを読み終えてから呼ぶ。
  #1060: dock に `overlayInset`。
- **#1029（二重起動の防止）**: デスクトップ版は同じ版の二重起動を防ぎ、データフォルダの DB を排他にする。
  コピーしたテンプレートは `instance_guard.rs` を写し、`run()` の最初に plugin を登録する。排他が効くのは
  ロックを実装したデスクトップ版同士だけ（版が違っても同じ DB を排他する）。ロックを取らないもの＝#1028 より前の
  デスクトップ版と `banto-serve` は守りの外なので、初めて新しい版を起動する前に、同じ DB を使うそれらを止め、
  以後も併用しない（`instance_guard.rs` の冒頭のコメント）。
- **#1059 → banto-industrial の Hub**: Modal・Drawer・CommandPalette が開いている間、外側は `inert` になり、
  トーストのボタン（「取り消し」など）も押せない。Hub の `/tags` の削除は 6 秒の猶予の取り消しをトーストにだけ
  出すので、猶予中にパレットを開いたままにすると取り消せない。版を上げるときに、試験用のタグで次の 3 つを
  確かめる: パレットを開かない／期限内に閉じる／期限を越えて開いたままにする。そして猶予中の取り消しを保証する
  形（猶予中はモーダルを開かせない／タイマーを止める／最前面から取り消せる）にする
  （tyaro の指摘 #1059 issuecomment-7232451014）。
- **#1059 → temp-scada の Inspector**: v10 では、DOM に残った登録済みのモーダルが背景を操作不能にし続ける
  可能性がある。右フライアウトが `hidden`・`inert` になってもタグ選択は DOM に残る（temp-scada #397 の
  `docs/reviews/dock-d2-leftovers-2026-11-26.md`）。v10 に上げるときに、広い幅でタグ選択を開いたまま dock の
  実測幅 1099 CSS px 以下へ縮め、選択を続けられるか、閉じる設計ならキャンバス・右ペインをクリックと Tab で
  操作できるかを確かめる。Esc・広い幅へ戻したとき・フォーカスの戻り先も確かめる（tyaro の指摘 #1067）。
- **#1057**: 知らせの要素の中に操作部を置かない。ConnectionBanner・StartupSplash・`+error`・ErrorState などを
  写した下流は写し直す。

## v9.3.0

- **→ banto-industrial#1281**: `banto-tauri-panel`（git 依存 `tag = "v9.3.0"`）と `createPanelPopOut` で配線する
  （レシピ `docs/recipes/panel-windows.md`、upgrading 例 16）。パネル id は ASCII 英数字と `-`・`_` の 64 文字まで。

## v9.2.0

- CHANGELOG [9.2.0] の「消費側への注意」: `isUsersAdminAvailable` → `isUsersAdminWritable`、
  `users.unavailable*`・`audit.unavailable*` キーの削除、空の一覧のボタン名、`computeDropRegion` の非推奨。

## v9.1.1

- **→ temp-scada**（#986）: 日本語の題名・標準／touch 密度で、dock の各タブの選択と ⋯・✕ を確かめる。
  dock のタブを写す visual の基準画像は変わりうる。

## v9.1.0

- **banto-industrial**: 自前の `ListenerWrites`・`RunningHub::shutdown_and_report` と 5 秒の受け入れを、
  `WriteLedger`（`stop_all_until`）と `stop_within` に置き換えられる（#980・#981）。
  `LedgerOutcome::running == 0` は、枠だけを共有する未登録の listener を別に止めていなければ、
  DB を閉じる根拠にならない。
- **#944**: パスワード欄の隣に表示・非表示のボタンが並ぶので、`getByLabel('パスワード')` は
  `{ exact: true }` にする。下線の検査はラッパーに対して行う（CHANGELOG [9.1.0] の移行の手順 2）。

## v9.0.0

- PR #972 本文の「下流への影響」8 点。
- **#939 → temp-scada**: `ThreePaneDock` の `defaultPlaces` で `pinDesignerDefaultPlaces` を置き換えられる。
- **#947 → banto-industrial**（PR #950、`BoundServer::from_listener`）: 通常の証明書更新は listener を作り直さず
  acceptor を差し替える。作り直すのは失効と本当の再作成だけ（PR #950 本文の移る手順）。
  v9.1.0 の #980・#981 で 5 秒の受け入れと `ListenerWrites` を置き換えられる（v9.1.0 の節）。

## v8.x 以前・版によらないもの

- v8 の分は CHANGELOG [8.0.0] の「消費側への注意」と upgrading、
  [docs/reviews/downstream-usability-d1-2026-11.md](reviews/downstream-usability-d1-2026-11.md) §6。
- **#925（v8.0.0）**: 自前の `Cargo.lock` を持つ下流は `libsqlite3-sys` が自動では上がらない
  （CHANGELOG [8.0.0] に案内あり）。
- **banto-industrial#1333（キオスク表示の窓の部品）は banto に入れない**（2026-11-26 オーナー判断、コメント済み）。
