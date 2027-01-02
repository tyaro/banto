# Banto（番頭）

**Banto（番頭）は、PC1台から始めて、必要に応じてLAN内へ共有できる業務アプリ開発テンプレートです。**

データ一覧・入力フォーム・認証・権限管理・監査ログなど、業務アプリの共通部分を用意しています。
テンプレートをコピーし、同梱のサンプルを自分の業務に合わせて変更して使います。
Tauri v2・SvelteKit・Rustで構成し、デスクトップとLANブラウザで同じ画面・業務処理を利用できます。
DBはSQLiteを標準とし、PostgreSQLにも対応しています。

名称は、江戸時代の商家で主人に代わって店を切り盛りした「番頭」に由来。技術構成の詳細は
[構成](#構成)、機能の一覧は [主な機能](#主な機能)。

![Banto データグリッド（商品一覧・仮想スクロール / 絞り込み / インライン編集）](docs/assets/items-grid.png)

**ライブデモ: [tyaro.github.io/banto](https://tyaro.github.io/banto/)** — ブラウザ単体の
デモモード（InMemory・バックエンド不要）。**admin / admin** でログインできる（デモ専用の固定
アカウント）。

<details>
<summary>その他のスクリーンショット（ダッシュボード・テーマ）</summary>

デスクトップ（Tauri）と LAN ブラウザ配信の両方で動く管理画面。1万件のデモデータで、
仮想スクロールのデータグリッド・スキーマ駆動フォーム・各種チャート（折れ線 / 棒 / 円 /
散布 / ヒートマップ / ゲージ / レーダー ほか）・ドッキングレイアウト・明暗テーマ
（standard / glass プリセット）を同梱している。

**ダッシュボード（ライト / standard）**

![Banto ダッシュボード（ライトテーマ）](docs/assets/dashboard-light.png)

**ダッシュボード（ダーク / glass プリセット）**

![Banto ダッシュボード（ダークテーマ・glass）](docs/assets/dashboard-dark.png)

</details>

- English summary: [README.en.md](README.en.md)
- ライセンス: [MIT](LICENSE)。npm スコープ `@banto/*` / Rust クレート `banto-*`
- 変更履歴: [CHANGELOG.md](CHANGELOG.md)

## 対象読者 / 非対象

Banto は業務アプリに絞ったテンプレートで、汎用の管理画面ジェネレータではない。
最初の1画面で「自分向きか」を判断できるよう、正直に開示する。

| 向いている人                                                                                                                                                                | 向いていない人                                                                                                                     |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| **PC1台のローカルアプリから始めたい**人。ログイン無しの小さなアプリで始めて、育ったらログイン運用や LAN 内の共有へ進める（[no-login-app.md](docs/recipes/no-login-app.md)） | 公開インターネット向けを主目的にする人（標準は信頼できる LAN 内の HTTP 配信。外部公開は TLS 終端プロキシの前提と運用ルールが付く） |
| **デスクトップと LAN ブラウザの両方**で同じ画面を使いたい業務系（現場端末はデスクトップ、事務所はブラウザ）                                                                 | React / Electron の人材・エコシステムに乗りたい人                                                                                  |
| 認証・RBAC（admin / editor / viewer）・監査ログ付きの管理画面を**最初から**欲しい人。Tauri v2 + SvelteKit + Rust の構成で AI 併走で量産したい人                             | 大規模スケール（分散DB・シャーディング等）が最初から前提の人（PostgreSQL 単体には V2 で対応済み）                                  |

**運用上の前提**:

- LAN 配信は標準 HTTP。TLS はリバースプロキシ終端で対応する
  （[ADR-0003](docs/adr/0003-tls-via-reverse-proxy.md)、手順は [docs/recipes/lan-access.md](docs/recipes/lan-access.md)）。
- DB は既定でローカル SQLite。V2 で PostgreSQL にもアプリ全体で対応した
  （`BANTO_DB` を `postgres://` にすると切替。PostgreSQL のバックアップは別途設定が必要。
  [docs/recipes/database-backup.md](docs/recipes/database-backup.md)）。

**言語**: UI は英語と日本語に対応し、設定画面で切り替えられる（詳細は「主な機能」の i18n 項）。

## まず試す: ブラウザデモ（InMemory）

前提: Node 26+ / pnpm 10+。以下はブラウザ単体の**デモモード**で、データはメモリ上
（再読み込みで消える）、`admin / admin` はデモ専用の固定アカウント。

```sh
git clone https://github.com/tyaro/banto.git my-app
cd my-app
pnpm install
pnpm dev        # http://localhost:1420 （ブラウザ単体デモ、admin / admin でログイン）
```

DB（SQLite）に保存される本来の形で動かすには、Rust を入れてデスクトップアプリとして起動する
（`pnpm --filter admin-template tauri dev`。新しい DB はアカウントなし・ログインなしで開く。手順は
[開発](#開発) / [docs/recipes/windows-setup.md](docs/recipes/windows-setup.md)）。

動いたら、まず見るべき中心の3ファイルはこれ（スキーマ定義・テーブル・サービス層）:

1. `apps/admin-template/src/lib/banto/resources/items.ts` — リソース定義とスキーマ
2. `apps/admin-template/core/migrations-sqlite/0001_items.sql` — テーブル定義
   （PostgreSQL 版は `migrations-postgres/0001_items.sql`）
3. `apps/admin-template/core/src/items.rs` — サービス層（CRUD）

**新しい CRUD リソース**は、この3ファイルを手で写すところから始めず、生成器
`pnpm banto add resource <name>` で足す（両経路（REST/Tauri）・認可のテスト・ページ・ナビまで書く。
[3. 業務画面・処理を実装する](#3-業務画面処理を実装するitems-の差し替え)）。自分のアプリを作り始める順序は次節
[テンプレートから自分のアプリを作る](#テンプレートから自分のアプリを作る)。

## テンプレートから自分のアプリを作る

Banto は**コピーして使う**前提のテンプレート（[docs/template-scope.md §1](docs/template-scope.md)）。
作り始める順序は **コピー → リネーム → プリセット選択（オプション資産の削除）→ 業務画面・処理の
実装（`items` の差し替え）→ 配信設定**。各段の要点とコマンドだけをここに置き、全量は
`docs/recipes/` の各レシピにある。

### 1. コピーとリネーム

リポジトリをコピー（GitHub の「Use this template」、または `git clone` 後に
`rm -rf .git && git init`、続けて最初のコミット）し、リネームスクリプトで名称・識別子を一括書き換えする:

```sh
node scripts/rename.mjs \
  --name my-app \
  --title "My App" \
  --identifier com.example.myapp \
  --repo https://github.com/me/my-app   # 省略可
# --dry-run を付けると書き換え内容の事前確認のみ
pnpm install   # ワークスペース名変更の反映
```

書き換える箇所の全量（`package.json`・`tauri.conf.json`・表示文言・OS keyring のサービス名・
Web マニフェスト等）、スクリプトが**やらない**こと（アイコン・LICENSE・visual スナップショット）、
**リネームしてはいけない** `X-Banto-Client` CSRF ヘッダの注意は
[docs/recipes/rename.md](docs/recipes/rename.md)。

### 2. プリセットを選ぶ（オプション資産の削除）

実装に入る前に、残す構成を決める。「同梱するが削除できる」ことが保証されたオプション資産
（[docs/template-scope.md §3](docs/template-scope.md)）は、`pnpm scaffold` のプリセットで
まとめて外す。`display` は `items` デモとダッシュボードも消すので、次の「実装」より先に
選んでおく方が自然:

```sh
pnpm scaffold --preset <preset>   # minimal | standard | full | display
pnpm install                      # 外れた依存の反映
# --interactive で資産ごとに対話選択、--dry-run で変更内容の確認のみ
```

| プリセット | 残すもの                                                                                                                                                                                           |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `minimal`  | コアのみ（charts / dock / Glass / コマンドパレット / 添付 / 帳票 / ツリーを外す）                                                                                                                  |
| `standard` | ダッシュボード体験（charts / dock / Glass / コマンドパレット）を残し、添付 / 帳票 / ツリーを外す                                                                                                   |
| `full`     | 何も外さない（出荷状態）                                                                                                                                                                           |
| `display`  | 表示専用アプリ向け。`minimal` に加えて `items` 一式・users/audit-log/ごみ箱の**画面**・`/dashboard` を外し、`/monitor` と閲覧公開・キオスク・`banto.i18n = "raw"` の既定を**足す**唯一のプリセット |

資産ごとの手動手順（scaffold が触らない `src-tauri` 側のポップアウト配線・システムメトリクス
`sysinfo` を含む）と `--preset display` の詳細（外れるもの・初回起動の既定・セキュリティ注意）は
[docs/recipes/remove-optional-assets.md](docs/recipes/remove-optional-assets.md)。

### 3. 業務画面・処理を実装する（`items` の差し替え）

サンプルの `items`（商品）は一覧・詳細・新規作成・CSV インポート/エクスポート・ダッシュボード集計を
貫通させたお手本。自分のリソースは、生成器で足すのが入口:

```sh
pnpm banto add resource orders                       # 必須の name だけのリソース
pnpm banto add resource orders --fields orders.json  # フィールド定義（JSON）を渡す
pnpm banto add resource orders --dry-run             # 何を書くかだけを出す（何も書かない）
```

- **作るもの**: マイグレーション（SQLite / PostgreSQL）、サービス層、REST と Tauri コマンド
  （認可の拒否を含むテスト付き）、両経路の検査への登録、リソース定義とルート 3 本（ナビ・一覧・詳細・新規）、
  メッセージ（ja/en）。
- **作らないもの**: CSV の取込、一括削除、ブラウザデモ（InMemory）のデータ、ダッシュボードのパネル、E2E。
- 生成物は普通のコードで、再生成はしない。生成後に文言などを手で直し、`cargo test`・`pnpm check`・
  `pnpm verify:architecture` で確かめる。

リソースのページは動的ルートによる自動生成ではなく、**`items` と同じ形のコード（定義 1 つとルート 3 本）を
アプリが持つ**のがこのテンプレートの正式な方式（2026-07-18 決定）。
**フィールド定義の書式、生成器を使わない場合の手順（`items` を手本にする 9 ステップ）、生成後に
手を入れる所、`items` の削除、層別の関与ファイル全量、`sqlx::migrate!` を同一 DB で2クレート以上
使えない注意は [docs/recipes/add-resource.md](docs/recipes/add-resource.md)**（チェックリスト形式。
AI に委譲するときはレシピをそのまま指示に使える）。
`display` プリセットで `items` を外した場合の読み替えは
[docs/recipes/remove-optional-assets.md](docs/recipes/remove-optional-assets.md#--preset-display表示専用アプリ)。

### 4. 配信設定（LAN 内への共有）

PC1台で使う間は何も設定しない（組み込み Web サーバは既定で無効）。他端末のブラウザから
同じ画面を使いたくなったら、設定画面から LAN アクセスを有効化する。手順と注意は後述の
[LANアクセス（組み込みWebサーバ）](#lanアクセス組み込みwebサーバ)、表示専用アプリ向けの
ログイン無し閲覧公開は [docs/recipes/lan-access.md](docs/recipes/lan-access.md)。
Windows のデスクトップ版をビルドして利用者に配る・更新する手順は
[docs/recipes/desktop-distribution.md](docs/recipes/desktop-distribution.md)。

> **注: §2 で `display` プリセットを選んだ場合**は、初回起動から LAN 待ち受け（`0.0.0.0`）と
> ログイン無しの閲覧公開が有効になる（`FIRST_BOOT_SETTINGS` のシード。
> [詳細](docs/recipes/remove-optional-assets.md#--preset-display表示専用アプリ)）。PC1台専用で
> 使うなら、初回起動の前に `apps/admin-template/core/src/first_boot.rs` の
> `FIRST_BOOT_SETTINGS` で **`server.enabled` を `"false"` にする**（または `server.*` の
> 3 行を消す）。`server.viewer_public` だけを `"false"` にして `server.enabled` を残すと、
> シードされる `auth.disabled=true` との組み合わせ（認証無効 + LAN 有効 + 閲覧公開 OFF）が
> 設定画面では拒否される唯一の組み合わせになるので避ける。初回起動後なら、設定 →
> 「サーバ・接続」→「LANアクセス（組み込みWebサーバ）」を OFF にして「保存して適用」すれば
> 戻せる。

### 5. 別リポジトリから git 依存として消費する場合

§1〜4 は「banto 自体をコピー/フォークして1リポジトリ内で使い続ける」手順。別リポジトリ
（例: 社内の案件アプリ）がコピーせずに `@banto/*`/`banto-*` を git 依存として参照する構成も
取れる。記法は [docs/publishing.md](docs/publishing.md)、追加で必要になる作業（`workspace:*`
→ git 依存、`path` → git タグ依存、`[workspace.package].repository`、Vite `optimizeDeps.exclude`
の移植、e2e の移植等）は
[docs/recipes/consume-as-git-dependency.md](docs/recipes/consume-as-git-dependency.md)。

### 6. 新しい版への更新

依存タグの上げ方、コピーしたテンプレート部分の取り込み、DB 移行、基準版の記録は
[docs/upgrading.md](docs/upgrading.md)。**依存タグを上げるだけではコピー済みのテンプレートは
更新されない。**

## 目的別の入口

やりたいことから、読む文書を引く表。手順の「正」は各リンク先にあり、README は要点だけを持つ。

| やりたいこと                                                                                           | 読む文書                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| テンプレートをコピーして自分のアプリにする（リネーム → プリセット選択 → 実装 → 配信）                  | 前節 [テンプレートから自分のアプリを作る](#テンプレートから自分のアプリを作る)                                                                                                                                                                                                                                                                                                                                                 |
| 名称・識別子をリネームする                                                                             | [docs/recipes/rename.md](docs/recipes/rename.md)                                                                                                                                                                                                                                                                                                                                                                               |
| CRUD リソースを追加する / デモの `items` を差し替える                                                  | [docs/recipes/add-resource.md](docs/recipes/add-resource.md)                                                                                                                                                                                                                                                                                                                                                                   |
| 親と明細（受注と受注明細など）を 1 画面で入力して 1 回で保存する                                       | [docs/recipes/line-items.md](docs/recipes/line-items.md)                                                                                                                                                                                                                                                                                                                                                                       |
| ダッシュボードにウィジェット・KPI を足す / 期間で絞る                                                  | [docs/recipes/dashboard-widgets.md](docs/recipes/dashboard-widgets.md)                                                                                                                                                                                                                                                                                                                                                         |
| ナビの項目に、期限切れ・承認待ちなどの件数を出す                                                       | [docs/recipes/nav-count.md](docs/recipes/nav-count.md)                                                                                                                                                                                                                                                                                                                                                                         |
| 1 件の単票と一覧を印刷する（`@banto/report`）                                                          | [docs/recipes/print-reports.md](docs/recipes/print-reports.md)                                                                                                                                                                                                                                                                                                                                                                 |
| 下書き → 申請 → 承認／差し戻しと、状態ごとの編集の制限を作る                                           | [docs/recipes/approval-workflow.md](docs/recipes/approval-workflow.md)                                                                                                                                                                                                                                                                                                                                                         |
| 不要なオプション資産（dock/charts/添付/帳票/ツリー等）を外す                                           | [docs/recipes/remove-optional-assets.md](docs/recipes/remove-optional-assets.md)（`pnpm scaffold --preset`）                                                                                                                                                                                                                                                                                                                   |
| 表示専用アプリ（カンバン / 常設ダッシュボード / 展示デモ）を作る                                       | 同上の [`--preset display`](docs/recipes/remove-optional-assets.md#--preset-display表示専用アプリ)                                                                                                                                                                                                                                                                                                                             |
| ログイン無しの小さなアプリとして始める                                                                 | [docs/recipes/no-login-app.md](docs/recipes/no-login-app.md)                                                                                                                                                                                                                                                                                                                                                                   |
| RBAC ロールを足す                                                                                      | [docs/recipes/add-role.md](docs/recipes/add-role.md)                                                                                                                                                                                                                                                                                                                                                                           |
| 添付先のリソースを増やす（`items` 以外のレコードにファイルを付ける。upload・読み取り・削除の親の判定） | [docs/recipes/add-attachment-target.md](docs/recipes/add-attachment-target.md)                                                                                                                                                                                                                                                                                                                                                 |
| コメントを付けるリソースを増やす（`items` 以外のレコードに経過メモを付ける）                           | [docs/recipes/add-comment-target.md](docs/recipes/add-comment-target.md)                                                                                                                                                                                                                                                                                                                                                       |
| ユーザーへ個別の権限を足す（ロールの段では表せない許可）                                               | [docs/recipes/add-permission.md](docs/recipes/add-permission.md)                                                                                                                                                                                                                                                                                                                                                               |
| 固定 IP の端末を自動復帰させる / 機械の API 連携 / ガントの選択 / 監査 CSV / 添付の共有                | [利用方法と制限](docs/recipes/v15-features.md)                                                                                                                                                                                                                                                                                                                                                                                 |
| LAN の他端末に配信する / 閲覧公開 / TLS / PWA                                                          | [docs/recipes/lan-access.md](docs/recipes/lan-access.md)                                                                                                                                                                                                                                                                                                                                                                       |
| `banto-serve` を社内の PC やサーバーで動かし続ける（常駐・停止と更新・定期バックアップ・見張り）       | [docs/recipes/server-operations.md](docs/recipes/server-operations.md)                                                                                                                                                                                                                                                                                                                                                         |
| DB の切り替え（SQLite / PostgreSQL）・バックアップ                                                     | [docs/recipes/database-backup.md](docs/recipes/database-backup.md)                                                                                                                                                                                                                                                                                                                                                             |
| 画面の中で PDF を表示する（認証つきの API から読んでダイアログで開く。worker・CMap の配り方と CSP）    | [docs/recipes/pdf-viewer.md](docs/recipes/pdf-viewer.md)                                                                                                                                                                                                                                                                                                                                                                       |
| 利用者をほかのアプリと共有する「参加のアプリ」に切り替える                                             | [docs/recipes/join-shared-identity.md](docs/recipes/join-shared-identity.md)                                                                                                                                                                                                                                                                                                                                                   |
| スキャナ入力 / 通知トースト / ツリービュー / 画像の取り込み / タッチ端末の画面内キーを組み込む         | [docs/recipes/scan-wedge.md](docs/recipes/scan-wedge.md) / [notifications.md](docs/recipes/notifications.md) / [tree-svelte.md](docs/recipes/tree-svelte.md) / [three-pane-screen.md](docs/recipes/three-pane-screen.md) / [three-pane-dock.md](docs/recipes/three-pane-dock.md) / [image-assets.md](docs/recipes/image-assets.md) / [touch-keys.md](docs/recipes/touch-keys.md)（タッチ端末の画面内テンキー・文字キーボード） |
| Tauri で dock のパネルを OS の別ウィンドウへ出す（位置と大きさを覚える）                               | [docs/recipes/panel-windows.md](docs/recipes/panel-windows.md)                                                                                                                                                                                                                                                                                                                                                                 |
| Tauri のアプリを、窓を閉じてもトレイに常駐させる（終了は確認つき）                                     | [docs/recipes/tray-resident.md](docs/recipes/tray-resident.md)                                                                                                                                                                                                                                                                                                                                                                 |
| 外部の URL を既定のブラウザで開く（scheme を限る。デスクトップとブラウザで同じ呼び出し）               | [docs/recipes/open-external-url.md](docs/recipes/open-external-url.md)                                                                                                                                                                                                                                                                                                                                                         |
| 手元の PDF をアプリの別窓で開く（資料のフォルダの中だけ。デスクトップ版）                              | [docs/recipes/open-local-pdf.md](docs/recipes/open-local-pdf.md)                                                                                                                                                                                                                                                                                                                                                               |
| 設定を下書き → 差分確認 → 反映 → 元に戻す、で扱う                                                      | [docs/recipes/config-draft-publish.md](docs/recipes/config-draft-publish.md)                                                                                                                                                                                                                                                                                                                                                   |
| 現在値など、値そのものを流し続ける配信（SSE）を足す                                                    | [docs/recipes/app-sse-stream.md](docs/recipes/app-sse-stream.md)                                                                                                                                                                                                                                                                                                                                                               |
| 画面の文言を、再ビルドせずに管理者が変えられるようにする                                               | [docs/recipes/message-overrides.md](docs/recipes/message-overrides.md)                                                                                                                                                                                                                                                                                                                                                         |
| control-room の見た目を、下流の監視用の部品に当てる                                                    | [docs/recipes/control-room-downstream.md](docs/recipes/control-room-downstream.md)                                                                                                                                                                                                                                                                                                                                             |
| 別リポジトリから `@banto/*` / `banto-*` を git 依存で使う                                              | [docs/recipes/consume-as-git-dependency.md](docs/recipes/consume-as-git-dependency.md)・[docs/publishing.md](docs/publishing.md)                                                                                                                                                                                                                                                                                               |
| Banto の新しい版を派生アプリに取り込む                                                                 | [docs/upgrading.md](docs/upgrading.md)（リリース案内の雛形: [docs/release-notes-template.md](docs/release-notes-template.md)）                                                                                                                                                                                                                                                                                                 |
| Windows で Tauri デスクトップとして動かす                                                              | [docs/recipes/windows-setup.md](docs/recipes/windows-setup.md)                                                                                                                                                                                                                                                                                                                                                                 |
| 全体構成・レイヤ・フローを一望する                                                                     | [docs/architecture-overview.md](docs/architecture-overview.md) / [docs/architecture-flows.md](docs/architecture-flows.md)                                                                                                                                                                                                                                                                                                      |
| 仕様・ロードマップ・設計判断（テンプレート自体を保守する）                                             | [docs/ui-framework-spec.md](docs/ui-framework-spec.md) / [docs/roadmap.md](docs/roadmap.md) / [docs/adr/](docs/adr/README.md) / [docs/conventions.md](docs/conventions.md)                                                                                                                                                                                                                                                     |

## ドキュメントの2トラック

読者によってドキュメントを2つのトラックに分けている。

- **トラックB（この README と `docs/recipes/`）= アプリ作者向け**: このテンプレートを
  **コピーして自分のアプリを作る人**向け。リネーム・デモ差し替え・オプション削除・
  LAN 配信・各パッケージの組み込みレシピ・セットアップ手順。README は背骨（コピー →
  リネーム → プリセット選択 → 実装 → 配信）と入口に絞り、手順の全量は `docs/recipes/` に置く。
- **トラックA（`docs/` のそれ以外）= 保守者向け**: テンプレート**自体を保守・機能拡張する人**
  向け。不変条件（[docs/conventions.md](docs/conventions.md)）・仕様書・スコープ判定
  ・実装計画・配布規約。AI エージェントの道案内は [AGENTS.md](AGENTS.md) / [CLAUDE.md](CLAUDE.md)。

アップストリームを追わずハードフォークするなら、トラックA（`docs/`・`AGENTS.md`・
`CLAUDE.md`）は不要になれば削除してよい（テンプレートの「すべては削除可能」方針）。

## 主な機能

各機能の実装パッケージは次節「構成」、実装済みマイルストーン（M10〜）の全体像は
[docs/roadmap.md](docs/roadmap.md)、変更履歴は [CHANGELOG.md](CHANGELOG.md)。

- **データグリッド**（`@banto/grid-svelte`）: 仮想スクロール、複数列ソート、列フィルタ、
  列リサイズ/並び替え、**列の表示/非表示**（`ColumnsMenu` の列マネージャー UI +
  `GridColumn.hidden` の既定非表示）、Excel ライクなセル編集・範囲選択・コピー&ペースト、
  クライアント/サーバー両モード、グルーピング+集計。フォームスキーマからの
  **列自動導出**（`columnsFromSchema`、M23 — バリデーション込み。「スキーマを1つ書けば
  一覧とフォームが両方生える」。一覧の列順はフォームの入力順と切り離して `order` で指定できる）。
- **検索の表記ゆれ**: 列ごとに指定すると、クイック検索と「含む」「始まる」で `ｱﾌﾞﾗ`・`あぶら`・`アブラ`、`Ａ１`・`a1` が
  互いに当たる（[指定の仕方と限界](docs/recipes/add-resource.md#検索の表記ゆれを畳む任意issue-1357)。
  大量のデータ向けではない）。
- **スキーマ駆動フォーム**（`@banto/forms`）: 定義オブジェクトから入力 UI・バリデーション・
  状態管理を自動生成。
- **チャート**（`@banto/charts`）: 依存ライブラリなしの SVG フルスクラッチ。折れ線/エリア・
  棒・円/ドーナツ・散布図・スパークラインに加え、複合（棒+折れ線）・レーダー・ヒートマップ・
  ゲージ、SPC 系（ヒストグラム・パレート図・箱ひげ図）、積立エリア（`StackedAreaChart` —
  積立棒は `BarChart` の `stacked`）・ガントチャート（`GanttChart`）の全14種。
- **ドッキングレイアウト**（`@banto/dock-svelte`）: フローティングウィンドウ + 分割・タブ化・
  ドラッグでの再配置・スナップ、レイアウトの JSON 保存/復元。3 ペインの画面を dock に並べる
  `ThreePaneDock`（左右を浮かせる・ドッキングし直す、中央は作り直さない）。
  ワークスペースの最背面に任意の背景を置ける（v10.2.0 から。試作、Issue #1000）: `DockHost` の
  `background` snippet に `@banto/ui` の `<WorkspaceBackground src={画像} dim={0.5} />` を渡す。
  既定は画像なし（テーマの背景色）で、読み込めない画像も背景色になる。背景はクリック・タッチ・
  フォーカスを受け取らない。画像はアプリが用意する（Banto は同梱しない）。見本は
  `/theme-lab/workspace`、使い方は [packages/ui/README.md](packages/ui/README.md#workspacebackgroundv1020-から試作)。
- **refine ライクなコア**（`@banto/admin-core`）: リソース定義、`DataProvider`/`AuthProvider`
  抽象、`createListResource`/`createFormResource` コンポーザブル。バックエンドは Tauri
  `invoke()`（ローカル Rust）を既定に、InMemory/HTTP を差し替え可能。
- **組み込み Web サーバ**（`banto-server`）: 設定でオプトイン有効化すると、同一 LAN 内の
  他端末のブラウザから REST + SSE で同じ画面を利用可能。ログイン無しの**閲覧公開**・
  TLS 終端・PWA インストールは [docs/recipes/lan-access.md](docs/recipes/lan-access.md)。
- **認証・RBAC・ユーザー管理**（M10）: argon2id 資格情報、
  admin/editor/viewer の3ロール、ユーザー管理画面（アカウントの無効化と再有効化、パスワード変更の強制、最終ログインの表示を含む。「ログイン状態を保持」で使い続けている間は日時が変わらない）。REST/Tauri 両経路で同一の権限判定。
  ロールとは別に、ユーザーへ個別に付ける**権限**（`equipment.operate` 型）も持てる。語彙は
  アプリが登録し、テンプレートは何も登録しない（管理画面に欄は出ない）。足し方は
  [docs/recipes/add-permission.md](docs/recipes/add-permission.md)。
- **監査ログ**（M14）+ **設定基盤**（M12、SettingsProvider）+ **自動ログイン/ログイン不要
  モード**（M11）。**新しい DB は、アカウントを作らずログイン無しで起動する**（初回セットアップは
  無い。デスクトップはそのままアプリに入る）。複数人で使うようになったら、ユーザー管理で管理者の
  アカウントを作り、設定 → セキュリティでログイン必須に切り替える。ヘッドレス（`banto-serve`）の
  最初の管理者は `banto-serve create-admin` で作る。手順は
  [docs/recipes/no-login-app.md](docs/recipes/no-login-app.md)。
- **固定ヘッダ/サイドバー + 通知バッジ + ステータス表示**（2026-09）: 本文スクロール中も
  ヘッダと左ペインは画面に固定。サイドバーのナビ項目には「他クライアントの変更」を知らせる
  未確認更新バッジ（`NavItem.badgeResource` を宣言するだけで自リソースにも付く）、ヘッダには
  デモモード/現在ロールのステータスチップが標準で付く。設定画面はカテゴリ（外観・言語/
  アカウント/サーバ・接続/データ管理/セキュリティ）ごとのルート（`/settings/appearance` 等）に
  分割し、カテゴリナビ（≥1024px は左レール、それ未満はタブ）で切り替え。
- **ナビの表示形式（サイドバー / ドック / メニューバー）**: 設定の「外観」で、サイドバーの代わりに画面下の
  ドック（`@banto/ui` の `LauncherBar`）か、ヘッダーに並べるメニューバー（`@banto/ui` の `HeaderNav`）を選べる
  （ユーザーごと。ドックは不透明度のスライダー付き。メニューバーは入りきらない項目が「その他」に移る）。
  ドックかメニューバーを既定にするなら `src/lib/settings.svelte.ts` の `NAV_LAYOUT_DEFAULT` を `'launcher'` /
  `'menubar'` に、選ばせないなら `AppearanceSection.svelte` の「ナビゲーション」カードと `settings.navLayout*`・
  `settings.launcherOpacity*`・`settings.launcherOpaqueNote` のキーを消す（既定のサイドバーのまま）。
  メニューバーだけを選択肢から外すなら、同じファイルの `navLayouts` から `'menubar'` の行と
  `settings.navLayoutMenubar` を消し、`settings.svelte.ts` の `isNavLayout()` からも `'menubar'` を外す
  （保存済みの `'menubar'` が未知の値として `NAV_LAYOUT_DEFAULT` に戻る）。
  ナビの項目はグループにまとめられる。`navigation.ts` の `NavItem.group`（リソースは定義の `nav.group`）に
  `NavGroupKey`（辞書キー。`nav.group.demo` が見本）を付けると、メニューバーではドロップダウン、サイドバーでは
  見出し、ドックでは区切り線になる。新しいグループは `NavGroupKey` の union に足し、名前を `messages/ja.json` と
  `en.json` に書く。`group` を付けなければ従来どおり。管理者専用の項目（`adminOnly`）は `group` を無視する。
- **CSV/Excel 入出力**（M15。取り込みは UTF-8 と Shift_JIS を読む）・**コマンドパレット**（M16、Ctrl+K）・**通知トースト**
  （[docs/recipes/notifications.md](docs/recipes/notifications.md)）。
- **SQLite バックアップ/リストア**（M17）: 設定画面から。保存先は DB ファイルごとの
  `<DBの親フォルダ>/backups/<DBファイル名>/`（#280）。PostgreSQL では下記の別設定を使う。
  バックアップ 1 本に、その時点の添付ファイルも入り、リストアで DB と一緒に戻る（#1162。以前の版で取った
  「添付を含まない」バックアップは DB だけを戻す。DB と同じフォルダにほかの SQLite ファイルがあるときは、
  添付フォルダを共有しているかもしれないのでリストアを断る。添付フォルダにある今の DB の記録に無いファイルは、
  消さずに `attachments.pre-restore-<日時>` へ移す）。
  旧配置からの移行を含む運用は [docs/recipes/database-backup.md](docs/recipes/database-backup.md)。
  リストアできるのは同じ版のアプリで取ったバックアップだけ（migration の履歴を照らす。v8.0.0 より前の版の
  バックアップ・DB は読まない）。起動が止まったときは、アプリを止めてバックアップを
  `<DBの親フォルダ>/backups/<DBファイル名>/restore-pending.sqlite3` に置いて起動すると、検査のうえ適用される
  （[docs/upgrading.md](docs/upgrading.md) 4.2 節）。
- **システム情報カード**（v1.2.0、CPU/メモリは Issue #185 で追加）: 設定画面に admin 専用で
  アプリバージョン・DB 種別・稼働形態・ホスト/プロセスの CPU・メモリ使用率などを表示
  （`GET /api/system/info` / Tauri `system_info`）。
- **対応 DB は SQLite（既定）と PostgreSQL**（V2。`banto-storage` の `Db`/`Dialect` による
  方言吸収 + 方言別マイグレーション）。`BANTO_DB` を `postgres://` URL にすると PostgreSQL
  経路。PostgreSQL のときは添付ファイルの保存先 `BANTO_ATTACHMENTS_DIR` が必須（#208）。
  専用のローカル PostgreSQL では、サーバーで有効にすると管理者が「設定 → データ管理」で
  DB と添付をまとめて保存できる。復元は手動。仕様 §12.1、
  [docs/recipes/database-backup.md](docs/recipes/database-backup.md)。
- **Glass テーマプリセット**（M12）と現代的な UI（M22 ビジュアルリフレッシュ）。
- **ブランドの色を 1 行で変えられる**: 配色は OKLCH の役割ベース（ニュートラル 12 段 + ブランド 1 色 +
  状態 4 色）で、ブランド由来の色（primary・ボタンの塗り・アクセントのグラデーション・フォーカスの輪・
  glass の光・ニュートラルのわずかな色味）は色相 1 つから導く。`apps/admin-template/src/app.css` の
  `@import '@banto/theme/css';` より後に `:root { --banto-brand-hue: 150; }`（0〜360 の色相を**単位なしの数値**で書く。`150deg` と書かない。既定 258 の青）
  と書けば、ライト / ダークとも追従する。ボタンの文字のコントラスト（4.5:1）はどの色相でも保つように
  値を選んである。危険・警告・成功・情報の色は意味が変わらないよう固定。CSS の外にある
  静的な色（`src/app.html` の `theme-color`・`static/manifest.webmanifest` の `theme_color`・アイコン画像）は
  追従しないので手で合わせる。
- **UI の i18n（英語 / 日本語）**: app 層の UI は**英語（一次言語）と日本語**に対応し、設定画面で
  切り替えられる（Paraglide JS 採用・[ADR-0005](docs/adr/0005-i18n-paraglide.md)）。既定の表示
  ロケールは日本語。共有パッケージ（`@banto/*`）は辞書を持たず、可視文言は注入された解決済み
  文字列で受け取る（i18n は app 層のみ、[conventions §13](docs/conventions.md#i18n-messages)）。
  単一言語の display 系アプリ（カンバン・常設ダッシュボード等）は
  `apps/admin-template/package.json` の `banto.i18n` を `"raw"` にすると、この対訳キー方式を
  opt-out して UI 文言を直書きできる（既定 `"keys"`、
  [display-preset-plan.md](docs/design/display-preset-plan.md) D1-c）。
- **オプションの拡張パッケージ**: 帳票/印刷（`@banto/report`、M19）、添付ファイル/画像管理
  （`@banto/attachments`、M20）、バーコード/QR スキャナ入力（`@banto/scan-wedge`、M21）、
  ツリービュー（`@banto/tree-svelte`）、レコードのコメント（`@banto/comments`）。帳票・添付・コメント・ツリービューは削除可能なデモ配線付き
  （ツリービューはサイドバーの「ツリービュー」= `/tree` デモページ。ライブデモでも触れる）。
  scan-wedge はバックエンド/DB 依存ゼロのため**本体には配線せず**、レシピで各アプリに直接
  組み込む（[docs/recipes/scan-wedge.md](docs/recipes/scan-wedge.md)。ツリービューは
  [docs/recipes/tree-svelte.md](docs/recipes/tree-svelte.md)）。

## 構成

技術的には Tauri v2 + SvelteKit（Svelte 5 Runes）向けのフルスタック管理画面フレームワーク/
テンプレート。refine ライクなヘッドレスコア（`@banto/admin-core`）に、独自のデータグリッド・
スキーマ駆動フォーム・チャート・ドッキングレイアウトを組み合わせ、Rust（axum + sqlx。
SQLite 既定・PostgreSQL 対応）バックエンドと一緒に**デスクトップアプリ（Tauri）と LAN
ブラウザ配信の二形態**で動く。同梱物はすべて削除できる。

パッケージ一覧の前に全体像が欲しい場合は
[docs/architecture-overview.md](docs/architecture-overview.md) を参照
（認証・初回起動・開発経路は [docs/architecture-flows.md](docs/architecture-flows.md)）。

npm パッケージ（`packages/`、すべて `@banto/*`、ライセンスはリポジトリ全体と同じ **MIT**
（2026-07-12 公開化に伴い統一）。モノレポ内ではソース直接参照、外部からは git 依存
（サブディレクトリ指定）で消費する — 詳細は [docs/publishing.md](docs/publishing.md)）:

| パッケージ                 | 内容                                                                                                                                |
| -------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `@banto/admin-core`        | リソース定義・データ/認証プロバイダ・Runesコンポーザブル                                                                            |
| `@banto/grid-svelte`       | データグリッド（仮想化・編集・ソート/フィルタ・グルーピング）                                                                       |
| `@banto/forms`             | スキーマ駆動フォーム + 入力コンポーネント                                                                                           |
| `@banto/charts`            | SVGチャート（折れ線/棒/円/散布図/スパークライン/積立エリア/ガント 他）                                                              |
| `@banto/dock-svelte`       | ドッキング/フローティングレイアウト                                                                                                 |
| `@banto/theme`             | CSS変数テーマ + ライト/ダーク/システム切替 + Glassプリセット                                                                        |
| `@banto/report`            | 帳票/印刷（Markdownテンプレート + データバインド、M19）                                                                             |
| `@banto/attachments`       | 添付ファイル/画像管理UI（M20）                                                                                                      |
| `@banto/scan-wedge`        | バーコード/QRスキャナ（キーボードウェッジ）入力検出（M21）                                                                          |
| `@banto/tree-svelte`       | ツリービュー（展開/選択/チェックボックス/遅延/ドラッグ/リネーム/tree-grid/tree-select）                                             |
| `@banto/ui`                | 汎用 UI 部品（PageHeader・SurfaceCard（`tone` で主役／標準／補助の 3 段）・StatusBadge・IconButton・Empty/Error/LoadingState）      |
| `@banto/image-assets`      | ブラウザ側の画像の原本・取込検査・object URL の寿命（ADR-0020、オプション・未配線）                                                 |
| `@banto/touch-keys-svelte` | タッチ向けの画面内テンキー・文字キーボード（ADR-0036、オプション。配線は `/ui-demo` の見本だけ）                                    |
| `@banto/pdf-viewer-svelte` | 画面の中の PDF の表示（バイト列を canvas に 1 ページずつ。ADR-0041、オプション。配線は `/ui-demo` の見本だけ。`pdfjs-dist` に依存） |
| `@banto/comments`          | レコードのコメント（経過メモ）のパネル（#1365、オプション。配線は `items` の詳細の、添付の下）                                      |

Rust クレート（`crates/`、MIT）:

| クレート               | 内容                                                                                          |
| ---------------------- | --------------------------------------------------------------------------------------------- |
| `banto-core`           | 共通型（ListParams/SortState/FilterState/エラー型）                                           |
| `banto-storage`        | sqlxリポジトリ（SQLite/PostgreSQL。`Db`/`Dialect` で方言を吸収）                              |
| `banto-server`         | 組み込みaxumサーバ（REST・SSE・認証・静的配信・セキュリティヘッダ・汎用ルーター）             |
| `banto-admin-services` | 汎用サービス層（設定/監査/RBAC・ユーザー/バックアップ）。V2 で `admin-template-core` から移設 |
| `banto-attachments`    | 添付ファイルのメタCRUD・保存・サムネイル生成（M20、`@banto/attachments`の裏側）               |
| `banto-comments`       | レコードのコメント（経過メモ）のサービス層（表はアプリが持つ。#1365）                         |
| `banto-tauri-panel`    | dock のパネルを OS の別ウィンドウへ出す Tauri v2 の plugin（位置と大きさを覚える。ADR-0037）  |
| `banto-identity`       | 複数のアプリで利用者を共有するための署名つきの証明（Ed25519）と規則。IO なし（ADR-0042）      |
| `banto-exit-once`      | 終了の後始末をプロセスで 1 回だけ走らせ、後の呼び出しには期限まで完了を待たせる（std のみ）   |
| `banto-desktop-tray`   | Tauri のアプリのトレイ常駐（窓を戻す・× で隠す・終了の確認。opt-in。ADR-0047）                |

アプリ（`apps/admin-template/`）: Tauri v2 + SvelteKit の管理画面テンプレート本体。
`core/`（tauri 非依存のサービス層 `admin-template-core`）と `src-tauri/`（薄いコマンド
アダプタ）に分かれる。

## 開発

前提: Node 26+ / pnpm 10+ / Rust 1.95 以上（Tauri の[プラットフォーム別前提条件](https://tauri.app/start/prerequisites/)）。
`banto-*` の crate を Git 依存で使うアプリも同じです（古い Rust では、cargo がコンパイルの前に版の不足を知らせます）。
Windows の手順は [docs/recipes/windows-setup.md](docs/recipes/windows-setup.md)。

```sh
pnpm install

# ブラウザのみで開発（Tauri不要）
pnpm dev                # http://localhost:1420

# Tauriデスクトップアプリとして開発
pnpm --filter admin-template tauri dev

# 検証
pnpm check              # svelte-check + tsc
pnpm build              # SvelteKit 静的ビルド（apps/admin-template/build）
cargo check -p banto-core -p banto-storage -p banto-server
```

開発ループは3経路（同じ SvelteKit アプリで provider と永続化が違う。
[docs/architecture-flows.md §6](docs/architecture-flows.md)）:

| 経路 | コマンド                                                                                                        | mode     | 向いていること                                                                |
| ---- | --------------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------- |
| A    | `pnpm dev`                                                                                                      | `demo`   | UI だけの高速イテレーション。Rust / Tauri 不要                                |
| B    | `pnpm --filter admin-template build` → `cargo run -p admin-template-core --bin banto-serve --features embed-ui` | `server` | LAN / REST を Tauri なしで確認（[lan-access.md](docs/recipes/lan-access.md)） |
| C    | `pnpm --filter admin-template tauri dev`                                                                        | `tauri`  | 本番に近いデスクトップ。`invoke`・キーリング・LAN トグル                      |

### pre-commit フック（任意）

`pnpm format:check` / `pnpm lint` は CI で既に PR をゲートしているため必須ではないが、
コミット前にローカルで同じチェックを走らせたい場合は以下でオプトインできる:

```sh
git config core.hooksPath .githooks
```

`.githooks/pre-commit` が `pnpm format:check && pnpm lint` を実行し、失敗時は
`pnpm format` での自動修正を案内して非0終了する。1回だけスキップしたい場合は
`git commit --no-verify` を使う（CI のチェックは引き続き有効）。依存を増やさない方針のため
`husky`/`lint-staged` は導入しておらず、フック自体はプレーンな POSIX sh スクリプト。

## LANアクセス（組み込みWebサーバ）

デフォルトは無効（`invoke()` 専用、攻撃面ゼロ）。デスクトップアプリの設定画面 →
「LANアクセス（組み込みWebサーバ）」でトグルを ON、バインドアドレス・ポートを設定して
「保存して適用」すると、表示された URL/QR コードから同一 LAN 内の他端末のブラウザで
同じ画面を使える（REST + SSE、仕様 §11）。
起動時に保存したポートが使用中なら、すぐ後ろの決まった範囲（+1〜+19）の空きポートで
起動し、そのポートを保存して通知する（設定画面で指定して適用したときは自動で選ばない）。

> ⚠️ **LAN サーバ機能は標準では HTTP（平文）。** ログイン情報・セッショントークン・
> 業務データが暗号化されずにネットワークを流れる。信頼できる LAN 以外では有効化しない。
> TLS が要る場合はリバースプロキシで終端する。

有効化の詳細、ログイン無しの**閲覧公開**（表示専用アプリ向け）、Tauri 不要のサーバー
`banto-serve` と環境変数、`embed-ui` フィーチャー、セッション/レート制限の仕様、
SQLite（WAL）の同時アクセス、Caddy による TLS 終端とプロキシ越しの注意、PWA インストールは
[docs/recipes/lan-access.md](docs/recipes/lan-access.md)。

## Windowsでのローカルセットアップ

Node.js 26+ / pnpm 10+ / Rust 1.95 以上（MSVC ツールチェーン + Visual Studio Build Tools）/
WebView2 Runtime を入れて `pnpm install` → `pnpm --filter admin-template tauri dev`。
初回起動はアカウントなし・ログインなしでアプリに入る（アカウントはユーザー管理で作る）。前提ツールの入手先・SQLite ファイルの置き場
（`%APPDATA%\dev.banto.admin\admin-template.sqlite3`）・アイコン差し替え等の補足は
[docs/recipes/windows-setup.md](docs/recipes/windows-setup.md)。

## セキュリティ

脆弱性は公開の Issue に書かず、[SECURITY.md](SECURITY.md) の手順で非公開で知らせてください。

## 参加のしかた

不具合の報告・要望は Issue へ。プルリクエストは、先に Issue で相談してください。詳しくは [CONTRIBUTING.md](CONTRIBUTING.md)。

## ライセンス

[MIT](LICENSE) © tyaro
