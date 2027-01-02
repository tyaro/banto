# 派生アプリの更新レシピ（Banto の新版を取り込む）

作成日: 2026-10-01（Issue #221）

Banto を使うアプリ（banto-industrial の banto-hub・chronogazer など）が、Banto の新しいリリースを取り込む
ための手順書。対象読者は**派生アプリの作者**。Banto 側のリリース手順ではない
（タグ運用は [publishing.md](publishing.md)「タグ運用規約」、配布方式の判断は
[ADR-0011](adr/0011-git-tag-distribution.md)）。

> 本書は日本語のみ。リリースごとの案内の雛形は [release-notes-template.md](release-notes-template.md)、
> 版ごとの実際の変更は [CHANGELOG.md](../CHANGELOG.md)。特定の下流に固有の注意は
> [downstream-notes.md](downstream-notes.md)。

## 版ごとの必ずやること

**使い方**: 今の版より後、上げ先の版以下の行を、下（古い版）から順に全部見る。
表は、**今ある機能をそのまま動かし続けるための作業**の索引。当てはまる行は「詳しい手順」と、その版の CHANGELOG も読む。

**載せていないもの**: 新しい機能を使い始めるときに要る作業（例: v6.5.0 の監査の保留は migration 0008 と起動時の配線、
v13.2.0 の文言の変更は画面・サーバー・migration 0018 か参加の 0007 を一組で）と、見た目や挙動の確認だけのもの。
使う機能が入った版の CHANGELOG を読む。

- 「経路」は、作業がある取り込み経路（A: 依存、B: コピーしたテンプレート、C: DB・設定。[1 節](#1-最初に知ること-取り込み経路は-3-種類ある)）。
- 「〜するアプリは」の条件に当てはまらなければ、その作業は要らない。
- migration を適用した DB は、旧版に戻せない。戻すには更新前のバックアップが要る（[4 節](#4-db設定配布資産の移行)）。

### v5.0.0 以降

| 版 | 何が変わったか | 経路 | 必ずやること | 詳しい手順 |
| --- | --- | --- | --- | --- |
| v17.1.0 | 利用側の Svelte の最低版、帳票の印刷の余白 | A | `@banto/*` を使うアプリは、タグを上げる前に `svelte` を **5.62 以降**にする（`svelte-check` なども合わせる）。帳票を印刷するアプリは、改ページの位置を確かめる | [例 34](#例-34-v1701--v1710svelte-の最低版と帳票の余白など) |
| v17.0.0 | 検証エラーの通知にサーバーの理由が出る、縦積みの入力欄の高さ、添付のボタンの名前 | A・B | `message` を `validation failed` と比べる所を `body.kind` に直す。`Required<ChartMessages>`・`Required<AttachmentsMessages>` を埋める所にキーを足す。検索の表記ゆれを取り込むアプリで SQLite のプールを自分で作っているなら `register_search_functions` を呼ぶ。コメントを取り込むなら migration **0027**（参加の組は **0012**） | [例 32](#例-32-v1600--v1700検証の理由の通知とコメントまとめて編集など) |
| v16.0.0 | エラーのトーストは閉じるまで残る、内部エラーの応答の文が変わる、`users` に列が増える | A・C | `UsersService` を使うアプリは、タグを上げる前に標準の組の **0022〜0024** を入れる。`kind: "storage"` の `message` の文面に頼る所を直し、時間で消したいエラーのトーストは `durationMs` を指定する。Rust は 1.95 以上にし、増えた欄・列挙の値で落ちる所を直す | [例 31](#例-31-v1510--v1600アカウントの無効化ごみ箱などと既定の動きの変更) |
| v15.1.0 | 一覧の共有ビュー、盤で打った日付の確定 | A・B | `@sveltejs/kit` を 3.5.3 以降にするなら `src/hooks.client.ts` を取り込む。`DraftDateField` の入力部品を `>` で指す CSS があれば表示を確かめる | [例 30](#例-30-v1500--v1510一覧の共有ビューと盤の日付の確定) |
| v15.0.0 | 添付の新規 SVG の MIME が `image/svg+xml` に変わる | A・C | 添付の MIME で分岐する所は両方の値を扱う。テンプレートの migration を使うなら、DB と添付をバックアップする（0020・0021、参加の組は 0009・0010） | [例 29](#例-29-v1400--v1500ガント監査-csv端末と機械添付) |
| v14.0.0 | 表示言語の追加、「(なし)」グループのキーの変更 | A | `GroupEntry.key` を `"(なし)"` と比べる所を `EMPTY_GROUP_KEY` に。`MessageOverrideList` を組み立てる所に `texts_revisions` を足す | [例 28](#例-28-v1320--v1400表示言語の追加と英語表示の修正) |
| v13.0.0 | 参加アプリのログイン必須化の保存に、管理者の確認が要る | A | `without_local_accounts()` を使うアプリは `disabled=false` の保存を `require_login` に移す。ほかは作業なし | [例 24](#例-24-v1200--v1300参加アプリの認証設定の保存1212) |
| v12.0.0 | 共通の利用者管理の部品、監査の `actor_uid` | A・B・C | Rust の型の追加でコンパイルが通らない所を直す。自分の migration を持つアプリは **0017** を取り込む（無いと監査の書き込みが失敗する） | [例 23](#例-23-v117x--v1200共通の利用者管理の部品監査の-actor_uiduisettingsownersubjecta-と-b-と-crust-の型の破壊的変更) |
| v11.4.0 | 内蔵バックアップに添付が入る | A | `BackupInfo` などを構造体リテラルで作る所に欄を足す。添付を使うアプリは `with_attachments_dir` と起動時の適用を配線する | [CHANGELOG 11.4.0](../CHANGELOG.md#1140---2026-12-06) |
| v11.3.0 | PDF の添付の MIME が `application/pdf` になる | A | `application/octet-stream` を前提にした添付の扱いを見直す（登録済みの行は変わらない） | [CHANGELOG 11.3.0](../CHANGELOG.md#1130---2026-12-04) |
| v11.2.0 | 添付のフックに権限キー、削除の後のフック | B | `AttachmentCaller` を組み立てる所に `permissions` を足す。`attachments.delete` の直接の呼び出しは `delete_attachment` に替える | [CHANGELOG 11.2.0](../CHANGELOG.md#1120---2026-12-04) |
| v11.1.0 | パネルの窓へのセッションの受け渡し、添付の認可の修正 | A・B | #1129 を取り込むなら `Services` に `resources` を足す。visual の基準画像と、`on_window_created` を使う配線を確かめる | [CHANGELOG 11.1.0](../CHANGELOG.md#1110---2026-12-04) |
| v11.0.0 | dock の配置の読み込みに失敗しても、既定で上書きしない | A | `createDockLayoutStore` を使うアプリは、`load()` が失敗したときの画面を確かめる | [例 22](#例-22-v104x--v1100createdocklayoutstore-の-load-が失敗のとき既定で上書きしないa-だけ挙動の変更) |
| v10.3.0 | パネルの窓の URL をアプリが決める口 | A | `banto-tauri-panel` の `Builder` を型に書く所は `Builder<tauri::Wry>` にする | [例 20](#例-20-v102x--v1030banto-tauri-panel-のパネルの窓の-url-を決める口と読み込み前の口a-だけrust-の型の書き方) |
| v10.2.0 | 外観のプリセット control-room、tauri 2.13 | A | `ThemePreset` の網羅に分岐を足す。見出しの中身をセレクタで指す CSS・試験を直す | [例 19](#例-19-v101x--v1020外観のプリセット-control-roomワークスペースの背景レイヤー入れ子のプリセットの境界tauri-213a-と-b挙動の変更) |
| v10.1.0 | grid のページ表示、Glass の状態色 | A | 日本語以外の表示で集計を使うなら `formatNumber` を渡す。`Required<…Messages>` のキーを足し、Glass の基準画像を作り直す | [例 18](#例-18-v100x--v1010grid-のページ表示と-paginationrowtone状態の段のトークン外部の-url-と手元の-pdf-を開く口a-と-b挙動の変更) |
| v10.0.0 | モーダルの外側が `inert`、grid の NVDA 対応 | A・B | モーダル中に外側を操作させる画面、grid の Enter や絞り込みボタンの名前に頼る試験を直す。pop-out は capability を足す | [例 17](#例-17-v93x--v1000モーダルの外側の-inertgrid-の-nvda-対応pop-out-の直し単一起動a-と-b挙動の変更) |
| v9.1.0 | パスワード欄の表示・非表示の切り替え | A | パスワード欄をラベルの部分一致で探す試験は `exact: true` か `id` にする | [例 13](#例-13-v90x--v910パスワード欄の表示非表示writeledgerstop_withina-と-b挙動の変更) |
| v9.0.0 | grid がタッチ・ペンのタップで編集を始める | A | タップで編集させない grid は `editOnTap={false}`。テンプレートの migration を取り込むと 0016 が当たる | [例 12](#例-12-v80x--v900grid-のタッチペンのタップで編集touch-keys設定の下書きa-と-b-と-c挙動の変更) |
| v8.0.0 | **DB を作り直す**（旧版の DB とバックアップは読めない） | A・B・C | 残すデータは旧版で書き出し、`banto-serve` は新しい DB で先に `create-admin`。配線、`admin` という名前の試験、dock の配置の扱いを直す | [4.2 節](#42-v800-基準の作り直しdb-を作り直すデータの移行は無い)・[CHANGELOG 8.0.0](../CHANGELOG.md#800---2026-11-24) |
| v7.10.0 | grid の行選択・列の固定、欄の型の追加 | A | `FieldType`・`SchemaFieldType` を網羅する所に 3 種類を足す | [例 10](#例-10-v79x--v7100グリッドの行選択列の固定フォームの配置と欄の型a-と-b) |
| v7.9.0 | dock の拡張（保存形式に `version: 3`） | A・B | `Required<DockMessages>`・`Required<DockCapabilities>` を埋める。配置を自分で保存するなら `savedLayout()` を使う | [例 9](#例-9-v78x--v790dock-の拡張a-と-b) |
| v7.8.0 | UI 設定の書き込みの直列化 | A | Tauri のアプリは `createTauriUiSettings` に `getSessionRevision` を渡す | [例 8](#例-8-v77x--v780uisettings-の書き込みの直列化a-と-b) |
| v7.7.0 | dock の操作の作り直し、ユーザー個別の権限 | A・C | `DockPanelChange` と `DockMessages` の追加分、ドラッグの E2E を直す。自分の migration で `UsersService` を使うなら 0013 を取り込む | [例 7](#例-7-v76x--v770ユーザーへ個別に付ける権限と-dock-の自動で隠すa-と-b-と-c) |
| v7.6.0 | フローティングパネル、ヘッダーのメニュー項目 | A | `DockPanelChange`・`HeaderNavEntry` を網羅する所に分岐を足す | [CHANGELOG 7.6.0](../CHANGELOG.md#760---2026-11-18) |
| v7.4.0 | users の楽観ロック | A・C | `UsersService` を使うアプリは `users.version` 列（migration 0012）を足す。`UserSummary` のリテラルに `version` | [CHANGELOG 7.4.0](../CHANGELOG.md#740---2026-11-18) |
| v7.3.0 | items の楽観ロック、エラー種別 `conflict` | A・B・C | `ErrorBody`・`BantoError`・`ThemeDensity` の網羅を直す。テンプレートの items を使うなら migration 0011 | [CHANGELOG 7.3.0](../CHANGELOG.md#730---2026-11-17) |
| v7.2.0 | メニューバー表示、レコード履歴の充実 | A・C | `users` の `update` の監査 `detail` を読む処理と、`login.notice` を書く処理を確かめる。監査の新しい絞り込みは 0010 が要る | [例 6](#例-6-v71x--v720メニューバー表示とナビのグループa-と-b)・[CHANGELOG 7.2.0](../CHANGELOG.md#720---2026-11-17) |
| v7.1.0 | 一覧・詳細の共通化、クイック検索 | A | `ListParams { .. }` を全部の欄で組み立てる所と、`append_where` で件数を数えるサービスを直す | [CHANGELOG 7.1.0](../CHANGELOG.md#710---2026-11-14) |
| v7.0.0 | 日付・時刻の入力と期間の絞り込み | A・C | date の空は `null`。`into_error` の呼び出し、`FilterOp::Between` を直す。テンプレートの migration 0009 | [CHANGELOG 7.0.0](../CHANGELOG.md#700---2026-11-09)・[3.1 節の日付の項](#日付のフィールドv700date-time-pickers-pr-3) |
| v6.10.0 | アクセシビリティの修正、入力の見た目 | A | `BantoForm` の入力 ID・背景と、grid のセルのエラー表示に頼る画面や試験を確かめる | [CHANGELOG 6.10.0](../CHANGELOG.md#6100---2026-11-05)・[3.1 節](#31-a-共通パッケージクレートの更新) |
| v6.9.0 | Windows のインストーラの既定が perMachine | B | `tauri.conf.json` などを取り込むなら、インストール先の移り方を確認し、`tauri:build:windows` と `uiEmbedded` に対応する | [4.1 節](#41-windows-のインストール形態が-permachine-に変わる219-段階-2) |
| v6.8.0 | ドックと共有部品の追加 | A | `@banto/dock-svelte` を使うアプリは、配置の復元、操作の取消、IME 中の挙動を確かめる | [例 5](#例-5-v67x--v680共有部品の追加a-が中心破壊的変更なし) |
| v6.3.1 | 存在しない `/api/...` が 404 の JSON になる | A | `static_router` を使うアプリは、200 の HTML を前提にした呼び出し側を確かめる | [CHANGELOG 6.3.1](../CHANGELOG.md#631---2026-10-09) |
| v6.3.0 | `LineChart` の `bands` が、プロット領域の外にはみ出さない | A | 軸の範囲の外にバンドを置いて見せている画面は、軸の範囲を広げるか `from`／`to` を `null` にする | [CHANGELOG 6.3.0](../CHANGELOG.md#630---2026-10-08) |
| v6.2.0 | `@banto/ui` にパレット・トースト | A | `@banto/ui` を使うアプリは Vite の `optimizeDeps.exclude` に足す（無いと `pnpm dev` が 500） | [CHANGELOG 6.2.0](../CHANGELOG.md#620---2026-10-08)・[3.1 節](#31-a-共通パッケージクレートの更新) |
| v6.0.0 | `WindowedListResource` の失敗の形 | A・B | `failures`・`ListBlockError` に置き換える。コピーした一覧と `core/build.rs` を取り込む | [CHANGELOG 6.0.0](../CHANGELOG.md#600---2026-10-07) |
| v5.0.0 | `SnapshotListResource` の失敗の形 | A・B | `failures`・`code`・`messages` に置き換える。コピーした監査ログ画面などを直す | [CHANGELOG 5.0.0](../CHANGELOG.md#500---2026-10-06) |

### v1.0.0〜v4.0.0

| 版 | 何が変わったか | 経路 | 必ずやること | 詳しい手順 |
| --- | --- | --- | --- | --- |
| v4.0.0 | SvelteKit 3・TypeScript 6 | A・B | 依存の範囲を合わせ、コピーしたテンプレートを移行する（Kit 2 に留まるなら v3.0.x のまま） | [例 4](#例-4-v30x--v400sveltekit-3--typescript-6b-が中心破壊的変更) |
| v3.0.0 | 資格情報なしのログインを grant に一本化 | A・B | 削除された API を移行先に書き換える。A と B を一緒に上げる | [例 3](#例-3-v21x--v300grant-への一本化a-と-b-がセット破壊的変更) |
| v2.1.0 | バックアップの保存先の変更 | A・C | SQLite のバックアップと予約は、新しい `backups/<DB ファイル名>/` に手で移す | [CHANGELOG 2.1.0](../CHANGELOG.md#210---2026-10-02) |
| v2.0.0 | SessionController（旧セッション API の削除） | A・B | `AuthProvider` に 3 メソッドを足し、ログイン周りのコピーを取り込む | [例 2](#例-2-v17x--v200sessioncontrollera-と-b-がセット破壊的変更) |
| v1.7.2 | セッションの失効を、開いている画面に伝える | B | 保護ルートのレイアウトに `onSessionEnded` の購読を 1 行足す（無いと、失効しても次の再読み込みまでログイン画面へ移らない） | [CHANGELOG 1.7.2](../CHANGELOG.md#172---2026-09-26) |
| v1.7.0 | セッションの失効、添付の保存先 | A・B・C | `AuthState` に `SessionValidation` を渡し、migration 0007 を足す。PostgreSQL は `BANTO_ATTACHMENTS_DIR` を設定する | [CHANGELOG 1.7.0](../CHANGELOG.md#170---2026-09-24) |
| v1.5.0 | 閲覧公開、CPU/メモリの API | A・B | Rust の構造体リテラルと `extra_auth_router` の呼び出しを直す | [CHANGELOG 1.5.0](../CHANGELOG.md#150---2026-09-14) |
| v1.4.0 | `sqlx` 0.9（rustc 1.94.0 が要る） | A | 自分の `sqlx` を 0.9 に揃え、ツールチェーンを上げる。保存済みの grid の列の配置は一度リセットされる | [CHANGELOG 1.4.0](../CHANGELOG.md#140---2026-08-29) |
| v1.3.0 | エラーの種類の追加 | A | `BantoError` を網羅する所に `BadRequest` を足す。400・422 に変わるステータスで分岐する所を確かめる | [CHANGELOG 1.3.0](../CHANGELOG.md#130---2026-08-20) |

## 1. 最初に知ること: 取り込み経路は 3 種類ある

Banto の成果物は更新の届き方が違う。リリースノートの項目も、この 3 つに分けて読む。

| 経路                      | 何が対象か                                                                                                                                                        | 更新の仕方                                                             | 派生側の独自変更との衝突                            |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- | --------------------------------------------------- |
| A. 依存（Git タグ）       | `@banto/*`（npm、`github:tyaro/banto#vX.Y.Z&path:packages/...`）と `banto-*` クレート（Cargo の `git` + `tag`）                                                   | タグを書き換えて install / build。API 追従があれば手で直す             | 起きない（実体は node_modules / cargo の checkout） |
| B. コピーしたテンプレート | `apps/admin-template` 配下（画面・ルート・`src/lib`・`core/`・`src-tauri/`・`messages/`・`e2e/`）と、付随する設定（`vite.config.ts`、コピーした `scripts/` など） | 派生側が**差分を読んで手で取り込む**。タグを上げても自動では変わらない | 起きる。派生側で変えた箇所は人が調整する            |
| C. DB・設定・配布資産     | DB マイグレーション（`apps/admin-template/core/migrations-{sqlite,postgres}/`。実体は B のファイルだが順序と戻し方が別）、設定キー、`tauri.conf.json`、配布物     | 変更がある版だけ。順序とバックアップは 4 節                            | -                                                   |

要点:

- **依存タグだけ上げても B は更新されない。** 例: v1.6.0 は設定画面の分割（B）だけの変更で、`@banto/*` と
  `banto-*` の実装は v1.5.0 と同一だった。タグ依存で v1.5.0 のまま留まっても差はない。
- 逆に、`@banto/*` の API が変わる版（例: v2.0.0）は、A の追従と、そのパッケージを使う B のコード
  （保護レイアウト・`session.svelte.ts` など）の書き換えが**セット**になる。A だけ上げると型エラーか実行時エラーになる。
- 自動マージや強制上書きの仕組みは**ない**。差分は人が読んで取り込む（取り込み漏れを防ぐ記録の取り方は 5 節）。
- ここで扱うのは**依存・コピー部分の更新**だけ。作ったアプリのデスクトップ版を利用者へ配り直す手順は
  [recipes/desktop-distribution.md](recipes/desktop-distribution.md#更新版を配る)（自動更新の Tauri updater は扱わない）。

## 2. 標準の流れ

1. **リリースノートを読む。** [CHANGELOG.md](../CHANGELOG.md) の該当版の冒頭（「消費側への注意」・影響範囲）と、
   各項目の A / B / C の別を確認する。複数版を跨ぐなら、間の全版を読む（破壊的変更は 1 つの版にしか書かれない）。
   手作業がある版は「[版ごとの必ずやること](#版ごとの必ずやること)」の表で先に拾える。
2. **自分の基準版を確認する。** 派生リポジトリの同期記録（5 節）で、依存タグとテンプレートの同期元を別々に確認する。
3. **ブランチを切り、バックアップを取る**（4 節。DB・設定を触る版だけでなく、実機があるなら習慣にする）。
4. **A: 依存タグを更新する**（3.1）。まず**タグだけ**上げ、型検査・build が通る状態にする。
5. **B: テンプレートの変更を取り込む**（3.2）。該当しない版は飛ばす。
6. **C: 移行がある版は順序どおりに適用する**（4 節）。
7. **更新後の確認**（6 節）を、その版に関係する範囲で実施する。
8. **同期記録を更新する**（5 節）。一部だけ取り込んだなら、取り込んだ項目と見送った項目を残す。

**1 つの PR にまとめすぎない。** 依存タグの更新（A）とテンプレート取り込み（B）は、可能なら別コミット
（理想は別 PR）にする。壊れたときにどちらが原因か切り分けられる。

## 3. 経路別の手順

### 3.1 A: 共通パッケージ・クレートの更新

Banto の全 `@banto/*` と `banto-*` は**同じタグで揃える**（バージョンは統一されている。
[publishing.md](publishing.md)「バージョニング規約」）。npm と Rust のタグを別々の版にしない。

```sh
# 書き換え対象の洗い出し（派生リポジトリで。見つかった全部が対象）
grep -rn "tyaro/banto" --include=package.json --include=Cargo.toml . --exclude-dir=node_modules --exclude-dir=target

# npm: package.json の "@banto/admin-core": "github:tyaro/banto#v1.7.3&path:packages/admin-core" などを
# 新しいタグへ書き換えてから
pnpm install
pnpm check                  # 型検査（API 変更はここで落ちる）

# Rust: Cargo.toml の tag = "v1.7.3" を全て書き換えてから
cargo update -p banto-core  # 使っているクレート分。git 依存は tag の書き換えだけでは Cargo.lock が追従しない場合がある
cargo check --workspace
```

注意:

- 該当版の CHANGELOG に「削除した公開 API と移行先」のような表があれば、型エラーをその表で解消する。
- A の修正（不具合・セキュリティ）はタグを上げれば入る。B の修正は入らない（7 節）。
- Vite の `optimizeDeps.exclude` は、ソース配布の `.svelte.ts` を持つ `@banto/*`
  （admin-core・dock-svelte・forms・grid-svelte・tree-svelte・ui）を**新しく使い始めるとき**に増やす。更新だけなら
  据え置きでよいが、版の注意に書かれていれば従う（[ADR-0007](adr/0007-derived-app-dev-optimizer-exclude.md)）。
  `pnpm check` と `pnpm build` はこの経路を通らないので、**`pnpm dev` で必ず画面を開く**（6 節）。
- `@banto/ui`（v6.1.0 で追加）は任意の追加依存。使い始めるなら `@banto/ui` を Git 依存（`#<tag>&path:packages/ui`）で足し、
  `@banto/theme/css` を読み込んでいること（トークンが解決される）を確かめる。**トースト（`createToastStore()`、#220 段階 2c）を
  含む版からは `.svelte.ts` を持つので、`optimizeDeps.exclude` に `'@banto/ui'` を必ず足す**（足さないと `pnpm dev` が 500 になる。
  ADR-0007）。ストアを使わなくても、`@banto/ui` を足すなら exclude に入れておく。使わなければ何も要らない
  （既存の `@banto/*` の API は変わらない）。
- v6.9.0 から `@banto/theme` に余白・文字サイズ・枠線幅の段階のトークン（`--banto-space-1`〜`-8`・
  `--banto-font-size-xs`/`sm`/`md`/`lg`/`xl`・`--banto-border-width`/`-strong`。後の版で本文の大きさの `--banto-font-size-base` を追加）がある。**追加のみ・後方互換**で、
  タグを上げても画面は変わらない。派生側の CSS の生の `rem` / `px` は、**任意で**これらに置き換えられる
  （値と丸めの目安は [design/theme-dimension-tokens.md](design/theme-dimension-tokens.md) §5.2、一覧は
  `packages/theme/README.md`）。置き換えると 1〜2px 動くことがあるので、画面を開いて確かめる。

#### 共通フォームの ID と readonly（v6.10.0）

`BantoForm` 内の入力 ID は項目名そのものからフォームごとの生成 ID に変わる。
`#name` のような CSS / テスト / DOM 参照をしている場合は、ラベルやフォーム内の要素からの参照へ移す。
`FieldDef.name` と検証・送信のキーは変わらない。各 field を直接使う場合の既定 ID は従来どおりで、
任意の `id` と `aria-describedby` を渡せる。

テキスト系の readonly は disabled と分離され、フォーカスできるようになる。
select / checkbox はネイティブ readonly がないため disabled を維持する。
readonly / disabled 時の入力・blur・数値ドラフトの確定は抑止するが、値は引き続き検証・送信対象。
詳細と直接利用の契約は [forms README](../packages/forms/README.md#ラベルエラー読み取り専用issue-495) を参照。

`BantoForm` の `appearance="underline"`（ADR-0024）は任意指定で、対応版の forms と theme CSS を
組み合わせる。省略時は従来の枠型の構造・配置を維持し、背景は ADR-0025 により透明になる。
商品・ユーザー管理の更新された markup を取り込む場合も
両方を同じ対応版へ更新する。各 field の追加 `class` はネイティブ要素へ渡される。

#### グリッドのエラー領域（v6.10.0、ADR-0027）

`BantoGrid` の外側に常設の `.banto-grid-frame` が入り、スクロールする `.banto-grid` と
エラーを読む `.cell-error-region` が兄弟になる。表の寸法や入力 DOM は維持するが、
独自 CSS / DOM / テストが `親 > .banto-grid` や `.banto-grid .cell-error` に依存する場合は更新する。
表は子孫の `.banto-grid`、本文は入力の `aria-describedby` が参照する要素から探す。
既存のエラー本文 ID と `role="alert"` は維持する。

エラーがある時の Tab / Shift+Tab は再送信せず全文を読む領域へ進む。
入力変更後も Enter が明示的な再試行となる。エラーなしの Tab は従来の確定・セル移動を保ち、
失敗した場合だけ同じ編集のエラー領域へ進む。領域の Shift+Tab / Escape は入力へ戻り、取消しない。
入力と領域の往復では blur 保存を抑止する。外部の操作先からフォーカスを奪わない。

新しい `GridMessages.inlineEditErrorLabel(header)` / `inlineEditErrorHint()` は省略可能で、日本語が既定。
多言語アプリは message bundle も更新する。admin-template では対応する日英の辞書と bridge を取り込む。
詳細は [grid README](../packages/grid-svelte/README.md#長いエラーの全文を読むv6100adr-0027) を参照。

適用済みフィルタの説明にも、任意の `GridMessages.filterAppliedDescription(header)` を追加した。
既定は日本語なので、多言語利用は対応する辞書と bridge も取り込む。
適用状態は二重下線・説明で示し、ボタン名や `aria-expanded` の開閉契約は維持する。

#### 日付のフィールド（v7.0.0、date-time-pickers PR-3）

**空の日付は `''` ではなく `null` になる**（[design/date-time-pickers.md](design/date-time-pickers.md) D6）。
`@banto/forms` の `type: 'date'` について、次の 3 か所が変わる。

- `DateField`（`BantoForm` の中も直接利用も）が、入力を消したときに `onInput(null)` を呼ぶ（今までは `''`）。
- `createFormStore` / `createFormDraft` の初期値で、`default` の無い date の項目が `null` になる（今までは `''`）。
- `FormDraft.commit` が、空の date を `null` として確定する。

送信する値・`values` の date を `=== ''` や `.length` で見ている箇所は、`null` も空として扱うように直す
（`value == null || value === ''` など）。Rust 側の入力の型が `String` で date を受け取っている場合は `Option<String>` にする
（`null` は `String` に deserialize できない）。DB の TEXT の列に `''` が入らなくなるので、並べ替え・絞り込みで空が先頭に
混ざることも無くなる。既存の行の `''` はそのまま残るので、必要なら `NULL` に揃える。

あわせて次が増える（後方互換。指定しなければ今までどおり）。

- date の**形式の検証**: `validateField` が、値が `YYYY-MM-DD` の実在の日でなければエラーにする。ネイティブの
  `<input type="date">` は常にこの形を返すので、ネイティブのままのアプリでは結果は変わらない。値を自分で入れている場合
  （`store.setValue`・`initial`）は正規の形にする。
- `FieldDef` の `min` / `max` が `number | string` になる。date では `'2026-11-02'` のような正規の文字列で範囲を指定する
  （両端を含む）。型に合わない側の値は無視する（number の項目の文字列、date の項目の数値）。`isDateDisabled(date)` で
  選べない日を指定できる。新しい文言は `ValidationMessages` の任意の `dateInvalid` / `dateMin` / `dateMax` /
  `dateDisabled`（既定は日本語）で、多言語アプリは辞書と bridge にも足す（admin-template の `validation.date*` と
  `formValidationMessages()`）。
- **日付ピッカーの注入**: `provideFieldInputs({ date })`（context。レイアウトで 1 回）か `BantoForm` の `fieldInputs`
  prop（フォームごとの上書き）で、`@banto/ui` の `DateInput` などを date の項目に使える。注入しなければネイティブの
  入力のまま。admin-template はルートの `+layout.svelte` で `FormDateInput.svelte`（`DateInput` に文言と locale を足す
  薄い包み）を注入している。取り込むと date の項目の見た目が変わる（入力欄 ＋ カレンダーのボタン。`appearance="underline"`
  のフォームでも枠のある入力欄のまま）。FormDraft には `DraftDateField` を使う。詳細は
  [forms README](../packages/forms/README.md#日付の入力と注入date-time-pickers-pr-3)。

`@banto/grid-svelte` の `SchemaField` の `min` / `max` も `number | string` に広げた（構造の鏡像）。

#### グリッドの日付のセル（v7.0.0、date-time-pickers PR-4）

`@banto/grid-svelte` の `editor: 'date'` も forms に揃える。

- **空の日付は `null`**: セルを空にして確定・空のセルを貼り付け・CSV の空の欄で、`onCellEdit` / `onRangePaste` /
  `convertCsvRow` の値が `''` から `null` になる。受け取る側（保存・Rust の入力の型）は上の「日付のフィールド」と同じに直す。
- **正規化**: `parseCellInput(raw, 'date')` が素通しをやめ、`2026/11/7`（Excel で保存した CSV の形）・全角などを
  `YYYY-MM-DD` に直す。実在しない日・別の順（`11/07/2026`）・時刻付き・年を省いた `11/7`（貼り付けと CSV のみ）は
  失敗（`inlineEditInvalid`・貼り付けはスキップ・CSV は `convertError`）になる。今まで素通しで入っていた不正な文字列が
  入らなくなる。
- **検証**: `columnsFromSchema` の date の列に、forms と同じ形式・`min` / `max`・`isDateDisabled` の検証が付く
  （`SchemaField` に `isDateDisabled` を追加。文言は `ColumnValidationMessages` の任意の `dateInvalid` / `dateMin` /
  `dateMax` / `dateDisabled`。多言語アプリは admin-template の `columnValidationMessages()` のように bridge へ足す）。
- **日付ピッカーの注入**: `provideCellEditors({ date })`（context）か `BantoGrid` の `cellEditors` prop で、`@banto/ui` の
  `DateInput` などをセルの編集に使える。注入しなければネイティブの入力のまま。admin-template はルートの
  `+layout.svelte` で `CellDateInput.svelte` を注入している。`GridColumn` に任意の `editorMin` / `editorMax` /
  `isDateDisabled`（カレンダーの範囲と無効日）を追加。詳細は
  [grid README](../packages/grid-svelte/README.md#日付のセルと注入date-time-pickers-pr-4)。

#### 時刻・日時の型（v7.0.0、date-time-pickers PR-5）

追加のみで、既存の型の挙動は変わらない。使うときは次を揃える。

- **型**: `FieldType`（forms）・`SchemaFieldType`／`CellEditorType`（grid）に `'time'`（`HH:mm`）と `'datetime'`
  （`YYYY-MM-DDTHH:mm`、タイムゾーンを持たない壁時計の時刻）。空は `null`。`min`／`max` は正規の文字列、`step` は分
  （省略時は一覧 30 分刻み・任意の分を受け付ける）。datetime の入力欄・グリッドの表示は空白区切り、値は `T`。
- **ピッカーの注入**: `provideFieldInputs({ date, time, datetime })`・`provideCellEditors({ date, time, datetime })`。
  admin-template はルートの `+layout.svelte` で `FormTimeInput`・`FormDateTimeInput`・`CellTimeInput`・
  `CellDateTimeInput`（`src/lib/components/`）を注入している。注入しなければネイティブの `time`／`datetime-local`。
- **文言**: 多言語アプリは `ValidationMessages`／`ColumnValidationMessages` の `timeInvalid`・`timeMin`・`timeMax`・
  `timeStep`・`dateTimeInvalid`・`dateTimeMin`・`dateTimeMax` と、`UiMessages` の `dateTimePicker*`・`dateTimeFormatHint` を
  bridge へ足す（admin-template の `i18n.ts` の `timeInputMessages()`・`dateTimeInputMessages()`）。
- **DB と Rust**: 列は SQLite・PostgreSQL とも TEXT。リソースの入力の検証から `banto_core::datetime::validate_time` /
  `validate_datetime`（date は `validate_date`）を呼ぶと、フロントと同じ規則・同じ既定の文言でエラーを返す（正規の形だけを
  受け付ける。空の扱いと `isDateDisabled` に当たる規則はリソース側で書く）。

#### 期間の絞り込み（v7.0.0、date-time-pickers PR-6）

- **PostgreSQL で期間の絞り込みを速くするには索引を張る**: `between` は `CAST(列 AS TEXT) COLLATE "C"` で比べるので、列の通常の
  索引は効かない。自前の date・datetime 列で絞り込むなら、同じ式の索引を migration で足す
  （`CREATE INDEX ... ON テーブル ((CAST(列 AS TEXT) COLLATE "C"));`。例は admin-template の
  `migrations-postgres/0009_items_updated_at_index.sql`）。SQLite は通常の列の索引でよい。
  **この索引は TEXT の列に限る**（banto の既定どおり日付を TEXT で持つ列）。PostgreSQL の `DATE`・`TIMESTAMP` の列では、
  text への変換が IMMUTABLE でないため式の索引を作れず、migration が `functions in index expression must be marked
  IMMUTABLE` で失敗する。そうした列は、TEXT（`YYYY-MM-DD`・`YYYY-MM-DDTHH:mm`）で持つように移すか、期間の絞り込みは
  索引なし（全件走査）で受け入れるか、自前の DataProvider で列の型のまま比べる。

- **見た目が変わる**: `columnsFromSchema` が date・datetime の列を絞り込みできるようにする（見出しに ▾ が出る。読み取り
  専用の列も）。出したくない列は `overrides` で `{ filterable: false }`。date・time・datetime の列の並べ替えは
  `localeCompare` から文字列の大小に変わる（正規の形なら順は同じ）。
- **`FilterOp` に `'between'`**（`@banto/grid-svelte`・`@banto/admin-core`・`banto_core` の鏡像）。値は
  `[from | null, to | null]` の半開区間。`banto-storage` の `ColumnMap` 経由の一覧は何もしなくても受け付ける。
  **自前の `DataProvider` や、`FilterOp` を `match`／`switch` で網羅している派生アプリのコードは `between` を足す**
  （Rust は `match` が網羅でなくなりコンパイルが止まる。規則は grid README の「期間の絞り込み」）。
- **期間の部品の注入**: admin-template はルートの `+layout.svelte` で `provideCellEditors({ ..., dateRange:
  FilterDateRangeInput })` を渡している（`src/lib/components/FilterDateRangeInput.svelte`）。注入しなければ
  ネイティブの日付入力 2 つ。
- **文言**: 多言語アプリは `GridMessages` の `filterRange*` と `UiMessages` の `dateRangeStart`・`dateRangeEnd` を
  bridge へ足す（admin-template の `i18n.ts` の `gridMessages()`・`dateRangeInputMessages()`）。

### 3.2 B: コピーしたテンプレート部分の取り込み

設定のスイッチ共有化（v6.10.0、ADR-0026）は `banto-switch-field` / `banto-switch` を使う。
更新済み markup と対応版の theme CSS を同時に取り込む。forms / 列表示メニューの checkbox は
package 内の CSS と `1.1rem` fallback を持ち、旧 theme でも寸法を保つ。

シェルにページタイトルを表示する画面は `PageHeader hideTitle`（v6.10.0）を使い、
内容側の重複タイトルを表示しない。読み上げ用の `<h1>`、説明・操作は維持する。
更新済みの markup と同じ対応版の `@banto/ui` を取り込む。部品単独の既定表示は変わらない。

入力背景の透明化（v6.10.0、ADR-0025）は `appearance="default"` と field の直接利用にも適用する。
従来の `.banto-input` も透明になる。枠・下線・レイアウト・状態属性は維持し、背景色だけを意図的に更新する。
独自の親背景を使う画面では、文字や下線の読みやすさを確認する。

共有スタイルへの移行（v6.10.0、ADR-0023）では、設定の入力・ページナビとログイン・初回セットアップの入力が
`@banto/theme/css` の専用クラスを使う。更新された画面の markup を取り込む場合は theme も
同じ版へ更新する。従来の `.banto-input` や `@banto/forms` の既定の枠・配置は維持し、背景は ADR-0025 により透明になる。
他画面での利用は [theme README](../packages/theme/README.md#入力とページナビの共通スタイルv6100) を参照。

**v6.1.0 以降の admin-template は `components/ui/` の 7 部品（EmptyState・ErrorState・IconButton・LoadingState・PageHeader・
StatusBadge・SurfaceCard）を持たず、`@banto/ui` から import する**（#220）。派生側が写した `components/ui/` はそのまま
残しても動く（移行は任意）。取り込むなら、`@banto/ui` を依存に足して import 文を `#lib/components/ui/X.svelte` から
`@banto/ui` へ差し替え、写した 7 ファイルを消す。`LoadingState` の `label` の既定は `@banto/ui` では
`defaultUiMessages.loading()`（日本語）になるので、多言語化している派生側は全呼び出しで `label` を明示する
（admin-template は `m['common.loading']()` を渡している）。

**メニュー部品（`Menu`・`MenuGroup`・`MenuItem`・`MenuSeparator`）も同じ版から `@banto/ui` にある**（#220 段階 2a）。
admin-template の `components/menu/` は無くなった。派生側が写した `components/menu/` はそのまま残しても動く。取り込むなら
`import Menu from './menu/Menu.svelte'` などを `import { Menu, MenuGroup, MenuItem, MenuSeparator } from '@banto/ui'` へ
差し替え、写した 5 ファイル（`menuContext.ts` を含む）を消す。props と DOM・CSS は同じ。あわせて、オーバーレイの背景・
重なり順に生の `rgba()` や z-index を直書きしているなら、`@banto/theme` の新しいトークン `--banto-scrim`・`--banto-z-*` に
置き換えられる（任意）。

**コマンドパレットの表示と操作も v6.2.0 から `@banto/ui` の `CommandPalette` にある**（#220 段階 2b）。admin-template の
`components/CommandPalette.svelte` は、コマンドの一覧（`#lib/commands`）・admin-core の `searchCommands`・セッションの
スコープで閉じる処理（#258）・最近使った記録・失敗の通知・Paraglide の文言だけを持つ薄い包みになり、`@banto/ui` の
`CommandPalette` を `open`・`items`・`search`・`onExecute`・`onClose`・`messages` で呼ぶ。`commandPalette.svelte.ts`
（開閉のストア）と `(app)/+layout.svelte` の `Ctrl+K` の配線は変わらない。派生側が写した `CommandPalette.svelte` は
そのまま残しても動く。取り込むなら admin-template の新しい `CommandPalette.svelte` を差分として当て、写しの検索欄・
一覧・キー操作・CSS を消す。取り込むと、開いている間のフォーカストラップ・閉じたときに開いた元へのフォーカスの戻し・
フォーカスの位置に関係なく効く Esc が標準で付く（見た目は同じ）。banto-industrial の 2 アプリ（banto-hub・chronogazer）の
写しは段階 3 で `@banto/ui` に置き換える（banto-hub の層の印 `role="dialog"`・`data-esc-layer`・`data-layer-inactive` は
そのまま読む）。

**トーストのストアと表示（`createToastStore()`・`ToastHost`）も v6.2.0 から `@banto/ui` にある**（#220 段階 2c）。admin-template の
`lib/toast.svelte.ts` は `export const toastStore = createToastStore();` の 1 行になり、`components/ToastHost.svelte` は
`@banto/ui` の `ToastHost` を `store`・`messages`（`toastClose` に Paraglide の「閉じる」）で呼ぶ薄い包みになった。
`setup.ts` の `notify: (kind, message) => toastStore.push(kind, message)` の配線と、各画面の `toastStore.push(...)` は変わらない。
アクション付き（取り消しなど）は `push(kind, message, { action: { label, onAction }, durationMs })`（banto-hub の `onClick` から
`onAction` に改名。戻り値の id は数値から文字列になった）。派生側が写した `toast.svelte.ts`・`ToastHost.svelte` はそのまま残しても動く。
取り込むなら写した 2 ファイルを admin-template の新しい薄い版に替える。**取り込む派生アプリは `@banto/ui` を
`vite.config.ts` の `optimizeDeps.exclude` に足す**（`.svelte.ts` を持つ `@banto/*` の不変条件。[ADR-0007](adr/0007-derived-app-dev-optimizer-exclude.md)、
`verify:architecture` の rule `optimizedeps-svelte-source` が落とす）。

テンプレート側の変更は、同期元の版と新しい版の**差分**を見て、派生側へ適用する。

```sh
# banto を派生リポジトリの外にクローンしておく
git clone https://github.com/tyaro/banto.git ../banto-upstream && cd ../banto-upstream

# 同期元(vFROM)と取り込み先(vTO)の差分を、テンプレート部分に絞って確認
git diff --stat   vFROM vTO -- apps/admin-template e2e scripts
git diff          vFROM vTO -- apps/admin-template/src/routes
git log --oneline vFROM..vTO -- apps/admin-template e2e scripts   # 関連コミット・PR を拾う（記録に使う）
```

- 派生側で**ファイル名・クレート名を変えている場合**（`rename.mjs` による変更など）は、差分のパスを読み替える。
  何が置き換わるかは [recipes/rename.md](recipes/rename.md)「スクリプトが書き換える箇所」を参照。
- 派生側で**削除済みの機能**（プリセットで外した `items`・attachments・users など）の差分は読み飛ばす。
- 派生側で**独自に変えたファイルと同じファイルが変わっている**ときは、機械適用せず手で突き合わせる。
  rename 済みのパスでは `git apply` が当たらないことが多く、手で移すほうが速い場合も多い。
- 見る場所: `src/routes/`、`src/lib/`、`core/src/`、`src-tauri/`、`messages/*.json`、`e2e/`、
  `vite.config.ts`（v3.x までは `svelte.config.js` も。v4.0.0 で廃止）、`package.json` の依存範囲と `imports`。`scripts/scaffold.mjs` のアンカーが変わる版は、
  派生側で scaffold を再実行しない限り影響しない。
- 取り込み可否と関連 PR を同期記録に残す（5 節）。

## 4. DB・設定・配布資産の移行

テンプレートの DB マイグレーション（`apps/admin-template/core/migrations-{sqlite,postgres}/`）は
**アプリの起動時に自動適用**される（`sqlx::migrate!`、`core/src/db.rs`）。つまり**新しいバイナリを本番 DB で
最初に起動した時点で DB が進む**。ここが戻せなくなる境界。

**要否の判断**: リリースノートの C に「マイグレーション」「設定キー」「配布物」が書かれた版だけが対象。
`@banto/*` の更新だけの版（v1.6.0 など）は不要。

**順序（要対応の版）**:

1. **バックアップ**: SQLite は、アプリを止めて DB ファイル（`-wal`・`-shm` があればそれも）をコピーする
   （または設定画面のバックアップ節。SQLite 専用）。PostgreSQL は `pg_dump --format=custom --file=before-upgrade.dump --dbname=<db>`
   （`>` で書かない。Windows PowerShell 5.1 でダンプが壊れる。[database-backup.md](recipes/database-backup.md) 参照）。
   設定ファイル、`tauri.conf.json`、配布物（インストーラ・同梱資産）も取っておく。
2. **コード（A と B）を先に完成させる。** 型検査・build・テストが通る状態にしてから DB に触る。
3. **マイグレーション SQL を取り込む**（B の一部）。sqlite・postgres の**両方言**に同じ番号で入れる
   （`verify-architecture` の rule 11 `migration-dialect-parity` が揃っているか検査する）。
   **適用済みのマイグレーションは編集しない**（sqlx が内容の不一致を検出して起動に失敗する）。
   **番号が自分の migration と重なるときは、取り込む側のファイルを、空いている次の番号に変える**（両方言とも同じ番号）。
   一度でも DB に適用した自分の migration の番号は変えない（sqlx が、適用済みの番号が無い・内容が違うとして起動を止める）。
4. **検証用の DB コピーで起動して適用結果を確認**してから、本番に当てる。
5. 設定キー・`tauri.conf.json`（CSP など）・配布物の変更は、更新したアプリを起動した後で確認する。

**戻せる条件**: マイグレーションは**前進のみ**（down は無い）。戻すには「1 のバックアップを復元し、旧版のバイナリで
起動する」しかない。新版で一度でも書き込みが走ると、復元でその分は失われる。したがって
**戻せる境界は「新版を本番 DB で最初に起動するまで」**。リリースノートでは、マイグレーションの有無と、
戻せる条件を明記する。

### 4.1 Windows のインストール形態が perMachine に変わる（#219 段階 2）

[ADR-0021](adr/0021-firewall-elevated-helper.md) の決定 2・3 により、テンプレートの
`apps/admin-template/src-tauri/tauri.conf.json` は NSIS の `bundle.windows.nsis.installMode` を
`"perMachine"` にし、アンインストール時のフック（`installerHooks`、`src-tauri/windows/fw-elev-hooks.nsh`）を
持つ。B（コピーしたテンプレート部分）でこれを取り込むと、派生アプリの配布物に次の影響が出る。

- **インストール先が Program Files に変わる**（既定は `C:\Program Files\<productName>`。以前の既定は
  per-user の `%LOCALAPPDATA%\<productName>`）。
- **インストール時（とアンインストール時）に UAC が出る**。管理者の承認が無いとインストールできない。
- **データは移動しない**。DB・設定は `%APPDATA%\<identifier>\` にあり、インストール先とは別なので、
  identifier を変えない限りそのまま使われる。
- **helper の同梱**: ファイアウォールの許可を昇格して行う helper（`<本体の exe 名>-fw-elev.exe`）を
  本体 exe の隣に置くには、インストーラを `pnpm --filter <アプリ名> tauri:build:windows`
  （= `tauri build --features embed-ui --config src-tauri/tauri.fw-elev.conf.json`。helper を先にビルドして
  `externalBin` で同梱する）で作る。この設定は `bundle.targets` を `["nsis"]` に絞るので、MSI は
  作られない（MSI には helper のルールを外すアンインストールのフックが無く、アンインストールしても
  ルールが残るため、段階 2 では MSI に対応しない）。素の `tauri build` で作ったインストーラには helper が入らず、
  段階 2 は「前提が無い」で止まって段階 1 の案内になる（アンインストールのフックは、helper が無い旨と
  手で外す方法を表示して続行する）。
- **LAN 向けの Web UI の埋め込み（#478）**: `tauri:build:windows` は `--features embed-ui` も付けるので、
  別の端末が LAN から開く画面（と `/reach` の接続確認）が入る。素の `tauri build` には入らず、別の端末には
  仮のページが返る。そのビルドの設定画面は URL・QR・接続確認を出さず、入っていない旨を出す。
- **portable・per-user では段階 2 は使えない**。`installMode` を `"currentUser"`・`"both"` に戻した
  派生アプリや、exe をコピーして配る運用では、helper の配置の検査（Program Files の下・管理者だけが
  書ける）に通らず、画面は段階 1 の案内（コピーする PowerShell のコマンド）だけになる。段階 2 が要らない
  ならそれでよい（`tauri.conf.json` の `installMode` を戻すだけで、ほかは変えなくてよい）。
- **インストール時にはルールを作らない**。許可はアプリの設定画面で admin が行う。アンインストール時は
  アンインストーラに埋め込んだ helper の写し（インストール先の helper は起動しない）でアプリが作ったルール
  （`<identifier>.lan.tcp.program`）だけを外し、
  外せなくても（helper が無い・管理者が変えたルール・失敗）アンインストールは止めずに、ルール名と手で
  外す方法をアンインストールの詳細に表示する。Tauri の更新（`/UPDATE`）ではルールを残す。

**既存の per-user インストールからの移り方**: perMachine のインストーラは per-user のインストールを
見つけず（登録先が HKCU と HKLM で違う）、上書きもしない。そのままでは 2 つのコピーが並ぶので、次の順で移る。

1. アプリを終了し、念のため DB をバックアップする（上の「順序」の 1）。
2. 旧版（per-user）を「設定 > アプリ」からアンインストールする。**アプリのデータを消す選択肢は選ばない**
   （選ぶと `%APPDATA%\<identifier>\` の DB も消える）。
3. 新版（perMachine）をインストールする（UAC が出る）。DB・設定はそのまま引き継がれる。
4. 段階 1 でコピーしたコマンドでファイアウォールのルールを手で作っていた場合、そのルールは旧パスの exe を
   指しているので、設定画面の状態は「あり（コマンドで作る内容と違う項目があります）」になり、プログラムの
   項目に旧パスが出る。「ここから許可を変更する」の欄には「許可を外す…」だけが出て、許可のボタンは出ない。
   それを押して UAC を承認しても「競合」（同じ名前で、このアプリが作ったものではないルールがあるため、
   作りも消しもしていません）になり、ルールは残る。管理者の PowerShell で
   `Remove-NetFirewallRule -Name '<identifier>.lan.tcp.program'` を実行して外し、「再確認」を押して状態が
   「ルール無し」になったのを確かめてから、設定画面で改めて許可する。
5. スタートメニュー・デスクトップのショートカットは新しいインストール先のもの（全ユーザー共通）に変わる。

### 4.2 v8.0.0: 基準の作り直し（DB を作り直す。データの移行は無い）

v8.0.0 は **v7.11.0 以前の DB を読まない**（[ADR-0034](adr/0034-owner-identity-builtin-admin.md) 決定 §9、
conventions §11 の 1 回だけの例外）。4 節の「前進のみ」の例外で、旧版の DB を新版へ進める道は無い。

- **取り込むもの（B）**: `core/migrations-{sqlite,postgres}/0003_users.sql`・`0005_audit_log.sql` を新しい本文へ差し替え、
  `0014_ui_settings.sql` を足す（両方言）。自分の migration を 0014 以降の番号で足している派生アプリは番号をずらす。
- **DB は作り直す**。旧版の DB で起動すると、新しい migration が当たる前に
  「この DB は v8.0.0 より前の版のものです。読めません。DB を作り直してください」で止まる（DB は変わらない）。
  残したいデータは、旧版のうちに CSV などへ書き出しておく。
- **旧版のバックアップは復元できない**。設定画面のリストアの予約で断られ、今の DB は変わらない。
- **新しい DB には組み込みのユーザー `admin` が 1 行居る**（`users.kind = 'builtin'`）。ログインできず、変更も削除もできない。
  ユーザー一覧（`UserSummary`）に `kind`（`'account'` / `'builtin'`）が増えた。`admin` という username のアカウントは作れない
  （試験・fixture で `admin` を作っているなら別の名前にする）。
- **`users` へ直接 INSERT している派生アプリのコード・試験**は、`account_uid`（一意の文字列）を入れる。入れないと CHECK で失敗する。
  アカウントの数は `kind = 'account'` で数える。
- **配線**: `BackupService::new(..)` に `.with_migrations(db::sqlite_migration_manifest())` を付け、
  `BackupService::apply_pending_restore_at_startup(&db_path, &db::sqlite_migration_manifest())` と呼ぶ
  （付けないとリストアの予約が断られる）。
- **初回の seed**: `FIRST_BOOT_SETTINGS` は「`settings` が空のとき」ではなく、新しい DB の最初の起動で 1 回だけ書かれる
  （印は `settings` の `first_boot.seeded`）。

**監査の主体・予約名・起動時の検査（C2、ADR-0034 §2〜§4・§9）**。上の C1 の後で DB を作った場合も、`0005_audit_log.sql` に
列 `actor_kind` が増えたので **DB をもう一度作り直す**（checksum が変わる）。

- **REST の handler（A）**: `record_write(&audit, &auth, &headers, ..)` は無くなった。handler は
  `axum::Extension(actor): axum::Extension<AuditActor>`（`banto_server::routes::AuditActor`。`require_auth` が付ける）を
  引数に取り、`record_write(&audit, &actor, action, resource, entity_id, detail)` と呼ぶ。`actor_identity` は消えた
  （ガードの外でトークンから主体が要る所だけ `actor_for_token`）。`recheck_role_at_least` の後は
  `auth.audit_actor(&session)` で主体を作る。
- **`AuditActor` は所有の型に変わった**（`{ username: String, id: Option<i64>, role: String, kind: String }`）。
  セッションでない主体（API キー・MCP）を自分で組み立てている所は `id: None` と `kind`（経路を表す自分の語。例 `"apikey"`）を足し、
  `record_write_as(&audit, Some(&actor), ..)`・`record_denied_as(&audit, &actor, origin, resource, Some(detail))` と参照で渡す
  （`record_denied_as` の `detail` は `Option` になった）。成功・拒否のどちらでもない行は `record_as(.., result)`、
  ログインの失敗は `record_login_failed_as`。
- **`AuditEntry` を直に組み立てている所**は、`actor_id`・`actor_kind` の 2 欄が増えたので、`AuditEntry::by(actor, origin, ..)` か
  上の `record_*_as` に置き換える。監査の行（`AuditLogEntry`）と wire に `actorId`・`actorKind` が増えた。
- **Tauri のコマンド（B）**: `require_role` / `require_permission` の戻り値が `UserIdentity` から `Caller` に変わった
  （`Deref` で `caller.username`・`caller.id` はそのまま読める。`record_ok(&state.audit, &caller, ..)` もそのまま）。
  `&UserIdentity` を受ける自分の関数へ渡している所は `&caller.identity`、監査の主体だけが要る所は `&caller.actor`。
  `AppState` に `builtin_admin_id` が増えた。
- **ログインなし（`local`）の監査の actor が `local` から `admin` に変わった**（`actorId` は組み込みの行の id、
  `actorKind` は `local`、`actorRole` はそのモードの実際のロール）。監査を `actorUsername = 'local'` で絞っている所は
  `actorKind = 'local'` に直す。ui-settings の持ち主と `auth_resolve` の `kind` は `local` のまま。
- **grant を足している派生アプリ**: `GrantSpec` に `audit_as_builtin_admin: bool`（既定 `false`）が増えた。構造体リテラルで
  組み立てている所は欄を足す（`GrantSpec::new` は既定を入れる）。`true` にした kind の操作は、監査で組み込みの `admin` の
  操作として残る（`actorKind` は `grant:<kind>`）。grant の一覧は `core/src/rest/mod.rs` の `grant_registry` に 1 つにまとめた
  （`api_router` と予約名の両方がそこから読む）。
- **予約名**: `admin`（大小無視）と、登録した grant の固定 id（テンプレートでは `public`）のアカウントは作れない。
  配線は `UsersService::new(db).with_reserved_usernames(startup::reserved_usernames(&settings))` と組み立てる
  （REST と Tauri の両方）。試験・e2e で `public` や `Admin` というアカウントを作っているなら別の名前にする。
- **起動時の検査**: 両方の配線が、migration と初回の seed の後に `admin_template_core::startup::check(&db)` を呼ぶ。
  組み込みの行が無い・2 つ以上ある・名前が `admin` でない・ロールが `admin` でない DB と、予約名と同じ名前のアカウントがある DB（grant の固定 id との衝突は、派生アプリが grant を後から足したときに起きる。`admin` との衝突（`Admin` など大小違いを含む）は DB の直接編集でしか起きない）は、
  名前と対処を書いたエラーで起動を止める。予約名の衝突で止まったときは、(a) grant の固定 id とだけ当たるなら（テンプレートの `public` は起動時の設定ではなく grant の登録側の固定 id）、grant の固定 id を別の値に変えて起動し、そのアカウントを別の名前で作り直して（または削除して）から固定 id を戻す（起動しない状態ではアカウントを作り直せないため、先に固定 id を変える）。(b) 組み込みの `admin` と大小違いの `Admin` などが当たる場合（grant との衝突が混在していても）は、先に DB をバックアップから戻すか作り直す（固定 id を変えても `admin` は予約名のまま残る）。返ってくる組み込みの行の id を
  `user_auth_state(..).with_builtin_admin_id(id)` と Tauri の `AppState.builtin_admin_id` に渡す。
- **復元前の検査**: `with_migrations` と `apply_pending_restore_at_startup` には、`db::sqlite_migration_manifest()` の代わりに
  `startup::sqlite_restore_manifest()` を渡す。同じ `startup::check` を、リストアの候補にも（予約のときと適用の直前に）掛ける。
  起動を止める検査を自分で足す派生アプリは、`startup::check` に足す（1 か所で両方に効く）。
  検査の関数（`CandidateCheck`）は `CandidateVerdict` を返す: 候補が不正なら `Rejected(理由)`、検査そのものを終えられなかった
  （コピーを作れない・読めない・コピーに migration を当てられない）なら `Err`。`Err` のときは候補を捨てず、予約のファイルも元の DB も残る（次の起動で確かめ直す）。
  その前に `banto-admin-services` が行う読み取りの検査（開く・整合性・必須の表・migration の履歴）も、同じ分け方をする:
  内容が不正だと確定したとき（SQLite のファイルでない・破損を検出した・必須の表が無い・履歴がこのアプリのものと違う）だけ
  候補の不正とし、ファイルを読めなかったとき（開けない・I/O のエラー・ほかのプロセスがロックしている）は「検査できなかった」とする。
  予約のときは `validation` ではないエラー（`other`）を返し、前の予約もバックアップも変えない（やり直せる）。
  起動時は適用も削除もせず、予約のファイルと元の DB を残して、次の起動で確かめ直す。
- **組み込みの行への更新・削除・パスワードの設定の拒否**は、500（`other`）ではなく 403（`forbidden`）で返る。
- **認証モードの切り替えとの直列化（ADR-0034 決定 §6）**: `LoginOutcome` に `LoginDisabled` が増えた（`match` を網羅している
  所は腕を足す。`login_handler` は `200 {success:false, error}` で返す）。Tauri のテンプレート（B）は、`auth_config_apply` の
  保存の直後（`apply_mode_to_session`）と起動時に `rest_auth.switch_auth_mode(..)` を呼ぶ。ログインなしのモードを自分の配線で
  持つ派生アプリは同じ 2 か所を写す（写さなければ `AuthState` は既定のログイン必須のままで、今までと同じに動く）。
  写した後は、ログインなしの間、組み込みサーバーがアカウントのログインを断り、切り替えた時点で LAN のアカウントの
  セッションが切れる。
- **`@banto/dock-svelte`: 消したパネルは既定の位置に出る（#782 PR5）**。ドックから隠した・閉じた pane を出し直すと、
  隠した場所ではなく既定のレイアウトでの位置に出る。`DockHost` を直に使う派生アプリは、`createDockState()` の直後に
  `dock.defaultLayout = <既定の DockLayout>` を入れる（入れないと浮動で開く。テンプレートの `/dashboard` を参照）。
  `ThreePaneDock` は自分で入れる。型 `FloatingWindow` の `dockSlot` は無くなり（`dockShare` に置き換え）、保存済みの
  layout の `dockSlot` は読まずに捨てる（layout は読める。データの移行は無い）。詳細は CHANGELOG と
  `packages/dock-svelte/README.md` の「表示メニュー」。
- **`@banto/dock-svelte`: 浮かせた pane の「元の場所に戻す」の結果が変わる（#782 PR6）**。コードを直す所は無い。
  浮かせている間にほかの pane を動かす・隠す・浮かせるをはさんでも、浮かせた時の分割・タブの組へその時の比率で戻り、
  戻す順によらない（前は順で形や比率が変わることがあった）。「浮かせて戻す」「浮かせたまま隣を動かす」を E2E や
  基準画像で見ているアプリは確かめ直す。
- **`@banto/dock-svelte`: レイアウトを外から代入したときの「元の場所に戻す」の規則が変わる（#782 PR7）**。
  浮かせた pane が居る間に `dock.layout = ...`（`ThreePaneDock` の `panels` の変更・`saved` なしの `replaceLayout` を含む）で
  木が変わったとき、その pane は、元いた分割・タブの組が同じ id で残っていればその中の元の位置へ、残っていなければ
  既定の位置（`dock.defaultLayout`）へ戻る。代入で消えた・動いた pane の取り分を配り直す比率の再現（#741・#743）はしない。
  直す所: 代入のたびに分割・タブの組の id を振り直しているなら、そのまま渡す。`DockHost` を直に使い、代入の後も戻したいなら
  `dock.defaultLayout` を入れる。ドラッグ・浮かせる・閉じる・`dockExisting*`・端の帯の結果は変わらない。
- **`@banto/dock-svelte`: 保存する配置は `version: 4` だけ。端の帯の `slot` は無くなった（#782 PR8b）**。派生アプリの作業:
  1. コードに直書きした `version: 2`（と 3）を `version: 4` に替える（既定の配置、試験の fixture、e2e が `localStorage` に
     入れる JSON）。型の付いた所は `pnpm check` で止まる。JSON の文字列は `rg "version\"?: ?[23]\b"` で探す。
  2. fixture の `autoHidden[]` から `slot: { kind: 'root' }` などを消す（`DockAutoHidden` は `{ node, edge, size? }`）。
  3. 保存済みの配置（`version` 1〜3）は読まれず、利用者の配置は既定に戻る。データの移行は無い。読み込みに失敗したら
     既定を出す、という今までの処理があれば足す所は無い（`hydrate` が `false`、`reconcileThreePaneLayout` が `default`）。
  4. 配置の保存・読み込みは今までどおり `serialize()` / `hydrate()`（`ThreePaneDock` は `layoutSnapshot()` / `saved`）を
     通す。配置に欄 `dockedWithAutoHidden`（帯の区画が戻る場所の木）が増えるが、`DockState` が書くので触らない。配置を
     自分で組み替えてから保存している場合（pane を足す・落とす）は、その欄は読み込み時に捨てられ、帯の区画は既定の位置
     （無ければ帯の端）へ戻る。保存した配置を `dock.layout = JSON.parse(..)` で入れている所は `dock.hydrate(..)` か
     `replaceLayout(layout, { saved: true })` に替える（代入では欄を読まない）。
  5. 帯から戻した区画の幅は「帯へ送ったときの分割の中の取り分」になった（前は戻す時点で見えている兄弟に対する割合）。
     見た目の基準画像・E2E で幅を見ていれば確かめ直す。詳細は CHANGELOG と `packages/dock-svelte/README.md` の
     「自動で隠す」。
- **`@banto/dock-svelte`: `dock.homeSlot(id)`・`dockAtSlot`・`restoredAt`・`DockSlot`・`captureDockSlot` / `restoreDockSlot` /
  `captureRegionSlot` / `restoreRegionSlot` は消えた（#782 PR8c、破壊的）**。浮かせた pane を戻すのは `dock.dockBack(id)`・
  `dock.backTree(id)`（戻る先の木の予告。戻れるかは `backTree(id) !== null`）・`dock.hasHome(id)`・`movePanel(id, { back: true })`。
  `hasHome(id)` と `layout.floating` で分かるのは「今」の状態で、同じ id が「ドックされてまた浮かされた」ことは区別できない
  （「同じ浮動か」の同一性に公開の直接の代わりは無い。#782 の決定）。ユーザーの「元の場所に戻す」は、確認（`beforePanelChange`）と
  「待っている間に変わっていたら `stale`」の守りを持つ `movePanel(id, { back: true })` を使う。`backTree(id)` は閉じた浮動にも
  戻り先を返すので、実際に戻す `dockBack` / `movePanel` には窓が開いていることも要る。自分で `captureDockSlot` した
  slot で戻していた所は、`undockPanel` で浮かせて `dockBack` で戻す形に替える（戻る場所は浮かせた時の位置の影の木の墓石）。
  テンプレート・e2e・下流には使用が無かった。

**初回セットアップの撤去（C2b、ADR-0034 §5〜§7・§9）**。C1・C2 の後に作った DB は作り直さなくてよい
（`0015_auth_mode_defaults.sql` が足されるだけ）。

- **取り込むもの（B）**: `core/migrations-{sqlite,postgres}/0015_auth_mode_defaults.sql`、`core/src/first_account.rs`、
  `core/src/startup.rs`・`core/src/bin/banto-serve.rs`・`core/src/rest/mod.rs`、`src-tauri/src/lib.rs` の認証まわり、
  `src/routes/login/+page.svelte`、`src/routes/(app)/settings/SecuritySection.svelte`、`messages/*.json`、`e2e/`。
  自分の migration を 0015 以降の番号で足している派生アプリは番号をずらす。
- **新しい DB はアカウントなし・ログインなしで始まる**。`0015` が `auth.disabled = 'true'`・`auth.disabled_role = 'admin'` を
  入れる（既にある行は変えない。アカウントが居て `auth.disabled` が無い DB には `'false'` を入れる）。初回セットアップの画面・
  `POST /api/auth/setup`・`BANTO_ALLOW_SETUP`・`auth_setup`・`AuthProvider.setup`・`status().initialized`・
  `UsersService::setup_first_user` / `is_initialized` は無い。
- **デスクトップ**はログインなし（`local`）でアプリに入る。**アカウントはユーザー管理で作る**。ログイン必須への切り替えは、
  ログインできる管理者（`kind = 'account'` かつ `role = 'admin'`）が 1 つ以上あるときだけ通る
  （`SettingsService::set_auth_config` が `validation` で断る。画面は `hasAdminAccount` を見てスイッチを止める）。
  認証モードのキーを `settings.set("auth.disabled", ..)` で直接書いている派生アプリは `set_auth_config` に直す。
- **ヘッドレス（`banto-serve`）の最初の管理者**: サーバーを止めて
  `banto-serve create-admin --username <名前> [--display-name <表示名>] < パスワードのファイル`。管理者の作成と
  ログイン必須への切り替えを 1 度に行い、待ち受けずに終わる。**新しい DB の `banto-serve` は、これを実行するまで
  （閲覧公開が off なら）待ち受けない**。運用の手順書・コンテナの起動スクリプト・e2e で `BANTO_ALLOW_SETUP=1` と
  初回セットアップに頼っている所は、この 1 手に置き換える。`display` プリセットの生成物は、初回の seed で
  閲覧公開が on になるので、そのまま（読み取り専用で）起動する。
- **ログインなしの間の REST は読み取り専用**。`banto-serve` が起動時にモードを写す（`startup::check` の結果で
  `auth.switch_auth_mode(..)`）。アカウントのログインは `200 {success:false, error}` で断られ、届くのは閲覧公開と、
  自分で登録した grant だけ。自分の配線で `AuthState` を組み立てている派生アプリは、同じ 1 行を写す。
- **起動時の検査が増えた**（`startup::check`）: `auth.disabled` が無い・`true` / `false` 以外、ログインなしで
  `auth.disabled_role` が無い・知らない値、ログイン必須で管理者のアカウントが 0、`banto-serve` ではさらに
  「ログインなしで閲覧公開も off」。どれも名前と対処を書いたエラーで起動を止める（既定で埋めない）。直すのは
  `banto-serve create-admin`（SQLite のファイルでも PostgreSQL でも、その DB を `BANTO_DB` で指す）か、下のバックアップの手順。
  `SettingsService::auth_config()` も、この 2 つのキーを既定で埋めずにエラーを返す（自分の試験で `settings` を空の表から
  作っている所は、`auth.disabled` の行を入れる）。
- **配線の呼び方（B）**: `startup::check(&db)` → `startup::check(&db, Wiring::Desktop)`（`banto-serve` は
  `Wiring::Headless { seed_viewer_public: <BANTO_VIEWER_PUBLIC=1 か> }`。`BANTO_VIEWER_PUBLIC=1` のときは、検査の前に
  `startup::seed_viewer_public(&settings)` で設定へ書く。検査は保存済みの値だけを見る）。戻り値は `Startup { users, auth }`
  （組み込みの行の id は `.users.builtin_admin_id`、起動時のモードは `.auth`）。`startup::sqlite_restore_manifest()` →
  `sqlite_restore_manifest(wiring)`（復元の候補を、その配線が起動できるかで確かめる）。`api_router` と
  `extra_auth_router` の引数から `allow_setup` が消えた。
- **`@banto/admin-core`（A）**: `AuthProvider.setup`・`LegacyAuthProvider.setup` を削除。`status()` の型は
  `{ grants?: Record<string, boolean> }`。自作の provider から `setup` と `initialized` を消し、ログインの画面の
  「未初期化ならセットアップのフォーム」の分岐を消す。
- **試験・e2e**: `users.setup_first_user(a, b, c)` は `users.create_user(a, b, c, Role::Admin)` にする。Tauri の試験で
  アカウントのログインを確かめる所は、DB をログイン必須にしてから始める（テンプレートは `tests.rs` の `started_for_tests!`）。
  e2e は `webServer` の `command` を `node e2e/serve-with-first-admin.mjs <banto-serve>` にし、最初のシナリオを
  「`create-admin` で作ったアカウントでログインする」にする（`e2e/first-admin.ts` の `loginAsFirstAdmin`）。

**持ち主のキーを `accountId` から作る（C3、#790、ADR-0034 §1）**。DB の作り直しは要らない（`users.account_uid` は C1 で入っている）。

- **何が変わるか**: 画面の `sessionOwnerKey` は、アカウントを `account:<ログイン名>` ではなく `acct:<accountId>` で識別する。
  `accountId` は `users.account_uid`（作成時の乱数）で、同名で作り直したアカウントにも、バックアップの復元の後に同じ
  `users.id` で作ったアカウントにも、**ブラウザーに保存した**前の人の記憶（一覧の記憶・最近のコマンド・最近開いたレコード・
  ドックの配置の手元の控え）が渡らない。`Identity.id` はログイン名のまま。
- **仕切れるのはブラウザーの保存だけ**: サーバーに保存する ui-settings（テンプレートではドックの配置の控え。手元の控えより
  優先して読む）は、C3 の時点ではログイン名で持ち主を決めていた（`ui.{username}.{key}`）。サーバー側の仕切りは
  下の「ui-settings を表 `ui_settings` へ移す」（C4、#786）で入った。
- **`Identity { .. }` を組み立てている Rust（A）**: `banto_server::Identity` に `account_id: Option<String>` が増えた。
  アカウントの verifier・`SessionLookup` は `Some(users.account_uid)`、grant の固定 identity と試験の固定 identity は `None`。
  `UsersService` の `UserIdentity` は `account_uid` を持っているので、`account_id: identity.account_uid` と書ける。
  `user_auth_state` / `audited_credential_verifier` / `user_session_lookup` を使っていれば直す所は無い。
- **`UserIdentity { .. }` を組み立てている Rust**: `account_uid: None` を足す（Tauri のログインなしの合成 identity、試験）。
- **Tauri の `Identity`（B）**: `src-tauri/src/lib.rs` の構造体に
  `#[serde(rename = "accountId", skip_serializing_if = "Option::is_none")] account_id: Option<String>` を足し、
  `identity_from` で `account_id: user.account_uid.clone()` を入れる。`local_identity` は `account_uid: None`。
- **自作の `AuthProvider`（A）**: アカウントの identity に `accountId`（文字列）を載せる。載せないと持ち主のキーが `null` になり、
  ブラウザーに置く持ち主つきの記憶が保存も復元もされない（dev ビルドの console に 1 回だけ警告。`UiSettingsProvider` を通す
  サーバー側の読み書きは止まらない）。grant と `local` には載せない（載せても使われない）。
- **持ち主のキーの値に依存している所**: 試験・E2E・自前の保存のキーにある `account:<ログイン名>` は `acct:<accountId>` になる
  （テンプレートの demo は `acct:demo`）。旧いキーで保存された記憶は読まれない。移す口は無い。
  テンプレートのドックの配置は、手元の控えもサーバー側の控え（下の C4）も引き継がれないので、既定に戻る。

**ui-settings を表 `ui_settings` へ移す・条件付きの書き込み（C4、#786、計画 §4.4、ADR-0034 §8）**。C1 の後に作った v8 用の DB
（`0014_ui_settings.sql` が当たっている）を使っているなら、この変更のための**追加の**作り直しは要らない。v7.11.0 以前の DB は、
この節の最初のとおり v8 では開けないので、新しい DB になる。**どちらの場合も、サーバーに保存していた旧い ui-settings は
引き継がれない**（下の「何が変わるか」）。

- **何が変わるか**: サーバーに保存する ui-settings の持ち主が、ログイン名（`settings` の `ui.{username}.{key}`）から
  アカウントの行（`users.id`。表 `ui_settings` の持ち主 `acct:<users.id>`）になる。同名で作り直したアカウントは前の人の値を
  読めず、アカウントを消すと値も外部キーで消える。grant のセッションは `grant:<kind>`、Tauri のログインなしは `local`。
  **`settings` の `ui.*` に残っている値は読まれない**（移し替えは無い。消しもしない）。テーマ・ナビの配置・ドックの配置・
  ダッシュボードのメモ・一覧の保存ビューなど、サーバーに保存していた画面の記憶は v8 ではサーバーから戻らないので、利用者に
  設定し直してもらう（v7 から上げる場合は DB ごと新しくなるので、同じこと。テーマのようにブラウザーにも控えを持つ項目は、
  その端末では控えの値のまま）。
- **アカウントの削除との順序**: 削除が先に確定した後に届いた書き込みは行を作れない。無条件の PUT と `ifRevision: "0"` は
  外部キーで断られて 401（セッションが無いときと同じ）、revision つきの PUT・DELETE は対象の行が無いので `409`
  （`current` は `value: null`・`revision: "0"`）。PUT が先なら、削除が行も一緒に消す。
- **REST（A）**: `GET /api/ui-settings/{key}` は `{ value, revision }`（無ければ `value: null`・`revision: "0"`）。`PUT` の本文は
  `{ value, ifRevision? }`、応答は `204` ではなく `200 { revision }`。`DELETE /api/ui-settings/{key}?ifRevision=` が増えた
  （`200 { revision: "0" }`）。`ifRevision` が合わなければ `409`（`kind: "conflict"`、`current` に今の `{ value, revision }`）。
  `revision` は書き込みのたびに変わる乱数の文字列で、`"0"` は「行が無い」。
- **Tauri のコマンド（B）**: `src-tauri/src/lib.rs` の `ui_settings_get` / `ui_settings_set` を差し替え、`ui_settings_delete` を足し、
  `invoke_handler` に登録する。`Caller` に `ui_owner`（`DesktopSession::Account` は `UiSettingsOwner::Account(identity.id)`、
  `AuthDisabledLocal` は `UiSettingsOwner::Local`）を足す。`scripts/verify-architecture.mjs` の `DUAL_PATH` に
  `{ tauri: 'ui_settings_delete', rest: 'DELETE /api/ui-settings/{key}', role: 'Viewer' }` を足す。
- **`SettingsService` を直に呼んでいる Rust（A）**: `ui_get(username, key)` / `ui_set(username, key, value)` は無い。
  `ui_get(&owner, key)`（`UiSetting { value, revision }`）・`ui_put(&owner, key, value, if_revision)`・
  `ui_delete(&owner, key, if_revision)` にする。持ち主は、認可したセッションの種類から作る（名前からは作らない）。
- **画面（A）**: 公開の `UiSettingsProvider` の形も変わる（下の「`UiSettingsProvider` を revision つきの形に置き換える」、C5）。
  `@banto/admin-core` とサーバーは同じ版に揃える。`/api/ui-settings/*` を自分で叩いている所と、`PUT` の `204` を待っている
  試験・E2E は直す。
- **アカウントに結び付かないアカウントのセッション**（`SessionValidation::DisabledNoRevocation` の `AuthState` でログインさせた
  もの）は、ui-settings が 401 になる。`user_auth_state` で組み立てる。

**`UiSettingsProvider` を revision つきの形に置き換える（C5、#786、計画 §4.4）**。DB の作り直しは要らない（画面の側だけの変更）。
`@banto/admin-core` の `UiSettingsProvider` を**実装している**所と、`get` / `set` を**直に呼んでいる**所を全部直す。
`createSavedSetting` だけを通して使っている画面は直す所が無い。

- **読む所（A）**: `get(key)` は `{ value, revision }`（無ければ `value: null`・`revision: "0"`）。値だけ要る所は
  `const saved = (await provider.get(key)).value;` にする。
- **書く所（A）**: `set(key, value)` は `{ revision }` を返す。戻り値を見ていなければ、呼び方はそのままでよい（無条件）。
  送信中に同じキーへ続けて書いたときに送られなかった値は、`{ revision: null, superseded: true }` で resolve する
  （「保存された」と扱っていたなら、`superseded` を見て分ける）。
- **別のタブの変更を上書きしたくない所（A）**: 自前の「読んで比べて書く」は `updateUiSetting(provider, key, apply)` に置き換える。
  **`apply` は冪等にする**（同じ変更を 2 回当てても結果が同じ）。冪等にできない変更は、値の中に操作の id を持って重複を落とす。
  自分で条件付きに書くなら `set(key, value, { ifRevision })` と `uiSettingConflict(error)`（`conflict` なら今の `{ value, revision }`、
  でなければ `null`）。`revision` は中身の決まっていない文字列で、大小を比べない。`ifRevision` に返すだけにする。
  **読んだ値を後の書き込みに持ち込むときは、間にセッションが替わっていないことを確かめる**（`get` はセッションを見ない。
  `"0"` はどのアカウントでも同じ revision なので、条件だけでは別のアカウントへの書き込みを止められない）。`updateUiSetting` は
  これを行う（替わったら `unauthorized` で止まる）。自分で書くなら、読む前に `const same = provider.sessionGuard?.()` を取り、
  書く直前（同じ同期の 1 歩の中）に `same?.() === false` なら止める。

  ```ts
  import { updateUiSetting } from '@banto/admin-core';

  // 冪等: 何回当てても pinned に id が 1 つ入るだけ。
  await updateUiSetting(provider, 'items.pinned', (current) => {
  	const pinned: string[] = current === null ? [] : JSON.parse(current);
  	return pinned.includes(id) ? (current as string) : JSON.stringify([...pinned, id]);
  });
  ```

- **消す所（A）**: `remove(key, { ifRevision? })` が増えた（`{ revision: "0" }`）。空文字を書いて「無い」を表していた所は、
  これに置き換えられる。
- **`UiSettingsProvider` を自分で実装している所（A）**: 3 つのメソッドを新しい形にする。`get` は `{ value, revision }`、
  `set` は条件を確かめてから書いて `{ revision }`（合わなければ
  `new ProviderError({ kind: 'conflict', message, current: { value, revision } })` を投げる）、`remove` を足す。
  revision は書き込みのたびに変える（同じ値を書いても変える）。条件付きの `set` に `superseded` を返さない。
  セッション（ログインしている相手）を持つ実装は、省略可の `sessionGuard()`（今のセッションを覚えて、「まだ同じか」を返す
  関数を返す）も実装する。無いと、`updateUiSetting` はセッションの切り替えを検出できない。
  試験のモックは `get: async () => ({ value: null, revision: '0' })`・`set: async () => ({ revision: 'r1' })`・
  `remove: async () => ({ revision: '0' })` の形にする。
- **テンプレート（B）**: `apps/admin-template/src/lib/settings.svelte.ts`・`src/lib/banto/locale.ts` の読み取りが
  `.value` を取るようになった。コピーしているなら取り込む（ほかの呼び手は `createSavedSetting` 経由で、変更なし。
  `src/lib/banto/dockLayoutStore.svelte.ts` は下の K4 で消えるので、取り込まずにパッケージの口へ載せ替える）。
- **ブラウザーの保存（`createLocalUiSettings`）**: 値の置き場所（`banto.ui.<key>`）は変わらない。revision を置くキー
  `banto.ui-rev.<key>` が増える。`banto.ui.*` を直に書いている試験（E2E の初期値など）はそのままでよい
  （次の読み取りで新しい revision が付く）。書き込みは Web Locks API（`navigator.locks`）のロックの下で行うので、
  値が localStorage に入るのは `set` を呼んだ同期の間ではなく少し後（`set` の Promise を待てば入っている）。`set` の直後に
  同期で `localStorage` を読んでいる試験は、待つ形にする。Web Locks API の無い環境（secure context でないページなど）では、
  条件付きの書き込みはタブをまたいだ上書きを防げない（同じ文書の中だけ）。ロックの仕組みはあるのに取れなかったときは、
  書かずに `storage` のエラーになる（ロックを迂回しない）。

**dock の配置の保存をパッケージの口へ載せ替える（K4、#791 の後半、計画 §4.6）**。DB の作り直しは要らない。
テンプレートの `src/lib/banto/dockLayoutStore.svelte.ts`・`routes/(app)/tree/workspace-dock/threePaneLayoutTarget.ts`
（とそれぞれの `.test.ts`）は消え、同じものが `@banto/dock-svelte` の `createDockLayoutStore`・`createThreePaneLayoutTarget` に
なった。写して持っている派生アプリ（B）は次の順で載せ替える。キーと値の形は変えていないので、**v8 の保存先
（表 `ui_settings`・localStorage）にあり、形が `version: 4` の値**は載せ替えの後もそのまま読める（v7 以前のサーバーの
設定や `version` 1〜3 の配置は、この載せ替えでは読めるようにならない。上の C4・#782 PR8b のとおり）。

1. **import を替え、写したファイルを消す**: `createDockLayoutStore`・`createThreePaneLayoutTarget`・型
   （`DockLayoutTarget`・`DockLayoutStore` など）は `@banto/dock-svelte` から取る。写した 2 ファイルとその試験を消す。
2. **持ち主を渡す**: `createDockLayoutStore({ ..., scope: currentSessionScope(), isCurrent: isCurrentSessionScope })`
   （どちらも `@banto/admin-core`）。前は既定で入っていたが、パッケージは admin-core を import しない。**渡し忘れると
   「持ち主なし」になる**（localStorage の写しが `storageKey` そのままのキーになり、利用者ごとに分かれない。provider の
   読み書きを止めるのは provider の `sessionGuard()` だけになる）。ログインの無いアプリ（キー 1 つ）は渡さなくてよい。
3. **保存のきっかけを `onLayoutCommit` にする**: `$effect(() => { const json = dock.serialize(); untrack(() => store.changed(json)); })`
   のような「読んで知らせる」effect を消し、`<DockHost {dock} onLayoutCommit={store.commit} />`
   （`ThreePaneDock` も同じ prop）にする。`store.changed`・`store.reset`・`store.scope` は無い。
   `ThreePaneDock` で `reason === 'reset'` を分けて `target.withoutApplying(() => store.reset())` を呼んでいた所は、
   `onLayoutCommit={store.commit}` だけでよい（`withoutApplying` は無い）。マウント時の
   `store.changed(target.serialize())` も要らない（`target.attach()` → `store.load()` だけ）。
4. **「既定に戻す」を dock の側で行う**: `DockHost` は
   `host.replaceLayout(既定のレイアウト, { saved: true, commit: 'reset' })`、`ThreePaneDock` は `three.resetLayout()`。
   `'reset'` が `store.commit` に届き、既定が利用者の変更として保存される（既定が出ている間でも書く）。保存した値を
   消したいアプリは `reset: 'remove'` を渡す（provider の `remove(key)` と localStorage の写しを消す）。`DockHost` の
   `replaceLayout` は `beforePanelChange` を通るので、表示から外れる pane に下書きの確認を出しているアプリでは、
   「既定に戻す」でも確認が出るようになる。
5. **`unmount` の flush はそのまま**: `$effect(() => () => store.dispose())`。
6. **確かめる**: ドラッグ以外の変更（「表示」メニューの切り替え・キーボードでの仕切りの移動・タブの切り替え・自分の
   `dock.*` の呼び出し）の後に 1 回保存されること、「既定に戻す」の保存が 1 回であること、再読み込みで配置が戻ること。
   E2E で `localStorage` の書き込みの回数を数えている所は、ドラッグの途中の書き込みが無くなる（確定の後に 1 回）。

`dock.serialize()` を自分で保存しているだけのアプリ（この部品を使っていない）は、何もしなくてよい。

**ダッシュボードを 1 つの dock のウィジェット盤にした（#716 の W1・W2、B のみ。取り込みは任意）**。共通パッケージの口は
変わらない。ダッシュボードのページ（`routes/(app)/dashboard/+page.svelte`）をコピーして使っているアプリが、新しい形を取り込むときの手順。

- **何が変わるか**: KPI の帯は固定のまま。その下の固定のカードの格子と「分析ワークスペース」の枠が無くなり、チャート・一覧・メモが
  1 つの `DockHost` に載る。配置の保存キーが変わる（設定 `dock.dashboard` → `dashboard.widgets`、localStorage
  `banto.dock.dashboard:<owner>` → `banto.dashboard.widgets:<owner>`）ので、**利用者が保存した配置は既定へ戻る**（旧い値は読まず、
  変換もしない。v8 は DB ごと新しくなるので、サーバーの側には旧い値がそもそも無い）。
- **無くなったファイル**: `src/lib/banto/panels.ts`（`PANEL_DEFS`）と `src/lib/components/DashboardPanel.svelte`。
- **取り込むファイル**（どれも `apps/admin-template/src/lib/`）: `banto/dashboardWidgets.ts`（登録）・`banto/dashboardData.svelte.ts`
  （items を 1 回読む）・`banto/dashboardKpis.ts` と `components/DashboardKpiStrip.svelte`（KPI の帯）・`banto/dashboardLayout.ts`
  （既定の配置・dock の高さ・保存キー・保存値の確かめ）・`components/dashboard/`（ウィジェットの部品、枠 `DashboardWidgetFrame.svelte`、
  1 列で積む `DashboardWidgetStack.svelte`、チャートの高さを合わせる `charts/ChartFit.svelte`）と、ページ・`routes/panel/[id]/+page.svelte`・
  `components/PanelIcon.svelte`・`messages/{ja,en}.json` の差分。
- **自分のパネルを移す**: `PANEL_DEFS` の 1 行 + `DashboardPanel.svelte` の分岐 1 つ → `dashboardWidgets.ts` の登録 1 件
  （`id`・`titleKey`・`icon`・`width`・`height`・`component`）+ 部品 1 ファイル（props は `DashboardWidgetProps` = `data`・`height`）。
  既定の配置に置くなら `dashboardLayout.ts` の `DEFAULT_ROWS` に id を足す（置かなければ「表示」メニューから足せる）。
  **`id` は保存値に入るので、あとから変えない**（登録に無い id を含む保存値は捨てられ、既定の配置が出る）。
- **確かめる**: 追加・非表示・並べ替えが再読み込みの後も残ること、「レイアウトを既定に戻す」で保存した値が消えること、
  キオスクで組み替えられないこと、幅を狭めると 1 列になり、戻すと配置がそのままであること（`e2e/demo/dashboard-layout-commit.spec.ts`）。
- **期間フィルタの共有（W3。取り込みは任意）**: 見出しに「期間」の操作が増え、KPI の帯と `usesPeriod: true` のウィジェットが、期間で絞った同じ行で描かれる。
  取り込むのは `banto/dashboardPeriod.ts`（新規）と、`banto/dashboardData.svelte.ts`・`banto/dashboardWidgets.ts`（`dashboardDataFor`）・
  `components/dashboard/DashboardWidgetFrame.svelte`・`DashboardWidgetStack.svelte`・ページ・`messages/{ja,en}.json`（`dashboard.period*`）の差分。
  自分のウィジェットは、期間に追随させるものだけ登録に `usesPeriod: true` と書く（部品は変えなくてよい）。見本は「データの中でいちばん新しい
  `updatedAt`」から数えるので、今日から数える・自分の日付の列で絞るなら `dashboardPeriod.ts` を書き換える
  （[recipes/dashboard-widgets.md](recipes/dashboard-widgets.md)）。期間は保存されない。

**派生アプリ向けの確認と、足した口の使い方（D1 の所見・D2・D4）**。DB の作り直しとは別に、v8.0.0 へ上げるときに下流の
コードを grep して確かめる所と、新しく足した口で置き換えられる回り道。banto-industrial（v7.9.0）・temp-scada（v7.10.0）の
読み取りの結果は [所見 §6](reviews/downstream-usability-d1-2026-11.md) の表（識別子ごとの一致数）。

- **`status().initialized` / `is_initialized()` を入口・grant の条件にしていた派生アプリ**（ChronoGazer の「この PC から続ける」
  など）。この 2 つは無い（上の初回セットアップの撤去）。**置き換え先はここでは断定しない**: 新しい DB は初回からログインなしで
  始まり「未初期化」の状態が無いので、条件の意味そのものを見直す。認証モード（`auth.disabled`）や管理者のアカウントの有無
  （`hasAdminAccount` / `has_admin`）で同じことが書けるかは、banto 側では**未確認**。自分のアプリで何を判定したかったのかから
  決めて、試す。
- **自作の模擬サーバー・デモ（`/api/ui-settings`・`/api/auth/status` を返すもの）**: `/api/ui-settings/{key}` は
  `{ value, revision }` を返し、`PUT` は `{ value, ifRevision? }` を受けて `200 { revision }` を返す（C4・C5 の項）。
  `/api/auth/status` は `initialized` を返さない。標準は `grants` で、派生アプリ固有の項目は `AuthStatusExtras` で同じ JSON に展開される（模擬から削るのは `initialized` だけで、固有の項目は残す）。`/api/auth/setup` の模擬は消してよい。
- **`dock.layout` を自分で代入している・配置の木を自分で歩いている所**: 代入は、浮かせた pane の「元の場所」の規則が変わる
  （上の #782 PR7 の項）。木を歩いて「画面に出ているか」を調べているだけなら `dock.isOnScreen(id)`（`dock.panels[].onScreen`、#792）に
  置き換えられる。「操作できるか」「前面のタブか」の判定は別なので、置き換えない。
- **`resetDemoToken` のような「トークンを置き直す」回り道**（デモ・試験でログイン状態を作るため）: `createHttpAuthProvider` の
  `storage: 'memory'`（#838）に替えられる（`sessionStorage`・`localStorage` に触らず、再読み込みでログインし直す）。**初めの
  トークンは渡せない**ので、最初から入った状態を作る回り道は残る。
- **`ReachCheckClock`・`SystemReachCheckClock`・`ReachCheckState::with_clock`（#818）は無い**。`ReachCheckState::new()`（常に実時計）を使う。
  ストアの外の試験から時計を差せなくなる（クレート内の試験のみ）。下流（banto-industrial・temp-scada）に使用なし。
- **items の新規作成の `file` 欄（F2、B。#714）**: `ResourceDetail` の `file` 欄は、`uploadWhile`（セッションの確認つきの送信、
  `lib/resource/sessionUpload.ts`）を持つ添付のクライアントだけが送る。テンプレートの `lib/banto/attachmentsClient.ts` は持つ。
  自前の `AttachmentsClient` を渡している派生アプリは `uploadWhile` を足す。ガードの位置も条件で、ファイルを読み終えたあと、
  資格情報を取って送信を始める同じ同期の区間（間に `await` を挟まない）で `guard.canSend()` を確かめ、`false` なら送らない。
  読む前の確認だけでは途中のログアウトを拾えない。始まった送信を取り消す機能ではない（実装は `lib/resource/sessionUpload.ts`）。
  無いと送らずにエラーにする（送信の途中でログアウトや
  別ユーザーへの切り替えがあっても、古いセッションの資格では送らないための確認）。取り込まないなら不要。

**足した口で置き換えられる回り道（D2・D4。どれも足すだけ・既定は今までどおり）**。下流の自前の包みを置き換えるときの目安。

- **`BantoGrid` の `columns` の差し替え（#890）**: 後から差し替えても作り直さずに反映し、残る列の列幅・並び順・並べ替え・絞り込み・
  固定・非表示・グループ化・スクロールを保つ。全部を保つわけではない: 消えた列の条件は外れ、セルの選択は同じ行に引き継げるときだけ残る
  （引き継げなければ外れ、行順が変われば矩形の選択は 1 つのセルに縮む）。`GridState` に `setColumns`・`columns`・`conditionsRevision` が
  増えた。`columns` が変わるたびに `{#key gridEditMode}` で作り直していた所（Hub）は、`{#key}` を外せる（外すときは、編集の途中と列の追加・削除を確かめる）。
- **座標で開く文脈メニュー `Menu` の `openAt({ x, y }, { returnFocus? })`（#889）**: `trigger` を省いたメニューを、
  `BantoTree.onContextMenu`・`BantoGrid.onRowContextMenu` の座標のまま開く。位置の補正・キーボード・層の判定は共通で、
  閉じるとフォーカスは開いた元へ戻る（`returnFocus` に要素を渡すと戻り先を変えられる）。自前でメニューの位置・外側クリック・Escape を組んでいた所
  （Hub の `TreeContextMenu`、temp-scada の `ContextActions`）を置き換えられる。
- **`ThreePaneDock` の `sideWidthUnit="px"`（#892）**: 部品の幅が変わっても中央以外の区画が px のまま、中央が伸び縮みする。
  保存形式（`version: 4`）は変わらない。中央は 320px を保ち、足りなければ左右が縮む。保存した比率から再読み込みしたときに同じ px になることは保証しない。幅を自分で測って直していた所（temp-scada の `keepDesignerPaneWidths`）を置き換えられる。
- **`BantoTree` の `rowActions`・`expansion` / `onExpandedChange`・`canDrop` / `onDropTargetChange`（#821）**: 行末のボタン、
  展開を外から決める（`undefined` に戻すと木の持つ展開に戻る）、ドロップの可否を聞く。木をラップして自前で足していた所の置き換え先。
- **日付のピッカー**: 見出し（年と月）を押すとその年の 12 か月、その見出し（年）を押すと 12 年の格子へ切り替えて選べる（#908・#920、`DateInput`・`DateTimeInput`・
  `DateRangeInput` の見た目が変わる）。月を 2 つ並べる `DatePicker`・`DateRangePicker`（#910）が増えた。
- **IME の変換中の判定（#891・#898・#905・#907）**: 入力欄の Enter・Escape で `isComposing || keyCode === 229` を見る。
  `BantoTree` の名前変更・`DateInput` ほか。自前で同じ回避を足していた所は、パッケージ側の判定と二重になる（残しても動く。整理してよい）。
- **内部になったもの（使っていないはず）**: `EditController`（`BantoGrid` の編集の状態遷移、#822）・`createTextMirror`（ピッカーの
  入力欄の文字の同期、#816）・`PickerDialog`（#914）は公開の口ではない。挙動は変わらない。
- **保守者向け（#811）**: 日付・時刻の文字列の決まりの原本は `packages/ui/src/datetime-core.ts`、forms・grid-svelte の
  `datetime-core.ts` は `pnpm sync:datetime-core` が書く写し（手で直さない。`pnpm check:datetime-core` が CI で見る。conventions §4）。
  派生アプリが日付の解析を自前で持っているなら、`@banto/ui` の公開の口へ寄せられる。

**起動が止まった DB をバックアップで戻す手順（画面を通らない）**: アプリを止める → 戻したいバックアップ
（同じ版のアプリで取ったもの）を、その DB のバックアップのディレクトリ（`<DBの親フォルダ>/backups/<DBファイル名>/`）に
`restore-pending.sqlite3` という名前で置く → 起動する。起動は「予約の適用 → migration → 初回の seed → 設定の読み取り」の
順で進む。置いたファイルも適用の直前に検査され（整合性・必須の表・migration の履歴・起動時の検査 = 組み込みの行・予約名の当たり・認証モードの設定・ログイン必須での管理者・`banto-serve` では待ち受けの可否）、
内容が不正なら消されて、元の DB は変わらない。ファイルを読めなかった・検査を終えられなかったときは、消されずに残り
（元の DB も変わらない。標準エラーに理由が出る）、原因を直した次の起動で適用される。SQLite 専用（PostgreSQL は運用者の道具で戻す）。

### 4.3 参加のアプリに切り替える（v12.0.0、#1195）: DB は持ち越さない

自前のアカウントを持つアプリを、利用者をほかのアプリ（発行元）に任せる「参加のアプリ」に切り替えるのは、版の
取り込みではなくアプリの作り替えで、**DB の移行は無い**（[ADR-0042](adr/0042-shared-identity-assertion.md)）。
手順の全量は [recipes/join-shared-identity.md](recipes/join-shared-identity.md)。要点:

- 参加の組（`core/migrations-joiner-sqlite/`・`-postgres/`）を写し、`db.rs` の `MIGRATION_SET` を
  `MigrationSet::Joiner` にする。業務の migration は基準版（6）の後に足し、表の名前を
  `scripts/lib/migration-sets.mjs` の `JOINER_APP_TABLES` に書く。
- **参加の組の新しい DB で始める**。従来の DB を向けると migration の検査で止まり、違う組の DB への復元は
  断られる。新しい DB はログイン無し（`auth.disabled=true`・`auth.disabled_role=admin`）で始まる。
- **発行元のログインへ切り替える保存の前に、このアプリに管理者として入れることまで確かめる**: 発行元が
  応答するだけでは足りない。少なくとも 1 人の運用の管理者が、同じ `aud`・認可の経路で新しくログインでき、
  このアプリの管理の権限を持つこと。そうでなければ保存しない。編集中の設定の下書きは、切り替えの前に反映か
  解除しておく（前の持ち主のロックは引き継がれない。本体は残る）。
- **従来の DB のまま参加に切り替えると、個人の UI 設定の保存は 500 になる**。`acct:<users.id>` の行は、
  確認済みの旧アカウント↔発行元の `account_uid` の対応だけで `sub:<account_uid>` へ写す（同じ名前だけでは
  引き継がない）。
- 切り替えをやめる（従来の組に戻す）ときも、戻せるのは従来の DB のバックアップだけ（参加の DB は従来の組へ
  戻せない）。古い DB のファイルを保管しておく。

## 5. 派生アプリの基準版の記録（同期記録）

派生リポジトリに、Banto のどの版を基準にしているかを**依存とコピーで別々に**残す。ツールは作らず、
派生リポジトリの README（または `docs/banto-sync.md`）に次の節を置いて手で更新する。

```markdown
## Banto 同期記録

| 対象                          | 基準                     | 備考                                                  |
| ----------------------------- | ------------------------ | ----------------------------------------------------- |
| 依存（`@banto/*`・`banto-*`） | タグ `v1.7.3`            | package.json と Cargo.toml の全てが同じタグ（確認日） |
| テンプレートの同期元          | タグ `v1.5.0`（`<sha>`） | `apps/admin-template` からコピーした日。rename 済み   |

### テンプレート取り込み状況（部分適用の記録）

| Banto 版 | 項目（関連 PR）                            | 状態   | 派生側の PR / メモ              |
| -------- | ------------------------------------------ | ------ | ------------------------------- |
| v1.6.0   | 設定画面のページ分割（#197・#198）         | 取込済 | #34。独自の節は connectivity へ |
| v1.7.3   | 一覧の並び（unique key）                   | 不要   | A のみ。B の変更なし            |
| v2.0.0   | SessionController 配線（#260・#264〜#266） | 一部   | #41。手順 1〜4 済み、5〜7 未    |
```

- **単一の基準版を「全部適用済み」と読まない。** 依存を v2.0.0 に上げても、テンプレートの同期元が v1.5.0 のままなら、
  v1.6.0 以降の B の変更は未取り込みの可能性がある。2 行を別に持つのはそのため。
- 部分適用（一部の画面だけ取り込む、特定の変更を見送る）は、下の表に**項目単位**で書く。状態は
  `取込済` / `一部` / `見送り` / `不要`（A のみ）の 4 種で足りる。見送りには理由を書く。
- 同期元の commit は `git rev-parse vX.Y.Z` で得られる。リリース版はタグで足りる。候補版（未リリースの
  commit）を検証・採用したときは commit を書く（8 節）。
- 全部を取り込み終えたら「テンプレートの同期元」の行を新しい版に更新する（途中は上げない）。

## 6. 更新後の確認

**その版に関係する範囲に絞る。** 毎回全画面を見る必要はない。リリースノートの「確認項目」を優先する。最低限は次の 4 つ。

1. `pnpm install --frozen-lockfile`・`pnpm check`・`pnpm build`（A の追従漏れ・型エラー）。
2. **`pnpm dev`（Vite の dev サーバ）でブラウザを開き、主要画面が描画されること。** `check`・`build` は dev の
   依存事前バンドルを通らないため、#150（`js_parse_error`／500）のような不具合は dev でしか出ない。
3. `cargo check` / `cargo test`（Rust の追従。PostgreSQL を使うテストは DB が要る）。
4. 変更に関係する操作（認証を触った版ならログイン・ログアウト・別タブの切り替え、設定画面を触った版なら各カテゴリの
   保存、など）。Tauri なら `pnpm tauri dev` でも一度。

## 7. セキュリティ修正の扱い

- Banto 側の修正は、リリースノートに**影響する利用形態**（LAN 公開・Tauri のみ・PostgreSQL 利用 など）と
  **推奨対応**を書く。派生側は、自分の利用形態が該当するかをまず判断する。
- **A の修正はタグを上げれば入る。B の修正は自動では入らない。** 修正が B のファイルにあるときは、リリースノートに
  「コピー側の取り込みが必要」と明記する。派生側は優先して取り込み、同期記録に残す。
- 修正だけを取り込みたいときは、全版の B を追わず、その修正のコミットだけを `git diff` / `cherry-pick` で適用し、
  同期記録を `一部` にする（残りは通常のタイミングで追う）。
- Banto の CI（`pnpm audit` / `cargo audit`）は Banto 自身の依存が対象。派生固有の依存は派生側の CI でも監査する。

## 8. 外部利用の互換性確認（Banto 側の検証と手順）

派生アプリの更新が成り立つことを、Banto 側でどこまで機械的に保証し、何を手順で補うか。

### 8.1 CI が保証しているもの

| 経路                                                                    | 何を保証するか                                                                                                       | 外部利用（Git 依存 + サブディレクトリ）を通るか |
| ----------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| [ci.yml](../.github/workflows/ci.yml)                                   | モノレポ内（`workspace:*`・`path` 依存）の lint・型検査・test・build・Rust・PostgreSQL・e2e・audit                   | いいえ（ソース直接参照）                        |
| [template-acceptance.yml](../.github/workflows/template-acceptance.yml) | コピー → rename → 型検査・cargo check、各プリセットの scaffold → build・cargo test                                   | いいえ（コピー後も `workspace:*` のまま）       |
| [tauri-check.yml](../.github/workflows/tauri-check.yml)                 | `src-tauri` のビルド                                                                                                 | いいえ                                          |
| [external-consumer.yml](../.github/workflows/external-consumer.yml)     | 外部利用 fixture に Git 依存で導入 → `vite dev` を起動してブラウザで描画 → `pnpm check`・`pnpm build`・`cargo check` | **はい**（8.2）                                 |

「Git 依存 + `path:` で `@banto/*` を導入し、`pnpm dev` を起動する」経路は、`files: ["src"]` による配布物の
絞り込み、サブディレクトリの解決、node_modules 実体になったときの Vite の dev 事前バンドル（#150、ADR-0007）を
含む。`pnpm build`・`pnpm check` だけでは見つからないので、external-consumer.yml がブラウザで確かめる。

### 8.2 外部利用 fixture の CI（external-consumer.yml、#271）

[fixtures/external-consumer/](../fixtures/external-consumer/) に最小の派生アプリを置き、CI で外部利用の経路を
通す（2026-10-01 に CI 化。それまでは手順だけだった）。

- **fixture**: SvelteKit（adapter-static・SSR なし）。`.svelte.ts` をソース配布する 5 パッケージ（admin-core・
  dock-svelte・forms・grid-svelte・tree-svelte）と theme と ui（`.svelte` と `.ts` だけで `.svelte.ts` を持たないので exclude の対象外。
Git 依存の導入と svelte-check・vite build を確かめるために、部品を 1 つ描画する）を `github:tyaro/banto#<ref>&path:packages/<x>` で入れ、
  `+page.svelte` で import して `data-testid="banto-loaded"` に描画する。Rust 側（`rust/`）は公開対象の 6 crate
  （`crates/*`）を `git = ..., rev = "<ref>"` で入れる。対象の一覧は `verify:architecture`（rule
  `external-consumer-fixture`）が workspace から洗い出して突き合わせ、漏れがあれば落とす。
- **検証する commit**: PR は head SHA（同じリポジトリのブランチからの PR だけ。fork からの PR はスキップ）、
  `workflow_dispatch` は入力の ref。fixture の依存には SHA（Cargo は `rev`）を書く。リリースタグの push（と
  dispatch に既存のタグ名を渡したとき）は、依存に**タグ名**を書き（npm `#vX.Y.Z&path:`、Cargo `tag = "vX.Y.Z"`。
  派生アプリと同じ形）、タグ名での解決を確かめる。このとき fixture とスクリプトは workflow を起動した commit
  （tag push ならタグの commit、dispatch なら通常 main）のものを使う。fixture の無い古いタグも検証できるが、今の
  fixture が import する export がそのタグに無ければ失敗しうる。あわせてタグ名と**タグの commit** の各
  マニフェストの version の一致を `check-versions.mjs --tag` で検査する。PR は `packages/**`・`crates/**`・Vite／svelte／pnpm／Cargo の設定・
  fixture・ワークフロー自身を変えたときだけ走る。
- **合格条件**（job `npm`）: `vite dev` で開いたページにマーカーが描画される、`console.error`・`pageerror` が
  ゼロ、dev ログに依存オプティマイザのエラー（`error while updating dependencies`・`js_parse_error`）が無い、
  続けて `pnpm check`・`pnpm build` が通る。あわせて `pnpm test`（vitest + jsdom）が、Git 依存で入れた `@banto/charts/testing`（#852）を読んで系列が SVG に描かれること・`restore()` 後に差し替えが残らないことを確かめる（タグの経路では、そのタグに `./testing` が無ければ落ちる）。#150 が再現しても dev の `/` は 200 のまま（動的 import が 504 →
  クライアント側の 500 画面）なので、HTTP の応答では判定しない。job `rust` は `cargo check` と
  `cargo check --all-features`（postgres・system-metrics の feature の経路）。
- **診断**（job `npm-no-exclude`、成功条件にしない）: `optimizeDeps.exclude` を外して dev + Playwright だけを流し、
  #150 が再現したかを step summary に残す。再現しなくなったら exclude が不要になった可能性があり、ADR-0007 を
  見直す合図。
- **ネットワーク**: github.com（codeload）からの取得は 3 回まで再試行、cargo は `CARGO_NET_RETRY=5`。fixture の
  lockfile は commit してあり、ref を書き換えた後は `--no-frozen-lockfile` で入れる（再解決されるのは `@banto/*`
  だけで、推移依存は lockfile のまま）。Rust の `Cargo.lock` は commit しない（新しい派生アプリと同じく、その
  時点の crates.io で解決する）。
- **失敗時**: PR は赤になる（必須チェックにはしていない。赤ならマージしない）。タグで失敗したときは tracking
  issue（ラベル `external-consumer-failure`）を起票する。dev ログと Playwright のレポートは artifact に残す。
- **検証した組み合わせ**: step summary に Node.js・pnpm・Svelte・SvelteKit・Vite・Rust の実際の版と検証した
  commit を出す（下の表は範囲。実際の版は run の summary が正）。
- **対象外**: SSR ありの構成（adapter-node 等）は検証しない。派生アプリは adapter-static の SPA 構成を前提に
  している。
- **banto 本体専用**: fixture・ワークフロー・`scripts/external-fixture-set-ref.mjs` は scaffold した派生アプリには
  含まれない（`scripts/scaffold.mjs` が全プリセット共通で除去する）。コピー・rename しただけのリポジトリでは、
  ワークフローは `tyaro/banto` 以外では走らない。

### 8.3 候補 commit・リリースタグの検証手順

通常は CI（8.2）に任せる。**リリースタグを打つ前**に main の SHA で `external-consumer` を `workflow_dispatch`
し、緑を確認する（[publishing.md](publishing.md)「タグ運用規約」）。ローカルで同じことを確かめるときは、Banto
リポジトリの中で次を流す（`<ref>` は GitHub に push 済みの commit SHA かタグ）。

```sh
# ルート: Playwright を使うためにルートの依存を入れておく（fixture の `pnpm check` も
# playwright.config.ts の型解決にこれを使う。無いと Cannot find module '@playwright/test'）
pnpm install
node scripts/external-fixture-set-ref.mjs <ref>

cd fixtures/external-consumer
pnpm install --no-frozen-lockfile
pnpm dev            # 手で開く場合（http://127.0.0.1:4319/）
pnpm check && pnpm build
cd rust && cargo check && cargo check --all-features

# ブラウザでの判定（ルートから。exclude 無しの診断は BANTO_FIXTURE_NO_EXCLUDE=1 を付ける）
pnpm exec playwright test --config=fixtures/external-consumer/playwright.config.ts
```

fixture は自分の `pnpm-workspace.yaml`（`packages: []`）でルートの workspace から独立している。
`--ignore-workspace` は要らない（これが無いと fixture で `pnpm install` してもルートのインストールに化ける）。
確認が済んだら `node scripts/external-fixture-set-ref.mjs <現行リリースタグ>` で戻し、fixture の
`pnpm-lock.yaml` の差分は commit しない（commit する値は現行リリースタグ）。
fixture が commit している ref は現行リリースタグなので、**main にしか無いパッケージ（新しく足した `.svelte.ts`
同梱パッケージなど）を試すときは、ref を main の SHA に書き換えてから** install する（既定の状態ではそのパッケージ
の `path:` がタグに無く、install が失敗する）。リリース時に fixture の ref を新しいタグへ上げる手順は
[publishing.md](publishing.md)「タグ運用規約」。

**確認する組み合わせ**（Banto の現行の基準。ルート `package.json`・`apps/admin-template/package.json`・CI）:

| 項目       | 範囲                                                    |
| ---------- | ------------------------------------------------------- |
| Node.js    | `>=26`（CI は 26）                                      |
| pnpm       | 10.x（`packageManager: pnpm@10.33.0`）                  |
| Svelte     | `^5.57`（runes 前提）                                   |
| SvelteKit  | `^3.0`（v4.0.0 から。v3.x までは `^2.70`）              |
| TypeScript | `^6.0`（kit 3 の peer。7 は対象外）                     |
| Vite       | `^8.3`                                                  |
| Rust       | 1.95 以上（`rust-version`。CI は stable、edition 2021） |

`banto-*` を Git 依存で使うアプリの Rust がこれより古いと、cargo はコンパイルの前に版の不足を知らせて止まる
（`rustup update stable` で上げる）。

組み合わせを変える版（Vite のメジャーなど）は、リリースノートにその旨を書き、fixture の依存の版も揃える
（fixture の Vite／Svelte 系の devDependencies は `apps/admin-template/package.json` と同じ範囲指定に揃え、
`verify:architecture` の rule `external-consumer-fixture` が文字列の一致を検査する）。

### 8.4 役割分担

| 担い手                               | 範囲                                                                                                                                                 |
| ------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| Banto の CI（ci.yml ほか）           | 共通契約（モノレポ内のビルド・テスト・scaffold・セキュリティ監査）                                                                                   |
| Banto の CI（external-consumer.yml） | 外部利用の経路（Git 依存での導入・dev 起動とブラウザでの描画・check・build・`cargo check`）。タグ後の実行はタグ名での解決と version の一致を確かめる |
| 派生アプリの CI                      | 各アプリ固有のテスト・画面・実機。Banto の CI へは集約しない                                                                                         |
| 手順（8.3）                          | リリース前の `workflow_dispatch` と、ローカルでの切り分け                                                                                            |

## 9. 共通 UI のパッケージ化（#220）への適用

共通 UI を `@banto/*` のパッケージとして切り出す場合、**その UI は経路 B から A へ移る**。同じ案内の形で書ける。

- リリースノートでは、その UI を使っている派生アプリに「コピー済みのファイルを削除し、パッケージの import に
  置き換える」移行を B の項目として書く（v2.0.0 の SessionController のように A と B がセットになる）。
- 置き換えが済むまでは、同じ UI がコピー側と依存側に二重にある。同期記録の表で、**どの派生アプリがどちらを
  使っているか**（`コピー` / `パッケージ`）を持つ。
- 以降の修正は A を上げるだけで入る。コピー側が残っている間だけ B の取り込みが要る（7 節）。
- `.svelte.ts` を含むパッケージなら、`optimizeDeps.exclude` に加える案内を B の項目に必ず入れる（3.1）。

## 10. 具体例

### 例 1: v1.5.0 → v1.6.0（設定画面の分割。B のみ）

CHANGELOG の [1.6.0](../CHANGELOG.md) 冒頭のとおり、`@banto/*`・`banto-*` は版数が上がるだけで実装は v1.5.0 と
同一。**A は「タグを上げてもよいし、上げなくてもよい」。対象は B（テンプレートの設定画面）だけ。**

| 経路      | 項目                                                         | 取り込み                                                                                                                                                                                                                                                                      |
| --------- | ------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A         | `@banto/*`・`banto-*`                                        | 不要（実装は同一）。揃えたければタグを 1.6.0 へ                                                                                                                                                                                                                               |
| B         | 設定画面（`apps/admin-template/src/routes/(app)/settings/`） | `+page.svelte`（1,812 行）を廃止し、`+layout.svelte`・`+layout.ts`・`categories.ts`・`shared.ts`・`settings.css`・`*Section.svelte` 5 本・カテゴリごとの `+page.svelte` / `+page.ts`・共有ストア 2 本（`authSettingsStore.svelte.ts`・`systemInfoStore.svelte.ts`）に置き換え |
| B         | `src/lib/session.svelte.ts`                                  | コメントの参照先のみ（機能変更なし）                                                                                                                                                                                                                                          |
| B         | `e2e/`（`tests/smoke.spec.ts`・`visual/*`）                  | 設定の URL が `/settings/<category>` になったため、シナリオと visual のエントリを更新                                                                                                                                                                                         |
| B（任意） | `scripts/scaffold.mjs`・`verify-architecture.mjs`            | scaffold を再実行する派生のみ。glass remover のアンカーが `AppearanceSection.svelte` へ                                                                                                                                                                                       |
| C         | DB・設定キー・配布資産                                       | 変更なし（マイグレーション不要）                                                                                                                                                                                                                                              |

派生側の調整箇所:

- **独自に設定画面へ項目を足している場合**: 旧 `+page.svelte` に足した節を、該当カテゴリの `*Section.svelte`
  （または新しいカテゴリの `+page.svelte` と `categories.ts` への登録）へ移す。v1.6.0 の主眼は「ルートを足す形で設定を
  拡張できる」こと。
- **設定へのリンク・ブックマーク**: `/settings` は先頭の可視カテゴリへ 307 リダイレクトされる。ディープリンクは
  `/settings/{appearance,account,connectivity,data,security}` を使う。

確認項目（この版に関係するものだけ）:

1. `pnpm check`・`pnpm build`・`pnpm dev`（`/settings` が先頭カテゴリに遷移して描画される）。
2. 5 カテゴリそれぞれで、設定の保存・読み込みが従来どおりできる。非可視カテゴリへ直接遷移しても先頭へ戻る。
3. 画面幅 1024px 以上（左レール）と未満（横タブ）の表示。
4. e2e の smoke・visual / a11y の settings 系（派生側にコピーしているなら）。
5. 同期記録に「設定画面のページ分割 取込済（PR 番号）」を書く。

### 例 2: v1.7.x → v2.0.0（SessionController。A と B がセット・破壊的変更）

v2.0.0 は admin-core の旧セッション API を削除し、`AuthProvider` の `resolve`・`credentialRevision`・
`onCredentialChanged` を必須にする**破壊的変更**。詳細な移行表と手順は CHANGELOG の
[2.0.0「SessionController 実装-3」](../CHANGELOG.md#200---2026-10-01)が正で、
ここには**取り込みの組み立て**だけを書く。設計は [session-controller-design.md](design/session-controller-design.md)、判断は
[ADR-0016](adr/0016-session-controller-single-writer.md)。

| 経路 | 項目                                                                                                                   | 取り込み                                                                                                                |
| ---- | ---------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| A    | `@banto/admin-core` を v2.0.0 へ                                                                                       | 他の `@banto/*`・`banto-*` も同じタグへ。旧 API（`resolveProtectedSession` など）の呼び出しが型エラーになる             |
| A    | 自前の `AuthProvider`                                                                                                  | 3 メソッド必須（CHANGELOG の手順 7）。一時的に `adaptLegacyAuthProvider` で包める（移行 PR に「adapter 使用中」と明記） |
| B    | `src/lib/session.svelte.ts`、`(app)/+layout.ts`・`+layout.svelte`、ログイン・ログアウト、503 画面、`providers/demo.ts` | CHANGELOG の「派生アプリの移行の手順」1〜6。admin-template の同名ファイルが手本                                         |
| B    | Tauri 側（`src-tauri` の認証コマンド、設定の `auth.*` キー）                                                           | `settings_set` が `auth.` キーを拒否する等の挙動変更。派生が独自の認証コマンドを持つなら確認                            |
| C    | DB・設定                                                                                                               | マイグレーション不要（セッションはメモリのみ）。ログイン不要モードの挙動が変わるので、使っている運用は確認              |

進め方:

1. 先に**候補版のコミット参照で検証**する（`github:tyaro/banto#<sha>&path:...`、Cargo は `rev`）。Banto 側の
   fixture（8.2・8.3）で同じ SHA が緑かを見ておくと切り分けやすい。その後に v2.0.0 のタグへ移す。
2. A を上げて型エラーを一覧にする。次に B を 1 つずつ（`session.svelte.ts` → `(app)/+layout.ts` → 保護レイアウト →
   ログアウト → 503 画面）取り込む。
3. 複数アプリ（banto-hub・chronogazer）がある場合は、**1 アプリずつ**移行する（同期記録もアプリごとに持つ）。

確認項目（認証に関係する範囲）:

1. `pnpm check`・`pnpm build`・`pnpm dev`。**demo 用の `AuthProvider` を持つアプリは、dev 起動で白画面にならないこと**
   （3 メソッドが無いと `initBanto` が `TypeError`）。
2. ログイン・ログアウト（ログアウト後に /login へ移る。確認できない場合はエラーが通知される）。
3. 別タブでのログイン・ログアウト（保護レイアウトの作り直し、ユーザー切り替えの通知）。
4. バックエンドを止めた状態の 503 画面と「再試行」。
5. ログイン不要モード（Tauri）を使うアプリは、有効・無効の切り替え。
6. 同期記録に、取り込んだ手順（1〜7）を書く。途中なら残りも書く。

### 例 3: v2.1.x → v3.0.0（grant への一本化。A と B がセット・破壊的変更）

v3.0.0 は「資格情報なしのセッション発行」を **grant** に一本化し（[ADR-0017](adr/0017-credential-less-grant.md)）、
閲覧公開専用の API・URL・フィールド（`POST /api/auth/public-viewer`、`status.viewerPublic`、`identity.publicViewer`、
`issue_public_viewer_token` など）と `SessionController.adopt()`/`end()` を**削除**する破壊的変更。閲覧公開は grant の
1 種類目（kind `publicViewer`）になり、派生アプリの試運転（banto-hub）は 2 種類目（アプリが登録する kind）になる。
削除した名前と移行先の表は CHANGELOG の v3.0.0 節が正。ここには**取り込みの組み立て**だけを書く。

| 経路 | 項目                                                                                                    | 取り込み                                                                                                                                                                                                                                                                                                                                                    |
| ---- | ------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A    | `banto-server`・`banto-admin-services`・`@banto/admin-core` を v3.0.0 へ                                | 他の `@banto/*`・`banto-*` も同じタグへ。`AuthenticatedSession { public_viewer }`・`issue_public_viewer_token`・`extra_auth_router` の旧シグネチャ・`delete_user(id, i64)`・`publicViewerFallback`・`enterPublicViewer`・`identity.publicViewer`・`adopt()`/`end()` の呼び出しが型エラーになる                                                              |
| B    | コピーした `core/src/rest.rs`（`extra_auth_router` 相当）                                               | `GrantRegistry` を組み立てて `GrantSpec::public_viewer(settings)` を登録し、新シグネチャに渡す。自分で status を持つなら `GrantRegistry::availability(peer)` を `grants` として載せ、`grant_router(auth, registry)` を merge する。手本: `apps/admin-template/core/src/rest/mod.rs`                                                                         |
| B    | `users_delete`（REST・Tauri）                                                                           | 検証済み grant セッション（`AuthenticatedSession.grant.is_some()`）なら acting id を `None`、それ以外は従来どおり行 id。手本: `banto_server::routes::users`・`src-tauri/src/lib.rs` の `users_delete_body`                                                                                                                                                  |
| B    | 条件を閉じる処理（閲覧公開 OFF の保存関数、試運転のロックダウン）                                       | 「条件の保存 → **同じ関数内で直後に** `revoke_grant_tokens(&kind)`」の順。戻り値を監査の `detail` に `revokedGrants: n` として足せる。手本: `save_server_config_locked`                                                                                                                                                                                     |
| B    | `src/routes/(app)/+layout.ts`・`src/routes/login/+page.svelte`・`src/lib/session.svelte.ts`・ログアウト | `publicViewerFallback(controller, provider, ticket)` → `grantFallback(controller, provider, ticket, { kind: 'publicViewer' })`、`status?.viewerPublic` → `status?.grants?.publicViewer === true`、`identity.publicViewer` → `snapshot.kind === 'publicViewer'`。自前の `AuthProvider` は `enterGrant`・`status().grants` を実装する                         |
| B    | 試運転を `adopt()`/`end()` で確定していたアプリ（banto-hub）                                            | policy runner を捨て、サーバーに試運転の `GrantSpec`（kind `commissioning`、admin 固定 identity、条件 = 未ロックダウン、`require_loopback_peer: true`、小さい `max_sessions`）を登録し、`grantFallback(…, { kind: 'commissioning' })` を `none` の後に置く。ロックダウン後は次の要求が 401 → `none`。ADR-0017「v3.0.0 への移行手順」の banto-hub の項を参照 |
| B    | `e2e/`・`scripts/verify-architecture.mjs`                                                               | 閲覧公開の e2e は新 URL と `kind`/`grants` に。rule 8 の `REST_ONLY` は `POST /api/auth/grant/{kind}`                                                                                                                                                                                                                                                       |
| C    | DB・設定・配布資産                                                                                      | 変更なし（マイグレーション不要。`server.viewer_public` は閲覧公開の条件として残る）                                                                                                                                                                                                                                                                         |

進め方:

1. 先に**候補版のコミット参照で検証**する（例 2 と同じ）。A を上げて型エラーを一覧にし、CHANGELOG の表で移行先を引く。
2. B は「サーバー（`rest.rs` の registry と `grant_router`、`users_delete`、ロックダウンの順序）→ 画面（`+layout.ts`・ログイン・
   `session.svelte.ts`）→ e2e」の順。複数アプリ（banto-hub・chronogazer）は **1 アプリずつ**。
3. 試運転を grant にするアプリは、ADR-0017 が必須にしている**統合テスト**（`enabled()` が true を返した発行要求を保留 →
   ロックダウン完了 → 再開で 403、直後の `GET /api/auth/identity` が `200 null`（認証が必要なリソースへの要求は 401）、開いていたストリームが再検証で閉じる）を
   移行 PR に入れる。

確認項目（認証に関係する範囲）:

1. `pnpm check`・`pnpm build`・`pnpm dev`、`cargo check`・`cargo test`。
2. 閲覧公開 ON/OFF: ON で LAN ブラウザが `/dashboard` に合成 viewer で入り、`GET /api/auth/identity` が `kind: "publicViewer"` を返す。
   OFF にした直後に、開いていた閲覧公開の画面が /login へ戻る（トークンが失効する）。
3. `GET /api/auth/status` の `grants` が、その端末に発行できる kind だけ `true`。
4. 試運転を grant にしたアプリ: ロックダウン → 直後の要求が 401 → 画面が /login（または通常ログイン）へ。再試運転で再発行できる。
   LAN の端末から `/api/auth/grant/commissioning` が 403 になる（`require_loopback_peer`）。
5. リバースプロキシ配下で運用するアプリは、外部公開の前にロックダウンし、`/api/auth/grant/{kind}` をプロキシの外へ出さない
   （ADR-0017 §6。技術的には防げないので運用手順に書く）。
6. 同期記録に「v3.0.0 grant 取込済（PR 番号）」を書く。

### 例 4: v3.0.x → v4.0.0（SvelteKit 3 / TypeScript 6。B が中心・破壊的変更）

v4.0.0 はテンプレートを SvelteKit 3（`@sveltejs/kit` 3.0・`@sveltejs/adapter-static` 4.0）と TypeScript 6（`^6.0.0`。
7 は kit 3 の対象外）に上げる**破壊的変更**（#325）。変わるのはほぼ B（コピーしたテンプレート）で、A の `@banto/*`・
`banto-*` は API の変更が無い。項目の一覧は CHANGELOG の v4.0.0 節が正。ここには**取り込みの組み立て**だけを書く。

| 経路 | 項目                                                | 取り込み                                                                                                                                                                                                                                                                       |
| ---- | --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A    | `@banto/*`・`banto-*` を v4.0.0 へ                  | タグを上げるだけ（API の変更は無い）。`@banto/theme/css` に型が付いたので、TS から `import '@banto/theme/css'` するために自前で置いた `declare module '@banto/theme/css'` は外してよい（残っていても害は無い）。型の解決は `moduleResolution: "bundler"`（kit 3 の既定）が前提 |
| B    | 依存（`package.json`）                              | `@sveltejs/kit` `^3.0.0`・`@sveltejs/adapter-static` `^4.0.0`・`typescript` `^6.0.0`。Svelte・Vite・vite-plugin-svelte はこの版の `apps/admin-template/package.json` に揃える                                                                                                  |
| B    | 設定（`svelte.config.js` → `vite.config.ts`）       | `svelte.config.js` を廃止し、`kit` の設定（adapter・`paths.base`・preprocess）を `vite.config.ts` の `sveltekit({...})` に移す。手本: この版の `apps/admin-template/vite.config.ts`                                                                                            |
| B    | `tsconfig.json`・`package.json` の `imports`        | `tsconfig.json` は `"extends": "$app/tsconfig"`。`package.json` に `"imports": { "#lib": "./src/lib/index.js", "#lib/*": "./src/lib/*" }`。`process` や `node:*` を使う設定ファイルがあれば `types` に `node` を足すか、そのファイルの中だけで宣言する                         |
| B    | `$lib` → `#lib`（全ファイル）                       | `#lib` は Node の subpath import なので**拡張子が必須**（`#lib/banto/setup.js`、`#lib/paraglide/messages.js`。`.svelte` はそのまま）                                                                                                                                           |
| B    | `base` → `resolve()`、`navigation.ts` の `AppPath`  | ナビ・設定カテゴリの表の `path` は `AppPath`（`` `/${Path}` ``）、URL にするときは `resolveAppPath()`（`src/lib/navigation.ts`）。手本: この版の `navigation.ts`・`settings/categories.ts`                                                                                     |
| B    | ガード（`(app)/+layout.ts` の閲覧公開の許可リスト） | `url.pathname` と、各項目を `resolveAppPath()` で解決したパスとを比べる形を写す（下の「必ず見直すもの」）                                                                                                                                                                      |
| B    | 非推奨の API                                        | `invalidateAll()` → `refreshAll()`（`page.state` を消さない点だけが違う）、`error(status, { message, … })` → `error(status, message, { … })`                                                                                                                                   |
| B    | `scripts/`（scaffold を再実行する派生のみ）         | この版の `scripts/scaffold.mjs` と `scripts/lib/`（パターンが `#lib` の書き方になった）                                                                                                                                                                                        |
| C    | DB・設定・配布資産                                  | 変更なし（マイグレーション不要）                                                                                                                                                                                                                                               |

進め方:

1. 先に**候補版のコミット参照で検証**する（例 2 と同じ）。A を上げるだけなら型エラーは出ない。
2. B は公式の自動移行を流してから、この版のテンプレートと突き合わせる:

   ```sh
   # 派生リポジトリのテンプレート部分（vite.config.ts のあるディレクトリ）で
   npx sv migrate sveltekit-3 --tasks all --confirm
   ```

   自動移行は `svelte.config.js` の統合・`$lib` → `#lib`・`base` → `resolve()` の大半を書き換え、手で直す箇所を
   TODO として出す。そのうえで、この版の `vite.config.ts`・`tsconfig.json`・`package.json` の `imports`・
   `navigation.ts` の `AppPath` / `resolveAppPath`・`(app)/+layout.ts` のガードを写す。

3. **自動移行の出力で必ず見直すもの**（Banto の移行で実際に踏んだ）:
   - **`resolve('')`**: `url.pathname.startsWith(base) ? … slice(base.length)` のような「base を外す」処理は
     `resolve('')` に書き換えられる。kit 3 の `resolve('')` は `base + '/'` を返すので、先頭の `/` まで削られる。
     Banto ではこれで閲覧公開のガードがどの画面にも一致せず、最初の項目へ戻されてループした（500）。
     `url.pathname` と `resolveAppPath()` の結果を比べる形に直す。
   - **``resolve(`${path}`.slice(1))``**: 表の `path` を URL にする箇所に入る。`resolveAppPath()` に置き換え、
     `path` を `AppPath` で型付けする（存在しないルートが型エラーになる）。
   - **`resolve('login/')` など末尾の `/`**: 比較は `resolve('login')` と `` `${login}/` `` にする。
   - 残りの `resolve(...)` は、元の `${base}/...` と同じ URL になるかを 1 件ずつ確かめる（`BASE_PATH` を付けた
     ビルドで開くと確かめやすい）。
   - `#lib` の import に拡張子が付いているか（paraglide の生成物への import も `.js` が要る）。
4. #326 の `navigationSettled.svelte.ts`（ナビゲーションの途中では再 load を始めない）と #321 の起動待ちのやり直しは
   kit 3 でも残す。`refreshAll()` に変えても同じ条件で待つ。
5. 複数アプリ（banto-hub・chronogazer）は **1 アプリずつ**。

確認項目:

1. `pnpm check`（TS 6）・`pnpm build`・`pnpm dev`、`cargo check`・`cargo test`。
2. `BASE_PATH` を使うアプリは、その値でビルドしてリンクがすべて base 付きになること。
3. 閲覧公開を使うアプリは、閲覧公開で許可した画面が開き、許可していない画面が先頭の項目へ戻ること（ループしない）。
4. 起動前に保護画面を直接開く（スプラッシュ → 起動後に同じ URL が開く）、別タブでのログイン中の移動（移動が完了し、
   未保存の確認が出る）。
5. 同期記録に「v4.0.0 SvelteKit 3 取込済（PR 番号）」を書く。

### 例 5: v6.7.x → v6.8.0（共有部品の追加。A が中心・破壊的変更なし）

Issue #432〜#438（temp-scada からの共有部品の還元。計画は
[design/shared-primitives-upstream-plan.md](design/shared-primitives-upstream-plan.md)）で、`@banto/*` に部品が増える。
**v6.8.0** で出した。項目の全量は CHANGELOG の 6.8.0 の節（ドック・シェルと設定の UI の変更・起動時のポートの自動選択も同じ版に入っている）。
ここには取り込みの組み立てだけを書く。

**破壊的変更は無い**（公開 API の削除・改名なし。既存のオプションは従来どおり）。ただし**挙動が変わる箇所が 3 つ**ある。
`@banto/dock-svelte` を使う派生アプリは、A を上げたあとに確かめる:

- **復元 layout の検証**（#434）: `DockState` の `hydrate` と constructor の初期値が、不正な layout（重複 ID・`x=1e999`・
  `width=-1`・`height=0` など）を拒否する。従来は通っていた壊れた保存データが読めなくなる（正常な v1 / v2 は従来どおり）。
  `hydrate` の戻り値が `void` → `boolean`（採用されたか）。戻り値を使わない呼び出しはそのまま動く。
- **操作の確定**（#433）: ドラッグは、操作を始めた pointer の `pointerup` でだけ確定する。resize・divider も Esc・
  `pointercancel`・window の `blur` などで取り消される（取消は対象の window / split だけを戻す）。これらのイベントに
  依存した独自の操作やテストは見直す。
- **IME 変換中の構造変更**（#432）: props を渡さなくても、`DockHost` は IME 変換中（pane の中の入力で
  `compositionstart` 〜 `compositionend`）にドラッグを始めず、dock / undock / タブの切り替えなどの構造変更を
  `compositionend` まで保留する（見た目は変わらない）。変換中の操作に依存した独自の処理や E2E は見直す。

| 経路 | 項目                                                    | 取り込み                                                                                                                                                                                      |
| ---- | ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A    | `@banto/*`・`banto-*` を v6.8.0 へ                      | タグを上げるだけで、既存の挙動は保たれる（上の 3 点を除く）。新しい部品は**使うときだけ**取り込む                                                                                             |
| A    | `@banto/admin-core`（#436・#437）                       | `createRequestOwner`（古い非同期結果の不採用と一時資源の解放）、`createSavedSetting`（現在値と保存に成功した snapshot を分ける UI 設定）。どちらも追加のみ                                    |
| A    | `@banto/forms`（#432）                                  | `createFormDraft` / `DraftCoordinator`（pane より長生きする未適用入力）、`DraftNumberField`。既存の `NumberField` は変えていない                                                              |
| A    | `@banto/dock-svelte`（#432〜#434）                      | `DockHost` の `beforePanelChange`（pane の lifecycle）・`clamp` / `narrowHost`（縮小時の到達性）・`capabilities`（close / move / undock の制限）。キーボード操作と divider の ARIA は自動で入る |
| A    | `@banto/ui`（#433・#435）                               | `CommandSpec`・`createShortcutDispatcher` / `shouldHandleShortcut` / `formatShortcut`（ショートカットの保護）。追加のみ                                                                        |
| A    | `@banto/image-assets`（#438。新しいオプションのパッケージ） | 使うアプリだけ依存に足す。**`.svelte.ts` を含むので `optimizeDeps.exclude` に足す**（下）。使い方は [recipes/image-assets.md](recipes/image-assets.md)                                         |
| B    | コピーしたテンプレート                                  | 取り込みは任意。ダッシュボードのメモ pane の draft 化（#432）、Ctrl+K / Ctrl+S の配線（#435、`#lib/shortcuts.ts`）、ドックの設定（#437）。差分を読んで写す                                     |
| C    | DB・設定・配布資産                                      | 変更なし（マイグレーション不要）                                                                                                                                                              |

進め方:

1. A のタグを上げ、`pnpm check` と dock の画面（保存済みの layout が読めること、ドラッグ・resize）を確かめる。
2. 新しい部品は、**そのパッケージの README を正**として、必要なものだけ取り込む。使わない部品は何もしなくてよい。
3. `@banto/image-assets` を使うアプリは、依存に足し（`github:tyaro/banto#v6.8.0&path:packages/image-assets`）、
   `vite.config.ts` の `optimizeDeps.exclude` に `@banto/image-assets` を加える（足さないと dev が 500 になる。3.1・
   [conventions §14](conventions.md)）。`pnpm build` と `pnpm check` はこの経路を通らないので、dev で画面を開いて確かめる。
4. 派生側に同じ処理を自作していた（draft・request owner・ショートカットの保護・画像の取込）場合も、置き換えは**任意**。
   置き換えるなら 1 つずつ、各 README の約束と突き合わせる。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm dev`（image-assets を入れたアプリは dev で画面を開く）。
2. dock を使うアプリは、保存済みの layout が復元されること（拒否されたら現行の layout のまま。空にならないこと）。
3. 同期記録に「共有部品（#432〜#438）取込済・使った部品」を書く。

### 例 6: v7.1.x → v7.2.0（メニューバー表示とナビのグループ。A と B）

ナビの「メニューバー」表示（計画は [design/nav-menubar-plan.md](design/nav-menubar-plan.md)、PR #616〜#619）で、
`@banto/ui` に部品が増え、テンプレートのシェルに 3 つ目の表示形式が入る。**v7.2.0** で出した
（API の削除・改名なし。このメニューバー以外の項目の全量は CHANGELOG の 7.2.0 の節。監査の migration 0010 などもこの版）。
**既定はサイドバーのまま。何もしなければ見た目は変わらない**。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/*` を上げる | タグを上げるだけで既存の挙動は保たれる。`@banto/ui` に `HeaderNav`・`LauncherItem.separatorBefore`、`@banto/theme` に `--banto-shell-menubar-*` が増える（追加のみ）。自前のシェルで使うときだけ取り込む |
| B | `settings.svelte.ts` | `NavLayout` に `'menubar'` を足し、`isNavLayout()` が受け付ける。値は既存の `banto.navLayout` / `shell.navLayout` に保存されるのでサーバー・DB の変更は要らない。古いアプリが `'menubar'` を読んでも既定へ戻る |
| B | `ShellMenubar.svelte`（新規）・`Header.svelte`・`(app)/+layout.svelte` | メニューバーの配線。ヘッダーとレイアウトを派生側で変えていれば差分を手で合わせる（scaffold のアンカーの対象のファイル） |
| B | `AppearanceSection.svelte`・`messages/ja.json` / `en.json` | 外観カードの 3 つ目のラジオ。辞書に `settings.navLayoutMenubar`・`shell.navMore`・`shell.openCommandPaletteWithShortcut`・`nav.group.demo` を足し、`settings.navLayoutDesc` を書き直す |
| B | `navigation.ts`・`resource/types.ts`・`commands.ts` | `NavGroupKey`・`NavItem.group`・`ResourceNav.group`・`navBarEntries()`。`group` は任意で、付けなければ従来どおり。デモ専用の項目に付けた `nav.group.demo` が派生側の `navigation.ts` の同じ行に当たれば、衝突を人が合わせる |
| B | `Sidebar.svelte`・`ShellLauncher.svelte` | グループの見出しと区切り線。グループが無ければ DOM は変わらない |
| B | `scripts/scaffold.mjs` を使う派生側 | charts の remover の文字列が `group` 付きの `/chart-gallery` の行に合わせて変わり、コマンドパレットの remover のアンカーが検索アイコンの `label` の変更に合う。派生側でこれらの行を変えていれば、`--dry-run` で確かめる |
| C | DB・設定・配布資産 | メニューバーについては変更なし（設定キーの追加なし）。この版の migration 0010 は監査の変更で、CHANGELOG の 7.2.0 の節を見る |

進め方:

1. A のタグを上げ、`pnpm check` を通す。自前のシェルを持つアプリ（banto-hub・temp-scada など）は、自分のヘッダーに
   `HeaderNav` を置き、自分のナビ定義からグループと項目を渡す（`ShellMenubar.svelte` を手本にする）。
2. コピーしたテンプレートは、B の差分を読んで写す。メニューバーを使わない派生アプリは、`ShellMenubar.svelte` と
   それを参照する分岐（`Header.svelte` の import と `<ShellMenubar>`・`handleMenubarInsufficient`、
   `(app)/+layout.svelte` の `menubar`・`menubarInsufficient`・`menubarWideDrawer` まわり）をまとめて取り込まない
   （参照だけ写すとビルドが通らない）。あわせて `NavLayout`・`isNavLayout()` にも `'menubar'` を足さず、外観カードの
   3 つ目のラジオと `settings.navLayoutMenubar` も写さない。
3. グループを使うなら、`NavGroupKey` の union に語を足し、名前を辞書（ja / en）に書いて、項目に `group` を付ける。
   使い方は [README](../README.md) の「ナビの表示形式」。
4. メニューバーを既定にするなら `NAV_LAYOUT_DEFAULT` を `'menubar'` にする。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm dev`。
2. 設定の「外観」で 3 つの表示を切り替え、メニューバーでリンクの移動・グループの開閉・幅を狭めたときの「その他」を確かめる。
3. 900px 以下で、メニューバーの代わりにドロワーのボタンが出ること。
4. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。
5. 同期記録に「ナビのメニューバー表示取込済（PR 番号）」を書く。

### 例 7: v7.6.x → v7.7.0（ユーザーへ個別に付ける権限と dock の自動で隠す。A と B と C）

ロールとは別に、ユーザーへ個別に付ける権限（Issue #697、PR #701・#702・#703。判断は
[ADR-0031](adr/0031-user-permissions-separate-axis.md)、足し方は
[recipes/add-permission.md](recipes/add-permission.md)）が入る。この版（v7.7.0）に、`@banto/dock-svelte` の
パネルを自動で隠す機能（#694 PR-3a・PR-3b）も入る。API の削除・改名はなく、**minor**。
**テンプレートは権限を 1 つも登録しないので、何もしなければ見た目も判定も変わらない**。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `banto-admin-services`・`banto-server` を上げる | 新しい型（`PermissionKey`・`PermissionCatalog`・`SessionPermissions` など）と関数の追加だけ。`Identity`・`UserIdentity` などの既存の公開の型にフィールドは足していない（構造体リテラルで組み立てているコードもそのままコンパイルできる） |
| A | `@banto/dock-svelte` を上げる | `DockPanelChange` に種類 `auto-hide` が増えた。`switch (change.kind)` を網羅検査しているアプリは分岐を足す。`Required<DockMessages>` を自前で全部埋めているアプリは、増えたキーを足す（CHANGELOG の該当節） |
| B | `admin_template_core::permission_catalog()`・`routes/(app)/users/`・`settings/SecuritySection.svelte`・`lib/banto/authAdmin.ts`・`usersAdmin.ts`・`messages/{ja,en}.json` | カタログ（空）の組み立て、ユーザー編集の権限の欄（カタログが空なら出ない）、ログイン不要モードの権限の欄、型 `UserPermission`・`PermissionEntry`（`authAdmin.ts`）、`listPermissionCatalog`（`usersAdmin.ts`）。権限を使わない派生アプリが取り込むかは任意（取り込んでも欄は出ない） |
| B | `src-tauri/src/lib.rs` | `permissions_catalog` コマンド、`users_update` の `permissions?`、`auth_config_apply` の `permissions?`、`require_permission`・`session_permissions` |
| C | DB | **migration 0013（`user_permissions` 表、SQLite・PostgreSQL の両方）が増える**。起動時に自動適用され、戻せるのは新版を最初に起動するまで（4 節）。0013 より前のバックアップを戻しても、起動時に表ができる |
| C | 応答の形（JSON） | `auth_config_get` / `auth_config_apply` の応答に `disabledPermissions` が増える（登録済みのキーだけ。Rust の `AuthSettings`（`AuthConfigSave` を含む）は変えず、応答用の別の型）。`GET /api/users`・`PUT /api/users/{id}`・`GET /api/auth/identity`、Tauri の `users_list`・`users_update`・`auth_identity`・`auth_resolve` の応答に `permissions` が増える。いずれもフィールドの追加で、古いクライアントは読み飛ばす |
| C | 設定キー | `auth.disabled_permissions`（ログイン不要モードの権限。既定は無し） |
| C | 見た目 | dock の区画の見出しにピンが増える。dashboard と command-palette の visual の基準画像を Linux で再生成する |

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す。
2. コピーしたテンプレートは B の差分を読んで写す。ユーザー管理を外している（display）派生アプリは、
   `routes/(app)/users/` ごと外れているので権限の欄は要らない。型 `UserPermission`・`PermissionEntry` は
   `authAdmin.ts` に 1 か所なので、プリセットを外しても残る。
3. 権限を使うアプリは [add-permission.md](recipes/add-permission.md) の手順で、カタログに登録し、
   message key を辞書に足し、判定（`PermissionGuard`・`require_permission`）を両経路に置く。
4. 本番 DB より前に、検証用のコピーで起動して 0013 が当たることを確かめる（4 節）。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`（rule 8 に権限のガードの対が加わる）。
2. 権限を登録したアプリは、ユーザー編集で付け外しでき、持たないユーザー（Admin を含む）の操作が 403 になり、
   監査に `permissions` の追加・削除と `denied` が残ること。
3. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。
4. 同期記録に「ユーザー権限（#697）取込済（PR 番号）」を書く。

### 例 8: v7.7.x → v7.8.0（UiSettings の書き込みの直列化。A と B）

`@banto/admin-core` の `createHttpUiSettings` / `createTauriUiSettings` の `set` がキーごとに直列化される
（#707）。API の削除・改名はなく、**minor**。

- A（依存）: タグを `v7.8.0` に上げる（npm と Rust を同じタグに）。Tauri の派生アプリは
  `createTauriUiSettings({ invoke, getSessionRevision: () => authProvider.credentialRevision() })` を渡す
  （渡さないと、利用者の切替をまたいで控えた値が送られうる）。
- B（テンプレート）: `apps/admin-template/src/lib/banto/setup.ts` の `createTauriUiSettings` の呼び出しだけが変わる。
  取り込むなら同じ変更を写す。
- 挙動: 送信中の `set` があれば最後の値だけを後で送り、間の値の `set` は送らずに resolve する。HTTP はトークンが
  替わった・無い書き込みを `unauthorized` で reject する。`get` はそのキーの書き込みが済むまで待つ。
- 確認: `pnpm check`。Tauri の派生アプリは、依存の更新と `getSessionRevision` の配線を同じ更新で入れる
  （省略しても型検査は通るため）。利用者 A で設定を変えた直後に B へ切り替え、A の値が B に保存・表示されないことを確かめる。

### 例 9: v7.8.x → v7.9.0（dock の拡張。A と B）

`@banto/dock-svelte` に `ThreePaneDock`・据え置き pane（`persistent`）・キーボード移動・隠した pane の元の位置の復元
（#663 段階 ④、#721・#727・#733〜#736・#741）、`@banto/admin-core` / `@banto/ui` にコマンドパレットの非同期の提供元
（#711）が入る。API の削除・改名はない。既存の型を広げた変更で型エラーになりうるが、実行時の値が変わるのは新しい機能を使ったときだけなので、規約の運用上の例外（オーナー判断）で **minor**。次の型・保存形式の注意がある。

- A（依存）: タグを `v7.9.0` に上げる（npm と Rust を同じタグに）。
  - `DockMessages` にキーが増え、`DockCapabilities` に `collapse` が増えた。`Required<DockMessages>` /
    `Required<DockCapabilities>` を使っている箇所は型エラーになるので、足されたキーを埋める。
  - `DockPanelChange` の `remount` が `true` から `boolean` に広がった。`remount` を `true` 型として扱っているコードを直す。
  - `DockLayout['version']` が `2 | 3` になった。`version` で分岐しているコードは 3 の分岐を足す。5 段以上の slot を含む
    レイアウトは `version: 3` で保存され、v7.8.0 以前では読めず既定に戻る（浅いレイアウトは今までどおり 2）。
    利用者に古い版へ戻す可能性があるなら、先に配布の順を決める。
  - レイアウトをオブジェクトのまま保存しているアプリは、`dock.layout` ではなく `dock.savedLayout()` を保存する。
    保存した値を `DockHost.replaceLayout` で入れるときは `saved: true` を渡す（`serialize()` の文字列を保存して `hydrate()` で戻すアプリは変更不要。その文字列を JSON として読んで `replaceLayout` に渡すアプリは `saved: true` が要る）。
- B（テンプレート）: ダッシュボードの保存を `apps/admin-template/src/lib/banto/dockLayoutStore.svelte.ts` に出した。
  localStorage のキーが利用者ごと（`banto.dock.dashboard:<owner>`）になり、古い固定キー `banto.dock.dashboard` は読まずに
  消される（設定 `dock.dashboard` の保存値はそのまま）。dock の文言は `lib/banto/dockMessages.ts`（`dock.*` キー）に
  配線された。取り込むなら、これらと `/dashboard`・`/tree/workspace-dock` の変更を写す。
- 確認: `pnpm check`・`cargo test`。保存したレイアウトを使うアプリは、更新前の保存値が読めること（既定に戻らないこと）、
  利用者を切り替えたときダッシュボードの配置が混ざらないことを確かめる。

### 例 10: v7.9.x → v7.10.0（グリッドの行選択・列の固定、フォームの配置と欄の型。A と B）

`@banto/grid-svelte` にセルの描き方（`renderer` / `tone`）・行選択と一括操作バー・左端の列の固定、`@banto/admin-core` に `DataProvider.deleteMany`（#713）、`@banto/forms` にセクション・列・`visibleWhen`・`help`・`radio` / `multiselect` / `reference` の欄・`prefix` / `suffix`（#714）が入る。`@banto/dock-svelte` は据え置き pane の組み替えで入力欄に `blur` が出る不具合の修正（#763）と、新しい公開 API `isDockRearranging`。API の削除・改名はない。公開の union に種類を足し、メッセージのキーを足したので型エラーになりうるが、実行時の値が変わるのは新しい機能を使ったときだけなので、規約の運用上の例外（オーナー判断）で **minor**。

- A（依存）: タグを `v7.10.0` に上げる（npm と Rust を同じタグに）。
  - `FieldType`（`@banto/forms`）と `SchemaFieldType`（`@banto/grid-svelte`）に `'radio'` / `'multiselect'` / `'reference'` が増えた。
    網羅 switch（`never` で締める）や `Record<FieldType, …>` の形で全種類を持っている箇所は型エラーになるので、3 つの分岐を足す。
    使わないなら、足した分岐は実行時には通らない（スキーマに書いた欄だけが対象）。
  - `ValidationMessages` に `visibilityUnsettled`、`GridMessages` に行選択・列の固定・真偽表示のキー（`pinColumn` ほか 12 個）が増えた。
    どちらも省略可能で既定の文言があるので、`Partial` のまま渡している箇所は変更不要。`Required<ValidationMessages>` / `Required<GridMessages>`
    を使っている箇所は、足されたキーを埋める。
  - `DataProvider` に省略可能な `deleteMany`。自前の provider は何もしなくてよい（実装しなければ一括削除は出ない）。Tauri の provider で使うなら、
    Rust 側に `${resource}_bulk_delete` のコマンドが要る。
  - `visibleWhen` を使う欄がある `BantoForm` は、`onSubmit` に隠れた欄のキーを除いた値（`FormStore.submitValues`）を渡す。使わないなら今までと同じ。
  - `@banto/dock-svelte` の据え置き（`persistent`）の pane を使うアプリは、`Element.moveBefore()` のある環境（Chromium 133 以降など）なら
    更新だけで #763 が直る（組み替えでフォーカス中の欄に blur が出ない）。`moveBefore` の無い環境（古い WebView2 など）では、今までどおり
    blur が出てからフォーカスが戻る。blur で値を確定する欄があるアプリは、blur のハンドラで `isDockRearranging(event.target)` が true なら
    確定しないようにする（どちらの環境でも害は無いので入れておくのが安全）。
- B（テンプレート）: items の一覧に一括削除（`bulkDelete: true`・`lib/resource/bulkDelete.ts`）、列メニューの「左端に固定」と保存ビューの `pinned`
  （`listViews.ts`）、参照選択の `referenceFrom`（`lib/banto/reference.ts`）、`i18n.ts` のキーが入った。取り込むなら、これらと
  `ResourceListPage` / `ResourceClientGrid` / `ResourceServerGrid` / `ResourceDetail` / `ui-demo`、`messages/ja.json`・`en.json` の変更を写す。
  一括削除を取り込むなら、バックエンドも写す: `core/src/items.rs`・`core/src/attachment_wiring.rs`・`core/src/rest/items.rs`・`core/src/rest/mod.rs`・
  `src-tauri/src/lib.rs`（`items_bulk_delete`）。`bulkDelete: true` だけを入れると、HTTP の provider は常に `deleteMany` を持つので操作は出るが、
  サーバーに `POST /api/items/bulk-delete` が無く 404/405 で失敗する。保存ビューに `pinned` が無い
  これまでの値はそのまま読める。
- 確認: `pnpm check`・`cargo test`。`FieldType` を switch している画面は型検査で漏れが分かる。行選択・固定を付けたグリッドは、横スクロールで
  固定した列が残ること、一括削除のあと選択が空になることを確かめる。

### 例 11: v7.10.x → v7.11.0（`pnpm banto add resource`・グリッドの右クリックの口・dock の戻し位置の修正。A と B）

`pnpm banto add resource <name>`（#715）、`@banto/grid-svelte` の `onRowContextMenu`（#784）、`@banto/dock-svelte` の隠れたパネルを戻す位置・比率の修正（#743・#777・#781）と据え置き pane のスクロール位置の復元（#768）、ルートの `pnpm check` への `e2e/` の型検査（#774）が入る。API の削除・改名はなく、公開の union への種類の追加もない。**minor**。

- A（依存）: タグを `v7.11.0` に上げる（npm と Rust を同じタグに）。
  - `@banto/grid-svelte`: `onRowContextMenu` は省略可能な prop の追加で、渡さなければ今までと同じ。ただし、Tab で入った（アクティブなセルがまだ無い）グリッドで、矢印キー・Home・End・PageUp・PageDown の最初の 1 回が最初のデータ行の先頭列をアクティブにするようになった（`onRowContextMenu` を渡さないグリッドにも効く。以前は、一度セルをクリックするまでキーで何も起きなかった）。アクティブなセルが無い状態でキーを押しても何も起きないことを前提にした自前のテスト・処理があれば確かめる。
  - `@banto/dock-svelte`: 外周へ移したパネルを戻す位置・隠れたパネルの比率・据え置き pane のスクロール位置が直る（API・保存形式の変更なし）。以前の配置・比率を期待値にしたテストがあれば更新する（`row[a, b, c]` で `a` を隠し `b` を下の外周へ移して `a` を戻すと、`column[row[a, c], b]`。以前は `row[a, column[c, b]]`）。
- B（派生アプリのルートとテンプレート）:
  - ルートの `package.json` を取り込むなら、`check` に `check:e2e`（`tsc -p e2e/tsconfig.json --noEmit`）、devDependencies に `@types/node`・`typescript`・`axe-core` を足し、`e2e/tsconfig.json` を写す（#774）。取り込まなければ今までどおり。
  - `pnpm banto add resource` を使うなら、`scripts/banto.mjs` ほか生成器のファイルと、アンカー `[banto:add-resource:*]` を持つファイルを写す。テンプレートの `core/src/lib.rs`・`core/src/resources.rs`（`AppResources`）・`core/src/rest/mod.rs`（`resources_router`）・`src-tauri/src/lib.rs`・`src/lib/banto/resources/index.ts` と、ルートの `scripts/verify-architecture.mjs`（`dual-path`・`tauri-read`・`rest-read`）。あわせて配線の `core/src/bin/banto-serve.rs` と型の `src/lib/appPath.ts` も写す。アンカーが 1 つでも欠けていると生成器は何も書かずに止まる（v7.10.0 の `verify-architecture.mjs` のままだと、上の 3 つの欠落で止まる）。派生側でこれらのファイルを書き換えているなら、上書きせず、アンカーの行を対応する箇所へ移す。使い方は [docs/recipes/add-resource.md](recipes/add-resource.md)。
- 確認: `pnpm check`・`cargo test`。dock を使うアプリは、隠したパネルを戻したときの位置と比率、据え置き pane のスクロールが組み替え後も残ることを確かめる。

### 例 12: v8.0.x → v9.0.0（grid のタッチ・ペンのタップで編集・touch-keys・設定の下書き。A と B と C・挙動の変更）

`@banto/grid-svelte` の `editOnTap`（#964）、新しいオプションのパッケージ `@banto/touch-keys-svelte`（#937、
[ADR-0036](adr/0036-touch-keys-package.md)）、設定の下書き → 反映 → 元に戻す（#938）、アプリ独自の SSE（#935・#936）、
ダッシュボードのクロスフィルタとドリルダウン（#882）が入る。API の削除・改名はなく、公開の union への種類の追加もない。
それでも **major**: `editOnTap` の既定が `true` なので、既存の `BantoGrid` を書き換えずにタグだけ上げても、
タッチ・ペンのタップの意味が「選択」から「編集の開始」に変わる（[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)の
「既存の機能のままで実行時の値・意味が変わるものは `major`」）。DB の作り直しは要らない（v8.0.0 の DB をそのまま使える）。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/grid-svelte` を上げる | **タッチ・ペンでは、編集できるセルの 1 回のタップで編集が始まる**（今まではタップは選択だけ、編集はダブルタップ）。タップで編集させたくない grid は `<BantoGrid editOnTap={false}>`。**`editOnTap={false}` でも、タッチ・ペンの選択とフォーカスは `pointerdown` ではなく `click` まで遅れる**（指を置いてスクロールしても選択が動かない。タッチ・ペンのドラッグで範囲選択は伸びない。v8.0.0 の動きに戻す口は無い）。マウスとキーボードの操作は変わらない。注入したエディタの包みに `data-grid-editor` が付く |
| A | `@banto/forms` を上げる | `DraftNumberField` が `change` でも確定する。入力欄へ自前で `change` を出している処理があれば確かめる |
| A | `@banto/charts`・`@banto/dock-svelte`・`@banto/admin-core`・`@banto/theme`・`banto-server`・`banto-admin-services` を上げる | 追加だけ（`onMarkActivate`・`markSelected`、`defaultPlaces`、`createSseStream`・`ConfigDraftsProvider`、`banto_server::sse`・`config_drafts_router`・`BoundServer::from_listener`、`config_drafts`）。`BoundServer` は `BoundServer<L = TcpListener>` になったが、型引数を書いていないコードはそのままコンパイルできる。dock-svelte は、続けて隠した pane を出し直したときの幅が直る（以前の幅を期待値にしたテストは更新する） |
| A | `@banto/touch-keys-svelte`（新設。オプション） | 使うアプリだけ、依存に `"@banto/touch-keys-svelte": "github:tyaro/banto#v9.0.0&path:packages/touch-keys-svelte"` を足し、[recipes/touch-keys.md](recipes/touch-keys.md) の手順でルートに `TouchKeysHost` を置く。使わないアプリは何もしない |
| B | ダッシュボード（`src/lib/banto/dashboard*.ts`・`src/lib/components/dashboard/`・`DashboardKpiStrip.svelte`・`routes/(app)/dashboard/+page.svelte`） | クロスフィルタ（印で絞る・選択の帯）とドリルダウン（一覧へ移る）。取り込みは任意。取り込むと、チャートの印を選ぶと**絞る**動きになる（一覧へは帯の「一覧で開く」から）。印から直接一覧へ移したいウィジェットは `selects` を登録せず `onDrill` を `onMarkActivate` に渡す（[recipes/dashboard-widgets.md](recipes/dashboard-widgets.md)） |
| B | 一覧のビューの引数（`src/lib/resource/listViews.ts`・`ResourceListPage.svelte`・`types.ts`・`src/lib/banto/resources/items.ts`） | `?view=<id>&arg.<名前>=<値>`。ダッシュボードのドリルダウンが使うので、ダッシュボードを取り込むなら先に写す |
| B | 見本（`routes/(app)/ui-demo/+page.svelte`・`routes/(app)/chart-gallery/marks/`・`src/lib/banto/touchKeysMessages.ts`）・`messages/{ja,en}.json` | 取り込みは任意。`/ui-demo` を写すなら `package.json` に `@banto/touch-keys-svelte` を足す |
| B | 設定の下書きの配線（`core/src/lib.rs`・`core/src/rest/mod.rs`・`core/src/bin/banto-serve.rs`・`src-tauri/src/lib.rs`） | 使うアプリだけ、migration 0016 と一緒に写して、[recipes/config-draft-publish.md](recipes/config-draft-publish.md) の手順で対象を登録する。テンプレートは対象を登録しないので、写しただけでは画面も挙動も変わらない |
| B | `scripts/scaffold.mjs`・`scripts/verify-architecture.mjs`・`scripts/lib/config-drafts-gates.mjs`・`scripts/lib/permission-guards.mjs` | scaffold に `touchKeys`・`configDrafts` が増える（`minimal`・`display` は設定の下書きの配線と migration 0016 を外す）。rule 8 に、設定の下書きの口とコマンドの対と、`sse_response` を呼ぶのに権限を確かめないハンドラーの検出が加わる。`verify-architecture.mjs` を写すなら `scripts/lib/` の 2 ファイルも一緒に写す |
| C | DB | **migration 0016（`config_published`・`config_history`・`config_drafts`・`config_locks` の 4 表、SQLite・PostgreSQL の両方）が増える**。表を足すだけで、既存の表・列・行は変えない。取り込んだアプリでは起動時に自動適用され、戻せるのは新版を最初に起動するまで（4 節）。v8.0.0 で取ったバックアップは v9.0.0 でも復元でき、次の起動で 0016 が当たる。設定の下書きを使わないアプリは、0016 を取り込まなくてよい。自分の migration に 0016 番をもう使っているアプリは、空いている次の番号で両方言に入れる |
| C | 設定キー・配布物 | 変更なし（`tauri.conf.json` は版数のみ） |

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す（型エラーになる変更は無い）。
2. 編集できる列を持つ `BantoGrid` をタッチ・ペンで使う画面を洗い、タップで編集させたくない grid に `editOnTap={false}` を渡す。
   タッチの `pointerdown` の時点で選択が動くことを前提にした E2E・自前の処理は、`click` を待つ形に直す
   （`editOnTap={false}` でも要る）。
3. コピーしたテンプレートは、B の差分を機能ごとに読んで写す（どれも任意）。「取り込まなくても動く」のは、
   `@banto/*`・`banto-*` を Git 依存で引いているアプリの話。モノレポごとコピーして `packages/`・`crates/` も写すアプリは、
   `/ui-demo` を写すなら `packages/touch-keys-svelte` も一緒に写す。
4. migration 0016 を取り込むアプリは、本番 DB より前に、バックアップを取り、検証用のコピーで起動して 0016 が当たることを確かめる（4 節）。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. `BantoGrid` を使う画面をタッチ端末（またはブラウザーのタッチのエミュレーション）で: 編集できるセルのタップで編集が始まること
   （`editOnTap={false}` の grid では選択だけ）、指を置いてスクロールしても選択が動かないこと、マウスとキーボードの操作が
   今までどおりであること。
3. touch-keys を使うアプリは、数値の欄・文字の欄のタップで盤が開き、確定で値が入ること。
4. ダッシュボードを取り込んだアプリは、印を選ぶと絞られ、もう一度で外れ、「一覧で開く」で一覧へ移ること。
   visual の基準画像（`ui-demo`・`dashboard-selection`）を Linux で作り直す。
5. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。
6. 同期記録に「v9.0.0 取込済（`editOnTap` の方針・migration 0016 の有無）」を書く。

### 例 13: v9.0.x → v9.1.0（パスワード欄の表示・非表示・`WriteLedger`・`stop_within`。A と B・挙動の変更）

`@banto/forms` のパスワード欄に表示・非表示のボタン `PasswordInput`（#944）、`banto-server` の書き込みの台帳 `WriteLedger`
（#981）と `RunningServer::stop_within`・`stop_all_within`（#980）、Windows で起動を止めるときのダイアログ（#975）、
タッチキーの盤が Glass で透ける件の修正（#977）が入る。API の削除・改名はなく、公開の union への種類の追加もない。
**minor**: 追加が中心で、DB の作り直しは要らない（migration の追加なし）。ただし #944 は既存の `PasswordField` の DOM を変えるので、
[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)の「2.x 以降の運用上の変更」（運用上の挙動変更は、
消費側への注意を明記した上で `minor`、オーナー判断）に当てた。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/forms` を上げる | **すべてのパスワード欄に表示・非表示のボタンが付き、入力欄が `.banto-affix` の包みに入る。** 試験が `getByLabel('パスワード')` と部分一致で探していると、ボタンにも当たって複数一致で落ちる → `getByLabel('パスワード', { exact: true })` か `id` で探す。入力欄の `nextElementSibling` をラベルとみなす検査、入力欄そのものの `border-bottom` を見る検査は、`.banto-affix` を見るように直す。visual の基準画像（パスワード欄のある画面）は作り直す。追加: `PasswordInput`・`PasswordInputMessages`・`defaultPasswordInputMessages`、`BantoForm` の `passwordMessages` |
| A | `@banto/touch-keys-svelte`・`@banto/theme` を上げる | `TouchKeysHost` の中だけ、盤の背景が Glass でも不透明になる（標準・ライト・ダークは変わらない）。theme は浮動ラベルが `.banto-affix` の中の入力にも効く |
| A | `banto-server` を上げる | 追加だけ（`WriteLedger`・`LedgerOutcome`・`BoundServer::with_write_ledger`・`RunningServer::stop_within`・`stop_all_within`）。自前で `ListenerWrites` と接続の待ちの 5 秒を書いている下流（banto-industrial の Hub など）は、`WriteLedger` と `stop_within` に置き換えられる（任意）。`stop`・`stop_all`・`RemainingWrites`・`with_write_budget` の動きは変わらない。停止のログの上限は 1 秒未満でも `300ms` のように出る |
| B | パスワード欄（`routes/login/+page.svelte`・`routes/(app)/settings/AccountSection.svelte`・`routes/(app)/users/+page.svelte`・`routes/(app)/ui-demo/+page.svelte`・`src/lib/resource/ResourceDetail.svelte`・`src/lib/banto/i18n.ts`）・`messages/{ja,en}.json` | 取り込みは任意。写すなら辞書の `passwordInput.show`・`passwordInput.hide` と `passwordInputMessages()` も一緒に。E2E（`e2e/first-admin.ts` ほか）は `{ exact: true }` に直す |
| B | Windows の起動失敗のダイアログ（`src-tauri/src/startup_dialog.rs`・`src-tauri/src/lib.rs`） | 取り込みは任意。リリース版の Windows で、起動を止める理由（データフォルダの作成失敗など）がダイアログで出る。macOS・Linux は従来どおり stderr のみ |
| C | DB・設定キー・配布物 | 変更なし（migration は 0016 のまま。`tauri.conf.json` は版数のみ） |

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す（型エラーになる変更は無い）。
2. パスワード欄を探している試験・検査を洗い、`{ exact: true }` か `id` に直す。visual の基準画像（Linux で生成）を作り直す。
3. コピーしたテンプレートは、B の差分を機能ごとに読んで写す（どれも任意）。
4. 自前の書き込みの台帳・停止の待ちを持つ `banto-server` の利用者は、`WriteLedger`・`stop_within` への置き換えを検討する（任意）。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. パスワード欄のある画面で、ボタンで表示・非表示が切り替わり、送信・リセット・画面を離れると非表示へ戻ること。
3. Glass で `TouchKeysHost` を使うアプリは、盤のパネルが透けないこと。
4. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。
5. 同期記録に「v9.1.0 取込済（パスワード欄の方針）」を書く。

### 例 14: v9.1.0 → v9.1.1（dock のタブの縮み・touch-keys の狭い幅の余白。A だけ・挙動の変更）

dock のタブの帯が狭いときにタブを縮めて題名を省略記号にする（#986）、幅 480px 以下の文字キーボードの余白（#937 の任意）、
`HeaderNav` の警告の解消、`banto-admin-services` の差分の計算の順序の整理（#938）が入る。API の追加・削除・改名はなく、migration もない。
**patch**: 公開の型・関数・DB に変更がなく、見た目の調整と内部の整理だけ。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/dock-svelte` を上げる | 帯が狭いとき、タブが縮んで題名が省略記号になる（最小幅は描いたボタンの数 × `--banto-dock-button-size`）。帯に余裕があるときの見た目は変わらない。幅 240px の 3 タブではみ出さないのは標準密度で、touch 密度は最小幅に早く達して横スクロールに戻る。dock のタブを写す visual の基準画像は変わりうる |
| A | `@banto/touch-keys-svelte` を上げる | 幅 480px 以下（viewport）で文字キーボードの盤の余白・隙間が狭くなる。アプリの `--banto-touch-key-gap` は優先 |
| A | `@banto/ui`・`banto-admin-services` を上げる | 動きは変わらない（開発時の警告の解消、差分の計算の順序の整理。戻り値・監査は不変） |
| B | コピーしたテンプレート | 変更なし |
| C | DB・設定キー・配布物 | 変更なし |

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す（型エラーになる変更は無い）。
2. dock を使うアプリは、標準・touch の両密度で、日本語の題名のタブの選択と ⋯・✕ の操作を確かめる。visual の基準画像に差が出たら（Linux で）作り直す。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. 幅の狭い dock のタブの帯で、題名が省略記号になり、タブの選択と ⋯・✕ が効くこと。
3. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。
4. 同期記録に「v9.1.1 取込済」を書く。

### 例 15: v9.1.x → v9.2.0（一覧の 0 件の導線・デモの見本・dock のドロップ後のフォーカス。A と B・非推奨あり）

一覧が 0 件のときの次の一手の導線と `BantoGrid` の `empty` snippet（#712）、ブラウザ単体のデモのユーザー一覧・監査ログの
読み取り専用の見本（#712）、dock の区画へのドロップ後のフォーカスの復帰（#694）、`computeDropRegion` の非推奨、
テンプレートの PowerShell の起動の一本化（#817）と paraglide の `outputStructure` の明示（#806）が入る。
共通パッケージ・クレートの API の削除・改名はなく、公開の union への種類の追加もない。migration もない。
**minor**: `BantoGrid` の `empty` は任意の追加で、既存のコードはそのままコンパイルできる。改名と辞書キーの削除は
コピーしたテンプレートの中だけ（B）。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/grid-svelte` を上げる | 追加だけ（`BantoGrid` の `empty` snippet。0 件のとき `messages.emptyState` の代わりに描く）。0 件の文字は、列が枠より広くても見える枠の中に留まる |
| A | `@banto/dock-svelte` を上げる | 区画へのドロップ（タブ化・分割）と浮動にするドロップの後、`<body>` に落ちたフォーカスを pane の側へ戻す。フォーカスがすでにどこかにあれば動かさない。**`computeDropRegion` は非推奨（2027-02-24 以降の最初の major で消す）** → `crossButtons` + `hitGuideButton`（外周は `edgeButtons` / `computeEdgeDrop`）へ移す |
| B | 一覧の 0 件の導線（`src/lib/resource/ResourceListPage.svelte`・`ResourceClientGrid.svelte`・`ResourceServerGrid.svelte`）・辞書の `resource.empty*` の 6 キー | 取り込みは任意（A の `v9.2.0` が要る）。空の画面のボタンは「最初の 1 件を作成」「CSV から取り込む」で、ヘッダの「新規作成」とは別の名前（`getByRole('button', { name: '新規作成' })` は 0 件でも 1 つに当たる）。検索・絞り込みで 0 件のときは導線を出さない |
| B | デモの見本（`src/lib/banto/usersAdmin.ts`・`auditLogAdmin.ts`・`providers/demoUsers.ts`・`providers/demoAuditLog.ts`・`routes/(app)/users/+page.svelte`・`routes/(app)/audit-log/+page.svelte`）・辞書 | 取り込みは任意。**`isUsersAdminAvailable` → `isUsersAdminWritable` に改名、辞書の `users.unavailable*`・`audit.unavailable*` を削除**（`users.demoNotice`・`audit.demoNotice` を追加）。自前の画面・試験がこれらを使っていれば直す。Tauri・LAN の動きは変わらない |
| B | PowerShell の起動（`elev/src/win.rs`・`elev/src/powershell.rs`・`src-tauri/src/firewall_status.rs`） | 取り込みは任意（Windows）。ファイアウォールの状態の照会も、`GetSystemDirectoryW` 配下の絶対パス・最小の環境・システムディレクトリで起動する。stdout の読み取りの失敗は `UnreadableOutput` になる |
| B | paraglide（`vite.config.ts`・`package.json` の `paraglide:compile`） | 取り込みは任意。`outputStructure: 'message-modules'` と `--output-structure message-modules` を両方に書く（片方だけにしない） |
| C | DB・設定キー・配布物 | 変更なし（migration は 0016 のまま。`tauri.conf.json` は版数のみ） |

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す（型エラーになる変更は無い）。
2. `computeDropRegion` を呼んでいる箇所を洗い、`crossButtons` + `hitGuideButton` へ移す（2027-02-24 以降の最初の major で消す）。
3. コピーしたテンプレートは、B の差分を機能ごとに読んで写す（どれも任意）。デモの見本を写すなら、改名と辞書キーの削除を一緒に。
4. 0 件の一覧や `/users` を写す visual の基準画像は、差が出たら（Linux で）作り直す。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. dock を使う画面で、区画へのドロップ・浮動にするドロップの後、フォーカスが `<body>` に落ちないこと。
3. 取り込んだなら: 0 件の一覧のボタン（権限・絞り込みでの出し分け）、デモの `/users`・`/audit-log` の見本と書き込みの拒否、Windows のファイアウォールの状態の表示。
4. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。
5. 同期記録に「v9.2.0 取込済」を書く。

### 例 16: v9.2.x → v9.3.0（パネルの窓の plugin `banto-tauri-panel`・`DateRangePicker` の開始日・終了日の読み上げ。A と B）

pop-out のパネルの窓を、再利用できる Tauri v2 の plugin の crate `banto-tauri-panel` と `@banto/admin-core` の口
（`openPanelWindow`・`listenPanelClosed`・`createPanelPopOut`）に置いた（#1006、ADR-0037）。`DateRangePicker` の
カレンダーの日の読み上げに開始日・終了日を足した（#997。`UiMessages` に省略できるキーを 3 つ）。
既存の公開 API の削除・改名はなく、公開の union への種類の追加もない。migration もない。
**minor**: 新しい crate・口・省略できるキーの追加だけで、既存のコードはそのままコンパイルできる。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/admin-core` を上げる | 追加だけ（`openPanelWindow`・`listenPanelClosed`・`createPanelPopOut`・`PANEL_OPEN_COMMAND`・`PANEL_CLOSED_EVENT`）。`isTauri`・`invoke`・`listen` は注入で、`@tauri-apps/api` には依存しない |
| A | `@banto/ui` を上げる | `UiMessages` に省略できる `dateRangePickerDayStart`・`dateRangePickerDayEnd`・`dateRangePickerDayBoth`（既定は日本語）。`DatePicker` とシンプルな 3 部品の DOM は変えない |
| A | 新 crate `banto-tauri-panel` | pop-out を使うなら足す（任意）。位置・大きさの記憶とメインの窓と一緒に閉じる振る舞いを持つ。パネルの id は ASCII の英数字と `-`・`_`（64 文字まで） |
| B | pop-out の置き換え（`src-tauri/Cargo.toml`・`lib.rs`・capability・`popout.ts`・ダッシュボードの `onPopOut`） | 取り込みは任意（A の `v9.3.0` が要る）。写しのままでも動く |
| C | DB・設定キー・配布物 | 変更なし（`tauri.conf.json` は版数のみ） |

新 crate を使う手順の例（Rust の側。フロントの配線は [panel-windows.md](recipes/panel-windows.md)）:

```toml
# src-tauri/Cargo.toml
banto-tauri-panel = { git = "https://github.com/tyaro/banto.git", tag = "v9.3.0" }
```

```rust
// src-tauri/src/lib.rs
tauri::Builder::default().plugin(banto_tauri_panel::init())
```

```json
// src-tauri/capabilities/default.json の permissions に追加
"banto-tauri-panel:allow-open"
```

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す（型エラーになる変更は無い）。
2. pop-out を使うなら、上の 3 点（依存・`.plugin(...)`・capability）を足し、自前の `panel_open` を外して `createPanelPopOut` に替える。
3. コピーしたテンプレートは、`popout.ts` とダッシュボードの `onPopOut` の差分を写す（任意）。パネルの id が制限に合うか確かめる。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. 取り込んだなら: pop-out の窓が開き、同じ id では前に出るだけ、閉じるとパネルが dock に戻り、メインを閉じると窓も閉じること。
3. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。
4. 同期記録に「v9.3.0 取込済」を書く。

### 例 17: v9.3.x → v10.0.0（モーダルの外側の `inert`・grid の NVDA 対応・pop-out の直し・単一起動。A と B・挙動の変更）

モーダルな層の外側を `inert` にし（#1055、[ADR-0038](adr/0038-modal-backdrop-inert.md)）、`BantoGrid` を NVDA で読める形にそろえ
（#1016・#1034・#1035・#1036）、pop-out のパネルの窓の残りを直し（#1013〜#1024）、テンプレートのデスクトップ版に
二重起動の防止を足した（#1028・#1046）。API の削除・改名はなく、migration もない。
それでも **major**: 既存のコードを書き換えずにタグだけ上げても、次の 3 つの実行時の挙動・意味が変わる
（[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)の「既存の機能のままで実行時の値・意味が変わるものは `major`」）。

1. `Modal`・`Drawer`・`ConfirmDialog`・`CommandPalette`（と `ThreePaneLayout` の重ねたペイン）が開いている間、外側が `inert`。
   トーストのボタン（「取り消し」など）も押せない。
2. `BantoGrid` で今のセルが画面の外にあると、操作のキーの 1 回目はスクロールと知らせだけ
   （`onRowClick`・`onRowContextMenu`・編集の開始・行の選択・グループの開閉は呼ばれない）。
3. `GridMessages.filterAriaLabel` は絞り込みのポップオーバー（dialog）の名前専用。見出しのボタンの名前は新しいキー `filterButtonLabel`。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/ui` を上げる | **モーダルの外側が `inert`**。モーダルより上に描いて使わせたい要素には `data-modal-exempt`。自作のモーダルな層は `trackModalLayer(要素)`。`ThreePaneLayout` の重ねたペインは真のモーダル（✕ が付く。文言は `messages.overlayClose`）で、戻すなら `leftDrawerModal` / `rightDrawerModal` を false。`ErrorState` の `action` は `role="alert"` の外に出る |
| A | `@banto/grid-svelte` を上げる | **画面の外の今のセルへの操作のキーは 1 回目がスクロールだけ**。**絞り込みのボタンの名前は「絞り込み」**（訳すなら `filterButtonLabel`）。Tab の止まり場は本文 1 つ・見出し 1 つ・一括操作バー。列見出し・外枠の名前、件数の桁区切り、`aria-selected`・`aria-activedescendant` が変わる。`Required<GridMessages>` は `scrolledToActiveCell`・`filterButtonLabel`・`selectColumnLabel`・`gridLabel` を足す |
| A | `@banto/dock-svelte` を上げる | 外周のガイドボタンは host のうち見えている範囲に出る。sticky のヘッダーを重ねる画面は `overlayInset`。**`DockLayoutStore` を自前で実装・モックしている型は、`commit` の戻り値を `Promise<DockLayoutSaveOutcome>` に**（`void` を返す実装は型検査で落ちる） |
| A | `@banto/admin-core`・`banto-tauri-panel` を上げる（pop-out を使うアプリ） | capability に `banto-tauri-panel:allow-list`・`allow-close` を足す。`createPanelPopOut` に `storage`・`background`、配置のリセットの後に `closeWindows()`。`PanelPopOut` の自前の実装は `closeWindows` ほかを足す。Rust は `PanelConfig` の `..` なしの構造体リテラルと `ConfigError` の `_` なしの `match` が落ちる |
| A | `@banto/charts`・`@banto/theme`・`@banto/forms`・`@banto/attachments` を上げる | 文字 200%・狭い幅の直し（軸のラベルの間引き・内寄せ、`.banto-btn` の `min-height`）と、知らせの要素の外へ出した操作部。コードの書き換えは要らない。visual の基準画像は作り直しが要ることがある |
| B | 単一起動（`src-tauri/src/instance_guard.rs`・`lib.rs`） | 取り込みは任意。すでに `instance_guard.rs` を写している下流は #1046 の分を含めて写し直す。旧版をすべて終了してから新しい版を起動する |
| B | pop-out の配線（`popout.ts`・`dashboardLayout.ts`・ダッシュボードの `+page.svelte`・`capabilities/default.json`） | pop-out を使うなら、capability と一緒にまとめて写す |
| B | `src/app.html`・`src/hooks.server.ts`・`src/routes/+layout.svelte` | 読み込み中の文言（#1024）。**3 つ一緒に**写す（`app.html` だけだと `%banto.…%` が残る）。自前の `hooks.server.ts` があれば `transformPageChunk` を足す |
| B | `ConnectionBanner.svelte`・`StartupSplash.svelte`・`+error.svelte`・`ResourceServerGrid.svelte`・`ResourceListPage.svelte`・`LanReachCheckPanel.svelte` | 知らせの要素と操作部の分離。写している下流は写し直す |
| B | `i18n.ts`・`messages/{ja,en}.json`・`ResourceClientGrid`/`ResourceServerGrid` の `label`・`ConflictDialog.svelte`・`DashboardKpiStrip.svelte` ほか | grid の文言（`grid.filterButtonLabel` ほか）と表示言語の桁区切り（`formatCount`）、200% の直し。取り込みは任意 |
| C | DB・設定キー・配布物 | 変更なし（`tauri.conf.json` は版数のみ）。単一起動を取り込むと、データフォルダに `*.lock`・`*.port` が増える |

pop-out を使うアプリの capability の例:

```json
// src-tauri/capabilities/default.json の permissions
"banto-tauri-panel:allow-open",
"banto-tauri-panel:allow-list",
"banto-tauri-panel:allow-close"
```

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す。型エラーが出るのは、`DockLayoutStore`・`PanelPopOut` の自前の実装・モック、
   `Required<GridMessages>`、Rust の `PanelConfig` の構造体リテラル・`ConfigError` の `match` だけ。
2. モーダルが開いている間に外側を操作させている画面を洗う。使わせたい要素に `data-modal-exempt` を付ける。
   期限付きの取り消しをトーストのボタンにだけ出している画面は、猶予中にモーダル（コマンドパレットを含む）を開かせない・
   モーダルの間はタイマーを止める・取り消しをモーダルの中からも使えるようにする、のどれかにする。
3. grid の E2E を直す: 絞り込みのボタンは列見出しから辿る
   （`getByRole('columnheader', { name: '商品名' }).getByRole('button', { name: '絞り込み' })`）。
   「スクロールで離れてから Enter」は 2 回押す。Tab で行の部品へ進む手順は、今のセルからの Space / Enter / F2 に直す。
   `aria-selected="false"`・`[aria-live="polite"]` の数・`.row` の数・桁区切りなしの件数で探しているものを直す。
4. dock の E2E で外周のボタンを「host の辺の真ん中」と決め打ちしているものは、
   `.guide-button.outer[data-dock-edge="left"]` などの `boundingBox()` で聞く。dock の上に sticky のヘッダーがあれば `overlayInset` を渡す。
5. pop-out を使うアプリは、capability の 2 行を足し、[panel-windows.md](recipes/panel-windows.md) の
   「配置を既定に戻すとき」「戻した配置が保存できるまで覚えておく」に沿って配線を直す。
6. コピーしたテンプレートは、B の差分を機能ごとに読んで写す。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. モーダルを開いている間、外側（ヘッダー・サイドバー・トーストのボタン）が押せず、`data-modal-exempt` の要素は押せること。
   閉じるとフォーカスが元へ戻ること。
3. `BantoGrid` で、セルを選んでスクロールで離れて Enter を押すと、1 回目は今のセルへ戻るだけで、2 回目で行が開くこと。
   スクリーンリーダーを使う運用があれば、NVDA でセルの移動・並べ替え・絞り込みを読ませる。
4. pop-out を使うアプリは、窓に出したままメインを閉じて起動し直すとパネルが dock に戻ること、
   「レイアウトを既定に戻す」で窓が閉じて二重にならないこと。
5. 単一起動を取り込んだデスクトップ版は、同じ版の 2 つめが起動せず、起動中の窓が前に出ること。
6. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。visual の基準画像を Linux で作り直す。
7. 同期記録に「v10.0.0 取込済（`data-modal-exempt` の要否・capability の 2 行・単一起動の有無）」を書く。

### 例 18: v10.0.x → v10.1.0（grid のページ表示と `Pagination`・`rowTone`・状態の段のトークン・外部の URL と手元の PDF を開く口。A と B・挙動の変更）

`BantoGrid` をページ単位で表示できるようにし、ページ送り `Pagination` を足した（#1070）。行全体の地を塗る `rowTone`（#1069）、
状態を色で 5 段に分けるトークン（#1068）、外部の URL を既定のブラウザで開く `openExternalUrl`
（#1071、[ADR-0039](adr/0039-external-url-opener.md)）、手元の PDF を資料のフォルダの中だけ別窓で開く `openLocalDocument`
（#1071、[ADR-0040](adr/0040-local-pdf-document-window.md)）を足した。API の削除・改名はなく、公開の union への種類の追加もない。
migration もない。**minor**: 追加だけで、既存のコードはそのままコンパイルでき、渡さなければ・呼ばなければ見た目も DOM も変わらない。
タグを上げるだけで変わるのは、不具合の修正の 3 つ。

1. grid のグループ見出しの件数と組み込みの集計（`count`・`sum`・`avg`）の既定の書き方が、端末のロケールから 'ja' になる（#1075）。
   ja の端末では見た目は同じ。
2. エディタを閉じた後に失敗した保存が、grid の下の `role="alert"` の知らせに出る（#1080 のレビュー。これまでは何も出なかった）。
3. Glass のときだけ、状態の文字色がわずかに濃く（ダークは明るく）なる（#1074）。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/grid-svelte` を上げる | **件数・集計の既定の書き方が 'ja'**（ja 以外の表示言語は `messages.formatNumber` を渡す）。**閉じた後に失敗した保存の知らせ**（訳すなら `inlineEditLateError`・`inlineEditLateErrorDismiss`）。追加: `pageSize`・`page`・`onPageChange`・`onPageInfoChange`（client モードだけ）、`rowTone`、`GridPageInfo`・`normalizePageSize`・`pageCountOf`・`clampPage`。`Required<GridMessages>` は `formatNumber`・`selectAllPageRows`・`inlineEditLateError`・`inlineEditLateErrorDismiss` を足す |
| A | `@banto/ui` を上げる | 追加だけ: `Pagination`（前・次とページの表示。任意で件数の選択・全件数）。`Required<UiMessages>` は `pagination*` の 10 個を足す |
| A | `@banto/theme` を上げる | **Glass のときだけ状態の文字色が変わる**（基準画像を作り直す）。追加: `--banto-caution`・`--banto-caution-tint`・`--banto-caution-tint-text` と `--banto-<neutral/success/caution/warning/danger>-fill`。既存のトークンの値（標準）は変わらない |
| A | `@banto/admin-core`・`banto-core` を上げる | 追加だけ: `openExternalUrl`・`checkExternalUrl`、`openLocalDocument`・`checkLocalDocumentPath`、`banto_core::local_document`。呼ばなければ何も変わらない |
| B | `src/lib/banto/i18n.ts`・`messages/{ja,en}.json` | `gridMessages()` の `formatNumber`（表示言語の書き方）と、ページ表示・知らせの文言、`paginationMessages()`。`i18n.ts` を写している下流は取り込む |
| B | 外部の URL を開く（`openExternal.ts`・`src-tauri/Cargo.toml`・`lib.rs`・`capabilities/default.json`） | 取り込みは任意。使うなら 4 つをまとめて写す（[open-external-url.md](recipes/open-external-url.md)） |
| B | 手元の PDF を開く（`openLocalDocument.ts`・`local_documents.rs`・`documents_setting.rs`・`lib.rs`・`Cargo.toml`・`documentsDir.ts`・`DocumentsDirCard.svelte`・`DataSection.svelte`・`scripts/verify-architecture.mjs`） | 取り込みは任意。使うならまとめて写す（[open-local-pdf.md](recipes/open-local-pdf.md)）。資料の窓に capability は足さない |
| B | `settings.svelte.ts`・`ResourceListPage.svelte`・`AppearanceSection.svelte` | リソースの入力をドロワーかダイアログかで選ぶ設定（#1064）。取り込みは任意。既定はドロワーのまま |
| B | `src/routes/(app)/ui-demo/+page.svelte` | 見本のカード（`Pagination`、「BantoGrid + Pagination」、`?rowTone=1`）。写すと `ui-demo` の基準画像は全ページ作り直し |
| C | DB・設定キー・配布物 | migration なし。B を取り込むと、設定キー `documents.dir`・`documents.allow_save_and_print`、UI 設定キー `ui.formPresentation`、capability の `opener:allow-open-url`（scope つき）、`src-tauri` の依存 `tauri-plugin-opener`・`webview2-com`・`windows-core` が増える。`tauri.conf.json` は版数のみ |

ページ表示の配線の例（grid はページ送りを描かない。grid の下に `Pagination` を置く）:

```svelte
<script lang="ts">
	import { BantoGrid, type GridPageInfo } from '@banto/grid-svelte';
	import { Pagination } from '@banto/ui';

	let page = $state(1);
	let info = $state<GridPageInfo>({ pageCount: 0, rowCount: 0 });
</script>

<BantoGrid
	{columns}
	{rows}
	getRowId={(row) => row.id}
	pageSize={20}
	{page}
	onPageChange={(next) => (page = next)}
	onPageInfoChange={(next) => (info = next)}
/>
<Pagination
	{page}
	pageCount={info.pageCount}
	totalCount={info.rowCount}
	onPageChange={(next) => (page = next)}
/>
```

外部の URL を開くアプリの capability の例（`opener:default`・`open-path`・`reveal-item-in-dir` は入れない）:

```json
// src-tauri/capabilities/default.json の permissions
{
	"identifier": "opener:allow-open-url",
	"allow": [{ "url": "https://*" }]
}
```

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す。型エラーが出るのは `Required<GridMessages>`・`Required<UiMessages>` だけ。
2. ja 以外の表示言語で grid のグループ化・集計を使うアプリは、`messages.formatNumber` を渡す
   （テンプレートの `gridMessages()` は `value.toLocaleString(getLocale(), options)`）。
3. インライン編集の保存の失敗を、アプリの側でもトーストなどで出しているなら、grid の下の知らせと二重にならないか確かめる。
4. Glass を使うアプリは、基準画像を作り直す。状態の文字色の値を自分で固定している CSS・テストは、Glass の上書きに合わせる。
5. コピーしたテンプレートは、B の差分を機能ごとに読んで写す。Tauri のコマンドを写したら `scripts/verify-architecture.mjs` も写す。
6. 新しい機能（ページ表示・`rowTone`・状態の段・資料を開く）は、使う画面から順に足す。状態は色だけに頼らず、文字やアイコンを併記する。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. grid のグループ見出しの件数・集計が、表示言語の書き方で出ること。
3. インライン編集のある grid で、確定した直後にエディタが閉じる操作の後に保存が失敗すると、表の下に知らせが出て「閉じる」で消えること。
4. 取り込んだなら: `openExternalUrl` で `https:` だけが既定のブラウザで開くこと。資料のフォルダ（設定 → データ管理）を設定すると
   PDF が別窓で開き、フォルダの外・`.pdf` 以外は拒まれること。保存・印刷のボタンが既定で出ないこと（Windows）。
5. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。visual の基準画像を Linux で作り直す。
6. 同期記録に「v10.1.0 取込済（`formatNumber` の要否・資料を開く口の有無・Glass の基準画像）」を書く。

### 例 19: v10.1.x → v10.2.0（外観のプリセット control-room・ワークスペースの背景レイヤー・入れ子のプリセットの境界・tauri 2.13。A と B・挙動の変更）

外観のプリセット control-room（濃紺の面・細い青の境界線・控えめなシアンの発光。明暗に関係なく常に濃色。試作、#1000）と、
ワークスペースの最背面に画像を置く `WorkspaceBackground`・`DockHost` の `background`（試作、#1000）を足した。
入れ子の `data-banto-preset` をプリセットの境界にし、glass の grid の面とぼかしが中の別のプリセットへ漏れていたのを直した。
テンプレートの依存を tauri 2.13.0・vite 8.4.0・svelte 5.59.2 などに上げた。API の削除・改名はなく、migration もない。
**minor**: 追加だけで、属性を付けなければ・渡さなければ見た目は変わらない。ただし公開の union `ThemePreset` に
`'control-room'` を足したので、網羅の書き方は型エラーになる（消費側への注意を明記して minor。種類を足した union はこの 1 つ）。
タグを上げるだけで変わるのは次の 2 つ。

1. `SurfaceCard` の見出しの `<h2>` と、`Modal`・`Drawer` の見出しの `<h3>` の中に `<span>` が 1 つ増える（#1092。
   見た目・読み上げは同じ）。
2. 入れ子の `data-banto-preset` がプリセットの境界になる（#1092・#1094）。glass の中に別のプリセットを置いたときの
   grid の面とぼかしの不具合の修正。入れ子にしていない画面は変わらない。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/theme` を上げる | **`ThemePreset` に `'control-room'`**（`switch` の網羅・`Record<ThemePreset, …>` は `'control-room'` の分を足す）。**入れ子のプリセットの境界**（glass の grid の面・ぼかしが、中の別のプリセットで止まる）。追加: `banto-control-room.css`（`banto.css` と一緒に入る。属性が無ければ効かない）、`--banto-control-room-*`、装飾クラス `.banto-title-plate`・`__text`・`--rule` |
| A | `@banto/ui` を上げる | **見出しの `<h2>`・`<h3>` の中に `<span class="banto-title-plate__text">`**（`SurfaceCard`・`Modal`・`Drawer`。子セレクタ・DOM のスナップショットを直す）。追加: `WorkspaceBackground`（`src?`・`dim?`・`fit?`・`onerror?`）・`clampWorkspaceDim`・`DEFAULT_WORKSPACE_DIM` |
| A | `@banto/dock-svelte` を上げる | 追加だけ: `DockHost` の `background` snippet（渡さなければ今までと同じ。`ThreePaneDock` にはまだ口が無い） |
| B | `package.json`・`Cargo.lock`（tauri） | 上げるなら、Rust の tauri の crate と npm の `@tauri-apps/api`・`@tauri-apps/cli` の major・minor を**一緒に** 2.13 へ（tauri の CLI がずれを断る）。Cargo の範囲指定（`"2"`）は変えていない。`windows-core`・`webview2-com` は 0.62・0.39 のまま |
| B | `src/app.html`・`src/lib/commands.ts`・`settings/AppearanceSection.svelte`・`src/lib/components/Header.svelte`・`messages/{ja,en}.json` | control-room の選択肢（起動時の復元・コマンドパレット・設定の外観・ヘッダーの線）。取り込みは任意。出すならまとめて写す。写すと `settings` の基準画像は作り直し |
| B | `src/lib/themeLab.ts`・`themeLab.test.ts`・`theme-lab/+page.svelte`・`vitest.config.ts` | `/theme-lab` のプリセットと角の切替・見本。取り込みは任意 |
| B | `theme-lab/workspace/`（`+page.svelte`・`WorkspaceTrend.svelte`・`demo-background.svg`） | 背景レイヤーの見本。取り込みは任意（dock・grid・charts を使う） |
| B | `scripts/scaffold.mjs`・`scripts/lib/template-edit.mjs`・`scripts/scaffold.test.mjs` | オプション資産 `controlRoom`（`minimal`・`display` が外す）と、生成先が `prettier --check` を通る修正。scaffold を写している下流は取り込む |
| C | DB・設定キー・配布物 | migration なし。設定キーの追加なし（B を取り込むと、既存の `theme.preset` の値に `control-room` が増える）。capability・CSP の変更なし。`tauri.conf.json` は版数のみ |

`ThemePreset` を網羅しているコードの直し方の例:

```ts
import type { ThemePreset } from '@banto/theme';

const presetLabel: Record<ThemePreset, string> = {
	standard: 'スタンダード',
	glass: 'グラス',
	'control-room': 'コントロールルーム' // v10.2.0 で足す
};
```

下流の独自のパネルの見出しを、control-room のときだけ青い板にする例（standard・glass では何も足さない）:

```html
<h2 class="banto-title-plate banto-title-plate--rule">
	<span class="banto-title-plate__text">ライン 1 の状況</span>
</h2>
```

ワークスペースの背景の例（画像はアプリが渡す。読む面は不透明な面の上に置く）:

```svelte
<DockHost {dock} {panel}>
	{#snippet background()}
		<WorkspaceBackground src={plan} dim={0.6} />
	{/snippet}
</DockHost>
```

進め方:

1. A のタグを上げ、`pnpm check`・`cargo test` を通す。型エラーが出るのは `ThemePreset` の網羅だけ。
2. `SurfaceCard`・`Modal`・`Drawer` の見出しを指す自前の CSS・試験（子セレクタ・直下のテキストノード・`innerHTML`・
   DOM のスナップショット）を、増えた `<span>` に合わせて直す。文字・ロール・名前で探している試験はそのまま通る。
3. glass の中に別のプリセットを入れ子にしている画面があれば、基準画像を作り直す。
4. コピーしたテンプレートで tauri を上げるなら、`Cargo.lock` の tauri と `package.json` の `@tauri-apps/api`・`@tauri-apps/cli` を
   一緒に上げる（片方だけ上げない）。
5. control-room を出すなら、B の差分をまとめて写す。出さないなら、選択肢の差分を取り込まない（scaffold は `controlRoom` を外す。
   [remove-optional-assets.md](recipes/remove-optional-assets.md)）。
6. 監視用の部品に control-room を当てる下流は、[control-room-downstream.md](recipes/control-room-downstream.md) の責任分担に沿う
   （状態ランプ・監視数値は下流の部品、色は Banto のトークン）。

確認項目:

1. `pnpm check`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。
2. `SurfaceCard`・`Modal`・`Drawer` の見出しの見た目が変わらないこと。
3. tauri を上げたなら: デスクトップ版の起動・ビルドが、crate と npm の版のずれで断られないこと。
4. 取り込んだなら: 設定 → 外観とコマンドパレットで control-room に切り替わり、再読み込みの後も保たれること。
   明暗を切り替えても濃色のままであること。
5. `pnpm scaffold --dry-run` が 4 プリセットで通ること（scaffold を使う派生アプリ）。visual の基準画像を Linux で作り直す。
6. 同期記録に「v10.2.0 取込済（`ThemePreset` の網羅の有無・見出しのセレクタ・tauri の版・control-room を出すか）」を書く。

### 例 20: v10.2.x → v10.3.0（`banto-tauri-panel` のパネルの窓の URL を決める口と読み込み前の口。A だけ・Rust の型の書き方）

`banto-tauri-panel` に、パネルの窓の URL をアプリが決める口（`Builder::url`・`url_on_main_origin`）と、窓を作った直後・
最初の読み込みの前に手を入れる口（`Builder::on_window_created`）を足した（下流 Hub の要請、#1110）。API の削除・改名はなく、
migration もない。**minor**: 口を足しただけで、使わなければ挙動は変わらない。ただし `Builder` が型引数 `R` を持ち、
`build` が型引数を受けなくなったので、型の書き方によってはソース互換が壊れる（消費側への注意を明記して minor）。
タグを上げるだけで変わる挙動は無い。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `banto-tauri-panel` を上げる | **`Builder` が型引数 `R` を持つ**（`Builder<tauri::Wry>`）。**`build` が型引数を受けない**（`build::<tauri::Wry>()` は `Builder::<tauri::Wry>::new()...build()`）。`.plugin(Builder::new()...build())` は推論されるので変更不要。追加: `Builder::url`・`url_on_main_origin`・`on_window_created`（任意） |
| B | コピーしたテンプレート | 変更なし（版数のみ） |
| C | DB・設定・配布物 | migration なし。設定キーの追加なし。capability・CSP の変更なし。`tauri.conf.json` は版数のみ |

型の書き方の直し方の例:

```rust
// Builder を型として書いている所
let builder: banto_tauri_panel::Builder<tauri::Wry> = banto_tauri_panel::Builder::new();

// build に型引数を付けていた所
tauri::Builder::default().plugin(banto_tauri_panel::Builder::<tauri::Wry>::new().build());
```

進め方:

1. A のタグを上げ、`cargo check`・`cargo test` を通す。型エラーが出るのは `Builder` の型の書き方だけ。
2. 口を使うなら [recipes/panel-windows.md](recipes/panel-windows.md) に沿う。

確認項目:

1. `pnpm check`・`pnpm build`・`cargo test`。
2. pop-out のパネルの窓を使うアプリは、窓が今までどおり開くこと。
3. 口を使い始めたアプリは、証明書 pin が最初の読み込みに間に合うこと、口が失敗したとき窓が残らないことを実機で確かめる。
4. 同期記録に「v10.3.0 取込済（`Builder` の型の書き方・口を使うか）」を書く。

### 例 21: v10.3.x → v10.4.0（`@banto/ui` の `Tabs` の文書タブの任意機能。A は追加のみ・B は見本の追加）

`@banto/ui` の `Tabs` に、文書タブの任意機能（閉じる操作・未保存の印・閉じる前の確認・閉じた後のフォーカス先）を足した
（下流 SCAN-monitor の要請、#1114）。API の削除・改名はなく、migration もない。**minor**: 任意のプロパティ・メソッドを
足しただけで、`closable`・`dirty` を付けない既存の使い方は DOM・見た目・挙動とも変わらない。追従は不要。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/ui`・`@banto/theme` を上げる | 追加のみ。使うなら [packages/ui/README.md「文書タブ」](../packages/ui/README.md#文書タブtabs-の閉じる操作未保存1114) |
| B | コピーしたテンプレート | 取り込みは任意。見本 `routes/(app)/ui-demo/document-tabs/+page.svelte`、`messages/{ja,en}.json`（`tabs.*`）、`src/lib/banto/i18n.ts`（`tabsMessages`） |
| C | DB・設定・配布物 | migration なし。設定キーの追加なし。capability・CSP の変更なし。`tauri.conf.json` は版数のみ |

進め方:

1. A のタグを上げ、`pnpm check`・`pnpm build` を通す（追従は不要）。
2. 文書タブを使うなら、見本とマニュアルに沿って `closable`・`dirty`・`confirmClose`・`onclose` を渡す。`messages` には `tabsMessages()` を渡す。

確認項目:

1. `pnpm check`・`pnpm build`・`cargo test`。
2. 文書タブを使い始めたアプリは、閉じる操作・未保存の印・確認の間にタブが消えた場合・最後のタブを閉じた後のフォーカスを確かめる。
3. WKWebView の IME・`display: contents` の tablist の支援技術での読みは実機で確かめる。
4. 同期記録に「v10.4.0 取込済（文書タブを使うか）」を書く。

### 例 22: v10.4.x → v11.0.0（`createDockLayoutStore` の `load()` が失敗のとき既定で上書きしない。A だけ・挙動の変更）

`@banto/dock-svelte` の `createDockLayoutStore` の `load()` が、読み込みの失敗（`provider()` が投げた・`get` が reject・例外）を
「保存値なし」と分けるようにした（下流 banto-industrial の Hub の要請 #1394、#1118）。API の削除・改名はなく、migration もない。
それでも **major**: 既存のコードを書き換えずにタグだけ上げても、失敗のときの実行時の意味が変わる
（[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)の「既存の機能のままで実行時の値・意味が変わるものは `major`」）。

- 今まで: 失敗は `null`（保存値なし）と同じ。既定で表示と localStorage の写しを上書きし、待っている書き込みを `'dropped'` で捨てた。
- これから: 失敗のときは、今の表示・写し・基準・待っている書き込みに触らない。`onLoadError(error)` を 1 回呼ぶ。再試行はしない。
  読めて `null`・検証に通らない値は今までどおり既定に戻す。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `@banto/dock-svelte` を上げる | **`load()` の失敗のとき既定に戻らない。** `createDockLayoutStore` を使うアプリは、失敗のときの画面を確かめ、直す（下の手順）。追加は任意の `onLoadError`・`userWinsOverLoad` |
| A | ほかのパッケージ・クレートを上げる | 版数のみ |
| B | コピーしたテンプレート | 変更なし |
| C | DB・設定・配布物 | migration なし。設定キーの追加なし。capability・CSP の変更なし。`tauri.conf.json` は版数のみ |

進め方:

1. A のタグを上げ、`pnpm check`・`pnpm build` を通す。`createDockLayoutStore` を使わないアプリは、ここまで。
2. 使うアプリは、失敗のときに既定へ戻ることに頼っていないかを洗う。
   - **読み込み中に配置を操作させない画面**で失敗のとき既定を見せたいなら、`onLoadError` の中で `createThreePaneLayoutTarget` の
     `target.layout = target.defaultLayout` を入れる（store の基準になり、書かれない）。
   - **読み込み中の操作を許す画面**（banto-industrial の Hub など）は、`onLoadError` で既定に戻さない。今の表示を残して知らせるだけにする。
     利用者の操作を答えで巻き戻したくないなら `userWinsOverLoad: true`。
   - **`resetLayout()`・`replaceLayout(…, { commit: 'reset' })` は使わない**（保存済みの配置を失う）。`dock.layout = 既定` と直接入れるのも避ける。
3. 失敗を想定したテスト（provider を reject させる）の期待値を、「既定で上書きされる」から「表示と保存値が残る」に直す。

確認項目:

1. `pnpm check`・`pnpm build`・`cargo test`。
2. `load()` が失敗する状況で、表示が残ること・`onLoadError` で知らせること・保存値が上書きされないことを確かめる。
3. 同期記録に「v11.0.0 取込済（`createDockLayoutStore` の失敗時の扱い）」を書く。

### 例 23: v11.7.x → v12.0.0（共通の利用者管理の部品・監査の `actor_uid`・`UiSettingsOwner::Subject`。A と B と C・Rust の型の破壊的変更）

複数のアプリで利用者を共有する部品（#1195、[ADR-0042](adr/0042-shared-identity-assertion.md)）を足した。新しい crate
`banto-identity`、既定で off の feature `identity`、参加のアプリ向けの migration の組が増える。**テンプレートのアプリは今の組のまま**で、
参加に切り替えないなら、直すのは下の Rust の型だけ。参加に切り替える作業は版の取り込みではなくアプリの作り替えで、
[§4.3](#43-参加のアプリに切り替えるv12001195-db-は持ち越さない) と [recipes/join-shared-identity.md](recipes/join-shared-identity.md) を見る。
**major** なのは、公開の型にフィールド・variant・引数が増え、網羅の `match`・struct リテラル・呼び出しのソースが
そのままではコンパイルできなくなるため（[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)）。

| 経路 | 項目 | 取り込み |
| ---- | ---- | -------- |
| A | `banto-admin-services` | **`AuditActor` に `uid`、`AuditActor::account` は `(username, id, uid, role)`、`ActorSession` に `account_uid`、`AuditEntry` に `actor_uid`、`AuditLogEntry` に `actor_uid`。`UiSettingsOwner` に `Subject(String)`**（下の手順） |
| A | `banto-server` | **`LoginOutcome` に `IdentityUnreachable`・`IdentityUnverified`**（網羅の `match` に腕を足す）。`/api/auth/status`・`/api/auth/identity` の応答は、参加のアプリでだけ欄が増える |
| A | `@banto/admin-core`・`@banto/forms`・`@banto/ui` | 追加のみ（`AuditLogEntry` に `actorUid`、`AppPermissionsField`、`UserManagementNotice`）。`createHttpAuthProvider().login` は `kind` つきの 503 でも `message` を出す |
| A | ほかのパッケージ・クレート | 版数のみ（`banto-identity` は feature を使うときだけ依存に足す） |
| B | コピーしたテンプレート | `core/migrations-*/0017_audit_log_actor_uid.sql`（両方言）、`config_editor_of` の `Subject` の腕、監査の `AuditActor` の組み立て |
| C | DB・設定 | **migration `0017`（`audit_log.actor_uid` と索引）。既存の行は書き換えない（NULL のまま）**。設定キーの追加なし |

進め方:

1. A のタグを上げ、`cargo check` で出るエラーを直す。
   - `AuditActor { .. }` の struct リテラル（API キー・MCP などの自前の主体）は `uid: None` を足す。`AuditActor::account(username, id, role)` は
     `identity.account_uid.as_deref()` を `uid` として渡す。`AuditEntry { .. }` は `actor_uid: None` を足すか `AuditEntry::by(Some(&actor), ..)` に替える。
     `AuditActor::attribute` を自分で呼ぶ配線は `ActorSession` に `account_uid`（アカウントのセッションは `Some`、それ以外は `None`）を渡す。
   - `UiSettingsOwner`・`LoginOutcome` を網羅の `match` で読む所に腕を足す。`Subject` は参加のアプリのセッションの `sub` で、従来の組の表には書けない。
2. **自分の migration を持つアプリは、`0017_audit_log_actor_uid.sql` を両方言で取り込む**。取り込まないと監査の書き込みが列が無くて失敗する。
   `audit_log` の DDL の写しを試験に持つ所は `actor_uid TEXT` を足す。
3. 参加のアプリに切り替えるなら、ここで §4.3 の手順へ進む（参加の組の新しい DB で始める。従来の DB のままだと個人の UI 設定の保存は 500 になる）。

確認項目:

1. `pnpm check`・`pnpm build`・`cargo test`。
2. 監査のログイン・ログアウトの行に `actor_uid` が入る（自前のアカウントは `users.account_uid`、grant・ログイン無し・CLI は NULL）。
3. 同期記録に「v12.0.0 取込済（監査の `actor_uid`・`UiSettingsOwner::Subject`）」を書く。

### 例 24: v12.0.0 → v13.0.0（参加アプリの認証設定の保存、#1212）

`SettingsService::without_local_accounts()` を使う参加アプリが対象。Git 依存は利用する Banto の各パッケージとクレートのタグを `v13.0.0` に揃える。DB の追加 migration は不要。

1. 本番の `JoinerRole` から経路ごとに `admin_login_probe(required_permissions, origin)` を作って保持する。必要な権限は認証方式の変更操作と揃える。
2. `disabled=false` を含む認証設定全体の保存を `probe.require_login(...)` に移す。再保存でも管理者の資格が要る。ログイン無しモードの権限だけなら `set_auth_disabled_permissions` を使える。
3. Tauri の identity コマンドでは `AuthState::authenticate_external_with_link` でセッション・権限・接続状態をまとめて取得する。
4. 権限不足の利用者で保存が拒否されること、発行元の停止時に LAN 待受を無効化してからログイン無しへ戻せることを確認する。手順は[参加のレシピ §3・§5・§6](recipes/join-shared-identity.md)。

### 例 25: v13.0.0 → v13.1.0（PostgreSQL バックアップと共通 Wizard）

1. **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を公開済みの `v13.1.0` タグに揃え、消費側のロックファイルを更新する。`Wizard` やパネル表示の待機設定は、採用するアプリで配線する。
2. **B（テンプレートのコピー）**。別窓の読み上げを直すアプリはダッシュボード・パネル画面と Tauri 側の設定を合わせて取り込む。Tauri の起動時スタイルは `app.html` の CSP 修正を、SQLite では設定画面の復元予約メッセージの修正を取り込む。[v13.1.0 の下流メモ](downstream-notes.md#v1310) を参照。
3. **C（DB・設定）**。追加 migration は不要。PostgreSQL バックアップを使う場合は、`postgres` 機能付きの `banto-serve` を使い、保存先などを設定する。コピー済みのアプリでは設定画面・provider・バックエンドの配線を一緒に取り込む。バックアップの作成後は、保管内容の検査と空の DB・専用添付先への試験復元を行う。本番切替は保留中。[バックアップのレシピ](recipes/database-backup.md#postgresql-利用時のバックアップ運用) を参照。
4. `pnpm check`・`pnpm build`・`cargo test` を実行する。別窓の変更を取り込んだ場合は Windows の Tauri で開閉とフォーカスを確認し、NVDA で見出しを確認する。取り込んだ範囲を同期記録に残す。

### 例 26: v13.1.0 → v13.1.1（表示言語の修正）

1. **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を公開済みの `v13.1.1` タグに揃え、消費側のロックファイルを更新する。共通パッケージとクレートのコードは v13.1.0 と同じ。
2. **B（テンプレートのコピー）**。表示言語の修正は `src/lib/banto/locale.ts`・`locale.test.ts` と `src/routes/(app)/+layout.ts` を、ユーザー管理の修正は `src/routes/(app)/users/+page.svelte` と `messages/{en,ja}.json` の `common.selectPlaceholder` を取り込む。smoke E2E を写しているアプリは `e2e/tests/smoke.spec.ts` の変更も取り込む。[v13.1.1 の下流メモ](downstream-notes.md#v1311) を参照。
3. **C（DB・設定）**。変更なし。
4. `pnpm check`・`pnpm test`・`pnpm build` を実行し、言語を切り替えて再読み込みしても選択が残ることを確認する。

### 例 27: v13.1.1 → v13.2.0（画面の文言の変更と英語表示の修正）

1. **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を公開済みの `v13.2.0` タグに揃え、消費側のロックファイルを更新する。追加だけなので、直すコードは無い。
2. **B: 英語表示の修正（任意、単独で取り込める）**。ユーザー管理と監査ログは `src/routes/(app)/{users,audit-log}/+page.svelte` の `messages={gridMessages()}`。添付・日報・グラフは `src/lib/banto/{attachmentsMessages,chartMessages}.ts`、`src/routes/(app)/items/ItemAttachments.svelte`・`items/report/+page.svelte`、チャートを置く画面、`messages/{ja,en}.json` の `attachments.*`・`report.*`・`charts.*`。
3. **B: 画面の文言の変更（任意）**。次を一組で取り込む。ファイルの役割と外し方は [message-overrides.md](recipes/message-overrides.md)。
   - サーバー: `core/src/lib.rs`（`message_catalog`・`open_message_overrides`）、`core/src/rest/mod.rs`（`message_overrides_api_router`）、`core/src/bin/banto-serve.rs` と `src-tauri/src/lib.rs` の配線。言語やファイルの置き場所が違うアプリは `MESSAGE_BASE_LOCALE`・`MESSAGE_SOURCES` を合わせる。
   - 画面の仕組み: `vite/messageOverrides.ts`、`vite.config.ts`（`paraglideVitePlugin` の後ろ）、`tsconfig.json`、`src/lib/banto/messageOverrides{,Loader}.ts`、`src/lib/banto/setup.ts` の 2 か所。**`src/routes/+layout.svelte` も一緒に**（`setup.ts` だけだと、再読み込みでスクロール位置が先頭に戻る画面が出る）。
   - 編集画面とコマンド: `src/routes/(app)/message-overrides/`、`src/lib/banto/messageOverrides{Admin,Check,Csv,Rows}.ts`、`src/lib/navigation.ts`、`src/lib/commands.ts`、`messages/{ja,en}.json` の `messageOverrides.*`・`commandPalette.*`。デスクトップの CSV の書き出しは `items_export_csv_to_folder` を使うので、商品の機能を外したアプリは `csvFile.ts` の呼び先を変える。
   - 検査と試験: `scripts/lib/migration-sets.mjs`・`scripts/verify-architecture.mjs`、各 `.test.ts` と `e2e/visual/message-overrides*.spec.ts`。
4. **C（DB）**。3 のサーバー側を取り込むアプリだけ。migration を**両方言**に入れる。従来の組は `0018_message_overrides.sql`、参加の組は `0007_message_overrides.sql`。表を 1 つ足すだけで、既存の表・行は変えない。番号が自分の migration と重なるときは、[4 節](#4-db設定配布資産の移行)の手順 3 のとおり、**取り込む側**の番号を変える。起動時に自動で適用され、戻せるのは新版を最初に起動するまで。先にバックアップを取る。
5. **画面とサーバーの両方をビルドし直す**。片方だけ新しいと、変えた文言は出ず標準の文言になる。
6. 確認: `pnpm check`・`pnpm test`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。管理者で「画面の文言」を開いて 1 件変え、再読み込みで画面に出ること、標準へ戻せること、検索欄の「標準の文言で開き直す」でそのタブだけ標準の文言になること。取り込んだ範囲（英語表示の修正・文言の変更・migration の番号）を同期記録に残す。

### 例 28: v13.2.0 → v14.0.0（表示言語の追加と英語表示の修正）

1. **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を公開済みの `v14.0.0` タグに揃え、消費側のロックファイルを更新する。API の削除・改名はない。それでも **major**: 下の (2) は、タグだけ上げても実行時の値が変わる（[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)の「既存の機能のままで実行時の値・意味が変わるものは `major`」）。当てはまる所だけ直す。(1) Rust で `MessageOverrideList` を struct リテラルで作っている、または `..` なしで分解している所は、項目 `texts_revisions` を足す（コンパイルが落ちる）。(2) `@banto/grid-svelte` の値が空のグループの `GroupEntry.key` が、`"(なし)"` から `EMPTY_GROUP_KEY` に変わった。`"(なし)"` と比べている・`toggleGroup` や `collapsedGroups` に渡している所を替える（コンパイルでは分からないので、`(なし)` を grep する。見出しの文は変わらない）。ほかに、`GridMessages` の `groupEmptyLabel`（省略できる）と、`@banto/admin-core` の `setAdminCoreMessages`・`defaultAdminCoreMessages` が増えた。`with_languages()` を呼ばないサービスは、何も変わらない。
2. **B: 英語表示の修正（任意、単独で取り込める）**。画面側の固定文は `src/lib/banto/{adminCoreMessages,clientText}.ts`、`setup.ts`（`setAdminCoreMessages` の呼び出し）、`*Admin.ts`・`providers/demo.ts`・`i18n.ts`、チャートの画面の曜日、`messages/{ja,en}.json` の `common.*`・`backup.*`・`attachments.uploadRefused`・`validation.notANumber`。表の「(なし)」は `i18n.ts` の `gridMessages()` と `grid.groupEmptyLabel`。`scripts/verify-architecture.mjs` を取り込むと、`.ts` に直書きした日本語も失敗になる。
3. **B: 表示言語の追加（任意）**。次を一組で取り込む。`git diff --stat v13.2.0 v14.0.0 -- apps/admin-template` で、自分のコピーとの差を洗う。使い方は [message-overrides.md](recipes/message-overrides.md) 5 節。
   - サーバー: `core/src/lib.rs`、`core/src/rest/mod.rs`、`src-tauri/src/lib.rs`（言語の 4 つのコマンド `message_languages_{list,add,update,remove}` と、`message_overrides_get` の戻り値 `MessageLanguagesDelivery`）、`scripts/verify-architecture.mjs` の対の一覧。`open_message_overrides` で `with_languages()` を呼ぶ。
   - 画面の仕組み: `vite/messageOverrides.ts` と `src/lib/banto/messageOverrides.ts` は**必ず一緒に**。`src/lib/banto/{displayLanguage,locale,messageOverridesLoader,dockTitles,popout,dashboardLayout}.ts`、`src/app.html`（最初のスクリプト）、`src/routes/+layout.svelte`・`src/routes/(app)/+layout.svelte`・`src/routes/panel/[id]/+page.svelte`、`dashboard/+page.svelte`・`tree/workspace-dock/+page.svelte`、日付入力の部品（`src/lib/components/*Date*Input.svelte`）。
   - 試し表示: `src/lib/banto/messageTrial{,Reload}.ts`、`src/lib/components/MessageTrial{Band,Leaving}.svelte`、`src/lib/commands.ts`。管理者の口のガードを変えているアプリは、`messageTrial.ts` の `mayTry` を同じ条件に揃える。
   - 管理画面: `src/routes/(app)/message-overrides/`（`languages/`・`wording.ts`・`languageNames.ts`・`focus.ts` を含む）、`src/lib/banto/messageOverrides{Admin,Rows,Csv,Languages}.ts`、`settings/AppearanceSection.svelte`、`messages/{ja,en}.json`。`messageOverridesCsv.ts` の `CsvExportRow` は `standardText` が `referenceText` になった。`removeMessageLanguage(code, seen)` は `{ revision, textsRevision }` を受け取る。
   - 自分の画面: `getLocale()` を `Intl.*`・`toLocaleString`・日付入力に渡している所は `formatLocale()` に替える（テンプレートの eslint が断る）。言語を切り替える操作は `switchLanguage(code)`。画面の文言を保存する・要求に入れる・別のウィンドウや OS に渡す所は、`withUsualLanguage` の中で読む。`ui.locale` に `en`・`ja` 以外のコードが入りうるので、知らない値は既定の言語として扱う。
   - 検査と試験: `scripts/scaffold.mjs`・`scripts/lib/{migration-sets,add-resource-names}.mjs`・`eslint.config.js`、各 `.test.ts`、`e2e/visual/message-{languages,trial}.spec.ts`、`e2e/tests/smoke.spec.ts`。
4. **C（DB）**。3 のサーバー側を取り込むアプリだけ。migration を**両方言**に入れる。従来の組は `0019_message_languages.sql`、参加の組は `0008_message_languages.sql`。表を 1 つ足すだけで、既存の表・行は変えない。番号が自分の migration と重なるときは、[4 節](#4-db設定配布資産の移行)の手順 3 のとおり、**取り込む側**の番号を空いている次の番号に変える（自分の業務の表の番号は変えない）。起動時に自動で適用され、戻せるのは新版を最初に起動するまで。先にバックアップを取る。
5. **画面とサーバーの両方をビルドし直す**。片方だけ新しいと、言語の口と画面が噛み合わない。
6. 認証なしの `GET /api/message-overrides` に、公開した言語の `code`・`name`・`fallbackLocale` が増える（`with_languages()` のサービスだけ）。言語の名前に、公開して困る内容を付けない。
7. 確認: `pnpm check`・`pnpm test`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。管理者で「画面の文言」から言語を足し（準備中で始まる）、「試し表示」で画面全体がその言語になること、公開して別のブラウザーの設定の「表示言語」で選べること、非公開にすると補完用の言語で開くこと、削除すると選択肢と訳が消えること。取り込んだ範囲（英語表示の修正・表示言語の追加・migration の番号）を同期記録に残す。

### 例 29: v14.0.0 → v15.0.0（ガント・監査 CSV・端末と機械・添付）

1. **A（Git 依存）**。参照を `v15.0.0` に揃えてロックファイルを更新する。ガントの選択は任意。添付の MIME で処理を分ける場合は、以前の SVG と新たな `image/svg+xml` の両方で原本を直接表示しない。ハードリンクで本体を共有することがあるので、保存ファイルを直接編集しない。
2. **B（テンプレート）**。`git diff --stat v14.0.0 v15.0.0 -- apps/admin-template` で差分を確認する。各機能で `messages/{ja,en}.json` と `core`・サーバー・`src-tauri` の対応する変更も取り込む。
   - 監査 CSV は `src/lib/banto/` の `auditLogAdmin.ts`・`auditLogCsv.ts`・`csvFile.ts` と監査ログ画面。
   - 端末と機械は `adminTransport.ts`・`deviceGrant.ts`・`machineTokensAdmin.ts`、セッション、ヘッダー、ログイン、アプリと設定のレイアウト、アカウント設定、文言管理の画面。設定は[利用方法](recipes/v15-features.md)を参照。
   - 添付は `attachmentsAdmin.ts`・`attachmentsClient.ts` と `ItemAttachments.svelte`。Wizard の見本は `ui-demo` 以下だけで、業務画面には不要。
3. **C（DB）**。DB と添付を一緒に退避する。標準の 0020・0021 または共通認証参加用の 0009・0010 を確認する。自前の番号と重なる場合は取り込む側を次の空き番号にする。添付を外した場合は添付用索引を除く。起動時に適用し、旧版に戻すときは更新前の控えから両方を復元する（更新後の書き込みは失われる）。
4. 画面とサーバーを再ビルドする。採用した機能ごとに、登録端末の再起動、機械トークンの失効、管理者以外の CSV 出力拒否、同一内容の添付を片方だけ削除した後の読み出しと SVG の静止画表示を確認する。

### 例 30: v15.0.0 → v15.1.0（一覧の共有ビューと盤の日付の確定）

1. **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を公開済みの `v15.1.0` タグに揃え、消費側のロックファイルを更新する。追加と修正だけなので、直すコードは無い。`DraftDateField` に自分の入力部品を注入し、直接の子として選ぶ CSS（`>`）を書いているアプリは、間に `display: contents` の `div` が入るので表示を確かめる。`PdfViewer` に文言を渡しているアプリは `workerMissing` を足す（テンプレートは `src/lib/banto/pdfViewerMessages.ts` と `messages/{ja,en}.json` の `pdfViewer.workerMissing`）。
2. **B: SvelteKit 3.5.3 以降に上げるアプリ（必須）**。`src/hooks.client.ts` を取り込む（`src/lib/banto/messageOverridesLoader.ts` の変更は説明文だけ）。既に `hooks.client.ts` があるなら、先頭に `import '#lib/banto/setup.js';` を足す。無いと、一覧画面が読み込み中や 500 のまま止まることがある。
3. **B: 一覧の共有ビュー（任意）**。次を一組で取り込む。使い方は [add-resource.md](recipes/add-resource.md)。
   - サーバー: `core/src/rest/list_views.rs`、`core/src/rest/mod.rs` と `core/src/lib.rs` の対応する行、`src-tauri/src/lib.rs` の `list_views_get`・`list_views_set`（コマンドの登録と、`settings_set` で専用のキーを断る判定を含む）。
   - 画面: `src/lib/resource/` の `ResourceListPage.svelte`・`listViews.ts`・`sharedViews.svelte.ts`、`src/lib/banto/listViewsAdmin.ts`、`messages/{ja,en}.json` の `resource.view*`。
   - 検査と試験: `scripts/verify-architecture.mjs`、`scripts/lib/add-resource-names.mjs`、各 `.test.ts` と `core/src/rest/tests/list_views.rs`、`e2e/tests/smoke.spec.ts` の `6c.`。
   - 共有ビューの名前・絞り込みの値・検索語は、閲覧公開を含む閲覧者以上の全員に見える。リソースごとに読む権限を分けるアプリは、REST と Tauri の両方の口に自分の判定を足す（[conventions.md](conventions.md) §6）。
4. **C（DB）**。migration は無い。共有ビューは既存の `settings` 表に入る。旧版に戻しても DB はそのまま使える。
5. 画面とサーバーの両方をビルドし直す。画面だけ新しいと、共有ビューは出ず、管理者の「全員で使う」も選べない。
6. 確認: `pnpm check`・`pnpm test`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。一覧画面を何度か再読み込みして止まらないこと。共有ビューを取り込んだら、管理者が共有したビューを閲覧者が選べ、閲覧者には「全員で使う」と削除が出ないこと。

### 例 31: v15.1.0 → v16.0.0（アカウントの無効化・ごみ箱などと、既定の動きの変更）

版の内容と型の一覧は [CHANGELOG 16.0.0](../CHANGELOG.md#1600---2026-12-30) の冒頭。**必須**は 1〜4・6・7、**任意**は 5。

1. **準備（必須）**。検証に使う DB と添付の写しを取る（これは検証用。**旧版へ戻すためのバックアップは手順 6 で取り直す**）。Rust を 1.95 以上にする（`rustup update stable`）。
2. **C: migration（`UsersService` を使うアプリは必須。タグを上げる前に）**。標準の組の `0022_users_disabled_at.sql`・`0023_users_last_login_at.sql`・`0024_users_must_change_password.sql` を、`core/migrations-sqlite/` と `core/migrations-postgres/` に入れる。自分の migration と番号が重なるときは、取り込む側の番号を自分の最大の次に変える（[4 節](#4-db設定配布資産の移行)）。
3. **A: 依存（必須）**。`@banto/*` と `banto-*` の参照を `v16.0.0` に揃え、ロックファイルを更新する。自分の `Cargo.lock` を持つアプリは `cargo update -p zbus -p zvariant` も実行する。
4. **A: 追従（当てはまるアプリは必須）**。
   1. Rust で `BackupInfo`・`UserSummary` を組み立てる・`..` なしで分解する所に、増えた欄を足す。`LoginOutcome` を `_` なしで `match` する所に `PasswordChangeRequired` の枝を足す。
   2. TypeScript で `Required<AttachmentsMessages>` や `FileFieldMessages` の全部を実装する所にキーを足す。`upload` に第 4 引数の型が違う関数をそのまま渡している所を直す。
   3. `kind: "storage"` の `message`、`storage_error` の文字列の位置に頼る所を直す。原因はサーバーの stderr を応答の ID で探す。
   4. 時間で消したいエラーのトーストには `durationMs` を指定する。エラーのトーストが消えることに頼る E2E を直す。
5. **B: テンプレート（任意）**。`git diff --stat v15.1.0 v16.0.0 -- apps/admin-template` で差分を確かめ、機能ごとにサーバー・画面・`src-tauri`・`messages/{ja,en}.json` を一組で取り込む。
   - `banto-serve` の設定の確認（#1333）を取り込むなら、**先に**起動の設定（unit、compose、env ファイル、起動スクリプト）の `PORT`・`BANTO_BIND`・`BANTO_VIEWER_PUBLIC` を直す。
   - ごみ箱（#1361）や添付のコードを取り込むなら、`0026_trash.sql`（参加の組は `0011_trash.sql`）も入れる。取り込むと `items` の削除はごみ箱に入り、30 日を過ぎた行は自動で完全に消える。
   - `0025_quotes.sql` は見積の作例の表。作例を使わないなら入れず、`[scaffold:line-items]` の区画も取り込まない。
   - パスワード変更の強制やセッションの操作をデスクトップ版でも使うなら、`src-tauri/src/lib.rs` の対応する部分も取り込む（[下流の追従メモ](downstream-notes.md#v1600)）。
6. **本番の切り替え（必須）**。先に、検証用の写しで新版を起動して確かめておく（migration は起動時に自動で適用される）。本番は次の順で行う。
   1. 本番の DB と添付に書き込むものを**全部止める**（`banto-serve`、デスクトップ版、同じ DB を使うほかのサーバーやスクリプト）。
   2. 止めたまま、**最終バックアップ**を取る。DB と添付のフォルダーを、同じ時点の一組として保存する（取り方は [4 節](#4-db設定配布資産の移行)）。止める前に取ったものを使うと、取ってから止めるまでの書き込みが、戻したときに失われる。
   3. 旧版は起動し直さずに、新版を起動する。起動し直して使ったときは、1 からやり直す。
7. **確認（必須）**。`pnpm check`・`pnpm test`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。ログインとユーザー管理の一覧が動くこと、エラーのトーストが閉じるまで残ること。取り込んだ機能は実際に操作する（ごみ箱なら削除して戻す、無効化ならその人がログインできないこと）。取り込んだ範囲を同期記録に残す。

**旧版へ戻すとき**: migration を適用した DB は、旧版で開けない。手順 6 の最終バックアップ（DB と添付の一組）と旧版のバイナリに戻す。更新後の書き込みは失われる。**アカウントとトークンの状態もバックアップの時点に戻る**ので、制限を付け直すまで外から使えないようにする。

1. **先に外から届かないようにする**（控えた後に状態が変わらないように）。`banto-serve` は新版のまま `BANTO_BIND=127.0.0.1` で起動し直し、リバースプロキシからの転送も止める。デスクトップ版は LAN への公開を切り、ネットワークから切り離す（公開の設定も DB と一緒に戻り、旧版の起動と同時に公開され得るので、手順 5 まで切り離したままにする）。
2. 管理者だけが使える状態で、今の状態を控える: 無効な人、パスワードの変更を求めている人、更新後に行った操作（パスワードの変更・再設定、ロールの変更、ユーザーの削除、機械用トークンの失効、ログインの必須や閲覧公開の設定の変更）。監査ログの CSV も書き出す。控えたら、全部のサーバーとアプリを止める。新版が動かず控えられないときは、更新後に変えたものが分かるまで再開しない。
3. DB と添付を復元し、手順 1 の届かない設定のまま旧版を起動する。
4. 控えと照らして制限を付け直す。旧版には無効化と変更の強制が無いので、無効だった人は、パスワードを本人の知らないものに再設定するか、削除する。変更を求めていた人も再設定し、新しいパスワードは本人にだけ渡す。更新後に変えたパスワード・ロール・設定、削除した人、失効させた機械用トークンも、もう一度同じ状態にする。
5. 止めた人がログインできず、失効させたトークンで読めないことを確かめてから、外からの接続を戻す。旧版で同じ制限にできないものが残るなら、別の手段（ネットワークで断つなど）で止めるまで再開しない。

### 例 32: v16.0.0 → v17.0.0（検証の理由の通知と、コメント・まとめて編集など）

版の内容と型の一覧は [CHANGELOG 17.0.0](../CHANGELOG.md#1700---2027-01-02) の冒頭。**必須**は 1〜3・5、**任意**は 4。

1. **A: 依存（必須）**。`@banto/*` と `banto-*` の参照を `v17.0.0` に揃え、ロックファイルを更新する。`@banto/theme`・`@banto/ui`・`@banto/forms` は必ず一緒に上げる。`libsqlite3-sys` を直接指定しているなら 0.40 に揃える。
   タグを上げても、自分のロックファイルにある**間接の依存は古いまま残る**ので、当てはまるものを上げる。
   - `zbus`（RUSTSEC-2026-0752）: 自分の `Cargo.lock` に `zbus` があるアプリだけ（Linux のデスクトップ版が使う。サーバーだけのアプリには無い）。`cargo update -p zbus --precise 5.19.3`。
   - `minimatch`（GHSA-p9q2-3w37-w9wr）: 自分の `pnpm-lock.yaml` に 11.0.0〜11.0.24 があるアプリ（ESLint などの開発の道具が使う。`pnpm why -r minimatch` で確かめる）。`pnpm update -r minimatch --depth Infinity`。
2. **A: 追従（当てはまるアプリは必須）**。
   1. `ProviderError.message` を `validation failed` と比べている所を、`body.kind === 'validation'` に直す。
   2. `Required<ChartMessages>`・`Required<AttachmentsMessages>` を返す所（テンプレートでは `src/lib/banto/chartMessages.ts`・`attachmentsMessages.ts`）と `messages/{ja,en}.json` に、増えたキーを足す。
3. **試験と基準画像（当てはまるアプリは必須）**。添付のボタンを名前の完全一致で探す所、`disabled` を見る所（`aria-disabled="true"` に）、ドックのボタンを `✕` などの文字で探す所を直す。縦積みの入力欄・ドックが写る基準画像を作り直す。
4. **B: テンプレート（任意）**。`git diff --stat v16.0.0 v17.0.0 -- apps/admin-template` で差分を確かめ、機能ごとにサーバー・画面・`src-tauri`・`messages/{ja,en}.json` を一組で取り込む。
   - **検索の表記ゆれ（#1357）**: サーバーの `folded_text_column`、画面の列の `searchFold`、デモの `foldedFields` を、同じ列に揃えて付ける。SQLite のプールを自分で作っているアプリ（`banto_storage::sqlite::connect`・`Db::connect_sqlite` を通らない）は、先に `.after_connect(|conn, _meta| Box::pin(banto_storage::sqlite::register_search_functions(conn)))` を足す。
   - **コメント（#1365）**: migration（標準の組は `0027_record_comments.sql`、参加の組は `0012_record_comments.sql`。SQLite・PostgreSQL）も入れる。番号が自分の migration と重なるときは、自分の最大の次に変える（[4 節](#4-db設定配布資産の移行)）。`items` 以外に付ける手順は[レシピ](recipes/add-comment-target.md)。
   - **まとめて編集（#1362）**: 自分のリソースへの足し方と、監査の行数の注意は[下流の追従メモ](downstream-notes.md#v1700)。
   - **削除の確認の文言（#1361）**: `resource.deleteConfirm`・`resource.deleteConfirmUnsaved` を画面で上書きしているなら、`resource.deleteConfirmRecord`・`resource.deleteConfirmUnsavedRecord` で入れ直す。
5. **確認（必須）**。`pnpm check`・`pnpm test`・`pnpm build`・`pnpm verify:architecture`・`cargo test`。検証で断られる操作で、通知に理由が出ること。取り込んだ機能は実際に操作する。取り込んだ範囲を同期記録に残す。

**本番の切り替え**: migration を足さないなら、依存とコードの入れ替えだけで済み、戻すときも依存とコードを戻せばよい。コメントの migration を足すなら、次の順で行う。

1. 本番の DB と添付の**写し**を、本番から切り離した場所に置き、そこで新版を起動して移行と動きを確かめる。
2. 本番の DB と添付に書き込むものを全部止め、止めたまま**最終バックアップ**（DB と添付のフォルダーを同じ時点の一組で）を取る。
3. 利用者が使えない状態のまま新版を起動し、ログイン・一覧・取り込んだ機能を確かめる。よければ業務を再開する。

**旧版へ戻すとき**: migration を適用した DB は旧版で開けないので、戻すには最終バックアップの復元が要る。**業務を再開する前か後かで、手順を分ける。**

- **業務を再開する前**（手順 3 で問題が見つかった）: 新版を止め、最終バックアップ（DB と添付の一組）と旧版のバイナリに戻す。失われるのは確認のための書き込みだけ。
- **業務を再開した後**: **そのまま復元しない。** 更新後の書き込みが、コメントだけでなく、レコードの変更・添付・監査ログ・アカウントの状態まで全部消える。
  1. 書き込むものをもう一度全部止める。
  2. **今の新版の DB と添付を、一組で別の場所に保全する**（最終バックアップにも、この写しにも上書きしない）。
  3. 保全した写しを切り離した場所の新版で開き、更新後に増えた・変わったもの（レコード、添付、監査ログ、ユーザー・ロール・パスワード・無効化・機械用トークン・設定）を洗い出す。
  4. 方針を決める。新版のまま直せるなら、直して進める。戻すなら、洗い出した差分をどう入れ直すか、何を諦めるかを、業務の担当者と決めてから復元する。
  5. 復元したら、外から届かない状態で旧版を起動し、アカウントの制限を付け直してから再開する（進め方は[例 31](#例-31-v1510--v1600アカウントの無効化ごみ箱などと既定の動きの変更)の「旧版へ戻すとき」。無効化と変更の強制は v16.0.0 にもあるので、同じ機能で付け直せる）。

### 例 33: v17.0.0 → v17.0.1（画面ごとの題名と読み上げ）

1. **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を公開済みの `v17.0.1` タグに揃え、消費側のロックファイルを更新する。共通パッケージとクレートのコードは v17.0.0 と同じ。
2. **B（テンプレートのコピー）**。画面の移動が読み上げられない不具合はテンプレート側にある。取り込むファイルは [CHANGELOG 17.0.1](../CHANGELOG.md#1701---2027-01-02) の B。ナビの件数（#1366）を使っていないアプリは、`CountLinkAnnouncer.svelte` から後は要らない。`documentTitle.ts` は `displayLanguage.ts` の `withUsualLanguage`、`startupGate.ts` の `isStartupDeferral`、`loginBrand.ts` を使うので、古いコピーでは先にそれらがあるかを確かめる。自分で `<title>` を持つ画面は `OWN_TITLE` に足す。
3. **C（DB・設定）**。変更なし。
4. `pnpm check`・`pnpm test`・`pnpm build` を実行する。e2e の `getByText('商品')` のような部分一致が、読み上げの領域（`#svelte-announcer`）の画面名にも当たって 2 件になったら、`main` の中に絞るか `exact` にする。画面名の違う画面へ 2 回以上移って、タブの題名が変わることを確かめる（画面名が同じ画面どうし、たとえば設定の中のページや一覧とレポートの間では変わらず、読まれない）。

### 例 34: v17.0.1 → v17.1.0（Svelte の最低版と、帳票の余白など）

1. **先に Svelte を上げる**。`@banto/*` を使うアプリは、今のタグのまま `svelte` を 5.62 以降に上げ、`svelte-check`・`prettier-plugin-svelte`・`eslint-plugin-svelte` を宣言タグ（`{const …}`）が読める版にして、`pnpm check` と `pnpm build` を通す。上げられない間は `v17.0.1` に留まる。Rust のクレートだけを使うアプリは、この手順は要らない。
2. **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を `v17.1.0` に揃え、ロックファイルを更新する。自作の `UiSettingsProvider` が `set` の第 3 引数を狭い型で受けているなら、`keepalive?: boolean` を足す。provider を包んでいる所は、引数をそのまま渡す。
3. **B（テンプレートのコピー）**。取り込むファイルは [CHANGELOG 17.1.0](../CHANGELOG.md#1710---2027-01-02) の各項の「B」。
   - 読み込みの失敗の二重表示の直しのうち、`ResourceClientGrid.svelte` と `dashboardData.svelte.ts` は `createListResource` の `notify` を使うので、手順 2 の後に取り込む。
   - 題名の区別（#1528）は、v17.0.1 の `documentTitle.ts`（[例 33](#例-33-v1700--v1701画面ごとの題名と読み上げ)）が入っていることが前提。
   - `fw-elev-hooks.nsh` は UTF-8 の BOM を残す。アプリの名前や許可の名前を変えているコピーは、自分の値を保つ。
4. **C（DB・設定）**。変更なし。`v17.0.1` へ戻すときも、DB の作業は要らない（テンプレートを取り込んでいれば、そのファイルも一緒に戻す）。
5. `pnpm check`・`pnpm test`・`pnpm build` を実行する。帳票を使うアプリは、印刷の見本で改行・改ページとページ数を見る。今までの余白に戻す CSS は CHANGELOG の #1538 の項にある。インストーラーを配るアプリは、次に作ったものを試験用の Windows で上書きし、ファイアウォールの許可が残ることを確かめる。
