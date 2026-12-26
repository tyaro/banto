# AGENTS.md — {{APP_TITLE}} で作業する AI エージェント向けの道案内

> English: [AGENTS.en.md](AGENTS.app.en.md)

> **【要書き換え】このアプリの説明（誰の、どの業務に使うか。1〜2 行）:** {{APP_DESCRIPTION}}

このアプリは、業務アプリのテンプレート banto をコピーして作った（Tauri デスクトップと LAN ブラウザ配信で
同じ画面・業務処理が動く。Rust（axum + sqlx）と SvelteKit（Svelte 5 runes）のモノレポ）。
アプリのコードは `apps/admin-template/`（画面は `src/`、業務処理は `core/`、デスクトップは `src-tauri/`）にある。

このファイルは索引。アプリ固有の決まりは、下の「このアプリの決まり」に書き足す。

## このアプリの決まり

**【要書き換え】** 業務の用語、触ってはいけない所、リリースの手順などを書く（無ければこの節を消す）。

## タスク別の入り口

- **リソース（一覧と編集の画面）を足す** → [add-resource](../../docs/recipes/add-resource.md)。
  定型コードは `pnpm banto add resource <name>` が Rust 側まで生成する。
- **ロール・権限** → [add-role](../../docs/recipes/add-role.md)（段を足す）/
  [add-permission](../../docs/recipes/add-permission.md)（ユーザーへ個別に付ける）。
- **使わないオプション資産を外す** →
  [remove-optional-assets](../../docs/recipes/remove-optional-assets.md)（`pnpm scaffold`。`--dry-run` あり）。
- **通知などの部品を組み込む** → [docs/recipes/](../../docs/recipes/)（[notifications](../../docs/recipes/notifications.md) ほか）。
- **LAN 配信・TLS・PWA** → [lan-access](../../docs/recipes/lan-access.md)。
- **DB とバックアップ** → [database-backup](../../docs/recipes/database-backup.md)。
- **画面の文言を変える** → `apps/admin-template/messages/{ja,en}.json`。管理者が再ビルドせずに
  上書きする仕組みは [message-overrides](../../docs/recipes/message-overrides.md)。
- **banto の新しい版を取り込む** → [upgrading](../../docs/upgrading.md)（基準の版の記録も同じ文書）。
- **全体の構成** → [architecture-overview](../../docs/architecture-overview.md)。

## 守る不変条件

理由と詳細は [conventions](../../docs/conventions.md)（banto 本体の文書。下の「従わなくてよいもの」に注意）。

1. 書き換える操作は **REST と Tauri の両経路で同じ認可と同じ監査**を通す。新しい口は
   `scripts/verify-architecture.mjs` の分類にも足す（足さないと検査が落ちる）。
2. **サービス層は tauri / axum / RBAC / HTTP を知らない**。認可と監査は配線の層で付ける。
3. **監査の detail とログに秘密（パスワード・トークン・鍵）を入れない**。
4. **ファイルパスにユーザー入力を使わない**。
5. **SQL の列名はホワイトリスト（`ColumnMap`）経由だけ**。値は bind する。
6. 画面の色・寸法は `--banto-*` トークンを使う。
7. UI の文言はキー経由で持つ。ただし `apps/admin-template/package.json` が `banto.i18n = "raw"`
   （display プリセット）なら直書きでよい。

## banto 本体だけの決まり（このアプリでは従わなくてよい）

`docs/` の多くは banto 本体を保守する人向けで、次はこのアプリの作業には適用しない。

- 「依存を足さない」。このアプリに依存を足すかはアプリの判断
  （ただし `packages/` の部品の依存は `pnpm verify:architecture` が検査する）。
- roadmap の計画と司令塔の進め方、`changelog.d/` の断片、`docs/design/`・`docs/reviews/` の寿命の
  ルール、下流の追従メモ。

`docs/` の記述とこのファイルが食い違うときは、このファイルを優先する。

## 共通部品（packages/・crates/）

`packages/` と `crates/` は banto の共通部品。直接直すと、上流の新版を取り込むときに手で突き合わせる
ことになる。アプリ固有の処理は `apps/admin-template/` に書く。直すしかないときは、直した所を記録する
（[upgrading](../../docs/upgrading.md) の同期記録）。

## ビルドと検証

```bash
pnpm install                 # 最初と、依存を変えたあと
pnpm lint
pnpm format:check
pnpm verify:architecture     # 上の不変条件の機械検査
pnpm check                   # 型検査
pnpm test
pnpm build
cargo test
pnpm e2e                     # Playwright のスモーク（ブラウザの用意が要る）
pnpm check:doc-links         # 文書を変えたとき
pnpm --filter {{APP_PACKAGE}} dev         # ブラウザで画面を開く
pnpm --filter {{APP_PACKAGE}} tauri dev   # デスクトップで動かす
```

`src-tauri` を変えたら、コンパイルできる環境で `cargo check` まで確かめる（できなければ報告に書く）。

## 完了報告

- 何を変えたか
- REST / Tauri の両経路と、拒否される場合を確かめたか（書き換える操作を触ったとき）
- 追加・更新したテスト
- 実行した検証コマンドと結果
- 実行できなかった検証
