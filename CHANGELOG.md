# Changelog

このリポジトリの注目すべき変更を記録する。フォーマットは
[Keep a Changelog](https://keepachangelog.com/ja/1.1.0/) に準拠する。
バージョン番号はタグ運用規約（[docs/publishing.md](docs/publishing.md)
「タグ運用規約」節）に従う。**1.0.0（安定版）以降は SemVer 準拠**
（`major` = 破壊的変更 / `minor` = 機能追加 / `patch` = 修正）。0.x 系は
`minor` = 破壊的変更 / `patch` = 追加・修正で運用していた。バージョンタグ
導入前の M0〜M9 はマイルストーン単位で、M10以降はマイルストーン + PR番号
単位で記録し、コミット単位までは分解しない。

**運用規約**:

- PR ごとに `[Unreleased]` へ変更点を1行追記する。
- リリース（バージョンタグの更新）のタイミングで `[Unreleased]`
  の内容を新しいバージョン節に切り出し、日付を入れる。
- 配布方式はgitタグ参照（npm/crates.ioレジストリへは公開しない、
  [docs/publishing.md](docs/publishing.md)）のため、Changesets 等の
  自動生成ツールは導入しない。本ファイルは手動運用を継続する
  （publishing.md「タグ運用規約」に以前あった「CHANGELOGは当面省略」の
  記述は本ファイルの新設により本節に置き換え）。

## [Unreleased]

## [17.1.0] - 2027-01-02

**v17.1.0 — 終了の後始末とトレイ常駐の 2 つのクレートを足し、ドックの配置が保存されずに失われやすい所、帳票の印刷の余白、インストーラーの言語と上書き、同じ名前の画面どうしの移動の読み上げなどを直しました。** 版の種類: minor（利用側の Svelte の最低版が 5.62 に上がります）。

**消費側への注意: `@banto/*` を使うアプリは、タグを上げる前に `svelte` を 5.62 以降にしてください。** `@banto/*` は `.svelte` をソースのまま配るので、5.56 より古いとビルドが失敗し、5.56〜5.61 ではビルドが通っても状態のクラスが外れないことがあります（#1521・#1525）。Rust のクレートだけを使うアプリには関係ありません。

| 経路                             | 影響 | 内容                                                                                                  |
| -------------------------------- | ---- | ----------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v17.0.1` → `v17.1.0`（npm と Rust を同じタグに）。**Svelte 5.62 以降が必須**。帳票の印刷の幅が変わる |
| B. コピーしたテンプレート        | 任意 | 不具合の修正。取り込まなくても、今のコピーは動く                                                      |
| C. DB・設定・配布資産            | 任意 | DB と設定の変更は無い。インストーラーの修正を取り込むと、次に作るものから表示と既定の選択が変わる     |

手順は [更新手順・例 34](docs/upgrading.md#例-34-v1701--v1710svelte-の最低版と帳票の余白など)、特定の下流向けの注意は [下流の追従メモ](docs/downstream-notes.md#v1710) にあります。

### A. 共通パッケージ・クレート

- 新しいクレート: `banto-exit-once`（#1523）・`banto-desktop-tray`（#1526）。使うアプリだけが足します。
- 削除・改名した公開 API: なし。
- TypeScript の型: `UiSettingsProvider`・`DockLayoutSettings` の `set`・`remove` に、省略できる `keepalive` が増えました（#1524）。第 3 引数を狭い型で受けている自作の provider だけ、型を足します。

**タグを上げるだけで変わる動き**:

- 帳票の印刷の余白が約 24mm から 12mm になり、改行と改ページの位置が変わることがあります（#1538）。
- ドックの配置を変えてすぐに再読み込みしたりタブを閉じたりしたときも、まだ送っていない最新の配置を送るようになり、失われにくくなります（#1524）。保存の成功と、先に送信中だった書き込みとの反映の順番は保証しません。
- 文字が 16px を超える横向きの棒グラフで、項目名の余白が広がります（#1534）。

指定するまで動かない追加: `createListResource` の `notify`（#1537）。

依存を上げずに留まれるか: できます（`v17.0.1` のタグに固定したまま使えます）。

### B. コピーしたテンプレート

対象は `git diff --stat v17.0.1 v17.1.0 -- apps/admin-template` で確かめます。ファイルは、下の「変更の一覧」の各項の「B」にあります。

- **不具合の修正（取り込みを勧める）**: 同じ名前の画面どうしの移動の読み上げ（#1528）、インストーラーの上書きでファイアウォールの許可が外れること（#1529）、読み込みの失敗の二重表示（#1531・#1537。ダッシュボードとクライアント側の一覧は、先に `@banto/admin-core` をこの版に上げる）、文字 200% での横スクロール（#1534）、CSV の同じ見出しの区別（#1530）。
- **任意**: 非推奨の書き方の書き換え（#1521・#1525）、別のブラウザーの試験（#1533）。

### C. DB・設定・配布資産

DB の migration と設定の変更はありません。インストーラーの修正（#1529）は、テンプレートのファイルを取り込んで作り直したときから効きます。

### 変更の一覧

- test(e2e): Firefox と WebKit で基本の流れを確かめる試験（`pnpm e2e:cross-browser`）と CI のジョブを足した（#1345）。
  - **B（コピーしたテンプレート）**: 取り込むなら `e2e/cross-browser/`・`e2e/playwright.config.ts` の `cross-*` project・
    `package.json` のスクリプト・`.github/workflows/ci.yml` の `e2e-cross-browser` ジョブ・`scripts/scaffold.mjs` の display の除去。
- ci: `display` プリセットを適用したコピーにリソースを生成し、型検査・試験・ビルドが通ることを CI で確かめる（#1364）。製品の動きは変わらない。
- fix(admin-template): 一覧などの読み込みに失敗すると、画面の中の案内とトーストの両方に同じ失敗が出ていたのを、画面の中の案内だけにした（#1531）。対象は監査ログ、ごみ箱、一覧（サーバーモードとクライアントモード）、商品の帳票、ダッシュボードと切り離したパネル。書き出しなど、画面に案内が無い失敗のトーストは変わらない。
  - **消費側への注意**: 読み込みの失敗がトーストに出ることを前提にした試験があれば、画面の中の案内（`role="alert"`）を見るように直す。
  - **B（コピーしたテンプレート）**: `routes/(app)/audit-log/+page.svelte` と `routes/(app)/trash/+page.svelte` は、`createSnapshotListResource` の指定に `notify: false` を足す。`lib/resource/ResourceServerGrid.svelte` は `createWindowedListResource` の指定に `notify: false` を足す。`routes/(app)/items/report/+page.svelte` は、読み込みの `catch` で出していた `notify` を消す。`lib/resource/ResourceClientGrid.svelte` と `lib/banto/dashboardData.svelte.ts` は、`createListResource` の指定に `notify: false` を足す（`@banto/admin-core` もこの版に上げる）。
- docs(conventions, recipes): 規約の英語版 §3 に抜けていた依存の例外 5 件（ADR-0037・0039・0040・0041・0042）を足した。ロールを足すレシピが案内する配列の名前を、実際の `roleOptions` に直した（日英）。
  - **消費側への注意**: 無し。ロールをもう足したコピーは、そのままでよい。
- fix(resource): CSV 取り込みの「列の対応」で、同じ見出しの列が 2 つ以上あるときは列番号を添える（#1530）。
  - 例は「価格（3列目）」（英語は "Price (column 3)"）。番号は CSV の左から数える。
  - 選択欄の読み上げ名、ID の注意の文、「無視される列」にも同じ名前が出る。取り込みの動作と、覚えた対応は変わらない。
  - **消費側への注意**: 辞書にキー `resource.importMappingDuplicateHeader` が増える。辞書を自分で持つアプリは足す。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/resource/csvImport.ts` と `messages/{ja,en}.json` を取り込む。
- fix(charts, admin-template): 文字の大きさを 200% にしても、幅 768〜1232px 付近で画面が横にスクロールせず、横向きの棒グラフの項目名が区別できるようにした（#1534）。
  - ヘッダーは自分の幅を rem で見て、入りきらないときに検索欄をアイコンにし、状態の札を隠す（1440px でも、検索欄がヘッダーの上下にはみ出していた）。
  - 利用者メニューの見出しに役割とデモの表示を足し、LAN 共有中はその項目も出す（札が隠れる狭い画面や大きい文字でも分かる）。利用者メニューの無い閲覧公開・登録した端末では、大きい文字でも役割の札を残す。
  - `@banto/charts` の横向きの `BarChart` は、項目名の文字が 16px を超えると、名前の余白の上限を図の幅の 40% から広げる（24px 以上で 55%）。
  - **消費側への注意（A）**: 対応は不要。16px 以下の文字では図は変わらない。16px を超えると、長い名前がある図では名前の余白が広がり、棒が短くなる。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/components/Header.svelte` のコンテナクエリを取り込む。
- feat(desktop-tray): トレイ常駐の部品の crate `banto-desktop-tray` を足した（窓を戻す、× で隠して初回だけ通知、トレイの左クリック、終了の確認ダイアログと `QuitGate`・`QuitAdmission`、`window.confirm` を壊さずに dialog の plugin を登録する `register_dialog`。[ADR-0047](docs/adr/0047-desktop-tray.md)、[レシピ](docs/recipes/tray-resident.md)）（#1526）。
  - **消費側への注意**: 追従は要らない。
  - **A（crate を依存に取る）**: 新しい crate で、使うアプリだけが `banto-desktop-tray` を足す。既存のクレートへの影響は無い。`Cargo.lock` に増える依存は、使うアプリだけに入る。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い（テンプレートのアプリには配線しない）。常駐させるならレシピに沿う。
- fix(dock): 配置を変えてから 500ms 以内にページを再読み込みしたりタブを閉じたりしたときに、変更が失われにくくした。`createDockLayoutStore` は `pagehide` で、まだ送っていない書き込みを `{ keepalive: true }` を付けてすぐ送る。`createHttpUiSettings` はそれを順番待ちに入れず、`fetch` の `keepalive` で送る（本文が 64KiB を超えるときは普通の要求。失敗しても送り直さない）。残る制限: 離脱時に送る書き込みは先に送信中だった書き込みを待たないので、サーバーに届く順番が逆になり、古い配置が残ることがある。送信中だった書き込みや、届かなかった書き込みは、次に開いたときに送り直さない（#1524）。
  - **消費側への注意**: 対応は必須ではない。`UiSettingsProvider` / `DockLayoutSettings` の `set` / `remove` に省略できる `keepalive` が増えた。自作の provider は無視してよい（離脱時に届かないことがあるのは今までと同じ）。自作の型で `set` の第 3 引数に `keepalive` も `ifRevision` も無いオブジェクト型を取る場合は、型が合わないので `keepalive?: boolean` を足す。provider を包んでいる所は、第 3 引数（`remove` は第 2 引数）をそのまま渡すと効く。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/banto/dockTitles.ts` の `savingUsualTitles` が引数を素通しにする。
- docs: `@banto/ui`・`@banto/grid-svelte`・`@banto/charts` の README に、確認ダイアログ・`FilterChips`・チャートの部品名の説明を足した（#1541）。
- feat(exit-once): 終了の後始末をプロセスで 1 回だけ走らせ、2 つ目以降の呼び出しには先行の完了を期限まで待たせるクレート `banto-exit-once` を足した（#1523）。`std` だけで、トレイの「終了」と OS のサインアウトのように後始末の入口が複数あるアプリで使う。
  - **消費側への注意**: 追従は要らない。
  - **A（crate を依存に取る）**: 新しい crate で、使うアプリだけが `banto-exit-once` を足す。既存のクレートへの影響は無い。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い（テンプレートのアプリには配線しない）。
- chore(fixtures): 外部利用 fixture の参照先を `v17.0.1` に更新し、[17.0.1] に検証結果を追記した（#1519）。
- fix(desktop): 見本アプリの Windows インストーラー（NSIS）を日本語に対応させた（#1529）。Windows の表示言語が日本語なら日本語、それ以外は英語になる（選ぶ画面は出さない）。アンインストールのフックが詳細欄に出す文も言語に合わせる。
  - **消費側への注意**: 次にインストーラーを作るときから表示が変わる。Tauri を上げてインストーラーのビルドが `fw-elev-hooks.nsh` のエラーで止まったら、[配布の手順](docs/recipes/desktop-distribution.md)を見て直す。
  - **A（crate を依存に取る）**: 影響は無い。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src-tauri/tauri.conf.json` の `bundle.windows.nsis.languages`、`src-tauri/windows/fw-elev-hooks.nsh`（UTF-8 の BOM を残す）、`apps/admin-template/elev/src/tests.rs` を取り込む。
- fix(desktop): 版の違うインストーラーを上書きで入れる画面で、「アンインストールしない」を最初に選ぶようにした（#1529）。既定の「先にアンインストール」で進むと、ファイアウォールの許可が外れていた。本当のアンインストールでは今までどおり許可を外す。NSIS で入れた版が読み取れて、上書きやダウングレードが許されているときだけ効く（MSI で入れたものからの移行と、版が読み取れないときは今までどおり）。
  - **消費側への注意**: 次に作るインストーラーから効く（入っている版が古くてもよい）。
  - **B（コピーしたテンプレート）**: `src-tauri/windows/fw-elev-hooks.nsh` の `NSIS_HOOK_PREFINISHPAGE` を取り込む。tauri-cli 2.13.1 の雛形で確かめた。
- feat(admin-core): `createListResource` に `notify` の指定を足した。`false` にすると、読み込みの失敗を `error` に入れるだけで、トーストを出さない。既定は `true` で、今までと同じ（#1537）。
- fix(report): 帳票を印刷すると、紙の余白 12mm に画面の見本の余白 12mm が足されて約 24mm になっていたのを、12mm にした。画面の見本と同じ所に文字が来る（#1538）。
  - **消費側への注意（A）**: 印刷の幅が 162mm から 186mm に広がる（A4 縦）ので、改行と改ページの位置が変わり、ページが減ることがある。今までの余白を残すなら、アプリの CSS で `@media print { .report-view .paper > .report-body { padding: 12mm; } }` を足す。画面の見本は変わらない。
- fix(admin-template): 画面の名前が同じだった画面の題名を区別し、移動をスクリーンリーダーが読むようにする（#1528）。
  - 設定の各ページ、日報、表示言語の管理、各見本の下の画面は「画面の名前 - メニューの名前 - アプリ名」になる（例: 「アカウント - 設定 - Banto」）。
  - **消費側への注意**: 題名を確かめる試験があれば直す。メニューの項目の下に画面を足すときは、`+page.svelte` の隣に `screenName.ts` を置く（ほかの画面と題名が重なると `documentTitle.test.ts` が落ちる）。
  - **B（コピーしたテンプレート）**: `src/lib/documentTitle.ts`、`src/lib/documentTitle.test.ts`、`src/routes/(app)/` の下の `screenName.ts`。
- refactor(packages, admin-template): Svelte 5.62 で非推奨になった `class:x={…}`（130 要素）を `class` 属性の配列・オブジェクトに、`use:`（6 か所）を `{@attach fromAction(…)}` に書き換えた。付くクラスと動きは変わらない。`pnpm check` の警告は 0 件になった（#1525）。
  - **消費側への注意（A）**: 利用側の **Svelte は 5.62 以降が要る**。それより古くてもコンパイルは通るが、`class` の配列の中の `false` が、前にある同じ名前のクラスを外さない。グリッドの `rowClass` が `selected`・`outside-window` を返す、入力欄の `class` に `muted` を渡す、という使い方で、状態のクラスが付いたままになる。`@banto/scan-wedge` の action（`wedgeInput`・`keepFocused`）はそのまま。
  - **B（コピーしたテンプレート）**: 取り込みは任意。自分で書き換えるときは、`{...props}` の中にも `class` がある要素に注意する。`class:x` は足されるが、後ろに書いた `class` は `props` の `class` を置き換える（`class={[props.class, { x }]}` にする）。`class:x` は条件が偽なら、前にある同じ名前のクラスを外すが、`class` の配列が外すのは条件が厳密に `false` のときだけ（`undefined` では外さない。5.62 より前は `false` でも外さない）。外からクラスを受け取る要素では `{ x: !!条件 }` と書く。
- refactor(packages, admin-template): Svelte 5.62 で非推奨になった `{@const x = …}` を、宣言タグ `{const x = $derived(…)}` に書き換えた（276 か所、52 ファイル）。コンパイル後の JS と CSS は前と同じで、表示と動きは変わらない。
  - **消費側への注意（A）**: `@banto/*` は `.svelte` をソースのまま配るので、利用側の **Svelte は 5.62 以降が要る**（宣言タグは 5.56 から使えるが、同じリリースの #1525 の `class` の書き方が 5.62 の動きを前提にする）。5.56 より古いとコンパイルに失敗する（charts・dock-svelte・forms・grid-svelte・tree-svelte・ui）。タグを上げる前に `svelte` を 5.62 以降へ上げ、`svelte-check`・`prettier-plugin-svelte`・`eslint-plugin-svelte` も宣言タグを読める版に揃えて、`pnpm check` と `pnpm build` を通す。上げられない間は、今のタグのままにする。banto が試験している版は 5.63.0。
  - **B（コピーしたテンプレート）**: 取り込みは任意。`{@const}` は今も動き、`pnpm check` に警告が出るだけ。自分のコピーは `npx sv migrate const` でも書き換えられる。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。Rust の検証には `banto-exit-once` と `banto-desktop-tray`（判断の部分だけ。Tauri の配線は Tauri check で確認）も入っている。
  - タグ公開前の main（`e04eaf6ba9c7e02ae4d63d55a7301e1c0463eeb3`）で [run 53289067041](https://github.com/tyaro/banto/actions/runs/53289067041) が成功。
  - 同じコミットのタグ `v17.1.0` で [run 53290955564](https://github.com/tyaro/banto/actions/runs/53290955564) が成功。
- タグ経由の検証環境は Node.js 26.15.1、pnpm 10.33.0、Svelte 5.63.0、SvelteKit 3.7.0、Vite 8.4.6、vite-plugin-svelte 7.4.0、TypeScript 6.0.3、Rust 1.101.0（4fe83d837 2026-12-22）。この検証では、最低版の Svelte 5.62 は使っていない。
- 同じコミットで [CI](https://github.com/tyaro/banto/actions/runs/53289036796)・[Tauri check](https://github.com/tyaro/banto/actions/runs/53289036693)・[Template acceptance](https://github.com/tyaro/banto/actions/runs/53289036671) が成功。準備 PR の最後のコミットで、Windows のインストーラーの作成と中身の検査（[Desktop bundle](https://github.com/tyaro/banto/actions/runs/53287082527)）が成功。
- 確かめていないこと: 本物のインストーラーでの上書きとファイアウォールの許可、実際のプリンター、デスクトップ版（WebView2）での題名の読み上げ、例 34 の手順を実際の派生アプリで通すこと。

## [17.0.1] - 2027-01-02

画面を移ってもスクリーンリーダーが何も読まなかった不具合を直した修正版です。公開の API・DB・設定の変更はありません。

### 下流での取り込み

- **A（共通パッケージ・クレート）**。コードの変更はありません。Git 依存は `v17.0.1` に揃えられます。
- **B（コピーしたテンプレート）**。不具合はテンプレート側にあるため、**タグを上げるだけでは直りません**。画面ごとの題名は `src/lib/documentTitle.ts`（と試験）・`src/routes/+layout.svelte`・`src/lib/navigation.ts` を、ナビの件数（v17.0.0、#1366）を使うアプリは加えて `src/lib/components/CountLinkAnnouncer.svelte`・`src/lib/countLinkAnnouncement.ts`（と試験）・`src/lib/components/Sidebar.svelte`・`src/routes/(app)/+layout.svelte` を取り込んでください。**ブラウザーのタブの表示も「<画面名> - <アプリ名>」に変わります。**
- **C（DB・設定）**。変更はありません。[更新手順・例 33](docs/upgrading.md#例-33-v1700--v1701画面ごとの題名と読み上げ) と [下流の追従メモ](docs/downstream-notes.md#v1701) を参照してください。

### 変更と検証の記録

- fix(admin-template): 画面ごとに `document.title`（「<画面名> - Banto」）を付ける。題名が常に
  `Banto` だったため、画面を移っても SvelteKit の読み上げの文が変わらず、スクリーンリーダーが何も
  読まなかった（WCAG 2.4.2、#1518）。
  ナビの件数のリンクで、すでに開いている一覧を絞ったときは題名が変わらないので、項目の名前と件数を読む
  （`CountLinkAnnouncer.svelte`）。
  **残ること**: 画面名が同じ画面どうしの移動（設定の中のページ、商品の一覧とレポート）は、題名が変わらないので
  今までどおり読まれない。
  - **消費側への注意**: 移動の後は読み上げの領域（`#svelte-announcer`）に画面名が入るので、
    e2e の `getByText('商品')` のような部分一致が 2 件に当たることがある（`main` の中に絞るか `exact` にする）。
    `<svelte:head><title>` を持つ独自の画面は、`src/lib/documentTitle.ts` の `OWN_TITLE` に
    ルートを足さないと、ルートのレイアウトの題名に上書きされ得る。
  - **B（コピーしたテンプレート）**: `src/lib/documentTitle.ts`（と試験）、`src/routes/+layout.svelte`、
    `src/lib/navigation.ts`（`BRAND` の export）、`e2e/visual/document-title.spec.ts`、`e2e/demo/count-link-announcement.spec.ts`、`e2e/visual/app-name.ts`、
    `e2e/visual/message-trial.spec.ts`、
    `src/lib/components/CountLinkAnnouncer.svelte`、`src/lib/countLinkAnnouncement.ts`（と試験）、`Sidebar.svelte`（`onCountLink` が押した操作と文を渡す）、
    `src/routes/(app)/+layout.svelte`。
- 実機（Windows、Edge、NVDA、デモ版に件数を一時的に足して確認）: #1518 の最終版で、日本語と英語の画面について、異なる画面への移動で画面名、開いている一覧を件数のリンクで絞ったときに項目名と件数が読まれることを確かめた。デスクトップ版（WebView2）では確かめていない。
- chore(fixtures): 外部利用 fixture の参照先を `v17.0.0` に更新して `@banto/comments` を足し、[17.0.0] に検証結果を追記した（#1515）。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。npm の検証には `@banto/comments` も入っている。
  - タグ公開前の main（`cdbcf56056a8e11e592303cb6daed87cf4df2b31`）で [run 53238064299](https://github.com/tyaro/banto/actions/runs/53238064299) が成功。
  - 同じコミットのタグ `v17.0.1` で [run 53240276690](https://github.com/tyaro/banto/actions/runs/53240276690) が成功。
- タグ経由の検証環境は Node.js 26.15.1、pnpm 10.33.0、Svelte 5.63.0、SvelteKit 3.7.0、Vite 8.4.6、vite-plugin-svelte 7.4.0、TypeScript 6.0.3、Rust 1.101.0（4fe83d837 2026-12-22）。
- 同じコミットで [CI](https://github.com/tyaro/banto/actions/runs/53238048070)・[Tauri check](https://github.com/tyaro/banto/actions/runs/53238048031)・[Template acceptance](https://github.com/tyaro/banto/actions/runs/53238048064) が成功。
- 例 33 の手順を、実際の派生アプリで通しては確かめていない。

## [17.0.0] - 2027-01-02

**v17.0.0 — 入力の検証で断られたときの通知に、固定の文「validation failed」ではなく、サーバーが書いた理由が出るようになりました。あわせて、レコードのコメント、一覧のまとめて編集、検索の表記ゆれ、ナビの件数、チャートの「表で見る」を足しました。** 版の種類: major（破壊的）。公開 API の削除・改名はありません。major にした理由は次の 1 つです。

- `@banto/admin-core` の `kind: "validation"` の `ProviderError.message` が、`validation failed` から `field_errors[].message` を `/` でつないだ文に変わります（文が無ければ今までどおり）。

派生アプリへの影響: **DB の変更は、コメントを取り込むアプリだけにあります。** 依存だけを上げるアプリは migration が要りません。下の A の「タグを上げるだけで変わる動き」を確かめてください。

| 経路                             | 影響 | 内容                                                                                                                            |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v16.0.0` → `v17.0.0`（npm と Rust を同じタグに）。`message` の変化（major の理由）、見た目・アクセシブルな名前、文言の型の追従 |
| B. コピーしたテンプレート        | あり | 新しい機能と不具合の修正。取り込むと検索が広く当たるようになり、文言のキーが 2 つ替わる                                         |
| C. DB・設定・配布資産            | 任意 | コメントを取り込むときだけ、標準の組の migration 0027、参加の組の 0012（SQLite・PostgreSQL）                                    |

手順は [更新手順・例 32](docs/upgrading.md#例-32-v1600--v1700検証の理由の通知とコメントまとめて編集など)、特定の下流向けの注意は [下流の追従メモ](docs/downstream-notes.md#v1700) にあります。

### A. 共通パッケージ・クレート

- 更新: `v16.0.0` → `v17.0.0`（npm と Rust を同じタグに）。**`@banto/theme`・`@banto/ui`・`@banto/forms` は一緒に上げます**（片方だけだと、欄の見た目がそろいません）。
- 新しいパッケージとクレート: `@banto/comments`・`banto-comments`（#1365。使うアプリだけ足します）。
- 削除・改名した公開 API: なし。`@banto/dock-svelte` の非推奨の 6 つは残っています。消すのは 2027-02-24 以降の最初の major です（#1336）。
- Rust の型の追従: なし（追加だけ）。`libsqlite3-sys` を自分の `Cargo.toml` で直接指定しているアプリは、banto と同じ 0.40 にそろえます（ずれるとビルドが失敗します。#1357）。

**TypeScript の型の追従**（全部のキーを埋めている所だけ）:

- `Required<ChartMessages>`（`@banto/charts`）: 表の切り替え・ページ・更新の一時停止・列の見出しのキー（#1350）。
- `Required<AttachmentsMessages>`（`@banto/attachments`）: `uploaded`・`actionLabel`（#1355）。

**タグを上げるだけで変わる動き**:

- `kind: "validation"` の `message`（major の理由）。`message` を `validation failed` と比べている所は、`body.kind` で判定するように直します。
- 縦積みの入力欄（`.banto-field--stacked`）の高さが、standard で 40px → 34px、compact で 36px → 34px になり、欄の中の日付・時刻の入力欄も下線の形になります。ドックの見出しのボタンは、文字の記号から線のアイコンに替わります。画面の基準画像は作り直してください。
- 添付のボタンの名前が「`ファイル名: 削除`」の形になります。送信中・処理中のボタンと、PDF の端のボタンは、`disabled` でなく `aria-disabled` になります（#1355）。`multiselect` の先頭の選択肢と `file` のボタンには、説明（入力必須・ヘルプ・エラー）が付きます（#1349）。名前・説明・`disabled` を見ている試験を直します。
- 帳票の既定の書式（`yen`・`number`・`date`）は、`null`・`undefined` を空欄で印字します。
- 一括操作バーが出ている間、トーストはバーの上に出ます。

指定するまで動かない追加: チャートの `tableToggle`、`GridColumn.searchFold`・`InMemorySeed.foldedFields`・`BantoForm` の `readOnly`・`ColumnMap::folded_text_column`・`TrashService::with_folded_search()`、`DataProvider.updateMany`、`HeaderNavLink.countLabel`、`AuditLogService::record_many`。

依存を上げずに留まれるか: できます（`v16.0.0` のタグに固定したまま使えます）。

### B. コピーしたテンプレート

対象は `git diff --stat v16.0.0 v17.0.0 -- apps/admin-template` で確かめます。ファイルと手順の詳しい内容は、下の「変更の一覧」の各項の「B」にあります。

- **依存を上げるなら必須**: 文言の型を全部埋めている `src/lib/banto/chartMessages.ts`・`attachmentsMessages.ts` と、`messages/{ja,en}.json` の `charts.table*`・`attachments.uploaded`・`attachments.actionLabel`（無いと型検査が通りません）。
- **不具合の修正（取り込みを勧める）**: 一括削除のロックの順（#1362）、ドックの形での帳票の印刷の余白、閲覧者の詳細と見積の明細の見せ方、削除の確認に出すレコードの名前（#1361）、監査ログの列のずれ。
- **機能（任意。サーバー・画面・Tauri のコマンドを一組で）**: レコードのコメント（#1365）、まとめて編集（#1362）、検索の表記ゆれ（#1357）、ナビの件数（#1366）、チャートの「表で見る」（#1350）、未保存で移動するときのアプリのダイアログ、サイドバーの折りたたみの位置、行の「編集」と「開く」の出し分け。
- **取り込むと変わること**:
  - 表記ゆれを取り込むと、対象の列の検索は今までより広く当たります（`ｱﾌﾞﾗ`・`あぶら`・`アブラ` が互いに当たる）。**SQLite のプールを自分で作っているアプリは、`after_connect` で `banto_storage::sqlite::register_search_functions` を呼ぶ必要があります**（無いと `no such function: banto_fold` で検索が失敗します）。下の一覧に「この版では何もしなくてよい」とあるのは、途中の PR の時点の説明です。
  - 文言のキー `resource.deleteConfirm`・`resource.deleteConfirmUnsaved` は、`resource.deleteConfirmRecord`・`resource.deleteConfirmUnsavedRecord`（`{name}` 入り）に替わります。画面の文言の上書きを保存しているなら、新しいキーで入れ直します。
  - まとめて編集は、書いた行ごとに監査が 1 行増えます。よく使うなら、監査の保持の日数と行数を見直します。
  - 未保存の確認を `dialog` イベントで答える E2E は、`alertdialog`「未保存の変更」のボタンを押す形に直します。

### C. DB・設定・配布資産

- マイグレーション（適用は起動時に自動。SQLite・PostgreSQL の両方）:

| 組   | 番号                   | 内容                           | 要るアプリ                               |
| ---- | ---------------------- | ------------------------------ | ---------------------------------------- |
| 標準 | `0027_record_comments` | コメントの表 `record_comments` | コメントを取り込むアプリだけ             |
| 参加 | `0012_record_comments` | 同上                           | 同上（共通の利用者管理に参加するアプリ） |

- 番号が自分の migration と重なるときは、取り込む側の番号を自分の最大の次に変えます。
- 戻せる条件: migration を足さなければ、依存とコードを戻すだけで戻せます。足したときは、新版を本番の DB で最初に起動した後は旧版で開けないので、更新前のバックアップ（DB と添付の一組）の復元が要ります。**業務を再開した後は、そのまま復元しないでください**（更新後のレコードの変更・添付・監査ログも消えます）。先に全部の書き込みを止め、今の DB と添付を保全してから、方針を決めます（[例 32](docs/upgrading.md#例-32-v1600--v1700検証の理由の通知とコメントまとめて編集など)の「旧版へ戻すとき」）。v16.0.0 のバックアップは v17.0.0 に戻せます。
- 設定・配布資産の変更: なし。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm test` / `pnpm build` / `pnpm verify:architecture` / `cargo test`。
2. 入力の検証で断られる操作をして、通知に理由が出ること。`validation failed` の文面に頼る処理が残っていないこと。
3. 縦積みの入力欄のある画面の見た目。
4. 表記ゆれを取り込んだら、一覧の検索が失敗しないこと（自分でプールを作っているアプリは特に）。
5. コメントを取り込んだら、書いて、直して、消せること。親を完全に消すとコメントも消えること。

### セキュリティ

配布物のコードの修正はありません。依存の更新だけです。タグを上げても、自分のロックファイルの間接の依存は古いまま残ります（確かめ方と上げ方は[例 32](docs/upgrading.md#例-32-v1600--v1700検証の理由の通知とコメントまとめて編集など)の手順 1）。

- `zbus` を 5.19.3 に上げました（RUSTSEC-2026-0752。Linux のデスクトップ版だけ）。自分の `Cargo.lock` に `zbus` があるアプリは `cargo update -p zbus --precise 5.19.3` を実行してください。
- `minimatch` を 11.0.31 に上げました（GHSA-p9q2-3w37-w9wr。開発の道具だけ）。自分の `pnpm-lock.yaml` を持つアプリは `pnpm update -r minimatch --depth Infinity` を実行してください。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`855259ea924698958268ab43c89dc3dd02c00d60`）で [run 53175460847](https://github.com/tyaro/banto/actions/runs/53175460847) が成功。
  - 同じコミットのタグ `v17.0.0` で [run 53177702126](https://github.com/tyaro/banto/actions/runs/53177702126) が成功。
  - この 2 回の npm の検証に `@banto/comments` は入っていない（検証用の見本に足したのはタグの後）。タグから導入して型検査とビルドが通ることは、手元の Windows で確かめた。
- タグ経由の検証環境は Node.js 26.15.1、pnpm 10.33.0、Svelte 5.63.0、SvelteKit 3.7.0、Vite 8.4.6、vite-plugin-svelte 7.4.0、TypeScript 6.0.3、Rust 1.101.0（4fe83d837 2026-12-22）。
- 同じコミットで [CI](https://github.com/tyaro/banto/actions/runs/53175412736)・[Tauri check](https://github.com/tyaro/banto/actions/runs/53175412843)・[Template acceptance](https://github.com/tyaro/banto/actions/runs/53175412821) が成功。
- 公開前に、main `d45ca4ee` で実機を確認した（Windows 11。デスクトップ版は新しい DB と v16.0.0 の DB からの更新、NVDA は Edge）。見た範囲と見ていない範囲は [#757 の記録](https://github.com/tyaro/banto/issues/757#issuecomment-8286448276)。
- 例 32 の手順を、実際の派生アプリで通しては確かめていない。

### 変更の一覧

以下は PR ごとの記録です。「まだどこからも使っていない」などの途中の状態や、後の PR で変わった説明を含みます。取り込みの判断は上の案内と[例 32](docs/upgrading.md#例-32-v1600--v1700検証の理由の通知とコメントまとめて編集など)を使ってください。

- docs(publishing, dock-svelte): 非推奨の予告の決まりを定めた（#1336。[publishing.md](docs/publishing.md#非推奨の予告)）。公開 API を消すときは、予告した版のリリースから 90 日以上残し、その後の major で消す。
  - **非推奨（2027-02-24 以降の最初の major で消す）**: `@banto/dock-svelte` の `computeDropRegion`（v9.2.0 から）、`DockState.isPinned`・`setPinned`、`DockMessages` の `pinWindow`・`unpinWindow`、`FloatingWindow.pinned`（v7.7.0 から）。これまでの「次の major で消す」を、日付に直したもの。代わりは `crossButtons` と `hitGuideButton`、`isLocked`・`setLocked`、`lockWindow`・`unlockWindow`、`locked`。保存済みの配置の `pinned` は、消した後も読む。
  - **消費側への注意**: 今回の版で追従は要らない（API は消していない）。
- docs(repo): 不具合の報告・要望は Issue で受け、プルリクエストは先に Issue で相談してもらう方針を `CONTRIBUTING.md` に書いた（#1340）。
  - **B（コピーしたテンプレート）**: `CONTRIBUTING.md` は取り込まない（窓口が banto のもの）。`pnpm scaffold` は、`SECURITY.md` と同じく README の案内と一緒に消す（自分の内容に書き換えてあれば、どちらも残す）。
- fix(forms): `multiselect` と `file` の欄で、「入力必須」・ヘルプ・エラーの文を NVDA が読まなかったのを直した（#1349）。NVDA は `fieldset`（`group`）の説明を読まないので、先頭の選択肢と「ファイルを選択」のボタンにも同じ `aria-describedby` を付けた。見た目は変わらない。
  - **消費側への注意**: `multiselect` の先頭の選択肢と `file` のボタンに、アクセシブルな説明（入力必須・ヘルプ・エラー）が付く。説明を完全一致で見ている試験は直す。
  - **A（クレート）**: 変更なし。`@banto/forms` を直した。
  - **B（コピーしたテンプレート）**: 変更なし。
- feat(charts): `LineChart`・`BarChart`・`PieChart`・`ScatterChart` に、チャートの値を表で読む切り替えを足した（#1350）。任意の prop `tableToggle`（既定 `false`）を渡すと、グラフの下に「表で見る」のボタン（状態は `aria-pressed`）が出て、押すとグラフと同じ高さの表に入れ替わる。値は吹き出しと同じ書式で、1 ページは 500 行・2,000 セルまで（系列が 20 を超えるときは「区分・系列・値」の縦長）。開閉は `onTableOpenChange(open)` で受け取れる。`tableToggle` を渡さなければ、見た目も DOM も変わらない。テンプレートの画面ではまだ有りにしていない。
  - **消費側への注意**: `ChartMessages` に任意の項目が増えた（表の切り替え・ページ・列の見出し。既定は日本語）。`Required<ChartMessages>` を返すコードは、足さないと型検査が通らない（実行時の動きは変わらない）。表を出している間はグラフの `<svg>` が DOM から無くなるので、SVG を書き出すボタンがあるアプリで `tableToggle` を有りにするときは、`onTableOpenChange` を受けてそのボタンを使えなくする。
  - **A（パッケージ）**: `@banto/charts` の `core/table.ts`・`internal/ChartTable.svelte`（新規）、`internal/ChartContainer.svelte`、4 種のチャート、`messages.ts`。
  - **B（コピーしたテンプレート）**: `src/lib/banto/chartMessages.ts` は `Required<ChartMessages>` を返すので、文言の追加が要る。合わせて `messages/ja.json`・`messages/en.json` の `charts.table*`。
- feat(charts): `ComboChart`・`StackedAreaChart`・`RadarChart`・`Heatmap`・`Histogram`・`ParetoChart`・`BoxPlot`・`GanttChart` にも、値を表で読む切り替え（任意の prop `tableToggle`、既定 `false`。`onTableOpenChange(open)`）を足した（#1350）。値は吹き出しと同じ書式。積み上げ面の表には合計が付く（あわせて、正と負の値が混ざるときに、吹き出しの「合計」が誤っていたのを直した）。あわせて全種類の表に「更新を止める」を足した。表を開いている間にデータが変わると表の下に出て、止めている間は押した時点の内容のままになる（読んでいる行が古くなって消えない）。`tableToggle` を渡さなければ、見た目も DOM も変わらない。テンプレートの画面ではまだ有りにしていない。
  - **消費側への注意**: `ChartMessages` に任意の項目が増えた（更新の一時停止と、ヒートマップ・ヒストグラム・箱ひげの列の見出し。既定は日本語）。`Required<ChartMessages>` を返すコードは、足さないと型検査が通らない（実行時の動きは変わらない）。表を出している間はグラフの `<svg>` が DOM から無くなるので、SVG を書き出すボタンがあるアプリで `tableToggle` を有りにするときは、`onTableOpenChange` を受けてそのボタンを使えなくする。
  - **A（パッケージ）**: `@banto/charts` の `core/table.ts`・`internal/ChartTable.svelte`、8 種と既存 4 種のチャート、`messages.ts`。
  - **B（コピーしたテンプレート）**: `src/lib/banto/chartMessages.ts` は `Required<ChartMessages>` を返すので、文言の追加が要る。合わせて `messages/ja.json`・`messages/en.json` の `charts.table*`。
- feat(template): ダッシュボードとチャート見本のチャートを「表で見る」に対応させた（#1350）。グラフの下のボタンを押すと、同じ場所の表で値を読める（ゲージと KPI の帯の Sparkline は対象外）。全画面の表示（キオスク）ではボタンを出さない。別ウィンドウの SPC は、ヒストグラムを表で出している間「SVGエクスポート」が使えない。あわせて `@banto/charts` の表のボタンを高くし（`--banto-control-height-sm`。標準 28px、タッチ向けの密度 40px）、低いグラフや狭い枠でも表の見出しと 2 行ぶんの高さを取るようにした（足りないときは、表がグラフより高くなる。見出しと行は折り返さない）。更新を止めている間は、表の読み上げの名前に「更新を止めています」が付く。
  - **消費側への注意**: 版を上げるだけでは、チャートの見た目は変わらない（`tableToggle` を渡したチャートだけが対象）。
  - **A（パッケージ）**: `@banto/charts` の `internal/ChartContainer.svelte`・`internal/ChartTable.svelte`。
  - **B（コピーしたテンプレート）**: 取り込まなくても動きは変わらない。同じようにするときは、`src/lib/components/dashboard/charts/` の 7 つのウィジェット（`MonthlyWidget`・`CategoryStockWidget`・`PriceBucketsWidget`・`ScatterWidget`・`StackedBarWidget`・`TrendWidget`・`SpcWidget`）と `src/routes/(app)/chart-gallery/+page.svelte` の各チャートに `tableToggle={!settings.kiosk}` を足し、`SpcWidget.svelte` の書き出しボタンを `onTableOpenChange` で `disabled` にする。チャートの下にボタンの行が増えるので、画面の基準画像を持つアプリは撮り直す。
- fix(attachments, pdf-viewer): 添付欄と PDF の表示を、読み上げソフトとキーボードで使いやすくした（#1355）。添付の「開く」「ダウンロード」「削除」の名前（画像のサムネイルのボタンも）にファイル名を入れ、時間のかかる送信の始まりと、追加した件数を読み上げる。送信中の「アップロード」と、PDF の端での「前／次のページ」「縮小」「拡大」は `disabled` でなく `aria-disabled` にし、フォーカスが外れないようにした。見た目は変わらない。
  - **消費側への注意**: 添付のボタンのアクセシブルな名前が「`ファイル名: 削除`」の形になる。名前を完全一致で見ている試験は直す。`AttachmentsMessages` に任意の `uploaded`・`actionLabel` を足した（渡さなければ日本語の既定）。端の PDF のボタンと送信中の「アップロード」は `button.disabled` が `false` になる（`aria-disabled` を見る）。
  - **A（クレート）**: 変更なし。`@banto/attachments`・`@banto/pdf-viewer-svelte` を直した。
  - **B（コピーしたテンプレート）**: `messages/ja.json`・`en.json` に `attachments.uploaded`・`attachments.actionLabel` を足し、`src/lib/banto/attachmentsMessages.ts` に 2 行足す。入れないと型検査が通らない（`Required<AttachmentsMessages>`）。
- fix(attachments): 添付をダウンロードしている間と、削除した後に、キーボードのフォーカスが外れないようにした（#1355）。押したボタンは待っている間 `disabled` でなく `aria-disabled` になり、フォーカスが残る。印はファイルごとに持つので、複数のファイルを並行して操作しても、待っているファイルは押せないまま。一覧を読み直すとき（削除・送信の後）にフォーカスが一覧の中にあれば、「アップロード」のボタンへ移す。削除の後に、前の「〜件を追加しました」がもう一度読まれることも無くした。
  - **消費側への注意**: 「ダウンロード」「削除」が処理中に `disabled` になることを見ている試験やスタイルは、`aria-disabled="true"` に直す。
  - **A（パッケージ）**: `@banto/attachments` の中だけの変更。props と文言は変わらない。
  - **B（コピーしたテンプレート）**: 変更なし。
- fix(attachments): 添付のパネルが閲覧専用に変わるとき（権限の変更）、閲覧専用のまま別のレコードに替わるとき、読み込みの「再試行」を押したときに、消えるボタンにあったフォーカスが失われないようにした（#1355）。「アップロード」のボタンがあればそこへ、無ければパネルの見出しへ移す。あわせて、権限だけが変わったときに、同じレコードの一覧を読み直さないようにした。削除の確認に答える前に、閲覧専用に変わるか別のレコード（または別の `client`）に替わったときは、「削除」を押しても削除を送らない。送った後に替わったときは、新しい一覧を読み直さず、前のレコードのエラーも出さない。`client` だけが替わったときも一覧を読み直す（前の `client` の一覧から、新しい `client` の同じ ID の別のファイルを削除できてしまうため）。
  - **消費側への注意**: 多くは追従は要らない。描画のたびに `client` を作り直して渡していると、そのたびに一覧を読み直すので、同じオブジェクトを渡し続ける。パネルの見出し（`h2`）に `tabindex="-1"` が付く（Tab では止まらない）。
  - **A（パッケージ）**: `@banto/attachments` の中だけの変更。props と文言は変わらない。
  - **B（コピーしたテンプレート）**: 変更なし。
- feat(grid-svelte, admin-core): クライアント側の一覧にも、検索の表記ゆれを畳む指定を足した（#1357。[設計メモ](docs/design/search-normalization-design.md) §8）。`@banto/grid-svelte` は列の `GridColumn.searchFold`、`@banto/admin-core` の InMemory は `InMemorySeed.foldedFields`。指定した列・項目のクイック検索（`searchRows`）・`contains`・`starts_with` だけが、値と検索語の両方を畳んで比べる。`eq`・`in`・`between`・並べ替えと、server モードで送る `ListParams` は今までどおり。InMemory の `foldedFields` の項目は、`searchFields` に無くてもクイック検索の対象になる（サーバーの `folded_text_column` と同じ）。見本アプリと生成器の指定は後の版で足すので、この版ではどの画面の検索も変わらない。
  - **消費側への注意**: 指定するまで何も変わらない。指定する場合は次の 2 つに注意する。
    - サーバーで絞る一覧には効かない。サーバーの `ColumnMap::folded_text_column` と同じ列に付けて揃える（InMemory の `foldedFields` も同じ）。
    - 畳む列では、大文字と小文字を同じに扱うのは ASCII と全角の英字だけで、`É` と `é` は別の字になる。`null` の値は、空の語の `contains`・`starts_with` にも当たらない。
  - **A（crate を依存に取る）**: 上の注意のほかに変更は要らない。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い。
- feat(storage, core): 一覧の検索で表記ゆれを畳む列の指定 `ColumnMap::folded_text_column(field, sql_column)` を足した（#1357。[設計メモ](docs/design/search-normalization-design.md) §7）。`text_column` と同じくクイック検索の対象になり、この列のクイック検索・`contains`・`starts_with` だけが、列と検索語の両方を `banto_core::search_fold::fold` の規則で畳んで比べる（`ｱﾌﾞﾗ`・`あぶら`・`アブラ`、`Ａ１`・`a1` が互いに当たる）。`eq`・`in`・`between`・並べ替えは今までどおり。SQLite は関数 `banto_fold`、PostgreSQL は `translate` と `replace` の式で列を畳む。PostgreSQL の式は `banto-core` の表から作る（そのために `banto_core::search_fold::single_char_mappings`・`mark_compositions` を公開した）。指定されているかは `ColumnMap::is_folded(field)` で分かる。見本アプリ・InMemory・グリッドの列の指定は後の版で足すので、この版ではどの画面の検索も変わらない。
  - **消費側への注意**: 列を `folded_text_column` で登録するまで、何も変わらない（`column`・`text_column` の SQL と結果は同じ）。登録する場合は次の 2 つに注意する。
    - 畳む列では、大文字と小文字を同じに扱うのは ASCII と全角の英字だけ。`É` と `é` は別の字になる（`text_column` は `LOWER` を通すので、PostgreSQL ではロケール次第で同じになっていた）。
    - SQLite のプールを自分で作っている場合（`banto_storage::sqlite::connect`・`Db::connect_sqlite` を通らない）は、`after_connect` で `banto_storage::sqlite::register_search_functions` を呼んでおく。登録していない接続で畳む列を検索すると `no such function: banto_fold` で失敗する。
  - **A（crate を依存に取る）**: 上の注意のほかに変更は要らない。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い。
- feat(add-resource): `pnpm banto add resource` が作るリソースの `text`・`textarea` の欄は、既定で検索の表記ゆれを畳むようにした（#1357。[レシピ](docs/recipes/add-resource.md)）。フィールド定義の欄の `searchFold: false` で外せる。生成するのは `column_map()` の `folded_text_column`、画面の定義の `list.columns` の `searchFold: true`、単体テスト 1 つ。
  - **消費側への注意**: 生成済みのリソースは変わらない。これから生成するリソースは、検索が今までより広く当たる。SQLite のプールを自分で作っている場合（`banto_storage::sqlite::connect`・`Db::connect_sqlite` を通らない）は、`after_connect` で `banto_storage::sqlite::register_search_functions` を呼ぶ（呼ばないと `no such function: banto_fold` で失敗する）。
  - **A（crate を依存に取る）**: 変更は要らない。
  - **B（コピーしたテンプレート）**: 取り込むのは `scripts/lib/add-resource-names.mjs`・`add-resource-rust.mjs`・`add-resource-frontend.mjs`（試験を持っていれば `scripts/add-resource.test.mjs` も）。生成物が使うので、`folded_text_column` を持つ版の `banto-storage` と、列の `searchFold` を持つ版の `@banto/grid-svelte` が要る。
- feat(core): 検索の表記ゆれを畳む関数 `banto_core::search_fold::fold` と、後で SQLite・PostgreSQL・TypeScript と共有する対応の例 `crates/banto-core/testdata/search-fold-parity.json` を足した（#1357。[ADR-0046](docs/adr/0046-sqlite-search-function.md)）。全角の英数字・記号と半角カナの幅をそろえ、ひらがなをカタカナに、ASCII と全角の英字の大文字を小文字にし、かなの分かれた濁点を合成する。まだどの検索も呼んでいないので、アプリの動きは変わらない。
  - **消費側への注意**: 追従は要らない。公開の関数が増えただけで、依存も増えていない。
  - **A（crate を依存に取る）**: 変更は要らない。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い。
- feat(admin-core, grid-svelte): 検索の表記ゆれを畳む TypeScript の関数 `searchFold` を足した（#1357）。規則は `banto_core::search_fold::fold` と同じで、同じ対応の例 `crates/banto-core/testdata/search-fold-parity.json` で確かめる。原本は `packages/admin-core/src/search-fold.ts`、grid-svelte は `pnpm sync:search-fold` が書く写しで、違えば CI の `pnpm check:search-fold` が落とす。パッケージからは公開していない。まだどの検索も呼んでいないので、アプリの動きは変わらない。
  - **消費側への注意**: 追従は要らない。公開の面も依存も増えていない。
  - **A（パッケージを依存に取る）**: 変更は要らない。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い。
- feat(storage): SQLite の接続に、検索の表記ゆれを畳む SQL の関数 `banto_fold` を登録するようにした（#1357。[ADR-0046](docs/adr/0046-sqlite-search-function.md)）。中身は `banto_core::search_fold::fold` を呼ぶだけ。`banto_storage::sqlite::connect`・`connect_memory`（`Db::connect_sqlite`・`connect_sqlite_memory`）が開くプールは、どの物理接続にも自動で登録する。自分でプールを作る場合のために、登録だけの関数 `banto_storage::sqlite::register_search_functions`（別名 `banto_storage::register_sqlite_search_functions`）を公開した。このために `banto-storage` が `libsqlite3-sys` を直接の依存にした（feature `sqlite` の内側だけ。sqlx が引く 0.40.0 と同じ版で、`Cargo.lock` の crate は増えない）。`unsafe` は `crates/banto-storage/src/sqlite_search_fn.rs` の 1 ファイルだけ。まだどの検索の SQL もこの関数を使っていないので、アプリの動きは変わらない。
  - **消費側への注意**: 今すぐの追従は、下の 1 つ目に当たる場合だけ。
    - `libsqlite3-sys` を自分の `Cargo.toml` で直接指定している下流は、今までどおり banto と同じ版（0.40）にそろえる。`links = "sqlite3"` なので、ずれると黙って 2 つの SQLite が入るのではなく、ビルドが失敗する。
    - SQLite のプールを自分で作っている下流（`SqlitePoolOptions` を直接使う。`banto_storage::sqlite::connect`・`Db::connect_sqlite` を通らない）は、この版では何もしなくてよい。後の版で検索が `banto_fold` を使い始めると、登録していない接続の一覧の検索は `no such function: banto_fold` で失敗するので、そのときまでに `after_connect` へ 1 行足す: `.after_connect(|conn, _meta| Box::pin(banto_storage::sqlite::register_search_functions(conn)))`。先に足しておいても害は無い。
    - `banto_fold` を表の定義（索引・生成列・トリガー・ビュー・`CHECK`）には使わない。使うと、関数を登録していない道具（`sqlite3` コマンドなど）でその DB を書けなくなる。
  - **A（crate を依存に取る）**: 上の注意のほかに変更は要らない。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い（テンプレートの `Cargo.toml` は変えていない）。
- feat(admin-template, admin-services): 見本アプリの一覧の検索で、表記ゆれを畳むようにした（#1357。[設計メモ](docs/design/search-normalization-design.md) §8）。`items` の `name`、`quotes` の `title`・`customer`、ごみ箱の `title` のクイック検索・`contains`・`starts_with` で、`ｱﾌﾞﾗ`・`あぶら`・`アブラ`、`Ａ１`・`a1` が互いに当たる。`eq`・`in`・`between`・並べ替え・監査ログは今までどおり。指定の仕方は [レシピ](docs/recipes/add-resource.md)。
  - **消費側への注意**: 上の列の検索は、今までより広く当たる。`É` と `é` は別の字になる（PostgreSQL では、今までロケール次第で同じになっていた）。大量のデータ向けではない（全行を読む）。
  - **A（crate を依存に取る）**: 変更は要らない。`banto-admin-services` のごみ箱の一覧（`TrashService`）は、既定では今までどおり畳まない。畳むには `TrashService::new(db).with_folded_search()` とし、画面の `title` の列に `searchFold` を付ける。SQLite のプールを自分で作っている場合（`banto_storage::sqlite::connect`・`Db::connect_sqlite` を通らない）は、`after_connect` で `banto_storage::sqlite::register_search_functions` も呼ぶ（既に `after_connect` があれば、その中で呼ぶ）。呼ばないと、畳む検索が `no such function: banto_fold` で失敗する。
  - **B（コピーしたテンプレート）**: 取り込むと検索が変わる。同じ列に 3 つを揃えて取り込む。サーバーは `core/src/items.rs`・`core/src/quotes.rs` の `column_map()`（`folded_text_column`）と `core/src/trash_wiring.rs`（`with_folded_search()`）、画面は `src/lib/banto/resources/items.ts`・`quotes.ts` と `src/routes/(app)/trash/+page.svelte` の列の `searchFold: true`、デモは `src/lib/banto/setup.ts`・`quotes/demoQuotes.ts` の `foldedFields`。自分でプールを作っていれば A の登録も要る。
- fix(admin-template,forms): 編集できない人（閲覧者）の詳細は、ページ名を「{resource}の詳細」にし、「保存」ボタンと必須の印を出さない。登録の権限が無い人が `/<path>/new` を開くと、入力欄ではなく権限が無いことと一覧へ戻る操作を出す。削除の確認は、消すレコードの名前を示し、元に戻せる（ごみ箱に入る）か戻せないかを添える（分からないときは添えない）。一括削除の確認も同じ。確認を省く条件は変わらない。保存の途中（保存後の読み直しを含む）は「削除」を押せず、確認に出した版だけを削除する（#1361）。
  - `BantoForm` に任意の `readOnly` を足した（欄を無効にし、送信ボタンと必須の印を出さず、送信しない）。指定しなければ今までと同じ。
  - **消費側への注意**: 文言のキー `resource.deleteConfirm`・`resource.deleteConfirmUnsaved` を削除し、`resource.deleteConfirmRecord`・`resource.deleteConfirmUnsavedRecord`（`{name}`）に替えた。古いキーに保存した画面の文言の上書きは使われなくなるので、新しいキーで入れ直す。`resource.detailTitle`・`resource.deleteRestorable`・`resource.deleteIrreversible` も足した。キーが変わるので、画面とサーバーの両方をビルドし直す。
  - **B（コピーしたテンプレート）**: `packages/forms` の更新に加えて、`apps/admin-template/` の `src/lib/resource/{ResourceDetail,ResourceListPage}.svelte`・`{deleteConfirmText,recordPageTitle,trashAvailability}.ts`、`src/lib/navigation.ts`、`src/lib/components/Header.svelte`、`messages/{ja,en}.json` を取り込む。`src/routes/(app)/*/[id]/+page.svelte`（生成したリソースの分も）は `PageHeader` の `title` を `recordPageTitle(<resource>, sessionStore.role)` にする。生成器を使うなら `scripts/lib/add-resource-frontend.mjs` も。
- feat(audit): 監査ログをまとめて書く口 `AuditLogService::record_many` を足した（#1362。一括編集の 1 つ目。まだどこからも呼ばない）。渡した項目を渡した順に 1 トランザクションで入れ（全部か無しか。複数行の INSERT を 76 行ずつ）、保留（ADR-0019）ありでは待ちの上限を呼び出し全体で 1 回にする。失敗・時間切れなら全部の項目を保留し、時間切れのトランザクションが後から確定しても流し込みで二重にならない。保留の残りが足りないときは入る分だけ保留して残りを `dropped` に、書けなかったファイルは `failed` に数え、ログは 1 回の呼び出しで 1 行。「全部か無しか」と順序は、そのトランザクションで入ったときの約束（保留から戻す分は 1 件ずつ入る）。`record_many_confirmed` は全部が DB か保留に残ったと確かめられたかを返し（`false` は失われた証拠ではない）、`try_record_many` はエラーを返す（保留しない）。`banto-server` に、同じ主体・同じ操作で記録ごとの行を書く `routes::record_writes`・`record_writes_as` を足した。決定は [ADR-0019](docs/adr/0019-audit-spool.md) の 15。
  - **消費側への注意**: 追従は要らない。既存の `record`・`record_confirmed`・`try_record` と保留ファイルの形は変えていない。migration は無い。
  - **A（crate を依存に取る）**: `banto-admin-services` に `AuditLogService::record_many`・`record_many_confirmed`・`try_record_many`、`banto-server` に `routes::record_writes`・`record_writes_as` を追加した（追加だけ）。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い。
- feat(generator): `pnpm banto add resource` のフィールド定義に `"bulkEdit": ["項目名", ...]` を足した（#1362。一括編集の 4 つ目）。書くと、生成したリソースに見本の `items` と同じ一括更新が出る: サービスの `bulk_update` と変えてよい項目だけの型 `<行の型>BulkChanges`、`POST /api/<name>/bulk-update`、Tauri の `<name>_bulk_update`、監査の行を作る `<singular>_bulk_update_audit_rows`、`verify-architecture` の `DUAL_PATH` と Route table の行、リソース定義の `bulkEdit`、それぞれの試験。版は必須で 1〜1,000 行、全部か無しか（版が古い・行が無いは 409、変えた後の姿を 1 件の更新と同じ関数で検証して 422）、指定していない項目・同じ ID が 2 回・空の `changes` は 400。送らなかった項目は変えず、`null` は任意の text・textarea・number・date を空にする（必須の項目と checkbox の `null` は 400）。同じ値の行は書かず `unchanged` に数え、版は書いた行だけ上がる。行のロックは ID の昇順、変更の知らせは書いたときに 1 回、監査は書いた行ごとに `update` を 1 行（`bulk: { id, count }` つき）。editor 以上で、`machineTokens` つきのリソースでも機械用トークンは使えない（401）。指定の誤り（配列でない・空・文字列でない・重複・無い項目・`id`・`updatedAt`・`version`・値が 1 つしか無い必須の number）と、新しく使う名前の重なりは、生成の前に断る。`trash`・`machineTokens` と一緒に使える。受け入れ（`template-acceptance.yml`）のフィクスチャ `sensors`・`memos`・`gauges` に指定を足し、`memos` の一括更新を PostgreSQL（`generated_pg.rs`）と E2E でも通す。テンプレートの `src-tauri/src/tests.rs` は、生成した `<name>_bulk_update` を「リソースの試験が呼んでいるコマンド」として見つけるようにした。レシピ（[add-resource](docs/recipes/add-resource.md)）と下流への案内（[downstream-notes](docs/downstream-notes.md)）に書いた。
  - **消費側への注意**: 追従は要らない。`bulkEdit` を書かなければ、生成物は今までと 1 文字も変わらない。書くときは、一意の値の項目を指定しないことと、監査が書いた行ごとに増える（1,000 行の一括編集を 100 回で、保持の既定の 100,000 行に届く）ことに気をつける。画面の一括削除（`bulkDelete`）は今までどおり生成しない。
  - **A（crate を依存に取る）**: 変更は無い。
  - **B（コピーしたテンプレート）**: `bulkEdit` つきで生成するなら、先に #1362 の 1〜3 つ目（`record_writes`・`core/Cargo.toml` の `uuid`・`updateMany`・一覧の「まとめて編集」）を取り込み、`scripts/lib/add-resource*.mjs`（`add-resource-bulk.mjs` が増えた）を写す。`src-tauri/src/tests.rs` を写しているなら、`called_by_its_resources_own_test` の一覧に `"_bulk_update"` を足す（古いままだと、生成のあとに `a_pending_password_change_is_refused_by_every_command_but_the_named_ones` が落ちる）。
- feat(admin-core,admin-template): 一覧に「まとめて編集」を足した（#1362）。`DataProvider` に省略可能な `updateMany(resource, { kind: 'ids', items: [{ id, version }], changes })` を足し（応答は `{ updated, unchanged }`。版は型でも必須）、http（`POST /api/{resource}/bulk-update`）・tauri（`{resource}_bulk_update`）・InMemory の 3 つに実装した。http と tauri は、件数が 0 以上の整数でない・合計が頼んだ行の数と違う応答を、読めない応答の `ProviderError`（`kind: 'other'`）にする。InMemory はサーバーと同じ決まり（全部か無しか、版が違う・行が無いは 409、値の検証、同じ値の行は書かず `unchanged`、書いたときだけ変更の知らせを 1 回）で、`InMemorySeed.bulkUpdate`（変えてよい項目と値の検査）を新しく受け取る。テンプレートはリソース定義に `bulkEdit`（変えてよい項目の名前）を足し、`items` は `['stock', 'price']`。判断の関数は `lib/resource/bulkEdit.ts`。一覧で行を選ぶと帯に「まとめて編集」が出る（定義の `bulkEdit`・`provider.updateMany`・更新の権限がそろうとき。削除が使えなくても行を選べる）。ダイアログ（`lib/resource/BulkEditDialog.svelte`）で変える項目を選んで値を入れ、件数のボタンで送る。既定値は入れず、必須が空なら送らない。409 は一覧を読み直して送り直させず、結果が分からないときは閉じて選択を外し、読み直す（自動では送り直さない）。文言 `resource.bulkEdit*` を `messages/ja.json`・`en.json` に足した。 「断られた」と扱うのは、状態コードと誤りの本文がそろった答え（400・401・403・404・409・422）だけで、500 番台や欠けた本文は「読めない応答」にする。InMemory は、版の無い行の一括更新を断る。
  - **消費側への注意**: 追従は要らない。`updateMany` を持たない自前の provider はそのまま動き、`bulkEdit` を書かないリソースの画面は変わらない。`bulkEdit` を書いたリソース定義は、`readonly`・計算項目・`file`・`dependsOn` を持つ項目・ほかの項目の `dependsOn` が挙げる項目・無い名前・重複・空の配列だと、`defineResource` が例外を投げる。
  - **A（crate を依存に取る）**: 変更は無い（`@banto/admin-core` の追加だけ）。
  - **B（コピーしたテンプレート）**: 取り込むなら `lib/resource/bulkEdit.ts`、`lib/resource/types.ts`（`bulkEdit` と `defineResource` の検査）、`lib/banto/resources/items.ts`、デモ用の `lib/banto/setup.ts`、`scripts/scaffold.mjs`、`lib/resource/BulkEditDialog.svelte`、`lib/resource/ResourceListPage.svelte`（帯のボタンは snippet `bulkActions` にまとめた）、`messages/ja.json`・`en.json`。画面の基準画像 `items-bulk-edit-dialog-*` が増える。
- feat(admin-template): 選んだ商品の項目をまとめて変える口 `POST /api/items/bulk-update` と Tauri の `items_bulk_update` を足した（#1362。一括編集の 2 つ目。画面・provider・生成器はまだ無い）。要求は `{ "kind": "ids", "items": [{ "id", "version" }], "changes": { "price"?, "stock"? } }`、応答は `{ updated, unchanged }`。editor 以上で、機械用トークンは使えない。1 トランザクションで全部か無しか: ID の昇順に行をロックし、1 行でも版が古い・行が無い（ごみ箱の中も）なら 409、1 件の更新と同じ検証（同じ関数）に落ちるなら 422 で、何も変えない。版は必須で、送った項目だけが変わる。知らない項目・`null`・版の無い行・空の `changes`・0 行・1,000 行を超える・同じ ID が 2 回は 400（両経路とも同じ形）。すでに同じ値の行は書かず、版・更新日・監査を動かさない。監査は書いた行ごとに `update` を 1 行（1 件の更新と同じ `detail` に `bulk: { id, count }` を足す）、`record_writes` でまとめて書く。変更の知らせは 1 回の操作で 1 回。
  - **消費側への注意**: 追従は要らない。既存の口の応答は変えていない。migration は無い。記録ごとの履歴で `detail.bulk` を見れば、同じ操作で変わった行をまとめられる（`bulk.id` が同じ）。
  - **A（crate を依存に取る）**: 変更は無い。
  - **B（コピーしたテンプレート）**: 取り込むなら `core/src/items.rs`（`bulk_update`・`BulkUpdateRequest`・`item_bulk_update_audit_rows`。検証は `item_field_errors` に寄せた）・`core/src/rest/items.rs`・`core/Cargo.toml`（`uuid`）・`src-tauri/src/lib.rs`（`items_bulk_update`）・`scripts/verify-architecture.mjs`（`DUAL_PATH`）。自分のリソースに足すときは、`items` を手本に、変えてよい項目だけの型（`deny_unknown_fields`）を作る。
- fix(admin-template): 商品の一括削除が、行を ID の昇順にロックするようにした（#1362）。今までは頼まれた順で、500 行を超えると 500 行ずつ別の文でロックしていたので、同じ行を逆の順で挙げた 2 つの一括削除が PostgreSQL で重なると、互いのロックを待ち合って片方がデッドロックの検出で失敗し得た（コードを読んだ判断で、再現はしていない）。一括更新と同じ順にそろえた。応答（`deleted`・`trashIds` の順）と 409 の出し方は変わらない。SQLite は書き込みを 1 つずつ通すので影響しない。
  - **消費側への注意**: 追従は要らない。
  - **B（コピーしたテンプレート）**: 取り込むなら `core/src/items.rs`（`ids_in_lock_order`・`lock_items_by_id!`）。`items` を手本に一括削除を足したリソースは、行を読む `SELECT ... FOR UPDATE` に `ORDER BY id` を足し、ID を並べてから分ける。
- feat(admin-template,comments): 親のレコードを完全に消すと、そのコメントも消えるようにした（#1365。2 つ目の後半）。ごみ箱の「完全に消す」と期限切れの掃除、ごみ箱を通らない削除・一括削除（REST と Tauri の両方）で、そのレコードのコメントを消す。ごみ箱へ入れただけでは残り、戻せばそのまま見える。コメントを消せなくても削除と「完全に消す」は成功のままで、応答の形（`{ purged, attachmentsPending }`）は変わらない（コメントが残った行は `purged` に数え、`attachmentsPending` には入れない。次の掃除がやり直す）。監査の `detail` に `commentsRemoved` を、1 件以上のときだけ足す（items の `delete`・`bulk_delete` と、ごみ箱の `purge`。本文・書いた人は入れない）。
  - 取り残しの掃除を足した。「親の表にも、ごみ箱にも無い」コメント（書き込みと親の削除が重なって残ったもの、削除のあとの掃除が失敗したもの）を、ごみ箱の掃除の中で、リソースごとに 1 つの `DELETE` で消す。対象は `comment_wiring.rs` の `COMMENT_PARENTS` に書いたリソースだけで、ほかのリソースのコメントは消さない。消した件数は掃除の監査（`purge`）の `commentsRemoved` に入り、`comments` の知らせを 1 回出す。
  - ごみ箱の掃除（`TrashWiring::run`）は、`trash` に加えて `comments` の知らせでも動く。**やり残しがあるときは、知らせを待たずにもう一度走る**: 前の掃除から 1 時間たつ前に来た知らせを見送ったとき、掃除や「完全に消す」が失敗した・途中で中断された・添付を残したときは、1 時間が明けたところで走り直す（残っている間は 1 時間ごと）。削除の確定の後に要求が中断されたときと、親の無くなったコメントの取り消しが失敗したときも、掃除へ伝わる（`CommentLeftovers`）。最後まで通れば、今までどおり知らせだけを待つ。これはコメントを使わないアプリのごみ箱にも当てはまる（今までは、見送った分は次の知らせまで残った）。
  - `verify:architecture` の rule `comment-guard` に、経路とごみ箱の配線が `delete_for_record` を直接呼ばないこと、items の削除と一括削除が両方の経路で掃除を呼ぶことを足した。
  - **消費側への注意**: 既存の API の形は変わらない。監査の `detail` に `commentsRemoved` が増えることがある（`detail` を厳密に比べている試験は直す）。`TrashWiring` を自分で組み立てているアプリは、`TrashParts` に `comments`（`CommentsService`）を渡す（コメントを外したアプリには、この欄は無い）。`validate_comment_parent` を書き換えて親のリソースを足しているアプリは、`COMMENT_PARENTS` にも同じリソースと表を足す（足さないと、そのリソースは「対象外」と断られる）。
  - **A（crate を依存に取る）**: 追従は要らない（`banto-comments`・`banto-admin-services` の API は変えていない）。
  - **B（コピーしたテンプレート）**: コメントを取り込むなら、[#1510](https://github.com/tyaro/banto/pull/1510) の一覧に加えて `core/src/comment_wiring/cleanup_tests.rs` と `core/src/trash_wiring.rs` を取り込み（`core/src/comment_wiring.rs`・`core/src/rest/tests/comments.rs`・`src-tauri/src/tests/comments.rs` も変わっている）、`[scaffold:comments]` の印の区画（`core/src/items.rs`・`core/src/rest/items.rs`・`core/src/rest/tests/trash.rs`・`core/src/trash_wiring_tests.rs`・`core/src/bin/banto-serve.rs`・`core/tests/{pg_smoke,pg_attachments}.rs`・`src-tauri/src/{lib,tests}.rs`）を足す。`scripts/verify-architecture.mjs` と `scripts/scaffold.mjs` も取り込む。コメントを使わないアプリも、`core/src/trash_wiring.rs` を取り込めば、ごみ箱の掃除のやり直しが入る（印の区画 4 つは足さない）。
- feat(comments): レコードのコメント（経過メモ）のサービス層のクレート `banto-comments` を足した（#1365。1 つ目。テンプレートへの配線・migration・REST・Tauri・画面は次の PR）。作成・50 件ずつの新しい順の読み出し（続きは id で引くので、読み進める間に追加や削除があっても、既に見えていた行が重複したり飛んだりしない。後から確定した追加は先頭からの読み直しで出る）・版を比べる編集と削除・親ごとの一括削除を持つ。本文は改行を LF にそろえて前後の空白を除いた 1〜2,000 文字。書いた人の ID（`author_uid`）は直列化しないので、応答にも 409 の `current` にも出ない。表 `record_comments` はアプリが持つ（定義はクレートの doc）。SQLite が既定で、PostgreSQL は feature `postgres`。
  - **消費側への注意**: 追従は要らない。
  - **A（crate を依存に取る）**: 使うアプリは `banto-comments` を足し、クレートの doc の表の定義どおりの migration を持つ。ロール・親の実在と権限・監査・変更の知らせは、呼ぶ側が行う。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い（テンプレートへの配線は次の PR）。
- feat(comments): レコードのコメントの画面のパッケージ `@banto/comments`（`packages/comments`）を足した（#1365。3 つ目）。`CommentsPanel` は、入力欄と「書き込む」、新しい順の一覧（名前・日時・「編集済み」・本文）、`canEdit`・`canDelete` の行の「編集」「削除」、「前のコメントを読む」を出す。通信（`client`）・文言（`messages`）・削除の確認（`confirmDelete`）は外から渡し、`svelte` のほかは何も import しない（`dependencies`・`peerDependencies` は空）。テンプレートの画面への配線（`items` の見本・変更の知らせの接続）は、同じ #1365 の 4 つ目で足した。
  - 本文はただの文字として出す（改行は残す）。Enter は改行、送るのはボタンか Ctrl+Enter（Meta+Enter）。日本語の変換中は送らない。空白だけ・上限（既定 2,000 文字。サロゲートペアは 1 文字）超え・使えない文字は送らず、理由を入力欄に結び付けて出す。検査はサーバー（`banto-comments`）と同じ結果になる。
  - `revision` の値が変わると、出ている一覧・フォーカス・入力中の文・編集中の文とその `version` を残したまま読み直す。「前のコメント」を読んであれば、その範囲まで読んでから一度に入れ替える。読めなくなっていた（`not_found`・`forbidden`・`unauthorized`）ら一覧を消して理由を出し、通信の失敗なら一覧を残して知らせる。一覧の読み込みは 1 つずつ順に行い、古い答えで新しい一覧を上書きしない。
  - 409（`kind: 'conflict'`）のときは、編集中の文を残して今の本文を見せ、次の保存はその版で送る。編集中のコメントが無くなっていたら、文を読み取り専用で残し、保存はできなくする。何も書き換えずに「保存」したときは送らずに閉じる（「編集済み」を付けない）。削除は、確認の間に版や対象が変わっていたら送らない。
  - `client`・`resource`・`resourceId` が替わると、書きかけの文は持ち越さず、前の宛先への送信の答えで新しい画面を書き換えない。`ondirty`・`onbusy` は、送っていない文があるかどうかが変わったときだけ呼ぶ（離れるときの確認はアプリが出す）。
  - **消費側への注意**: 足すだけで、既存の API・画面・DB は変わらない。使うアプリは、`/api/comments`（Tauri は `comments_*`）を呼ぶ `CommentsClient` を自分で書いて渡す（テンプレートの見本は `apps/admin-template/src/lib/banto/commentsAdmin.ts`）。失敗は `{ body: { kind } }`（`@banto/admin-core` の `ProviderError` の形）で投げると、読めない・衝突を見分ける。
  - **A（crate・パッケージを依存に取る）**: 追従は要らない。使うなら、他の `@banto/*` と同じ入れ方（git タグ＋ `path:packages/comments`）で、このパッケージを含む版から取れる。
  - **B（コピーしたテンプレート）**: 追従は要らない。取り込むなら `packages/comments/` と、`scripts/scaffold.test.mjs` の登録の `'comments'`（画面へ配線する 4 つ目と一緒なら `ASSET_PACKAGES`、パッケージだけなら `EXCLUDED`）。
- feat(admin-template,comments): レコードのコメント（経過メモ）を、テンプレートの `items` の画面に出した（#1365。4 つ目）。詳細ページ（`/items/<id>`）と一覧のドロワーの、添付の下に `@banto/comments` の `CommentsPanel` が出る。書けるのは親を編集できる人（`editor` 以上）で、閲覧者は読むだけ。ブラウザーだけのデモと閲覧公開のセッションには出ない。
  - ほかの人が書いた・直した・消したコメントは、開いたままの画面に読み直しなしで出る（変更の知らせ `resource_changed` の `comments`）。親がごみ箱へ移ったとき・再接続の後も読み直す。入力中の文と編集中の文は残る。ナビの未確認のバッジは、コメントでは増えない。
  - 書きかけのコメントがあるまま詳細ページを離れる・ドロワーを閉じる・次のレコードへ移るときは、フォームの未保存と同じ確認が出る。フォームの保存に成功した後の一覧への移動も、書きかけがあれば確認する。レコードを削除した後の移動は確認しない。フォームの「未保存の変更があります」の表示は、フォームの入力だけを見る（今までどおり）。
  - 保存や送信の途中で画面を離れる・デスクトップのウィンドウを閉じるときの確認は、「変更を破棄して…」ではなく「すでに送信した操作は取り消せません」と伝える文言になった（`unsaved.sending*` の 5 つ。フォームや設定の保存中も同じ）。送信中でないときの確認は今までどおり。
  - `ResourceDetail` の `after`（`ResourceListPage` の `detailAfter`）の snippet が受け取る値に `setUnsaved(source, unsaved)` を足した。下に置いたパネルが「まだ送っていない物がある」と知らせると、離れるときの確認とドロワーの `hasPendingChanges()` に入る。3 つ目の引数 `sending`（送って返事を待っている）の間、ドロワーは取り消すかを聞かずに、終わるまで閉じない（フォームの保存中と同じ。`src/lib/resource/afterUnsaved.svelte.ts`）。
  - `items` 以外のリソースにもコメントを付ける手順を、レシピ `docs/recipes/add-comment-target.md` にした。ごみ箱を通らない削除で、どの親からもコメントを消せるように、`comment_wiring` に `sweep_parent_comments` と `CommentLeftovers::on` を足した（`items` の削除の動きは同じ）。
  - `pnpm scaffold` の `comments`（`full` 以外のプリセット）は、画面の配線（`items/ItemComments.svelte`・`src/lib/banto/commentsAdmin.ts`・`commentsMessages.ts`・文言の `comments.*`・依存の `@banto/comments`）も外す。添付とコメントのパネルは同じ snippet に並び、片方だけ外すともう片方が残る。
  - **消費側への注意**: 既存の API・DB は変わらない。`items` の詳細の下にパネルが 1 つ増える（`full` のまま使うアプリ）。`after`・`detailAfter` の snippet は、受け取る値が 1 つ増えただけで、今の書き方のまま動く。
  - **A（crate・パッケージを依存に取る）**: 追従は要らない。使うなら、`packages/comments/README.md` の `CommentsClient` を自分のアプリの通信で書いて渡す（テンプレートの `commentsAdmin.ts` が見本）。
  - **B（コピーしたテンプレート）**: 追従は要らない。取り込むなら、`src/lib/resource/afterUnsaved.svelte.ts`（と試験）、`ResourceDetail.svelte`・`ResourceListPage.svelte` の `setUnsaved` の所、`items/ItemComments.svelte`、`items/[id]/+page.svelte`・`items/+page.svelte` の snippet（添付とコメントを 1 つの snippet に並べる形へ変えた）、`src/lib/banto/commentsAdmin.ts`・`commentsMessages.ts`（と試験）、`messages/{ja,en}.json` の `comments.*`・`unsaved.sending*`、`src/lib/unsavedChanges.ts`（と試験）、`src/routes/(app)/+layout.svelte` の `closeMessage`、`package.json` の `@banto/comments`、`scripts/scaffold.mjs` の `cutItemPanel()`・`removeAttachments()`・`removeComments()`。`core/src/comment_wiring.rs` の `sweep_parent_comments`・`CommentLeftovers::on`（と `comment_wiring/cleanup_tests.rs` の試験）。サーバー側（#1365 の 2 つ目）が入っていること。
- feat(admin-template,comments): レコードのコメント（経過メモ）のサーバー側をテンプレートに配線した（#1365。2 つ目の前半。画面はまだ無い）。表 `record_comments`（migration: 標準の組 `0027_record_comments.sql`、参加の組 `0012_record_comments.sql`、どちらも SQLite と PostgreSQL）、判定の配線 `core/src/comment_wiring.rs`、REST（`GET`・`POST /api/comments`、`PUT`・`DELETE /api/comments/{id}`）、Tauri のコマンド（`comments_list`・`comments_create`・`comments_update`・`comments_delete`）を足した。読むのは `viewer` 以上で親のレコードを読める人（閲覧公開のセッションには出さない）、書くのは `editor` 以上で親を編集できる人、直せるのは書いた本人だけ、消せるのは本人か `admin`。本人かどうかはサーバーが決め、各行に `canEdit`・`canDelete` を付けて返す（書いた人の `account_uid` は応答に出さない）。アカウントの無いセッション（登録端末・ログインなしのデスクトップ・組み込みの `admin`）は、書けるが直せない。版の衝突（409）の `current` には今の本文が入るので、セッションと権限を取り直して判定し直し、通った人にだけ付ける。監査の `detail` は親（`parentResource`・`parentId`）と文字数だけで、本文は入れない。成功した書き込みは `ResourceChanged`（`resource: "comments"`）を 1 回流す。
  - `account_uid`（`Identity.accountId`・監査の `actor_uid`・証明の `sub`）は「認可の入力にしない」と決めていたが、「この行の書き手は自分か」の判定にだけ使うことを許した（[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md)・[ADR-0042](docs/adr/0042-shared-identity-assertion.md) の追記）。比べるのは、サーバーが認証したアカウントのセッションの値だけで、ロールの床と親の権限を通った後。要求に書かれた UID は読まない。
  - scaffold に資産 `comments` を足した。`full` だけが残し、`minimal`・`standard`・`display` は表・migration・配線・コマンド・`crates/banto-comments` を外す。`verify:architecture` に rule `comment-guard`（両方の経路が配線の関数を通り、`CommentCaller` は各経路の `fn comment_caller` だけが作る）を足した。
  - **消費側への注意**: 既存の API・表・画面は変わらない。取り込まなければ追従は要らない。取り込むアプリは migration が 1 つ増える（標準の組 `0027`、参加の組 `0012`。起動時に自動で当たる。バックアップの必須の表には入れていないので、前の版のバックアップはそのまま戻せる）。`--interactive` の custom は、聞く資産が 1 つ増えた（最後に `comments`）。
  - **A（crate を依存に取る）**: 追従は要らない（`banto-comments` の API は変えていない）。`banto-server` の `Identity::account_id` と `banto-admin-services` の `AuditActor::uid` は、説明だけを上の追記に合わせた。
  - **B（コピーしたテンプレート）**: 使うなら `crates/banto-comments/`、`apps/admin-template/core/` の `migrations-{sqlite,postgres}/0027_record_comments.sql`（参加の組は `migrations-joiner-{sqlite,postgres}/0012_record_comments.sql`）・`src/comment_wiring.rs`・`src/comment_wiring/`・`src/rest/comments.rs`・`src/rest/tests/comments.rs`、`src-tauri/src/tests/comments.rs` を取り込み、ルートの `Cargo.toml` と `core/Cargo.toml` の `banto-comments` の行、`[scaffold:comments]` の印の区画（`core/src/lib.rs`・`core/src/rest/{mod,tests}.rs`・`core/src/bin/banto-serve.rs`・`core/src/joiner_set_tests.rs`・`core/tests/pg_smoke.rs`・`src-tauri/src/{lib,tests}.rs`・`scripts/lib/migration-sets.mjs`・`scripts/verify-architecture.mjs`）を足す。`scripts/lib/attachment-caller.mjs` と `scripts/scaffold.mjs` も取り込む。親にできるリソースは `comment_wiring.rs` の `validate_comment_parent`（今は `items` だけ）、親の権限は `authorize_comment_read`・`authorize_comment_write` を自分のアプリの決まりに書き換える。使わないなら何も取り込まない（外す手順は [remove-optional-assets.md](docs/recipes/remove-optional-assets.md)）。
- feat(ui, admin-template): ナビの項目の件数（`nav.count`・`NavItem.count`）を、ドックとメニューバーにも出すようにした（#1366）。上限の `99+` と、0 なら出さないのはサイドバーと同じで、読み上げは `label(count)`。どちらも件数は押せず、項目のリンクから素の一覧が開く。件数は、ナビの形によらず `(app)` の画面にいる間は取り、形を切り替えても取り直さない。`@banto/ui` の `HeaderNavLink` に、件数の読み上げの文を渡す任意の `countLabel` を足した（無ければ今までどおり `updatesLabel(count)`）。グループと「その他」の点は、種類の違う数を足し合わせず、`countLabel` の無いリンクの合計を `updatesLabel(合計)` で、件数のあるリンクの文を 1 つずつ読む。
  - **消費側への注意**: 件数のストアは、セッションが変わったら、新しい項目の一覧を `start` で渡されるまで取らない（前の人に見えていた項目を、次の人で取りに行かないため）。件数を登録していなければ、表示も読み上げも変わらない。登録した項目は、ドックとメニューバーの形でも件数の要求が出る（前は、サイドバーが出ているときだけ）。`HeaderNav` で `countLabel` を渡さない利用者は何も変えなくてよい。
  - **A（クレート）**: 変更なし。`@banto/ui` に `HeaderNavLink.countLabel`（任意）を追加。
  - **B（コピーしたテンプレート）**: `src/lib/components/ShellLauncher.svelte`・`ShellMenubar.svelte`・`navCountBadge.ts`、`src/lib/navCounts.svelte.ts`、`src/lib/navigation.ts`（`navCountEntries`・`navBadgeItems` を追加）、`src/lib/resource/types.ts`（コメントだけ）、`src/routes/(app)/+layout.svelte`、それぞれの試験。`ShellMenubar.svelte` は `@banto/ui` の `countLabel` を使うので、あわせて上げる。
- feat(admin-template): ナビの項目に、期限切れ・承認待ちなどの件数を出せるようにした（#1366）。リソースは定義の `nav.count: { view, label }` にビュー（`list.views`）の ID を書くだけで、そのビューの `filters`・`search` に当たる行の数がサイドバーに出る（`getList` を `limit: 0` で呼んで `totalCount` を読む。サーバーの口は足していない）。リソースでない項目は `NavItem.count`（`read`・`label`・`href`・`resources`・`intervalMs`）に関数で書く。サイドバーでは、件数は項目とは別のリンクで、押すとそのビューが「サーバー側で、厳密に」開く（`view.strict=server`）ので、件数と一覧の行数が合う。上限は `99+` で、正確な数は名前とツールチップ（`label(count)`）に出る。折りたたんだサイドバーでは点だけになり、項目の名前に件数の文が足される。件数を書いた項目では、未確認の変更のバッジ（`nav.badge`）は出さず、数えない。見本のリソースには登録していないので、見本の画面は変わらない。ドックとメニューバーにも同じ件数が出る（この 2 つでは件数は押せず、項目のリンクから素の一覧が開く）。
  - **消費側への注意**: 登録しなければ何も変わらない（件数を書いていない項目の DOM は同じ）。`nav.count` は、ビューが無い・必須の引数がある・`loadModes` に `server` が無い・条件や並びの列がサーバー側の一覧に無い、のどれかで `defineResource` が例外を投げる（`defineResource` を通さない定義は、開発ビルドの console に理由を出して件数を出さない）。
  - **A（クレート）**: 変更なし（`banto-storage` と `@banto/admin-core` は `limit: 0` の試験を足しただけ）。
  - **B（コピーしたテンプレート）**: `src/lib/navigation.ts`、`src/lib/resource/types.ts`、`src/lib/resource/navCount.ts`（新規）、`src/lib/components/Sidebar.svelte`・`navCountBadge.ts`（新規）、`src/routes/(app)/+layout.svelte`、`messages/ja.json`・`en.json`（`shell.navItemWithCount` を追加）、それぞれの試験。
- feat(admin-template): ナビの項目に出す件数（期限切れ・承認待ちなど）を持つストア `src/lib/navCounts.svelte.ts` を足した（#1366）。項目ごとの `read` をいつ呼ぶか（開始時に 1 つずつ順に／関係するリソースの変更の通知を 1 秒まとめて／間隔は既定 5 分・下限 1 分で、タブが見えていて操作があったときだけ）、重ねて送らないこと、返らない `read` を 30 秒で見切ること、失敗では前の数を残し 403・401 では消すこと、セッションや項目が替わったら数を消して遅い答えを捨てることを決める。**まだどこからも使っていない**ので、画面の動きは変わらない（ナビの定義・配線・表示は次の変更で足す）。
  - **消費側への注意**: なし（動きは変わらない）。数はどこにも保存しない。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `src/lib/navCounts.svelte.ts`・`src/lib/navCounts.svelte.test.ts`（どちらも新規）。
- feat(admin-template): 一覧を、定義のビューで「サーバー側で、厳密に」開くリンク `<一覧のパス>?view=<id>&view.strict=server` を足した（#1366。ナビの件数のリンクが使う）。一覧はその表示の間だけサーバー側の読み込みに切り替わり、ビューの条件を 1 つも落とさずに当てる。条件や並びの列がサーバー側の一覧に無い・一覧に `server` の読み込み方が無い・印の値が `server` でない・定義のビューでない・`view` が無いか 2 つ以上ある、のどれかなら何も当てず、今ある「このリンクの絞り込みを適用できません」を出す。**その人が保存した読み込み方は書き換えない**: 印つきのリンクで切り替わったサーバー側の表示は保存せず、一覧を開き直すと元の読み込み方に戻る。その人が自分で「表示」メニューから読み込み方を選んだら、そこからは今までどおり保存する。
  - **消費側への注意**: 印の無い `?view=<id>`（引数つきも）のリンクの動きは変わらない。`viewLinkParamNames` が消す引数に `view.strict` が増えた（適用の後に URL から消える）。あわせて直した点: 保存したビューの読み込みを待っているリンクの後に別のビューのリンクを開くと、後のリンクが「適用できません」だったときに、前のリンクが遅れて当たっていた。いまは後のリンクが常に勝つ。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `src/lib/resource/listViews.ts`・`ResourceListPage.svelte`、`src/lib/resource/listMode.svelte.ts`（新規）、それぞれの試験、`e2e/demo/items-view-args.spec.ts`・`e2e/tests/smoke.spec.ts`。
- fix(admin-template): 監査ログで、失敗した行と選んだ行の列が 3px 右にずれないようにする。一覧と詳細の「リソース」「記録先リソース」と、詳細の「セッションの種類」を画面の言葉で出す（知らない値はそのまま出す）。詳細の「リソース」には、絞り込みに入れる内部の名前も添える（例: 商品（items））。強制ログアウトの詳細は、項目として出さないキーがあれば JSON も出す。
  - 絞り込みに入れる値、CSV、リンクの値は、今までと同じ内部の名前。
  - **B（コピーしたテンプレート）**: `apps/admin-template/` の `src/routes/(app)/audit-log/+page.svelte`・`src/lib/banto/auditLogLabels.ts`（新規）・`src/lib/resource/auditChanges.ts`・`messages/{ja,en}.json` を取り込む。`scripts/scaffold.mjs`（display プリセットで `auditLogLabels.ts` を外す）も。
- fix(admin-template): データ管理とログイン中のセッションで赤の塗りを確認ダイアログの実行ボタンだけにし、一括操作バーがトーストに隠れないようにした。
  - データ管理: 行の「このバックアップからリストア」「削除」と「ファイルからリストア」を枠線のボタンにし（確認は今までどおり）、「削除」は行の右端へ離した。バックアップの長い説明は「詳しく」に畳み、次回起動時に適用する旨の 1 文は常に出す（文言のキー `backup.noteApply`・`backup.more` を追加）。
  - セッション: 「ログアウトさせる」は枠線のボタン、「全端末をログアウト」は危険色の枠と文字。
  - **消費側への注意**: `@banto/grid-svelte` の一括操作バーは、画面の下半分にかかる間、ルート要素に `--banto-toast-avoid-bottom` を置く。`@banto/ui` の `ToastHost` はその上に、残った空きに収まる高さで出る（`--banto-toast-bottom` の上書きはそのまま効く）。帯の上の空きが 120px 未満のときは避けず、重なることがある。
  - **B（コピーしたテンプレート）**: `settings/DataSection.svelte`・`PostgresBackups.svelte`・`BackupRetention.svelte`・`SessionsCard.svelte`・`settings.css`、`messages/{ja,en}.json`。
- fix(admin-core, grid-svelte): サーバーが削除などを `Validation` で断ったとき、通知が「validation failed」だけだったのを、サーバーが書いた理由を出すようにした。適用中の絞り込みのチップが、選択肢の列で内部の値（`submitted` など）でなく表示名を出すようにした。
  - **消費側への注意**: `validation` の `ProviderError.message` は、`field_errors[].message` を `/` でつないだ文になる（文が無ければ今までどおり `validation failed`）。`message` を `validation failed` と比べている処理は `body.kind` で判定する。`GridColumn` に任意の `filterValueLabel` を足した（`columnsFromSchema` は `select`・`radio`・`multiselect` に自動で付ける。手書きの列は `editorOptions` があればそれを使う）。
  - **A（クレート）**: 変更なし。`@banto/admin-core` と `@banto/grid-svelte` を直した。
  - **B（コピーしたテンプレート）**: `apps/admin-template/` の `src/routes/(app)/audit-log/+page.svelte`（チップに操作とリソースの名前を出す）を取り込む。`src/routes/(app)/settings/shared.ts` と `src/lib/banto/attachmentsAdmin.ts` の回避策は要らなくなったので外した（残しても動きは同じ）。
- style(dock-svelte): パネルの見出しのボタン（パネルの操作・自動的に隠す・折りたたみ・固定・別の窓・閉じる、キーボードの移動と大きさの変更）を、絵文字と文字の記号から、線のアイコンに替えた。色は文字の色に従い、端末によって形や色が変わらない。ポインターを載せると、ボタンの名前（`aria-label` と同じ文言）が説明として出る。ボタンの並び・働き・読み上げの名前は変わらない。依存は増えない（アイコンは部品に同梱）。
  - **消費側への注意**: ボタンの中の文字（`✕`・`📌` など）で要素を探す試験は、名前（`aria-label`）で探すように直す。ドックが写った見た目の基準画像は作り直す。
- style(theme): 縦積みの入力欄（`.banto-field--stacked`）の文字の大きさと高さをそろえた。見出しは値の有無に関係なく 13px、入力の文字は 16px にし、下線つきの欄は 34px に詰めて値を下線に近づけた。浮く見出しの形（`--stacked` なし。ログイン画面など）は変わらない。縦積みの欄の中の日付・時刻・日時の入力欄（`@banto/ui` の `DateInput` / `DatePicker` / `TimeInput` / `DateTimeInput`）は、枠つきの箱をやめ、ほかの欄と同じ下線の形（幅は欄いっぱい、ボタンは右端で枠なし）にした。欄の外（一覧のセル編集、期間の絞り込み、単独の利用）は枠つきのまま。エラーの欄にポインターを載せても、下線は赤のままになる（前は、浮く見出しの形も含めて、ポインターを載せる間だけ通常の色に変わった）。
  - **消費側への注意**: `@banto/theme` の `.banto-field--stacked` を使う画面は見た目が変わる（欄の高さは standard で 40px から 34px、compact で 36px から 34px。touch は 52px のまま）。欄の中の文字の入力欄（注入した日付・時刻の入力欄を含む）は 16px になる。注入した日付・時刻の入力欄は `--banto-date-input-width` などの指定が縦積みの中では効かない。`@banto/ui` の部品には当て先の `banto-picker*` クラスが付くので、`@banto/theme` と `@banto/ui` は一緒に更新する。高さは `--banto-field-stacked-height` で変えられる。画面の見本や見た目の基準画像を持つアプリは作り直す。
  - **B（コピーしたテンプレート）**: `src/routes/(app)/settings/DataSection.svelte`（監査ログの保持の「上限行数」を `--stacked` にし、隣の「保持日数」と高さと下線をそろえた）、`src/lib/themeLab.ts`（`--banto-field-stacked-height`）。ほかは `@banto/theme`・`@banto/ui` の追従で反映される。
- chore(fixtures): 外部利用 fixture の参照先を `v16.0.0` に更新し、[16.0.0] に検証結果を追記した（#1455）。
- fix(ui): メニューバー（`HeaderNav`）の「その他」を開いて中のリンクにフォーカスがある間に、幅の測り直しで上段の項目が「その他」へ移る（または上段へ戻る）と、フォーカスが「その他」のボタンへ戻ることがあったのを直した。見出しの無いリンクの区画を、先頭のリンクの id で区別していたため、区画ごと作り直されていた。
  - **消費側への注意**: なし（公開している型と関数は変えていない）。
  - **A（クレート）**: 変更なし。`@banto/ui` の `HeaderNav` を直した。
  - **B（コピーしたテンプレート）**: 変更なし（リポジトリの e2e `e2e/visual/menubar.spec.ts` に試験を 1 つ足した）。
- feat(admin-template): 一覧の行の操作を、権限に合わせて「編集」と「開く」で出し分ける。詳細のフォームに入力できる人（書き込めるロールで、定義が `capabilities.edit`）には鉛筆のアイコンと「ID {id} を編集」、それ以外（閲覧者・閲覧公開・編集できないリソース）には目のアイコンと「ID {id} を開く」を出す。行の右クリックメニューも同じく「編集」か「開く」になる。押した後の動き（ドロワー・ダイアログ・ページ・フォーカス）は変わらない。
  - **消費側への注意**: 「ID {id} を開く」やメニューの「開く」という名前でボタンを探している自前の試験は、編集できる役割で動かすなら「ID {id} を編集」・「編集」に直す（閲覧者で動かす試験はそのままでよい）。`data-resource-open` は変わらない。`resource.openRecord`・`resource.rowMenuOpen` の文言を差し替えているアプリは、編集できる人向けの `resource.editRecord`・`resource.rowMenuEdit` も差し替える。
  - **B（コピーしたテンプレート）**: `src/lib/resource/ResourceListPage.svelte`、`messages/ja.json`・`en.json`（`resource.editRecord`・`resource.rowMenuEdit`）、e2e（`e2e/tests/smoke.spec.ts`・`e2e/demo/items-undo-delete.spec.ts`・`e2e/visual/a11y.spec.ts`・`e2e/tests-public-viewer/`）。
- chore(deps): 間接の依存 `minimatch` を 11.0.31 に上げた（#1457。11.0.0〜11.0.24 に、細工したパターンで CPU を使い切る脆弱性 GHSA-p9q2-3w37-w9wr。ESLint などの開発の道具だけが使い、配布物には入らない）。自分の `pnpm-lock.yaml` を持つアプリは `pnpm update -r minimatch --depth Infinity` で上げる。
- fix(theme,forms): 見るだけのフォーム（`BantoForm` の `readOnly`。閲覧者の詳細など）で、`appearance="underline"` の欄が入力欄のように見えていたのを直した。下線・減光・日付や select のボタン・入力例を出さず、値を普通の濃さの文字で見せる。高さと字下げは編集時と同じ。保存中の一時的な無効化と、`readOnly` を使わないフォームの見た目は変わらない。`readOnly` のとき form に `banto-form--readonly` クラスが付く。
  - **消費側への注意**: `readOnly` と `appearance="underline"` を使う画面は見た目が変わる。`@banto/forms` と `@banto/theme` を一緒に更新する（片方だけだと今までの見た目のまま）。
- fix(admin-template): 見積の明細の表を、閲覧者には入力欄の枠・行の並べ替えと削除・「行を追加」を出さず、文字の表で見せる。明細の編集の部品に渡す `ExtraKeyFormProps` に任意の `readOnly` を足した（保存できない人のとき `true`。`disabled` は今までどおり）。
  - **B（コピーしたテンプレート）**: `apps/admin-template/` の `src/lib/resource/{types.ts,ResourceDetail.svelte}` と `src/lib/banto/quotes/QuoteLines.svelte`。自作の `extraKeys` の `form` は、`readOnly` を受け取らなければ今までの見た目のまま。
- fix(report, admin-template): ナビがドックの形のとき、帳票の印刷にドックと、ドックのための余白が出ていたのを直した。帳票の既定の書式（`yen`・`number`・`date`）が、値の `null` / `undefined` を「null」「undefined」と印字していたのを、空欄にした。
  - **消費側への注意**: 「null」の文字を当てにした処理があれば直す。自分で渡した `formatters` には、今までどおり `null` がそのまま渡る。
  - **A（クレート）**: 変更なし。`@banto/report` の既定の書式を直した。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/app.css` の `@media print` に、ドックを隠す規則と余白を消す規則を足した。ドックの形を使うコピーは写す。
- fix(admin-template): 設定・詳細・ごみ箱の画面の配置を直した。
  - 設定: 節の見出し（「データ管理」など）を、下のカードの見出しより一段大きく濃くした（大文字への変換と字間の指定はやめた）。
  - 詳細: 「削除」を操作の行の左端へ移し、「保存」から離した（Tab の順も左から）。
  - ごみ箱: 「再読み込み」を絞り込みの行の右端へ移した。説明は 1 文目を常に出し、残りの 2 段落は「詳しく」に畳んだ（文言のキー `trash.more` を追加。「完全に消す」の確認の「元に戻せません」は今までどおり）。
  - **B（コピーしたテンプレート）**: `apps/admin-template/` の `src/routes/(app)/settings/settings.css`・`src/lib/resource/ResourceDetail.svelte`・`src/routes/(app)/trash/+page.svelte`、`messages/{ja,en}.json`。
- feat(admin-template): サイドバーの折りたたみボタンを、最上段のロゴの左からサイドバーの最下部へ移した。展開時はアイコンと「たたむ」、折りたたみ時はアイコンだけで、メニューの項目と同じ行の形。メニューが長いときはメニューの部分だけがスクロールし、ボタンは常に見える。折りたたんでも最上段のロゴマークは残る（名前だけ隠す）。900px 以下のドロワーとドックのレイアウトは変えていない。
  - **消費側への注意**: キーボードの順序では、折りたたみボタンがサイドバーの最初ではなく最後になる。ボタンは `IconButton`（`.icon-button`）ではなくなった。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `src/lib/components/Sidebar.svelte`・`Header.svelte`（コメントだけ）、`messages/ja.json`・`en.json`（`shell.collapseSidebarShort` を追加）、`e2e/visual/sidebar.spec.ts`。
- feat(admin-template): 未保存のままアプリの中の別の画面へ移るとき（リンク・ボタン・戻る・進む）の確認を、ブラウザー標準の画面から、アプリのダイアログ（「破棄して移動」「編集に戻る」）に替えた。再読み込み・タブを閉じる・アプリの外へのリンク・デスクトップのウィンドウを閉じるときは、今までどおり標準の確認。ログアウトなど、止めない移動も変わらない。
  - **消費側への注意**: 文言のキー `unsaved.leaveTitle`・`unsaved.leaveDiscard`・`unsaved.leaveKeep`・`unsaved.leaveFailed` を足した。離脱の確認をブラウザーの `dialog` イベントで答える e2e は、ダイアログ（`alertdialog`「未保存の変更」）のボタンを押す形に直す。`@banto/forms` の動きは変わらない（`guardUnsavedChanges` の `confirm` の既定は `window.confirm` のまま）。
  - **B（コピーしたテンプレート）**: `apps/admin-template/` の `src/lib/unsavedChanges.ts`、`messages/{ja,en}.json`。
- chore(deps): `zbus` を 5.19.3 に上げた（RUSTSEC-2026-0752。D-Bus のサービスが応答しなくなることがある）。Linux のデスクトップ版だけが使う間接の依存で、`Cargo.lock` だけの変更。
  - **消費側への注意**: 自分の `Cargo.lock` を持つアプリは `cargo update -p zbus --precise 5.19.3` で上げる。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: 変更なし。

## [16.0.0] - 2026-12-30

**v16.0.0 — エラーのトーストは閉じるまで残り、DB の内部エラーの応答の文が定型の文に変わりました。あわせて、アカウントの無効化とパスワード変更の強制、ログイン中のセッションの一覧と強制ログアウト、ごみ箱などを足しました。** 版の種類: major（破壊的）。公開 API の削除・改名はありません。次の 2 つは、タグを上げるだけで既定の動き・値が変わるので、[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)の「既存の機能のままで実行時の値・意味が変わるものは `major`」に当たります。

1. `@banto/ui` の `createToastStore()`: エラーのトーストが 4 秒で消えず、閉じるまで残ります（#1326）。
2. `BantoError::Storage` の応答の `message` が、DB の文から定型の文 `internal error (id: …)` に変わります（#1328）。

派生アプリへの影響: **`UsersService` を使うアプリ（テンプレートのコピーを含む）は、タグを上げるだけでは済みません。** 標準の組の migration **0022・0023・0024** を先に入れてください（無いと利用者の一覧などが失敗します）。使わないアプリは、下の A の型と動きの変化を確かめてください。

| 経路                             | 影響 | 内容                                                                                                                               |
| -------------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v15.1.0` → `v16.0.0`（npm と Rust を同じタグに）。既定の動きの変化 2 件（major の理由）、型の追従、Rust 1.95 以上                 |
| B. コピーしたテンプレート        | あり | 不具合の修正と新しい機能。取り込むと起動の条件と `items` の削除の動きが変わる                                                      |
| C. DB・設定・配布資産            | あり | 標準の組の migration 0022〜0026、参加の組の 0011（SQLite・PostgreSQL）。適用した DB は旧版に戻せない（更新前のバックアップが要る） |

手順は [更新手順・例 31](docs/upgrading.md#例-31-v1510--v1600アカウントの無効化ごみ箱などと既定の動きの変更)、特定の下流向けの注意は [下流の追従メモ](docs/downstream-notes.md#v1600) にあります。

### A. 共通パッケージ・クレート

- 更新: `v15.1.0` → `v16.0.0`（npm と Rust を同じタグに）。
- Rust の最低版は 1.95 です。これより古いと、cargo がコンパイルの前に止まります（#1341）。
- 削除・改名した公開 API: なし。

**Rust の型の追従**（コンパイルが落ちる所）:

| 型                                                                                     | 変わった所                                                | 直し方                                                            |
| -------------------------------------------------------------------------------------- | --------------------------------------------------------- | ----------------------------------------------------------------- |
| `banto_admin_services::backup::BackupInfo`                                             | 欄 `version` が増えた                                     | 構造体リテラルで作る所、`..` なしで分解する所に足す               |
| `banto_admin_services::users::UserSummary`                                             | 欄 `disabled_at`・`last_login_at`・`must_change_password` | 組み立てるなら `None`・`None`・`false`。`..` なしの分解にも足す   |
| `banto_server::LoginOutcome`・`banto_admin_services::identity::LoginOutcome`（列挙型） | `PasswordChangeRequired` が増えた                         | `_` なしの `match` に枝を足す（ログインや証明の発行を通さない側） |

**TypeScript の型の追従**:

- `AttachmentsMessages`（`@banto/attachments`）: 任意のキー `uploadFailed`・`folderRefused`・`dropHint`・`addHint`・`pastedName`・`uploadAmount`・`uploadProcessing`・`open`。`Required<AttachmentsMessages>` を全部埋めるアプリは足します。
- `FileFieldMessages`（`@banto/forms`）: キー `folderRefused`・`dropHint`・`addHint`・`pastedName`・`uploadAmount`・`uploadProcessing`。この型の全部を実装している所は足します。
- `AttachmentsClient.upload`・`FileFieldClient.upload`: 任意の第 4 引数 `onProgress(sentBytes, totalBytes)`。3 引数の実装はそのまま使えます。第 4 引数に別の型を持つ関数をそのまま渡していると、型が合いません。
- `FieldDef.search` は常に 3 引数（3 つ目は `values`）で呼ばれます。呼び出しの引数まで検査する試験は直します。
- `AdminCoreMessages` は変わりません。内部エラーの文 `internalError` は任意（`AdminCoreExtraMessages`）で、渡さなければ日本語の既定が出ます。多言語のアプリは足してください。

**タグを上げるだけで変わる動き**:

- エラーのトースト（上の 1）。時間で消したいエラーは `push` の `durationMs` を指定します。同じ文の残るトーストは 1 つにまとまります。
- `kind: "storage"` の `message`（上の 2。REST・Tauri とも）。文面で分岐・表示している所を直します。`banto_storage::storage_error` が作る文字列では、DB のコードが末尾の `(code N)` に移りました。自分で `BantoError::Other(e.to_string())` と書いた内部のエラーは、今も本文にそのまま出ます。
- `@banto/admin-core` の一覧・フォームなどは、要求を始めた利用者がログアウトした・別の利用者になった後の通知を出しません（#1326）。
- `BantoForm` は、送信が検証で止まると最初の不正な項目へフォーカスを移して件数を読み上げ、必須の入力に `aria-required` を付けます（#1349）。
- 添付のパネルと `file` 欄に、ドラッグ&ドロップ・貼り付け・進捗の表示が付き、案内が 1 行増えます（#1355）。画面の基準画像は作り直してください。
- glass の見た目が変わります（ぼかしが効くようになる）。
- `users_router` に `PUT /api/users/{id}/disabled`・`PUT /api/users/{id}/must-change-password`・`POST /api/users/{id}/end-sessions` が増えます。
- バックアップの取り込み（`import_from_bytes`）で、作成時に付ける形の名前のファイルは、先頭に `imported-` が付きます（#1331）。

依存を上げずに留まれるか: できます（`v15.1.0` のタグに固定したまま使えます）。ただし下の「セキュリティ」の修正は入りません。

### B. コピーしたテンプレート

対象は `git diff --stat v15.1.0 v16.0.0 -- apps/admin-template` で確かめます。ファイルと手順の詳しい内容は、下の「変更の一覧」の各項の「B」にあります。

- **UsersService を使うなら必須**: migration 0022〜0024（C）。
- **不具合の修正（取り込みを勧める）**: 読み込みの失敗の表示（#1326・#1328）、エラーのトーストを利用者の切り替えで消す（#1326）、CSV の Shift_JIS（#1327）、20,000 件の打ち切り（#1324・#1325）、フォームの競合と計算項目（#1353）、日時や書式の表示言語（#1346・#1358）など。
- **機能（任意。サーバー・画面・Tauri のコマンドを一組で）**: アカウントの無効化とパスワード変更の強制（#1351）、セッションの一覧と強制ログアウト（#1363）、ごみ箱（#1361）、バックアップの削除・世代・お知らせ（#1331・#1356）、ヘルスチェックと `banto-serve` の改善（#1329・#1330・#1333）、見積の作例と明細（#1360）、添付の拡張（#1355）など。
- **取り込むと変わること**:
  - `banto-serve` は、誤った `PORT`・`BANTO_BIND`・`BANTO_VIEWER_PUBLIC` で起動しなくなります（#1333）。更新の前に起動の設定を直してください。
  - `items` の削除はごみ箱に入り、30 日を過ぎた行は次の掃除で自動で完全に消えます（添付も消えます。#1361）。

各項の「B」の行に無いファイル（同じ項の修正に含まれるので、一緒に取り込みます）:

- CSV の Shift_JIS（#1327）: `src/lib/resource/csvDecode.ts`（新規）・`csvImport.ts`・`ResourceImportPanel.svelte`・`ResourceListPage.svelte`、`messages/{ja,en}.json`。
- 20,000 件の打ち切り（#1325）: `src/lib/resource/rowLimit.ts`・`exportRows.ts`（新規）・`ResourceClientGrid.svelte`・`ResourceListPage.svelte`、`src/lib/banto/dashboardData.svelte.ts`、`routes/(app)/chart-gallery/+page.svelte`、`messages/{ja,en}.json`。帳票は #1324 の「B」に従います。
- 内部エラーの ID の表示（#1328）: `src/lib/banto/adminCoreMessages.ts`、`src/lib/resource/loadFailure.ts`・`ResourceLoadError.svelte`・`ResourceClientGrid.svelte`・`ResourceServerGrid.svelte`・`ResourceDetail.svelte`・`ResourceHistory.svelte`、`messages/{ja,en}.json`。
- 検証エラーへのフォーカス移動（#1349。テンプレート側）: `src/lib/banto/i18n.ts`、`src/lib/resource/ResourceDetail.svelte`、`routes/(app)/users/+page.svelte`・`ui-demo/+page.svelte`、`messages/{ja,en}.json`。
- デスクトップ版のログ（#1332）: `src-tauri/src/startup_dialog.rs`（説明のコメントだけ）。
- セッションの一覧のデモ（#1363）: `src/lib/banto/providers/demoSessions.ts`。
- npm の依存の更新: `package.json`。

### C. DB・設定・配布資産

- マイグレーション（適用は起動時に自動。SQLite・PostgreSQL の両方）:

| 組   | 番号                              | 内容                         | 要るアプリ                                               |
| ---- | --------------------------------- | ---------------------------- | -------------------------------------------------------- |
| 標準 | `0022_users_disabled_at`          | `users.disabled_at`          | `UsersService` を使うアプリは必須                        |
| 標準 | `0023_users_last_login_at`        | `users.last_login_at`        | 同上                                                     |
| 標準 | `0024_users_must_change_password` | `users.must_change_password` | 同上                                                     |
| 標準 | `0025_quotes`                     | 見積の作例の表               | 取り込まなくてよい（作例を使うときだけ）                 |
| 標準 | `0026_trash`                      | ごみ箱の表 `trash`           | テンプレートのごみ箱・添付のコードを取り込むアプリは必須 |
| 参加 | `0011_trash`                      | ごみ箱の表 `trash`           | 同上（共通の利用者管理に参加するアプリ）                 |

- 番号が自分の migration と重なるときは、取り込む側の番号を自分の最大の次に変えます。
- 順序: 本番に書き込むサーバーとアプリを全部止める → DB と添付の最終バックアップを一組で取る → 新版を起動する（例 31 の手順 6）。
- 戻せる条件: 新版を本番の DB で最初に起動するまで。以降は、最終バックアップの復元が要ります。無効化・パスワード・トークンの失効もその時点に戻るので、外から届かない状態で制限を付け直してから再開します（例 31 の「旧版へ戻すとき」）。
- 設定・配布資産（テンプレートを取り込む場合）: 環境変数 `BANTO_PG_MAX_CONNECTIONS`（任意）、`tauri.conf.json` の窓の `dragDropEnabled: false`（#1355）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm test` / `pnpm build` / `pnpm verify:architecture` / `cargo test`。
2. ログインでき、ユーザー管理の一覧が開くこと。
3. エラーのトーストが閉じるまで残ること。`kind: "storage"` の `message` の文面に頼る処理が残っていないこと。
4. `banto-serve` を取り込んだら、本番と同じ起動の設定で起動すること。
5. ごみ箱を取り込んだら、削除して戻せること。

### セキュリティ

あり。

- **A**: 500 の本文に DB のエラーの文が載らなくなりました（#1328。REST・Tauri とも）。依存を上げると入ります。
- 依存の脆弱性: `zbus`・`zvariant` を更新しました（RUSTSEC-2026-0724・0740・0741。Linux のビルドだけ）。自分の `Cargo.lock` を持つアプリは `cargo update -p zbus -p zvariant` を実行してください。
- CI・手順（任意で **B**）: 依存の週次の監査と CodeQL の検査、ワークフローの既定の権限の絞り込み（#1342）、脆弱性の報告手順 `SECURITY.md`（#1340。自分のアプリの報告先で書きます）。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`9dc53f456c69db755e9ce58576192cd029471328`）で [run 52772732838](https://github.com/tyaro/banto/actions/runs/52772732838) が成功。
  - 同じコミットのタグ `v16.0.0` で [run 52775482108](https://github.com/tyaro/banto/actions/runs/52775482108) が成功。
- タグ経由の検証環境は Node.js 26.15.0、pnpm 10.33.0、Svelte 5.63.0、SvelteKit 3.7.0、Vite 8.4.6、vite-plugin-svelte 7.4.0、TypeScript 6.0.3、Rust 1.101.0（4fe83d837 2026-12-22）。
- 同じコミットで [CI](https://github.com/tyaro/banto/actions/runs/52772345571)・[Tauri check](https://github.com/tyaro/banto/actions/runs/52772345443)・[Template acceptance](https://github.com/tyaro/banto/actions/runs/52772345558) が成功。
- 例 31 の手順（v15.1.0 からの移行と、旧版へ戻す手順）を、実際の派生アプリで通しては確かめていない。

### 変更の一覧

以下は PR ごとの記録です。「画面はまだ無い」などの途中の状態や、後の PR で変わった説明を含みます。取り込みの判断は上の案内と[例 31](docs/upgrading.md#例-31-v1510--v1600アカウントの無効化ごみ箱などと既定の動きの変更)を使ってください。

- fix(csv): 一覧の CSV 取り込みが Shift_JIS（日本語版 Excel の「CSV（コンマ区切り）」）を読めるようにした。UTF-8 と Shift_JIS のどちらでも読めないファイル（UTF-16 など）は取り込まずにエラーを出す。ファイルを選ぶと前のプレビューはすぐ消え、読み込みの失敗は通知する。取り込みの実行中はファイルを選び直せない（#1327）。
- fix(resource): 一覧・CSV 出力・日報が 20,000 件で黙って打ち切られないようにした。「全件を読み込む」一覧・日報・チャート見本は、超えた分があると常設の注記を出す（検索・絞り込み・並べ替え・集計も読んだ範囲だけ。一覧はサーバー方式へ切り替えられる）。CSV 出力は 20,000 件ずつ読んで全件を出し、読んでいる間にデータがずれて読み直しても揃わないときは出力しない。上限の値は `lib/resource/rowLimit.ts`。**消費側への注意**: `reports/daily.md` を写した帳票は、`truncated` の注記も写す（#1325）。
- fix(forms): `BantoForm` の送信が検証（または `setServerErrors`）で止まると最初の不正な項目へフォーカスを移して件数を読み上げ、必須の入力に `aria-required` が付くようにした。タグを上げるだけで変わる動きです（読み上げの文は `formMessages` で差し替えられます）（#1349）。
- chore(fixtures): 外部利用 fixture の参照先を `v15.1.0` に更新し、[15.1.0] に検証結果を追記した。
- docs: 古くなった導入の記述を直した（windows-setup の初回起動と pnpm の入れ方、README の生成器の案内、upgrading と各パッケージ README の「次リリース」を v6.10.0 に。#1334）。
- fix(server): 500 の本文に DB のエラーの文がそのまま載り、サーバー側に記録が残らなかった（#1328）。`BantoError::Storage` の応答の本文（REST・Tauri とも）は定型の文と相関 ID（`internal error (id: 1a2b3c4d)`）になり、元の文は同じ ID を付けて stderr に 1 行で残る。記録からは、接続 URL の資格情報・`password=` の値・改行・値を引用し得る DB の文（PostgreSQL のクラス 22、デコードの失敗の原因）を落とす。`BantoError::Other`（利用者に向けて書いた文）はそのまま届く。画面は「サーバーの内部でエラーが発生しました…(ID: …)」と表示する。規約は [conventions.md §6](docs/conventions.md)。
  - **消費側への注意**: 応答の形（`kind`・`message`）は同じですが、`kind: "storage"` の `message` の中身が DB の文から定型の文に変わります。`message` の文面で分岐・表示している箇所（「UNIQUE constraint failed」を探すなど）があれば直してください。原因は、サーバーの stderr を相関 ID で探します。`banto_storage::storage_error` が作る `Storage` の文字列にはコードが付きます（`… (code 2067)`）。画面の文は `setAdminCoreMessages` の任意の項目 `internalError`（型は `AdminCoreExtraMessages`）で差し替えます。渡さなければ日本語の既定が出るので、多言語のアプリは足してください（`AdminCoreMessages` は変えていないので、型エラーにはなりません。`internalErrorId` も公開）。自分のコードで `BantoError::Other(e.to_string())` と書いている箇所は本文にそのまま出るので、内部のエラーは `BantoError::Storage` にしてください。
- feat(tauri): Windows のデスクトップ版（リリースビルド）の診断の行に、出力先を足した（#1332）。コンソールが無く stderr の行き先が無いときだけ、`eprintln!` の行と panic の文を `%APPDATA%\<識別子>\logs\app.log` に書く（1 ファイル 5 MB、`app.1.log`〜`app.3.log` の 3 世代。時刻とプロセス ID を付け、接続 URL の資格情報と `password=` の値は伏字）。#1328 の相関 ID（画面の「ID: 1a2b3c4d」）は、このファイルの `id=1a2b3c4d` の行で探せる。stderr に行き先があるとき（端末・リダイレクト）・debug ビルド・`banto-serve`・macOS・Linux の動きは変わらない。ログを書けなくてもアプリは止まらない。`eprintln!` の既定（ADR-0004）と依存は変えていない。置き場と探し方は [windows-setup.md](docs/recipes/windows-setup.md#デスクトップ版のログ)。
  - **A（クレート）**: `banto-admin-services` に `log_file` モジュール（`LogFiles`・`LogPump`）、`banto-core` に `error::redact_secrets` を追加した（追加だけ）。
  - **B（コピーしたテンプレート）**: 取り込むなら `src-tauri/src/desktop_log.rs` と `src-tauri/src/desktop_log/tests.rs`（新規）、`src-tauri/src/lib.rs`（`mod desktop_log;`、`run()` の先頭の `desktop_log::install()` と最初の `.plugin(desktop_log::init())`、`exit_startup_refused` の `desktop_log::flush()`）、`src-tauri/src/instance_guard.rs`（`std::process::exit(0)` の前の `flush()` 2 か所）、`src-tauri/Cargo.toml`（`windows-sys` の feature に `Win32_System_Console`・`Win32_Storage_FileSystem`）、`core/src/lib.rs`（`pub use banto_admin_services::log_file;`）を一組で写す。plugin は必ずほかの plugin より前に登録する。
- chore(ci): 呼ばれていなかった `check-doc-links`・`i18n-mode` の試験を CI に足し、週次の Template acceptance の失敗を Issue に起票するようにした。CI で検証されない `-win32` の visual の基準画像を削除して gitignore した（#1344）。
- test(a11y): axe の走査の対象に、ユーザー管理・監査ログ・ツリービュー・画面の文言と表示言語の管理・設定の外観/データ管理/セキュリティと、商品の詳細のドロワー・新規作成・削除の確認を足した（#1343。違反は見つからず、製品のコードは変えていない）。
- fix(report): 日報を、条件に合う全件を分けて読んで集計するようにした（#1324）。これまでは先頭 20,000 件だけを集計して注記を出していた。
  - 読む間にデータが変わったと分かれば（`readAllRows` が 2 回試して `changed`）帳票を出さず、その旨と再読み込みを出す。途中の要求が失敗したときも帳票を出さない。
  - 開いている間に商品が変わったら、前の帳票を外してから読み直す（古い数と分かっている帳票を印刷できないように）。
  - 全件を読むので、超過の注記（テンプレートの `{{#if truncated}}` と `truncated`・`allCount`）は無くした。文言キー `report.dataChanged` を追加した。
  - 派生アプリ向けに「全件が要る処理の書き方」を [docs/recipes/add-resource.md](docs/recipes/add-resource.md)（英語版も）に書いた。
  - **B（コピーしたテンプレート）**: `routes/(app)/items/report/+page.svelte`・`lib/banto/reports/daily.md`・`messages/ja.json`・`en.json` を取り込む。`lib/resource/exportRows.ts`（#1376）と `lib/resource/valueRead.svelte.ts` が要る。`daily.md` を書き換えた帳票は `truncated`・`allCount` の行を消す。
- feat(storage): アプリがサーバー側で設定できる、一覧の件数の上限を足した（#1324）。**既定は上限なしで、既存の動きは変わらない**。
  - `ColumnMap::max_rows`・`ColumnMap::check_row_limit`、テンプレートの `ItemsService::with_max_rows`、`AuditLogService::with_max_rows`（外すのは `without_max_rows`）。`pnpm banto add resource` が作るサービスにも `with_max_rows` が付く。
  - 上限を設定すると、`pagination` が無い要求と `limit` が上限を超える要求は、切り詰めずに `BadRequest` で断る。監査ログの CSV 出力は自前の上限で読むので影響しない。
  - fix: `limit`・`offset` が `i64::MAX` を超えると負の値に折り返していたのを、`i64::MAX` に丸めるようにした。
  - **消費側への注意**: 設定しないアプリには、大きい応答でサーバーに負荷を掛けられる危険が残る。テンプレートの画面を使うなら 20,000 以上にする（[docs/recipes/add-resource.md](docs/recipes/add-resource.md)）。
  - **B（コピーしたテンプレート）**: 上限を使うなら `apps/admin-template/core/src/items.rs` の `with_max_rows` を取り込む。
- fix(dashboard): 日報・ダッシュボード・ポップアウトの窓で、読み込みの失敗が「0 件」に見えるのを直した（#1326）。失敗の表示（内部エラーなら ID）と再読み込みを出す。
  日報は失敗の間は出さず、印刷もできない。ダッシュボードとポップアウトは、一度も読めていなければ（最初の応答を待つ間も）件数・KPI・ウィジェットを出さず、再読み込みだけが失敗したときは前の値を残して失敗を知らせる。権限の拒否（403・401）では前の値も隠し、次に読めるまで出さない。
  - **B（コピーしたテンプレート）**: `lib/resource/readState.svelte.ts` と `lib/resource/ResourceLoadFailure.svelte`（新規）、`lib/banto/dashboardData.svelte.ts`、`routes/(app)/dashboard/+page.svelte`、`routes/(app)/items/report/+page.svelte`、`routes/panel/[id]/+page.svelte` を取り込む。`DashboardData` に `error` と `loaded` が増えた。
- fix(settings): 設定の各節で、読み込みの失敗が既定値・「無効」・「無い」に見えるのを直した（#1326）。
  一度も読めていない値は、入力欄と保存ボタンを出さず、失敗の表示と再読み込みを出す（監査ログの保持期間・バックアップ・システム情報・PostgreSQL のバックアップ・LAN アクセス・ログイン不要モードと権限・自動ログイン・機械用 API トークン・ログイン画面のお知らせ・資料のフォルダ）。失敗はそのカードにだけ出す。後の再読み込みだけが失敗したときは前の値を残して知らせ、権限の拒否（403・401）では前の値を隠す。
  - 拒否された読み込みでは「通信状態を確認し、再読み込みしてください」を出さず、権限が無い旨・ログインし直す旨を出す（失敗の表示を使う全画面）。
  - クライアント側ページングの一覧（`ResourceClientGrid`）は、後の読み込みが拒否されたら前の行と件数を出さない。拒否の後に届いた保存の応答でも行を戻さない（次の読み込みの成功まで）。
  - バックアップは一覧と復元の予約を別々に読む。どちらかが拒否されたら一覧・予約・操作の欄を隠し、それ以外の失敗はその部分にだけ出す。復元を予約した後の読み直しに失敗したら、予約の状態を確かめられていないと出す（「予約なし」に見せない）。拒否で隠した後に予約の成功が届いても、次の読み込みの成功まで隠したままにする。
  - 再読み込みを重ねても、古い応答が入力中の値を上書きしない（お知らせ・資料のフォルダ・監査ログの保持期間）。
  - LAN アクセスの状態は、ファイアウォールの案内などからの読み直しが拒否されたときも隠して失敗を出す。
  - 文言キー `resource.loadErrorForbidden`・`resource.loadErrorUnauthorized` を追加し、`settings.savedValuesUnavailable`・`settings.loginNoticeRetry`・`settings.documentsDirRetry` を削除した。`backup.pendingUnknown` も追加した。
  - **B（コピーしたテンプレート）**: `lib/resource/valueRead.svelte.ts`（新規）、`lib/resource/loadFailure.ts`・`ResourceLoadError.svelte`・`readState.svelte.ts`・`ResourceClientGrid.svelte`、`routes/(app)/settings/` の `+layout.svelte`・各 `*Section.svelte`・`MachineTokensCard.svelte`・`PostgresBackups.svelte`・`LoginNoticeCard.svelte`・`DocumentsDirCard.svelte`・`authSettingsStore.svelte.ts`・`systemInfoStore.svelte.ts`、`messages/ja.json`・`en.json` を取り込む。`reloadAuthSettings()` は無くなり、`authSettingsStore.open()`（設定に入るとき）・`load()`（読み直し）を使う。2 つのストアの `error` は `string` から `ProviderError` になった。
- fix(ui): エラーのトーストを自動で消さないようにした（閉じるまで残る。#1326）。ほかの `kind` は今までどおり
  4 秒。同じエラーが続くと重ねず 1 つにし、積み上がりは画面の半分の高さでスクロールする。モーダルが開いて
  いる間はトーストがクリックとタッチを下へ通す。
  `alert`（`error`・`warning`）の領域は `status`（`success`・`info`）の上に置き、別々にスクロールするので、
  エラーが溜まっても新しい `success` は見える。閉じるボタンにフォーカスがあるときに同じエラーが来たら、
  新しいトーストの閉じるボタンへフォーカスを移す。
  - 利用者が替わった後に届いた失敗（と「保存しました」）はトーストにしない。`@banto/admin-core` の一覧・
    フォーム・windowed・snapshot は、要求を始めた利用者がログアウトした／別の利用者になったら通知しない
    （同じ利用者の再確認とセッションの無い使い方は今までどおり。公開 API の形は同じ）。`accountId` の無い
    アカウントは、同じログイン名でも再確認のたびに別の利用者とみなす。
  - **消費側への注意**: `@banto/ui` の `createToastStore()` の既定が変わる。時間で消したいエラーは
    `push` の `durationMs` を指定する（ストアの `autoDismissMs` を指定していれば、従来どおり `error` にも
    効く）。`maxToasts: 1` では、いま出した `success` が未読の `error` を追い出す。同じ `kind`・同じ文の残るトーストは 1 つにまとまり、前の id は使えなくなる（明示の `id` と
    アクション付きは対象外）。`maxToasts` は時間で消えるトーストから先に追い出す。`[role="alert"]` の中の
    トーストが残ることに頼る／困る E2E を確かめる。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/banto/errorToastOwner.ts`（利用者が替わったら
    エラーのトーストを消す `watchErrorToastOwner` と、画面の利用者に限る `createUserNotify`）、
    `routes/+layout.svelte` の呼び出し、`createUserNotify` を使うようにした
    `lib/resource/ResourceListPage.svelte`・`lib/resource/ResourceDetail.svelte`・
    `lib/components/CommandPalette.svelte`・`routes/(app)/audit-log/+page.svelte`・
    `routes/(app)/users/+page.svelte`・`routes/(app)/settings/` の `AccountSection`・`AppearanceSection`・
    `DataSection`・`SecuritySection`。自分で足した画面の `notify` も同じに替える。
- fix(dashboard): ウィジェット 1 つの描画の例外を、そのウィジェットの中だけに留める（#1326）。例外を投げたウィジェットの所に「このウィジェットを表示できませんでした」と「もう一度表示」のボタンを出し、ほかのウィジェットはそのまま残る（ドックの区画・1 列の表示・切り出した窓のすべて）。例外は画面に出さず、ウィジェットの id と一緒に `console.error` に出す。自動の再試行はしない。イベント処理と非同期の処理の例外は対象外。
  - 文言キー `dashboard.widgetFailed`・`dashboard.widgetRetry` を追加した。
  - **B（コピーしたテンプレート）**: `lib/components/dashboard/DashboardWidgetFrame.svelte`、`messages/ja.json`・`en.json` を取り込む。試験も取り込むなら `e2e/demo/dashboard-widget-boundary.spec.ts`。
- fix(resource): 一覧（両方の方式）・詳細・履歴の読み込み失敗が固定の文だけで、内部エラーの ID が画面に残らなかった（#1328）。失敗の文を添えて出し、内部エラーでは「通信状態を確認し」の案内を出さない。ID の無い内部エラー（古いサーバーなど）は、DB の文が入り得るので決まった文だけを出す。全件方式の一覧にも再読み込み付きの失敗の表示を足した。
- fix(serve): `banto-serve` が Ctrl-C 以外の停止の合図でも停止処理を通る（#1329）。これまでは
  `systemctl stop`・`docker stop`（SIGTERM）や Windows のコンソールを閉じる操作で、受け付けた書き込みの
  待ちと PostgreSQL バックアップの停止・回収が走らなかった。Unix は SIGINT・SIGTERM（SIGHUP は
  `nohup` を壊すので受けない）、Windows は Ctrl-C・Ctrl-Break・コンソールを閉じる・シャットダウン
  （ログオフの合図はサービスに他人のログオフでも届くので受けない）。停止の表示は
  `shutting down (<合図>)` になる。詳細は[停止の説明](docs/recipes/lan-access.md)。
  - **B（コピーしたテンプレート）**: `apps/admin-template/core/src/stop_signal.rs` と
    `core/tests/banto_serve_stop_signals.rs` を追加し、`core/src/lib.rs` の `pub mod stop_signal;` と
    `core/src/bin/banto-serve.rs`（合図の登録と待ち）を取り込む。
- feat(server): 監視・リバースプロキシ向けのヘルスチェックを足した（#1330）。`GET /api/health`（生存。DB を見ない）と
  `GET /api/health/ready`（DB が 2 秒以内に応えれば 200、そうでなければ 503）。認証と `X-Banto-Client` は要らず、返すのは状態だけ。
  使い分けは [docs/recipes/lan-access.md](docs/recipes/lan-access.md) の「ヘルスチェック」。
  - **B（コピーしたテンプレート）**: `core/src/rest/health.rs`（新規）、`rest/mod.rs`（`mod health`・`pub use`・`api_router` の
    CSRF の層の後ろの `merge`・経路の表）、`resources.rs`（`db` の欄と `db()`）、`core/Cargo.toml`（tokio の `time`、
    試験用に `test-util`）を取り込む。試験は `rest/tests/health.rs` と `rest/tests.rs` の `router_with_token_over`、
    `verify-architecture.mjs` を使うなら `REST_READ` の 2 行。
- feat(backup): 設定 > データからバックアップを 1 件ずつ削除できるようにした（#1331 の第 1 段）。REST は
  `DELETE /api/backups/{fileName}?version=`（`version` は一覧の値。同じ名前の別のファイルに替わっていれば 409）・`DELETE /api/postgres-backups/{id}`（管理者のみ、204）、デスクトップは
  `backups_delete`・`postgres_backups_delete`。一覧に出ているものだけを消し、監査ログに `delete`・`backups` を残す。
  使い方は [docs/recipes/database-backup.md](docs/recipes/database-backup.md)。
  - 一覧・作成・取り込みの応答（`BackupInfo`）に `version` を足した。Rust で `BackupInfo` を自分で組み立てているコードは、
    このフィールドを足す。
  - **B（コピーしたテンプレート）**: `src-tauri/src/lib.rs`（2 コマンドと `invoke_handler` の登録）、
    `src/lib/banto/backupsAdmin.ts`、`settings/DataSection.svelte`・`PostgresBackups.svelte`、`messages` の
    `backup.delete*`、`verify-architecture.mjs` を使うなら `DUAL_PATH` の 2 行を取り込む。
- feat(backup): バックアップの残す数（1〜1000）を決めて、作成が成功したあとに古いものを自動で消せるようにした
  （#1331 の第 2 段）。**既定は無制限**で、設定しなければ何も消えない。REST は `GET`・`PUT /api/backups/config`、
  デスクトップは `backups_config_get`・`backups_config_set`（管理者のみ）。消した 1 件ごとに監査ログに
  `delete`・`backups` を残す。使い方は [docs/recipes/database-backup.md](docs/recipes/database-backup.md)。
  - **消費側への注意**: 取り込み（`import_from_bytes`）で、アプリが作成時に付ける形の名前
    （`banto-YYYYMMDD-HHMMSS(-N).sqlite3`）のファイルは、先頭に `imported-` が付くようになった。
  - **B（コピーしたテンプレート）**: `src-tauri/src/lib.rs`（`backups_config_get`・`backups_config_set` と
    `invoke_handler` の登録、`backups_create_body` は `create_backup` を呼ぶ）、`src/lib/banto/backupsAdmin.ts`、
    `settings/BackupRetention.svelte`（新規）・`DataSection.svelte`・`PostgresBackups.svelte`、`messages` の
    `backup.keep*`、`verify-architecture.mjs` を使うなら `DUAL_PATH`・`ROLE_READ` などの行を取り込む。
- feat(attachments): 添付の行・ファイル・親の記録の食い違いを数える読み取り専用の
  `banto-serve check-attachments` を足す（#1333）。行はあるのに本体が無い・大きさが違う・行の無いファイル・
  親の記録の無い行を、件数と id で表示する。行もファイルも変えない。終了コードは 0 = 食い違い無し、
  1 = 点検できない、2 = 引数の誤り、3 = 食い違いあり（[使い方](docs/recipes/database-backup.md)）。
  - **A（crate を依存に取る）**: `banto-attachments` に `AttachmentsService::check_files`・`record_refs` と
    型 `FileCheck`・`AttachmentRef`・`SizeMismatch` を足した。追加だけで、追従は要らない。
  - **B（コピーしたテンプレート）**: 使うなら `core/src/attachment_check.rs`（新規）と
    `core/tests/banto_serve_check_attachments.rs`（新規）を追加し、`core/src/lib.rs`（`pub mod attachment_check;`）、
    `core/src/bin/banto-serve.rs`（サブコマンド）、`core/tests/pg_attachments.rs` を取り込む。取り込むまで
    動きは変わらない。
- fix(serve): `banto-serve` が使えない設定を黙って既定にせず、起動を止める（#1333）。`PORT`・`BANTO_BIND`・
  `BANTO_VIEWER_PUBLIC` は DB を開く前（復元の適用より前）に確かめ、誤りをすべて表示して終了コード 2 で
  止まる。待ち受けに失敗したとき（使用中・権限なし・この PC に無いアドレス）は、panic ではなく次にする
  ことを表示して終了コード 1 で止まる。
  - **消費側への注意: これまで誤った値のまま動いていたサーバーは、更新後に起動しなくなる。** 更新の前に
    起動の設定（サービスの unit、compose、env ファイル、起動スクリプト）を直す。
    - `PORT` が数でない・65535 を超える（これまでは 8721 で起動した）: 使いたいポートの数にする。
      8721 のままでよければ、指定を消すか空にする。
    - `BANTO_VIEWER_PUBLIC` が `true`・`yes`・`on` など（これまでは無効のまま起動した）: 閲覧公開を
      ON にするつもりなら `1`、そうでなければ指定を消すか `0`。
    - `BANTO_BIND` にポートを付けた値・URL など: アドレスかホスト名だけにし、ポートは `PORT` に指定する。
      空の `BANTO_BIND` も誤りとして止める（変数の展開に失敗したまま、すべてのアドレスで待ち受けない
      ため）。すべてのアドレスで待ち受けるなら指定を消すか `0.0.0.0`、このコンピューターだけなら
      `127.0.0.1` にする。
  - **A（crate を依存に取る）**: `crates/` は変えていない。取り込み直すものは無い。
  - **B（コピーしたテンプレート）**: `core/src/bin/banto_serve_parts/server_env.rs`（新規）と
    `core/tests/banto_serve_config.rs`（新規）を追加し、`core/src/bin/banto-serve.rs`（設定の読み取りと
    待ち受け）と `core/Cargo.toml`（tokio の `net`）を取り込む。取り込むまで動きは変わらない。
- docs(recipes): 上限を持たないものと対処を書いた（#1333）。添付の総量（[database-backup.md](docs/recipes/database-backup.md)「添付の総量と空き容量」）と、遅い接続・同時接続数（[lan-access.md](docs/recipes/lan-access.md)「遅い接続と同時接続数」）。動きは変わらない。
- feat(serve): PostgreSQL の接続プールの大きさを `BANTO_PG_MAX_CONNECTIONS` で指定できる（#1333）。2〜10000、
  未設定・空は今までと同じ 5。不正な値は、ほかの設定の誤りと一緒に DB を開く前に表示して終了コード 2 で
  止まる。SQLite のプールは変わらない。
  - **A（crate を依存に取る）**: `banto-storage` に `postgres::connect_with_max_connections`
    （再公開名 `connect_postgres_with_max_connections`）と `Db::connect_postgres_with_max_connections` を
    足した。既存の関数の署名と動きは変わらず、追従は要らない。
  - **B（コピーしたテンプレート）**: 使うなら `core/src/db.rs`（`init_db_from_target_with_pg_max_connections`）、
    `core/src/bin/banto-serve.rs`、`core/src/bin/banto_serve_parts/server_env.rs`、
    `core/tests/banto_serve_config.rs` を取り込み、`banto-storage` をこの変更を含む版にする。
    取り込むまで動きは変わらない。
- fix(scaffold): コピー先のリポジトリに残った banto 本体専用の物が、動いたり赤くなったりしないようにした（#1335）。
  `deploy-demo.yml` と `template-acceptance.yml` は `pnpm scaffold` が消し、消さないコピーでも `tyaro/banto`
  以外では走らない。scaffold 済みのアプリで `ci.yml` の `add-resource` のテストが失敗していたのを直した。
  `.claude/launch.json` の開発機の絶対パスを無くした。残る物は [rename のレシピ](docs/recipes/rename.md)。
  - **B（コピーしたテンプレート）**: すでに作ったアプリは、上の 2 つのワークフローを消し、
    `scripts/add-resource.test.mjs`・`scripts/check-doc-links.mjs` を取り込む。
- docs(upgrading): [更新手順](docs/upgrading.md#版ごとの必ずやること)に、版ごとの必ずやることの一覧表を足した（#1336）。
  CHANGELOG のメジャーの版が表に無いと、banto 本体では `pnpm check:doc-links` が落ちる。
- docs: Windows のデスクトップ版を配布するための手引き [docs/recipes/desktop-distribution.md](docs/recipes/desktop-distribution.md) を追加した
  （#1337。ビルドと成果物、データの場所、署名と SmartScreen、上書き更新と migration、元の版への戻し方）。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い。
- docs: `banto-serve` を動かし続けるための手引き [docs/recipes/server-operations.md](docs/recipes/server-operations.md) を追加した
  （#1338。タスク スケジューラと systemd の常駐の例、安全な停止が働く場合、定期バックアップ、見張り、ログ、困ったときの表）。
  `lan-access.md` の `banto-serve` の説明を「開発用バイナリ」から「Tauri 不要のサーバー」に直した（見出しのアンカーが変わる）。
  - **B（コピーしたテンプレート）**: 取り込むファイルは無い。
- chore(scaffold): `scripts/rename.mjs` が、banto 本体の保守者向けの `AGENTS.md`・`AGENTS.en.md`・`CLAUDE.md` を、派生アプリ向けのひな形（`docs/templates/`）に差し替えるようにした。書き換えた物と、手つかずかを git で確かめられない物は残す。コピーした後は、最初のコミットをしてから `rename.mjs` を実行する（#1339）。
  - **B（コピーしたテンプレート）**: 作業は無い。すでに rename したアプリで使うなら、`docs/templates/` の 3 つをルートの `AGENTS.md`・`AGENTS.en.md`・`CLAUDE.md` に写し、相対リンクの `../../` と `.app` を外して、`{{APP_TITLE}}` などを自分の値にする。
- docs(security): 脆弱性を非公開で報告する手順と、直す対象の版を `SECURITY.md` に書いた（#1340）。
  - **B（コピーしたテンプレート）**: `SECURITY.md` は取り込まない（報告先が banto のもの）。自分のアプリの報告先で書く。`pnpm scaffold` は、README の案内と一緒に消す（自分の報告先に書き換えてあれば、どちらも残す）。
- chore(cargo): Rust の最低版を `rust-version = "1.95"` として宣言した（#1341）。これまで宣言が無く、古い Rust ではコンパイルエラーで初めて分かった。依存の更新で宣言が古くなると CI が落ちる（`scripts/check-rust-version.mjs`）。週に 1 回、その版で実際にコンパイルできるかも Linux で確かめる（`tauri-check.yml`）。
  - **消費側への注意**: Rust 1.95 未満では、cargo がコンパイルの前に止まる。`rustup update stable` で上げる。
  - **B（コピーしたテンプレート）**: `Cargo.toml` の `[workspace.package]` と各 crate の `rust-version.workspace = true`。検査も使うなら `scripts/check-rust-version.mjs`（と試験）・`scripts/check-versions.mjs`・`.github/workflows/tauri-check.yml`。
- ci(repo): 依存の監査を週に 1 回も回すようにした（`dependency-audit.yml`。#1342）。ci.yml の `audit` は PR と main への push でしか走らないので、開発が止まっている間に公表された脆弱性に気づけなかった。週次は開発依存の `pnpm audit --dev` も見る。失敗すると追跡用の Issue を立てる。
  - **B（コピーしたテンプレート）**: 使うなら `.github/workflows/dependency-audit.yml` を取り込む。
- ci(repo): CodeQL の検査を足した（`codeql.yml`。#1342）。PR では JavaScript / TypeScript と GitHub Actions、週に 1 回は Rust も見る。必須チェックにはしない。あわせて `ci.yml`・`tauri-check.yml`・`template-acceptance.yml` の既定の権限を `contents: read` に絞った。
  - **B（コピーしたテンプレート）**: `codeql.yml` は banto 本体専用なので取り込まない（`pnpm scaffold` が消す）。`ci.yml`・`tauri-check.yml` の `permissions: contents: read` は取り込むとよい。自分で書き込みの要るジョブを足しているなら、そのジョブに `permissions` を書く。
- ci(repo): Windows の配布ビルド（`tauri:build:windows`）を週に 1 回通しで回し、インストーラの中身（名前、本体と昇格ヘルパー、LAN 向けの Web UI）を検査するようにした（`desktop-bundle.yml` と `scripts/verify-desktop-bundle.mjs`。#1345）。これまでの CI は `tauri build` をしないので、配布ビルドの不備はリリースの後まで分からなかった（#478）。失敗すると追跡用の Issue を立てる。インストーラもアプリも起動しない。
  - **B（コピーしたテンプレート）**: 使うなら `.github/workflows/desktop-bundle.yml`・`scripts/verify-desktop-bundle.mjs`・`scripts/verify-desktop-bundle.test.mjs` を取り込む（ci.yml の試験の step も。`scripts/build-fw-elev.mjs` が要る）。
- fix(ui): 監査ログ・ユーザー管理・履歴・バックアップの日時を、表示の言語とブラウザーの時刻で秒まで表示する。
  監査ログのロールは表示名で出し、時刻の絞り込みはローカルの日の境目でサーバーへ渡す（#1346）。
  - **B（コピーしたテンプレート）**: `lib/banto/dateTime.ts`・`roleLabel.ts` を追加し、`auditLogAdmin.ts`・
    `providers/demoAuditLog.ts`・`Header.svelte`・`ResourceHistory.svelte`・監査ログ / ユーザー管理 /
    設定のデータの画面を取り込む。CSV 出力とセルのコピーは保存された値（UTC）のまま。
- feat(admin-template): 監査ログの画面の上部をまとめ、表を広くした（#1347）。説明と件数は 1 行にし、「再読み込み」と
  CSV の書き出しは見出しの操作の位置に並べる。保持ポリシーと 2 つのボタンの注記は「詳しく」の折りたたみに移した
  （既定は閉じる。CSV のボタンの説明は閉じていても支援技術に届く）。デモの注記と読み込みの失敗の表示は
  折りたたまない。監査の記録・権限・API・読み込みは変えない。
  - **B（コピーしたテンプレート）**: `routes/(app)/audit-log/+page.svelte` と `messages/{ja,en}.json`
    （`audit.more` を追加）。試験を写している場合は `e2e/visual/{a11y,audit-export}.spec.ts`。
- feat(admin-template): ユーザー管理の画面を一覧が主の形にした（#1347）。作成は商品の一覧と同じ位置・見た目の
  「新規作成」から開き、設定の「入力の表示」に従ってドロワーかダイアログで出る。入力の途中で閉じる・画面を
  離れるときは確認し、閉じたら入力（パスワードを含む）を残さない。編集の欄は行を選んだときだけ出て、閉じる
  ボタンで閉じられる（それまで一覧は全幅）。選んだアカウントが一覧から消えたら閉じる。認可・監査・API は変えない。
  - **B（コピーしたテンプレート）**: `routes/(app)/users/+page.svelte` と `messages/{ja,en}.json`
    （`users.selectPrompt`・`users.selectHint` を削除、`users.createHeading`・`users.listDesc` の文言を変更。
    画面の文言を上書きしている場合は、削除した 2 キーの上書きは使われなくなる）。試験を写している場合は
    `e2e/tests/smoke.spec.ts`・`e2e/demo/{admin-readonly,client-texts,users-layout}.spec.ts`・
    `e2e/visual/{a11y,users-form-messages}.spec.ts`・`e2e/tests-public-viewer/with-login/public-viewer-login.spec.ts`。
- feat(admin-template): ダッシュボードの KPI の帯と月別の推移を見やすくした（#1348）。KPI は帯の幅に応じて 4 列か
  2×2 になる（3 + 1 に崩れず、スマホも 2×2）。「在庫合計」の横の小さい折れ線は外した（商品の最終更新月ごとの件数で、
  在庫の推移と読まれるため。作者が足したタイルの `sparkline` は描き、72px の幅が取れないときは出さない）。途中の月
  （データの最新の日が末日より前の月と、期間が途中から始まる最初の月）は「月別更新件数」の線から
  外し、チャートの下で断る（外すと 2 か月未満になるときは外さず、途中の集計と断る）。月別の面グラフの縦軸は 0 から。
  - **B（コピーしたテンプレート）**: `lib/components/DashboardKpiStrip.svelte`・`lib/components/dashboard/charts/MonthlyWidget.svelte`・
    `lib/banto/{dashboardPeriod,dashboardData.svelte,dashboardKpis}.ts` と `messages/{ja,en}.json`
    （`dashboard.monthPartialExcluded`・`dashboard.monthPartialIncluded` を追加）。`DashboardData` に `range` が増えた
    ので、自分で組み立てている箇所（試験など）は足す。`scripts/scaffold.mjs` も写す。試験を写している場合は
    `e2e/visual/reflow-200.spec.ts`。
- feat(admin-template): ダッシュボードの「カテゴリ別在庫（価格帯積立）」を横向きの棒にした（#1348）。縦の棒では狭い画面で
  カテゴリ名が 5 本中 2 本しか出なかった。横向きなら 5 本すべての名前が出る。
  - **B（コピーしたテンプレート）**: `lib/components/dashboard/charts/StackedBarWidget.svelte`（`BarChart` に `horizontal`）。
    試験を写している場合は `e2e/visual/reflow-200.spec.ts`。
- feat(users): アカウントを無効にする・有効に戻す口を足した（#1351）。REST・Tauri・共通認証の発行元と、ユーザー管理・監査ログの画面。無効にすると、その人の LAN・デスクトップ・「ログイン状態を保持」のセッションは次の要求で切れ、ログインはパスワード違いと同じ応答で断る（理由 `account_disabled` は `login_failed`・`issue_failed` の監査にだけ残る）。共通認証の発行元は新しい証明を出さず（パスワードを確かめた後、証明に署名する前に無効にされた・パスワードやロールが変わった要求も断り、監査に `account_changed` を残す）、見直しはアカウントの失効（`account`）と答える。組み込みの `admin`・自分自身・最後の「ログインできる管理者」は無効にできない。無効なアカウントは「ログインできる管理者」に数えない（起動の検査・復元の検査・ログイン必須への切り替え・降格と削除のガード）。無効なままでも、表示名と権限の変更・パスワードの再設定・削除はでき、再設定しても有効には戻らない。有効に戻しても前のセッションは戻らない。REST は `PUT /api/users/{id}/disabled`（本文 `{ "disabled": bool, "version"?: number }`、応答は `PUT /api/users/{id}` と同じ行）、Tauri は `users_set_disabled`。監査の action は `disable`・`enable`。画面では、ユーザーの一覧に「状態」の列が出て、編集パネルと行の右クリックメニューから無効にする・有効に戻すを行う（どちらも確認を挟む。自分自身と組み込みの行は無効にできない）。監査ログは `disable`・`enable` と、`account_disabled` の理由を言葉で出す。
  - **消費側への注意**: `users` に列 `disabled_at` が増える。`UsersService` を使うアプリは、タグを上げる前に標準の組の migration `0022_users_disabled_at.sql`（SQLite・PostgreSQL）を入れる（入れないと `list_users`・`verify`・`get_by_username`・`has_admin` などが失敗する）。`UserSummary` に `disabled_at`（wire は `disabledAt`、有効なら `null`）が増えたので、Rust で `UserSummary` を組み立てている・`..` なしで分解しているコードはコンパイルが落ちる。`UsersService::get_by_username` は無効なアカウントを返さない（`None`）。`verify` の戻り値の型は変わらない。1 つの DB を複数のサーバーで使っているなら、古い版を全部止めてから migration を適用する（動いたままの古い版は無効化を見ない）。理由を知りたい呼び手は `verify_login`（`LoginCheck`）を使う。`users` を自前の SQL で読んで認可・管理者の数を決めている所は `disabled_at IS NULL` を足す。その人が発行した機械トークン、パスワードなしで入る端末、公開の閲覧は切れない。下流ごとの手順は [downstream-notes](docs/downstream-notes.md) の「v16.0.0」。
  - **A（クレート）**: `banto-admin-services` に `UsersService::set_disabled`・`verify_login`、`LoginCheck`、`user_set_disabled_detail`、`login_failed_account_disabled_detail`、`LOGIN_FAILED_ACCOUNT_DISABLED`。`banto-server` に `routes::set_user_disabled`・`SetUserDisabled` と、`users_router` の `PUT /api/users/{id}/disabled`。
  - **B（コピーしたテンプレート）**: `core/migrations-sqlite/0022_users_disabled_at.sql`・`core/migrations-postgres/0022_users_disabled_at.sql`（新規）、`src-tauri/src/lib.rs`（`users_set_disabled`・`users_set_disabled_body`、`generate_handler!`、`login_body` と自動ログインの `verify_login` への置き換え、`autologin_failed_detail`）、`core/src/rest/mod.rs`（Route table の行）、`scripts/verify-architecture.mjs`（対の表の `users_set_disabled`）。画面は `src/routes/(app)/users/+page.svelte`（見出し「Danger zone」の直書きは文言の鍵にした）、`src/routes/(app)/audit-log/+page.svelte`、`src/lib/banto/usersAdmin.ts`（`UserSummary.disabledAt`・`setUserDisabled`・`disableBlockedReason`）、`src/lib/banto/providers/demoUsers.ts`（無効な見本を 1 人）、`src/lib/resource/auditChanges.ts`（`auditRefusalReason`、`disable`・`enable` の変更の表）。文言の鍵は `messages/{ja,en}.json` の `common.accountStatus`・`common.accountEnabled`・`common.accountDisabled`・`common.accountDisabledSince`、`audit.actionDisable`・`audit.actionEnable`・`audit.colReason`・`audit.reasonAccountDisabled`、`users.dangerZone`・`users.disable`・`users.enable`・`users.disableDesc`・`users.enableDesc`・`users.disableSelf`・`users.rowMenuDisableSelf`・`users.disabledNotice`・`users.disableConfirmTitle`・`users.disableConfirm`・`users.enableConfirmTitle`・`users.enableConfirm`・`users.disabled`・`users.enabled`・`users.conflictNotDisabled`・`users.conflictNotEnabled`。
- feat(users): パスワードでのログインが成功した時刻を、アカウントごとに残すようにした（#1351）。ユーザー管理の一覧に「最終ログイン」の列を足した（記録が無ければ「記録なし」、パスワードを持たない組み込みの `admin` は「-」）。「ログイン状態を保持」で使い続けている人の日時は、パスワードを入れ直すまで変わらない。書くのは、LAN のログイン、デスクトップのログインと起動時の自動ログイン、共通認証の発行元が証明を出したとき（参加のアプリからのログインも発行元の `users` に書く）。断ったログイン、パスワードの確かめだけ（`verify`・`verify_login`。自動ログインの登録の確認など）、「ログイン状態を保持」での使い続けでは動かない。記録は `version`・`updated_at`・`auth_epoch` を動かさないので、編集中の管理者に競合を起こさず、セッションも切れない。書き込みに失敗しても、ほかの処理のロックで 2 秒待っても書けないときも、ログインは通り、標準エラーに警告の行を 1 つ出す。監査の行は増えない。接続元（IP）は持たない。
  - **消費側への注意**: `users` に列 `last_login_at` が増える。`UsersService` を使うアプリは、タグを上げる前に標準の組の migration `0023_users_last_login_at.sql`（SQLite・PostgreSQL）を入れる（入れないと `list_users` と、ユーザーの更新・無効化・削除が「列が無い」で失敗する）。`UserSummary` に `last_login_at`（wire は `lastLoginAt`。記録が無ければ `null`、あれば `created_at` と同じ書式の文字列）が増えたので、Rust で `UserSummary` を組み立てている・`..` なしで分解しているコードはコンパイルが落ちる。列を足す前のログインは分からないので、既存の行は `null` で始まる。LAN は `audited_credential_verifier`、発行元は `IssuerService::login` を使っていれば、直さなくても記録される。デスクトップのログインを自前で書いている下流は、成功した所で `UsersService::record_login_or_warn(id)` を呼ぶ。下流ごとの手順は [downstream-notes](docs/downstream-notes.md) の「v16.0.0」。
  - **A（クレート）**: `banto-admin-services` に `UsersService::record_login`・`record_login_or_warn`、`UserSummary::last_login_at`。`IssuerService::login` と、`banto-server` の `routes::audited_credential_verifier` が、成功したときに記録する。
  - **B（コピーしたテンプレート）**: `core/migrations-sqlite/0023_users_last_login_at.sql`・`core/migrations-postgres/0023_users_last_login_at.sql`（新規）、`src-tauri/src/lib.rs`（`login_body` と起動時の自動ログインの成功の所に `record_login_or_warn` の呼び出し）。画面は `src/routes/(app)/users/+page.svelte`（列）、`src/lib/banto/usersAdmin.ts`（`UserSummary.lastLoginAt`）、`src/lib/banto/providers/demoUsers.ts`（見本の値）。文言の鍵は `messages/ja.json`・`en.json` の `users.colLastLoginAt`・`users.noLoginRecord`。
- feat(users): 「パスワードの変更が必要」の印を足した（#1351）。サーバーの側（共有クレート・REST・共通認証の発行元と参加のアプリ）とデスクトップのコマンドで、画面は次の PR。印は、管理者がアカウントを作るとき・パスワードを再設定するとき・今のパスワードのまま付けるときに付く。印のあるアカウントはログインできるが、本人がパスワードを変えるまで、REST は `GET /api/auth/check`・`GET /api/auth/identity`・`POST /api/auth/change-password`・`POST /api/auth/logout` のほかを `403`（本文 `{ "kind": "password_change_required", "message": … }`）で断る。`/api/events` も開けず、開いていた分は次の見直しで閉じる。本人が変えると印は外れ、変えたセッションはそのまま使え、その人のほかのセッションは切れる。印のある間は、今と同じパスワードへの変更を断る（`newPassword` の検証エラー）。今のパスワードのまま印を付けると、その人のセッションは切れる（外すだけなら切れない）。組み込みの `admin` と自分自身には付けられない。印のある管理者も「ログインできる管理者」に数える。本人の変更は、パスワードを確かめた後に管理者が印を付けた・無効にしたときは書かずに断る。共通認証の発行元は、印のあるアカウントに証明を出さず、`{ "result": "password_change_required" }` と答える（パスワードが合ったときだけ。監査は `issue_failed`、理由 `password_change_required`）。見直しはアカウントの失効（`account`）と答える。参加のアプリは、ログインを「パスワードの変更が必要です。利用者を管理しているアプリでパスワードを変更してから、もう一度ログインしてください。」と断る。REST は `PUT /api/users/{id}/must-change-password`（本文 `{ "mustChangePassword": bool, "version"?: number }`、応答は `PUT /api/users/{id}` と同じ行）と、`POST /api/users`・`POST /api/users/{id}/reset-password` の本文の `mustChangePassword`（省くと `false`）。`GET /api/auth/identity` は、印のある間だけ `passwordChangeRequired: true` を足し、`permissions` を空にする。デスクトップ（Tauri）も同じで、印のあるセッションは `auth_check`・`auth_identity`・`auth_resolve`・`auth_change_password`・`auth_logout` のほかのコマンドを `forbidden` で断られ（監査の `denied` は残らない）、`auth_identity`・`auth_resolve` の `identity` に `passwordChangeRequired: true` が付く。自動ログインは印のあるアカウントでもセッションを作るが、使えるのはこの 5 つだけ。ログイン不要モードは影響を受けない。コマンドは `users_set_must_change_password`（引数 `id`・`mustChangePassword`・`version?`）と、`users_create`・`users_reset_password` の引数 `mustChangePassword`（省くと `false`）。監査の action は `require_password_change`・`clear_password_change`。作成と再設定の監査には、印が変わったときだけ `mustChangePassword` の前後が残る。
  - **消費側への注意**: `users` に列 `must_change_password` が増える。`UsersService` を使うアプリは、タグを上げる前に標準の組の migration `0024_users_must_change_password.sql`（SQLite・PostgreSQL）を入れる（入れないと `list_users`・`change_password`・`reset_password` などが失敗する）。`UserSummary` に `must_change_password`（wire は `mustChangePassword`）が増えたので、Rust で `UserSummary` を組み立てている・`..` なしで分解しているコードはコンパイルが落ちる。`LoginOutcome`（`banto-server` と `banto-admin-services::identity` の両方）に `PasswordChangeRequired` が増えたので、`_` なしで `match` しているコードもコンパイルが落ちる。`AuthState` を自分で組み立てていても、`users_router` に渡していれば判定が取り付く。`users_router` を使わず自前の口で印を付けるアプリは `.with_password_change_reader(user_password_change_reader(users))` を足す（足さないと印は判定されない）。デスクトップの `banto://event` は、有効なセッションがあり、印の無いときだけ届く（今まではログイン画面にも届いていた）。`AuthState::authenticate`・`authenticate_with_permissions` は印のあるセッションに `Err(BantoError::Forbidden)` を返し、`revalidate`・`revalidate_with_permissions` は `Ok(None)` を返す。既存の `reset_password` は印を外す。共通認証を使っているなら、参加のアプリを先に上げる（古い参加のアプリは新しい答えを知らず、「応答を確かめられない」と断って運用への知らせを出す）。その人が発行した機械トークン、パスワードなしで入る端末、公開の閲覧は影響を受けない。デスクトップ（Tauri）の判定はアプリのコードなので、下流は `src-tauri/src/lib.rs` の照合と通す口を自分で取り込む（取り込むまで、デスクトップでは印が判定されない）。下流ごとの手順は [downstream-notes](docs/downstream-notes.md) の「v16.0.0」。
  - **A（クレート）**: `banto-admin-services` に `UsersService::create_user_with_password_change`・`reset_password_with_password_change`・`set_must_change_password`・`password_change_required`、`user_set_must_change_password_detail`・`user_password_reset_detail`・`user_create_detail_with_password_change`、`identity::LoginOutcome::PasswordChangeRequired`・`ISSUE_FAILED_PASSWORD_CHANGE_REQUIRED`。`banto-server` に `AuthState::with_password_change_reader`、`PasswordChangeReader`、`routes::user_password_change_reader`・`set_user_must_change_password`・`SetUserMustChangePassword`、`LoginOutcome::PasswordChangeRequired`、`PASSWORD_CHANGE_REQUIRED_KIND`・`PASSWORD_CHANGE_REQUIRED_MESSAGE`・`LOGIN_PASSWORD_CHANGE_REQUIRED_MESSAGE`、`users_router` の `PUT /api/users/{id}/must-change-password`。
  - **B（コピーしたテンプレート）**: `core/migrations-sqlite/0024_users_must_change_password.sql`・`core/migrations-postgres/0024_users_must_change_password.sql`（新規）、`core/src/rest/mod.rs`（Route table の行）、`scripts/scaffold.mjs`（`rest/tests.rs` の印の数）、`src-tauri/src/lib.rs`（`mod password_change_gate`、`AuthIo::password_change_required`、`read_session_source`・`gated_session_at`・`current_session_at`・`displayed_session`・`session_allowing_password_change`・`resolve_body`・`change_own_password`・`auth_check`、`forward_events`、`Identity` の `passwordChangeRequired`、`users_set_must_change_password`、`users_create`・`users_reset_password` の引数）、`src-tauri/src/tests.rs`・`src-tauri/src/tests/config_drafts.rs`（試験）、`scripts/verify-architecture.mjs`（対の表の行）、`scripts/lib/add-resource-rust.mjs`（足したリソースの書き込みが、変更待ちのアカウントを断る試験も出す）。
- feat(users): 「パスワードの変更が必要」の画面を足した（#1351）。印のある人がログインすると（デスクトップの自動ログインも）、専用の変更画面だけが出る。できるのは変更とログアウトで、変えると通常の画面に入る。変更画面には、確かめたアカウントのユーザー名を出す。別のタブで別の人がログインしたら、確認が済むまでフォームを隠して入力を捨て、前の人の入力を新しい人の資格で送らない。ユーザー管理の作成と再設定には「次のログインでパスワードの変更を求める」のチェックが出る（初めからオン。自分自身の再設定には出ない）。選んだユーザーには、今のパスワードのまま求める・取り消す操作が出る。一覧の「状態」の列は「有効・変更待ち」になる。監査ログは `require_password_change`・`clear_password_change` と項目 `mustChangePassword`、拒否の理由 `password_change_required` を言葉で出す。
  - **消費側への注意**: 画面の作成・再設定は初めからオンなので、画面から作ったアカウントは最初のログインで変更を求められる（API で省いたときは今までどおりオフ）。画面はコピーしたテンプレートのコードなので、下流は取り込むまで変更画面が出ない。`(app)` の外に自前のルートがあるなら、そのルートは自分で印を見る。手順は [downstream-notes](docs/downstream-notes.md) の「v16.0.0」。
  - **A（`@banto/admin-core`）**: `Identity` に省略できる `passwordChangeRequired`（欠けていれば「不要」）。`AuthProvider.changePassword` に省略できる 3 つ目の引数 `{ expectRevision }`。画面が確かめたときの資格と違えば、要求を出さずに `{ success: false, superseded: true }` を返す（HTTP・Tauri の provider。渡さなければ今までどおり）。
  - **B（コピーしたテンプレート）**: 新規は `src/routes/password-change/+page.ts`・`+page.svelte`、`src/lib/banto/passwordChange.ts`・`sessionCheckFailed.ts`、`src/lib/components/PasswordChangeFields.svelte`・`AuthFrame.svelte`。変更は `src/routes/(app)/+layout.ts`、`src/routes/login/+page.svelte`（枠を `AuthFrame` に移した）、`src/routes/panel/[id]/+page.svelte`、`src/routes/(app)/settings/AccountSection.svelte`、`src/routes/(app)/users/+page.svelte`、`src/routes/(app)/audit-log/+page.svelte`、`src/lib/banto/usersAdmin.ts`（`UserSummary.mustChangePassword`、`CreateUserInput.mustChangePassword` は必須、`resetUserPassword` の 3 つ目の引数は必須、`setUserMustChangePassword`）、`src/lib/banto/providers/demoUsers.ts`（印のある見本を 1 人）、`src/lib/resource/auditChanges.ts`。文言の鍵は `messages/{ja,en}.json` の `app.checkingSession`、`auth.changeRequiredTitle`・`auth.changeRequiredReason`・`auth.changeRequiredPanel`、`common.accountPasswordPending`、`audit.actionRequirePasswordChange`・`audit.actionClearPasswordChange`・`common.accountPasswordChange`・`common.accountPasswordChangeRequired`・`common.accountPasswordChangeNotRequired`・`audit.reasonPasswordChangeRequired`、`users.requirePasswordChange`・`users.mustChangeNotice`・`users.mustChange`・`users.mustChangeClear`・`users.mustChangeDesc`・`users.mustChangeClearDesc`・`users.mustChangeSelf`・`users.mustChangeConfirmTitle`・`users.mustChangeConfirm`・`users.mustChangeRequired`・`users.mustChangeCleared`・`users.conflictMustChange`。
- feat(admin-template): CSV 取り込みで列の対応を選べるようにする（#1352）。見出しは内部名に加えて
  画面の項目名でも一致し、確認パネルの「列の対応を変更」で CSV の列ごとに取り込み先を選べる。
  取り込みに成功した対応は、その端末にユーザーごと・リソースごとに覚える（覚えない選択と、消す操作がある）。
  - **消費側への注意**: 画面の項目名を見出しにした列は、これまで「無視される列」だったが、今回から
    取り込まれる。同じ見出しが 2 列あるときは、後ろではなく先の列を使う。必須の列の不足を知らせる
    文言も変わる。
  - **B（コピーしたテンプレート）**: `lib/resource/csvMapping.ts`・`csvMappingStore.ts`（新規）と
    `csvImport.ts`・`ResourceImportPanel.svelte`・`ResourceListPage.svelte`、`messages/ja.json`・
    `en.json` の `resource.importMapping*` と `resource.importMissingRequiredDetail` を取り込む。
    `buildImportPreview` は、ファイルの文字列ではなく解析済みの行と列の対応を受け取る。
- feat(forms): 値をほかの項目から自動で計算できるようにする（#1353）。`FieldDef` に `compute` を足す。
  `readonly` の欄は計算項目、ほかは手で直せる提案。純関数 `recalculated` を公開し、テンプレートの詳細画面は
  保存の競合で計算項目を計算し直す。`/ui-demo` に見本。
  - **消費側への注意**: 追加のみで、`compute` の無いスキーマは変わらない。正しい値はサーバーで計算・検証する。
    `FormDraft` は `compute` を持つスキーマを受け付けない。CSV 取り込みでは計算しない。
  - 詳細画面は、直した後に非表示になって送らない項目があると、計算項目をサーバーに残る値で計算して送る。
  - 詳細画面の保存の競合も直した。送り直すとき、画面に出していない項目と、こちらで変えていない `readonly` の項目は
    相手の値に合わせる。「相手の値を採る」で、画面に出していない項目の値が消えることがあったのも直した。
  - **B（コピーしたテンプレート）**: `lib/resource/ResourceDetail.svelte` と `lib/resource/conflict.ts` を取り込む
    （テストも持っていれば `lib/resource/conflict.test.ts`）。取り込まないと、保存の競合で金額などの計算項目が
    入力と合わない値で送られることがある。`/ui-demo` の見本が要るなら `routes/(app)/ui-demo/+page.svelte` と
    `messages/ja.json`・`en.json` の `uiDemo.computed.*`。
- feat(forms): 選択肢をほかの項目の値で変えられるようにする（#1353）。`FieldDef` に `dependsOn` と
  `optionsFor` を足し、`search` に 3 つ目の引数 `values` を渡す。親を変えると、合わなくなった子の値は空になる。
  `columnsFromSchema` は連動する列とその親をセル編集できなくし、テンプレートの `referenceFrom` は
  `filters` に関数を受け付ける。`/ui-demo` に見本。
  - **消費側への注意**: 追加のみで、`dependsOn` の無いスキーマは変わらない。組み合わせの正しさはサーバーで
    検証する。`FormDraft` と CSV 取り込みでは働かない。
    参照選択の `search` は常に 3 引数で呼ばれるので、引数の完全一致を見る試験があれば直す。
  - **B（コピーしたテンプレート）**: `lib/banto/reference.ts` を取り込む。`/ui-demo` の見本が要るなら
    `routes/(app)/ui-demo/+page.svelte` と `messages/ja.json`・`en.json` の `uiDemo.dependent.*`。
- feat(admin-template): 一覧で選んだ行だけを CSV に出力できるようにする（#1354）。1 行以上選ぶと
  「…」メニューに「選択したN件をCSVエクスポート」が足される。並びは一覧のとおりで、値は出力時の
  もの。消えた行・条件に合わなくなった行は件数を知らせる。
  - **消費側への注意**: CSV 出力のある一覧では、削除できない人（閲覧者を含む）にも行の
    チェックボックスの列と一括操作バー（削除のボタンは無い）が出る。チェックボックスのある
    グリッドでは、読み取り専用でも Space は行を開かずに選択を切り替える（行を開くのは Enter）。
  - **B（コピーしたテンプレート）**: `lib/resource/ResourceListPage.svelte`・
    `lib/resource/exportRows.ts` と、`messages/ja.json`・`en.json` の
    `resource.exportSelected*`・`resource.exportedSelected*` を取り込む。
- feat(attachments): 添付で複数のファイルを選べるようにし、ドラッグ&ドロップと画像の貼り付けでも追加できるようにした（#1355）。
  添付パネル（`@banto/attachments`）と `file` 欄（`@banto/forms`）の両方。パネルは 1 件ずつ順に送り、失敗はファイル名と理由を並べて残りを送る。
  空のファイルと 25 MB を超えるファイルは送る前に断り、サーバーが断ったときはその理由を表示する（これまでは「validation failed」だった）。
  受け口の外に落としたファイルは、ブラウザが開かないようにした。
  - **消費側への注意**: 文言の型にキーが増えた（`AttachmentsMessages` は `uploadFailed`・`folderRefused`・`dropHint`・`addHint`・`pastedName`、
    `FileFieldMessages` は後ろの 4 つ）。`Required<AttachmentsMessages>` や `FileFieldMessages` を全部埋めるアプリは足す。
    ボタンの下に案内が 1 行増えるので、画面の基準画像を持つアプリは作り直す。
  - **B（コピーしたテンプレート）**: `lib/banto/attachmentsAdmin.ts`・`attachmentsMessages.ts`・`i18n.ts`・`fileDropGuard.ts`（新規）、`routes/+layout.svelte`、
    `messages/ja.json`・`en.json` の `attachments.*` と `fileField.*` の追加分、`src-tauri/tauri.conf.json` の窓の `dragDropEnabled: false`
    （無いと Windows のデスクトップ版にドロップが届かない）を取り込む。
- feat(admin-template): PDF の添付を画面の中で開けるようにした（#1355）。添付の一覧の PDF に「開く」が出て、ダイアログで読める
  （詳細ページと一覧の引き出し）。PDF として開けないファイルは、ダイアログからダウンロードできる。
  `@banto/attachments` の `AttachmentsPanel` に任意の `canOpen(item)`・`onOpen(item)` を足した（両方を渡した行にだけ「開く」を出す）。
  - **消費側への注意**: `canOpen`・`onOpen` を渡さなければ表示は変わらない。文言の型にキーが増えた（`AttachmentsMessages.open`）。
    `Required<AttachmentsMessages>` を全部埋めるアプリは足す。
  - **B（コピーしたテンプレート）**: `lib/components/AttachmentPdfDialog.svelte`・`lib/banto/attachmentPdf.ts`（と試験）を足し、
    `routes/(app)/items/ItemAttachments.svelte`・`lib/banto/attachmentsMessages.ts`・`messages/ja.json`・`en.json` の
    `attachments.open` を取り込む。`@banto/pdf-viewer-svelte` の依存と `vite.config.ts` の `pdfjsAssets()` が要る
    （`/ui-demo` の見本を外していたら足し直す。[レシピ](docs/recipes/pdf-viewer.md)）。
- feat(attachments): 大きいファイルを送るときに進捗を表示するようにした（#1355）。添付パネル（`@banto/attachments`）と `file` 欄（`@banto/forms`。
  保存のあとの `uploadPendingFiles` の間も）。1 件が 500ms を超えると、送った量と棒を出し、送り終えて応答を待つ間は「処理中…」にする。
  続けて送るときは、一度出たら次のファイルからは待たずに出す。
  `AttachmentsClient.upload`・`FileFieldClient.upload` に任意の第 4 引数 `onProgress(sentBytes, totalBytes)` を足した。
  呼ばないクライアント（デスクトップ版を含む）は、量の無い動く棒になる。
  - **消費側への注意**: 3 引数のクライアントはそのまま使える。ただし `upload: uploadAttachment` のように、第 4 引数に別の型を持つ関数を
    そのまま渡していると型が合わない（下の B の形にする）。`upload` の呼び出しを引数まで検査している試験は第 4 引数の分を直す。
    文言の型にキーが増えた（`uploadAmount`・`uploadProcessing`。`AttachmentsMessages` と `FileFieldMessages` の両方）。
    `Required<AttachmentsMessages>` や `FileFieldMessages` を全部埋めるアプリは足す。
  - **B（コピーしたテンプレート）**: `lib/banto/attachmentsAdmin.ts`（ブラウザの送信が `fetch` から `XMLHttpRequest` に変わる）・`attachmentsClient.ts`・
    `attachmentsMessages.ts`・`i18n.ts`、`lib/resource/sessionUpload.ts`、`messages/ja.json`・`en.json` の `attachments.upload*`・`fileField.upload*` の
    追加分を取り込む。
- feat(backup): 最後のバックアップからの経過を出し、長く取っていないときは管理者のダッシュボードで知らせるようにした
  （#1356）。**知らせるまでの日数の既定は 7 日**（0 で知らせない、1〜365）。設定 > データのバックアップのカードに
  「最後のバックアップ: N 日前」を出す。REST は `GET /api/backups/status`、デスクトップは `backups_status`
  （管理者のみ）。使い方は [docs/recipes/database-backup.md](docs/recipes/database-backup.md)。
  - **更新したアプリで、バックアップが 7 日より古い（1 件も無く、DB を使い始めて 7 日以上の）場合は、お知らせが出る**。
    外部ツールでバックアップを取っている場合は日数を 0 にする。
  - `GET /api/backups/config` と `BackupSettings` に `reminderDays` を足した。`PUT` は送った項目だけを変える
    （無制限は `0`。`null` は 422）。監査の detail に `backupReminderDays` が加わる。デスクトップの
    `backups_config_set` の引数は `config`（オブジェクト）になった。
  - **A（crate を使うコード）**: 保存は `BackupSettingsUpdate`（変えない項目は `None`）で渡す。
    `BackupService::save_keep_count` は `save_backup_config` に改名した。
    `banto_core::datetime::system_time_from_iso_datetime` を足した。
  - **B（コピーしたテンプレート）**: `src-tauri/src/lib.rs`（`backups_status` と `invoke_handler` の登録、
    `backups_config_set` の引数）、`src/lib/banto/backupsAdmin.ts`、`lib/components/BackupReminder.svelte`
    （新規）と `dashboard/+page.svelte` の 2 行、`settings/LastBackup.svelte`（新規）・`BackupRetention.svelte`・
    `DataSection.svelte`・`PostgresBackups.svelte`、`messages` の `backup.settings*`・`backup.reminder*`・
    `backup.last*`（`backup.keepSave`・`backup.keepSaved` は削除）、`verify-architecture.mjs` を使うなら
    `backups_status` の行を取り込む。
- fix(report, charts): 日報の見本と、チャート・帳票の既定の数値・日付の書式が、表示言語に追従しないのを直した（#1358）。
  - `@banto/report` の `renderReport`（`RenderOptions`）・`ReportView`、`@banto/charts` の既定の書式を持つチャート（`Sparkline`・`ScatterChart` 以外）に、任意の `locale`（BCP 47）を足した。**渡さなければ動きは今までと同じ**。`formatters`・`formatValue`・`formatY`・`formatDate` を渡した所はそちらが優先する。`Intl` が受け付けない文字列は `RangeError` になる。
  - テンプレートの日報は、英語の表示では英語の見本（`daily.en.md`）を使う。日報・ダッシュボードの分布・`/chart-gallery/marks`・`/theme-lab` のチャートの数値と、ダッシュボードの推移の小数点は表示言語に従う。
  - **B（コピーしたテンプレート）**: `lib/banto/reports/daily.en.md`・`daily.test.ts`（新規）、`routes/(app)/items/report/+page.svelte`、`lib/components/dashboard/charts/SpcWidget.svelte`・`TrendWidget.svelte`、`routes/(app)/chart-gallery/marks/+page.svelte`、`routes/(app)/theme-lab/ThemeLabCharts.svelte` を取り込む。`daily.md` を書き換えた帳票は、`daily.en.md` も合わせて書き換える（差し込みの一致は `daily.test.ts` が見る）。日本語だけでよければ [docs/recipes/remove-optional-assets.md](docs/recipes/remove-optional-assets.md) の「帳票デモ」のとおり英語版を消す。
- feat(admin-template): レコードを複製して新規登録できるようにする（#1359）。詳細フォーム
  （ページと引き出し）に「複製」ボタン、一覧の行に文脈メニュー「開く」「複製」を足す。元の値を
  入れた新規フォームが開き、保存するまで登録しない。リソース定義の `duplicate` で有効にする
  （items と生成器の出力は有効）。
  - **消費側への注意**: 複製を有効にした一覧の行では、新規登録の権限がある人にはブラウザ標準の
    右クリックメニューが出なくなる。
  - **B（コピーしたテンプレート）**: `lib/resource/duplicate.ts`・`ResourceDetail.svelte`・
    `ResourceListPage.svelte`・`ResourceServerGrid.svelte`・`ResourceClientGrid.svelte`・
    `columns.ts`・`types.ts` と、`messages/ja.json`・`en.json` の `resource.duplicate`・
    `resource.rowMenuOpen`・`resource.rowMenu` を取り込む。有効にするには定義に `duplicate`、
    `new/+page.svelte` に `copyFrom`（add-resource レシピ）。
- feat(forms, template): スキーマに欄の無い部分（明細行の表など）を、詳細フォームでレコードと一緒に扱う口を足した（#1360）。`@banto/forms` の `BantoForm` に、欄と保存ボタンの行の間へ描く snippet `beforeFooter`（引数は `disabled` だけ）を足した。テンプレートのリソース定義には `extraKeys` を足した。キーごとに、編集の部品（`form`）・同じかどうかの比べ方（`equals`）・保存前の検証（`validate`）・409 のダイアログでの 1 行の表示と見比べる中身（`summary`・`detail`）・「自分の値」を相手の版に対して送り直すときの直し（`rebase`）・複製での写し方（`duplicate`）を書く。詳細フォーム（ページと一覧の引き出し）は、その値を未保存の警告・保存前の検証・409 のダイアログ・複製に加える。相手がそのキーだけを変えた 409 でもダイアログが出る（自動では送り直さない）。読んだレコードにキーが無いときは、空として扱わず、描かず、送らない。作例の画面はまだ無い（後の PR）。使い方は [add-resource レシピ](docs/recipes/add-resource.md) と [`@banto/forms` の README](packages/forms/README.md)。
  - **消費側への注意**: 追加のみ。`beforeFooter` を渡さない `BantoForm` と、`extraKeys` を書かないリソース（`items`・生成器で足したもの）は、動きも DOM も変わらない。
  - **A（`@banto/forms`）**: `@banto/forms` の `BantoForm` に props `beforeFooter` が増えた（任意）。
  - **B（コピーしたテンプレート）**: 使うなら `lib/resource/extraKeys.ts`（新規）・`types.ts`・`conflict.ts`・`duplicate.ts`・`ResourceDetail.svelte`・`ConflictDialog.svelte` と、`messages/ja.json`・`en.json` の `resource.conflictCompare`・`resource.conflictUnreadable` を取り込む（テストも持っていれば `lib/resource/extraKeys.test.ts`）。`ResourceDetail.svelte` と `ConflictDialog.svelte` は一緒に取り込むこと（片方だけだと型が合わない）。使わないなら取り込まなくてよい。
- docs: 親と明細を 1 回で保存するリソースを作る手順（`docs/recipes/line-items.md`）を足した（#1360）。見積の作例（`full` に残る）を写して、自分の「受注と受注明細」を作る手順と、守る決まり（1 トランザクション・親だけの版・行の `id` の検査・サーバーが計算する合計）をまとめた。README・add-resource などから辿れる。設計メモに実装後の結果を書き戻した。
  - **消費側への注意**: 直す所は無い（文書のみ）。
  - **A（クレート・パッケージ）**: 変更なし。
  - **B（コピーしたテンプレート）**: 取り込むものは無い。レシピが要るなら `docs/recipes/line-items.md` と、そこへ張る `README.md`・`README.en.md`・`AGENTS.md`・`docs/recipes/add-resource.md`（`.en.md`）・`docs/template-scope.md`・`docs/recipes/remove-optional-assets.md` の行。
- feat(template): 明細行の作例（見積）の画面を足した（#1360）。ナビの「見積」から一覧・新規・詳細（一覧の引き出しも）を開ける。詳細フォームの欄と保存ボタンの間に明細の表があり、行の追加・「上へ」「下へ」・削除（200 行まで）と、入力のたびに計算する合計を持つ。行の誤りは欄のすぐ下に出し（サーバーの `lines.1.quantity` も同じ場所）、行を動かすと誤りも一緒に動く。409 は明細をまとめて選び、中身を見比べられる。「自分の値」を送り直すときは、相手の版にもう無い行を新しい行として送る。複製は明細も写す。監査ログでは、明細の path（`/lines/<行の id>/quantity`）を「明細 #<id> の数量」と出す。ブラウザー単体のデモにも見積の見本がある。閲覧公開・CSV の取り込み・一括削除は付けていない。あわせて、保存の応答に無い `extraKeys` を読み直している間は「保存中」として扱い、引き出しを閉じるときに破棄を尋ねないようにした。
  - **消費側への注意**: 直す所は無い（追加のみ。`full` 以外の `pnpm scaffold` はこの画面も外す）。リソース定義に任意の `auditFieldLabel` が増えた（書かないリソースは今までと同じ表示）。
  - **A（クレート・パッケージ）**: 変更なし。
  - **B（コピーしたテンプレート）**: `lib/resource/types.ts`・`auditChanges.ts` の `auditFieldLabel` は、監査ログの欄の名前を定義の側で足したいときに取り込む。見積の作例を使うなら、`lib/banto/resources/quotes.ts`（と `quotes.test.ts`）・`lib/banto/quotes/`・`routes/(app)/quotes/`（どれも新規。上の `auditFieldLabel` も要る）、`resources/index.ts` と `lib/banto/setup.ts` の `[scaffold:line-items]` の区画、`messages/{ja,en}.json` の `quotes.*`・`nav.quotes` を取り込む。`setup.ts` はデモの data provider を一度変数に置く形に変わった。`lib/resource/ResourceDetail.svelte` の `rereading` は、`extraKeys` を取り込むなら一緒に取り込む。`scripts/scaffold.mjs`・`scripts/scaffold.test.mjs`、`docs/template-scope.md`・`docs/recipes/remove-optional-assets.md` も変わった。使わないなら何も取り込まなくてよい。
- feat(template): 明細行（ヘッダー + 明細の親子入力）の作例の、サーバーとデスクトップの保存の口を足した（#1360）。見積（`quotes`）と見積明細（`quote_lines`）を 1 回の保存でまとめて書く見本で、画面はまだ無い（後の PR）。作成・更新に `lines`（配列）を載せると、明細がその配列に差し替わる（`id` のある行は更新、無い行は追加、配列に無い行は削除。配列の順が並び順）。更新で `lines` を送らなければ明細と合計に触らず、`[]` は全部消し、`null` は断る。別の見積の行・存在しない行・同じ `id` の重複は、1 つの同じ文言の検証の誤りで断る。合計（`total`）はサーバーが明細から計算し、送られた値は無視する。版（`version`）は親だけが持ち、明細だけの変更でも進む。**更新と削除は版が必須**で（無ければ検証の誤り。`items` の「版なしは後勝ち」は無い）、版が違えば 409 で、`current` は明細つきの見積。親のロック・版の検査・親と明細の書き込みは 1 つのトランザクションで、応答と 409 の `current` はその中で読んだもの。1 件の読み取りは親と明細を 1 つの SQL 文で読む。行の誤りの名前は `lines.<送った配列の番号>.<欄>`。監査は 1 回の保存で 1 件で、`changes` にヘッダーの差分と、明細の差分（`/lines/<行の id>/quantity` の形）が並ぶ（全体で 100 件・32 KiB まで。あふれたら `changesTruncated`）。口は `quotes_list`・`quotes_get`・`quotes_create`・`quotes_update`・`quotes_delete` と `POST /api/quotes/list`・`GET|PUT|DELETE /api/quotes/{id}`・`POST /api/quotes` で、読み取りは閲覧者以上、書き込みは編集者以上。機械トークンは受けない。
  - **消費側への注意**: 直す所は無い（オプションの作例の追加だけ）。標準の組の migration `0025_quotes.sql`（SQLite・PostgreSQL）は作例の表なので、**取り込まなくてよい**。自分の migration が既に `0025` を使っているときは、そのままでよい（作例を取り込むなら、取り込む側の番号を自分の最大の次に変える）。`pnpm scaffold` は `full` 以外のプリセット（`minimal`・`standard`・`display`）でこの作例を外す。外せるのは DB を作る前だけで、`0025` を当てた DB で migration のファイルを消すと、sqlx が起動を止める。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: 使うなら `core/migrations-sqlite/0025_quotes.sql`・`core/migrations-postgres/0025_quotes.sql`、`core/src/quotes.rs`・`core/src/quotes/tests.rs`、`core/src/rest/quotes.rs`・`core/src/rest/quotes/tests.rs`（どれも新規）と、`[scaffold:line-items]` の印で囲んだ区画（`core/src/lib.rs`・`core/src/resources.rs`・`core/src/rest/mod.rs`・`core/tests/pg_smoke.rs`・`src-tauri/src/lib.rs`・`src-tauri/src/tests.rs`・`scripts/verify-architecture.mjs`）を取り込む。`scripts/scaffold.mjs`・`scripts/scaffold.test.mjs`（`lineItems` の工程）、`docs/template-scope.md`・`docs/recipes/remove-optional-assets.md` も変わった。使わないなら何も取り込まなくてよい。
- feat(attachments): 1 レコード分の添付を、ファイルを先に消してから行を消す口 `AttachmentsService::purge_for_record(resource, resource_id, now)` を足した（#1361）。ごみ箱から完全に消すときの後始末に使う（呼ぶ所は後の PR）。ファイルを消せなかった添付と、作られてから `PURGE_RECENT_HOURS`（24 時間）たっていない添付は行を残し（後者はファイルだけ消す。書きかけのアップロードが、行を失ったファイルを残さないため）、消した件数と残した件数を `RecordPurge` で返す。既に無いファイルは消せたものとして扱うので、何度呼んでもよい。
  - **消費側への注意**: 直す所は無い。`delete`・`delete_for_record` の動きは変わらない（行を先に消し、ファイルを消せなくても成功にする）。
  - **A（クレート）**: `banto-attachments` に `purge_for_record`・`RecordPurge`・`PURGE_RECENT_HOURS` が増えた。
  - **B（コピーしたテンプレート）**: 変更なし。
- test(generator): 生成したリソースのごみ箱（消す・戻す）を、受け入れの CI で PostgreSQL でも動かすようにした（#1361）。製品のコードは変わらない。
  - **消費側への注意**: なし。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `scripts/fixtures/add-resource/generated_pg.rs`（新規）。
- feat(admin-template): 見本の `items` の削除が、行をごみ箱（表 `trash`）へ写してから消すようになり、戻す口 `POST /api/items/restore`（`{ trashIds }` → `{ restored }`）と Tauri の `items_restore` を足した（#1361）。1 件の削除（`DELETE /api/items/{id}`）は `204`（中身なし）のままで、ヘッダー `X-Banto-Trash-Id` にごみ箱の `id` が付く。Tauri の `items_delete` は `{ trashId }` を返す。一括削除は `{ deleted }` に `trashIds`（頼んだ順）が付く。戻すのは editor 以上（機械トークンは不可）で、1〜1,000 件を全部か無しかで、同じ `id`・版・`updated_at`・値で入れ直す。ごみ箱に無い番号は 404、`id` や一意の値が使われていれば 409（文は「同じ値の行があるので戻せません」）、写しが今の形に合わなければ 422（ごみ箱に残る）。監査は種類 `restore` を 1 回の要求で 1 行（`detail` は件数と行の `id` 100 個まで。1 行だけ戻したときは `entity_id` にその `id`）。ごみ箱へ入った行の添付は、削除のときに消さない（完全に消すときに消す）。見本データは、ごみ箱に `items` の行があれば入れ直さない。入れ直すときの `id` は、使った番号の続きから振る（今までは 1 から）。**画面はまだ無い**（「元に戻す」とごみ箱の画面は後の PR。一覧・完全に消す・期限切れの掃除の口は、同じ版の別の項で入る）。
  - **消費側への注意**: テンプレートをそのまま使っているアプリは、`items` を消すと行がごみ箱に残る。完全に消す口と自動の掃除は、同じ版の別の項（ごみ箱の口と掃除）で入る。古いクライアントは足された番号を読み飛ばすので、削除の応答を読むコードは直さなくてよい。別オリジンからの読み取りを許す設定（CORS）はテンプレートに無いので、ヘッダーを見せる設定は足していない。自前で CORS を足しているアプリは、`X-Banto-Trash-Id` を `Access-Control-Expose-Headers` に入れないと、ブラウザーのコードから番号を読めない（削除は成功する）。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `core/src/items.rs`（`with_trash`・`uses_trash`・`delete_as`・`bulk_delete_as`・`restore`、`DeletedItem`・`BulkDeleted`・`DeleteResult`・`RestoreRequest`・`RestoreResult`・`item_restore_detail`・`item_restore_entity_id`・`TRASH_ID_HEADER`・`MAX_RESTORE_ROWS`、`BulkDeleteResult` に `trash_ids`）、`core/src/rest/items.rs`・`core/src/rest/mod.rs`（表のコメント）、`core/src/db.rs`（見本データの判定と採番）、`core/src/bin/banto-serve.rs` と `src-tauri/src/lib.rs`（`ItemsService` に `.with_trash()`、`items_delete`・`items_bulk_delete` の答え、`items_restore`）、`scripts/verify-architecture.mjs`（対応表に `items_restore`）、`scripts/scaffold.mjs`。試験は `core/src/rest/tests.rs`・`core/tests/pg_smoke.rs`・`src-tauri/src/tests.rs`。`delete_returning_previous`・`bulk_delete` の形は変わらない（ごみ箱を使う組み立てでは写しも入るが、消した人の名前とごみ箱の `id` は扱わない）。`.with_trash()` を付けなければ、削除の動きと答えは今までどおり。自分のリソースに入れるときは、`items.rs` の削除と `restore` を写し、配線で消した人の名前（`AuditActor::username`）を渡す。
- fix(admin-template): ごみ箱の「完全に消す」の確認を開いている間に、一覧が読み込み中・失効・読み込み失敗になったか、選んだ行が一覧から消えたら、確認を押しても送らず、「一覧が変わったので、何も消していません」と伝えるようにした（#1361）。選んだ行が全部残っていれば、そのまま消す。
  - **消費側への注意**: なし（文言 `trash.purgeListChanged` が増える）。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `src/routes/(app)/trash/+page.svelte`、`messages/ja.json`・`en.json`（`trash.purgeListChanged`）、e2e の `e2e/visual/trash-screen.spec.ts`。
- feat(admin-template): ごみ箱にある親の添付を、読めない・消せないようにした（#1361）。親（見本では `items`）がごみ箱にある間（完全に消している途中も）、添付の一覧は空、本体・サムネイル・削除は 404 で、添付が無いときと同じ答えになる。添付の行とファイルは残り、親を戻せばまた読める。親がごみ箱にも業務の表にも無い古い添付は、今までどおり読めて消せる。アップロードは、添付を保存したあとで親をもう一度見て、親が消されていれば今足した添付（ファイルと行）を取り消し、親が無いときと同じ 404 を返す。`banto-serve check-attachments` は、ごみ箱にある親を「親の記録が無い」に数えない。REST と Tauri で同じ。
  - **消費側への注意**: 添付の口を自分で書いている・書き換えたアプリは、upload を `attachment_wiring::upload_attachment` に差し替える（`AttachmentsService::upload` を直接呼ぶと `verify:architecture` の `attachment-guard` が落ちる）。`validate_attachment_parent` はアップロードのあとにもう一度呼ばれるので、読むだけの、呼ぶ人によらない判定にしておく。ごみ箱を使わないアプリでも、保存の間に親が消されたアップロードは 404 になり、添付は残らない（今までは親なしの添付を残して成功していた）。ごみ箱にある親の添付の削除は 404 で、監査には何も残らない（存在しない添付の削除と同じ。`denied` は書かない）。取り消しでファイルを消せなかったときは、添付の行を残す（完全に消すときの掃除か `check-attachments` が見つける）。再検査が DB の失敗で行えなかったときは、添付を残して成功を返す。
  - **A（クレート）**: `banto-admin-services` に `TrashService::holds(resource, resource_id)`（ごみ箱に行があるか。完全に消している途中も `true`）。`banto-attachments` に `AttachmentsService::discard(id)`（ファイルを先に消し、消せなければ行を残して `false`）。どちらも足しただけで、今ある関数の形と動きは変わらない。
  - **B（コピーしたテンプレート）**: `core/src/attachment_wiring.rs`（`attachment_parent_in_trash`・`upload_attachment`・`with_before_upload_recheck_for_tests`・`BeforeUploadRecheck`、`list_attachments`・`read_attachment_body`・`read_attachment_thumbnail`・`deletable_attachment` にごみ箱の判定、`AttachmentParents` が `TrashService` を持つ。`AttachmentParents::new` の引数は変わらない）、`core/src/rest/attachments.rs` と `src-tauri/src/lib.rs`（upload が `upload_attachment` を呼ぶ）、`core/src/attachment_check.rs`（ごみ箱にある親を数えない）、`scripts/verify-architecture.mjs`・`scripts/lib/attachment-caller.mjs`（`attachment-guard` が upload の直接呼びを落とす）。試験は `core/src/attachment_wiring.rs`・`core/src/rest/tests.rs`・`core/tests/banto_serve_check_attachments.rs`・`core/tests/pg_attachments.rs`・`src-tauri/src/tests.rs`・`scripts/attachment-caller.test.mjs`。フック（`authorize_attachment_*`・`validate_attachment_parent`・`after_attachment_delete`）の形は変わらない。
- feat(admin-services, storage): ごみ箱の土台を足した（#1361）。表 `trash`（標準の組 `0026_trash.sql`、参加の組 `0011_trash.sql`。SQLite・PostgreSQL）と、共通の部品 `banto_admin_services::trash`。入れる（`put_on_sqlite`・`put_on_postgres`。削除 1 回につき 1 つの、ごみ箱の `id` を返す）と取り出す（`take_on_sqlite`・`take_on_postgres`。ごみ箱の `id` とリソースで指す）は、呼び出し側のトランザクションの接続で動く。まだごみ箱にある（完全に消している途中も含む）行と同じ `resource`・`resource_id` は入れられない（ごみ箱を使うリソースは `id` を使い回さない前提）。`TrashService` は、一覧（写しは返さない）と、完全に消す手順（`begin_purge`・`begin_purge_expired` で印 `purging_at` を付け、写し・名前・消した人を空にする。`begin_purge_expired` は 1 回に 500 件（`PURGE_BATCH`）まで印を付けて返すので、空になるまで呼ぶ。添付を片付けたあと、印から `PURGE_GRACE_HOURS`（24 時間）たった行だけを `finish_purge` が消す。それまでの行は `pending_purges` が返す）を持つ。保持期間は定数 `RETENTION_DAYS`（30 日）。`banto_storage::is_unique_violation` は、一意制約と主キーの違反を両方言で見分ける。**まだどこからも呼んでいない**（`items` の削除・画面・REST と Tauri の口は後の PR）。
  - **消費側への注意**: 動きは変わらない。migration を写す（下の B）。`pnpm add-resource` は、リソース名 `trash` を断るようになった。
  - **A（クレート）**: `banto-admin-services` に `trash`、`banto-storage` に `is_unique_violation` が増えた。既にある関数の動きは変わらない（`storage_error` も同じ）。
  - **B（コピーしたテンプレート）**: `core/migrations-sqlite/0026_trash.sql`・`core/migrations-postgres/0026_trash.sql`（参加の組を使うアプリは `core/migrations-joiner-sqlite/0011_trash.sql`・`core/migrations-joiner-postgres/0011_trash.sql`）を取り込む。自分の migration が同じ番号を使っているときは、取り込む側の番号を自分の最大の次に変える。`scripts/lib/migration-sets.mjs`（土台の表の一覧に `trash`）・`scripts/migration-sets.test.mjs`・`scripts/lib/add-resource-names.mjs`・`scripts/verify-architecture.mjs`（コメントだけ）、`core/src/trash_tests.rs`（新規）と `core/src/lib.rs`・`core/src/joiner_set_tests.rs`・`core/tests/pg_smoke.rs` の試験も変わった。
- feat(generator): `banto add resource` の定義に `"trash": true` を書けるようにした（#1361）。生成したリソースの削除がごみ箱へ入り、戻す口（REST とデスクトップ）・監査・画面の「元に戻す」が付く。既定は無効で、無効のときの生成物は今までと同じ。`machineTokens` と一緒に使える。手で書いたリソースをごみ箱に対応させる手順をレシピに足した。今の行に無い欄のある写し（欄の名前を変えた・無くしたあと）は、値を落として戻さず 422 で断る。見本の `items` も同じにした。
  - **消費側への注意**: 何もしなくてよい。既にあるテンプレートのコピーで使うには、`core/src/resources.rs` の `trash_users()` に目印 `// [banto:add-resource:trash-users]` を置く。子の表がある親と、添付を付けるリソースは、生成したままでは足りない（レシピの「ごみ箱を使う」）。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `scripts/lib/add-resource.mjs`・`add-resource-names.mjs`・`add-resource-rust.mjs`・`add-resource-frontend.mjs`、`core/src/resources.rs`（目印）、`core/src/items.rs`（`Item` の `deny_unknown_fields`）、試験の `core/src/rest/tests/trash.rs`・`core/src/trash_wiring_tests.rs`・`src-tauri/src/tests.rs`・`src-tauri/src/tests/trash.rs`、受け入れの `scripts/fixtures/add-resource/memos.json`・`gauges.json`・`e2e/tests-add-resource/memos.spec.ts`。
- feat(admin-template): ごみ箱の画面 `/trash` を足した（#1361）。管理者のナビの「ごみ箱」で、削除したレコードを 1 つの一覧で見る（リソース・名前・消した日時・消した人・自動で消える日。消した日時の新しい順、名前の検索、リソースの絞り込み）。行を選んで「元に戻す」（リソースごとに 1 回の要求。一部のリソースだけ失敗したら、戻せた件数と失敗したリソース・理由を分けて出す）と「完全に消す」（件数と、元に戻せないことを出す確認つき。添付が後の掃除に残っても失敗にしない）。一度に 1,000 件まで。デモではナビに出さず、URL を開くと使えない旨だけを出す。監査の画面とレコードの履歴が、`purge`・`restore`（監査の画面は `bulk_delete`・`import`・`password_change`・バックアップと復元・設定の公開の種類も）を言葉で出す。`purge` の行には「対象を開く」を出さない。削除のトーストの「元に戻す」は、504 のようなエラーの本体が無い応答や、読み切れなかった成功の応答を「戻せませんでした」と言い切らず、「確かめられませんでした」と受け取った文を出す。
  - **消費側への注意**: テンプレートをそのまま使うアプリは、管理者のナビに「ごみ箱」が増える。自作の `DataProvider` を使うアプリは、`GET /api/trash/resources` に答えるサーバーと DELETE を送るサーバーが同じで、`restoreMany` が同じごみ箱へ戻し、`deleteOne` の `onTrashed` まで実装しているかを確かめる（画面の「元に戻す」は `restoreMany` を呼ぶ）。`httpRequest`（`adminTransport.ts`）は、サーバーに届かなかった失敗に `networkFailure: 'network'` を付けるようになった（`isNetworkError` が `true` になる。文は同じ）。display プリセットは画面・ナビ・文言を外す（サーバー側は残る）。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: 新規は `src/routes/(app)/trash/`（`+page.ts`・`+page.svelte`・`trashActions.ts` と試験）。書き換えは `src/lib/banto/trashAdmin.ts`（`listTrash`・`purgeTrash`・`parseTrashList`・`parsePurgeAnswer`・`isTrashScreenAvailable`・`TrashRow`・`PurgeAnswer`）・`adminTransport.ts`、`src/lib/navigation.ts`（目印 `trash-screen`）と `navigation.test.ts`、`src/routes/(app)/audit-log/+page.svelte`、`src/lib/resource/ResourceHistory.svelte`・`auditTarget.ts`・`undoDelete.ts`、`src/lib/banto/trashUndo.ts`、`messages/ja.json`・`en.json`（`trash.*`・`audit.action*`・`audit.resourceTrash`・`resource.historyActionRestore`・`resource.historyActionPurge`）、`scripts/scaffold.mjs`、e2e（`e2e/tests/smoke.spec.ts` の場面 3j、`e2e/demo/admin-readonly.spec.ts`、`e2e/visual/a11y.spec.ts`・`a11y-fixtures.ts`・`page-titles.spec.ts`・`trash-screen.spec.ts`）。
- feat(admin-template): ごみ箱の口と掃除を足した（#1361）。`GET /api/trash/resources`（`{ resources }`。ごみ箱を使うリソースの名前、viewer 以上）、`POST /api/trash/list`（`ListParams` → `{ rows, totalCount }`。admin だけ。行は `id`・`resource`・`resourceId`・`title`・`deletedAt`・`deletedBy`・`purgeAfter` で、写しは出さない）、`POST /api/trash/purge`（`{ trashIds }` → `{ purged, attachmentsPending }`。admin だけ）と、Tauri の `trash_resources`・`trash_list`・`trash_purge`。完全に消すのは 1〜1,000 件を全部か無しかで、空・件数超え・同じ番号の重複は 400、ごみ箱に無い番号は 404。消した行は戻せず一覧にも出ず、添付（ファイルと行）も消す。ファイルを消せなかった添付と、作られて 24 時間たっていない添付は、行を残して `attachmentsPending` に数え、後の掃除が消す。ごみ箱に入って 30 日を過ぎた行は、掃除が同じ手順で完全に消す。掃除は、起動時に 1 回、ごみ箱の一覧を読む前、ごみ箱へ行が入ったあと（前の掃除から 1 時間たっていれば）に動く。時計で回す仕組みは無い。監査は種類 `purge`（管理者の操作は 1 回の要求で 1 行、掃除は主体なしで、何かを消した回だけ 1 行。`detail` は件数・行の `id` 100 個まで・`attachmentsRemoved`）。機械トークンは 3 つの口を呼べない。REST と Tauri で同じ。**画面はまだ無い**（後の PR）。
  - **消費側への注意**: この版から、ごみ箱に入って 30 日を過ぎた行は自動で完全に消え、戻せなくなる（添付も消える）。「30 日で必ず消える」わけではなく、次の掃除までは残り、それまでは戻せる。`purgeAfter` は「この日時より後の掃除で消える」という目安。`banto-serve.rs`・`src-tauri/src/lib.rs` を書き換えているアプリは、`TrashWiring` を作って `trash_api_router` を足し、`TrashWiring::run` を 1 回動かす（動かさないと、起動時と削除のあとの掃除が走らない）。削除の応答は掃除を待たない。掃除の失敗は標準エラーに出るだけで、起動・一覧・削除は失敗しない。完全に消すが成功を返したあとは、添付の片付けに失敗しても誤りにならず、`attachmentsPending` に出る（利用者がすることは無い）。「完全に消した」はその時点で見えている添付を消したという意味で、消去の証明ではない。確かめる必要があるときは `banto-serve check-attachments` を使う。監査に主体の無い `purge` の行が増える（監査の画面の言葉は画面の PR で足す）。添付を外したアプリでは、完全に消すはごみ箱の行だけを消す。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: `core/src/trash_wiring.rs`（新規。`TrashWiring`・`TrashParts`・`TrashResources`・`TrashListRow`・`TrashPage`・`PurgeRequest`・`PurgeResult`・`Purged`・`CleanupReport`・`Leftovers`・`MAX_PURGE_ROWS`・`PURGE_AUDIT_IDS`・`CLEANUP_INTERVAL`）、`core/src/rest/trash.rs`（新規）、`core/src/rest/mod.rs`（`trash_api_router`、表のコメント）、`core/src/resources.rs`（`AppResources::trash_users`）、`core/src/items.rs`（`RESOURCE` を `pub` に）、`core/src/lib.rs`、`core/src/bin/banto-serve.rs` と `src-tauri/src/lib.rs`（`TrashWiring` の組み立て、`run` の起動、口とコマンド、`AppState` に `trash`、`start_embedded_server` の引数）、`scripts/verify-architecture.mjs`（対応表に `trash_purge`・`trash_resources`・`trash_list`）、`scripts/scaffold.mjs`。試験は `core/src/trash_wiring_tests.rs`・`core/src/rest/tests/trash.rs`・`core/tests/pg_attachments.rs`・`src-tauri/src/tests/trash.rs`・`src-tauri/src/tests.rs`。今ある口・コマンド・関数の形は変わらない。自分のリソースを `GET /api/trash/resources` に出すには、`TrashWiring::new` の一覧か `AppResources::trash_users()` に 1 行足す。
- feat(admin-template): 削除のトーストに「元に戻す」を足した（#1361）。ごみ箱を使うリソース（見本の `items`）の詳細フォームの「削除」は、保存していない入力が無く、マウスやタッチで押したなら確認を出さずに消し、「削除しました」のトーストに「元に戻す」のボタンを 10 秒出す（ポインターかフォーカスが上にある間は消えない。最長 30 秒）。押すと同じ `id`・値・版で戻り、一覧を読み直す。一括削除は確認を残し、「N件を削除しました」のトーストの「元に戻す」が全部を 1 回の要求で戻す。確認を省くのは、押した時点で 5 つがそろったときだけ: サーバーの答え（`GET /api/trash/resources`・`trash_resources`。ログインごとに 1 回読む）にそのリソースがある・リソースの定義が `trash: true`・`DataProvider` に `restoreMany` がある・フォームに保存していない入力が無い・ポインターで押した（キーボードや支援技術で押したときは、トーストに届く前に消え得るので確認を出す）。サーバーは `GET /api/trash/resources` の応答に `X-Banto-Trash-Id: 0` を付け、画面はこれを読めなければ「使えない」とみなす。答えが無い（古いサーバー）・誤り・未着なら、今までどおり確認が出る。ログアウトや別の人のログインでトーストは消え、古いボタンは何も送らない。戻せなかったときは理由を出す（すでに戻されたか完全に消された・同じ値の行がある・権限が無い・通信できず結果が分からない）。デモでも `items` の「元に戻す」が動く。ごみ箱の画面（`/trash`）と監査の画面の言葉は後の PR。
  - **消費側への注意**: 見本の `items` の詳細フォームは、削除の前に確認のダイアログを出さなくなった（保存していない入力があるとき・キーボードで押したとき・一括削除・ごみ箱を使わないリソースは今までどおり）。items の削除で確認を待つ e2e は直す。取り込まなければ今のまま動き、サーバーと画面の新旧のどの組でも削除は成功する。CORS を自前で足して別オリジンから呼ぶアプリは、`X-Banto-Trash-Id` を `Access-Control-Expose-Headers` に入れる（入れないと、1 件の削除は今までどおり確認が出て「元に戻す」が出ない）。`ToastHost` を自作に差し替えているアプリは、各トーストに `data-toast-id` を付ける（付けなければ、上にポインターがあっても 10 秒で消える）。
  - **A（`@banto/admin-core`）**: 足しただけで、今ある口の意味は変わらない。`DeleteOneOptions.onTrashed?(trashId)`（ごみ箱の番号が届いたときだけ 1 回呼ぶ。中の例外は握りつぶす）、`DeleteManyResult.trashIds?`、`DataProvider.restoreMany?(resource, trashIds)` と `RestoreManyResult`（`{ restored }`）、`FormResource.remove` の `silentSuccess?`（成功のトーストを出さない。型 `FormRemoveOptions`）。`deleteOne` は `Promise<void>` のまま。HTTP の provider は `204` のヘッダー `X-Banto-Trash-Id`（数字だけの正の整数）を読み、`restoreMany` は `POST /api/{resource}/restore`。Tauri の provider は `{ trashId }` を読み（`onTrashed` は `invoke` へ渡さない）、`restoreMany` は `${resource}_restore`（引数 `trashIds`）。`createInMemoryDataProvider` は `InMemorySeed.trash: true` のリソースだけがごみ箱を持つ（戻すと同じ行が戻り、ごみ箱にある `id` を `create` が使い回さない。無い番号は 404、空・重複・1,000 件超は 400）。付けなければ今までと同じ。`DataProvider` を自作しているアプリは何もしなくてよい。
  - **B（コピーしたテンプレート）**: 新規は `src/lib/resource/trashAvailability.ts`・`undoDelete.ts`、`src/lib/banto/trashAdmin.ts`・`trashUndo.ts`・`providers/demoTrash.ts`（と試験）。書き換えは `src/lib/resource/ResourceDetail.svelte`・`ResourceListPage.svelte`・`bulkDelete.ts`・`types.ts`（`trash?: boolean`）、`src/lib/banto/resources/items.ts`（`trash: true`）、`src/lib/banto/setup.ts`、`messages/ja.json`・`en.json`（`resource.deleteConfirmUnsaved`・`resource.undoDelete`・`resource.restored`・`resource.bulkRestored`・`resource.restore*`）、`scripts/scaffold.mjs`（display プリセットの `setup.ts` の書き換え）、e2e（`e2e/tests/smoke.spec.ts` の場面 3i と削除の helper、`e2e/demo/items-undo-delete.spec.ts`・`items-bulk-delete.spec.ts`、`e2e/visual/a11y.spec.ts`）。サーバーは `core/src/rest/trash.rs`（応答のヘッダー）と、定数 `TRASH_ID_HEADER` の移動（`items.rs` → `trash_wiring.rs`）。`src/lib/banto/adminTransport.ts` に `onResponse?`。自分のリソースで使うには、サーバー側でごみ箱に入れて `GET /api/trash/resources` に出し、定義に `trash: true` を足す。
- feat(auth): ログイン中のセッションの一覧と、強制ログアウトの口を足した（#1363）。REST と Tauri だけで、**画面はまだ無い**（次の変更で足す）。管理者だけが使える。一覧は `GET /api/sessions`・Tauri の `sessions_list`（応答は `{ sessions, publicViewers }`。行は `id`・`username`・`accountId`・`displayName`・`role`・`kind`・`startedAt`・`lastActiveAt`・`remembered`・`ip`・`current`）で、答えたサーバーのプロセスが持つセッションだけを出す。期限切れと、次の要求で切れるもの（アカウントの世代が合わないもの）は出さず、一覧を読んでも載っているセッションの無操作の期限は延びない。トークンとその一部は出さない（`id` は発行ごとの別の乱数）。`ip` はログインしたときの接続元で、メモリにだけ持ち、監査にも DB にも残さない（リバースプロキシ越しではプロキシのアドレスになる。`X-Forwarded-For` は読まない）。公開の閲覧（`publicViewer`）は件数だけを出す。デスクトップの窓は一覧に入らない。1 件を切るのは `DELETE /api/sessions/{id}`・`sessions_revoke`（もう無ければ 404。今の自分のセッションと、資格情報なしのセッションは断る）。利用者の分を全部切るのは `POST /api/users/{id}/end-sessions`・`users_end_sessions` で、`auth_epoch` だけを進めるので、ほかのサーバーとデスクトップの窓のセッションも次の要求で切れる（パスワード・ロール・行の `version` は変わらない。締め出しではなく、本人はまたログインできる。締め出すのは無効化）。自分に対して行うと、操作した今のセッションだけが残る（その間に自分のアカウントがほかから変えられていたら、今のセッションも切れる。デスクトップの窓で途中にログインし直していたら、後のセッションも残らない。デスクトップのパスワードの変更も同じ条件にした）。監査の action は `revoke`（resource `sessions`、detail は利用者名・種類・始まった時刻）と `end_sessions`（resource `users`）。
  - **消費側への注意**: DB の変更は無い。`users_router` を載せているアプリは、タグを上げると `POST /api/users/{id}/end-sessions` が増える。一覧と 1 件の口は新しい `banto_server::routes::sessions_router(audit, auth)` を自分のルーターに merge したアプリにだけ付く（テンプレートの `api_router` は載せている）。Tauri のコマンドはアプリのコードなので、要る下流は写す。自前の経路で `AuthState::issue_account_token`・`issue_token` を呼んでセッションを作っている所は、一覧の `ip` が `null` になる。共通認証の参加のアプリは `sessions_router` を載せられる（そのアプリに入っているセッションの一覧と 1 件の失効）。利用者の分を全部切る口は発行元にだけある。機械トークンと自動ログインは切れない。
  - **A（クレート）**: `banto-server` に `AuthState::list_sessions`・`revoke_session`、`SessionList`・`SessionEntry`・`RevokedSession`、`REVOKE_CURRENT_SESSION_MESSAGE`・`REVOKE_GRANT_SESSION_MESSAGE`、`routes::sessions_router`・`session_revoke_audit`・`SESSIONS_RESOURCE`、`routes::end_user_sessions`・`EndUserSessions`、`users_router` の `POST /api/users/{id}/end-sessions`。`banto-admin-services` に `UsersService::end_sessions`・`user_end_sessions_detail`。
  - **B（コピーしたテンプレート）**: `core/src/rest/mod.rs`（`api_router` に `sessions_router` を merge、Route table の 3 行）、`src-tauri/src/lib.rs`（`sessions_list`・`sessions_revoke`・`users_end_sessions` とその `_body`、`users_end_sessions_as`、`EndSessionsResult`、`rebind_own_session`、`Caller` の `session_seq`、`session_allowing_password_change` の 3 つ目の値、`change_own_password` の付け替え、`generate_handler!`）、`src-tauri/src/tests.rs`（変更待ちで断られるコマンドの一覧に 3 つ）、`scripts/verify-architecture.mjs`（対の表に 3 つ）。
- feat(auth): ログイン中のセッションの一覧と強制ログアウトの画面を足した（#1363）。設定 > セキュリティのカード（利用者・種類・接続元・開始・最後の操作、行ごとの「ログアウトさせる」、「全端末をログアウト」、「更新」。自動の更新はしない）と、ユーザー管理の編集パネルの「すべての端末からログアウトさせる」。どちらも確認を出す。監査ログに操作「強制ログアウト」と対象「セッション」の言葉が付く。設定 > セキュリティは、LAN のブラウザーで入った管理者にも出るようになった（認証モードの設定はこれまでどおりデスクトップ版だけ）。
  - **消費側への注意**: DB の変更は無い。`@banto/admin-core` に `TauriAuthProvider`（`createTauriAuthProvider` の戻り型。`runSessionCommand` を足した）がある。`AuthProvider` を自分で包んでいるデスクトップのアプリは、この口も通す。
  - **A（クレート・パッケージ）**: `@banto/admin-core` の `TauriAuthProvider`・`runSessionCommand`。クレートの変更は無い。
  - **B（コピーしたテンプレート）**: `lib/banto/sessionsAdmin.ts`・`sessionsCard.svelte.ts`・`sessionKind.ts`、`lib/resource/auditChanges.ts`、`routes/(app)/settings/`（`SessionsCard.svelte`・`securityCards.ts`・`+layout.ts`・`security/`）、`routes/(app)/users/+page.svelte`、`routes/(app)/audit-log/+page.svelte`、`messages/ja.json`・`en.json`。
- feat(generator): `pnpm banto add resource` で足すリソースでも機械トークンを使えるようにする（#1364）。定義の
  一番上に `"machineTokens": true` を書くと、生成する REST の 5 つの口が受ける。`banto-server` に共通部品
  `require_auth_or_machine`・`MachineAccess`（`routes::machine_tokens`）を公開し、items もこれを使う。
  [手順](docs/recipes/add-resource.md)。
  - **消費側への注意**: 追加のみで、既定は無効。指定の無い定義の生成物は変わらない。トークンはリソースごとに
    限定できないので、有効にすると発行済みのトークンがそのロールのまま新しいリソースにも使える。
  - **B（コピーしたテンプレート）**: 生成器で使うなら `scripts/lib/add-resource.mjs`・`add-resource-names.mjs`・
    `add-resource-rust.mjs` を取り込み、依存の `banto-server` も上げる。`core/src/rest/items.rs` の置き換えは
    任意で、今のままでも動く。
- chore(docs): PR ごとの変更の記録を `CHANGELOG.md` への追記から `changelog.d/<番号>.md` の断片に変えた（#1378）。`[Unreleased]` の衝突と、解消の push による CI のやり直しが無くなる。リリースの準備 PR で `pnpm changelog:collect` がまとめる（[publishing.md](docs/publishing.md)）。`CHANGELOG.md` の形は変わらない。scaffold は派生先からこの仕組みを外す。
- fix(scaffold): preset（minimal・standard・display）で作った派生先に、消した画面や資産を前提にする e2e が残って失敗していた（#1379）。外す資産の spec・区画を scaffold が一緒に外し、dock の試験 3 本はツリーの見本の画面ではなくダッシュボードの上で流すようにした。ルートの無い path を開く spec が残っていないことは `scripts/e2e-routes.test.mjs` で確かめる。
  - **消費側への注意**: glass を外したコピーでは、visual 系の組の dark 側が `dark-glass` ではなく `dark-standard` になります。scaffold で作った後に e2e:visual の基準画像を作っている場合は、作り直してください。
  - **B（コピーしたテンプレート）**: `e2e/`（`visual/theme-css.ts` の追加を含む）と `scripts/scaffold.mjs`・`scripts/e2e-routes.test.mjs`。
- chore(deps): npm の依存 10 件を更新した（svelte 5.63.0・@sveltejs/kit 3.7.0・vite 8.4.6・@playwright/test 1.66.1 など。#1412）。外部利用 fixture の版の指定も揃えた。公開する API と画面の動きは変えていない。
  - **消費側への注意**: Svelte 5.62.0 から、`{@const}`・`class:`・`use:` などの古い書き方に非推奨の警告が出る。このリポジトリ（テンプレートと `packages/`）にもまだ残っていて、`pnpm check` と `pnpm build` に警告が出る（エラーではなく、動きは変わらない）。svelte-check で警告も失敗にしているアプリは、Svelte を上げる前に確かめること。
- chore(audit): `zbus` を 5.19.2、`zvariant` を 5.15.2 へ更新した（Linux のビルドだけに入る。`Cargo.lock` だけの変更）。RUSTSEC-2026-0724・RUSTSEC-2026-0740（`zbus`）と RUSTSEC-2026-0741（`zvariant`）に対応する。0724 は 5 系の修正版が無い間だけ `.cargo/audit.toml` で除外していた（#1418）が、5.19.1 で直ったので除外を外した。
  - **消費側への注意**: 自分の `Cargo.lock` を持つアプリは、`cargo update -p zbus -p zvariant` で同じ版以上へ上げる。リリース前の main から `.cargo/audit.toml` の RUSTSEC-2026-0724 の除外を写していたら、更新したうえで外す。
  - **A（クレート）**: 変更なし。
  - **B（コピーしたテンプレート）**: 変更なし（`.cargo/audit.toml` の除外は、前のリリースと同じに戻った）。
- fix(theme): 本番ビルドの CSS から無印の `backdrop-filter` が消え、Chromium・Firefox の glass でカード・サイドバー・
  メニュー・`Modal`・`Drawer` などのぼかしが効いていなかったのを直した（#1355 の作業で発見）。圧縮（lightningcss）は、
  同じ規則で `-webkit-backdrop-filter` が無印より後ろにあると無印を捨てる。`-webkit-` を先に書く順にそろえ、
  `pnpm verify:architecture` の rule `backdrop-filter-order` で守る。ぼかした要素は中の `position: fixed` の基準に
  なるので、`SurfaceCard`・`Modal`・`Drawer`・ドックの面と窓は、中にモーダルが出ている間は自分のぼかしを外す
  （中から開いた `Modal` が器の幅に閉じ込められない）。閉じた `Menu` は配置に残さない（カードの中でページの高さを
  伸ばしていた）。
  - **消費側への注意**: glass の見た目が変わる（standard・control-room は変わらない）。自分の CSS で両方を併記して
    いる所は `-webkit-` を先にする。glass のカードやドックの面の中に `position: fixed` の要素を自分で置いている所は、
    その器が基準になるので位置を確かめる（座標に出すメニューは `Menu` の `openAt()`）。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/components/Header.svelte`・`Sidebar.svelte`、
    `routes/login/+page.svelte`、`routes/(app)/settings/settings.css`、`routes/(app)/tree/workspace/WorkspaceTree.svelte`
    （行のメニューを `Menu` の `openAt()` で開く）。検査は `scripts/verify-architecture.mjs`・
    `scripts/lib/backdrop-filter-order.mjs`。
- ci(repo): 週次の `tauri-check.yml`・`template-acceptance.yml` が、同じ ref の push や手動の実行に取り消されないようにした（起票は週次の失敗だけなので、取り消されると知らせが失われた）。`ci.yml` の i18n の検査は、rename した派生アプリで何も compile せず緑になっていたので、名前に依存しない指定に直した（#1415）。
  - **B（コピーしたテンプレート）**: `.github/workflows/ci.yml`・`.github/workflows/tauri-check.yml` を取り込む。rename 済みのアプリは、自分で足したワークフローの `--filter admin-template` も確かめる。

## [15.1.0] - 2026-12-25

一覧の保存ビューを全員で共有できるようになりました。あわせて、タッチの盤で打った日付・時刻がその場で確定しない、閉じた直後のパネルが窓と dock の両方に出る、という 2 つの不具合を直しました。版の種類は minor です。公開 API の削除・変更と、DB の migration はありません。

### 下流での取り込み

- **A（共通パッケージ・クレート）**。Git 依存は `v15.1.0` に揃えられます。直すコードはありません。`banto-admin-services` に `list_views` モジュール（`SettingsService::shared_views_get`・`shared_views_set`）が追加されました。タグを上げるだけで変わる動きは次の 3 つです。
  - `@banto/forms` の `DraftDateField` は、コードが出す `change`（`@banto/touch-keys-svelte` の盤の確定など）でも、値の確定・検証と `onCommit` を行います。注入した入力部品は `display: contents` の `div` で包まれるので、入力部品を直接の子として選ぶ CSS（`>`）があれば見直してください。
  - `@banto/admin-core` の `createPanelPopOut` は、`focus` の後に届いた閉じた知らせを、plugin の `list` で確かめてから処理します。capability に `banto-tauri-panel:allow-list` が無いアプリの動きは今までと同じです。
  - `@banto/pdf-viewer-svelte` は、アプリの更新で古い worker が無くなったとき、画面の再読み込みを促します。文言を自分で渡しているアプリは、任意の `workerMissing` を足してください（足さないと日本語の既定が出ます）。
- **B（コピーしたテンプレート）**。**`@sveltejs/kit` を 3.5.3 以降に上げるときは、`src/hooks.client.ts` を必ず一緒に**取り込んでください（既にあるなら、先頭に `import '#lib/banto/setup.js';` を足す）。無いと、一覧画面が読み込み中や 500 のまま止まることがあります。共有ビューは任意で、画面とサーバー（REST と Tauri）を**一組で**取り込みます。
- **C（DB・設定）**。migration はありません。共有ビューは既存の `settings` 表に保存します（キーは `list.shared_views.<resource>`）。旧版に戻しても DB はそのまま使え、共有ビューが画面に出なくなるだけです。
- **公開範囲**: 共有ビューの名前・絞り込みの値・検索語は、閲覧公開を含む閲覧者以上の全員に見えます。リソースごとに読む権限を分けるアプリは、自分の判定を足してください（[conventions.md](docs/conventions.md) §6）。
- 手順は [更新手順・例 30](docs/upgrading.md#例-30-v1500--v1510一覧の共有ビューと盤の日付の確定) と [下流の追従メモ](docs/downstream-notes.md#v1510) を参照してください。

### 変更と検証の記録

- fix(forms): `DraftDateField`（日付・時刻・日時）が、コードが出す `change`（タッチの盤の確定）でも値の確定と検証を行うようにした。ブラウザー標準の入力欄・注入した入力欄の両方で効き、注入する部品の約束と公開の型は変えていない。利用者の操作による `change` は今までどおり blur・Enter を待つ（#1310）。
- refactor(admin-services): `backup.rs` と `audit.rs` の末尾の `mod tests` を `backup/tests.rs`・`audit/tests.rs` に移した（#1311）。テスト名の一覧は前後で同じ。動きに変更はない。
- chore(deps): `@banto/dock-svelte` の試験だけで使う `fast-check` を 5.0.1 に上げた（#1307）。性質の試験が非同期になったので 52 か所すべてを `await` で待つようにし、付け忘れを ESLint で見つけるようにした。公開するコードに変更はない。
- fix(template): 起動時に `setup.ts` を必ず最初に読み込むよう `apps/admin-template/src/hooks.client.ts` を足した（#1306）。SvelteKit 3.5.3 から、クライアントはルートの layout の読み込みを待たずに始まるようになり、(1) `?banto-messages=` が URL に残る、(2) 循環 import の途中から読まれて一覧画面が「読み込み中」や 500 のまま止まることがある、の 2 つが起きていた。**派生アプリへの注意**: `@sveltejs/kit` を 3.5.3 以降に上げるときは、このファイルを一緒に写す（既に `hooks.client.ts` があるなら、先頭に `import '#lib/banto/setup.js';` を足す）。
- chore(deps): npm の依存 12 件を更新した（svelte 5.61.1・@sveltejs/kit 3.5.3・vite 8.4.4・@playwright/test 1.66.0 など。#1306）。外部利用 fixture の版の指定も揃えた。
- fix(admin-core): パネルの窓を閉じた直後、閉じた知らせ（`banto://panel-closed`）が届く前に表示メニューでそのパネルを選ぶと、パネルが窓と dock の両方に出ることがある問題を直した（#1308）。`createPanelPopOut` の `focus` が新しい窓を作った後に、古い窓の知らせが届いて dock に戻していた。`focus` の後に届く知らせは（`focus` 1 回につき 1 つ）、進行中の `open` の応答を待ってから plugin の `list` で確かめ、窓が無いときだけ `restore` する（`list` が失敗したら今までどおり戻す）。このとき `restore` は知らせと同じ tick では呼ばれない。`focus` を挟まない閉じ方は今までどおりその場で戻し、`list` も呼ばない。plugin（`banto-tauri-panel`）と知らせの payload は変えていない。capability に `banto-tauri-panel:allow-list` が無いアプリでは `list` が失敗するので、この競合は直らない（動きは今までと同じ）。
- feat(list-views): 一覧の保存ビューを全員で共有するサーバー側の口を足した（`GET` / `PUT /api/list-views/{resource}` と Tauri の `list_views_get` / `list_views_set`。読むのは viewer 以上、書くのは管理者。#1312）。
- feat(list-views): 一覧の「ビュー」メニューに共有のビューを足した（#1312 の画面側）。全員が選んで適用でき、管理者は保存のダイアログの「全員で使う」で共有し、削除できる。ほかの人が先に変えていた保存・削除は行わず、最新の内容を読み込んで知らせる。テンプレート（B）を取り込むなら `lib/resource/`（`ResourceListPage.svelte`・`listViews.ts`・`sharedViews.svelte.ts`）、`lib/banto/listViewsAdmin.ts`、`messages/` の `resource.view*` を写す。デモは localStorage に保存する。
- feat(pdf-viewer): アプリの更新で古い版の worker がサーバーから無くなり PDF を開けないとき、画面の再読み込みを促す文を出すようにした（自動では読み込み直さない。#1309）。`PdfViewerMessages` に任意の `workerMissing` を追加。自分の文言の束を持つアプリは、この項目を足さないと日本語の既定が出る（テンプレートは `pdfViewerMessages.ts` と `messages/{ja,en}.json` の `pdfViewer.workerMissing`）。
- chore(fixtures): 外部利用 fixture の参照先を `v15.0.0` に更新し、[15.0.0] に検証結果を追記した。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`2759e7725a2ceac93a1efb35c016dbfa0e093a93`）で [run 51733292573](https://github.com/tyaro/banto/actions/runs/51733292573) が成功。
  - 同じコミットのタグ `v15.1.0` で [run 51735621620](https://github.com/tyaro/banto/actions/runs/51735621620) が成功。
- タグ経由の検証環境は Node.js 26.15.0、pnpm 10.33.0、Svelte 5.61.1、SvelteKit 3.5.3、Vite 8.4.4、vite-plugin-svelte 7.3.3、TypeScript 6.0.3、Rust 1.101.0（4fe83d837 2026-12-22）。
- 同じコミットで [CI](https://github.com/tyaro/banto/actions/runs/51733284693)・[Tauri check](https://github.com/tyaro/banto/actions/runs/51733284551)・[Template acceptance](https://github.com/tyaro/banto/actions/runs/51733284809) が成功。
- 共有ビュー（#1312）は、Windows 11 の Tauri（WebView2 159）で、共有・競合・同名の上書き・読み直し・再起動・閲覧者での表示・削除・監査ログを確認した（[記録](https://github.com/tyaro/banto/issues/1312#issuecomment-8056385012)）。LAN のブラウザーと Tauri の窓を同時に使った競合と、閲覧公開の画面は未確認。
- 盤での日付・時刻・日時の確定（#1310）は、同じ環境に擬似タッチを送って確認した（[記録](https://github.com/tyaro/banto/issues/1310#issuecomment-8056398872)）。実物のタッチパネルと、入力部品を注入しない標準の日付欄の WebView2 での動きは未確認。
- パネルの二重表示（#1308）は、Windows の Tauri で直す前の再現と直した後を確認した（[記録](https://github.com/tyaro/banto/issues/1308#issuecomment-8050762761)）。
- PDF の再読み込みの案内（#1309）は、WebView2・Firefox・Safari では未確認。

## [15.0.0] - 2026-12-19

ガントの行・帯の選択、監査ログの CSV 出力、登録端末の自動復帰、機械用 API トークン、添付の共有と SVG プレビューを追加しました。既存の添付 API が新規 SVG に返す MIME が変わるため、メジャー更新です。

**消費側への注意**

- **A（Git 依存）**。利用する `@banto/*` と `banto-*` の参照を `v15.0.0` に揃え、ロックファイルを更新する。`banto-attachments` の MIME で分岐する場合は、従来の `application/octet-stream` と新しい `image/svg+xml` の両方を扱う。
  - 同じ内容の新規添付は本体を共有することがある。保存先のファイルを直接上書きしない。新たに受け取る SVG はメタデータの MIME が `image/svg+xml` になる。原本はバイナリとしてダウンロードし、表示には静止 PNG を使う。
- **B（テンプレートの取り込み）**。画面、日英の文言、サーバーと Tauri の配線を一緒に取り込む。対象は[更新例](docs/upgrading.md)の例 29 を参照。登録端末は固定 IP に割り当てた viewer・editor で復帰する。人のログインは再起動をまたがない。
  - デスクトップの監査 CSV は、管理者専用フォルダーを用意して `BANTO_AUDIT_EXPORT_DIR` を設定すると使える。端末認証と機械トークンも既定で無効。設定と解除は[利用方法](docs/recipes/v15-features.md)を参照。
- **C（DB・設定）**。更新前に DB と添付をバックアップする。標準の 0020・0021、共通認証参加用の 0009・0010 は機械トークンの表と添付の検索用索引を追加する。自前の migration と番号が重ならないか確かめ、採用している組の未適用分を起動時に適用する。添付を外したアプリでは索引を除く。旧版に戻す場合は更新前のバックアップを復元する。 復元すると更新後の書き込みは失われる。

**変更点**

- feat(charts): ガントの行・帯をマウスやキーボードで選択し、選択状態を呼び出し元から指定できる（#1299）。
- feat(audit): 期間などで絞った監査ログを管理者が CSV で出力できる。上限は 5,000 件で、払い出しを監査に記録する（#1298）。
- feat(auth): 直接接続の固定 IP ごとに LAN 端末のロールを設定できる。再起動後は端末として入り直す（#1294、既定無効）。
- feat(auth): 機械用 API トークンの発行・失効と items での利用を追加（#1295、既定無効、DB migration あり）。
- feat(attachments): 新規添付の同一内容をハードリンクで共有し、親ごとのハッシュ照会と SVG の静止画プレビューを追加（#1297）。
- feat(demo): ライブデモの「UI 部品の見本」（`/ui-demo`）に Wizard のカードを置き、`/ui-demo/wizard` を開かなくてもその場で操作できるようにした。テンプレートの見本だけの変更。
- chore(fixtures): 外部利用 fixture の参照先を `v14.0.0` に更新し、[14.0.0] に検証結果を追記した。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`8fb77826d50823735d2f4a75875a33f9bf726d12`）で [run 50354010272](https://github.com/tyaro/banto/actions/runs/50354010272) が成功。
  - 同じコミットのタグ `v15.0.0` で [run 50356485260](https://github.com/tyaro/banto/actions/runs/50356485260) が成功。
- タグ経由の検証環境は Node.js 26.15.0、pnpm 10.33.0、Svelte 5.60.2、SvelteKit 3.5.2、Vite 8.4.2、vite-plugin-svelte 7.3.3、TypeScript 6.0.3、Rust 1.100.1（20ddd0171 2026-11-25）。
- 同じコミットで [CI](https://github.com/tyaro/banto/actions/runs/50353901152)・[Tauri check](https://github.com/tyaro/banto/actions/runs/50353901086)・[Template acceptance](https://github.com/tyaro/banto/actions/runs/50353901147) が成功。
- 実際の下流 DB への migration、登録端末での再起動、Windows 実機での監査 CSV の保存と WebView2 での SVG プレビューは未確認。

## [14.0.0] - 2026-12-18

管理者が、アプリをビルドし直さずに表示言語を足せるようになりました（言語の追加・訳・公開・公開前の試し表示・削除）。あわせて、英語表示でも日本語のまま残っていた画面側の固定文と、表のグループ化の「(なし)」を表示言語に従わせました。版の種類は **major** です。公開 API の削除・改名はありませんが、次の 1 は、既存のコードを書き換えずにタグだけ上げても実行時の値が変わります（[docs/publishing.md](docs/publishing.md#バージョニング規約)「既存の機能のままで実行時の値・意味が変わるものは `major`」）。どちらにも当てはまらないアプリは、直すコードがありません。

**消費側への注意**:

1. `@banto/grid-svelte` の表のグループ化で、値が null・undefined の行をまとめるグループの `GroupEntry.key` が、`"(なし)"` から固定の値 `EMPTY_GROUP_KEY` に変わりました。見出しの文（`label`）は「(なし)」のままです。`GroupEntry.key` を `"(なし)"` と比べている、または `toggleGroup`・`collapsedGroups` に `"(なし)"` を渡しているコードは、`EMPTY_GROUP_KEY` に替えてください。`BantoGrid` を普通に使うだけなら直す所はありません。折りたたみの状態は保存されないので、移行も要りません。
2. 公開の struct `banto_admin_services::message_overrides::MessageOverrideList`（v13.2.0 で公開）に項目 `texts_revisions` が増えました。struct リテラルで作っている、または `..` なしで分解しているコードは、コンパイルが通らなくなります（`texts_revisions: BTreeMap::new()` を足すか、`..` を付けてください）。

### 下流での取り込み

- **A（共通パッケージ・クレート）**。Git 依存は `v14.0.0` に揃えられます。`banto-admin-services` の `message_overrides` に、言語の型と関数（`MessageLanguage`・`MessageLanguageRow`・`MessageLanguageList`・`MessageLanguagesDelivery`・`canonical_language_code`・`message_language_audit_detail` など）と `MessageOverridesService::with_languages()` が、`banto-server` に `routes::MESSAGE_LANGUAGES_RESOURCE` が増えました。`MessageOverrideList` の項目の追加は上の「消費側への注意」の 2 のとおりです。`with_languages()` を呼ばないサービスは、今までと同じに動きます（表 `message_languages` を読まず、言語の口は 404、JSON も変わりません）。`@banto/admin-core` に `setAdminCoreMessages`・`defaultAdminCoreMessages`・型 `AdminCoreMessages` が増えました（既定は今までの日本語）。`@banto/grid-svelte` は `GridMessages` に省略できる `groupEmptyLabel` が増え、`EMPTY_GROUP_KEY` が公開されました（値の変更は上の「消費側への注意」の 1）。ほかの `@banto/*` は版数だけの変更です。タグを上げるだけでは、画面も DB も変わりません。
- **B（コピーしたテンプレート）**。表示言語を足せるようにするアプリは、画面・サーバー（`banto-serve` と Tauri）・migration を**一組で**取り込み、画面とサーバーの両方をビルドし直してください。画面は、言語の管理画面（`src/routes/(app)/message-overrides/languages/`）、`src/lib/banto/displayLanguage.ts`・`messageOverridesLanguages.ts`・`messageTrial.ts` と `messageTrialReload.ts`・`locale.ts`・`messageOverrides*.ts`・`dockTitles.ts`・`popout.ts`、`src/lib/components/MessageTrialBand.svelte`・`MessageTrialLeaving.svelte`、`src/app.html`、`routes/+layout.svelte`・`routes/(app)/+layout.svelte`、設定の `AppearanceSection.svelte`、`messages/{ja,en}.json` です。サーバーは `core/src/lib.rs`・`core/src/rest/mod.rs` と `src-tauri/src/lib.rs`（言語の 4 つのコマンドと、`message_overrides_get` の戻り値）です。`src/lib/banto/messageOverrides.ts` と `vite/messageOverrides.ts` は**必ず一緒に**取り込みます。画面側の固定文の修正（`adminCoreMessages.ts`・`clientText.ts` など）と、表の「(なし)」の修正（`i18n.ts` の `gridMessages()` と `grid.groupEmptyLabel`）は、それだけでも取り込めます。自分の画面で `getLocale()` を書式に使っている所は `formatLocale()` に、言語を切り替える操作は `switchLanguage(code)` に、画面の文言を保存する・別のウィンドウに渡す所は `withUsualLanguage` の中で読むように替えます。管理者の口のガードを変えているアプリは、`messageTrial.ts` の `mayTry` を同じ条件に揃えます。
- **C（DB・設定）**。表示言語を足すアプリには、表 `message_languages` を 1 つ足す migration が増えます（従来の組 `0019`、参加の組 `0008`。SQLite・PostgreSQL）。既存の表と行は変わりません。**自分の migration がその番号を使っているときは、自分の番号は変えず、取り込む側を空いている次の番号にしてください**。起動時に自動で適用され、戻せるのは新版を最初に起動するまでです（先にバックアップを取ってください）。クレートだけを上げて配線を取り込まないアプリには、migration は要りません。ブラウザーの `localStorage` に、補完用の言語の控え `banto.locale.fallback` が増えます（追加した言語を選んだ端末だけ）。
- 認証なしの `GET /api/message-overrides` に、`with_languages()` のサービスでは、公開した言語の `code`・`name`・`fallbackLocale` が増えます。公開して困る名前を、言語の名前に付けないでください。
- 手順は [更新手順・例 28](docs/upgrading.md#例-28-v1320--v1400表示言語の追加と英語表示の修正) と [下流の追従メモ](docs/downstream-notes.md#v1400) を参照してください。

### 変更と検証の記録

- fix(message-overrides): 追加した言語で表示しているとき、言語の管理画面と文言の編集画面の文の中で、補完用・標準の言語の名前だけがその言語で出ていた（例: 英語の文の中の `Englisch`）のを、文と同じ言語で出すようにした（#1266 段階 4）。コピーしたテンプレートでは `message-overrides/languageNames.ts` だけを取り込めばよい。
- feat(message-overrides): 追加した表示言語を、公開する前に自分のタブだけで確かめる「試し表示」を付けた（#1266 段階 4 の 5、ADR-0044「段階 4 で決めたこと（試し表示）」）。言語の管理画面の各行と、編集画面で追加した言語を開いているときの「試し表示」で、同じタブが開き直り、その言語（準備中でも）が画面全体に当たる。URL なら `?banto-messages=try:<コード>`。試し表示の間は、どの画面にも帯（言語の名前・このタブだけであること・終了のボタン）が出て、設定の「表示言語」は保存してある選択を見せて操作できなくなる。訳は管理者の口から読んでそのページのメモリにだけ置き、控え・`banto.locale`・アカウントの `ui.locale` には書かない。訳は、読むことを許された管理者のセッションに結び付く: 読む前と当てる直前にセッションを確定し、同じセッション（世代と持ち主）でまだ管理者のときだけ当てる（待つのは全体で 5 秒まで）。管理者でない人には何も起きず、ログアウト・セッション切れ・利用者の切り替わり・同じ利用者の管理者のロールの喪失・セッションの確かめ直しで、その場で通常の文言に戻って終わる（ページを 1 回読み直す）。帯は、シェルの無いエラー画面（`(app)` のガードの 503 など）にも出る。終了は帯のボタン、検索欄の「試し表示を終了（このタブだけ）」、`?banto-messages=custom`。サーバー（Rust）の変更は無い。
  - **B（コピーしたテンプレートの取り込み）**。足したファイル: `src/lib/banto/messageTrial.ts`・`messageTrialReload.ts`（と `.test.ts`）、`src/lib/components/MessageTrialBand.svelte`・`MessageTrialLeaving.svelte`（セッションで試し表示が終わってから読み直すまでの間、画面の中身を `display: none` で隠し、通常の文言の案内と「再読み込み」だけを出す。`routes/+layout.svelte` が `<html data-message-trial-leaving>` を付ける）、`e2e/visual/message-trial.spec.ts`。変えたファイル: `messageOverridesLoader.ts`（タブの指定に `try:<コード>` を足した。`sessionStorage` のキーと `1` の意味は今までどおり）、`displayLanguage.ts`（`setTrialLanguage`・`trialLanguage`・`chosenLocale`・`isAddedLanguageCode`）、`locale.ts`、`commands.ts`、`routes/+layout.svelte`・`routes/(app)/+layout.svelte`（帯を置いた。上に置いたドックの位置に帯の高さ `--banto-trial-band-height` を足す。試し表示でないときは 0）、`settings/AppearanceSection.svelte`、`message-overrides/+page.svelte`・`languages/+page.svelte`（入口のボタン）、`scripts/scaffold.mjs`、`messages/{ja,en}.json`（`messageOverrides.trial*` の 9 キー（`trialLeaving` は、セッションで終わって読み直しを待つ間の案内）・`messageOverrides.langTrial`・`commandPalette.messagesTrialEnd`・`settings.languageTrial`）。管理者の口のガードを変えている派生アプリは、`messageTrial.ts` の `mayTry`（既定は管理者のロール）を同じ条件に揃える。試し表示を使わないタブの動き・通信・保存は変わらない。
  - 試し表示の訳で描いた文言も、そのタブの外に出さない（PR #1289 のレビュー）。(1) ドックの配置（ダッシュボード・3 ペインのドック）はパネルの題名を含むので、試し表示の間に保存する配置（手元の控えと UI 設定の両方）には、保存してある表示言語の題名を入れる。画面の題名は試す言語のまま。(2) Tauri で切り離したパネルのウィンドウに渡す題名（ネイティブのウィンドウの題名に残る）も、開くとき・前面に出すときに保存してある表示言語で読み直す。(3) `sessionStorage` が使えないブラウザーで URL に残る `?banto-messages=try:<コード>` は、試し表示が終わるときに URL から取り除く（終わった後の読み直しで、また始まらない。`standard`・ほかのクエリ・ハッシュはそのまま）。足した関数: `displayLanguage.ts` の `withUsualLanguage(read)`（同期の関数を、試し表示が無いときの言語と文言で実行する）・`languageWasTried()`、`dockTitles.ts` の `usualPanelTitles`・`savingUsualTitles`・`usualTitleStorage`、`dashboardLayout.ts` の `dashboardWidgetTitle`、`popout.ts` の `usualPanelWindowArgs` と `createAppPanelPopOut` の `titleOf`（省くと今までどおり）、`messageOverridesLoader.ts` の `urlWithoutTrialChoice`。`setTrialLanguage` は 2 つ目の引数（試し表示の前後の文言）を受ける。`routes/(app)/dashboard/+page.svelte` と `tree/workspace-dock/+page.svelte` の `createDockLayoutStore` に渡す `provider`・`storage` を変えた。`routes/panel/[id]/+page.svelte` の `<title>` も同じ方法で読む（ブラウザーの履歴に残るため）。`packages/` の変更は無い。**派生アプリが画面の文言を保存する・要求に入れる・別のウィンドウや OS に渡す所があれば、`withUsualLanguage` の中で読み直す**（[recipes/message-overrides.md](docs/recipes/message-overrides.md)「公開する前に試す」）。試し表示を出していないタブでは、保存される値・通信・ウィンドウの題名は今までどおり。
- feat(message-overrides): 管理者が表示言語を足す画面を付けた（#1266 段階 4 の 4、ADR-0044「段階 4 で決めたこと（言語を足す画面）」）。「画面の文言」の「表示言語を追加・管理する」から開く `/message-overrides/languages` で、言語の追加（準備中で始まる）、名前と補完用の言語の変更、公開・非公開、削除、訳の CSV への書き出しができる。公開の確認には未翻訳の件数が、削除の確認には消える訳の件数が出る（CSV に入らない訳 — 今のアプリに無いキー・変更できないキーの訳 — があれば、その件数も。書き出しの完了の表示にも出る）。削除は、確認で数えた訳がそのあとほかの画面で足された・直された・消されたときは行わず、確かめ直すよう伝える。編集画面は追加した言語（公開・準備中とも）を選べ、補完用の言語の文言を見ながら訳を書ける。「未翻訳」の絞り込みと `?locale=<コード>` での指定を足し、CSV は `text` の空の行に訳を書いて取り込める。言語を足していないアプリの編集画面は、入口のリンクが増えるだけで同じ（`with_languages()` でないサーバーではリンクも出ない）。手順は [docs/recipes/message-overrides.md](docs/recipes/message-overrides.md) §5「表示言語を足す」。
  - **B（コピーしたテンプレートの取り込み）**。足したファイル: `src/routes/(app)/message-overrides/languages/`、同じフォルダの `wording.ts`・`languageNames.ts`・`focus.ts`、`src/lib/banto/messageOverridesLanguages.ts`、`e2e/visual/message-languages.spec.ts`。変えたファイル: `message-overrides/+page.svelte`、`messageOverrides{Admin,Rows,Csv}.ts`、`messages/{ja,en}.json`（`messageOverrides.tr*`・`messageOverrides.lang*` など 93 キー）、`e2e/tests/smoke.spec.ts` の言語の削除の補助。`messageOverridesCsv.ts` の `CsvExportRow` は、`standardText` を `referenceText` に替えた（`EditorRow` をそのまま渡していれば変更は要らない）。`messageOverridesAdmin.ts` の `removeMessageLanguage(code, seen)` は `{ revision, textsRevision }` を受け取る（`revision` は言語の一覧の行、`textsRevision` は文言の行の一覧 `listMessageOverrides()` の `textsRevisions[code] ?? ''`）。`messageOverridesRows.ts` の `MessageOverrideList` に `textsRevisions` が増えた（`message-overrides/+page.svelte` が型を直接組み立てていなければ変更は要らない）。Rust は、Tauri のコマンド `message_languages_remove` に引数 `textsRevision`（`texts_revision`）を足した（`src-tauri/src/lib.rs`）。
  - **A（共通パッケージ・クレート）**。まだリリースしていない言語の口を変えた（リリース済みの口は変わらない）。文言の行の一覧（`GET /api/message-overrides/rows`、Tauri `message_overrides_list`、サービスの `MessageOverrideList`）に `textsRevisions`（言語ごとの表 `{ "<locale>": "<値>" }`。その応答の行から計算し、行の無い言語は載せない。訳が足された・直された・消されたときに変わり、件数が同じままの書き換えでも変わる。同じ文言で保存し直しても変わらない）を足した（項目を足しただけで、リリース済みの項目は変えていない）。言語の一覧の行（`MessageLanguageRow`）は変わらない。確認の件数と照合の値を別々の読み取りで決めると、訳が消えて同じ訳が戻ったときに見せていない訳を消しかねないため、値は行と同じ読み取りに載せた。`MessageOverridesService::remove_language(code, revision, texts_revision)` は引数が 1 つ増え、言語の行をロックしたあと、同じトランザクションの中で保存されている訳と照合する。違えば `Conflict`（409、`current` はいまの言語）で、言語も訳も消さず、監査の行も残さない。訳が 1 件も無いときの値は空文字列 `""`（`textsRevision=` と空の値で送る。項目そのものが無いときは 400）。REST は `DELETE /api/message-overrides/languages/{code}?revision=&textsRevision=` で、どちらが無くても 400。
- feat(i18n): 管理者が足した表示言語を、画面で選んで使えるようにした（#1266 段階 4 の 3、ADR-0044「段階 4 で決めたこと（画面）」）。公開された言語は、設定の「表示言語」に標準の言語のあとへ、管理者が付けた名前で並ぶ。選ぶと、訳した文言はその言語で、未翻訳の文言は補完用の言語で出る（引く順は「その言語の文言 → 補完用の言語の上書き → 標準の文言」）。`<html lang>` と日付・数値の書式もその言語になる。非公開・削除された言語を選んだままのときは補完用の言語で開き、保存した選択（`localStorage['banto.locale']`・`ui.locale`）は書き換えない。その間は設定に「（出している言語）を使い続ける」ボタンが出て、押すとその言語に確定する（文言のキー `settings.languageUnavailable`・`settings.languageKeepShown` を追加）。言語を足していない・この機能を使わないアプリの見た目・保存・通信は変わらない。言語の追加・編集の画面は次の PR。
  - **B（コピーしたテンプレートの取り込み）**。`src/lib/banto/displayLanguage.ts` を足し、`locale.ts`・`messageOverrides.ts`・`messageOverridesLoader.ts`・`vite/messageOverrides.ts`（差し込みが `options.locale` も渡す）・`src/app.html` の最初のスクリプト・`settings/AppearanceSection.svelte` を変えた。`messageOverrides.ts` と `vite/messageOverrides.ts` は**必ず一緒に**取り込む。`localStorage` のキー `banto.locale.fallback`（補完用の言語の控え）が増える（追加した言語を選んだ端末だけ）。`MessageOverrideDelivery` に `languages`、`loadMessageOverrides` の `apply` に 2 つ目の引数（言語の一覧）を足した。`ui.locale` には `en`・`ja` 以外のコード（`fr`・`pt-BR` など）が入りうる: 自分のコードで `ui.locale` を読んでいるなら、知らない値を既定の言語として扱うこと。
  - **B（自分の画面で `getLocale()` を書式に使っている場合）**。追加した言語では、Paraglide の `getLocale()` は補完用の言語（`en`・`ja`）を返す。`Intl.*`・`toLocaleString`・日付入力の `locale` へ渡している所は、`formatLocale()`（`#lib/banto/displayLanguage.js`）に替える（替えなくても動くが、書式が補完用の言語になる）。テンプレートの eslint は `apps/admin-template/src` でこの書き方を断るようになった。言語を切り替える操作を自分で作っているなら、Paraglide の `setLocale()` ではなく `switchLanguage(code)`（`#lib/banto/locale.js`）を呼ぶ（`setLocale('en' | 'ja')` は今までどおり動くが、追加した言語から、その補完用と同じ標準の言語へは切り替わらない）。
- feat(message-overrides): 追加した表示言語の REST・Tauri・権限・監査を足した（#1266 段階 4 の 2 の 2、ADR-0044「段階 4 で決めたこと」）。管理者だけの口 `GET`・`POST /api/message-overrides/languages`、`PUT`・`DELETE /api/message-overrides/languages/{code}`（削除は `?revision=` と `&textsRevision=` が必須で、無ければ 400。`textsRevision` は段階 4 の 4 で足した）と、その Tauri の対 `message_languages_list`・`message_languages_add`・`message_languages_update`・`message_languages_remove`。監査は `resource: "message_languages"`（拒否も）、`action` は `create`・`update`・`delete`、`detail` は `{ changes, removedOverrides? }`（サービスの新しい `message_language_audit_detail`）。
  - **A（共通パッケージ・クレート）**。追加だけ（`MESSAGE_LANGUAGES_RESOURCE`、型 `MessageLanguageList`、関数 `message_language_audit_detail`）。`message_overrides_router` は、`with_languages()` のサービスのときだけ新しい 4 つの口をマウントする（呼ばないサービスは今までと同じで、口は 404）。認証なしの `GET /api/message-overrides` は `delivery_with_languages()` を返すので、`with_languages()` のサービスでは `languages`（公開した言語の `code`・`name`・`fallbackLocale`）が増える。呼ばないサービスの JSON は変わらない。
  - **B（コピーしたテンプレートの取り込み）**。`apps/admin-template/src-tauri/src/lib.rs` に 4 つのコマンドと登録を足し、`message_overrides_get` の戻り値を `MessageLanguagesDelivery` に替えた。取り込まないアプリは、4 つの口が Tauri に無いだけで動く（`scripts/verify-architecture.mjs` の対の一覧にも足した）。画面は次の PR。
- feat(message-overrides): 管理者が足した表示言語の一覧を持つ表 `message_languages` と、サービスの口を足した（#1266 段階 4 の 2 の 1、ADR-0044「段階 4 で決めたこと」）。`MessageOverridesService::with_languages()` を呼んだアプリだけが使う: 言語の追加（未公開で作る）・変更（`revision` の照合）・削除（その言語の文言も同じトランザクションで消す）・一覧（訳した件数つき）、`delivery_with_languages()`（公開した言語の一覧つきの配信）。コードは「言語-文字体系-地域」だけを受けて正規の形に直し、右から左に書く言語と標準の言語は断る。REST・Tauri・画面は次の変更で足すので、利用者から見た動きはまだ変わらない。
  - **A（共通パッケージ・クレート）**。追加だけ。既存の型と関数の形は変えていない（配信の新しい項目は別の型 `MessageLanguagesDelivery` に置いた）。`with_languages()` を呼ばないサービスは、表 `message_languages` を読まず、今までと同じに動く。
  - **C（DB・設定）**。`with_languages()` を呼ぶ配線（テンプレートの `open_message_overrides`）を取り込むアプリには、表 `message_languages` を 1 つ足す migration が増える（従来の組 `0019`、参加の組 `0008`。SQLite・PostgreSQL）。既存の表と行は変わらない。**自分の migration がその番号を使っているときは、自分の番号は変えず、取り込む側を空いている次の番号にする**。クレートだけを上げて配線を取り込まないアプリには、migration は要らない。
- chore(fixtures): 外部利用 fixture の参照先を `v13.2.0` に更新し、[13.2.0] に検証結果を追記した。
- fix(grid-svelte): 表のグループ化で、値が null・undefined の行の見出し「(なし)」を表示言語に合わせられるようにした（#1266 段階 4）。**A**: `GridMessages` に `groupEmptyLabel` を足した（省略できる。既定は今までの「(なし)」）。あわせて、見出しと同じ文字の実データ（値が `"(なし)"` の行など）が同じグループに混ざる不具合を直した。値が空のグループの `GroupEntry.key` は、見出しの文ではなく固定の `EMPTY_GROUP_KEY` になる（`label` は見出しの文のまま）。`buildGroupedView` や `toggleGroup` に `"(なし)"` を直接渡しているアプリは、`EMPTY_GROUP_KEY` に替える。**B**: `apps/admin-template/src/lib/banto/i18n.ts` の `gridMessages()` と `messages/{ja,en}.json` の `grid.groupEmptyLabel` を取り込む。
- fix(i18n): 英語表示でも日本語のまま出ていた、画面側のコードが作る固定文を表示言語に従わせた（#1266 段階 4 の 1）。権限なし・競合・保存/削除の通知・接続できない・パネルの窓でできない操作・デモモードの拒否・バックアップ/添付の案内・曜日の軸ラベル・数値の入力エラーなど。サーバーが作る文は対象外（ADR-0044）。日本語表示の文は変えていない。**A（`@banto/admin-core` の追加）**: `setAdminCoreMessages`・`defaultAdminCoreMessages`・型 `AdminCoreMessages` を足した（既定は今までの日本語で、既存の公開 API は変えていない。アプリは `initBanto` の前に `() => string` を渡す。使い方は `packages/admin-core/README.md`）。**B（コピーしたテンプレートの取り込み）**: `apps/admin-template/src/lib/banto/` の `adminCoreMessages.ts`・`clientText.ts`（新規）、`setup.ts`（`setAdminCoreMessages(adminCoreMessages())` を足した）、`*Admin.ts`・`providers/demo.ts`・`i18n.ts`（`formValidationMessages` に `notANumber`）・`chart-gallery` の曜日、`messages/{ja,en}.json` の `common.*`・`backup.*`・`attachments.uploadRefused`・`validation.notANumber`。`DEMO_MODE_MESSAGE`・`UPLOAD_REFUSED_MESSAGE` の定数は関数 `demoModeMessage()`・`uploadRefusedMessage()` に替えた。あわせて `verify:architecture` の `raw-jp-in-app` が `.ts`（試験を除く）も見るようにした。スクリプトを取り込むと、派生アプリの `.ts` に直書きした日本語も失敗になる。画面に出る文は `messages` のキーへ移し、見本データや検索語は `scripts/verify-architecture.mjs` の `RAW_JP_TS_ALLOWLIST` に理由を付けて足す（アプリ名の `loginBrand.ts` は許可済み。`banto.i18n` が `"raw"` のアプリは対象外）。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`22da88a61624b12b0f8b2814b4ef4b5e315a47d0`）で [run 50114373622](https://github.com/tyaro/banto/actions/runs/50114373622) が成功。
  - 同じコミットのタグ `v14.0.0` で [run 50114964192](https://github.com/tyaro/banto/actions/runs/50114964192) が成功。
- タグ経由の検証環境は Node.js 26.13.1、pnpm 10.33.0、Svelte 5.60.2、SvelteKit 3.5.2、Vite 8.4.2、vite-plugin-svelte 7.3.3、TypeScript 6.0.3、Rust 1.100.1（20ddd0171 2026-11-25）。
- 同じ main の SHA で [Tauri check](https://github.com/tyaro/banto/actions/runs/50110005047) が成功。
- 表示言語の追加は、Tauri 実機（Windows、ログインなしモード、日本語表示と英語表示）と NVDA で確認した（#1289 の `3f2e7ea1`。版を上げる前）。
  - 言語の追加・公開・選択・アプリの開き直し・非公開・削除、試し表示の開始と終了、別ウィンドウの題名、試し表示中に管理者の権限を失ったとき。
  - その後に入った、管理画面の文の中の言語名の直し（#1290）は、実機では通し直していない。
  - 通常のログインで別の利用者に替わる場合は、実機では未確認（E2E と単体試験で確認）。
- 派生アプリの既存の DB に `0019`・`0008` の migration を当てる確認は、実際の下流の DB では行っていない。

## [13.2.0] - 2026-12-17

管理者が、アプリをビルドし直さずに画面の文言を変えられるようになりました（編集画面、CSV の書き出しと取り込み、標準の文言で開き直すコマンド）。あわせて、英語表示でも日本語のまま残っていた表・添付・日報・グラフの文言を直しました。版の種類は minor です。公開 API の削除・変更はありません。

### 下流での取り込み

- **A（共通パッケージ・クレート）**。Git 依存は `v13.2.0` に揃えられます。`banto-admin-services` の `message_overrides` と、`banto-server` の `routes::message_overrides_router`・`MESSAGE_OVERRIDES_RESOURCE` が追加されました。`@banto/*` は版数だけの変更です。タグを上げるだけでは、画面も DB も変わりません。
- **B（コピーしたテンプレート）**。文言の変更を使うアプリは、画面・サーバー（`banto-serve` と Tauri）・migration を**一組で**取り込み、画面とサーバーの両方をビルドし直してください。英語表示の修正 2 件は、それだけでも取り込めます。
- **C（DB・設定）**。文言の変更を取り込むアプリには、表 `message_overrides` を 1 つ足す migration が増えます（従来の組 `0018`、参加の組 `0007`。SQLite・PostgreSQL）。既存の表と行は変わりません。**自分の migration がその番号を使っているときは、自分の番号は変えず、取り込む側を空いている次の番号にしてください**。戻せるのは、新版を最初に起動するまでです。設定キーの追加はありません。
- 手順は [更新手順・例 27](docs/upgrading.md#例-27-v1311--v1320画面の文言の変更と英語表示の修正) と [下流の追従メモ](docs/downstream-notes.md#v1320) を参照してください。

### 変更と検証の記録

- fix(message-overrides): 画面の文言の編集画面で、保存・標準へ戻す・CSV の書き出しと取り込みの結果がスクリーンリーダーに読まれず、フォーカスがページの先頭へ飛ぶ不具合を直した（#1266 段階 3、Windows の Tauri と NVDA で確認）。結果は、常に置いてある読み上げ専用の領域で伝える。操作のあとのフォーカスは、押したボタンに戻す。そのボタンが無効になったときは、編集欄・検索欄・取り込みのボタンのうち次に使うものへ移す。一覧で行を選ぶと、編集欄に開いたキーを読み上げる。取り込みの確認の 1 行目（行番号・言語・キー・種類）がつながって読まれるのも直した。派生アプリは `apps/admin-template/src/routes/(app)/message-overrides/` の `+page.svelte` と `CsvImportPanel.svelte` を取り込む。
- feat(message-overrides): 検索欄（`Ctrl+K`）に「標準の文言で開き直す（このタブだけ）」と、元へ戻す「変更した文言で開き直す（このタブだけ）」を追加した（#1266 段階 3、[ADR-0044](docs/adr/0044-runtime-message-overrides.md) 決定 9、使い方は [docs/recipes/message-overrides.md](docs/recipes/message-overrides.md) 3 節）。変更した文言のせいで画面が分かりにくくなったときに、管理者でなくても使える。URL 欄の無いデスクトップ版でも使える。コマンドの名前が上書きされていても「標準の文言」「standard texts」で見つかる。保存していない入力があるときは先に確かめ、とどまれば何も変わらない。あわせて、`?banto-messages=standard`・`custom` は、タブが覚えたあと URL から消えるようにした（「戻る」やブックマークで指定がまた効くのを防ぐ）。「戻る」でブラウザーが前の画面をそのまま戻したときも、タブの今の指定と違えば読み直す。派生アプリは `apps/admin-template/` の次の変更を取り込む: `src/lib/banto/messageOverridesLoader.ts` の `reopenWithMessages`・`urlWithoutMessagesChoice`・`takeChoiceOutOfUrl`、`src/lib/commands.ts` の `messagesCommands`、`messages/{ja,en}.json` の `commandPalette.groupMessages`・`messagesStandard`・`messagesCustom`。
- feat(message-overrides): 画面の文言の編集画面（`/message-overrides`）に、CSV の書き出しと取り込みを追加した（#1266 段階 3、[ADR-0044](docs/adr/0044-runtime-message-overrides.md) 決定 8、使い方は [docs/recipes/message-overrides.md](docs/recipes/message-overrides.md) 5 節）。**書き出し**は、いま一覧に出ている行（言語・絞り込み・検索のとおり）を、BOM 付き UTF-8 の 1 ファイル（列は `locale,key,standard,text`）にする。**取り込み**は、ファイルを選ぶと保存の前に確認が出て、変わる件数・変わらない件数・エラーの一覧（行番号、キー、表示言語の理由）・変わる文言（今の文言と新しい文言）を見てから保存する。エラーが 1 件でもあると 1 件も保存しない。`text` が空の行は何も変えない（変更後の文言を消さない）。UTF-8 でないファイル（Excel の普通の「CSV」＝ Shift_JIS）は、文字化けのまま取り込まずに断る。書き出して取り込むと、改行・引用符・カンマ・前後の空白・`=` などで始まる文言も元のままになる。1 回の取り込みは 5,000 件・1.5 MB まで。JS は gzip で約 9 KB 増える（806.9 KB → 816.0 KB、`build/_app` の合計。うち編集画面だけが読む分が約 4 KB、残りは文言）。確認を出したあとで対象の文言がほかの画面で変わっていたら、1 件も保存せず、今の文言で確認を出し直す。**API（追加）**: `GET /api/message-overrides/rows`・`message_overrides_list` の行に `revision`（文言の短い照合値）が付く。`PUT /api/message-overrides`・`message_overrides_save` に任意の `replaces`（`entries` と同じ数の `revision` か `null`）を渡すと、保存と同じトランザクションで今の行と比べ、1 件でも違えば 409（`conflict`）で何も書かない。crate の口は `MessageOverridesService::save_if_unchanged`。DB の変更は無い。デスクトップの書き出しは既存の `items_export_csv_to_folder` を使う。派生アプリは `apps/admin-template/` の次の変更を取り込む: 新しい `src/lib/banto/messageOverridesCsv.ts`（と `.test.ts`）、`src/routes/(app)/message-overrides/CsvImportPanel.svelte`・`csvFile.ts`、`src/routes/(app)/message-overrides/+page.svelte`・`src/lib/banto/messageOverrides{Admin,Rows}.ts`・`src-tauri/src/lib.rs`（`message_overrides_save`）の変更、`messages/{ja,en}.json` の `messageOverrides.csv*`（43 件）、`e2e/visual/message-overrides-csv.spec.ts`、`scripts/scaffold.mjs`（display プリセットで `messageOverridesCsv.ts` も外す）。`messages/{ja,en}.json` にキーが増えるので照合値が変わる。**画面とサーバーの両方をビルドし直す**。
- feat(message-overrides): 画面の文言の編集画面を追加した（#1266 段階 3、[ADR-0044](docs/adr/0044-runtime-message-overrides.md)、使い方は [docs/recipes/message-overrides.md](docs/recipes/message-overrides.md) 5 節）。管理メニューの「画面の文言」（`/message-overrides`、管理者だけ）で、言語を選び、キーや文言で検索して、1 件ずつ文言を変える・標準へ戻す、言語ごとに標準へ戻す、ができる。保存できない文言（空、2,000 文字を超える、差し込み名の過不足など）は、送る前に表示言語で理由を出す。アプリの更新で確認が必要になった行（標準の文言が変わった、キーが無くなった、など）は、状態と理由を出して絞り込める。保存した文言は、ページを再読み込みすると出る。デモと、`banto.i18n` が `"raw"` のアプリ（`pnpm scaffold --preset display`）には出ない。CSV の書き出し・取り込みは上の項目。API・DB・crate の変更は無い。派生アプリは `apps/admin-template/` の次の変更を取り込む: 新しい `src/routes/(app)/message-overrides/`（`+page.svelte`・`+page.ts`・`standardMessages.ts`）と `src/lib/banto/messageOverrides{Admin,Check,Rows}.ts`、`src/lib/banto/messageOverridesLoader.ts` の `messageOverridesEditable`・`standardMessagesTab`、`src/lib/navigation.ts` の項目と `NavItem.available`（`navSections()` がこれを見て項目を隠す）、`messages/{ja,en}.json` の `messageOverrides.*`（77 件）、`e2e/visual/message-overrides-edit.spec.ts`。`messages/{ja,en}.json` にキーが増えるので照合値が変わる。**画面とサーバーの両方をビルドし直す**（片方だけ新しいと、保存済みの上書きは出ず、標準の文言になる）。
- fix(admin-template): サーバーの応答を待って開く画面で、再読み込みするとスクロール位置が先頭に戻るのを直した（#1266 段階 3）。起動時に文言の上書きを読むようになって、応答の遅いときだけ起きていたことが、いつも起きるようになっていた。派生アプリは `apps/admin-template/src/routes/+layout.svelte` の変更（`snapshot` と `restoreDeferredScroll`）を取り込む。**起動時の読み込み（`setup.ts`）だけを取り込まない**。
- feat(message-overrides): 画面の文言の実行時の上書きの画面側（差し替え口・起動時の読み込み・控え）を追加した（#1266 段階 2、[ADR-0044](docs/adr/0044-runtime-message-overrides.md)、手順は [docs/recipes/message-overrides.md](docs/recipes/message-overrides.md)）。保存済みの上書き（`PUT /api/message-overrides`・`message_overrides_save`）が、次にページを開いたときにログイン前の画面も含めて出る。上書きが無ければ表示は変わらない。起動時に 1 回だけ読み（上限 2 秒）、取得できないときは前回の控え（localStorage、`banto.messageOverrides.<tauri|server>:<ベースパス>#<番号>`）、それも無いか照合値がビルドと違えば標準の文言で開く。取得に成功したら空でも控えを置き換える。demo は読まない。URL に `?banto-messages=standard` を付けて開くと、そのタブだけ標準の文言で開く（`?banto-messages=custom` かタブを閉じると戻る）。JS は gzip で約 13 KB 増える（689.2 KB → 702.1 KB、`build/_app` の合計）。**派生アプリが取り込む物**: `apps/admin-template/vite/messageOverrides.ts`（Vite プラグイン。生成コードの形が想定と違えばビルドを止める）と `vite/messageOverrides.test.ts`、`src/lib/banto/messageOverrides.ts`・`messageOverridesLoader.ts` とその試験、`vite.config.ts` の `messageOverrides()`（`paraglideVitePlugin` の後ろ）、`src/lib/banto/setup.ts` の `startMessageOverrides('tauri' | 'server')` の 2 行、`tsconfig.json` の `include` の `"vite"`、`e2e/visual/message-overrides.spec.ts`。`banto.i18n` が `"raw"` のアプリ（`pnpm scaffold --preset display`）ではプラグインが何もしない（差し替え口を入れず、上書きも読まない）。`scripts/scaffold.mjs` は変えていない。
- feat(message-overrides): 画面の文言の上書きの API を追加した（#1266 段階 2、[ADR-0044](docs/adr/0044-runtime-message-overrides.md)。画面側は上の項目）。**REST**: 認証なしの `GET /api/message-overrides`（言語ごとの `{キー: 文言}` と照合値。`Cache-Control: no-store`）、管理者だけの `GET /api/message-overrides/rows`・`PUT /api/message-overrides`・`DELETE /api/message-overrides/locales/{locale}/keys/{key}`・`DELETE /api/message-overrides/locales/{locale}`。**Tauri**: `message_overrides_get`・`message_overrides_list`・`message_overrides_save`・`message_overrides_reset`・`message_overrides_reset_locale`。保存と標準へ戻す操作は監査ログに残る（`resource` は `message_overrides`、`action` は `update`・`delete`）。1 回の保存は 1.5 MB まで（`MAX_SAVE_BYTES`）で、REST と Tauri で同じ。保存に照合値（`fingerprint`、省ける）を添えると、サーバーの値と違うときは書き込まずに断る（409 `conflict`）。画面は必ず添える。**crate の公開 API の追加**: `banto-server` の `routes::message_overrides_router` と `MESSAGE_OVERRIDES_RESOURCE`、`banto-admin-services` の `message_overrides::MAX_SAVE_BYTES`・`save_too_large_error`。**派生アプリが取り込む物**: `core/src/rest/mod.rs` の `message_overrides_api_router`、`core/src/bin/banto-serve.rs` と `src-tauri/src/lib.rs` の配線（`AppState.message_overrides`・`start_embedded_server` の引数・コマンド 5 つと登録）、`scripts/verify-architecture.mjs` の分類。
- feat(message-overrides): 画面の文言を実行時に上書きする機能の土台（表とサービス）を追加した（#1266 段階 2、[ADR-0044](docs/adr/0044-runtime-message-overrides.md)。この項目だけでは API も表示も変わらない）。**crate の公開 API の追加**: `banto-admin-services` に `message_overrides`（`MessageCatalog`・`MessageOverridesService`・`AcceptedLocales`・`catalog_fingerprint`・`placeholder_names`・`message_overrides_audit_detail` と、上限の定数 `MAX_OVERRIDE_TEXT_CHARS`＝2,000 文字・`MAX_OVERRIDES_PER_SAVE`＝5,000 件）。既存の公開 API は変えていない。**migration の追加**: 従来の組 `0018_message_overrides.sql`、参加の組 `0007_message_overrides.sql`（どちらも SQLite・PostgreSQL。表を 1 つ足すだけで、既存の表・行は変えない）。**派生アプリが取り込む物**: この 4 つの migration（従来の組の 0018・参加の組の 0007 を自分の migration で使っているアプリは、自分の番号は変えずに、取り込む側を空いている次の番号で両方言に入れる）、`core/src/lib.rs` の `message_catalog`・`open_message_overrides`（`messages/{en,ja}.json` を `include_str!` で読む）、`scripts/lib/migration-sets.mjs` の `REQUIRED_FOUNDATION_TABLES`。`pnpm scaffold` はどのプリセットでもこの機能を残す。
- fix(admin-template): 商品の添付ファイルの欄、日報の「印刷」と警告の件数、グラフの補助の文言（データなし、ガントの「今日」など）が、英語表示でも日本語のままだった不具合を直した。派生アプリは `apps/admin-template/` の次の変更を取り込む: 新しい `src/lib/banto/attachmentsMessages.ts`・`src/lib/banto/chartMessages.ts`、`messages/{ja,en}.json` の `attachments.*`・`report.*`・`charts.*`、`src/routes/(app)/items/ItemAttachments.svelte`・`src/routes/(app)/items/report/+page.svelte`・`src/lib/components/dashboard/charts/*Widget.svelte` とチャートを置くほかの画面で部品に渡す `messages`。
- fix(admin-template): ユーザー管理と監査ログの表の文言（読み上げ名、絞り込みのボタンと入力欄など）が、英語表示でも日本語のままだった不具合を直した。派生アプリは `apps/admin-template/src/routes/(app)/users/+page.svelte` と `apps/admin-template/src/routes/(app)/audit-log/+page.svelte` の `BantoGrid` に `messages={gridMessages()}` を渡す変更を取り込む。
- chore(fixtures): 外部利用 fixture の参照先を `v13.1.1` に更新し、[13.1.1] に検証結果を追記した。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`03709f1cc33636bc3c68958ad692de8bd4512da1`）で [run 49945209737](https://github.com/tyaro/banto/actions/runs/49945209737) が成功。
  - 同じコミットのタグ `v13.2.0` で [run 49947629178](https://github.com/tyaro/banto/actions/runs/49947629178) が成功。
- タグ経由の検証環境は Node.js 26.13.1、pnpm 10.33.0、Svelte 5.60.2、SvelteKit 3.5.2、Vite 8.4.2、vite-plugin-svelte 7.3.3、TypeScript 6.0.3、Rust 1.100.1（20ddd0171 2026-11-25）。
- 同じ main の SHA で [Tauri check](https://github.com/tyaro/banto/actions/runs/49945193363) が成功。
- 文言の編集画面は、Tauri 実機（Windows、日本語表示）と NVDA で確認した（#1281 の作業中のコード。版を上げる前）。
  - `1f484181`: 行の選択、入力のエラー、保存、標準へ戻す（1 件・言語ごと）、CSV の取り込み（正常・エラー・Shift_JIS の拒否・120 件のエラーの「続きを表示」）、「標準の文言で開き直す」。CSV の書き出しの読み上げは、その前の作業中のコードで確認した。
  - `97f817b0`（#1281 の最終版）: 取り込みの確認中に同じ文言が別の所で保存され、変更が 0 件になる場合。警告が読まれ、フォーカスは確認の見出しへ移る。ほかの操作は、この版では通し直していない。
  - 英語表示の読み上げは未確認。
- CSV は Excel 16.0（Windows）で「CSV UTF-8」として保存し直し、日本語の全 1,755 行が元のまま取り込めることを確認した。
- migration の番号が派生アプリのものと重なる場合の手順は、SQLite の従来の組・参加の組で確認した（既存のデータが残り、再起動も成功）。PostgreSQL では未確認。

## [13.1.1] - 2026-12-16

表示言語の保存と同期、ユーザー管理の英語表示を直した修正版です。公開の API・DB・設定の変更はありません。

### 下流での取り込み

- **A（共通パッケージ・クレート）**。コードの変更はありません。Git 依存は `v13.1.1` に揃えられます。
- **B（コピーしたテンプレート）**。不具合はテンプレート側にあるため、**タグを上げるだけでは直りません**。表示言語は `src/lib/banto/locale.ts`（と `locale.test.ts`）と `src/routes/(app)/+layout.ts` を一緒に、ユーザー管理は `src/routes/(app)/users/+page.svelte` と `messages/{en,ja}.json` の `common.selectPlaceholder` を取り込んでください。
- **C（DB・設定）**。変更はありません。[更新手順・例 26](docs/upgrading.md#例-26-v1310--v1311表示言語の修正) と [下流の追従メモ](docs/downstream-notes.md#v1311) を参照してください。

### 変更と検証の記録

- fix(admin-template): 表示言語がページを開くだけでアカウント設定 `ui.locale` に書き戻される不具合を直した。Paraglide の最初の `getLocale()` が呼ぶ `setLocale()` が provider に保存していたため、端末ごとに言語が違うと、再読み込みのたびに 2 台が互いの言語で上書きし合っていた。また、英語のアカウントに新しい端末で初回ログインすると、再読み込みまで日英が混ざっていた。直し方: (1) ページの言語を読み込みごとに 1 回だけ決めて固定し（別タブや同期が localStorage を変えても途中で変わらない）、(2) provider への保存は利用者が実際に言語を切り替えたときだけにして、Paraglide が保存（上限約 2 秒）を待ってから再読み込みするようにし、(3) `syncLocaleFromProvider(generation)` は、ページ読み込みごと・確認済みのセッション世代ごとの最初の 1 回だけ、保存値がページの言語と違うときに、進行中の遷移が終わってから 1 回だけ再読み込みする（読み取り中に利用者が言語を変えた・世代が変わった・返事が約 3 秒より遅いときは何もしない。未保存の入力や保存中の処理があるときも再読み込みせず、次の読み込みで反映する。provider には書かない）。派生アプリは `apps/admin-template/src/lib/banto/locale.ts`・`apps/admin-template/src/routes/(app)/+layout.ts`（`syncLocaleFromProvider(snapshot.generation)` に変更）・`apps/admin-template/src/routes/(app)/settings/AppearanceSection.svelte`（コメントのみ）を手で取り込む。`packages/*` と `crates/*` の変更は無い。
- fix(admin-template): 表示言語の保存と同期の取りこぼしを直した（#1264 の追補）。保存に失敗・遅延した選択を、言語と利用者つきで sessionStorage に残し、次の読み込みで保存を再試行する（古い保存値や、別タブが取り込んだ古い値で選択が戻らない。同じ利用者が別タブで選び直したときは、再試行中であってもそちらを優先する）。続けて切り替えたときは保存を順に行い、最新の切り替えの保存が終わるまで再読み込みしない（待ちの上限は約 2 秒。順番を待つ間にセッションが変わった保存は送らない）。同期は、遷移の終了待ちと世代・切替の再確認のあとにだけ localStorage を書き、保存値がページの言語と同じで localStorage だけ違うときは直す。さらに、同期中に `input`・`change` があれば、未保存の判定に登録されていない画面（お知らせ・文書フォルダなど）の入力も守って再読み込みしない。E2E の試験 15・16 は失敗しても `ui.locale` を日本語に戻し、試験 16 は単独で動く。派生アプリが手で取り込むファイルは `src/lib/banto/locale.ts`（と `locale.test.ts`）と `e2e/tests/smoke.spec.ts` の試験 15・16。
- fix(admin-template): ユーザー管理の新規作成フォームの入力エラーと、ロール欄の空の選択肢が、英語表示でも日本語のままだった不具合を直した。派生アプリは `apps/admin-template/src/routes/(app)/users/+page.svelte` と、`messages/*.json` の新しいキー `common.selectPlaceholder` を取り込む。
- test(e2e): 表示言語の smoke が言語同期の再読み込みとぶつかって止まることと、失敗後の再試行が前の周に保存したテーマ・ダッシュボードの配置で落ちることを直した。製品の動作は変わらない。
- chore(fixtures): 外部利用 fixture の参照先を `v13.1.0` に更新し、[13.1.0] に検証結果を追記した。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`d07f05c990aa10fcc1312c6c82a79925f720b291`）で [run 49701016587](https://github.com/tyaro/banto/actions/runs/49701016587) が成功。
  - 同じコミットのタグ `v13.1.1` で [run 49704720270](https://github.com/tyaro/banto/actions/runs/49704720270) が成功。
- タグ経由の検証環境は Node.js 26.13.1、pnpm 10.33.0、Svelte 5.60.2、SvelteKit 3.5.2、Vite 8.4.2、vite-plugin-svelte 7.3.3、TypeScript 6.0.3、Rust 1.100.1（20ddd0171 2026-11-25）。
- 同じ main の SHA で [Tauri check](https://github.com/tyaro/banto/actions/runs/49700959859) が Windows と Ubuntu の両方で成功。
- ユーザー管理の新規作成フォームは、版を上げる前の main（`c9927748`）の Tauri 実機（Windows、WebView2 159）で、日英 14 項目を確認した。

## [13.1.0] - 2026-12-15

管理者向けの PostgreSQL バックアップと、複数手順の画面を組み立てる `Wizard` を追加しました。PostgreSQL の復元は事前検査・隔離復元・切替候補の準備までが対象です。本番切替は保留中です。

### 下流での取り込み

- **A（共通パッケージ・クレート）**。Git 依存は `v13.1.0` に揃えられます。`@banto/ui` の `Wizard`、PostgreSQL バックアップの Rust API、`banto-tauri-panel` の `Builder::wait_for_ready` が追加されました。
- **B（コピーしたテンプレート）**。ダッシュボード別窓のフォーカスと読み上げ、Tauri の CSP、SQLite の復元予約メッセージ、scaffold の修正は、各アプリで使う差分を取り込んでください。
- **C（DB・設定）**。追加 migration はありません。PostgreSQL バックアップは `banto-serve` で明示的に有効にします。標準 Tauri の DB は SQLite です。[更新手順・例 25](docs/upgrading.md#例-25-v1300--v1310postgresql-バックアップと共通-wizard) と [下流の追従メモ](docs/downstream-notes.md#v1310) を参照してください。

### 変更と検証の記録

- test(grid): ページを切り替えた後に保存が失敗した場合の通知とフォーカス復帰を Chromium で検証するようにした。
- test: Grid とフォームの年を省略した日付・日時の試験を固定時計で実行するようにした。
- test(grid): 年を省略した日付の Tab 確定と範囲外エラーを、実行年に依存せず両方検証するようにした。
- test(backup): PostgreSQL 切替で復旧ガードだけが残ったときに起動と更新を止め、外部記録の再照合後に解除する試験を追加した。
- test(backup): PostgreSQL 切替の残存ロック復旧を比較値の確定直後に中断し、外部記録を再照合するまで起動を止める試験を追加した。
- test(backup): PostgreSQL 切替の残存ロックを復旧する前に、所有者の終了と外部記録の一致を確認する試験を追加した。
- test(backup): Windows で PostgreSQL 切替の起動役と管理役が名前付きミューテックスを共用し、異常終了後も更新中の状態で起動を拒否することを検証した。
- test(backup): PostgreSQL 切替の比較値を複数プロセスから更新し、競合、古い期待値、強制終了後に残るロックで後続が拒否されることを検証した。
- test(backup): PostgreSQL 切替の比較値を書き込む子プロセスを強制終了し、置換前後に正本から読み取れる状態を検証した。
- test(backup): PostgreSQL 切替の外部記録先と比較先を個別に停止し、どちらか一方でも到達できない場合は照合を通過しないことを検証した。
- test(backup): PostgreSQL 切替の外部記録と比較値の更新途中で停止した場合に、旧設定との一致だけで起動しないことを検証した。
- test(backup): PostgreSQL 切替の外部記録先自体を同じ識別子の古いコピーに戻した場合に、復元対象外の確定行との比較で停止できることを検証した。
- test(backup): PostgreSQL の切替記録で復元側・照合側・追記側の資格情報を分け、別クラスタへの管理接続と記録の直接変更が拒否されることを検証した。
- test(backup): PostgreSQL の起動設定と復元対象を同時に戻しても、別のクラスタに確定した外部記録で巻き戻しを検出できることを検証した。
- test(backup): PostgreSQL の接続終了だけでは SQLx が再接続し、ログイン禁止と接続終了を組み合わせると書き込みを抑止できることを検証した。
- test(backup): PostgreSQL の準備済みトランザクションが接続終了と再起動をまたいで残り、確定・取消後に切替記録が分かれることを一時クラスタで検証した。
- test(backup): PostgreSQL 切替記録の登録失効時に、既存接続の終了と未確定の追記の破棄を検証する試験を追加した。試験と後片付けが両方失敗したときは両方のエラーを残す。
- test(backup): PostgreSQL 切替記録の試験にログインの更新・再登録と、別クラスタや古いコピーを同じポートで起動した場合の照合を追加した。
- test(backup): PostgreSQL 切替記録の試験に、導入先ごとのログインによる読み書きの分離と、COMMIT 応答を受け取れない場合の再照合を追加した。
- test(backup): PostgreSQL の切替記録について、追記権限、同時追記、確定前の切断、結果を破棄した後の再試行を一時クラスタで検証するスクリプトを追加した。
- docs(backup): PostgreSQL の一括切替方式を ADR-0043 で承認し、外部記録の保存先候補の検証結果と実装前の確認事項をまとめた。
- docs(backup): PostgreSQL の DB・添付先の一括切替と中断復旧の設計案を追加し、切替前の再照合で検出できない変更を手順書に明記した。
- feat(backup): `banto-serve safeguard-pg-cutover` で同一クラスタの現行 PostgreSQL DB と添付を退避し、候補の再照合結果を DB 外に記録できるようにした。
- feat(backup): `banto-serve prepare-pg-cutover` で試験復元の記録と保管内容を照合し、別の空 DB と添付先に未起動の候補を復元できるようにした。実際の切替は行わない。
- test(backup): PostgreSQL の試験復元後にループバック限定でサーバーを起動し、管理者ログイン、代表データ・添付の読み取り、ログアウト後の拒否を確認する結合試験を追加した。
- feat(backup): `restore-pg-isolated` で復元先 DB の添付を全件照合し、本体・サムネイルを専用の新規フォルダーに復元するようにした。切替は行わない。
- feat(backup): ローカル専用の `banto-serve restore-pg-isolated` で PostgreSQL の隔離コピーを空 DB に試験復元し、変更履歴と実行結果を確認できるようにした。添付の配置と切替は手動。
- feat(backup): `banto-serve check-pg-restore` で保管ファイルとローカル PostgreSQL 復元先の接続・権限・既存データ・空き容量を読み取り専用で検査できるようにした。

- feat(ui): `@banto/ui` に複数手順の入力・確認・結果表示に使える `Wizard` を追加した。動作例は `/ui-demo/wizard`。

- feat(backup): サーバーで有効化した PostgreSQL のバックアップを、管理者が「設定 → データ管理」から作成し、進捗と保存履歴を確認できるようにした。復元は手動。

- feat(backup): `banto-serve verify-pg-backup` で DB 停止中も PostgreSQL の保存内容とアプリの互換性を検査できるようにした。作成・検査時の manifest 上限は 32 MiB。

- feat(backup): PostgreSQL のバックアップ作成・履歴取得を管理者専用の REST と Tauri コマンドに追加した。`banto-serve` で明示的に有効化できる。標準 Tauri は SQLite のまま。

- feat(backup): PostgreSQL のローカル専用 DB で、ダンプと添付を一組で保存する Rust サービスを追加した。別 DB への復元手順と結合試験を追加。

- fix(admin): ダッシュボードのパネルを別ウィンドウで開くとき、元の画面で消えるボタンから「表示」メニューへ、新しい窓ではパネル名の見出しへフォーカスを移し、NVDA が「未定義」と読む問題に対応した（#1224）。Windows では `banto-tauri-panel` の新しい `Builder::wait_for_ready` で初回表示の準備を最長 2 秒待つ。プラグインの既定は待機なし。

- fix(scaffold): minimal と display で検索ボタンを外す際と、minimal でダッシュボードのドックを外す際に、専用の CSS も削除して未使用セレクタの警告を解消した。

- fix(backup): 同じフォルダに別の SQLite ファイルや読めないファイルがあるとき、リストアの予約を断った画面で「予約は残っています」と誤って表示していた。予約時は再予約、起動時の適用見送りでは再起動を案内する。

- test(admin): Tauri とサーバーの起動経路を確認するテストから画面・翻訳辞書の読み込みと事前起動を外し、初回実行の負荷を軽減した。

- test(e2e): ダッシュボードのメモの試験（13l）を同じ DB で繰り返すと、前回の保存値と入力が一致して未保存にならない問題を修正した。

- fix(admin): Tauri の CSP で起動時のレイアウトと読み上げ用の要素のスタイルが無効になる問題を修正した。

- test(fixtures): Git 依存の PDF ビューアが同一オリジンの worker を使い、ページ送り後も見本の PDF を描画することを外部利用テストで確認する（#1189）。

- chore(deps): フロントエンドの依存 8 件（#1250）と Rust の `if-addrs`（#1248）を更新した。

- chore(fixtures): 外部利用 fixture の参照先を `v13.0.0` に更新し、[13.0.0] に検証結果を追記した。

- docs(reviews): v13.0.0 公開後の保守性を再点検し、次の復元・監査機能の変更時に分けるテストと見直し条件を記録した。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check`（既定・全 feature）を確認した。
  - タグ公開前の main（`f53b8f4350941bd9df676c1be3a4d9caeea014e2`）で [run 49338769174](https://github.com/tyaro/banto/actions/runs/49338769174) が成功。
  - 同じコミットのタグ `v13.1.0` で [run 49339585810](https://github.com/tyaro/banto/actions/runs/49339585810) が成功。
- タグ経由の検証環境は Node.js 26.13.1、pnpm 10.33.0、Svelte 5.60.2、SvelteKit 3.5.2、Vite 8.4.2、vite-plugin-svelte 7.3.3、TypeScript 6.0.3、Rust 1.100.1（20ddd0171 2026-11-25）。
- 同じ main の SHA で [Tauri check](https://github.com/tyaro/banto/actions/runs/49338714960) が Windows と Ubuntu の両方で成功。

## [13.0.0] - 2026-12-12

**消費側への注意（major）**。共通の利用者管理に参加するアプリでは、ログインを必須にする設定の保存時に、管理者が新しくログインできることと、このアプリの管理権限を確認します。移行手順は [upgrading.md 例 24](docs/upgrading.md) と [下流の追従メモ](docs/downstream-notes.md#v1300) を参照してください。自前のアカウントを使うアプリの設定保存には追従作業はありません。

- feat(identity)!: 参加アプリのログイン必須化を、運用の管理者の新規ログインと権限確認を通す保存に変更した。Tauri からも REST と同じ `AuthState::authenticate_external_with_link` で権限と接続状態を取得できる（#1212）。
  **破壊的変更（消費側への注意、major）**: `without_local_accounts()` では、`disabled=false` の保存（再保存を含む）を
  `set_auth_config`・`set_auth_config_and_disabled_permissions` から `JoinerRole::admin_login_probe(...).require_login(...)` に移す。
  `set`・`set_many` による `auth.disabled` の書き込みは両値とも拒否され、`seed_first_boot` でこのキーを指定するときは
  `true` だけが通る。ログイン無しへ戻す手順は[参加のレシピ §3](docs/recipes/join-shared-identity.md#3-ログイン無しで始まり発行元のログインに切り替える)を参照。

- chore(fixtures): v12.0.0 のタグ後の外部利用 fixture の ref を `v12.0.0` に更新した。[12.0.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部アプリから Git 依存で導入し、dev 起動・Playwright・型検査・ビルドと Rust の `cargo check` を確認した。
  - タグ公開前の main（`d7b9e2c402e4c1ad2007485f76913769d1c91d8b`）で [run 48947694037](https://github.com/tyaro/banto/actions/runs/48947694037) が成功。
  - 同じコミットのタグ `v13.0.0` で [run 48947891718](https://github.com/tyaro/banto/actions/runs/48947891718) が成功。
- 検証環境は Node.js 26.13.1、pnpm 10.33.0、Svelte 5.60.2、SvelteKit 3.5.2、Vite 8.4.2、vite-plugin-svelte 7.3.3、TypeScript 6.0.3、Rust 1.100.1（20ddd0171 2026-11-25）。

## [12.0.0] - 2026-12-12

**v12.0.0 — 共通の利用者管理（#1195、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)）の部品を足した。** 新しい crate `banto-identity`、既定で off の feature `identity`、参加のアプリ向けの migration の組、監査の `actor_uid`。テンプレートのアプリは今の組のままで、既存の DB は変わらない。公開の型に破壊的な追加（`AuditActor`・`AuditEntry`・`UiSettingsOwner::Subject`・`LoginOutcome` など。網羅の `match`・struct リテラルが壊れる）があるので **major**（[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)）。派生アプリでの扱いは [docs/downstream-notes.md の v12.0.0](docs/downstream-notes.md#v1200) と [docs/upgrading.md 例 23](docs/upgrading.md)。後回しにした 2 点は Issue #1212。

- docs(recipes,admin-core): 参加のアプリへの切り替えの手順を書き、段 B6 を閉じた（Issue #1195 の段 B6e、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B6e で決めたこと」）。①新しいレシピ [docs/recipes/join-shared-identity.md](docs/recipes/join-shared-identity.md)（日・英）: 参加の組（`migrations-joiner-sqlite`・`-postgres`）を写して `MIGRATION_SET` を `MigrationSet::Joiner` にする／**既存の DB は持ち越さず、参加の組の新しい DB で始める**（違う組の DB への復元は断られる）／参加のアプリもログイン無しモードを持ち、新しい DB は `auth.disabled=true`・`auth.disabled_role=admin` で始まる／発行元のログインへの切り替えは `without_local_accounts()` のサービスで、保存の前に配線が、発行元と「少なくとも 1 人の運用の管理者が、同じ `aud`・認可の経路でこのアプリに新しくログインでき、管理の権限を持つこと」を確かめる（発行元は応答するがこのアプリでは管理者でない、なら保存しない）／編集中の設定の下書きは切り替えの前に反映か解除（前の持ち主のロックは `sub:` に引き継がれない。本体は残る）／**従来の DB のまま参加に切り替えると個人の UI 設定の保存は 500 になる**ので、`acct:<users.id>` の行を、確認済みの旧アカウント↔発行元の `account_uid` の対応だけで `sub:<account_uid>` へ写す（同じ名前だけでは引き継がない。SQL つき）／発行元で消えた人の行は残る（`DELETE FROM ui_settings WHERE owner = 'sub:<account_uid>'`）／Tauri の配線（`sub` で `UiSettingsOwner::Subject`、無ければ断る。権限と `identityLink` は同じ時点の値で返すが、公開の `AuthState::identity_link` と照合を別に読むとどちらの順でもずれるので、照合と同じ記録から 1 組で返す公開の口が要る（今は無い）。`request_timeout` を変えたら `timeoutMs`・`identityLinkTimeoutMs` も）。[docs/upgrading.md](docs/upgrading.md) §4.3 と [docs/downstream-notes.md](docs/downstream-notes.md) に要点を足した。②`scripts/lib/migration-sets.mjs` に `JOINER_APP_TABLES`（テンプレートでは空）を足した: 参加の組を選んだ派生アプリが基準版の後に足した業務の表を、名前を書いたものだけ一致の検査（`foundation-tables-two-sets`）が許す。テンプレートの検査の結果は変わらない（conventions §11、日・英）。③試験: `admin-template-core` の `joiner_set_tests` に、レシピの SQL で UI 設定を移す手順の試験を 1 件（B6a の受け入れ ①〜③ は段 B6c の試験が既に確かめているので足していない）。`scripts/migration-sets.test.mjs` に 2 件（業務の表を許す・許さないの試験は固定の入力で走り、本物の組の試験は設定した `JOINER_APP_TABLES` を入れて数えるので、一覧に業務の表を書いた派生アプリでも通る）。あわせて、2 つの組の「同じ版・同じ中身」の判定の範囲を、`verify:architecture`（`sameVersionSameContent`）と `joiner_set_tests` で揃えた: どちらかの組の基準の範囲の一致は断り、両方の基準版より後の一致（派生アプリが両方の組に足した同じ業務の migration）は許す。**挙動の変更は無い**。

- fix(server): 参加のアプリ（`SessionValidation::External`）のセッションが、REST の設定の下書き（`/api/config/*`）を編集できるようにした（Issue #1195、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B6d で決めたこと」。それまでは stamp の無いアカウントのセッションとして 401）。編集者（ロックの持ち主）は UI 設定の持ち主と同じ判定で決める: 参加の人は `sub:<account_uid>`（`sub` が無い・空なら 401）、grant は `grant:<kind>`、自前のアカウントは今のまま `acct:<users.id>`。`sub:` と `acct:` は別の人。migration・公開の API の変更は無い。
- feat(admin-services,server)!: 参加のアプリの UI 設定（ドックの配置など）を、人ごとに持てるようにした（Issue #1195 の段 B6d、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B6d で決めたこと」。2026-12-12 のオーナーの決定: 個人別は `account_uid`（証明の `sub`）で持つ。**従来の組・従来の DB の持ち主 `acct:<users.id>` の挙動は変えていない**）。①`banto-admin-services` の `UiSettingsOwner` に `Subject(String)` を足した（**破壊的**: 網羅の `match` を書いている派生アプリのソースは腕を足す。テンプレートの `src-tauri` の `config_editor_of` も同じ）。`ui_settings.owner` は `sub:<account_uid>` で、行は参加の組の `account_uid` の列にも同じ値を持つ。空の `sub` は `Unauthorized`。`sub:` と `acct:` は別の持ち主で、従来の組の表に `Subject` を書く・参加の組の表に `Account` を書くのは、行を作らずに storage のエラーになる（従来の組の DB のまま参加へ切り替えたアプリは、人の UI 設定を書けない。既存の DB の移行は下流の手順）。②`banto-server` の `/api/ui-settings/*`: 持ち主は、通した `AuthState` が参加の状態（`SessionValidation::External`）かで分ける。参加の状態のアカウントのセッションは `Identity::account_id`（＝ `sub`）、無い・空なら 401。grant は参加でも種類。自前の状態は今のまま stamp の `users.id`（identity が `account_uid` を持っていても `sub:` は作らない）。`ui_settings_router` の引数は同じ。`require_auth` だけ・監査なしの規則も同じ。③**migration は足していない**（段 B6c の `0003_ui_settings` の列と CHECK をそのまま使う。書き換えもしていない）。④人の行は、発行元で利用者が消えても残す（参加のアプリには利用者の表も、削除を知る口も無い。`account_uid` は再利用されないので、ほかの人は読めない）。消す口は足していない。conventions §6（日・英）に書いた。

- feat(admin-core,admin-services): 参加のアプリ向けの「土台だけの migration の組」を足した（Issue #1195 の段 B6c、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B6c で決めたこと」。**テンプレートのアプリは今の組のままで、既存の migration・既存の DB は変えない**）。①両方言の新しいディレクトリ `apps/admin-template/core/migrations-joiner-sqlite/`・`migrations-joiner-postgres/` に、0001 からの別の連番で 6 本: settings、audit_log（`actor_uid` まで 1 つの `CREATE TABLE` で）、ui_settings（`users` を参照しない。持ち主の列は `user_id` に代えて `account_uid`）、`auth.disabled=true`・`auth.disabled_role=admin`（`users` を読まない固定の値）、attachments、設定の下書きの 4 表。`db.rs` の `MigrationSet::Joiner`（基準版 `JOINER_BASELINE_MIGRATION_VERSION` = 6、必須の表 `JOINER_REQUIRED_TABLES` = settings・audit_log・ui_settings）で選ぶ（`MIGRATION_SET` の 1 行。新しい DB だけ）。②**`users` を持たない組（`MigrationSet::has_local_users()` が `false`）では、起動の検査 `startup::check` と復元の候補の検証が、ログイン不要・ログインが要るの両方のモードでローカルの `users` を読まない**（`check_startup`・`has_admin` を呼ばない）。`auth.disabled*` の必須の検査と、`banto-serve` の「ログインなし×閲覧公開なしでは待ち受けない」は残す。`Startup.users` は `Option<StartupUsers>` になった（従来の組では今までどおり `Some`。テンプレートの両方の入口は追従済み）。③`banto-admin-services`: `SettingsService::without_local_accounts()` を足した（ログインが要るモードへの保存で `has_admin` を呼ばない。代わりの確かめは配線がする。既定は今までどおり）。`ui_put` は、アカウントでない持ち主の行では `user_id` の列を書かない（値は今までも NULL。`user_id` の列が無い参加の組の表でも動く）。④`pnpm verify:architecture` に `foundation-tables-two-sets` を足した: 2 つの組の土台の表の、同じ名前の列・制約・索引の定義と列の並びを方言ごとに突き合わせ、2 つの組に同じ版・同じ中身のファイルが無いことも確かめる。**以後、土台の表を変えるときは両方の組に足す**（[conventions §11](docs/conventions.md)）。rule 11（方言の対称）と `verify:migrations`（凍結）は参加の組も対象。⑤`pnpm scaffold` は、添付・設定の下書きを外すとき、参加の組の同じ表の migration も一緒に外す。下流: 何もしなくてよい（参加の組を選ぶ手順の docs は段 B6e）。`Startup.users` を読んでいる派生アプリの配線は `Option` に合わせる。

- feat(admin-core,admin-services): migration の「組」を選べる形にし、リストアの検証を組ごとにした（Issue #1195 の段 B6b、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B6a で決めたこと」。**既定は今の組で、挙動は変わらない**）。①`apps/admin-template/core/src/db.rs` に `MigrationSet`（今は `Standard` だけ。参加のアプリ向けの土台だけの組は段 B6c で variant とディレクトリを一緒に足す）と、アプリが流す組を決める 1 行 `MIGRATION_SET` を足した。基準版（`MigrationSet::baseline_version`）・必須の表（`required_tables`）・SQLite の一覧（`sqlite_manifest`）は組ごとに持つ。`sqlite_migration_manifest()`・`BASELINE_MIGRATION_VERSION`・`init_db` などの口は今のまま。②`banto-admin-services` の `MigrationManifest::with_required_tables` と、公開にした `backup::REQUIRED_TABLES`（既定の 4 表）を足した。`MigrationManifest::new` だけの配線は今までどおり 4 表を確かめる。③**起動時のリストアの適用は、既にある復元先の DB が別の組のものと分かったら適用を断る**（`StartupRestoreError::NotApplied`。DB・添付フォルダ・予約は変えず、理由を出して起動を続け、通常の migration の検査が起動を止める）。見分け方は、復元先の `_sqlx_migrations` を読み取り専用で読み、適用済みの行（版と checksum）に、渡した一覧の**基準版までの** migration と同じものが 1 つも無いこと（基準版より後の行は証拠にしない。派生アプリが 2 つの組のアプリに足した同じ migration の 1 行では通さない）。DB が無い・SQLite が使える DB でないと答えた（`SQLITE_NOTADB`・`SQLITE_CORRUPT`）・履歴が無い（空を含む）・基準の行が 1 つでも同じ（同じ組の別の版）ときは、今までどおり適用する。それ以外で履歴を読めなかったとき（`SQLITE_BUSY`・`SQLITE_LOCKED`・入出力・権限など）は、組が分からないので今回は適用しない（`NotApplied`。予約は残し、次の起動で確かめ直す）。既にある DB の自動の移行ではない。規約は [conventions §11](docs/conventions.md#11-マイグレーションの流儀)。

- feat(ui,admin-core): 参加のアプリの画面の部品を足した（Issue #1195 の段 B5c、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B5c で決めたこと」。決定 3＝テンプレートのアプリには配線しない）。①`@banto/ui` の `UserManagementNotice`（「利用者は〈表示名〉で管理しています。」。リンクは資格を含まない `http(s)` の URL のときだけ）、`IdentityLoginNotice` と関数 `identityLoginText`（ログインの結果の `errorKind` から、発行元に届かない＝しばらくして再試行／応答を確かめられない＝管理者に連絡、を言い分ける。ほかの失敗には何も出さないので、**自前のアカウントの 503 の表示は変わらない**）、`IdentityLinkBanner`（ログイン済みの帯「利用者管理につながらないため、権限の変更は反映されていません。」と最後に確かめた時刻。読み上げは状態が変わったときだけ）。文言は `UiMessages` の `userManagement*`・`identityLogin*`・`identityLink*`。②`@banto/admin-core`: `AuthOperationResult.errorKind`（`identity_unreachable`・`identity_unverified`）、`AuthProvider.status()` の `userManagement`、HTTP の provider の `identityLink()`（`GET /api/auth/identity` の `identityLink` を読む。トークンは消さない）、`createIdentityLinkMonitor`（読み直しは 60 秒ごと・タブが見えていて利用者の操作があったときだけ・同時に 1 つ。1 回の読み取りは 50 秒で打ち切り（`timeoutMs`。サーバーの照合を待つ上限 `request_timeout` 10 秒 × 4 ＝ 40 秒より長く、読み直しの間隔 60 秒より短い。`request_timeout` を変えたら合わせる）、止まった応答で表示と `refresh()` が固まらない。HTTP の `identityLink()` にも期限 `identityLinkTimeoutMs`（既定 55 秒）。ログアウトや利用者の切り替え（`reset()`）とアンマウント（`stop()`）の後に届いた古い応答は反映しない）。型 `IdentityRefusalKind`・`UserManagement`・`IdentityLinkReading`・`IdentityLinkStatus` など。追加だけ（`@banto/ui`・`@banto/admin-core` の既存の使い方は変わらない。`AuthProvider` を自分で実装している所も、足した欄は任意なのでそのまま通る）。テンプレートの利用者の画面・ログイン・レイアウトは変えず、見本は模擬のデータの `/ui-demo/joiner`（`/ui-demo` の基準画像は変わらない）。コピーしたテンプレートで取り込むなら、見本のルート・`messages/{ja,en}.json` の `joiner.*`・`uiDemo.joiner.*`・`src/lib/banto/i18n.ts` の `joinerMessages`・`formatVerifiedAt`。使い方は [packages/ui/README.md](packages/ui/README.md) と [packages/admin-core/README.md](packages/admin-core/README.md)。
- feat(forms,admin-core): 発行元の利用者の画面の「アプリごとの権限」の部品を足した（Issue #1195 の段 B5b、[ADR-0042](docs/adr/0042-shared-identity-assertion.md) 決定 3＝テンプレートのアプリには配線しない）。`@banto/forms` の `AppPermissionsField`（参加のアプリが届けた権限を種類ごとの `fieldset` にまとめ、付け外しして種類ごとに保存する。注入する `AppPermissionsClient`・`account`（`{id, version, permissions}`）・`messages`・`entryText`、`onsaved`・`onreload`。保存の応答は新しい `version` を返さないので、変更があった保存のあとは画面が利用者を読み直して `account` を渡すまで操作を止める。409 はドラフトを捨てて読み直しを促し、422 の欄のメッセージ・403 を出す。届いていない権限は印を付けて残し、外せる。下書きは利用者の id が変わったときだけ消し、同じ利用者の読み直しでは、ほかの種類の下書きを残す。ただし、下書きを始めた後にほかの管理者がその種類を変えていたら、その種類の下書きは捨てて `role="alert"` で編集し直しを促す（文言 `draftConflict`）。保存中に利用者が替わったら、前の利用者の応答は欄にも `onsaved` にも反映しない。保存の応答より先に新しい `version` の `account` が渡っていたら（一覧の定期の読み直しが先に届いた）、操作は止めない。アプリの種類が `constructor`・`__proto__` などでも正しく扱う。新しく付けられるのは有効なアプリが届けた権限だけで、無効なアプリだけが届けた権限は、持っていれば「届いていません」として外せる）。`@banto/admin-core` に `createHttpIssuerAdmin`・`createTauriIssuerAdmin`（`GET /api/identity/apps`・`GET /api/identity/apps/{aud}/permissions`・`PUT /api/identity/accounts/{id}/permissions` の呼び出し。Tauri のコマンドは banto に無いので名前を差し込める）と型 `IssuerAdminClient` など・`permissionKind` を足した。追加だけ（`@banto/forms`・`@banto/admin-core` の既存の使い方は変わらない）。テンプレートの利用者の画面・ログインは変えず、見本は模擬のデータの `/ui-demo/issuer-permissions`（`/ui-demo` の基準画像は変わらない）。コピーしたテンプレートで取り込むなら、見本のルート・`messages/{ja,en}.json` の `appPermissions.*`・`uiDemo.issuerPerms.*`・`src/lib/banto/i18n.ts` の `appPermissionsMessages`。使い方は [packages/forms/README.md](packages/forms/README.md) の「アプリごとの権限」。
- feat(identity)!: 参加のアプリで、発行元に「届かない」（③）と「応答を確かめられない」（④）を画面へ区別して返すサーバー側を足した（Issue #1195 の段 B5a、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B5a で決めたこと」。2026-12-12 のオーナーの決定）。①ログイン: `LoginOutcome` に `IdentityUnreachable`・`IdentityUnverified` が増え、`POST /api/auth/login` の 503 の本文は `{kind,message}` で `kind` が `identity_unreachable`・`identity_unverified`（文言は固定。`kind` と文言は `banto_server::auth` の公開の定数）。`nonce` の表がいっぱい・認証モードの切り替えと重なったログインと、**自前のアカウントの 503（「アカウントの状態を確認できませんでした」、`kind` は `other`）は変わらない**。②利用者の管理先: `JoinerConfig::user_management`（`UserManagement`。表示名と、人がブラウザで開く `http(s)` の URL だけ。既定は無し）を設定したときだけ、`GET /api/auth/status` に `userManagement: { name, url? }` が出る。参加のアプリの `status` の口は `banto_server::identity::joiner_auth_status_router`（`extra_auth_router` と同じ `{ grants, ...extras }` に足す）、アプリの欄の同じ名前のキーは先に除く（未設定なら出ない）。自分で持つアプリは `JoinerRole::fill_status_extras()`。自前・発行元のアプリと、feature `identity` を入れないビルドの応答は変わらない。③ログイン済みのセッション: `GET /api/auth/identity` に `identityLink: { state, verifiedSecondsAgo }` が付く（参加のアカウントのセッションだけ）。発行元に届かず最後の証明のまま通している間は `state` が `unreachable`、確かめられた応答で `verified` に戻る。見直しを確かめられない（④）セッションは、この口に限り 503 と `kind` = `identity_unverified`（`require_auth` の 500 は変わらない）。読み取りは `AuthState::identity_link`。④フロント: `@banto/admin-core` の `createHttpAuthProvider().login` は、`ErrorBody` に無い `kind` の本文でも `message` を出す（今までは「503 Service Unavailable」）。画面の部品は入れていない（段 B5c）。**破壊的変更（消費側への注意）**: `banto_server::LoginOutcome` を網羅の `match` で読んでいる所は、2 つの variant を足す（feature の有無によらず増える。自前のアカウントのアプリでは出ない）。
- feat(identity): 届いた権限を利用者に付ける・外す REST を足した（Issue #1195 の段 B2c、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)）。`GET /api/identity/apps/{aud}/permissions`（届いた一覧）と `PUT /api/identity/accounts/{id}/permissions`（`{kind,permissions,version}`、種類ごとの入れ替え・admin のみ・本体は `IssuerAdmin::set_app_permissions`）。載り切らない付与と届いていない名前は断る。付与は、一覧と資格を保存と同じトランザクションの中で読む（一覧の差し替え・資格の失効と直列。PostgreSQL は `identity_apps` の行の `FOR UPDATE`）。`igen` を進める一括失効も直列にした: `IssuerService::advance_igen`・`advance_igen_state` は **`async` になり**、`identity_apps` の書き手（SQLite は `BEGIN IMMEDIATE`、PostgreSQL は表の `EXCLUSIVE` ロック）を取っている間にだけ `igen` を進める（付与・一覧の届けが資格を有効と判定した後・確定する前に、一括失効が終わらない）
- feat(audit)!: 監査に `actor_uid`（利用者の `users.account_uid`）を足した（Issue #1195 の段 B4、[ADR-0042](docs/adr/0042-shared-identity-assertion.md) 決定 §8・「段 B4 で決めたこと」）。複数のアプリで利用者を共有するとき、同じ人の行を、発行元の監査と参加のアプリの監査で同じ値で引ける（`actor_id` はアプリごとの `users.id` で、参加のアプリでは NULL）。自前のアカウントのセッションは自分の `account_uid`、参加のセッション（`External`）は証明の `sub`、grant・組み込みの `admin`（ログインなし・CLI）・アプリが組み立てる主体は NULL。記録だけで、認可の入力にしない。**migration `0017_audit_log_actor_uid.sql`（SQLite・PostgreSQL）**が `audit_log.actor_uid`（TEXT、NULL 可）と索引を足す。**既にある行は書き換えない**（NULL のまま。ADR-0042「オーナーの決定」7）。監査の一覧（`POST /api/audit-log/list`・Tauri の `audit_log_list`）の行に `actorUid` が増え、絞り込み・検索の欄にもなる。画面の型（`auditLogAdmin.ts` の `AuditLogEntry`）に `actorUid` を足した（画面の表示は変えていない）。feature `identity` の参加のアプリは、ログイン（発行元が証明を出した＝`login`、違う資格情報＝`login_failed`）を `JoinerConfig::audit` に書き、ログアウトは今までと同じ `audit_logout_middleware` で書く（届かない・確かめられない・429 は書かない）。**破壊的変更（消費側への注意）**: ①`banto_admin_services::audit::AuditActor` に公開フィールド `uid: Option<String>` が増えた。struct リテラルで組み立てている所（API キー・MCP などの自前の主体）は `uid: None` を足す。②`AuditActor::account(username, id, role)` は `account(username, id, uid, role)` になった。`UserIdentity` から作る所は `identity.account_uid.as_deref()` を渡す。③`ActorSession` に `account_uid: Option<&str>` が増えた（`AuditActor::attribute` を自分で呼ぶ配線。アカウントのセッションは `account_uid`、それ以外は `None`）。④`AuditEntry` に `actor_uid: Option<&str>` が増えた。struct リテラルで書いている所は `actor_uid: None` を足すか、`AuditEntry::by(Some(&actor), ..)` に替える。⑤`AuditLogEntry` に `actor_uid` が増えた（組み立てている試験など）。⑥自分の migration を持つアプリ（テンプレートの `migrations-*` を写したアプリ）は `0017_audit_log_actor_uid.sql` を両方言で取り込む。取り込まないと監査の書き込みが失敗する（列が無い）。`audit_log` の DDL の写しを試験に持つ所は `actor_uid TEXT` を足す。⑦（feature `identity`、未リリースの段 B3 からの変更）`JoinerConfig::new` は 5 つ目の引数に `AuditLogService` を取り、`JoinerConfig` に `audit` が増えた。

- feat(identity): `banto-server` の feature `identity` に、参加のアプリの `AuthState` を足した（Issue #1195 の段 B3、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B3 で決めたこと」）。`banto_server::identity::JoinerRole::open(JoinerConfig, 通信の口)` → `auth_state()` で組み立てる。ログインは発行元との引き換え（`nonce` は要求の控えに結び付ける）、セッションは発行元が署名した最後の証明に結び付き、60 秒ごとに見直す。結果は 4 通り（①入れ替える ②切る ③届かない間は上限まで最後の証明で通す ④確かめられない応答は断って運用に知らせる）。通信は banto が持たず、アプリが 1 往復の関数 `IssuerTransport` を差し込む。予定した鍵の更新には、引き継ぎの鎖で追いつく（`JoinerRole::catch_up_keys`）。conventions §6 に、参加のセッションの読み替えを足した。**feature `identity` を入れたビルドでは、`SessionValidation` に variant `External` が増える**（`match` を網羅で書いている下流のソースは、feature を入れると直す必要がある。既定のビルドは変わらない）。テンプレートのアプリには配線しない。レビューの指摘（#1200）で: 同じセッションの見直しは 1 本を共有し、見直しの時期に来たほかの要求はその結果を待つ（結果が出る前に古い権限で通さない）。`result:"revoked"` は、知っている `reason` があるときだけ失効として扱う（欠けた・知らない理由は ④）。`nonce` の控えは、どの終わり方（失敗・届かない・取り消し）でも表から外す（`banto-identity` に `NonceTable::release(&PendingRequest)` を足した）。開いている SSE の再確認が ④ なら、認可の条件の無い流れも閉じる。
- feat(identity): `banto-server` に、既定で off の feature `identity`（`banto-admin-services/identity` を有効にする）と、発行元の REST の口 `banto_server::identity` を足した（Issue #1195 の段 B2b、[ADR-0042](docs/adr/0042-shared-identity-assertion.md)「段 B2b で決めたこと」）。参加のアプリが呼ぶ口 `issuer_app_router`（資格は `Authorization: Bearer bis1_…`。`POST /api/identity/login`・`POST /api/identity/review`・`PUT /api/identity/permissions`、資格の要らない `GET /api/identity/keys`・`GET /api/identity/keys/chain`）と、発行元の管理者の口 `issuer_admin_router`（`admin` の床。参加のアプリの登録・一覧・資格の作り直しと失効、`igen` を進める、鍵の用意・予定した更新・緊急の作り直し）、名前が証明の文法に合わない利用者の一覧 `issuer_accounts_router`。発行元がはっきり答えた結果は 200 と `result`（失効も `200 {result:"revoked",reason}`）で、200 でない応答は失効と読ませない。資格の通らない要求はどれも同じ 401。管理の操作の本体と監査は `IssuerAdmin` に 1 つ（下流の Tauri のコマンドが同じものを `origin` だけ変えて呼ぶ）。発行元の役 `IssuerRole::open` が、利用者の名前の規則（`issuer_users`）を配線した `UsersService` を返す。テンプレートのアプリには配線しない（追加だけ。feature を入れないビルドは変わらない）。
- fix(identity): 発行元のサービスの再レビュー対応（Issue #1195 の段 B2a）。①資格を照合した後・署名の前に `igen` が進んだ `login`・`review` は `Unauthorized`（資格を照合したときの `igen` を持ち回り、署名の直前に取り直した値と比べる。`deliver_permissions` も書く直前に比べる）。②権限の予算を、証明に実際に載る集合で確かめる: 新しい公開の関数 `identity::assertion_budget_fits` の 1 か所で、一覧の受け取り（発行元の登録簿＋同じ種類の全アプリの一覧＋利用者ごとの付与済みの権限）・権限の付与（`permission_catalog_with_apps` の返す登録簿が `set_permissions`・`update_user_with_permissions` の中で断る）・証明の発行を確かめ、載り切らないものは `Validation`（欄 `permissions`）。宛先は種類でいちばん長いものとして数える。PostgreSQL の届けは、同じ種類のアプリの行をまとめて `FOR UPDATE` で取る。③証明の文法に合わない利用者名・表示名、載り切らない権限の利用者の `login`・`review` は、`Other` ではなく `Validation`（欄 `username`・`displayName`・`permissions`）。④利用者名・表示名を証明の文法（`name` 1〜128 文字、`dn` 0〜256 文字、制御文字なし）に揃えるのは**発行元になるアプリだけ**（オーナーの決定 2026-12-11）: 発行元は、利用者を書く `UsersService` に `identity::assertion_name_check` を渡す（`users.with_account_name_check(identity::assertion_name_check)`）。渡したサービスは、利用者の作成（利用者名・表示名）と表示名の変更を `Validation`（欄 `username`・`displayName`）で断り、表示名を変えない更新（ロール・権限だけ）は通す。規則に合わない既存の利用者は `identity::accounts_not_fitting_assertion(&db)`（`IssuerService::accounts_not_fitting_assertion` も同じ）で一覧でき、発行元を有効にする前に直せる。**渡さないアプリ（feature `identity` の有無によらない）の利用者の作成・更新は変わらない**（表示名は前後の空白を落とすだけ）。⑤見直しは、前の証明の署名の鍵を、DB の照会の後・署名の直前に取り直した鍵の一覧で確かめ直す（照会の間に `replace_key` で鍵を作り直した見直しは失効。古い鍵の証明を新しい鍵で署名し直さない。予定した更新 `rotate_key` をまたいだ見直しは通る）。feature によらない追加: `UsersService::with_account_name_check` と型 `users::AccountName`（利用者に付ける名前に掛ける追加の規則。既定は規則なし）、`PermissionCatalog::with_grant_check`・`check_grant`（権限を付けた後の集合に掛ける追加の規則。付与を含む書き込みだけが確かめ、減らすだけの書き込みは通る。既定は規則なし）。どちらも渡さなければ今までと同じ。
- feat(identity): `banto-admin-services` に、既定で off の feature `identity` と発行元のサービス `identity::IssuerService` を足した（Issue #1195 の段 B2a、[ADR-0042](docs/adr/0042-shared-identity-assertion.md) 決定 §1・§5・§6・§8）。参加のアプリの登録とアプリごとの資格（秘密は発行のときに 1 度だけ返し、保存は SHA-256 だけ。作り直し・失効）、アプリが届ける権限の一覧（`aud` の種類の名前空間だけ受ける）、証明を出す（`login`）・見直す（`review`。`sx` は延長しない。失効は理由つき）、鍵の一覧と引き継ぎの鎖・`igen`（秘密は DB の外の `IssuerKeyStore`。ファイルの実装はアプリが持つ）、ログインの失敗の上限（`aud`＋IP＋利用者名・`aud`＋IP・`aud` の全体。パスワードのハッシュの前）、監査に書く中身（`IssuerAuditEvent`）。表 `identity_apps`・`identity_app_permissions` は発行元になるアプリが自分の migration に足す（原本は `identity::SQLITE_SCHEMA`・`POSTGRES_SCHEMA`。テンプレートの migration は変えていない）。**REST の口は無い**（段 B2b）。feature を入れないビルドは変わらない。テンプレートのアプリには配線していない。CI の rust・app-postgres ジョブに feature つきの clippy と試験を足した。ADR に「段 B2a で決めたこと」を追記。レビューとオーナーの決定（2026-12-11）で直したこと: アプリごとの資格は発行したときの `igen` に結び付き（表 `identity_apps` の列 `credential_igen`）、`igen` を進めると前の資格は全部使えなくなる（DB の復元で古いハッシュが戻っても通らない。参加のアプリは資格を作り直す）。見直しの `sx`・`igen` は、DB の照会の後・署名の直前の値で比べる。権限の一覧は、全部を載せたいちばん長い場合の証明が 4096 バイトに収まるものだけを受ける（`banto-identity` に `max_assertion_len` を足した。権限を黙って捨てない）。権限の一覧の入れ替えは直列（PostgreSQL は `identity_apps` の行を `FOR UPDATE`）。`aud` の全体の上限 200 は設定で変えられる初期値。
- feat(identity): 新しい crate `banto-identity` を足した（Issue #1195 の段 B1、[ADR-0042](docs/adr/0042-shared-identity-assertion.md) 決定 §1・§2・§4・§5・§6）。複数のアプリで利用者を共有するための、IO を持たない純粋な部品: 証明の形 `bia1.<payload>.<署名>`（方式は固定。知らない欄・重なった欄・欠けた欄を断る）、Ed25519 の署名と確かめ（`ed25519-dalek` 3 系、`verify_strict`）、鍵の一覧 `bkl1.` と作り直しの引き継ぎ `bho1.` の鎖、参加の側の確かめ（`aud`・`iss`・`kid`・`nonce` は 1 回だけで、要求ごとの控え `PendingRequest` に結び付けて確かめ、並行する別の要求の値は受けも使い切りもしない・`ttl` は単調時計）、発行元の側の見直しの規則（`aud`・`gen`・`igen`・`sx` を照合、`sx` は延長しない）、参加の側の見直しの時期と止まっている間の規則（60 秒・24 時間。期限は見直しに出す前と、応答を受けた時点の両方で確かめる）。固定の鍵と入力で出力のバイト列を固定した試験ベクタつき。**まだどの crate からも使っていない**（`banto-admin-services`・`banto-server` の feature `identity` は段 B2・B3）。ビルドに入る crate は 5 つ増える（conventions §3 の 11 件目）。ADR は `ed25519-dalek` 2 系と書いたが、2 系が引く `curve25519-dalek` 4.1.3 に RUSTSEC-2026-0620 が出ているので 3 系にした（ADR 決定 §2 に「段 B1 での変更」を追記）。CI の rust ジョブ・外部利用 fixture・`verify:architecture`（rule `identity-pure`）に足した。
- docs(adr): ADR-0042（Proposed）を足した。複数のアプリで利用者を共有する部品（Issue #1195 の段 B0）の形: 新しい crate `banto-identity`（Ed25519 の署名つきの証明、`ed25519-dalek`）、発行元への通信はアプリが差し込み TLS は足さない、参加の `AuthState`、監査の `actor_uid`。conventions §3 に 11 件目の例外の予告。コード・公開 API・依存の変更は無い。
- chore(fixtures): v11.7.0 のタグ後の外部利用 fixture の ref を `v11.7.0` に更新し、`@banto/pdf-viewer-svelte`（依存 `pdfjs-dist`）を fixture の依存・import・`vite.config` に足した（ADR-0041 §5）。[11.7.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグの前にリリース準備の PR のブランチで `external-consumer.yml` を走らせ、タグの push でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（`chore/release-v12.0.0` の `cb757478`、`pull_request`）: [run 48934711238](https://github.com/tyaro/banto/actions/runs/48934711238)（success）。今回は main の SHA での `workflow_dispatch` は打っていない。
  - タグの push（`v12.0.0`、main の `4cc88d29aa8f816b74bdc413491c6ff6dd4ac51e`）: [run 48936213476](https://github.com/tyaro/banto/actions/runs/48936213476)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.60.2                          |
    | SvelteKit          | 3.5.2                           |
    | Vite               | 8.4.2                           |
    | vite-plugin-svelte | 7.3.3                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.7.0] - 2026-12-10

**v11.7.0 — 画面の中で PDF を描くオプションのパッケージ `@banto/pdf-viewer-svelte` を足した（#1189）。** 新しいパッケージと Vite のプラグインの追加のみで、既存の公開 API の削除・改名は無いので minor。`@banto/*` で初めて実行時の依存（`pdfjs-dist`）を持つ。派生アプリでの扱いは [docs/downstream-notes.md の v11.7.0](docs/downstream-notes.md#v1170) を見る。

- feat(pdf-viewer): 新しいオプションのパッケージ `@banto/pdf-viewer-svelte` を足した（#1189 PR1、[ADR-0041](docs/adr/0041-pdf-viewer-package.md)）。`PdfViewer` は PDF のバイト列（`ArrayBuffer`）を受け取り、pdf.js で 1 ページずつ canvas に描く（ページ送り、「幅に合わせる」を基準にした倍率の段、`devicePixelRatio`、幅が変わったら描き直し、中身が替わったら前の文書を閉じる、開けないときの知らせ）。読み出しと認証は呼び出し側が持つ。**`@banto/*` で初めて実行時の依存（`pdfjs-dist` 6.5 系、Apache-2.0）を持つ**（conventions §3 の例外。`verify:architecture` の `PACKAGE_DEPENDENCY_ALLOWLIST` に 1 項目）。pdf.js は使うときに読み、worker・CMap・標準フォントの URL は呼び出し側が渡す。テンプレートには配線していない（`/ui-demo` の見本、CSP の下での e2e、レシピは次の PR）。既存のアプリに影響は無い。
- feat(pdf-viewer): `@banto/pdf-viewer-svelte` を `/ui-demo` の見本のカードに配線し、pdf.js の worker・CMap・標準フォントを同じ配信元から配る Vite のプラグイン `pdfjsAssets()`（`@banto/pdf-viewer-svelte/vite`。依存は増えない）と、レシピ [docs/recipes/pdf-viewer.md](docs/recipes/pdf-viewer.md) を足した（#1189 PR2、ADR-0041 §6）。**CSP は変えていない**: `banto-serve` が返す CSP の下の e2e（`e2e/tests/pdf-viewer.spec.ts`）で、描画・ページ送り・拡大・知らせ・フォントを埋め込んでいない日本語の PDF・遅れた応答を捨てることを確かめた。テンプレートから作ったアプリ（`full`）は、ビルドの出力に `pdfjs/<pdfjs-dist の版>/`（約 3.5 MB）が増える。**配る URL には `pdfjs-dist` の版が入る**（`/pdfjs/6.5.438/pdf.worker.min.mjs`）: アプリを更新する前から開いている画面が、新しい版の worker と組み合わさって開けなくなるのを防ぐ。URL はパッケージの `pdfjsAssetUrls(base)` で作る（`PDFJS_VERSION`、プラグイン側の `pdfjsVersion()` も出した）。`pnpm scaffold --preset minimal|standard|display` は見本と一緒に外す（remover `pdfViewer`。見本の PDF は 2 つのファイルだけを消し、`static/ui-demo/` に置いたほかのファイルは残す）。`/ui-demo` の基準画像が変わる。WebView2 とタッチの実機は下流で確かめる。
- chore(fixtures): v11.6.0 のタグ後の外部利用 fixture の ref を `v11.6.0` に更新した。[11.6.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `dbb9b58b`、`workflow_dispatch`）: [run 48535674775](https://github.com/tyaro/banto/actions/runs/48535674775)（success）。
  - タグの push（`v11.7.0`、main の `dbb9b58b048c748cbbe072035d7c1c139dccbf85`）: [run 48536117727](https://github.com/tyaro/banto/actions/runs/48536117727)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。この時点の fixture に `@banto/pdf-viewer-svelte` は無い（後片付けの PR で足した）。
  - 版（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.60.2                          |
    | SvelteKit          | 3.5.2                           |
    | Vite               | 8.4.2                           |
    | vite-plugin-svelte | 7.3.3                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.6.0] - 2026-12-10

**v11.6.0 — `banto-serve backup --out` で、アプリを起動せずにバックアップをファイルへ書き出せる（#1176）。** 公開の API は追加のみ（`BackupService::create_to`・`BackupService::unsupported_on_postgres`・`admin_template_core::offline_backup`）で、削除・改名は無いので minor。あわせて、ログイン不要モードのバックアップのリストアを断るときの案内の修正（#1177）、`serde_json` の勧告の lock 更新、pg_dump の例の docs の修正（#1178）が入る。派生アプリでの扱いは [docs/downstream-notes.md の v11.6.0](docs/downstream-notes.md#v1160) を見る。

- feat(backup): `banto-serve backup --out <path>` を足した（#1176）。アプリを起動・ログインせずに、設定画面のバックアップと同じ中身のファイル（`VACUUM INTO` の写し + 添付）を指定した場所に作る。動いているアプリの DB にも使える。出力先が既にあれば上書きせず、失敗したら何も残さない。migration は適用せず、監査ログに `backup`（`origin`・`actor_kind` は `cli`）を 1 行残す。PostgreSQL は今までどおり明示エラー。公開の API は追加のみ（`BackupService::create_to`・`BackupService::unsupported_on_postgres`・`admin_template_core::offline_backup`）。使い方は [docs/recipes/database-backup.md](docs/recipes/database-backup.md) の「アプリを起動せずにファイルへ書き出す」。
- fix(restore): ログイン不要モードのバックアップを `banto-serve` のリストアが断るときの理由を、取り込みでは使えない `create-admin` の案内から、「バックアップを作った側で先に管理者を作ってログイン必須に切り替え、バックアップを作り直す」へ直した。移す手順は `docs/recipes/database-backup.md` に追記（#1177）
- chore(deps): `serde_json` の勧告（RUSTSEC-2026-0649・0650・0659）と yank 済みの `serde` 1.0.229 を、ロックファイルの更新で解消した（`serde_json` 1.0.154→1.0.157・`serde`／`serde_core`／`serde_derive` 1.0.229→1.0.230）。公開の API の変更は無い。派生アプリは自分の側で `cargo update -p serde_json -p serde` をして `cargo audit` で確かめる。
- chore(fixtures): v11.5.0 のタグ後の外部利用 fixture の ref を `v11.5.0` に更新した。[11.5.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `645bfd73`、`workflow_dispatch`）: [run 48360752428](https://github.com/tyaro/banto/actions/runs/48360752428)（success）。
  - タグの push（`v11.6.0`、main の `645bfd7327403d3f852c1eb8bf6afb607fa8010d`）: [run 48361291169](https://github.com/tyaro/banto/actions/runs/48361291169)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.5.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.5.0] - 2026-12-06

**v11.5.0 — デスクトップ版で、任意の場所のバックアップファイルを取り込める（#1169）。** 公開の API は追加のみ（`BackupService::import_from_bytes`・`backup::MAX_BACKUP_UPLOAD_BYTES`・Tauri コマンド `backups_import`）で、削除・改名は無い。予約ファイル名の照合を大小文字を区別しないものにした（挙動の厳格化）が、機能追加が中心なので minor。派生アプリでの取り込み方と移行の確認点は [docs/downstream-notes.md の v11.5.0](docs/downstream-notes.md#v1150) を見る。

- feat(backup): デスクトップ版で、任意の場所のバックアップファイルを `backups/` へ取り込めるようにした（#1169）。設定 → データに「ファイルから取り込む」を足した。`BackupService::import_from_bytes` が整合性・必須の表・マイグレーション履歴・埋め込み添付を検査してから、非公開の一時ファイル経由で保存する（壊れたものは何も残さず断る）。名前は安全なものだけ残し、それ以外は `imported-YYYYMMDD-HHMMSS.sqlite3`、同名があれば `-2`・`-3` … を付けて上書きしない（ほかのプログラムが置いたファイルも置き換えない。ハードリンクを作れない保存先では、途中のファイルを一覧に出さないため取り込みを断り、手でのコピーを案内する。予約専用の `restore-pending.sqlite3` は大小文字が違っても使わない）。取り込めるのは 256 MB まで（LAN のアップロードと同じ上限 `backup::MAX_BACKUP_UPLOAD_BYTES`）で、超えるものは「フォルダを開く」からの手でのコピーを案内する。取り込んだだけではリストアは予約されない（一覧から行う）。任意の場所への書き出しは作らない方針で、保管は「フォルダを開く」からのコピー（案内を 1 行足した）。**消費側への注意**: 新しい Tauri コマンド `backups_import`、監査の action `import`（resource `backups`）。派生アプリが同じものを `apps/` に作っていれば、上流のものに置き換えられる。`src-tauri/src/lib.rs` の `percent_decode`・`required_header_field` は、添付（M20）の区画の外（直前の「Raw-body commands」の区画）へ移した。`backups_import` が使うため、添付を外す構成でも残す（派生アプリで M20 の区画を手で外している場合は、この 2 つを消さない）。
- chore(fixtures): v11.4.0 のタグ後の外部利用 fixture の ref を `v11.4.0` に更新した。[11.4.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `ff5edd36`、`workflow_dispatch`）: [run 47576575301](https://github.com/tyaro/banto/actions/runs/47576575301)（success）。
  - タグの push（`v11.5.0`、main の `ff5edd3640dcf19311b017725a1e5ea30f79c535`）: [run 47576714813](https://github.com/tyaro/banto/actions/runs/47576714813)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.4.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.4.0] - 2026-12-06

**v11.4.0 — 内蔵バックアップ（SQLite）に添付ファイルが入る（#1162）。** 公開の API は追加のみ（`BackupService::with_attachments_dir`・`apply_pending_restore_at_startup_with_attachments`・`StartupRestoreError`・`banto_server::routes::record_failed_as`、`BackupInfo`・`PendingRestoreInfo` の `attachmentCount` など）で、削除・改名は無い。運用上の挙動が変わる（バックアップのファイルが大きくなる、配線によってはリストアを断る）ので minor。

- docs(backup): 内蔵バックアップに添付ファイルが含まれないことを、設定 → データの説明（`backup.note`）と [docs/recipes/database-backup.md](docs/recipes/database-backup.md) に明記した。PostgreSQL では `pg_dump` と添付フォルダを同じ時点で取る手順を追記（Refs #1162）。
- feat(backup): 内蔵バックアップ（SQLite）に添付ファイルを含める（#1162）。バックアップは今までどおり `.sqlite3` 1 本で、`VACUUM INTO` のスナップショットに表 `banto_backup_attachment_files` を足し、そのスナップショットの `attachments` の行が指す本体とサムネイルを、行の `size_bytes`・`sha256` と照らしながら入れる。実体が無い・合わないときはその回は失敗し、一覧に出ない（一時名で書いてから rename。監査に `backup`・結果 `failed`）。リストアは予約と適用の直前にバックアップ内の行と実体の対応（件数・サイズ・SHA-256）を検査し、起動時に DB と添付フォルダを一緒に差し替える（途中で落ちても次の起動で巻き戻すか仕上げる）。適用前の自動バックアップ（`pre-restore-*`）にも添付が入る。**添付を含まない今までのバックアップも受け付け**、DB だけを戻して添付フォルダには触らない（一覧と予約に「添付を含まない」と出る）。添付フォルダは配線の層が `BackupService::with_attachments_dir`・`apply_pending_restore_at_startup_with_attachments` へ渡す（渡さなければ今までどおり DB だけ。今までの `apply_pending_restore_at_startup` は残る）。**安全側に断る場合**: 添付を 1 件以上含むバックアップは、添付フォルダを渡していない配線では予約も適用も断る（DB だけ戻すと行だけが戻るため）。DB と同じフォルダの直下に自分以外の SQLite ファイル（先頭が `SQLite format 3` のもの。自分の `-wal`・`-shm`・`-journal`・`*.lock` は除く）か、中身を読めないファイルがあるときも断る（同じフォルダの DB は添付フォルダを共有し、id では誰のファイルか見分けられないため。どちらも理由とファイル名を出し、予約は残り、今の DB と添付に触らない）。添付フォルダにある、今の DB の行が指さないもの（行の無い実体、`.import-*.tmp` の残り、ほかの名前のファイル、サブフォルダ）は、断らずに `attachments.pre-restore-<日時>` へ移してリストアを続ける（消さない。移せなければ適用しない）。復旧の印（`restore-in-progress`）は一時ファイルに書いて rename で置き換え、`committed` の印は書き直さない。空・壊れた印は、退避したフォルダがあれば何も消さずに起動を止める。印が残っている間（前回のリストアの後片付けが終わっていない間）は新しい予約を断り、`swapping` の印には適用した予約の識別（サイズと更新時刻）を記録して、後から置かれた別の予約を「DB を入れ替えていない証拠」と読まない。添付を入れ替えた後で元に戻せなかったときは、復旧の印と退避したフォルダを残し、`StartupRestoreError::Unrecovered` を返して `banto-serve`・デスクトップの両方が起動を止める（次の起動が巻き戻す）。`apply_pending_restore_at_startup_with_attachments` の戻り値のエラーは `StartupRestoreError`。`BackupInfo`・`PendingRestoreInfo` に `attachmentCount`、`AppliedRestoreInfo` に `restored_attachment_count`、`banto_server::routes::record_failed_as` を追加。新しい crate は無い（`banto-admin-services` が workspace の `sha2` を使う）。migration も無い。設計は [docs/design/backup-attachments-design.md](docs/design/backup-attachments-design.md)、運用は [docs/recipes/database-backup.md](docs/recipes/database-backup.md)、下流への注意は [docs/downstream-notes.md](docs/downstream-notes.md)。上の注記（#1163 の「添付は含まれない」）は、SQLite についてはこの振る舞いに合わせて書き直した（PostgreSQL の手順はそのまま）。
- chore(fixtures): v11.3.2 のタグ後の外部利用 fixture の ref を `v11.3.2` に更新した。[11.3.2] に「検証した組み合わせ」を追記。

**消費側への注意**: 配線を足さなければ今までどおり DB だけのバックアップで、呼び出しの変更は要らない。ただし添付を使うアプリは、`BackupService` に `with_attachments_dir` を渡し、起動時の適用を `apply_pending_restore_at_startup_with_attachments` に替え、戻り値の `StartupRestoreError` の `must_stop_startup()` が真なら起動を止める（添付を入れ替えた後で元に戻せなかった状態で、次の起動が巻き戻す）。添付を含むバックアップは、添付フォルダを渡さない配線では予約も適用も断る。DB と同じフォルダの直下に別の SQLite ファイルがあるときも断る（置き場所を変える）。バックアップのファイルは添付の合計の分だけ大きくなる。この版より前のバックアップは今までどおり DB だけを戻す。DB の migration は無い。詳しくは [docs/downstream-notes.md](docs/downstream-notes.md) の v11.4.0。

移行の手順（v11.3.2 から）:

1. 依存のタグを `v11.3.2` から `v11.4.0` に上げる（npm と Rust を同じタグに）。
2. 自分で `BackupService` を組み立てているアプリは、添付を使うなら `.with_attachments_dir(<添付フォルダ>)` と、起動時の `apply_pending_restore_at_startup_with_attachments(db_path, manifest, Some(<添付フォルダ>))` に替え、`must_stop_startup()` が真のときは起動を止める。
3. DB と同じフォルダに別の SQLite ファイルを置いていないか、添付フォルダに自前のファイルを置いていないかを確かめる（あれば置き場所を変える）。バックアップの保存先の空き容量と世代の残し方を見直す。
4. コピーしたテンプレートは、下の B のファイルを取り込む。DB は変更なし（下の C）。
5. 戻すときは、依存のタグを `v11.3.2` に戻す。**バイナリの切り戻しと、バックアップからの復旧は分けて考える**: この版で取ったバックアップは旧版でも DB としてはリストアできるが、旧版は埋め込みの添付を展開しないので、添付を使うアプリでは戻した DB と残った添付フォルダが別の時点になりうる（旧版の機能だけでは添付込みの復旧にならない）。上げる前に、アプリを止めて同じ時点の DB ファイルと `attachments` フォルダを一緒にコピーして残しておくか、添付入りのバックアップはこの版（対応版）で DB と添付を一緒に戻してから旧版へ切り戻す。

派生アプリへの影響: 既存の関数の呼び出しはそのまま通る。ただし公開の型に欄が増えたので、ソース互換の例外がある（publishing.md の 1.x 系からの例外による minor）: `BackupInfo`・`PendingRestoreInfo` を構造体リテラルで作っている所は `attachment_count`、`AppliedRestoreInfo` は `restored_attachment_count` を足す。`..` の無い分解パターンも欄を足すか `..` を付ける。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v11.3.2` → `v11.4.0`（npm と Rust を同じタグに）。バックアップの API の追加と、添付が入る挙動。                                                                                                                    |
| B. コピーしたテンプレート        | あり | `core/src/startup.rs`・`core/src/bin/banto-serve.rs`・`src-tauri/src/lib.rs`・`src/lib/banto/backupsAdmin.ts`・設定 → データの画面（`DataSection.svelte`）・メッセージ（`messages/ja.json`・`en.json`）と、テスト。 |
| C. DB・設定・配布資産            | なし | migration の追加は無い。設定キーの追加・変更なし。`tauri.conf.json` は版数のみ。                                                                                                                                    |

### A. 共通パッケージ・クレート

- 対象: `banto-admin-services`（バックアップ・リストア。`sha2` は workspace の既存の依存）、`banto-server`（`routes::record_failed_as`）、`banto-attachments`。ほかは版数のみ。
- 更新: `v11.3.2` → `v11.4.0`（npm と Rust を同じタグに）。
- 追加 API: 上のリード文のとおり。移行注意（ソース互換の破壊）: あり（欄の追加のみ）。`BackupInfo`・`PendingRestoreInfo` の `attachment_count`、`AppliedRestoreInfo` の `restored_attachment_count`。構造体リテラルと `..` の無い分解パターンは欄を足す。既存の関数の呼び出しは変更不要。
- 依存を上げずに留まれるか: できる（`v11.3.2` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- `git diff v11.3.2 -- apps/admin-template` に出るのは、`core/src/startup.rs`（`sqlite_attachments_dir` の追加）、`core/src/bin/banto-serve.rs` と `src-tauri/src/lib.rs`（添付フォルダを渡す配線と、`StartupRestoreError` で起動を止める処理）、`src/lib/banto/backupsAdmin.ts`（`attachmentCount`）、`src/routes/(app)/settings/DataSection.svelte`（「添付を含まない」の表示と、リストア前の確認）、`messages/ja.json`・`en.json`（`backup.note` ほか）、テスト（`core/src/rest/tests.rs`・`core/tests/backup_attachments_sqlite.rs`・`src-tauri/src/tests.rs`）と、版数（`package.json`・`src-tauri/tauri.conf.json`）。依存の範囲の変更は無い。
- 取り込み: 添付を使うアプリは上のファイルを取り込む。`pnpm scaffold` で添付を外したときは `sqlite_attachments_dir` が `None` を返し、バックアップは今までどおり DB だけ。

### C. DB・設定・配布資産

- マイグレーション: **なし**。旧版のバイナリへそのまま戻せる（この版で取ったバックアップを旧版でリストアすると、埋め込みの表が DB に残るだけ）。ただし旧版のリストアは添付を戻さないので、添付込みの復旧は上の移行の手順 5 のとおり、この版で戻してから切り戻すか、上げる前に同じ時点の DB と添付を残しておく。
- 応答の形・設定キー・配布物: バックアップ一覧と予約の応答に `attachmentCount` が増える（`null` は添付を含まない古いバックアップ）。設定キーの追加・変更なし。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `20051314`、`workflow_dispatch`）: [run 47550066112](https://github.com/tyaro/banto/actions/runs/47550066112)（success）。
  - タグの push（`v11.4.0`、main の `20051314c2d68cc9f26033674019635f498edbf5`）: [run 47550309337](https://github.com/tyaro/banto/actions/runs/47550309337)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.3.2 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.3.2] - 2026-12-05

**v11.3.2 — 依存のロックファイルの更新（#1158）。** 公開の API の追加・削除・改名は無い。

- chore(deps): eslint 経由の `cross-spawn`（7.0.6→7.1.2）・`minimatch`（11.0.9→11.0.10）の勧告と、yank 済み・unsound の crate（`sha2` 0.11.2→0.11.3・`rustix` 1.1.4→1.1.6・`pin-project-lite` 0.2.17→0.2.19）を、ロックファイルの更新で解消した（#1158）。あわせて `eslint` 10.16.0・`eslint-config-prettier` 10.1.9・`svelte-check` 4.7.9・`@lucide/svelte` 1.88.0 に範囲を上げた。公開の API の変更は無い。
- chore(fixtures): v11.3.1 のタグ後の外部利用 fixture の ref を `v11.3.1` に更新した。[11.3.1] に「検証した組み合わせ」を追記。

**消費側への注意**: 公開の API と DB の追従は不要。依存のタグを上げるだけでよい。この版は、banto 自身のロックファイルで、eslint 経由の `cross-spawn`・`minimatch` の勧告と、yank 済み・unsound の crate を解消した。派生アプリが解決する依存は、派生アプリ自身のマニフェストとロックファイルで決まるので、タグを上げても派生アプリの `pnpm audit`・`cargo audit` の警告は消えない。上流のロックファイルを丸ごと写すのではなく、自分の側で該当する依存を更新してロックファイルを解決し直し（例: `eslint` を直接の依存に持つなら 10.16.0 以上に上げる、`cargo update -p sha2 -p rustix -p pin-project-lite`）、`pnpm audit`・`cargo audit` で対象の警告が消えたことを確かめる（移行の手順の 3）。

移行の手順（v11.3.1 から）:

1. 依存のタグを `v11.3.1` から `v11.3.2` に上げる（npm と Rust を同じタグに）。
2. コピーしたテンプレートは、`package.json` の依存の範囲だけ取り込む（下の B）。DB は変更なし（下の C）。
3. 依存の警告を消したいときは、自分の側で該当する依存を更新してロックファイルを解決し直し、`pnpm audit`・`cargo audit` で確かめる（上の「消費側への注意」）。
4. 戻すときは、依存のタグを `v11.3.1` に戻すだけでよい。

派生アプリへの影響: 型エラーになる変更は無い。

| 経路                             | 影響 | 内容                                                                                                                                |
| -------------------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v11.3.1` → `v11.3.2`（npm と Rust を同じタグに）。版数と、ロックファイルの更新のみ。                                               |
| B. コピーしたテンプレート        | あり | `apps/admin-template/package.json` の依存の範囲（`@lucide/svelte`・`svelte-check`）と版数。`src-tauri/tauri.conf.json` は版数のみ。 |
| C. DB・設定・配布資産            | なし | migration の追加は無い。設定キーの追加・変更なし。`tauri.conf.json` は版数のみ。                                                    |

### A. 共通パッケージ・クレート

- 対象: 全パッケージ・クレートが版数のみ。`package.json` の開発用の依存の範囲（`eslint`・`eslint-config-prettier`・`svelte-check`）と、`Cargo.lock`・`pnpm-lock.yaml` を更新した。
- 更新: `v11.3.1` → `v11.3.2`（npm と Rust を同じタグに）。
- 追加 API: なし。移行注意（ソース互換の破壊）: なし。
- 依存を上げずに留まれるか: できる（`v11.3.1` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- `git diff v11.3.1 -- apps/admin-template` に出るのは、`package.json` の依存の範囲（`@lucide/svelte` `^1.81.0` → `^1.88.0`、`svelte-check` `^4.7.8` → `^4.7.9`）と版数、`src-tauri/tauri.conf.json` の版数。ソースの取り込みは無い。`eslint`・`eslint-config-prettier` の範囲はルートの `package.json` のみ（テンプレートには無い）。

### C. DB・設定・配布資産

- マイグレーション: **なし**。旧版のバイナリへそのまま戻せる。
- 応答の形・設定キー・配布物: 変更なし。`tauri.conf.json` は版数のみ。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `d926fa59`、`workflow_dispatch`）: [run 47509285165](https://github.com/tyaro/banto/actions/runs/47509285165)（success）。
  - タグの push（`v11.3.2`、main の `d926fa59d5b67551981fde7a799bf384af83350a`）: [run 47509502070](https://github.com/tyaro/banto/actions/runs/47509502070)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.3.1 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.3.1] - 2026-12-05

**v11.3.1 — `@banto/ui` の `watchAnchoredPopover` の修正（#1153）と、e2e の道具の修正（#1152）。** 公開の API の追加・削除・改名は無い。

- fix(e2e): `serveOnTauriOrigin` が、テスト本体の終了後に残った `/favicon.svg` の要求で `route.fulfill: Fetch response has been disposed` を投げ、通ったテストが赤になる件を直した（#1152）。`/favicon.svg` に限りこの例外を握りつぶし、ほかの要求では投げ直す。テストの道具のみの変更。
- fix(ui): `watchAnchoredPopover` が、`<input>`／`<textarea>` 自身の中身のスクロール（欄より長い値）を親のスクロールと見なして閉じていたのを直した。長い値の入った狭い入力欄からキーボードでピッカーを開くと、開いた直後に閉じていた（#1153）。入力欄自身のスクロールではもう閉じない。
- chore(fixtures): v11.3.0 のタグ後の外部利用 fixture の ref を `v11.3.0` に更新した。[11.3.0] に「検証した組み合わせ」を追記。

**消費側への注意**: 追従作業は不要。依存のタグを上げるだけでよい。既存の挙動の修正で、入力欄自身のスクロールではポップオーバーが閉じなくなる。

移行の手順（v11.3.0 から）:

1. 依存のタグを `v11.3.0` から `v11.3.1` に上げる（npm と Rust を同じタグに）。
2. コピーしたテンプレートは変更なし（下の B）、DB も変更なし（下の C）。
3. 戻すときは、依存のタグを `v11.3.0` に戻すだけでよい。

派生アプリへの影響: 型エラーになる変更は無い。

| 経路                             | 影響 | 内容                                                                                                         |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v11.3.0` → `v11.3.1`（npm と Rust を同じタグに）。`@banto/ui` の `watchAnchoredPopover` の修正。            |
| B. コピーしたテンプレート        | なし | 差分は `apps/admin-template` の `package.json`・`src-tauri/tauri.conf.json` の版数のみ。取り込むソースなし。 |
| C. DB・設定・配布資産            | なし | migration の追加は無い。設定キーの追加・変更なし。`tauri.conf.json` は版数のみ。                             |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`（`watchAnchoredPopover`）。ほかのパッケージ・クレートは版数のみ。
- 更新: `v11.3.0` → `v11.3.1`（npm と Rust を同じタグに）。
- 追加 API: なし。移行注意（ソース互換の破壊）: なし。
- 依存を上げずに留まれるか: できる（`v11.3.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- `git diff --stat v11.3.0 v11.3.1 -- apps/admin-template` に出るのは `package.json`・`src-tauri/tauri.conf.json` の版数だけ。取り込むソースなし。

### C. DB・設定・配布資産

- マイグレーション: **なし**。旧版のバイナリへそのまま戻せる。
- 応答の形・設定キー・配布物: 変更なし。`tauri.conf.json` は版数のみ。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `eac059a0`、`workflow_dispatch`）: [run 47464713019](https://github.com/tyaro/banto/actions/runs/47464713019)（success）。
  - タグの push（`v11.3.1`、main の `eac059a045dd7a7a9d8997af354403e9705a568c`）: [run 47464974683](https://github.com/tyaro/banto/actions/runs/47464974683)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.3.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.3.0] - 2026-12-04

**v11.3.0 — 後方互換の機能追加と、1 つの運用上の挙動変更。** `banto-attachments` の `detect_mime` が、先頭が `%PDF-` の本体を `application/pdf` と判定するようになった（#1144。これまでは `application/octet-stream`）。あわせて admin-template の `attachmentsAdmin.ts` に公開関数 `getAttachmentBlob(meta)` を足した。**minor** の根拠は次のとおり: 公開 API（`crates/*/src` の `pub`、`packages/*/src/index.ts` の export）の削除・改名は無く、migration なし。DB の変換は無いので、旧版（`v11.2.0`）のバイナリで同じ DB をそのまま開ける。ただし、新しい PDF のアップロードの mime が `application/octet-stream` から `application/pdf` に変わる。既存の行は移行しないので変わらない。[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)の「2.x 以降の運用上の挙動変更」として、下の消費側への注意に明記して minor と判断した（オーナー判断）。下流の派生アプリからの要請 #1144 の対応がこの版に入った。

**消費側への注意**:

1. **mime が `application/octet-stream` であることを前提に「一般のファイル」と扱うコード**（アイコンの出し分けなど）は、`application/pdf` も扱うよう見直す（#1144）。
2. **既存の行の mime は変わらない**。v11.3.0 より前にアップロードした PDF は `application/octet-stream` のまま（移行しない）。拡張子での判定を残すならそのため。
3. ダウンロードは引き続き `Content-Disposition: attachment`。PDF はサムネイルの対象外。
4. admin-template を取り込んだアプリは `getAttachmentBlob(meta)` を使える。CSP の `connect-src 'self'` が `blob:` の fetch を拒むため、`getDownloadUrl` の結果を pdf.js などに読ませることはできない。型付きの Blob はこちらで渡す。

移行の手順（v11.2.0 から）:

1. 依存のタグを `v11.2.0` から `v11.3.0` に上げる（npm と Rust を同じタグに）。
2. コピーしたテンプレートを追従しているアプリは、下の B の一覧のファイルを取り込む。
3. DB・設定は変更なし（migration なし）。戻すときは、依存のタグを `v11.2.0` に戻すだけでよい（DB はそのまま旧版で開ける。v11.3.0 の間に登録した PDF も旧版から取得できる。ただし登録済みの行の mime は `application/pdf` のまま戻らず、旧版のダウンロードも保存済みの mime を `Content-Type` に使うので、`application/octet-stream` を前提にした下流のコードは戻した後も注意）。テンプレートの `getAttachmentBlob` を使うコードを入れたアプリは、そのコードも一緒に戻す。

派生アプリへの影響:

| 経路                             | 影響                 | 内容                                                                         |
| -------------------------------- | -------------------- | ---------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり（挙動）         | `v11.2.0` → `v11.3.0`。API の削除・改名は無い。新しい PDF の mime が変わる。 |
| B. コピーしたテンプレート        | あり（取り込むとき） | `attachmentsAdmin.ts` の `getAttachmentBlob`（#1144）。                      |
| C. DB・設定・配布資産            | なし                 | migration なし。既存の行の mime は変わらない。                               |

### A. 共通パッケージ・クレート

- 対象: `banto-attachments`（`detect_mime` の判定）。ほかのパッケージとクレートは版数のみ。
- 更新: `v11.2.0` → `v11.3.0`（npm と Rust を同じタグに）。
- 依存を上げずに留まれるか: できる（`v11.2.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

取り込むファイル:

- `apps/admin-template/src/lib/banto/attachmentsAdmin.ts`（#1144。`getAttachmentBlob`）

### C. DB・設定・配布資産

- マイグレーション: 追加なし（migration なし）。設定キー: 追加なし。capability・CSP: 変更なし。配布物: 変更なし。
- 配布物に影響しないもの: 外部利用 fixture の ref 更新。

### 変更の一覧

- feat(attachments): `detect_mime` が先頭 `%PDF-` の本体を `application/pdf` と判定する（#1144）。クライアント申告は引き続き使わない。サムネイル対象外・ダウンロードは `attachment` のまま・既存の行の mime は移行しない（新規アップロードから効く）。あわせて admin-template の `attachmentsAdmin.ts` に公開関数 `getAttachmentBlob(meta)`（型付き Blob を返す。CSP の `connect-src 'self'` が `blob:` の fetch を拒むため、`getDownloadUrl` の結果を pdf.js などに読ませられない代わり）を足し、`getDownloadUrl` はそれを使う形にした。

- chore(fixtures): v11.2.0 のタグ後の外部利用 fixture の ref を `v11.2.0` に更新した。[11.2.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `7976835c`、`workflow_dispatch`）: [run 47367642452](https://github.com/tyaro/banto/actions/runs/47367642452)（success）。
  - タグの push（`v11.3.0`、main の `7976835ca5d5869034259a3f1484c5b56ccbb594`）: [run 47368146362](https://github.com/tyaro/banto/actions/runs/47368146362)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.2.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.2.0] - 2026-12-04

**v11.2.0 — 後方互換の機能追加。** テンプレートの添付の配線に、添付のフックへ渡す `AttachmentCaller` へのセッションの権限キー `permissions`（#1140）と、削除の後に親の側を片付けるフック `after_attachment_delete`・削除の入口 `delete_attachment`（#1141）を足し、`banto-server` に公開関数 `routes::recheck_role_at_least_with_permissions` を足した。あわせて `--preset display` の後の `src-tauri` の clippy の警告（#1137）と不安定な試験（#1138）を直した。**minor** の根拠は次のとおり: `git diff -U0 v11.1.0 origin/main -- 'crates/*/src'` の `^-\s*pub` は 0 件、`packages/*/src/index.ts` の export の削除は 0 件、migration なし。DB の変換は無いので、旧版（`v11.1.0`）のバイナリで同じ DB を開ける。ただし、テンプレートを取り込んだアプリをソースから戻すときは、テンプレートの変更と依存のタグを一緒に戻す（テンプレートを v11.2.0 のまま依存だけ `v11.1.0` にすると、`recheck_role_at_least_with_permissions` が無くてビルドできない）。また `AttachmentCaller` に欄 `permissions` が増えたので、構造体リテラルで作っている派生アプリにはソース互換の破壊になる。[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)の「フィールド追加…消費側への注意を明記して minor」に当たるとして、下の消費側への注意に明記して minor と判断した（オーナー判断）。挙動の変化は、Tauri の添付の 5 コマンドが、セッションの照合の間にスロットが付け替わったとき `Unauthorized`（`require_permission` と同じ）で終えること。下流の派生アプリからの要請 #1140・#1141 の対応がこの版に入った。

**消費側への注意**:

1. **`AttachmentCaller { … }` を構造体リテラルで作っている派生アプリ**（#1140。試験の定数など）は、欄 `permissions` を足す（権限キーを使わなければ `&SessionPermissions::none()` 相当）。自前で `AttachmentCaller` に権限の欄を足していたアプリは、その欄とハンドラ・コマンドの受け渡しを外して `caller.permissions` に置き換えられる。
2. **経路から `state.attachments.delete(..)`（`AttachmentsService::delete`）を直接呼んでいるアプリ**（#1141）は、`attachment_wiring::delete_attachment` に差し替える（`pnpm verify:architecture` の `attachment-guard` で落ちる）。両経路に手で足していた削除後の「添付 id を持つ親の側の行を消す」後始末は、フック `after_attachment_delete` へ移せる（ベストエフォートで、完了や再試行は保証しない）。
3. **Tauri の添付の 5 コマンド**は、照合の間にセッションのスロットが付け替わったとき（ログアウト・別ユーザーのログインと同時）`Unauthorized` で終える（#1140。`require_permission` と同じ）。
4. **下流の派生アプリからの要請 #1140・#1141** の対応がこの版に入った（上の 1・2）。

移行の手順（v11.1.0 から）:

1. 依存のタグを `v11.1.0` から `v11.2.0` に上げる（npm と Rust を同じタグに）。
2. コピーしたテンプレートを追従しているアプリは、下の B の一覧のファイルを取り込む（上の 1・2）。
3. DB・設定は変更なし。

派生アプリへの影響:

| 経路                             | 影響                 | 内容                                                                                                         |
| -------------------------------- | -------------------- | ------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり（追加）         | `v11.1.0` → `v11.2.0`。API の削除・改名は無い。追加: `routes::recheck_role_at_least_with_permissions`。      |
| B. コピーしたテンプレート        | あり（取り込むとき） | 添付の `AttachmentCaller` の `permissions`（#1140）・削除のフック（#1141）・clippy（#1137）・試験（#1138）。 |
| C. DB・設定・配布資産            | なし                 | migration なし。                                                                                             |

### A. 共通パッケージ・クレート

- 対象: `banto-server`（公開関数の追加）。ほかのパッケージとクレートは版数のみ。
- 更新: `v11.1.0` → `v11.2.0`（npm と Rust を同じタグに）。
- 依存を上げずに留まれるか: できる（`v11.1.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

取り込むファイル（`git diff --stat v11.1.0 HEAD -- apps/admin-template/src apps/admin-template/core apps/admin-template/src-tauri scripts` で洗った）:

- `apps/admin-template/core/src/attachment_wiring.rs`・`rest/attachments.rs`（#1140・#1141。`AttachmentCaller` の `permissions`、`after_attachment_delete`・`delete_attachment`）
- `apps/admin-template/src-tauri/src/lib.rs`・`tests.rs`（#1140・#1141・#1137。`require_role_with_permissions`）、`instance_guard.rs`（#1138）
- `scripts/scaffold.mjs`・`scaffold.test.mjs`（#1137）、`verify-architecture.mjs`・`lib/attachment-caller.mjs`・`attachment-caller.test.mjs`（#1140・#1141。`attachment-guard` の検査を足す）
- レシピ `docs/recipes/add-attachment-target.md`（権限キーで判定するフックの書き方）

### C. DB・設定・配布資産

- マイグレーション: 追加なし（migration なし）。設定キー: 追加なし。capability・CSP: 変更なし。配布物: 変更なし。
- 配布物に影響しないもの: 外部利用 fixture の ref 更新。

### 変更の一覧

- feat(admin-template): 添付を削除した後に親の側を片付けるフック `attachment_wiring::after_attachment_delete(parents, meta)` を足した（#1141）。テンプレートは何もしない。フックはメタデータの削除が成功し処理がそこまで到達したときに呼ばれるベストエフォートで、ファイルの削除・親の側の後始末の完了や再試行は保証しない（参照の整合性が必須のアプリはフックだけに任せない）。削除は `attachment_wiring::delete_attachment`（`AttachmentsService::delete` → 監査の detail → フック）に 1 つにまとめ、REST の `attachments_delete` と Tauri の `attachments_delete_body` の両方がそれを通る。`attachment-guard` は経路から `AttachmentsService::delete` を直接呼ぶことを落とす。派生アプリが両経路に手で足していた「添付 id を持つ親の側の行を消す」後始末は、フックへ移せる（経路側の `state.attachments.delete(..)` の直接呼びは検査で落ちるので `delete_attachment` に差し替える）。親の削除でまとめて消す `sweep_item_attachments` / `sweep_items_attachments` では呼ばれない。

- feat(admin-template): 添付のフック（`authorize_attachment_upload` / `_read` / `_delete`）に渡す `attachment_wiring::AttachmentCaller` に、経路が認可したセッションの権限キー `permissions: &SessionPermissions` を足した（#1140）。親のレコードの可否を権限キーで決めるリソースでも、フックだけを書き換えれば親のサービスと同じ判定ができる（今までは両経路のガードの呼び出し 10 か所に手が要った）。権限キーはロールと同じ 1 回の認可で読んだものを渡す: REST は `require_auth` が載せた `SessionPermissions`（無ければ権限なし）、upload は本文を待った後の照合し直しで読み直したもの（`banto-server` に `routes::recheck_role_at_least_with_permissions` を追加。`recheck_role_at_least` と同じ判定で、セッションと権限を 1 回の認可 `authenticate_with_permissions` で返す）、Tauri は新しいガード `require_role_with_permissions`（`require_role` と同じ床と `denied` の記録で、`authorized_session` の 1 回の認可から呼んだ人と権限を返す。`require_role` の後で権限を読み直すと、その間のログアウト・別ユーザーのログインで別のセッションの権限と組になるため）。テンプレートのフックは常に許可のままで、挙動は変わらない。`pnpm verify:architecture` の `attachment-guard` は、`AttachmentCaller { … }` を各経路の `fn attachment_caller` 1 つだけが作ることも見る（判定は `scripts/lib/attachment-caller.mjs`、テストあり）。**消費側への注意**: テンプレートを取り込む派生アプリで `AttachmentCaller { … }` を自分で作っている所（試験の定数など）は、欄 `permissions` を足す（権限キーを使わなければ `&SessionPermissions::none()` 相当）。自前で `AttachmentCaller` に権限の欄を足していたアプリは、その欄と、ハンドラ・コマンドに足した受け渡しを外して `caller.permissions` に置き換えられる。添付のコマンドは、セッションの照合の間にスロットが付け替わったとき（ログアウト・別ユーザーのログインと同時）、`require_permission` と同じく未認証で終える。レシピ `docs/recipes/add-attachment-target.md` に、権限キーで判定するフックの書き方と、`validate_attachment_parent` 用に実在確認の読み取りを別に持つ書き方を足した。

- fix(scaffold): `--preset display`（items を外す）の後の `apps/admin-template/src-tauri` で `cargo clippy -- -D warnings` が落ちる件を直した（#1137）。`lib.rs` の `ListResult` の import を scaffold が外し、`AppState.exports_dir`（欄・setup の作成・構築リテラル・tests.rs の 2 か所）を `[scaffold:items]` の区画へ移した。素のテンプレートの挙動は変わらない。

- test(admin-template): `instance_guard` の試験 `held_key_that_never_gets_a_window_is_no_answer` が負荷時に落ちる不安定さを直した（#1138）。後半の問い合わせの待ちが 60ms で、1 回目の問い合わせが遅いと 1 回だけで締め切りを過ぎ、「2 回以上聞いた」の確認が落ちた。待ちを 1 秒にした。本体のコードは変えない。

- test(scaffold): `--preset display` の後に items 専用の import・欄（`ListResult`・`exports_dir`）が items 区画の外に残らないことを静的に固定した（#1137）

- chore(fixtures): v11.1.0 のタグ後の外部利用 fixture の ref を `v11.1.0` に更新した。[11.1.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `7a98d282`、`workflow_dispatch`）: [run 47344777284](https://github.com/tyaro/banto/actions/runs/47344777284)（success）。
  - タグの push（`v11.2.0`、main の `7a98d2821ecec51d1c8f78f1e940482ce114161c`）: [run 47345219463](https://github.com/tyaro/banto/actions/runs/47345219463)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.1.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.1.0] - 2026-12-04

**v11.1.0 — 後方互換の機能追加と修正。** `@banto/admin-core`・`banto-tauri-panel` にパネルの窓へログインのセッションを渡す口（`sharePanelSession`・`createPanelSessionAuthProvider`・plugin `open` の任意の引数 `fragment`、#1128）、`@banto/dock-svelte` にパネルの caps `popOut`（#1127）を足し、`banto-tauri-panel` の窓の登録順（#1122）と `@banto/theme` の既定のフォントスタック（#1130）、テンプレートの添付の認可（#1129）・リネーム（#1123・#1124）を直した。いずれも足すか直すだけで、**minor** の根拠は次のとおり: `crates/*/src` の `pub` の削除は 0 件、`packages/*/src/index.ts` の export の削除は 0 件、migration なし。旧版（`v11.0.0`）へそのまま戻せる。ただし #1122 は `Builder::on_window_created` を使うアプリには観測できる挙動の変更（準備中の窓の id が `list` に載る・準備中の同じ id の `open` が `Err`）を含む。hook なしの構成では変わらず、hook の利用者にも API の削除・改名は無いので、この範囲の挙動変更を許容する前提で minor と判断した（オーナー判断）。下流 banto-industrial の要請 #1122・#1127・#1128 の対応がこの版に入った。

**消費側への注意**:

1. **#1129 のテンプレートを取り込む派生アプリ**は、`Services { … }` を作る箇所（`banto-serve.rs`・`src-tauri/src/lib.rs`・`rest/tests.rs`）に欄 `resources` を足す。添付先を足したアプリは、`attachment_wiring` の 3 つのフック（`authorize_attachment_upload`・`authorize_attachment_read`・`authorize_attachment_delete`）を書き換える（テンプレートのままなら常に許可で、動きは変わらない）。
2. **visual の基準画像**は、既定のフォントスタックの変更（#1130）で変わりうる。更新して差分を確かめる。
3. **`banto-tauri-panel` の `Builder::on_window_created` を使うアプリ**（#1122）は、`list` に id が載ったことを「準備完了」とみなさない（hook と `navigate` の実行中の窓も載る）。準備中の同じ id への `open` は `Err`（`panel <id> is still opening`）になる。hook を使わない構成では動きは変わらない。
4. **下流 banto-industrial の要請 #1122・#1127・#1128** の対応がこの版に入った（依存のタグを上げるだけで、hook なしの構成の既定の動きは変わらない。#1122 の hook の利用者は上の 3）。

移行の手順（v11.0.0 から）:

1. 依存のタグを `v11.0.0` から `v11.1.0` に上げる（npm と Rust を同じタグに）。
2. コピーしたテンプレートを追従しているアプリは、下の B の一覧のファイルを取り込む（`resources` の追加は上の 1）。
3. DB・設定は変更なし。

派生アプリへの影響:

| 経路                             | 影響                 | 内容                                                                                                                                                 |
| -------------------------------- | -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり（追加・修正）   | `v11.0.0` → `v11.1.0`。API の削除・改名は無い。追加: `sharePanelSession`・`createPanelSessionAuthProvider`・`open` の `fragment`・caps の `popOut`。 |
| B. コピーしたテンプレート        | あり（取り込むとき） | 添付の認可（#1129）・パネルのセッション（#1128）・フォントスタック（#1130）・リネーム（#1123・#1124）。                                              |
| C. DB・設定・配布資産            | なし                 | migration なし。                                                                                                                                     |

### A. 共通パッケージ・クレート

- 対象: `@banto/admin-core`・`@banto/dock-svelte`・`@banto/theme`・`banto-tauri-panel`。ほかのパッケージとクレートは版数のみ。
- 更新: `v11.0.0` → `v11.1.0`（npm と Rust を同じタグに）。
- 依存を上げずに留まれるか: できる（`v11.0.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

取り込むファイル（`git diff --stat v11.0.0 HEAD -- apps/admin-template/src apps/admin-template/core apps/admin-template/src-tauri scripts` で洗った）:

- `apps/admin-template/core/src/attachment_wiring.rs`・`rest/attachments.rs`・`rest/mod.rs`・`rest/tests.rs`・`bin/banto-serve.rs`（#1129。`Services` に `resources` が増える）
- `apps/admin-template/src-tauri/src/lib.rs`・`tests.rs`（#1129）
- `apps/admin-template/src/lib/components/Header.svelte`・`Sidebar.svelte`（#1123。`loginBrand.name` を表示）
- `apps/admin-template/src/lib/themeLab.ts`（#1130）
- `apps/admin-template/src/routes/panel/[id]/+page.svelte`・`sessionData.ts`・`sessionData.test.ts`（#1128）
- `scripts/rename.mjs`・`rename.test.mjs`・`lib/template-edit.mjs`（#1123・#1124）、`scripts/scaffold.mjs`・`verify-architecture.mjs`（#1129。`attachment-guard` を追加）

### C. DB・設定・配布資産

- マイグレーション: 追加なし（migration なし）。設定キー: 追加なし。capability・CSP: 変更なし。配布物: 変更なし。
- 配布物に影響しないもの: 外部利用 fixture の ref 更新。

### 変更の一覧

- feat(admin-core, banto-tauri-panel): パネルの窓へログインのセッションを渡す口を足した（足すだけ。**既定では何もしない**。#1128）。`banto-tauri-panel` が HTTP の origin に開くパネルの窓（`url_on_main_origin`。IPC が無く、`sessionStorage` も窓ごと）は、メインの窓のトークンが届かず常に「ログインが必要」になっていた。メインの窓で `sharePanelSession({ authProvider, sessionController })` を呼んで結果を `createPanelPopOut` の `session` に渡し、パネルの窓で `createPanelSessionAuthProvider({ panelId, ticket: panelSessionTicketFromFragment(location.hash) })` を使うと、同じ origin の `BroadcastChannel` でセッションを渡す。**答えるのは、そのパネルの窓を開いた文書だけ**: pop-out のたびに、その窓のための切符（128 bit の乱数。認証情報ではない）を出し、plugin の `open` の新しい引数 `fragment`（任意。英数字・`-`・`_`・`.`・`=`、128 字まで。作る窓の URL の fragment に載せる）で渡す。メインの窓は自分が出した（パネルの id、切符）の組にだけ答え、パネルは自分の切符が載った答えだけを受け取る。手で開いた `/panel/{id}`・切符の無い窓・ほかの窓が開いたパネルには何も渡らない。**パネルは乗り換えない**: 同じブラウザにほかのログイン済みのタブ・窓（別のアカウントでも）があっても、そのセッションでは表示しない。開いた窓がログアウトした・閉じた・黙った（15 秒）ら「ログインが必要」になり、その窓がログインし直すまで戻らない（ログインし直せば、別の利用者でも、そのセッションを受け取る）。パネルの窓はトークンをメモリだけに持ち（web storage を読まず・書かない）、受け取ったトークンを自分でサーバーに確かめる。応答が無ければ 1.5 秒で「ログインが必要」に落ちる。`ticketStorage`（メインの窓の `sessionStorage`）を渡すと、メインの窓の再読み込みの後も、開いているパネルの窓へ答える。**前提: その origin のすべてのページがアプリ自身のもの**（`BroadcastChannel` は同じ origin のすべての文書に届く。同じ origin にほかのアプリを置く配信では使わない）。**admin-template は配線していない**（`lib/banto/setup.ts` は変わらない）: Tauri 版のパネルの窓は IPC でセッションを共有し、ブラウザには pop-out が無いので、使う場面が無い。使うのは HTTP の provider で動くデスクトップのシェル（下流の Hub の形）で、手順は [docs/recipes/panel-windows.md](docs/recipes/panel-windows.md)。テンプレートのパネルの画面（`routes/panel/[id]`）は、最初の確認の後もセッションに従う（メインのログアウトで「ログインが必要」になり、ログインし直すと戻る。Tauri の窓は、その窓の controller がセッションを確かめ直したときに従う）。そのとき**データはセッションの世代（`generation`）ごとに作り直す**（`sessionData.ts`）: 別の利用者でログインし直しても、前の利用者の行を描かない。設計は [docs/design/panel-session-design.md](docs/design/panel-session-design.md)。`session` を渡して切符を作れないとき（`admit` が `undefined`）は、`open` を呼ばず `onError` で失敗にする（切符の無い窓が「ログインが必要」のまま開くのを防ぐ）。実機（Windows の Tauri・WebView2）で、窓をまたぐ `BroadcastChannel` の到達と `fragment` の受け渡しを確かめた（#757 に記録）。

- feat(admin-template): パネルの画面 `routes/panel/[id]/+page.svelte` が、最初の確認の後もセッションに従い、データをセッションの世代（`generation`）ごとに作り直すようにした（#1128。`sessionData.ts` を新設、`sessionData.test.ts` を追加）。別の利用者でログインし直しても前の利用者の行を描かない。`lib/banto/setup.ts` は変わらない（admin-template は `sharePanelSession` を配線しない）。

- feat(dock-svelte): パネルの caps に `popOut?: boolean` を足した（下流 banto-industrial の Hub の要請 #1127。追加のみで、既定は `true`＝今までどおり ⧉ は `undock` に従う）。`false` にすると、`onPopOut` を渡していても、そのパネルの pop-out ボタン（⧉）だけを出さない（`DockedTree` の単独パネル・タブ、`DockWindow`）。`undock` は変えないので、画面の中で浮かせることは止まらない。`arrange: false` では他の caps と同じく `false`。見た目は変わらない。

- fix(banto-tauri-panel): `Builder::on_window_created` を使う `open` が、窓を hook と `navigate` の前に登録するようにした（今までは `navigate` の後）。最初の読み込みが断られた・失敗したときにアプリが窓を `destroy` しても、`Destroyed` が登録より先に処理されて、無くなった窓の id が `list` に残る（`banto://panel-closed` も出ない）ことがなくなる。hook か `navigate` が `Err` のときは、今までどおり窓を壊して `open` が `Err` を返し、`panel-closed` は出さない（登録を外してから壊す）。hook と `navigate` が済むまでの窓は「準備中」で、その間に同じ id の `open` がもう 1 件来たら `Err`（`panel <id> is still opening`）を返す（準備中の窓を見せて `Ok` を返すと、最初の `open` が失敗して窓が通知なしに壊れたとき、成功を受けたのに窓が無いことになるため。待たない）。`list` は準備中の窓の id も返す。登録は `open` 1 回ごとの世代で見分けるので、hook の実行中にアプリが窓を `destroy` して同じ id がもう一度 `open` されても、最初の `open` の失敗・成功が新しい窓の登録を外したり、早すぎる準備済みにしたりしない。API の変更はない（下流 banto-industrial の要請、#1122）。

- fix(theme): 既定の `--banto-font-family` に Windows・Linux の日本語フォント（`'Yu Gothic UI'`・`'Meiryo'`・`'Noto Sans CJK JP'`・`'IPAPGothic'`）を足した。漢字が中国語の字形になる環境があったため（#1130）。見た目の基準画像（visual）はフォントの違いで変わりうる。

- fix(admin-template): `themeLab.ts` の `DEFAULT_FONT_STACK` を、`@banto/theme` の既定の `--banto-font-family`（#1130）と同じ値に揃えた。取り込むとテーマラボの既定のフォントが theme と一致する。

- fix(admin-template): 添付の upload・読み取り（一覧・本体・縮小画像）・削除を、呼んだ人と親のレコードで判定できるようにした（#1129）。今までは upload だけが親を検証し（`attachment_wiring::validate_attachment_parent`。ただし実在確認だけで、呼んだ人は見ない）、読み取りはログインだけ、削除は `editor` 以上というロールの床だけだった。添付の id は連番なので、レコード単位の閲覧制限を持つリソースを添付先に足した派生アプリでは、見えないはずのレコードの添付を id の総当たりで取れ、`editor` なら編集できないはずのレコードにもファイルを付けられた。`attachment_wiring` に 3 つのフック `authorize_attachment_upload`・`authorize_attachment_read`・`authorize_attachment_delete` を置き、REST の 5 つの口（`POST /api/attachments`・`POST /api/attachments/list`・`GET …/{id}/download`・`GET …/{id}/thumbnail`・`DELETE /api/attachments/{id}`）と Tauri の 5 つのコマンド（`attachments_upload`・`attachments_list`・`attachments_read_body`・`attachments_read_thumbnail`・`attachments_delete`）は、同じモジュールのガード（`uploadable_attachment_parent`・`list_attachments`・`read_attachment_body`・`read_attachment_thumbnail`・`deletable_attachment`）を通る。upload のガードは、親の実在確認（`validate_attachment_parent`）の後にフックを呼び、どちらもファイルの書き込みと成功の監査より前に済む。id 指定の口は、保存してあるメタから親を引いて判定する。拒否の答えは存在の有無を漏らさない形にした: 一覧は空、本体・縮小画像・削除は存在しない id と同じ 404（`NotFound`）、upload は存在しない親と同じ 404（`NotFound`）。upload と削除の拒否は両経路とも監査ログに `denied` を 1 行残す（detail は、削除が `{ attachmentId, reason: "parent" }`、upload が `{ resource, resourceId, reason: "parent" }`）。**テンプレートの 3 つのフックは常に許可を返すので、テンプレートのままの動きは変わらない**（`items` は全員が見られ、`editor` なら誰でも編集できる）。添付先を増やした派生アプリは、この 3 つのフックを書き換える。手順は新しいレシピ [docs/recipes/add-attachment-target.md](docs/recipes/add-attachment-target.md)、規約は conventions §1。`pnpm verify:architecture` に `attachment-guard`（両経路が `AttachmentsService` の読み取りを直接呼ばず、`upload` の前に `uploadable_attachment_parent` を、`delete` の前に `deletable_attachment` を呼ぶこと）を足した。テンプレート（B）の形の変更: (1) `validate_attachment_parent` と `attachment_delete_audit_detail` の第 1 引数が `&ItemsService` から `&AttachmentParents`（親を調べるサービスの束。`items` と `AppResources`）になった。(2) `rest::Services` に欄 `resources: AppResources` が増えた（`resources_router` に渡すのと同じ値。`pnpm banto add resource` で足したリソースを親の判定から読むため）。取り込む派生アプリは、`Services { … }` を作る箇所（`banto-serve.rs`・`src-tauri/src/lib.rs`・`rest/tests.rs`）に `resources` を足す。以後、判定に要るサービスが増えても `Services`・`AppState` の呼び出し箇所は変わらない（`AttachmentParents` を作る 2 か所だけ）。(3) upload の口は `validate_attachment_parent` を直接呼ばず、`uploadable_attachment_parent`（引数に `&AttachmentCaller` が増える）を通す。upload の口を自分で書き足した派生アプリは同じ形に直す（`attachment-guard` が見つける）。(4) `scripts/scaffold.mjs` の添付を外す処理を同じ形に合わせた。`crates/*` と `packages/*` の変更は無い。migration なし。

- fix(rename): `scripts/rename.mjs` の 2 件を直した。(1) 日本語の `--title` でリネームすると `Sidebar.svelte` に名前が直書きされ、`pnpm verify:architecture` の `raw-jp-in-app` が落ちていた（#1123）。`Sidebar.svelte` と `Header.svelte` は `loginBrand.name`（`loginBrand.ts`）を表示する形にし、リネームは現在のブランド名を `loginBrand.ts` から読む。見た目は変わらない。(2) ルート `package.json` の `scripts` のキー `banto` まで新しい名前に書き換わり、`pnpm banto add resource` が動かなくなっていた（#1124）。`jsonField` が `"field": "値"` の対だけを書き換えるようにし、キー `banto` は残る。

- chore(fixtures): v11.0.0 のタグ後の外部利用 fixture の ref を `v11.0.0` に更新した。[11.0.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `8943a020`、`workflow_dispatch`）: [run 47313225233](https://github.com/tyaro/banto/actions/runs/47313225233)（success）。
  - タグの push（`v11.1.0`、main の `8943a02035d4d92d98607eb0367e60cbd56f660f`）: [run 47313654385](https://github.com/tyaro/banto/actions/runs/47313654385)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v11.0.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [11.0.0] - 2026-12-04

**v11.0.0 — `@banto/dock-svelte` の `createDockLayoutStore` の `load()` が、読み込みの失敗（`provider()` が投げた・`get` が reject・例外）のとき、既定では何も上書きしないようにした（下流 banto-industrial の Hub の要請 #1394、#1118）。** 今までは失敗を「保存値なし」と同じに扱い、既定で表示と localStorage の写しを上書きし、待っている書き込みを捨てていた。既存の機能のままで実行時の意味が変わるので、[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)の「既存の機能のままで実行時の値・意味が変わるものは `major`」に従い major（オーナーが 2026-12-04 に判断）。API の削除・改名は無い（`packages/*/src/index.ts` の export の削除・`crates/*/src` の `pub` の行の削除は 0 件）。追加: `createDockLayoutStore` の任意の option `onLoadError`・`userWinsOverLoad`。migration は増えない（v10.4.0 の DB はそのまま使え、旧版のバイナリへそのまま戻せる）。

**消費側への注意**: `load()` の失敗のときに既定へ戻ることに頼っていたアプリは、タグを上げると、失敗のとき今の表示が残る（既定にならない）。

1. **失敗のときは今の表示を残し、`onLoadError(error)` で知らせる。** 今の表示・localStorage の写し・基準・待っている書き込みは変えない。読み込みの前や途中に利用者が変えた配置は、そのまま書かれる。再試行はしない。読めて `null`・検証に通らない値は今までどおり既定に戻す。
2. **読み込み中に配置を操作させない画面**（答えが届くまで利用者が配置を変えられない）で失敗のとき既定を見せたいなら、`onLoadError` の中で `createThreePaneLayoutTarget` の `target.layout = target.defaultLayout` を入れる（store の基準になり、書かれない）。
3. **読み込み中の操作を許す画面**（banto-industrial の Hub など）では、`onLoadError` で既定に戻さない。予約済みの書き込みがあると表示だけ既定に戻り、保存値とずれる。今の表示を残して知らせるだけにする。
4. **`resetLayout()`・`replaceLayout(…, { commit: 'reset' })` は使わない**（`'reset'` は保存値を既定で上書き・削除するので、GET が一時的に失敗しただけで保存済みの配置を失う）。`dock.layout = 既定` と直接入れるのも避ける。
5. **`userWinsOverLoad: true`**（任意。既定は `false`＝provider の値が勝つ）: `load()` を始めてから答えが届くまでの間に利用者の変更があったとき、答えを捨てて利用者の配置を残す。読み込み中の操作を許す画面で、利用者の操作を答えで巻き戻したくないときに使う。

移行の手順（v10.4.0 から）:

1. 依存のタグを `v10.4.0` から `v11.0.0` に上げる（npm と Rust を同じタグに）。
2. **`createDockLayoutStore` を使うアプリは、`load()` が失敗したときの画面を確かめ、直す**（上の 1〜4）。使わないアプリは追従不要（版上げだけ）。
3. コピーしたテンプレート・DB・設定は変更なし。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 22。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、`createDockLayoutStore` の `load()` が失敗したときだけ。

| 経路                             | 影響 | 内容                                                                                                                                                                               |
| -------------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v10.4.0` → `v11.0.0`（npm と Rust を同じタグに）。**`load()` の失敗のとき既定で上書きしない（major の理由）。** API の削除・改名は無い。追加: `onLoadError`・`userWinsOverLoad`。 |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                                                           |
| C. DB・設定・配布資産            | なし | migration は増えない。設定キーの追加なし。capability・CSP の変更なし。`tauri.conf.json` は版数のみ                                                                                 |

### A. 共通パッケージ・クレート

- 対象: `@banto/dock-svelte`（`createDockLayoutStore`）。ほかのパッケージとクレートは版数のみ。
- 更新: `v10.4.0` → `v11.0.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意）: `createDockLayoutStore` の `onLoadError?: (error: unknown) => void`・`userWinsOverLoad?: boolean`。
- 挙動の変化（タグを上げるだけで変わるもの）: `load()` の失敗のとき、表示・写し・基準・待っている書き込みに触らない（今までは既定で上書き・写しも既定・待っている書き込みを `'dropped'`）。
- 消費側への注意（確かめるもの）: 上の 1〜5 と [packages/dock-svelte/README.md](packages/dock-svelte/README.md) の「配置の保存」の「読み込み」。
- 依存を上げずに留まれるか: できる（`v10.4.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更なし。

### C. DB・設定・配布資産

- マイグレーション: 追加なし。設定キー: 追加なし。`tauri.conf.json` は版数のみ。capability・CSP: 変更なし。配布物: 変更なし。
- 配布物に影響しないもの: 外部利用 fixture の ref 更新（#1117）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `cargo test`。
2. `createDockLayoutStore` を使うアプリは、`load()` が失敗する状況（GET の失敗）で、表示が残ること・`onLoadError` で知らせること・保存値が上書きされないことを確かめる。

### 変更の一覧

- feat(dock-svelte): `createDockLayoutStore` に `userWinsOverLoad?: boolean` を足した（下流 banto-industrial の Hub の要請 #1394、#1118。追加のみで、既定は `false`＝今までどおり provider の値が勝つ）。`true` にすると、`load()` を始めてから答えが届くまでの間に利用者の変更（基準と違い、書き込みを予約できた `commit(…, 'user')`）があったとき、provider の答えを捨てて利用者の配置を残し、そのまま書く（書き込みが debounce を過ぎて送られた後でも同じ）。`'narrow-switch'` と、基準と同じ（`'unchanged'`）の報告は数えない。

- feat(dock-svelte): **既定の動きの変更** `createDockLayoutStore` の `load()` が、**読み込みの失敗を「保存値なし」と分ける**ようにした（同じ要請、#1118。既定の動きが変わる）。`provider()` が投げた・`provider.get()` が reject／例外を出したときは、今の表示・localStorage の写し・基準・待っている書き込みに触らない（今までは `null` と同じに扱い、既定で上書きして写しも既定にし、待っている書き込みを `'dropped'` で捨てていた）。読み込みの前や途中に利用者が変えた配置は、そのまま書かれる。新しい任意の option `onLoadError?: (error: unknown) => void` を、失敗のときに 1 回呼ぶ（セッションが替わった・`dispose()` 済みなら呼ばない）。再試行はしない。読めて `null`・検証に通らない値は今までどおり既定に戻す。**追従**: 失敗のときに既定へ戻ることに頼っていたアプリのうち、読み込み中に配置を操作させない画面（答えが届くまで利用者が配置を変えられない）は、`onLoadError` の中で `createThreePaneLayoutTarget` の `target.layout = target.defaultLayout` で既定を入れる（store の基準になり、書かれない）。読み込み中の操作を許す画面（banto-industrial の Hub など）では使わない（予約済みの書き込みがあると `arm` が基準を `null` にして `onApplied` が取り直さないため、表示だけ既定に戻り、予約した変更が保存されて表示と保存値がずれる）。そういう画面は既定に戻さず、今の表示を残して `onLoadError` で知らせるだけにする。**`resetLayout()`・`replaceLayout(…, { commit: 'reset' })` は使わない**（`'reset'` は保存値を既定で上書き・削除するので、GET が一時的に失敗しただけで利用者の保存済みの配置を失う）。`DockState` に `dock.layout = 既定` と直接入れるのも避ける（`DockHost` が `'user'` として報告し、基準と違えば書く）。手順は [packages/dock-svelte/README.md](packages/dock-svelte/README.md) の「配置の保存」の「読み込み」。

- chore(fixtures): v10.4.0 のタグ後の外部利用 fixture の ref を `v10.4.0` に更新した。[10.4.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `4cc3c8bc`、`workflow_dispatch`）: [run 47238665488](https://github.com/tyaro/banto/actions/runs/47238665488)（success）。
  - タグの push（`v11.0.0`、main の `4cc3c8bc0e37db633a59804586f94364d87c3934`）: [run 47239856775](https://github.com/tyaro/banto/actions/runs/47239856775)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v10.4.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [10.4.0] - 2026-12-02

**v10.4.0 — `@banto/ui` の `Tabs` に、文書タブの任意機能（閉じる操作・未保存の印・閉じる前の確認・閉じた後のフォーカス先）を足した（下流 SCAN-monitor の要請、#1114）。** 追加のみで、既存の公開 API の削除・改名は無い（`packages/*/src/index.ts` の export の削除は 0 件、`crates/*/src` の `pub` の行の削除も 0 件）。migration も増えない（v10.3.0 の DB はそのまま使える）。**minor にした理由**: 任意のプロパティ・メソッドを足しただけで、`closable`・`dirty` を付けない既存の使い方は DOM・見た目・挙動とも変わらない。

移行の手順（v10.3.0 から）:

1. 依存のタグを `v10.3.0` から `v10.4.0` に上げる（npm と Rust を同じタグに）。
2. 追従は不要。文書タブを使うなら [packages/ui/README.md](packages/ui/README.md#文書タブtabs-の閉じる操作未保存1114) の節に沿う。
3. コピーしたテンプレートは見本の追加のみ（取り込みは任意）。DB・既存の設定も変更なし。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 21。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるものは無い。

| 経路                             | 影響 | 内容                                                                                                                                                        |
| -------------------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v10.3.0` → `v10.4.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加: `@banto/ui` の `Tabs` の文書タブの任意機能。`@banto/theme` に CSS を追加。 |
| B. コピーしたテンプレート        | 任意 | 見本 `/ui-demo/document-tabs` と、`messages/{ja,en}.json`・`src/lib/banto/i18n.ts`（`tabsMessages`）の追加。                                                |
| C. DB・設定・配布資産            | なし | migration は増えない。設定キーの追加なし。capability・CSP の変更なし。`tauri.conf.json` は版数のみ                                                          |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`（`Tabs`・`TabItem`・メッセージ）、`@banto/theme`（`banto.css`・`banto-control-room.css` に `.banto-doc-tabs` の CSS）。ほかのパッケージとクレートは版数のみ。
- 更新: `v10.3.0` → `v10.4.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。使わなければ今までどおり）: `TabItem` の `closable`・`dirty`、`Tabs` の `confirmClose`・`onclose`・`emptyFocus`・`messages`（`tabClose`・`tabCloseUnsaved`・`tabUnsaved`）、`bind:this` で呼ぶ `requestClose(id)`。
- 挙動の変化（タグを上げるだけで変わるもの）: なし。`closable`・`dirty` を付けない `Tabs` は DOM・見た目・挙動とも変わらない（`/ui-demo` の基準画像も変わらない）。
- 消費側への注意（確かめるもの）: 追加のみ、追従は不要。使う場合は [packages/ui/README.md](packages/ui/README.md#文書タブtabs-の閉じる操作未保存1114) の文書タブの節に沿う。
- 依存を上げずに留まれるか: できる（`v10.3.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 追加（取り込みは任意）: 見本 `apps/admin-template/src/routes/(app)/ui-demo/document-tabs/+page.svelte`、`messages/ja.json`・`messages/en.json`（`tabs.close`・`tabs.closeUnsaved`・`tabs.unsaved`）、`src/lib/banto/i18n.ts`（`tabsMessages`）。
- 既存のファイルの変更: 上記の `messages` と `i18n.ts` への追記のみ。

### C. DB・設定・配布資産

- マイグレーション: 追加なし（v10.3.0 の DB をそのまま使え、旧版のバイナリへそのまま戻せる）。
- 設定キー: 追加なし。`tauri.conf.json` は版数のみ。
- capability・CSP: 変更なし。
- 配布物: 変更なし。
- 配布物に影響しないもの: 外部利用 fixture の ref 更新（#1113）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `cargo test`。
2. 文書タブを使い始めるアプリは、閉じる操作・未保存の印・確認の間にタブが消えた場合・最後のタブを閉じた後のフォーカスを確かめる。

**未検証**: WKWebView（macOS の Tauri）での IME の変換中のキー、`display: contents` の tablist の支援技術での読みは、下流（SCAN-monitor）の実機で確かめる。

### 変更の一覧

- feat(ui): `Tabs` に文書タブの任意機能を足した（下流 SCAN-monitor の要請、#1114）。`TabItem` に `closable`（閉じるボタンと、タブ上の Delete）・`dirty`（未保存の印と、タブの名前の「未保存」）、`Tabs` に `confirmClose`（アプリの非同期の確認。`false` と reject は閉じない）・`onclose`（確定して要求が古くないときだけ。アプリが `tabs` から取り除く）・`emptyFocus`（最後のタブを閉じた後のフォーカス先）・`messages`（`tabClose`・`tabCloseUnsaved`・`tabUnsaved`）と、`bind:this` で呼ぶ `requestClose(id)` を足した。選択中を閉じると次（無ければ前）の有効なタブを選び、確認の間にタブが消えた・`closable` でなくなった要求では閉じない。変換中のキー（`isComposing`・`keyCode` 229）は閉じる操作にしない。閉じるボタンは tablist の外に置き（外枠 `.banto-doc-tabs`、`@banto/theme`）、CSS の `order` でタブの直後に並べる。`closable`・`dirty` を付けない既存の使い方は DOM・見た目・挙動とも変わらない。見本は `/ui-demo/document-tabs`（`/ui-demo` の基準画像は変わらない）。使い方は [packages/ui/README.md「文書タブ」](packages/ui/README.md#文書タブtabs-の閉じる操作未保存1114)。

- chore(fixtures): v10.3.0 のタグ後の外部利用 fixture の ref を `v10.3.0` に更新した。[10.3.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `ab2b1b9c`、`workflow_dispatch`）: [run 46883046233](https://github.com/tyaro/banto/actions/runs/46883046233)（success）。
  - タグの push（`v10.4.0`、main の `ab2b1b9c9dba7f08bd917599db6bdb47d8a92d50`）: [run 46883698330](https://github.com/tyaro/banto/actions/runs/46883698330)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v10.3.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。
    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [10.3.0] - 2026-12-02

**v10.3.0 — `banto-tauri-panel` に、パネルの窓の URL をアプリが決める口（`Builder::url`・`url_on_main_origin`）と、窓を作った直後・最初の読み込みの前に手を入れる口（`Builder::on_window_created`）を足した（下流 Hub の要請、#1110）。** 12 月に入って落ちていた `DateRangePicker` の試験の日付を固定した（試験のみ、#1111 に同梱）。既存の公開 API の削除・改名は無い（`crates/*/src` の `pub` の行の削除は `pub struct Builder {` → `pub struct Builder<R: Runtime> {` と `pub fn build<R: Runtime>(self)` → `pub fn build(self)` の書き直しだけ、`packages/*/src/index.ts` の export の削除は 0 件）。migration も増えない（v10.2.0 の DB はそのまま使える）。**minor にした理由**: 口を足しただけで、使わなければ挙動は変わらない。ただし `Builder` が型引数 `R` を持ち、`build` が型引数を受けなくなったのはソース互換の破壊で、公開 API の削除・改名を伴わないので、[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)の 1.x 系の例外（消費側への注意を明記して minor）に当て、下の A の「移行注意」に書いた。タグを上げるだけで挙動が変わるものは無い。

移行の手順（v10.2.0 から）:

1. 依存のタグを `v10.2.0` から `v10.3.0` に上げる（npm と Rust を同じタグに）。
2. **`banto-tauri-panel` の `Builder` を型として書いている所**は `Builder<tauri::Wry>` に、**`build::<tauri::Wry>()` と型引数を付けて呼んでいる所**は `Builder::<tauri::Wry>::new()...build()` にする（下の A の「移行注意」）。`.plugin(Builder::new()...build())` と渡すだけなら推論されて変更不要。
3. コピーしたテンプレートは変更なし。DB・既存の設定も変更なし。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 20。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるものは無い。型エラーになるのは、下の A の「移行注意」に挙げた `Builder` の型の書き方だけ。

| 経路                             | 影響              | 内容                                                                                                                                                                                                                                             |
| -------------------------------- | ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり（Rust のみ） | `v10.2.0` → `v10.3.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加: `banto-tauri-panel` の `Builder::url`・`url_on_main_origin`・`on_window_created`。`Builder` が型引数 `R` を持つようになった（型の書き方に影響）。npm は版数のみ |
| B. コピーしたテンプレート        | なし              | 版数のみ（`package.json`・`tauri.conf.json`）。`git diff --stat v10.2.0 v10.3.0 -- apps/admin-template/src` は空                                                                                                                                 |
| C. DB・設定・配布資産            | なし              | migration は増えない。設定キーの追加なし。capability・CSP の変更なし。`tauri.conf.json` は版数のみ                                                                                                                                               |

### A. 共通パッケージ・クレート

- 対象: `banto-tauri-panel`（ほかのパッケージと Rust のクレートは版数のみ）。
- 更新: `v10.2.0` → `v10.3.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。使わなければ今までどおり）:
  - `Builder::url`・`Builder::url_on_main_origin`: パネルの窓の URL をアプリが決める。Hub のように実行時の origin を読むシェル向け。
  - `Builder::on_window_created`: 窓を作った直後・最初の読み込みの前に、窓へ手を入れる（証明書 pin を最初の読み込みの前に掛けられる）。
  - 使い方は [docs/recipes/panel-windows.md](docs/recipes/panel-windows.md)、設計は ADR-0037 §8。
- 挙動の変化（タグを上げるだけで変わるもの）: なし。口を使わなければ挙動は変わらない。
- 移行注意（ソース互換の破壊。型の書き方に限る）:
  1. **`Builder` を型として書いている所**: `Builder` が型引数 `R` を持つようになった（`pub struct Builder<R: Runtime>`）。`Builder<tauri::Wry>` と書く。
  2. **`build::<tauri::Wry>()` と型引数を付けて呼んでいる所**: `build` は型引数を受けなくなった（`pub fn build(self)`）。`Builder::<tauri::Wry>::new()...build()` にする。
  - `.plugin(Builder::new()...build())` と渡すだけなら、推論されるので変更不要。
- 消費側への注意（確かめるもの）:
  1. **capability は増えない**。コマンドの引数・戻り値も変わらない。
  2. **口を使わないアプリは挙動が変わらない**。
- 依存を上げずに留まれるか: できる（`v10.2.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更なし（版数のみ）。

### C. DB・設定・配布資産

- マイグレーション: 追加なし（v10.2.0 の DB をそのまま使え、旧版のバイナリへそのまま戻せる）。
- 設定キー: 追加なし。`tauri.conf.json` は版数のみ。
- capability・CSP: 変更なし（外の origin のパネルの窓は IPC を使わない前提）。
- 配布物: 変更なし。
- 配布物に影響しないもの: `DateRangePicker` の試験の日付の固定（#1111）、外部利用 fixture の ref 更新。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `cargo test`。型エラーが出るのは `Builder` の型の書き方だけ。
2. pop-out のパネルの窓を使うアプリは、`Builder` の型の書き方を確かめ、窓が今までどおり開くこと。
3. 口（`url`・`on_window_created`）を使い始めるアプリは、窓の URL・証明書 pin が最初の読み込みに間に合うこと、口が失敗したとき窓が残らないことを実機で確かめる。

**未検証**: 口の経路（`about:blank` → 口 → navigate、証明書 pin が最初の読み込みに間に合うこと、口が失敗したとき窓が残らないこと）の実機は、Hub 側（banto-industrial#1281）で確かめる。

### 変更の一覧

- feat(banto-tauri-panel): 窓の URL を決める口 `Builder::url`・`url_on_main_origin` と、読み込み前に窓へ手を入れる口 `Builder::on_window_created` を足した（Hub のように実行時の origin を読むシェル向け。証明書 pin を最初の読み込みの前に掛けられる）。未設定なら挙動は変わらない。**消費側への注意**: `Builder` が型引数 `R` を持つようになった。`Builder::new()...build()` を `.plugin(...)` に渡すだけなら推論されて変更不要、`Builder` を型として書いている所は `Builder<tauri::Wry>` に、`build::<tauri::Wry>()` と型引数を付けて呼んでいる所は `Builder::<tauri::Wry>::new()...build()` にする（`build` は型引数を受けなくなった）。capability は増えず、コマンドの引数・戻り値も変わらない。ADR-0037 §8（#1110）。

- chore(fixtures): v10.2.0 のタグ後の外部利用 fixture の ref を `v10.2.0` に更新した。[10.2.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `88b87085`、`workflow_dispatch`）: [run 46851412329](https://github.com/tyaro/banto/actions/runs/46851412329)（success）。
  - タグの push（`v10.3.0`、main の `88b87085339a5a11756dd19acb70a6f8fd723dc8`）: [run 46851854287](https://github.com/tyaro/banto/actions/runs/46851854287)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 版は v10.2.0 と同じ（ubuntu-latest、タグの run のログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [10.2.0] - 2026-11-30

**v10.2.0 — 外観のプリセット control-room（濃紺の面・細い青の境界線・控えめなシアンの発光。明暗の設定に関係なく常に濃色。試作、#1000）と、ワークスペースの最背面に画像を置く `WorkspaceBackground`・`DockHost` の `background`（試作、#1000）を足した。control-room は Glass と同じく `pnpm scaffold` のオプション資産として外せる。入れ子の `data-banto-preset` をプリセットの境界にし、glass の grid の面とぼかしが、中に置いた別のプリセットへ漏れていたのを直した。`pnpm scaffold` の生成先が `prettier --check` を通るようにした。tauri 2.13.0・wry 0.58.2・`@tauri-apps/api`・`@tauri-apps/cli` 2.13.0・vite 8.4.0・svelte 5.59.2 などに依存を上げた。** 既存の公開 API の削除・改名は無い（`crates/*/src`・`apps/*/core/src` の `pub` の行の削除も、`packages/*/src/index.ts` の export の削除も 0 件。`ThemePreset` の union の行と `isThemePreset` の本体が置き換わっただけ）。migration も増えない（v10.1.0 の DB はそのまま使える）。**minor にした理由**: 新しいプリセット・部品・snippet・トークン・装飾クラスを足しただけで、属性を付けなければ・渡さなければ見た目は変わらない。ただし**公開の union `ThemePreset` に `'control-room'` を足した**ので、網羅の書き方（`switch` の網羅・`Record<ThemePreset, …>`）は型エラーになる。公開 API の削除・改名を伴わないソース互換の破壊で、[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)の 1.x 系の例外（消費側への注意を明記して minor）に当て、下の A の「移行注意」に書いた。種類を足した公開の union はこの 1 つだけ。タグを上げるだけで変わるのは次の 2 つで、「消費側への注意」に挙げる。

1. **`SurfaceCard` の見出しの `<h2>` と、`Modal`・`Drawer` の見出しの `<h3>` の中に `<span>` が 1 つ増える（#1092）**: 見出しの文字は `<span class="banto-title-plate__text">` の中に入り、`<h2>`・`<h3>` に class `banto-title-plate` が付く。standard・glass の見た目と読み上げは変わらない。見出しの中身を子孫セレクタ・子セレクタで指している CSS・試験と、DOM のスナップショットの試験に影響しうる。
2. **入れ子の `data-banto-preset` がプリセットの境界になる（#1092・#1094）**: glass の中に別のプリセット（`standard` など）を付けた要素を置いたとき、その中に glass の grid の面の固定とぼかし（`--banto-backdrop`・`--banto-bg-image`）が残っていた不具合の修正。プリセットを入れ子にしていない画面（glass だけ・standard だけ）の見た目は変わらない。

移行の手順（v10.1.0 から）:

1. 依存のタグを `v10.1.0` から `v10.2.0` に上げる（npm と Rust を同じタグに）。
2. **`ThemePreset` を網羅しているコード**（`switch` の網羅・`Record<ThemePreset, …>`）は、`'control-room'` の分を足す（下の A の「移行注意」）。
3. **`SurfaceCard`・`Modal`・`Drawer` の見出しの中身をセレクタで指している CSS・試験**（`h2 > …`・`h3` の直下のテキストノードなど）と、**DOM のスナップショットの試験**は、増えた `<span>` に合わせて直す・作り直す。
4. **コピーしたテンプレートの依存を上げるなら、tauri の Rust の crate と npm の `@tauri-apps/api`・`@tauri-apps/cli` の major・minor を揃える**（この版のテンプレートはどちらも 2.13。tauri の CLI がずれを断る）。Cargo の範囲指定（`"2"`）は変えていないので、今の組のまま留まることもできる。`windows-core`・`webview2-com` を直接の依存にしている下流は 0.62・0.39 のままにする（#1103）。
5. コピーしたテンプレートを取り込むなら下の B。DB・既存の設定は変更なし。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 19。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、上の 2 つ（下の A の「挙動の変化」）。型エラーになるのは、下の A の「移行注意」に挙げた `ThemePreset` の網羅の書き方だけ。

| 経路                             | 影響                           | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| -------------------------------- | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり                           | `v10.1.0` → `v10.2.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加: theme（`ThemePreset` の `'control-room'`・`banto-control-room.css`・`--banto-control-room-*`・装飾クラス `.banto-title-plate`）、ui（`WorkspaceBackground`・`clampWorkspaceDim`・`DEFAULT_WORKSPACE_DIM`）、dock-svelte（`DockHost` の `background` snippet）。型エラー: `ThemePreset` の網羅。挙動の変化: 見出しの `<h2>`・`<h3>` の中の `<span>`、入れ子のプリセットの境界。Rust のクレートは版数のみ。 |
| B. コピーしたテンプレート        | あり                           | control-room の選択肢（設定の外観 `AppearanceSection.svelte`・コマンドパレット `commands.ts`・起動時の復元 `app.html`・ヘッダーの線 `Header.svelte`）、`/theme-lab` のプリセットと角の切替・見本（`themeLab.ts`・`theme-lab/+page.svelte`）、背景レイヤーの見本 `/theme-lab/workspace`、辞書、`pnpm scaffold` のオプション資産 `controlRoom` と生成先の整形、依存の更新（tauri 2.13.0・vite 8.4.0・svelte 5.59.2 ほか）。取り込みは任意。                                                  |
| C. DB・設定・配布資産            | あり（B を取り込んだ場合だけ） | migration は増えない。設定キーの追加は無く、既存の `theme.preset`（localStorage `banto.preset`）の値に `control-room` が増える。capability・CSP の変更なし。`tauri.conf.json` は版数のみ。テンプレートの依存は tauri 2.13.0・`@tauri-apps/api`・`@tauri-apps/cli` 2.13.0 ほか。                                                                                                                                                                                                            |

### A. 共通パッケージ・クレート

- 対象: `@banto/theme`・`@banto/ui`・`@banto/dock-svelte`（ほかのパッケージと Rust のクレートは版数のみ）。
- 更新: `v10.1.0` → `v10.2.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。属性を付けなければ・渡さなければ今までどおり）:
  - theme: `ThemePreset` の `'control-room'`（`isThemePreset`・`applyPreset` も受け取る）、`banto.css` と一緒に読み込まれる `banto-control-room.css`（`data-banto-preset="control-room"` が無ければ効かない）、トークン `--banto-control-room-*`（`--banto-control-room-glow-strength`・`--banto-control-room-hue`・`--banto-control-room-accent-hue`・`--banto-control-room-plate-cut` ほか）、公開の装飾クラス `.banto-title-plate`・`.banto-title-plate__text`・`.banto-title-plate--rule`（control-room のときだけ効く）。一覧は [packages/theme/README.md](packages/theme/README.md) の「control-room プリセット」。
  - ui: `WorkspaceBackground`（`src?`・`dim?`・`fit?`・`onerror?`）、`clampWorkspaceDim`・`DEFAULT_WORKSPACE_DIM`。
  - dock-svelte: `DockHost` の `background` snippet（host の最背面。`ThreePaneDock` にはまだ口が無い）。
  - control-room も背景レイヤーも**試作**で、見た目・トークンの名前・props の名前は変わることがある。
- 挙動の変化（タグを上げるだけで変わるもの。コードの書き換えは要らない）:
  - **ui（#1092）**: `SurfaceCard` の見出しは `<h2 class="banto-title-plate banto-title-plate--rule"><span class="banto-title-plate__text">…</span></h2>`、`Modal`・`Drawer` の見出しは `<h3 class="banto-title-plate"><span class="banto-title-plate__text">…</span></h3>` になる（`<span>` が 1 つ増える）。standard・glass の見た目と読み上げは変わらない。
  - **theme・ui（#1092）**: 入れ子の `data-banto-preset` はプリセットの境界になる。glass の grid の面の固定（`[data-banto-preset='glass'] .banto-grid`）は、中に置いた別のプリセットの要素で止まる（明暗が違う入れ子の standard で、外側の明暗の面が当たっていた）。詳細度は変えていない（`:where()`）。
  - **theme（#1094）**: glass の中に別の `data-banto-preset` を付けた要素を置くと、`banto-glass.css` がその境界で `--banto-backdrop`・`--banto-bg-image` を `none` に戻す（これまでは glass の値を継承し、`SurfaceCard` などの `backdrop-filter` が残っていた）。
- 移行注意（ソース互換の破壊。網羅の書き方に限る）:
  1. **`ThemePreset` を網羅しているコード**: `switch (preset)` を `never` で締めている・`Record<ThemePreset, …>` で全部の種類を書いている、などは `'control-room'` が足りず型エラーになる。`'control-room'` の分を足す（使わないアプリは、`standard` と同じ扱いにするか、選択肢に出さない）。種類を足した公開の union はこの 1 つだけ（`WorkspaceBackground` の `fit` の `'cover' | 'contain'` は新しい props の型）。
- 消費側への注意（確かめるもの）:
  1. **`SurfaceCard`・`Modal`・`Drawer` の見出しを指す CSS・試験（#1092）**: 見出しの文字は `<span>` の中に入った。`h2`・`h3` の文字（`textContent`）・ロール・名前で探している試験はそのまま通る。子セレクタ・直下のテキストノード・`innerHTML` を見ているものと、DOM のスナップショットは直す。`.banto-title-plate` という名前のクラスを自分で定義していれば、名前がぶつかる。
  2. **glass の中に別のプリセットを入れ子にしている画面（#1092・#1094）**: 入れ子の中の grid の面とぼかしが、入れ子のプリセットのものになる。該当する画面の基準画像は作り直す。入れ子にしていない画面は変わらない。
  3. **control-room を使い始めるアプリ**: `applyPreset('control-room')` はブラウザでだけ走る場所から呼ぶ（テンプレートは設定の外観に任せればよい）。明暗の設定に関係なく常に濃色で、色相はブランドに追従しない。状態色は暗いテーマのまま変えていない（状態の意味に装飾のシアンを使わない）。入れ子のプリセットの境界で止まるのは装飾だけで、面や文字の役割色まで戻すには、その要素に `data-theme` も付ける。角のトークン（`--banto-radius-*`）と `color-scheme` は戻らない（README「control-room プリセット」）。下流の部品に当てる手順と責任分担は [docs/recipes/control-room-downstream.md](docs/recipes/control-room-downstream.md)。
  4. **`WorkspaceBackground` を使い始めるアプリ**: 画像はアプリが渡す（Banto は同梱しない）。画像がない・読み込めないときはテーマの背景色だけになる。背景は `aria-hidden`・`inert`・`pointer-events: none`。一覧・入力・トレンド・ダイアログなど読む面は不透明な面の上に置く（背景の画像に可読性を左右させない）。
  5. **`ThemePreset` の値を自分で保存・検証しているアプリ**: 保存した `control-room` は、v10.1.0 以前の `isThemePreset` では受け取られない（旧版へ戻すと、テンプレートは `standard` に戻る）。
- 依存を上げずに留まれるか: できる（`v10.1.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まなくても、A のタグを上げたテンプレートは今までどおり動く。ただし A の「挙動の変化」「移行注意」は写しの有無によらず当たる。`git diff --stat v10.1.0 v10.2.0 -- apps/admin-template/src` の 10 ファイルと、`src` の外（`apps/admin-template` の `messages`・`package.json`・`vitest.config.ts`・`project.inlang`、ルートの `scripts`・`e2e`・`.gitignore`・`.github`）の差分で洗った一式。`apps/admin-template/src-tauri` は `tauri.conf.json` の版数だけ）:
  - **control-room の選択肢（#1092）**: `src/app.html`（起動時の復元が `control-room` を受け取る）、`src/lib/commands.ts`（コマンドパレットの `theme.preset.controlRoom`）、`src/routes/(app)/settings/AppearanceSection.svelte`（プリセットの選択肢と見本の色）、`src/lib/components/Header.svelte`（control-room のときのヘッダーの下の線。属性が無ければ当たらない）。
  - **`/theme-lab` のプリセットと角の切替・見本（#1092）**: `src/lib/themeLab.ts`・`themeLab.test.ts`（書き出す CSS が control-room のとき `:root[data-banto-preset='control-room']` の規則になる）、`src/routes/(app)/theme-lab/+page.svelte`（プリセットの切替、角の B ラウンド / A シャープ、タブ・長い見出しのカード・状態の段のランプ・行の地の色・モーダルの見本、背景レイヤーの見本へのリンクカード）、`vitest.config.ts`（`themeLab.test.ts` が `banto-control-room.css` も `?raw` で読むための 1 行）。
  - **背景レイヤーの見本 `/theme-lab/workspace`（#1095・#1098）**: `src/routes/(app)/theme-lab/workspace/+page.svelte`・`WorkspaceTrend.svelte`・`demo-background.svg`（どれも新。dock・grid・charts を使う）。
  - **辞書**: `messages/{ja,en}.json`（`commandPalette.presetControlRoom`・`settings.presetControlRoom`・`themeLab.preset.*`・`themeLab.corners.*`・`themeLab.preview.*`・`themeLab.workspace.*` ほか。足すだけ）。
  - **paraglide の生成キャッシュ（#1099）**: `project.inlang/cache/` を git の管理から外した（ルートの `.gitignore` に 1 項目）。同じものをコミットしている写しは外す。
  - **依存の更新（#1102・#1105）**: `apps/admin-template/package.json`（`@tauri-apps/api`・`@tauri-apps/cli` 2.13.0、vite 8.4.0、svelte 5.59.2、`@sveltejs/kit` 3.4.1、`@sveltejs/vite-plugin-svelte` 7.3.2、vitest 5.1.2、`@lucide/svelte` 1.81.0、`@inlang/plugin-m-function-matcher` 2.4.4・`@inlang/plugin-message-format` 4.6.2）、ルートの `Cargo.lock`（tauri 2.13.0・wry 0.58.2・tauri-build と tauri-plugin 2.8.0・tao 0.38.0・Linux の webkit2gtk 3.0.0）。`src-tauri/Cargo.toml` の範囲指定（`"2"`）は変えていない。
  - **ルートのスクリプト（#1093・#1100・#1101）**: `scripts/scaffold.mjs`（オプション資産 `controlRoom`。`minimal`・`display` が外し、`standard`・`full` は残す。`removeDock` が背景レイヤーの見本も外す）、`scripts/lib/template-edit.mjs`（`tidyForPrettier()`・`tidyEditedRegion()`・`dropAppHtmlPreset`）、`scripts/scaffold.test.mjs`。
  - **E2E**: `e2e/demo/theme-lab.spec.ts`・`workspace-background.spec.ts`・`control-room-zoom.spec.ts`（新）、`e2e/visual/theme.ts`・`visual.spec.ts`、visual の基準画像（control-room の場面 5 つ `dashboard-control-room-*`・`dashboard-launcher-control-room-*`・`theme-lab-control-room-round-*`・`-sharp-*`・`-modal-*` が増え、`settings-light-standard-*`・`settings-dark-glass-*` が変わる）。
  - **CI**: `.github/workflows/template-acceptance.yml`（`scaffold.test.mjs` が prettier を使うので、ルートの依存を入れる手順を足した）。
- 写している下流への注意:
  - **tauri を上げる写し（#1105）**: tauri の CLI は、Rust の crate と npm の `@tauri-apps/api` の major・minor がずれていると断る。`Cargo.lock` の tauri と、`package.json` の `@tauri-apps/api`・`@tauri-apps/cli` を同じ 2.13 に揃える（片方だけ上げない）。`windows-core`・`webview2-com` は 0.62・0.39 のまま（webview2-com の最新 0.39.1 が windows-core 0.62 のため。#1103 で dependabot の minor・major の追従を止めた）。
  - **`settings` の画面を写している下流**: 外観のプリセットの選択肢が 1 つ増え、`settings` の基準画像は作り直しになる。control-room を出さないなら、`AppearanceSection.svelte`・`commands.ts`・`app.html` の該当の差分を取り込まない（scaffold を使うなら `controlRoom` を外す。手順は [docs/recipes/remove-optional-assets.md](docs/recipes/remove-optional-assets.md)）。
  - **control-room を取り込む写し**: `app.html`（起動時の復元）・`AppearanceSection.svelte`・`commands.ts`・辞書の 2 キーをまとめて写す（`app.html` を写さないと、起動時の復元が `control-room` を受け取らず `standard` を当てる）。`themeLab.test.ts` を写すなら `vitest.config.ts` の 1 行も写す。
  - **`/theme-lab/workspace` を写す下流**: dock・grid・charts を使う。charts を外しているなら `WorkspaceTrend.svelte` と `[scaffold:charts]` の領域・`themeLab.workspace.trend.*` を除く。見本の文言 `themeLab.workspace.row.a`〜`c` は `themeLab.workspace.row.sample` に置き換わった（この版の中での置き換えで、v10.1.0 には無いキー）。
  - **scaffold で生成済みのアプリ**: 生成先の整形の修正（#1100・#1101）は、これから生成するツリーに効く。生成済みのツリーは自分で `prettier --write` を掛ければ同じになる。
- 取り込む手順: ① 依存を `v10.2.0` に上げる。② tauri を上げるなら、Rust の crate と npm の `@tauri-apps/api`・`@tauri-apps/cli` を一緒に上げる。③ control-room を出すなら、`app.html`・`AppearanceSection.svelte`・`commands.ts`・`Header.svelte`・辞書をまとめて写す。④ 見本（`/theme-lab`・`/theme-lab/workspace`）は要るものだけ写す。
- 詳しい手順と確認項目は [upgrading.md の例 19](docs/upgrading.md)。

### C. DB・設定・配布資産

- マイグレーション: 追加なし（v10.1.0 の DB をそのまま使え、旧版のバイナリへそのまま戻せる）。
- 設定キー: 追加なし。B を取り込んだテンプレートでは、既存の UI 設定キー `theme.preset`（localStorage は `banto.preset`）の値に `control-room` が増える（旧版はこの値を受け取らず `standard` に戻る）。`tauri.conf.json` は版数のみ。
- capability・CSP: 変更なし。
- 依存: Cargo の範囲指定は変えていない（tauri は `"2"` のまま。`Cargo.lock` が tauri 2.13.0・wry 0.58.2・tauri-build と tauri-plugin 2.8.0・tao 0.38.0・Linux の webkit2gtk 3.0.0 になった）。`windows-core`・`webview2-com` は 0.62・0.39 のまま。npm は、テンプレートの `@tauri-apps/api` `^2.13.0`・`@tauri-apps/cli` `^2.13.0`・vite `^8.4.0`・svelte `^5.59.2` ほか（B の「依存の更新」）。`packages/*` の変更は開発用の依存だけで、依存の追加は無い。
- 配布物: 変更なし。
- 配布物に影響しないもの: CI の E2E の上限（#1106）、paraglide の生成キャッシュの管理（#1099）、dependabot の設定（#1103）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture` / `cargo test` / `pnpm dev`（画面が描画される）。型エラーが出るのは `ThemePreset` の網羅だけ。
2. **`SurfaceCard`・`Modal`・`Drawer` を使う画面で**: 見出しの見た目が変わらないこと。見出しを指す自前の CSS・試験が外れていないこと。
3. **glass の中に別のプリセットを入れ子にしている画面で**: 入れ子の中にぼかしと glass の grid の面が残らないこと。基準画像を作り直す。
4. tauri を上げたなら: デスクトップ版の起動・ビルド（`tauri dev`・`tauri build`）が、crate と npm の版のずれで断られないこと。
5. 取り込んだなら: 設定 → 外観とコマンドパレットで control-room に切り替わり、再読み込みの後も保たれること。明暗を切り替えても濃色のままであること。`/theme-lab` でプリセットと角が切り替わること。`/theme-lab/workspace` で背景の画像のあり・なし・読み込めない画像と暗さが切り替わること。
6. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。visual の基準画像（Linux で生成）は作り直しが要ることがある。

### 変更の一覧

- chore(deps): tauri を 2.12.7 から 2.13.0（wry 0.57.0 → 0.58.2、tauri-build・tauri-plugin 2.8.0、tao 0.38.0、Linux の webkit2gtk 3.0.0）に、`@tauri-apps/api`・`@tauri-apps/cli` を 2.13.0 に上げた。Cargo の範囲指定（`"2"`）は変えていない。テンプレートを取り込む派生アプリは、tauri の CLI が Rust の crate と npm の `@tauri-apps/api` の major・minor のずれを断るので、両方を 2.13 に揃える。`windows-core`・`webview2-com` は 0.62・0.39 のまま（webview2-com の最新 0.39.1 が windows-core 0.62 のため）。
- fix(scaffold): `pnpm scaffold` で生成したツリーが `prettier --check` を通るようにした。区画やトークンを文字列で外した縫い目に残っていた空行の二重化・最後の要素の後ろのカンマ・1 行に収まるのに折れたままの配列/ユニオン・空になったコンポーネントの折り返し（`AppearanceSection.svelte`・`app.css`・`navigation.ts`・`vite.config.ts`・`verify-architecture.mjs`・`app.html`・items の `+page.svelte` など）を、`scripts/lib/template-edit.mjs` の `tidyForPrettier()` と `dropAppHtmlPreset` で整えた。minimal・standard・display・glass だけ外す・control-room だけ外す生成先の整形を `scripts/scaffold.test.mjs` で確かめる。後処理は編集した所の近く（変わった範囲の上下 12 行）だけに当て（`tidyEditedRegion()`）、template literal の中の文字列など縫い目と無関係な所は変えない。窓の中にある template literal（`${}` の入れ子を含む）は、改行を含まない目印に置き換えてから整えて元へ戻し、中は触らない（閉じが見つからないなど読み取れない入力は後処理を諦めてそのまま返す）。

- chore: paraglide の生成キャッシュ `apps/admin-template/project.inlang/cache/`（絶対パス入りの `<hash>.json`）を git の管理から外し、`.gitignore` に足した（#1095・#1097 で誤ってコミットされていた）。挙動は変えない。
- test(e2e): control-room の受け入れ条件「表示倍率を上げても文字・操作が欠けず、必要なスクロールができる」の試験を足した（Issue #1000。`e2e/demo/control-room-zoom.spec.ts`）。表示倍率 200% を CSS 幅 640×400 で模し、`/theme-lab` の見本（control-room と standard）で、主要な操作部品がスクロールで画面内に入りクリックできること・モーダルの本文と操作ボタンに届くこと・見出しの板の文字が切れないこと・Tab で操作部品に届くことと、`/theme-lab/workspace` の操作部品を確かめる。試験のみで、挙動は変えない。`pnpm scaffold` は control-room か dock を外すときにこの spec も外す。WebView2 の実機の拡大は対象外（#757）。
- feat(ui, dock): **ワークスペースの背景レイヤー**の試作を足した（Issue #1000。追加のみで、渡さなければ今までと同じ）。`@banto/ui` に `WorkspaceBackground`（`src?`・`dim?`・`fit?`・`onerror?`。`clampWorkspaceDim`・`DEFAULT_WORKSPACE_DIM` も公開）、`@banto/dock-svelte` の `DockHost` に `background` snippet を足した。`<DockHost>` の `background` に `<WorkspaceBackground src={画像} dim={0.5} />` を渡すと、ドッキングした区画・浮動 window の下（host の最背面）に画像が出る。既定は画像なしで、画像がない・読み込み中・読み込めないときはテーマの背景色（`--banto-bg`）だけになる。`dim`（0〜1）は画像をテーマの背景色へ寄せる度合い（不透明度 `1 - dim`）で、実行時のぼかしはしない。背景は `aria-hidden`・`inert`・`pointer-events: none` で、クリック・タッチ・フォーカス・読み上げの対象にならない。画像はアプリが渡す（Banto は同梱しない）。テーマのトークンは足していない（`--banto-bg-image` は glass のページのグラデーションのままで、別のもの）。standard・glass・control-room と明暗のどれでも同じに働く。見本は `/theme-lab/workspace`（`/theme-lab` の上のカードから開く。汎用の SVG を背景に、画像のあり・なし・読み込めない画像と暗さを切り替える）。この見本は dock と一緒に外れる（`pnpm scaffold` の `removeDock`: ルート・`/theme-lab` のリンクカード・`themeLab.workspace.*` の文言・`e2e/demo/workspace-background.spec.ts`）。`ThreePaneDock` にはまだ口が無い。試作なので、props の名前と見た目は変わることがある。基準画像は足していない。
- test(demo, scaffold): ワークスペースの背景レイヤーの見本（`/theme-lab/workspace`）に、一覧（`@banto/grid-svelte`）とトレンド（`@banto/charts`）の窓を足した（Issue #1000。値は汎用の固定値で、サーバーや機器には繋がない）。背景の上での window のリサイズ（ポインタ・キーボード）・前面への切替・タッチの操作と、一覧・トレンドを読む面が standard・glass・control-room のどれでも不透明なことを demo の e2e で確かめる。`pnpm scaffold` で charts だけを外すと、見本からトレンドの窓（`WorkspaceTrend.svelte`・`[scaffold:charts]` の領域・`themeLab.workspace.trend.*`）だけが外れる。見本の文言 `themeLab.workspace.row.a`〜`c` は `themeLab.workspace.row.sample` に置き換えた。
- feat(theme): 外観のプリセット **control-room** の最初の試作を足した（Issue #1000。追加のみで、standard・glass の見た目は変わらない）。`ThemePreset` に `'control-room'` を足し（`isThemePreset` も受け取る）、`banto.css` と一緒に読み込む `banto-control-room.css` を足した（`data-banto-preset="control-room"` が無ければ効かない）。濃紺の面・細い青の境界線・控えめなシアンの発光で、**明暗の設定に関係なく常に濃色**（`data-theme` が `light` でも同じ。暗いテーマの値をそのまま使い、ニュートラルの 12 段と primary の系統だけを置き換える。状態色は変えていない）。面は不透明で、背景のレイヤーはまだ無い。`SurfaceCard` の見出しは左上の青い板（右端だけ斜めに切り、板の下辺からカードの右端へ細い線。長い見出しは折り返す）、`Modal` はシアンの枠と同じ板、選択中のタブ・主ボタン・選択中のセグメントに発光、フォーカスは 2px のシアンの輪。角は既定が B ラウンド（パネル 12px・ボタンと入力 8px）で、A シャープ（0px / 2px）は `--banto-radius-sm`/`-md`/`-lg` の上書きだけで切り替わる（公開の軸は足していない）。トークンは `--banto-control-room-*`（発光の強さ `--banto-control-room-glow-strength` など。README「control-room プリセット」）。`SurfaceCard` の見出しの `<h2>` の中に `<span>` が 1 つ増えた（見た目・読み上げは変わらない）。試作なので、見た目とトークンの名前は変わることがある。見出しの板は、下流の独自のパネルでも使える**公開の装飾クラス**（`.banto-title-plate` / `__text` / `--rule`。control-room のときだけ効く。README「control-room プリセット」）にした。`Modal` / `Drawer` の見出しの `<h3>` の中にも `<span>` が 1 つ増えた。
- feat(admin-template): 設定の外観・コマンドパレット・起動時の復元（`app.html`）が control-room を受け取る。`/theme-lab` にプリセットの切替（スタンダード / コントロールルーム）と、control-room のときの角の切替（B ラウンド / A シャープ）を足し、見本にタブ・長い見出しのカード・状態の段のランプ（#1068）・行の地の色（`rowTone`、#1069）・モーダルを足した。書き出す CSS は、control-room のとき `:root[data-banto-preset='control-room']` の規則になる。
- fix(theme, ui): 入れ子の `data-banto-preset` を**プリセットの境界**にした。control-room の中に別のプリセット（`standard` など）を付けた要素を置くと、その要素と中身には control-room の装飾（主ボタン・タブ・セグメント・`.banto-title-plate`・カードやモーダルの枠）が当たらない。glass の grid の面の固定（`[data-banto-preset='glass'] .banto-grid`）も同じ境界で止まる（明暗が違う入れ子の standard で、外側の明暗の面が当たっていた）。詳細度は変えていない（`:where()`）。`/theme-lab` のプレビューは常に自分の `data-banto-preset` を持つので、シェルが control-room・glass でもスタンダードの見た目を確かめられる。
- fix(theme): glass の中に別の `data-banto-preset`（`standard` など）を付けた要素を置いたとき、その要素と中身にぼかしが残っていたのを直した（#1092 のレビュー）。`--banto-backdrop`・`--banto-bg-image` は `:root` だけが持ち、入れ子の `data-theme` は作り直さないので、glass の値を継承していた（`SurfaceCard` などの `backdrop-filter` が `none` に戻らなかった）。`banto-glass.css` がプリセットの境界でこの 2 つを `none` に戻す（詳細度は属性 1 つ分の `:where()`。glass だけの画面、standard・control-room だけの画面の見た目は変わらない）。境界で戻らないもの（control-room の角のトークン・`color-scheme`）は README「control-room プリセット」に書いた。

- feat(scaffold): control-room を、Glass と同じ**オプション資産**（`controlRoom`）として `pnpm scaffold` に足した（Issue #1000）。`minimal`・`display` が外し、`standard`・`full` は残す。`banto-control-room.css`・`ThemePreset` / `isThemePreset` の語・設定とコマンドパレットの選択肢・`/theme-lab` のプリセット切替・control-room だけを検査するテストを外す（`packages/ui` の部品と `Header.svelte` のセレクタは、属性が付かなければ当たらないので残す）。Glass と control-room はどちらを先に外しても（`--interactive` の個別選択も）同じ結果になる。手順は [docs/recipes/remove-optional-assets.md](docs/recipes/remove-optional-assets.md)。

- docs(recipes): control-room を下流の部品に当てる手順と、Banto・下流・利用アプリの責任分担をまとめた [docs/recipes/control-room-downstream.md](docs/recipes/control-room-downstream.md) を足した（Issue #1000。文書のみ）。

- chore(fixtures): v10.1.0 のタグ後の外部利用 fixture の ref を `v10.1.0` に更新した。[10.1.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `bffd2963`、`workflow_dispatch`）: [run 46368070280](https://github.com/tyaro/banto/actions/runs/46368070280)（success）。
  - タグの push（`v10.2.0`、main の `bffd2963ed5467d5685c599f1b0efe465c792bf3`）: [run 46368392467](https://github.com/tyaro/banto/actions/runs/46368392467)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。v10.1.0 から変わったのは Svelte・SvelteKit・Vite・vite-plugin-svelte（#1102・#1105）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.2                          |
    | SvelteKit          | 3.4.1                           |
    | Vite               | 8.4.0                           |
    | vite-plugin-svelte | 7.3.2                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [10.1.0] - 2026-11-29

**v10.1.0 — `BantoGrid` をページ単位で表示できるようにし（`pageSize`・`page`、#1070）、前後とページの表示だけのページ送り `Pagination` を `@banto/ui` に足した（#1070）。行全体の地を役割の色で塗る `rowTone`（#1069）、状態を色で 5 段に分けるトークン（黄の caution と、ランプ用の fill 5 段、#1068）、外部の URL を既定のブラウザで開く `openExternalUrl`（#1071、[ADR-0039](docs/adr/0039-external-url-opener.md)）、手元の PDF を資料のフォルダの中だけアプリの別窓で開く `openLocalDocument`（#1071、[ADR-0040](docs/adr/0040-local-pdf-document-window.md)）を足した。グループ見出しの件数と組み込みの集計を表示言語の書き方にし（#1075）、Glass の面で状態の文字色が 4.5:1 を割っていたのを直した（#1074）。** 既存の公開 API の削除・改名は無く、公開の union に種類も足していない（`crates/*/src`・`apps/*/core/src` の `pub` の行の削除も、`packages/*/src/index.ts` の export の削除も 0 件）。migration も増えない（v10.0.0 の DB はそのまま使える）。**minor にした理由**: 新しい部品・props・関数・トークン・省略できるメッセージのキーを足しただけで、既存のコードはそのままコンパイルでき、渡さなければ・呼ばなければ見た目も DOM も変わらない。タグを上げるだけで変わるのは次の 3 つで、どれも不具合の修正として「消費側への注意」に挙げる。

1. **グループ見出しの件数と組み込みの集計（`count`・`sum`・`avg`）の既定の書き方が、端末のロケールから 'ja' になる（#1075）**: 表示言語に合わせていなかった不具合の修正。ja の端末では見た目は同じ。ja 以外の表示言語のアプリは `messages.formatNumber` を渡す。
2. **エディタを閉じた後に失敗した保存が、grid の下の知らせに出る（#1080 のレビュー）**: これまで黙って失われていた失敗を出す修正。ページ表示を使わない既存の経路（確定した直後に行が絞り込みで消える・別のセルを開く、など）でも出る。
3. **Glass のときだけ、状態の文字色（danger・warning・success・info）がわずかに濃く（ダークは明るく）なる（#1074）**: コントラストの修正。標準の見た目と値は変わらない。

移行の手順（v10.0.0 から）:

1. 依存のタグを `v10.0.0` から `v10.1.0` に上げる（npm と Rust を同じタグに）。
2. **ja 以外の表示言語で `BantoGrid` のグループ化・集計を使うアプリ**は、`messages.formatNumber` に表示言語の整形（`(value, options) => value.toLocaleString(表示言語, options)`）を渡す。渡さなければ、桁区切り・小数点は 'ja' の書き方になる。
3. **`Required<GridMessages>`・`Required<UiMessages>` で全部のキーを実装しているコード**は、増えたキーを足す（下の A の「移行注意」。省略可の型のままなら足さなくてもコンパイルでき、日本語の既定が使われる）。
4. **Glass の画面の基準画像**と、**状態の文字色の値を自分で固定しているテスト・CSS** は、Glass の上書きに合わせて作り直す・直す。
5. コピーしたテンプレートを取り込むなら下の B。DB・既存の設定は変更なし。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 18。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、上の 3 つ（下の A の「挙動の変化」）。型エラーになるのは、下の A の「移行注意」に挙げた `Required<…>` の書き方だけ（公開の union への種類の追加は無い）。

| 経路                             | 影響                           | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| -------------------------------- | ------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり                           | `v10.0.0` → `v10.1.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加: ui（`Pagination`・`UiMessages` の `pagination*`）、grid-svelte（`pageSize`・`page`・`onPageChange`・`onPageInfoChange`・`rowTone`、`GridMessages` の `formatNumber`・`selectAllPageRows`・`inlineEditLateError`・`inlineEditLateErrorDismiss`、`GridPageInfo`・`normalizePageSize`・`pageCountOf`・`clampPage`）、theme（caution の 3 つと `-fill` の 5 つ）、admin-core（`openExternalUrl`・`checkExternalUrl`・`openLocalDocument`・`checkLocalDocumentPath` ほか）、banto-core（`local_document`）。挙動の変化: grid の件数・集計の既定の書き方（'ja'）、閉じた後に失敗した保存の知らせ、Glass の状態の文字色。 |
| B. コピーしたテンプレート        | あり                           | 外部の URL を開く配線（`openExternal.ts`・`tauri-plugin-opener`・capability）、手元の PDF を開く配線（`openLocalDocument.ts`・`local_documents.rs`・`documents_setting.rs`・設定画面の欄 `DocumentsDirCard.svelte`）、リソースの入力をドロワーかダイアログかで選ぶ設定（`settings.svelte.ts`・`ResourceListPage.svelte`・`AppearanceSection.svelte`）、grid・ページ送りの文言（`i18n.ts`・辞書）、`/ui-demo` の見本。取り込みは任意。                                                                                                                                                                                                                                                               |
| C. DB・設定・配布資産            | あり（B を取り込んだ場合だけ） | migration は増えない。設定キーの追加: `documents.dir`・`documents.allow_save_and_print`（どちらも未設定なら機能は無効・既定のまま）、UI 設定キー `ui.formPresentation`。テンプレートの capability に scope つきの `opener:allow-open-url`、`src-tauri` の直接の依存に `tauri-plugin-opener`・`webview2-com`・`windows-core`（後ろの 2 つは Windows 限定）。`tauri.conf.json` は版数のみ。                                                                                                                                                                                                                                                                                                           |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`・`@banto/grid-svelte`・`@banto/theme`・`@banto/admin-core`・`banto-core`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v10.0.0` → `v10.1.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。渡さなければ・呼ばなければ今までどおり）:
  - ui: `Pagination`（`page`・`pageCount`・`onPageChange`、任意で `pageSize`・`pageSizeOptions`・`onPageSizeChange`・`totalCount`・`hasNext`・`label`・`messages`）、`UiMessages` の `paginationLabel`・`paginationPrev`・`paginationNext`・`paginationPage`・`paginationPageChanged`・`paginationPageUnknown`・`paginationPageChangedUnknown`・`paginationPageSize`・`paginationPageSizeOption`・`paginationTotal`（どれも省略でき、既定は日本語）。
  - grid-svelte: `BantoGrid` の `pageSize`・`page`・`onPageChange`・`onPageInfoChange`（#1070。client モードだけ。`mode="server"` と `state.groupBy` があるときは `pageSize` を無視して `console.warn` を 1 回）と `rowTone`（#1069）、`GridMessages` の `formatNumber`・`selectAllPageRows`・`inlineEditLateError`・`inlineEditLateErrorDismiss`（どれも省略でき、既定は日本語・'ja'）、型 `GridPageInfo` と純関数 `normalizePageSize`・`pageCountOf`・`clampPage`、`buildGroupedView` の末尾の省略できる引数 `formatNumber`。
  - theme: `--banto-caution`・`--banto-caution-tint`・`--banto-caution-tint-text` と、`--banto-neutral-fill`・`--banto-success-fill`・`--banto-caution-fill`・`--banto-warning-fill`・`--banto-danger-fill`（#1068。既存のトークンの値は変わらない）。
  - admin-core: `checkExternalUrl`・`openExternalUrl`、定数 `OPEN_URL_COMMAND`・`DEFAULT_EXTERNAL_URL_SCHEMES`・`FORBIDDEN_EXTERNAL_URL_SCHEMES`、型 `ExternalUrlRefusal`・`ExternalUrlCheck`・`ExternalUrlCheckOptions`・`OpenExternalUrlOptions`・`OpenExternalUrlResult`（#1071 の前半）。`checkLocalDocumentPath`・`openLocalDocument`、定数 `OPEN_LOCAL_DOCUMENT_COMMAND`・`MAX_LOCAL_DOCUMENT_PATH_BYTES`、型 `LocalDocumentRefusal`・`LocalDocumentCheck`・`OpenLocalDocumentOptions`・`OpenLocalDocumentResult`（#1071 の後半）。どれも例外を投げず `{ ok, … }` を返し、`isTauri`・`invoke` は注入（`@tauri-apps/api` には依存しない）。
  - banto-core: モジュール `local_document`（`check_relative_path`・`resolve_local_document`・`probe_local_document`・`read_local_document`・`document_root_from_setting`・`check_document_root`、`LocalDocumentError`）。
- 挙動の変化（タグを上げるだけで変わるもの。コードの書き換えは要らない）:
  - **grid-svelte（#1075）**: グループ見出しの件数と組み込みの集計（`count`・`sum`・`avg`）は、端末のロケール（引数なしの `toLocaleString()`）ではなく `GridMessages.formatNumber` で整形する。既定は、ほかの既定のメッセージに合わせて 'ja'。ja の端末では見た目は同じ。
  - **grid-svelte（#1080 のレビュー）**: エディタを閉じた後に reject された保存を、表の下（一括操作バーと同じ位置）の `role="alert"` の知らせ「`<行の名前>`の`<列の見出し>`を保存できませんでした: `<message>`」と「閉じる」ボタンで出し、利用者が閉じるまで残す。知らせが無い間は DOM もレイアウトも変わらない。エディタが開いたままの失敗は今までどおりセルのエラー。成功は知らせない。
  - **theme（#1074）**: Glass のときだけ、`--banto-danger`・`--banto-warning`・`--banto-success`・`--banto-info`（ライト × Glass）と `--banto-danger`・`--banto-danger-tint-text`（ダーク × Glass）を、色相を保ったまま明度を動かした値に上書きする（値は下の「変更の一覧」）。標準の見た目と値は変わらない。
- 移行注意（ソース互換の破壊。網羅の書き方に限る）:
  1. **`Required<GridMessages>` で全部のキーを実装しているコード**: `formatNumber`・`selectAllPageRows`・`inlineEditLateError`・`inlineEditLateErrorDismiss` を足す（省略可の型のままなら足さなくてもコンパイルでき、既定が使われる）。
  2. **`Required<UiMessages>` で全部のキーを実装しているコード**: `pagination*` の 10 個を足す（同上）。
- 消費側への注意（確かめるもの）:
  1. **ja 以外の表示言語で grid のグループ化・集計を使う画面（#1075）**: 既定が端末のロケールから 'ja' の書き方に変わる。`messages.formatNumber` に表示言語の整形を渡す。ja 以外のロケールの端末で、グループ見出しの件数・集計の文字（桁区切り・小数点）をそのまま探している E2E は外れることがある。
  2. **インライン編集の保存（`onCellEdit`）が reject しうる grid（#1080 のレビュー）**: 確定した直後にエディタが閉じる経路（行が絞り込みで消える・行が削除される・server モードで読み込みから外れる・列が隠れる・別のセルを開く・ページが変わる）で失敗すると、表の下に `role="alert"` の知らせが出る。これまでは何も出なかった。同じ失敗をアプリの側でもトーストなどで出しているなら、二重の知らせにならないか確かめる。grid を含む範囲の `[role="alert"]` を数える試験は増えることがある。文言を訳すなら `inlineEditLateError`・`inlineEditLateErrorDismiss`。
  3. **Glass の画面（#1074）**: 状態の文字色がわずかに濃く（ダークは明るく）なる。Glass の画面の基準画像は作り直す。これらの値を自分で固定している CSS・テストは、Glass の上書きと合わせる。
  4. **ページ表示（`pageSize`）を使い始めるアプリ**: grid はページ送りを描かない。grid の下に `Pagination` を置き、`onPageInfoChange` の値を `pageCount`・`totalCount` に渡す。見出しの「すべて選択」は今のページの行だけを選ぶ・外す。ページが変わると開いていた編集は閉じる。server モードとグループ化では `pageSize` は効かない（server モードは provider で切り、`Pagination` を外で組む）。
  5. **`rowTone`・caution・`-fill` を使い始めるアプリ**: 見た目だけで ARIA は変えない。状態は色だけに頼らず、列の文字やアイコンでも伝える。`-fill` は上に文字を載せない状態表示用（面に 3:1）で、文字色には使わない。状態と段の対応は利用側が決める。
  6. **`openExternalUrl` を使い始めるアプリ**: 既定で開くのは `https:` だけ（`allowedSchemes` で足す）。デスクトップ版は `tauri-plugin-opener` の登録と、scope つきの `opener:allow-open-url` が要る（下の B・C。`opener:default`・`open-path`・`reveal-item-in-dir` は入れない）。
  7. **`openLocalDocument` を使い始めるアプリ**: 資料のフォルダ（設定 `documents.dir`）を設定しなければ何も開かない（`not-configured`）。ブラウザでは `unavailable`。Linux（WebKitGTK）では PDF は表示されない。保存・印刷は既定で隠す（Windows の WebView2 だけ）が、**写しを取らせない保証ではない**。フォルダの書き込み権限は運用で絞る（ADR-0040 §8）。
- 依存を上げずに留まれるか: できる（`v10.0.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まなくても、A のタグを上げたテンプレートは今までどおり動く。ただし A の「挙動の変化」「移行注意」は写しの有無によらず当たる。`git diff --stat v10.0.0 v10.1.0 -- apps/admin-template/src` の 15 ファイルと、`src` の外（`apps/admin-template/src-tauri`・`messages`、ルートの `scripts`・`e2e`）の差分で洗った一式）:
  - **外部の URL を開く（#1071 の前半、ADR-0039）**: `src/lib/banto/openExternal.ts`・`openExternal.test.ts`（新）、`src-tauri/Cargo.toml`（`tauri-plugin-opener` の 1 行）、`src-tauri/src/lib.rs`（`run()` の `.plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())`）、`src-tauri/capabilities/default.json`（scope つきの `opener:allow-open-url`）。
  - **手元の PDF を開く（#1071 の後半、ADR-0040）**: `src/lib/banto/openLocalDocument.ts`・`openLocalDocument.test.ts`（新）、`src-tauri/src/local_documents.rs`（新）、`src-tauri/src/lib.rs`（`mod local_documents;`、コマンド `local_document_open`、`.manage(local_documents::LocalDocumentWindows::default())`、URI scheme `banto-doc` の登録、`invoke_handler` への追加）、`src-tauri/Cargo.toml`（`webview2-com`・`windows-core` の 2 行。Windows 限定）、試験 `src-tauri/src/tests/local_documents.rs`（新）・`src-tauri/src/tests.rs`。
  - **資料のフォルダの設定の欄（#1071 の続き）**: `src/lib/banto/documentsDir.ts`・`documentsDir.test.ts`（新）、`src/routes/(app)/settings/DocumentsDirCard.svelte`（新）、`src/routes/(app)/settings/DataSection.svelte`（カードを置く）、`src-tauri/src/documents_setting.rs`（新）、`src-tauri/src/lib.rs`（`mod documents_setting;`、コマンド `documents_dir_get`・`documents_dir_set`）、試験 `src-tauri/src/tests/documents_setting.rs`（新）。
  - **リソースの入力をドロワーかダイアログかで選ぶ設定（#1064）**: `src/lib/settings.svelte.ts`・`settings.test.ts`、`src/lib/resource/ResourceListPage.svelte`、`src/routes/(app)/settings/AppearanceSection.svelte`。
  - **grid・ページ送りの文言（#1070・#1075・#1080 のレビュー）**: `src/lib/banto/i18n.ts`（`gridMessages()` の `formatNumber`・`selectAllPageRows`・`inlineEditLateError`・`inlineEditLateErrorDismiss`、`paginationMessages()`）・`i18n.test.ts`。
  - **見本（#1069・#1070・#1084）**: `src/routes/(app)/ui-demo/+page.svelte`（`Pagination` のカード、「BantoGrid + Pagination」のカード、`?rowTone=1` のときの行の色）。
  - **辞書**: `messages/{ja,en}.json`（`grid.selectAllPageRows`・`grid.inlineEditLateError`・`grid.inlineEditLateErrorDismiss`・`pagination.*`・`uiDemo.pagination.*`・`uiDemo.gridPaging.*`・`settings.formPresentation*`・`settings.documentsDir*`。足すだけ）。
  - **ルートのスクリプト**: `scripts/verify-architecture.mjs`（デスクトップだけのコマンド `local_document_open`・`documents_dir_set`・`documents_dir_get` を、REST の対が無いものとして登録）。
  - **E2E**: `e2e/demo/form-presentation.spec.ts`・`grid-paging.spec.ts`（新）、`e2e/demo/forms-reference.spec.ts`、`e2e/visual/theme.ts`・`visual.spec.ts`、visual の基準画像（`ui-demo`・`settings` ほか。場面 `ui-demo-grid-row-tone-*` が増える）。
- 写している下流への注意:
  - **`src/lib/banto/i18n.ts` を写している下流**: `gridMessages()` の `formatNumber` を取り込まないと、表示言語を切り替えても grid の件数・集計が 'ja' の書き方のままになる（ja と en では桁区切り・小数点は同じ）。`selectAllPageRows` ほかと `paginationMessages()` は、ページ表示・`Pagination` を使うときに辞書のキーと一緒に写す（写さなければ日本語の既定で出る）。
  - **Tauri のコマンドを足す写し**: `local_document_open`・`documents_dir_get`・`documents_dir_set` を `lib.rs` に写したら、`scripts/verify-architecture.mjs` の一覧も一緒に写す（写さないと `pnpm verify:architecture` が落ちる）。
  - **`local_documents.rs` を写す下流**: `Cargo.toml` の `webview2-com`・`windows-core` の 2 行を一緒に写す（tauri・wry が引いている版に合わせる。`Cargo.lock` の crate は増えない）。資料の窓は capability を持たない（足さない）。
  - **`tauri-plugin-opener` を足す下流**: 自前の `Cargo.lock` に crate が 33 増える（Windows のビルドに入るのは `tauri-plugin-opener` と `open` の 2 つ。残りは Linux の `zbus` の系統）。capability は scope つきの `opener:allow-open-url`（`https://*`）だけにする。
  - **`ui-demo` を写している下流**: 見本のカードが増え、`ui-demo` の基準画像は全ページ作り直しになる。
- 取り込む手順: ① 依存を `v10.1.0` に上げる。② `i18n.ts` と辞書を写す。③ 外部の URL を開くなら、`openExternal.ts`・`Cargo.toml` の 1 行・`lib.rs` の `.plugin(...)`・capability をまとめて写す。④ 手元の PDF を開くなら、`openLocalDocument.ts`・`local_documents.rs`・`documents_setting.rs`・`lib.rs` の配線・`Cargo.toml` の 2 行・設定画面の欄・`verify-architecture.mjs` をまとめて写す。⑤ 残りは機能ごとに写す。
- 詳しい手順と確認項目は [upgrading.md の例 18](docs/upgrading.md)。

### C. DB・設定・配布資産

- マイグレーション: 追加なし（v10.0.0 の DB をそのまま使え、旧版のバイナリへそのまま戻せる）。
- 設定キー（追加。B を取り込んだテンプレートだけ。どれも未設定なら今までどおり）: `documents.dir`（資料のフォルダの絶対パス。未設定・空なら機能は無効）、`documents.allow_save_and_print`（`true` のときだけ資料の窓に保存・印刷を出す）、UI 設定キー `ui.formPresentation`（`drawer` | `dialog`。既定は `drawer`。localStorage は `banto.formPresentation`）。`tauri.conf.json` は版数のみ。
- capability: テンプレートの `src-tauri/capabilities/default.json` に、scope つきの `opener:allow-open-url`（`https://*`）が増える。資料の窓（`doc-<n>`）は capability を持たない。CSP の変更なし。
- 依存: テンプレートの `src-tauri` の直接の依存に `tauri-plugin-opener`（2.x）と、Windows 限定の `webview2-com` 0.39・`windows-core` 0.62 が増える（後ろの 2 つは conventions §3 の例外の 9 件目、ADR-0040 §9。tauri・wry が引いている版で `Cargo.lock` の crate は増えない）。`banto-core` の dev-dependencies に `tempfile`（workspace にすでにある）。npm の依存の追加なし。
- 配布物: 変更なし。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture` / `cargo test` / `pnpm dev`（画面が描画される）。
2. **`BantoGrid` のグループ化・集計を使う画面で**: 件数・集計の桁区切り・小数点が表示言語の書き方であること（ja 以外の表示言語は `formatNumber` を渡した後で）。
3. **インライン編集のある grid で**: 保存が失敗する条件を作り、確定した直後にエディタが閉じる操作（別のセルを開く、など）をして、表の下に知らせが出て「閉じる」で消えること。アプリの側の知らせと二重にならないこと。
4. Glass を使うアプリ: 状態の文字色（エラー・警告・成功・情報）が読めること。基準画像を作り直す。
5. 取り込んだなら: `openExternalUrl` で `https:` の URL が既定のブラウザで開き、`http:`・`file:` などは拒まれること。資料のフォルダを設定して PDF が別窓で開き、フォルダの外・`.pdf` 以外は拒まれること。設定 → 外観の「入力の表示」でドロワーとダイアログが切り替わること。
6. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。visual の基準画像（Linux で生成）は作り直しが要ることがある。

### 変更の一覧

- fix(admin-template): `/ui-demo` の「BantoGrid + Pagination」の見本の表を、**ページの行数に合わせて伸びる高さ**にした（#1080 の後の実機確認。見本だけ。部品は変わらない）。5 行ちょうどの固定の高さだったので、列が横にはみ出す幅（320〜400px、窓の最小幅で文字 200%）では WebView2（Windows）の横スクロールバーが 17px を取って 5 行目が隠れ、縦にもスクロールが出ていた（headless の e2e はスクロールバーを描かないので見えなかった）。10・20 件のページも中でスクロールせず全部の行が見える。広い幅の 5 件の見た目は変わらない。
- feat(admin-template): **資料の窓（手元の PDF）のビューアの保存・印刷を既定で隠し**、設定で出せるようにした（#1071 の続き。[ADR-0040](docs/adr/0040-local-pdf-document-window.md) §9、レシピ [open-local-pdf.md](docs/recipes/open-local-pdf.md) §3。Windows の WebView2 だけ。macOS・Linux では何もしない）。隠すのは、ツールバーの保存・名前を付けて保存・印刷のボタン（`HiddenPdfToolbarItems`）、Ctrl+S・Ctrl+P などブラウザのショートカット（`AreBrowserAcceleratorKeysEnabled`。Ctrl+F・F5 なども一緒に効かなくなる）、右クリックのメニュー（`AreDefaultContextMenusEnabled`）。拡大縮小・ページ・検索・全画面のボタンは残る。設定のキーは **`documents.allow_save_and_print`**（`true` のときだけ出す。未設定・それ以外の値は隠す。`documents.dir` と同じ `settings_set` で書く）。読むのは資料を開く操作のたびで、資料を読み込む前に入れる（Windows では窓を非表示のまま `banto-doc://localhost/blank` で作り、設定してから資料へ移動して表示する）。設定を入れられないとき（古い WebView2 のランタイム）は開かずにエラー（`open-failed`）。**写しを取らせない保証ではない**（画面の撮影・フォルダのファイルは残る）。`apps/admin-template/src-tauri` が `webview2-com` 0.39・`windows-core` 0.62 を Windows 限定の直接の依存にした（conventions §3 の例外の 9 件目。tauri・wry が引いている版で、`Cargo.lock` の crate は増えない）。capability・CSP の変更なし。fix: 開いている資料の窓を前に出すときの読み込み直しが Windows で効いていなかったのを直した（`navigate` に `banto-doc://` を渡していた。`http://banto-doc.localhost/...` で渡す）。ADR-0040 §8 に、TOCTOU の前提（フォルダの書き込み権限は運用で絞る）のオーナーの承認を追記。テンプレートを写したアプリ（経路 B）が取り込むファイル: `apps/admin-template/src-tauri/src/local_documents.rs`・`apps/admin-template/src-tauri/Cargo.toml`（`webview2-com`・`windows-core` の 2 行）。
- feat(core, admin-template): **資料のフォルダ（設定 `documents.dir`）を設定する欄**を、設定 → データ管理に足した（#1071 の続き。管理者のデスクトップだけ。LAN のブラウザには出ない）。保存の前に「絶対パスで存在するフォルダか」を `banto_core::local_document::check_document_root` で確かめ、だめなら保存せず理由を画面に出す（空にすると機能は無効）。新しいコマンド `documents_dir_get` / `documents_dir_set`（`settings_set` と同じ管理者・同じ `settings_change` の監査でキーだけ）。フォルダ選択のダイアログは依存が増えるので持たず手入力。レシピ `open-local-pdf` と ADR-0040（日英）の「設定画面は無い」を直した。
- feat(core, admin-core, admin-template): **手元の PDF を、資料のフォルダの中だけ、アプリの別窓で開く** `openLocalDocument` を足した（#1071 の後半。追加のみ。フォルダを設定しなければ何も開かない。[ADR-0040](docs/adr/0040-local-pdf-document-window.md)（Proposed）、レシピ [open-local-pdf.md](docs/recipes/open-local-pdf.md)）。デスクトップ版（Tauri）は、コマンド `local_document_open { path }` がラベル `doc-<n>` の窓を作り、独自の URI scheme `banto-doc` が `application/pdf` で中身を返して、WebView の組み込みの PDF ビューアが表示する（閉じるのは窓の閉じるボタン）。資料のフォルダは設定 `documents.dir`（絶対パス。既存の `settings_set` で書く。管理者だけ・デスクトップだけ）で、未設定なら `not-configured`。`banto-core` に `local_document`（`check_relative_path`・`resolve_local_document`・`probe_local_document`・`read_local_document`・`document_root_from_setting`、`LocalDocumentError`）: 相対パスの文字列の規則（絶対パス・ドライブ名・UNC・`\?\`・`.` と `..` の区間・制御文字・Windows のデバイス名・`.pdf` 以外を拒む。パーセントのデコードはしない）→ `canonicalize` → 正規化したフォルダの下かをパスの要素の単位で（`docs` と `docs2` を区別。外を指すシンボリックリンク・ジャンクションを拒む）→ 256 MiB 以下 → 先頭の `%PDF-`。scheme は URL のパスを読まず、コマンドが開いた窓にその窓の資料だけを返し、要求のたびにセッション・設定・パスを確かめ直す。資料の窓は capability を持たず、ほかの URL へ移動しない。同じ資料をもう一度開くと開いている窓を前に出す（解決後の正規化したファイルで比べる。フォルダの設定を変えた後の同じ名前は別の窓）。`@banto/admin-core` に `checkLocalDocumentPath(value)`・`openLocalDocument(value, { isTauri?, invoke?, command? })` と定数 `OPEN_LOCAL_DOCUMENT_COMMAND`・`MAX_LOCAL_DOCUMENT_PATH_BYTES`、型 `LocalDocumentRefusal`・`LocalDocumentCheck`・`OpenLocalDocumentOptions`・`OpenLocalDocumentResult`（例外を投げず `{ ok, reason }`。ブラウザでは `unavailable`）。テンプレートの配線は `src/lib/banto/openLocalDocument.ts`。CSP・capability・依存の変更は無い。Linux（WebKitGTK）では PDF は表示されない。
- feat(grid): `BantoGrid` を**ページ単位で表示**できるようにした（#1070 の後半。追加のみ。`pageSize` を渡さなければ見た目も DOM も変わらない）。props: `pageSize?: number`（渡したときだけページ表示。1 以上の数でなければ無視、小数は切り捨て）・`page?: number`（1 始まり、制御された値）・`onPageChange?: (page) => void`（grid が別のページを頼むとき: 行が減って範囲の外になった → 最後のページ、絞り込み・並べ替えが変わった → 1 ページ目）・`onPageInfoChange?: ({ pageCount, rowCount }) => void`（絞り込み後の件数とページ数。最初の表示と、変わったとき）。行の流れは「絞り込み → 並べ替え → ページで切る → 仮想スクロール」で、ページの中は仮想化のまま。**grid はページ送りを描かない**（`@banto/grid-svelte` は `@banto/ui` に依存しない）: アプリが grid の下に `Pagination` を置き、`onPageInfoChange` の値を `pageCount`・`totalCount` に渡す。client モードだけ。`mode="server"` と `state.groupBy` があるときは `pageSize` を無視して `console.warn` を 1 回出す（server モードは利用側が provider で切り、`Pagination` を外で組む）。行の選択（`selectedRowIds`）はページをまたいで保ち、**見出しの「すべて選択」は今のページの行だけ**を選ぶ・外す（名前は新しい `GridMessages.selectAllPageRows(count, total)`、既定「このページの 5 件をすべて選択（全 23 件のうち）」）。ページが変わると、今のセルは同じ列のそのページの先頭の行へ、スクロールは上端へ戻り、開いていた編集は閉じて保存していない下書きを捨てる（外の `Pagination` をマウスで押すと `click` より先に入力欄の blur が来るので、打った値は今までの blur の確定と同じに `onCellEdit` へ渡る。その保存は取り消さず、失敗は次の項目の知らせに出す）。矢印・PageUp / PageDown・コピー / 貼り付けはページの中で閉じる。`aria-rowcount`・`aria-rowindex` は絞り込み後の全件の中の位置。ページの変化の読み上げは `Pagination` がする（grid は読まない）。`adjacentRow` は今までどおり全部の行をたどる。`@banto/grid-svelte` から `GridPageInfo`（型）と純関数 `normalizePageSize`・`pageCountOf`・`clampPage` を出す。テンプレートは `gridMessages()` に `selectAllPageRows`（辞書キー `grid.selectAllPageRows`）を足し、`/ui-demo` の末尾に grid と `Pagination` を組んだ見本のカード「BantoGrid + Pagination」を足した（辞書キー `uiDemo.gridPaging.*`。**`ui-demo` の全ページの基準画像が変わる**）。テンプレートを写したアプリ（経路 B）が取り込むファイル: `apps/admin-template/src/lib/banto/i18n.ts`（`selectAllPageRows` の 1 項目）・`apps/admin-template/messages/{ja,en}.json`（`grid.selectAllPageRows`）。ページ表示を使わないアプリには影響しない。
- fix(grid): **エディタを閉じた後に失敗した保存を、grid の下の知らせに出す**ようにした（PR #1080 のレビュー）。エディタを閉じても、すでに `onCellEdit` へ渡した保存は取り消されない（blur で確定した直後に、ページが変わる・行が絞り込みで消える・行が削除される・server モードで読み込みから外れる・列が隠れる・別のセルを開く）。その保存が後から reject されると、これまではどこにも出なかった。今は表の下（一括操作バーと同じ、行が動かない位置）に `role="alert"` の知らせ「`<行の名前>`の`<列の見出し>`を保存できませんでした: `<message>`」と「閉じる」ボタンを出し、利用者が閉じるまで残す（ページ・今のセル・フォーカスは動かさない。成功は知らせない。エディタが開いたままの失敗は今までどおりセルのエラー）。ページ表示では、テキスト欄で打ってから外の `Pagination` をマウスで押すと `click` より先に blur が来て保存が始まるので、この経路に当たる。追加（どちらも省略可、既定は日本語）: `GridMessages.inlineEditLateError(rowLabel, header, message)`・`inlineEditLateErrorDismiss()`。テンプレートは `gridMessages()` に 2 項目（辞書キー `grid.inlineEditLateError`・`grid.inlineEditLateErrorDismiss`）を足した。テンプレートを写したアプリ（経路 B）が取り込むファイル: `apps/admin-template/src/lib/banto/i18n.ts`・`apps/admin-template/messages/{ja,en}.json`（取り込まなくても既定の日本語で出る）。知らせが無い間は DOM もレイアウトも変わらない。
- feat(ui): 前・次のボタンとページの表示（「1 / 3」）だけのページ送り `Pagination` を足した（#1070 の前半。追加のみ）。タッチパネルの監視画面向けで、ページ番号の一覧は無い。制御された部品: `page`（1 始まり）・`pageCount`・`onPageChange(page)`、任意で `pageSize`・`pageSizeOptions`・`onPageSizeChange(size)`（両方あるときだけ件数の選択が出る）、`totalCount`（「全 N 件」）、`label`（`<nav>` の名前）、`messages`。`pageCount` が 0 のときは「0 / 0」で前・次とも disabled。`pageCount` は省略でき（総数が分からない履歴向け）、そのときは `hasNext?: boolean` で「次へ」を決め、表示は「2 ページ」、知らせは「2 ページ目」、「前へ」は `page > 1`（`page` は 1 に丸めるだけ）。ボタンは `.banto-btn` で高さが密度に追従し（touch で 48px）、狭い幅・文字の拡大では折り返す。`page` が変わると控えめな知らせ（`role="status"`）で「3 / 5 ページ」を読む（最初の表示では読まない）。フォーカスのあるボタンが端で disabled になったら、もう一方へフォーカスを移す。`UiMessages` に `paginationLabel`・`paginationPrev`・`paginationNext`・`paginationPage`・`paginationPageChanged`・`paginationPageUnknown`・`paginationPageChangedUnknown`・`paginationPageSize`・`paginationPageSizeOption`・`paginationTotal` を足した（既定は日本語、数は 'ja' の桁区切り）。テンプレートは `paginationMessages()`（`#lib/banto/i18n.js`、辞書キー `pagination.*`）で表示言語の文言を渡し、`/ui-demo` に見本のカードを足した。`BantoGrid` との統合は次の PR。
- feat(admin-core, admin-template): **外部の URL を既定のブラウザで開く** `openExternalUrl` を足した（#1071 の前半。追加のみ。既存の画面・リンクの挙動は変わらない。[ADR-0039](docs/adr/0039-external-url-opener.md)、レシピ [open-external-url.md](docs/recipes/open-external-url.md)）。`@banto/admin-core` に `checkExternalUrl(value, { allowedSchemes? })`・`openExternalUrl(value, { allowedSchemes?, isTauri?, invoke?, open? })` と定数 `OPEN_URL_COMMAND`・`DEFAULT_EXTERNAL_URL_SCHEMES`・`FORBIDDEN_EXTERNAL_URL_SCHEMES`、型 `ExternalUrlRefusal`・`ExternalUrlCheck`・`ExternalUrlCheckOptions`・`OpenExternalUrlOptions`・`OpenExternalUrlResult`。開くのは絶対 URL だけで、**既定は `https:` だけ**（`allowedSchemes` で `http:`・`mailto:` などを足せる）。`javascript:`・`vbscript:`・`data:`・`blob:`・`file:`、相対 URL、`//host/path` は常に拒む。例外は投げず `{ ok: true, url }` か `{ ok: false, reason }` を返す。Tauri の中では opener plugin（`plugin:opener|open_url`。`isTauri`・`invoke` は注入）、ブラウザでは `window.open(url, '_blank', 'noopener,noreferrer')`。テンプレートは `src-tauri` に公式の `tauri-plugin-opener`（2.x）を足し、capability は scope つきの `opener:allow-open-url`（`https://*`）だけを許す（`opener:default`・`open-path`・`reveal-item-in-dir` は入れない。`<a target="_blank">` を自動で回す plugin の script は切ってある）。CSP の変更なし。npm の依存の追加なし。`Cargo.lock` に増える crate は 33（Windows のビルドに入るのは `tauri-plugin-opener` と `open` の 2 つ。残りは Linux の `zbus` の系統）。**手元の PDF・ファイルを開く口はまだ無い**（#1071 の後半、次の PR）。テンプレートを写したアプリ（経路 B）が取り込むファイル: `apps/admin-template/src/lib/banto/openExternal.ts`・`apps/admin-template/src/lib/banto/openExternal.test.ts`・`apps/admin-template/src-tauri/Cargo.toml`（`tauri-plugin-opener` の 1 行）・`apps/admin-template/src-tauri/src/lib.rs`（`run()` の `.plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())`）・`apps/admin-template/src-tauri/capabilities/default.json`（`opener:allow-open-url` の scope つきの項目）。取り込まないアプリには影響しない。
- fix(theme): Glass の面（半透明の surface / raised）の上で、既存の状態の文字色が 4.5:1 を割っていたのを直した（#1074）。背景の光を重ねたモデルで、最悪のブランド色相・カードの位置で 4.1〜4.3:1 まで下がっていた。**標準の見た目と値は変わらない**。`banto-glass.css` が Glass のときだけ、色相を保ったまま明度（warning・success・danger の一部は彩度もわずかに、sRGB に収めるため）を動かした値に上書きする。ライト × Glass: `--banto-danger` `oklch(0.572 0.215 27)` → `oklch(0.545 0.215 27)`、`--banto-warning` `oklch(0.555 0.132 58)` → `oklch(0.529 0.126 58)`、`--banto-success` `oklch(0.525 0.148 149)` → `oklch(0.504 0.142 149)`、`--banto-info` `oklch(0.54 0.105 235)` → `oklch(0.516 0.105 235)`。ライトの 4 つは `:not([data-theme='dark'])` を付けた block に置き、ダーク × Glass の warning・success・info は標準のダークの値のまま。ダーク × Glass: `--banto-danger` `oklch(0.69 0.199 25)` → `oklch(0.709 0.183 25)`、`--banto-danger-tint-text`（とそれを使う `--banto-danger-tint`）`oklch(0.78 0.12 22)` → `oklch(0.806 0.12 22)`。**消費側への注意**: Glass のときだけ、状態の文字色がわずかに濃く（ダークは明るく）なる。Glass の画面の基準画像が変わる。これらの値を自分で固定している場合は、Glass の上書きと合わせる。`contrast.test.ts` は、背景の光と面の合成を theme ごとに 1 度だけ計算して使い回すようにし（Glass の試験の合計が約半分）、既存の状態の文字色・ダークの tint-text も Glass の面で 4.5:1 以上を固定した。README「状態の段のトークン」の保証の範囲も、既存の状態の文字色にそろえた。
- feat(grid-svelte): `GridMessages.formatNumber(value, options?)` を足した（#1075）。グループ見出しの件数と組み込みの集計（`count`・`sum`・`avg`）の整形に使う。既定は他の既定のメッセージに合わせて 'ja'。テンプレートは `gridMessages()` で表示言語（`getLocale()`）を渡す。fix(grid-svelte): グループ見出しの件数と組み込みの集計が、端末のロケール（引数なしの `toLocaleString()`）ではなく表示言語の書き方になる（#1075）。**消費側への注意**: 既定が端末のロケールから 'ja' の書き方に変わる。ja 以外の表示言語なら `messages.formatNumber` を渡す。`buildGroupedView` の末尾に省略できる引数 `formatNumber` を足した。
- feat(theme): 状態を色で 5 段に分けるトークンを足した（追加のみ。既存のトークンの値と画面は変わらない。#1068）。並びは neutral < success < caution < warning < danger。(1) 黄の段 **caution**: `--banto-caution`（文字色）・`--banto-caution-tint`・`--banto-caution-tint-text`（warning と同じ組。ライト `oklch(0.52 0.104 104)`・`oklch(0.955 0.1 107)`・`oklch(0.47 0.095 102)`、ダーク `oklch(0.87 0.175 100)`・18% の膜・`oklch(0.91 0.16 106)`）。今の `--banto-warning`（琥珀〜オレンジ）だけでは黄とオレンジを両方は表せなかった。(2) ランプ・アイコン・帯の色 `--banto-neutral-fill`・`--banto-success-fill`・`--banto-caution-fill`・`--banto-warning-fill`・`--banto-danger-fill`: 上に文字を載せない状態表示用で、面（bg / surface / raised、glass の surface / raised）に 3:1 以上（WCAG 1.4.11）。文字の 4.5:1 より緩いので黄が黄のまま残る（ライトの 4.5:1 の黄はオリーブ色になる）。`-solid`（ボタンの地）とは別で、上に載せる文字色は無い。色相は固定でブランドに追従しない（neutral だけニュートラルの 10 段）。caution と warning は、文字色・tint-text・fill のどれも OKLab 距離 0.09 以上、fill は色相の差 40 度以上を `contrast.test.ts` で固定した。**状態と段の対応は利用側が決める。色だけに頼らず、アイコン・文字を併記する**（README「状態の段のトークン」）。`StatusBadge`・grid の `tone` には段を足していない。glass の上書きは不要（状態色は glass で変えていない）。

- feat(admin-template): リソースの一覧から開く行の詳細（編集・履歴。新規作成は今までどおりページで開く）を**ドロワーで出すかダイアログで出すか**を、設定 → 外観の「入力の表示」で利用者ごとに選べるようにした（追加。既定は従来どおりドロワーで、既定のままなら見た目も挙動も変わらない）。`ResourceListPage.svelte` が設定に応じて `Drawer` と `Modal`（同じ props）を出し分ける。保存先は localStorage `banto.formPresentation` と UI 設定キー `ui.formPresentation`（値 `drawer` | `dialog`。不正な値は既定に戻る）。共通パッケージ（packages/*）の変更なし。テンプレートを写したアプリ（経路 B）が取り込むファイル: `apps/admin-template/src/lib/settings.svelte.ts`・`apps/admin-template/src/lib/resource/ResourceListPage.svelte`・`apps/admin-template/src/routes/(app)/settings/AppearanceSection.svelte`・`apps/admin-template/messages/{ja,en}.json`（`settings.formPresentation*` の 4 キー）。
- chore(fixtures): v10.0.0 のタグ後の外部利用 fixture の ref を `v10.0.0` に更新した。[10.0.0] に「検証した組み合わせ」を追記。
- feat(grid): `BantoGrid` に、**行全体の地を役割の色で塗る** `rowTone?: (row) => CellTone | undefined` を足した（#1069。追加。指定しなければ見た目も DOM も変わらない）。警報・履歴の一覧で、行を重要度で塗るための物。地は theme の tint のトークン（`--banto-<tone>-tint`、neutral は `--banto-surface-subtle`）で、行の文字は `--banto-text` のまま（明・暗・Glass で 4.5:1 以上を試験で固定）。ホバーは tint を面の色へ 40% 戻す（地が淡くなる）。選択中の行は、ほかの選択中の行と同じ選択の地にし、tone はチェックボックスのセルの左端の帯（`--banto-<tone>`）で残す。固定したセルにも同じ地を重ねる（`rowClass` の独自の背景は今までどおり固定したセルに出ない）。tone 付きの行（選択中を除く）では、セルの `tone` の文字は `-tint-text` に、`link` は本文の色と下線に、バッジは面の色の地に替わる。行には `data-row-tone` が付く（セルの `data-tone` とは別）。見た目だけで、ARIA は変えない: 状態は列の文字やアイコンでも伝えること。`rowClass` と併用できる。ui-demo の出荷のグリッドは `/ui-demo?rowTone=1` のときだけ行を塗る（基準画像の場面 `ui-demo-grid-row-tone-*` を追加。既存の基準画像は変わらない）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `e5a6101f`、`workflow_dispatch`）: [run 46235890504](https://github.com/tyaro/banto/actions/runs/46235890504)（success）。
  - タグの push（`v10.1.0`、main の `e5a6101fcaa27171295a5169a46fcf8a2dd13e73`）: [run 46236050901](https://github.com/tyaro/banto/actions/runs/46236050901)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った。v10.0.0 から変わっていない）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.1                          |
    | SvelteKit          | 3.4.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [10.0.0] - 2026-11-28

**v10.0.0 — モーダルな層（`Modal`・`Drawer`・`ConfirmDialog`・`CommandPalette`・`ThreePaneLayout` の重ねたペイン）の外側を `inert` にした（#1055、[ADR-0038](docs/adr/0038-modal-backdrop-inert.md)）。`BantoGrid` を NVDA で読める形にそろえた（#1016・#1034・#1035・#1036: 今のセルの `aria-activedescendant`、Tab の止まり場、列見出し・絞り込みのボタンの名前、画面の外の今のセルへのキー）。pop-out のパネルの窓の直し（#1013・#1014・#1015・#1019・#1021・#1024、plugin のコマンド `list`・`close` と `background`）、デスクトップ版の二重起動の防止（#1028・#1046）、文字 200%・幅 320px の崩れ（#1044・#1047・#1056）、dock の外周のガイドボタン（#1043・#1058）ほか。** 版の種類: major。理由: 公開 API の削除・改名は無いが、**既存のコードを書き換えずにタグだけ上げても、実行時の挙動・意味が変わる**ものが 3 つある（[docs/publishing.md](docs/publishing.md)「バージョニング規約」の「既存の機能のままで実行時の値・意味が変わるものは `major`」）。

1. **モーダルの外側が `inert` になる（#1055）**: `Modal`・`Drawer`・`ConfirmDialog`・`CommandPalette`（と `ThreePaneLayout` の重ねたペイン）が開いている間、その外側はクリックも Tab も届かず、支援技術からも外れる。**トーストのアクション（「取り消し」など）も押せない**（文は読まれる）。
2. **`BantoGrid` で今のセルが画面の外にあるとき、操作のキーの 1 回目はスクロールと知らせだけ（#1036）**: `onRowClick`・`onRowContextMenu`・編集の開始・行の選択・グループの開閉は呼ばれない。
3. **`GridMessages.filterAriaLabel` は絞り込みのポップオーバー（dialog）の名前だけに使う（#1035）**: 見出しの絞り込みのボタンの名前は新しいキー `filterButtonLabel`（既定「絞り込み」）で、`filterAriaLabel` を渡していてもボタンの名前には使われない。

公開 API の削除・改名は無い（`crates/*/src` の `pub` の行の削除は、`banto-tauri-panel` の `pub use config::{…}` に名前を足した書き直しだけ。`packages/*/src/index.ts` の export は並べ替えと追加だけ）。migration は増えない（v9.3.0 の DB はそのまま使える）。

移行の手順（v9.3.0 から）:

1. 依存のタグを `v9.3.0` から `v10.0.0` に上げる（npm と Rust を同じタグに）。
2. **モーダルが開いている間に、その外側を操作させている画面を洗う。** 常に手前のツールバーなど、モーダルより上に描いて開いている間も使わせたい要素には `data-modal-exempt` を付ける。**期限付きの取り消しをトーストのボタンにだけ出している画面**は、猶予中にモーダル（コマンドパレットを含む）を開かせない・モーダルの間はタイマーを止める・取り消しをモーダルの中からも使えるようにする、のどれかで取り消しを保証する。
3. **「セルを選ぶ → スクロールで離れる → Enter」の 1 回で行が開く前提の手順・E2E** は、Enter を 2 回にするか、スクロールで離れないように直す。
4. **`messages.filterAriaLabel` を渡しているアプリ**は、ボタンの名前を訳すなら `filterButtonLabel` を足す。絞り込みのボタンを「商品名の絞り込み」のような名前で探している E2E は、列見出しから辿る形に直す。
5. **型検査で落ちるもの**（下の A の「移行注意」）を直す: `DockLayoutStore` の自前の実装・モック（`commit` の戻り値が Promise）、`Required<GridMessages>`（`scrolledToActiveCell` ほか）、`PanelPopOut` の自前の実装（`closeWindows` ほか）、Rust の `PanelConfig` の `..` なしの構造体リテラルと `ConfigError` の `_` なしの `match`。
6. **pop-out を使うアプリ**は、capability に `"banto-tauri-panel:allow-list"`・`"banto-tauri-panel:allow-close"` を足す（`allow-open` の隣）。
7. コピーしたテンプレートを取り込むなら下の B。DB・設定は変更なし。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 17。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、上の 3 つと、下の A の「挙動の変化」に挙げたもの。型エラーになるのは、下の A の「移行注意」に挙げた自前の実装・モック・網羅の書き方だけ（公開の union への種類の追加は、Rust の `ConfigError::InvalidBackground` の 1 つ）。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| -------------------------------- | ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v9.3.0` → `v10.0.0`（npm と Rust を同じタグに）。**モーダルの外側の `inert`・grid の画面の外の今のセルへのキー・`filterAriaLabel` の意味（major の理由）。** API の削除・改名は無い。追加: ui（`trackModalLayer`・`MODAL_EXEMPT_ATTR`・`ThreePaneLayout` の `overlayClose`）、grid-svelte（`label`・`GridMessages` のキー）、dock-svelte（`overlayInset`・`visibleHostRect` ほか・`commit` の戻り値）、admin-core（`listPanelWindows`・`closePanelWindow`・`createPanelPopOut` の `storage`・`closeWindows` ほか）、charts（軸ラベルの配置の関数）、`banto-tauri-panel`（コマンド `list`・`close`、`background`）。 |
| B. コピーしたテンプレート        | あり | デスクトップ版の単一起動（`instance_guard.rs`）、pop-out の配線（`popout.ts`・ダッシュボード・capability）、`app.html`・`hooks.server.ts`（読み込み中の文言）、知らせの要素と操作部の分離（`ConnectionBanner` ほか）、衝突ダイアログ・KPI の 200% 対応、表示言語の桁区切り、辞書。取り込みは任意（下の B）。                                                                                                                                                                                                                                                                                                         |
| C. DB・設定・配布資産            | なし | migration・設定キーの追加は無い。`tauri.conf.json` は版数のみ。デスクトップ版の単一起動を取り込んだアプリは、データフォルダに `*.lock`・`*.port` の小さいファイルが増える。                                                                                                                                                                                                                                                                                                                                                                                                                                          |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`・`@banto/grid-svelte`・`@banto/dock-svelte`・`@banto/admin-core`・`@banto/charts`・`@banto/theme`・`@banto/forms`・`@banto/attachments`・`@banto/touch-keys-svelte`・`banto-tauri-panel`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v9.3.0` → `v10.0.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。渡さなければ・呼ばなければ今までどおり）:
  - ui: `trackModalLayer`・`ModalLayerOptions`・`MODAL_EXEMPT_ATTR`（`data-modal-exempt`）、`ThreePaneLayout` の `messages.overlayClose`（既定「閉じる」）。
  - grid-svelte: `BantoGrid` の `label`、`GridMessages` の `filterButtonLabel`・`scrolledToActiveCell`・`selectColumnLabel`・`gridLabel`（どれも省略でき、既定は日本語）。
  - dock-svelte: `DockHost`・`ThreePaneDock` の `overlayInset`（型 `OverlayInset`）、`visibleHostRect`・`edgeGuideRect`・`insetViewport`、型 `DockLayoutSaveOutcome`。
  - admin-core: `PANEL_LIST_COMMAND`・`PANEL_CLOSE_COMMAND`・`listPanelWindows`・`closePanelWindow`、`createPanelPopOut` の `storage`（型 `PanelPopOutStorage`）・`background`・`restore` の戻り値（型 `PanelRestoreSaved`）と、戻り値の `isPoppedOut`・`subscribe`・`focus`・`closeWindows`（型 `PanelWindowsClosed`・`PanelWindowsCloseOptions`）。
  - charts: 軸ラベルの配置の関数（`placeEdgeLabel`・`fitBandLabels`・`thinValueLabels` ほか）と型 `BandLabel`。
  - banto-tauri-panel: コマンド `list`・`close`（permission `allow-list`・`allow-close`）、`open` の省略可の引数 `background` と `Builder::background`・`parse_background`・`BackgroundError`、`title::document_title_script`。
- 挙動の変化（タグを上げるだけで変わるもの。コードの書き換えは要らない）:
  - **ui（major の理由、#1055）**: `Modal`・`Drawer`・`ConfirmDialog`・`CommandPalette` が開いている間、その外側の要素は `inert`（これまではスクリムとフォーカスの閉じ込めだけ）。`role="dialog"`・`role="menu"`・`data-esc-layer` を名乗る、モーダルより上の層は自動で外れる。知らせの要素（`role="status"` など）は読み上げのため残すが、その中の操作部（トーストのアクション・閉じるボタンを含む）はモーダルの間 `inert`。
  - **ui（#1055・#1045）**: `ThreePaneLayout` の幅が狭いときに重ねて開いたペイン（モーダルの引き出し）は、`role="dialog"`・`aria-modal="true"` の真のモーダルになる。Tab は中に閉じ込め、外はすべて `inert`、✕ が付き、開いたときの最初のフォーカスは ✕。開いている間は `hasVisibleModalLayer()` が真で、`shortcut.ts` のショートカット（Ctrl+K など）は効かない。非モーダルの引き出し（`leftDrawerModal` / `rightDrawerModal` が false）と幅が広いときは変わらない。
  - **ui・forms・attachments（#1055 の前段）**: `ErrorState` の `action` のボタンは `role="alert"` の外（兄弟）に出る。`AttachmentsPanel`・`FileField` の読み込み失敗のボタンも知らせの要素の外。見た目と読み上げの内容は変えない。
  - **grid-svelte（major の理由、#1036）**: 今のセルが画面の外（仮想化の描画範囲の外・見える範囲の外・貼り付く見出しの裏）にあるとき、操作のキーの 1 回目は、今のセルまでスクロールして `role="status"` で知らせるだけ。押したままの自動リピートでは操作しない。移動のキーとコピーは変わらない。
  - **grid-svelte（major の理由、#1035）**: 見出しの絞り込みのボタンの名前は「絞り込み」だけ（今までは「商品名の絞り込み」）。`filterAriaLabel` はポップオーバーの名前専用。データのセルは `click` の capture のリスナーを持たない（`.scroll-content` に 1 つ）。
  - grid-svelte（#1016）: 外枠に `aria-activedescendant`、データのセルとグループ見出しの行に `id`。Tab で外枠に入ると、見えている最初の行の最初の列へカーソルを置く（その後の最初の矢印キーはそこから 1 つ動く）。Tab の止まり場は「本文 1 つ・見出し 1 つ・一括操作バー」で、行の中のフォーカスできる要素にはいつも `tabindex="-32768"` と `data-banto-grid-tabindex` が付く。見出しは roving tabindex（←/→）で、中を `role="toolbar"` で包む。列見出しの名前は列名だけ、外枠に名前が付き、件数は桁区切りになる。知らせの領域（`role="status"`）を常に置く。今のセルの行が描画範囲の外にある間、`.row` が 1 つ多い（`.row.outside-window`）。
  - grid-svelte（#1034）: 範囲を広げていないあいだ、セルに `aria-selected` 属性が無い。
  - dock-svelte（#1043）: viewport より縦に長い dock では、ドラッグ中の外周のガイドボタンが、host のうち画面に見えている範囲に出る（host がすべて見えているときは今までどおり）。引き出した pane（flyout）は浮動 window の層より前に出る。
  - theme・ui（#1044）: `.banto-btn` / `.banto-btn--sm` は高さ固定をやめて `min-height`（文字が折り返すと枠が伸びる）。`Modal` は幅 480px 以下で余白を詰める。
  - charts（#1047・#1056）: 幅が足りないとき・文字 200% のとき、軸のラベルを間引く・内寄せにする・省略する。ゲージの半径の下限が変わる。visual の基準画像を持つアプリは、狭いカード・200% の画像の作り直しが要ることがある。
  - banto-tauri-panel（#1024 の続き）: パネルの窓の文書の題名を、最初から窓の題名にする（capability は増えない。コマンドの引数・戻り値も変わらない）。
- 移行注意（ソース互換の破壊。自前の実装・モック・網羅の書き方に限る）:
  1. **`DockLayoutStore` を自分で実装・モックしている型**: `commit` の戻り値を `Promise<DockLayoutSaveOutcome>` に合わせる（`void` を返す実装は型検査で落ちる。呼ぶ側は戻り値を受けなくてよい）。
  2. **`Required<GridMessages>` で全部のキーを実装しているコード**: `scrolledToActiveCell`・`filterButtonLabel`・`selectColumnLabel`・`gridLabel` を足す（省略可の型のままなら足さなくてもコンパイルでき、日本語の既定が使われる）。
  3. **`PanelPopOut` を自分で実装している（モックなど）コード**: `closeWindows`（と `isPoppedOut`・`subscribe`・`focus`）を足す。
  4. **Rust の `PanelConfig` を `..` なしの構造体リテラルで作っているコード**: 新しい欄 `background` で落ちる（`..PanelConfig::default()` を使う）。**`ConfigError` を `_` なしの `match` で列挙しているコード**: `InvalidBackground` の分岐か `_` を足す。
- 消費側への注意（確かめるもの）:
  1. **モーダルの間に外側を操作させている画面**: モーダルより上に描いて使わせたい要素に `data-modal-exempt`。アプリ自作のモーダルな層（`aria-modal="true"` と `attachFocusTrap`）は、開いている間 `trackModalLayer(要素)` を呼ぶと同じ背景の管理に入る（呼ばなくても動くが、その層の外側は `inert` にならない）。
  2. **トーストのアクションに期限付きの取り消しを出している画面**: モーダル（コマンドパレットを含む）の間は押せず、タイマーは進む。猶予中の取り消しを保証する（移行の手順 2）。
  3. **`ThreePaneLayout` の重ねたペイン**: ✕ の文言を訳すなら `messages` に `overlayClose`。重ねたペインを開いたまま枠の外（ヘッダーなど）を操作させたいアプリ、中身から外の要素へ Tab で出る前提の作りがあるアプリは、`leftDrawerModal` / `rightDrawerModal` を false にする。
  4. **`ErrorState` の `action` のボタンを `getByRole('alert')` の中から探す試験**: 外から（`getByRole('button', { name })`）探す。
  5. **grid の画面の外の今のセル**: 「セルを選ぶ → スクロールで離れる → Enter」の 1 回で行が開く前提の手順・E2E を直す。
  6. **grid の絞り込みのボタンを名前で探すコード・テスト**: `getByRole('columnheader', { name: '商品名' }).getByRole('button', { name: '絞り込み' })` のように列見出しから辿る。`filterAriaLabel` を渡しているアプリは `filterButtonLabel` を足す。
  7. **grid の名前・件数の文字で探す E2E**: `'価格の絞り込み'` を含む名前で見出しを探すもの、1,000 以上の件数を `/該当する全\d+件を選択/` のように探すものは外れる。`getByLabelText('列名')` は列見出しにも当たる。自前の `GridMessages` で件数の文を書いているアプリは、揃えるなら `count.toLocaleString(表示言語)` を通す。
  8. **grid の Tab の順に頼る手順・E2E**: 「Tab で行のボタン・リンク・チェックボックスへ進む」「見出しの部品を Tab で順に進む」は、今のセルからのキー（Space / Enter / F2）と見出しの ←/→ に直す。行の部品を `[tabindex="0"]` で探すコードは役割や `data-*` で探す。
  9. **grid の `aria-selected`・`aria-live`・`.row` を数えるテスト**: `[role="gridcell"][aria-selected="false"]` やクリック直後の `[aria-selected="true"]` は属性なしになる。grid を含む範囲の `[aria-live="polite"]` は 2 つ見つかることがある。`.row` は `.row:not(.outside-window)` で数える。セルの `id` の形は公開の約束ではない（セルは `data-cell-row`・`data-cell-field` で探す）。
  10. **dock の上に固定・sticky のヘッダーやバーを重ねている画面**: `overlayInset={() => ({ top: document.querySelector('header')?.getBoundingClientRect().bottom })}` のように渡す（下に被さるものは `bottom`）。渡さなければ、その下に外周のボタンが入ることがある。
  11. **外周のボタンの位置を「host の辺の真ん中」と決め打ちしている E2E**（`hostBox.y + hostBox.height / 2` へドラッグする、など）: dock が画面に収まっていないと当たらない。`.guide-button.outer[data-dock-edge="left"]` などの `boundingBox()` で聞く。引き出した pane と浮動 window が重なる画面の基準画像は作り直す。
  12. **pop-out を使うアプリの capability**: `"banto-tauri-panel:allow-list"`・`"banto-tauri-panel:allow-close"` を足す。足さなくても今までどおり動くが、`list` が失敗して「窓に出したままメインを閉じたパネルを次の起動で dock に戻す」直し（#1013）が効かず、`closeWindows`・`closePanelWindow` は失敗する（窓は開いたまま）。
  13. **`createPanelPopOut` を自分で配線しているアプリ**: `storage` を渡すと次の起動で戻る。`connect()` は保存した dock のレイアウトを読み終えてから呼ぶ。パネルを dock に入れ直す操作（配置のリセットなど）は、適用された後で `popOut.closeWindows()` を呼ぶ。dock の配置を provider に保存しているなら、`restore` から「保存できた」の Promise を返す。`PanelPopOutStorage` の `load` は、後から届いた保存の確認のときにも呼ばれる。窓の背景色は `background` を渡すと効く（[panel-windows.md](docs/recipes/panel-windows.md)）。
- 依存を上げずに留まれるか: できる（`v9.3.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まなくても、A のタグを上げたテンプレートは今までどおり動く。ただし A の「挙動の変化」「移行注意」は写しの有無によらず当たる。`git diff --stat v9.3.0 v10.0.0 -- apps/admin-template/src` で洗った一式）:
  - **デスクトップ版の二重起動の防止（#1028・#1046）**: `src-tauri/src/instance_guard.rs`（新）、`src-tauri/src/lib.rs`（`mod instance_guard;`・`run()` の最初の `.plugin(instance_guard::init())`・`setup` の `InstanceGuards` の確認）。
  - **pop-out の配線（#1013・#1014・#1015・#1019・#1021）**: `src/lib/banto/popout.ts`（`createLayoutSaveWatch`・`readPageBackground`・`cssColorToHex` ほか）・`popout.test.ts`（新）、`src/lib/banto/dashboardLayout.ts`（`DASHBOARD_POPOUT_STORAGE_KEY`）、`src/routes/(app)/dashboard/+page.svelte`（`reportLayout`・`restore`・`resetDockLayout`・表示メニュー）、`src/routes/panel/[id]/+page.svelte`、`src-tauri/capabilities/default.json`（`allow-list`・`allow-close`）。
  - **読み込み中の文言と「クリック可能」の直し（#1024）**: `src/app.html`（`#banto-boot-status`・`<meta name="banto-locales">`・`role="presentation"`・`<style>`）、`src/hooks.server.ts`（新。`transformPageChunk`）、`src/routes/+layout.svelte`。
  - **知らせの要素と操作部の分離（#1055 の前段）**: `src/lib/components/ConnectionBanner.svelte`・`StartupSplash.svelte`、`src/routes/+error.svelte`、`src/lib/resource/ResourceServerGrid.svelte`・`ResourceListPage.svelte`、`src/routes/(app)/settings/LanReachCheckPanel.svelte`（`issuedUrl`・`recordList` の snippet は無くなった）。試験は `src/lib/liveRegionControls.test.ts`（新）。
  - **文字 200%・幅 320px（#1044）**: `src/lib/resource/ConflictDialog.svelte`、`src/lib/components/DashboardKpiStrip.svelte`・`Header.svelte`、`src/lib/banto/dashboardKpis.ts`。
  - **未保存のメモの確認（#1042）と IME の見張り（#1012）**: `src/lib/banto/dashboardMemo.svelte.ts`・`dashboardMemo.test.ts`（新）、ダッシュボードの `+page.svelte`。
  - **表示言語の桁区切り（#1016・#1037）と grid の名前**: `src/lib/banto/i18n.ts`（`formatCount`・`gridMessages()`）・`i18n.test.ts`（新）、`src/lib/resource/ResourceClientGrid.svelte`・`ResourceServerGrid.svelte`（`label`）・`ResourceHistory.svelte`、`src/lib/banto/resources/items.ts`、`src/lib/components/dashboard/` の各ウィジェット、`src/routes/(app)/audit-log/+page.svelte`・`chart-gallery/`・`settings/DataSection.svelte`・`tree/workspace/+page.svelte`・`ui-demo/+page.svelte`。
  - **辞書**: `messages/{ja,en}.json`（`grid.filterButtonLabel`・`grid.selectColumnLabel`・`grid.gridLabel`・`resource.gridLabel` ほか。足すだけ）。
  - **ルートのスクリプト**: `scripts/scaffold.mjs`・`scripts/rename.mjs`・`scripts/verify-architecture.mjs`。
  - **E2E**: `e2e/grid-filter-button.ts`（新。`filterButton()`）、`e2e/demo/dock-guides-on-screen.spec.ts`・`grid-active-row-kept.spec.ts`・`grid-tab-stops.spec.ts`（新）、`e2e/visual/boot-status.spec.ts`・`grid-sticky-header.spec.ts`・`panel-window-sr.spec.ts`・`reflow-200.spec.ts`（新）、`e2e/tests/smoke.spec.ts`、visual の基準画像。
- 写している下流への注意:
  - **`instance_guard.rs` を写している下流（#1028 を先に取り込んだアプリ）**: #1046 の変更（`remove_other_keys_files`・`single_instance_key_prefix`・`clean_key_part`、ファイル名の定数、`reguard_single_instance`・`activate_data_holder`・`DataHolder`・`ask_activation`、`guard_single_instance` の引数、`init()` の順序）を含めて写し直す。`lib.rs` の変更は無い。`remove_other_keys_files` はデータフォルダのロックを持っている間にだけ呼ぶ。
  - **`instance_guard.rs` を新しく写すアプリ**: DB のファイル名を変えているなら `instance_guard::DB_FILE_NAME` を合わせる。同じ DB を 2 つのデスクトップのプロセスで開く運用はできなくなる。ロックを持たない旧版（#1028 より前）との間には排他が効かないので、**旧版をすべて終了してから**新しい版を起動する。`banto-serve` はこのロックを取らない。
  - **`app.html` を写すなら `hooks.server.ts` を必ず一緒に**: `app.html` だけを写すと、配信する HTML に `%banto.…%` が残り、保存済みの言語を初期表示で `ja` に落とし、読み込み中の文言も空のままになる。すでに `src/hooks.server.ts` を持つ下流は、ファイルを置き換えず、その `handle` の `resolve(event, { transformPageChunk })` に同じ置き換えを足す。「クリック可能」の直し（`%sveltekit.body%` を包む `<div>` の `role="presentation"`）は、`app.html` がアプリの持ち物なので自分で写す。
  - **`ConnectionBanner.svelte`・`StartupSplash.svelte`・`routes/+error.svelte`・`ResourceServerGrid.svelte`・`ResourceListPage.svelte`・`LanReachCheckPanel.svelte` を写している下流**: 写し直す（知らせの要素の中に操作部を残した写しは、A を上げた後、モーダルの間その操作部の扱いがテンプレートと揃わない）。`data-testid="connection-region"` は外側の要素のまま。`StartupSplash` の「再接続」を `getByRole('alert').getByRole('button')` で探している E2E は `getByRole('button', { name: '再接続' })` にする。
  - **grid の辞書**: `messages/{ja,en}.json` の `grid.filterButtonLabel` ほかと `i18n.ts` の `gridMessages()` を取り込まないと、英語の表示でも絞り込みのボタン・知らせが日本語の既定で読まれる。`ResourceClientGrid`/`ResourceServerGrid` の `label` も一緒に写す。
- 取り込む手順: ① 依存を `v10.0.0` に上げる。② pop-out を使うアプリは capability の 2 行と `popout.ts`・ダッシュボードの配線をまとめて写す。③ `app.html`・`hooks.server.ts`・`+layout.svelte` は 3 つ一緒に写す。④ 単一起動は `instance_guard.rs` と `lib.rs` の 3 か所を写す。⑤ 残りは機能ごとに写す。
- 詳しい手順と確認項目は [upgrading.md の例 17](docs/upgrading.md)。

### C. DB・設定・配布資産

- マイグレーション: 追加なし（v9.3.0 の DB をそのまま使え、旧版のバイナリへそのまま戻せる）。
- 設定キー: 追加・変更なし。`tauri.conf.json` は版数のみ。
- capability: テンプレートの `src-tauri/capabilities/default.json` に `banto-tauri-panel:allow-list`・`banto-tauri-panel:allow-close` が増える。
- データフォルダ: 単一起動（`instance_guard.rs`）を取り込んだデスクトップ版では、`app_data_dir()` に `*.lock`・`*.port` の小さいファイルが増える。ほかの版の分は、正常に起動した側が片付ける（#1046）。手で消してよいのは、デスクトップ版がすべて止まっているときだけ。
- 配布物: 変更なし。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture` / `cargo test` / `pnpm dev`（画面が描画される）。
2. **モーダルを開く画面で**: 開いている間に外側（ヘッダー・サイドバー・トーストのボタン）が押せないこと、`data-modal-exempt` を付けた要素は押せること、閉じるとフォーカスが元へ戻ること。期限付きの取り消しがある画面は、猶予中にコマンドパレットを開いても取り消しを失わないこと。
3. **`BantoGrid` を使う画面で**: セルを選んでスクロールで離れて Enter を押すと、1 回目は今のセルへ戻るだけで、2 回目で行が開くこと。絞り込みのボタン・並べ替え・Tab の順（本文 1 つ・見出し 1 つ）が期待どおりであること。
4. pop-out を使うアプリ: 窓に出したままメインを閉じて起動し直すとパネルが dock に戻ること、「レイアウトを既定に戻す」で窓が閉じて二重にならないこと。
5. 単一起動を取り込んだデスクトップ版: 同じ版の 2 つめを起動すると、2 つめは起動せず、起動中の窓が前に出ること。
6. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。visual の基準画像（Linux で生成）は作り直しが要ることがある。

### 変更の一覧

- fix(ui, touch-keys-svelte, admin-template): **`ThreePaneLayout` の幅が狭いときに重ねて開いたペイン（モーダルの引き出し）を、真のモーダルにした**（#1055、#1045 で見送った分。[ADR-0038](docs/adr/0038-modal-backdrop-inert.md)）。開いている間、ペインは `role="dialog"`・`aria-modal="true"`（名前はペインの名前）になり、**ペインの外はすべて `inert`**（枠の中央・帯だけでなく、枠の外のアプリのヘッダーやサイドバーも。クリックも Tab も届かず、支援技術からも外れる）。ペインの上端に「閉じる」✕ を置いた（中にフォーカスできる要素が無いペインでも Esc 以外で閉じられる。Esc と背景のクリックもそのまま）。最初から開いた状態で始めたときも、フォーカスは中へ入る。非モーダルの引き出し（`leftDrawerModal` / `rightDrawerModal` を false）と幅が広いときは変わらない。あわせて、**モーダルな層の外側を `inert` にする仕組みを `layering.ts` の 1 か所にまとめ**（層の約束 8、新規 export `trackModalLayer`・`MODAL_EXEMPT_ATTR`・型 `ModalLayerOptions`）、`Modal`・`Drawer`・`ConfirmDialog`・`CommandPalette` も同じ仕組みを使う: 登録された層のうちいちばん上のものの外側が `inert` になり、上の層（ペインの中から開いた `Modal`、確認ダイアログ、コマンドパレット）が開けばそちらに移り、閉じれば戻る（閉じる順は問わない）。登録された層どうしは、z-index が同じなら**後から開いたほうが上**（文書の順ではない。DOM でページの `Drawer` より前にあるレイアウト側のダイアログも、後から開けば上になって操作できる。Esc も上の層だけを閉じ、`Modal`・`Drawer`・`ConfirmDialog` は重ねた分だけ自分の z-index を上げて画面でも上に描く。上げた分は描画のためだけで、登録された層どうしの上下の判定には使わないので、兄弟の層を 3 つ以上続けて開いても最後に開いたものが上になり、最初のフォーカスが入る。登録されていない層とは、描かれているとおり上げた後の z-index で比べる）。外すのは自分が付けた `inert` だけ（元から `inert` の要素・開いている間にアプリが `inert` を書いた要素は残す）。知らせの要素（`aria-live`・`role="status" | "alert" | "log"`・`<output>`）は読み上げを止めないよう `inert` にせず、**その中の操作部（ボタン・リンク）だけを `inert` にする**（接続バナーの「再試行」などが背後で押せない）。開いている間に現れた要素（バナー・ポータルの中身）にも追従する。`@banto/touch-keys-svelte` のキーは `data-modal-exempt` で外してあり、モーダルが開いていても使える。`ToastHost`（トースト）はほかの知らせと同じ扱い: 文は読まれ（モーダルの中から出た保存の失敗の知らせも）、ボタン（閉じる・取り消しなど）はモーダルが開いている間は `inert`（フォーカストラップが Tab をモーダルへ戻すので、キーボードと同じくポインターでも押せない）。知らせの中の操作部の `tabindex`・`href`・`contenteditable` だけが後から付いた場合も追従する。 すでに別のモーダルの背後で `inert` になっているコンテナ（先にマウント済みのポータルなど）の中で `Modal`・`Drawer`・`CommandPalette` を開いても、最初のフォーカスが拒まれない（フォーカスは層の登録のあとに行う）。
  - **消費側への注意**: (1) `Modal`・`Drawer`・`ConfirmDialog`・`CommandPalette` が開いている間、**その外側の要素は `inert` になる**（これまではスクリムとフォーカスの閉じ込めだけ）。モーダルより上に描いて開いている間も使わせたい要素（常に手前のツールバーなど）には `data-modal-exempt` を付ける。`role="dialog"`・`role="menu"`・`data-esc-layer` を名乗る、モーダルより上（z-index、同じなら文書の順で後）の層は自動で外れる。(2) アプリ自作のモーダルな層（`aria-modal="true"` を自分で付けて `attachFocusTrap` を使っているもの）は、開いている間 `trackModalLayer(要素)` を呼ぶと同じ背景の管理に入る（呼ばなくても動くが、その層の外側は `inert` にならない）。(3) `ThreePaneLayout` のモーダルの引き出しに ✕ が付く。文言は `messages` の `overlayClose`（既定「閉じる」。英語などに切り替えるアプリは `ThreePaneLayout` の `messages` にも `overlayClose` を渡す）。開いたときの最初のフォーカスは、中身の先頭ではなく ✕ になる（`Modal`・`Drawer` と同じ）。引き出しが開いている間は `hasVisibleModalLayer()` が真になるので、`shortcut.ts` のショートカット（Ctrl+K など）はその間は効かない（`Modal` の上と同じ）。重ねたペインを開いたまま枠の外（ヘッダーなど）を操作させたいアプリは、`leftDrawerModal` / `rightDrawerModal` を false にする。(4) 知らせの要素の中に置いた操作部は、モーダルが開いている間は押せない。**トーストのアクション（「取り消し」など）も同じ**で、文は読まれるがボタンはモーダルの間 `inert` になる。期限付きの操作（例: 数秒の猶予の後に削除し、取り消しをトーストのボタンにだけ出す）では、猶予中にモーダル（コマンドパレットを含む）を開いたままにすると、タイマーは進むのに取り消しが押せない。そうした画面は、猶予中はモーダルを開かせない、モーダルが開いている間はタイマーを止める、または取り消しをモーダルの中や最前面からも使えるようにするなどで、猶予中の取り消しを保証する。
- fix(ui, forms, attachments, admin-template): **知らせの要素（`role="status"`・`role="alert"`・`aria-live`）の中に操作部（ボタン・リンク）を置かない形にそろえた**（#1055 の前段。モーダルで外側を `inert` にするとき、知らせの要素だけは読み上げのため残すので、中の操作部が背後で押せてしまうのを先に無くす）。`ConnectionBanner` の「再試行」、`StartupSplash` の「再接続」、`+error.svelte` の「再試行」「ホームへ」、`ResourceServerGrid` の「再読み込み」、`ResourceListPage` の絞り込み除外の知らせの「閉じる」、`AttachmentsPanel` の読み込み失敗の「再試行」、`FileField` の読み込み失敗の「再読み込み」を、文だけの読み上げ領域と操作部（その兄弟）に分けた。見た目（並び・余白）と読み上げの内容・時機は変えない（`ConnectionBanner` は文の `<p>` が常に載ったまま、ボタンだけ出入りする）。`+error.svelte` は、読み上げるのが message の文だけになった（タイトル・ステータスは含めない）。`apps/admin-template/src/lib/liveRegionControls.test.ts` が、知らせの要素の中にフォーカスできる要素が無いことを全 .svelte で確かめる。例外は次のとおり。日付ピッカーの見出し（`CalendarPeriodView`、ピッカー自身のダイアログの中）は許可済み。`ToastHost`（トーストの操作・閉じるボタン）、`MonthCalendar` の見出し（年月のボタン）、`ErrorState`（`action` の snippet）と `LanReachCheckPanel`（`issuedUrl` の中のボタン）は、この PR で文と操作部を分けた（`ErrorState` は `role="alert"` を見出し・説明の `<div>` だけに付け、`action` はその兄弟。`LanReachCheckPanel` は `role="status"` を文だけの `<div>` に付け、コピーのボタンと QR はその外）。残る `ToastHost`（トーストの操作・閉じるボタン）、`MonthCalendar` の見出し（年月のボタン）は、`{@render}` の snippet の中で操作部を描くので静的には追えず、この PR では直さない（`FirewallRuleStatusPanel` の `ruleStatus` は文だけで操作部は無いが、テストが見分けられないので並べる）。テストが「知らせの要素の中で `{@render}` する」ことを検出し、この 3 ファイルだけを既知の例外として許す（増えたら落ちる）。後段（#1055 の本体）で、これらは中の操作部を個別に `inert` にして守る。**消費側への注意**: `ConnectionBanner.svelte`・`StartupSplash.svelte`・`routes/+error.svelte`・`ResourceServerGrid.svelte`・`ResourceListPage.svelte` を写している下流は写し直す。`data-testid="connection-region"` は外側の要素のまま（中にボタンが入る）。`StartupSplash` の「再接続」を `getByRole('alert').getByRole('button')` で探している e2e は `getByRole('button', { name: '再接続' })` にする。`ErrorState` は公開部品なので、`action` のボタンが `role="alert"` の外（兄弟）に出る。`getByRole('alert')` の中からボタンを探す試験は外から（`getByRole('button', { name })`）探す。`LanReachCheckPanel` を写している下流は写し直す（`issuedUrl`・`recordList` の snippet は無くなった）。
- fix(dock-svelte, admin-template): **sticky のヘッダーの下に dock の上端が入った状態でパネルをドラッグすると、外周の上のガイドボタンがヘッダーに隠れて押せなかったのを直した**（#1058、#1043 の残り）。`DockHost`（と `ThreePaneDock`）に任意の `overlayInset?: () => { top?: number; bottom?: number }` を足した。viewport の上端・下端から、dock の祖先でない固定・sticky の要素が被さっている px を返すと、外周のボタンはその分を引いた見える範囲に出る。ドラッグ中の更新のたびに呼ぶので、ヘッダーの高さが変わっても（文字 200% など）追える。省くと 0（今までどおり）。ダッシュボードはヘッダーの下端を渡す。落とした先は変わらない。公開 API の追加: `OverlayInset`（型）、`insetViewport`（`visibleHostRect` の `clips` に渡す viewport の箱を作る）。
  - **消費側への注意**: dock の上に固定・sticky のヘッダーやバーを重ねている画面は、`overlayInset={() => ({ top: document.querySelector('header')?.getBoundingClientRect().bottom })}` のように渡す（下に被さるものは `bottom`）。渡さなければ、これまでどおりその下にボタンが入ることがある。テンプレートの demo の e2e `e2e/demo/dock-guides-on-screen.spec.ts` に 1 件足した。
- fix(theme, ui, admin-template): **文字の大きさ 200%・幅 320px で崩れていた所を直した（#1044、WCAG 1.4.4・1.4.10）。** `.banto-btn` / `.banto-btn--sm` は高さ固定をやめて `min-height`（文字が折り返すと枠が伸びる）、衝突ダイアログは幅 480px 以下で差の表を「欄 → 相手の値 → あなたの値」の縦並びにし（長い項目名・連続した文字は折り返し、表の役割は ARIA で保ち、各値に列名を添える）、`Modal` は幅 480px 以下で外側と内側の余白を詰める。ヘッダーの検索ボックス（Ctrl+K）・一覧のツールバー（検索の入力）・ダッシュボードの KPI タイル（`.stat-value`）の横はみ出しも直した。文字 100% の見た目は変わらない。 ヘッダーの検索ボックスは高さを固定せず中身に合わせて伸ばすので、「Ctrl+K」の行が高い環境（Linux のフォントなど）では文字 100% でも 1px 高くなる（前は枠から 1px はみ出していた）。
- fix(admin-template): **デスクトップ版で、単一起動のロックファイル `single-instance-<identifier>-v<版>.lock`（0 バイト）と連絡先 `.port` が、版を上げるたびにデータフォルダに溜まっていた**のを直した（#1046）。データフォルダのロック（#1029）を取って正常に起動した側が、**ほかの版（と、同じ版の開発用のビルド）のファイルのうち、その場で排他ロックを取れたもの＝誰も持っていないものだけ**を、ロックを取ったまま消す（`remove_other_keys_files`）。自分の版のファイルには触らず、起動を断る側は何も消さない（自分のファイルを消すと、消す直前に同じファイルを開いていた同じ版の起動が古いファイルのロックで走り続け、次の起動が新しいファイルのロックを取って、走っている窓への引き継ぎ（#1029）が壊れる）。消したファイルを別の版の起動が開いていても、データフォルダのロックは消した側が持っているので、その起動は必ず断られる（連絡先を公開せず、DB も開かない）。起動を断った版が残したファイルも、ほかの版が次に正常に起動したときに消える。消した側が先に終わり（ふつうの終了でも強制終了でも）、消えたファイルを開いていた別の版の起動がその後でデータフォルダのロックを取れた場合に備えて、**データフォルダのロックを取った直後に、単一起動のロックが今のパスのファイルに掛かっているかを確かめ直す**（`reguard_single_instance`。パスを別のハンドルで開いて排他ロックを試し、取れたら＝自分のロックは消えたファイルのものなので、新しいほうに持ち替える）。これで、その版の次の起動は今までどおり走っている窓を前に出す。あわせて、**古い連絡先 `.port` を消すのをデータフォルダのロックの後に移し**（断られる起動が、走っているプロセスの連絡先を消さない）、**データフォルダのロックで断られた起動は、ダイアログの前に自分の版の連絡先にも問い合わせる**（`activate_data_holder`。ロックを持っているのが同じ版なら、その窓を前に出して終わる。確かめ直しの瞬間に同じ版の別の起動が新しいファイルを持っていた場合の受け皿）。確かめ直しはこの修正を含む版の起動にだけ効く（それより前の版が上の重なりに当たると、その版を再起動するまで、その版の次の起動は「データフォルダは使用中」のダイアログになる。DB の排他は保たれる）。
  - **消費側への注意**: `src-tauri/src/instance_guard.rs` を写している下流は、この変更（`remove_other_keys_files`・`single_instance_key_prefix`・`clean_key_part`、ファイル名の定数、`reguard_single_instance`・`activate_data_holder`・`DataHolder`・`ask_activation`、`guard_single_instance` の引数（`app` をやめてロックと連絡先のパスを受け取る。古い連絡先はここでは消さず `publish_endpoint` が消す）、`init()` の順序（データフォルダのロック → 断られたら `activate_data_holder` → `reguarded` → 連絡先の公開 → `remove_other_keys_files`））を含めて写し直す。`lib.rs` の変更は無い。`remove_other_keys_files` は**データフォルダのロックを持っている間にだけ**呼ぶ（起動を断る経路から呼ばない）。#1046 より前の版のファイルも同じ名前の形なので、そのまま片付く。
- fix(charts): **`Heatmap`・`ComboChart`・`BoxPlot` の x 軸のラベルが、幅が足りないとき（狭いカード・文字 200%）に重なる・右端のラベルが svg の外に切れるのを直した**（#1047）。ラベルは `BarChart` と同じ `thinCategoryLabels` で間引き、右余白は末尾のラベルの幅から決める（`rightMarginForBandLabel`、新規 export。`margins.right` は下回らない）。両端のラベルは svg の端までの幅に収まるよう `…` で切り（全文は `<title>`、`fitBandLabels`、新規 export）、先頭と末尾がぶつかるほど狭いときも末尾は残す。#633 で見送った理由（バンドの中央に載るので端からはみ出さない）は、文字が大きいときは成り立たなかった。Heatmap・ComboChart は間引きの基準が変わり、重ならない範囲で以前より多くのラベルを出す。
- fix(charts): **文字 200% のとき、散布図・面グラフ（`LineChart`）・積立面グラフ・ヒストグラム・横棒グラフ・ゲージの軸ラベルが svg の外に切れる・重なるのを直した**（#1056）。連続値の軸の x ラベルは描画のフォントでの幅から間引き（`thinValueLabels`、新規 export。先頭と末尾は残す。目盛り線は全部残す）、先頭のラベルが左に切れないよう左余白に半分の幅を足し（`leftMarginForFirstLabel`、新規 export。`margins.left` を渡したときは従来どおり）、x の先頭ラベルと原点の y ラベルがぶつかるときは y 側を省き（`originLabelsCollide`、新規 export）、ゲージの範囲ラベルは svg に収まるよう円を縮める。ドーナツなどのツールチップは実際の幅で端に収める。横棒グラフのカテゴリ軸は、パネルが低くてラベルの高さが帯の間隔を超えるとき（12 カテゴリ・高さ約 190px など）は文字 100% でも間引く（先頭と末尾は残す）。文字 100% の見た目は変わらない。値の軸の目盛りラベルが取れる左右の余白の上限は、幅の 40% から 45% にした（文字 200%・幅 320px の「500件」は svg の幅 211px の 41% を要し、40% では左端が約 2px 切れた。フォントサイズの見積りは描画の計算値と一致していた）。 ゲージは、範囲ラベル（min・max）が svg の端に収まるように縮めた半径で、狭い幅の長い値の 2 つのラベルが重ならないよう、半径の下限（36px）を設け、それでも入らないラベルは「…」で切って全文を `<title>` に入れる（通常の文字サイズでは変わらない）。
- fix(charts): **文字 200% で、低いパネルの縦の値の軸（縦棒・積み上げ・散布図・面・ヒストグラム・コンボ・パレート・箱ひげ）の目盛りラベルが重なるのを間引く（`thinVerticalLabels`）。端が並べられないときは末尾を残す（`thinKeepEnd`）。左余白が上限で足りないときは先頭の x ラベルを内寄せにする（`clipsLeft`）**（#1056）
- fix(charts): **x ラベルの右端のはみ出しも内寄せ・省略にした（`placeEdgeLabel` が左右対称。右だけ越えるときは `end` 揃え、それでも収まらなければ「…」＋`<title>`。`clipsRight` は新規 export）。`LineChart`・積立面グラフの末尾、横棒の値の軸にも使い、間引きは実際の範囲で判定する。ゲージの 2 つの範囲ラベルの間隔は、半幅ずつの広がりを数えて、入るときは全文を残す**（#1056）
- fix(charts): **ゲージの半径の下限を、中央の値が内径に収まる大きさから決める**（#1056）。文字 200%・幅 211px の「88」が縮めた円に重なっていた。値の推定幅・高さの半対角＋余白＋トラック幅を下限にし、それでも入らない範囲ラベルは「…」で切って `<title>` に全文を入れる。中央の値の描画のフォントサイズは `trackFontSize` で読む（SSR は 2xl の基準値 32px）。文字 100% の通常の大きさでは半径も値も変わらない。
- fix(charts): **`BarChart` の横向きで、文字 200% のとき値の軸の先頭ラベル（0）が最下段のカテゴリ名に重なるのを直した（#1056）。** 重なるときは値のラベルのほうを省く（カテゴリ名が意味を持ち、目盛り線は残る）。判定は推定幅に 15% の余裕を持たせ、実フォントが推定より広くても重ならない（文字 100% は変わらない）。
- fix(ui, admin-template): **`ThreePaneLayout` の幅が狭いときに重ねて開いたペイン（モーダルの引き出し）の中に、Tab を閉じ込めるようにした**（#1045）。Tab・Shift+Tab は中で回り、中にフォーカスできる要素が無いときはペイン自身が保つので、重ねの外（帯の裏）へ出たり body に落ちたりしない。Esc で閉じてフォーカスが帯のトグルへ戻る動きはそのまま。非モーダルの引き出し（`leftDrawerModal` / `rightDrawerModal` を false）と、幅が広いときは変わらない。外側の操作は止めない（重ねの外はクリックできる）。`role="dialog"`・`aria-modal` や外側の `inert` といった真のモーダル化は見送った（別の Issue）。消費側への注意: 重ねたペインの中身に外の要素へ Tab で出る前提の作りがあれば、出られなくなる。
- fix(dock-svelte): **viewport より縦に長い dock で、ドラッグ中の外周のガイドボタンが画面の外に出ていたのを直した。自動で隠した pane を引き出したとき、浮動 window がその上に重なっていたのも直した**（#1043、#757 の実機確認で見つけた）。
  - **外周のボタン**: host の各辺の真ん中ではなく、host のうち**画面に見えている範囲**（viewport と、host を囲むスクロール領域＝ `overflow` が `visible` でない祖先で切った残り）の各辺の真ん中に出す。ダッシュボードの dock（高さ 900px）で、下のボタンは host の下端（例: y=1085、viewport の高さ 800）にあって、ドラッグしながらスクロールしないと届かなかった。左右のボタンも host の縦の真ん中から、見えている範囲の縦の真ん中に移る。ドラッグ中にページがスクロール・リサイズされたら、ポインタを動かさなくても置き直す。見えている範囲が狭ければボタンは小さくなり、足りなければ出ない。
  - **落とした先は変えていない**: 外周のボタンで離すと、今までどおり host の辺に沿って全高／全幅（host の 1/4）で入る。変わったのはボタンの位置と枠の見せ方だけ。枠は host の 1/4 のうち見えている部分で、ほとんど見えていない（縦に長い dock の下の 1/4 など）ときは、ボタンを囲む細い帯を見えている範囲の端に出す。
  - **host がすべて画面に見えているときは今までどおり**（ボタンの位置・大きさ・枠とも同じ）。
  - **引き出した pane（flyout）の重なり**: 浮動 window の層（`z-index: 1`）より前（`2`）に出す。層で決めているので、浮動 window を前面に出しても引き出した pane が上で、引っ込めたあとの浮動 window どうしの順は元のまま。帯そのものは今までどおり浮動 window の下。ドロップの枠・ガイドのボタン・ドラッグ中の札・パネルの操作メニューは今までどおりその上。引き出した pane の中でモーダルを開いているあいだの扱い（モーダルがページ全体の上に出る）も変えていない。
  - 公開 API の追加: `visibleHostRect`（host のうち見えている範囲）、`edgeGuideRect`（外周の枠）、`edgeButtons`・`computeEdgeDrop` に任意の引数 `visible`（省くと host 全体＝今までどおり）、`DragController.refresh()`。
  - **消費側への注意**: 外周のボタンの位置を「host の辺の真ん中」と決め打ちしている e2e（`hostBox.y + hostBox.height / 2` へドラッグする、など）は、dock が画面に収まっていないと当たらなくなる。ボタンの位置は `.guide-button.outer[data-dock-edge="left"]` などの `boundingBox()` で聞く（テンプレートの `e2e/tests/smoke.spec.ts` の 13m2 を直した）。固定・sticky のヘッダのように、祖先でない要素が dock に被さる分は見ないので、その下にボタンが入ることはある。dock の区画の十字のガイド（区画の真ん中）は変えていない。引き出した pane と浮動 window が重なる画面を写す visual の基準画像は作り直しが要る（テンプレートの基準画像には無い）。
  - テンプレート（B. コピーしたテンプレート）: demo の e2e `e2e/demo/dock-guides-on-screen.spec.ts` を足した（実ブラウザで、1280x800 の viewport に外周のボタンが 4 つとも入ること、スクロール後も入ること、下のボタンで host の下端に入ること、引き出した pane が浮動 window の上に出ること）。scaffold の dock の削除と `docs/recipes/remove-optional-assets.md` にこの spec を足した。
- fix(admin-template): **ダッシュボードの「表示」→「レイアウトを既定に戻す」が、保存していないメモを確認なしで畳んでいたのを直した**（#1042、#757 の実機確認で見つけた）。リセットの前に、未保存のメモがあれば、メモのパネルを閉じるときと同じ「保存していないメモ」の確認（保存・破棄・取り消し）を出す。取り消したとき（保存に失敗したときも）はレイアウトをそのままにし、未保存が無ければ今までどおり確認なしでリセットする（`settleBeforeReset`）。
- fix(grid-svelte, admin-template): **`BantoGrid` の今のセルが画面の外にあるとき、操作のキーは、まず今のセルまでスクロールして見せるだけにした**（#1036、#1031 の NVDA の実機確認で見つけた。#1016 より前からある挙動）。外枠（`role="grid"`）にフォーカスがあるままホイールやスクロールバーで遠くまでスクロールして Enter を押すと、画面の外にある今のセルの行が開いていた（`onRowClick`・行のリンク。見えていない行が開いたように見える）。今のセルが画面の外にあるときの Enter・Space・Shift+Space・F2（`onRowContextMenu` があれば ContextMenu・Shift+F10 も）は、今のセルまでスクロールするだけで操作はせず、もう一度押すとふつうに操作する。スクロールは矢印キーで動いたときと同じ仕組み（`scrollActiveIntoView`）。
  - **「画面の外」**: 行が仮想化の描画範囲の外にある（`.row.outside-window`）、描かれているが見える範囲から外れている（オーバースキャンの行）、列が横に外れている（固定列の下に隠れている場合も）のどれか。少しでも見えていれば操作する。グループの見出し行は全幅なので、行の向きだけを見る。
  - **貼り付く見出しの裏は「画面の外」**: 見出し行は `position: sticky` で grid の上端に残り、行はその裏へ流れる。行の座標で見えているのは `scrollTop` から `scrollTop + (grid の高さ − 見出しの高さ)` までで、見出しの裏にすっかり隠れた行は見えていない（1 回目は見せるだけ）。見出しのすぐ下に少しでも出ていれば操作する。
  - **以前からの不具合も直した（↑ などで移った行が見出しの裏に隠れる）**: `scrollActiveIntoView` と仮想化の描画範囲・「見えている最初の行」（#784）の計算が、見出しがスクロールで流れる前提（`scrollTop − 見出しの高さ`）で、見出しの高さの分だけ上にずれていた。上の行へ ↑ で移る・PageUp・画面の上にある今のセルへ戻るときに、セルが見出しの裏に隠れた（見出し 40px・行 36px なら、行がまるごと隠れる）。下へ移るときは、見出しの高さの分だけ余計にスクロールしていた。上へは行の上端を見出しのすぐ下に、下へは行の下端を grid の下端に合わせる。描画範囲も同じ座標にそろえた（今まではオーバースキャンの行で埋まっていて、見た目には出ていなかった）。
  - **長押しでは操作しない**: スクロールだけにしたキーを押したままにしても、自動リピート（`event.repeat`）の keydown では操作しない（`preventDefault` して何もしない）。そのキーを離す（keyup）か押し直す（同じキーのリピートでない keydown）と解け、次の独立した押下で 1 回操作する。押している間にほかのキー（Shift・矢印など）を押しても、そのキーはふつうに働くが、抑止は解けない。
  - **変えていないもの**: 移動のキー（矢印・Home / End・PageUp / PageDown。今のセルから動いて画面に入る）、コピー（Ctrl+C）・貼り付け、編集中のキー、行の中の部品にフォーカスがあるときのキー、今のセルが無いときの最初のキー（見えている最初の行に入る、#784）、マウスの操作。
  - **知らせ**: スクロールだけしたことを `role="status"` の領域で知らせる（スクリーンリーダーには画面のスクロールが伝わらず、キーが効かなかったように聞こえるため）。`GridMessages` に `scrolledToActiveCell` を足した（省略可。既定は「選択中のセルまでスクロールしました。もう一度押すと実行します」）。admin-template は `grid.scrolledToActiveCell`（ja / en）を足して `gridMessages()` でつないだ。
  - `core/pinning.ts` に `cellInViewHorizontally`（`scrollLeftToReveal` と同じ入力で、少しでも見えているかを返す）を足した。
  - **消費側への注意**: 今のセルが画面の外にあるとき、操作のキーの 1 回目は操作をしない（`onRowClick`・`onRowContextMenu`・編集の開始・行の選択・グループの開閉が呼ばれず、スクロールと知らせだけが起きる）。「セルを選ぶ → スクロールで離れる → Enter」の 1 回で行が開く前提の手順・E2E は、Enter を 2 回にするか、スクロールで離れないように直す。`GridMessages` を全部の鍵で実装している（`Required<GridMessages>`）コードは `scrolledToActiveCell` を足す。文言を自前で持つアプリは、この鍵を足さないと既定の日本語が読まれる。
- fix(grid-svelte, admin-template): **ブラウズモードで読むと、見出しで列名が重なり、どのセルにも「クリック可能」が付くのを直した**（#1035、NVDA の実機で見つけた。Windows 11・WebView2）。
  - **見出しの絞り込みのボタンの名前を「絞り込み」だけにした**: 今までは「商品名の絞り込み」で、ブラウズモードで見出しの行を読むと、並べ替えのボタン（列名）に続けて読まれ「商品名商品名の絞り込み」になっていた。どの列のものかは、ボタンが入っている列見出し（`columnheader`、名前 = 列名）から伝わる。文言は新しい `GridMessages.filterButtonLabel()`（既定「絞り込み」。admin-template は `grid.filterButtonLabel` = 絞り込み / Filter）。開いたポップオーバー（dialog）の名前は今までどおり列名つき（`filterAriaLabel(header)`、「商品名の絞り込み」）。
  - **セルを「クリック可能」にしない**: Chromium は、マウスのボタンのリスナー（`click` など）を自分で持つ要素を「クリックできる」として支援技術へ伝え、NVDA のブラウズモードがセルごとに「クリック可能」と読んでいた。原因は、タップの受け付けに使うセルごとの `onclickcapture`（Svelte は `onclick`・`onpointerdown`・`ondblclick` などをマウント先の 1 つのリスナーへ寄せるが、capture のリスナーは要素へ直に付ける。CDP の `DOMDebugger.getEventListeners` で、データのセルだけが `click`（capture）を持つことを確かめた）。これを `role="presentation"` の包み（`.scroll-content`）の 1 つのリスナーにした。クリックで今のセルにする・範囲のドラッグ・ダブルクリックの編集・行のクリック・タップの編集の挙動は変わらない。
  - **消費側への注意**: (1) 絞り込みのボタンを名前で探しているコード・テスト（`getByRole('button', { name: '商品名の絞り込み' })` など）は見つからなくなる。列見出しから辿る（`getByRole('columnheader', { name: '商品名' }).getByRole('button', { name: '絞り込み' })`。このリポジトリの E2E は `e2e/grid-filter-button.ts` の `filterButton()` にまとめた）。(2) `messages.filterAriaLabel` を渡しているアプリは、型もそのままで動くが、ボタンの名前にはもう使われない（ポップオーバーの名前だけ）。ボタンの名前を訳すには `filterButtonLabel` を足す（足さなければ日本語の「絞り込み」）。admin-template を写したアプリは、`messages/{ja,en}.json` の `grid.filterButtonLabel` と `src/lib/banto/i18n.ts` の `gridMessages()` の 1 行を取り込む。(3) データのセルは `click` の capture のリスナーを持たなくなった（`.scroll-content` に 1 つ）。
- fix(grid-svelte): **`BantoGrid` のセルへ移るたびに NVDA が「選択なし」と読むのをやめた**（#1034、#1016 の NVDA 実機確認で見つけた）。データのセル（`role="gridcell"`）はコピー・貼り付けの範囲を表す `aria-selected` をいつも持ち、範囲の外は `aria-selected="false"` だったため。範囲が 1 セルだけ（範囲の選択をしていない。クリックやキー移動だけ）のあいだは `aria-selected` を付けず、Shift+矢印・ドラッグなどで 2 セル以上に広げたときだけ、範囲の中を `true`・外を `false` にする。grid の外枠に `aria-multiselectable` は付けない（複数選択の入れ物の中のセルを Chromium が「選択できる」と伝え、NVDA がまた「選択なし」と読むおそれがあるため）。行の選択（`selectable` のチェックボックス）は今までどおり別物で、行に `aria-selected` は付けない。
  - **消費側への注意**: 範囲を広げていないあいだ、セルに `aria-selected` 属性が無くなる（今までは `"false"` か、1 セルの範囲の `"true"`）。`[role="gridcell"][aria-selected="false"]` で探すテストや、クリック直後に `[aria-selected="true"]` が 1 つあることを期待するテストは、属性なし・範囲を広げたあとで確かめるように直す。
- fix(admin-template): 引数なしの `toLocaleString()` を `formatCount`（表示言語の桁区切り）に寄せ、端末のロケールで件数・金額の表示が変わらないようにした。再発防止に eslint の `no-restricted-syntax` を足した（#1037）
- fix(grid-svelte, admin-template): **見出しの部品の中を `role="toolbar"` で包み、並べ替えの結果を読み上げる**（#1016、NVDA の実機で見つけた）。見出しの部品（全選択・並べ替え・絞り込み）にフォーカスがあっても NVDA はブラウズモードのままで、←/→ が文字読みになり見出し行の roving tabindex（`headerTabStop`）に届かなかった。NVDA は祖先に `toolbar` があるとフォーカスモードにするので、各見出しの中を `<div role="toolbar">`（`display: contents`、見た目は同じ・名前なし）で包んだ（リサイズの separator は外）。また、フォーカスモードで並べ替えを Enter で押しても何も読まれなかったので、`role="status"` の領域が「IDで昇順に並べ替え」「並べ替えを解除」などと読む（`GridMessages` に `sortAscendingStatus` ほか 6 つ、admin-template は ja / en を追加。領域は `selectable` でなくても出る）。
  - **消費側への注意**: grid の知らせの領域（`role="status"`・`aria-live="polite"`）は、今まで `selectable` のときだけだったが、並べ替えの知らせのため常に置く。grid を含む範囲で `[aria-live="polite"]` を 1 つと決めて探すテストは、2 つ見つかる（このリポジトリのドックの E2E は `.dock-live` で探すように直した）。
- fix(grid-svelte): **`BantoGrid` の Tab の止まり場を「本文 1 つ・見出し 1 つ・一括操作バー」にした**（#1016 の項目 5）。今までは見出しの全選択・列ごとの並べ替えと絞り込み・外枠・各行のチェックボックス・行のリンクや `render` / `cell` の部品がすべて止まり場で、一括操作バーまで Tab が遠かった（見出しだけで 12 回以上）。外枠から一括操作バーまで Tab 2 回になる（DOM の順で 外枠 → 見出し行 → バー）。
  - **見出し行は roving tabindex**（新しい action `headerTabStop`）: 部品（全選択 → 列ごとに並べ替え → 絞り込み）のうち 1 つだけ `tabindex="0"`。←/→ で前後、Home / End で端へ。最後に触った部品（キーでもマウスでも）へ Tab で戻る。並べ替えできない列・無効の全選択は入らず、列の並べ替え・非表示・固定で部品が変わっても 1 つのまま。並べ替えの Enter / Space と絞り込みのポップオーバーの動きは変わらない。
  - **本文は外枠だけ**: 行のチェックボックス・リンク・`render` / `cell` の部品（後から描き足したものも）を止まり場から外す。#1031 で範囲の外の行だけに付けていた番兵（`tabindex="-32768"` と `data-banto-grid-tabindex`）を全部の行へ広げた（action は `outsideRowTabStops` → `rowTabStops`）。編集中のエディタは今までどおり（範囲の外にある間だけ外す）。範囲の外の行にフォーカスを残さない #1031 の動きも変わらない。
  - **今のセルから部品へ届くキーを足した**: 編集できないセルで **F2** を押すと、セルの中の最初の部品へフォーカスが移る（Enter / Space が押すのは最初のボタン・リンクだけなので、2 つめの部品や入力欄・select には今まで Tab でしか届かなかった）。部品の上では Tab / Shift+Tab で同じセルの次／前の部品へ、最初の部品の Shift+Tab と Escape / F2 で外枠へ戻る。Space（行の選択）・Enter の動きは変わらない。マウスの操作も変わらない。
  - **Shift+Space はどのセルでも行の選択を切り替える**（`selectable`）。Space はリンク・ボタンのあるセルではそれを押すので、全部の列が部品の grid では、行のチェックボックスが止まり場から外れるとキーで行を選べなくなるため。
  - エラーの全文を読む領域（`CellEditError`、`tabindex="0"`）はそのまま（編集のエラーが出ている間だけ現れ、長い文をスクロールして読むのにフォーカスが要る）。0 件のときの `empty` の中の部品もそのまま。
  - **消費側への注意**: 行の中のフォーカスできる要素には、いつも `tabindex="-32768"` と `data-banto-grid-tabindex` が付く（今までは今のセルの行が範囲の外にある間だけ）。「Tab で行のボタン・リンク・チェックボックスへ進む」「見出しの部品を Tab で順に進む」前提の手順・E2E は、今のセルからのキー（Space / Enter / F2）と、見出しの ←/→ に直す。行の部品を `[tabindex="0"]` で探すコードは役割や `data-*` で探す。パッケージの import 先 `outsideRowTabStops` は公開していない（`index.ts` に無い）ので、消費側のコードの変更は要らない。README「Tab の止まり場」に全文。
- fix(grid-svelte): **`BantoGrid` の今のセルを支援技術へ伝える**（#1016 の項目 3）。フォーカスは grid の外枠（`role="grid"`）に置いたままで、今のセルは `selection.active` の仮想フォーカスだったが、`aria-activedescendant` が無く、スクリーンリーダーには今のセルが伝わらなかった（NVDA はセルをクリックしてもブラウズモードのままで、矢印キーが仮想カーソルの移動になった）。外枠に `aria-activedescendant` を付け、今のセル（`role="gridcell"`）の `id` を指す。グループ見出しの行にいるときはその行（`role="row"`）を指す。データのセルとグループ見出しの行に `id` が付く（`<grid ごとの接頭辞（$props.id()）>-cell-<行の鍵>-<列 id>`。行の鍵と列 id は `[A-Za-z0-9]` 以外を `_<16 進>_` に置き換えるので、空白・記号が入っても壊れず、重ならない。新しい `core/domId.ts`）。今のセルの行が仮想化の描画範囲の外にあっても、その 1 行だけは DOM に描いたままにし、属性は付いたままにする（流れから外して本来の位置に置くので、描画範囲の行の並び・スクロールの高さ・`aria-rowindex` は変わらず、画面には見えない。属性が外れると NVDA が表全体を読み、ブラウズモードになるため。範囲の外にある間、その行の中のフォーカスできる要素は、標準のチェックボックス・リンクも、`column.render`・`cell` で消費側が描いた部品（ボタン・入力欄・`tabindex` を持つ要素など）も、すべて Tab の止まり場から外す（その間だけ `tabindex="-32768"`（負の値の番兵。Tab には止まらず、プログラムからのフォーカスはできる。消費側がその間に書いた `tabindex` は、行が戻っても残る）と、元の値を控える `data-banto-grid-tabindex` が付き、行が範囲に戻ると元の `tabindex` に戻る。`inert`・`aria-hidden` は使わない。範囲の外に描いている行の中にフォーカスは残さない: 行の中の部品にフォーカスがあるまま行が範囲の外へ出たとき、また範囲の外の行の部品がフォーカスを受けたとき（消費側やドロワーの `.focus()` を含む）は、フォーカスを外枠へ移し、`.focus()` でブラウザが動かしたスクロールの位置は元に戻す（見えないボタンが Enter で押されたり、ドロワーを閉じたときに一覧が飛んだりしない）。編集中のエディタだけはそのままにする（フォーカスを取ると確定してしまうため））。カーソル・選択・スクロールの位置は変えず、次の矢印キーでそのセルから動いて画面に入る）。サーバモードの未取得の行にいるときは属性を付けない。**DOM の行を数える消費側への注意**: 今のセルの行が範囲の外にある間、`.row` が 1 つ多い（`.row:not(.outside-window)` で除ける）。見た目・キー操作・フォーカスの位置・Tab の止まり場は変わらない（#1016 の項目 5 の roving tabindex は別）。**消費側への注意**: セルに `id` が増える（形は公開の約束ではない。セルを探すには今までどおり `data-cell-row`・`data-cell-field` を使う）。今のセルが無いまま外枠そのものがフォーカスを受けたとき（Tab で入ったときなど）は、見えている最初の行の最初の列へカーソルだけを置く（範囲の選択・行の選択・スクロールは変えない。0 件のときと、子の要素へのフォーカスでは置かない）。入った時点で `aria-activedescendant` が無いと、NVDA がブラウズモードのまま表を全部読み、矢印キーが grid に届かなかったため。**挙動の変化**: Tab で入るとカーソルの枠が最初のセルに出て、その後の最初の矢印キーはそこから 1 つ動く（#784 の「最初の矢印キーは最初のセルに入るだけで動かない」挙動は、外枠がフォーカスを受けた後についてはやめた。オーナー決定、2026-11-27。フォーカスを受けずにキーが来たときは今までどおり）。NVDA の実機（Windows 11・WebView2）: セルをクリックしてからの矢印は確かめた（フォーカスモードに入り、セルを読む）。Tab で入る経路は、この直しの後の確かめがまだ。

- fix(admin-template): 一括削除の確認ダイアログと完了・上限超過の通知の件数を、端末のロケールではなく表示言語で桁区切りにした（`formatCount`、#1016）。
- fix(admin-template): **デスクトップ版の二重起動を防いだ**（#1028）。今までは 2 つめも起動して同じ DB（`app_data_dir()/admin-template.sqlite3`）につながっていた。新しいモジュール `src-tauri/src/instance_guard.rs`（`run()` の最初に登録する小さな plugin。窓と DB より前に動く）が、2 つの守りを取る。
  - **単一起動（同じアプリの同じ版）**: 鍵は `identifier` ＋ 版（debug ビルドは末尾に `-dev`）。2 つめは起動せず、起動中のメインの窓を前に出して（最小化なら戻して）終了コード 0 で終わる。実体はデータフォルダの `single-instance-<鍵>.lock` の OS のファイルロック（std の `File::try_lock`）で、「前に出して」の連絡は 127.0.0.1 だけで待つ TCP のポート（番号と合言葉は隣の `single-instance-<鍵>.port`）。順序は **単一起動のロック → 古い `.port` を消す → データフォルダのロック → 連絡先（`.port`）の公開**で、連絡先は DB を確保できたプロセスだけが公開する（DB を取れずに終わるプロセスが「前に出した」と答えることは無い）。起動中の側は、**メインの窓があって前に出せたときだけ `ok`** を返す（窓ができる前は `notready`）。2 つめは約 8 秒の間、0.2 秒おきに「ロックを取り直す → 連絡する」を繰り返す（起動中の窓ができるのを待つ。先の方がいなくなってロックが取れたら、ふつうの起動として続ける）。その間に `ok` が来なければ「すでに起動しています」のダイアログを出して終了コード 1 で終わる。`tauri-plugin-single-instance` は使わない（鍵は `identifier` で、任意の `semver` feature でも足すのは SemVer 互換の部分だけ＝`1.2.x` と `1.3.0` はぶつかり「版が違えば同時に起動してよい」を満たさないうえ、crate も増えるため。新しい依存・capability は無い）。
  - **データフォルダの排他（版違い・開発版）**: 版の違うものや別のアプリ（`identifier` 違い）は同時に起動できるが、同じデータフォルダの DB は 1 つのプロセスだけが開く。DB の隣の `admin-template.sqlite3.lock` を OS のファイルロックで取り、取れなければ DB を開く前に起動失敗のダイアログ（`startup_dialog.rs`）を出して終了コード 1 で終わる。ロックはプロセスの終わりまで持ち、落ちても OS が外す（残ったファイルは無害）。**起動時のリストアの適用（`apply_pending_restore_at_startup`）はロックを取った後**になった。
  - `pnpm tauri dev` とインストール版（同じ identifier・同じ版）: 鍵が違う（`-dev`）ので「窓を前に出して黙って終わる」ことはなく、後から起動した方がデータフォルダのダイアログを出して終わる（同時には動かせない。どちらかを終了する）。`tauri dev` を 2 つ起動すると、2 つめは 1 つめの窓を前に出して終わる。
  - **消費側への注意**: rename・scaffold はそのまま通る（鍵は実行時に `tauri.conf.json` の `identifier`・`version` から作り、ロックは `app_data_dir()` に置くので、`rename.mjs` の後は新しい identifier のフォルダに付いていく。`rename.mjs`・`scaffold.mjs` の変更は無い）。コピーしたテンプレート（経路 B）は、`src-tauri/src/instance_guard.rs` を写し、`lib.rs` に `mod instance_guard;`・`run()` の **最初の** `.plugin(instance_guard::init())`・`setup` の `InstanceGuards` の確認（`db_path` の直後）を足す。DB のファイル名を変えているアプリは `instance_guard::DB_FILE_NAME` を合わせる。データフォルダに `*.lock`・`*.port` の小さいファイルが増える（版ごとに `single-instance-…` が 2 つ残る。消してよいのはデスクトップ版がすべて止まっているときだけ。Unix では動いている間にロックのファイルを消すと、ロックが外れないままパスだけが消え、次の起動が新しいファイルでロックを取れてしまう）。同じ DB を 2 つのデスクトップのプロセスで開く運用（ふつうは無い）はできなくなる。`banto-serve` はこのロックを取らない（範囲の外）。**このロックを持たない旧版（#1028 より前の版）も対象外**: 旧版は DB を開く前にロックを取らないので、旧版と新しい版の間には排他が効かない（旧版が動いていても新しい版は起動し、その逆も起きる）。導入するときは、**旧版をすべて終了してから**新しい版を起動する。

- fix(admin-template): pop-out の**パネルの窓を開くと、NVDA が題名の後に文書の URL（`http://localhost:1420/panel/monthly`）を読んでいた**のを直した（#1024）。Svelte が描く前は body が空で、その間に NVDA が仮想バッファを作ると子の無い文書の value（URL）だけを読むため、`app.html` の `%sveltekit.body%` の外に、見えない「読み込み中…」/ Loading… の 1 行（`#banto-boot-status`）を置き、ルートの `+layout.svelte` がアプリを描いたら消す。文言は `app.html` に書かず、辞書の `common.loading` を使う（conventions §13）: 新しい `src/hooks.server.ts` の `transformPageChunk` が、シェルを作るとき（ビルドの `index.html` と `vite dev` の両方）に全ロケールの文言を Paraglide から取って `data-messages` に入れ、`app.html` の script が最初の描画前に `<html lang>` のものを選ぶ。保存言語から `<html lang>` を決める最初の script も、en/ja の決め打ちをやめ、同じ hooks が `<meta name="banto-locales">` に入れる Paraglide のロケール一覧と既定（`ja` があれば `ja`、無ければ baseLocale）を使う（保存言語が一覧に無ければ既定）。`messages/*.json` の文言を変えるとそのまま変わり、ロケールを足しても `hooks.server.ts` は直さなくてよい。見た目は変わらない。
  - **消費側への注意**: `apps/admin-template` の `src/app.html` と `src/routes/+layout.svelte` の写しを持つ下流は、同じ変更（`#banto-boot-status` の要素と script、`<meta name="banto-locales">`、layout の `$effect`）と **`src/hooks.server.ts`（`%banto.bootStatus%`・`%banto.locales%` を置き換える `transformPageChunk`）を必ず一緒に**取り込むと効く。`app.html` だけを写して hooks を写さないと、配信する HTML に `%banto.…%` が残り、最初の script が JSON を読めずに保存済みの言語（`en` など）を初期表示で `ja` に落とし、読み込み中の文言も空のまま（この直しが効かない）。すでに `src/hooks.server.ts` を持つ下流は、ファイルを置き換えず、その `handle` の `resolve(event, { transformPageChunk })` に同じ置き換えを足す（`sequence` で組むなら別の `handle` として並べてもよい）。どれも取り込まなければ今までどおり動く。外部利用 fixture の `app.html` は最小のため変えていない。
- fix(tauri-panel, admin-template): pop-out の**パネルの窓を開いた直後に、スクリーンリーダー（NVDA）が文書を `app.html` の固定の題名（「Banto」）で読んでいた**のと、**どの窓でも最初のランドマークの前で「クリック可能」と読んでいた**のを直した（#1024）。
  - 題名: パネルの窓は SPA（SSR なし）なので、ページの `<svelte:head>` が題名を付けるまでの間（アプリの起動の間）は `app.html` の `<title>` が文書の名前だった。plugin `banto-tauri-panel` の `open` が、窓を作るときに **`title` を文書の題名にも入れる script** を `initialization_script` で渡す（`<title>` を読み終えた時点で 1 回だけ置き換える。ページが後から付ける題名はそのまま通る）。script を作る `document_title_script(title)` を公開した。テンプレートのパネルのページの題名は、窓の題名と同じ「パネルの名前」だけにした（今までは「パネルの名前 - Banto」。途中で名前が変わらないように）。
  - 「クリック可能」: Svelte 5 は click などの listener をアプリを mount した要素（`app.html` の `<div style="display: contents">`）と `document` にまとめて付ける。Chromium は click の listener を持つ要素に既定の動作「click」を付け、NVDA はそれを「クリック可能」と読む（`document` の listener は「祖先がクリック可能」の扱いで、読まれない）。テンプレートの `app.html` の包みの `<div>` に **`role="presentation"`** を付け、アクセシビリティの木から外した（見た目・イベントは変わらない）。
  - **消費側への注意**: plugin の変更は、crate を更新すれば効く（**capability は増えない**。コマンドの引数・戻り値も変わらない）。パネルの窓のルートを自分で持つアプリは、文書の題名を窓の題名（`open` の `title`）と同じ文字列にしておくと、読まれる名前が途中で変わらない（別の題名を付けていても壊れない。ページの題名が後から残る）。「クリック可能」の直しは **`app.html` がアプリの持ち物なので自分で写す**: `%sveltekit.body%` を包む `<div>` に `role="presentation"` を足す（パネルの窓を使わないアプリにも効く。[panel-windows.md「3. フロント: パネルの窓のルート」](docs/recipes/panel-windows.md)）。

- fix(grid-svelte, admin-template): NVDA で grid を読むときの**名前**を直した（#1016 の項目 1・2・4。項目 3（セルを選んだあとの NVDA のモード）・5（Tab の止まり場）は別の PR）。(1) **列見出し（`columnheader`）の名前を列名だけに**した（`aria-label`）。今までは絞り込みボタンの名前（「IDの絞り込み」）や見出しのチェックボックスの名前が混ざり、セルを読むたびに「IDIDの絞り込み」のように読まれていた。ボタン・チェックボックスの名前は変えない。選択列の見出しは新しい `GridMessages.selectColumnLabel`（既定「選択」）。(2) **grid の外枠（`role="grid"`）に名前を付けた**: 「選択を解除」で帯が消えるとフォーカスは外枠に戻る（これは変えない）が、名前が無いと NVDA が中身を全部読んでいた。新しい prop `label`（なければ新しい `GridMessages.gridLabel`、既定「データ一覧」）。テンプレートの一覧は「商品の一覧」のようにリソース名から付ける（`resource.gridLabel`）。(3) **件数を桁区切りで揃えた**: 既定の `GridMessages` の `selectAllRows`・`selectAllLoadedRows`・`selectionStatus`・`selectAllMatching`・`allMatchingStatus` は、数を `toLocaleString('ja')` で書く（端末のロケールに依らず「該当する全1,000件を選択」。テンプレートは表示言語で書く `formatCount`、削除ボタンの「1,000件を削除」も同じ）。メッセージ関数の引数は今までどおり number。
  - **消費側への注意**: 列見出しの名前・grid の名前・件数の文字が変わる。e2e で `getByRole('columnheader', { name: '価格' })` を使っていれば今までどおり通る（列名の部分一致）が、`'価格の絞り込み'` を含む名前で見出しを探していたり、1,000 以上の件数を `/該当する全\d+件を選択/` や `${count}件を…` の文字で探していたりすると、桁区切りのカンマで外れる。`getByLabelText('列名')` は列見出しにも当たるので、入力欄を探すなら `getByRole` などで絞る。自前の `messages`（`GridMessages`）で件数の文を書いているアプリは、揃えるなら `count.toLocaleString(表示言語)` を通す（引数は number のまま）。`selectColumnLabel`・`gridLabel` は省略でき、既定は日本語。外枠の名前を変えたい（「商品の一覧」など）なら `BantoGrid` に `label` を渡す。コピーしたテンプレート（経路 B）は `i18n.ts`・`messages/*.json`（`grid.selectColumnLabel`・`grid.gridLabel`・`resource.gridLabel`）・`ResourceClientGrid`/`ResourceServerGrid` の `label` を写す。
- feat(banto-tauri-panel, admin-core, admin-template): pop-out で**パネルの窓を開いた直後、ページが描かれるまでの約 2 秒、窓の中が白かった**のを直した（#1015。ダークテーマで目立つ）。plugin `banto-tauri-panel` の **`open` に省略可の引数 `background`（`"#rrggbb"`）**を足し、受け取ったら窓をその背景色で作る（形は純粋な `banto_tauri_panel::parse_background` で検査し、違えばエラー。不透明のみ: WebView2 は背景の alpha を 0 と 255 しか扱えない）。`Builder::background("#rrggbb")`（`PanelConfig::background`）で、引数が無い呼び出しの既定の背景色も決められる（`validate` が形を検査し、違えば起動時に止める。引数の値が優先）。`@banto/admin-core` の `openPanelWindow` と `createPanelPopOut` のオプションに、**窓の背景色を返す任意の関数 `background?: () => string | undefined`** を足した（開くたびに呼ぶので、テーマの切り替えに追従する。`undefined` か空なら `background` を渡さず、plugin の既定のまま）。テンプレートは `popout.ts` の `readPageBackground`（今の画面の `body` → `html` の背景色を `#rrggbb` にする。`oklch()` など `rgb()` で読めない色は canvas で変換し、それでも読めなければ渡さない）を渡す。あわせて `app.html` に、テーマの CSS が届くまでの背景（`:where()` なので theme の `html { background }` が置き換える）を足し、ページの読み込み中も白くならないようにした。
  - **消費側への注意**: 何もしなくても今までどおり動く（`background` を渡さない窓は今までと同じ）。効かせるには、`createPanelPopOut` / `openPanelWindow` に `background` を渡す（capability の追加は要らない。同じ `open`）。plugin を使うアプリが Rust の `PanelConfig` を `..` なしの構造体リテラルで作っていると、新しい欄 `background` でコンパイルが落ちる（`..PanelConfig::default()` を使う）。また公開の `ConfigError` に分岐 `InvalidBackground` が増えたので、`PanelConfig::validate()` のエラーを `_` なしの `match` で列挙しているコードもコンパイルが落ちる（`InvalidBackground` の分岐か `_` を足す）。コピーしたテンプレート（経路 B）は、`popout.ts` の `readPageBackground`・`cssColorToHex`（と `popout.test.ts`）と `app.html` の `<style>` を写す。

- fix(admin-core, tauri-panel, admin-template): pop-out で**パネルを窓に出している間に「レイアウトを既定に戻す」を選ぶと、そのパネルが窓と dock の二重になっていた**のを直した（#1021。#1018 の既知の残り）。plugin `banto-tauri-panel` に、パネルの窓を閉じるコマンド **`close`** を足した（引数は `id`。plugin が作った窓だけを閉じ、窓を閉じたら `true`、窓が無ければ `false` を返す。閉じた窓の位置・大きさの記憶と `banto://panel-closed` は今までどおり）。`@banto/admin-core` には `PANEL_CLOSE_COMMAND`・`closePanelWindow(id, { isTauri, invoke })` と、`createPanelPopOut` の戻り値の **`closeWindows(ids?, { saved }?)`**（型 `PanelWindowsClosed` = `{ closed, failed }`、`PanelWindowsCloseOptions`）を足した。`closeWindows` は、dock がパネルを自分で取り戻したとき（既定の配置に戻した、など）に呼ぶ: 窓を閉じ、`isPoppedOut` を `false` にし、覚え（`storage`）から消し、**`restore` は呼ばない**（その窓の `banto://panel-closed` でも呼ばない。知らせが届く前に同じ id をもう一度閉じても同じ）。**`saved`（「パネルが戻った配置を保存できた」の Promise。`restore` の戻り値と同じ意味）を渡すと、覚えから消すのはそれが `false` 以外で解決した後**になる: 保存に失敗した・保存の前にアプリが終わったときは id が残り、次の起動の `connect()` がそのパネルを `restore` する（保存済みの古い配置にはパネルが無いので、覚えを先に消すとパネルがどこにも無くなる）。`ids` を省くと窓に出しているパネル全部、渡すとその id（覚えていない窓も plugin が持っていれば閉じる）。**閉じられなかった窓**（capability に許可が無い、など）は `failed` に理由つきで返し、パネルは「窓に出している」扱いのまま残す（覚えも残る。あとでその窓を閉じれば今までどおり `restore` が呼ばれる）。reject はしない。テンプレートのダッシュボードの「レイアウトを既定に戻す」は、**配置の差し替えが適用されたときだけ**窓を閉じ（未適用のメモで取り消したときなどは閉じない）、覚えはリセットの保存が確かめられるまで残す（`createLayoutSaveWatch` の `next()` を差し替えの前に取って `saved` に渡す）。
  - **消費側への注意（pop-out を使うアプリ）**: capability に **`"banto-tauri-panel:allow-close"`** を足す（`allow-open`・`allow-list` の隣）。足さなくても今までどおり動くが、`closeWindows`（と `closePanelWindow`）は失敗する（`failed` に入り、窓は開いたまま）。`createPanelPopOut` を自分で配線していて、パネルを dock に入れ直す操作（配置のリセット・保存した配置の読み直し）があるアプリは、その操作が**適用された後で** `popOut.closeWindows()` を呼ぶ（配置を保存しているなら `saved` も渡す。[panel-windows.md「配置を既定に戻すとき」](docs/recipes/panel-windows.md)）。コピーしたテンプレート（経路 B）は、ダッシュボードの `+page.svelte` の `resetDockLayout` と `capabilities/default.json` を写す。`PanelPopOut` を自分で実装している（モックなど）コードは `closeWindows` を足す。

- fix(admin-core, dock-svelte, admin-template): pop-out で**窓を閉じて dock に戻したパネルが、戻した配置の保存に失敗すると次の起動でまた dock から消えていた**のを直した（#1019。#1013 の続き）。`createPanelPopOut` は、パネルを戻した時点ではなく、**戻した配置が保存できたとわかった時点**で覚え（`storage`）から id を消す: `restore` が「保存できたか」を返せるようになり（型 `PanelRestoreSaved` = `void | boolean | PromiseLike<boolean | void>`。オプションの戻り値の型は、今までの `restore` がそのまま通るように `unknown`）、Promise を返すと `false` 以外で解決するまで id を残す（`false`・reject・解決しないままのときは残り、次の `connect()` がもう一度 `restore` する）。`isPoppedOut` は今までどおり、戻した時点で `false`。そのために `createDockLayoutStore` の **`commit` が `Promise<DockLayoutSaveOutcome>` を返す**ようになった（`'saved'`・`'unchanged'`・`'failed'`・`'dropped'`。reject しない。debounce でまとまった報告は同じ答え。型 `DockLayoutSaveOutcome` を公開）。admin-core は dock-svelte を import しないので、つなぐのはアプリ: テンプレートは `popout.ts` の `createLayoutSaveWatch` で「`restore` より後の報告が保存できた」を `restore` の戻り値にしている。保存を確かめた後に利用者が閉じたパネルは戻らない。判断は [ADR-0037](docs/adr/0037-tauri-panel-plugin.md)、配線は [panel-windows.md](docs/recipes/panel-windows.md)。
  - **消費側への注意**: どちらも今までの書き方のまま動く（`restore` が何も返さなければ、その場で忘れる＝今までの振る舞い。`commit` の戻り値は受けなくてよい）。直しを効かせるには、**dock の配置を provider に保存していて pop-out も使うアプリ**で、`onLayoutCommit` の報告を 1 か所に通し、`restore` から「保存できた」の Promise を返す（[panel-windows.md「戻した配置が保存できるまで覚えておく」](docs/recipes/panel-windows.md)）。コピーしたテンプレート（経路 B）は `popout.ts` の `createLayoutSaveWatch`（と `popout.test.ts`）・ダッシュボードの `+page.svelte` の `reportLayout`・`restore` を写す。`DockLayoutStore` を自分で実装・モックしている型は、`commit` の戻り値を `Promise<DockLayoutSaveOutcome>` に合わせる（`void` を返す実装は型検査で落ちる）。`PanelPopOutStorage` を自前で持つアプリは、`load` が作成時の 1 回だけでなく、後から届いた保存の確認のときにも呼ばれる（そのときの中身からその id だけを抜いて `save` する）。

- fix(admin-core, tauri-panel, admin-template): pop-out で**パネルを窓に出したままメインの窓を閉じると、次の起動でそのパネルが dock に無かった**のを直した（#1013）。`createPanelPopOut` が、窓に出しているパネルの id を覚える（`detach` から `restore` まで。保存先は新しい `storage?: { load, save }` で注入。型 `PanelPopOutStorage`）。`connect()` のたびに、plugin の新しいコマンド **`list`**（今開いているパネルの窓の id。`PANEL_LIST_COMMAND`・`listPanelWindows`）と突き合わせ、覚えているのに窓が開いていないパネルを `restore` で dock に戻す。窓が開いているもの（メインの再読み込み・画面の出入り）は戻さない（二重にしない）。`list` に失敗したら何も戻さず、新しい `onListError` に理由を渡す（確かめずに戻すと、窓が開いたままのときに dock と窓の二重になるため。パネルは「窓に出している」扱いで残り、`focus` で窓を開き直せる）。テンプレートは利用者ごとの localStorage（`banto.dashboard.popout:<owner>`）に覚え、`connect()` は保存したレイアウトの読み込みの後に呼ぶ（`DockHost` の mount は待たない。狭い画面で dock が無い間に戻したパネルは `restore` の中で保存する）（[ADR-0037](docs/adr/0037-tauri-panel-plugin.md) §5、[panel-windows.md](docs/recipes/panel-windows.md)）。
  - **消費側への注意（pop-out を使うアプリ）**: capability に **`"banto-tauri-panel:allow-list"`** を足す（`allow-open` の隣）。足さなくても今までどおり動くが、#1013 の直しは効かない（`list` が失敗して何も戻さない）。`createPanelPopOut` を自分で配線しているアプリは、`storage` を渡すと次の起動で戻るようになる（渡さなければ、覚えはその画面にいる間だけ）。`connect()` は、保存した dock のレイアウトを読み終えてから呼ぶ。コピーしたテンプレート（経路 B）は `popout.ts`・ダッシュボードの `+page.svelte` の pop-out の配線・`dashboardLayout.ts` の `DASHBOARD_POPOUT_STORAGE_KEY`・`capabilities/default.json` を写し直す。
- fix(admin-core, admin-template): pop-out で**窓に出しているパネルが表示メニューでチェックなしになり、選ぶと窓と dock の二重になっていた**のを直した（#1014）。`createPanelPopOut` の戻り値に `isPoppedOut(id)`・`subscribe(cb)`（変化の知らせ。admin-core は Svelte に依存しないので購読関数）・`focus(content)`（窓を前に出す。窓に出していないパネルには何もしない）を足した。テンプレートのダッシュボードの表示メニューは、窓に出しているパネルをチェック付きで出し、選ぶと窓を前に出すだけにした（閉じるのは窓の ✕）。`createAppPanelPopOut` は `svelte/reactivity` の `createSubscriber` で包んだ、反応する `isPoppedOut` を返す。`PanelPopOut` を自分で実装している（モックなど）コードは 3 つのメンバーを足す。`focus` が窓を開く間に、`connect()` の照合が遅れて返した「窓なし」で `restore` が走り dock と窓の二重になるのを防ぐ（開く操作の開始以前に聞いた list の結果は、その id には使わない）。`focus` が窓を開けなかったときは、list で確かめて窓が無ければ dock に戻す（失敗は従来どおり reject）。
- fix(admin-template): ダッシュボードでドッキングしたペインの ✕・⧉ を押すと Svelte の `state_unsafe_mutation` が出ていたのを直した。IME の見張りの `focusout` が、ボタンと一緒にペインが消える後片付けの中で `$state` を書いていた。値が変わるときだけ microtask で書く（#1012）。
- chore(fixtures): v9.3.0 のタグ後の外部利用 fixture の ref を `v9.3.0` に更新した。[9.3.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `ab25b8d4`、`workflow_dispatch`）: [run 46109217404](https://github.com/tyaro/banto/actions/runs/46109217404)（success）。
  - タグの push（`v10.0.0`、main の `ab25b8d4121990fc4fd44f9aaaefcc739fc7f47b`）: [run 46109420923](https://github.com/tyaro/banto/actions/runs/46109420923)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った。v9.3.0 からは Rust だけが変わった）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.1                          |
    | SvelteKit          | 3.4.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.1（20ddd0171 2026-11-25） |

## [9.3.0] - 2026-11-27

**v9.3.0 — pop-out のパネルの窓を再利用できる Tauri v2 の plugin の crate `banto-tauri-panel` と `@banto/admin-core` の口（`openPanelWindow`・`listenPanelClosed`・`createPanelPopOut`）に置いた（#1006、[ADR-0037](docs/adr/0037-tauri-panel-plugin.md)）。`DateRangePicker` のカレンダーの日の読み上げに開始日・終了日を足した（#997）。テンプレートの pop-out を上の plugin に置き換えた。** 既存の公開 API の削除・改名は無く、公開の union に種類も足していない。migration も増えない。**minor にした理由**: 新しい crate・公開の口・`UiMessages` の省略できるキーを足しただけの後方互換の機能追加（[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)）。

移行の手順（v9.2.x から）:

1. 依存のタグを `v9.2.0` から `v9.3.0` に上げる（npm と Rust を同じタグに）。
2. **pop-out を使うなら新 crate を足す（任意）**: `banto-tauri-panel = { git = "https://github.com/tyaro/banto.git", tag = "v9.3.0" }`。使い方は [docs/recipes/panel-windows.md](docs/recipes/panel-windows.md)。
3. **コピーしたテンプレートの pop-out（経路 B）**: 自前の `panel_open` コマンドと `popout.ts` の中身を plugin と `createPanelPopOut` に置き換えられる（任意。写しのままでも動く）。置き換えの手順は下の「消費側への注意」。
4. DB・設定は変更なし。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 16。

消費側への注意（確かめるもの）:

- **パネルの id の文字の制限**: `banto-tauri-panel` が通す id は ASCII の英数字と `-`・`_`（64 文字まで）だけ。日本語や `/`・空白を含む id のパネルを pop-out に出していると、窓を開けない（`createPanelPopOut` は窓を開けなかったときパネルを dock に戻す）。id を制限に合わせる。
- **テンプレートを写したアプリで pop-out を使っているなら**: `src-tauri/Cargo.toml` に `banto-tauri-panel` を足し、`lib.rs` の `panel_open`（本体と `invoke_handler` の登録）を `.plugin(banto_tauri_panel::init())` に替え、capability に `banto-tauri-panel:allow-open` を足し、`popout.ts` とダッシュボードの `onPopOut` の配線をテンプレートの形に合わせる。capability を残したまま依存を外すと `tauri-build` が「知らない permission」で落ちる（[remove-optional-assets.md](docs/recipes/remove-optional-assets.md)）。位置・大きさの記憶とメインの窓と一緒に閉じる振る舞いは、plugin に替えたときに入る。
- **新しい `UiMessages` のキー**: `dateRangePickerDayStart(date)`・`dateRangePickerDayEnd(date)`・`dateRangePickerDayBoth(date)`。どれも省略でき、既定は日本語。自前の `UiMessages` を渡しているアプリは、他の言語の読み上げが要るなら 3 つを足す（足さなくてもコンパイルでき、日本語の既定で読まれる）。
- **外部利用 fixture は `default-features = false`** で `banto-tauri-panel` を導入する（tauri の配線を引かず、規則の部分だけを試験する形）。
- 依存を上げずに留まれるか: できる（`v9.2.0` のタグに固定したまま使える）。DB の変更は無く、旧版のバイナリへそのまま戻せる。

### 変更の一覧

- feat(ui): `DateRangePicker` のカレンダーで、期間の開始日・終了日の日の読み上げに「開始日」「終了日」を足した（#997、D13 の b）。同じ日は「開始日・終了日」を 1 回、仮の期間（終了日を選ぶ前）は起点の日だけが開始日。`UiMessages` に省略できる `dateRangePickerDayStart(date)`・`dateRangePickerDayEnd(date)`・`dateRangePickerDayBoth(date)` を足した（既定は日本語、テンプレートは ja・en と `dateRangePickerMessages()`）。`DatePicker` とシンプルな 3 部品の DOM は変えない。実機のスクリーンリーダーでの確認はまだ。
- feat(tauri): pop-out のパネルの窓を、再利用できる Tauri v2 の plugin の crate **`banto-tauri-panel`**（`crates/banto-tauri-panel`）に置いた（#1006、[ADR-0037](docs/adr/0037-tauri-panel-plugin.md)。下流の banto-industrial#1281 の前提）。plugin は、パネルの窓を開く（同じ id の窓が開いていれば前に出すだけ）・閉じたら `banto://panel-closed`（payload は id）・**位置と大きさを id ごとに覚える**（app の data dir の `panel-windows.json`。画面の外なら既定の位置・大きさで開く）・**メインの窓を閉じたらパネルの窓も閉じる**、を持つ。ルートの形（既定 `panel/{id}`）・ラベル・大きさ・記憶の保存先を `Builder` で渡せ、記憶と「一緒に閉じる」は切れる（`remember_geometry(false)`・`close_with_main(false)`）。パネルの id は ASCII の英数字と `-`・`_`（64 文字まで）だけを通す。規則のある部分（id・ルート・画面の外の判定・記憶の読み書き）は tauri に依存しないモジュールで、CI の rust の job が `cargo test -p banto-tauri-panel --no-default-features` で試験する。Tauri の配線は tauri-check.yml（コンパイル・clippy）と実機で確かめる。外部利用 fixture は `default-features = false` で導入する。
- feat(admin-core): `openPanelWindow`・`listenPanelClosed`・`createPanelPopOut`（と `PANEL_OPEN_COMMAND`・`PANEL_CLOSED_EVENT`、型）を公開した（#1006）。`isTauri`・`invoke`・`listen` は注入する（`@tauri-apps/api` に依存しない）。`createPanelPopOut` は dock に渡す `onPopOut` と、閉じた知らせでパネルを dock に戻す購読（`connect()`）を 1 つにまとめ、窓を開けなかったときもパネルを dock に戻す。ブラウザでは `onPopOut` が `undefined`（pop-out のボタンを出さない約束はそのまま）。使い方は [docs/recipes/panel-windows.md](docs/recipes/panel-windows.md)。
- refactor(template): admin-template の自前の `panel_open` コマンドと `popout.ts` の中身を、上の plugin と admin-core の口に置き換えた（#1006）。`src-tauri` は `.plugin(banto_tauri_panel::init())` と capability の `banto-tauri-panel:allow-open`、`popout.ts` は `createAppPanelPopOut`（`isTauri`・`invoke`・`listen` を束ねるだけ）になった。**テンプレートを写したアプリ（経路 B）で pop-out を使っているなら**: `src-tauri/Cargo.toml` に `banto-tauri-panel` を足し、`lib.rs` の `panel_open`（本体と `invoke_handler` の登録）を `.plugin(...)` に替え、capability に `banto-tauri-panel:allow-open` を足し、`popout.ts` とダッシュボードの `onPopOut` の配線をテンプレートの形に合わせる。写しのままでも動く（`panel_open` はアプリの中のコマンドで、banto の公開の口ではない）が、位置・大きさの記憶とメインと一緒に閉じる振る舞いは plugin に替えたときに入る。
- chore(fixtures): v9.2.0 のタグ後の外部利用 fixture の ref を `v9.2.0` に更新した。[9.2.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `8e795a2c`、`workflow_dispatch`）: [run 45848833245](https://github.com/tyaro/banto/actions/runs/45848833245)（success）。
  - タグの push（`v9.3.0`、main の `8e795a2ca72682c6463c2b501f863a2991d36937`）: [run 45849283321](https://github.com/tyaro/banto/actions/runs/45849283321)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った。v9.2.0 と同じ）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.1                          |
    | SvelteKit          | 3.4.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

## [9.2.0] - 2026-11-26

**v9.2.0 — 一覧が 0 件のときの次の一手の導線と `BantoGrid` の `empty` snippet（#712）、ブラウザ単体のデモでユーザー一覧と監査ログを読み取り専用の見本で表示（#712）、dock の区画へのドロップ後のフォーカスの復帰（#694）、`computeDropRegion` の非推奨、テンプレートの PowerShell の起動の一本化（#817）と paraglide の `outputStructure` の明示（#806）。** 共通パッケージ・クレートの API の削除・改名は無く、公開の union に種類も足していない（v9.1.1 からの `crates/*/src` に `pub` の削除・変更なし、`packages/*/src/index.ts` に export の削除なし。差分はコメント 1 行）。migration も増えない。**minor にした理由**: `@banto/grid-svelte` の `BantoGrid` に任意の `empty` snippet を足した（後方互換の機能追加）。既存のコードはそのままコンパイルでき、DB の作り直しも要らない（[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)）。改名（`isUsersAdminAvailable` → `isUsersAdminWritable`）と辞書キーの削除は、コピーしたテンプレートの中だけで、共通パッケージの API ではない（下の B）。

移行の手順（v9.1.x から）:

1. 依存のタグを `v9.1.1` から `v9.2.0` に上げる（npm と Rust を同じタグに）。
2. **`computeDropRegion`（`@banto/dock-svelte`）を呼んでいるアプリを洗う（#995 の消費側への注意）。** `@deprecated` を付けた。動きは変わらないが、次の major で消す。十字のボタンの配置は `crossButtons`、当たり判定は `hitGuideButton`（外周は `edgeButtons` / `computeEdgeDrop`）へ移す。
3. **コピーしたテンプレートのユーザー管理・監査ログを取り込むなら（#994 の消費側への注意）**: `usersAdmin.ts` の `isUsersAdminAvailable` は `isUsersAdminWritable` に改名した（意味も「使えるか」から「書き込めるか」に変わる。デモでは読み取りが見本データを返す）。辞書の `users.unavailableTitle`・`users.unavailableDesc`・`audit.unavailableTitle`・`audit.unavailableDesc` は消し、`users.demoNotice`・`audit.demoNotice` を足した。自前の画面や試験がこの関数・キーを使っていれば直す。取り込まなければ今までどおり動く。
4. **コピーしたテンプレートの一覧（`ResourceListPage`）を取り込むなら（#993 の消費側への注意）**: 0 件の一覧に「最初の 1 件を作成」「CSV から取り込む」のボタンが出る。ヘッダの「新規作成」とは別の名前なので、`getByRole('button', { name: '新規作成' })` の試験は 0 件の一覧でも 1 つに当たる。0 件の一覧を写す visual の基準画像は作り直しが要る。
5. コピーしたテンプレートのそのほかの取り込みは下の B、DB は下の C（変更なし）。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 15。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、dock の区画へのドロップ・浮動にするドロップの後のフォーカスの位置（#694）と、`BantoGrid` の 0 件の文字が横スクロールしても見える枠の中に留まること（#712）。型エラーになる変更は無い（`computeDropRegion` はエディタと lint が非推奨の印を出す）。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v9.1.1` → `v9.2.0`（npm と Rust を同じタグに）。追加: grid-svelte（`BantoGrid` の `empty` snippet）。修正: dock-svelte（ドロップ後のフォーカス）。**非推奨: dock-svelte の `computeDropRegion`（次の major で消す）。** API の削除・改名は無い。                                                                                                                                                                                                                         |
| B. コピーしたテンプレート        | あり | 一覧の 0 件の導線（`ResourceListPage`・`ResourceClientGrid`・`ResourceServerGrid`）、デモのユーザー一覧・監査ログの見本（`usersAdmin.ts`・`auditLogAdmin.ts`・`providers/demoUsers.ts`・`providers/demoAuditLog.ts`・`/users`・`/audit-log`）、辞書、PowerShell の起動の一本化（`elev`・`src-tauri` の `firewall_status.rs`）、paraglide の `outputStructure`（`vite.config.ts`・`package.json`）、E2E。**改名と辞書キーの削除あり（消費側への注意）。** 取り込みは任意。 |
| C. DB・設定・配布資産            | なし | migration の追加は無い。設定キーの追加・変更なし。`tauri.conf.json` は版数のみ。                                                                                                                                                                                                                                                                                                                                                                                          |

### A. 共通パッケージ・クレート

- 対象: `@banto/grid-svelte`・`@banto/dock-svelte`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v9.1.1` → `v9.2.0`（npm と Rust を同じタグに）。
- 追加 API（任意。使わなければ今までどおり）:
  - grid-svelte: `BantoGrid` の `empty`（snippet）。行が 1 件も無いとき（絞り込みで 0 件になったときも）、`messages.emptyState` の文字の代わりに描く。グリッドは「本当に空」か「絞り込みの結果」かを決めないので、ページ側で出し分ける（#712）。
- 挙動の変化（タグを上げるだけで変わるもの。コードの書き換えは要らない）:
  - **dock-svelte（#694 の拾い残し）**: 区画へのドロップ（十字のガイドの中央＝タブ化、矢印＝分割）と、docked の pane を浮動にするドロップでも、`<body>` に落ちたフォーカスを戻す。戻す先はフォーカスのあった pane の今の場所、無ければ元の区画、それも無ければ動かした pane。フォーカスがまだどこかにあるときは動かさない。「パネルの操作」メニューからの移動は変わらない。
  - grid-svelte: 0 件の文字（`messages.emptyState`）が、列の合計が枠より広くても見える枠の中に留まる（`position: sticky`、幅は viewport）。
- **非推奨（次の major で消す）**: dock-svelte の `computeDropRegion`（#694 PR-2 より前の「端 25% の帯」の判定。ドラッグはもう使っていない）。動きは変わらない。代わりは `crossButtons` + `hitGuideButton`（外周は `edgeButtons` / `computeEdgeDrop`）。
- 移行注意（ソース互換の破壊）: なし。公開の型に必須のフィールドは足していない。公開の union に種類は足していない。
- 消費側への注意（確かめるもの）:
  1. **`computeDropRegion` を呼んでいるアプリ**: 次の major までに `crossButtons` + `hitGuideButton` へ移す。
  2. **dock を使うアプリで、ドロップの後のフォーカスを自前で置いているもの**: フォーカスがすでにどこかにあれば dock は動かさないので、そのままでよい。`<body>` に落ちたままを前提にした試験があれば直す。
  3. **`BantoGrid` の 0 件を写す visual の基準画像**: 横に広い表では文字の位置が変わりうる。
- 依存を上げずに留まれるか: できる（`v9.1.1` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まなくても、A のタグを上げたテンプレートは今までどおり動く。`git diff --stat v9.1.1 HEAD -- apps/admin-template/src` で洗った一式）:
  - **一覧が 0 件のときの導線（#712）**: `src/lib/resource/ResourceListPage.svelte`（`emptyActions`・`emptyList` snippet。検索・絞り込みの結果が 0 件のときは導線を出さず、条件を変える案内）・`src/lib/resource/ResourceClientGrid.svelte`・`src/lib/resource/ResourceServerGrid.svelte`（`empty` を `BantoGrid` へ渡す。読み込み中とエラーのときは渡さない）。`BantoGrid` の `empty` を使うので、A の `v9.2.0` が要る。
  - **デモのユーザー一覧・監査ログの見本（#712）**: `src/lib/banto/usersAdmin.ts`（**`isUsersAdminAvailable` → `isUsersAdminWritable` に改名**。デモでは `listUsers` が見本を、`listPermissionCatalog` が空の一覧を返し、書き込みは `DEMO_MODE_MESSAGE` で拒否のまま）・`src/lib/banto/auditLogAdmin.ts`（デモでは `listAuditLog`・`getAuditConfig` が見本を返す。`isAuditLogAvailable()` はデモで偽のまま）・`src/lib/banto/providers/demoUsers.ts`（新）・`src/lib/banto/providers/demoAuditLog.ts`（新）・`src/lib/banto/providers/demo.ts`（コメントのみ）・`src/routes/(app)/users/+page.svelte`・`src/routes/(app)/audit-log/+page.svelte`、単体試験（`usersAdmin.test.ts`・`auditLogAdmin.test.ts`）。Tauri・LAN（組み込みサーバー）での動きは変わらない。
  - **辞書**: `messages/{ja,en}.json`。追加は `resource.emptyCreate`・`resource.emptyImport`・`resource.emptyTitle`・`resource.emptyDesc`・`resource.emptyFilteredTitle`・`resource.emptyFilteredDesc`・`users.demoNotice`・`audit.demoNotice`。**削除は `users.unavailableTitle`・`users.unavailableDesc`・`audit.unavailableTitle`・`audit.unavailableDesc`。**
  - **PowerShell の起動の一本化（#817、Windows）**: `elev/src/win.rs`（`run_powershell`・`RunOutput`・`RunError` を公開）・`elev/src/powershell.rs`・`src-tauri/src/firewall_status.rs`（独自の起動処理をやめて `admin_template_fw_elev::win::run_powershell` を使う）。**挙動の変化**: `src-tauri` 側のファイアウォールの状態の照会も、`GetSystemDirectoryW` 配下の絶対パスの PowerShell を、最小の環境（`env_clear` の後に要るものだけ）・システムディレクトリを作業ディレクトリにして起動する（これまでは `%SystemRoot%` から組み立てたパスで、環境と作業ディレクトリは親のまま）。stdout の読み取りの失敗は、部分的な出力を成功扱いにせず `UnreadableOutput`（「結果を読み取れませんでした」）になる。昇格ヘルパーの側も、読み取りの失敗を `RunError::ReadOutput` で返す。
  - **paraglide の `outputStructure`（#806）**: `vite.config.ts`（`paraglideVitePlugin` に `outputStructure: 'message-modules'`）と `package.json` の `paraglide:compile`（`--output-structure message-modules`）。Vite プラグインの既定（virtual-modules）と CLI の既定のずれをなくす。生成物の形は CLI のこれまでの形と同じ。
  - **scaffold**: `scripts/scaffold.mjs` は、管理画面（`/users` など）を外すプリセットで `providers/demoUsers.ts` も消す。
  - **E2E**: `e2e/demo/admin-readonly.spec.ts`（新）・`e2e/demo/items-empty-state.spec.ts`（新）・`e2e/tests-add-resource/orders.spec.ts`（空の画面のボタンから作成へ入る）・`e2e/tests/smoke.spec.ts`、visual の基準画像（`users-*`。Linux で生成）。
  - core・`crates/` のテンプレート側の変更は無い。
- 取り込む手順: ① 依存を `v9.2.0` に上げる。② 一覧の 0 件の導線は、`src/lib/resource/` の 3 ファイルと辞書の `resource.empty*` の 6 キーを写す。③ デモの見本は、上のファイルを写し、`isUsersAdminAvailable` の呼び出しを `isUsersAdminWritable` に直し、辞書の `*.demoNotice` を足して `*.unavailable*` を消す。④ PowerShell の起動は、`elev/src/` と `firewall_status.rs` の差分を写す。⑤ paraglide は、`vite.config.ts` と `paraglide:compile` の両方に同じ指定を足す（片方だけにしない）。
- **消費側への注意（取り込むとき）**:
  1. **`isUsersAdminAvailable` を自前の画面・試験で呼んでいるアプリ**: `isUsersAdminWritable` に直す。デモで「利用できません」の表示を前提にした試験は、見本の一覧と読み取り専用の注記（`users.demoNotice`・`audit.demoNotice`）に直す。
  2. **`users.unavailable*`・`audit.unavailable*` の辞書キーを自前の画面で使っているアプリ**: キーを残すか、使う側を直す（辞書だけ写すと `m['users.unavailableTitle']` が型エラーになる）。
  3. **0 件の一覧の試験**: 空の画面のボタンは「最初の 1 件を作成」「CSV から取り込む」（`data-empty-action="create"` / `"import"`）。ヘッダの「新規作成」とは別の名前なので、`getByRole('button', { name: '新規作成' })` は 0 件の一覧でも 1 つに当たる。権限が無い・取り込みが使えないときは、そのボタンは出ない。
  4. **`banto add resource` の生成物**: `ResourceListPage` を使うので、取り込めば同じ導線が出る。
  5. **PowerShell の起動（Windows）**: 最小の環境で起動するので、`PATH` や自前の環境変数に頼る script を足しているアプリは、絶対パスで呼ぶように直す。
- **「取り込まなくても動く」が当てはまる範囲**: テンプレートをコピーして `@banto/*`・`banto-*` を Git 依存で引いているアプリ。v9.1.1 のテンプレートのコードは、依存を `v9.2.0` に上げてもそのままコンパイルでき、画面もそのまま動く。
- 詳しい手順と確認項目は [upgrading.md の例 15](docs/upgrading.md)。

### C. DB・設定・配布資産

- マイグレーション: **なし**（0016 のまま。v9.1.x の DB はそのまま使える）。
- 戻せる条件: DB の変更が無いので、旧版のバイナリへそのまま戻せる。
- 応答の形・設定キー・配布物: 変更なし。`tauri.conf.json` は版数のみ。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture` / `cargo test` / `pnpm dev`（画面が描画される）。
2. dock を使う画面: pane を区画へドロップ（タブ化・分割）した後と、浮動にした後に、フォーカスが `<body>` に落ちず pane の側にあること。
3. 一覧の導線を取り込んだアプリ: 0 件の一覧にボタンが出て、検索・絞り込みで 0 件のときは出ないこと。権限の無いロールでは「最初の 1 件を作成」が出ないこと。
4. デモの見本を取り込んだアプリ: ブラウザ単体のデモで `/users` と `/audit-log` が見本を表示し、書き込みが拒否されること。Tauri・LAN では今までどおり動くこと。
5. PowerShell の起動を取り込んだ Windows のアプリ: 設定のファイアウォールの状態が今までどおり出ること。
6. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。

### 変更の一覧

- fix(dock-svelte): 区画へのドロップ（十字のガイドの中央＝タブ化、矢印＝分割）と、docked の pane を浮動にするドロップでも、木の作り直しで `<body>` に落ちたフォーカスを戻す（#694 の拾い残し。外周へのドロップだけが直していた）。戻す先はフォーカスのあった pane（タブの組の中では表示中のタブの pane）の今の場所（その区画、タブになったならそのタブの組、浮動にした pane 自身ならその window）、無ければ元の区画、それも無ければ動かした pane。タブの組から 1 枚を動かしても、フォーカスは残ったタブや動かした側へ取り違えない。フォーカスがまだどこかにある（要素が生き残った、ホストや `beforePanelChange` が移した）ときは動かさない。「パネルの操作」メニューからの移動は、これまでどおり移動の側だけがフォーカスを置く。`DockHost.movePanel` は外周と同じ扱い。
- chore(dock-svelte): **非推奨（次の major で消す）**: `computeDropRegion`（#694 PR-2 より前の「端 25% の帯」の判定。ドラッグはもう使っていない）に `@deprecated` を付けた。動きは変わらない。十字のボタンの配置は `crossButtons`、当たり判定は `hitGuideButton`（外周は `edgeButtons` / `computeEdgeDrop`）を使う。
- feat(admin-template): ブラウザ単体のデモで `/users` と `/audit-log` を「利用できません」ではなく読み取り専用の見本データで表示する（書き込みは `DEMO_MODE_MESSAGE` で拒否のまま、#712）。conventions §10 を「管理系は拒否、ユーザー一覧と監査ログの読み取りだけ見本を許す」に改訂。
- feat(resource): 一覧が 0 件のとき、使える操作（新規作成・CSV 取り込み）の導線を出す（#712）。検索・絞り込みの結果が 0 件のときは導線を出さず、条件を変える案内にする。`banto add resource` の生成物にも効く（`ResourceListPage`）。`BantoGrid` に 0 件の表示を差し替える `empty` snippet を追加した。空の画面のボタンはヘッダと別の名前（「最初の 1 件を作成」「CSV から取り込む」）なので、`getByRole('button', { name: '新規作成' })` の試験は 0 件の一覧でも 1 つに当たる。
- refactor(admin-template): PowerShell の起動を `elev` の `win::run_powershell` に一本化した（#817）。`src-tauri` の `firewall_status.rs` の独自の起動処理をやめ、昇格ヘルパーと同じ実行器（`GetSystemDirectoryW` 配下の絶対パス・`env_clear` の後の最小の環境・システムディレクトリで起動・`CREATE_NO_WINDOW`・タイムアウト・出力の上限）を使う。stdout の読み取りの失敗は部分的な出力を成功扱いにせず、`RunError::ReadOutput`（照会の側は `UnreadableOutput`）で返す。stderr は診断用で、読めなければ空として扱う。
- chore(i18n): paraglide の `outputStructure` を `message-modules` に明示した（#806）。Vite プラグイン（`vite.config.ts`）と CLI（`paraglide:compile` の `--output-structure`）の両方に書き、プラグインの既定（virtual-modules）と CLI の既定のずれをなくす。
- chore(fixtures): v9.1.1 のタグ後の外部利用 fixture の ref を `v9.1.1` に更新した。[9.1.1] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `708e427f`、`workflow_dispatch`）: [run 45784472516](https://github.com/tyaro/banto/actions/runs/45784472516)（success）。
  - タグの push（`v9.2.0`、main の `708e427f0e9afadc024f2a9200e0d94868d7d534`）: [run 45784838657](https://github.com/tyaro/banto/actions/runs/45784838657)（success）。npm（Git 依存 → dev + Playwright → check → build）、npm diagnostic、Rust（Git 依存 → cargo check）の各ジョブとも success。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った。v9.1.1 と同じ）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.1                          |
    | SvelteKit          | 3.4.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

## [9.1.1] - 2026-11-26

**v9.1.1 — dock のタブの帯が狭いときタブを縮めて題名を省略記号にする（#986、temp-scada の要請）、`HeaderNav` の Svelte の警告の解消、タッチキーの文字キーボードの幅 480px 以下の余白、`banto-admin-services` の反映・元に戻すの差分の計算の順序の整理（#938）。** 修正と内部の改善だけで、API の追加・削除・改名は無い（v9.1.0 からの `crates/*/src` に `pub` の削除・変更なし、`packages/*/src/index.ts` に export の削除なし）。migration も増えない。**patch にした理由**: 公開の型・関数・DB に変更が無く、見た目の調整と内部の整理だけのため（[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)）。

移行の手順（v9.1.0 から）:

1. 依存のタグを `v9.1.0` から `v9.1.1` に上げる（npm と Rust を同じタグに）。
2. **dock を使うアプリの消費側への注意（#986）**: タブの帯が狭いとき、タブが縮んで題名が省略記号（…）になる。帯に余裕があるときの見た目は変わらない（題名が 1 文字程度の短いタブは、最小幅まで少し広がりうる）。「幅 240px の 3 タブではみ出さない」は**標準密度**での結果で、touch 密度ではボタンを潰さないぶん最小幅に早く達し、横スクロールに戻る。temp-scada など日本語の題名を使うアプリは、標準・touch の両密度で、各タブの選択と ⋯・✕ の操作を確かめる。dock のタブを写す visual の基準画像は変わりうるので、差が出たら作り直す。
3. **touch-keys を使うアプリ**: 幅 480px 以下（viewport）で文字キーボードの盤の余白・隙間が狭くなる。アプリが決めた `--banto-touch-key-gap` は優先される。
4. コピーしたテンプレートは変更なし（下の B）、DB も変更なし（下の C）。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 14。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、dock のタブの帯の狭いときの見た目（#986）と、幅 480px 以下の文字キーボードの余白（#937 の任意）。型エラーになる変更は無い。

| 経路                             | 影響 | 内容                                                                                                                                               |
| -------------------------------- | ---- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v9.1.0` → `v9.1.1`（npm と Rust を同じタグに）。dock-svelte・touch-keys-svelte・ui・`banto-admin-services` の修正。API の追加・削除・改名は無い。 |
| B. コピーしたテンプレート        | なし | `apps/admin-template` のソースに変更は無い（`git diff --stat v9.1.0 HEAD -- apps/admin-template` は空）。                                          |
| C. DB・設定・配布資産            | なし | migration の追加は無い。設定キーの追加・変更なし。`tauri.conf.json` は版数のみ。                                                                   |

### A. 共通パッケージ・クレート

- 対象: `@banto/dock-svelte`・`@banto/touch-keys-svelte`・`@banto/ui`・`banto-admin-services`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v9.1.0` → `v9.1.1`（npm と Rust を同じタグに）。
- 追加 API: なし。
- 挙動の変化（タグを上げるだけで変わるもの。コードの書き換えは要らない）:
  - **dock-svelte（#986）**: タブの帯が狭いとき、タブが縮んで題名が省略記号になる。最小幅は、描いたボタンの数 × `--banto-dock-button-size` から計算する。題名の全文は `title` 属性と `aria-label` に残る。
  - touch-keys-svelte（#937 の任意）: 幅 480px 以下で文字キーボードの盤の余白と隙間が狭くなる。
  - ui: `HeaderNav` の開発時の警告 `binding_property_non_reactive` が出なくなる。動きは変わらない。
  - `banto-admin-services`: 設定の反映・元に戻すの差分をコミットの後で計算する。戻り値・監査の内容は変わらない（#938）。
- 移行注意（ソース互換の破壊）: なし。公開の型に必須のフィールドは足していない。公開の union に種類は足していない。
- 消費側への注意（確かめるもの）:
  1. **dock を使うアプリ**: 標準・touch の両密度で、各タブの選択と ⋯・✕ の操作を確かめる。touch 密度は最小幅に早く達して横スクロールに戻る（ボタンは潰さない）。題名が 1 文字程度の短いタブは最小幅まで少し広がりうる。
  2. **dock のタブを写す visual の基準画像**: 変わりうる。
  3. **touch-keys**: `--banto-touch-key-gap` を決めているアプリは、その値が優先される。
- 依存を上げずに留まれるか: できる（`v9.1.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更なし（`git diff --stat v9.1.0 HEAD -- apps/admin-template` は空。版数は上の版上げのみ）。

### C. DB・設定・配布資産

- マイグレーション: **なし**（0016 のまま）。
- 戻せる条件: DB の変更が無いので、旧版のバイナリへそのまま戻せる。
- 応答の形・設定キー・配布物: 変更なし。`tauri.conf.json` は版数のみ。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture` / `cargo test`。
2. dock を使う画面: タブの帯を狭めて、題名が省略記号になり、タブの選択と ⋯・✕ が標準・touch の両密度で効くこと。
3. 幅 480px 以下で文字キーボードを開くアプリ: 文字キーが潰れず、盤が収まること。
4. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。

### 変更の一覧

- fix(dock-svelte): タブの帯が狭いとき、タブを縮めて題名を省略記号（…）にするようにした。幅 240px の 3 タブでも帯がはみ出さない。題名の全文は `title` 属性と `aria-label` に残る。最小幅より狭いときは従来どおり横にスクロールする（#986）。
- fix(ui): `HeaderNav` が開発時に出していた Svelte の警告 `binding_property_non_reactive`（`bind:this={buttons[key]}`・`menus[id]` など）を、関数形の `bind:this` に替えて消した。動きは変わらない。メニューバーの表示メニューを開閉してもこの警告と `state_proxy_equality_mismatch` が出ないことを demo の e2e（`menubar-groups.spec.ts`）で守る。
- fix(touch-keys): 幅 480px 以下で文字キーボードの盤の余白と隙間を `--banto-space-1` に狭め、幅 400px で文字キーが 30px に縮んでいたのを約 34〜35px に改めた（アプリが決めた `--banto-touch-key-gap` は優先。#937 の任意）。
- refactor(admin-services): 設定の反映・元に戻すの差分（`changes`・監査用の差分）を、コミットの後で計算するようにした（#938）。戻り値・監査の内容は変わらない。PostgreSQL の待ちの試験は、行ロックの待ちに入ったことを確かめてから放す形にした。
- chore(fixtures): v9.1.0 のタグ後の外部利用 fixture の ref を `v9.1.0` に更新した。[9.1.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `c9c72ab4`、`workflow_dispatch`）: [run 45752304781](https://github.com/tyaro/banto/actions/runs/45752304781)（success）。
  - タグの push（`v9.1.1`、main の `c9c72ab4`）: [run 45753045126](https://github.com/tyaro/banto/actions/runs/45753045126)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った。v9.1.0 と同じ）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.1                          |
    | SvelteKit          | 3.4.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

## [9.1.0] - 2026-11-26

**v9.1.0 — `banto-server` の書き込みの台帳 `WriteLedger`（#981）と `RunningServer::stop_within`・`stop_all_within`（#980）、`@banto/forms` のパスワード欄の表示・非表示の切り替え `PasswordInput`（#944）、Windows で起動を止めるときのダイアログ（#975）、タッチキーの盤が Glass で透ける件の修正（#977）。** API の削除・改名は無く、公開の union に種類も足していない（v9.0.0 からの `crates/*/src` に `pub` の削除なし、`packages/*/src/index.ts` に export の削除なし）。migration も増えない。**minor にした理由**: 追加が中心で、既存のコードはそのままコンパイルでき、DB の作り直しも要らないため。ただし #944 は既存の `PasswordField` の DOM を変える（パスワード欄の隣にボタンが並び、入力欄が `.banto-affix` の包みに入る）。[publishing.md「バージョニング規約」](docs/publishing.md#バージョニング規約)の「2.x 以降の運用上の変更」（運用上の挙動変更は、消費側への注意を明記した上で `minor` としてよい。オーナー判断、2026-11-26）に当てた。

移行の手順（v9.0.x から）:

1. 依存のタグを `v9.0.0` から `v9.1.0` に上げる（npm と Rust を同じタグに）。
2. **パスワード欄を試験や自前の処理で探している画面を洗う（#944 の消費側への注意）。** パスワード欄の隣に「パスワードを表示」のボタンが並ぶので、`getByLabel('パスワード')` のように部分一致で探していると、ボタンにも当たって複数一致で落ちる → `getByLabel('パスワード', { exact: true })` か欄の `id` で探す。入力欄の `nextElementSibling` をラベルとみなす検査や、入力欄そのものの下線（`border-bottom`）を見る検査は、ラッパーの `.banto-affix` を見るように直す。visual の基準画像（ログイン・設定・ユーザー管理のパスワード欄）は作り直しが要る。
3. `banto-server` を使い、自前の listener の書き込みの台帳や停止の待ちを書いているアプリ（banto-industrial の `ListenerWrites` と 5 秒の受け入れなど）は、下の A のとおり `WriteLedger`・`stop_within` に置き換えられる（任意）。
4. コピーしたテンプレートを取り込むなら下の B、DB は下の C（変更なし）。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 13。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、パスワード欄の見た目と DOM（#944）、Glass の `TouchKeysHost` の盤の背景（#977）、停止のログの上限の表記（1 秒未満）。型エラーになる変更は無い。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| -------------------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v9.0.0` → `v9.1.0`（npm と Rust を同じタグに）。**パスワード欄の DOM が変わる（消費側への注意あり）。** API の削除・改名は無い。追加: forms（`PasswordInput`・`PasswordInputMessages`・`defaultPasswordInputMessages`・`BantoForm` の `passwordMessages`）、`banto-server`（`WriteLedger`・`LedgerOutcome`・`BoundServer::with_write_ledger`・`RunningServer::stop_within`・`stop_all_within`）。修正: touch-keys-svelte（Glass の盤）。 |
| B. コピーしたテンプレート        | あり | ログイン・設定・ユーザー管理・`ResourceDetail`・`/ui-demo` のパスワード欄、辞書（`passwordInput.*`）、`i18n.ts`、Windows の起動失敗のダイアログ（`src-tauri` の `startup_dialog.rs`・`lib.rs`）、E2E。取り込みは任意（下の B）。                                                                                                                                                                                                          |
| C. DB・設定・配布資産            | なし | migration の追加は無い。設定キーの追加・変更なし。`tauri.conf.json` は版数のみ。                                                                                                                                                                                                                                                                                                                                                          |

### A. 共通パッケージ・クレート

- 対象: `@banto/forms`・`@banto/theme`・`@banto/touch-keys-svelte`・`banto-server`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v9.0.0` → `v9.1.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。使わなければ今までどおり）:
  - forms: `PasswordInput`（入力欄＋表示・非表示のボタン）、`PasswordInputMessages`・`defaultPasswordInputMessages`、`BantoForm` の `passwordMessages`（#944）。
  - banto-server: `WriteLedger`（`new()`・`from_budget(WriteBudget)`・`close_all()`・`stop_all_until(servers, deadline)`）・`LedgerOutcome { servers, running, remaining }`・`BoundServer::with_write_ledger(&ledger)`（#981）、`RunningServer::stop_within(connections, writes)`・`RunningServer::stop_all_within(servers, connections, writes)`（#980）。
  - **banto-industrial など下流が自前で書いている `ListenerWrites` と、接続の待ちの 5 秒の固定は、`WriteLedger`（世代をまたぐ書き込みの枠の共有と門の登録・全体の停止）と `stop_within`（接続の待ちと書き込みの待ちの上限を呼び手が選ぶ）で置き換えられる。** 置き換えは任意で、`stop`・`stop_all`・`RemainingWrites`・`with_write_budget` の動きは変わらない（[ADR-0035 §9](docs/adr/0035-detached-writes.md)）。
- 挙動の変化（タグを上げるだけで変わるもの。コードの書き換えは要らない）:
  - **forms（#944）**: すべてのパスワード欄（`PasswordField`）に表示・非表示のボタン（目玉のアイコン）が付く。出さない指定は無い。入力欄は `.banto-affix` の中に入り、送信・リセット・画面を離れると非表示へ戻る。theme CSS は浮動ラベルが `.banto-affix` の中の入力にも効くようにした。
  - banto-server: 停止のログの上限が 1 秒未満でも「0秒」とならず `300ms` のように出る（#980）。
  - touch-keys-svelte（修正）: `TouchKeysHost` の中だけ、盤のパネルの背景を `--banto-surface-overlay`（Glass でも不透明）に寄せた。標準・ライト・ダークは見た目が変わらない（#977）。
- 移行注意（ソース互換の破壊）: なし。公開の型に必須のフィールドは足していない。公開の union に種類は足していない。
- 消費側への注意（確かめるもの）:
  1. **パスワード欄を `getByLabel('パスワード')` など部分一致で探している試験**: ボタンにも当たって複数一致で落ちる → `{ exact: true }` か `id` で探す。
  2. **入力欄の `nextElementSibling` をラベルとみなす検査、入力欄そのものの `border-bottom` を見る検査**: ラッパーの `.banto-affix` を見るように直す。
  3. **パスワード欄の visual の基準画像**: ボタンが加わるので作り直す。
  4. **touch-keys でパスワード欄を開くアプリ**: 表示中の欄は `type="text"` なので平文の盤になる。伏せたいなら `masked: true`。
- 依存を上げずに留まれるか: できる（`v9.0.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まなくても、A のタグを上げたテンプレートは今までどおり動く。`git diff --stat v9.0.0 HEAD -- apps/admin-template/src` で洗った一式）:
  - **パスワード欄（#944）**: `src/routes/login/+page.svelte`・`src/routes/(app)/settings/AccountSection.svelte`・`src/routes/(app)/users/+page.svelte`・`src/routes/(app)/ui-demo/+page.svelte`・`src/lib/resource/ResourceDetail.svelte`（`passwordMessages`）、`src/lib/banto/i18n.ts`（`passwordInputMessages()`）。
  - **辞書**: `messages/{ja,en}.json`（`passwordInput.show`・`passwordInput.hide` を足すだけ）。
  - **Windows の起動失敗のダイアログ（#975）**: `src-tauri/src/startup_dialog.rs`（新）・`src-tauri/src/lib.rs`（`exit_startup_refused`。データフォルダ・exports 用フォルダの作成、サーバー設定の読み込み、`.run()` の失敗を同じ経路に寄せた）。
  - **E2E**: `e2e/first-admin.ts`・`e2e/tests/smoke.spec.ts`・`e2e/tests-public-viewer/*`・`e2e/visual/{login-controls,settings-controls,settings-responsive}.spec.ts`（パスワード欄を `{ exact: true }` で探す）、visual の基準画像（Linux で生成）。
  - core・`crates/` のテンプレート側の変更は無い（`banto-server` は A の共通クレート）。
- 取り込む手順: ① 依存を `v9.1.0` に上げる。② パスワード欄は、上のファイルを写す（`@banto/forms` を上げるだけでも `PasswordField` は新しい形になる）。辞書の 2 キーと `passwordInputMessages()` を足す。③ Windows の起動ダイアログは、`startup_dialog.rs` と `lib.rs` の差分を写す（macOS・Linux は従来どおり stderr のみ）。
- **「取り込まなくても動く」が当てはまる範囲**: テンプレートをコピーして `@banto/*`・`banto-*` を Git 依存で引いているアプリ。v9.0.0 のテンプレートのコードは、依存を `v9.1.0` に上げてもそのままコンパイルでき、画面もそのまま動く（パスワード欄にボタンが付く点だけは A のとおり）。
- 詳しい手順と確認項目は [upgrading.md の例 13](docs/upgrading.md)。

### C. DB・設定・配布資産

- マイグレーション: **なし**（0016 のまま。v9.0.0 の DB はそのまま使える）。
- 戻せる条件: DB の変更が無いので、旧版のバイナリへそのまま戻せる。
- 応答の形・設定キー・配布物: 変更なし。`tauri.conf.json` は版数のみ。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture` / `cargo test` / `pnpm dev`（画面が描画される）。
2. パスワード欄のある画面（ログイン・設定のアカウント・ユーザー管理）: ボタンで表示・非表示が切り替わり、送信・リセット・画面を離れると非表示へ戻ること。試験が `{ exact: true }` で通ること。
3. Glass のテーマで `TouchKeysHost` を使うアプリ: 盤のパネルが透けず、下の画面が読めること。
4. `banto-server` の停止を自前で書いているアプリ: `WriteLedger`・`stop_within` に置き換える場合は、停止の試験（接続の待ち・書き込みの待ち）を通すこと。
5. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。

### 変更の一覧

- feat(server): 作り直しの世代をまたぐ書き込みの台帳 `WriteLedger` を足した（#981、ADR-0035 §9。追加のみ）。`WriteLedger::new()` / `from_budget(WriteBudget)` を作り、各世代の listener を `BoundServer::with_write_ledger(&ledger)` で `serve` に通すと、枠の共有と門の登録をひとりでに行う。`close_all()` は全世代の門を閉じ、その後に登録された世代は止まった状態で返る（`is_serving()` は偽）。`stop()` の系列が `WritesRemaining` を返した世代の書き込みは、終わるまで台帳に残る。全体の停止は `stop_all_until(servers, deadline)`（`tokio::time::Instant`）で、渡した listener の停止の後、共有の枠の `running()` が 0 になるまで締め切りまで待ち、`LedgerOutcome { servers, running, remaining }` を返す（停止の途中で止められた世代の残りも取りこぼさない）。下流（banto-industrial の Hub）が自前で書いていた `ListenerWrites` を置き換えられる。`stop_all`・`RemainingWrites`・`with_write_budget` の動きは変わらない。
- feat(server): `RunningServer::stop_within(connections, writes)` を公開し、`RunningServer::stop_all_within(servers, connections, writes)` を足した（#980）。接続の待ち（既定 5 秒、超えたら serve のタスクを中断、#283）と書き込みの待ちの両方の上限を呼び手が選べる。`stop()`・`stop_waiting_writes_for`・`stop_all`・`stop_all_waiting_writes_for` の動きは変わらない（追加のみ）。停止のログの上限は 1 秒未満でも「0秒」とならず `300ms` のように出る。
- fix(touch-keys): ダーク（ライトも）の Glass で盤のパネルが透けて下の画面が読みにくい件を直した（#977）。`TouchKeysHost` の中だけ `--banto-surface-raised` を浮く面用の `--banto-surface-overlay`（Glass でも不透明。Modal・コマンドパレットと同じ）に寄せた。標準・ライト・ダークは両トークンが同じ値なので見た目は変わらない。単体で置いた `NumberKeypad` / `TextKeyboard` は従来どおり。
- feat(desktop): Windows で起動を止めるときに、理由をダイアログ（`MessageBoxW`、依存追加なし）で知らせる（#975）。リリース版は console が無く、stderr の「起動できません」が見えなかった（create-admin 前の起動など）。debug ビルドでも出す。macOS・Linux は従来どおり stderr のみ。データフォルダ・exports 用フォルダの作成、サーバー設定の読み込み、`.run()` の失敗も `expect` の panic をやめて同じ経路に寄せた。ログファイルは足さない。
- feat(forms): パスワード欄に表示・非表示の切り替え（目玉のアイコン、#944）。`@banto/forms` に `PasswordInput`（入力欄＋ボタン、押すたびに `type` が `password`⇔`text`、`aria-pressed`・状態に応じた `aria-label`、送信・リセット・画面を離れると非表示へ戻る、Edge の `::-ms-reveal` を隠す）と `PasswordInputMessages`・`defaultPasswordInputMessages`、`BantoForm` の `passwordMessages` を追加し、`PasswordField`・admin-template のログイン・設定・ユーザー管理・`/ui-demo` の password 欄をこれに寄せた。出さない指定は無い（すべてのパスワード欄に付く）。theme CSS は浮動ラベルが `.banto-affix` の中の入力にも効くようにした。touch-keys は変更なし（表示中の欄は `type="text"` なので平文の盤になる。伏せたいなら `masked: true`）。**消費側への注意**: パスワード欄の隣に「パスワードを表示」のボタンが並ぶため、試験で `getByLabel('パスワード')` のように部分一致でパスワード欄を探していると、ボタンにも当たって複数一致で落ちる → `getByLabel('パスワード', { exact: true })` か欄の `id` で探す。入力欄の `nextElementSibling` をラベルとみなす検査や、入力欄そのものの下線（`border-bottom`）を見る検査は、ラッパーの `.banto-affix` を見るように直す。
- chore(fixtures): v9.0.0 のタグ後の外部利用 fixture の ref を `v9.0.0` に更新し、`@banto/touch-keys-svelte` を依存と `+page.svelte` の import に追加した。[9.0.0] に「検証した組み合わせ」を追記。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `e30ea8b2`、`workflow_dispatch`）: [run 45738474464](https://github.com/tyaro/banto/actions/runs/45738474464)（success）。
  - タグの push（`v9.1.0`、main の `e30ea8b2`）: [run 45738752123](https://github.com/tyaro/banto/actions/runs/45738752123)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った。v9.0.0 と同じ）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.1                          |
    | SvelteKit          | 3.4.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v26.13.1`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.59.1` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

## [9.0.0] - 2026-11-26

**v9.0.0 — `@banto/grid-svelte` のタッチ・ペンのタップで編集を始める `editOnTap`（既定 `true`、#964）、新しいオプションのパッケージ `@banto/touch-keys-svelte`（タッチ向けのテンキー・文字キーボード、#937、[ADR-0036](docs/adr/0036-touch-keys-package.md)）、設定の下書き → 反映 → 元に戻す（#938、migration 0016）、アプリ独自の SSE の配信と読み口（#935・#936）、ダッシュボードのクロスフィルタとドリルダウン（#882）、書き込みの切り離しを自前の listener にも（#947）、`ThreePaneDock` の `defaultPlaces`（#939）ほか。** 版の種類: major。理由: `@banto/grid-svelte` の `editOnTap` が既定で `true` なので、**既存の `BantoGrid` を書き換えずにタグだけ上げても、タッチ・ペンのタップの意味が「選択」から「編集の開始」に変わる**（編集できる列を持つ grid）。さらに `editOnTap={false}` を渡しても、タッチ・ペンの選択とフォーカスは `pointerdown` ではなく `click` まで遅れる。[docs/publishing.md](docs/publishing.md)「バージョニング規約」の「既存の機能のままで実行時の値・意味が変わるものは `major`」に当たる。公開 API の削除・改名は無い（`crates/*/src` の `pub` の削除は、定義の移動と `BoundServer` への既定の型引数の追加だけ。`packages/*/src/index.ts` の export は並べ替えと追加だけ）。migration は 0016 の追加だけ（表 4 つを足す。既存の表・行は変えない。v8.0.0 の DB はそのまま使える）。

移行の手順（v8.0.0 から）:

1. 依存のタグを `v8.0.0` から `v9.0.0` に上げる（npm と Rust を同じタグに）。
2. **編集できる列を持つ `BantoGrid` をタッチ・ペンで使う画面を洗う。** タップで編集させたくない grid には `<BantoGrid editOnTap={false}>` を渡す（タップは選択だけ、編集はダブルタップに戻る）。**それでも、タッチ・ペンでは選択とフォーカスが動くのは `click` のとき**（指を離したとき）で、`pointerdown` では動かない。指を置いてスクロールしても選択は動かず、編集中のセルも確定しない。タッチ・ペンのドラッグで範囲選択は伸びない。この部分を v8.0.0 の動きに戻す口は無い。マウスとキーボードの操作は変わらない。
3. タッチの `pointerdown`・`touchstart` の時点で選択が動くことを前提にした E2E・自前の処理（`onRowClick` をタッチで受けている画面を含む）があれば、`click`（タップの完了）を待つ形に直す。
4. コピーしたテンプレートを取り込むなら下の B、DB は下の C（migration 0016）。詳しい手順は [docs/upgrading.md](docs/upgrading.md) の例 12。

派生アプリへの影響: 依存のタグを上げるだけで動きが変わるのは、上の grid のタッチ・ペンの操作と、下の A の「挙動の変化」に挙げたもの（いずれもコードの書き換えは要らない）。型エラーになる変更は無い（公開の union に種類は足していない。`ChartMessages` のキーは省略可で足した）。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| -------------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v8.0.0` → `v9.0.0`（npm と Rust を同じタグに）。**grid-svelte のタッチ・ペンのタップの意味が変わる（major の理由）。** API の削除・改名は無い。追加: 新しいパッケージ `@banto/touch-keys-svelte`、grid-svelte（`editOnTap`・`data-grid-editor`）、charts（`onMarkActivate`・`markSelected` ほか）、dock-svelte（`defaultPlaces`）、admin-core（`createSseStream`・`ConfigDraftsProvider` ほか）、`banto-server`（`sse`・`config_drafts_router`・`BoundServer::from_listener`）、`banto-admin-services`（`config_drafts`）。 |
| B. コピーしたテンプレート        | あり | ダッシュボードのクロスフィルタ（印で絞る・選択の帯・一覧へ移る）、一覧のビューの引数、`/ui-demo` の touch-keys のカード、`/chart-gallery/marks`、設定の下書きの配線（REST・Tauri のコマンド 14 個）、`scaffold.mjs`・`verify-architecture.mjs`、辞書。取り込みは任意（下の B）。**取り込むと、価格帯のドーナツの片を選んだときの意味が「一覧へ移る」から「絞る」に変わる**（v8.0.0 のテンプレートには印を選ぶ操作が無いので、v8.0.0 からの取り込みでは追加になる）。                                                         |
| C. DB・設定・配布資産            | あり | **migration 0016（`config_published`・`config_history`・`config_drafts`・`config_locks` の 4 表、SQLite・PostgreSQL）が増える**。起動時に自動適用。設定キーの追加は無い。`tauri.conf.json` は版数のみ。                                                                                                                                                                                                                                                                                                                      |

### A. 共通パッケージ・クレート

- 対象: `@banto/grid-svelte`・`@banto/touch-keys-svelte`（新設）・`@banto/charts`・`@banto/forms`・`@banto/dock-svelte`・`@banto/admin-core`・`@banto/theme`・`banto-server`・`banto-admin-services`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v8.0.0` → `v9.0.0`（npm と Rust を同じタグに）。
- **新しいパッケージ `@banto/touch-keys-svelte` の取り込み方**（オプション。使わないアプリは何もしない。既存のパッケージはこれに依存しない）:
  1. 依存に足す。Git 依存なら `"@banto/touch-keys-svelte": "github:tyaro/banto#v9.0.0&path:packages/touch-keys-svelte"`（ほかの `@banto/*` と同じタグに揃える。モノレポの中なら `workspace:*`）。`.svelte.ts` を持たないので、`vite.config` の `optimizeDeps.exclude` への追加は要らない。盤の色は `--banto-*` を読むので、`@banto/theme` の CSS が要る。
  2. ルートのレイアウトに `TouchKeysHost` を 1 つ置き、対象の欄を `resolve` か `use:touchKeys` で決める。端末ごとの有効・無効（`enabled`）、`BantoForm` との組み合わせ、Paraglide の束、トーストの逃がし方、外し方は [レシピ touch-keys.md](docs/recipes/touch-keys.md)。
  3. grid のセルとつなぐなら、`resolve` が grid のエディタ（`data-grid-editor`）に `{ openOnFocus: true }` を返し、`onconfirm` でそのエディタを blur する（同レシピ「grid のセル」）。
  4. テンプレートは `/ui-demo` の見本のカードにだけ配線している（ルートのレイアウトには置いていない）。テンプレートをコピーしたアプリで `full` のままなら依存はもう入っている。`pnpm scaffold` の `touchKeys` が見本と依存を外す。
- 追加 API（いずれも任意。渡さなければ・呼ばなければ今までどおり。ただし `editOnTap` だけは既定が `true`）:
  - grid-svelte: `BantoGrid` の `editOnTap`（既定 `true`）、セルのエディタの印 `data-grid-editor`（公開の約束）。
  - touch-keys-svelte: `TouchKeysHost`・`touchKeys`（`openOnFocus` を含む）・`NumberKeypad`・`TextKeyboard`（英数・記号・カナ）ほか。
  - charts: `BarChart`・`PieChart` の `onMarkActivate`・`markLabel`・`markSelected`、`ChartMark`・`MarkProps`・`nextMarkIndex` ほかの export、`ChartMessages` の `markLabel`・`markLabelWithSeries`（省略可）。
  - dock-svelte: `ThreePaneDock` の `defaultPlaces`。
  - admin-core: `createSseStream<T>`・`createSseMessageParser`・`sessionStreamHooks`、`ConfigDraftsProvider`・`createHttpConfigDrafts`・`createTauriConfigDrafts` ほか。
  - banto-server: `sse`（`SseContext`・`sse_response`・`watch_frames`・`broadcast_frames`・`SseFrame`）、`routes::config_drafts_router` ほか、`BoundServer::from_listener`（`BoundServer` は `BoundServer<L = TcpListener>` になった。型引数を書いていないコードはそのままコンパイルできる）。
  - banto-admin-services: `config_drafts`（`ConfigTarget`・`ConfigTargetRegistry`・`ConfigDraftsService` ほか）。**サービスを使うアプリは 4 つの表が要る**（下の C）。使わなければ表は要らない。
- 挙動の変化（タグを上げるだけで変わるもの。コードの書き換えは要らない）:
  - **grid-svelte（major の理由）**: タッチ・ペンでは、編集できるセルの 1 回のタップで編集が始まる（今まではタップは選択だけ、編集はダブルタップ）。編集できる列がある grid の編集できないセルのタップは選択だけ。戻すなら `editOnTap={false}`。**`editOnTap` の値によらず**、タッチ・ペンでは `pointerdown` でフォーカスもアクティブセルも動かず、`click` で動く。
  - grid-svelte: 編集中でフォーカスのあるエディタに `input` が届いた後の blur の確定で、フォーカスがどこにも無い（`body`）ときは grid へフォーカスを戻す（アクティブセルは編集したセルのまま）。別の場所へ移った blur では戻さない。物理キーボードの Esc・Enter・Tab は変わらない。
  - grid-svelte（修正）: 編集中のセルのエディタの中のダブルクリックで、下書きが元の値に戻らなくなった（マウスでも起きていた）。
  - forms: `DraftNumberField` が `change` でも `draft.commit()` する（`input` + `change` を出す確定で検証と値の確定が走る。blur・Enter の動きは変わらない）。入力欄へ自前で `change` を dispatch している処理があれば、その時点で確定することを確かめる。
  - charts: `onMarkActivate` を渡した（選べる印の）チャートで、クリックで入ったフォーカスではツールチップを残さない（キーボードのフォーカスのときだけ出す）。`onMarkActivate` は v8.0.0 に無いので、v8.0.0 から上げるだけのアプリには当たらない。
  - dock-svelte（修正）: 同じ分割の pane を続けて隠し、隠した順と逆でない順で出し直したときの幅が直る（左・右を隠して左から戻すと、左が 240px → 約 202px になっていた）。以前の幅を期待値にしたテスト・基準画像があれば更新する。
  - theme（修正）: ダークで、ネイティブ `<select>` の選択肢（option）の背景と文字の色を明示した。
- 移行注意（ソース互換の破壊）: なし。公開の型に必須のフィールドは足していない。公開の union に種類は足していない。
- 消費側への注意（確かめるもの）:
  1. **編集できる列を持つ `BantoGrid` をタッチ・ペンで使う画面**: タップで編集が始まってよいかを画面ごとに決め、だめなら `editOnTap={false}`。
  2. **タッチの `pointerdown` の時点で選択が動くことを前提にした E2E・自前の処理**: `click` を待つ形に直す（`editOnTap={false}` でも要る）。
  3. **`BantoGrid` のセルに注入したエディタ**: grid の包みに `data-grid-editor` が付く（属性が増えるだけ）。同じ名前の属性を自前で使っていないことを確かめる。
  4. **`DraftNumberField` の入力欄へ自前で `change` を出している処理**: その時点で確定する。
  5. **`banto-server` の `BoundServer` の型を自分で書いているコード**: 型引数なしの `BoundServer` は `BoundServer<TcpListener>` のままで、書き換えは要らない。
- 依存を上げずに留まれるか: できる（`v8.0.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まなくても、A のタグを上げたテンプレートは今までどおり動く。`git diff --stat v8.0.0 v9.0.0 -- apps/admin-template/src` で洗った一式）:
  - **ダッシュボードのクロスフィルタとドリルダウン（#882）**: `src/lib/banto/dashboard.ts`・`dashboardData.svelte.ts`・`dashboardDrill.ts`（新）・`dashboardKpis.ts`・`dashboardPeriod.ts`・`dashboardWidgets.ts`、`src/lib/components/DashboardKpiStrip.svelte`、`src/lib/components/dashboard/DashboardSelectionBar.svelte`（新）・`DashboardWidgetFrame.svelte`・`DashboardWidgetStack.svelte`・`charts/CategoryStockWidget.svelte`・`charts/PriceBucketsWidget.svelte`、`src/routes/(app)/dashboard/+page.svelte`。試験は `dashboardData.svelte.test.ts`・`dashboardDrill.test.ts`（新）・`dashboardPeriod.test.ts`・`dashboardWidgets.test.ts`。
  - **一覧のビューの引数（`?view=<id>&arg.<名前>=<値>`）**: `src/lib/resource/listViews.ts`（新）・`ResourceListPage.svelte`・`types.ts`、`src/lib/banto/resources/items.ts`（見本の `price-band`・`low-stock` の `after`）。試験は `listViews.test.ts`（新）・`resources/items.test.ts`（新）。
  - **見本のページ**: `src/routes/(app)/chart-gallery/marks/+page.svelte`（新。選べる印）、`src/routes/(app)/ui-demo/+page.svelte`（touch-keys のカードと、grid のセルとつなぐ見本）、`src/lib/banto/touchKeysMessages.ts`（新。Paraglide の束）、`package.json` の `@banto/touch-keys-svelte`。
  - **設定の下書き → 反映 → 元に戻す（#938）の配線**: `core/migrations-{sqlite,postgres}/0016_config_drafts.sql`、`core/src/lib.rs`（`config_targets()`・`open_config_drafts`）、`core/src/rest/mod.rs`（`config_router`・`config_drafts_access()`）、`core/src/bin/banto-serve.rs`、`src-tauri/src/lib.rs`（コマンド 14 個 `config_list` … `config_unlock`）。試験は `core/src/rest/tests/config_drafts.rs`・`src-tauri/src/tests/config_drafts.rs`・`core/tests/pg_smoke.rs`。**テンプレートは対象を登録しない**（`config_targets()` が空）ので、取り込んでも画面も挙動も変わらない。
  - **辞書**: `messages/{ja,en}.json`（`touchKeys.*`・`uiDemo.touchKeys.*`・`chartGallery.marks*`・`dashboard.selection*`・`dashboard.dimension*`・`dashboard.truncatedNote` ほか・`items.viewPriceBand`・`resource.viewLinkNotApplicable` ほか。足すだけで、消したキーは無い。`dashboard.aboutNote` は文言を変えた）。
  - **ルートのスクリプト**: `scripts/scaffold.mjs`（`touchKeys`・`configDrafts` の remover）、`scripts/verify-architecture.mjs` と `scripts/lib/config-drafts-gates.mjs`（新）・`scripts/lib/permission-guards.mjs`（rule 8: 設定の下書きの口とコマンドの対、`sse_response` を呼ぶのに権限を確かめないハンドラーの検出）、ルートの `package.json` の `e2e:touch-keys`。
  - **E2E**: `e2e/demo/items-view-args.spec.ts`・`touch-keys.spec.ts`・`touch-keys-grid.spec.ts`、`e2e/visual/chart-marks.spec.ts`・`grid-tap-edit.spec.ts`、`e2e/tests/smoke.spec.ts`（一覧のビューの引数・ダッシュボードの印）、`visual.spec.ts` の `dashboard-selection`（新）と `ui-demo` の基準画像。
- **取り込むと意味が変わる操作（ダッシュボード、#882 C2）**: 「価格帯分布」の片と「カテゴリ別在庫」の棒を選ぶと、ほかのウィジェットが**絞られる**（もう一度で外れる）。一覧へは、価格帯だけを選んでいる間に出る帯の「一覧で開く」から移る。v8.0.0 のテンプレートには印を選ぶ操作が無いので、v8.0.0 からの取り込みでは追加になる。v8.0.0 より後の main（#882 D3 の時点。印を選ぶと一覧へ移る）を先に取り込んだアプリでは、同じ操作の意味が変わる。印から直接一覧へ移したいウィジェットは `selects` を登録せず、`onDrill` を `onMarkActivate` に渡す（[recipe](docs/recipes/dashboard-widgets.md)「印から一覧へ移る」の 3）。`DashboardWidgetProps` に `onSelect`・`selected`・`onDrill` が増える（どれも省略可）。
- 取り込む手順: ① 依存を `v9.0.0` に上げる。② ダッシュボード・一覧のビューの引数は、上のファイルを機能ごとにまとめて写す（ダッシュボードの一式は `listViews.ts` と `items.ts` のビューに依る。一覧だけを先に取り込める）。③ 設定の下書きを使う派生アプリは、migration 0016（両方言）と配線の一式を一緒に写し、[レシピ config-draft-publish.md](docs/recipes/config-draft-publish.md) の手順で対象を登録する。使わないなら、migration ごと取り込まなくてよい。④ touch-keys を使うなら [レシピ touch-keys.md](docs/recipes/touch-keys.md)（`/ui-demo` のカードは見本で、取り込みは任意）。⑤ scaffold を使う派生アプリは `scripts/scaffold.mjs` を取り込む（`minimal`・`display` は設定の下書きの配線と migration 0016 を外し、`standard`・`full` は残す）。⑥ `verify-architecture.mjs` を取り込むなら `scripts/lib/` の 2 ファイルも一緒に写す。
- **「取り込まなくても動く」が当てはまる範囲**: テンプレートをコピーして `@banto/*`・`banto-*` を Git 依存で引いているアプリ。v8.0.0 のテンプレートのコードは、依存を `v9.0.0` に上げてもそのままコンパイルでき、画面も変わらない（grid のタッチ・ペンの操作だけは A のとおり変わる）。モノレポごとコピーして `packages/`・`crates/` も写すアプリは、`apps/admin-template/package.json` の `@banto/touch-keys-svelte`（`/ui-demo` を写すなら）と `packages/touch-keys-svelte` を一緒に写す。
- 詳しい手順と確認項目は [upgrading.md の例 12](docs/upgrading.md)。

### C. DB・設定・配布資産

- マイグレーション: **0016 `config_drafts`（SQLite・PostgreSQL の両方）が増える**。`config_published`・`config_history`・`config_drafts`・`config_locks` の 4 表を足すだけで、既存の表・列・行は変えない。**適用**: テンプレートの migration を取り込んだアプリ（`standard`・`full`、または手で写したアプリ）では、新しいバイナリを DB で最初に起動した時点で自動で当たる。v8.0.0 の DB はそのまま使える（作り直しは要らない）。テンプレートは対象を登録しないので、当たった後も 4 表は空のまま。**当たらないアプリ**: `minimal`・`display` で作ったアプリと、0016 を取り込まないアプリ（`banto-admin-services` の `config_drafts` を使わなければ表は要らない）。自分の migration に 0016 番をもう使っている派生アプリは、番号を空いている次の番号に替えて両方言に入れる（適用済みの migration は編集しない）。
- **戻せる条件**: マイグレーションは前進のみ（down は無い）。0016 が当たった DB を v8.0.0 のバイナリで起動すると、起動時の migration の検証が拒否する。戻すには、適用前のバックアップを復元し、旧版のバイナリで起動する（更新後に書いたデータは失われる）。戻せる境界は「新版を本番 DB で最初に起動するまで」（[upgrading.md 4 節](docs/upgrading.md)）。v8.0.0 で取ったバックアップは v9.0.0 でも復元でき、次の起動で 0016 が当たる。v9.0.0 で取ったバックアップ（0016 を含む）は、v8.0.0 のアプリの復元の検証が受け付けない。本番 DB の前に、検証用のコピーで起動して確かめる。
- 応答の形: 既存の口の応答は変わらない。新しい口: 設定の下書きの REST（`config_drafts_router`。テンプレートでは `/api` の下）と Tauri のコマンド `config_*`（14 個）、アプリ独自の SSE（アプリが足した経路だけ）。
- 設定キー: 追加・変更なし。`tauri.conf.json` は版数のみ。
- 配布物: 変更なし。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture` / `cargo test` / `pnpm dev`（画面が描画される）。
2. **`BantoGrid` を使う画面をタッチ端末（またはブラウザーのタッチのエミュレーション）で**: 編集できるセルのタップで編集が始まること（`editOnTap={false}` を渡した grid では選択だけ）。指を置いてスクロールしても選択が動かないこと。マウスとキーボードの操作が今までどおりであること。
3. touch-keys を使うアプリ: 数値の欄・文字の欄のタップで盤が開き、確定で値が入ること。grid のセルとつないだ画面では、盤の確定でセルが確定すること（実機での確かめの項目は [touch-keypad-design §14.4](docs/design/touch-keypad-design.md)）。
4. migration 0016 を取り込んだアプリ: 検証用のコピーで起動して 0016 が当たること。
5. ダッシュボードを取り込んだアプリ: 印を選ぶと絞られ、もう一度で外れ、「一覧で開く」で一覧へ移ること。visual の基準画像（Linux で生成）は `ui-demo`・`dashboard-selection` の作り直しが要る。
6. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。

### 変更の一覧

消費側への注意（開発中の記録。上の A・B の元になった文）:

- **`@banto/grid-svelte`: タッチ・ペンでは、編集できるセルの 1 回のタップで編集が始まる（#964 G1。[設計書 §3](docs/design/grid-touch-edit-design.md)）。** 今までは、タップは選択だけで、編集はダブルタップだった。タップを選択だけに戻すなら `<BantoGrid editOnTap={false}>`。あわせて、タッチ・ペンでは `pointerdown` ではフォーカスもアクティブセルも動かず、`click` で動く（`editOnTap={false}` でも同じ。指を置いてスクロールしても選択が動かない・編集中のセルが確定しない。タッチ・ペンのドラッグで範囲選択は伸びない）。マウスとキーボードの操作は変わらない。
- **テンプレートのダッシュボードで、チャートの印の操作の意味が変わる（#882 C2。[設計書 §7.4](docs/design/crossfilter-drilldown-design.md)）。** 価格帯のドーナツの片は、これまで（#882 D3）は選ぶと一覧へ移ったが、**選ぶと「絞る」**になった（もう一度で外れる）。一覧へは、価格帯だけを選んでいる間に見出しの下の帯に出る「一覧で開く」から移る（URL は D3 と同じ `?view=price-band&arg.band=…&arg.after=…`）。カテゴリ別在庫の棒も選べるようになった。テンプレートをコピーしたアプリは、取り込まなければ今までどおり。取り込む場合、印から直接一覧へ移したいウィジェットは `selects` を登録せず、`onDrill` を `onMarkActivate` に渡す（[recipe](docs/recipes/dashboard-widgets.md)「印から一覧へ移る」の 3）。`DashboardWidgetProps` に `onSelect`・`selected` が増えた（どちらも省略可。`onDrill` は残る）。取得の上限の断りは、印の読み上げから帯のリンクの title へ移った。
- **`@banto/charts`: 選べる印（`onMarkActivate`）で、クリックで入ったフォーカスではツールチップを残さない**（キーボードのフォーカス（`:focus-visible`）のときだけ、フォーカス中の印のツールチップを出す）。クリックの後にポインターを外すと、ツールチップは消える。キーボードの操作・読み上げ・API は変わらない。

- feat(admin-template): `/ui-demo` の TouchKeysHost のカードで、grid のセルと盤をつなぐ（追加、#964 W1 = #937 T6 の最後。[設計書 §4.1・§5.1・§10.1](docs/design/grid-touch-edit-design.md)・[レシピ「grid のセル」](docs/recipes/touch-keys.md)）。カードに編集できる grid の見本（数量・ロット）を足し、ホストの `resolve` が grid のエディタ（`data-grid-editor`）に `{ openOnFocus: true }` を返し、`onconfirm` がそのエディタだけを blur する。タッチ・ペンでは、**セルの 1 回のタップで編集と盤が始まり、盤の確定でセルが確定する**（次のセルへは動かず、フォーカスは grid に戻る。盤の取り消しは盤だけを閉じ、実キーボードの Esc は両方を閉じる）。ルートのレイアウトにホストは足していない（ホストは今までどおりカードの中の 1 つ）。レシピの「grid のセル」と `DraftNumberField` の節を、限界の記述から配線の手順へ書き直した。組み合わせの e2e `e2e/demo/touch-keys-grid.spec.ts`（`pnpm scaffold` の `touchKeys` が一緒に消す）、文言キー `uiDemo.touchKeys.grid*`（日英）、実機の確かめの項目（[touch-keypad-design §14.4](docs/design/touch-keypad-design.md)）、`ui-demo` の基準画像の作り直し。
- feat(grid-svelte): タッチ・ペンのタップで編集を始める `editOnTap`（追加、既定 `true`。#964 G1 = #937 T6。[設計書 §3](docs/design/grid-touch-edit-design.md)・[README](packages/grid-svelte/README.md)）。タップは、タッチ・ペンの `pointerdown` に続いて同じセルに届いた `click`（スクロールの `pointercancel`・長押しの `contextmenu` では始まらない）。タッチ・ペンでは選択とフォーカスを `click` まで遅らせる。編集できる列がある grid の編集できないセルのタップは選択だけ（`onRowClick` は呼ばない）。**修正 2 件**: セルのドラッグの window のリスナー（`pointermove`・`pointerup`）が `pointercancel` で外れず、スクロールのたびに残っていた／編集中のセルのエディタの中のダブルクリックが編集を作り直し、下書きが元の値に戻っていた（マウスでも起きていた）。編集中のセルのエディタの周り（チェックボックスのエディタの余白）のタップでは、互換の `mousedown` がフォーカスを動かして下書きを確定しないよう既定の動作を止める。タップの `click` は、押下と同じ `pointerId`・`pointerType` のものだけを採る（離した場所がセルの外なら控えを捨てる）。実ブラウザーのタッチの e2e（`e2e/visual/grid-tap-edit.spec.ts`）。盤（`@banto/touch-keys-svelte`）との繋ぎは後続の PR。
- feat(grid-svelte): セルのエディタの印 `data-grid-editor`（追加、公開の約束）と、フォーカスを動かさずにエディタへ書く物のためのフォーカスの規則（#964 G2 = #937 T6。[設計書 §4.1・§5.1](docs/design/grid-touch-edit-design.md)・[README](packages/grid-svelte/README.md)）。印は、組み込みのエディタでは要素自身、注入したエディタでは grid の包みに付く。編集中でフォーカスのあるエディタ自身に `input` が届くと（保存待ちでなければ）、エディタの外の押下で手放したフォーカスの持ち主を取り直す。持ち主のままの blur の確定で閉じ、フォーカスがどこにも無い（`body`）ときは、grid へフォーカスを戻す（移動しない。アクティブセルは編集したセルのまま）。手放したフォーカスは取り戻さない（#212）のは変わらない: `input` の無い押下・フォーカスが離れた後・保存待ちの間は取り直さず、別の場所へ移った blur では戻さない。物理キーボードの Esc・Enter・Tab は変わらない。touch-keys の盤との配線（admin-template・レシピ）は後続（W1）。
- docs(grid-svelte): 設計書 [`docs/design/grid-touch-edit-design.md`](docs/design/grid-touch-edit-design.md)（追加、#964 = #937 T6。草案）。タッチ端末で grid のセルをタップで編集し始め、touch-keys の盤の確定でセルを確定するための、タップの判定・盤との境界・確定と取り消し・`DraftNumberField` の扱い・試験・PR の分け方・オーナーの判断の表。文書だけ（実装は別の PR）。
- feat(admin-template): ダッシュボードのクロスフィルタ（#882）の**選択の帯とウィジェットの配線**（追加、C2。[設計書 §6.3・§7.3・§7.4](docs/design/crossfilter-drilldown-design.md)・[recipe](docs/recipes/dashboard-widgets.md)「印で絞り込む」）。「カテゴリ別在庫」の棒と「価格帯分布」の片を選ぶと、数値の帯と、期間に従うほかのウィジェット（一覧を含む）がその値の行だけで描き直される（自分の次元では絞られず、選んだ印以外は薄くなる。次元ごとに 1 値、もう一度で外れる）。選択があるときだけ、見出しの下に帯（次元ごとのチップ・「すべて解除」・価格帯だけのときの「一覧で開く」）が出る。キーボードだけで選ぶ・外す・一覧へ移るができ、帯が消えるときのフォーカスは期間の操作へ移る。選択は保存しない。切り離した窓では選べない。KPI の「在庫少」のリンクは選択を一覧へ持って行かず（期間だけ）、選択がある間はタイルの中の見える文言でそう断る。charts を外した構成では帯は出ない。`toggleSelection`・`hasSelection`・`selectionValueLabel`（`dashboardPeriod.ts`）、`DashboardSelect`、`DashboardSelectionBar.svelte`。`byPeriod` は `period` だけを読む（選ぶたびに期間だけのビューを計算し直さない。#959 のレビュー）。基準画像に選択中の画面を 2 枚足した。
- `@banto/charts`: `BarChart`・`PieChart` に `markSelected`（追加。`onMarkActivate` と一緒に使う。渡すと印は切り替えのボタン（`aria-pressed`）になり、1 つでも選ばれている間は選ばれていない印を薄く描く。状態はアプリが持つ。渡さなければ DOM も見た目も変わらない）。
- feat(admin-template): `/ui-demo` に `@banto/touch-keys-svelte` の見本のカード（追加、#937 T7。[設計書 §4.2・§15.4・§16](docs/design/touch-keypad-design.md)・[ADR-0036 §2](docs/adr/0036-touch-keys-package.md)）。テンキー・英数・カナ・パスワードの欄を、マウスでもタッチでも触って確かめられる（ホストはカードの中にあり、`resolve` でカードの中の欄だけが対象。**ルートのレイアウトには置いていない**ので、アプリ全体で使うには[レシピ](docs/recipes/touch-keys.md)に沿って配線する）。admin-template は `@banto/touch-keys-svelte` に依存する（`.svelte.ts` を持たないので `optimizeDeps.exclude` は変わらない）。Paraglide の束 `src/lib/banto/touchKeysMessages.ts` と文言キー `touchKeys.*`（全項目、日英）を足した。`pnpm scaffold` に資産 `touchKeys` を足し、`minimal`・`standard`・`display` が見本と配線を外す（`full` は残す。手順は [remove-optional-assets](docs/recipes/remove-optional-assets.md)）。demo の e2e `e2e/demo/touch-keys.spec.ts`、`ui-demo` の基準画像の作り直し。
- docs(touch-keys-svelte): レシピ [`docs/recipes/touch-keys.md`](docs/recipes/touch-keys.md)（追加、#937 T5。[設計書 §15](docs/design/touch-keypad-design.md)）。ルートへの置き方（`TouchKeysHost`・`touchKeys`）、端末ごとの設定（`enabled`）、`BantoForm` と `resolve`、Paraglide の束、キーの大きさ（幅 400px ではキーが約 30px に縮む）、トーストの逃がし方（`--banto-touch-keys-inset-bottom`）、外し方。カナは `layouts` に `'kana'` を書いた欄だけ（パスワードの盤には入らない）。README・AGENTS のレシピの一覧に追加。テンプレートにはまだ配線されていない（T7）
- feat(admin-template): ダッシュボードのクロスフィルタ（#882）の**選択の状態と絞り込み**（追加、C1。[設計書 §7.3](docs/design/crossfilter-drilldown-design.md)）。`DashboardFilter.selection`（次元ごとに 1 値）、`createDashboardData` の `byPeriod` / `without(dimension)`（自分の次元を除いた行）、ウィジェット定義の `selects` / `usesSelection`。選択は保存せず（配置の保存値に入らない）、まだ選ぶ画面は無い（C2）。見た目は変わらない。
- feat(touch-keys-svelte): 文字キーボードにカナの配列（追加、#937 T4。[設計書 §9.2・§15.3](docs/design/touch-keypad-design.md)）。`layouts` に `'kana'` を書いた欄・ホストで、IME を通さず全角カタカナを直接入れる（五十音 + ー の 5 行 × 10 列）。濁点・半濁点・小書きのキーは直前の 1 文字を置き換える（`カ` → `ガ` → `カ`、`ハ` → `バ` / `パ`、`ツ` → `ッ`、`ウ` → `ヴ` など。合成済みの 1 文字で、最大文字数でも押せる）。掛けられない文字の後ではキーが押せない。**カナは自分から書いた欄だけ**で、`layouts` を指定しないときの既定（新しい `DEFAULT_TEXT_LAYOUTS` = 英数・記号）とパスワードの盤には入らない。純粋な関数 `kanaMarked`・`applyKanaMark`、文言 `kana`・`dakuten`・`handakuten`・`small` を追加。テンプレートには配線しない。タッチの実機での確かめは未実施
- feat(touch-keys-svelte): 文字キーボード `TextKeyboard`（英数・記号）と、ホストの文字の経路・パスワードの入力欄（追加、#937 T3。[設計書 §5.5・§9・§15.2](docs/design/touch-keypad-design.md)）。`TouchKeysHost` が `type="text"` などの入力欄のタップで文字キーボードを開く（既定は下の固定。`placement.text`・`layouts`、入力欄ごとは `touchKeys({ kind: 'text', maxLength, layouts })`）。照合・確定の直前の再検証・書いた後の確かめ・実キーの扱いはテンキーと同じ。最大文字数は指定と `maxlength` 属性の小さいほう。`type="password"` の欄は必ず伏せた盤になり、**平文を盤の外へ出さない**（表示は `●` と文字数だけ、`onconfirm` の `value`・`previous` と `note` の `draft` は `null`、下書きは盤の中だけにあって閉じれば残らない）。ASCII の印字できる 95 文字を全部打てる。パスワードの盤は開いて何も打たずに確定しても既存の値を消さない（空の確定は「全部消す」の直後だけ）。「パスワードを表示」で `type="text"` になる欄は `touchKeys({ kind: 'text', masked: true })` で明示する。伏せるかどうかはフォーカスを置いた後の欄から決める。文字の確定は入力欄の `validity`（`type="email"`・`"url"` の形式、`pattern`）に合わなければ書かず、`input`・`change`・`onconfirm` を出さない（盤は開いたまま知らせる）。`minlength`（と指定の `minLength`）は盤が長さで判定する。**消費側への注意**: これまで何も出なかった文字の入力欄・パスワードの入力欄にも、`enabled` の間は盤が開く（外すのは `touchKeys(false)`・`resolve` の `false`・`data-touch-keys="off"`）。カナは T4。テンプレートには配線しない。タッチの実機・WebView2 での確かめは未実施
- feat(touch-keys-svelte): `TouchKeysHost` と `touchKeys`（追加、#937 T2。[設計書 §5〜§8・§15.1](docs/design/touch-keypad-design.md)）。ルートに 1 つ置いたホストが、数値の入力欄（`type="number"`・`inputmode="numeric"` / `"decimal"`）のタップでテンキーを開き、確定で `value` に書いて `input`・`change` を出す（`bind:value`・forms の入力欄がそのまま受ける）。フォーカスは入力欄に置いたまま、盤は `popover` で `Modal` より手前、盤の外のタップは取り消しで下の画面に届かない、Esc は盤から 1 層ずつ、実キーボード・スキャナの入力で盤を閉じる（未確定の変更があるときの Enter は閉じるだけで送信しない）、開いたときと値・`editKey` が違えば書かない、確定の値は確定の時点の規則（開いた後に変わった `max`・`required` など）でも確かめる、書いた値が残らなければ戻してイベントを出さない。盤を閉じた Enter の自動リピートは `keyup` まで止める。対象外になった欄の `inputmode` は元に戻す。`enabled` は必須で既定の自動判定は持たない。テンプレートには配線しない（基準画像は変わらない）。ブラウザーの fixture（`pnpm e2e:touch-keys`）と CI のジョブ `touch-keys-browser` を追加。タッチの実機・WebView2 での確かめは未実施
- feat(touch-keys-svelte): 新しいオプションのパッケージ `@banto/touch-keys-svelte`（追加、#937 T1。[ADR-0036](docs/adr/0036-touch-keys-package.md)・[設計書](docs/design/touch-keypad-design.md)）。数値の下書き・範囲・刻み・属性からの推定の純粋な関数と、表示だけの `NumberKeypad`。テンプレートのアプリには配線しない（recipe-only）。入力欄との結びつけは T2 以降
- feat(admin-services): 設定の下書き → 反映 → 元に戻す（#938）の**土台**（追加、S1a。[設計書 §4・§7](docs/design/config-draft-publish-design.md)）。**これだけではまだ反映できない**（反映・元に戻す・取り直し・履歴・差分の口は S1b、REST は S2 で、同じリリースに入る。それまで下流は使わない）。`banto_admin_services::config_drafts`: 対象の登録（`ConfigTarget`・`ConfigTargetRegistry`。キー・初期値・秘密のパス（必須の引数。JSON Pointer の構文も登録の時点で検査し、`~0`・`~1` 以外のエスケープは断る）・任意の検証の関数）、`ConfigDraftsService` の `ensure_targets`（版 0 の本番の行と履歴の行を 1 回だけ入れる。コードの初期値を後から変えても本番は変わらない）、アプリの処理の読み口 `published` / `published_as::<T>`（値・版・revision を同じ 1 行の 1 回の読み取りから返す）、画面の読み口 `state`（本番・下書き・ロックを 1 つの SQL 文で読む）、編集のロック（`lock_acquire`・`lock_extend`・`lock_release`・`lock_force_release`。持ち主はアカウント、取得ごとに lease を作り、延長・返却は持ち主と lease の両方が一致するときだけ効く。期限はサービスの時計で決め、`with_clock`・`with_lock_ttl`（1 秒〜1 時間、既定 5 分）で差し替える。時計は書き込みが本番の行を固定した後に読むので、待っている間に切れたロックは切れたものとして扱う。延長は期限を前へ戻さない）、下書きの `draft_put`（`ifRevision` 必須。最初の保存は見ていた本番の revision も必須で、その版が「元にした版」になる。保存はロックの期限を延ばす）・`draft_discard`。衝突は全部 `conflict` で、`current.reason`（`draft_changed`・`published_changed`・`lock_held`・`lock_required`）で分ける。`audit::diff` に JSON のパスごとの差分 `diff_paths`（画面向け、値は切らない）・`diff_paths_clipped`（監査向け、`MAX_VALUE_CHARS` で切り `MAX_PATH_CHANGES` = 100 件まで。さらにバイト数の予算: 片側の値は JSON で 1024 バイトまで（超えたら先頭 + `…` と `beforeTruncated` / `afterTruncated`）、パスは 256 バイトまで（`fieldTruncated`）、`changes` の全体は 32 KiB まで）を追加（パスは JSON Pointer。配列は 1 つの値。秘密のパスと同じ・下・上のパスの 1 件は丸ごと `masked`）。`diff_changes` は変えていない。表（`config_published`・`config_history`・`config_drafts`・`config_locks`）の migration とテンプレートへの配線は S4 で足す。依存は足していない。
- feat(admin-services): 設定の下書き → 反映 → 元に戻す（#938）の**反映・元に戻す・取り直し・履歴・差分**（追加、S1b。[設計書 §4.6・§4.7](docs/design/config-draft-publish-design.md)）。**サービス層だけで、REST・ガード・監査・イベントの配線は S2**（S1a〜S2 は同じリリースに入る。それまで下流は使わない）。`ConfigDraftsService` に `publish`（`ifDraftRevision`。本番の行の固定・下書きの照合・版の衝突・ロック・検証・履歴の追記・本番の書き換え・下書きとロックの削除を 1 トランザクションで行い、途中で失敗すればどれも変わらない。版は 1 ずつ進む）、`revert`（`toVersion`・`ifPublishedRevision`。新しい版として足し、履歴は消さない。いまの検証を通らない値には戻せない。下書きとロックには触れない）、`draft_rebase`（`ifRevision`・`ifPublishedRevision`。下書きの「元にした版」を確かめた本番に付け替え、revision を作り直す）、読み取りの `diff`（本番 → 下書き / 本番 → 版 N。比べた物の revision を必ず載せる）・`history`・`history_entry`・`list` を追加（読み取りはどれも 1 つの SQL 文で、値と revision が別の時点の物と組み合わさらない）。衝突の `current.reason` に `stale_base` が増えた。同じ下書きを 2 つの接続から同時に反映すると 1 つだけ通る（後の方は `not_found`）。`PublishStamp`（履歴に残す「誰が・どこから」）、`PublishOutcome`、`publish_audit_detail`（両経路が同じ監査 detail を作る関数。`changes` はマスク・切り詰め済み）、`ConfigHistoryKind`・`ConfigDiff`・`ConfigHistoryEntry`・`ConfigHistoryDetail`・`ConfigTargetSummary`・`ConfigDraftSummary`、`MAX_CONFIG_COMMENT_CHARS`（500）・`MAX_CONFIG_HISTORY_PAGE`（100）。試験は同じ本文を SQLite（ファイルの DB と別々のプール 2 つ）と PostgreSQL（CI の `app-postgres` に `pg_config_drafts` の行を追加）で通す。依存は足していない。
- feat(server): 設定の下書き → 反映 → 元に戻す（#938）の **REST の口**（追加、S2。[設計書 §4.8〜§4.11](docs/design/config-draft-publish-design.md)）。**ここまで（S1a〜S2）で REST から使える。テンプレートへの配線（migration `0016`・Tauri のコマンド・`verify:architecture` の rule 8・scaffold）は S4、admin-core の読み口は S3**（派生アプリが先に使うなら、4 つの表を自分の migration に足し、`config_drafts_router` を `/api` の層の内側に載せる）。`banto_server::routes::config_drafts_router(service, access, audit, auth, events)` が `/api/config`・`/api/config/{target}`（状態）・`/diff`・`/history`・`/history/{version}`・`/lock`（POST 取得・PUT 延長・DELETE 返却）・`/draft`（PUT 保存・DELETE 破棄）・`/draft/rebase`・`/publish`・`/revert`・`/unlock` の 14 の口を出す。**権限は 4 役目**（`ConfigDraftsAccess { read, edit, publish, unlock }`。欄は `ConfigDraftsGate::Role(ロールの床)` か `ConfigDraftsGate::Permission(権限)`、既定は 4 つとも admin。対象ごとには分けない）で、**「読む」は編集・反映・解除の必要条件**（ルーターが「読む」のガードを全部の口に先に重ねる。編集・反映の口は 409 の `current` や差分で値を返すので、読めない人には開けない）。拒否は 403 + `denied` の監査 1 行（`resource: "config"`）。**監査**は反映（`publish`）・元に戻す（`revert`）・解除（`unlock`、detail は `{ holder, holderName }`）・破棄（`discard`、`{ baseVersion }`。下書きが実際に消えたときだけ）で、下書きの保存・取り直しとロックの取得・延長・返却は書かない。反映・元に戻すの detail の `changes` はマスク・切り詰め済み（`publish_audit_detail`）。**知らせ**は `ServerEvent::ResourceChanged` だけ（変種は足していない）: 反映・元に戻すで `config:<対象>` を 1 回、下書き・ロックの変化で `config-draft:<対象>`（`config_changed_event`・`config_draft_changed_event`。誰が・どこからは履歴の口で読む）。衝突は 409 の `{ kind: "conflict", current: { reason, .. } }`（ロックの lease・持ち主のキーは入らない）。編集する人はセッションから作る（`acct:<users.id>` / `grant:<kind>`。ほかの人に見える名前はユーザー名）。サービス側に `unlock_audit_detail`・`discard_audit_detail` と `ConfigDraftDiscarded.discarded_base_version`（応答には出ない）を追加。依存は足していない。
- feat(admin-core): 設定の下書き → 反映 → 元に戻す（#938）の **読み口**（追加、S3。[設計書 §4.11・§5](docs/design/config-draft-publish-design.md)）。`ConfigDraftsProvider`（`list` / `get` / `diff` / `historyList` / `historyGet` / `lockAcquire` / `lockExtend` / `lockRelease` / `draftPut` / `draftRebase` / `draftDiscard` / `publish` / `revert` / `unlock`。状態は持たない）と、REST 版 `createHttpConfigDrafts({ baseUrl?, getToken, fetchFn? })`・Tauri 版 `createTauriConfigDrafts({ invoke })`（`config_*` のコマンドは S4 でテンプレートに配線するので、それまで Tauri 版は配線したアプリだけで動く）。`configDraftConflict(error)` は 409 の `current.reason`（`stale_base` / `draft_changed` / `published_changed` / `lock_held` / `lock_required`）を理由ごとの型で取り出す（`uiSettingConflict` と同じ役目）。型と `CONFIG_DRAFT_ABSENT_REVISION` も輸出。README に 1 節。あわせて S2 の直し: `ConfigDraftsService::lock_release` が「消したか」（`bool`）を返すようにし、`DELETE /api/config/{target}/lock` は何も消さなかったとき（古い lease の再送など）も 204 を返すが `config-draft:<対象>` は送らない（**消費側への注意**: `lock_release` を直接呼ぶ側は戻り値が `()` から `bool` に変わった。S1a〜S2 は未リリースで、下流は使っていない）。依存は足していない。
- feat(template): 設定の下書き → 反映 → 元に戻す（#938）を**テンプレートに配線**（追加、S4。[設計書 §4.9・§4.11・§10](docs/design/config-draft-publish-design.md)）。migration `0016_config_drafts.sql`（SQLite・PostgreSQL。表 4 つを足すだけで、既存の表は変えない）、REST の載せ（`admin_template_core::rest::config_router`。`api_router` の隣に合流）、Tauri のコマンド 14 個（`config_list` … `config_unlock`。`@banto/admin-core` の `createTauriConfigDrafts` がそのまま呼べる）。ガードは `rest::config_drafts_access()` の 1 つの値を両経路が使い（既定は 4 つの役目とも admin）、監査 detail とイベントも REST と同じ関数で作る（違うのは `origin` だけ）。**テンプレートは対象を登録しない**（`admin_template_core::config_targets()` が空）ので、画面も挙動も変わらない。派生アプリは対象を登録すれば両経路で使える。`verify:architecture` の rule 8 が `ConfigDraftsAccess { .. }` のリテラルから口とコマンドの床・権限を読み、対の両端が同じ役目であることも見る（`scripts/lib/config-drafts-gates.mjs`）。新しい検査 `config-drafts-ddl-copies` が、クレートの試験の表の写しを migration と突き合わせる。`banto_server::routes::DEFAULT_CONFIG_HISTORY_PAGE` を公開（追加）。`pnpm scaffold` は `minimal`・`display` でこの配線を外す（`standard`・`full` は残す。対話の個別の選択にも `configDrafts` が増える）。レシピと template-scope の表は S5。
- docs(recipes): 設定の下書き → 反映 → 元に戻す（#938）のレシピ [`config-draft-publish.md`](docs/recipes/config-draft-publish.md)（追加、S5。対象の登録・アプリの読み口（revision は値の識別子、DB が正常に応答した場合に追いつく、読み取りから適用まで直列）・画面の作り方・権限の差し替え・`add-role` したロールは `ROLE_ORDER` にも足す）。template-scope §3 の表と `remove-optional-assets.md` に節を足した。
- feat(server): 書き込みの切り離し（ADR-0035）を、アプリが自前で作った listener にも掛けられる（追加、#947。[ADR-0035 §9](docs/adr/0035-detached-writes.md)）。`BoundServer::from_listener(listener)`（`L: axum::serve::Listener<Addr = SocketAddr>`。TLS の handshake を `accept` で済ませる listener など）が返す `BoundServer<L>` の `serve(router)` は、`bind` の listener と同じ 1 本のコードを通る: 切り離しの層・停止の門・数え上げ（`StopOutcome`）・停止の知らせと SSE の接続数・`ConnectInfo<SocketAddr>`。listener ごとに `RunningServer` を 1 つ作り、新規の受付の枠だけを `with_write_budget` で共有する（片方を止めて作り直す間も、もう片方の書き込みは切り離されたまま）。`RunningServer::stop_all(servers)`（上限を変える `stop_all_waiting_writes_for`）は、全部の門を先に閉じてから並行に待つ（待ちは最も遅い 1 つ分。待つのは渡した listener だけで、作り直しのときに返った `RemainingWrites` はアプリが終わるまで持ち続けて全体の停止でそれも待つ）。`RunningServer::stop_handle()` の `StopHandle`（複製できる）の `request_stop()` は、同期で待たずに停止を始める（書き込みの門を閉じ、受付と接続に終了を知らせる。受理済みの書き込みは止めない。証明書の失効を監視のスレッドから伝える用。残りを待って報告するのは所有者の `stop()`）。`RunningServer::is_serving()` は、停止が要求されておらず、受け付けのタスクが動いている間だけ真（自前の listener の中身だけを差し替える前後の稼働の判定用）。`BoundServer` は `BoundServer<L = TcpListener>` になったが、型の名前 `BoundServer` は今までどおり平文の listener を指し、既存の呼び手は変えなくてよい。層そのものは公開しない（掛ける方法は `serve` だけ）。依存は足していない。下流（banto-industrial の Hub）: loopback の TLS の口は、router を `axum::serve` に直に渡すのをやめて `BoundServer::from_listener(tls_listener).with_write_budget(plain.write_budget()).serve(router)` に置き換える。
- docs(recipes): アプリ独自の SSE（現在値など値を流し続ける配信）のレシピ [`app-sse-stream.md`](docs/recipes/app-sse-stream.md)（追加、#935・#936 S3。server と画面を通した見本。見本のコードは試験が動かすファイルと同じ文字列に固定）。`verify-architecture` の規則 8 に、権限の層の内側で `sse_response` を呼ぶのに `SseContext::require_permission` / `reauthorize_with` を呼ばないハンドラーの検出を追加（同じファイルのハンドラーに限る）。conventions §6 に「アプリ独自の SSE は `SseContext` ＋ `sse_response` を使う」を追記。
- feat(admin-core): 汎用の SSE の読み口 `createSseStream<T>`（追加、#936 S2。[設計書 §5](docs/design/sse-stream-design.md)・[README](packages/admin-core/README.md)）。アプリ独自の配信（`banto_server::sse`、#935）を、`/api/events` と同じ規則（`fetch` で読む・`Authorization` と `X-Banto-Client`・401 でその token を使わない・消えた token・別の token で開き直す・つなぎ直し）で読める。`parse(data, event)` で 1 件を値にし（`null`・例外はその 1 件だけ捨てる）、`event:` の名前は新しい `createSseMessageParser`（`{ data, event? }`）が運ぶ。**前のセッションの値を次のセッションに渡さない**: 応答・フレームを受け取るたび（1 回の読み取りに複数あれば値ごと）に、止められていない・自分の試行・token が同じ、を照合し、違えば捨てる（遅れた 401 では `onUnauthorized` を呼ばない）。呼ぶ側のコード（`parse`・`valueStamp`・`onEvent`・各フック）から戻るたびにも照合し直し、その中で停止・セッションの切り替えが起きていたら、旧い試行の値・印・鮮度の時計・`onUnauthorized` をそれ以上進めずに開き直す。配信が EOF・失敗で終わった時点で token が変わっていれば、次の試行を待たずに `onSessionChange` を呼ぶ。`onSessionChange`（401・token が消えた・別の token。変わるたびに 1 回、次のセッションの最初の値より前）と `onForbidden`（同じ token のまま 403。断られた状態に入るたびに 1 回。つなぎ直しの間隔は `forbiddenRetryDelayMs`、既定は `reconnectDelayMs`）で、呼ぶ側が表示中の値を消す。`staleAfterMs` / `onStale` は最後の新しい値からの時間で知らせ、`valueStamp`（作る側の印）を渡すと、つなぎ直しで送り直された同じ値では解けない（渡さないときは「受信が止まった」だけの指標）。`sessionStreamHooks()` は 401・消えた token をセッションの制御へつなぐ 2 つのフック（`/api/events` と並べて渡すと、同じ失効の確かめはやり直されるが、同時に走るのは 1 件で、セッションの終わりは 1 回）。`path` は `/` 1 つで始まり、`baseUrl + path` を URL として解決した先が `baseUrl`（空ならページ）の origin に留まるもの以外を `TypeError` で断る（要求を出す前。タブ・改行を挟んで `//host` になる path も断る。`fetchFn` には確かめた解決後の絶対 URL を渡す。origin を取れないページ（`location.origin` が `"null"`）では絶対 URL の `baseUrl` が要る）。`createSseEventProvider` はこの上に載せ替えた（フックの時点・回数・時計は変わらない。既存の試験は無変更で通る。token が変わった後に届いた応答・フレームを捨てる照合は `/api/events` にも効き、配信が終わった時点で token が変わっていれば `reconnectDelayMs` を待たずに開き直す）。`createSseParser`・`SseEventProviderOptions`・`EventSubscriptionHooks` の形は変わらない。依存は足していない。下流（banto-industrial・temp-scada）: 自前の SSE の読み口は `createSseStream` に置き換えられる（レシピは S3）。
- feat(server): アプリ独自の SSE 配信の土台 `banto_server::sse`（追加、#935 S1。[設計書 §4](docs/design/sse-stream-design.md)）。`require_auth` の内側のハンドラーが `SseContext` を受け取り、`sse_response(context, frames)` を返すだけで、`/api/events` と同じ規則（15 秒ごとのセッションの確かめ直し・停止の知らせで閉じる・keepalive）の配信になる。`watch_frames`・`broadcast_frames` で `watch` / `broadcast` をそのまま流せ、`SseFrame::event` で 1 本に複数の種類を名前で混ぜられる。`SseContext::require_permission` / `reauthorize_with` を付けた配信は、開くときに権限が無ければ 403（フレームは 1 件も流れない）、開いた後も確かめ直しのたびに権限を読み直し、外れた・確かめられなかった（保存先の失敗・時間切れ）ときは閉じる（最大 20 秒。1 回目の期限は `require_auth` が認証を終えた時刻から数えるので、ハンドラーが応答を作るまでに 15 秒を過ぎていれば、最初のフレームより先に確かめ直す）。確かめ直しに使う token は `require_auth` が検証したもの（`Authorization` ヘッダーは読み直さない）。`counted_as_client()` を呼んだ配信だけ「接続 n 台」（`RunningServer::sse_connections`）に数える。`/api/events` はこの土台の上に載せ替えた（線の上の形・#230 の「確かめられなければ残す」・接続数は変わらない）。あわせて、確かめ直しが保存先を待っている最中の `RunningServer::stop` が最大 5 秒待つ問題を直した（`/api/events` も。確かめ直しの待ちは停止の知らせで止まる）。停止の知らせで配信が閉じるのは、応答がポーリングされている範囲に限る: 読まないクライアントへの送信が詰まって body がポーリングされない配信には、今までどおりサーバー全体の停止の上限（`STOP_TIMEOUT` = 5 秒）だけが掛かる。この上限は `stop` の待ちを 5 秒で打ち切るもので（サーバーのタスクを中断する）、残っているソケットをその時点で強制的に閉じることまでは保証しない。また `AuthState::authenticate_with_permissions`（`require_auth`・`GET /api/auth/identity`・権限の層）は、権限を読んでいる間にログアウト・期限切れで終わった token を許可しない（権限を読んだ後に、同じ token がまだ生きていて結びつきも同じことを確かめる。自分のパスワード変更で結びつきが変わった token は、いまの結びつきで確かめ直す）。依存は足していない。下流（banto-industrial・temp-scada）: 自前の `revalidate` のループを写している配信は、`SseContext` + `sse_response` に置き換えられる（読み口 `createSseStream` は #936、レシピはその後）。
- feat(dashboard): ダッシュボードの価格帯のドーナツの印（1 片）を選ぶと、その価格帯の行を持つ一覧（`/items?view=price-band&arg.band=…`）へ移れる（クリック・Tab と矢印・Enter / Space）。KPI の「在庫少」のリンクは、期間の開始日を `arg.after` で持つようにして、タイルの件数と一覧の件数が合う。URL の組み立ては `banto/dashboardDrill.ts` の `drillHref`（ウィジェットは期間を知らず、`DashboardWidgetProps.onDrill` で「何を選んだか」だけを言う）。取得の上限（20,000 行）を超えたときだけ、見出し・印の読み上げ・KPI のリンクの title で「ダッシュボードは取得した範囲の集計。一覧はサーバー方式なら全件に対して絞る（全件を読み込む方式は範囲の外を出さない）」と断る（期間で絞っただけでは出ない。`DashboardData.truncated`）。切り離した窓（`/panel/[id]`）では印を選べずドリルダウンもしない。charts だけ・dock だけを外しても在庫少のリンクは残る。カテゴリのドリルダウンは入れないitems の `price-band` ビューも `arg.after`（任意）を受け取る（#882 D3。設計書 §7.2・[docs/recipes/dashboard-widgets.md](docs/recipes/dashboard-widgets.md)）
- `@banto/dock-svelte`: `ThreePaneDock` に `defaultPlaces`（追加、#939）。隠した pane が戻る「既定の位置」（`dock.defaultLayout`）に、アプリの配置を渡せる（`initialLayout` と同じ形。読むのは docked の木だけ）。たとえば追加パネルを左パネルとタブの組にした配置を渡すと、隠して出し直したときに元のタブの組へ戻る。渡さなければ今までどおり（左 | 中央 | 右、追加パネルは `initial` の辺）。使える配置でない・中央が docked に無い・中央がタブの組に入っている値は無視する。`resetLayout` が入れる配置は変わらない。下流（temp-scada）は `dock.defaultLayout` を `Object.defineProperty` で固定する回避（`pinDesignerDefaultPlaces`）を外し、`defaultPlaces={layout}` に置き換えられる。
- fix(dock-svelte): 同じ分割の pane を続けて隠し、隠した順とは逆でない順で出し直すと、後から戻した pane が取りすぎて先に戻した pane が縮む問題を直した（#939。左・右をまとめて隠して左から戻すと、左が 240px → 約 202px になっていた）。pane が覚えている比率（`dockShare`）は「隠した時点で残っていた分割での比率」なので、隠した順（閉じた window の並び順）から読み直し、まだ隠れている兄弟の分を除いた比率で入れ、後から隠した兄弟の `dockShare` はその pane が戻った分割での比率に書き直す。どの順で出し直しても隠す前の比率に戻る（`sideWidthUnit="px"` でも同じ）。保存の形（version 4）と `dockShare` の意味は変わらない。`DockState.show` を直に使う `DockHost` のアプリにも効く（`dock.defaultLayout` があるとき）。下流（temp-scada）: 戻るのは比率なので、隠している間に窓（ホスト）の幅が変わると px の幅は変わる。隠す前の `sizes` と幅を覚えて px に換算し直す回避（`withDesignerRootSizes`、temp-scada#387）は、`sideWidthUnit` を指定していない今の Designer ではそこまで担っているので、「隠す → 窓の大きさを変える → 戻す」で同じ px に戻ることを確かめてから外す（`sideWidthUnit="px"` にするか、px の換算だけ残す）。窓の幅が同じままなら、この直しだけで隠す前の幅に戻る。入れ子の分割が丸ごと無くなるまで隠した場合の比率は今までどおり（対象外）。
- feat(resource): 一覧のビューが URL から引数を受け取れる（`?view=<id>&arg.<名前>=<値>`。`ResourceListView` に `args`・`filtersFor`）。条件を一部でも作れないリンク（必須の欠落・重複・空値・知らない値・その方式の格子に無い列）は何も当てず、今の条件を保ったまま知らせる。適用後に消すのは `view` と `arg.*` だけ（`id` は残る）。`'required'` の引数を持つビューは「ビュー」メニューに出さない。items に見本（`price-band`・`low-stock` の `after`）、価格帯の区切りは `resources/items.ts` の `PRICE_BANDS` の 1 か所（ダッシュボードの集計も参照）。`@banto/grid-svelte` の `FilterChips` は、同じ項目に 2 つの条件（範囲 = `gte` + `lt`）があっても落ちない（key の重複）・チップの削除後の件数を状態から数える形に直した。`GridState.setFilter` は同じ項目の条件を全部置き換える（列の見出しから変えたとき前の上限が残らない）（#882 D1。設計書 §7.1・[docs/recipes/add-resource.md](docs/recipes/add-resource.md)）
- `@banto/charts`: `BarChart`・`PieChart` に `onMarkActivate`・`markLabel`（追加。渡さなければ DOM も見た目も変わらない。渡すと入れ物が `role="group"`・印が `role="button"` になり、Tab は 1 か所・矢印 / Home / End で移動・Enter / Space / クリックで選ぶ）、`ChartMark`・`MarkProps`・`nextMarkIndex` の export、`messages` に `markLabel`・`markLabelWithSeries`。見本は `/chart-gallery/marks`（#882 の D2）
- CI: e2e の設定画面の表示言語の切り替え（`settings-controls.spec.ts`）と長いメニュー（`ui-overlays.spec.ts`）がハイドレーション前の操作で落ちる揺らぎを、操作と確認をまとめて `toPass()` で再試行する形に直した（#810）。
- fix(theme): ダークでネイティブ `<select>` の選択肢（option）の背景が白・文字が薄くて読めない問題を直した（`.banto-field-control` と grid のフィルタの select の option を `--banto-surface-overlay` / `--banto-text` で明示、#928）
- **touch-keys: 入力欄ごとのオプション `openOnFocus` を追加（#964、#937 T6 K1。[設計書 §4.2](docs/design/grid-touch-edit-design.md)）。** ボタンやセルのタップ（ポインター由来の `click`）の続き（同じタスク。厳密なタスク境界ではなく、click 直後の短い判定窓の近似で、別の入力で失効する）でフォーカスが入った入力欄で、盤が OS のキーボードを抑えて開く。既定は変わらない（`false`）。`resolve` / `touchKeys()` に `kind` なしの指定 `{ openOnFocus: true }`（型 `InferredKeysOptions`）を返せて、種類は属性から推定のまま。

- **forms: `DraftNumberField` が `change` でも `draft.commit()` する（#964 F1。[設計書 §7](docs/design/grid-touch-edit-design.md)）。** `input` + `change` を出す確定（touch-keys の盤など）で検証と値の確定が走る。blur・Enter の動きは変わらない（確定済みの文字が無ければ検証だけ）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `5c98a35f`、`workflow_dispatch`）: [run 45652713702](https://github.com/tyaro/banto/actions/runs/45652713702)（success）。
  - タグの push（`v9.0.0`、main の `5c98a35f`）: [run 45653633994](https://github.com/tyaro/banto/actions/runs/45653633994)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 26.13.1                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.59.1                          |
    | SvelteKit          | 3.4.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v26.13.1`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.59.1` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

## [8.0.0] - 2026-11-24

**v8.0.0 — 基準の作り直し（DB を作り直す。組み込みユーザー `admin`・初回セットアップの廃止・持ち主のキー `accountId`・`ui_settings` の revision、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md)）、Node の基準を 26 へ、`@banto/dock-svelte` の影の木への移行（`dockSlot` の廃止・保存形式 `version` 4）、`UiSettingsProvider` の置き換え、`banto-server` の `ReachCheckClock` の削除、ダッシュボードの dock 盤化、`libsqlite3-sys` 0.40.0（RUSTSEC-2026-0459）ほか。** 版の種類: major。公開 API の削除・改名・意味変更がある（`ReachCheckClock` 系・`dockSlot`・`AuthProvider.setup`・`UiSettingsProvider` の形ほか）うえ、v7.11.0 以前の DB を読まない（データの移行が無く、移行手順なしでは動かなくなる変更。[docs/publishing.md](docs/publishing.md)「バージョニング規約」の major の基準）。migration は 0003・0005 の差し替えと 0014 の追加（DB を作り直す）。詳細は下の各項目と [docs/upgrading.md](docs/upgrading.md) 4.2 節。

消費側への注意（破壊的）:

- **`banto-server` の `ReachCheckClock`・`SystemReachCheckClock`・`ReachCheckState::with_clock` を消す（#818）。** テストのためだけの時計の差し替え口だった。`ReachCheckState::new()` は常に実時計。下流（banto-industrial・temp-scada）に使用なし。使っていた派生アプリは `ReachCheckState::new()` に替える（時刻を動かす試験は、ストアの外から時計を差せなくなるため、クレート内の試験のみが対象）。
- **Node の基準を 24 から 26 に上げる（#837 を置き換える）。** Node 26 は 2026-10-28 から Active LTS。派生アプリ（ルートの `package.json` を取り込む場合）は Node 26 が必要になる: `engines.node` を `>=26`、`.nvmrc` を `26`、devDependencies の `@types/node` を `^26.0.0`、CI の `setup-node` の `node-version` を `26` にする。取り込まなければ今までどおり。
- **基準の作り直し: DB を作り直す（#790・#778・#786 の C1、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §9）。** `core/migrations-{sqlite,postgres}/0003_users.sql`・`0005_audit_log.sql` を差し替え、`0014_ui_settings.sql` を足す（自分の migration を 0014 以降で足しているなら番号をずらす）。v7.11.0 以前の DB は起動時に「この DB は v8.0.0 より前の版のものです。読めません。DB を作り直してください」で止まり、旧版のバックアップはリストアの予約で断られる。データの移行は無い。
  - 新しい DB には組み込みのユーザー `admin`（`users.kind = 'builtin'`）が 1 行居る。ログイン・変更・削除はできない。`admin` という username のアカウントは作れないので、試験・fixture で作っているなら別の名前にする。`UserSummary` に `kind`（`'account'` / `'builtin'`）が増えた（Rust の構造体と wire の両方）。
  - `users` へ直接 INSERT しているコード・試験は `account_uid`（一意の文字列）を入れる（無いと CHECK で失敗）。アカウントは `kind = 'account'` で数える。
  - 配線: `BackupService::new(..).with_migrations(db::sqlite_migration_manifest())` と、`BackupService::apply_pending_restore_at_startup(&db_path, &db::sqlite_migration_manifest())`（引数が増えた）。渡さない `BackupService` はリストアの予約を断る。
  - 初回の seed（`FIRST_BOOT_SETTINGS`）は「`settings` が空のとき」ではなく、新しい DB の最初の起動で 1 回だけ書かれる（印は `settings` の `first_boot.seeded`）。`settings` に行があることを「seed 済み」の代わりに使っていたコードは直す。
- **監査の主体・予約名・起動時の検査（#807・#778 の C2、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §2〜§4・§9）。** C1 の後に作った DB も、`0005_audit_log.sql` に列 `actor_kind` が増えたので作り直す。派生アプリが書き換える所は [docs/upgrading.md](docs/upgrading.md) 4.2 節の「監査の主体・予約名・起動時の検査」にまとめた。要点:
  - REST の handler: `record_write(&audit, &auth, &headers, ..)` は無くなった。`axum::Extension(actor): axum::Extension<AuditActor>` を引数に取り、`record_write(&audit, &actor, ..)` と呼ぶ。`actor_identity` は消えた。`AuditActor` は所有の型（`username`・`id`・`role`・`kind`）になり、`record_write_as` / `record_denied_as` は参照で受ける（`record_denied_as` の `detail` は `Option`）。`AuditEntry` に `actor_id`・`actor_kind` が増えた（直に組み立てている所は `AuditEntry::by` か `record_as` へ）。
  - Tauri のコマンド: `require_role` / `require_permission` の戻り値が `UserIdentity` から `Caller` に変わった（`Deref` で欄はそのまま読める。`&UserIdentity` を受ける関数へは `&caller.identity`）。`AppState` に `builtin_admin_id` が増えた。
  - ログインなし（`local`）の監査の actor が `local` から `admin` に変わった（`actorId` は組み込みの行の id、`actorKind` は `local`）。監査の行と wire に `actorId`・`actorKind` が増えた。
  - `GrantSpec` に `audit_as_builtin_admin`（既定 `false`）が増えた。構造体リテラルで組み立てている所は欄を足す。
  - `admin`（大小無視）と grant の固定 id（テンプレートでは `public`）のアカウントは作れない。配線は `UsersService::with_reserved_usernames(startup::reserved_usernames(&settings))`、起動時に `startup::check(&db)`、リストアには `startup::sqlite_restore_manifest()` を渡す。予約名と同じ名前のアカウントがある DB（grant を後から足したとき）は起動が止まる。
- **認証モードの切り替えとの直列化（#778、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §6。C2b のうち直列化だけ）。** `banto-server` の `AuthState` が認証モード（`AuthMode::LoginRequired` / `NoLogin`）と世代を持ち、`AuthState::switch_auth_mode` が世代を進めてアカウントのトークンを全部失効させる。照合の間・認可の DB 照合の間に切り替えが終わると、トークンは発行されず、その要求は 401 になる（ガードを通った書き込みは最後まで走る）。Tauri は `auth_config_apply` の保存の直後と起動時に切り替えるので、**ログインなしの間は、組み込みサーバーがアカウントのログインを断り（`200 {success:false, error}`）、切り替えた時点で LAN のアカウントのセッションが切れる**（閲覧公開は変わらない。`banto-serve` はまだ変わらない）。`LoginOutcome` に `LoginDisabled` が増えた（`match` を網羅している所は腕を足す）。ログインなしのモードを自分の配線で持つ派生アプリは、設定の保存の直後に `switch_auth_mode` を呼ぶ（conventions §6）。
- **初回セットアップを外した。新しい DB はアカウントなし・ログインなしで始まる（#778 の C2b、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §5〜§7・§9、破壊的）。** 初回セットアップの画面・`POST /api/auth/setup`・`BANTO_ALLOW_SETUP`・Tauri の `auth_setup`・`AuthProvider.setup`・`status()` の `initialized`・`UsersService::setup_first_user` / `is_initialized` が無くなった。C1・C2 の後に作った DB も、migration `0015_auth_mode_defaults.sql` が足されるだけで、作り直さなくてよい（アカウントが居る DB はログイン必須のまま、居ない DB はログインなしになる）。
  - **デスクトップ**: 新しい DB はログインなし（合成セッション `local`、ロール `admin`）でアプリに入る。アカウントはユーザー管理で作る。**ログイン必須への切り替えは、ログインできる管理者のアカウントが 1 つ以上あるときだけ通る**（無ければ `validation`。設定の画面はスイッチを切り替えられなくし、理由とユーザー管理への導線を出す）。`auth_config_apply` は、アカウントが 0 の間の「セッションなしで呼べる窓」が無くなり、知らないロールを `admin` に落とさず `validation` で断る。`auth_config_get` / `auth_config_apply` の答えに `hasAdminAccount` が増えた。
  - **ヘッドレス（`banto-serve`）**: 起動時に保存済みの認証モードを写す。**ログインなしの間の REST は読み取り専用**（アカウントのログインを断り、届くのは閲覧公開と、派生アプリが登録した grant だけ）。ログインなしで閲覧公開も off の DB では**待ち受けずに止まる**。最初の管理者は `banto-serve create-admin --username <名前> [--display-name <表示名>]`（パスワードは端末なら非表示で 2 回入力、パイプ・ファイルなら標準入力の 1 行目。#866）で作る。管理者の作成・ログイン必須への切り替え・監査を 1 つのトランザクションで書き、待ち受けずに終わる（予約されたリストアがあれば何も書かずに止まる）。
  - **設定の検査**: `auth.disabled` が無い・`true` / `false` 以外、ログインなしで `auth.disabled_role` が無い・知らない値、ログイン必須でログインできる管理者のアカウントが 0、の DB は起動が止まる（既定で埋めない。`create-admin` で直る）。`UsersService::has_admin` は「行がある」ではなく「ログインできる管理者が居る」（照合できる形のハッシュを持つ）を返し、最後の管理者のガード（降格・削除）も同じ判定で数える。初回の seed（`FIRST_BOOT_SETTINGS`）を書けなかったときは、警告して続けずに起動を止める。`SettingsService::auth_config` はこの 2 つのキーを既定で埋めずにエラーを返す。同じ検査をリストアの候補にも掛ける。
  - **配線（B）**: `startup::check(&db)` → `startup::check(&db, Wiring::Desktop)`（`banto-serve` は `Wiring::Headless { seed_viewer_public }`）。戻り値は `Startup { users, auth }`（組み込みの行の id は `.users.builtin_admin_id`）。`startup::sqlite_restore_manifest()` → `sqlite_restore_manifest(wiring)`。`api_router(services, auth, events, allow_setup)` と `extra_auth_router(.., allow_setup, ..)` から `allow_setup` が消えた。`banto-serve` は `startup::check` の結果で `auth.switch_auth_mode(..)` を呼ぶ。
  - **`@banto/admin-core`（A）**: `AuthProvider.setup` と `LegacyAuthProvider.setup` を削除。`status()` の型は `{ grants? }`（`initialized` は無い）。`GrantStatus` も同じ。自作の provider・ログインの画面で `status().initialized` や `setup()` を使っている所は消す（ログインの画面はログインのフォームだけにする）。
  - **試験・e2e**: `setup_first_user(..)` で最初の管理者を作っている試験は `create_user(.., Role::Admin)` にする。e2e は、サーバーの起動前に `banto-serve create-admin` を走らせる（テンプレートは `e2e/serve-with-first-admin.mjs` と `e2e/first-admin.ts`。`e2e/first-run-setup.ts` は無くなった）。
- **持ち主のキーを、再利用されない `accountId` から作る（#790 の C3、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §1、破壊的）。** 画面の `sessionOwnerKey` は、アカウントを `account:<ログイン名>` ではなく **`acct:<accountId>`** で識別する。`accountId` は `users.account_uid`（アカウントの作成時の 128 bit の乱数）で、REST の `GET /api/auth/identity` と Tauri の `auth_identity` / `auth_resolve` が載せる。`Identity.id` はログイン名のまま（表示・監査・`change-password` の呼び手は変わらない）。退役させたアカウントと同じ名前で作り直しても、バックアップの復元で `users.id` が巻き戻っても、**ブラウザーに保存した**前の人の記憶（一覧の記憶・最近のコマンド・最近開いたレコード・ドックの配置の手元の控え）は新しいアカウントに渡らない。**この項目で仕切れるのはブラウザーの保存だけ**: サーバーに保存する ui-settings（テンプレートではドックの配置の控え。手元の控えより優先して読む）は、まだログイン名で持ち主を決めている（`ui.{username}.{key}`）ので、同名で作り直したアカウントには前の人のドックの配置がサーバーから戻りうる。サーバー側の仕切りは #786（C4・C5）で入る。
  - **`banto-server`（A）**: `Identity` に欄 `account_id: Option<String>`（wire では `accountId`。`None` のときはキーごと省く）が増えた。**`Identity { .. }` を構造体リテラルで組み立てている所は欄を足す**（コンパイルが止まるので気付ける）: アカウントの credential verifier・`SessionLookup` は `users.account_uid` を `Some(..)` で、grant の固定 identity（`GrantSpec`）と試験の固定 identity は `None`。`audited_credential_verifier` / `user_session_lookup` / `user_auth_state` を使っている配線は直す所が無い。grant のセッションは、`GrantSpec` の identity に値が入っていても `accountId` を載せない。
  - **`banto-admin-services`（A）**: `UserIdentity` に欄 `account_uid: Option<String>` が増えた（`verify`・`get_by_username`・`create_user` は必ず `Some`）。`UserIdentity { .. }` を自分で組み立てている所（Tauri のログインなしの合成 identity など）は `account_uid: None` を足す。
  - **Tauri（B）**: `src-tauri/src/lib.rs` の `Identity` に `account_id`（`#[serde(rename = "accountId", skip_serializing_if = "Option::is_none")]`）を足し、`identity_from` で `user.account_uid.clone()` を入れる。`local_identity` は `account_uid: None`（ログインなしの持ち主のキーは `local` のまま）。
  - **`@banto/admin-core`（A）**: `Identity` に `accountId?: string` が増えた。**自作の `AuthProvider`（と、その先のサーバー）は、アカウントの identity に `accountId` を載せる。** 載せないと `sessionOwnerKey` は `null` を返し、ブラウザーに置く持ち主つきの記憶が**保存も復元もされない**（fail closed。dev ビルドでは console に 1 回だけ警告が出る。`UiSettingsProvider` を通すサーバー側の読み書きは持ち主のキーを使わないので、止まらない）。値は「アカウントを作るたびに新しくなり、改名しても変わらない文字列」にする（ログイン名や、作り直しで同じ値に戻る連番は不可）。
  - **保存済みの記憶**: 旧い形のキー（`account:<ログイン名>`）で保存された一覧の記憶・最近のコマンド・最近開いたレコードは読まれない（更新後の最初のログインで消える）。テンプレートのドックの配置の手元の控え（localStorage の `<storageKey>:account:<ログイン名>`）は残骸として残る（読まれない。サーバー側の ui-settings の控えも、下の C4 の項目のとおり v8 では引き継がれないので、ドックの配置は既定に戻る）。自分で `sessionOwnerKey` / `scope.owner` の値を保存のキーに使っている派生アプリも同じ（値の形に依存しているコード・試験・E2E の `account:` を直す。テンプレートの demo は `acct:demo`）。
  - `accountId` は秘密ではないが、認証・認可の判断には使わない（記憶を仕切る名前）。
- **ui-settings をサーバーの表 `ui_settings` へ移し、条件付きの書き込みと消す口を足した（#786 の C4、[計画 §4.4](docs/design/downstream-requests-2026-11-plan.md)、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §8、破壊的）。** サーバーに保存する ui-settings の持ち主を、ログイン名（`settings` の `ui.{username}.{key}`）ではなく **アカウントの行（`users.id`）** にした。同名で作り直したアカウントは、前の人の値をサーバーから読めない（C3 の項目の「サーバー側の仕切り」がこれ）。アカウントを消すと、その ui-settings も外部キーで一緒に消える（削除が先に確定した後に届いた書き込みは行を作れない: 無条件と `ifRevision: "0"` は 401、revision つきは `409` で `current` が `value: null`・`revision: "0"`）。**DB について**: C1 の後に作った v8 用の DB（`0014_ui_settings.sql` が当たっている）を使っているなら、この変更のための**追加の**作り直しは要らない。v7.11.0 以前の DB は、上の「基準の作り直し」のとおり v8 では開けないので新しい DB になる。**どちらの場合も、サーバーに保存していた旧い ui-settings（`settings` の `ui.*`。テーマ・ナビの配置・ドックの配置・ダッシュボードのメモ・一覧の保存ビューなど）は引き継がれない**（移し替えは無い。読まれず、消されもしない）。サーバーからは戻らないので、利用者は更新後に設定し直す（最初の保存で新しい表に入る。テーマのようにブラウザーにも控えを持つ項目は、その端末では控えの値のまま）。
  - **REST の応答の形が変わる**: `GET /api/ui-settings/{key}` は `{ value, revision }`（何も無ければ `value: null`・`revision: "0"`）。`PUT` は本文 `{ value, ifRevision? }` を取り、**`204` ではなく `200 { revision }`** を返す。`DELETE /api/ui-settings/{key}?ifRevision=` を足した（`200 { revision: "0" }`）。`ifRevision` を省くと無条件（最後の書き込みが勝つ。今までと同じ）、`"0"` は「まだ無いこと」、それ以外は「その revision のままであること」。条件が合わなければ `409` と `conflict` のエラー本文で、`current` に今の `{ value, revision }` が入る。`revision` は書き込みのたびに変わる乱数の文字列（数ではない。大小を比べない）。
  - **Tauri のコマンドも同じ**: `ui_settings_get` は `Option<String>` ではなく `{ value, revision }`、`ui_settings_set` は引数に `ifRevision?` が増え `{ revision }` を返す。`ui_settings_delete`（`{ key, ifRevision? }`）を足した。`src-tauri/src/lib.rs` をコピーしている派生アプリは、この 3 つのコマンドと `Caller` の `ui_owner`、`invoke_handler` の登録を取り込む（B）。`verify-architecture.mjs` の `DUAL_PATH` に `ui_settings_delete` の対が増えた。
  - **`banto-admin-services`（A）**: `SettingsService::ui_get(username, key)` / `ui_set(username, key, value)` は無くなった。新しい形は `ui_get(&owner, key) -> UiSetting`・`ui_put(&owner, key, value, if_revision) -> UiSettingRevision`・`ui_delete(&owner, key, if_revision)`（`banto_admin_services::ui_settings`。テンプレートは `admin_template_core::ui_settings` で再 export）。持ち主は `UiSettingsOwner::Account(users.id)` / `Grant(kind)` / `Local`。居ないアカウントへの書き込みのうち、行を作る形（`if_revision` が `None` か `"0"`）は `Unauthorized`、revision つきは `Conflict`（上の「削除が先に確定した後」と同じ）。自分の配線でこの 2 つを呼んでいる派生アプリは置き換える。
  - **`@banto/admin-core`（A）**: `createHttpUiSettings` / `createTauriUiSettings` が新しい応答を読む。公開の `UiSettingsProvider` の形も変わる（下の「`UiSettingsProvider` を revision つきの形に置き換えた」）。**`@banto/admin-core` とサーバー（`banto-server`・Tauri のコマンド）は同じ版に揃える**（片方だけ上げると、同梱の provider が応答を読めず `other` のエラーになる）。`/api/ui-settings/*` を自分で叩いている画面・試験・E2E は、`PUT` の `204` の期待を `200` に、応答の読み方を新しい形にする。
  - **アカウントに結び付かないアカウントのセッションは ui-settings を読み書きできない**（401）。`AuthState` を `SessionValidation::DisabledNoRevocation` で組み立てて、アカウントでログインさせている配線・試験が当たる（持ち主にする `users.id` が無い。ログイン名では持ち主を決めない）。`user_auth_state`（`SessionValidation::Lookup`）を使う。grant のセッション（閲覧公開など）は今までどおり自分の kind（`grant:<kind>`）で読み書きできる。
  - 既存の UI の論理キー（`theme.*`・`shell.navLayout`・`dock.dashboard`・`dock.threePane.workspace`・`dashboard.memo` など）は変えていない（#814。持ち主はキーの外の列に移ったので、キーに持ち主を含める理由が無い）。キーの検査（`[A-Za-z0-9._-]{1,64}`）と値の上限（64KB）も同じ。
- **`UiSettingsProvider` を revision つきの形に置き換えた（#786 の C5、[計画 §4.4](docs/design/downstream-requests-2026-11-plan.md)、破壊的。`@banto/admin-core`、A）。** `UiSettingsProvider` を**実装している**アプリと、`get` / `set` を**直に呼んでいる**アプリは全部直す。`createSavedSetting` だけを通して使っている画面は直す所が無い。
  - **`get(key)` は文字列ではなく `{ value, revision }`**（何も無ければ `value: null`・`revision: "0"`）。値だけ要る所は `(await provider.get(key)).value` にする。
  - **`set(key, value, { ifRevision? })` は `void` ではなく `{ revision }`** を返す。`ifRevision` を省けば今までどおり無条件（最後の書き込みが勝つ）。付けると、保存されている revision がそれと同じ間だけ書く（`"0"` は「まだ無いこと」）。合わなければ `ProviderError`（`kind: 'conflict'`）で reject し、**`uiSettingConflict(error)` が今の `{ value, revision }` を返す**（`conflict` でなければ `null`）。
  - **`remove(key, { ifRevision? })` を足した**（`{ revision: "0" }`。無いものを消しても成功）。自分で `UiSettingsProvider` を実装しているなら、このメソッドも要る（型で落ちる）。
  - **送られなかった `set` を見分けられる**（#707 の直列化との関係）: 送信中に同じキーへ続けて無条件の `set` を呼ぶと、間の値は今までどおり送られないが、その `set` は**「成功」ではなく `{ revision: null, superseded: true }`** で resolve する（今までは区別なく resolve していた）。`revision` が `null` なので、そのまま `ifRevision` に渡すと型で落ちる。**条件付きの書き込み（`ifRevision` つきの `set` / `remove`）は置き換えられない**: 受け付けた順に必ず送り、サーバーの答え（revision か `conflict`）だけで決着する。条件付きの書き込みは、待っている無条件の `set` を置き換えもしない。`remove` も置き換えられない（無条件の `remove` は、直前で待っている無条件の `set` を置き換える）。セッションが替わって捨てた書き込みは、今までどおり `unauthorized` で reject。
  - **`updateUiSetting(provider, key, apply)` を足した**: 読む → `apply(今の値)` → 条件付きで書く → `conflict` なら返ってきた今の値に当て直す（既定で 5 回まで。`maxAttempts`）。別のタブの変更を黙って上書きしない書き方の置き換え先。**`apply` は冪等であること**（同じ変更を 2 回当てても結果が同じ。キーの上書き・集合への追加など）: 応答だけが失われた書き込みは**同じ PUT を送り直さず**読み直し、値が送ったものと同じなら成功（以後は読み直した revision）、違えば今の値に `apply` を当て直すので、自分の変更が既に入った値にもう一度当たることがある。冪等にできない変更（1 増やす・末尾へ足す）は、値の中に操作の id を持って重複を落とす。`apply` が渡された値をそのまま返したら書かない。**1 回の更新は、始めたときのセッションのもの**: 読み取り・書き込み・読み直しのどれを待っている間でも、セッションが替わったら（ログアウト・別のアカウント）`unauthorized` で止まり、前のアカウントで読んだ値を次のアカウントの設定に当てない（`"0"` = 「まだ無い」はどのアカウントでも同じ revision なので、条件だけでは止まらない）。この判定のために、`UiSettingsProvider` に省略可のメソッド `sessionGuard?(): () => boolean` を足した（同梱の Tauri・HTTP の実装が持つ。自前の実装は、セッションを持つなら実装する）。
  - **同梱の実装**: `createHttpUiSettings` は `PUT` の本文に `ifRevision` を入れ、`DELETE /api/ui-settings/{key}?ifRevision=` を送る。`createTauriUiSettings` は `ui_settings_set` に `ifRevision` を渡し、`ui_settings_delete` を呼ぶ。どちらも新しい応答の形（`{ value, revision }` / `{ revision }`）でなければ `other` のエラーにする（v8 より前のサーバー・コマンドとは組めない）。`createHttpUiSettings` の通信の失敗は `isNetworkError` で見分けられるようになった（`networkFailure: 'network'`。本文は今までどおり `other`）。`createLocalUiSettings` は、値を今までどおり `banto.ui.<key>` にそのまま置き、revision を隣の `banto.ui-rev.<key>` に持つ（値を直に書き換えた場合は、次の読み取りで新しい revision になる）。**書き込み（`set`・`remove`）は Web Locks API（`navigator.locks`）のロックの下で行う**（localStorage には「比べてから書く」が無く、タブをまたぐと判定と書き込みの間に別のタブが書けるため）。そのため、書き込みが localStorage に入るのは `set` を呼んだ同期の間ではなく、少し後になる（`set` の Promise を待てば入っている）。**Web Locks API の無い環境**（secure context でないページ・古いブラウザー）では、条件付きの書き込みは同じ文書の中の書き込みに対してだけ確かで、**タブをまたいだ上書きの防止には使えない**（`locks` オプションで差し替え・`null` で無効にできる）。ロックの仕組みはあるのに取れなかったとき（sandbox の iframe など）は、ロックを迂回して書かず、`storage` のエラーで断る（何も書かない）。
  - **`createSavedSetting` は今までどおり無条件に書く**（revision は使わない。再送・`merge`・`onSettled` は次の変更 C6）。
  - **テンプレート（B）**: `settings.svelte.ts`・`banto/locale.ts`・`banto/dockLayoutStore.svelte.ts` の読み取りが `.value` を取るようになった（書き込みは無条件のまま）。これらをコピーしている派生アプリは、その差分を取り込む（`dockLayoutStore.svelte.ts` は #791 の後半で消えたので、下の「dock の配置の保存を `@banto/dock-svelte` に移した」の載せ替えをする）。
- **dock-svelte: 消したパネルは既定の位置に出る。`dockSlot` を廃止（#782 PR5、破壊的・挙動の変更）。** ドックから隠した・閉じた pane（✕・`hidePanel` / `closePanel`・「表示」メニュー・帯の pane の ✕）を出し直すと、隠した場所ではなく**既定のレイアウトでの位置**に出る（既定の木の並びでいちばん近い、今ドックにある兄弟の隣 → 既定の側の外周 → 浮動）。幅は隠す直前の比率 1 つだけを覚える。浮かせた pane の「元の場所に戻す」と、端の帯からの戻しは今までどおり元の場所。派生アプリが直す所:
  - **`DockHost` を直に使うアプリは `dock.defaultLayout = <既定の DockLayout>` を入れる**（`createDockState` の直後。読むのは `docked` だけ、保存されないのでマウントのたびに入れる。既定の木の分割・タブの組の id は重ならない固定の値に）。入れないと、ドックから隠した pane は浮動で開く。`ThreePaneDock` は自分で入れるので何もしなくてよい（左右を開くと必ず中央の隣に出る。初期が `hidden` / `floating` の追加パネルは、ドックへ入れてから隠しても浮動で開く）。
  - 型 `FloatingWindow` から `dockSlot` が消え、`dockShare?: number`（ドックから隠した印と、隠す直前の比率）が増えた。`dockSlot` を読み書きしているコード・試験の fixture は直す。保存済みの layout の `dockSlot` は読まずに捨てる（layout は読める。その pane は浮動で開く）。データの移行は無い。
  - `dock.panels[].placement` の `'docked'` は「ドックにある、または隠れていて既定の位置がある」になった。`DockState.savedLayout()` は `layout` そのものを返す（`dockSlot` の `share` の補正が無くなった）。`reconcileThreePaneLayout` は隠れたパネルの `share` を直さない（持たない）。`DockState.shownTree(id)`（`show` がドックへ出すときの木）と `placeAtDefault` / `dockShareOf` / `hasDefaultPlace` を公開。
  - 既定の配置から隠しただけなら、どの順で出し直しても既定と同じ形になる（比率まで戻るのは隠した逆の順のとき）。pane を動かした後は、出し直す順で形が変わることがある。
  - 隠れた pane は場所を持たないが、浮かせた pane の「元の場所」は既定の兄弟として数える（#782 PR6）: `row[a, b, c]` で b を隠し、a を浮かせ、b を出すと、b は a の元の場所の隣（既定と同じ後ろ側）に入り、a を元の場所へ戻すと `row[a, b, c]`。
  - 見た目の基準画像・E2E で「閉じて開くと元の場所に戻る」を見ているアプリは確かめ直す。
- **dock-svelte: 浮かせた pane の「元の場所」と、pane の移動・ドロップ・仕切りのドラッグを、内部の影の木の上で行う（#782 PR6、挙動の変更。#780・#845）。** 派生アプリのコードを直す所は無い（公開 API・保存形式は変えていない）。変わるのは結果:
  - **「元の場所に戻す」（`movePanel(id, { back: true })`・`dock.dockAtSlot(id, dock.homeSlot(id))`）は、浮かせた時の分割・タブの組へ、その時の比率で戻る。** 浮かせている間にほかの pane を動かす・隠す・浮かせるをはさんでも、何枚かを戻す順を変えても同じ形・同じ比率になる（前は、隣の pane を動かした後に戻す順で形が変わる・比率がずれる・「元の場所に戻す」が出なくなることがあった）。5% 未満の比率を 5% に切り上げることもしない。
  - **浮かせた pane が居る間の移動・ドロップは、その pane の元の場所を残して組む。** たとえば `column[row[a, b, c], d, e]` で a・b・e を浮かせ、c を d の右へ動かすと、a・b・e をどの順で戻しても `column[row[a, b], row[d, c], e]`（c は d の隣のまま。#780 で決めた形。前は戻す順で変わった）。外周へ動かした pane は、ほかの pane が戻った後も外周のまま（タブの組から外周へ出したときも）。浮かせた pane が 1 つも無いときの移動・ドロップの結果は今までと同じ。
  - 仕切りのドラッグは、見えている pane どうしの比だけを変え、浮かせた pane が戻ったときに取る比率は変えない。
  - ドックから隠す → 出し直すの間に、同じ分割から浮かせた pane があっても、出し直した pane は見えている pane の中で元の比率を取り、浮かせた pane が戻ると元の比率に戻る（浮かせる → 隠す → 出す → 戻す、の順のとき。順が入れ違うと比率は元どおりにならない）。
  - `DockState.droppedTree(panelId, targetId, region)` / `droppedAtEdgeTree(panelId, edge)`（ドロップ・外周への移動が作る木の予告。`shownTree` と同じ考え）を足した。純関数 `restoreDockSlot` / `restoreRegionSlot` に省略できる引数 `taken`（木の外で使われている id）、`placeAtDefault` に `away`（場所だけの pane）が増えた。
  - 見た目の基準画像・E2E で「浮かせて戻す」「浮かせたまま隣を動かす」を見ているアプリは確かめ直す。
- **dock-svelte: レイアウトを外から代入したときの「元の場所」の規則を変えた（#782 PR7、2026-11-23 オーナー決定。破壊的・挙動の変更）。** `dock.layout = ...`（`ThreePaneDock` の `panels` の変更・`saved` なしの `replaceLayout`・アプリ自身の代入）で木が変わったとき、浮かせた pane の「元の場所に戻す」は、代入が何を動かしたかを**推し量らない**（AvalonDock の PreviousContainer / PreviousContainerIndex と同じ考え方）:
  - **元いた分割・タブの組が、代入の後の木に同じ id で残っている** → その中の、元の位置（添字。子が減っていれば端）へ、その入れ物の中で持っていた比率で戻る。見えている pane は、残りを代入後の比で分ける。
  - **残っていない**（代入で畳まれた・作り直された） → **既定の位置**へ戻る（`dock.defaultLayout`。ドックから隠した pane の出し直しと同じ規則）。既定のレイアウトが無い・既定の位置が無いときは「元の場所に戻す」は出ない（浮動のまま）。
  - **代入をまたいだ比率の再現はしない。** 前は、代入で消えた・動いた pane の取り分を、浮かせた pane の比率に配り直していた（#741・#743。例: `row[a .2, b .3, c .5]` で b を浮かせ、代入で a を消すと b は `.375` で戻った）。今は、入れ物が残っていれば b は元の `.3` のまま戻り、入れ物が畳まれていれば既定の位置へ戻る。
  - 派生アプリで直す所: 浮かせた pane が居る間に `dock.layout = ...` や `panels` の変更をはさみ、その後の「元の場所に戻す」の位置・比率を E2E や基準画像で見ているなら確かめ直す。**分割・タブの組の id を代入のたびに振り直していると、元の場所は毎回「残っていない」扱いになる**（id はそのまま渡す）。`DockHost` を直に使うアプリで代入の後も戻したいなら `dock.defaultLayout` を入れる。
  - ドラッグ・浮かせる・閉じる・`dockExisting*`・端の帯・取り消したジェスチャーは今までどおり（内部の木の上で行うので、形も比率も保つ）。
- **dock-svelte: `dock.homeSlot(id)` の slot は「元の場所の名前」になり、中身は書き換わらない（#782 PR7、挙動の変更）。** 同じ浮動の間は同じオブジェクトを返す。浮かせた時点の場所を 1 回書いたもので、その後にほかの pane が動く・外れる・戻るで中身（`share`・`anchors` など）を書き換えない（前は `dock.layout` への代入のたびに `share` を直していた）。`dock.dockAtSlot(id, dock.homeSlot(id))`・`dock.restoredAt(id, dock.homeSlot(id))`・`movePanel(id, { back: true })` はそのまま使える（場所と比率は `DockState` の内部の木が持つ）。**`homeSlot` の slot を自分で純関数 `restoreDockSlot` に渡している・`share` を読んでいるコードは、`dock.restoredAt` / `dock.dockAtSlot` に替える。**
- **dock-svelte: 保存する配置の `version` を 4 だけにし、端の帯の `slot` を消した。帯から戻す比率が変わる（#782 PR8b、破壊的・挙動の変更）。** 派生アプリが直す所:
  - **保存済みの配置は読まれない。** `validateDockLayout` は `version: 4` だけを受け、1〜3 は `version` の issue で断る（`dock.hydrate(json)` は `false`、`createDockState(layout)` は空の配置、`reconcileThreePaneLayout` は `default`、`replaceLayout` は `'invalid'`）。データの移行は無い。利用者の配置は既定に戻る（保存の読み込みが失敗したら既定を出す、という今までの流れのまま）。
  - **コードに直書きした `version: 2`（と 3）を `version: 4` に替える。** `DockLayout['version']` の型は `4`。既定の配置・試験の fixture・e2e が `localStorage` へ入れる JSON が当たる（型が付いていれば `pnpm check` で止まる。JSON の文字列は止まらないので `rg "version: ?[23]"` で探す）。`dock.layout = { version: 2, .. }` の代入だけは今までどおり通る（setter が 4 に書く）が、型は通らない。
  - **`DockAutoHidden` から `slot` が消えた。** `autoHidden[]` は `{ node, edge, size? }`。fixture の `slot: { kind: 'root' }` は消す。`version: 4` の JSON に `slot` が残っていても読まずに捨てる。帯の区画の「戻る場所」は、配置の新しい欄 **`dockedWithAutoHidden`**（ドッキングの木に、帯の区画の pane を `away`・`band` の印の付いた葉として元の場所に入れた木。タブの組は組ごと・id ごと）に入る。`DockState` が代入のたびに書き、帯に場所のある区画が無ければ書かない。**自分で組み立てない・書き換えない。** 保存は今までどおり `dock.serialize()` / `layoutSnapshot()` / `onLayoutCommit` の値をそのまま置けばよい。
  - **読み込み**: `dock.hydrate`・`createDockState(saved)`・`replaceLayout(layout, { saved: true })`・`ThreePaneDock` の `saved` は `dockedWithAutoHidden` を読む。読むのは、その木から印の付いた葉を除くと `docked` と同じ形（pane・分割・タブの組の id と入れ子）になり、帯のタブの組の葉が木の中でも 1 つのタブの組にまとまっているときだけ。違えば（`docked` を手で書き換えた・`reconcileThreePaneLayout` が pane を足した / 落とした）**その欄だけ**を捨て、配置の残りは読む。`dock.layout = ...` の代入では読まない（その時点で `DockState` が持つ場所を使う）。
  - **帯から戻す比率が変わる。** ピンで戻した区画は、帯へ送ったときの分割・タブの組の、**その分割の中で持っていた取り分**へ戻る（浮かせた pane の「元の場所」と同じ規則）。前は「戻す時点で見えている兄弟に対する割合（slot の `size`）」で戻していたので、帯に居る間にほかの pane を出し入れすると比率がずれた。帯に居る間に仕切りをドラッグすると、見えている pane どうしの比だけが変わり、帯の区画の取り分は残る。帯に居る間に、浮かせた pane を戻す・隠した pane を出す順をどう変えても、全部戻せば同じ木になる。
  - **帯の区画の場所が無くなったとき**（外からの代入で元の分割・タブの組が消えた、`dockedWithAutoHidden` の無い・合わない配置を読んだ、`threePaneNarrowLayout` の帯）は、区画の pane を 1 枚ずつ**既定の位置**（`dock.defaultLayout`）へ入れ、既定の位置の無い pane はまとめて**帯の端**（`edge`。タブの組は id と選択中のタブを保つ）へ入れる。比率は入れた先で配り直す。前は slot の `anchors` から近い場所を推し量っていた。
  - **`dockShare`（隠す直前の比率）は、帯の区画を「居る」ものとして数える。** 帯に区画が居る間に同じ分割の pane を隠して出し直しても、帯の区画を戻したときに元の比率になる（浮かせた pane は今までどおり数えない）。`dockShare` の値を自分で読んでいるコードだけが当たる。
  - 見た目の基準画像・E2E で「帯へ送って戻す」の幅を見ているアプリは確かめ直す。公開の帯の API（`autoHideRegion`・`restoreAutoHidden`・`previewRestoreAutoHidden`・`isAutoHidden`・`dock.autoHidden`、`host.autoHidePanel` / `pinPanel`）の形は変えていない。
- **テンプレート・dock-svelte: dock の配置の保存を `@banto/dock-svelte` に移した。テンプレートの `src/lib/banto/dockLayoutStore.svelte.ts`（と `.test.ts`）・`routes/(app)/tree/workspace-dock/threePaneLayoutTarget.ts`（と `.test.ts`）は消えた（#791 の後半 = K4、破壊的。B. コピーしたテンプレート）。** 写して持っている派生アプリは、パッケージの `createDockLayoutStore`・`createThreePaneLayoutTarget` へ載せ替える（手順は [docs/upgrading.md](docs/upgrading.md) 4.2 節「dock の配置の保存をパッケージの口へ載せ替える」）。変わる所:
  - **import**: `#lib/banto/dockLayoutStore.svelte.js`・`./threePaneLayoutTarget.js` → `@banto/dock-svelte`。
  - **持ち主は渡す**: パッケージは admin-core を import しないので、`scope: currentSessionScope()`・`isCurrent: isCurrentSessionScope` を自分で渡す（前は既定で入っていた）。**渡さないと「持ち主なし」になり、localStorage の写しが利用者ごとに分かれない**（`storageKey` そのままのキーを読み書きする）。
  - **保存は `onLayoutCommit` から**: `store.changed(json)` と `store.reset()` は無くなり、`store.commit(layout, reason)` 1 つになった。`<DockHost onLayoutCommit={store.commit} />`・`<ThreePaneDock onLayoutCommit={store.commit} />` と渡す。`dock.serialize()` を `$effect` で読んで `changed` を呼ぶ形は消す。
  - **「既定に戻す」は dock の側で行う**: `DockHost` は `host.replaceLayout(既定, { saved: true, commit: 'reset' })`、`ThreePaneDock` は `resetLayout()`。どちらも `'reset'` が `commit` に届いて保存される（`threePaneLayoutTarget` の `withoutApplying` は消えた）。`DockHost` の場合、前は `dock.layout = 既定` の代入だったので `beforePanelChange` を通らなかったが、今は通る（表示から外れる pane に確認が出る）。
  - `store.scope` は無くなった。`storageKey` は省略できる（省くと localStorage の写しを持たない）。
- **テンプレート: ダッシュボードを 1 つの dock のウィジェット盤にした（#716 の W1・W2、[計画 §4.13](docs/design/downstream-requests-2026-11-plan.md)、見た目と保存が変わる）。** KPI の帯は固定のまま、その下の固定のカードの格子と「分析ワークスペース」の枠を無くし、チャート・一覧・メモを 1 つの `DockHost` に載せた。ダッシュボードのページをコピーして手を入れている派生アプリは、下を見て取り込むかを決める（取り込みは任意。取り込まなければ今までどおり動く）。
  - **保存した配置は既定へ戻る**: 保存キーが設定 `dock.dashboard` → `dashboard.widgets`、localStorage `banto.dock.dashboard:<owner>` → `banto.dashboard.widgets:<owner>` に変わった。旧いキーの値は読まず、変換もしない（消しもしない）。
  - **「レイアウトを既定に戻す」は保存した値を消す**（`createDockLayoutStore` の `reset: 'remove'`）。作者があとから既定の配置を変えると、戻した利用者にも届く。
  - **登録から消えた id を含む保存値は使わない**（`validate` が `null` を返し、既定の配置を出す。保存値は、利用者が次に配置を変えるか既定へ戻すまで残る）。ウィジェットの `id` は保存値に入るので、あとから変えない。
  - **ウィジェット = 登録 1 件 + 部品 1 ファイル**（W1）: `src/lib/banto/panels.ts`（`PANEL_DEFS`）と `src/lib/components/DashboardPanel.svelte`（id の分岐）は**無くなった**。代わりは `src/lib/banto/dashboardWidgets.ts`（`DASHBOARD_WIDGETS`・`findDashboardWidget`。行は文言の「キー」を `titleKey` に書く）と `src/lib/components/dashboard/`（`charts/*.svelte`・`MemoWidget.svelte`・`LowStockWidget.svelte`）。`PANEL_DEFS` や `DashboardPanel` を import している自分のコードは、登録と部品へ書き換える。部品の props は全部同じ（`data`・`height`。`DashboardWidgetProps`）で、items はページが 1 回だけ読む（`createDashboardData()`）。KPI の帯は `dashboardKpis.ts` と `DashboardKpiStrip.svelte`。
  - **既定の配置・dock の高さ・保存キー**は `src/lib/banto/dashboardLayout.ts`（`DEFAULT_ROWS` を書き換える。高さは既定の配置の行数 × 300px = 3 行で 900px。前は 520px 固定）。既定は全部ドッキング（浮動の窓なし）。既定に無いウィジェット（`spc`・`trend`）は「表示」メニューで足すと浮動の窓で出る。
  - **重複を無くした**: `月別更新件数`・`価格帯分布` は固定のカードと dock の両方にあったが、1 つずつになった。固定のカードにあった説明の 1 行（`dashboard.*Caption`）は無くなった。
  - **一覧のウィジェットの見本を足した**: `lowStock`（在庫の少ない商品の上位 20 件。`@banto/grid-svelte`。どのプリセットでも残る）。
  - **キオスク**（`settings.kiosk`）: 保存した配置をそのまま出し、組み替え・リサイズ・✕ はできない（`DockHost` の `arrange={false}`）。「表示」メニューも出さない。
  - **狭い幅**: ページの幅が 900px 以下のときは dock を出さず（IME の変換中と、メモを閉じる確認が開いている間は、終わるまで切り替えを待つ）、配置が表示しているウィジェットを登録の順に 1 列で積む（`DashboardWidgetStack.svelte`）。そこでは配置を変えられず、「表示」メニューも出ない。保存した配置は書き換えない。dock を外したプリセット（`scaffold` の `removeDock`）は、いつもこの表示になる（登録に残ったウィジェットを全部出す）。
  - **高さの渡し方を直した**: ウィジェットへ渡す `height` は「区画の中身の箱」の高さになった（`DashboardWidgetFrame.svelte` が測る。前は余白の分 8px 大きかった）。チャートは凡例（SVG の外）の高さを引いて描く（`dashboard/charts/ChartFit.svelte`）。凡例のあるチャートの下が切れていた不具合が直る。自分で足したチャートのウィジェットは `<ChartFit {height}>{#snippet children(chartHeight)}…{/snippet}</ChartFit>` で包む。
  - **消した文言キー**（ja・en）: `dashboard.monthlyTitle`・`dashboard.priceBucketTitle`・`dashboard.monthlyCaption`・`dashboard.categoryStockCaption`・`dashboard.stackedBarCaption`・`dashboard.priceBucketCaption`・`dashboard.scatterCaption`・`dashboard.workspaceHeading`・`dashboard.workspaceCaption`。足したキー: `panels.lowStock`・`dashboard.lowStockCategory`。`dashboard.aboutNote` の文を書き直した。
- **charts・theme（見た目の変化、#851）:** `MAX_CHART_SERIES` が 8 から 16 になり、9 本目以降の系列は「8 番の色に固定」から `--banto-chart-9`〜`16` の色に変わる（17 本目以降は 16 番に固定。折り返さない。`PieChart` の 9 切れ目以降と、`colorIndex` を渡していない `GanttChart` の 9 行目以降も同じ）。8 本以下のグラフは変わらない。`MAX_CHART_SERIES` を系列の数の上限として使っているコードは値が変わる。`seriesColorVar` の戻り値は、9〜16 番では `var(--banto-chart-N, var(--banto-chart-8))`（fallback 付き）になるので、文字列を比べたり解析したりしているコードは直す。`--banto-chart-1〜8` を自分のテーマで上書きしているアプリは 9〜16 も定義する（無いスロットは 8 番の色で描かれる。banto の CSS も読んでいれば banto の既定の 9〜16 になる）。9〜16 は 1〜8 より保証が弱い（正常色覚で 1〜16 のどの 2 つも OKLab 0.06 以上・面に 3:1 以上だけ。色覚シミュレーションと状態色との距離は保証しない）ので、9 本以上のグラフは凡例・線種・マーカーを併用する。
- **派生アプリのコードを grep して確かめる所（D1 の所見、[docs/upgrading.md](docs/upgrading.md) 4.2 節の「派生アプリ向けの確認と、足した口の使い方」）。** `status().initialized` / `is_initialized()` を入口・grant の条件にしていたアプリ（置き換え先は未確認のため断定しない。認証モード・管理者の有無で書けるかを自分で確かめる）、自作の模擬サーバーの `/api/ui-settings`・`/api/auth/status` の形（前者は `{ value, revision }`。後者は `initialized` を返さず、標準は `grants`、派生アプリ固有の項目は `AuthStatusExtras` で同じ JSON に残る）、`dock.layout` の自前の代入・配置の木を歩くコード（画面に出ているかだけなら `isOnScreen`）、`resetDemoToken` のようなトークンの置き直し（`storage: 'memory'` に替えられるが初めのトークンは渡せない）。
- **新しい DB では先に `banto-serve create-admin` をする。** 閲覧公開が off のヘッドレス起動（`banto-serve`）は、これをするまで待ち受けない。`create-admin` は、後から起動するのと同じ `BANTO_DB` を指して実行する。既知の旧基準（v7 側の migration の履歴）の DB は、書き換えずに起動を断る。移行はしない（互換不要、v8.0.0 は DB を作り直す）。migration の付け替えは新しい基準（C1）用で、派生アプリの既存の DB を流用する案内ではない。
- **items の新規作成の `file` 欄（F2、#714）:** `ResourceDetail` の `file` 欄は、`uploadWhile` を持つ添付のクライアント（テンプレートの `attachmentsClient.ts`）だけが送る。自前の `AttachmentsClient` を渡しているアプリは `uploadWhile` を足す。メソッド名だけでなくガードの位置も条件: ファイルを読み終えたあと、資格情報を取って送信を始める同じ同期の区間で `guard.canSend()` を確かめる（読む前の確認だけでは、途中のログアウト・アカウントの切り替えを拾えない）。始まった送信を取り消す機能ではない（`lib/resource/sessionUpload.ts`）。
- **自前の `Cargo.lock` を持つ消費側は `libsqlite3-sys` の解決版を確かめる（#805）。** 同梱 SQLite を 0.30.1 から 0.40.0 に上げた（RUSTSEC-2026-0459）。sqlx（`banto-storage`）経由で入るので、タグを上げて `cargo update` した `Cargo.lock` の `libsqlite3-sys` が 0.39 以上になっていることを確かめる（古い版が残ると、細工した `-wal` による未初期化メモリ漏れの修正が入らない）。`libsqlite3-sys` を自分の `Cargo.toml` で直接指定している消費側（例: `libsqlite3-sys = "0.37"`）は、`Cargo.lock` を更新するだけでは上がらない。直接指定の制約を 0.39 以上（banto と同じ 0.40）にそろえてからロックを更新し、SQLite 機能付きでビルドして確かめる（ネイティブの SQLite のリンクが 2 つにならないように）。`cargo audit` の除外を `RUSTSEC-2026-0459` で持っている派生アプリは外せる。
- **保守者向け（#811）:** 日付・時刻の文字列の決まりの原本は `packages/ui/src/datetime-core.ts`。forms・grid-svelte の写しは `pnpm sync:datetime-core` が書き、`pnpm check:datetime-core` が CI で見る（[docs/conventions.md](docs/conventions.md) §4）。

### Added

- **ui: 拡張カレンダー `DatePicker`・`DateRangePicker`（#910）。** 月を 2 つ並べるカレンダー（600px 以下の画面では 1 つ、`months` で 1 に固定もできる）。`DatePicker` は 1 日（入力欄・値・キーは `DateInput` と同じ）、`DateRangePicker` は期間で、開始日・終了日の 2 つの入力欄（名前・値の形は `DateRangeInput` と同じ。打って入れられる）と 1 つのカレンダーで、1 回目に押した日が開始、2 回目が終了（開始より前を押すと入れ替える。2 回目まではポインターを乗せた日・フォーカスの日までを仮に塗る。Enter で開始、もう一度 Enter で終了）。期間は `aria-selected`（グリッドは `aria-multiselectable`）。`UiMessages` に `dateRangePickerOpen`・`dateRangePickerChange`・`dateRangePickerDialog`・`dateRangePickerPickStart`・`dateRangePickerPickEnd` を足した（テンプレートの ja・en と `dateRangePickerMessages()` も）。内部は `MonthCalendar` に省略できる指定（並べる月の数・期間の塗り・ポインターの日）を足した `RangeCalendar` と、ダイアログの `PickerDialog`。シンプルな `DateInput`・`DateTimeInput`・`DateRangeInput` の挙動と見た目は変えない。`/ui-demo` の末尾に見本、README に使い分けの節。
- **ui: 日付のピッカーの月の表示・年の表示（#908、見た目が変わる）。** カレンダーの見出しを「年」と「月」のボタンに分け、月を押すとその年の 12 か月、年を押すと 12 年の格子へ上がり、選ぶと一段下へ戻る（Esc は一段戻る、日の表示では今までどおり閉じる）。`DateInput`・`DateTimeInput`・`DateRangeInput` の 3 つとも同じ。`UiMessages` に `datePickerChooseMonth`・`datePickerChooseYear`・`datePickerPrevYears`・`datePickerNextYears`・`datePickerYearRange` を足した（既定は日本語、テンプレートは ja・en の両方）。月・年の表示は内部の部品 `CalendarPeriodView` に分け、拡張カレンダー（#910）から使えるようにした。
- **`@banto/dock-svelte`: `ThreePaneDock` に左右の区画を px で保つ指定 `sideWidthUnit="px"` を足した（#892）。** 部品の幅が変わっても、中央を含む行（根、または列の下の一番外側の行）の中央以外の区画は px のまま、中央が伸び縮みする。中央は 320px を保ち、足りなければ左右を同じ割合で縮める（どれも 120px か自分の幅を下回らない）。利用者が仕切りを動かすとその px が新しい幅になり（取り消すと押した時の px へ今の幅で戻る。狭い表示への切り替えで取り消されたときも、広い表示へ戻るときに押した時の px で当てる）、片側を隠す・戻すとほかの区画は px のまま（戻した側は前の px、マウント時に隠れていた側は `leftWidth` / `rightWidth`）。狭い表示（900px 以下）の間は何も保たず、広い表示へ戻るときに当てる。幅の変化だけによる直しは `onLayoutCommit` に報告しない。px は画面に描かれる幅（仕切り・畳んだ区画の帯・端の帯を引いた残りで数える。片側を帯に畳んでも開いている側は px のまま）。保存形式は変えない（version 4 の比率のまま。復元・`resetLayout` のときは、その時の幅で比率から px を読む）。既定は `'share'`（今までどおり）。型 `ThreePaneSideWidthUnit` を `index.ts` から出した。あわせて、区画の比率が dock の最小（1 割）より小さいとき、仕切りを動かしても逆向きに 1 割まで跳ばないようにした（隣り合う 2 つの合計が 2 割に満たないときも、均等割りへ跳ばずに今の比率から動かす。`resizeSplit`。比率のままの使い方にも効く）。
- **tree-svelte:** `BantoTree` に 3 つの口を足した（足すだけ。#821）。`rowActions`（行の末尾のボタンなど。タブ位置を持つ行のボタンだけが Tab で届き、Escape で行に戻る）、`expansion` / `onExpandedChange`（展開を外から決める。`undefined` に戻すと木が持っていた展開に戻る）、`canDrop` / `onDropTargetChange`（木の形の検査を通った候補ごとにドロップの可否と理由を聞く。拒んだ行に `data-drop-denied`）。型 `TreeDropRequest`・`TreeDropVerdict`・`TreeDropHover` を公開。テンプレートの `/tree` に見本を足した。
- **ui: 座標で開く文脈メニュー（#889）。** `Menu` の `trigger` を省けるようにし、`openAt({ x, y })` で画面の座標に開く（`BantoTree.onContextMenu`・`BantoGrid.onRowContextMenu` の座標をそのまま渡す）。位置の補正・キーボード・`closeOpenMenus` と層の判定はトリガーのメニューと共通で、閉じるとフォーカスは開いた元の行・表へ戻る。あわせて、項目を選んだときのフォーカスの戻しを隠す前に行うようにした（項目から開いたモーダルが閉じたあと、トリガーへフォーカスが戻る）。テンプレートのユーザー一覧に行の右クリックのメニュー（編集・削除）、`/ui-demo` に戻り先の 3 通りの見本を足した。
- **テンプレート: ダッシュボードの期間フィルタの共有（#716 の W3、[計画 §4.13.10](docs/design/downstream-requests-2026-11-plan.md)、見た目が変わる）。** ダッシュボードの見出しに「期間」の操作（全期間・直近 30 日・直近 90 日・直近 12 か月。既定は全期間。`@banto/ui` の `SegmentedControl`）が増えた。ページが条件を 1 つ持ち（`DashboardFilter`、`src/lib/banto/dashboardPeriod.ts`）、`createDashboardData({ filter })` が読み込み済みの行を画面の側で絞る（読み直さない）。絞った行は KPI の帯と、登録に `usesPeriod: true` と書いたウィジェットへ渡り、ほか（メモ・トレンド）は読み込んだ行のまま（`dashboardDataFor`。期間を変えても描き直されない）。ウィジェットの props（`data`・`height`）は変わらない。**期間は保存しない**（再読み込みで全期間へ戻る。配置の保存値にも入らない）。切り離した窓へは届けない（全期間で描く）。見本は items の `updatedAt` で絞り、基準の日は「読み込んだ行の中でいちばん新しい `updatedAt`」（見本のデータは日付が固定なので、今日からは数えない。今日から数える書き換えは recipe）。charts を外したプリセットでは KPI の帯と一覧に効く。足した文言キー（ja・en）: `dashboard.periodLabel`・`periodAll`・`period30d`・`period90d`・`period12m`。手順は [docs/recipes/dashboard-widgets.md](docs/recipes/dashboard-widgets.md)（ウィジェットを足す・KPI を足す・期間を使う）。ダッシュボードのページをコピーして使っている派生アプリの取り込みは任意（[docs/upgrading.md](docs/upgrading.md) 4.2 節）。クロスフィルタとドリルダウンは #882（この版には入れない）。
- **dock-svelte:** 配置の保存の部品 `createDockLayoutStore` と、`ThreePaneDock` をそれに載せる `createThreePaneLayoutTarget` を公開した（#791 の後半 = K4。テンプレートから移した）。設定の provider は形だけで受ける（型 `DockLayoutSettings`: `get(key)` が `{ value }` を返す・`set(key, value)`、省略可の `remove(key)`・`sessionGuard()`。`@banto/admin-core` の `UiSettingsProvider`・`createLocalUiSettings()` がそのまま合う）。保存は `store.commit`（`onLayoutCommit` にそのまま渡す）で受け、500ms まとめて 1 回書く。`dispose()` で残りを flush する。オプション: `scope`・`isCurrent`（持ち主。省くと「キー 1 つ、持ち主なし」で動き、セッションが替わったかは provider の `sessionGuard()` があればそれで見る。部品を作った時点に加え、読み込みを始めた時点・書き込みを待たせた時点の provider からも取るので、`provider` を後から差し替えても効く）、`storageKey`（最初の描画に使う localStorage の写し。省くと持たない）、`reset: 'save' | 'remove'`（`'reset'` が届いたとき、既定を保存するか（既定）、provider の値と写しを消すか。provider に `remove` が無ければ既定を保存する）、`beforeBaseline`（既定の配置が基準になる直前に、アプリが配置を直す口。直した結果は利用者の変更として書かない）、`validate`・`debounceMs`・`storage`。書き込みは無条件（`ifRevision` を使わない。配置は、別のタブを含めて最後の操作が勝つ）で、1 つの部品の書き込みは前のものが終わってから次を送る（provider に順序の保証を求めない）。読み込みの答えを待つ間に届いた `'reset'` は、答えより優先する（古い配置に戻さず、reset の書き込み・削除を送る）。ページの後始末（`dispose`）の後に `DockHost` が unmount の報告をしてきたときは、その場で書く。型 `DockLayoutStore`・`DockLayoutStoreOptions`・`DockLayoutTarget`・`DockLayoutSettings`・`DockLayoutScope`・`ThreePaneLayoutTarget`・`ThreePaneLayoutApi`・`ThreePaneDockStateLike`、定数 `DOCK_LAYOUT_SAVE_DEBOUNCE_MS` を公開。
- **admin-core:** `createSavedSetting` に再送・`merge`・`onSettled` を足した（足すだけ。#786 の C6）。`retry`（既定は無効、`retry: {}` で計 3 回・間隔を延ばして再送。「一時的」は既定で `isNetworkError` だけ、`isTransient` で差し替え。待ちの間にセッションが替われば `unauthorized` で止める）、`merge(server, current)`（渡すと `ifRevision` つきの書き込みになり、`conflict` を統合して書き直す。最大 `MAX_CONFLICT_ATTEMPTS`）、`onSettled({ ok, value, error, attempts })`。型 `SavedSettingRetry`・`SavedSettingSettled` を公開。既定の挙動は変わらない。待ち行列の後続は受理したセッションに紐づき、セッションが替わった後の保存の成功・`load()` の結果は反映しない。
- **admin-core:** `createHttpAuthProvider` に `storage?: 'web' | 'memory'` を足した（足すだけ。#838）。既定の `'web'` は今までどおり（`sessionStorage`、Remember me のときは `localStorage`。送る本文も同じ）。`'memory'` はトークンを provider の中だけに持ち、`localStorage`・`sessionStorage` を読まず・書かず、`window` の `storage` イベントも購読しない（`storageKey` は使わない。再読み込みでログインし直す。タブ間で共有しない）。同じ文書の中の `credentialRevision()`・`onCredentialChanged`・書き込みの追い越しの防止（#260）は同じに働く。`'memory'` では `login()` に `remember: true` を渡してもエラーにせず、`POST /api/auth/login` へ送る本文を `remember: false` にする（通常の期限のセッションになる）。`'web'`・`'memory'` 以外の値は例外。同じオリジンに複数のアプリを置く配信（GitHub Pages のデモなど）で、アプリどうしのトークンのキーが重ならないようにするための口。Tauri の provider には対の口が無い（web storage にトークンを持たない）。
- **ui:** 狭い幅のシェルの状態を足した（足すだけ。#850）。`NARROW_QUERY`・`narrowViewport`（900px 以下を見るリアクティブな状態。admin-template の `src/lib/narrowViewport.svelte.ts` から移した）、ドロワーにするかを決める純関数 `resolveShellNav(layout, isNarrow, menubarInsufficient, { narrowSidebar? })`（`layout` は `'sidebar' | 'launcher' | 'menubar'`、`narrowSidebar` は `'drawer'`（既定）か `'column'`。launcher ではトグルを出さない）、状態 `createShellDrawer({ isDrawer })`（`open`・`toggle()`・`close()`。`isDrawer()` が偽に戻ったら閉じる。コンポーネントの初期化中に呼ぶ）を `@banto/ui` から出す。`LauncherBar` は同じ状態を使う（見た目・挙動は変わらない）。admin-template は載せ替えた。派生アプリが `#lib/narrowViewport.svelte.js` を import していたら `@banto/ui` に替える。
- **attachments:** `AttachmentsPanel` に任意の props `canSave?: () => boolean` を足した（足すだけの変更。#714）。ダウンロードの保存を始める直前に呼び、`false` なら保存せず object URL を解放する。テンプレートの `ItemAttachments` は、マウント時のセッションが生きているかを渡す。
- **template:** items の新規作成にファイル欄（`file` 型）を配線した（#714 の 4、F2。`Closes #714`）。選んだファイルは保存のあとで新しいレコードの添付へ上がり、上がらなかったものは編集画面に理由つきで引き継いで「再試行」できる（`ResourceDetail` が `uploadPendingFiles` を呼ぶ。引き継ぎは `lib/resource/pendingUploads.ts`）。既存レコードの編集は従来どおり添付パネル。添付を外すプリセットでは欄と import が `[scaffold:attachments]` の印で消える。
- **charts:** `@banto/charts/testing` を足す（#852）。jsdom に無い幅・`ResizeObserver` の差し替えを入れて戻す `installChartDom()` と、描画の待ち合わせ `flushChart()`。試験ランナーを import しない。charts 自身の DOM の試験を載せ替え、外部利用 fixture が Git 依存の経路でサブパスを読む試験を足した。README に vitest の設定と例。`installChartDom()` は入れている間の 2 回目の呼び出しを明示のエラーで断る（重ねると戻す順で差し替えが残るため）。足すだけ。
- **grid-svelte:** `BantoGrid` の `columns` を後から差し替えると、作り直さずに反映する（足すだけ。#890）。列幅・並び順・並べ替え・絞り込み・固定・非表示・グループ化・セルの選択・スクロールは保つ。列は `id` で突き合わせ、増えた列は定義の `width`・`hidden`・`pinned` から始まって定義の並びの位置に入り、消えた列の並べ替え・絞り込み・グループ化・固定・非表示は捨てる（幅だけ覚えていて、戻れば戻る。列でない項目の条件は残す。`hydrate` でも同じ）。並べ替え・絞り込みが落ちたら server モードでは `onParamsChange` を 1 回呼び（同じ更新の中の `state.setColumns` が何度でも最後の条件で 1 回）、条件が落ちたか条件をかけた列の定義が同じ `id` のまま変わって行の並びが変わったら、セルの選択は行の id で追う（追えなければ外す。`GridState.conditionsRevision` が進む）。開いている編集は、その列が編集不可になったか消えたら取り消す。`GridState.setColumns(columns)` と `GridState.columns`（定義のまま）を公開し、外から `state` を渡すときも `columns` の変化はその `state` に渡る。`{#key}` で `BantoGrid` を作り直して `editable` を切り替えている利用側は、`{#key}` を外して `columns` を差し替えるだけでよい。
- **forms:** `file` 型を足した（#714 の 4、[計画 §4.12](docs/design/downstream-requests-2026-11-plan.md) の F1）。ファイルはレコードの列にせず、フィールド定義の `file.client`（`list`・`upload`・`remove`。`@banto/attachments` の `AttachmentsClient` をそのまま渡せる構造的な型）だけを通す。forms は通信の契約を持たず、新しい mutating 操作も足さない。`BantoForm` の `fileParentId` があれば（編集）選んだらすぐアップロード・削除もすぐ、無ければ（新規）選んだファイルを値の中で保留し、作成の成功の後に `uploadPendingFiles(schema, store, id)` で順に送る（断られたファイルは理由つきで欄に残り、再試行できる）。`file` 型の値は送信値（`submitValues`・`submitValuesOf`）に入らない。保留がある間は `isDirty` が真。`required`・`accept`・`maxFileSize`・`maxFiles` は**画面だけ**の確認で、業務上の必須は保証しない（README）。1 つのフォームに `file` は 1 欄までで、2 欄目は `createFormStore` が例外を投げる。`FormDraft` は `file` 欄を受けない。`FormStore.messages`、`ValidationMessages` の `fileTooLarge`・`fileTypeNotAccepted`・`fileTooMany`、`FileField`・`FileFieldMessages`・`assertFormSchema` などを公開。ui-demo に見本。テンプレートの items への配線は次の PR（F2）。 消費側への注意: 公開の union `FieldType`（と grid-svelte の鏡 `SchemaFieldType`）に `'file'` が増えるので、網羅 switch をしている利用側は型エラーになる。`columnsFromSchema` は `file` 欄を列にしない。`ValidationMessages`・`FileFieldMessages` を自前の辞書で組んでいるアプリは、新しいキー（テンプレートの `validation.file*`・`fileField.*`）を足すと文言を差し替えられる（足さなければ日本語の既定）。
- **dock-svelte:** `DockState.isOnScreen(id)`（reactive）と `dock.panels[].onScreen` を足した。畳んだ区画の中・タブの裏・引き出していない帯の pane・タイトルバーへ畳んだ浮動・閉じた窓を偽にする。`isVisible` は「閉じていない」の意味のまま（doc を直しただけ、改名なし）。`DockPanelInfo` に `onScreen` が増える（#792）。 消費側への注意: `DockPanelInfo.onScreen` は必須の `boolean` なので、アプリ側で `DockPanelInfo` を自前で組み立てている箇所（テストのモックなど）は型エラーになる。`onScreen` を足す。また `dock.panels` は `flyoutPanel` の開閉でも作り直されるようになった（引き出した帯の pane の `onScreen` が変わるため。ほかの pane の行は値が同じでも参照が変わる）。
- **dock-svelte:** `DockHost` と `ThreePaneDock` に、保存してよい配置が確定したことを知らせる prop `onLayoutCommit` を足した（#791 の前半）。`DockHost` は `(layout, reason: 'user' | 'reset')`、`ThreePaneDock` は `(saved: ThreePaneSavedLayout, reason: 'user' | 'reset' | 'narrow-switch')`。確定点（操作の終わり、操作中でないときの変更の次の tick）で、保存する値が前回の通知・復元から変わっていたら 1 回呼ぶ。ドラッグの途中、拒否・`stale`、復元（`restoreLayout`、`commit` なしの `replaceLayout`）では呼ばない。`resetLayout` は `'reset'` で 1 回届き、消費側は保存を消すかを選べる。`DockHost.replaceLayout` の options に `commit`（通知する理由）と `applied`（配置を入れたのと同じステップで呼ぶ）を足した。同じ配置への `replaceLayout` が承認待ちの間に重なったとき、待っている 1 件を共有するのは `commit`・`saved` が同じで `applied`・`isCurrent` を渡していない呼び出しだけになった（違えば別々に聞き、適用されなかったほうは `stale`。`ThreePaneDock` の `resetLayout`・`restoreLayout` は後から頼んだほうが残る）。`onLayoutCommit`・`applied` が投げた例外は `reportError` で報告し、`onGestureEnd` と `replaceLayout` の完了は止めない。型 `DockLayoutCommitReason`・`ThreePaneLayoutCommitReason` を公開。あわせて `ThreePaneDock` は、狭い ⇄ 広いの切り替えと狭い表示での `resetLayout` / `restoreLayout` の控えを、配置を入れるのと同じステップで確定するようにした: フォーカスが枠の中にあるときに `layoutSnapshot()` が確定前の値（狭い表示の木）を返す瞬間が無くなる。テンプレートの `/tree/workspace-dock` の自動保存をこの口に載せ替えた（保存の部品のパッケージ化は後半）。
- **dock-svelte:** `DockHost.cancelGesture(): boolean` を足した。進行中の操作（ドラッグ・リサイズ・仕切りの移動）を取り消し、対象を元に戻す。取り消したら `true`、無ければ `false` で何も起こらない。`onGestureEnd` へは `'cancel'` と理由 `'api'` で届く。`arrange` を一瞬 `false` にする回り道が要らなくなる（#796）。

### Changed

- **ui: 日付のピッカーの見出しは一段ずつ広げる（#920、挙動と見た目の変更。消費側の API は変わらないので破壊的ではない）。** 日の表示の見出し「2026年11月」を 1 つのボタンにし、年・月のどちらを押してもその年の月の表示へ切り替える。年を変えるときは月の表示の見出し（年）から年の表示へ進む。Esc の戻り（年 → 月 → 日 → 閉じる）は変わらない。`DateInput`・`DateTimeInput`・`DateRangeInput`・`DatePicker`・`DateRangePicker` で同じ（2 か月並びはそれぞれの見出しがその月の年へ）。
- **ui（内部のリファクタ、#914）:** `DateInput`・`DateTimeInput`（と `DateInput` を使う `DateRangeInput`）のカレンダーのダイアログを、拡張の `DatePicker`・`DateRangePicker` と同じ内部の `PickerDialog` に寄せ、同じ処理の写しを無くした（開閉・位置・フォーカスの閉じ込め・Esc の一本道・外の押下で閉じる）。`PickerDialog` に省略できる指定 `onPanelKeydown`・`focusable`・`onclose` を足した。公開 API・挙動・見た目は変えない。
- **dock-svelte（挙動の変更）:** ドック中の区画の畳み（`collapsed`）の印を、すべて影の木 S で持つようにした（#782 PR8d、2026-11-23 オーナー決定の 7）。split の中で見えている子が 1 つだけの区画（ほかは浮かせた pane・端の帯の「元の場所」）を畳んだ印は、これまで `layout.docked` だけが持ち、`DockState` が手ごとに引き継いでいた（`#shows`）。今は S のその区画に載り、`layout.docked` の印はいつも S の射影と同じになる。公開の口・型・保存形式（`version: 4`。`dockedWithAutoHidden` の木がその印を持つようになるだけで、印の無い木も今までどおり読める）は変わらない。内部の `withoutLoneFlags` と、`readBandTree`・追従での 2 度目の照合は消えた。挙動の差は 1 点: その「見えている子が 1 つだけ」の区画がタブの組で、畳んだまま中のタブを 1 枚ほかへ移すと、残った 1 枚は畳んだままになる（これまではこの場合だけ展開していた。兄弟が見えている組では元から畳んだまま）。試験ファイル `slot-properties.test.ts`・`slot-free-id.test.ts` は `place-properties.test.ts`・`place-free-id.test.ts` に改名した。
- **dock-svelte（破壊的）:** slot の公開の口を削除した（#782 PR8c、2026-11-23 オーナー決定の 2・8・9）。消したもの: `DockState.homeSlot(id)`・`dockAtSlot(id, slot, makeId?)`・`restoredAt(id, slot, makeId?)`、純関数 `captureDockSlot` / `restoreDockSlot` / `captureRegionSlot` / `restoreRegionSlot`（`core/slot.ts`）、型 `DockSlot`。浮かせた pane を戻すのは PR8a で足した `hasHome(id)` / `dockBack(id, makeId?)` / `backTree(id, makeId?)`（と `movePanel(id, { back: true })`）だけになる。戻る場所は浮かせた時の影の木 S の墓石で、`homeSlot` 以外の slot（自分で `captureDockSlot` した slot）で戻す経路は無い。墓石が S に無いまま戻すときは、今までの「slot を木の上で当てはめる」代わりに既定の位置へ出す（既定も無ければ戻れず `backTree(id) === null`）。内部では S と slot を行き来する `deflateShadow` / `inflateShadow`・`core/layoutVersion.ts` も消した（保存形式は PR8b から `version: 4` だけで、変わらない）。テンプレート・e2e・下流（banto-industrial・temp-scada）に使用は無い。移行は `docs/upgrading.md` の「`@banto/dock-svelte`: `dock.homeSlot(id)`」の項。
- **dock-svelte（破壊的・挙動の変更）:** 端の帯（オートハイド）の区画を影の木 S に載せ、保存形式を `version: 4` にした（#782 PR8b、2026-11-23 オーナー決定の 3〜6）。帯へ送った区画は S に残る（`ShadowPanelNode` の `band?: true`。`away` の墓石にもう 1 つ印を付けるだけで、S の関数は墓石として同じに扱う。タブの組は組ごと・id も S が持つ）。`autoHideRegion`（`markInBand`）・`restoreAutoHidden` / `previewRestoreAutoHidden`（`markPresent`。場所が無ければ `placeInShadowAtDefault` → `dockRegionAtShadowEdge`）・帯の pane の `dismiss`（`removeFromShadow`）は S の上の 1 手になり、追従は `same`（前は毎回 `rebuilt`）。保存は、S から浮動の墓石を除いた木を `DockLayout.dockedWithAutoHidden` に書く（新しい `core/bandTree.ts` の `bandTreeOf` / `readBandTree`。setter が代入のたびに S から書き直すので、S を追従させてから `layout` を入れる順に変えた）。`validateDockLayout` は `version: 4` だけを受け、`dockedWithAutoHidden` は形の検査と「射影が `docked` と同じ形か」（`writeShadowView`）を通ったときだけ返す（見えている子の比率・タイトル・選択中のタブ・`collapsed` は `docked` を正として木へ書き写す）。帯のタブの組が S に居る間、その id は「木の外で使われている id」から外す（`#taken`。組は id を保って戻る）。帯の組に、帯のものでない pane が 2 枚見えて組として木に出るときは、木の組が id を保ち、**帯の側の id を `<id>:band` に替える**（setter の `#withBandIdsApart`。配置は同じ id を 2 度持てない。木の組の id を替えると、全部戻した後の組の id が戻す順で変わるため）。削ったもの: `#followShadow` の帯の枝（`deflateShadow` → `inflateShadow` の組み直し）・`#placeSaid`・`#placeOf`・`withSharesOf`・setter の `banded`・`core/autohide.ts` の `restoreAutoHiddenInLayout`・`core/validate.ts` の `isDockSlot` / `isDockSlotConsistent`（参照が無くなった）・v1 の移行。`core/layoutVersion.ts` は `withLayoutVersion`（4 を書く）と `slotDepth` だけになった。`inflateShadow`・`deflateShadow`・`core/slot.ts`・`homeSlot` / `dockAtSlot` / `restoredAt` は PR8c まで残す。既知の失敗 5 件（`slot-properties.test.ts` の帯の 4 件・`shadow-rebuild.test.ts` の 1 件、Issue 本文の既知の失敗 5）は `it` になった。試験: `tests/band-shadow.test.ts`（帯と浮動をどの順で戻しても元の木・2 つの帯の戻す順の可換性・`serialize` → `hydrate` をどこで挟んでも同じ場所へ戻る・pane を失わない / 二重にしない・場所が無いときの既定 → 端・`readBandTree` の検査・旧 `version` が既定へ戻る）、`shadow-parallel.test.ts` の `notFollowing`（毎手、帯の墓石と保存の木が S と合うこと）。
- **dock-svelte（破壊的・挙動の変更）:** slot の `share` の補正と旧実装との比較の試験を削り、外からの代入をまたぐ「元の場所」を「元いた入れ物が残っていればその中の元の位置、無ければ既定の位置」にした（#782 PR7、2026-11-23 オーナー決定）。`DockState` の setter が代入のたびに、前後の木の差分から浮かせた pane の slot の `share` を直していた補正（`#withoutGoneShares` / `#withoutLeftShares` / `#pendingSlots` / `#moved` / `#assignMoved`）と、`core/slot.ts` の `slotWithoutShares` / `slotsWithoutLeft`（公開していない）を消した。代入が何を動かしたかの推定は持たない。影の木 S の上で作らない変化（外からの代入、丸ごとの置き換え、`homeSlot` 以外の slot を渡した `dockAtSlot`）では、新しい純関数 `regraftShadow`（`core/shadow.ts`）が、代入の後の木に、前の S の墓石を「元いた入れ物（id・種類・向きが同じ）の、元の添字（範囲外なら端）」へ、その入れ物の中で持っていた比率で入れ直す。見えている子が 1 つだけで畳まれて見えていた入れ物は、その子（id）が木に残っていれば、同じ id でその子の周りに作り直す。どちらでもなければ S に場所を持たず、「元の場所に戻す」は既定の位置（`placeInShadowAtDefault`）に出す。端の帯への出し入れは、その領域の隣の場所（領域を囲む入れ物の中の場所と、領域の pane を名指す場所）だけを S 自身が言う場所から組み直し、ほかの場所は今の S のまま保つ（`deflateShadow` → `inflateShadow`。帯がある間は、隣の名前を S が全員を持っていた最後の時点から、比率を今の S から取る。帯を S に載せる PR8 まで）。取り消したジェスチャーが layout を元へ戻すときは、その layout を控えた時の S をそのまま採り、`homeSlot` も戻す（その時に浮いていた pane は、途中でドッキングし直されていても「元の場所に戻す」が効く。何もドッキングされていない layout でも同じ）。`homeSlot(id)` の slot は S が書いた場所の名前で、書き換えない。`ThreePaneDock` の内部の `fitThreePaneLayout`（`reconcileThreePaneLayout` と同じ中身になっていた）を消した。試験: 旧実装の複製 `tests/fixtures/slot-main.ts`・`shadow-slot.ts` と、それと並べる総当たり `panel-visibility-exhaustive-shadow.test.ts` を削除。`split-sizes.test.ts` は、slot の `share` を見る試験を S が持つ場所と比率を見る形に直し、代入をまたぐ比率の再現（#743 の代入の件、12 件）を削った。`shadow-rebuild.test.ts`（新規、34 件と既知の失敗 1 件）: 入れ物が残る・無い・畳まれていた入れ物・レビューで見つかった 5 つの形・取り消したジェスチャー・`regraftShadow` の単体。`slot-properties.test.ts` に性質 3 件（生成に「代入で pane を消す・動かす」と帯を足した: 浮かせた pane は全員ドックへ戻り比率は健全 / 元いた入れ物が残っていればその中へ戻る / 帯をはさんでも pane を失わず layout は読み直せる）。端の帯（`autoHidden[].slot`）・`core/slot.ts` の残り・保存形式は変えていない（PR8）。
- **dock-svelte（挙動の変更）:** 浮かせた pane の「元の場所」・移動・ドロップ・仕切りのドラッグ・既定の位置を、影の木 S の上で行うようにした（#782 PR6。#780・#845 を閉じる）。`DockState` の `undockPanel`（墓石の印）・`dockAtSlot` / `restoredAt`（`homeSlot` を渡されたら墓石へ戻す）・`dockExisting` / `dockPanel` / `ensurePanel`（`dockIntoShadow`）・`dockExistingAtEdge` / `dockPanelAtEdge`（`dockAtShadowEdge`）・`resizeSplit`（`resizeShadowSplit`）・`dismiss`（`removeFromShadow`）・`show`（`placeInShadowAtDefault`: `core/defaultPlace.ts` を S の上で引く。墓石は「居る兄弟」）が S の上で結果を作り、`layout.docked` にはその射影を入れる。これらの手順で S が組み直されること（`rebuilt`）は無くなった。外からの代入でドッキング中の pane が消えたとき（`syncPanels` など）は、S からその pane を外すだけで墓石の場所を保つ（#743 の比例配分）。取り消した仕切りのドラッグ（`restoreSplitSizes`）は、分割の子が変わっていなければ、始めた時の S の比率（墓石の分も）を戻す。S が見えない所に持っている分割・タブの組の id を、その間に浮動 window や帯が使っていたら、その組がまた見えるようになる手順（元へ戻す・出し直す・ドロップ）で新しい id を振る。S が持てない帯の印（S の分割の中で 1 つだけ見えている子の `collapsed`）は、その区画に触れない手順では見える木から引き継ぐ。slot のまま残るのは、帯（PR8）・丸ごとの置き換え・`homeSlot` 以外の slot を渡した `dockAtSlot`。`homeSlot` の中身（`DockSlot`）と setter の `share` の補正は、S を組み直すとき（帯・置き換え）のために残してある（PR7 / PR8 で `core/slot.ts` と一緒に消す）。ドラッグの事前の問い合わせ（押し出される pane への確認）は、新しい `DockState.droppedTree` / `droppedAtEdgeTree` を読む（実際のドロップと同じ計算）。試験: `slot-properties.test.ts` の浮動の `it.fails` 14 件と `split-sizes.test.ts` の #845 が通り、通常の試験にした（残る `it.fails` は帯の 4 件、PR8）。隠す・浮かせるを混ぜて戻す性質、S の上の既定の位置（`default-place.test.ts`）、どの手順も S の上の操作だけで済むこと・ドロップの予告と実際が同じこと（`shadow-parallel.test.ts`）を足した。
- **dock-svelte（修正）:** slot から分割・タブの組を作り直すとき、端の帯に入っている組や浮動 window と同じ id を使うことがあった（#782 PR6。タブの組から 1 枚を浮かせ、残りの 1 枚を組の外へ動かし、組を帯へしまってから「元の場所に戻す」と、帯の組と同じ id の組が木にもできる。その layout は `validateDockLayout` に断られ、保存しても読み込めない）。`core/slot.ts` の `freeId` と `inflateShadow` が、木の外で使われている id（`core/autohide.ts` の `idsOutOfDocked`）を避けるようにした。`tests/slot-free-id.test.ts`。
- **dock-svelte:** 浮かせた pane を「元の場所に戻す」口に、slot を受けない `DockState.hasHome(id)`・`dockBack(id, makeId?)`・`backTree(id, makeId?)` を足した（#782 PR8a、挙動の変更なし）。戻れるかは `hasHome` ではなく `backTree(id) !== null`（場所を失い既定も無いと、`hasHome` が true でも戻れない）。ドラッグの「元の場所」（`placeBack` / `canPlaceBack`）と試験はこちらへ載せ替えた（`homeSlot` 以外の slot を渡す試験は残す）。旧い `homeSlot` / `dockAtSlot` / `restoredAt` は PR8c で消す（それまで動く）。試験: `tests/home-api.test.ts`。
- **dock-svelte（破壊的・挙動の変更）:** ドックから隠した pane の出し直しを「覚えた元の場所（`dockSlot`）」から「既定のレイアウトでの位置」に変えた（#782 PR5、Issue #782 の 2026-11-22 の方針変更の 1〜5・7・9）。`DockState.defaultLayout`（保存しない任意の欄）と純関数 `core/defaultPlace.ts`（`placeAtDefault`）を足し、`dismiss` は戻り先を取らずに影の木からも外す（閉じた窓には `dockShare` = 隠す直前の比率だけ）。`show`・`showPlacement`・`showTabSwitch`・`DockHost.showPanel` の事前の問い合わせは同じ 1 つの計算（`DockState.shownTree`）を読む。`ThreePaneDock` は左右とも開いた形の既定を渡す。浮動からの「元の場所に戻す」（`undockPanel` / `dockAtSlot`）と帯からの戻しは slot のまま。`FloatingWindow.dockSlot` を型と保存から外した（`dockShare` は `0 <= n <= 1`。古い JSON の `dockSlot` は読まずに捨てる。layout の `version` は 2 | 3 のまま: 帯の `slot` が深いときだけ 3）。影の木の追従の中の例外は握りつぶさず `reportError` で報告する。テンプレートの `/dashboard` は既定の配置を `dock.defaultLayout` に入れる。試験: 戻す順の可換性などの性質（`slot-properties.test.ts` を書き直し、`default-place.test.ts` を新設）。hide × show の総当たり（`panel-visibility-exhaustive-*` の 6 本）と旧実装 `slot-main.ts` との比較を削った。消費側への注意は上の一覧。
- **`banto-server`・`banto-admin-services`・`@banto/admin-core`・テンプレート: 持ち主のキーを `accountId` から作る（破壊的。#790 の C3、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §1）。** (1) wire の `Identity` に `accountId`（`users.account_uid`）を足した: REST の `GET /api/auth/identity`、Tauri の `auth_identity` / `auth_resolve`。アカウントのセッションだけに載り、grant のセッションとログインなし（`local`）には載らない。`Identity.id` はログイン名のまま。(2) `sessionOwnerKey` のアカウントのキーを `account:${id}` から `acct:${accountId}` に変えた。`accountId` が無いアカウントは `null`（何とも一致しない。dev ビルドで 1 回だけ警告）。`local` と grant の kind は変わらない。(3) `SessionController` は、持ち主のキーが無い（`accountId` を載せていない）アカウントどうしでも、ログイン名が変われば `generation` を進める（切り替え前に始めた処理を、別の人のセッションで終わらせない。前は `account:<id>` の違いがこれを担っていた）。(4) 持ち主つきの記憶を使う所（`listViewState`、テンプレートの `recentCommands`・`recentRecords`・`dockLayoutStore`）は、どれも `SessionScope.owner` だけを見ているので、コードの変更は無い（キーの値が変わる）。テンプレートの demo の identity は `accountId: 'demo'`。試験: 同名で作り直したアカウント・別の DB の同じ `users.id`・`accountId` なしの単体、REST と Tauri の identity の形の一致、バックアップの復元をはさんで同じ `users.id`・同じ名前で作ったアカウントの `accountId` が違うことの回帰試験（実ファイルの SQLite）。
- **admin-template:** ロールの型 `'admin' | 'editor' | 'viewer'` を `#lib/permissions.ts` の `Role` に統一し、`usersAdmin.ts` の `Role` と `authAdmin.ts` の `AuthDisabledRole` を無くした（#819。挙動の変更なし）
- **theme（見た目の変化）:** 先頭 4 系列（`--banto-chart-1`〜`-4`）と状態色（`--banto-warning`・`-danger`・`-success`）の色差の下限（OKLab 0.09、正常色覚）を試験にし、ダークの `--banto-chart-2` を `#f48815` → `#ed770e` に変えた（#795）。warning との距離が 0.052 → 0.092。ライトは通っていたので変えていない（最小 0.110）。消費側への注意: ダークのグラフの 2 本目の橙が少し暗く赤寄りになる。見た目の基準画像を持つアプリは撮り直す。5 番目以降の系列と、色覚シミュレーションでの状態色との距離は保証しない（状態色をグラフに描くときは破線・印・ラベルを併用する）。
- **theme・charts（見た目の変化）:** 系列色を 16 枠にした（#851、[計画 §4.14](docs/design/downstream-requests-2026-11-plan.md)）。`--banto-chart-9`〜`16` を足した（ライト `#a67c00` `#d81b60` `#3b82c4` `#5c940d` `#b5179e` `#343a40` `#c4472a` `#7d8794`、ダーク `#d9c23a` `#ff6fa5` `#7fb5f0` `#a6d44a` `#e87ce0` `#c9ced4` `#ff8a65` `#8a97a6`。banto-industrial の `--bi-chart-9〜16` の値のまま）。`@banto/charts` の `MAX_CHART_SERIES` を 16 にし、`seriesColorVar` は 9〜16 番を `var(--banto-chart-N, var(--banto-chart-8))` で返す（9〜16 を持たないテーマでは 8 番の色 = これまでと同じ見た目）。`inlineCssVarRefs`（SVG の書き出し）は fallback 付きの `var()` を解決する。1〜8 の値と検査は変えていない。`chart-palette.test.ts` に「1〜16 のどの 2 つも正常色覚で OKLab 0.06 以上」「9〜16 は面に 3:1 以上」を足した（実測の最小はライト 0.092・ダーク 0.076、面との比は 3.64:1・4.78:1）。色覚シミュレーションでの距離（最小 0.008）と状態色との距離は保証しない。値と実測は [visual-refresh-plan.md](docs/design/visual-refresh-plan.md) の付録 A.3a、使い方は `packages/charts/README.md`。
- **Node の基準を 24 から 26 に上げた（#837 を置き換える）。** `.nvmrc`・ルートの `engines.node`（`>=26`）・`@types/node`（`^26.0.0`。ルートと `fixtures/external-consumer`）・全 workflow の `node-version`・README / `docs/upgrading.md` / `docs/recipes/windows-setup.md` の前提表記を 26 にした。
- **dock-svelte・grid-svelte・theme:** primary の文字（DockedTree・DockWindow の選択・開閉、BantoGrid の一括選択・開閉記号、HeaderCell の並べ替え・絞り込み表示）を `--banto-primary-text` に移した。ダークでコントラストが上がる（#808）。`--banto-surface-muted`（`--banto-surface-subtle` と同値）を theme に足し、Tree の件数バッジが未定義の変数でなく定義済みの面を参照するようにした。消費側が `.disclosure`・`.sort-arrow` などの色を自前の CSS で上書きしていれば、そちらが優先される
- **基準の作り直し（破壊的。#790・#778・#786 の C1、ADR-0034）。** `users` に `kind`・`account_uid`（アカウントの作成時にサービス層が採番する 128 bit の乱数）を足し `password_hash` を NULL 可に、`audit_log` に `actor_id` を足した（`0003`・`0005` の書き換え、2 方言）。`0014_ui_settings.sql` が表 `ui_settings` と組み込みのユーザー `admin` の行を入れる。組み込みの行はログインの照合・件数・`has_admin`・最後の管理者のガードから外れ、更新・パスワードの設定・権限の付与・削除はサービス層が断る（ユーザー一覧だけが読み取り専用の 1 行として返す）。旧版の DB は起動時に明示のエラーで断り、リストアの候補は必須の表（`ui_settings` を追加）に加えて migration の履歴（版と checksum）を予約と適用の直前に確かめる。初回の seed の条件を「`settings` が空」から「seed 済みの印（`first_boot.seeded`）が無い」に直した。`pnpm verify:migrations` は、タグ `v7.11.0` と比べるときだけこの 4 ファイルの変更を許す。
- **`banto-admin-services`・`banto-server`・テンプレート: 監査の主体を認可時のスナップショットにし、組み込みの `admin` への帰属・予約名・起動時の検査を足した（破壊的。#807・#778 の C2、[ADR-0034](docs/adr/0034-owner-identity-builtin-admin.md) 決定 §2〜§4・§9）。** (1) ガード（REST の `require_auth`、Tauri の `require_role`）が、通したセッションから監査の主体 `AuditActor`（`actor_username`・`actor_id`・`actor_role`・`actor_kind`）を 1 回だけ作り、成功の監査にも拒否の監査にも同じものを渡す。書き込みの後に bearer から引き直さないので、書き込みの間にセッションが終わっても監査に主体が残る（#793 の S2 からの持ち越し。`#[ignore]` で置いてあった再現の試験を有効にした）。(2) auth フローを含む `AuditEntry` の直組みを、共有の `record_as` / `record_write_as` / `record_denied_as` / `record_login_failed_as` に置き換えた（#807。REST と Tauri が同じ関数を通る）。(3) 誰に帰属させるかは `AuditActor::attribute` の 1 か所で決める。見るのは配線が付けた印だけ: `GrantSpec.audit_as_builtin_admin`（既定 off。`TokenRecord` → `AuthenticatedSession` の `#[serde(skip)]` の欄へ写す。wire には出ない）と、Tauri のログインなしのセッション。印つきは `actor_username = 'admin'`・`actor_id` = 組み込みの行の id（配線が起動時に `kind = 'builtin'` で 1 回引く）、`actor_role` はそのセッションの実際のロール。経路は `actor_kind`（`account` / `local` / `grant:<kind>`。wire は `actorKind`）に残す。監査ログの画面の詳細に「セッションの種類」を足した。(4) 予約名: `admin` はサービス層が自前で、grant の固定 id は配線が `UsersService::with_reserved_usernames(ReservedUsernames)` で渡し、アカウントの作成を大小無視で断る（`GrantRegistry::identity_ids` を足した）。(5) 起動時の検査 `UsersService::check_startup`（組み込みの行がちょうど 1 つ・予約名と同じ名前のアカウントが無い）を REST と Tauri の両方の配線が呼び（`admin_template_core::startup::check`）、当たれば名前と対処を書いたエラーで起動を止める。**同じ関数をリストアの候補にも掛ける**（`MigrationManifest::with_candidate_check`。予約のときと適用の直前。作業用のコピーに migration を当ててから検査し、断ったら元の DB は変わらない）。起動時の検査は、組み込みの行の名前（小文字の `admin`）とロール（`admin`）も確かめる。候補を**検査できなかった**とき（作業用のコピーを作れない・読めない）は候補の不正とは分け、予約のファイルも元の DB も残して次の起動で確かめ直す（`CandidateVerdict`）。(6) 組み込みの行への更新・削除・パスワードの設定の拒否を、500（`other`）から 403（`forbidden`）に変えた。(7) e2e の管理者名 `public`（smoke・公開閲覧）を `e2e-admin` に変えた（予約名になったため）。
- **CI: e2e の「長いエラーの折り返し・キー操作」（`grid-long-errors.spec.ts`）の不安定さを直した（#831）。** パネルでの `End` / `Home` を、前のキースクロールが終わる前に押すと落ちることがあったので、`PageDown`（#798）と同じく、押すのを poll の中に入れた。テストだけの変更で、`src/`・公開 API の変更なし。
- **`banto-server`: 書き込みを接続の切断から切り離して最後まで走らせる（#793、[ADR-0035](docs/adr/0035-detached-writes.md)）。** `BoundServer::serve`（`start` も）が router 全体に層を 1 つ掛け、POST・PUT・PATCH・DELETE の要求を別のタスクで走らせる。クライアントが応答を待たずに切れても、作成・セッションの失効・監査まで終わる（これまでは hyper が handler を途中で捨て、「アカウントは作られたのに監査が無い」が起きえた）。ログインも含み、除外の口は無い。冪等にはしない（切れたクライアントは結果を知らない。再送で二重に効く操作は、version や一意制約で守る）。handler の panic は接続の切断ではなく 500（`kind: other`、「状態を読み直してから、もう一度試してください」）になる。`RunningServer::stop()` は、まず新しい書き込みを 503 で断り、走っている書き込みを上限つき（10 秒、`DETACHED_WRITES_STOP_TIMEOUT`）で待ち、残っていれば `StopOutcome::WritesRemaining` を返す（成功にしない。残った書き込みは中断しない）。デスクトップの「LAN 設定の適用」は、書き込みが残っているときは求められた構成の listener を起動せず、露出の向きで分ける: 広げる・同等の変更（ポート、bind を広げる、閲覧公開を始める）は切り替えの失敗（保存せず、前の listener を戻す。`applyFailure.reason` は `writesRemaining`）、サーバーの無効化は保存して閉じたまま成功、狭める変更（閲覧公開の停止、bind を狭める）は保存して listener を閉じたままエラーで返す（`previous` は `leftClosed`。もう一度適用すると起動する）。書き込みが残っているときは、狭める変更が保存の失敗で終わっても前の listener を戻さない（`reason` は `saveFailed`、`previous` は `leftClosed` = 閉じたまま・保存されていない）。同時に走る書き込みは 256 件まで（`MAX_DETACHED_WRITES`）で、達している間の新しい書き込みは 503（受理済みは止めない）。この枠（`WriteBudget`）は listener の世代をまたいで共有でき、テンプレートのデスクトップは共有する（止めた listener に残った書き込みも枠に数える。自前で listener を入れ替える派生アプリは `RunningServer::write_budget()` を `BoundServer::with_write_budget()` へ渡す）。残った書き込みは監査の `detail.remainingWrites` に残る。向きの判定は `banto_server::restoring_previous_stays_within`。handler ごとの順序の点検は別の PR（S2）。消費側への注意: (1) **`RunningServer::stop()` の戻り値が `()` から `StopOutcome` になった**（`server.stop().await;` はそのまま通る。止めた後に別の listener を起動する呼び手は、結果を見ること）。(2) 派生アプリは `serve` を通るだけで全書き込みに掛かる。handler を自前で `tokio::spawn` して包んでいる所（banto-industrial の `run_detached`）は外せる（残しても害は無い）。(3) 切断で書き込みが止まることに頼っていた処理があれば、止まらなくなる。長い書き込みは切断の後も走り続ける。(4) `serverAdmin.ts` の `ServerApplyFailure` の `reason` に `'writesRemaining'`、`previous` に `'leftClosed'` が増えた（`leftClosed` で設定が保存されているのは、`reason` が `writesRemaining` のときだけ）。網羅の `switch` を書いている派生アプリは枝を足す。
- **`banto-server`: 書き込みは、本文を受け取ってから同時実行の枠を取る（#793、ADR-0035 §7。PR #829 のレビュー指摘の続き）。** 上の層は、書き込みの本文を先に受け取り（2 MiB まで = `BUFFERED_BODY_MAX_BYTES`。axum の本文の上限の既定と同じ）、届き終えてから 256 件の枠を取って handler を始める。ヘッダーだけ送って本文を止める接続（未認証でも開ける）が枠を占めて、正しい書き込みがすべて 503 になることを防ぐ。本文が 30 秒（`BODY_RECEIVE_LIMIT`。受信の全体）で届き終えなければ 408 で断る（handler が始まる前にだけ効く。始まった handler は止めない）。受け取り中の本文の合計は 64 MiB まで（`RECEIVING_BODIES_MAX_BYTES`。`WriteBudget::receiving_bytes()` で読める）で、入らない書き込みは 503。停止中・枠が埋まっているときは本文を待たずに断る。2 MiB を超える本文（バックアップのアップロード）は今までどおり handler に流し、その種の書き込みは同時に 16 件まで（`MAX_STREAMED_WRITES`。超えた分は 503）。消費側への注意: 2 MiB 以下の本文の書き込みは、認可で断られる要求でも本文が届き終えてから handler が走る。
- **`banto-server`・テンプレート: 書き込みの handler の順序（確定 → 失効 → 監査）を点検し、3 点を直した（#793 の S2、[ADR-0035](docs/adr/0035-detached-writes.md)、conventions §1）。** (1) 2 MiB を超える本文を受け付けるルート（`POST /api/backups/restore`・`POST /api/attachments`・`POST /api/items/import`）は、本文を受け取り終えた所でもう一度認可する（`banto_server::routes::recheck_role_at_least` を追加）。これまでは、ガードを通った後に本文を開いたままにし、アカウントが削除・降格された後で送り終えても、復元の予約・添付の保存・一括インポートができた。待ちの間にセッションが終わっていれば 401、ロールが足りなくなっていれば 403（`denied` の監査つき）で、何も書かない。この 3 つのルートでは、本文の大きさで分けず、ストリームでない小さい本文も統一して照合し直す（成功の監査は、照合し直したセッションの主体で書く）。本文の上限（`DefaultBodyLimit`）を上げるのは、この 3 つのルートだけにした: これまでルーター全体に掛かっていたので、`/api/items`（作成・更新・一括削除）・`DELETE /api/attachments/{id}`・`/api/backups` のほかのルートは、2 MiB を超える本文を 413 で断るようになる（正規の要求はこの大きさにならない）。あわせて `AuthState::authenticate`・`revalidate` は、アカウントの照合の後に、トークンの存在・期限・stamp を 1 つのロックの下で確定する: 照合の間にログアウト・期限切れ・失効したトークンは、その要求から未認証になる（これまでは、その 1 回だけ通りえた）。本人のパスワード変更で結び直されたトークンは、これまでどおり有効。(2) REST の `POST /api/auth/change-password` の監査の `entity_id` を、確定の後の読み直しではなく、認可したセッションの id から取る（変更の直後にアカウントが消える・DB が答えないと `entity_id` が空になった）。(3) Tauri の `backups_stage_restore` の監査の `entity_id` を、REST の `POST /api/backups/{fileName}/restore` と同じバックアップのファイル名にした（これまで `None`。conventions §1 の「両経路で同じ監査」）。点検で分かった残り: REST の `record_write` は書き込みの後に bearer から主体を引き直すので、書き込みの間にセッションが終わると監査の主体が空になる（C2 で、ガードのスナップショットを渡す形に直す。ADR-0034 §3）。消費側への注意: (a) 2 MiB を超える本文を受け付けるルート（`DefaultBodyLimit` を上げたルート。アップロード、一括インポート）を持つ派生アプリは、上限をそのルートの `MethodRouter` にだけ掛け（`post(handler).layer(DefaultBodyLimit::max(..))`）、本文を受け取った後に `recheck_role_at_least` を呼ぶ（権限のガードを使っている経路は、同じ位置で `AuthState::authenticate` と `session_permissions` を呼び直す）。(b) 監査の `restore_staged`（origin `tauri`）の `entityId` が `null` からファイル名に変わる。
- **`@banto/dock-svelte`: 影の木の純関数 `core/shadow.ts` を足した（#782 の PR2）。** 隠れた・浮かせたパネルの「元の場所」を、墓石つきの全体木 S で持つための型と操作（見える木への射影、隠す・戻すの印、取り除き、`dockExisting` / 外周への移動、リサイズの書き戻し）と、その単体テスト・性質テスト（`tests/shadow.test.ts`。シードと件数は固定）。まだどこからも使っておらず、`index.ts` からも出していない。挙動・公開 API・保存形式の変更なし。
- **`@banto/dock-svelte`（内部）: 影の木と保存の形（見える木 + `dockSlot`）を行き来する純関数 `deflateShadow` / `inflateShadow` を `core/shadow.ts` に足した（#782 の PR3）。** deflate は影の木 S から、見える木と墓石ごとの `DockSlot`（S の中の場所と取り分。今の `DockSlot` の形のまま）を作る。inflate は見える木と slot の集まりから S を組み直す（畳まれて消えた split・タブの組も ID ごと作り直す。場所が当てはまらないパネルは「場所なし」として返す）。単体テスト・性質テスト（往復で S が保たれる、どんな slot でも射影は見える木のまま、比率 0 の約束、ほかのパネルを隠す・戻すで slot が変わらない）と、旧実装（main の slot）との総当たりの比較（`tests/panel-visibility-exhaustive-shadow.test.ts`。既存の総当たりの道具を流用）を足した。今の `slot.ts` が書いた slot を読む境界は、今の復元に合わせてある（全部のタブが外に出た組の取り分は最後に渡した slot のもの、`neighborId` がいまある split・タブの組を指すなら目印が空でもその隣、split・タブの組の中の位置はいま見えている隣・目印が先で `index` は後、1 枚だけのタブの組は組のまま）。まだどこからも使っておらず、`index.ts` からも出していない。挙動・公開 API・保存形式の変更なし。
- **`@banto/dock-svelte`（内部）: `DockState` が影の木 S を配置の横に並べて持つようにした（#782 の PR4）。** `layout` への代入のたびに、S を同じ変化に追従させ、S の射影が `layout.docked` と同じになるように保つ（隠す・浮かせるは墓石の印、戻すは印を外す、ドッキングと外周への移動は S の上の同じ操作、リサイズ・タブの切り替えと並べ替え・帯の印・タイトルは見える木から S へ書き戻す（`writeShadowView`）。丸ごとの置き換え・帯への自動で隠す・S と結果が違う操作では、見える木と slot から S を組み直す）。S はまだ何にも読まれておらず、隠す・戻す・移動は今までどおり slot で決まる。テスト（`tests/shadow-parallel.test.ts`）で、どの手順の後も「S の射影 = `layout.docked`」と、隠す・浮かせる・戻すだけの手順と墓石の無い移動では S の上の操作だけで同じ木になることを確かめる。#845（列のパネルを全部浮かせて戻すと隣の比率が戻らない）を既知の失敗として `tests/split-sizes.test.ts` に固定した。挙動・公開 API・保存形式の変更なし。
- **dock-svelte（挙動の変化）:** `DockHost.replaceLayout`（`ThreePaneDock` の `resetLayout` / `restoreLayout` を含む）は、不正でない置き換えなら、`beforePanelChange` に聞く前に進行中の操作を自動で取り消す。消費側への注意: 操作中に `replaceLayout` / `resetLayout` を呼ぶと、操作は確定せず `onGestureEnd(kind, 'cancel', 'api')` で閉じる。置き換えが拒否（`refused`）・`stale` になっても、取り消した操作は戻らない。`invalid` のときは取り消さない。さらに、`replaceLayout` が処理中（`beforePanelChange` の承認待ちを含む）の間は新しい操作（ドラッグ・リサイズ・仕切り）が始まらず、置き換えの結果が返るまで続く（承認待ちの間に始めた操作の pointerup や Esc が新しい配置を上書きしないため。並行して複数あれば最後の 1 件が返るまで）（#796）。
- **ui:** `ToastHost` の success・error・warning の背景を、不透明な `--banto-surface-overlay` の上に tint を重ねる形にした。ダークの tint は半透明なので、下の画面が透けて通知が読みにくかった。theme のトークンは変えていない。`BantoGrid` の固定列（行・セルの状態色の層つき）は元から不透明で、`ConnectionBanner`・`UnsavedChangesNotice` は浮かぶ面でないので変更なし（#794、#808 の ToastHost の色の分）。
- **ci:** `visual-baselines.yml` を `visual.spec.ts` だけの再生成・確認にし、Rust のビルドをやめ、`commit` の既定を true にした。1 回の dispatch で済む（#798）。
- **ci:** e2e の visual を、画像を撮る spec だけの project `visual`（workers 2）と、残りの機能・axe の project `visual-ui`（並列 workers 4、`pnpm e2e:visual-ui`）に分け、CI の E2E (visual + axe-core) を速くした。撮る spec は `playwright.config.ts` の `SNAPSHOT_SPECS` に足す（#798）。
- E2E（#798）: `BANTO_E2E_SERVERS` に `smoke`（:8799）と `public-viewer`（:8798）を足し、CI の E2E ジョブの smoke・viewer-public の各 step で必要な banto-serve だけを立てる（使わない 2 本目を立てない）。smoke の固定 wait は、時間経過そのものを見る scenario 13b の 7 秒（「その後は何も起きない」の確認）と、同じ性質の 500ms・300ms を例外として残した。
- **ci:** `visual.spec.ts` のログインとダッシュボードの基準画像を、ほかの画面と同じ対角の 2 組（light-standard と dark-glass）にした。24 枚から 12 枚になり、visual の実行が短くなる（#798）。
- **CI: `@banto/dock-svelte` の総当たりテストを別ファイルに分け、深さを環境変数 `DOCK_EXHAUSTIVE` で切り替えるようにした（#798 PR-d）。** `panel-visibility.test.ts` の総当たり（隠す順 × 戻す順・手順の全列挙・乱数の手順）を `panel-visibility-exhaustive-*.test.ts` に移し（共有の道具は `tests/fixtures/`）、`DOCK_EXHAUSTIVE=1` のときだけ全部の深さ・件数で走る。未設定（手元の既定）は浅く、CI は dock-svelte を触る PR と main の push で全部、触らない PR は浅い既定（`ci.yml` の `changes` の出力 `dock`）。テストと CI だけの変更で、`src/`・公開 API・保存形式の変更なし。
- **`@banto/grid-svelte`: `BantoGrid` のインライン編集の状態遷移を `EditController`（`src/edit.svelte.ts`）に分けた（#822）。** 挙動と公開の口（`onCellEdit`・`onRangePaste`・`CellEdit`・列の `editable`）は変わらない。編集の開始・下書き・確定・保存中・失敗・取り消しと、フォーカスを取り戻してよいかの判定を DOM なしで試験できる形にし、遷移の単体試験（`tests/edit-controller.test.ts`）を足した。コントローラは列を持たず、呼び出しのたびに今の列を受け取る（`columns` を後から変える #890 の前段）。
- refactor(ui / forms / grid-svelte): 日付・時刻の文字列の決まり（正準形の判定・入力の解析・表示の形式・時刻の刻み）の 3 か所の手書きの複製を、1 つの原本（packages/ui/src/datetime-core.ts）とその生成した写し（forms・grid-svelte の datetime-core.ts）に置き換えた（#811。#813・#815 を含む）。パッケージ間の import は増やさない（conventions §4）。写しは scripts/sync-datetime-core.mjs が書き（pnpm sync:datetime-core）、原本と違えば CI が落とす（pnpm check:datetime-core）。挙動と各パッケージの index の export は変えない。
- refactor(ui): DateInput・TimeInput・DateTimeInput に複製されていた入力欄の文字と外からの値の同期（`ownText`・`mirroredValue`）を、小さな部品 `packages/ui/src/textMirror.svelte.ts`（`createTextMirror`）に統合した（#816）。挙動と index の export は変えない。

### Fixed

- **admin-template:** 自動ログインの有効化（`autologin_enable`）で、設定の保存に失敗したときキーリングに資格情報が残らないようにした。lock の下で設定を読んでからキーリングへ保存し、保存に失敗したら今書いた分を消す（消せなければその旨と手で消すアカウント名をエラーで返す）。別のアカウントへ切り替えたときは前のアカウントの資格情報も消す。大文字・小文字だけ違う名前への切り替えは、OS によってキーリングの同じ項目になるため、キーリングに書く前に全環境で拒否する（S2 の D）
- **security:** `libsqlite3-sys` を 0.30.1 から 0.40.0 に上げ、同梱 SQLite の細工した `-wal` による未初期化メモリ漏れ（RUSTSEC-2026-0459）を解消。`cargo audit` の除外を外した（#805）
- **ui・forms・grid-svelte:** `isOnTimeStep` を ui と共有の原本（`datetime-core.ts`）の一本にそろえた（#811 の確かめたい点 4）。ui 側だけ、step を指定して `HH:mm` でない時刻（`24:00`・`abc` など）を渡すと例外を投げていたのを、forms・grid と同じく `false` にした（step なしは従来どおり常に `true`）。原本は範囲外（`10:60` など）も `false`。
- **admin-template:** `banto-serve` が v8.0.0 より前の DB を拒否するとき、panic（終了コード 101）でなく「起動できません: …」の 1 行と終了コード 1 で止まるようにした。Tauri 側も同じ文言のメッセージと終了コード 1 で止める（起動時の検査 `startup::check` の拒否も同じ）（#918, Refs #757）
- **admin-services:** 起動時の検査が予約名と同じ名前のアカウントを見つけたときのエラーを、実際にできる手順に直した（起動しないのでアカウントを作り直せない）。grant の固定 id を先に変え、アカウントを作り直して（または削除して）から戻す。組み込みの `admin` と当たる場合は、DB の直接編集なのでバックアップから戻す案内にした（`Refs #778`）。
- **ui:** `DateInput`・`DateTimeInput` の入力欄の Enter と `closeOnEscape` で、IME の変換中（`isComposing`・`keyCode === 229`）の Enter（確定）・Escape（ピッカーを閉じる）を無視する。`DateRangeInput` は `DateInput` を使うので同じ。forms の `DraftDateField` に `DateInput` を注入した経路でも変換確定の Enter が確定扱いになる漏れを塞ぐ（#907）
- **forms:** `DraftDateField`・`DraftNumberField` の Enter と `ReferenceField` のキー操作（Enter・Escape・矢印）で、IME の変換確定の keydown（`isComposing` が false で `keyCode === 229` だけが立つ WebView）を無視する（#905）
- **tree-svelte:** `BantoTree` の名前変更の入力で、IME の変換中（`isComposing`・`keyCode === 229`）の Enter・Escape を無視する。変換の確定で名前変更が確定していた恐れを防ぐ（#891）。
- **ui:** `CommandPalettePanel` の検索欄の Enter と window 側の Escape、`TimeInput` の Enter（`keyCode === 229` の補助判定を追加）と `closeOnEscape` で、IME の変換中（`isComposing`・`keyCode === 229`）は無視する。変換の確定でコマンドが実行される・パレットやリストが閉じる恐れを防ぐ（#898）。
- **template:** items の添付パネル（`ItemAttachments`）のアップロードも、`ResourceDetail` の `file` 欄と同じセッションの確認（`uploadWhile` / `guardUpload`）を通すようにした（#714）。送信の途中でログアウトや別ユーザーへの切り替えが起きても、古いセッションの資格では送らない。

## [7.11.0] - 2026-11-22

**v7.11.0 — `pnpm banto add resource` による CRUD リソースの生成（#715 E-2）とテンプレートの `AppResources`・`rest::resources_router`、`@banto/grid-svelte` の行の右クリックの口 `onRowContextMenu`（#784）、`@banto/dock-svelte` の隠れたパネルを戻す位置・比率の修正（#743・#777・#781）と据え置き pane のスクロール位置の復元（#768）、`pnpm check` への `e2e/` の型検査の追加（#774）。** 版の種類: minor（新しい機能の追加が主）。`crates/*/src` の `pub` と `packages/*/src/index.ts` の export の削除・改名は無い（`v7.10.0` との差分で確認）。公開の union への種類の追加も無い。実行時に見た目や動きが変わるのは、グリッドの Tab で入った直後の矢印キー、dock の「元の場所」へ戻す配置・比率、据え置き pane のスクロール位置の 3 点（下の「消費側への注意」）で、いずれも直す方向の変更なので minor とする。migration なし。

消費側への注意（ソース互換・挙動。いずれも下の各項目に詳細）:

- 派生アプリのルート `package.json`（`pnpm check`）: ルートの `check` が `check:e2e`（`tsc -p e2e/tsconfig.json --noEmit`）も走らせるようになり、ルートの devDependencies に `@types/node`（`^24.0.0`）・`typescript`（`^6.0.0`）・`axe-core`（`^4.14.0`）が増えた（#774、[ADR-0032](docs/adr/0032-root-e2e-typecheck-devdeps.md)）。`e2e/` を持つ派生アプリがルートの `package.json` と `e2e/tsconfig.json` を取り込むときは、`check:e2e` と 3 つの devDependency を一緒に写す（型だけで実行時の影響は無い）。取り込まなければ今までどおり。
- 追加（`pnpm banto add resource`、#715）: ルートの `package.json` に `banto` スクリプト（`scripts/banto.mjs`）と `e2e:add-resource` が増えた。テンプレートに `AppResources`（`core/src/resources.rs`）と `rest::resources_router` が入り、`banto-serve` と `src-tauri` の `start_embedded_server` は `api_router` の隣に `resources_router` を merge し、`AppState` は `resources` を持つ。生成器は既存のファイルの `[banto:add-resource:<slot>]` のコメント（アンカー）の位置に追記し、1 つでも欠けていれば何も書かずに止まる。したがってテンプレートを取り込んで改造している派生アプリで生成器を使うなら、アンカーを含むファイルを写す。テンプレートの `core/src/lib.rs`・`core/src/resources.rs`・`core/src/rest/mod.rs`・`src-tauri/src/lib.rs`・`src/lib/banto/resources/index.ts` と、ルートの `scripts/verify-architecture.mjs`（`dual-path`・`tauri-read`・`rest-read` の 3 つ。v7.10.0 の検査スクリプトのままだと生成器はこの 3 つの欠落で止まる）。あわせて `src/lib/appPath.ts` の変更も写す。派生側でこれらのファイルを書き換えているなら、ファイルを上書きせず、アンカーの行を対応する箇所へ移す。使わないなら何も要らない（テンプレートのままでは `AppResources` は空で、挙動は変わらない）。
- 型（追加のみ・任意）: `@banto/grid-svelte` の `BantoGrid` に省略可能な prop `onRowContextMenu(row, { x, y })`（#784）。渡さなければ今までと同じ。
- 挙動（`@banto/grid-svelte`、`onRowContextMenu` を渡さないグリッドにも効く）: ポインター操作なしで Tab で入った（アクティブなセルがまだ無い）グリッドでは、矢印キー・Home・End・PageUp・PageDown の最初の 1 回が、見えている最初のデータ行の先頭列をアクティブにする（その 1 回は移動しない。以前は、一度セルをクリックするまでキーで何も起きなかった）。アクティブなセルが無い状態でキーを押しても何も起きないことを前提にしたテスト・利用側の処理がある場合は確かめる。
- 挙動（`@banto/dock-svelte`、隠れたパネルの「元の場所」）: (1) #781・#777 — 外周へ移した（`dockExistingAtEdge`）パネルは、隠れたパネルを戻す順・入れ子の深さによらず外周に残る。消えた split の子を外周へ移したとき、その隣に隠れていたパネルは、移したパネルの側ではなく split に残ったパネルの隣へ戻る（`row[a, b, c]` で `a` を隠し、`b` を下の外周へ移して `a` を戻すと `column[row[a, c], b]`。以前は `row[a, column[c, b]]`）。この配置を前提にしたテスト・保存した layout の期待値は更新する。(2) #743 — 同じ split のドッキング中のパネルが離れたとき、隠れたパネル・浮かせたパネルの元の場所の `share` からその分を除く（`row[extra .2, right .3, center .5]` で `right` を隠し、`extra` を外して `right` を戻すと、以前は 0.3 / 0.7、今は 0.375 / 0.625）。(3) #768 — 据え置き（`persistent`）の pane のスクロール位置（本体と中身の縦・横）は、組み替えとタブの切り替えのあとも戻る。タブの組では pane ごとに持ち、一度もスクロールしていない pane のタブを表にすると先頭になる（前に表にあったタブの位置は引き継がない）。いずれも公開 API・保存形式・`version` の変更は無く、利用側の変更は要らない。
- テンプレート（B）: 取り込むなら次のファイルを写す（`apps/admin-template/` 以下）。`src/lib/appPath.ts`（`resolve` の union の上限を避ける型の絞り込み。リソースを足してルートが 26 を超えると `pnpm check` が落ちる）、`src/lib/banto/resources/index.ts`、`core/src/lib.rs`・`core/src/resources.rs`・`core/src/rest/mod.rs`（`resources_router`）・`core/src/bin/banto-serve.rs`・`src-tauri/src/lib.rs`（`AppResources` の配線）。画面（`src/` の `.svelte`・`messages/`）の変更は無い。

### Added

- **`pnpm banto add resource <name>`: CRUD リソース 1 つ分の定型コードを Rust 側まで生成する（#715 E-2）。** 両方言のマイグレーション（番号は今の最大の次）、サービス、REST、Tauri コマンド、両経路の対称テスト（denied を含む）、監査の detail、ResourcePage の定義とルート 3 本、メッセージのキー（ja・en）、ナビの項目を書く。入力は JSON のフィールド定義（`--fields`。省くと必須の `name` だけ）で、`text`・`textarea`・`number`・`checkbox`・`date` の欄を作れる。版（`version` 列）による楽観ロックは既定で付く。**監査の detail に値が残るのは、定義で `audit: true` を付けた欄だけ**（既定は残さない。`detail.name` は `title: true` を付けた text の欄だけ）で、生成したテストが付けていない欄の値が出ないことを確かめる。フォームと Rust の検証は同じ意味にそろえてある（文字数は UTF-16 の単位、日付は実在日、整数は ±(2^53−1)）。PostgreSQL の識別子の上限（63 バイト）を超える名前、予約語、生成する名前どうしやテンプレートの既存の名前との重なりは、何も書く前に断る。生成物は普通のコードで、再生成・差分の適用はしない。既存のファイルへの追記は `[banto:add-resource:<slot>]` のコメントの位置に行い、1 つでも欠けていれば何も書かずに止まる。`pnpm scaffold` のどのプリセットの後でも使える。使い方は [docs/recipes/add-resource.md](docs/recipes/add-resource.md)「生成器で足す」。依存は足していない（Node の標準モジュールのみ）。生成→ビルドは CI（template-acceptance の `Generate resource → check`）が毎回確かめる: フィクスチャ（`scripts/fixtures/add-resource/orders.json`）で生成したコピーが `verify:architecture`・`pnpm check`・`cargo test`（core と src-tauri）を通り、そのまま Playwright（`pnpm e2e:add-resource`、`e2e/tests-add-resource/`）で、初回セットアップ → ナビから orders の一覧 → フォームで 1 件作成 → 一覧にその行、まで通る。
- **テンプレート: 生成したリソースのサービスを入れる `AppResources`（`core/src/resources.rs`）と `rest::resources_router`。** 新しいリソースが `rest::Services`・`AppState` と、その呼び出し側に欄を足さずに済むようにした。`banto-serve` と `src-tauri` の `start_embedded_server` は `api_router` の隣に `resources_router` を merge し、`AppState` は `resources` を持つ。テンプレートのままでは空で、挙動は変わらない。
- **`@banto/grid-svelte`: `BantoGrid` に行の右クリックの口 `onRowContextMenu(row, { x, y })` を足す（#784）。** `BantoTree` の `onContextMenu` と同じ扱いで、渡したときだけブラウザの既定のメニューを抑え、右クリックのほか `ContextMenu` キー・Shift+F10 でも呼ぶ（位置はアクティブなセルの左端・下端）。フォーカスはコールバックの前にクリックしたセルへ移り、行の選択は変えない。グループ見出し・読み込み中の行・セルの編集中は呼ばない。行はそのまま渡す（選択中の全行を対象にするかは呼び出し側）。編集中は、注入したエディタ全体（カレンダーのボタン・ポップオーバーも）の右クリックを素通しにする。あわせて、ポインター操作なしで Tab で入った（アクティブなセルがまだ無い）グリッドでは、矢印キー・Home・End・PageUp・PageDown（と、`onRowContextMenu` を渡したときの `ContextMenu` キー・Shift+F10）の最初の 1 回が、見えている最初のデータ行の先頭列をアクティブにする（その 1 回は移動しない）。`onRowContextMenu` を渡さないグリッドにも効く。

- **`e2e/` の TypeScript を `pnpm check` で型検査する。** ルートに `check:e2e`（`tsc -p e2e/tsconfig.json --noEmit`）を足して `check` から呼び、そのためにルートの devDependencies へ `@types/node`（`^24.0.0`）・`typescript`・`axe-core` を足した（[ADR-0032](docs/adr/0032-root-e2e-typecheck-devdeps.md)。型だけで実行時の影響なし）。`e2e/playwright.config.ts` の `selectWebServers` は型を明示した（挙動は同じ）。display プリセットの scaffold は、型検査で見つかった残骸（`e2e/demo` と、消した定数を参照する `selectWebServers` の対応表）を一緒に外すようにした。消費側への注意: 派生アプリのルート `package.json` にも `check:e2e` と上記 3 つの devDependency が入る。

- **`@banto/dock-svelte`: 隠れた・浮かせたパネルの「元の場所」の性質テストを足した（#782 の PR1）。** 生成した木（パネル 3〜7 枚、split 1〜3 段、タブの組）と操作列（隠す・浮かせる・`dockExisting`・`dockExistingAtEdge`・戻す・保存と読み込み）で、戻す順によらないこと・往復で元に戻ること・外周へ移したパネルが根の直下に残ること・比率の保存（#743・#739）・保存の往復を確かめる（`tests/slot-properties.test.ts`。シードと件数は固定）。そのために devDependencies へ `fast-check` を足した（[ADR-0033](docs/adr/0033-dock-svelte-fast-check-devdep.md)。テストだけで使い、公開物にも利用者のバンドルにも入らない）。いまの実装で成り立たない性質（#780 など）は「既知の失敗」として印を付けてある。実装（`src/`）の変更なし、公開 API・保存形式の変更なし。

### Fixed

- **`@banto/dock-svelte`: 外周へ移したパネルが、隠れたパネルを戻す順によっては内側の split に戻ってしまうのを直した（#777）。** `column[row[a, b, c], d, e]` で `a`・`b`・`e` を隠し、`c` を `dockExistingAtEdge` で外周へ移してから `e → a → b` の順に戻すと、`c` が外周ではなく column の中（`d` の隣）に入っていた。消えた row の最後の 1 つ（`c`）は、外側の split（column）の slot — `e` 自身の slot と、`a`・`b` の slot の `outer` — でも row の代わりの目印になっていて、#743 の修正は row の段の slot からしか名前を外していなかった。外周へ移したときは、外側の split の段からも外す（隣が `c` だった slot は、消えた row の id を隣に持つ）。どの順で戻しても `c` は外周のまま、`a`・`b` は 0.4 / 0.6。`dockExisting` で別の split やタブの組へ入れる場合は変えていない。公開 API の追加・削除なし、保存形式の変更なし、migration なし。
- **`@banto/dock-svelte`: 外周へ移したパネルが、入れ子の深い配置では、隠れたパネルを戻すと内側の split に戻ってしまうのを直した（#781）。** `row[column[row[a, b, c], d], e, f]` で `a`・`b`・`e`・`f` を隠し、`c` を `dockExistingAtEdge` で右の外周へ移してから全部を戻すと、戻す順によらず `row[row[column[row[a, b], d], c], e, f]` になり、`c` が外周ではなく内側に入っていた。#777 は「消えた split の最後の 1 つ」と、そのすぐ外側の split の段だけを見ていたが、さらに外側の split の slot（`e`・`f` の slot）は、`c` を「`c` が入っていた子（`d` が残っている column）のパネルの 1 つ」として目印に持っていて、戻すときに外周の新しい split ごと包んでいた。内側に消えた split が無い配置（`row[column[c, d], e, f]` で `e`・`f` を隠す）でも同じだった。外周へ移したパネルは元のどの split にも居ないので、どの段の split の slot からも名前を外す（残りの目印 — 上の例では `d` — が場所を示す）。どの順で戻しても `c` は外周のまま、残りは元の比率（`a`・`b` は 0.4 / 0.6）。**挙動の変更**: 消えた split の子を外周へ移したとき、その隣に隠れていたパネルは、移したパネルの側ではなく split に残ったパネルの隣へ戻る（`row[a, b, c]` で `a` を隠し、`b` を下の外周へ移して `a` を戻すと `column[row[a, c], b]`。これまでは `row[a, column[c, b]]` で、`b` が外周から外れていた）。`dockExisting` で別の split やタブの組へ入れる場合は変えていない。公開 API の追加・削除なし、保存形式の変更なし、migration なし。
- **`@banto/dock-svelte`: ドッキング中のパネルが、隠れたパネルと同じ split を離れると、隠れたパネルの `share` にその分が残り、戻したときの比率がずれるのを直した（#743）。** `row[extra .2, right .3, center .5]` で `right` を隠し、ドッキング中の `extra` を `ThreePaneDock` の `panels` から外して `right` を戻すと 0.3 / 0.7 だった。正しくは 0.375 / 0.625（離れたパネルは分母に数えず、その分は残る全員 — 見えているパネルと隠れているパネル — に比例で配る）。#741 は木の外にある（浮かせた・隠した）パネルが無くなる場合で、こちらは木に入っているパネルが離れる場合。**挙動の変更**: 隠れたパネル（閉じた浮動の `dockSlot`）と浮かせたパネルの「元の場所」の控え（`homeSlot`）の `share` は、同じ split のドッキング中のパネルが次のどれかで離れたときに、その分を除いた値になる — 今の配置から作った置き換え（`ThreePaneDock` の `panels` の変更、`saved` を付けない `DockHost.replaceLayout`、`dock.layout = ...`）で外す・置き換える、`dockExisting`（ドラッグのドロップ・`movePanel`）で別の split やタブの組へ入れる、`dockExistingAtEdge` で外周へ出す。入れ子の split で外側の split を離れる場合（slot の `outer` の段）と、隠したあと 1 つだけ残っていたパネルが離れる場合（split 自体はもう木に無い）も同じ — 外すときだけでなく、`dockExisting` / `dockExistingAtEdge` で別の場所へ移すときも離れた扱いになり、隠れたパネルは移した先のパネルの周りではなく、split が元あった場所へ戻る（その split の slot は、移したパネルを目印に持たなくなる）。1 回の代入で、隠れたパネルが元の split に戻り、別のドッキング中のパネルが離れるときも、別々に行ったときと同じ値になる。次は変えていない（テストで固定）: 同じ split の中での並べ替え（2 つだけの split を同じ向きに並べ直す場合を含む）、仕切りの移動、split に新しく入るパネル、パネルを隠す・浮かせる（自分の割合を持ったまま）と元の場所へ戻す、浮かせたパネルを元の split の別の位置へドッキングし直す（#741）、`hydrate` / `reset`。離れたパネルの代わりに、それが最後の 1 つだった入れ物（タブの組・内側の split）を覚えている隠れたパネルが場所を持つときも変えない。帯へ自動で隠す（`autoHideRegion`）も変えていない: 帯のパネルは元の場所を覚えていて `size` で戻るので（帯の slot は `share` を持たない、#739）、離れた扱いにすると「兄弟を隠す → 自動で隠す → 帯から戻す → 兄弟を戻す」で元の比率に戻らなくなる。公開 API の追加・削除なし、保存形式の変更なし、migration なし。
- **`@banto/dock-svelte`: 据え置き（`persistent`）の pane のスクロール位置が、組み替えやタブの切り替えで先頭に戻るのを直した（#768）。** pane の本体（dock が持つスクロールする枠）と、中身の側でスクロールしている要素の縦・横の位置を、受け皿が作り直されうる更新の直前に読み、更新の後に書き戻す（`float` / `dockBack` / `move` / `resetLayout` / hide → show / 自動で隠す・戻す / タブの切り替え / 畳む・開く。`moveBefore` の有無によらない）。これまでは `scroll` イベントで控えた値だけを、中身を移したときにだけ戻していたので、(1) タブを裏へ回して表へ戻したとき（中身は移らない。しかもタブの組は本体を 1 つ共有するので、表のタブのスクロールが裏の pane の控えを上書きしていた）、(2) スクロールした直後で `scroll` イベントがまだ出ていないときの組み替え、で位置を失っていた。タブの組では位置を pane ごとに持つ（一度もスクロールしていない pane は先頭で、前に表にあったタブの位置を引き継がない）。控えは pane の id ごとに `DockHost` が持ち、layout には入らない（保存の形・`version` は変わらない）。公開の口は足していない（利用者の側で控える必要がない）。据え置きでない pane は今までどおり（作り直すので位置は残らない）。
- **テンプレート: ルートが増えると `resolveAppPath` が型エラーになるのを直した。** `resolve()` に `Path` の union をそのまま渡していたため、TypeScript が union の引数を照合する上限（25）を、リソースを 1 つ（ルート 3 本）足すと超えていた（テンプレートは 23 個。26 個で `pnpm check` が落ちるのを確かめた）。pathname を取る形に絞ってから呼ぶ。実行時の挙動は同じ。
- **scaffold: ガラス（vibrancy）を外すプリセット（minimal / display）で、生成後の `pnpm lint` が落ちるのを直した。** 設定の `AppearanceSection.svelte` に、消したロジックだけが使っていた import（`toastStore`・`errorMessage`・`tauri`）が残り、`--max-warnings=0` の未使用警告になっていた。import も一緒に消し、`scaffold.test.mjs` で消し残しを検査する。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `548de749`、`workflow_dispatch`）: [run 44973227338](https://github.com/tyaro/banto/actions/runs/44973227338)（success）。
  - タグの push（`v7.11.0`、main の `548de749`）: [run 44973351791](https://github.com/tyaro/banto/actions/runs/44973351791)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.3                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.3`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

## [7.10.0] - 2026-11-21

**v7.10.0 — `@banto/grid-svelte` のセルの描き方・行選択と一括操作・左端の列の固定（#713 C-3）、一覧の一括削除の API とテンプレートの配線（#713）、`@banto/forms` のフォームの配置・欄の型の追加・参照選択の欄（#714 C-2）、`@banto/dock-svelte` の据え置き pane の組み替えでフォーカスを失わない修正（#763）。** 版の種類: minor（docs/publishing.md「バージョニング規約」の運用上の例外、オーナー判断）。`crates/*/src` の `pub` と `packages/*/src/index.ts` の export の削除・改名は無い（`v7.9.0` との差分で確認。`index.ts` は追加のみ）。公開の union に種類を足し、メッセージのキーを足したので、既存のコードが型エラーになりうる（下の「消費側への注意」）。実行時の値が変わるのは新しい機能を使ったときだけ（`radio` / `multiselect` / `reference` の欄、`visibleWhen`、`renderer` / `tone` / `selectable` / `pinned` を付けた列、`deleteMany`）なので、追従の手順を明記して minor とする。migration なし。

消費側への注意（ソース互換・挙動。いずれも下の各項目に詳細）:

- 型（union が広がった）: `@banto/forms` の `FieldType` に `'radio'` / `'multiselect'` / `'reference'`、`@banto/grid-svelte` の `SchemaFieldType`（`columnsFromSchema` が受ける構造的な写し）に同じ 3 種類。`FieldType` / `SchemaFieldType` を網羅 switch（`never` で締める）している・`Record<FieldType, …>` の形で全種類を持つ利用側は型エラー（3 つの分岐を足す）。値が配列（`multiselect`）や `null`（`reference`）になる欄が生まれるので、`store.values` / `onSubmit` の値を欄の型で決め打ちしている箇所も確かめる。いずれもスキーマにその型を書いたときだけ実行時に現れる。
- 型（キーが増えた）: `ValidationMessages` に `visibilityUnsettled`、`@banto/grid-svelte` の `GridMessages` に `pinColumn` / `unpinColumn` / `booleanTrue` / `booleanFalse` / `selectRowLabel` / `selectAllRows` / `selectAllLoadedRows` / `selectionStatus` / `selectAllMatching` / `allMatchingStatus` / `selectionClear` / `bulkBarLabel`。どちらも省略可能（既定の文言あり）なので、`Partial` のまま渡す利用側は変更不要。`Required<ValidationMessages>` / `Required<GridMessages>` を使う利用側は、足されたキーを埋める。
- 型（追加のみ）: `FieldDef` に `variant` / `prefix` / `suffix` / `section` / `fullWidth` / `visibleWhen` / `help` / `search` / `resolve`、`FormSchema` に `sections` / `columns`、`GridColumn` に `renderer` / `progressMax` / `href` / `tone` / `pinned`、`DataProvider` に省略可能な `deleteMany`（Tauri の provider が呼ぶコマンド `${resource}_bulk_delete` は、使う場合だけ Rust 側に要る）。すべて省略可能で、既存の定義はそのまま動く。
- 挙動: `BantoForm` の `onSubmit` に渡る値は、`visibleWhen` を使う欄があるときだけ `store.values` と異なる（隠れた欄のキーが無い）。グリッドの行選択・列の固定・`renderer` は付けたときだけ有効（既定は off）。
- `@banto/dock-svelte`: 新しい公開 API `isDockRearranging(node)`。据え置き（`persistent`）の pane を組み替えるとき、中のフォーカス中の入力欄に出ていた `blur`（blur で確定するフォームの誤った確定）を、`Element.moveBefore()` のある環境（Chromium 133 以降など）では出さないようにした（#763）。その環境ではアプリ側の変更は要らない。`moveBefore` の無い環境（古い WebView2 など）では、今までどおり blur が出てからフォーカスが戻る。blur で値を確定するアプリは、blur のハンドラで `isDockRearranging(event.target)` が true のときは確定しないようにする（どちらの環境でも害は無いので、入れておくのが安全）。
- テンプレート（B）: 取り込むなら次のファイルを写す（`apps/admin-template/src/` 以下）。`lib/banto/i18n.ts`（`resource.bulkDelete*` ほかのキー）、`lib/banto/reference.ts`（`referenceFrom`）、`lib/banto/resources/items.ts`（`bulkDelete: true`）、`lib/resource/bulkDelete.ts`、`lib/resource/listViews.ts`（保存ビューの `pinned`）、`lib/resource/types.ts`、`lib/resource/ResourceListPage.svelte`、`lib/resource/ResourceClientGrid.svelte`、`lib/resource/ResourceServerGrid.svelte`、`lib/resource/ResourceDetail.svelte`、`routes/(app)/ui-demo/+page.svelte`（デモ）。文言は `apps/admin-template/messages/ja.json`・`en.json`。一括削除はバックエンドも要る（写さずに `bulkDelete: true` だけを入れると、HTTP の provider は常に `deleteMany` を持つので操作は出るが、`POST /api/items/bulk-delete` が無く 404/405 で失敗する）: `apps/admin-template/core/src/items.rs`（一括削除のサービス）・`core/src/attachment_wiring.rs`（`sweep_items_attachments`）・`core/src/rest/items.rs` と `core/src/rest/mod.rs`（REST の経路）・`src-tauri/src/lib.rs`（`items_bulk_delete` のコマンド）。ほかにテスト（`reference.test.ts`・`bulkDelete.test.ts`・`listViews.test.ts`・`core/src/rest/tests.rs`・`core/tests/pg_smoke.rs`）。

### Added

- `@banto/grid-svelte` の列に組み込みの描き方 `renderer: 'badge' | 'progress' | 'boolean' | 'link'`（`progressMax`・`href` 付き）と、条件つき書式 `tone: (value, row) => 'success' | 'warning' | 'danger' | 'info' | 'neutral' | null`（#713 C-3 の 1 つ目の PR）。解決は `core/cellView.ts` の純関数（`resolveCellView` / `resolveCellPresentation` / `resolveTone` / `safeHref`）、色はテーマの状態色トークンのみ。優先順位は `render` > `cell` > `renderer` > 素の文字。`link` だけ編集不可（他は `editable` に従う）。コピー・CSV は従来どおり生の値。boolean の読み上げは `messages.booleanTrue` / `booleanFalse`（既定は「はい」「いいえ」）。ui-demo のグリッドに状態（badge + tone）・進捗・速達の列を追加（visual の基準画像が変わる）。型: `Required<GridMessages>` を使う利用側は 2 キー分の型エラー。
- `@banto/grid-svelte` の `BantoGrid` に行選択と一括操作バー（#713 C-3 の 2 つ目の PR。既定は off）。`selectable` で先頭にチェックボックスの列とヘッダーの全選択、1 件以上を選ぶとグリッドの下にバー（件数・選択解除・`bulkActions` snippet に `{ ids, clear }`）。選択は `selectedRowIds`（bindable、`getRowId` の値の配列）と `onSelectionChange` で受け取り、`GridState`（保存ビュー）には入らない。全選択の対象は client モードが一覧の全行（絞り込み後）、server モードが読み込み済みの行だけで、ヘッダーのチェックボックスの名前とツールチップに出る。見えなくなった行の選択は外す（client: 一覧から消えた行、server: グリッドの絞り込みが変わったら全部）。アクティブなセルで Space を押すと行の選択を切り替える（リンク・ボタンを持つセルとグループ見出しを除く。`selectable` のグリッドでは Space は `onRowClick` を呼ばず、行を開くのは Enter）。行の選択状態はチェックボックスで伝え（`aria-selected` はセルの範囲選択のまま）、件数は `role="status"` で読む。判定は `core/rowSelection.ts` の純関数（`selectAllState` / `toggleRowId` / `toggleAll` / `retainSelected`）。一括の API は足していない（バーは id を渡すだけ）。ui-demo のグリッドに選択と「速達にする」の例を追加（visual の基準画像が変わる）。型: `Required<GridMessages>` を使う利用側は 6 キー分（`selectRowLabel` / `selectAllRows` / `selectAllLoadedRows` / `selectionStatus` / `selectionClear` / `bulkBarLabel`）の型エラー。
- `@banto/grid-svelte` に左端の列の固定（#713 C-3 の 3 つ目の PR。既定は off）。列に `pinned: 'left'` を付けると、その列は固定していない列より常に左に出て、横スクロールしても残る（`position: sticky`）。`selectable` のチェックボックスの列は、固定した列が表示されているあいだ一緒に固定される。境界の影は、横スクロールが 0 より大きいときだけ固定した最後の列の右端に出る（`@banto/theme` の新しいトークン `--banto-grid-pinned-shadow`。forced-colors では線）。`pinned` は `hidden` と同じく初期値で、以後は `GridState` が持つ（`pinned: string[]`・`isPinned`・`setColumnPinned`・`toggleColumnPinned`・`pinnedCount`）。`serialize()` は `pinned` を書き出し、`hydrate()` は `pinned` の無い古い保存内容をそのまま受け付ける（列の定義の `pinned` が効く）。列のドラッグは自分の区画（固定 / 固定でない）の中だけで、`moveColumn` も同じ制約。固定した列の幅がグリッドの幅から 120px を引いた分を超えるときは、収まらない後ろの固定列から固定をやめる。キーボードでアクティブなセルが動くときは、固定した列の下に隠れないようにスクロールする。グループ見出しの中身は、固定した列があるあいだ左端に留まる。判定は `core/pinning.ts` の純関数（`partitionPinned` / `fitPinnedCount` / `pinnedOffsets` / `clampDropIndex` / `moveInOrder` / `scrollLeftToReveal`）。固定を切り替える UI は足していない（`ColumnsMenu` は従来どおり表示 / 非表示だけ。messages の追加も無い）。列ドラッグの挿入位置の線をヘッダーと固定した列の上に出すようにした（`z-index`。これまではヘッダーの下に隠れていた）。ui-demo のグリッドで出荷番号の列を固定（visual の基準画像が変わりうる）。消費側への注意: `GridState.serialize()` の出力に `pinned` が増える（保存内容を自前で厳密に検証している利用側は要対応）。`orderedColumns` / `allColumns` は固定した列を先頭に返す（何も固定しなければ従来と同じ）。`rowClass` で行に付けた独自の背景は固定したセルには出ない。
- テンプレートの items の一覧に、選んだ行をまとめて削除する例を配線（#713）。**出すのは次の 3 つがそろう一覧だけ**: リソース定義の `bulkDelete: true`（新しい省略可能な項目。items だけ true）、provider の `deleteMany`、削除の権限（`resourcePermissions` の `delete`）。そろわない一覧には `selectable` も一括操作バーも出ない（HTTP と Tauri の provider はどのリソースにも `deleteMany` を返すので、メソッドの有無だけではリソースの対応を判断しない）。確認ダイアログに件数を出し、実行は **`DataProvider.deleteMany` を 1 回だけ**呼ぶ（全件成功か全件失敗か。1 件ずつの削除はやめた）。成功は「N件を削除しました」で選択を空にして再読み込み、衝突は「ほかで変更されたため削除できませんでした。再読み込みしてください」で選択を残し、再読み込みが終わったら選択に残る読み込み済みの行の version を控え直す（もう一度押せば新しい version で送る。衝突の後だけで、他人の変更が画面に届いただけのときは控えを変えない。窓の外の行は控えのまま）、受け付けられなかった（`bad_request`）ときはサーバーの文を出さず「削除の要求が受け付けられませんでした。選び直してください」だけ、上限（1,000 件）超えは確認を出さずに「一度に削除できるのは1,000件までです。絞り込んでください」。送る `version` は**行を選んだ時点**で控える（`onSelectionChange`。server モードで読み込みの窓から外れた行も、版つきで送る。自分のセル編集で進んだ版は追う。控えられなかった行があれば送らない）。server モードは grid の `selectAllMatching` を付け、「該当する全件」のときは確認の前に一覧の条件（グリッドの絞り込み・並び・画面の検索語）で `getList` をページングして id と `version` を集め、集めた件数を確認に出して、その id で消す。確認の前にセッション（`currentSessionScope`）を控え、送る直前に比べて、替わっていれば（画面が破棄されていても）送らない。検索語か読み込みモードが変わったら選択を空にする。判断は `lib/resource/bulkDelete.ts` の純関数（`bulkDeleteOffered`・`updateVersionCapture`・`collectMatchingItems`・`captureSendGuard`・`bulkDeleteFailureOf`・流れ全体の `runBulkDelete`）。`ResourceClientGrid` / `ResourceServerGrid` が `selectable`・`selectedRowIds`（bindable）・`onSelectionChange`・`bulkActions`（server は `selectAllMatching` も）を BantoGrid へ通す。messages は `resource.bulkDelete*` の 10 キー。`@banto/admin-core` の InMemory の provider に `deleteMany` を実装（#753 と同じ契約: id だけ・全件成功か全件失敗か・`version` の照合・0 件と重複と 1,000 件超えは `bad_request`・行が無いときは `current` の無い `conflict`）。デモでも一括削除が動く。e2e（demo）を追加、smoke の e2e の Tab の並びをチェックボックスの列に合わせた（visual の基準画像が変わる: items の一覧にチェックボックスの列）。
- items の一括削除の API（#713。UI の配線は別の PR）。`@banto/admin-core` の `DataProvider` に省略可能なメソッド `deleteMany?(resource, target, options?)` を追加（型 `DeleteManyTarget` / `DeleteManyItem` / `DeleteManyResult` / `DeleteManyOptions`）。`target` は `{ kind: 'ids', items: [{ id, version? }] }`、戻り値は `{ deleted }`（絞り込んだ全件を消すときは、利用側が `getList` で id と `version` を取ってから id で消す。条件と件数だけで消す方式は、確認の後に行が入れ替わっても件数が同じなら通ってしまうので持たない）。http の provider は `POST /api/{resource}/bulk-delete`、tauri の provider は `${resource}_bulk_delete`（引数 `target`）を呼ぶ。InMemory の provider も同じ契約で持つ（上の項目）。HTTP と Tauri の provider はどのリソースにも `deleteMany` を返すので、呼ぶ側は `provider.deleteMany` の有無に加えて、リソースの対応を明示して判定する（テンプレートはリソース定義の `bulkDelete: true`）。テンプレートは items に両経路を実装（`POST /api/items/bulk-delete` と `items_bulk_delete`、どちらも editor 以上）。1 つのトランザクションで全件成功か全件失敗: 1 件でも `version` が違う・既に無いと、何も消さずに 409 `conflict`（`current` は食い違った行）。上限は 1 回 1,000 件（`MAX_BULK_DELETE_ROWS`）で、超過・0 件・id の重複は 400 `bad_request`。監査は 1 回の一括削除につき 1 行（`action: "bulk_delete"`、detail は `mode`・`count`・`ids`（先頭 100 件、超えたら `idsTruncated`））。衝突は監査しない（1 件の削除と同じ）。`resource_changed` は 1 回。添付は消した行の分をまとめて掃除する。消費側への注意: `DataProvider` を自前で実装・ラップしている利用側は、型エラーにはならないが、メソッドを足す・転送するまで `deleteMany` は `undefined` のまま。`pnpm scaffold` の attachments・items の除去は新しいコードに追随済み。手順は docs/recipes/add-resource.md「一括削除」。
- `@banto/grid-svelte` の行選択に、server モードの「該当する全件を選択」（#713）。**opt-in**: `selectAllMatching`（既定 false）を付けたグリッドだけに出る（付けないと、ボタンは出ず `allMatchingSelected` も常に false で、一括処理が `ids` しか見ない既存の画面と食い違わない）。付けたら、全件モードの処理は `ids` ではなく条件で行う責任を利用側が持つ。`canSelectAllMatching` の入力に `enabled` が増える。読み込み済みの行がすべて選ばれていて `totalRows` がその数より多いとき、一括操作バーに「該当する全 M 件を選択」のボタンが出る。押すと全件モードに入り、バーは「該当する全 M 件を選択中」になり、読み込み済みの行とあとから読み込まれた行をすべて選択済みとして描く。`bulkActions` の snippet は `{ ids, clear }` に加えて `allMatching`・`matchingCount`（server モードでは `totalRows`）を受け取り、`allMatchingSelected`（bindable。読むためのもの）でも分かる。全件モードの `ids` / `selectedRowIds` は入ったときの読み込み済みの id のままなので、一括処理は絞り込みの条件（`GridState.filters` と、利用側がグリッドの外で持つ検索語）で行う。全件モードは、行やヘッダーのチェックボックスを外す・グリッドの絞り込みが変わる・`clear()`・利用側が `allMatchingSelected = false` にする（`selectable` が外れる・client モードになるときも）で抜け、選択は空になる。利用側が `selectedRowIds` を書き換えたときは全件モードだけを抜け、書いた値はそのまま残る（「全件から数件を外す」は無い）。`onSelectionChange` は全件モードに入ったときにも呼ばれる（`ids` は同じ）。判定は `core/rowSelection.ts` の純関数（`canSelectAllMatching` / `sameRowIds` / `allMatchingVerdict`）。読み上げは、入ったときに「該当する全M件を選択中」、抜けたときに残った件数（空なら「選択なし」）。client モードは変わらない。テンプレートは `messages/{en,ja}.json` と `gridMessages()` に文言を足しただけで、`ResourceListPage` にはまだ配線していない。消費側への注意: `GridMessages` に `selectAllMatching(count)`・`allMatchingStatus(count)` が増える（`Required<GridMessages>` で全キーを埋めている利用側は型エラーになるので 2 つ足す。`Partial` で渡している利用側は日本語の既定になる）。`GridBulkActionsContext` に必須のフィールド `allMatching`・`matchingCount` が増える（この型の値を自分で組み立てているテストなどは要対応）。一括操作バーの要素が `tabindex="-1"` を持つ（ボタンが消えたときのフォーカスの受け皿）。
- `@banto/grid-svelte` の `ColumnsMenu` に、列ごとの「左端に固定 / 固定を解除」の切り替え（#713）。各行の右のピンのボタンが `GridState.toggleColumnPinned` を呼ぶ。状態は `aria-pressed`、名前は固定中も同じ（`messages.pinColumn(header)`、既定「〇〇を左端に固定」）、ツールチップは固定中だけ `messages.unpinColumn(header)`（既定「〇〇の固定を解除」）。メニューは固定した列を先頭に並べるので、切り替えた行は動く（フォーカスは押したボタンに残す）。`GridState` と `BantoGrid` は変えていない。消費側への注意: `GridMessages` にキー `pinColumn`・`unpinColumn` が増えた（`Required<GridMessages>` を使う利用側は型エラー。`Partial` で渡している利用側は既定の日本語が出る）。`ColumnsMenu` を使っている画面には、何もしなくてもピンのボタンが出る（メニューの幅が 1 ボタン分広がる）。
- テンプレートの一覧の列メニューに「左端に固定」を追加し、自分の保存ビューが固定した列を覚えるようにした（#713）。列メニューは 2 つのグループ（「表示する列」・「左端に固定」）になり、どちらも `menuitemcheckbox`（選んでも閉じない）。保存ビュー（`listViews.ts` の `ListViewContent` / `SavedListView`）に省略可能な `pinned?: string[]` を足した。ビューを適用すると固定も置き換わる。`pinned` の無いビュー（これまでに保存したビューと、定義の `list.views`）は、列の定義の `pinned` に戻す（新しい `definitionPinned(columns)`。`viewForFields` に第 3 引数 `defaultPinned` を足した）。保存した値の版（`version: 1`）は変えていない。セッション内の復元（sessionStorage の並び順・絞り込み）は、列の表示と同じく固定を含まない。**派生アプリへの注意**: `ResourceListPage.svelte`・`listViews.ts`・`resource/types.ts`（コメントのみ）・`banto/i18n.ts` の差分を取り込む。辞書キーを 4 つ追加（`grid.pinColumn`・`grid.unpinColumn`・`resource.columnsShowGroup`・`resource.columnsPinGroup`）し、`resource.viewSaveHint` の文言を変えた（「列の固定」も保存すると書いた）。列メニューの項目を `menuitemcheckbox` で数えている E2E は、グループで絞る（`e2e/visual/columns-checkbox.spec.ts` を合わせた）。
- `@banto/forms` のフォームの配置（#714 C-2 の 1 つ目の PR。すべて省略可能で、今の 1 列の定義はそのまま動く）。(1) セクション見出し: `FormSchema.sections`（`{ id, title, description?, columns? }`）と `FieldDef.section`（セクションの id）。`fields` は平らなままなので、store・検証・グリッド列の読み方は変わらない。描画はセクションを持たない欄が先、その後 `sections` の順で、見出しは `fieldset` + `legend`（説明は `aria-describedby`）。知らない id の欄はセクション無し扱い。全欄が隠れたセクションは見出しごと消える。(2) 列: `FormSchema.columns` と `FormSection.columns`（1〜3。セクション > フォーム > 1）、`FieldDef.fullWidth`（1 行を使う）。フォーム自身の幅に対する container query で、36rem 未満は 1 列、36rem 以上で 2 列、54rem 以上で 3 列。DOM の順がそのまま読み上げとタブの順。(3) `FieldDef.visibleWhen?: (values) => boolean`: 隠れた欄は描画せず、検証（`required` 含む）から外し、送信の値から除く。`BantoForm` の `onSubmit` には新しい `FormStore.submitValues`（隠れた欄のキーだけを除く。欄に無いキーは残す）が渡る。入力済みの値は消さずに残す（再び出れば戻る。`isDirty`・ドラフトの比較は値全体のまま）。隠れた欄のエラーは消える。フォーカスが隠れた欄にあったときは、画面の表示順（セクションを含む）で直前の見える欄、なければ後ろの欄へ移し、disabled などでフォーカスできない欄は飛ばす（どれも無ければ送信ボタン）。`validateAll`・`FormDraft.commitAll` は隠れた欄を飛ばし、`draftSourceFrom` の `apply` に渡る値（`FormDraftSnapshot.submitValues`）も隠れた欄のキーを除く（`values`・`raw`・baseline は全体のまま）。表示の条件が循環して隠す欄が定まらないときは、`commitAll` は何も確定せずに false を返し、その欄に新しいメッセージ `ValidationMessages.visibilityUnsettled` を付ける。(4) `FieldDef.help?: string`: 欄の下に出し、入力欄の `aria-describedby` で指す（エラーもあるときは「ヘルプ エラー」の順で両方）。判定は Svelte の外の純関数（`layout.ts`: `isFieldVisible` / `hiddenFieldNames` / `submitValuesOf` / `resolveColumns` / `layoutOf` / `focusCandidateNames`、`index.ts` から export）。`FieldType` の種類は増やしていない。ResourcePage のフォーム（`ResourceDetail` は定義の `schema` を `BantoForm` に渡す）はそのまま使える。ui-demo に BantoForm のカードを追加（visual の基準画像が変わる）、e2e（demo）を追加。消費側への注意: `ValidationMessages` に `visibilityUnsettled` を足した（`Required<ValidationMessages>` で型エラー）。`onSubmit` に渡る値は、`visibleWhen` を使う欄があるときだけ `store.values` と異なる（隠れた欄のキーが無い）。更新で隠れた欄の値を消したい場合は、`DataProvider` 側が「送られなかったキー」をどう扱うかを確かめる。
- `@banto/forms` の欄の型の追加（#714 C-2 の 2 つ目の PR）。(1) `FieldType` に `'radio'` と `'multiselect'`。`radio` は `options` から作る単一選択で、値は select と同じ（未選択は `''`）。`fieldset`（`role="radiogroup"`）+ `legend` の中にネイティブの radio を並べるので、矢印キーの移動はブラウザに任せる。`FieldDef.variant: 'segmented'` を付けると、同じ radio をボタンの並びとして描く（入力は不可視のまま同じ位置に残り、フォーカスと読み上げの名前を担う。選んだ区画は塗りだけでなく太字とチェックの印でも示す）。segmented を別の型にしなかったのは、公開の union に足す種類を増やさず、値・検証・グリッドの扱いを radio と共有できるため。`multiselect` は checkbox の群で、値は `options` の順の配列（空は `[]`）、`required` は「1 つ以上」。(2) `FieldDef.prefix?` / `suffix?`: number の入力の前後に出す文字（`kg`・`¥` など）。表示だけで値は数値のまま。`aria-hidden` にして label の名前に混ぜず、入力欄の `aria-describedby`（単位、ヘルプ、エラーの順）で読み上げる。(3) 群の型は自分で `fieldset` + `legend` を描くので、`BantoForm` は label を足さない（`appearance="underline"` でも枠型の見た目）。`id`（フォーカスの退避先）は最初の入力に付き、`aria-describedby` と `aria-invalid`（radio）は fieldset に付く。新しいコンポーネント `RadioField`・`MultiselectField` を export。`FormStore` / `FormDraft` の既定値は multiselect が `[]`、`validateField` は空の配列を空と見なす。`FormDraft` は radio を select と同じに解釈する（配列は `setValue` で直接）。options に無い値を弾かないのは select と同じ。(4) `@banto/grid-svelte`: `SchemaFieldType` に同じ 2 種類を足した。`columnsFromSchema` は radio を select と同じ（ラベル表示・select のセルエディタ）、multiselect を表示専用（ラベルを「、」でつないだ文字列）にする。ui-demo に BantoForm の選択肢のカードを追加（visual の基準画像が変わる）、e2e（demo）を追加。消費側への注意: `FieldType` の union が広がったので、`FieldType` を網羅 switch している利用側は型エラーになる（`radio` / `multiselect` の分岐を足す）。`SchemaFieldType`（`columnsFromSchema` が受ける構造的な写し）も同様。`FieldDef` に `variant`・`prefix`・`suffix` が増える（省略可能）。値が配列になる欄が生まれるので、`store.values` や `onSubmit` の値を欄の型で決め打ちしている箇所は確かめる。
- `@banto/forms` の参照選択の欄（#714 C-2 の 3 つ目の PR）。**`DataProvider` の契約は広げない**: 検索は欄の定義に渡す。(1) `FieldType` に `'reference'`。`FieldDef.search?(query, signal)`（打った文字の候補。`''` は最初の数件）と `FieldDef.resolve?(value, signal)`（保存された値の表示名。無ければ `null`）、型 `ReferenceOption`（`{ value: string | number; label; description? }`）を追加。store に入るのは値（id）だけで、型を保つ（`2` と `'2'` は別のもの）。未選択は `null`、`required` は「値があること」。(2) 新しいコンポーネント `ReferenceField`: WAI-ARIA APG の combobox + listbox（`aria-autocomplete="list"`・`aria-expanded`・`aria-controls`・`aria-activedescendant`、候補は `role="option"` + `aria-selected`）。フォーカスは入力欄に残り、一覧は何もフォーカスを取らないので、ポインタで押しても blur せずに選べる。↑↓ で移り（端で止まる）、Enter で決め、Tab は決めずに出る。Esc は開いた一覧を閉じ、もう一度押すと入力を今の値の表示名に戻す。一覧が開いている間の Enter はフォームを送信しない。値が変わるのは、候補から選んだときと、入力を消して欄を出たとき（`null`）だけで、打った文字だけでは変わらない。(3) 非同期: 入力は `REFERENCE_SEARCH_DEBOUNCE_MS`（250ms、export。`ReferenceField` の `debounceMs` で変えられる）だけ待つ。前の検索は `signal` を abort し、`signal` を見ない `search` の古い応答も捨てる（パッケージ内の request owner を使う）。検索中・0 件・失敗は一覧の中と `role="status"` で伝え、文言は `BantoForm` の新しい prop `referenceMessages`（型 `ReferenceFieldMessages`、`searchFailed(error)` は reject の値を受け取る）で差し替える。初期値・外から変わった値は `resolve` で表示名を引き、引けないときは値をそのまま出す。(4) 一覧は `popover="manual"` で最前面に出し、入力欄に付いて動く（位置決めは forms の中に持つ。`@banto/ui` は import しない）。`data-esc-layer` を持ち Esc を消費するので、外側のドロワーは閉じない。(5) `FormStore` / `FormDraft` の既定値は `null`。`FormDraft` は参照の raw の文字を値として解釈しない（空白だけなら `null`、それ以外は値を変えない）。(6) `@banto/grid-svelte`: `SchemaFieldType` に `'reference'`。`columnsFromSchema` は表示専用にして値（id）をそのまま出す（`resolve` は非同期なのでセルからは呼べない。名前は `overrides[name].format` で渡す）。(7) テンプレート: `src/lib/banto/reference.ts` の `referenceFrom(provider, resource, { labelOf, idOf?, descriptionOf?, limit?, sort?, filters? })` が `DataProvider` から `{ search, resolve }` を作る（`search` は `getList` のクイック検索 `ListParams.search`、`resolve` は `getOne`、無いレコードは `null`。パレットのレコード検索でも使える形）。`i18n.ts` に `referenceFieldMessages()`、辞書に `reference.*`（6 キー）と `uiDemo.reference.*`（4 キー）を追加し、`ResourceDetail` が `referenceMessages` を渡す。ui-demo に参照選択のカードを追加（visual の基準画像が変わる）、e2e（demo）を追加。消費側への注意: `FieldType` の union が広がったので、`FieldType` を網羅 switch している利用側は型エラーになる（`reference` の分岐を足す）。`SchemaFieldType` も同様。`FieldDef` に `search`・`resolve` が増える（省略可能）。値が `null` や数値になる欄が生まれるので、`store.values` や `onSubmit` の値を文字列と決め打ちしている箇所は確かめる。派生アプリは `messages/*.json`・`i18n.ts`・`ResourceDetail.svelte` の差分を取り込み、`reference.ts` を足すこと。

### Fixed

- `@banto/dock-svelte`: 据え置き（`persistent`）の pane を組み替える（`float` / `dockBack` / `move` のタブ化 / `resetLayout` など）と、中でフォーカス中の入力欄に `blur` → `focusout` → `focus` → `focusin` が出て、blur で確定するフォームが誤って確定されていたのを直した（#763）。Svelte が古い受け皿を文書から外すのが、中身を移す teardown より先だったため。`Element.moveBefore()` のある環境（Chromium 133 以降）では、木を更新する直前（`snapshot()`）にフォーカスのある中身を host の中の待避場所へ `moveBefore` で移し、新しい受け皿へも `moveBefore` で移すので、フォーカス・選択が残り blur は出ない。待避するのは受け皿が作り直されうる更新（木の構造・開閉・畳み・選択中のタブの変化）だけで、別の浮動 window の移動・リサイズや分割の境界のドラッグでは編集中の pane を動かさない。`iframe` が読み直されないのは実際に `moveBefore` で移せた移動（＝フォーカスのある pane）に限る（それ以外の pane は今までどおり `appendChild` で、読み直される）。`moveBefore` の無い環境は今までどおり（`appendChild`、blur のあとフォーカスを戻す）で、その blur を見分ける関数 `isDockRearranging(node)` を公開 API に追加した（組み替えの直前からフォーカスを戻し終えるまで `true`。Shadow DOM の中の node は host をたどる。`null` / `undefined` は `false`。README「据え置き」）。host の DOM に空の要素 `.persistent-transit` が 1 つ増える（表示は変わらない）。実ブラウザの回帰試験は `e2e/demo/dock-persistent-focus.spec.ts`。

### ドキュメント

- `@banto/grid-svelte` の README に、セルへ小さな折れ線（sparkline）を描く例を追加（#713）。Issue の「sparkline は snippet の見本で済ませるか別に決める」への答え: **組み込みの `renderer` にはせず、列の `render`（snippet）から `@banto/charts` の `Sparkline` を描く見本で示す**（grid-svelte を charts に依存させないため。conventions §4）。コードの変更は無い。
- 保守者向けの手引き `docs/maintainers.md` を追加（PR・レビュー・CI・リリース・委譲の運用、dock-svelte と楽観ロックで決まっていること、教訓。AGENTS.md から案内）。`docs/publishing.md` に切り出し前の確認（公開 API の削除の見方）を、`docs/design/visual-refresh-design.md` に #557 の運用上の取り決めを足した。見送り項目の追跡は #756、実機で未検証の項目の追跡は #757。コードの変更なし。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `9caa238c`、`workflow_dispatch`）: [run 44817789378](https://github.com/tyaro/banto/actions/runs/44817789378)（success）。
  - タグの push（`v7.10.0`、main の `9caa238c`）: [run 44818061626](https://github.com/tyaro/banto/actions/runs/44818061626)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.3                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.3`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

## [7.9.0] - 2026-11-20

**v7.9.0 — `@banto/dock-svelte` の dock の拡張（`ThreePaneDock`・据え置き pane・キーボード移動・隠した pane の元の位置の復元。#663 段階 ④、#721・#727・#733・#734・#735・#736・#741）とコマンドパレットの非同期の提供元（#711）、テンプレートの dock 配線。** 版の種類: minor（docs/publishing.md「バージョニング規約」の運用上の例外、オーナー判断）。`crates/*/src` の `pub` と `packages/*/src/index.ts` の export の削除・改名は無いが、既存の型を広げた変更（`DockPanelChange` の `remount` の `true` → `boolean`、`DockLayout['version']` の `2` → `2 | 3`）とキーの追加で、既存のコードが型エラーになりうる。実行時の値が変わるのは新しい機能を使ったときだけ（`remount: false` は `persistent` の pane だけ、`version: 3` は 5 段以上の slot を含むレイアウトを保存したときだけ）なので、下の「消費側への注意」に追従の手順を明記して minor とする。migration なし。

消費側への注意（ソース互換・挙動。いずれも下の各項目に詳細）:

- 型: `DockMessages` にキーが増えた（`Required<DockMessages>` を使う利用側は型エラー）。`DockCapabilities` に `collapse` が増えた（`Required<DockCapabilities>` を使う利用側は型エラー）。`DockPanelChange` の `remount` の型が `true` から `boolean` に広がった。`DockLayout['version']` が `2 | 3` になった（`version` で分岐しているコードは 3 の分岐を足す）。
- 保存形式: 5 段以上の slot を含むレイアウトは `version: 3` で保存され、v7.8.0 以前では読めず既定に戻る。浅いレイアウトは今までどおり `version: 2`。
- レイアウトをオブジェクトのまま保存しているアプリは、`dock.layout` ではなく `DockState.savedLayout()` を保存する。保存した値を `DockHost.replaceLayout` で入れるときは `saved: true` を渡す（`serialize()` → `hydrate()` で戻すアプリは変更不要）。
- テンプレート（B）: ダッシュボードの localStorage のキーが利用者ごと（`banto.dock.dashboard:<owner>`）に変わり、古い固定キー `banto.dock.dashboard` は読まずに消される（設定 `UiSettingsProvider` の `dock.dashboard` の保存値はそのまま）。

### Added

- `@banto/dock-svelte` の `DockHost` に `persistent?: (panelId) => boolean`（据え置き、#663 段階 ④ PR-1）。その pane の中身は木の外で 1 回だけ描き、受け皿へ DOM ごと移すので、undock / dock・外周へのドッキング・周りの組み替え・自動で隠す・タブの切替で作り直さない（フォーカスと scroll 位置は移したあとに戻す。`iframe` は読み直される）。`keepMounted` を兼ねる。`DockPanelChange` の `dock` / `undock` / `move-docked` / `auto-hide` / `reparent` の `remount` の型を `true` から `boolean` に広げた（`persistent` の pane は `false`）。
- `@banto/dock-svelte`: キーボードだけでパネルを動かせるように（#663 段階 ④ PR-2）。タイトルバーの「パネルの操作」メニュー（外周・タブ・隣へ分割・浮かせる・元の場所へ）と `DockHost.movePanel`、結果の `aria-live` の読み上げ。ドラッグと同じ capabilities・`dropCenter`/`dropSplit`・`beforePanelChange` を通り、承認待ちの間に移動できなくなったら適用しない。`DockMessages` にキーを追加（`Required<DockMessages>` を使う利用側は型エラー）。同じ split から続けて隠した・浮かせた pane は、どの順で戻しても元の並びに戻る（`DockSlot` の split に任意の `otherAnchors` を追加）。
- `@banto/dock-svelte` に 3 ペインを dock に並べる部品 `ThreePaneDock`（#663 段階 ④ PR-3）。中央（`children`）は据え置きのメイン区画（閉じない・畳まない・自動で隠さない・浮かせない）、`leftOpen`/`rightOpen` は「表示」メニューのチェックと同じ状態、操作の口（`setVisible`・`toggle`・`float`・`dockBack`・`move`・`resetLayout`・`restoreLayout`・`layoutSnapshot`・`viewMenuItems`）はすべて `beforePanelChange` を通る。追加パネル（`panels`）。純関数 `threePaneDockLayout`・`reconcileThreePaneLayout`・`threePaneSavedLayout`。保存値の中央がタブの組にいるときは組から抜いて隣に置く（中央だけの組は中央 1 枚に戻す）。`panels` の変更で構造が変わるときも `beforePanelChange` を通す。承認待ちの `panels` の変更・`leftOpen`/`rightOpen`・`setVisible` は、最新の要求と違えば（今の配置のままでよい要求も含めて）適用の直前に `stale` になる。`DockHost` に `replaceLayout`（行き先のレイアウトが違う置き換えは別々に聞く。置き換え先から消える据え置きの pane は既存の `close` で聞く）・`canMovePanel`、`replaceLayout`・`setPanelVisible` に任意の `isCurrent`（適用の直前に読み直し、`false` なら `stale`）、`DockCapabilities` に `collapse` を追加（`Required<DockCapabilities>` を使う利用側は型エラー）。アプリへの配線はまだ無い。
- `@banto/admin-core`: コマンドパレットに「入力から候補を非同期に返す提供元」の口（#711、洗練案 B-5）。型 `PaletteSource`（`id`・`group`・`visible`・`search(query, signal)`）と、入力の間引き（既定 200ms）・提供元ごとの件数の上限（既定 5）・古い要求の中断と結果の破棄（`createRequestOwner`）・提供元ごとの状態（`pending` / `ready` / `error`）を持つ `createPaletteSourceSearch`。遅い・失敗した提供元は自分の組にだけ印を出し、ほかの候補は待たせない。`@banto/ui` の `CommandPalette` に `onQueryChange`（任意）を追加。同じ検索語のまま候補が増減しても選択は維持し（消えたときだけ先頭の有効項目へ）、検索語が変わったときだけ先頭に戻す。
- テンプレート（B. コピーしたテンプレート）: コマンドパレットでレコードを探して開ける（#711）。リソースごとに「一覧の絞り込み検索（`getList` の `search`）」の提供元を自動で作り（`lib/recordSearch.ts`）、選ぶと一覧の右ドロワー（`?id=`）で詳細を開く。空入力では利用者ごとの「最近開いたレコード」（`lib/resource/recentRecords.ts`、10 件）を出す。`capabilities.list` のあるリソースで、ナビ（`navSections()`）に出る利用者にだけ出す（LAN の閲覧公開セッションも同じ）。レコードの表示名は `AppResourceDefinition.recordTitle`（省略時は `name`・`title`・`label`、なければ `#id`）。ヘッダーの検索欄の全体検索は対象外。scaffold のコマンドパレットの削除に `recordSearch.ts` とテストを足した。
- `@banto/dock-svelte` の `ThreePaneDock` に狭い表示と組み替え不可（#663 段階 ④ PR-4）。幅が `narrowBreakpoint`（既定 900）以下か `narrowOverride` のとき、保存済みの配置に触れずに一時のレイアウト（中央だけ・見えていた左右は端の帯・ほかは隠す。純関数 `threePaneNarrowLayout`）で表示し、幅が戻れば元に戻す。狭い表示のあいだの操作は保存せず、`layoutSnapshot()` は控えた配置を返す（保存は `dock.serialize()` でなく `layoutSnapshot()` で）。切り替えは `beforePanelChange` を通り、中央は作り直さない。出力 `narrow`。`arrange={false}`（キオスク）で、`setVisible`・`toggle`・`leftOpen`/`rightOpen` の書き込み・`float`・`dockBack`・`move`・`resetLayout` を拒否し、`viewMenuItems` は空。`DockHost` に `arrange`（`false` で全 capability を `false` 扱い、分割線・浮動 window の移動とリサイズ・折りたたみ・ロック・ピンで戻すを止める。実行中に切ると承認待ちの変更は `stale`）、`PanelLifecycle.invalidatePending`。touch 密度で dock のドロップのガイドのボタンを大きく: `@banto/theme` の touch 密度に `--banto-dock-guide-button-size`、`readGuideSizing`、`guideButtonSize` に任意の最小値、`edgeButtons` に任意の大きさ、`CrossOptions` に `size`/`min`。アプリへの配線はまだ無い。
- テンプレート（B. コピーしたテンプレート）: 3 ペインの画面を dock に載せた見本 `/tree/workspace-dock`（#663 段階 ④ PR-6）。`/tree/workspace` の部品（`Workspace*.svelte`）をそのまま `ThreePaneDock` に載せ、左右のペインの切り離し・ドッキング・タブ化、中央（作業タブ）は組み替えで作り直さない。「表示」メニュー（`viewMenuItems()`、既定へ戻す）とツールバーのボタン（`toggle`・`float`・`dockBack`、押された状態は `leftOpen`/`rightOpen`）、レイアウトは利用者・画面ごとに保存（`layoutSnapshot()` を `dockLayoutStore` に渡す。`threePaneLayoutTarget.ts` が橋渡し）、900px 以下は狭い表示、kiosk は `arrange={false}`。未保存の設定の確認は `/tree/workspace` と同じで、パネルの操作では出ない。`/tree` の索引にリンクカード、文言キー `tree.workspaceDock.*`、e2e（`e2e/visual/three-pane-workspace-dock.spec.ts`）と visual の spec。scaffold の dock の削除にこのルート・リンクカード・文言キーを足した。基準画像は `visual-baselines.yml` の dispatch で生成する。
- ドキュメント: 3 ペインを dock に並べるレシピ `docs/recipes/three-pane-dock.md`（#663 段階 ④ PR-7）。`ThreePaneLayout` との使い分け、`leftOpen`/`rightOpen`・「表示」メニュー・`resetLayout`、レイアウトの保存（`layoutSnapshot()` を `dockLayoutStore` へ）、狭い表示・`arrange={false}`・touch、中央の据え置き（`iframe` は読み直す）、キーボード移動、scaffold での外し方。README の recipe 索引と `three-pane-screen.md` から辿れる。設計書 `three-pane-dock-plan.md` は「完了」（PR-8 は作らない）

### Changed

- テンプレート（B. コピーしたテンプレート）: ダッシュボードのレイアウトの保存を `src/lib/banto/dockLayoutStore.svelte.ts` に出し、保存値を利用者とセッションに結び付けた（#663 段階 ④ PR-5、three-pane-dock-plan §4.4）。localStorage の写しは確定した利用者のキー `banto.dock.dashboard:<owner>`（`account:<id>`・`local`・`publicViewer` など）でだけ読み書きし、利用者が確定していなければ使わない。古い固定キー `banto.dock.dashboard` は読まずに消す。設定（`UiSettingsProvider` の `dock.dashboard`）の読み込み結果・debounce 中の書き込み・unmount の flush は、取得した時点のセッション（`currentSessionScope()`）が替わっていれば捨てる。設定が空・エラー・壊れた値のときは写しではなく既定の配置に戻す（以前は写しを残した）。既定の配置・読み込んだ配置は設定へ書き戻さない。scaffold の dock の削除にこのファイルとテストを足した。

### Fixed

- テンプレート（B. コピーしたテンプレート）: dock 自身の文言（タイトルバーのボタン・「パネルの操作」メニュー・読み上げ）が en ロケールでも日本語のままだったのを、paraglide に配線した（#729）。`lib/banto/dockMessages.ts`（`DockMessages` の全キーを `dock.*` から作る関数。ページ固有のキーは引数で足す）を `/dashboard` と `/tree/workspace-dock` の両方で使う。ja の文言は `defaultDockMessages` と同一（見た目は変わらない）。scaffold の dock の削除に `dockMessages.ts`・テスト・`dock.*` キーを足した。
- テンプレート（B. コピーしたテンプレート）: ツリーの件数バッジの文字色を、浮動ウィンドウの中でも 4.5:1 を満たすトークンに替えた（#730）。
- `@banto/dock-svelte`: 木の外にある（浮かせた・隠した）パネルを、今の配置から作った置き換えが無くすと、残る隠れたパネルの `share` にその分が残り、戻したときの比率がずれた（#741。`row[extra .2, right .3, center .5]` で `extra` を浮かせ、`right` を隠し、`ThreePaneDock` の `panels` から `extra` を外して `right` を戻すと 0.3 / 0.7。正しくは 0.375 / 0.625）。`ThreePaneDock` の `panels` の変更と、`saved` を付けない `DockHost.replaceLayout` は、`dock.layout = ...` と同じ経路で入れる（控えは残し、無くなったパネルの分を除く）。**挙動の変更**: `reconcileThreePaneLayout` は、隠れているパネルを知らない id として捨てるとき、残る隠れたパネルの `share` からその分を除いて返す（`initialLayout` / `restoreLayout` / 狭い表示の間に控えた配置に効く）。`ThreePaneDock` は、使い回した `DockState` に `initialLayout` を入れるとき、また狭い表示から広い表示へ戻すとき、浮かせたパネルの「元の場所」の控えを捨てる（保存値を入れるのと同じ扱い）。浮かせたパネルを元の split の別の位置へドッキングし直す場合は、隠れたパネルが split 全体に対する自分の割合で戻る今の動きを仕様としてテストで固定した（コードの変更なし）。
- `@banto/dock-svelte`: 同じ split から何枚か隠して（浮かせて）戻すと、戻す順しだいで split の大きさが元に戻らなかった（#733。`row[a,b,c]` を 1/3 ずつで `a`・`b` を隠し、`a` → `b` の順に戻すと 0.17 / 0.50 / 0.33）。split の slot に任意の `share`（隠したパネルも数えた split 全体の中での割合、0 より大きく 1 以下）を足して覚え、戻すときはまだ外にあるパネルの割合を空けて配分する。`size` の意味（取った時点の split の中の割合）と `version` の規則は変えない。`share` の無い slot（このリリースより前に保存したもの、またはそれと同じ split に数えられるもの）は今までどおり `size` で戻すので、古い JSON で戻った手順はそのまま戻る。前のリリースは `share` を読み飛ばして `size` で戻す。浮かせたパネルの元の場所（`homeSlot`）は保存しないので、`serialize()` はそれを数えない `share` に直して書く（メモリ上の layout はそのまま）。隠した（浮かせた）パネルが元の場所を覚えていなくなったとき、元の入れ物（または空の木）に戻ったのでなければ（`open` / `toggle` で浮動のまま開いた、別のパネルのタブへドッキングした、自動で隠す帯へ移った、消えた、`layout = ...` で `dockSlot` を外した など、経路によらず）、そのパネルの割合を数えない `share` に、残る閉じた窓と浮かせたままのパネルの slot を直す（戻す順によらず同じ大きさになる。`hydrate` / `reset` / `DockHost.replaceLayout` など layout を丸ごと置き換える経路は、受け取った slot をそのまま使う）。同じ値をオブジェクトで返す `DockState.savedLayout()` を追加し、`ThreePaneDock` の `layoutSnapshot()` もこれを使う。layout をオブジェクトのまま保存しているアプリは `dock.layout` ではなく `savedLayout()` を保存する。保存した値を `DockHost.replaceLayout` で入れるときは新しいオプション `saved: true` を渡す（浮かせたパネルの「元の場所に戻す」の控えを、入れるのと同時に捨てる。`ThreePaneDock` の `restoreLayout` / `resetLayout` はこれを使う）。`DockState` に `restoredAt(id, slot)`（その場所に戻した木を返すだけの純粋な問い合わせ）、`restoreDockSlot` に任意の第 5 引数 `hidden` を追加。
- `@banto/dock-svelte`: `validateDockLayout` が、中身の矛盾した slot（`anchors` の重複・自分の id が `anchors` / `neighborId` / `otherAnchors` に混じる・tab slot の `index` が `anchors` の数を超える。入れ子の `outer` の中も）を通していた（#736）。レイアウトは拒まず、その slot だけを捨てて「元の場所を覚えていない」として読む（浮動 window は `dockSlot` なしで浮動のまま、端の帯の `slot` は `root` になる）。版の規則は変えない。README の `dockSlot` の段落に「slot は 4 段まで」を添えた。
- `@banto/dock-svelte`: タブの組・split のパネルを全部外す（隠す・浮かせる）と、戻す順しだいで元の位置に戻れなかった（#721）。最後の 1 枚は先に外したパネルの slot から入れ物を組み立て直して覚え、入れ物とその隣がすべて木に無いときは入れ物自体の場所に戻す。保存形式は `DockSlot` の tab / split に任意の `outer`（split か root の slot）を足しただけで `version` は 2 のまま、`outer` の無い古い JSON は従来どおり読める。
- `@banto/dock-svelte`: 入れ子の split で、隠す・戻す順によっては全部戻しても元の木の形に戻らなかった（#727・#721 の残り）。内側のパネルを外側の兄弟より先に隠す（`column[row[a,b], c]` で `a` → `c`）、全部隠す、外側の兄弟が 2 枚（`column[row[a,b], c, d]`）の場合。戻すときは目印のパネルだけでなく、同じ側のパネルだけでできた入れ物ごと包む。隠すときは、消えた入れ物に属する隠れたパネルも目印に数え、`outer` を入れ子にして外側の入れ物の場所も覚える（slot 自身を含めて最大 8 段。`DockSlot` の形は変えず、古い JSON は従来どおり読める）。5 段以上の slot を含むレイアウトは `version: 3` で保存し、それより前の版では読めない（その利用者のレイアウトは既定に戻る）。浅いレイアウトは今までどおり `version: 2` で、`version: 2` の JSON の slot は今までどおり 4 段まで受ける。型の注意: `DockLayout['version']` は `2 | 3` になったので、`version` で分岐しているコードは 3 の分岐を足す。
- `@banto/dock-svelte`: 同じ入れ物から浮かせたパネルと隠したパネルが混ざると、戻す順しだいで元の位置に戻れなかった（#734）。また、API（`DockState.dockPanel` など）で直接ドッキングしてから外すと、「元の場所に戻す」が前の場所を指すことがあった（#735）。浮かせたパネルの元の場所を `DragController` から `DockState` に移し（新しい `DockState.homeSlot(id)`。保存はしない）、隠すときも浮かせるときも、隠したパネルと浮かせたパネルの両方を数える。元の場所は、どの経路でもパネルが浮動ウィンドウでなくなった時点で忘れる。挙動の変更: `DockState.undockPanel` を直接呼んで浮かせたパネルにも、メニューの「元の場所に戻す」（`movePanel(id, { back: true })`）が出る。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `c017882a`、`workflow_dispatch`）: [run 44610524176](https://github.com/tyaro/banto/actions/runs/44610524176)（success）。
  - タグの push（`v7.9.0`、main の `c017882a`）: [run 44610943716](https://github.com/tyaro/banto/actions/runs/44610943716)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.2                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

## [7.8.0] - 2026-11-19

**v7.8.0 — `@banto/admin-core` の UiSettings のプロバイダ（HTTP・Tauri）の書き込みをキーごとに直列化（#707、PR #708）。** 版の種類: minor（後方互換の機能追加）。理由: `TauriUiSettingsOptions` に省略可能な `getSessionRevision` を足した。`crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い（`v7.7.0` との差分で確認）。migration なし。

派生アプリへの影響: 型エラーにはならない。ただし Tauri の派生アプリは `createTauriUiSettings({ invoke, getSessionRevision: () => authProvider.credentialRevision() })` を渡すこと（渡さないと、利用者の切替をまたいで控えた値が送られうる）。テンプレートの `apps/admin-template/src/lib/banto/setup.ts` を取り込むなら、その変更（`getSessionRevision` の受け渡し）を取り込む（`setup.ts` のみ変更）。

挙動の変更（消費側への注意）: `set` は送信中があれば最後の値だけを後で送り、間の値に置き換えられた `set` は送らずに resolve する。HTTP はトークンが替わった・無い書き込みを送らずに `ProviderError`（kind `unauthorized`）で reject する（従来の 401 と同じ結果）。`get` はそのキーの書き込みが済むまで待つ。

### Fixed

- `@banto/admin-core` の `createHttpUiSettings` / `createTauriUiSettings` の `set` をキーごとに直列化（#707）。送信中の書き込みは 1 本だけにし、送信中に来た値は最後の 1 つだけ控えて送り（間の値は送らない）、`get` はそのキーの書き込みが済むまで待つ。HTTP は、受け付け時と送信直前でトークンが違えば送らずに捨てる。Tauri は `createTauriUiSettings` に `getSessionRevision`（省略可。テンプレートは `authProvider.credentialRevision()` を渡す）を渡すと、セッションが替わったとき控えた書き込みを捨てる。セッションが替わった・トークンが無い書き込みは、送らずに `unauthorized` で reject する（従来の 401 と同じ結果。`createSavedSetting` は保存済みにしない）。派生アプリは `createTauriUiSettings` に `getSessionRevision: () => authProvider.credentialRevision()` を渡すこと。export の削除・改名は無い（型は `TauriUiSettingsOptions` に省略可能な `getSessionRevision` を足しただけ）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `8e76b322`、`workflow_dispatch`）: [run 44446534428](https://github.com/tyaro/banto/actions/runs/44446534428)（success）。
  - タグの push（`v7.8.0`、main の `8e76b322`）: [run 44446751890](https://github.com/tyaro/banto/actions/runs/44446751890)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。ただし Node.js だけは、タグの前の run の `npm`（Git deps → dev + Playwright → check → build）ジョブが 24.22.3、ほかのジョブは 24.22.2（タグの push の run は全ジョブ 24.22.2）。

    | 項目               | 版                                |
    | ------------------ | --------------------------------- |
    | Node.js            | 24.22.2（一部のジョブは 24.22.3） |
    | pnpm               | 10.33.0                           |
    | Svelte             | 5.57.3                            |
    | SvelteKit          | 3.2.0                             |
    | Vite               | 8.3.8                             |
    | vite-plugin-svelte | 7.3.1                             |
    | TypeScript         | 6.0.3                             |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09）   |

  - 出所: Node.js は `node: v24.22.2`（タグの前の run の `npm` ジョブは `node: v24.22.3`）、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

## [7.7.0] - 2026-11-19

**v7.7.0 — `@banto/dock-svelte` のドッキング操作の作り直し（#694: 外周へのドッキング、十字のガイドとボタンの上で離したときだけドッキング、位置固定を錠へ、ピン = 区画を自動で隠す）、ロールとは別にユーザーへ個別に付ける権限（#697: `user_permissions`・migration 0013・管理画面・ログイン不要モードの入口・recipe と ADR-0031）、テーマを試せる `/theme-lab`（#690）、グリッドの行高の密度への追従（#692）。** 版の種類: minor（機能追加と追加の migration。公開 API の削除・改名は無い）。理由: `crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い（`packages/dock-svelte/src/index.ts` の export は移動しただけで消えていない。`isPinned` / `setPinned` / `FloatingWindow.pinned` / `messages.pinWindow` / `unpinWindow` は非推奨の別名として残り、旧名のまま動く）。公開の型へのフィールド追加（`DockPanelChange` の `auto-hide`、`DockMessages` のキー）はソース互換の破壊になりうるが、規約の運用上の例外（docs/publishing.md「バージョニング規約」）により minor + 消費側への注意とした。migration 0013 は新しい表を足すだけで、既存の列・行を変えない（追加の migration = minor + 適用手順の注意）。
派生アプリへの影響: 依存のタグを `v7.6.0` から `v7.7.0` に上げて型エラーになりうるのは、公開の union に足した種類を網羅検査しているアプリ（`DockPanelChange` の `auto-hide`。分岐を足せば通る）と、`Required<DockMessages>` を自前で全部埋めているアプリ（増えたキーを足す）。下の A. 消費側への注意 1・2。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                            |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v7.6.0` → `v7.7.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加: dock-svelte（外周ドッキング・十字のガイド・錠・自動で隠す・`DockPanelChange` の `auto-hide`・`DockMessages` のキー）、grid-svelte（行高の追従）、`banto-admin-services`・`banto-server`（権限の型・関数・ガード）。ドラッグの既定の挙動と、ピンの意味が変わる。visual の基準画像の再生成が要る。 |
| B. コピーしたテンプレート        | あり | `/theme-lab` ページ、ユーザー管理の権限の欄、設定 > セキュリティの権限の欄、`authAdmin.ts`・`usersAdmin.ts`、`permission_catalog()`、Tauri の `permissions_catalog` ほか、辞書。取り込みは任意（下の B）。権限を登録しなければ見た目も判定も変わらない。                                                                                                                        |
| C. DB・設定・配布資産            | あり | **migration 0013（`user_permissions` 表、SQLite・PostgreSQL）が増える**。起動時に自動適用。設定キー `auth.disabled_permissions` の追加。応答 JSON に `permissions`・`disabledPermissions` が増える。`tauri.conf.json` は版数のみ。`.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続。                                                                                   |

### A. 共通パッケージ・クレート

- 対象: `@banto/dock-svelte`・`@banto/grid-svelte`・`banto-admin-services`・`banto-server`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v7.6.0` → `v7.7.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。権限は登録しなければ判定も見た目も変わらない）:
  - dock-svelte: 外周ドッキング（`dockPanelAtEdge` ほか）、十字のガイドとボタン（`crossButtons` ほか）、能力 `dropCenter`・`dropSplit`・`autoHide`、錠（`isLocked` / `setLocked`・`FloatingWindow.locked`）、自動で隠す（`autoHidden`・`autoHidePanel` / `pinPanel` ほか）、`DockPanelChange` の `auto-hide`、文言 `lockWindow` / `unlockWindow` / `autoHidePane` / `pinPane` / `autoHideBand`。
  - grid-svelte: `BantoGrid` の行高がテーマの密度（`--banto-grid-row-height`）に追従する。`GridState.rowHeightFixed`・`followThemeRowHeight(px)`（`rowHeight` は以前から読み取り専用で、getter に変わっただけ）。
  - banto-admin-services: `permissions` モジュール（`PermissionKey`・`PermissionCatalog`・`SessionPermissions` ほか）、`UsersService` と `SettingsService` の権限の関数。banto-server: `PermissionGuard` / `require_permission`、`AuthState::with_permission_reader` ほか。既存の公開の型にフィールドは足していない（構造体リテラルで組み立てているコードもそのままコンパイルできる）。
- 挙動の変化:
  - **ドラッグ**: 区画の上でも**ボタン（十字・外周）の上で離したときだけドッキング**する。ボタンの外で離すと浮動になる（docked の pane は undock。`undock: false` なら何も起きない）。以前は端 25% の帯・中央付近へ落とせばドッキングしたので、その操作はボタンへ落とすように変わる。キーボードだけでドッキングする口は無い。
  - **ピンの意味**: 浮動 window の「位置と大きさの固定」は錠（🔓／🔒）に替わり、ピン（📌）はドッキング中の区画を**自動で隠す**ボタンになった。位置固定の API は `isLocked` / `setLocked` / `locked`。旧名の `isPinned` / `setPinned` / `FloatingWindow.pinned` / `messages.pinWindow` / `unpinWindow` は非推奨の別名で、動く（次の major で消す）。`setPinned` は「位置固定」のままで、自動で隠すものではない。
  - 保存の形: 固定した window は `locked: true` で書き出す（古い JSON の `pinned: true` は `locked: true` として読む）。この版の JSON を古い版で読むと、固定は外れ、隠した区画（`autoHidden`）は消えて読まれる（読み込みは失敗しない。`version` は 2 のまま）。
- 移行注意（ソース互換の破壊）: 公開の型にフィールド・種類を足した。`DockPanelChange` の `auto-hide`、`DockMessages` のキー（下の 1・2）。
- 消費側への注意（確かめるもの）:
  1. **`DockPanelChange` を `switch (change.kind)` で網羅しているアプリ**（`never` への代入など）: `{ kind: 'auto-hide'; panelId; to: 'band' | 'tree'; remount: true }` の分岐を足す（区画の中で中身を描いている pane が、自動で隠す・戻すで作り直されることを表す。`capture` して進めればよい）。
  2. **`Required<DockMessages>` を自前で全部埋めているアプリ**: 増えたキー `lockWindow` / `unlockWindow` / `autoHidePane` / `pinPane` / `autoHideBand` を足す。
  3. **`beforePanelChange` を渡しているアプリ**: 外周ドッキングで包まれて作り直される pane の `reparent` を先に聞く。自動で隠す・戻すときは `auto-hide` を聞く（引き出す・引っ込めるは聞かない）。
  4. **`setPinned` / `isPinned` を位置固定の意味で使っているアプリ**: 動くが非推奨。`setLocked` / `isLocked` に替える。「ピン = 自動で隠す」の入口は `autoHidePanel` / `pinPanel`。
  5. **ドラッグでのドッキングを前提にした E2E・手順**: ボタンの上で離す操作に直す。
  6. **`rowHeight` を渡していない `BantoGrid` / `GridState`**: 行の高さがテーマの密度に追従する（compact 32px・touch 52px）。これまでどおり 36px に固定したいときは、prop か option で `rowHeight` を渡す。
  7. **visual の基準画像（Linux で生成）**: dashboard（分析ワークスペース）と command-palette を写すものは再生成が要る（下の「更新後の確認」）。
- 依存を上げずに留まれるか: できる（`v7.6.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まなくても動く。権限を登録しなければ、取り込んでも欄は出ない）:
  - ユーザー管理の編集パネルの権限の欄（カタログが空なら出ない）、設定 > セキュリティの「ログイン不要モードの権限」の欄、型 `UserPermission`・`PermissionEntry`（`lib/banto/authAdmin.ts`）、`listPermissionCatalog`（`usersAdmin.ts`）、`sessionStore.hasPermission`、監査ログの `permissions` の追加・削除の表示、辞書（`common.permissions`・`users.permissions*`・`resource.changesAdded` / `changesRemoved`）。
  - `admin_template_core::permission_catalog()`（空のカタログ。banto-serve と Tauri の両方が呼ぶ）、`src-tauri/src/lib.rs` の `permissions_catalog`・`users_update` / `auth_config_apply` の `permissions?`・`require_permission`・`session_permissions`。
  - デモビルドのページ `/theme-lab`（`themeLab.ts`・`ThemeLabCharts.svelte`、`navigation.ts` の `demoOnly`）。
  - ダッシュボードの初回の既定配置の判定（帯にだけ pane がある保存済みの配置を空と見なさない）。
- 取り込む手順: ① 依存を `v7.7.0` に上げる。② 権限を使う派生アプリは [add-permission](docs/recipes/add-permission.md) の手順（カタログに登録、message key を辞書に足す、`PermissionGuard`・`require_permission` を両経路に置く）。使わないなら上の差分の取り込みは任意。③ ユーザー管理を外している（display）派生アプリは `routes/(app)/users/` ごと外れているので権限の欄は要らない（型 `UserPermission`・`PermissionEntry` は `authAdmin.ts` に 1 か所なので残る）。④ scaffold を使う派生アプリは `scripts/scaffold.mjs` を取り込み（`/theme-lab` のチャート部分の印と remover が変わった）、4 プリセットの `pnpm scaffold --dry-run` を通す。⑤ visual の基準画像を再生成する。
- 詳しい手順と確認項目は [upgrading.md の例 7](docs/upgrading.md)。

### C. DB・設定・配布資産

- マイグレーション: **0013 `user_permissions`（SQLite・PostgreSQL の両方）が増える**。新しい表を足すだけで、既存の列・行は変えない（`users` の削除で `ON DELETE CASCADE`）。起動時に自動適用される。**戻せる条件**: マイグレーションは前進のみ（down は無い）。戻すには、適用前のバックアップを復元し、旧版のバイナリで起動する。戻せる境界は「新版を本番 DB で最初に起動するまで」（[upgrading.md 4 節](docs/upgrading.md)）。0013 より前のバックアップを戻しても、起動時に表ができる。本番 DB の前に、検証用のコピーで起動して 0013 が当たることを確かめる。
- 応答の形（JSON、フィールドの追加のみ。古いクライアントは読み飛ばす）: `GET /api/users`・`PUT /api/users/{id}`・`GET /api/auth/identity`、Tauri の `users_list`・`users_update`・`auth_identity`・`auth_resolve` の応答に `permissions`。Tauri の `auth_config_get` / `auth_config_apply` の応答に `disabledPermissions`（登録済みのキーだけ。Rust の `AuthSettings` は変えず、応答用の別の型）。新しい口: `GET /api/permissions`（Admin）、`PUT /api/users/{id}` の `permissions?`、Tauri の `permissions_catalog`。
- 設定キー: `auth.disabled_permissions`（ログイン不要モードの権限。既定は無し）。`tauri.conf.json` は版数のみ。
- 配布物: 変更なし。
- 依存監査: `.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続（下の「セキュリティ」）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm verify:architecture`（rule 8 に権限のガードの対が加わる）/ `pnpm dev`（画面が描画される）。`DockPanelChange` を switch で網羅しているアプリは `auto-hide` を足してから型検査を通す。
2. dock-svelte を使う画面: ドラッグ中に十字・外周のボタンが出て、ボタンの上で離したときだけドッキングし、外で離すと浮動になること。錠で位置が固定されること。区画のピンで帯へ畳まれ、帯のタブで引き出せること。
3. 権限を登録したアプリは、ユーザー編集で付け外しでき、持たないユーザー（Admin を含む）の操作が 403 になり、監査に `permissions` の追加・削除と `denied` が残ること。
4. 起動時に migration 0013 が当たること（検証用のコピーで）。
5. visual の基準画像（Linux で生成）の再生成が要る: dashboard・command-palette（基準画像は Linux で生成する。作業機に Docker / WSL が無ければ visual-baselines の workflow を dispatch して再生成）。
6. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。

### セキュリティ

- **RUSTSEC-2026-0459**（libsqlite3-sys 0.30.1 の同梱 SQLite）の `.cargo/audit.toml` での一時的な除外は、この版でも継続している。理由: sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けない。外す合図は、libsqlite3-sys 0.39 以上を許す sqlx のリリース（`cargo update -p libsqlite3-sys` で除外を外す）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `f20d380c`、`workflow_dispatch`）: [run 44435942415](https://github.com/tyaro/banto/actions/runs/44435942415)（success）。
  - タグの push（`v7.7.0`、main の `f20d380c`）: [run 44436663408](https://github.com/tyaro/banto/actions/runs/44436663408)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。ただし Node.js だけは、タグの push の run の `npm`（Git deps → dev + Playwright → check → build）ジョブが 24.22.3、ほかのジョブは 24.22.2。

    | 項目               | 版                                |
    | ------------------ | --------------------------------- |
    | Node.js            | 24.22.2（一部のジョブは 24.22.3） |
    | pnpm               | 10.33.0                           |
    | Svelte             | 5.57.3                            |
    | SvelteKit          | 3.2.0                             |
    | Vite               | 8.3.8                             |
    | vite-plugin-svelte | 7.3.1                             |
    | TypeScript         | 6.0.3                             |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09）   |

  - 出所: Node.js は `node: v24.22.2`（タグの push の run の `npm` ジョブは `node: v24.22.3`）、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

### 変更の一覧

#### 追加: テーマを試せるページ `/theme-lab`（#690、洗練案 E-3）

- デモビルドのサイドバー・コマンドパレットの「見本」グループに「テーマを試す」を追加した（`navigation.ts` の `demoOnly`。`/ui-demo`・`/chart-gallery` と同じ扱いで、URL ならどのビルドでも開ける）。ブランド色相（`--banto-brand-hue`、スライダーと数値）・角丸（`--banto-radius-sm/md/lg` を一緒に動かす）・密度（標準・compact・touch）・フォント（OS 同梱のスタック数種。フォントは同梱しない）・ライト／ダークを動かすと、ページ内のプレビュー領域（入れ子の `data-theme` の要素）だけに効く。シェルは変わらず、状態は保存しない（再読み込みで既定に戻る）。
- プレビューにはボタン・StatusBadge・入力とピッカー・SurfaceCard・ToastHost・BantoGrid の小さな表・チャート（カテゴリ 8 色の円、連続／発散スケールのヒートマップ）を並べる。既定から変えた変数だけを `:root { … }` の CSS にして書き出し、コピーとファイル保存ができる。選んだ色相とテーマで、primary や状態色の文字のコントラスト比を出し、4.5:1 を割ると注意を出す。
- 書き出す CSS・コントラスト比は `src/lib/themeLab.ts` の純関数（単体テスト `themeLab.test.ts`。定数が `banto.css` とずれたら落ちる）。vitest の `css.include` に `banto.css` を足した（`?raw` で読むため）。
- scaffold: チャートの部分だけを `ThemeLabCharts.svelte` に分け、`--preset minimal` / `display`（charts を外す）では、そのファイル・ページの import と節（`[scaffold:charts]` の印）・`themeLab.charts.*` を外す。ページ本体は残る。`DemoNavIconKey`・`DemoNavLabelKey` に `theme-lab` の語が増えたので、charts の remover の置換元の文字列を合わせた（派生側で `scripts/scaffold.mjs` を使うなら、更新時に合わせて取り込む）。

#### 修正: グリッドの行高が密度に追従する（#692）

- `@banto/grid-svelte`: `BantoGrid` の行高がテーマの密度（`--banto-grid-row-height`: standard 36px／compact 32px／touch 52px）に追従するようにした（#692）。これまでは `GridState.rowHeight`（既定 36）を構築時に固定していたため、compact・touch でも行は 36px のままだった。`rowHeight`（prop または `GridState` の option）を渡したときは今までどおり固定。`GridState` に `rowHeightFixed` と `followThemeRowHeight(px)` を足し、`rowHeight` は読み取り専用の getter（反応的）になった。アプリの items・監査ログの表は、compact・touch で行の高さが変わる
- `/theme-lab`: プレビューの表に `rowHeight` を渡して密度ごとに作り直す回避（#691）を外した。表はプレビューの密度に追従する

#### 追加: dock の外周へのドッキング（#694 PR-1）

- `@banto/dock-svelte`: パネルを host の四辺の外周のボタン（PR-2 で帯からボタンに替えた。下の節）へドラッグして落とすと、docked の木全体を新しい分割で包み、その側に全高／全幅で入るようにした。入る pane は host の 1/4（`EDGE_DOCK_RATIO` = 0.25。分割の比率は左・上なら `[0.25, 0.75]`、右・下なら `[0.75, 0.25]`）、根が同じ向きの分割でも常に包む。外周の当たり判定は区画の当たり判定より先に効く。docked が空（またはドラッグ中の pane だけ）のときは今までどおり。`beforePanelChange` は包まれて作り直される pane の `reparent` を先に、最後に動かす pane の `dock` / `move-docked` を聞く（変更の種類は増やしていない）。
- 公開 API の追加: `DockState.dockPanelAtEdge(id, edge)` / `dockExistingAtEdge(id, edge)`、木の操作 `dockPanelAtEdge` と定数 `EDGE_DOCK_RATIO`、当たり判定 `computeEdgeDrop` / `edgeButtons`、型 `DockEdge`。

#### 変更: dock の十字のガイドと、ドロップ先の能力（#694 PR-2）

- `@banto/dock-svelte`: ドラッグ中、指している docked の区画の真ん中に十字のボタン（中央・左・右・上・下）、host の四辺の真ん中に外周のボタンを出し、**ボタンの上で離したときだけ**ドッキングするようにした。ボタンの上にいる間は入る場所の枠（区画の全体か半分、外周は host の 1/4）を出す。ボタンは 32px 角・間隔 4px、区画・host の縁から 8px 内側。小さい区画では縮め、16px を下回るなら出さない。外周のボタンと重なる十字のボタンは出さない（外周が勝つ）。ボタンはドラッグ中だけ描かれ、`pointer-events: none`・`aria-hidden`（当たり判定は幾何で行う）。キーボードだけでドッキングする口は無い。
- **既定の挙動の変化**: これまでの「区画の端 25% の帯へ落とすと分割、残りは中央（タブ化）」はやめた。区画の上でもボタンの外で離すと浮動になる（浮動 window はその位置へ動き、docked の pane は undock。`undock: false` なら何も起きない）。これまで区画の上ならどこで離してもドッキングしていたので、端や中央付近へ落としていた操作は、ボタンへ落とすように変わる。浮動 window の上・畳んだ区画の帯の上・自分のいる区画の中央の扱いは今までどおり。
- pane の能力（`capabilities`）に、ドロップ先としての `dropCenter`（十字の中央 = タブとして入れる）と `dropSplit`（上下左右 = 横に分割で入れる）を足した（既定は `true`）。`false` ならそのボタンを出さない。タブの組は、中の pane がすべて許すときだけ出す。外周のボタンには効かない。`DockCapabilities` の省略可能なフィールドを足しただけなので、既存のコードはそのまま通る。
- 公開 API の追加: 十字の配置と当たり判定 `crossButtons` / `guideButtonSize` / `hitGuideButton`、定数 `GUIDE_BUTTON_SIZE` / `GUIDE_BUTTON_GAP` / `GUIDE_BUTTON_MIN` / `GUIDE_INSET`、型 `GuideButton` / `CrossOptions`、`dropRegionRect` の第 3 引数（比率。既定 0.5）。`computeDropRegion` は使われなくなったが、互換のために export を残す。
- 見た目: ドラッグ中の見た目（十字・外周のボタン、外周の枠が 1/4）だけが変わる。ドラッグの外の見た目は変わらない。

#### 変更: dock の浮動 window の位置固定を錠のアイコンに（#694 PR-3a）

- `@banto/dock-svelte`: 浮動 window のタイトルバーの「位置と大きさの固定」のボタンを、ピン（📌）から錠（🔓／🔒、class `lock-btn`）に替えた。ピンは次の PR-3b で「自動で隠す」（ドッキング中の区画）の意味になる（VS・GX Works3 と同じ。オーナー決定の案 A。#663 の「ピンは浮動 window のタイトルバーだけ」はこれで置き換わる）。挙動は変わらない。
- 公開 API の追加: `DockState.isLocked(id)` / `setLocked(id, locked)`、`FloatingWindow.locked?`、文言 `messages.lockWindow` / `unlockWindow`。
- **非推奨（次の major で消す）**: `DockState.isPinned` / `setPinned`（`isLocked` / `setLocked` の別名になった）、`FloatingWindow.pinned`（もう書き出さない。古い JSON の `pinned: true` は `validateDockLayout`・`hydrate` が `locked: true` として読む）、`messages.pinWindow` / `unpinWindow`（`lockWindow` / `unlockWindow` を渡さないときだけ使う）。
- 保存の形: 固定した window は `pinned: true` ではなく `locked: true` で書き出す。この版の JSON を古い版で読むと、固定は外れて読まれる（`version` は 2 のまま、読み込みは失敗しない）。

#### 追加: dock の区画を自動で隠す（ピン、#694 PR-3b）

- `@banto/dock-svelte`: ドッキング中の区画（panel 1 つ、またはタブの組）の見出しにピン（📌）を出し、押すとその区画を木から抜いて host の縁の帯に入れるようにした（VS・GX Works3 の「自動的に隠す」）。入る縁は、メイン区画（`close`・`move`・`undock` がすべて `false` の pane の区画。無ければ木の中心）から見た区画の側（分割の比で測る）。左右の帯は縦書き、上下は横書き。帯のある縁の分、木は内側に寄る。
- 帯のタブを押すと、その pane を縁から木の上に重ねて引き出す（フォーカスは中へ）。もう一度押す・外を押す・Esc・フォーカスが外へ出る、で引っ込め、フォーカスが中にあったら帯のタブへ戻す。top layer（開いている `dialog`・`[popover]`）と、表示中のモーダルの層（`role="dialog"`／`"alertdialog"` かつ `aria-modal="true"`。`@banto/ui` の Modal・ConfirmDialog。その背景を押すのも含む）の中のクリック・フォーカス・Esc では引っ込めない（引き出しの中から開いた確認で引っ込めない）。モーダルでない浮動 window へ移るのは外。引き出した pane のピンを押すと元の場所（`showPanel` と同じ記憶）へ戻る。場所が無くなっていたら、その縁へ外周ドッキングで入る。
- 中身: 引き出している pane と `keepMounted` の pane だけを描く（`keepMounted` は引っ込めても残る）。ほかは引き出すたびに作り直す。引き出す・引っ込めるは `beforePanelChange` に聞かない。
- `beforePanelChange`: 木から帯へ・帯から木へは、押し出される pane の `reparent` を先に、区画の中で中身を描いている pane を新しい種類 `{ kind: 'auto-hide'; panelId; to: 'band' | 'tree'; remount: true }` で聞く。承認と適用の間に構造が変わったら `stale`。引き出す・引っ込めるも構造の世代を進めるので、待つ間に引っ込めて開き直した（中身が作り直された）場合も `stale`（`DockState.structureRevision` は引き出しの開閉でも上がる）。
- 能力 `capabilities` に `autoHide`（既定 `true`。`false` でピンを出さない。タブの組は中の pane がすべて許すときだけ）を足した。
- 保存: `DockLayout.autoHidden?: DockAutoHidden[]`（区画・縁・元の場所・引き出す大きさ）。空なら書き出さない。古い JSON はそのまま読める（`version` は 2 のまま）。`validateDockLayout` で形と id の重複を確かめる。この版で隠した区画を含む JSON を古い版で読むと、その区画は消えて読まれる（読み込みは失敗しない）。
- 公開 API の追加: `DockState.autoHidden` / `isAutoHidden` / `autoHideRegion` / `restoreAutoHidden` / `previewRestoreAutoHidden` / `flyoutPanel` / `openFlyout` / `closeFlyout`、`DockHost` の `autoHidePanel(id)` / `pinPanel(id)`、純関数 `autoHideEdge` / `mainRegionId` / `regionOf` / `removeRegion` / `captureRegionSlot` / `restoreRegionSlot`、定数 `AUTO_HIDE_FLYOUT_RATIO`、型 `DockAutoHidden` / `DockRegion` / `AutoHideOptions`、`DockPanelInfo.autoHidden?`、文言 `messages.autoHidePane` / `pinPane` / `autoHideBand`。`dockPanelAtEdge` はタブの組も受け取る（引数の型を広げた）。
- アプリ: ダッシュボードの初回の既定配置の判定で、帯にだけ pane がある保存済みの配置を空と見なさないようにした。
- 見た目: ドッキング中の区画の見出しにピンのボタンが増える。dashboard（分析ワークスペース）と command-palette の visual の基準画像の再生成が要る（Linux で再生成する）。
- **型エラーの注意（派生アプリ）**: 公開の union に種類を足した — `DockPanelChange` に `auto-hide`（PR-3b）。`switch (change.kind)` を網羅検査（`never` への代入など）しているアプリは分岐を足せば通る。また、`DockMessages` を `Required<DockMessages>` として自前で全部埋めているアプリは、増えたキー（`lockWindow` / `unlockWindow`（PR-3a）、`autoHidePane` / `pinPane` / `autoHideBand`（PR-3b））を足す必要がある。

#### 追加: ロールとは別に、ユーザーへ個別に付ける権限（#697 PR-1 サーバー）

- **権限（permission）**: `equipment.operate` のようなキーを、管理者がアカウントごとに付け外しできるようにした。ロール（`viewer < editor < admin`）とは独立に判定し、Admin でも付けていなければ持たない。語彙はアプリが起動時に登録する（`PermissionCatalog`）。テンプレートは何も登録しない（`admin_template_core::permission_catalog()` は空。banto-serve と Tauri の両方がこの 1 つの関数を呼ぶ）。
- DB: migration 0013 `user_permissions`（SQLite・PostgreSQL。`users` の削除で `ON DELETE CASCADE`）。0013 より前のバックアップを戻しても、起動時の migration で表ができる。
- `banto-admin-services`: `permissions` モジュール（`PermissionKey`・`PermissionCatalog`・`PermissionEntry`・`PermissionDiff`・`SessionPermissions`）。`UsersService` に `with_permission_catalog`・`permission_catalog`・`permissions_of`・`permissions_by_user`・`session_permissions`・`set_permissions`・`update_user_with_permissions`（戻り値 `UserUpdate`）。監査の detail は新しい関数 `user_update_detail_with_permissions`（`changes` に `{ field: "permissions", added, removed }`）。`SettingsService` に `auth_disabled_permissions`・`set_auth_disabled_permissions`（キー `auth.disabled_permissions`、ログイン不要モードの権限。既定は無し）。
- `banto-server`: `AuthState::with_permission_reader`・`AuthState::session_permissions`、型 `PermissionReader`、`SessionPermissions` の再公開。`require_auth` がアカウントのセッションの権限を要求ごとに読み、リクエストの extension に入れる（`Extension<SessionPermissions>` で取り出せる）。閲覧公開（grant）のセッションは常に権限なし。ガード `PermissionGuard` / `require_permission`（拒否は 403 `forbidden` と `denied` の監査。ロールの拒否と同じ形）。`routes::user_auth_state` は権限の読み出しも入れる（`routes::user_permission_reader`）。`routes::UserWithPermissions`・`list_users_with_permissions`・`permission_catalog_entries`。
- REST: `GET /api/permissions`（Admin）。`PUT /api/users/{id}` の body に `permissions?: string[]`（省略で変えない。付け外しで `version` +1。未登録・形の違うキーは 422 `validation`）。`GET /api/users` の各行と `PUT` の応答、`GET /api/auth/identity` に `permissions` が増えた（JSON のフィールドの追加）。`POST /api/users` では権限を付けない。
- Tauri: `permissions_catalog`（Admin）、`users_update` の `permissions?`、`users_list`・`users_update`・`auth_identity`・`auth_resolve` の応答に `permissions`。`require_permission(state, permission, resource)` と `session_permissions(state)`（コマンドのたびに DB から読む）。
- `verify:architecture` rule 8: 権限のガードの対（`PERMISSION_PAIRS`）を両経路で照合する。`permissions_catalog` ↔ `GET /api/permissions` を登録した。
- **既存の公開の型は変えていない**: `Identity`・`UserIdentity`・`UserSummary`・`AuthSettings`・`SessionAccount`・`SessionLookup`・`AuthenticatedSession` などにフィールドを足していない。権限は別の型（`SessionPermissions`・応答用の `UserWithPermissions`）で持つ。既存の関数・トレイトのシグネチャも変えていない（追加だけ）。構造体リテラルで組み立てている派生アプリもそのままコンパイルできる。

#### 追加: ユーザーへ個別に付ける権限の管理画面（#697 PR-2a）

- ユーザー管理画面の編集パネルに、アプリが登録した権限（カタログ）のチェックボックスを並べる欄を足した。**カタログが空なら欄ごと出さない**（テンプレートは何も登録しないので、汎用テンプレートの見た目は変わらない）。一覧の列には出さない。作成のフォームには出さない（作った後に編集から付ける）。
- 表示名・説明は、アプリが登録した message key で引く。見つからなければキーそのもの（説明は出さない）。カタログから外れたが持っているキーは「未登録」と出し、外せる（送り返せば残る、外して保存すれば消える）。付け外しは、変えたときだけ `permissions` を送る。競合（409）のときは、権限の欄を一覧の読み直しが終わるまで無効にし、古い選択で上書きしない。
- クライアント: `usersAdmin.ts` に `listPermissionCatalog()`（REST `GET /api/permissions`・Tauri `permissions_catalog`）、`updateUser` の `permissions?`、`permissionRows` / `permissionsToSend` などの純関数。`sessionStore.permissions` / `hasPermission(key)`（セッションの `permissions`。画面の出し分け用で、判定はサーバー。`Identity.permissions` が無ければ空）。
- 監査ログ: ユーザー更新の `changes` の `{ field: 'permissions', added, removed }` を、変更前後の欄ではなく「追加 / 削除」として表示する（監査ログ画面と履歴の一覧）。文言 `common.permissions`・`users.permissions*`・`resource.changesAdded` / `changesRemoved` を ja / en に足した。
- scaffold: 新しい欄は `routes/(app)/users/` の下とすでに外れる `usersAdmin.ts` だけに置いた（display で一緒に外れる）。`common.*`・`resource.*` は display でも残る。
- 対象外: `auth.disabledPermissions`（ログイン不要モードの権限）の画面・コマンドは PR-2b。README・recipe は PR-3。

#### 追加: ログイン不要モードの権限の入口（#697 PR-2b）

- 設定 > セキュリティの「起動時のロール」の下に、ログイン不要モードで持つ権限を選ぶ欄を足した（アプリが権限を登録しているときだけ表示。既定は権限なし）。
- Tauri の `auth_config_apply` に省略可の `permissions` を足した（省略で変えない。未登録のキーは 422 `validation`）。`auth_config_get` / `auth_config_apply` の応答に `disabledPermissions`（登録済みのキーだけ）が増える（Rust の `AuthSettings` には足さず、応答用の別の型）。デスクトップ専用の入口なので、REST の入口は無い。
- モード・ロール・権限は 1 つのトランザクションで保存し、保存の直後にセッションを切り替える（`SettingsService::set_auth_config_and_disabled_permissions` を追加。`set_auth_config` はそれを権限なしで呼ぶ）。権限だけの変更でもセッションの `seq` を進める。
- 監査: 設定変更（`settings_change`）の detail に、変わったときだけ `authDisabledPermissions: { added, removed }` を足す。
- クライアント: 型 `UserPermission`・`PermissionEntry` は `authAdmin.ts` に 1 か所で定義し（display プリセットでも残る）、`usersAdmin.ts` は再 export する。

#### 追加: ユーザーへ個別に付ける権限の文書（#697 PR-3）

- recipe [add-permission](docs/recipes/add-permission.md)（権限を足す手順。ロールか権限かの判断を add-role と相互に記載）、[ADR-0031](docs/adr/0031-user-permissions-separate-axis.md)、README の入口、[upgrading](docs/upgrading.md) の例 7（migration 0013・応答の `disabledPermissions` / `permissions` の追加）。コードの変更なし。

## [7.6.0] - 2026-11-18

**v7.6.0 — `@banto/dock-svelte` のドッキングできるフローティングパネル（#663 ①〜③: 表示メニュー用の一覧・表示/非表示の口と元の場所への復帰、ピン、浮動 window と docked 区画の折りたたみ）、`beforePanelChange` の穴埋め（#666・#682 の `reparent`）、`@banto/ui` のメニュー周り（HeaderNav の `kind: 'menu'`、`closeOpenMenus`、Modal 等がメニューを閉じる、popover の横の clamp、ショートカットの `blockOnMenu`・`mod: 'either'`、`MenuItem` の `shortcut`）、`@banto/forms` の `isSamePage`。** 版の種類: minor（機能追加。公開 API の削除・改名は無い）。理由: `crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い（追加だけ）。Rust・DB（migration）の変更は無い。
派生アプリへの影響: 依存のタグを `v7.5.0` から `v7.6.0` に上げて型エラーになりうるのは、公開の union に足した種類を網羅検査しているアプリ（`DockPanelChange` の `reparent`、`HeaderNavEntry` の `kind: 'menu'`。分岐を足せば通る。下の A. 消費側への注意 1）。公開 API の削除・改名を伴わない追加によるソース互換の破壊なので、規約の運用上の例外（docs/publishing.md「バージョニング規約」）により minor とした。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                                            |
| -------------------------------- | ---- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v7.5.0` → `v7.6.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加: dock-svelte（`DockState.panels`・表示/非表示の口・ピン・折りたたみ・`DockPanelChange` の `reparent`）、ui（HeaderNav の `kind: 'menu'`、`closeOpenMenus`、`blockOnMenu`・`mod: 'either'`、`MenuItem` の `shortcut`）、forms（`isSamePage`）。`beforePanelChange` の呼ばれる回数と種類が増える。visual の基準画像の再生成が要る。 |
| B. コピーしたテンプレート        | あり | ダッシュボードの道具帯を「表示」メニューに置き換え（`#lib/pageViewMenu.svelte.ts`・`PageViewMenu.svelte` の追加、文言キーの追加と削除）、`settlePrompt.svelte.ts` の `closeOpenMenus` を `@banto/ui` へ移した。取り込みは任意（下の B）。                                                                                                                                                                       |
| C. DB・設定・配布資産            | なし | migration の追加は無い。`tauri.conf.json` は版数のみ。`.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続。                                                                                                                                                                                                                                                                                               |

### A. 共通パッケージ・クレート

- 対象: `@banto/dock-svelte`・`@banto/ui`・`@banto/forms`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v7.5.0` → `v7.6.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。渡さなければ既定の挙動は維持）:
  - dock-svelte: `DockState.panels`（全 pane の一覧）と表示・非表示の口、ドックから隠した pane の元の場所への復帰、浮動 window のピン、浮動 window と docked 区画の折りたたみ、`DockPanelChange` の `reparent`。
  - ui: `HeaderNav` の `{ kind: 'menu', ... }` 項目、`closeOpenMenus(root?, except?)`、`CommandSpec.blockOnMenu?`・`mod: 'either'`、`MenuItem` の `shortcut?` / `platform?`。
  - forms: `guardUnsavedChanges` の `isSamePage` と `isSamePath`。
- 挙動の修正: Modal / Drawer / ConfirmDialog を開くと開いていたメニューを閉じる。狭い viewport で popover の左端が画面外へ出ない。dock-svelte の API（`setPinned`）で固定したとき移動／サイズ変更ボタンにあった DOM フォーカスをピンのボタンへ移す。
- 移行注意（ソース互換の破壊）: 公開の union の種類を網羅して扱っているアプリ（switch の網羅検査など）は、新しい種類を足さないと型エラーになる: `DockPanelChange` の `reparent`、`HeaderNavEntry` の `kind: 'menu'`（下の 1）。
- 消費側への注意（確かめるもの）:
  1. **公開の union を網羅して扱っているアプリ**: `DockPanelChange` には `{ kind: 'reparent'; panelId; cause; remount: true }` の分岐を足す（動かしていないのに親が変わって pane が作り直されることを表すので、`capture` して進めればよい）。`HeaderNavEntry` を `link` / `group` で網羅していたコードには `kind: 'menu'`（操作を並べるメニュー）の分岐を足す。
  2. **`beforePanelChange` を渡しているアプリ**: ドロップ・undock・✕・非表示・`showPanel` で呼ばれる回数と種類が増える（#681・#683。動かす pane だけでなく、押し出される pane・作り直される残りの pane にも聞く）。新しくできるタブの組への `tab-switch` の `groupId` は仮の id のことがあるので、それで組を引かない（dock-svelte の README、#686）。
  3. **visual の基準画像（Linux で生成）**: dock の浮動 window・docked 区画・ダッシュボード・ui-demo を写すものは再生成が要る（下の「更新後の確認」）。
- 依存を上げずに留まれるか: できる（`v7.5.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更あり（取り込みは任意。取り込まないと、テンプレートのダッシュボードは旧来の道具帯のまま動く）:
  - ダッシュボードの pane の開閉を、道具帯から「表示」メニューへ置き換えた（#663 ①-C）。`#lib/pageViewMenu.svelte.ts`（`(app)/+layout.svelte` が context で持つ）と `PageViewMenu.svelte` を追加。文言キー `dashboard.viewMenu` / `dashboard.resetLayout` / `shell.pageMenuNav` を追加し、`dashboard.dockToolbarAria` / `dashboard.dockedAlwaysVisible` / `dashboard.reset` を削除。
  - `settlePrompt.svelte.ts` の `closeOpenMenus` を `@banto/ui` へ移した（#670）。テンプレート側の定義は消えた。
- 取り込む手順: ① 依存を `v7.6.0` に上げる。② 上の新規ファイル 2 本と、次の差分をコピーする: `(app)/+layout.svelte`・ダッシュボードの画面・`settlePrompt.svelte.ts`、**`lib/components/ShellMenubar.svelte`（必須。メニューバーに「表示」を描く。新しい layout はメニューバー表示中にページ側のボタンを出さないので、これを取り込まないと表示・非表示の入口が無くなる）**、`lib/components/Header.svelte`（幅が 900px をまたいだときのフォーカスの受け渡しを host に任せる）、`lib/banto/dashboardMemo.svelte.ts`（`reparent` を受ける）。③ 辞書（ja / en）の文言キーを追加・削除する。④ `settlePrompt` から自前の `closeOpenMenus` を使っていた箇所は `@banto/ui` の import に替える。⑤ visual の基準画像を再生成する。
- 独自にダッシュボードの道具帯や `closeOpenMenus` を改造しているアプリは、差分を見て手で合わせる。

### C. DB・設定・配布資産

- マイグレーション: 追加なし。
- 設定キー・`tauri.conf.json`: 設定キーの追加は無い。`tauri.conf.json` は版数のみ。
- 配布物: 変更なし。
- 依存監査: `.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続（下の「セキュリティ」）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。`DockPanelChange` を switch で網羅しているアプリは `reparent` を足してから型検査を通す。
2. `beforePanelChange` を渡している画面: ドロップ・undock・✕・非表示・`showPanel` で期待どおりに聞かれること（呼ばれる回数が増えて二重確認にならないか）。
3. dock-svelte を使う画面: 浮動 window のピン・折りたたみ、docked 区画の折りたたみ、表示メニューからの表示・非表示と元の場所への復帰を実際に操作して確かめる。メニューを開いたまま Modal / Drawer を開くとメニューが閉じること。
4. visual の基準画像（Linux で生成）の再生成が要る: dock の浮動 window・docked 区画・ダッシュボード・ui-demo を写すもの（基準画像は Linux で生成する。作業機に Docker / WSL が無ければ visual-baselines の workflow を dispatch して再生成）。

### セキュリティ

- **RUSTSEC-2026-0459**（libsqlite3-sys 0.30.1 の同梱 SQLite）の `.cargo/audit.toml` での一時的な除外は、この版でも継続している。理由: sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けない。外す合図は、libsqlite3-sys 0.39 以上を許す sqlx のリリース（`cargo update -p libsqlite3-sys` で除外を外す）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `54a577c2`、`workflow_dispatch`）: [run 44289534097](https://github.com/tyaro/banto/actions/runs/44289534097)（success）。
  - タグの push（`v7.6.0`、main の `54a577c2`）: [run 44289992439](https://github.com/tyaro/banto/actions/runs/44289992439)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.2                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

### 変更の一覧

#### 修正: dock-svelte の浮動ウィンドウで、API（`setPinned`）で固定したとき移動／サイズ変更ボタンにあった DOM フォーカスをピンのボタンへ移す（#685）

- #673（折りたたみ）と同じ `$effect.pre` に統合。ほかの場所にあるフォーカスは動かさない。

#### 修正: dock-svelte のドロップで押し出される pane にも `beforePanelChange` を聞く（#666）

- docked の木へのドロップ（dock / move-docked）と `showPanel` で元の場所へ戻すとき、動かす pane だけでなく、変わってしまうほかの docked の pane にも先に聞くようにした。タブの組へ落とすと選択中から外れるタブは `tab-switch`、新しい分割（単独の pane の真ん中へ落としたときは新しいタブの組）に包まれて作り直される pane（と、動かして分割が 1 つに縮むときに残って作り直される pane）は新しい reason `reparent`（`remount: true`。Svelte の部品は別の親へ移せないので `keepMounted` でも作り直される）。木の順に 1 つずつ聞き、最初の拒否で何も変えずに止め、最後に動かす pane 自身に聞く。答えは 1 つの判断として、最初に聞いたときの構造が適用まで変わらないことを確かめる（変わったら `stale`）。IME 変換中はタブのクリックと同じく保留して `resumeDeferredChange` で再開する。`beforePanelChange` を渡しているアプリは、ドロップで呼ばれる回数と種類が増える

#### 修正: dock-svelte で docked の pane を抜くと残る pane が作り直されるとき、残る側にも聞く（#682）

- undock（ドッキング中の pane を浮動へ出すドロップ）・✕（`closePanel` / `hidePanel` / `setPanelVisible(false)`）で、分割やタブの組が 1 枚に縮み、残る pane が作り直される（`keepMounted` でも同じ）ときは、先にその pane の `reparent`（`cause` = 抜かれる pane の id）を聞き、最後に抜かれる pane 自身の `undock` / `hide` / `close` を聞く。どれかが拒否なら何も変えない。3 枚以上の分割・タブの組から 1 枚抜くなど、残る pane が作り直されないときは従来どおり抜かれる pane だけ。`beforePanelChange` を渡しているアプリは、これらの操作で呼ばれる回数と種類が増える

#### 追加（minor）: dock-svelte の `DockPanelChange` に `reparent`（#666）

- `{ kind: 'reparent'; panelId; cause; remount: true }` を追加した（公開 API の追加）。動かしていないのに親が変わって作り直される docked の pane に使う。`panelId` = 作り直される pane、`cause` = その変化を起こした、動かしている pane の id。`kind` を網羅して扱っているアプリは `reparent` を足す（`dock` / `undock` / `move-docked` と同じく `capture` して進めればよい）。

#### 追加（minor）: ui の `closeOpenMenus(root?, except?)`（#670）

- 開いている `Menu`（`role="menu"` の popover）を閉じる口を `@banto/ui` から公開した。`root`（既定は document）の下の menu を `hidePopover()` し、閉じたものを返す。`except` の中の menu は閉じない。admin-template の `settlePrompt.svelte.ts` にあった同名の関数はこちらへ移し（テンプレート側の定義は消した）、HeaderNav の menu 項目を閉じるループも同じ関数に寄せた。

#### 修正: Modal / Drawer / ConfirmDialog を開くと、開いていたメニューを閉じる（#670）

- メニューは top layer の popover でモーダルの scrim より上に残り、`layering.ts` ではメニューとモーダルがお互いを「上」と判定して Esc が噛み合わなかった。モーダル層（Modal・Drawer・ConfirmDialog）が開く瞬間に、開いているメニューを閉じる約束にした（層の判定は変えていない。モーダルの中のメニューと、開いた後に開くメニューは対象外）。フォーカスがメニュー項目にあったときは、閉じるときの復帰先をメニューのトリガーにする。

#### 追加（minor）: forms の `guardUnsavedChanges` に `isSamePage` の口（#675）

- `guardUnsavedChanges({ ..., isSamePage?: (from: URL, to: URL) => boolean })` と `isSamePath(from, to)`（パスが同じならクエリが違っても同じページ）を追加。クエリに画面の状態を持つページで、クエリだけが変わる `goto`・戻る・進むに未保存の確認を出さない。`isApprovedExit` にも判定関数を渡せる。既定（パス+クエリ一致）と、再読み込み・タブを閉じるの扱いは従来どおり

#### 修正（patch）: 狭い viewport で Menu などの popover の左端が画面外へ出る（#668）

- `anchoredPopover` の横の補正を、左端が必ず `ANCHORED_POPOVER_GAP` 以上になる形に直した（popover が viewport より広いときは右側へはみ出す）。Menu / HeaderNav / DateInput / DateTimeInput / TimeInput / Tooltip に効く。Menu の `min-width` / `max-width` は `100vw - 2 * var(--banto-space-1)` を超えないようにした

#### 追加（minor）: ui のショートカットに `blockOnMenu` と `mod: 'either'`（#669）

- `CommandSpec.blockOnMenu?`（既定 `true`）。`false` の command はメニューが見えていても止まらない（モーダルの層は今までどおり止める）。`createShortcutDispatcher({ mod?: 'platform' | 'either' })`（既定 `'platform'`）。`'either'` は `Mod` を Ctrl・Meta のどちらでも一致させ、両方押しは一致させない。`ShortcutModMode` 型と `matchShortcut` の第 4 引数を追加

#### 追加（minor）: ui の `MenuItem` にショートカット表示（#671）

- `MenuItem` に `shortcut?`（`'Mod+Z'` 形式、`CommandSpec` と同じ）、`platform?`（省略時は初回描画を `'other'`、マウント後に `detectShortcutPlatform()`。SSR と hydration が一致する）、`ariaKeyShortcuts?`（`aria-keyshortcuts` を明示。自動変換より優先）を追加。label の右に keycap テキスト（`formatShortcut`、`aria-hidden`）を出し、アクセシブル名は label のまま、`aria-keyshortcuts` に WAI-ARIA 形式で入れる。変換用に `toAriaKeyShortcuts(shortcut, platform)` を export（`?` `%` `/` `+` など配列依存の記号キーは `undefined` を返し属性を省く）。表示のみでキーの処理はしない

#### 追加（minor）: dock-svelte のドッキング中の区画を帯に畳む（#663 ③-B）

- 分割の子になっている区画（panel または tab グループ）の見出しの折りたたみのボタン（▾／▸）で、column の split では横帯、row の split では縦帯に畳み、もう一度押すと戻る。`DockPanelNode.collapsed?` / `DockTabGroupNode.collapsed?` と `dock.isDockedCollapsed(nodeId)` / `dock.canCollapseDocked(nodeId)` / `dock.setDockedCollapsed(nodeId, collapsed)` を追加し、レイアウトの JSON に保存・復元する（`version` は 2 のまま、古い JSON はそのまま読める）。空いた場所は開いている区画に今の比のまま分け（`sizes` は書き換えない）、畳んだ区画に接する divider は動かせない。最後に開いている区画と木の単独の区画は畳めない。畳んでいる間、中身は破棄せず隠し（`hidden` + `inert`）、フォーカスは折りたたみのボタンへ移る。`show` / `showPanel` / `setPanelVisible(true)` は畳んだ区画を展開する。ラベルは `messages.collapsePane` / `expandPane`。docked の pane を写す visual の基準画像は再生成が要る

#### 追加（minor）: dock-svelte の浮動 window の折りたたみ（#663 ③-A）

- 浮動 window のタイトルバーの折りたたみのボタン（▾／▸）で、タイトルバーだけに畳み、もう一度押すと元の大きさに戻る。`FloatingWindow.collapsed?` と `dock.isCollapsed(id)` / `dock.setCollapsed(id, collapsed)` を追加し、レイアウトの JSON に保存・復元する（`version` は 2 のまま、古い JSON はそのまま読める）。畳んでいる間、中身は破棄せず隠し（`hidden` + `inert`）、リサイズ（ハンドル・キーボードのモード・`dock.resize`）は止まる。本体の中にフォーカスがあれば折りたたみのボタンへ移す。ラベルは `messages.collapseWindow` / `expandWindow`。visual の基準画像（浮動 window を写すもの）は再生成が要る

#### 追加（minor）: dock-svelte の浮動 window にピン（位置と大きさの固定）（#663 ②）

- 浮動 window のタイトルバーのピンのボタンで、位置と大きさを固定できる（ドラッグ・リサイズ・キーボード操作が止まる）。`FloatingWindow.pinned?` と `dock.isPinned(id)` / `dock.setPinned(id, pinned)` を追加し、レイアウトの JSON に保存・復元する（`version` は 2 のまま、古い JSON はそのまま読める）。ラベルは `messages.pinWindow` / `unpinWindow`

#### 変更: テンプレートのダッシュボードの pane の開閉を「表示」メニューへ（#663 ①-C）

- admin-template のダッシュボードの「分析ワークスペース」の上にあったツールバー（pane ごとの開閉ボタンと「リセット」）を外し、「表示」メニューに置き換えた。pane ごとのチェックボックス（入れる = `showPanel` で、ドックから隠した pane は元の場所に戻る。外す = ✕ と同じ経路）と「レイアウトを既定に戻す」を並べる。メニューバーが出ている間（`menubar` レイアウト・幅 900px 超・入りきる）はヘッダーのメニューバーの「表示」に、それ以外（サイドバー・ドック、900px 以下、入りきらずドロワーに代わっているとき）はページ見出しの横の「表示」ボタンになり、いつも 1 か所にだけある。ページがシェルへメニューを渡す汎用の口として `#lib/pageViewMenu.svelte.ts`（`(app)/+layout.svelte` が context で持つ）と `PageViewMenu.svelte` を足した。文言キー: `dashboard.viewMenu` / `dashboard.resetLayout` / `shell.pageMenuNav` を足し、使わなくなった `dashboard.dockToolbarAria` / `dashboard.dockedAlwaysVisible` / `dashboard.reset` を消した。visual の基準画像（ダッシュボードを写すもの）は再生成が要る。

#### 追加（minor）: dock-svelte に表示メニュー用の一覧と表示・非表示の口、ドックから隠した pane の元の場所への復帰（#663 ①-A）

- `@banto/dock-svelte` に追加: `DockState.panels`（reactive。全 pane の `{ id, title, icon?, placement, visible }` を id を初めて見た順に）・`DockState.show` / `showPlacement` / `showTabSwitch` / `dismiss` / `isVisible`、`DockHost` の `showPanel(id)` と `setPanelVisible(id, visible)`（外す = ✕ と同じく `keepMounted` は hide・それ以外は close で `beforePanelChange` に聞く。`capabilities` の `close: false` は `refused`）、純関数 `captureDockSlot` / `restoreDockSlot`、型 `DockPanelInfo` / `DockSlot`。docked の pane を ✕・`hidePanel`・`closePanel` で隠すと、閉じた浮動 window に元の場所（タブグループと位置、または分割の側と割合）を `FloatingWindow.dockSlot` として覚え、`showPanel` / `dock.show` でそこへ戻す（場所が消えていれば浮動で開く。タブグループへ選択中のタブとして戻すときは、それまで選択中だった pane からの `tab-switch` としてタブのクリックと同じく先に聞き、IME 変換中は待つ）。`dockSlot` は任意のプロパティで layout の `version` は 2 のまま（古い JSON はそのまま読める）。`dock.isOpen` / `open` / `close` は従来どおり浮動 window だけを見る（`open` はドックから隠した pane を浮動で開き、覚えた場所を捨てる）。修正: `dock.ensureWindow` が docked の id を浮動として重複して足していた。

#### 追加（minor）: ui の HeaderNav に操作を並べるメニューの項目（#663 ①-B）

- `@banto/ui` の `HeaderNav` に、操作を並べるメニューの項目 `{ kind: 'menu', id, label, items: HeaderNavMenuItem[] }` を足した（#663 ①-B。デスクトップのアプリの「表示」メニューの土台）。項目は `action`・`checkbox`（`menuitemcheckbox`。選んでも閉じない）・`separator` で、ui の `Menu` / `MenuItem` で描く。メニューの項目は「その他」へ移らず上段に残る（`fitCount` に任意の `pinned` を足した）。型 `HeaderNavMenuItem` と `headerNavEntryPinned` を公開。既存の `link` / `group` の挙動は変わらない。ui-demo の HeaderNav の見本に「表示」メニューを足した（visual の基準画像 `ui-demo` は再生成が要る）。

## [7.5.0] - 2026-11-18

**v7.5.0 — `@banto/ui` の `ThreePaneLayout` を外から扱う 5 つの口（#655）と、`Tabs` の `hideSingleTab`（#659）。下流（banto-industrial）からの要請に応える追加。** 版の種類: minor（機能追加。公開 API の削除・改名は無い）。理由: `crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い（追加だけ）。追加の口はすべて任意で、渡さなければ見た目・挙動は変わらない。Rust・DB・テンプレートの変更は無い。
派生アプリへの影響: 依存のタグを `v7.4.0` から `v7.5.0` に上げるだけなら、コンパイルエラーになる変更は無い。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                             |
| -------------------------------- | ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v7.4.0` → `v7.5.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加のみ（`ThreePaneLayout` の `onToggle`・`leftToggleEl`/`rightToggleEl`・`leftOpen`/`rightOpen`・`leftDrawerModal`/`rightDrawerModal`・`narrowOverride`・スクリムの `data-three-pane-scrim`、`Tabs` の `hideSingleTab`）。Rust のクレートは版数のみ。 |
| B. コピーしたテンプレート        | なし | テンプレートの画面・辞書・`src-tauri` の変更は無い（版数のみ）。                                                                                                                                                                                                                                                                 |
| C. DB・設定・配布資産            | なし | migration の追加は無い。`tauri.conf.json` は版数のみ。`.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続。                                                                                                                                                                                                                |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`（ほかのパッケージ・クレートは版数のみ）。
- 更新: `v7.4.0` → `v7.5.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。既定の挙動は維持）:
  - `ThreePaneLayout`: `onToggle`、`leftToggleEl` / `rightToggleEl`（bindable、読むだけ）、`leftOpen` / `rightOpen`（既定 `true`、bindable）、`leftDrawerModal` / `rightDrawerModal`（既定 `true`）、`narrowOverride`、スクリムの `data-three-pane-scrim`。
  - `Tabs`: `hideSingleTab`（既定 `false`）。
- 移行注意（ソース互換の破壊）: 無い。
- 消費側への注意（型エラーにはならないが、確かめるもの）:
  1. **ThreePaneLayout の回避を外すとき**: 外から帯のボタンを探す・スクリムを当てる・Esc を横取りするなどの回避を入れていた場合は、新しい口に置き換えてから回避を外す（両方を残すと二重に動く）。非モーダルのドロワー（`*DrawerModal=false`）では、`*Open=false` で閉じたときのフォーカスの戻し先はアプリが決める。
  2. **`hideSingleTab` に置き換えるとき**: タブ列を CSS で隠していた回避（例: `.view-tabs.single`）を外す。無効のタブもタブの数に入る。2 つ以上のときは何も変わらない。
- 依存を上げずに留まれるか: できる（`v7.4.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 変更なし（`package.json`・`tauri.conf.json` の版数のみ）。取り込みは不要。

### C. DB・設定・配布資産

- マイグレーション: 追加なし。
- 設定キー・`tauri.conf.json`: 設定キーの追加は無い。`tauri.conf.json` は版数のみ。
- 配布物: 変更なし。
- 依存監査: `.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続（下の「セキュリティ」）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. `ThreePaneLayout`・`Tabs` を使う画面: 新しい口を渡さない限り、見た目・挙動は変わらないこと。回避を新しい口に置き換えた画面は、帯のボタン・狭い幅のドロワー（開閉・Esc・フォーカス）・タブ 1 つのときの表示を実際に操作して確かめる。
3. visual の基準画像（Linux で生成）の再生成が要る変更は無い見込み（どちらも既定で見た目が変わらない）。

### セキュリティ

- **RUSTSEC-2026-0459**（libsqlite3-sys 0.30.1 の同梱 SQLite）の `.cargo/audit.toml` での一時的な除外は、この版でも継続している。理由: sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けない。外す合図は、libsqlite3-sys 0.39 以上を許す sqlx のリリース（`cargo update -p libsqlite3-sys` で除外を外す）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `a8b311a6`、`workflow_dispatch`）: [run 44211880793](https://github.com/tyaro/banto/actions/runs/44211880793)（success）。
  - タグの push（`v7.5.0`、main の `a8b311a6`）: [run 44212084975](https://github.com/tyaro/banto/actions/runs/44212084975)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.2                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

### 変更の一覧

#### 追加（minor）: Tabs に hideSingleTab（#659）

- `@banto/ui` の `Tabs` に任意の `hideSingleTab?: boolean`（既定 `false`）を追加。`true` でタブが 1 つ（無効のタブも数に入れる）のとき、`role="tablist"` を描かず、パネルは同じ要素のまま `role`・`id`・`aria-labelledby`・`tabindex` だけを外す（空の枠に Tab で止まらない。タブの数が変わっても中身は作り直さない。無効な唯一のタブは従来どおり隠れ、既定（`keepMounted` なし）では中身も描かない）。`value`・`onchange` は従来どおり。2 つ以上では何も変わらない。

#### 追加（minor）: ThreePaneLayout を外から扱う 5 つの口（#655、#631 のフォロー）

- `@banto/ui` の `ThreePaneLayout` に追加（すべて任意。渡さなければ見た目・挙動は変わらない）:
  - `onToggle?: (side, open) => void`（帯のボタンで状態を変える直前に同期で呼ぶ。`open` は押した後の値）と、`leftToggleEl` / `rightToggleEl`（bindable、読むだけの出力。無いときは `undefined`）。
  - `leftOpen` / `rightOpen`（既定 `true`、bindable）。`false` でそのペインと帯のボタンを出さない（中身はアンマウント）。`leftCollapsed` / `rightCollapsed`（畳む＝中身は保つ）は変えない。出さない間は、そのペインのドロワーの開閉状態も閉じに戻る。
  - `leftDrawerModal` / `rightDrawerModal`（既定 `true`）。`false` で狭い幅のドロワーが非モーダルになる（中央は `inert` にならず、スクリムも出ず、開いてもフォーカスを奪わない。Esc で閉じるのはフォーカスがドロワーの中にあるときだけで、window では拾わない（中央のセル編集・検索欄の Esc でドロワーまで閉じない）。同時に 1 つは同じ）。
  - スクリムに `data-three-pane-scrim`（外から当ててよい属性として README に公開の約束。`role="presentation"` のまま）。
  - `narrowOverride?: boolean`。指定すると測った枠の幅より優先して狭い／広いを決める（`bind:narrow` も従う）。
- 消費側への注意: 型 `ThreePaneLayoutProps` に任意のプロパティが増えただけで、既存の呼び出しはそのまま動く。

## [7.4.0] - 2026-11-18

**v7.4.0 — users の楽観ロック（migration 0012・衝突のトースト）、`BantoTree`（`@banto/tree-svelte`）の 3 つの口（`selectionFollowsFocus`・`emptyChildren`・`data-depth`）。** 版の種類: minor（機能追加。公開 API の削除・改名は無い）。理由: `crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い（追加だけ）。ソース互換を壊しうる変更は 3 つあり、いずれも [docs/publishing.md](docs/publishing.md)「バージョニング規約」の運用上の例外（移行手順を「消費側への注意」に明記して minor）に当てはめた。(1) `banto_admin_services::users::UserSummary` に `version` フィールドが増えた（構造体リテラルで作るコードに影響）。(2) テンプレート（`src-tauri`）の `users_update_body`・`users_delete_body` に引数が増えた（公開パッケージ・クレートではない）。(3) migration 0012 は `users.version` 列の追加だけ（既存の行は書き換えない。前例 v1.7.0・v6.5.0・v7.2.0・v7.3.0）。
派生アプリへの影響: 依存のタグを `v7.3.0` から `v7.4.0` に上げるだけなら、`banto_admin_services::users::UserSummary` を構造体リテラルで作る・網羅的に分解するコードと、`UsersService` を使う派生アプリ（`users.version` 列が要る）を除き、コンパイルエラーになる変更は無い。コピーしたテンプレートを取り込む場合は、migration 0012、辞書のキー（追加 2 キー）、ユーザー管理画面の衝突の扱い、`users_update_body`・`users_delete_body` の引数が中心になる。`BantoTree` の追加の口は任意で、渡さなければ見た目・挙動は変わらない。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                         |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v7.3.0` → `v7.4.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加のみ（`BantoTree` の `selectionFollowsFocus`・`emptyChildren`・`TreeEmptyContext`・`data-depth`、`UsersService` の `*_checked_returning_previous`、REST の `version`）。`UserSummary` の `version` は構造体リテラルに影響する。 |
| B. コピーしたテンプレート        | あり | ユーザー管理画面の楽観ロックの配線（衝突のトースト）、`usersAdmin.ts`、辞書のキー（追加 2・削除 0）、migration 0012、`src-tauri` の `users_update_body`・`users_delete_body`。取り込みは任意。                                                                                                               |
| C. DB・設定・配布資産            | あり | migration 0012（`users.version` 列の追加。SQLite・PostgreSQL）。`tauri.conf.json` は版数のみ。`.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続。                                                                                                                                                    |

### A. 共通パッケージ・クレート

- 対象: `@banto/tree-svelte`・`banto-admin-services`・`banto-server`。
- 更新: `v7.3.0` → `v7.4.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。既定の挙動は維持）:
  - `@banto/tree-svelte`: `BantoTree` の `selectionFollowsFocus`・`emptyChildren`、型 `TreeEmptyContext`、各行の `data-depth`。
  - `banto-admin-services`: `UsersService::update_user_checked_returning_previous`・`delete_user_checked_returning_previous`、`UserSummary.version`。
  - `banto-server`: `PUT /api/users/{id}` の任意の `version`、`DELETE /api/users/{id}?version=N`。
- 移行注意（ソース互換の破壊）:
  1. **`UserSummary.version`**: `banto_admin_services::users::UserSummary` を構造体リテラルで作る・網羅的に分解するコードは `version` を足す（型検査で気づける）。TS 側の `UserSummary`（`usersAdmin.ts`、テンプレート）も同じ。
  2. **`users_update_body`・`users_delete_body` の引数 `version: Option<i64>`**（テンプレートの `src-tauri`。公開パッケージ・クレートではない）: 呼ぶ側は `None` を渡す。
- 消費側への注意（型エラーにはならないが、確かめるもの）:
  1. **migration 0012（`users.version`）**: `UsersService` を使う派生アプリは、先に `users.version` 列を足す（足さないと `list_users` などの SELECT が失敗する）。SQLite: `ALTER TABLE users ADD COLUMN version INTEGER NOT NULL DEFAULT 1;` PostgreSQL: `ALTER TABLE users ADD COLUMN version BIGINT NOT NULL DEFAULT 1;`（テンプレートの `core/migrations-*/0012_users_version.sql` と同じ）。
  2. **`version` を送らなければ従来どおり上書き**になる（`update_user`・`delete_user`・`*_returning_previous` のシグネチャは変えていない。楽観ロックは画面の配線を取り込んだ場合に働く）。
  3. **`BantoTree` の既定は変わらない**（`selectionFollowsFocus` の既定は `true`、`emptyChildren` を渡さなければ従来どおり）。行に `data-depth` が付くので、行の属性を完全一致で比べるテスト・スナップショットがあれば足す。
- 依存を上げずに留まれるか: できる（`v7.3.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 対象ファイル・ルート: `src/routes/(app)/users/+page.svelte`・`src/lib/banto/usersAdmin.ts`（衝突の扱いとトースト）、`core/src/rest/mod.rs`、`src-tauri/src/lib.rs`（`users_update`・`users_delete`・`users_update_body`・`users_delete_body`）、`messages/*.json`、`core/migrations-*/0012_users_version.sql`。
- 関連 PR・コミット: #651、#653。
- 手で取り込む変更（辞書のキー。**`messages/*.json` の差分をまとめて取り込む**。v7.3.0 の `ja.json` との比較では、削除は 0 キー、追加は 2 キー（`users.conflictNotSaved`・`users.conflictNotDeleted`。1089 → 1091）、値の書き換えは 0 キー。`en.json` も同じ結果）。
- 手で取り込む変更（そのほか）:
  - migration 0012（SQLite・PostgreSQL）を適用する。
  - ユーザー管理画面の衝突の扱い（保存の衝突はフォームを相手の最新値に戻してトースト、削除の衝突は一覧を読み直してトースト）。
  - `src-tauri` の `users_update`・`users_delete` に任意の `version` を通す。
- 派生側の独自変更と衝突しやすい箇所: ユーザー管理画面・`usersAdmin.ts`・`messages/*.json`・`src-tauri/src/lib.rs`。
- 取り込まなくても動くか: 動く見込み。A のタグを `v7.4.0` に上げるだけなら、テンプレートの取り込みは不要。ただし A の「移行注意」は A のタグに伴う。Git 依存での導入は下の「検証した組み合わせ」で確かめた（テンプレートを取り込まない派生アプリそのものでの確認は未実施）。
- 手本: 上記の `apps/admin-template/` のファイル。

### C. DB・設定・配布資産

- マイグレーション: 0012（`users.version` 列の追加。SQLite・PostgreSQL。既存の行は書き換えない。適用は起動時に自動）。コピーしたテンプレートと、`UsersService` を使う派生アプリが適用する。
- 設定キー・`tauri.conf.json`: 設定キーの追加は無い。`tauri.conf.json` は版数のみ。
- 配布物: 変更なし。
- 依存監査: `.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続（下の「セキュリティ」）。
- 戻せる条件: 新版を本番 DB で最初に起動するまで（以降はバックアップの復元）。migration 0012 を適用した DB は `_sqlx_migrations` に 12 が残り、0011 までしか持たない v7.3.0 のバイナリは起動時の migration の検証で拒否する見込み（0011 のときと同じ仕組みからの見込みで、未検証）なので、タグを戻すだけでは戻らない。起動前に DB のバックアップを取り、戻すときは [upgrading.md §4](docs/upgrading.md#4-db設定配布資産の移行) のとおり更新前のバックアップを復元する。
- 順序: A・B を先に完成 → 検証用 DB で migration 0012 を適用 → 本番。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. 辞書のキー（`messages/*.json`）の取りこぼしが無いこと（追加の 2 キーが画面に生のキーで出ない）。
3. Rust: `cargo check` / `cargo test`。migration 0012 の適用後、ユーザー管理で表示名・ロールを更新すると `version` が進むこと。同じユーザーを 2 か所で編集したとき、後から保存した側（保存・削除とも）に衝突のトーストが出ること。
4. `BantoTree` を使う画面: 新しい口（`selectionFollowsFocus`・`emptyChildren`）を渡さない限り、見た目・挙動は変わらないこと。
5. visual の基準画像（Linux で生成）の再生成が要る変更は無い見込み（`BantoTree` は既定で見た目が変わらず、users の楽観ロックは衝突時のトーストだけ）。違えば `visual-baselines.yml` を dispatch して再生成する。
6. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること（`usersAdmin.test.ts` の削除を scaffold に足した）。

### セキュリティ

- **RUSTSEC-2026-0459**（libsqlite3-sys 0.30.1 の同梱 SQLite）の `.cargo/audit.toml` での一時的な除外は、この版でも継続している。理由: sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けず、今は上げられない。見直しの条件: libsqlite3-sys 0.39 以上を許す sqlx のリリースが出たら `cargo update -p libsqlite3-sys` で上げ、除外を外す。派生アプリの `cargo audit` でも同じ警告が出る。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `b8b12b91`、`workflow_dispatch`）: [run 44195068546](https://github.com/tyaro/banto/actions/runs/44195068546)（success）。
  - タグの push（`v7.4.0`、main の `b8b12b91`）: [run 44195947297](https://github.com/tyaro/banto/actions/runs/44195947297)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.2                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

### 変更の一覧

#### 追加（minor）: BantoTree の 3 つの口（#653、#631 のフォロー）

- `@banto/tree-svelte` の `BantoTree` に追加（既定は従来どおりで、渡さなければ見た目・挙動は変わらない）:
  - `selectionFollowsFocus?: boolean`（既定 `true`）。単一選択で `false` にすると、上下・Home・End などの移動キーはフォーカスだけを動かし `onSelectionChange` を呼ばない。Space・Enter・クリックで選ぶ（Enter は選んだうえで従来の開閉・`onActivate` も行う）。`multi`・`none` は変わらない。
  - `emptyChildren?: Snippet<[TreeNode, TreeEmptyContext]>`。`children` が空配列の枝を開いたときの案内行。渡したときだけその枝に開閉の三角が付く。案内行は上下キーを素通りし、選択・チェックの対象にならず、`aria-disabled` の `treeitem`（`aria-level` は枝 + 1）。遅延読み込みの枝は読み込み完了後に 0 件のときだけ空とみなす。型 `TreeEmptyContext`（`{ depth }`）を export。
  - 各行に `data-depth`（0 始まり。`aria-level` - 1）を付け、外から当ててよい属性として公開の約束にした（README に記載）。案内行にも `data-depth` と `data-empty-children` が付く。

#### 追加（minor）: users の楽観ロック（#651、#638 の続き）

- **migration 0012（`users.version`）**: `ALTER TABLE users ADD COLUMN version`（SQLite `INTEGER NOT NULL DEFAULT 1`／PostgreSQL `BIGINT NOT NULL DEFAULT 1`）。既存の行を書き換えない列の追加なので minor（前例 0007 の `auth_epoch`・0011）。
- `banto_admin_services::users::UserSummary` に `version: i64` が増えた。表示名・ロールの更新（`update_user*`）が版を +1 する。パスワードの変更・リセットは版を上げない（`auth_epoch` だけが動く）。
- 版を受ける口は新関数 `UsersService::update_user_checked_returning_previous(id, display_name, role, expected_version)` と `delete_user_checked_returning_previous(id, acting_user_id, expected_version)`。`update_user`・`delete_user`・`*_returning_previous` のシグネチャは変えない（版なし＝従来どおり上書き）。期待する版が違えば `BantoError::Conflict`（`current` は相手の最新の `UserSummary`）。衝突は監査に残さない。
- REST: `PUT /api/users/{id}` の本文に任意の `version`、`DELETE /api/users/{id}?version=N`（不正は 400）。Tauri の `users_update`・`users_delete` に任意の `version`。
- テンプレートの画面: ユーザー管理で、保存の衝突はフォームを相手の最新値に戻してトースト、削除の衝突は一覧を読み直してトースト（辞書に `users.conflictNotSaved`・`users.conflictNotDeleted`）。基準の版は「フォームを開いた時点（または直近の保存成功）の版」で、一覧の読み直しでは動かない。
- 消費側への注意:
  1. `banto_admin_services::users::UsersService` を使う派生アプリは、先に `users.version` 列を足す（足さないと `list_users` などの SELECT が失敗する）。SQLite: `ALTER TABLE users ADD COLUMN version INTEGER NOT NULL DEFAULT 1;` PostgreSQL: `ALTER TABLE users ADD COLUMN version BIGINT NOT NULL DEFAULT 1;`（テンプレートの `core/migrations-*/0012_users_version.sql` と同じ）。
  2. `UserSummary` を構造体リテラルで作る・網羅的に分解するコードは `version` を足す（型検査で気づける）。TS 側の `UserSummary`（`usersAdmin.ts`）も同じ。
  3. `users_update_body`・`users_delete_body`（テンプレートの `src-tauri`）の引数に `version: Option<i64>` が増えた。呼ぶ側は `None` を渡す。

## [7.3.0] - 2026-11-17

**v7.3.0 — items の楽観ロック（migration 0011・新しいエラー種別 `conflict`・衝突のダイアログ）、LAN ブラウザの切断の検出と帯（`admin-core` の接続状態・タイムアウト）、3 つ目の表示密度 `touch` とキオスクの dashboard、3 ペインの枠 `ThreePaneLayout`（`@banto/ui`）・`BantoTree` の拡張、`MenuItem` のチェックボックス、監査の主体を受ける `record_write_as` / `record_denied_as`。** 版の種類: minor（機能追加。公開 API の削除・改名は無い）。理由: `crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い（追加だけ）。ソース互換を壊す変更は 4 つあり、いずれも [docs/publishing.md](docs/publishing.md)「バージョニング規約」の運用上の例外（移行手順を「消費側への注意」に明記して minor）に当てはめた。(1) `ThemeDensity` に `'touch'` が増えた。(2) エラー種別 `conflict`（Rust の `BantoError::Conflict`・TS の `ErrorBody`）が増えた。(3) `ItemsService::delete_returning_previous` に引数が、`ItemInput.version` にフィールドが増えた。(4) migration 0011 は `items.version` 列の追加だけの追加（既存の行は書き換えない。前例 v1.7.0・v6.5.0・v7.2.0）。
派生アプリへの影響: git 依存のタグを `v7.2.0` から `v7.3.0` に上げるだけなら、`ErrorBody` / `BantoError` / `ThemeDensity` を網羅的に扱う箇所と、テンプレート（`admin_template_core`）の `ItemsService`・`ItemInput` を使う箇所を除き、コンパイルエラーになる変更は無い。items の楽観ロックを使うには migration 0011 が要る。コピーしたテンプレートを取り込む場合は、migration 0011、辞書のキー（追加 87 キー・削除 2 キー）、`ResourceListPage.svelte` の列メニュー、楽観ロックの配線、切断の帯が中心になる。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                   |
| -------------------------------- | ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v7.2.0` → `v7.3.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加のみ（`ThreePaneLayout`・`MenuItem kind="checkbox"`・`BantoTree` の `label` ほか・`ThemeDensity` の `'touch'`・接続状態のストア・`CellEdit.baseRow`・`record_write_as`）。エラー種別 `conflict` と `ThemeDensity` の `'touch'` は網羅的な分岐に影響する。 |
| B. コピーしたテンプレート        | あり | 楽観ロックの配線、切断の帯、列メニューの置き換え、3 ペインの見本、touch 密度、辞書のキー（追加 87・削除 2）、migration 0011。取り込みは任意。                                                                                                                                                                                          |
| C. DB・設定・配布資産            | あり | migration 0011（`items.version` 列の追加。SQLite・PostgreSQL）。`tauri.conf.json` は版数のみ。`.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続。                                                                                                                                                                              |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`・`@banto/theme`・`@banto/charts`・`@banto/grid-svelte`・`@banto/admin-core`・`@banto/dock-svelte`・`@banto/tree-svelte`・`banto-core`・`banto-server`。
- 更新: `v7.2.0` → `v7.3.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。既定の挙動は維持）:
  - `@banto/ui`: `ThreePaneLayout` 一式（`ThreePaneLayoutProps`・`PaneFitInput`・`clampPaneWidth` / `fitPaneWidths` / `paneMaxWidth` / `isNarrowWidth`・`THREE_PANE_DEFAULTS`・`UiMessages` の 4 キー）、`MenuItem` の `kind?: 'radio' | 'checkbox'`・`title?`、`SurfaceCard` の `tone`。
  - `@banto/theme`: 表示密度 `touch`（`ThemeDensity` に `'touch'`）、`--banto-font-size-3xl`・`--banto-dock-button-size`・`--banto-tree-toggle-size`・`--banto-card-*`。
  - `@banto/tree-svelte`: `BantoTree` の任意の prop 3 つ（`label` ほか）。
  - `@banto/admin-core`: 切断の判別・タイムアウト・接続状態（`isNetworkError`・`createConnectionMonitor`・`timeoutMs`・`onRequestResult` ほか）、楽観ロック（`DeleteOneOptions`・`createFormResource` の `handlesConflict`・`conflictOf`・`FormConflict` ほか）、`createFormResource` の `submitErrorMessage`。
  - `@banto/grid-svelte`: `CellEdit.baseRow`。
  - `banto-server`: `routes::{AuditActor, record_write_as, record_denied_as}`。
  - `banto-core`: エラー種別 `BantoError::Conflict`。
- 移行注意（ソース互換の破壊）:
  1. **エラー種別 `conflict`**: Rust の `BantoError`・`ErrorBody` に `Conflict` が、TS の `ErrorBody` に `kind: 'conflict'` が増えた。網羅的な `match`・`switch (body.kind)` に `conflict` を足す。自前の `ERROR_KINDS` の Set があれば `'conflict'` を足す（無いと `other` に落ちる）。
  2. **`ThemeDensity` の `'touch'`**: `ThemeDensity` を網羅的な `switch` で扱うなら `'touch'` の分岐を足す（型検査で気づける）。`app.html` の first-paint スクリプトを持つ派生アプリは `touch` を通す（`density === 'compact' || density === 'touch'`）。
  3. **`ItemsService::delete_returning_previous` の引数 `expected_version: Option<i64>`、`ItemInput.version`**（テンプレートの `admin_template_core`。公開パッケージ・クレートではない）: `ItemInput` を構造体リテラルで作るなら `version: None` を足し、`delete_returning_previous` の呼び出しに `None` を渡す。
- 消費側への注意（型エラーにはならないが、確かめるもの）:
  1. **データ要求の `fetch` の init に `signal` が付くようになった**（`createHttpDataProvider` の `timeoutMs`、既定 20 秒）。init を完全一致で比べるテストは `signal: expect.any(AbortSignal)` を足す。
  2. **`CellEdit` に任意の `baseRow` が増えた**（grid-svelte。インライン編集で編集を開いた時点の行）。完全一致で比べるテストは `baseRow` を足す。
  3. **`DataProvider.deleteOne` の第 3 引数 `options?: DeleteOneOptions`**: 自前の `DataProvider` 実装はそのまま動く（引数の追加は任意）。
  4. **`version` を送らなければ従来どおり上書き**になる（楽観ロックは画面の配線を取り込んだ場合に働く）。
  5. **migration 0011（`items.version`）**: 共通クレートだけを更新する派生アプリでも、`Item.version` を使うなら先に列を追加する。
  6. **コンパクト密度の余白トークン `--banto-space-3`〜`-6` が 1 段下の値になった**（見た目の変更）。
- 依存を上げずに留まれるか: できる（`v7.2.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 対象ファイル・ルート: `ResourceListPage.svelte`（列メニューを `Menu`＋`MenuItem kind="checkbox"` に置き換え）、items の詳細フォーム・一覧のセル編集・範囲貼り付け・削除（楽観ロックの配線と衝突のダイアログ）、切断の帯（`server` モードのみ）、`/tree/workspace`（3 ペインの見本）、`core/src` の items・`messages/*.json`、`core/migrations-*/0011_items_version.sql`、`app.html` の first-paint スクリプト。
- 関連 PR・コミット: #638（PR-1・PR-2）、#637（PR-1・PR-2）、#631、#624、#623、#646、#647。
- 手で取り込む変更（辞書のキー。**`messages/*.json` の差分をまとめて取り込む**。v7.2.0 の `ja.json` との比較では、削除は 2 キー（`resource.groupByLabel`・`settings.running`。どちらも未使用）、追加は 87 キー（1004 → 1089）、値の書き換えは 0 キー。`en.json` も同じ結果）。自分の画面で削った 2 キーを使っているなら、自分の辞書に残す。
- 手で取り込む変更（そのほか）:
  - migration 0011（SQLite・PostgreSQL）を適用する。
  - **`ResourceListPage.svelte` の差分を取り込む**（列メニュー。`role=menu`＋`menuitemcheckbox`。grid-svelte の `ColumnsMenu` は公開部品のまま）。
  - items の楽観ロックの配線（手順は [docs/recipes/add-resource.md](docs/recipes/add-resource.md)「楽観ロック」）。
  - 切断の帯（手順は [docs/recipes/lan-access.md](docs/recipes/lan-access.md)）。
  - 表示密度 `touch`（設定の「表示密度」）。
- 派生側の独自変更と衝突しやすい箇所: `ResourceListPage.svelte`・items の詳細フォーム・`messages/*.json`・`core/src` の items・`app.html`。
- 取り込まなくても動くか: 動く見込み。A のタグを `v7.3.0` に上げるだけなら、テンプレートの取り込みは不要。ただし A の「移行注意」は A のタグに伴う。Git 依存での導入は下の「検証した組み合わせ」で確かめた（テンプレートを取り込まない派生アプリそのものでの確認は未実施）。
- 手本: 上記の `apps/admin-template/` のファイル。

### C. DB・設定・配布資産

- マイグレーション: 0011（`items.version` 列の追加。SQLite・PostgreSQL。既存の行は書き換えない。適用は起動時に自動）。コピーしたテンプレートと、`Item.version` を使う派生アプリが適用する。
- 設定キー・`tauri.conf.json`: 設定キーの追加は無い。`tauri.conf.json` は版数のみ。
- 配布物: 変更なし。
- 依存監査: `.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続（下の「セキュリティ」）。
- 戻せる条件: 新版を本番 DB で最初に起動するまで（以降はバックアップの復元）。migration 0011 を適用した DB は `_sqlx_migrations` に 11 が残り、0010 までしか持たない v7.2.0 のバイナリは起動時の migration の検証で拒否する見込みなので、タグを戻すだけでは戻らない。起動前に DB のバックアップを取り、戻すときは [upgrading.md §4](docs/upgrading.md#4-db設定配布資産の移行) のとおり更新前のバックアップを復元する。
- 順序: A・B を先に完成 → 検証用 DB で migration 0011 を適用 → 本番。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. 辞書のキー（`messages/*.json`）の取りこぼしが無いこと（画面に生のキーが出ない）。設定の「表示密度」で「タッチ」を選べること。
3. visual の基準画像（Linux で生成）の更新が要るか。この版では `/tree/workspace`・コンパクト密度の dashboard（`LineChart` の x 軸）・キオスクの dashboard・一覧の「列」メニュー（`e2e/visual/columns-checkbox.spec.ts`）が対象。
4. Rust: `cargo check` / `cargo test`。migration 0011 の適用後、items の更新が `version` を進めること。同じ行を 2 か所で編集したとき、後から保存した側に衝突のダイアログが出ること。
5. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。

### セキュリティ

- **RUSTSEC-2026-0459**（libsqlite3-sys 0.30.1 の同梱 SQLite）の `.cargo/audit.toml` での一時的な除外は、この版でも継続している。理由: sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けず、今は上げられない。見直しの条件: libsqlite3-sys 0.39 以上を許す sqlx のリリースが出たら `cargo update -p libsqlite3-sys` で上げ、除外を外す。派生アプリの `cargo audit` でも同じ警告が出る。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `ffffe2ed`、`workflow_dispatch`）: [run 44100460025](https://github.com/tyaro/banto/actions/runs/44100460025)（success）。
  - タグの push（`v7.3.0`、main の `ffffe2ed`）: [run 44100746626](https://github.com/tyaro/banto/actions/runs/44100746626)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.2                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

### 変更の一覧

- **banto-server**: 監査の記録に、主体と `origin` を引数で受ける公開関数を追加（#647。**公開 API の追加（minor）**、既存の挙動は不変）。`routes::{AuditActor { username, role }, record_write_as, record_denied_as}`。`record_write_as(audit, actor: Option<AuditActor>, origin, action, resource, entity_id, detail)` は `result = "ok"` の行を書き、API キー・MCP など、セッションの bearer ではない主体や REST 以外の経路から使える（`actor` が `None` なら主体の列は NULL）。`record_denied_as(audit, actor, origin, resource, detail)` は `require_role_at_least` が書く `denied` 行（`action = "denied"`・`entity_id` 無し・`result = "denied"`）と同じ形。既存の `record_write` は `record_write_as(…, "rest", …)` の薄い包みに、`require_role_at_least` は `record_denied_as` 経由にしたので、書かれる行の各列は従来と同じ。
- **ui**: 閉じた `Menu` の中で、選択中の `MenuItem` のチェックの印（`visibility: visible`）が見えないまま残り、メニューの下にある要素のクリックを横取りする不具合を修正（印を `visibility: inherit` に）。項目の多いチェックボックスのメニュー（一覧の「列」）で、閉じた後にグリッドの先頭行を押せなくなっていた。あわせて、`Menu` の矢印・Home・End のフォーカス移動を項目の現在の DOM 順にした（キー付き each で項目が並べ替わると、マウント順のままずれていた。列を並べ替えた後の「列」メニュー）。
- **admin-template**: 一覧画面の「列」を `@banto/ui` の `Menu`＋`MenuItem kind="checkbox"` に置き換えた（`ResourceListPage.svelte`。grid-svelte の `ColumnsMenu` は公開部品のまま変えておらず、テンプレートが使わなくなっただけ）。**派生アプリへの注意**: `ResourceListPage.svelte` の差分を取り込む。列メニューは `role=menu`＋`menuitemcheckbox` になり、選んでも閉じない（件数 `3/5` の表示、最後の 1 列の無効化と理由の `title`、client/server で列の一覧が切り替わる動作は従来どおり）。辞書キーの追加なし。`e2e/visual/columns-checkbox.spec.ts` を新しい形に合わせて書き換えた（native checkbox の寸法の確認は外れた）。
- **ui**: `MenuItem` にチェックボックスの形を追加（`kind?: 'radio' | 'checkbox'`・`title?: string`。**公開 API の追加（minor）**、既定の動きは不変）。`kind="checkbox"` かつ `checked` 指定で `role="menuitemcheckbox"`＋`aria-checked`、選んでもメニューを閉じず（`onSelect()` のみ・フォーカスはその項目に残る）、radio と普通の項目は従来どおり閉じる。`title` は button の `title` に出る（無効な項目の理由など）。ui-demo の Menu の見本に例を追加。
- **admin-template**: 使われていない辞書のキー `resource.groupByLabel`（#576 で「表示」メニューの `resource.groupByMenu` に置き換わった）と `settings.running`（接続の状態の文言を bind ごとに分けたときから未使用）を `messages/ja.json`・`en.json` から消した。画面の見た目・動きは不変。派生アプリが自分の画面でこれらのキーを使っていれば、自分の辞書に残すこと。ADR 索引の「ADR 化候補」から、ADR-0030 で記録済みの「リソースのルートを動的化しない」の項を外した（ADR-0030 の決定どおり）。

- **admin-template / admin-core / grid-svelte**: items の楽観ロックを画面に配線（#638 PR-2。**公開 API の追加（minor）**、省略時の動きは不変）。詳細フォームと一覧のセル編集・範囲貼り付けが行の `version` を送り、削除も `deleteOne(…, { version })`。保存が衝突したら、詳細フォームは差分のダイアログ（相手が変えた欄の「相手の値／あなたの値」、「相手の値を採る／自分の値で上書き／項目ごとに選ぶ」。送り直しは相手の `version` で、また衝突すれば再表示）、一覧はその行を最新値に戻して「他の人が変更したため保存しませんでした」（貼り付けは件数）、削除は「他の人が変更したため削除しませんでした」と知らせて最新値を表示。一覧のセル編集が送る `version` は編集を開いた時点の行のもの（SSE の再取得で他人の新しい版が届いても、その版では送らない）で、自分の保存の成功で進んだ版だけを追う（連続のセル編集・貼り付けは衝突しない）。grid-svelte: `CellEdit` に任意の `baseRow`（インライン編集で、編集を開いた時点の行。`row` は従来どおりコミット時に読み直した行。完全一致で比べるテストは `baseRow` を足す）。admin-core: `createFormResource` の `handlesConflict`、`SubmitResult` の失敗に任意の `conflict`、`FormResource.lastError`・`remove(options?)`、`conflictOf(err)`・型 `FormConflict`。新規文言 `resource.conflict*`（ja/en）。手順は [docs/recipes/add-resource.md](docs/recipes/add-resource.md)「楽観ロック」。Refs #638
- **admin-template / banto-core / banto-server / admin-core**: items に楽観ロックを追加（#638 PR-1。**minor**。消費側への注意あり）。migration `0011_items_version.sql`（sqlite・postgres。`items.version` 列の追加のみで既存の行は書き換えない。適用は起動時に自動）。`Item.version`（作成時 1、更新ごとに +1。CSV 取り込みは上書きのまま +1）、`ItemInput.version`（任意）と `DELETE /api/items/{id}?version=N`・Tauri `items_delete` の任意の `version` で比べ、違えば新しいエラー種別 `conflict`（REST 409、`{ kind: "conflict", message, current }`。`current` は相手の最新のレコード）。**`version` を送らなければ従来どおり上書き**（画面の配線と衝突のダイアログは下の PR-2）。衝突した更新・削除は監査に残さない（ほかの失敗と同じ）。監査の差分に `version` は出さない。`DataProvider.deleteOne` に任意の第 3 引数 `options?: DeleteOneOptions`（`{ version? }`）、InMemory も同じ規則。**消費側への注意**: Rust の `BantoError`・`ErrorBody` に `Conflict` が、TS の `ErrorBody` に `kind: 'conflict'` が増えたので、網羅的な `match`・`switch (body.kind)` に `conflict` を足す。自前で `ERROR_KINDS` の Set を持つなら `'conflict'` を足す（無いと `other` に落ちる）。自前の `DataProvider` 実装はそのまま動く（引数の追加は任意）。`ItemsService::delete_returning_previous` に引数 `expected_version: Option<i64>` が増え、`ItemInput` を構造体リテラルで作るなら `version: None` を足す。

- **admin-template / admin-core**: LAN ブラウザ（`server` モードのみ）に切断の帯を追加（#637 PR-2）。ヘッダー直下に「サーバーに接続できません。再接続しています…」/「ネットワークに接続されていません」＋「再読み込みすると、編集中の内容は消えます」＋「再試行」（セッション確認を 1 回）。復帰（応答・SSE の再接続・`online`）で帯が消え「再接続しました」を 1 回。画面の読み直しは SSE の再接続のときは二重にせず、要求・`online` のときだけ `invalidateAll` を 1 回（連続復帰はクールダウンで間引く）。切断で保存が失敗したときはフォームの入力・グリッドの編集中の値を残し、トーストを「接続できないため保存できませんでした。接続が戻ったら、もう一度保存してください。」に分ける（それ以外の失敗の文言は不変）。Tauri・デモでは出ない。**公開 API の追加（minor）**: `createFormResource(resource, id, { submitErrorMessage })`・型 `FormResourceOptions`（省略時の動きは不変）。新規文言 `connection.*`（ja/en）。手順は [docs/recipes/lan-access.md](docs/recipes/lan-access.md)。同時編集の検出は #638。Refs #637
- **admin-core**: 切断の判別・タイムアウト・接続状態のストアを追加（#637 PR-1。**公開 API の追加（minor）**、既存の kind・文言は不変）。`ProviderError` に任意の `networkFailure`（`'network' | 'timeout'`）と判定関数 `isNetworkError(e)`（`ErrorBody` の kind は増やさない）。`createHttpDataProvider` に `timeoutMs`（既定 `DEFAULT_REQUEST_TIMEOUT_MS` = 20 秒、本文の読み込みまで含む、`0` で無効）と `onRequestResult`（`HttpRequestResult`。4xx/5xx も「応答あり」）、`createHttpAuthProvider` に `resolveTimeoutMs`（既定 0）と `onRequestResult`（`resolve()` だけ）。`EventSubscriptionHooks.onDisconnected`（開いていた SSE を失ったとき 1 回）と `connectEvents(provider, { connection })`。`createConnectionMonitor()`（`online | reconnecting | offline`・最後の失敗と成功の時刻・`recoveries`・`onRecovered`。SSE の切断・連続 2 回のネットワーク失敗・`offline` イベントで切断、応答・SSE の復帰で復帰、古い要求の結果は捨てる。判定は純関数 `nextConnectionState`・`connectionStatusOf`）。ポーリングはしない。注意: データ要求の `fetch` の init に `signal` が付くようになった（init を完全一致で比べるテストは `signal: expect.any(AbortSignal)` を足す）。画面の帯と配線は PR-2。Refs #637
- **admin-template**: 3 ペインの見本 `/tree/workspace` の枠を画面の高さいっぱいにし（シェルの縦の余りを表す private な CSS 変数 `--banto-shell-main-block-inset` をページが引いて高さを決め、枠は残りを埋める。ドックの位置・kiosk・900px 以下に追随。下限 26rem）、右ペインに見出し（h2）を追加した（#631。**公開 API は変えない（patch）**）。`/tree/workspace` の visual 基準画像（Linux）の再生成が要る
- **admin-template / tree-svelte**: 3 ペインの画面の型の見本 `/tree/workspace` を追加（#631 PR③。`/tree` デモに含まれ、ツリーデモと一緒に scaffold で消える。**アプリ層のデモなので公開 API は変えない（patch）**）。左ツリー（バッジ・右クリックメニュー）・中央の固定タブ「一覧」「設定」・右の行詳細。選んだ対象・タブ・行を URL（`?target=&tab=&row=`、対象は push・タブと行は replace）に持ち、設定が未保存のときはタブの切り替え・別の対象・戻る/進む・別ページへの遷移で確認ダイアログを出す（キャンセルでツリーの強調・タブ・フォーカスも元に戻る）。各ペインの中身は枠に依存しない独立した部品。手順は [docs/recipes/three-pane-screen.md](docs/recipes/three-pane-screen.md)。あわせて `BantoTree` に任意の `selection` prop を追加（ホスト主導の選択。**公開 API の追加（minor）**、省略時の動きは不変）。`/tree/workspace` の visual 基準画像（Linux）の追加が要る
- **tree-svelte**: `BantoTree` に任意の prop を 3 つ追加（#631 PR②、banto-hub の `TreeView` から還元。**公開 API の追加（minor）**、既存の動きは不変）。`label`（`Snippet<[node, TreeLabelContext]>`。ラベルの見た目だけを差し替えてバッジを描ける。アクセシブル名は `node.label` のまま。編集中は入力欄、tree-grid は先頭列に効く）、`onContextMenu(node, {x, y})`（マウス右クリック・ContextMenu キー・Shift+F10 で通知。指定時だけ既定メニューを抑止。選択は動かさず、フォーカスだけ行へ移す）、`autoExpandNewRoots`（既定 false。初回と後から増えたルートを一度だけ展開し、ユーザーが閉じたルートは `nodes` の差し替えで再び開かない）。型 `TreeLabelContext` を追加。`/tree` デモに使用例を追加。
- **theme / dock / tree**: touch 密度で固定の小さい操作部品が育たず押しにくい問題を修正（#624）。dock の窓ボタン（22px / 20px）とツリーの開閉ボタン（20px）を `--banto-control-height-sm`（40px）に、dock のタイトルバーを 40px にした（新トークン `--banto-dock-button-size`・`--banto-tree-toggle-size`・touch 密度でのみ設定。標準・コンパクトは不変）。ロゴ（26px）は装飾のため据え置き。
- **theme**: 3 つ目の表示密度 `touch`（タッチ。`data-banto-density='touch'`）を追加（#624 PR-1）。操作高 `--banto-control-height` 48px（`-lg` 52px・`-sm` 40px）、グリッド行高 52px・ヘッダ 56px、root の文字サイズ 16px（rem の型スケールごと上がる。`space-*` の値は変えないが rem なので連れて約 14% 大きくなる）、シェルのヘッダ 56px・ランチャー項目 48px。**公開 API の追加（minor）**: `ThemeDensity` が `'standard' | 'compact' | 'touch'` になる。`ThemeDensity` を網羅的な `switch` で扱う派生アプリは `'touch'` の分岐の追加が要る（型検査で気づける）。`isThemeDensity('touch')` は真になり、設定の「表示密度」に「タッチ」が増える。派生アプリが `app.html` の first-paint スクリプトを持つなら `touch` を通す（`density === 'compact' || density === 'touch'`）。
- **charts**: 横向き `BarChart` の値軸の目盛り（`100,000` など）が、文字が大きいとき（touch 密度・キオスクの狭い幅）に重なる不具合を修正。原点（先頭）と末尾のラベルは残し、間を等間隔に間引く（グリッド線は全 tick のまま）。`ScatterChart` は右端の x 目盛り（`¥250` など）が右余白 16px 固定で欠けていたので、末尾ラベルの幅から右余白を決める。
- **dashboard / theme**: キオスク表示（`settings.kiosk`）で dashboard の KPI を大きくする（#624 PR-2。数字 48px・ラベル 16px・アイコン 56px、タイルの最小幅 280px。375px では数字を 9vw に縮める）。`@banto/theme` に文字サイズのトークン `--banto-font-size-3xl`（48px）を追加（公開 API の追加）。キオスクの dashboard の visual 基準画像（Linux）は再生成が要る
- **charts**: `LineChart` の x 軸で、末尾（右端寄せ）のラベルと手前のラベルが重なる不具合を修正。ラベルの推定幅で重なりを判定し、末尾を残して手前の目盛りを間引く（純関数 `dropCollidingTicks`）。コンパクト密度の dashboard の visual 基準画像（Linux）は再生成が要る
- **charts**: 文字が大きいとき（touch 密度）に x 軸の末尾ラベルが右端で欠ける不具合を修正（#624）。`Histogram`・`GanttChart` は右余白を末尾の目盛りラベルの幅から決める（既定の 16px 以上、`margins.right` の指定は下回らない）。縦向き `BarChart`（積み上げ・グループ含む）のカテゴリラベルは、多いか文字が大きく重なるとき先頭と末尾を残して間引く（棒とグリッド線は全カテゴリのまま。純関数 `thinCategoryLabels`）。visual 基準画像（Linux）は再生成が要る

- **theme**: コンパクト密度（`data-banto-density='compact'`）で余白トークン `--banto-space-3`〜`--banto-space-6` を 1 段下の値にした（#623 PR-1。D3 を案 a に変更。文字の段は変えない）。見た目の変更で公開 API は変わらない。`MenuItem` のチェック枠は余白トークンから `1rem` へ（標準密度では見た目不変）
- **ui**: 3 ペインの枠 `ThreePaneLayout` を追加（#631 PR-1。**公開 API の追加（minor）**: `ThreePaneLayout`・型 `ThreePaneLayoutProps`・`PaneFitInput`・純関数 `clampPaneWidth` / `fitPaneWidths` / `paneMaxWidth` / `isNarrowWidth`・`THREE_PANE_DEFAULTS`、`UiMessages` のキー `threePaneLeft` / `threePaneRight` / `threePaneResizeLeft` / `threePaneResizeRight`）。左（対象の選択）・中央（帯に左右の開閉ボタンと対象名）・右（選んだ行の詳細）をスニペットで受け、広い幅では左右を畳め、境界（`role="separator"`）をドラッグか ←→・Home・End で幅を変える（幅は bindable、中央の最小幅を守って左右が縮む）。枠自身の幅が 900px 以下（`narrowBreakpoint`）では左右がドロワー（Esc・背景のクリックで閉じ、フォーカスは開いたボタンへ戻る）。ui-demo に見本を追加。
- **ui**: `SurfaceCard` に `tone`（`primary` / `default` / `subtle`、既定は従来の見た目）を追加し、カードの面を 3 段に（トークン `--banto-card-*`、dashboard の KPI 行・主役チャート・標準カードへ適用）（#623 PR-2）

## [7.2.0] - 2026-11-17

**v7.2.0 — ナビの「メニューバー」表示（`@banto/ui` の `HeaderNav`、テンプレートの `ShellMenubar`・ナビのグループ）、レコード履歴の充実（添付の追加・削除、`items`・`users` の create/delete と `users` の update の差分）、ログイン画面の接続先・版・お知らせ、監査表への生成列と索引（migration 0010）。** 版の種類: minor（機能追加。公開 API の削除・改名は無い）。理由: `crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い（追加は `@banto/ui` の `HeaderNav` 一式ほか）。監査 `detail` の形の追加（`changes`・`parentResource`・`parentId`）と汎用 `SettingsService::set` / `set_many` の `login.notice` 拒否は、追加または運用上の挙動変更で、[docs/publishing.md](docs/publishing.md)「バージョニング規約」の運用上の例外（移行手順を「消費側への注意」に明記して minor）に当たる。migration 0010 は既存の列・行を変えない追加（生成列と索引）で、同じ規約の「DB の migration の扱い」により minor（前例 v1.7.0・v6.5.0。旧版へ戻すには更新前のバックアップの復元が要る点は C 節の「戻せる条件」）。既存のデータを書き換える・消す変更は無い。
派生アプリへの影響: git 依存のタグを `v7.1.0` から `v7.2.0` に上げるだけなら、コンパイルエラーになる変更は無い。ただし監査の新フィルタ（`recordResource`・`recordId`）を使うには `audit_log` の生成列と索引（migration 0010）が要る。`users` の `update` の監査 `detail` を読む処理、`login.notice` を汎用の設定 API で書く処理があれば確かめる。コピーしたテンプレートを取り込む場合は、migration 0010、辞書のキー（追加 38 キー・書き換え 1 キー）、メニューバー表示の配線が中心になる。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| -------------------------------- | ---- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v7.1.0` → `v7.2.0`（npm と Rust を同じタグに）。API の削除・改名は無い。追加のみ（`HeaderNav`・`LauncherItem.separatorBefore`・`--banto-shell-menubar-*`・`SettingsService` のお知らせ操作・`DockHost.iconContent`・`UsersService::update_user_returning_previous` / `delete_user_returning_previous`・監査一覧の `recordResource` / `recordId` フィルタ）。監査 `detail` の形と `login.notice` の扱いに注意（下の「消費側への注意」） |
| B. コピーしたテンプレート        | あり | メニューバー表示（`ShellMenubar`・ナビのグループ）、レコード履歴の添付・create/delete・users の差分、ログイン画面のお知らせ、glass の調整、辞書のキー（追加 38・書き換え 1）、migration 0010。取り込みは任意（メニューバーは選ばなければ見た目は変わらない）                                                                                                                                                                            |
| C. DB・設定・配布資産            | あり | migration 0010（監査表の生成列 `record_resource`・`record_id` と複合索引。PostgreSQL は既存の監査表を書き直す）。設定キー `login.notice` が増えた（汎用の設定 API では書けない）。`tauri.conf.json` は版数のみ。`.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続                                                                                                                                                               |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`・`@banto/theme`・`@banto/charts`・`@banto/grid-svelte`・`@banto/admin-core`・`@banto/attachments`・`@banto/report`・`@banto/dock-svelte`・`@banto/tree-svelte`・`banto-core`・`banto-storage`・`banto-admin-services`・`banto-server`。
- 更新: `v7.1.0` → `v7.2.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。既定の挙動は維持）:
  - `@banto/ui`: `HeaderNav`・`headerNav*`（`fitCount`・`headerNavTopRowTarget` など）・`HeaderNavLink`・`HeaderNavEntry`、`LauncherItem.separatorBefore`。
  - `@banto/theme`: `--banto-shell-menubar-*`（5 トークン）。
  - `@banto/dock-svelte`: `DockHost.iconContent`（保存済みのアイコン文字列をアプリ側で描く任意の snippet。省略時は従来どおり文字のまま）。
  - `banto-admin-services`: `SettingsService` のお知らせ操作、`UsersService::update_user_returning_previous`・`delete_user_returning_previous`、users の detail 生成関数（`users::user_update_detail` ほか）、監査一覧の `recordResource`・`recordId` フィルタ。
  - テンプレート（B）の `admin_template_core`: `ItemsService::delete_returning_previous`（公開パッケージ・クレートではない）。
- 移行注意（ソース互換の破壊）: 無い。
- 消費側への注意（型エラーにはならないが、確かめるもの）:
  1. **監査 `detail` の最上位 `parentResource`・`parentId` が全リソースで予約キーになった**（関連レコード用。どちらも文字列で記録する）。自前の監査 `detail` でこの名前を別の意味で使っていれば改める。
  2. **`users` の `update` の監査 `detail` の形**: `{ role }` から `{ username, role, changes: [{ field, before, after }] }` になった（`role` は残す）。`detail` を機械で読む処理があれば `changes`・`username` が増えた点を確かめる。
  3. **items・users の create/delete の監査 `detail` に `changes` が増えた**（create は `before: null`、delete は `after: null`。既存の `name`／`username`／`role`・`attachmentsRemoved` は維持。古い記録は従来のまま）。`users` の資格情報・認証状態、生成 ID・時刻は記録しない。ユーザー削除後も表示名は監査ログの保持ポリシーで整理されるまで残る。
  4. **migration 0010（監査表の生成列と索引）**: 共通クレートだけを更新する派生アプリでも、新フィルタ（`recordResource`・`recordId`）を使う前に `audit_log` へ生成列 `record_resource`・`record_id` と索引を追加する（DDL は [SQLite](apps/admin-template/core/migrations-sqlite/0010_audit_record_scope.sql) / [PostgreSQL](apps/admin-template/core/migrations-postgres/0010_audit_record_scope.sql)）。PostgreSQL は生成列の追加で既存の監査表を書き直すので、監査行が多いと起動時の migration に時間がかかる（メンテナンス時間内に適用する）。PostgreSQL の監査 INSERT は、以後も生成列の JSON 抽出関数を 1 行 2 回呼ぶ費用がかかる。
  5. **汎用の `SettingsService::set` / `set_many` で `login.notice` を書くと拒否される**。お知らせは専用の公開 GET と admin 限定 PUT（REST・Tauri の両経路）で扱う。監査には設定キーだけを記録する。
  6. **添付アップロードの対象を実在する `items` に限った**（テンプレート）: 未対応リソースは 400、存在しない親は 404、成功監査行は作らない。派生アプリが添付先を増やす場合は共通の親検証を拡張する。
- 依存を上げずに留まれるか: できる（`v7.1.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 対象ファイル・ルート: `ShellMenubar.svelte`（新規）・`Header.svelte`・`(app)/+layout.svelte`・`Sidebar.svelte`・`ShellLauncher.svelte`・`navigation.ts`・`resource/types.ts`・`commands.ts`・`settings.svelte.ts`・`AppearanceSection.svelte`、`loginBrand.ts`・ログイン画面、レコードの履歴タブ（`lib/resource/`）・`auditChanges.ts`、添付のアップロード・`items`・`users` の監査 detail（`core/src`）、`messages/*.json`、`core/migrations-*/0010_audit_record_scope.sql`。
- 関連 PR・コミット: nav-menubar 計画（#616〜#620）、#597 の続き（#606・#607・#608）、#609（#610）。
- 手で取り込む変更（辞書のキー。**`messages/*.json` の差分をまとめて取り込む**。v7.1.0 の `ja.json` との比較では、削除は 0 キー、追加は 38 キー（966 → 1004）、値の書き換えは 1 キー `settings.navLayoutDesc`（3 択の説明）。`en.json` は見ていない）。
- 手で取り込む変更（そのほか）:
  - migration 0010（SQLite・PostgreSQL）を適用する。
  - メニューバー表示（`NavLayout` の `'menubar'`・`ShellMenubar`・`Header`・`(app)/+layout`）。使わない派生アプリは、`ShellMenubar.svelte` と参照する分岐をまとめて取り込まない（[upgrading.md 例 6](docs/upgrading.md)）。
  - ナビのグループ（`NavGroupKey`・`NavItem.group`・`ResourceNav.group`・`navBarEntries()`）。
  - レコードの履歴タブ（添付・create/delete・users の差分）と、`items` の添付アップロードの親検証。
  - ログイン画面の接続先・アプリ版・お知らせ（`loginBrand.ts`、お知らせの公開 GET と admin 限定 PUT）。
- 派生側の独自変更と衝突しやすい箇所: `Header.svelte`・`(app)/+layout.svelte`・`Sidebar.svelte`・`messages/*.json`・`core/src` の audit・attachments・users・items・settings。
- 取り込まなくても動くか: 動く見込み。A のタグを `v7.2.0` に上げるだけなら、テンプレートの取り込みは不要（既定はサイドバーのまま）。Git 依存での導入は下の「検証した組み合わせ」で確かめた（テンプレートを取り込まない派生アプリそのものでの確認は未実施）。
- 手本: 上記の `apps/admin-template/` のファイル。

### C. DB・設定・配布資産

- マイグレーション: 0010（`audit_log` の生成列 `record_resource`・`record_id` と複合索引。SQLite・PostgreSQL）。コピーしたテンプレートと、新フィルタを使う派生アプリが適用する。PostgreSQL は既存の監査表を書き直す。
- 設定キー・`tauri.conf.json`: 設定キー `login.notice` が増えた（ログイン画面のお知らせ。汎用の設定 API では書けない）。`tauri.conf.json` は版数のみ。
- 配布物: 変更なし。
- 依存監査: `.cargo/audit.toml` の RUSTSEC-2026-0459 の一時除外は継続（下の「セキュリティ」）。
- 戻せる条件: 新版を本番 DB で最初に起動するまで（以降はバックアップの復元）。migration 0010 を適用した DB は `_sqlx_migrations` に 10 が残り、0009 までしか持たない v7.1.0 のバイナリは起動時の migration の検証で拒否するので、タグを戻すだけでは戻らない。起動前に DB のバックアップを取り、戻すときは [upgrading.md §4](docs/upgrading.md#4-db設定配布資産の移行) のとおり更新前のバックアップを復元する（更新後に書いたデータは失われる）。
- 順序: A・B を先に完成 → 検証用 DB で migration 0010 を適用 → 本番（PostgreSQL はメンテナンス時間内）。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. 辞書のキー（`messages/*.json`）の取りこぼしが無いこと（画面に生のキーが出ない）。設定の「外観」で 3 つの表示を切り替えられること。visual の基準画像の更新が要るか。
3. Rust: `cargo check` / `cargo test`。migration 0010 の適用後、レコードの履歴タブに添付の追加・削除が出ること。
4. scaffold を使う派生アプリは、4 プリセットの `pnpm scaffold --dry-run` が通ること。

### セキュリティ

- **RUSTSEC-2026-0459**（libsqlite3-sys 0.30.1 の同梱 SQLite）の `.cargo/audit.toml` での一時的な除外は、この版でも継続している。理由: sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けず、今は上げられない。見直しの条件: libsqlite3-sys 0.39 以上を許す sqlx のリリースが出たら `cargo update -p libsqlite3-sys` で上げ、除外を外す。派生アプリの `cargo audit` でも同じ警告が出る（banto の `.cargo/audit.toml` は派生アプリに届かない）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `5cf8406c`、`workflow_dispatch`）: [run 43900312103](https://github.com/tyaro/banto/actions/runs/43900312103)（success）。
  - タグの push（`v7.2.0`、main の `5cf8406c`）: [run 43901229771](https://github.com/tyaro/banto/actions/runs/43901229771)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.2                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.2.0                           |
    | Vite               | 8.3.8                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

### 変更の一覧

- 共通パッケージ（A）: ナビの「メニューバー表示」の部品（nav-menubar 計画 PR-2・PR-5。PR #617・#618）。`@banto/ui` に `HeaderNav`（ヘッダーに並べるリンク列。グループのドロップダウン、入りきらない項目の「その他」、未読バッジ、矢印・Home / End での移動）と、その純粋関数（`fitCount`・`headerNavTopRowTarget` など `headerNav*`）・型（`HeaderNavLink`・`HeaderNavEntry`）を追加。`LauncherItem` に任意の `separatorBefore`（`LauncherBar` が項目の前に区切り線を描く）を追加。`@banto/theme` に `--banto-shell-menubar-*` のトークン 5 つ（余白・項目の間隔・下線の太さ・ページ名の最大幅・ドロップダウンの最小幅）を追加。いずれも追加のみで、使わなければ従来どおり。
- テンプレート（B）: ナビの「メニューバー」表示（nav-menubar 計画。PR #616・#617・#618・#619）。設定の「外観」の表示形式に 3 つ目の `'menubar'`（ヘッダーに主要ナビを並べる。ユーザーごと。保存先は既存の `shell.navLayout` で、サーバー・DB の変更なし）。`ShellMenubar.svelte` の新設、`Header.svelte`・`(app)/+layout.svelte` の分岐（900px 以下と、メニューバーが入りきらないときはサイドバーをドロワーとして使う）。ナビの項目をまとめる `NavItem.group` / `ResourceNav.group`（`NavGroupKey`、`navBarEntries()`。デモ専用の 2 項目に「見本」グループ）。サイドバーはグループを見出しに、ドックは区切り線にする。コマンドパレットのナビ項目の `keywords` にグループ名を追加。辞書に `settings.navLayoutMenubar`・`shell.navMore`・`shell.openCommandPaletteWithShortcut`・`nav.group.demo` を追加し、`settings.navLayoutDesc` を 3 択の説明に書き直した。既定は従来どおりサイドバーで、選ばなければ見た目は変わらない。
- テンプレート（B）／共通クレート（A）: #609（A-3・A-5・B-7）。glass の固定ヘッダーとランチャーの透け・ぼかしを調整し、分析ワークスペースの絵文字を保存済み Dock 配置にも追従する線アイコンに変更。ログイン画面に接続先・アプリ版・管理者のお知らせを表示し、ブランドのロゴ・背景・コピーを `loginBrand.ts` に集約。お知らせは専用の公開 GET と admin 限定 PUT を REST/Tauri 双経路に追加し、監査には設定キーだけを記録する。汎用の `SettingsService::set` / `set_many` から `login.notice` を書くことは拒否する。公開 API の追加（`SettingsService` のお知らせ操作、`DockHost.iconContent`）のため minor。
- テンプレート（B）／共通クレート（A）: レコードの履歴タブに添付ファイルの追加・削除も表示する。既存の添付監査 detail の `parentResource`・`parentId` を履歴検索に使い、監査行自身の `resource: attachments`・`entityId` は維持する。親キーのある行の履歴検索先 `recordResource`・`recordId` は親に切り替わる。添付自身を探す場合は従来の `resource`・`entityId` フィルタを使う。監査一覧の `recordResource`・`recordId` フィルタを追加（公開 API の追加＝minor）。監査 detail の最上位 `parentResource`・`parentId` は全リソースで関連レコード用の予約キーになり、どちらも文字列で記録する。migration 0010 で SQLite・PostgreSQL の監査表に記録先の生成列と複合インデックスを追加し、既存行・新規行を同じ対象に絞る。**共通クレートだけを更新する派生アプリでも、新フィルタを使う前に `audit_log` へ生成列 `record_resource`・`record_id` と索引を追加する必要がある**（DDL は [SQLite](apps/admin-template/core/migrations-sqlite/0010_audit_record_scope.sql) / [PostgreSQL](apps/admin-template/core/migrations-postgres/0010_audit_record_scope.sql)）。テンプレートを取り込む場合は migration 0010 も適用する。PostgreSQL は生成列の追加時に既存の監査表を書き直すため、監査行が多い場合は起動時の migration に時間がかかる。運用環境ではメンテナンス時間内に適用する。
  テンプレートの添付アップロードは、実在する `items` レコードに限る。未対応リソースは 400、存在しない親は 404 とし、成功監査行を作らない。派生アプリが添付先を増やす場合は共通の親検証を拡張する。既存の添付データや監査行は移行時に遡及検証しない。旧版の添付を削除するときに親が無効なら、削除監査には親キーを付けない。旧版で任意の親を指定して作られた監査行は移行後もその親の履歴に出る可能性があるため、疑わしい行は元の `resource`・`entity_id` と照合する。PostgreSQL の監査 INSERT には、以後も生成列の JSON 抽出関数を1行2回呼ぶ費用がかかる。
- テンプレート（B）／共通クレート（A）: `items`・`users` の create/delete の監査 `detail` に、公開可能な業務値を `changes`（create は `before: null`、delete は `after: null`）として記録し、監査ログ詳細とレコード履歴に表示する。REST・Tauri は同じ生成関数を使い、削除した行は `DELETE ... RETURNING` で取得する。`users` の資格情報・認証状態、生成 ID・時刻は記録しない。既存の `name`／`username`／`role` と `attachmentsRemoved` は維持。公開 API に `ItemsService::delete_returning_previous`、`UsersService::delete_user_returning_previous` と detail 生成関数を追加（minor）。古い記録は従来の表示のまま。ユーザー削除後も表示名は監査ログの保持ポリシーで整理されるまで残るため、個人名を使う場合はバックアップを含めた保持方針を確認する。
- テンプレート（B）／共通クレート（A）: `users` の `update` の監査にも差分を記録して表示する（#597 の続き）。監査 `detail` は `{ role }` から `{ username, role, changes: [{ field, before, after }] }` になった（`role` は従来の読み手のため残す。`username` は対象を示す。変わった欄だけ・変化が無ければ `changes` は空配列・`id`・`username`・`createdAt` は除く）。差分は `audit::diff::diff_changes` で作り、秘密の欄名（`password`・`passwordHash`・`authEpoch`）は将来欄が増えたときの防御としてマスクに挙げた。公開 API の追加: `banto-admin-services` の `UsersService::update_user_returning_previous`（同じ書き込みトランザクションの guard の SELECT で旧行を読み、`(旧, 新)` を返す。追加の読み取りは無い。最後の admin を外せない判定と `auth_epoch` の扱いは `update_user` のまま。`update_user` はシグネチャを変えず、これを呼んで新しい行だけ返す）と、REST・Tauri が共有する `users::user_update_detail`（`admin_template_core::users::user_update_detail` からも使える）。フロントは `lib/resource/auditChanges.ts` が `users` の欄名（表示名・ロール）とロールの値（管理者・編集者・閲覧者）を既存のメッセージ（`common.displayName`・`common.role`・`role.*`）で表示する。`detail` の形が変わるので、`users` の `update` の監査 `detail` を読む派生アプリは `changes`・`username` が増えた点に注意（既存の `role` は変わらない）。

## [7.1.0] - 2026-11-14

**v7.1.0 — 一覧・詳細の画面の共通化（`ResourceListPage`・`ResourceDetail`、ADR-0030）、一覧のクイック検索・保存ビュー・絞り込みチップ、行のドロワーと履歴タブ、監査ログの更新差分、`@banto/ui` の `Button`・`ConfirmDialog`・`Tabs`、配色（OKLCH）と文字スケールの見直し。** 版の種類: minor（機能追加。公開 API の削除・改名は無い）。理由: `crates/*/src` の `pub` の削除と `packages/*/src/index.ts` の export の削除は無い。メッセージキーの移動・削除は ADR-0030 の決定で minor 扱い。items の `update` の監査 `detail` に `changes` が増えたのは追加。`ListParams` への `search` の追加は、[docs/publishing.md](docs/publishing.md)「バージョニング規約」の 1.x 系の例外（フィールド追加は「消費側への注意」に明記して minor）。
派生アプリへの影響: git 依存のタグを `v7.0.0` から `v7.1.0` に上げると、Rust で `ListParams { .. }` を全フィールド列挙で組み立てているコードと、`append_where` で件数を数えているサービスが追従を要する。コピーしたテンプレートを取り込む場合は、辞書のキーの移動・削除と、一覧のルートの差し替えが中心になる。マイグレーションの追加は無い。

| 経路                             | 影響         | 内容                                                                                                                                                                                                                                                                                                                |
| -------------------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり         | `v7.0.0` → `v7.1.0`（npm と Rust を同じタグに）。API の削除・改名は無い。`ListParams` のフィールド追加（#578）は全フィールド列挙の構造体リテラルをコンパイルエラーにする（規約の例外で minor。下の「移行注意」）。ほかに見た目（文字サイズ・配色・チャートの色）の変更がある。追加 API 多数。下の「消費側への注意」 |
| B. コピーしたテンプレート        | あり         | 一覧・詳細の共通部品（`lib/resource/`）への切り出し、辞書のキーの移動・削除（`items.*` → `resource.*` ほか）、ドロワー・履歴タブ・保存ビュー・クイック検索、監査ログの差分、LAN 共有の画面、アイコン。取り込みは任意                                                                                                |
| C. DB・設定・配布資産            | アイコンのみ | migration の追加なし。設定キー・`tauri.conf.json`（版数のみ）は変更なし。配布物はアプリのアイコンの画像だけが変わる（`src-tauri/icons/`、#586）。`.cargo/audit.toml` に RUSTSEC-2026-0459 の一時除外が入った                                                                                                        |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`・`@banto/theme`・`@banto/charts`・`@banto/grid-svelte`・`@banto/admin-core`・`@banto/attachments`・`@banto/report`・`@banto/dock-svelte`・`@banto/tree-svelte`・`banto-core`・`banto-storage`・`banto-admin-services`・`banto-server`。
- 更新: `v7.0.0` → `v7.1.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。既定の挙動は維持）:
  - `@banto/ui`: `Button`・`ConfirmDialog`・`Tabs`（任意の `keepMounted`）・`SegmentedControl`・`Tooltip`・`MenuItem` の任意の `checked`。
  - `@banto/grid-svelte`: `FilterChips`・`searchRows`・`searchableColumns`。
  - `@banto/admin-core`: `ListParams.search`・`InMemorySeed.searchFields`・`isListViewSnapshot`。
  - `banto-core`: `ListParams.search`・`ListParams::search_term()`。
  - `banto-storage`: `ColumnMap::text_column`・`text_columns()`・`list_query::{sqlite,postgres}::append_list_where`。
  - `banto-admin-services`: `audit::diff::diff_changes`。
  - `@banto/theme`: 役割ベースの配色トークン（`--banto-brand-hue` など）、`--banto-font-size-2xl`、`.banto-btn`（`app.css` から移した）。
- 移行注意（ソース互換の破壊。API の削除・改名は無いので docs/publishing.md「バージョニング規約」の例外で minor）:
  1. **`banto-core`: `ListParams` にフィールド `search` が増えた**（#578）。**`ListParams { .. }` を全フィールド列挙で組み立てているコードはコンパイルエラーになる**ので、`search: None`（か `..Default::default()`）を足す。`append_where` は filters だけを書く（search は入らない）ので、`apply_list_params` の横で件数の `COUNT(*)` を `append_where` で数えているサービスは `append_list_where` に替える（替えないと検索中の件数が合わない）。クイック検索を効かせたいリソースは `column_map()` の文字列の列を `text_column` で登録する。
- 消費側への注意（型エラーにはならないが、確かめるもの）:
  1. **文字スケールの変更**（#557 の 1）: `--banto-font-size-xs`〜`xl` の値が変わり（`xl` は 24.5px → 20px）、旧 `xl` の振り分けが変わった。Gauge の値と dashboard の KPI の値は `2xl`（28px）へ、ログインの見出し・ブランド名は `xl` のまま（20px）。独自に `--banto-font-size-*` を上書きしている派生アプリは値を見直す。visual の基準画像の更新が要る。
  2. **配色・チャートの色の変更**（#557 の 2・3、#581）: 色の値が変わる。`--banto-primary` だけを上書きしている派生アプリは塗りの色も変わる。`SEQ_RAMP` を hex として読んでいた派生アプリは `getComputedStyle` の値を使う。visual の基準画像の更新が要る。
  3. **`.banto-btn` の CSS を `@banto/theme` へ移した**。`app.css` で `.banto-btn` を自前で上書きしている派生アプリは読み込み順を確認する。
  4. **`@banto/admin-core`: `ResourceDefinition.icon` を非推奨にした**（ADR-0030 §5。画面は読まない。削除はしていない）。ナビのアイコンはアプリ層の `nav.icon`（`AppResourceDefinition`）を使う。
  5. **監査ログの `detail` の形**（#598）: items の `update` の `detail` が `{ name, changes: [{ field, before, after }] }` になった（`name` は残る）。`detail` を機械で読む処理があれば確かめる。create・delete・users などは変えていない。
  6. メッセージ: `@banto/grid-svelte`・`@banto/charts`・`@banto/attachments`・`@banto/report`・`@banto/dock-svelte`・`@banto/tree-svelte` は、`messages` を後から差し替えても文言が追従するようになった（#600〜#603）。`@banto/ui` の `Tooltip`、`@banto/admin-core` の `createSseEventProvider`、`@banto/charts` の `sequentialColor`・`divergingColor` の修正も入った（挙動が直るもの）。
- 依存を上げずに留まれるか: できる（`v7.0.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 対象ファイル・ルート: `apps/admin-template/src/lib/resource/`（`ResourceListPage`・`ResourceDetail`・`ResourceServerGrid`・`ResourceClientGrid`・履歴タブ・CSV 取込）、`resources/items.ts`、items の一覧・詳細のルート、`routes/(app)/audit-log/`、`routes/(app)/dashboard/`、`/chart-gallery`、`routes/(app)/settings/`（LAN 共有）、`app.css`、`messages/*.json`、アプリのアイコン（`static/`・`src-tauri/icons/`）、`core/src` の items・audit まわり（`items::item_update_detail`・`column_map()`）。
- 関連 PR・コミット: ADR-0030（#566〜#572）、#555（#576〜#579）、#556（#573〜#575）、#557（#580・#583・#584・#587）、#558（#588）、#591（#592・#593・#596）、#597（#598・#599）。個々の番号は下の「変更の一覧」。
- 手で取り込む変更（辞書のキーの移動・削除。**`messages/*.json` の差分をまとめて取り込む**。v7.0.0 の `ja.json` との比較では、削除は 78 キー（うち `items.*` が 53）、追加は 214 キー）:
  - `items.*` → `resource.*` の移動（値は同じ）: 一覧の操作（`viewMenu`・`modeToggleAria`・`modeClient`・`modeServer`・`groupByLabel`・`groupByClientOnly`・`groupNone`・`exportCsv`・`exported*`・`create`・`colActions`・`rowCount` など）、詳細・新規作成（`notFoundTitle`・`notFoundDesc`・`deleteConfirm`）、CSV 取込（`importCsv` から `importSucceeded` まで）。移動は計 40 キーを超える。
  - 削除: `items.createTitle`・`items.editTitle`（`resource.createTitle`・`resource.editTitle` を使う）、`items.loadError`・`items.loadErrorDesc`・`items.note`、`dashboard.aboutSummary`（注釈ドロワーに移した）、使わなくなった `resource.importRunning`・`resource.exporting`・`backup.creating`・`settings.reachIssuing`（`Button loading` に替えた）、`resource.open`（`resource.openRecord` に替えた）。dashboard のチャート見本の文言は `chartGallery.*` へ移った。
  - 替え: `items.importUpdateNote` → `resource.importUpdateNote`（`{columns}` を取る）、`items.demoImportUnavailable` → `resource.importUnavailable`、`items.filterExcludedNotice` → `resource.filterExcludedNotice`（`{resource}` を取る）。
  - 形が変わる: `dashboard.statLowStock` は `{threshold}` を取る（キー名は同じ）。
- 手で取り込む変更（そのほか）:
  - クラス名 `items-row-last-opened` → `resource-row-last-opened`（独自の CSS・テストが参照していれば追従する）。
  - `ResourceListPage` の `actions` snippet は「…」メニュー（`role="menu"`）の中に描かれる。`<button>` ではなく `@banto/ui` の `MenuItem` を渡す（#576。items の日報も `MenuItem` に替えた）。
  - 一覧の「開く」列はリンク（`a.cell-link`）からボタンに替わった。`getByRole('link', { name: '開く' })` で行を開いているテスト・e2e は直す。
  - items の `column_map()` の `text_column` と、件数のクエリの `append_list_where`（`core/src`）。
  - 監査ログ: `audit/diff.rs`・`ItemsService::update_returning_previous`・`AuditChanges.svelte`・`lib/resource/auditTarget.ts` の差し替え。
- 派生側の独自変更と衝突しやすい箇所: items の一覧・詳細のルート、`resources/items.ts`、`messages/*.json`、`app.css`、dashboard、settings の接続カテゴリ、`core/src` の items・audit。
- 取り込まなくても動くか: 動く見込み。A のタグを `v7.1.0` に上げるだけなら、テンプレートの取り込みは不要。ただし A の「移行注意」1（`ListParams`・`append_where`）と「消費側への注意」1・2（見た目）は A のタグに伴う。Git 依存での導入は下の「検証した組み合わせ」で確かめた（テンプレートを取り込まない派生アプリそのものでの確認は未実施）。
- 手本: 上記の `apps/admin-template/` のファイル。

### C. DB・設定・配布資産

- マイグレーション: 不要（追加なし）。
- 設定キー・`tauri.conf.json`: 変更なし（`tauri.conf.json` は版数のみ）。
- 配布物: アプリのアイコンの画像だけが変わる（`src-tauri/icons/`。#586）。派生アプリが独自のアイコンを使っていれば影響しない。
- 依存監査: `.cargo/audit.toml` で RUSTSEC-2026-0459（libsqlite3-sys の同梱 SQLite）を、理由と見直しの条件をつけて一時的に除外している（下の「セキュリティ」）。
- 戻せる条件: DB の変更が無いので、タグを戻せば戻る。
- 順序: A・B を先に完成 → 検証用 DB で起動 → 本番。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. 辞書のキー（`messages/*.json`）の取りこぼしが無いこと（画面に生のキーが出ない）。visual の基準画像の更新が要るか。
3. Rust: `cargo check` / `cargo test`（`ListParams` の組み立てと件数のクエリ）。

### セキュリティ

- **RUSTSEC-2026-0459**（libsqlite3-sys 0.30.1 の同梱 SQLite）を `.cargo/audit.toml` で一時的に除外している。理由: sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けず、今は上げられない。見直しの条件: libsqlite3-sys 0.39 以上を許す sqlx のリリースが出たら `cargo update -p libsqlite3-sys` で上げ、除外を外す。派生アプリの `cargo audit` でも同じ警告が出る（banto の `.cargo/audit.toml` は派生アプリに届かない）。同じ理由で除外するか、sqlx の更新を待つ。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `c3158c1`、`workflow_dispatch`）: [run 43606765436](https://github.com/tyaro/banto/actions/runs/43606765436)（success）。
  - タグの push（`v7.1.0`、main の `c3158c1`）: [run 43606988779](https://github.com/tyaro/banto/actions/runs/43606988779)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                              |
    | ------------------ | ------------------------------- |
    | Node.js            | 24.22.2                         |
    | pnpm               | 10.33.0                         |
    | Svelte             | 5.57.3                          |
    | SvelteKit          | 3.1.1                           |
    | Vite               | 8.3.6                           |
    | vite-plugin-svelte | 7.3.1                           |
    | TypeScript         | 6.0.3                           |
    | Rust               | 1.100.0（0ef1bc386 2026-11-09） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.100.0`。

### 変更の一覧

- テンプレート（B）: 監査ログ画面の詳細に「対象を開く」リンクを足した（#597 の段 2）。選んだ記録の `resource`・`entityId` から、その resource の一覧画面を `?id=<entityId>` 付きで開く（ドロワーでそのレコードが開く。狭い画面は従来どおり詳細ページへ進む）。resource 名→パスは登録済みの `resources` から引く（対応表は持たない）。`delete` の記録・画面の無い resource（users・attachments など）・`entityId` の無い記録にはリンクを出さない。純関数は新しい `lib/resource/auditTarget.ts`、メッセージは `audit.openTarget`（en/ja）。派生アプリは `lib/resource/auditTarget.ts`・`routes/(app)/audit-log/+page.svelte`・メッセージの差分を取り込むこと。Closes #597
- テンプレート（B）／共通クレート（A）: 監査ログに更新の差分を記録して表示する（#597 の段 1）。`items` の `update` の監査 `detail` を `{ name, changes: [{ field, before, after }] }` にした（変わった欄だけ・`updatedAt` と `id` は除く・変化が無ければ `changes` は空配列・文字列は 200 文字で切って末尾に `…`）。差分は `banto-admin-services` の `audit::diff::diff_changes`（マスクする欄名を必須の引数で受け、マスクした欄は `{ field, masked: true }` だけを残す）で作り、REST と Tauri が `admin_template_core::items::item_update_detail` を共有する。`ItemsService::update_returning_previous` を足した（同じトランザクションで旧行を読んで `(旧, 新)` を返す。`update` は従来どおり）。監査ログ画面の詳細は `changes` があれば「欄・変更前・変更後」の表（`AuditChanges.svelte`）、なければ従来の JSON。ドロワーの履歴タブも変わった欄を出す（`resource.changes*`）。**消費側への注意**: `items` の `update` の `detail` に `changes` が増えた（`name` は残る）。`detail` を機械で読む処理があれば確かめる。create・delete・users などは変えていない。コピー済みのアプリは `audit/diff.rs` と `ItemsService` の差し替えを取り込む。
- テンプレート（B）: 監査ログ画面（`routes/(app)/audit-log/+page.svelte`）が URL の `?resource=<名前>&entityId=<id>` を読み、グリッドの `resource`・`entityId` 列の絞り込みを一致（`eq`、ドロワーの履歴タブと同じ一致の仕方。id 1 で 10・100 が混ざらない）で当てて、最初の取得から絞り込んで開くようにした。片方だけでも効く。空・200 文字超・制御文字を含む値は無視する（絞り込みなし）。当てたあと（`?view=` と同じ）URL からこの 2 つを消すので、利用者が絞り込みを外してもリロードで戻らない。画面を開いたまま同じ画面への新しいリンクが来たときも当て直す（古い読み込みは `setParams` で打ち切る）。ドロワーの履歴タブの「監査ログで全部見る」のリンクに `resource` と `entityId` を付けた（URL エンコード）。クエリを読む純関数は新しい `lib/banto/auditLogQuery.ts`。辞書のキーの追加なし。`entityId` 列も絞り込めるようにした（`resource` 列と同じ文字列の絞り込み。URL から当てた絞り込みが見えて外せる）。派生アプリは `lib/banto/auditLogQuery.ts`・`routes/(app)/audit-log/+page.svelte`・`lib/resource/ResourceHistory.svelte` の差分を取り込むこと。Refs #591
- テンプレート（B）: 一覧のドロワーに「このレコードの履歴」タブを足した（#591 の段 2）。`admin` のとき（かつブラウザだけのデモ以外のとき）だけ、ドロワーに `@banto/ui` の `Tabs`（「詳細」「履歴」）を出す。「履歴」は監査ログをそのリソース名（`resource`）とレコードの id（`entityId`）で絞った一覧（`FilterOp::Eq`、新しい順、最新 50 件。時刻・アクション・ユーザー・結果・経路）で、新しい `lib/resource/ResourceHistory.svelte`（純関数と読み込み `recordHistory.ts`）が描く。API は既存の `listAuditLog`（バックエンドの変更なし）。タブを開いたときに読み込み、前後の行へ移ると読み直し、古い応答は捨てる。取得に失敗したときはエラー表示と「再読み込み」。監査ログ画面があるプリセットでは「監査ログで全部見る」のリンクを出す（絞り込みは引き継がない。この版のうちに #596（上の行）で `resource`・`entityId` を引き継ぐようにした）。フォームは「履歴」を見ている間も残す（未保存の入力が消えない）。`admin` 以外・新規作成・詳細ページ（`/<path>/[id]`）には出さない。差分表は C-5 の範囲。消費側への注意: 辞書のキー `resource.tabsLabel`・`resource.detailTab`・`resource.historyTab` と `resource.history*`（読み込み・空・エラー・表の見出し・アクション/結果/経路の名前など 21 個）を足した（`audit.*` は display プリセットが消すので使わない）。派生アプリは `messages/*.json`・`lib/resource/`（`ResourceListPage.svelte`・`ResourceHistory.svelte`・`recordHistory.ts`）の差分を取り込むこと。visual の基準画像（admin のドロワーを撮っているもの）に影響しうる。Closes #591
- 共通パッケージ（A）: `@banto/ui` の `Tabs` に任意の `keepMounted`（既定 `false`）を足した。`true` のとき、選ばれていないタブのパネルにも `panel` snippet を描く（パネル要素は今までどおり `hidden`）ので、パネルの中のフォームが別のタブを見ている間も残る。隠れたパネルの重い中身を遅延させるかは、snippet の中でタブを見て呼び出し側が決める。既定のままなら挙動は変わらない。テンプレートのドロワーは、フォームを「詳細」パネルの中に置いてこれを使う（支援技術にタブと内容の対応が伝わる）。
- テンプレート（B）: 一覧（`ResourceListPage`）の行から詳細を右の `Drawer` で開くようにした（#591 の段 1、design-ux-review-2026-11 B-3）。行の先頭の「開く」リンクの列をやめ、同じ列（id `open`・見出し「操作」）に小さな開くボタン（`IconButton`。名前は「ID n を開く」）を置いた。ボタン・read-only のグリッドの行のクリック・read-only のセルのダブルクリックで、一覧を残したまま右のドロワーに `ResourceDetail`（フォームと添付パネル）を出す。URL に `?id=<id>` を付け（`replaceState` なので履歴は増えない）、`?id=` 付きで開くとドロワーが開いた状態になり、閉じると消す（`?view=` と共存）。ドロワーのヘッダーに前の行・次の行（ドロワーの中にフォーカスがあるときの Alt+↑ / Alt+↓。`<select>` の上では効かない）と「ページで開く」（`/<path>/[id]`）を置いた。前後は一覧の今の並び・絞り込みの順で、グリッドが持っている行の中（server の読み込みは読み込み済みの行、client のグループ化では開いているグループの行）。端・一覧に無い行では押せない。768px 未満ではドロワーを使わず詳細ページへ移る。未保存の変更（保存中を含む）があるときに閉じる・前後へ移ると、画面内の確認（`confirmAction`）で破棄を確かめる。「ページで開く」と `?id=` を変える遷移は、従来の未保存の確認（`window.confirm`）を通る。保存してもドロワーは開いたまま（一覧は従来どおり読み直す）、削除すると閉じる。保存した行が絞り込みから外れたときの通知（#215）はドロワーの保存でも出る。#215 の最後に開いた行の印はドロワーで開いた行・前後へ移った先に付く。詳細ページ（`items/[id]`）と新規作成ページは残す。`ResourceDetail` に任意の `onClose`（「一覧へ戻る」を「閉じる」ボタンにし、カードの枠を外す）・`onSaved`・`onDeleted` と `hasPendingChanges()` を、`ResourceListPage` に `detailAfter` snippet を足した。items の添付パネルの配線は `routes/(app)/items/ItemAttachments.svelte` にまとめ、詳細ページと一覧（`detailAfter`）から使う（`scaffold.mjs` の `removeAttachments` を追従）。共通パッケージ（A）: `@banto/grid-svelte` の `GridColumn` に `render`（セルの中身を描く snippet。`cell` と同じく編集できない列になり、アクティブなセルで Enter / Space を押すと中の最初のボタンかリンクを押す）を、`BantoGrid` に `adjacentRow(rowId, delta)`（画面の並びで前後の行。server は読み込み済みの行だけ）を足した。`@banto/ui` の `IconButton` に `disabled`、`Modal` / `Drawer`（`OverlayProps`）に `headerActions`（見出しと × の間に置く操作）を足した。消費側への注意: 辞書のキー `resource.open` を消し、`resource.openRecord`・`resource.drawerTitle`・`resource.previousRecord`・`resource.nextRecord`・`resource.openFullPage`・`resource.discardTitle`・`resource.discardMessage` を足した。一覧の「開く」列はリンク（`a.cell-link`）からボタンに替わった（`getByRole('link', { name: '開く' })` で行を開いていたテストは、ボタンかドロワーを見るように直すこと）。`resourceColumns(definition)` は「開く」列を返さなくなった（第 2 引数に snippet を渡したときだけ足す）。visual の基準画像（items の一覧）の再生成が要る。派生アプリは `messages/*.json`・`lib/resource/`・items のルート（`+page.svelte`・`[id]/+page.svelte`・`ItemAttachments.svelte`）の差分を取り込むこと。Refs #591
- テンプレート（B）: LAN 共有を「共有する」ボタン 1 つと 3 ステップにまとめた（#558、design-ux-review-2026-11 D-2）。settings の接続カテゴリは、共有していないときは「共有する」（LAN を有効にし、待受がこの PC のみ・IPv4 以外なら `0.0.0.0` にして、従来の「保存して適用」と同じ経路で適用する。選んである LAN のアドレスはそのまま。未保存の変更・ログイン不要モードで閲覧公開がオフ・Web UI を同梱しないビルドのときは押せず、理由を出す）、共有中は ① 最初の LAN の URL と QR コード → ② 別の端末からの接続確認（既存の `LanReachCheckPanel`）の結果を緑／赤で → ③ 届かなかったとき（確認が期限切れ）の直し方 1 つ（Windows ファイアウォールに規則が無く、この画面から許可できるなら既存の許可の確認画面を開くボタン、許可できないならファイアウォールの情報へ、規則がある・Windows 以外なら同じネットワークの確認）を出す。閲覧公開・LAN の有効化・待受アドレス・ポート・全 URL・ファイアウォールの情報と規則の状態は「詳しく」（`<details>`、既定は閉じる）に畳んだ（消していない）。ヘッダーに「LAN 共有中・接続 n 台」を常設した（デスクトップの画面で admin のときだけ。クリックで接続カテゴリへ。`server_status` を 10 秒ごとに読み直し、設定の適用の直後にも読み直す。LAN のブラウザには出さない）。`connectivityScope.ts` を `routes/(app)/settings/` から `lib/banto/` へ移した（ヘッダーと共有の判定を揃えるため。中身は同じ）。辞書に `shell.lanSharing`・`shell.lanSharingConnections`・`shell.lanSharingOpenSettings`・`settings.shareIntro`・`settings.shareButton`・`settings.shareOn`・`settings.shareStepUrl`・`settings.shareStepUrlDesc`・`settings.shareStepReach`・`settings.shareVerdictOk`・`settings.shareVerdictNg`・`settings.shareVerdictWaiting`・`settings.shareVerdictUnknown`・`settings.shareStepFix`・`settings.shareFixFirewallAllow`・`settings.shareFixFirewallAllowButton`・`settings.shareFixFirewallInfo`・`settings.shareFixFirewallInfoButton`・`settings.shareFixNetwork`・`settings.shareBlockedAuth`・`settings.shareBlockedUnsaved`・`settings.lanDetails` を足した。`server_status`／`server_apply` の応答に `sseConnections`（稼働中の待受に開いているイベントストリームの数）を足した（src-tauri）。共通パッケージ（A）: `banto-server` の `RunningServer` に `sse_connections()` を足した。`BoundServer::serve` が待受ごとのカウンタを各要求に渡し、`GET /api/events` のストリーム 1 本ごとに数える（ストリームが持つガードが落ちたときに減る。クライアントの切断・セッションの再検証での終了・イベントの送り手が閉じたとき・サーバーの停止のどれでも減る）。同じ端末の複数のタブは別々に数える。デスクトップの画面は IPC でイベントを受けるので数えない。`serve` 以外で動かすルーター（テストの `oneshot` など）では数えない。派生アプリは `messages/*.json`・`src/lib/banto/`（`lanShare.svelte.ts`・`connectivityScope.ts`・`serverAdmin.ts`）・`Header.svelte`・`routes/(app)/settings/` の差分と、src-tauri の `ServerStatusResult` を取り込むこと。Closes #558
- 共通パッケージ（A）: チャートの配色を色覚の違いで検証して組み直した（#557 の 3）。カテゴリ 8 色 `--banto-chart-1`〜`-8` の値をライト / ダークとも変えた（ライト `#1a469d` `#da7306` `#6a3961` `#58a175` `#8d1920` `#117c72` `#8c69cd` `#915f21`、ダーク `#407aea` `#f48815` `#a7719d` `#75b992` `#de401b` `#3df4ef` `#ca99ef` `#fed48d`。スロットの順に青・橙・赤紫・緑・赤・青緑・紫・黄土。旧配色の系列 2 と 4 がどちらも緑だった問題を解消）。正常色覚と 1 型・2 型・3 型の色覚シミュレーション（Machado 2009）のそれぞれで、隣り合う系列の OKLab 距離の最小はライト 0.119 / ダーク 0.127（旧 0.076 / 0.029）、全ペアの最小は 0.106 / 0.124（旧 0.032 / 0.016）。各色は面（ダークは raised も）に 3:1 以上（旧ライトは 2.17:1 の色があった）。チャートの色は固定で、`--banto-brand-hue` に追従しない。新トークン `--banto-chart-seq-1`〜`-7`（sequential、単色相の青。ライトは旧 `SEQ_RAMP` と同じ値で明→暗、ダークは暗→明）と `--banto-chart-div-1`〜`-7`（diverging、青 ← 中立（段 4）→ 橙）を足した。`@banto/charts` の `SEQ_RAMP` は生の hex から `var(--banto-chart-seq-N)` の参照に替えた（ヒートマップがダークで暗→明のランプになる。SVG 書き出しは解決済みの色を埋め込むので変わらない）。`DIV_RAMP`・`divergingColor(value, min, mid, max, ramp?)`・`SEQ_STEPS`・`DIV_STEPS` を足した（diverging を使う部品はまだ無い）。theme に `tests/chart-palette.test.ts`（色差・コントラスト・ランプの単調性を banto.css の値から確かめる）を足した。消費側への注意: チャートの色が変わる（visual の基準画像の更新が要る）。`SEQ_RAMP` の要素を hex として読んでいた（色を計算していた）派生アプリは、`getComputedStyle` で解決した値を使うこと。`--banto-chart-*` を上書きしている派生アプリは、そのまま上書きが効く。Closes #557
- 共通パッケージ（A）: 配色を OKLCH の役割ベースに組み直した（ニュートラル 12 段 + ブランド 1 色 + 状態 4 色。#557 の 2）。新トークン `--banto-brand-hue`（数値、既定 `258`）・`--banto-neutral-1`〜`-12`（ライト / ダークで同じ段の明るさを反転）・`--banto-brand-accent`（色相 +40。`--banto-accent-gradient` の終点）・`--banto-info` / `--banto-info-tint` / `--banto-info-tint-text`。既存のトークン名は変えず、値だけを変えた: `--banto-bg`・`--banto-surface*`・`--banto-border*`・`--banto-text*` はニュートラルの段を参照し、`--banto-primary*`（`-hover`・`-text`・`-solid`・`-solid-hover`）とアクセントのグラデーション（生の紫 `#7c3aed` をやめた）・フォーカスの輪・glass の背景の光とサーフェスは `--banto-brand-hue` に追従する。primary は `#2563eb` から `oklch(0.5 0.17 258)`（`#145ec1` 相当。少し藍に寄せて彩度を抑えた青、白に 6.1:1）、ダークは `oklch(0.66 0.15 258)`（`#5492ec` 相当）。danger / warning / success は OKLCH に置き換えたうえでほぼ同じ見た目（色相は固定でブランドに追従しない）。ダークの danger の tint-text を明るくした（`#f87171` → `#fe8a88` 相当。raised の上の 18% の地で 4.0:1 → 4.5:1）。glass プリセット（`banto-glass.css`）の生の色はニュートラルの段とブランドのトークンを参照する形にした（半透明の白の境界と緑の光だけ固定）。チャートの色・文字サイズは変えていない。消費側への注意: 色の値が変わる（visual の基準画像の更新が要る）。`:root { --banto-brand-hue: 150; }` の 1 行で自社の色に変えられる（`:root` に置くこと）。`--banto-primary-solid` / `-hover` は `--banto-primary` / `-hover` を参照するようになったので、`--banto-primary` だけを上書きしている派生アプリは塗りの色も変わる。トークンの値を上書きしている派生アプリは見直すこと。追加の直し（レビュー対応）: (1) 役割のトークン（`--banto-bg`・`--banto-surface*`・`--banto-border*`・`--banto-text*`・`--banto-primary*`・`--banto-on-solid`・`--banto-brand-accent`・`--banto-accent-gradient`・`--banto-focus-ring`・tint・dock・launcher の面など、段や他の色を参照するもの）を `:root, [data-theme]` で宣言し、`data-theme` を付けた要素の上でも段から計算し直す（入れ子のダークで役割の値がライトのまま残る問題）。(2) `@property --banto-brand-hue`（`<number>`）を登録した。**`--banto-brand-hue` は単位なしの数値で書く（`150`。`150deg` を付けない）**。単位付きだと既定の 258 に戻る。(3) `@banto/charts` の SVG 書き出しで、`oklch()` / `color()` / `color-mix()` の色を `rgb()` / `rgba()` に変換して埋め込む（canvas 経由。canvas が無い環境では値をそのまま通す）。上の「`oklch(...)` のまま書き出される」注意は解消。(4) theme パッケージに vitest を足し、ブランドの色がどの色相（0〜359 を 1 度刻み）でも 4.5:1 以上かを `banto.css` の値から確かめるテストを追加した（色の値は変えていない）。Refs #557
- 共通パッケージ（A）: 文字サイズのトークンを底上げした（最小 12px。#557 の 1）。`--banto-font-size-xs` / `sm` / `md` / `base` / `lg` / `xl` を 12 / 13 / 14 / 14 / 16 / 20px（`rem` で `0.8572` / `0.9286` / `1` / `1` / `1.1429` / `1.4286`）にし、新トークン `--banto-font-size-2xl`（28px・display と大きな KPI の数値用）を足した。root は 14px のまま。トークン名は変えていない。`xs` は 9.8px → 12px、`sm` は 11.2px → 13px、`md` は 12.25px → 14px（本文と同じ大きさ）、`lg` は 15.75px → 16px、`xl` は 24.5px → 20px と変わる。`xl` を大きな数値に使っていた `@banto/charts` の Gauge の値は `2xl` に移した。`@banto/charts` の Radar の軸ラベルに `font-variant-numeric: tabular-nums` を足した（グリッドのセル・KPI の値・ほかのチャートの軸ラベルは既に tabular-nums）。theme の `.banto-field` の浮いたラベル（入力済み・フォーカス中の input と select）を `md` から `xs`（12px）にした（`md` が 14px になり、狭い幅・文字 200% で 2 行に折れて値に重なるため）。`@banto/ui` の MonthCalendar（日付ピッカーのカレンダー）の月の見出しは、狭い幅では縮んで単語の区切りで折り返す（前後のボタンを枠の外へ押し出さない。通常の文字サイズでは見た目は変わらない）。テンプレート（B）: dashboard の KPI の値を `2xl` へ（ログインの見出し・ブランド名は `xl` のまま 20px）。消費側への注意: 文字サイズのトークンの値が変わるので、トークンを使う画面は文字が大きくなる（visual の基準画像の更新が要る。行・ボタンの高さは変えていない）。独自に `--banto-font-size-*` を上書きしている派生アプリは値を見直すこと。数字・英字用フォントの同梱はしない（`system-ui` のまま）。Refs #557
- テンプレート（B）: 一覧（`ResourceListPage`）に保存ビューを足した。ツールバーの検索欄の隣の「ビュー」メニューに、リソース定義の既定のビュー（`AppResourceDefinition` の `list.views`、型 `ResourceListView`: `id`・`label`・任意の `sort`・`filters`・`search`）と自分の保存ビューを並べ、選ぶと今の絞り込み・並び順・検索語を置き換える（両方のグリッドに当て、それぞれ列の無い項目は落とす。チップ・検索欄も追従し、server は取り直す）。今の表示と同じビューにはチェックが付く。「今の表示を保存…」（名前を入れる Modal。同じ名前は上書き、1 リソース 50 件まで）と保存ビューの削除（`confirmAction` で確認）は、利用者ごとの UI 設定（`UiSettingsProvider`、キー `list.views.<リソース名>`、サーバーでは `ui.{username}.list.views.<リソース名>`）に保存する。個人用だけで、閲覧公開などの grant のセッションでは「保存」を出さない（既定のビューは使える）。列の表示・読み込み方はビューに含めない。`<一覧のパス>?view=<id>` で既定のビュー・保存ビューのどちらでも開け、当てた後は URL から `view` を消す（未知の id はトーストで知らせて無視）。items に既定のビュー `low-stock`（在庫 50 未満・在庫の少ない順）を足し、dashboard の「在庫僅少」タイルを `/items?view=low-stock` へのリンクにした。閾値 50 は `resources/items.ts` の `LOW_STOCK_THRESHOLD` の 1 か所にまとめ（dashboard の集計・日報・既定のビューが使う）、日報のテンプレートは `{{ lowStockThreshold }}` を使う。辞書に `resource.savedViewsMenu`・`resource.viewsPreset`・`resource.viewsSaved`・`resource.viewSave`・`resource.viewSaveTitle`・`resource.viewSaveHint`・`resource.viewName`・`resource.viewSaved`・`resource.viewSaveFailed`・`resource.viewLimit`・`resource.viewDeleteGroup`・`resource.viewDeleteItem`・`resource.viewDeleteTitle`・`resource.viewDeleteMessage`・`resource.viewDeleted`・`resource.viewDeleteFailed`・`resource.viewNotFound`・`items.viewLowStock`・`dashboard.statLowStockOpen` を足し、`dashboard.statLowStock` の値を `{threshold}` を取る形に変えた（キー名は同じ）。共通パッケージ（A）: `@banto/admin-core` に `isListViewSnapshot(value)`（`loadListViewState` と同じ形の検査）を足した。派生アプリは `messages/*.json`・`lib/resource/`・`resources/items.ts`・dashboard と日報の差分を取り込むこと。Closes #555
- 共通パッケージ（A）: 一覧のクイック検索を足した。`banto-core` の `ListParams` に任意の `search`（文字列。省略時は `None`、JSON では省くと従来どおり）を足し、`ListParams::search_term()`（前後の空白を除いた語。空・空白だけは `None`）を足した。`banto-storage` の `ColumnMap` に `text_column(field, sql_column)`（`column` と同じ登録に加え、クイック検索の対象の文字列列として印を付ける）と `text_columns()` を足し、`list_query::{sqlite,postgres}` に `append_list_where(builder, columns, params)`（filters と search の両方の `WHERE`）を足した。`apply_list_params` は search も効かせる。検索は `text_column` の列のどれかに語を含む行（大文字小文字を無視、`%`・`_`・`\` は文字どおり、値はバインド。`contains` と同じ `LOWER(CAST(.. AS TEXT)) LIKE`）で、filters とは AND、列どうしは OR。`text_column` が 1 つも無いリソースで空でない語を送ると、どの行にも当たらない（黙って全件を返さない）。`@banto/admin-core` の `ListParams` 型に `search?: string`、`InMemorySeed` に `searchFields?: string[]`（既定は、どれかの行で文字列を持つフィールドすべて）、`WindowedParams`・`ListViewSnapshot`・`SnapshotListRequest` に `search?: string` を足した（windowed・snapshot の一覧は設定されたときだけ `search` を送る）。`@banto/grid-svelte` に `searchRows(rows, search, columns)`・`searchableColumns(columns)`（`filterType` が text の列）を足した。3 つの実装（SQL・InMemory・grid の client）は共通の fixture `crates/banto-storage/testdata/list-search-parity.json` で同じ結果になることを確かめる。消費側への注意: `ListParams` にフィールドが増えたので、Rust で `ListParams { .. }` を全フィールド列挙で組み立てているコードは `search: None`（か `..Default::default()`）を足すこと。`append_where` は従来どおり filters だけを書く（search は入らない）ので、`apply_list_params` の横で件数の `COUNT(*)` を `append_where` で数えているサービスは `append_list_where` に替えないと、検索中の件数が合わない。クイック検索を効かせたいリソースは `column_map()` の文字列の列を `text_column` で登録すること（`column` のままなら検索の対象にならない）。テンプレート（B）: items の `column_map()` は `name`、audit の `column_map()` は `ts` と `id` 以外の文字列の列を `text_column` にし、件数のクエリを `append_list_where` に替えた。一覧（`ResourceListPage`）のツールバーの先頭に検索欄（`type="search"`、ラベル付き、入力の約 300ms 後に反映）を置いた。server の読み込みは `search` を付けて 1 行目から取り直し、先頭へ戻す。client の読み込みは手元で `searchRows` で絞る。語は一覧の状態（sessionStorage）に両モード共通で保存し、戻ったときに戻す。フィルタチップには出さない。CSV 出力にも語を渡す。デモの InMemory の items は `searchFields: ['name']`（`scaffold.mjs` の置き換えを追従）。辞書に `resource.searchLabel`・`resource.searchPlaceholder` を足した。派生アプリは `messages/*.json`・`lib/resource/`・`lib/banto/setup.ts`・`core/src/items.rs` の差分を取り込むこと。Refs #555
- 共通パッケージ（A）: `@banto/grid-svelte` に `FilterChips` を足した。`GridState.filters` の各フィルタを「列見出し 演算子 値」のチップで並べ（`role="group"`）、各チップの × で `removeFilter`、2 件以上のときだけ「すべて解除」で `clearFilters` する。0 件なら何も描画しない。チップ本体はクリックしても何も起きない。`onEmpty` は最後のチップが消えた（または「すべて解除」した）あとに呼ばれ、ページが focus を置き直すのに使う。任意の `onchange` は × や「すべて解除」で `filters` が変わるたびに呼ばれ、server モードのページが取得し直すのに使う（BantoGrid が知らせるのは見出しの操作だけのため）。日付列（`date` / `datetime`）の範囲は、排他的な上限ではなく選んだ最後の日で表示する。`GridMessages` に任意キー `filterChipsLabel`・`filterChipRemove`（引数: 列見出し）・`filterChipsClearAll`・`filterChipIsNull`・`filterChipNotNull`・`filterChipIn`・`filterChipRangeSeparator` を足した（既定値は日本語。派生アプリは `messages` の bridge に足すと翻訳できる。足さなくても壊れない）。
- テンプレート（B）: 一覧（`ResourceListPage`）のグリッドの上、ツールバーの下に `FilterChips` を置き、そのとき表示中のモード（client / server）の GridState の適用中フィルタを並べた。`gridMessages()`（`lib/banto/i18n.ts`）と `messages/{ja,en}.json` に `grid.filterChip*` の 7 キーを足した。
- テンプレート（B）: 一覧（`ResourceListPage`）のツールバーを整理した。見えたまま残るのは「新規作成」だけで、グループ化は「表示」メニューの中のラジオ（client の読み込みのときだけ選べる）へ、CSV 出力・CSV 取込・`actions` の項目は新しい「…」メニューへ移した。列メニューは「表示」の隣のボタンのまま。CSV 出力中は「…」のボタンにスピナーを出す。取込ボタンの title（取込のルール）は無くなった（ルールは確認パネルと注釈に出る）。派生アプリへの注意: `actions` snippet の中身は「…」メニュー（`role="menu"`）の中に描かれるので、`<button>` ではなく `@banto/ui` の `MenuItem` を渡すこと（items の日報も `MenuItem` に替えた）。辞書に `resource.moreMenu`・`resource.groupByMenu` を足した。派生アプリは `messages/*.json`・`ResourceListPage.svelte`・items の一覧のルートの差分を取り込むこと。Refs #555
- 共通パッケージ（A）: `@banto/ui` に `Tabs`（`role="tablist"`/`tab`/`tabpanel`、`aria-selected`・`aria-controls`、ロービングフォーカス・←→・Home/End、RTL では←→を入れ替え、無効なタブは飛ばす、`activation` は automatic/manual）、`SegmentedControl`（中身はネイティブの `input type="radio"`、外枠は `role="radiogroup"` で `label` か `labelledby` で名前を付ける、`size`・`disabled`）、`Tooltip`（ホバーとキーボードのフォーカスで短い遅延のあと出る、吹き出しへポインタを移しても消えない、Esc で閉じる（キーは消費しない）、`role="tooltip"` + 既定で `aria-describedby`、`popover="manual"` で最前面に出し画面端では上・内側へ逃げる、forced-colors 対応）を足した。型 `TabItem`・`SegmentedOption`・`TooltipTriggerProps` を公開した。`IconButton` は `title` 属性をやめ、`label` を `Tooltip` で出す（アクセシブルネームは従来どおり `aria-label`。名前と同じ文を二度読ませないため `aria-describedby` は付けない）。`@banto/theme` に共通クラス `.banto-tabs`（見た目は `.banto-section-nav` に合わせた）・`.banto-tabs__panel`・`.banto-segmented`（`--sm`・`__option`・`__input`）を足した。`.banto-section-nav` はページのリンク用として残す。消費側への注意: `IconButton` の `title` を前提にしたテスト（`getByTitle` など）は `aria-label` か `role="tooltip"` を見るように直すこと。テンプレート（B）: 設定の外観の「表示密度」と「ドックの位置」を `SegmentedControl` に替えた（radiogroup の名前・ラジオの名前・`name`・保存の挙動は同じ。テーマのプリセットとナビの配置は見本の絵つきなので従来のまま）。ui-demo に Tabs・SegmentedControl・Tooltip の見本を置き、辞書に `uiDemo.tabs.*`・`uiDemo.segmented.*`・`uiDemo.tooltip.*` を足し、`uiDemo.iconButton.desc` の値を変えた。派生アプリは `messages/*.json`・`AppearanceSection.svelte` の差分を取り込むこと。Closes #556
- 共通パッケージ（A）: `@banto/ui` に `Button`（`variant`・`size`・`icon`・`type`・`disabled`・`loading`）を足した。`loading` は文言を差し替えず、同じ場所にスピナーを重ねて幅を保ち、`aria-busy` で押せなくする。`ConfirmDialog` の確認・取消のボタンもこの部品に替え、見た目の複製 CSS を消した。派生アプリへの注意: `.banto-btn` / `--primary` / `--secondary` / `--ghost` / `--danger` / `:focus-visible` / `:disabled` の CSS を `apps/admin-template/src/app.css` から `@banto/theme`（`banto.css`）へ移した（クラス名と見た目は同じ。危険の文字色は `--banto-on-danger-solid`）。`--sm`・`--loading`・`__spinner` を足した。`app.css` の `.banto-btn` を自前で上書きしている派生アプリは、読み込み順を確認すること。テンプレート（B）: 処理中表示のあるボタン（取込の実行・CSV 出力・バックアップ作成・設定の保存・ユーザーの保存/削除/パスワード再設定・ログインなど）を `<Button loading>` に替えた。消費側への注意: 使わなくなった辞書のキー `resource.importRunning`・`resource.exporting`・`backup.creating`・`settings.reachIssuing` を消した。Refs #556
- 共通パッケージ（A）: `@banto/ui` に `ConfirmDialog`（`window.confirm` の置き換え。Modal と同じ下地で `role="alertdialog"`、`danger`、任意の `requireText`＝一致するまで確認ボタンを押せない）と、`await confirm()` で使う `createConfirmStore()` + `ConfirmHost`（toast と同じ形）を足した。`UiMessages` に任意の `confirmOk`・`confirmCancel`・`confirmTypeToConfirm` を足し、Esc の層（`LAYER_SELECTOR`）に `[role="alertdialog"]` を含めた。`@banto/theme` に `--banto-on-danger-solid`（危険の色の上の文字。白）を足した。自前のテーマを使う派生アプリは、この変数を定義すること（ConfirmDialog の危険のボタンの文字色。§9 により部品は代わりの値を持たない）。確認の入力の照合は NFC にそろえ、前後の空白を無視する。`@banto/attachments` の `AttachmentsPanel` に任意の `confirmDelete`（既定は従来どおり `window.confirm`）を足した。テンプレート（B）: 行・ユーザー・添付の削除、DB のリストア、ログイン不要モードの有効化の確認を、ルートのレイアウトの `ConfirmHost` に替えた（`lib/confirm.svelte.ts` の `confirmAction`）。ユーザーの削除はユーザー名、リストアはバックアップのファイル名の入力を求める。未保存の確認とウィンドウを閉じるときの確認は同期で答えが要るので `window.confirm` のまま。辞書に `common.confirmOk`・`common.deleteConfirmTitle`・`common.typeToConfirm`・`users.deleteConfirmTitle`・`backup.restoreConfirmTitle`・`backup.restoreConfirmSubmit`・`settings.authDisableConfirmTitle`・`settings.authDisableConfirmSubmit`・`uiDemo.confirm.*` を足した。派生アプリは `messages/*.json`・ルートのレイアウト・各画面の差分を取り込むこと。Refs #556
- テンプレート（B）: CSV 取込を app 層の共通部品へ移し、リソース定義の `csv.import`（`run`・`rules`・任意の `available`・`required`・`preview`・`idType`）で出すようにした。`ResourceListPage` は `csv.import` があり `resourcePermissions` の `import`（`create` かつ `edit`）があるときだけ取込ボタンと確認パネル（新しい `lib/resource/ResourceImportPanel.svelte`、純関数は `lib/resource/csvImport.ts`。items のルートの `importPreview.ts` は汎用化してここへ移した）を出し、取込ボタンの title と確認パネルに `rules` を出す。取込の実行は定義から関数で渡す（items は `itemsAdmin.ts` の `importItems` を `toItemImportRow` で包む。`DataProvider` に取込の口は足さない）。必須列と確認表の列は既定でスキーマの `required` の欄、`idType: 'string'` で文字列の id を扱える。`run` が一部だけ反映して返したときは一覧を読み直し、反映した件数を確認パネルに出して同じファイルの再実行を止める。CSV の値の変換エラーの文言を辞書から出すようにした（英語の画面で日本語が出ていた）。段 4 の一時的な差し込み口 `csvImport` を消した（`beforeGrid` は残す）。items の一覧のルートは日報ボタンだけになった（`scaffold.mjs` の `removeReport` を追従）。消費側への注意: 辞書のキー `items.importCsv`・`importMissingRequired`・`importFailedShort`・`importNeedsReview`・`importReady`・`importMissingRequiredDetail`・`importSummary`・`importPreviewShown`・`importPreviewCaption`・`importPreviewLine`・`importPreviewKind`・`importKindCreate`・`importKindUpdate`・`importIgnored`・`importErrorLine`・`importMore`・`importServerRollback`・`importRunning`・`importRun`・`csvEmpty`・`importIdInvalid`・`importFailedCount`・`importSucceeded` を `resource.*` へ移し（値は同じ）、`items.demoImportUnavailable` を `resource.importUnavailable` に、`items.importUpdateNote` を `resource.importUpdateNote`（`{columns}` を取り、商品に固有の言い回しをやめた）に替え、`resource.importConvertError`・`resource.importPartialCount`・`resource.importServerPartial`・`resource.listSeparator` を足した。`items.importRules` は items に固有の文言として残す。派生アプリは `messages/*.json`・items の一覧のルート・`resources/items.ts` の差分を取り込むこと。ADR-0030 段 5、Refs #554
- テンプレート（B）: items の一覧の画面を、app 層の共通部品 `lib/resource/ResourceListPage.svelte`（`<ResourceListPage resource={…}>`）に切り出した。見出し・「表示」メニュー（読み込み方）・グループ化・列メニュー・CSV 出力・新規作成・デモの注釈・権限による出し分け・2 つのグリッド（`ItemsServerGrid`・`ItemsClientGrid` を汎用化して `lib/resource/ResourceServerGrid`・`ResourceClientGrid` へ移した）・#215 の復元・セルの編集と保存キュー（`rowSaveQueue.ts` も移した）を持つ。リソース定義（`AppResourceDefinition`）に `description`・`list`（`loadModes`・`columns`・`groupBy`・`client`）・`csv.export`・`demoNotes` を足した。`loadModes` の既定は server だけ（items は両方）。日報ボタンは items のルートから `actions` snippet で差し込み、`[scaffold:report]` の印で囲む（`scaffold.mjs` の `removeReport` を追従）。CSV 取込は段 5 まで items のルートの snippet に残す。行の印のクラスは `items-row-last-opened` から `resource-row-last-opened` に変えた。消費側への注意: 辞書のキー `items.viewMenu`・`modeToggleAria`・`modeClient`・`modeServer`・`groupByLabel`・`groupByClientOnly`・`groupNone`・`exportCsv`・`exporting`・`exported`・`exportedToPath`・`exportedToPathClosed`・`create`・`colActions`・`open`・`rowCount`・`updatedCount`・`skippedCells`・`loadTimeout`・`malformedResult` を `resource.*` へ移し（値は同じ）、`items.filterExcludedNotice` を `resource.filterExcludedNotice`（`{resource}` を取る）に替え、`items.loadError`・`items.loadErrorDesc` を消して `resource.loadError`・`resource.loadErrorDesc` を使い、`resource.loadingData` を足した（`items.loadingData` はダッシュボードが使うので残す）。派生アプリは `messages/*.json`・items の一覧のルート・`resources/items.ts` の差分を取り込むこと。ADR-0030 段 4、Refs #554
- テンプレート（B）: items の新規作成・編集の画面を、app 層の共通部品 `lib/resource/ResourceDetail.svelte`（`<ResourceDetail resource={…} id={…}>`。`id` が `null` なら新規）に切り出し、`items/new`・`items/[id]` のルートは見出しと部品を置くだけにした。添付パネルは `[id]` のルートから `after` snippet で差し込み、`[scaffold:attachments]` の印で囲む。削除ボタンと保存は `resourcePermissions` に従う（viewer は新規作成の画面でも保存できない）。`verify:architecture` に rule `resource-no-optional`（`lib/resource/` はオプションの資産を import しない、conventions §4）を足した。消費側への注意: 辞書のキー `items.createTitle`・`items.editTitle` を消して `resource.createTitle`・`resource.editTitle` を使い、`items.notFoundTitle`・`items.notFoundDesc`・`items.deleteConfirm` を `resource.*` へ移し、`resource.loadError`・`resource.loadErrorDesc` を足した（値は同じ。`items.loadError`・`items.loadErrorDesc` は一覧が使うので残す）。派生アプリは `messages/*.json` と items の 2 ルートの差分を取り込むこと。ADR-0030 段 3、Refs #554
- テンプレート（B）: 画面に直接出ていた開発者向けの解説（items の操作説明、dashboard の「このデモについて」）を、デモビルドだけで開ける注釈ドロワー（PageHeader 右の「?」）にまとめる。本番ビルドでは出さない。CSV インポートの規則（編集者以上のみ・id 列ありは更新／なしは新規・1 件でもエラーがあると全体を取り消す）は、インポートの確認パネルとボタンの説明に短く出す（デモ・本番とも）。Refs #553（4 段目）
- テンプレート（B）: items のツールバーから「クライアント / サーバー」の切り替えを外し、「表示」ボタンのメニューで「全件を読み込む（グループ化できる）」「少しずつ読み込む（大量データ向け）」から選ぶ形にした。機能・モードごとの状態の保存は変えていない。`items.modeClient` / `items.modeServer` / `items.modeToggleAria` の値を変え、`items.viewMenu` を足した（この版のうちに `resource.modeClient` / `resource.modeServer` / `resource.modeToggleAria` / `resource.viewMenu` へ移した。取り込みは上の B の「辞書のキーの移動」に従い `messages/*.json` をまとめて取り込む）。派生アプリは `+page.svelte` の `.mode-toggle` の差分を取り込むこと。共通パッケージ（A）: `@banto/ui` の `MenuItem` に任意の `checked` prop を足した（指定すると `role="menuitemradio"` + `aria-checked` + チェック表示。未指定なら従来どおり、後方互換）。#553
- テンプレート（B）: `/dashboard` を製品らしい画面に寄せるため、チャートの見本（複合・ヒートマップ・ゲージ・レーダー・積立エリア・ガント）を新しいデモ専用ルート `/chart-gallery`（ナビ名「チャート見本」。ナビはデモビルドだけ、URL では全ビルドで開ける）へ移した。ダッシュボードにはスタットタイル・主要なチャート・分析ワークスペースが残る。文言は `chartGallery.*` キーへ移し、`scripts/scaffold.mjs` の charts 除去と `docs/recipes/remove-optional-assets.md` を追従させた（#553）。
- 共通パッケージ（A）: `@banto/dock-svelte`・`@banto/tree-svelte` の `messages` を後から差し替えても文言が変わらない不具合を直した。`DockedTree`・`DockWindow`・`BantoTree`・`TreeSelect` が初期化時に 1 回だけ既定の文言と合成していたため、ロケール切替などで親が `messages` を渡し直しても追従しなかった。`$derived` で合成し直すようにした（`TreeSelect` は既定の `placeholder`・`selectedCount` を挟んだ順序のまま）。公開 API は変わらない。
- 共通パッケージ（A）: `@banto/charts` の `messages` を後から差し替えても文言が変わらない不具合を直した。`BoxPlot`・`Gauge`・`Histogram`・`LineChart`・`ParetoChart`・`StackedAreaChart`・`GanttChart` と内部の `ChartContainer` が初期化時に 1 回だけ既定の文言と合成していたため、ロケール切替などで親が `messages` を渡し直しても追従しなかった。`$derived` で合成し直すようにした。公開 API は変わらない。
- 共通パッケージ（A）: `@banto/attachments`・`@banto/report` の `messages` を後から差し替えても文言が変わらない不具合を直した。`AttachmentsPanel`・`ReportView` が初期化時に 1 回だけ既定の文言と合成していたため、ロケール切替などで親が `messages` を渡し直しても追従しなかった。`$derived` で合成し直すようにした（`@banto/grid-svelte` と同じ形）。公開 API は変わらない。
- 共通パッケージ（A）: `@banto/grid-svelte` の `messages` を後から差し替えても文言が変わらない不具合を直した。`BantoGrid`・`HeaderCell`・`FilterPopover`・`FilterChips`・`ColumnsMenu` が初期化時に 1 回だけ既定の文言と合成していたため、ロケール切替などで親が `messages` を渡し直しても追従しなかった。`$derived` で合成し直すようにした。公開 API は変わらない。
- テンプレート（B）: `apps/admin-template` の `pnpm test` の前に paraglide を再生成する（`pretest`）ようにした。scaffold 後のコピーなど、生成物が古いまま vitest を回すと `navigation.test.ts` が `m[item.labelKey] is not a function` で落ちていた。あわせて受け入れ CI（`template-acceptance.yml`）の 4 プリセットで単体テストも回す。
- 共通パッケージ（A）: `@banto/ui` の `Tooltip` で、フォーカス中のトリガーが消える（キーボードでフォーカスしたボタンを持つオーバーレイを Esc で閉じる、など）と、ブラウザが同期で出す `blur` の中で状態を書き換えて Svelte の `state_unsafe_mutation` が起き、画面が更新されなくなっていたのを直した（#591 のレビューで発見）。
- 共通パッケージ（A）: `@banto/admin-core` の `createSseEventProvider` で、開いているイベントストリームがあるタブでログインする（閲覧公開の閲覧者セッションから実アカウントへ、など）と、ストリームが前のトークンのまま開き続け、新しいセッションの失効（パスワード再設定・権限の変更・削除）が届かず閲覧者・ログイン画面へ切り替わらなかったのを直した。ストリームを開いている間も `getToken()` を `tokenWaitDelayMs` ごとに見て、別の（null でない）トークンに替わったらすぐ新しいトークンで開き直す。トークンが消えた（null）ときは従来どおり（サーバーの再検証でストリームが閉じたあとの再接続で `onTokenCleared`）。ページを読み込み直さずにログインした LAN のブラウザが対象（#591 の e2e で発見）。
- テーマ（A）: ダークの `--banto-danger-tint-text` を `oklch(0.76 0.14 22)` から `oklch(0.78 0.12 22)` に直した（#581）。自身の 18% の `-tint` を bg / surface / raised に重ねた面で、ブランド色相の全域のうち raised で 4.49:1 と 4.5:1 に届かなかった（最悪 4.74:1 に改善）。ライト・ダークの `-tint-text` 4 色 x `-tint` の検査（4.6:1 以上、色域内）を `contrast.test.ts` に追加。ダークの visual 基準画像の再生成が要る。
- テーマ（A）: 状態色の文字用トークンのコントラスト不足を直した（#557 の ② の要確認）。`--banto-warning` / `--banto-success` / `--banto-info`（ライト）と `--banto-danger`（ライト・ダーク）を、そのテーマの bg / surface / raised の上で（ブランドの色相 0〜359 のどれでも）4.6:1 以上、かつ sRGB の色域の中に収めた（色相は据え置き。色域の外の色はブラウザによって描き方が違い、コントラストがずれるため）: ライト warning `oklch(0.666 0.157 58)` → `oklch(0.555 0.132 58)`（`#aa5c02`、暗い橙）、success `oklch(0.627 0.17 149)` → `oklch(0.525 0.148 149)`（`#008035`）、info `oklch(0.55 0.105 235)` → `oklch(0.54 0.105 235)`（`#1c77a3`）、danger `oklch(0.577 0.215 27)` → `oklch(0.572 0.215 27)`（bg 上で 4.498:1 とわずかに足りなかった。`-solid` は据え置き）、ダーク danger `oklch(0.637 0.208 25)` → `oklch(0.69 0.199 25)`（`#ff5c59`、raised 上 3.8 → 4.7:1）。`contrast.test.ts` に状態色 × 面のコントラストと、状態色が色域の中にあることのテストを追加した。**visual の基準画像の再生成が要る。** これらのトークンを上書きしている派生アプリは、同じ基準（4.5:1・色域の中）で見直すこと。
- 共通パッケージ（A）: `@banto/charts` の `sequentialColor` と `divergingColor` が、値や範囲（`min`・`mid`・`max`）に `NaN` や `±Infinity` を渡すと `undefined` を返していた（戻り値の型は `string`）のを、空文字 `''` を返すように直した（空のランプと同じ扱い。呼び出し側はその印を描かずに飛ばす）。`±Infinity` の値は以前は端の段に丸められていたが、これも `''` になる。値も範囲もすべて有限でも差が `Number.MAX_VALUE` を超える巨大な範囲（例 `-1e308`〜`1e308`）で比率が `NaN` になっていたのも、差がはみ出すときだけ半分ずつ取って直した（小さな範囲の非正規数の差は 0 に潰さない）。`Heatmap` は有限でない値をもとから落としているので見た目は変わらない。
- テンプレート（B）: 画面の文言から開発者向けの内部用語（マイルストーン番号・パッケージ名・型名・仕様の節番号・通信方式）を取り除いた。`messages/ja.json`・`en.json` の 12 キーの値だけを変え、キー名は変えていない（#553）。
- テンプレート（B）: アプリのアイコン（`static/favicon.svg`・`icon-192.png`・`icon-512.png`・`icon-512-maskable.png`、`src-tauri/icons/icon.png`・`icon.ico`）の青を、旧 primary の `#2563eb` から新しい primary の `#145ec1`（`oklch(0.5 0.17 258)`。#557 の 2 で `theme-color`・manifest は変えていた）に塗り替えた。提灯の濃い青も同じだけ動かした（`#1e3a8a` → `#11326d`）。絵柄は変えていない。自社のアイコンに差し替えている派生アプリは影響しない。
- 依存監査: `.cargo/audit.toml` で RUSTSEC-2026-0459（libsqlite3-sys 0.30.1 の同梱 SQLite）を、理由と見直しの条件をつけて一時的に除外した。sqlx 0.9.0 が libsqlite3-sys 0.39 以上を受け付けないため。sqlx の次のリリースで外す。

## [7.0.0] - 2026-11-09

**v7.0.0 — 日付・時刻ピッカー（`DateInput`・`TimeInput`・`DateTimeInput`）と期間の絞り込み（`FilterOp` の `between`）の追加、CSS の寸法トークン（`--banto-space-*` など）への移行、内部の単純化。** 版の種類: major（破壊的）。理由: 公開 API の削除（`banto-server` の `PortFallbackError::into_error`、#549）と、date の空値の意味変更（`''` から `null`。`@banto/forms`・`@banto/grid-svelte`）。[docs/publishing.md](docs/publishing.md)「バージョニング規約」。
派生アプリへの影響: git 依存のタグを `v6.10.0` から `v7.0.0` に上げると、`PortFallbackError::into_error` を呼ぶコード・date の空を `''` と見ているコード・`FilterOp` を網羅する `match`／`switch` と自前の `DataProvider` が追従を要する。コピーしたテンプレートの取り込みは任意の変更が多い。マイグレーション `0009` が増える。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                       |
| -------------------------------- | ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.10.0` → `v7.0.0`（npm と Rust を同じタグに）。**破壊的変更 4 件**（`into_error` の削除、date の空値 2 件、`FilterOp::Between`）と、その他の挙動変更。追加 API 多数。下の「移行注意」                                   |
| B. コピーしたテンプレート        | あり | CSS の寸法トークン化、日付・時刻ピッカーの注入（ルートのレイアウト）、items の更新日の期間絞り込み、添付の共通化（`core/src/rest/attachments.rs`・`attachment_wiring`）、`items.updated_at` のローカル日付。取り込みは任意 |
| C. DB・設定・配布資産            | あり | migration `0009_items_updated_at_index.sql`（sqlite・postgres）が増える。`tauri.conf.json` は版数のみ                                                                                                                      |

### A. 共通パッケージ・クレート

- 対象: `@banto/ui`・`@banto/forms`・`@banto/grid-svelte`・`@banto/admin-core`・`@banto/theme`・`@banto/charts`・`@banto/dock-svelte`・`@banto/report`・`@banto/attachments`・`@banto/tree-svelte`、`banto-core`・`banto-storage`・`banto-server`・`banto-attachments`・`banto-admin-services`（いずれも実装変更あり）。他のパッケージ・クレートは版数のみ。
- 更新: `v6.10.0` → `v7.0.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。既定の挙動は維持）:
  - `@banto/ui`: `DateInput`・`TimeInput`・`DateTimeInput`・`DateRangeInput`。
  - `@banto/forms`・`@banto/grid-svelte`: 日付・時刻・日時のピッカーの注入（`provideFieldInputs`・`provideCellEditors`、`BantoForm` の `fieldInputs`・`BantoGrid` の `cellEditors`）、型 `'time'`・`'datetime'`。
  - `banto-core`: `datetime::validate_date`・`validate_time`・`validate_datetime`。
  - `banto-server`: `lan_addrs_for_bind`。
  - 任意のメッセージ: `GridMessages` の `filterRangeLabel`・`filterRangeStart`・`filterRangeEnd`・`filterRangeInvalid`・`filterRangeOrder`、`UiMessages` の `dateRangeStart`・`dateRangeEnd`・`dateTimePicker*`・`dateTimeFormatHint`、`ValidationMessages`／`ColumnValidationMessages` の `date*`・`time*`・`dateTime*`（bridge を持つ派生アプリは対応する。既定は日本語で、未指定でも動く）。
- 移行注意（破壊的変更。値の意味が変わるもの、またはコンパイルが止まるもの）:
  1. **`banto-server`: `PortFallbackError::into_error` を削除**（#549）。呼んでいる場合は `PortFallbackError` を `match` して `error` を取り出す（`Exhausted { error, .. }` と `Failed(error)` の 2 つ）。
  2. **`@banto/forms`: 空の日付が `''` から `null` に**。`DateField` が入力を消したとき `onInput(null)` を呼ぶ。`createFormStore`／`createFormDraft` の初期値（`default` の無い date）が `null`。`FormDraft.commit` が空の date を `null` で確定する。`values` の date を `=== ''` や `.length` で見ている箇所は `null` も空として扱い、Rust の入力の型が `String` なら `Option<String>` にする（[docs/upgrading.md](docs/upgrading.md)「日付のフィールド」）。
  3. **`@banto/grid-svelte`: date のセルの空が `''` から `null` に、日付でない文字列は入らなくなる**。セルを空にして確定・空のセルの貼り付け・CSV の空の欄で、`onCellEdit`／`onRangePaste`／`convertCsvRow` の値が `null` になる。`parseCellInput(raw, 'date')` は `YYYY-MM-DD` に正規化し、不正な文字列は失敗にする。受け取る側は 2 と同じに直す（[docs/upgrading.md](docs/upgrading.md)「グリッドの日付のセル」）。
  4. **`banto-core`: `FilterOp::Between` を追加**。`#[non_exhaustive]` ではないため、`FilterOp` を網羅する `match` はコンパイルが止まり、自前の `DataProvider` は `between` の対応が要る。TS の `FilterOp`（`@banto/grid-svelte`・`@banto/admin-core`）にも `'between'` が増えるので、`switch` で網羅している箇所も足す。値は `[from | null, to | null]` の半開区間（[docs/upgrading.md](docs/upgrading.md)「期間の絞り込み」）。
- その他の挙動変更（どれも型エラーにはならない）:
  - `columnsFromSchema` が date・datetime の列を既定で絞り込み可にする（見出しに ▾ が出る。出したくない列は `overrides` で `{ filterable: false }`）。date・time・datetime の列の並べ替えが `localeCompare` から文字列の大小になる（正規の形なら順は同じ）。
  - `GridMessages` の `filterRange*`・`UiMessages` の `dateRange*` などの任意メッセージの追加。多言語化している派生アプリは辞書と bridge に足す。
  - 新規ユーザー名に `.` を使えなくなる（#544）。初回セットアップ・ユーザー追加が `username` のフィールドエラーで拒否する。既存の `.` 入りのアカウントはそのまま使える。
  - `banto-core` が `chrono`（`default-features = false`）に依存する（#545、[ADR-0029](docs/adr/0029-chrono-datetime-formatting.md)）。
  - 寸法トークンへの移行（`--banto-space-*`・`--banto-font-size-*`・`--banto-border-width`）で、共通パッケージの余白が最大約 2.1px（グリッドの集計チップなど）、文字サイズが最大約 2.1px（`@banto/charts` の Gauge の値。ほかは約 1.1px 以内）動く箇所がある。コピーしたテンプレートの画面では、文字サイズが最大約 3.5px（ログインの見出し）動く。`@banto/charts` は文字がトークンと root の文字サイズに追従し、軸ラベルの幅の見積もりが変わるため、root の文字サイズを大きくした環境では左右の余白が変わる。
  - `pnpm verify:architecture` に rule `raw-dimensions`（文字サイズと枠線幅の生値の検査）が増え、scaffold で配られる。生の寸法を書いている派生アプリは検査で止まり得る。
- 依存を上げずに留まれるか: できる（`v6.10.0` のタグに固定したまま使える）。

### B. コピーしたテンプレート

- 対象ファイル・ルート: `apps/admin-template/src/` の CSS（`app.css`、`routes/(app)/settings/settings.css`、items・users・audit-log・tree・dashboard・`ui-demo`・ログイン・サイドバー・ヘッダー・シェルの各画面）の寸法トークン化、ルートの `+layout.svelte`（`FormDateInput`・`FormTimeInput`・`FormDateTimeInput`・`CellDateInput`・`CellTimeInput`・`CellDateTimeInput`・`FilterDateRangeInput` の注入。`src/lib/components/`）、items の一覧（`items/+page.svelte`・`ItemsServerGrid.svelte`・`itemRow.ts`）の更新日の期間絞り込み、`apps/admin-template/core/src/rest/attachments.rs` と `attachment_wiring`（`admin-template-core`）、`items.updated_at` を書く `ItemsService`（`admin-template-core` に `chrono` の依存が増える）、`messages/ja.json`・`en.json` と `src/lib/i18n.ts`（新しい文言の bridge）。
- 関連 PR・コミット: date-time-pickers（PR-3〜6）、#533（`items.updated_at` をローカル日付で書く。[ADR-0028](docs/adr/0028-chrono-local-date.md)）、#536（索引）、#546・#547（添付の共通化と scaffold）、寸法トークン化（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-2〜6）。個々の番号は下の「変更の一覧」。
- 手で取り込む変更: 日付・時刻ピッカーの注入は、ルートの `+layout.svelte` で `provideFieldInputs`・`provideCellEditors` を渡す（手順は [docs/upgrading.md](docs/upgrading.md) の「日付のフィールド」から「期間の絞り込み」）。取り込むと date の項目の見た目が変わる。寸法トークン化は CSS の置き換えのみ（API・DOM は不変）。`items.updated_at` のローカル日付は `ItemsService` と `admin-template-core` の `chrono` の依存を取り込む。
- 派生側の独自変更と衝突しやすい箇所: ルートの `+layout.svelte`、`i18n.ts` の bridge、items の一覧と更新日の列、`settings.css`、`core/src/rest/` の添付まわり。
- 取り込まなくても動くか: 動く見込み。ただし A のタグを `v7.0.0` に上げる場合、A の移行注意 2・3（date の空が `null`）は、受け取る側のコード（コピー済みの items の保存・Rust の入力の型）が `''` 前提なら直しが要る。注入を取り込まなければ date はネイティブの入力のまま動く。添付の共通化と `updated_at` の変更は A のタグと独立。組み合わせの確認は未実施（「検証した組み合わせ」参照）。
- 手本: 上記の `apps/admin-template/` のファイル。

### C. DB・設定・配布資産

- マイグレーション: 要。`0009_items_updated_at_index.sql`（sqlite・postgres。`apps/admin-template/core/migrations-*`）。`items.updated_at` の索引で、適用は起動時に自動。自前の date・datetime の列で期間の絞り込みを速くするなら、PostgreSQL は同じ式の索引を足す（TEXT の列に限る。[docs/upgrading.md](docs/upgrading.md)「期間の絞り込み」）。
- `updated_at` の基準: 「サーバーの UTC／DB の TZ」から「アプリのローカル日付」に変わる。既存の行は書き換えない。保存形式（TEXT の `YYYY-MM-DD`）は変わらない。
- 戻せる条件: 新版を本番 DB で最初に起動するまで（以降はバックアップの復元）。起動前に DB のバックアップを取る。
- 設定キー・`tauri.conf.json`・配布物: 変更なし（`tauri.conf.json` は版数のみ）。
- 順序: A・B を先に完成 → 検証用 DB で起動 → 本番。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. date の空の扱い（フォームの保存・グリッドのセル編集・CSV・Rust の入力の型）、`FilterOp` を網羅する箇所と自前の `DataProvider`、`PortFallbackError` を呼ぶ箇所、チャートと余白の見た目、items の更新日の期間絞り込み。
3. Rust: `cargo check` / `cargo test`。

### セキュリティ

- なし。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `27004fe`、`workflow_dispatch`）: [run 42548031485](https://github.com/tyaro/banto/actions/runs/42548031485)（success）。
  - タグの push（`v7.0.0`、main の `27004fe`）: [run 42548288844](https://github.com/tyaro/banto/actions/runs/42548288844)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.22.2                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.3                         |
    | SvelteKit          | 3.1.1                          |
    | Vite               | 8.3.6                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.1（58cf8f9c3 2026-10-13） |

  - 出所: Node.js は `node: v24.22.2`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.1`。

### 変更の一覧

- feat(ui, grid-svelte, admin-core, banto-core, banto-storage): 期間の絞り込みを追加（[date-time-pickers.md](docs/design/date-time-pickers.md) §5.9・§6 の PR-6）。`@banto/ui` に `DateRangeInput`（開始日・終了日の 2 つの `DateInput` を `role="group"` でまとめる）。`FilterOp` に `between`（値は `[from | null, to | null]`、半開区間 `from <= v < to` を文字列で比べる。TS の grid・admin-core の InMemory・Rust の `banto_core`／`banto-storage` の SQLite・PostgreSQL で同じ規則、共通ケース `crates/banto-storage/testdata/filter-between-parity.json`。PostgreSQL は `COLLATE "C"`）。`FilterType` に `date`・`datetime` を足し、FilterPopover はその列で両端を含む日を見せて終了日の翌日を送る（`dateRangeToBetween` の 1 か所）。注入は `provideCellEditors({ dateRange })`、無ければネイティブの日付入力 2 つ。**`columnsFromSchema` は date・datetime の列を既定で絞り込みできるようにし、date・time・datetime の列の並べ替え・比較を文字列の大小にする**（見出しの見た目が変わる）。保存した状態の復元で形の崩れた `between` を捨てる。FilterPopover への貼り付けがセルの範囲の貼り付けに取られていたのを直す。admin-template は items の更新日で期間の絞り込み（e2e）。派生アプリは [docs/upgrading.md](docs/upgrading.md)「期間の絞り込み」。
- feat(ui, forms, grid-svelte, banto-core): 時刻・日時の型を追加（[date-time-pickers.md](docs/design/date-time-pickers.md) §6 の PR-5）。`@banto/ui` に日時の入力 `DateTimeInput`（入力欄 1 つ ＋ カレンダーと時刻の一覧を並べたダイアログ 1 枚。日を選ぶと時刻の一覧へ移り、時刻を選ぶと値が決まって閉じる。`min`／`max`・`isDateDisabled`・`step`）と日時の純粋関数（`parseDateTimeText`・`parseIsoDateTime`・`isIsoDateTime`・`formatDateTimeText`・`joinDateTime`）を追加。値は**タイムゾーンを持たない壁時計の時刻** `YYYY-MM-DDTHH:mm` か `null` で、入力欄の表示は空白区切り（`2026-11-07 09:30`）。`UiMessages` に任意の `dateTimePickerOpen`・`dateTimePickerChange`・`dateTimePickerDialog`・`dateTimeFormatHint`。カレンダー部分は内部の `MonthCalendar.svelte` に切り出して `DateInput` と共有（`DateInput` の挙動は不変）。`@banto/forms` の `FieldType` と `@banto/grid-svelte` の `SchemaFieldType`・`CellEditorType` に `'time' | 'datetime'` を追加（鏡像）。`FieldDef`／`SchemaField` に任意の `step`（分）、`GridColumn` に任意の `editorStep`。注入の口に `time`・`datetime` を追加（`provideFieldInputs`／`provideCellEditors`、props は `TimeFieldInputProps`・`DateTimeFieldInputProps`・`CellTimeEditorProps`・`CellDateTimeEditorProps`）。注入が無ければネイティブの `time`／`datetime-local`。検証（形式・`min`／`max`・datetime の `isDateDisabled`・`step`）を forms・grid・`parseCellInput`（セルの確定・貼り付け・CSV）に date と同じ規則で追加（`ValidationMessages`／`ColumnValidationMessages` に任意の `timeInvalid`・`timeMin`・`timeMax`・`timeStep`・`dateTimeInvalid`・`dateTimeMin`・`dateTimeMax`、既定は日本語）。空は `null`、秒付き・`24:00`・日付だけは失敗、年を省いた日時はセルで打ったときだけ。`columnsFromSchema` の datetime の列は空白区切りで表示する。`banto-core` に検証関数（`banto_core::datetime` の `is_iso_date`・`is_iso_time`・`is_iso_datetime`・`is_on_time_step`・`validate_date`・`validate_time`・`validate_datetime`。正規の形だけを受け付け、既定の文言は TS と同じ）を追加し、境界値の表 `crates/banto-core/tests/datetime-cases.json` を Rust と TS の両方のテストで回す。admin-template はルートのレイアウトで `TimeInput`・`DateTimeInput` も注入し、ui-demo に `DateTimeInput` の見本を置いた。派生アプリへの影響: 追加のみ（既存の型の挙動は変わらない）。時刻・日時の列を足すときは DB を TEXT にし、Rust の入力の検証から `banto_core::datetime` を呼ぶ（[docs/upgrading.md](docs/upgrading.md)「時刻・日時の型」）。
- feat(grid-svelte): `@banto/grid-svelte` の date のセル編集に日付ピッカーの注入の口を追加（`provideCellEditors({ date })` の context と `BantoGrid` の `cellEditors` prop。prop が型ごとに優先し、注入が無ければネイティブの入力のまま。渡す props は `CellDateEditorProps`）。注入した部品はセル編集の状態遷移をそのまま使い、カレンダーで日を選んでも下書きに入るだけで確定しない（Enter・Tab・セルの外を押すと確定）、Esc の 1 回目はカレンダーを閉じ 2 回目で編集を取り消す、ボタンや日をマウスで押しても確定も編集欄の消失も起きない（`relinquishFocus` の判定を部品全体に広げた）。`parseCellInput` の date が素通しをやめ、寛容な形（`2026/11/7`・全角など）を `YYYY-MM-DD` に直し、空は `null`、実在しない日・別の順・時刻付きは失敗にする（年を省いた `11/7` はセルで打ったときだけ今年として受け付け、貼り付けと CSV では失敗）。セルの確定・貼り付け・CSV 取り込み（`convertCsvRow`）に効く。`columnsFromSchema` の date の列に forms と同じ形式・`min`／`max`・`isDateDisabled` の検証を追加（`SchemaField` に `isDateDisabled`、`ColumnValidationMessages` に任意の `dateInvalid`・`dateMin`・`dateMax`・`dateDisabled`、既定は日本語）。`GridColumn` に任意の `editorMin`・`editorMax`・`isDateDisabled`（カレンダーの範囲と無効日）を追加。admin-template はルートのレイアウトで `@banto/ui` の `DateInput` を注入し、ui-demo に日付の列を持つグリッドの見本を置いた（[date-time-pickers.md](docs/design/date-time-pickers.md) §6 の PR-4）。**派生アプリへの影響: date のセルの空が `''` から `null` に変わり、今まで素通しで入っていた日付でない文字列は入らなくなる**。移行は [docs/upgrading.md](docs/upgrading.md)「グリッドの日付のセル」。
- feat(forms): `@banto/forms` の date 型に日付ピッカーの注入の口を追加（`provideFieldInputs({ date })` の context と `BantoForm` の `fieldInputs` prop。prop が型ごとに優先し、注入が無ければネイティブの入力のまま）、`FormDraft` 用の `DraftDateField` を追加。`validateField` に date の形式（`YYYY-MM-DD` の実在の日）・`min`／`max`（`FieldDef` の `min`／`max` を `number | string\|number | string` に広げ、date は正規の文字列で読む）・`isDateDisabled` の検証を追加（`ValidationMessages` に任意の `dateInvalid`・`dateMin`・`dateMax`・`dateDisabled`、既定は日本語）。`FormDraft.commit` は寛容な日付の文字列を `YYYY-MM-DD` に直す。admin-template はルートのレイアウトで `@banto/ui` の `DateInput` を注入し、ui-demo の Modal にも日付の入力を置いた（[date-time-pickers.md](docs/design/date-time-pickers.md) §6 の PR-3）。`@banto/grid-svelte` の `SchemaField` の `min`／`max` も鏡像として `number | string\|number | string` に広げた（数値の範囲だけを読む）。**派生アプリへの影響: 空の日付が `''` から `null` に変わる**（`DateField` の `onInput`・`createFormStore`／`createFormDraft` の初期値・`FormDraft.commit`）。移行は [docs/upgrading.md](docs/upgrading.md)「日付のフィールド」。
- feat(ui): `@banto/ui` に時刻の入力 `TimeInput`（直接打てる入力欄 ＋ 時刻の一覧。APG の combobox ＋ listbox で、一覧を開いてもフォーカスは入力欄のまま `aria-activedescendant` で項目を指す。`step`（分）を指定すると一覧はその刻み、省略すると 30 分刻みで手入力は任意の分を受け付ける。`min`／`max` の外の時刻は一覧で選べない）と、時刻の純粋関数（`parseTimeText`・`parseIsoTime`・`timeOptions`・`isOnTimeStep`・`nearestTime` など、`datetime.ts`）を追加。値は `HH:mm`（24 時間）か `null` で、表示はロケールによらず `HH:mm`。`UiMessages` に任意の文言 `timePickerOpen`・`timePickerList`・`timeFormatHint` を追加（既定は日本語）。ポップオーバーの中だけをスクロールする処理を内部モジュール（`anchoredPopover.ts` の `revealInPopover`）へ移して `DateInput` と共有（`DateInput` の挙動は不変）。ui-demo に見本を掲載し、一覧を開いた状態の基準画像を追加（[date-time-pickers.md](docs/design/date-time-pickers.md) §6 の PR-2）。派生アプリへの影響: 追加のみ。forms・grid に時刻の型はまだ無く、つなぎ込みは PR-5。
- feat(ui): `@banto/ui` に日付の入力 `DateInput`（直接打てる入力欄 ＋ 横のボタンで開くカレンダー。APG の Date Picker Dialog に沿ったキー操作・`min`／`max`・`isDateDisabled`・`Intl` による月名・曜日名・`locale`／`weekStartsOn`）と、解析・暦の純粋関数（`parseDateText`・`addMonths`・`monthGrid` など、`datetime.ts`）を追加。値は `YYYY-MM-DD` か `null`。`UiMessages` に任意の文言 `datePickerOpen`・`datePickerChange`・`datePickerDialog`・`datePickerPrevMonth`・`datePickerNextMonth`・`datePickerPrevYear`・`datePickerNextYear`・`datePickerToday`・`datePickerClear`・`dateFormatHint` を追加（既定は日本語）。`Menu` の位置決めを内部モジュール（`anchoredPopover.ts`）へ切り出して共有（`Menu` の挙動は不変）。ui-demo に見本を掲載し、カレンダーを開いた状態の基準画像を追加（[date-time-pickers.md](docs/design/date-time-pickers.md) §6 の PR-1）。派生アプリへの影響: 追加のみ。forms・grid の date 型は今までどおりネイティブの入力で、つなぎ込みは後の PR。
- fix(theme, ui): テーマ `glass` で、日付・時刻ピッカー（DateInput / TimeInput / DateTimeInput / DateRangeInput）や Menu・FilterPopover・ColumnsMenu・TreeSelect・OverlayPanel・CommandPalette・Toast など浮く面の背景が半透明で、下のページの文字が透けて読みにくかった。`--banto-surface-overlay` を glass では不透明（明 `#ffffff` / 暗 `#262a31`）に固定（文字とのコントラストは明 16.9:1・暗 12.0:1）。ドックのランチャーバーの地は `surface-overlay` の 50% なので、glass では以前より少しだけ濃くなる（標準テーマと同じ見え方）。あわせて、面の上に置く primary の文字色のトークン `--banto-primary-text`（明 `#2563eb`・暗 `#60a5fa`）を足し、ピッカーの「クリア」「今日」や選択中の値の色を `--banto-primary` から替えた（暗い面 `#262a31` で 3.91:1 だったのが 5.67:1 になり、axe の color-contrast を満たす。標準テーマの暗い配色にあった同じ不足も直る）。
- fix(ui): `TimeInput`・`DateTimeInput` の時刻一覧を、値が空のとき先頭の 00:00 ではなく今の時刻に最も近い項目（刻みに合わせ、min / max の範囲に収める）を指してスクロールして開くようにした（値は変えない。値があるときは従来どおり選択中の項目へ。[date-time-pickers.md](docs/design/date-time-pickers.md) §5.4）。「今」は端末の時計。
- fix(admin-template): `items.updated_at` を、アプリのプロセスが動く PC のローカル日付（Rust の `chrono::Local`、`YYYY-MM-DD`）で書くよう修正（PR #533）。これまでは SQL 式（SQLite の `date('now')` = UTC、PostgreSQL の `CURRENT_DATE::text` = DB サーバーの TZ）で書いていたため、日本時間 0〜9 時に保存した行が前日の日付になり、ピッカーの「今日」での期間絞り込みに出なかった。日付は SQL にパラメータで束縛し、`ItemsService::with_today` でテストから固定できる。派生アプリへの影響: `updated_at` の基準が「サーバーの UTC／DB の TZ」から「アプリのローカル日付」に変わる（意図した挙動変更）。既存の行は書き換えない。`admin-template-core` に `chrono`（`clock` のみ）が依存として増える（ADR-0002 の例外、[ADR-0028](docs/adr/0028-chrono-local-date.md)）。保存形式（TEXT の `YYYY-MM-DD`）は変わらない。
- fix(admin-core, banto-storage): InMemory の DataProvider の `lt`/`lte`/`gt`/`gte` が日付・日時の文字列を `Date.parse` で比べ、SQL（TEXT の文字列比較。PostgreSQL は `COLLATE "C"`）と食い違っていた（日付は UTC・日時はローカル解釈で、混ざると順序がずれる）のを、両方が数値でない文字列同士は符号単位順の文字列比較にそろえた。数値の比較は変えない。共通 fixture `filter-between-parity.json` に `compare` を足し、SQLite・PostgreSQL・InMemory で突き合わせる。
- fix(ui, grid-svelte): grid のセル編集の日付・時刻部品を行に収める。`.cell-editor-host` が `--banto-control-height` を行の内側（既定 36px の行は下罫線を引いた 35px）に上書きし、`--banto-time-input-width`・`--banto-datetime-input-width` も `100%` にしてセル幅に広げる。3 つの幅の変数を公開の調整点として文書化し、幅 320px・文字 200% の e2e（`e2e/visual/date-picker-narrow.spec.ts`）を追加
- fix(users): 新しく作るアカウントのユーザー名に `.` を使えないようにする（初回セットアップ・ユーザー追加が `username` のフィールドエラーで拒否する）。利用者ごとの UI 設定のキー `ui.{username}.{key}` が `.` 入りの名前で他の利用者のキーと衝突し得たため。キーの形式は変えない。この制限より前に作られた `.` 入りのアカウントはそのまま使える（ログイン・編集・削除・パスワード変更は変わらない）が、UI 設定のキーが衝突し得る点は残る
- fix(scaffold): 添付を外すプリセット（minimal / standard / display）が `apps/admin-template/core/src/rest/attachments.rs` を消さず、`mod attachments;` だけ消えて「コンパイル対象外・削除済みの `crate::attachment_wiring` を参照する」孤児ファイルが残っていたのを修正。あわせて `rest/mod.rs` に残って unused import 警告（`-D warnings` で失敗）になっていた 5 件（`Bytes`・`Query`・`Response`・`BantoError`・`Deserialize`）を外す。`scaffold.test.mjs` に回帰テスト、`remove-optional-assets.md` の添付の手動手順にファイル削除と import 整理を追記。
- perf(admin-template): 期間の絞り込み `between` の PostgreSQL の式 `CAST(列 AS TEXT) COLLATE "C"` に合わせた索引を `items.updated_at` に追加（migration `0009_items_updated_at_index.sql`、SQLite は通常の索引）。`pg_smoke` で `EXPLAIN` により使われることを確認。scaffold は items を外すとき 0009 も外す。派生アプリ向けの注意は [docs/upgrading.md](docs/upgrading.md)「期間の絞り込み」。（#536）
- refactor(charts): `@banto/charts` の CSS の生の寸法（文字サイズ 25 宣言すべて・余白 12・枠線幅 2）を `--banto-font-size-*` / `--banto-space-*` / `--banto-border-width` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-5）。SVG の軸・凡例の文字は `10px`・`11px` → `xs`・`sm`、Tooltip・GanttChart の項目名の `12px` と空状態の `0.85rem` → `md`、Gauge の値の `1.6rem` → `xl`。**挙動の変化**: チャートの文字が root の文字サイズとトークンの上書きに追従するようになったので、軸ラベルの幅の見積もり（`core/labels.ts`）に、描画したラベルの計算済みの文字サイズを渡すようにした（D9。読めない SSR・テストでは従来どおり 11px）。root の文字サイズを大きくした環境やトークンを上書きした派生アプリで、長い軸ラベルが切れず左右の余白が広がる。あわせて、余白を固定値（左 48px・Pareto の右 40px）で持っていた縦の `BarChart`・`BoxPlot`・`Histogram`・`ParetoChart` も既定の余白を下限として目盛りの幅に合わせて広がり（`margins` を渡したときはその値のまま）、`RadarChart` は周囲のラベルの余白を文字サイズに比例させ、左右のラベルが収まる半径に抑える（`core/radar.ts` に `labelFitRadius` を追加。index からは出さない）。見積もりの余白の上限（既定 140px）も、11px 基準で文字サイズに比例する（`max` を渡したときはその値）。標準の 14px でも、見積もりが既定の余白を超える目盛り（例: 縦の棒グラフの `100,000`）では余白が数 px 広がる。丸めにより文字サイズが最大約 0.35px（Gauge の値は 2.1px）、余白が最大約 1.4px 動く。左右の余白は、測ったコンテナの幅が分かるときはそれぞれ幅の 40% で止まる（狭い幅で描画域が潰れないように。横の `BarChart`・`Heatmap`・`GanttChart` と縦の 4 グラフにも適用）。上限に当たってもなお収まらない項目名（横の `BarChart`・`Heatmap` の縦軸・`GanttChart` のタスク名・`RadarChart` の周囲のラベル。`RadarChart` の半径は使える大きさの半分を下限にする）は、末尾を「…」で切り、全文を SVG の `<title>` に入れる。線の太さ・ドット・色見本の大きさなどの部品の形は対象外。公開 API: props は変えない。`leftMarginFor`・`rightMarginForLastTick` の options に省略可能な `totalWidth` を追加（`leftMarginForTicks` と同じ 40% の上限。省略時は従来どおり）。`truncateLabel` を `core/labels.ts` に追加（index からは出さない）。`leftMarginFor` の丸めを四捨五入から切り上げに変更（余白を決めたラベルが切られないように。1px 未満の差）。
- refactor(admin-template): ログイン・サイドバー・ヘッダー・起動スプラッシュ・エラー画面・シェルの本文領域（`(app)/+layout`）・`ui-demo`・`app.css` の CSS の生の寸法（余白 64 値・文字サイズ 17・枠線幅 12）を `--banto-space-*` / `--banto-font-size-*` / `--banto-border-width` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-6d。これで admin-template の画面の移行は完了、残りは機械検査 D8）。派生アプリへの影響: 丸めにより余白が最大約 2.1px、文字サイズが最大約 3.5px（ログインの見出し `1.5rem` → `xl`）動く箇所がある。サイドバーの幅・アイコン／ロゴ・件数バッジ・強調の縁・1px の区切り線・ログインのカード幅は対象外。API・DOM は変えない。
- refactor(admin-template): ダッシュボード（`dashboard/+page.svelte`、`DashboardPanel`、`DashboardMemoField`、別窓の `panel/[id]`）の CSS の生の寸法（余白 33 宣言・文字サイズ 17・枠線幅 6）を `--banto-space-*` / `--banto-font-size-*` / `--banto-border-width` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-6c）。派生アプリへの影響: 丸めにより余白が最大約 1.4px、文字サイズが最大約 2.1px（KPI の値の `1.6rem` → `xl`）動く箇所がある。グリッドの列幅・カードの最小寸法・アイコン・パネルの高さ・999px 角丸は対象外。API・DOM は変えない。
- refactor(admin-template): 一覧・詳細画面（items の一覧・グリッド 2 種・`[id]`・`new`・`report`、users、audit-log、tree、`DraftSettleDialog`）の CSS の生の寸法（余白 59 宣言・文字サイズ 25・枠線幅 10）を `--banto-space-*` / `--banto-font-size-*` / `--banto-border-width` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-6b）。`@banto/theme` に本文の大きさのトークン `--banto-font-size-base`（`1rem`。追加のみ・後方互換）を足し、設定画面のカード見出しの `font-size: 1rem` もこれへ置き換えた。派生アプリへの影響: 丸めにより余白が最大約 1.4px、文字サイズが最大約 1.05px（audit-log の詳細見出しの `0.95rem`）動く箇所がある。強調の縁（3px）・列幅・max-width・視覚的に隠す要素（sr-only）の寸法は対象外。API・DOM は変えない。
- refactor(admin-template): 設定画面（`apps/admin-template/src/routes/(app)/settings/settings.css`）の CSS の生の寸法（余白 54 宣言・文字サイズ 18・枠線幅 11）を `--banto-space-*` / `--banto-font-size-*` / `--banto-border-width(-strong)` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-6 のうち設定画面）。派生アプリへの影響: 丸めにより余白が最大約 1.4px、文字サイズが最大約 0.7px 動く箇所がある。外観プレビューの中の寸法（80×48 などの大きさ・内側の余白）・列幅・`max-width`・本文サイズの `1rem` は対象外。API・DOM は変えない。
- refactor(dock-svelte, report, attachments): `@banto/dock-svelte`・`@banto/report`・`@banto/attachments` の CSS の生の寸法（余白 25 宣言・文字サイズ 18・枠線幅 11）を `--banto-space-*` / `--banto-font-size-*` / `--banto-border-width(-strong)` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-4）。派生アプリへの影響: 丸めにより余白が最大約 1.4px、文字サイズが最大約 1.1px 動く箇所がある。リサイズハンドル・アイコンの大きさ・列幅などの部品の形と、印刷用の CSS（`print.css`・`@page` の余白・用紙の幅。mm / pt / em 単位で紙面基準）は対象外。API・DOM は変えない。
- refactor(grid-svelte, forms, tree-svelte): `@banto/grid-svelte`・`@banto/forms`・`@banto/tree-svelte` の CSS の生の寸法（余白 47 宣言・文字サイズ 19・枠線幅 27）を `--banto-space-*` / `--banto-font-size-*` / `--banto-border-width(-strong)` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-3）。派生アプリへの影響: 丸めにより余白が最大約 2.1px（グリッドの集計チップなどの `0.1rem`。ほかは約 1.4px 以内）、文字サイズは最大約 0.7px 動く箇所がある。列幅・アイコンの大きさ・区切り線などの部品の形は対象外。API・DOM は変えない。
- refactor(ui): `@banto/ui` の CSS の生の寸法（余白 70・文字サイズ 17・枠線幅 14）を `--banto-space-*` / `--banto-font-size-*` / `--banto-border-width` へ置き換え（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §6 の PR-2）。派生アプリへの影響: 丸めにより余白が最大約 1.4px（`LauncherBar` の `top` など）、文字サイズは最大約 0.7px 動く箇所がある。API・DOM は変えない。
- refactor(core): 手書きの日付変換（Howard Hinnant の `civil_from_days` の 3 コピー: `banto-attachments`・`banto-admin-services` の `backup.rs`・app の `core/src/db.rs`）を `chrono`（`default-features = false`、feature なし。`banto-core` が依存）に置き換え、`banto_core::datetime` の `iso_datetime_from_system_time` / `iso8601_utc_from_system_time` / `iso_date_from_days_since_epoch` の 1 か所にまとめた。DB に保存する形式・ファイル名の形式・エポック前や小数秒の扱いは変えない。範囲外の値（バックアップの mtime など）は panic せずエポックにする。`Cargo.lock` に新しい crate は増えない。派生アプリへの影響: `banto-core` が `chrono` に依存する。理由と代替案は [ADR-0029](docs/adr/0029-chrono-datetime-formatting.md)、conventions §3 の表を更新。
- refactor(core): REST と Tauri に重複していた処理を共通化した。item 削除時の添付の掃除と監査 detail（`sweep_item_attachments`）・添付の監査 detail（`attachment_audit_detail`）は `admin-template-core` の `attachment_wiring` へ、監査ログ一覧の前の保持期間削除は `AuditLogService::prune_before_list` へまとめた。挙動は変えない。派生アプリへの影響: 添付を手で外す場合は `attachment_wiring.rs` も消す（[remove-optional-assets.md](docs/recipes/remove-optional-assets.md)、`pnpm scaffold` は対応済み）。
- refactor(server): LAN 到達先のアドレスを返す `banto_server::lan_addrs_for_bind` を追加し、`lan_urls_for_bind` はそれを URL に整形するだけにした（シグネチャと返り値は変えない）。`users_create` の応答型は REST と Tauri で `banto_admin_services::users::UserIdentityView` にまとめた（JSON の形は変えない）。
- refactor(server): 使われていなかった `PortFallbackError::into_error` を削除した。派生アプリへの影響: 呼んでいる場合は `PortFallbackError` を `match` して `error` を取り出す（`Exhausted { error, .. }` と `Failed(error)`）。
- refactor(ui,grid): `@banto/ui` の DateInput / DateTimeInput / DateRangeInput / TimeInput に 4 つ並んでいた「`pointerdown` を root から外へ出さない」`$effect` を、内部の `stopPointerdown`（`{@attach}`、ネイティブ listener のまま）にまとめた。`@banto/grid-svelte` の `core/dateRange.ts` にあった `isLeapYear` / `daysInMonth` / `pad` の複製を `core/date.ts` の共有に寄せ、`@banto/ui` の未使用だった `endOfMonth`（package 外へ export していない）を削除した。挙動と公開 API は変えない。
- chore(verify): verify-architecture に文字サイズと枠線幅の生値を検査する rule `raw-dimensions` を追加（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) §7 D8、conventions §9）。`packages/*/src` と `apps/admin-template/src` の `<style>`・`.css` で `font-size`・`font`・`border` 系・`outline` 系の幅に生の絶対値があると落ちる（余白は見ない。例外は `RAW_DIMENSION_ALLOWLIST` に理由つき）。残っていた `@banto/ui` の `font-size: 1rem` 6 件・`panel/[id]` の `1px`・display 雛形の `1rem`/`0.9rem` をトークンへ（ずれは雛形の 0.35px のみ）。派生アプリへの影響: verify-architecture は scaffold でそのまま配られるので、派生アプリが `pnpm verify:architecture` を回すと自分の `packages/` と `apps/admin-template/src` に足した CSS も同じ検査に掛かる（scaffold 直後の 4 プリセットは通ることを確認済み）。新しく書く CSS は `--banto-font-size-*`・`--banto-border-width*` で書き、部品の形などの例外は許可リストへ足す。

## [6.10.0] - 2026-11-05

**v6.10.0 — グリッド・フォーム・設定画面のアクセシビリティ修正と、共通の入力スタイル（`@banto/theme` の opt-in クラス、`BantoForm` の `appearance="underline"`）の追加。** 版の種類: minor（機能追加。公開 API の削除・改名なし。挙動変更は下の「移行注意」を参照。[docs/publishing.md](docs/publishing.md)「バージョニング規約」）。
派生アプリへの影響: git 依存のタグは `v6.9.1` から `v6.10.0` に上げられるが、`BantoForm` の入力 ID・入力の既定背景・グリッドのセルエラー表示は挙動が変わるため、該当する画面の確認が要る。コピーしたテンプレートは、設定画面・ログイン・ユーザー管理・商品作成などの取り込みが任意で可能。

| 経路                             | 影響         | 内容                                                                                                                                                                      |
| -------------------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり         | `v6.9.1` → `v6.10.0`（npm と Rust を同じタグに）。追加 API あり、公開 API の削除・改名なし。挙動変更（入力 ID・既定背景・セルエラー・optional message）は下の「移行注意」 |
| B. コピーしたテンプレート        | あり（任意） | 設定画面・ログイン・ユーザー管理・商品作成/編集・メッセージ辞書・CSS・ファイアウォール補助プログラム（`elev`）の変更。取り込まなくても動く                                |
| C. DB・設定・配布資産            | なし         | マイグレーション、`tauri.conf.json`（版数以外）、設定キーの変更は無い                                                                                                     |

### A. 共通パッケージ・クレート

- 対象: `@banto/grid-svelte`・`@banto/forms`・`@banto/theme`・`@banto/ui`（実装変更あり）、`banto-admin-services`（`sysinfo` 0.40 対応。公開 API は不変）。他のパッケージ・クレートは版数と `svelte` の範囲（`^5.57.3`）のみ。
- 更新: `v6.9.1` → `v6.10.0`（npm と Rust を同じタグに）。
- 追加 API（いずれも任意。既定の挙動は維持）:
  - `@banto/forms`: 型 `FormAppearance`（`'default' | 'underline'`）、`BantoForm` の `appearance` プロパティ（既定 `'default'`）、8 種類の field コンポーネントの `id`・`aria-describedby`・`class` プロパティ（`id` 未指定なら従来どおり項目名）。
  - `@banto/ui`: `PageHeader` の `hideTitle`（見出しを読み上げ用に残し、表示は非表示にする）。
  - `@banto/theme/css`: opt-in クラス `.banto-field`（`-control`・`-label`・`--stacked`）、`.banto-switch-field`、`.banto-section-nav`。
  - `@banto/grid-svelte`: 任意の messages `filterAppliedDescription`・`filterOperatorLabel`・`filterValueLabel`・`inlineEditErrorLabel`・`inlineEditErrorHint`。
- 移行注意（消費側に影響する挙動変更。どれも型エラーにはならない）:
  1. **`BantoForm` 内部の入力 ID**: 入力の `id` が項目名（`def.name`）から、フォームごとに一意な生成 ID に変わる。`document.getElementById(項目名)` や `#項目名` のセレクタで入力を参照しているテストやスクリプトは、ラベル経由（`getByLabel` など）に置き換える（#498）。なお readonly のテキスト系項目は `disabled` ではなくネイティブの `readonly` になる（select・checkbox は従来どおり `disabled`）。
  2. **入力・ネイティブ select の既定背景が透明になる**: `@banto/forms` の各 field の背景が不透明な塗りから `transparent` になる。不透明な背景を前提にした画面は、親の背景との重なりで読みにくくならないか確認する（[ADR-0025](docs/adr/0025-transparent-control-backgrounds.md)、#502）。
  3. **グリッドのセルエラー**: `BantoGrid` が `.banto-grid-frame` の wrapper を持つようになり、セルエラーは表の可視範囲に収まるキーボード読み取り可能な領域で表示される。エラー中の Tab はエラー領域へ移動し（再送信しない）、再試行は Enter で行う。`.banto-grid` の直下構造やエラー中の Tab に依存する CSS・テストは見直す（[ADR-0027](docs/adr/0027-grid-error-reader.md)、#505・#507・#508）。
  4. **optional message の追加**: `@banto/grid-svelte` の messages に上記 5 件を追加した（既定の日本語文言あり。未指定でも動く）。多言語化している派生アプリは辞書に追加する（#505・#506・#508・#509）。
- 依存を上げずに留まれるか: できる（`v6.9.1` のまま使える）。

### B. コピーしたテンプレート

- 対象: `apps/admin-template/src/routes/(app)/settings/`（`+layout.svelte`・各 `*Section.svelte`・`LanReachCheckPanel.svelte`・`settings.css`）、`login/+page.svelte`、`(app)/users`・`items`・`items/new`・`items/[id]`・`audit-log`・`dashboard`・`tree`・`ui-demo`、`src/lib/`（`Header.svelte`・`navigation.ts`・`i18n.ts`）、`src/app.css`、`messages/ja.json`・`en.json`（`grid.*` の追加ほか）、`elev/src/powershell.rs`・`rules.rs`、`src-tauri/src/firewall_status.rs`、`e2e/`。
- 関連 Issue・PR: Issue #495、PR #496、#497、#499〜#511。
- 手で取り込む変更: 設定画面の下線型入力・ナビゲーション・スイッチ（[ADR-0022](docs/adr/0022-settings-controls.md)、[ADR-0023](docs/adr/0023-shared-control-styles.md)）、`BantoForm appearance="underline"`（[ADR-0024](docs/adr/0024-schema-form-appearance.md)）、透明な入力背景（ADR-0025）、共通のスイッチ・checkbox（[ADR-0026](docs/adr/0026-shared-boolean-controls.md)）、グリッドのエラー読み取り（ADR-0027）。ファイアウォール支援の段階 1 は、識別子検証・ルール名・PowerShell 変換を段階 2 の `elev` の関数に共有した（#511）。外から見える挙動は変えない。
- 派生側の独自変更と衝突しやすい箇所: 設定画面の各セクションとその CSS、ログイン画面の入力、`app.css` の入力スタイル、`elev` と `firewall_status.rs`。
- 取り込まなくても動くか: 動く（A の移行注意 1〜3 の確認は要る）。
- 手本: 上記の `apps/admin-template/` のファイル。

### C. DB・設定・配布資産

- マイグレーション: 不要。
- 設定キー・`tauri.conf.json`・配布物: 変更なし（`tauri.conf.json` は版数のみ）。
- 戻せる条件: DB・設定は変わらないため、タグを戻すだけで戻せる。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. `BantoForm` の入力を ID で参照している箇所、入力の背景を前提にした画面、グリッドのセル編集エラーの表示と Enter での再試行、設定の各カテゴリの表示と保存。
3. Rust: `cargo check` / `cargo test`。

### セキュリティ

- なし。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `0acaa5b`、`workflow_dispatch`）: [run 41876322896](https://github.com/tyaro/banto/actions/runs/41876322896)（success）。
  - タグの push（`v6.10.0`、main の `0acaa5b`）: [run 41879665011](https://github.com/tyaro/banto/actions/runs/41879665011)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。Node.js は npm のジョブも diagnostic のジョブも同じ版だった。

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.22.1                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.3                         |
    | SvelteKit          | 3.1.0                          |
    | Vite               | 8.3.5                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.1（58cf8f9c3 2026-10-13） |

  - 出所: Node.js は `node: v24.22.1`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.3` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.1`。

### 変更点

- **refactor(firewall):** 段階 1（読み取り）の識別子検証・グループ名・プログラムルール名・PowerShell 単一引用符・`-EncodedCommand` 変換を、段階 2 の helper（`admin-template-fw-elev`）の関数へ一本化した。段階 1 が段階 2 のルールを見つけられる条件をコメントの約束ではなくコンパイルで保つ。移動のみで挙動・Tauri コマンド・TS 側は変えない。

- **refactor(grid):** `BantoGrid` のセルエディタ（select / checkbox / text・number・date）のテンプレートを `CellEditor.svelte` へ切り出した。DOM・属性・挙動は変えず、編集の状態遷移・キー/blur 処理・フォーカス処理は `BantoGrid` に残す。公開 API は変えない。

- **fix(grid):** 適用済みフィルタに二重下線と列固有の説明を追加。強制配色でも色以外の印を残し、ボタン幅と開閉・条件適用・フォーカス処理を維持する。説明は optional message 経由で日英へ対応（#495）。

- **fix(grid):** 長いセルエラーを表の可視範囲に収め、折返し・上下切替・領域内スクロールで全文を読めるようにした。scrollport と editor DOM を保ち、Tab でエラー参照、領域の Shift+Tab / Escape で入力へ戻る。エラー中の再試行は Enter とし、読み直しによる再送信を防ぐ。新しい wrapper とメッセージの移行注意を記載（#495、ADR-0027）。

- **fix(grid):** セル編集で変換中（`isComposing` / `keyCode 229`）・処理済みのキーによる保存・取消・移動を防ぐ。フィルタの Enter / Escape にも229互換判定を追加。通常キーと pending 抑止・blur 確定・編集セッションは維持する（#495）。

- **fix(grid):** フィルタの条件・値へ個別の名前を追加し、展開状態・dialog 参照・開閉フォーカスを整えた。同じボタンで閉じ、内部の Escape・適用・クリア後は元へ戻り、外クリックではフォーカスを奪わない。グリッド・見出し・フィルタに実線フォーカス、強制配色の選択範囲に破線枠を追加（#495）。
- **fix(grid):** 数値フィルタを空にして適用すると `NaN` の条件が残る不具合を修正。数値の `0` は維持し、空欄は既存の仕様どおり条件解除として扱う。

- **fix(grid):** セル editor の入力名・検証状態・エラー関連付けを追加し、保存待ちを編集中セルの `aria-busy` で示す。エラー ID はグリッドごとに一意とし、checkbox editor の寸法を共通トークンへ揃えた。編集・保存・選択・フォーカス処理は維持する（#495）。

- **feat(theme):** 設定のスイッチを theme CSS の opt-in class に共通化。native 状態・ラベル・Space 操作を保ち、forced-colors でもトラック・丸・フォーカスを識別できるようにした（#495、ADR-0026）。
- **style(forms):** フォームと列表示メニューの native checkbox の寸法・実線フォーカス・無効状態を統一。最後の表示列のロックや readonly の扱いは維持する。
- **fix(ui):** 設定全カテゴリの320px・文字200%表示に対応。カード幅、ボタン高さ、長いラベル、QR、ファイアウォール情報の折返しとヘッダーの省略表示を調整。列表示メニューが表ヘッダーの背面へ隠れる問題も修正した。

- **fix(settings):** 現在のパスワードだけが入力・自動入力された場合に未保存の変更と表示しない。新パスワードまたは確認欄の入力を未保存として保護し、失敗・破棄・保存中のガードは維持する。

- **style(ui):** シェル内のページは内容側の重複タイトルを非表示にする。`PageHeader hideTitle` で読み上げ用の見出しと説明・操作を残し、商品作成・編集のタイトルはシェルへ表示する。部品単独の既定表示は維持する。

- **style(forms):** 入力・ネイティブ select の既定背景を透明にし、hover / readonly でも塗りを加えない。共通下線型、`appearance="default"`、各 field の直接利用、従来の `.banto-input` が対象。枠・下線・フォーカス・文字色・無効状態の減光や破線は維持する（#495、ADR-0025）。

- **feat(forms):** `BantoForm` に任意の `appearance="underline"` を追加し、対応版 theme の共通スタイルを商品・ユーザー管理のフォームで採用した。ラベルは上に固定し、checkbox と既定表示は維持する。各 field の `class` 転送、固定ラベルでの date / textarea 対応も追加。値・検証・送信・エラー関連付けは変わらない（#495、ADR-0024）。

- **refactor(login):** ログイン・初回セットアップの入力を theme の共通スタイルへ移行し、長いパスワード項目名は入力の上に表示する。フォーム全体のエラーを alert として通知し、認証処理・自動入力用属性・LAN のログイン保持条件は維持する（#495）。

- **refactor(theme):** 設定で採用した下線型入力・浮動ラベル・ページナビを `@banto/theme/css` の opt-in クラスとして共有し、設定画面を移行した。app.css / Tailwind なしでも利用でき、長いラベルには通常フローで上に表示する形式を用意した。既存フォームの既定表示・SCADA 側の採用範囲は維持する（#495、ADR-0023）。

- **fix(forms):** `BantoForm` のラベル・入力・エラーをフォームごとに一意な ID で関連付けた。内部の入力 ID は項目名から生成 ID に変わるため、DOM 参照はラベル経由へ移行する。各 field の直接利用では既定 ID を維持し、任意の `id`・`aria-describedby` を追加した。テキスト系の readonly を disabled から分離し、読み取り専用欄の blur や数値ドラフトの確定が状態を変えないようにした。select / checkbox の disabled 表示と、readonly 値の検証・送信は維持する。forced-colors でもフォーカス枠が残るようにした（#495）。

- **chore(deps):** Svelte・Paraglide・Lucide・typescript-eslint を更新し、外部利用 fixture の Svelte 範囲と lockfile を管理アプリに揃えた（#494）。
- **chore(deps):** `uuid` を 1.28.0 から 1.29.0 に更新した（#492）。
- **ci:** `taiki-e/install-action` を 2.88.0 のコミット SHA に更新した（#491）。

- **ui:** 設定カテゴリの下線型ナビゲーションと、移動型ラベル・下線付きのテキスト系入力およびネイティブ select を設定画面の正式デザインとして採用した（#495、[ADR-0022](docs/adr/0022-settings-controls.md)）。
- **ui:** 設定画面でヘッダーと重複していた内容側のタイトルを非表示にし、説明文とカテゴリナビゲーションから始まる構成にした。読み上げ用のページ見出しは維持した。

- **chore(deps):** `sysinfo` を 0.39.6 から 0.40.1 に更新し、初期化 API の `Result` 化に対応した。初期化できない場合はアプリの起動を止めず、従来の `metrics: null` に退避する。公開 API、CPU の更新間隔、`system` feature 限定を維持する（#493）。

## [6.9.1] - 2026-10-26

**v6.9.1 — RustSec の依存監査で検出された `ctutils` の脆弱性を修正し、既存の Dependabot 更新を取り込む。** 版の種類: patch（公開 API・アプリの機能・DB スキーマの変更なし。後方互換）。
派生アプリへの影響: git 依存のタグを `v6.9.0` から `v6.9.1` に上げられる。テンプレートをコピーして使う場合、依存と CI の更新は必要に応じて取り込む。

| 経路                             | 影響         | 内容                                                                                                                        |
| -------------------------------- | ------------ | --------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり（任意） | npm と Rust の git 依存を同じ `v6.9.1` タグへ更新できる。公開 API は変わらない                                              |
| B. コピーしたテンプレート        | あり（任意） | `Cargo.lock`・`pnpm-lock.yaml`・Vite の範囲指定・GitHub Actions の更新を取り込める。`Cargo.lock` の更新は脆弱性の修正に必要 |
| C. DB・設定・配布資産            | なし         | マイグレーション、設定キー、配布形式の変更は無い                                                                            |

### 変更点

- **security:** `ctutils` 0.4.2 → 0.4.4。`digest` 0.11.3 を経由する依存に対し、[RUSTSEC-2026-0385](https://rustsec.org/advisories/RUSTSEC-2026-0385) の修正を `Cargo.lock` に取り込んだ（#487、#488、#489）。
- **chore(deps):** npm の minor/patch グループ（Vite 8.3.5 など）と Cargo の minor/patch グループ（Tokio、Tauri など）を更新した。外部 consumer fixture の Vite 範囲と lockfile も管理アプリと一致させた（#488、#489）。
- **ci:** `Swatinem/rust-cache` と `taiki-e/install-action` を更新した（#487）。

### 消費側への注意

- 公開 API・DB スキーマ・設定キーの変更は無い。git 依存を使う派生アプリは、更新する場合に npm と Rust のタグを一緒に `v6.9.1` へ上げる。
- テンプレートをコピーした派生アプリには、今回の lockfile と CI の更新を必要に応じて取り込む。特に `Cargo.lock` の `ctutils` 0.4.4 は依存監査の修正に必要。

## [6.9.0] - 2026-10-22

**v6.9.0 — LAN 公開のファイアウォール支援（#219。状態の確認・別の端末からの到達確認・昇格の補助プログラムによる許可と解除）と、Windows のインストーラの既定を perMachine にして補助プログラムを同梱。** 版の種類: minor（機能追加。後方互換。公開 API の削除・改名なし）。
中身は 3 つ: (1) ファイアウォール支援の段階 1（設定 > サーバ・接続の情報・「Windows ファイアウォールの状態」・「別の端末からの接続確認」。#459 ほか）、(2) 段階 2（昇格の補助プログラム `admin-template-fw-elev` による「ファイアウォールで許可する」「許可を外す」。[ADR-0021](docs/adr/0021-firewall-elevated-helper.md)）と、そのための **Windows のインストーラの既定の perMachine 化・補助プログラムの同梱**、(3) 配布用ビルドへの LAN の Web UI の埋め込み（`tauri:build:windows` に `--features embed-ui`、#478）と、適用状態・Program Files の外のコピーの表示の見直し（#479〜#482）。
派生アプリへの影響: タグを上げるだけで動く（経路 A は追加のみ）。ただしテンプレートを写している派生アプリは、**インストーラの既定が perMachine になり補助プログラムを同梱した**ので、コピー部分（`tauri.conf.json`・`src-tauri/tauri.fw-elev.conf.json`・`scripts/build-fw-elev.mjs`・`apps/admin-template/elev`・NSIS のフック・設定画面ほか）の取り込みが要る。取り込まなければ従来どおり動くが、ファイアウォール支援は使えない。手順と既存の per-user のインストールからの移り方は [docs/upgrading.md §4.1](docs/upgrading.md#41-windows-のインストール形態が-permachine-に変わる219-段階-2)。

| 経路                             | 影響         | 内容                                                                                                                                                                                                                                                                                                                                                    |
| -------------------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり（任意） | `v6.8.0` → `v6.9.0`（npm と Rust を同じタグに）。追加のみ: `banto-server` の `reach_check` モジュール（到達確認の保管所と口）・`bind_without_fallback`、`@banto/theme` の寸法トークン（`--banto-space-*`・`--banto-font-size-*`・`--banto-border-width*`）。既存の API・挙動は変わらない                                                                |
| B. コピーしたテンプレート        | あり（任意） | ファイアウォール支援の設定画面・Tauri コマンド（`firewall_rule_status`・`firewall_rule_change`・`reach_check_*`）・`/reach` ページ・`apps/admin-template/elev`・`tauri.conf.json` の `installMode: "perMachine"`・`tauri.fw-elev.conf.json`・`scripts/build-fw-elev.mjs`・`windows/fw-elev-hooks.nsh`・`server_status` の項目追加。取り込まなくても動く |
| C. DB・設定・配布資産            | あり（配布） | DB のマイグレーションは無い。インストーラの既定が perMachine に変わる（インストール先が Program Files、インストール時に UAC。データは `%APPDATA%\<identifier>\` のまま）。配布用ビルドは `tauri:build:windows`（NSIS のみ）                                                                                                                             |

### A. 共通パッケージ・クレート

- 対象: `banto-server`（`reach_check` の追加・`bind_without_fallback` の追加）、`@banto/theme`（寸法トークンの追加）。他は版数のみ。
- 更新: `v6.8.0` → `v6.9.0`（npm と Rust を同じタグに）。
- 追従: なし（追加のみ。削除・改名した API は無い）。`reach_check_router` はテンプレートの Tauri 組み込みサーバーにだけ載せる（`banto-serve` には載せない）。
- 依存を上げずに留まれるか: できる。

### B. コピーしたテンプレート

- 対象: `apps/admin-template/` の設定 > サーバ・接続（ファイアウォールの情報・状態・許可と解除・別の端末からの接続確認）、`/reach`、`src-tauri`（コマンド・昇格の起動のモジュール・`tauri.conf.json`・`tauri.fw-elev.conf.json`・`windows/fw-elev-hooks.nsh`）、`elev`（`admin-template-fw-elev`）、`scripts/build-fw-elev.mjs`・`scripts/rename.mjs`、CI の該当ジョブ。
- 関連 PR: #219 の各 PR（段階 1 の PR-A・PR-B・PR-C1〜C3、段階 2 の E1〜E4）、#459、#478、#481、#482。
- 手で取り込む変更: 手順は [docs/upgrading.md §4.1](docs/upgrading.md#41-windows-のインストール形態が-permachine-に変わる219-段階-2)。配布用ビルドは `pnpm --filter <app> tauri:build:windows` に切り替え、`server_status` の必須項目 `uiEmbedded` を画面側が読むようにする。
- 派生側の独自変更と衝突しやすい箇所: 設定 > サーバ・接続の画面、`tauri.conf.json` の `bundle`、インストーラの独自のフック。
- 取り込まなくても動くか: 動く（ファイアウォール支援が無いだけ）。ただしインストール形態を変えないなら per-user のままになり、段階 2 は使えない。
- 手本: `apps/admin-template/` の上記ファイル。

### C. DB・設定・配布資産

- マイグレーション: 不要。
- 戻せる条件: DB・設定は変わらない。インストール形態の移り方・戻し方は upgrading.md §4.1。
- 設定キー・`tauri.conf.json`・配布物: `bundle.windows.nsis.installMode` が `"perMachine"`、補助プログラムが本体 exe の隣に入る。`settings_set` は `server.` で始まるキーを拒否する（書き込みは `server_apply` だけ）。
- 順序: A・B を先に完成 → 検証用の環境でインストール・アンインストール（UAC とルールの解除を含む）→ 配布。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画される）。
2. 設定 > サーバ・接続の表示、「ファイアウォールで許可する」「許可を外す」、別の端末からの接続確認、perMachine のインストーラのインストール・アンインストール。
3. Rust: `cargo check` / `cargo test`。

### セキュリティ

- なし。昇格の補助プログラムは本体 exe の隣の固定名だけを起動し、Program Files の外のコピーでは UAC を出さずに止める（[ADR-0021](docs/adr/0021-firewall-elevated-helper.md)）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `workflow_dispatch` し、タグの push でも `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグの前（main の `1bd12fe`、`workflow_dispatch`）: [run 39761779831](https://github.com/tyaro/banto/actions/runs/39761779831)（success）。
  - タグの push（`v6.9.0`、main の `1bd12fe`）: [run 39762214432](https://github.com/tyaro/banto/actions/runs/39762214432)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。Node.js はジョブで違う（`node-version: 24` で最新の 24.x を引くため）: npm のジョブが 24.21.0、diagnostic のジョブが 24.22.0。

    | 項目               | 版                                 |
    | ------------------ | ---------------------------------- |
    | Node.js            | 24.21.0（diagnostic のみ 24.22.0） |
    | pnpm               | 10.33.0                            |
    | Svelte             | 5.57.2                             |
    | SvelteKit          | 3.1.0                              |
    | Vite               | 8.3.4                              |
    | vite-plugin-svelte | 7.3.1                              |
    | TypeScript         | 6.0.3                              |
    | Rust               | 1.99.1（58cf8f9c3 2026-10-13）     |

  - 出所: Node.js は `node: v24.21.0`・`node: v24.22.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.2` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.1`。

### Added

- 設定 > サーバ・接続に「ファイアウォールの許可に必要な情報」を追加した（#219 段階 1 の PR-A、Windows のみ・昇格なし）。稼働中のサーバーの値（`live`）から、実行ファイルの絶対パス・受信・TCP・待ち受け中のポート・プライベート・LocalSubnet を表示・コピーでき、管理者向けの `New-NetFirewallRule`（実行ファイル単位とポート単位の 2 形。ルール名は Tauri の `identifier`、文字列は単一引用符のリテラルにエスケープ）をコピーできる。同じ名前のルールが既にあるときは、コマンドは何も変えずに警告を出して止まる（既存のルールを消したり書き換えたりしない）。コピーの直前に状態を読み直し、適用や新しい読み直しの後に届いた古い応答は表示にもコピーにも使わない。停止中・loopback のみのときは不要と表示する。`server_status`（admin 専用）に省略可能な項目 `executablePath`・`platform` を足した（REST は変更なし）。
- 設定 > サーバ・接続のファイアウォールの欄に「Windows ファイアウォールの状態」を追加した（#219 段階 1 の PR-B、Windows のみ・昇格なし・読み取りだけ）。決まった名前のルール（`<identifier>.lan.tcp.program` / `.port`）ごとに「ルール無し」「あり（期待どおり）」「あり（期待と違う: 項目と値）」「確認できない（理由）」を出し、ルールがあることと LAN から接続できることは別だと明記する。新しい Tauri コマンド `firewall_rule_status`（admin 専用・読み取り・REST なし）は、Windows PowerShell に固定のスクリプトを `-EncodedCommand` で渡して読み、同じ `server_status` の snapshot（`generation`）の実行ファイル・待ち受け中のポートと照合する。照合するのは ActiveStore のその名前のルールで、`EnforcementStatus` が `Full` のときだけ「適用されている」とし、ほかの値は「存在するが適用されていない（理由）」、読めない・未知の値は「適用状態は不明」と分ける。出どころは `-TracePolicyStore` で読み、種別（グループポリシー・MDM・Dynamic など）ごとに添え、取れなければ「出どころ不明」とする。ローカルのルールが無い・値が違うときもそれを添える。コマンドが無い・読み込めないときは「ルール無し」ではなく「確認できない」にする。古い応答や、失敗した再確認の前の結果は表示しない。
- 別の端末からの接続確認（LAN の到達確認）の保管所と口を `banto-server` に追加した（#219 段階 1 の PR-C1、UI なし）。新しいモジュール `reach_check`（`ReachCheckState`・`reach_check_router` ほか、公開 API は追加のみ）は、管理者の画面が発行する使い捨てのトークン（`uuid` v4・期限 5 分・1 回限り・同時に 1 つ・定数時間の比較・待受の世代と `Host` に結び付け）を照合し、別の端末から届いたことをメモリにだけ記録する。未認証の口 `POST /api/reach-check` はセッションを発行せず `{ "result": "<コード>" }` だけを返し、接続元はソケットの値だけで判定し（`X-Forwarded-For` は読まない）、このPC自身（loopback・自分のアドレス）は記録も消費もせず、失敗した照合は接続元 IP ごとに回数制限する（1 分 10 回で 429）。発行も到達も監査しない。テンプレートの Tauri 組み込みサーバーにだけ載せる（`banto-serve` には載せない）。発行のコマンドと画面は後続（PR-C2・PR-C3）で、それまでこの口は常に `unusable` を返す。派生アプリへの影響: 追加のみ（既存の API・挙動は変わらない）。
- 到達確認の Tauri コマンドを追加した（#219 段階 1 の PR-C2、画面は後続の PR-C3）。`reach_check_issue({ host })`（admin 専用・desktop-only・REST なし）は、稼働中の listener の loopback 以外の URL の host に対してトークンを発行し、`{ status: "issued", generation, issueId, url, qrSvg, expiresInMs }`（トークンは `url` の `#t=` の後ろだけ）を返す。発行しないとき（停止中・loopback のみ・IPv6 などの bind・候補に無い host・世代の不一致・自分のアドレスを列挙できない）は `{ status: "refused", generation, reason }` のコードを返す。`reach_check_status()`（admin 専用・読み取り）は最後の発行・このPC自身からのアクセス・別の端末からの記録を返す。`server_apply` は世代を進めるとき（成功時も、適用に失敗して元の listener を戻すときも）同じロックの中で保管所の世代も進め、発行済みのトークンと記録を捨てる。発行も到達も監査しない。
- 設定 > サーバ・接続に「別の端末からの接続確認」の欄と、端末側のページ `/reach` を追加した（#219 段階 1 の PR-C3。ファイアウォールの欄とは別の欄で、Windows 以外でも出る）。稼働中の待受の LAN の URL の候補から選んで確認用の URL と QR を発行し、確認待ちの間だけ 2 秒おきに `reach_check_status` を読み直して、未確認・確認待ち（残り時間）・このPC自身・確認済み（時刻・接続元 IP・使った URL と「その時点・その端末」の注記）・古い（1 時間）・期限切れ（届かないとは断定せず、ネットワーク・ファイアウォール・ベンダー製品・AP の端末間の分離を案内）・読めない（「未確認」にしない）を出し分ける。古い応答や別の世代の応答は出さず、待受が変わったら表示を捨てて読み直す。`/reach` は `(app)` の外（認証の guard の外）で、`#t=` のトークンを読んだらすぐ `history.replaceState` で URL から消し、`X-Banto-Client` 付きの `POST /api/reach-check` の結果コードだけを短い文言（en / ja）で出す。ログイン・セッションは作らない。手順と保証すること・しないことは `docs/recipes/lan-access.md`。
- `@banto/theme` に汎用の寸法トークンを追加した（[theme-dimension-tokens.md](docs/design/theme-dimension-tokens.md) の PR-1、追加のみ・後方互換）。余白の段階 `--banto-space-1`〜`-8`、文字サイズの段階 `--banto-font-size-xs`/`sm`/`md`/`lg`/`xl`（本文は root の `1rem` を継承）、枠線幅 `--banto-border-width`（1px）/`--banto-border-width-strong`（2px）。密度では切り替えない。消費側はまだ使っておらず画面は変わらない。conventions §9 に「寸法」の範囲と例外を明記した。
- ファイアウォールの許可を昇格して行う補助プログラムの crate `apps/admin-template/elev`（`admin-template-fw-elev`、bin + lib）を追加した（#219 段階 2 の E1、[ADR-0021](docs/adr/0021-firewall-elevated-helper.md)。まだどこからも起動されず、画面・インストーラは変わらない）。受ける引数は操作名 1 つ（`firewall-allow` / `firewall-remove` / `firewall-status`）だけで、終了コード 0/1/2/3/4/5/64 で結果を返す。identifier はビルド時の定数（`tauri.conf.json` と一致をテストで確かめる）、ルールは本体 exe 単位の 1 本（受信・許可・TCP・ポート指定なし・Private・LocalSubnet）で、同じ名前でも中身が一つでも違えば「競合」として変えない。helper と隣の本体 exe とそこから Program Files（既知のフォルダ）までの各フォルダを、ハンドルを開いてから所有者・書き込み系の ACE・reparse point で検査し、通らなければ何もせず「前提が無い」で止まる（この判定は lib の純関数で、本体の昇格前の検査からも使う）。ファイアウォールの操作は System32 の Windows PowerShell に固定のスクリプトを `-EncodedCommand` で渡し、環境を作り直して行う。`requireAdministrator` のマニフェストは bin にだけ埋め込む。依存は `windows-sys`・`embed-resource` を直接の依存に足した（どちらも `Cargo.lock` に既にある版で、ビルドに入る crate は増えない）。CI の rust ジョブ（ubuntu / windows）の check・clippy・test の対象にこの crate を足した。
- 昇格の起動のモジュールと Tauri のコマンド `firewall_rule_change({ operation: "allow" | "remove", target: { executablePath, generation } })` を追加した（#219 段階 2 の E2、[ADR-0021](docs/adr/0021-firewall-elevated-helper.md)。画面は後続の E3）。admin 専用・desktop-only・REST なし。昇格を求める前に helper の lib と同じ配置の判定（`placement::check_placement`）を本体側でも行い、通らなければ helper を起動せず UAC も出さずに「前提が無い」を返す。確認画面に出した対象（本体 exe のパスとサーバーの generation）を起動の直前と helper の終了後に照合し、起動前に違えば起動せず再確認を求め（`targetChanged`）、終了後に違えば `stale` にする。UAC の待ちの間はロックを持たない。helper は本体 exe の隣の固定名だけを `ShellExecuteExW` の `runas` で起動し（banto-industrial の `launch.rs` を還元）、UAC の取消（1223）・終了コードを結果のコードにし、どの結果でも段階 1 の読み取りで読み直して返す（終了コード 0 は `done` で、「接続できる」とは言わない）。監査の action `firewall_change`（resource `firewall`）を新設し、成功・失敗・UAC の取消を記録する（監査ログの画面の表示名も追加）。`src-tauri` の依存に helper の lib と `windows-sys`（`Cargo.lock` に既にある 0.61.2、起動のモジュール用の feature だけ）を足した。
- 設定 > サーバ・接続の「Windows ファイアウォールの状態」に、段階 2 の「ファイアウォールで許可する」「許可を外す」を追加した（#219 段階 2 の E3、[ADR-0021](docs/adr/0021-firewall-elevated-helper.md)。admin・デスクトップのみ）。ルールが無ければ許可、あれば解除、状態を読めなければ両方を出す。押すと確認画面に決定 1 の 2 文（全 TCP ポートをプライベート ネットワークから許可する／ローカル サブネットは複数のアダプター・VPN のサブネットを含みうる）、対象の実行ファイルとルール名、この後に UAC が出ることを出し、承認で表示していた `expected.executablePath` と `generation` を付けて `firewall_rule_change` を呼ぶ。待っている間はボタンを止めて UAC 待ちと表示し、結果のコードごとの文言（en / ja）と、結果に付いて返る読み直しで状態の表示を更新する。完了でも「接続できる」とは言わず、到達確認へ案内する。前提が無いときは理由と段階 1 のコマンドへ案内する。

### Changed

- **Windows のインストーラの既定を perMachine にし、ファイアウォールの helper を同梱した**（#219 段階 2 の E4、[ADR-0021](docs/adr/0021-firewall-elevated-helper.md) 決定 2・3・7・8）。`tauri.conf.json` の `bundle.windows.nsis.installMode` を `"perMachine"` にしたので、インストール先が Program Files に変わり、インストール時に UAC が出る（データは `%APPDATA%\<identifier>\` のまま）。インストーラは `pnpm --filter admin-template tauri:build:windows`（`tauri build --config src-tauri/tauri.fw-elev.conf.json`）で作る: その `beforeBuildCommand` が `scripts/build-fw-elev.mjs` で helper を先にビルドし、Tauri の `externalBin` として本体 exe の隣に `admin-template-fw-elev.exe` の固定名で置く（素の `tauri build`・`tauri dev`・`cargo check` は helper を要求しない）。この設定は `bundle.targets` を `["nsis"]` に絞る: ルールを外すアンインストールのフックは NSIS にしか無く、MSI ではアンインストール後もルールが残るので、段階 2 では MSI に対応しない。NSIS の PREUNINSTALL のフック（`src-tauri/windows/fw-elev-hooks.nsh`）が所有するルールだけを外し（フックは先に Tauri の「アプリが動いていれば閉じる」確認を行うので、そこで取り消してもルールは残る。起動するのはインストール先の helper ではなく、ビルド時にアンインストーラへ埋め込んで `$PLUGINSDIR` に展開した写しで、helper に足した `firewall-remove-installed <インストール先>` で Program Files の下の本体 exe の自分のルールだけを外す。インストール先の helper の exe だけが一般利用者に書き換えられる場合に、それを管理者として動かさないため）、外せなくてもアンインストールは止めずにルール名（`<identifier>.lan.tcp.program`）と手で外す方法を表示する（インストール時にはルールを作らない。Tauri の更新ではルールを残す）。`scripts/rename.mjs` が helper の `IDENTIFIER` を `--identifier` に追随させるようにした。CI: tauri-check（Windows）で helper を externalBin の場所へ置いてその設定で `cargo check`、template-acceptance でリネーム後の helper のテストを回す。**派生アプリへの影響**: 既存の per-user のインストールからの移り方、portable・per-user では段階 2 が使えず段階 1 の案内になることは [docs/upgrading.md §4.1](docs/upgrading.md#41-windows-のインストール形態が-permachine-に変わる219-段階-2)。
- 設定 > サーバ・接続の「Windows ファイアウォールの状態」で、ルールの中身が一致して適用状態（`EnforcementStatus`）だけが `Full` でないとき（例: 他社ファイアウォールが有効で `CategoryOff`）、「違う項目」ではなく「あり（内容は期待どおり。ただし Windows ファイアウォールとしては適用されていません）」の見出しを出すようにした（#481、#479）。`CategoryOff` のときは接続確認へ案内する。見出しは警告の色にした（#484）。
- Program Files の外のコピー（per-user・ポータブル・移動したコピー）で「ファイアウォールで許可する」を押したとき、拒否の理由を「補助プログラムが無い」ではなく「Program Files の下にない」にした（#482、#480）。UAC を出さずに止める判断は変わらない。

### Fixed

- **配布用の Windows ビルド（`pnpm --filter admin-template tauri:build:windows`）に LAN 向けの Web UI が入らなかったのを直した**（#478）。`--features embed-ui` を付けたので、別端末が `http://<PC>:<port>/` を開くと実際の画面が出る。`server_status` に `uiEmbedded`（必須）を足し、UI が埋め込まれていないビルド（素の `tauri build`・`tauri dev`）では設定画面が URL・QR・「別の端末からの接続確認」を出さず、確認できない旨だけを出す。
- 内蔵サーバー（LAN アクセス）の `server_status` が、保存した設定と稼働中のサーバーの値を混ぜて返し得たのを直した（#459、#219 の監査）。汎用の `settings_set` は `server.` で始まるキーを拒否し（書き込みは `server_apply` だけ）、status は保存値（`enabled`・`bind`・`port`・`viewerPublic`、フォームの初期値）と、実際の listener の値（`live` の bind・port、`urls`・`qrSvgs`）を同じロックの中で読んだ 1 つの snapshot として返す。新しい省略可能な項目 `generation`（適用のたびに変わる）・`applyFailure`（ポート使用中・bind の失敗・保存の失敗と、元のサーバーを戻せたか）を足した。`server_apply` の失敗時は、保存値ではなく稼働していた listener のアドレスとポートで戻す。`banto-server` に、ポート使用中をほかの失敗と分けて返す `bind_without_fallback` を追加（追加のみ）。

## [6.8.0] - 2026-10-21

**v6.8.0 — サイドバーの代わりに選べるドック（ランチャー）、temp-scada からの共有部品の還元、シェルと設定の UI の見直し。** 版の種類: minor（機能追加。後方互換。公開 API の削除・改名なし）。
中身は 3 つ: (1) ドック（ランチャー。画面の上下左右に置ける。#421〜#431・#456）、(2) 共有部品の還元（#432〜#438 の計画。`@banto/admin-core` の `createRequestOwner`・`createSavedSetting`、`@banto/dock-svelte` の表示用の補正・`capabilities`・pane の lifecycle・キーボード操作と hook、`@banto/forms` の `FormDraft` / `DraftCoordinator`、`@banto/ui` のショートカットの dispatcher・操作の持ち主の整理、新しいオプションのパッケージ `@banto/image-assets`。#439〜#454）、(3) シェルと設定の UI の変更（設定のカテゴリを内容の上へ #455、サイドバーの折りたたみボタンをロゴの左へ #457、配色モードの切替をヘッダーへ #458）と、内蔵サーバーの起動時のポートの自動選択（#460）。
派生アプリへの影響: タグを上げるだけで動く。ただし `@banto/dock-svelte` の挙動の変化（下の「消費側への注意」）を確かめる。新しい部品・ドック・UI の変更は、使うとき・写すときだけ取り込む（取り込みの組み立ては [docs/upgrading.md](docs/upgrading.md) の例 5）。

| 経路                             | 影響         | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| -------------------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり（確認） | `v6.7.2` → `v6.8.0`（npm と Rust を同じタグに）。追加のみ: `@banto/ui` の `LauncherBar`・`magnifyScale`・`CommandSpec`・`createShortcutDispatcher` など（#423・#426・#456・#444）、`@banto/theme` の `--banto-shell-launcher-*`・`--banto-z-launcher` などのトークン、`@banto/admin-core` の `createRequestOwner`・`createSavedSetting`（#441・#442）、`@banto/forms` の `createFormDraft`・`createDraftCoordinator`・`DraftNumberField`（#447）、`@banto/dock-svelte` の `clamp`・`capabilities`・`beforePanelChange`・`keepMounted`・キーボード操作（#443・#446・#448）、`banto-server` の `bind_with_port_fallback`・`PortFallbackError`・`PORT_FALLBACK_SPAN`（#460）。新しいオプションのパッケージ `@banto/image-assets`（#451〜#453。使うアプリだけ依存に足し、`optimizeDeps.exclude` に加える）。**`@banto/dock-svelte` は挙動が変わる箇所がある**（復元 layout の検証と `hydrate` の戻り値 #440、操作の確定 / 取消 #445、IME 変換中の構造変更の保留 #448） |
| B. コピーしたテンプレート        | あり（任意） | 取り込まなくても動く。写すなら: ドック（`ShellLauncher.svelte`・設定ストアの `shell.navLayout` / `shell.launcherOpacity` / `shell.launcherPosition`・外観設定の「ナビゲーション」カード・`(app)/+layout.svelte` と Header。#424・#426・#456）、ダッシュボードのメモ pane の draft 化（#449）、Ctrl+K / Ctrl+S の shortcut dispatcher への配線（`#lib/shortcuts.ts`、#450）、設定のカテゴリの横並び（#455）、ロゴの左の折りたたみボタン（#457）、ヘッダーの配色の切替と外観設定の配色カードの撤去（#458）、起動時のポートの自動選択（`src-tauri/src/lib.rs`・`serverPortNotice.ts`、#460）。それぞれ文言キーの追加・削除を伴う                                                                                                                                                                                                                                                                                                                                      |
| C. DB・設定・配布資産            | なし         | DB のマイグレーションは無い。ユーザーごとの設定キー（`shell.*`・`dashboard.memo`）の追加のみで、未保存のユーザーは既定（サイドバー・静的なメモ）。#460 を取り込んだアプリは、保存したポートが使用中のとき起動時に選んだポートを `server.port` に保存する                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |

### 消費側への注意

- 既定のナビゲーションは `NAV_LAYOUT_DEFAULT = 'sidebar'` のままで、ドックを選ばなければ見た目は変わらない。ドックを取り込む派生アプリは `@banto/ui`・`@banto/theme` を v6.8.0 にそろえること（`LauncherBar` とトークンが無いと動かない）。
- **`@banto/dock-svelte` の復元 layout の検証**（#440）: `DockState` の `hydrate` と constructor の初期値が、不正な layout（重複 ID・`x=1e999`・`width=-1`・`height=0` など）を拒否して現行 layout を変えない（constructor は空の layout で始める）。従来は通っていた壊れた保存データが読めなくなる（正常な v1 / v2 は従来どおり）。`hydrate` の戻り値が `void` → `boolean`（採用されたか）。戻り値を使わない呼び出しはそのまま動く。
- **`@banto/dock-svelte` の操作の確定と取消**（#445）: ドラッグは、操作を始めた pointer の `pointerup` でだけ確定する。resize・divider も Esc・`pointercancel`・`lostpointercapture`・window の `blur` などで取り消される（取消は対象の window / split だけを戻す）。これらのイベントに依存した独自の操作やテストは見直す。
- **`@banto/dock-svelte` の IME 変換中の構造変更の保留**（#448）: props を渡さなくても、`DockHost` は IME 変換中にドラッグを始めず、dock / undock / タブの切り替えなどの構造変更を `compositionend` まで保留する（見た目は変わらない）。
- `@banto/image-assets` は `.svelte.ts` を含むので、使うアプリは `vite.config.ts` の `optimizeDeps.exclude` に加える（足さないと dev が 500 になる。`pnpm build` / `pnpm check` では気づけない）。
- テンプレートを写すアプリ向け: 配色モード（ライト / ダーク / システム）のカードを外観設定から外し、ヘッダーの太陽 / 月のボタンにした（#458。保存値の形は変えない。文言キー `settings.modeLight` / `modeDark` / `modeSystem` を消し、`shell.switchToDarkMode` / `shell.switchToLightMode` を足した）。設定のカテゴリの切替は内容の上の横並びに、サイドバーの折りたたみボタンはロゴの左に移った（#455・#457）。visual の基準画像を持つ派生アプリは再生成が要る。
- テンプレートを写すアプリ向け: 内蔵サーバーを起動時に自動で始めるとき、保存したポートが使用中なら +1〜+19 の範囲の空きポートで起動し、そのポートを `server.port` に保存して管理者にトーストで知らせる（監査は `settings_change`、`detail.reason: "portInUse"`）（#460）。固定のポートを前提にした運用（ファイアウォールの許可・ブックマーク）は見直す。設定画面の「保存して適用」は従来どおり自動で選ばない。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: 今回はタグを打つ前の main の SHA での `workflow_dispatch` はしていない。代わりにリリース PR の head の `pull_request` の run と、タグの push の run で `external-consumer.yml` を確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - リリース PR の head（`release/v6.8.0` の `35134f5`、`pull_request`）: [run 39587964047](https://github.com/tyaro/banto/actions/runs/39587964047)（success）。
  - タグの push（`v6.8.0`、main の `85cb860`）: [run 39588604443](https://github.com/tyaro/banto/actions/runs/39588604443)（success）。
  - 2 つの run の版は、Node.js 以外は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）。Node.js は run とジョブで違う（`node-version: 24` で最新の 24.x を引くため）: リリース PR の run は 2 ジョブとも 24.21.0、タグの push の run は npm のジョブが 24.21.0、diagnostic のジョブが 24.22.0。

    | 項目               | 版                                        |
    | ------------------ | ----------------------------------------- |
    | Node.js            | 24.21.0（タグの diagnostic のみ 24.22.0） |
    | pnpm               | 10.33.0                                   |
    | Svelte             | 5.57.2                                    |
    | SvelteKit          | 3.1.0                                     |
    | Vite               | 8.3.4                                     |
    | vite-plugin-svelte | 7.3.1                                     |
    | TypeScript         | 6.0.3                                     |
    | Rust               | 1.99.1（58cf8f9c3 2026-10-13）            |

  - 出所: Node.js は `node: v24.21.0`・`node: v24.22.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.2` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.1`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### Added

- `@banto/ui` にドック風のランチャー `LauncherBar`（グループごとの `<nav>`・近いアイコンほど大きくなる拡大・Esc で閉じるツールチップ・900px 以下のタブバー）と `magnifyScale` / `LauncherItem` などの型を追加し、`@banto/theme` に `--banto-shell-launcher-*`・`--banto-z-launcher` のトークンを追加した（シェルへの配線は次の PR。nav-launcher-plan.md PR-2、ADR-0018 §11）（#423）。
- 設定の「外観」に「ナビゲーション」カードを追加し、サイドバーの代わりに画面下のドック（`LauncherBar` を配線した `ShellLauncher`）を選べるようにした。ユーザーごとに保存し（`shell.navLayout` / `shell.launcherOpacity`、未保存のユーザーは既定のサイドバー）、ドックの不透明度をスライダー（40〜100%）とプレビューで調整できる。既定は `NAV_LAYOUT_DEFAULT = 'sidebar'`。ドック表示中はトーストをバーの上に上げる（`@banto/theme` に `--banto-shell-launcher-tabbar-reserve` を追加）（nav-launcher-plan.md PR-3）（#424）。
- ドックを画面の左右にも置けるようにした（`LauncherBar` の `position` に `'left' | 'right'`、設定の「ドックの位置」下 / 左 / 右、`shell.launcherPosition`。900px 以下はどの位置でも下端のタブバー。`@banto/theme` に `--banto-shell-launcher-tooltip-max-width` を追加）。あわせて、ダッシュボードの浮き窓（`role="dialog"`）が出ているとツールチップが Esc で閉じなかったのを直した（nav-launcher-plan.md PR-4）（#426）。
- ドックを画面の上にも置けるようにした（`LauncherBar` の `position` に `'top'`、設定の「ドックの位置」上 / 下 / 左 / 右、保存値 `shell.launcherPosition` は既存の `bottom` / `left` / `right` もそのまま読める）。上のバーはヘッダーの下に出し（`@banto/theme` に `--banto-shell-launcher-inset-top` を追加し、シェルがヘッダーの高さを入れる）、拡大とツールチップは下向き。900px 以下はほかの位置と同じく下端のタブバー（nav-launcher-plan.md PR-6）（#456）。
- 900px 以下のドック（タブバー）は、透け具合の設定にかかわらず不透明度 85% を下限にし、ラベルを読みやすくした（`--banto-shell-launcher-tabbar-opacity-min`、#428）。
- ドックの設計と段取りを `docs/design/nav-launcher-plan.md` にまとめた（#421）。
- `@banto/admin-core` に、古い非同期結果を捨てて一時資源を一度だけ解放する `createRequestOwner`（`begin` / `invalidate` / `dispose` / `busy`、要求ごとの `signal`・`isCurrent`・`hold`・`adopt`・`finish`）と、他パッケージが同じ契約を流すための契約の表（`tests/contracts/request-owner.json`）を追加した。`ListResource` の要求番号をこれに置き換えた（挙動の変更なし。shared-primitives-upstream-plan PR-3、#436）（#441）。
- `@banto/dock-svelte` に、host の縮小でも浮動 window を操作できるようにする表示用の補正と、consumer が渡す方針を追加した（#434、計画書 PR-2）。`DockHost` に `clamp`（最小寸法・`minVisible`・狭い host での `narrowHost: 'overflow' | 'fit'`）と `capabilities`（pane ごとの `close` / `move` / `undock`）を追加し、純関数 `displayWindowGeometry` と型 `DockCapabilities` を export。host の寸法が変わっても保存した希望の x / y / width / height は書き換えない（描くときだけ補正。move / resize は描いている位置から始まり、結果が新しい希望になる）。`DockState.move` / `resize` に任意の `clamp` 引数、README に書き込み失敗時の約束（保存済み snapshot を更新しない）を追記した（#443）。
- `@banto/admin-core` に、UI 設定の現在値と保存に成功した snapshot を分ける `createSavedSetting`（`current` / `saved` / `saving` / `error` / `dirty`、明示保存と即時保存、保存は直列・合流、失敗しても編集中の値と前の保存値を保つ、破損・未知の version は `parse` / `fallback` へ委譲）を追加した。既存の `UiSettingsProvider` の上に乗る helper で、既存の画面は変えない（shared-primitives-upstream-plan PR-6、#437）（#442）。
- `@banto/ui` に操作の定義 `CommandSpec` とショートカットの保護・dispatcher（`shouldHandleShortcut` / `createShortcutDispatcher`、IME 変換中・`defaultPrevented`・`repeat`・入力欄・モーダルな層とメニューでは受けない、`ownerLayer`・実行直前の `enabled` の再確認・`preventDefaultWhenDisabled`）、キーの `parseShortcut` / `matchShortcut` / `formatShortcut`（`Mod` = Ctrl / macOS は Meta）と、`aria-modal="true"` の層だけを見る `hasVisibleModalLayer`（非モーダルの浮動 window では止めない）を追加した。`@banto/admin-core` の `PaletteCommand` に任意の `enabled` / `checked` / `shortcut` を足した（アプリへの配線は PR-11。shared-primitives-upstream-plan PR-7、#435）（#444）。
- `@banto/dock-svelte` にキーボード操作と操作の hook を追加した（#433、計画書 PR-5）。divider は WAI-ARIA の Window Splitter（フォーカスでき、矢印・Shift・Home / End で動かし、`aria-valuenow` などを持つ）、タブは矢印・Home / End で選ぶ（roving tabindex）、浮動 window はタイトルバーのボタンで移動 / サイズ変更のモードに入り、矢印・Shift で動かして Enter で確定、Esc で取消。`DockHost` に `canStartGesture` / `onGestureEnd` / `isEscapeBlocked(activeLayer)` の props と型 `DockGestureKind` / `DockCancelReason`、`messages` に `moveWindow` / `resizeWindow` を足した。ダッシュボードは `isEscapeBlocked` に `@banto/ui` の層の判定をつなぎ、浮動 window を開いたままの divider の操作も Esc で戻る（#446）。
- `@banto/forms` に、pane より長生きする未適用入力 `createFormDraft`（生の入力文字列・確定・適用を始めた時点の snapshot を成功後だけ baseline にする `snapshotForApply` / `markApplied`）と、複数フォームを 1 回の確認で適用 / 破棄 / キャンセルする `createDraftCoordinator`（`register` / `capture` と再登録での `restore`、`settle` の `'applied'` / `'discarded'` / `'dirty-again'` / `'stale'` など、`guardUnsavedChanges` の登録簿への接続）、`draftSourceFrom`、生の文字列を残す `DraftNumberField` を追加した。適用中に対象が変わった結果は admin-core と同じ契約の内部実装で捨て、`request-owner.json` の表を forms のテストでも流す。既存の `FormStore`・`guardUnsavedChanges`・`NumberField` は変えない（shared-primitives-upstream-plan PR-8、#432）（#447）。
- `@banto/dock-svelte` に pane の lifecycle を追加した（#432、計画書 PR-9）。`DockHost` の `beforePanelChange(change)`（dock / undock / move-docked / tab-switch / hide / close の前に聞き、`true` のときだけ変える。非同期の答えは、待つあいだに layout の構造が一度でも変わったら（`DockState.structureRevision` の世代で見るので、同じ形に戻っても）・`keepMounted` が変わって変更の中身が変わったら・IME 変換中に返ったら変換が終わるまで持ち、unmount したら答え待ちの要求もすぐに `disposed` を返す。同じ要求の重複除去は変更と行き先（ドロップ先）が同じときだけ）、`keepMounted(panelId)`（表示していないタブ・hide した浮動 window の中身を `hidden` + `inert` で同じ DOM のまま残す）、`isStructureChangeDeferred()`（省略時は IME 変換中。変換中はドラッグを始めず、構造変更を `compositionend` まで保留する）と、`hidePanel` / `closePanel` / `resumeDeferredChange`、型 `DockPanelChange` / `DockPanelChangeOutcome` と `structureKey`・`DockState.structureRevision`。`keepMounted` の pane では ✕ が hide（中身を保つ）になり、中身を捨てるのは `closePanel`（D4-a）。props を渡さないアプリで変わるのは、IME 変換中のドラッグと構造変更の保留だけ（見た目は変わらない。アプリへの配線は PR-10）（#448）。
- テンプレートのダッシュボードのメモ pane を、未適用の入力を持てる入力欄にした（#432、計画書 PR-10）。draft と `DraftCoordinator` はページが持ち、dock / undock / タブの切替では入力と未保存の状態が残る。✕・ツールバーでの close と pop-out は「保存して閉じる / 破棄して閉じる / キャンセル」を聞き（`@banto/ui` の `Modal`）、保存の待機中に入力があれば閉じずに残す。保存先は UI 設定（`dashboard.memo`、REST / Tauri / デモの各 provider）。未保存のままの画面離脱は既存の確認を出す。コピーして使っている派生アプリ（経路 B）は `dashboard/+page.svelte` と新しいファイル（`#lib/banto/dashboardMemo.svelte.ts`・`settlePrompt.svelte.ts`、`DashboardMemoField.svelte`・`DraftSettleDialog.svelte`）、文言キー `dashboard.memo*` を取り込めば同じ配線になる（取り込まなければ従来どおり静的なメモ）（#449）。
- テンプレートのキー操作を `@banto/ui` の shortcut dispatcher につないだ（#435、計画書 PR-11）。Ctrl+K / Cmd+K は `#lib/shortcuts.ts` の command になり、パレットを開いたまま検索欄で閉じられるのは同じで、ほかの Modal・Drawer・メニューが出ている間と IME 変換中は開かない。ダッシュボードのメモは Ctrl+S / Cmd+S で保存する（入力欄の中でも。保存ボタンと同じ command・同じ直列の保存で、保存するものが無いときもブラウザの「ページを保存」は出さない。ほかのページの Ctrl+S はブラウザのまま）。ヘッダーの検索ピルの鍵帽は OS に合わせて `Ctrl+K` / `⌘K` と出す。コピーして使っている派生アプリ（経路 B）は `#lib/shortcuts.ts`（新規）・`(app)/+layout.svelte`・`Header.svelte`・`dashboard/+page.svelte`・`dashboardMemo.svelte.ts`・`DashboardMemoField.svelte` と文言キー `common.withShortcut` を取り込めば同じ配線になる（#450）。
- 新しいオプションのパッケージ `@banto/image-assets`（`packages/image-assets`）の骨格を追加した（#438、計画書 PR-12、[ADR-0020](docs/adr/0020-image-assets-package.md)）。ブラウザ側の画像の原本・取込検査・object URL の寿命のための部品で、この PR では形式（`IMAGE_FORMATS`）、consumer が必ず渡す上限の型と検証（`ImageImportLimits`・`validateImageImportLimits`。既定値は持たない）、文言を持たないエラーコード（`ImageAssetError` の `code` と `detail`）だけを公開する。依存は空で、テンプレートのアプリには配線しない（scaffold は触れない。template-scope §3 の行と削除手順を足した）。取込の検査と hash は PR-13、原本と URL の寿命は PR-14（#451）。
- `@banto/image-assets` に取込の検査と hash を追加した（#438、計画書 PR-13）。`inspectImageHeader`（decode 前に bytes から PNG / JPEG の形式・寸法・画素数を読み、consumer の上限と照らす。壊れた・切り詰めた入力も `ImageAssetError` で返す）、`verifyDecodedImage`（ブラウザで decode して寸法がヘッダと一致するか確かめる。decoder は注入でき、既定は `createImageBitmap`）、両方と hash を順に通す `inspectImage`、`sha256Hex`（`crypto.subtle` が無い平文 HTTP では自前の SHA-256 に落ち、同じ値。D11）。プログレッシブと CMYK の JPEG は受け入れ、APNG・ロスレス / 算術符号化の JPEG は `unsupported-format`（#452）。
- `@banto/image-assets` に原本の store を追加した（#438、計画書 PR-14）。`createImageStore({ maxTotalBytes })`（総容量は必須、超えると `store-full`）が `add()` で取込の検査を通した原本を不変の `Blob` として保持し、SHA-256 で重複排除する。object URL は原本ごとに共有して最後の `release()` で revoke し（`acquireUrl`）、`pin` / `collect` / `delete` / `dispose` は pin 中・URL 貸出中の原本を消さない（dispose 後は最後の解除で消える）。処理中の add は admin-core の `createRequestOwner` と同じ契約の内部の写しが持ち（同じ `key` の新しい add・`cancel`・`dispose` で失効し、`null` を返す）、admin-core の契約の表を自分のテストで流す。エラーコードに `unknown-asset`・`store-disposed` を足した。`.svelte.ts` を持つようになったので、使うアプリは `optimizeDeps.exclude` に足す（外部利用 fixture には足した）（#453）。
- 配色モード（ライト / ダーク）の切替をヘッダーの太陽 / 月のアイコンボタンへ移した。表示中の配色の反対を示し、押すと反対の配色に固定する（初期は OS に従う。保存値の形は変えない）。設定画面（外観・言語）のテーマのカードから配色モードの 3 枚を外し、プリセットと表示密度を残した。不要になった `settings.modeLight` / `modeDark` / `modeSystem` を消し、`shell.switchToDarkMode` / `shell.switchToLightMode` を足した。visual の基準画像の再生成が要る（Linux で `visual-baselines.yml` を dispatch）（#458）。
- 内蔵サーバー（LAN アクセス）を起動時に自動で始めるとき、保存したポートが使用中なら、すぐ後ろの決まった範囲（+1〜+19、65535 まで）から空いているポートを選んで起動し、そのポートを `server.port` に保存して管理者にトーストで知らせるようにした（監査は操作者なしの `settings_change`、`detail.reason: "portInUse"`）。`banto-server` に `bind_with_port_fallback`・`PortFallbackError`・`PORT_FALLBACK_SPAN` を追加し、`server_status` の応答に `portNotice` を足した。設定画面の「保存して適用」は従来どおり自動で選ばない（#460）。
- docs: 共有部品の還元（#432〜#438）の完了を文書に反映した（計画書 PR-15）。`docs/upgrading.md` に例 5（派生アプリの取り込み手順。破壊的変更は無いが、dock の復元 layout の検証とドラッグの確定に挙動の変化がある点、`@banto/image-assets` の `optimizeDeps.exclude`）、レシピ `docs/recipes/image-assets.md`（画像の取り込みと表示）を足し、計画書の状態行・§5.1 を「実装完了（v6.8.0 のリリース待ち）」に更新した。コードの変更なし（#454）。

### Changed

- 設定画面のカテゴリ切り替えを、広い画面でも左の縦レールではなく内容の上の横並び（ピル型）にした。サイドバーと合わせて内容の幅が狭くなるのを避ける（visual の基準画像の再生成が要る）（#455）。
- サイドバーの折りたたみボタンを、ヘッダー左端からサイドバー最上段のロゴの左へ移した（900px 超）。最上段は `[ボタン][ロゴ] Banto` で、折りたたむとボタンだけが同じ位置に残り（ロゴは隠れる）、同じ場所をもう一度押せば戻る。900px 以下はこれまでどおりヘッダーのボタンでドロワーを開閉し、ドックのレイアウトでは出さない。visual の基準画像（サイドバー・ヘッダーを含むもの）は再生成が要る（#457）。
- サイドバーの折りたたみボタンを、サイドバー下端からヘッダーの左端へ移した。900px 以下のハンバーガーと 1 つのボタンに統合し（900px 超は折りたたみ、以下はドロワーの開閉）、`aria-expanded` / `aria-controls` を付けた。`IconButton` に `expanded` / `controls` を追加（#431）。
- サイドバーの表示項目の絞り込み（RBAC・閲覧公開の許可リスト）を `navSections()` に切り出し（挙動の変更なし、nav-launcher-plan PR-1）（#422）

### Fixed

- `@banto/dock-svelte` の復元 layout を検証するようにした（#434、計画書 PR-1）。`DockState` の `hydrate`（JSON）と constructor の初期値（文字列・オブジェクト）が、version・構造・panel / node ID の一意性・有限の座標・正の寸法・split の `sizes`・tabs の `activeIndex` を全体として検証し、不正（`x=1e999`・`width=-1`・`height=0`・重複 ID など）なら拒否して現行 layout を変えない（constructor は空の layout で始める）。`hydrate` の戻り値を `void` → `boolean`（採用されたか）にし、検証の純関数 `validateDockLayout` と型を追加。**挙動の変化**: 従来は通っていた不正な layout が拒否される。正常な v1 / v2 は従来どおり読める。host 縮小時の到達性・能力指定は PR-2。（#440）
- `@banto/dock-svelte` のドラッグ・resize・divider・開始閾値の追跡を 1 つの操作の持ち主にまとめた（#433、計画書 PR-4）。**挙動の変化**: 操作を始めた pointer の `pointerup` でだけ確定し、別の pointer の `pointerup` ではドラッグが確定しなくなった。resize・divider も Esc（ほかの層が `preventDefault` 済みなら譲り、受けたら `preventDefault`）・`pointercancel`・`lostpointercapture`・window の `blur`・タブが隠れたとき・`DockHost` の unmount で取り消され（resize は対象の window の位置と寸法、divider は対象の split の比率だけを戻し、操作中のアプリの変更は残す）、listener が残らない。確定の直前に host の寸法を測り直す。浮動 window は `focusin` でも前面に来て、前面化は `z-index` で行い DOM（Tab）の順を変えない。公開 API の変更なし（keyboard 操作と hook は PR-5）（#445）。
- scaffold の dock の除去（`removeDock`）が、#446 で足した `#lib/banto/dockEscape.ts` とそのテスト・ダッシュボードの import を外していなかったのを直した（dock を外すプリセットで、使われない import と呼び出し元の無いファイルが残っていた）（#450）。
- 閲覧公開（LAN）セッションの Ctrl+K コマンドパレットが、開けない画面（許可リスト外）まで一覧に出していたのを直した。ナビゲーションのコマンドもサイドバー・ドックと同じ `navSections()` で絞る（ADR-0012）（#425）。
- `@banto/ui` の `Menu` で、項目がトリガーの上下の可用高を超えると下端が画面外に残り届かなかったのを直した。広い側の可用高（余白・枠線込み）に高さを抑えて中をスクロールし（`overscroll-behavior: contain`）、メニュー自身のスクロールでは閉じない（外側のスクロールでは従来どおり閉じる）。あわせて、開いた瞬間は項目がまだ不可視のためフォーカスが項目へ移らず、ブラウザでは開いた後の ↑↓・Home・End が効かなかったのを直した（#427、#430）。

## [6.7.2] - 2026-10-20

**v6.7.2 — 保守のみのリリース（CI の高速化、テストの安定化、内部の整理）。** 版の種類: patch（挙動の変更なし。公開 API の変更なし。後方互換）。
派生アプリへの影響: タグを上げるだけ。

| 経路                             | 影響         | 内容                                                                                                                                                                                                                                       |
| -------------------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | なし         | `v6.7.1` → `v6.7.2`（npm と Rust を同じタグに）。公開 API は変わらない。banto-server の `auth` はモジュールに分けたが `banto_server::auth::…` の名前はそのまま                                                                             |
| B. コピーしたテンプレート        | あり（任意） | `apps/admin-template/src/lib/banto/` の `attachmentsAdmin.ts`・`backupsAdmin.ts`・`itemsAdmin.ts`・`systemAdmin.ts` の内部の fetch ラッパを `httpRequest(path, init: HttpInit)` にそろえた。送る要求は同じで、取り込まなくても動く（#414） |
| C. DB・設定・配布資産            | なし         | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                                                    |

### 消費側への注意

- 公開 API・挙動の変更は無い（保守のみ）。タグを上げるだけで済む。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `ea6a602`、`workflow_dispatch`）: [run 39377708546](https://github.com/tyaro/banto/actions/runs/39377708546)（success）。
  - タグの push（`v6.7.2`）: [run 39377903663](https://github.com/tyaro/banto/actions/runs/39377903663)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.22.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.2                         |
    | SvelteKit          | 3.1.0                          |
    | Vite               | 8.3.4                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.1（58cf8f9c3 2026-10-13） |

  - 出所: Node.js は `node: v24.22.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.2` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.1`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### その他

- CI の E2E のうち visual + axe-core を別ジョブ `E2E (visual + axe-core)` に分け、`BANTO_E2E_SERVERS=visual` で `vite preview` だけを起動できるようにして E2E を速くした（#410）。CI のみの変更で、公開 API と手元の `pnpm e2e*` の挙動は変わらない。
- 監査の保留ファイルのテスト 2 件が、Windows CI で `sync_all` を含む経過時間の上限で不安定に落ちるのを直した（#399、#401）。公開 API の変更は無い。
- CI の Rust のビルドを速くするため、ワークフロー（`ci.yml`・`tauri-check.yml`）でデバッグ情報を行番号だけにした（`CARGO_PROFILE_DEV_DEBUG=line-tables-only`、#408）。CI のみの変更で、公開 API の変更は無い。
- CI と手元の `cargo test` を速くするため、dev/test プロファイルで依存の argon2・blake2 だけを opt-level 3 でビルドするようにした（`rest::tests` が Windows CI で 79 秒だったのが数秒に。#409）。公開 API の変更は無い（release と利用アプリには影響しない）。
- `banto-server` の `auth.rs` をモジュールに分けた（#415）。コードの移動のみで、`banto_server::auth::…` の名前と挙動は変わらない。
- `apps/admin-template/src/lib/banto/` の `attachmentsAdmin.ts`・`backupsAdmin.ts`・`itemsAdmin.ts`・`systemAdmin.ts` の内部の fetch ラッパを `httpRequest(path, init: HttpInit)` にそろえた（#414）。送る要求は同じで、公開 API の変更は無い。
- eslint を `--max-warnings=0` で走らせるようにした（#413）。警告も CI を落とす。
- scaffold-acceptance-paths の検査（rule 14）を足し、template-acceptance の `paths` を追加した（#417）。
- conventions と ADR-0008 に追記した（#412）。
- Windows で不安定だった監査のテストを直した（#416）。
- 保守レビューの記録を追加・更新した（#411・#418）。
- npm の devDependencies を更新した（#405・#407、dependabot。fixture の範囲を揃えた）。
- `Cargo.lock` を更新した（#403）。
- CI の action を更新した（#402）。

## [6.7.1] - 2026-10-15

**v6.7.1 — `isTauri()` が `location.origin` も見るようにし、サービスへ navigate した Tauri の窓を server 経路にした（#396）。版の種類: patch（修正のみ。公開 API の変更は無い。後方互換）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`optimizeDeps.exclude` の変更は不要）。経路 B は `environment.ts` を写している場合に取り込むと直る（任意）。経路 C は変更なし。**

| 経路                             | 影響         | 内容                                                                                                                                                                                                     |
| -------------------------------- | ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | なし         | `v6.7.0` → `v6.7.1`（npm と Rust を同じタグに）。タグを上げるだけで、`optimizeDeps.exclude` の変更は不要。`isTauri()` は `admin-template` のコードで `@banto/*` には無いため、依存の差し替えでは直らない |
| B. コピーしたテンプレート        | あり（任意） | `environment.ts` の `isTauri()` に origin の判定を取り込むと直る（下の注意）。取り込まなければ従来どおり                                                                                                 |
| C. DB・設定・配布資産            | なし         | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                  |

### 消費側への注意

- 公開 API は変わらない（修正のみ）。`isTauri()` は、Tauri 自身の origin（`http://tauri.localhost`・`https://tauri.localhost`・`tauri://localhost`、開発ビルドのみ `tauri.conf.json` の `build.devUrl` の origin）でないときは false を返すようになった。シェルが WebView をローカルのサービス（`http://127.0.0.1:<port>/`）へ navigate する構成では、その窓が server 経路を使う。
- `environment.ts` を写して使っている派生（経路 B）は、純関数 `isTauriOrigin(origin, devOrigin?)` と `TAURI_ORIGINS`・`TAURI_DEV_ORIGIN` を取り込むことを推奨する。シェルが自前のサービスへ navigate しない派生は、取り込んでも挙動は変わらない。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `a3a1d37`、`workflow_dispatch`）: [run 38610452739](https://github.com/tyaro/banto/actions/runs/38610452739)（success）。
  - タグの push（`v6.7.1`）: [run 38610678688](https://github.com/tyaro/banto/actions/runs/38610678688)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.2                         |
    | SvelteKit          | 3.0.1                          |
    | Vite               | 8.3.4                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.2` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 修正

- `isTauri()`（`apps/admin-template/src/lib/banto/environment.ts`）が `__TAURI_INTERNALS__` の有無だけでなく `location.origin` も見るようにした
  （#396）。Tauri のシェルが WebView をローカルのサービス（`http://127.0.0.1:<port>/`）へ navigate すると、Tauri はその窓にも
  `__TAURI_INTERNALS__` を注入するため、以前は invoke の経路を選んで壊れていた。Tauri 自身の origin（`http://tauri.localhost`・
  `https://tauri.localhost`・`tauri://localhost`、開発ビルドのみ `tauri.conf.json` の `build.devUrl` の origin）のときだけ true になる。
  純関数 `isTauriOrigin(origin, devOrigin?)` と定数 `TAURI_ORIGINS`・`TAURI_DEV_ORIGIN` を足した。
  派生アプリへの影響: `environment.ts` を写している経路 B・C の派生は同じ直しを取り込む。シェルが自前のサービスへ navigate しない派生は挙動が変わらない。

## [6.7.0] - 2026-10-11

**v6.7.0 — `@banto/ui` に `Modal`・`Drawer` と、Esc・フォーカスの層の補助（`layering.ts`）を足した（ADR-0018 段階 4）。`CommandPalette` も同じ補助を使う。版の種類: minor（追加のみ。後方互換）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`optimizeDeps.exclude` の変更は不要）。経路 B・C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                 |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.6.0` → `v6.7.0`（npm と Rust を同じタグに）。`optimizeDeps.exclude` の変更は不要。`Modal`・`Drawer`・層の補助を使わなければ挙動は変わらない（`CommandPalette` の振る舞いも同じ） |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                                                             |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                              |

### 消費側への注意

- 既存の公開 API は変わらない（追加のみ）。`CommandPalette` の Esc・フォーカスの扱いは共通の補助に移ったが、振る舞いは同じ（配置されていない層を手前の層と数えなくなった、という端の違いだけ）。
- 自前の Modal・Drawer やフォーカスの閉じ込めの写しを持つアプリは、`@banto/ui` の `Modal`・`Drawer`・`hasVisibleLayerAbove` などに置き換えられる（props は banto-industrial の banto-hub と同じ。`LAYER_ABOVE_SELECTOR` → `LAYER_SELECTOR`、`DrawerCloseSource` → `OverlayCloseSource`）。面は `--banto-surface-overlay`、z は `--banto-z-modal`。
- 開発用の依存を更新した（Playwright 1.64、Svelte 5.57.2、SvelteKit 3.0.1、Vite 8.3.3、jsdom 30.1.2 など）。external-consumer の fixture の版の範囲も admin-template に揃えた。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `1ffe507`、`workflow_dispatch`）: [run 38131322412](https://github.com/tyaro/banto/actions/runs/38131322412)（success）。
  - タグの push（`v6.7.0`）: [run 38131442603](https://github.com/tyaro/banto/actions/runs/38131442603)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.2                         |
    | SvelteKit          | 3.0.1                          |
    | Vite               | 8.3.4                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.2` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 追加

- `@banto/ui`: `Modal`（中央）・`Drawer`（右端）と、Esc・フォーカスの層の補助（`hasVisibleLayerAbove`・`hasVisibleMenuLayer`・`attachFocusTrap`・`focusablesIn`・`restoreFocus`・`canRestoreFocusTo`・`effectiveZIndex`・`isCloseAllowed` と `LAYER_*`・`FOCUSABLE_SELECTOR`、型 `ModalProps`・`DrawerProps`・`OverlayProps`・`OverlayCloseSource`）を追加（ADR-0018 段階 4、2026-10-11 オーナー決定。追加のみ。後方互換）。banto-industrial の banto-hub の部品の props（`open`・`title`・`width`・`closeOnOverlayClick`・`onclose`・`onRequestClose`・`dirty`・`onBlockedClose`・`focusFallback`）をそのまま持ち、× の名前は `UiMessages.overlayClose`（既定 `'閉じる'`）。重なりは `--banto-z-modal`、背景は `--banto-scrim`。派生アプリへの影響: 経路 A はタグを上げるだけ（`@banto/ui` は既に `optimizeDeps.exclude` の対象で、変更は不要）。経路 B・C は変更なし。
- `@banto/ui`: `CommandPalette` の Esc・フォーカスの扱いは、`Modal`・`Drawer` と同じ 1 つの補助（`layering.ts`。段階 2b の内部の `overlayFocus.ts` を置き換えた）を使うようにした。パレットの振る舞いは変わらない（違いは、レイアウトされていない層・`display: none` の中の層を手前の層と数えなくなったことだけ）。admin-template の `/ui-demo` に `Modal`・`Drawer` の見本を足した。

## [6.6.0] - 2026-10-10

**v6.6.0 — `banto-admin-services` の監査に、記録の失敗と保留（spool）の警告行をアプリ自前のログへ流す `with_log_sink` / `with_shared_log_sink` と型 `AuditLogSink` を足した（ADR-0019、tyaro/banto-industrial#437 の続き）。版の種類: minor（追加のみ。後方互換）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`optimizeDeps.exclude` の変更は不要）。経路 B・C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                          |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.5.0` → `v6.6.0`（npm と Rust を同じタグに）。`optimizeDeps.exclude` の変更は不要。`with_log_sink` / `with_shared_log_sink` を呼ばなければ挙動は変わらない |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                                      |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                       |

### 消費側への注意

- 既存の公開 API は変わらない（追加のみ）。`with_log_sink` / `with_shared_log_sink` を呼ばない `AuditLogService` は v6.5.0 と同じく `eprintln!` に出す（文言も同じ）。
- 標準エラー出力がどこにも届かない構成（Windows サービスなど）では、`with_log_sink(|line| ...)` でアプリのログに流す。1 つの sink を複数のサービスで共有するときは `AuditLogSink`（`Arc`）を `with_shared_log_sink` に渡す。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `4da9930`、`workflow_dispatch`）: [run 38038323977](https://github.com/tyaro/banto/actions/runs/38038323977)（success）。
  - タグの push（`v6.6.0`）: [run 38038425290](https://github.com/tyaro/banto/actions/runs/38038425290)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 追加

- `banto-admin-services`: `AuditLogService::with_log_sink`（クロージャ）・`with_shared_log_sink`（共有済みの `Arc`）と型 `AuditLogSink` を追加（追加のみ。後方互換）。`record` の失敗と保留（spool）の警告行を、既定の `eprintln!` の代わりにアプリ自前のログへ流せる（標準エラー出力を持たない Windows サービス向け。`with_spool` の前後どちらでも可。呼ばなければ従来どおり `eprintln!`、文言も同じ。ADR-0019）。

## [6.5.0] - 2026-10-10

**v6.5.0 — `@banto/charts` の `LineChart` にツールチップ専用の書式 `formatTooltip` を足した（#376）。`banto-admin-services` に、DB に書けない監査を保留ファイルに退避し、復旧後に 1 回だけ流し込む保留（spool）を足した（tyaro/banto-industrial#437、ADR-0019）。版の種類: minor（追加のみ。後方互換）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`optimizeDeps.exclude` の変更は不要）。経路 C は、監査の保留を使うアプリだけ migration 0008 の取り込みが必要。経路 B は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                            |
| -------------------------------- | ---- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.4.0` → `v6.5.0`（npm と Rust を同じタグに）。`optimizeDeps.exclude` の変更は不要。`formatTooltip`・`with_spool` を使わなければ挙動は変わらない                                                              |
| B. コピーしたテンプレート        | なし | 変更なし（admin-template の配線は変えていない）                                                                                                                                                                 |
| C. DB・設定・配布資産            | あり | DB のマイグレーション `0008_audit_log_pending_id.sql`（SQLite・PostgreSQL）を追加。**監査の保留（`with_spool`）を使うアプリは取り込む必要がある**。使わないアプリは取り込まなくても動く（取り込んでも害はない） |

### 消費側への注意

- 既存の公開 API は変わらない（追加のみ）。`formatTooltip` を指定しない `LineChart`、`with_spool` を呼ばない `AuditLogService`（`record` / `try_record`）は v6.4.0 と同じ。
- `with_spool` を使うときは、migration `0008_audit_log_pending_id.sql` を自分の migrations にそのまま写してから使う（`audit_log.pending_id` が無いと、保留を付けた `record` の INSERT が失敗し続け、すべて保留に回る）。起動時（migration の後）に `flush_spool()` を 1 回呼び、`spawn_spool_flusher()` のハンドルを持って終了時に止める。保留の状態は `spool_backlog()` で見られる。
- 保留ファイルには監査の内容（ユーザー名・操作の要約）が残る。データディレクトリと同じ権限で守る（ADR-0019）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `c8b5d34`、`workflow_dispatch`）: [run 38010407324](https://github.com/tyaro/banto/actions/runs/38010407324)（success）。
  - タグの push（`v6.5.0`）: [run 38010538144](https://github.com/tyaro/banto/actions/runs/38010538144)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 追加

- `@banto/charts`: `LineChart` に任意の `formatTooltip?: (value, series, index) => string` を追加した。ツールチップの値の書式だけを、系列の情報（`id` / `label` / `axis`）とデータの添字を受け取って系列ごとに変えられる。縦軸の目盛と余白の自動計算には使わず、有限の値にだけ呼ばれる（非有限は従来どおり `-`）。bit と数値のタグが混ざったグループでツールチップの bit だけを `True` / `False` にしたり、縦軸を `False` / `True` だけにしたままツールチップでは区間の中点も出したりするためのもの（tyaro/banto#376、tyaro/banto-industrial#551）。指定しなければ描画は従来と同じ（`formatY`、右の軸の系列は `formatYRight`）。
- `banto-admin-services`: DB に書けない監査を保留ファイルに退避し、復旧後に 1 回だけ `audit_log` へ流し込む保留（spool）を追加した（tyaro/banto-industrial#437、[ADR-0019](docs/adr/0019-audit-spool.md)）。`AuditLogService::new(db).with_spool(dir, SpoolConfig::default())?` で有効にすると、`record` は書く前に `pending_id`（UUIDv4）と `ts` を決め、INSERT が失敗するか 3 秒（`SpoolConfig::timeout`）で応答しなければ、その 1 件を `<dir>/<pending_id>.json` に書いて戻る（要求を待たせない。タイムアウトした INSERT は取り消さない）。流し込みは `flush_spool()`（起動時にアプリが呼ぶ）・`record` の成功（保留があるとき、または保留ディレクトリを `flush_interval` のあいだ読んでいないとき）・`spawn_spool_flusher()` の定期実行（既定 30 秒。自分の保留が 0 件でも毎回ディレクトリを読むので、同じディレクトリを使う別のプロセスが残した分も拾う）で行い、`ON CONFLICT (pending_id) DO NOTHING` なので、遅れて完了した INSERT と流し込みが重なっても、複数のプロセスが流し込んでも 1 行になる。流し込んだ行は `detail.spooled = true`、`ts` は `record` を呼んだ時刻（保持期間の削除はこの `ts` で判定するので、古い行は流し込みの直後に消え得る）。保留は既定で 10,000 件まで（超えた分は捨てて `spool_backlog().dropped` に数える）、状態は `spool_backlog()` で見られる。`try_record` は保留しない。**DB のマイグレーション `0008_audit_log_pending_id.sql`（`audit_log.pending_id` と一意インデックス、SQLite・PostgreSQL の両方）を追加した（経路 C）。保留を使うアプリはこれを取り込む必要がある。** `with_spool` を呼ばなければ `record` は従来と同じで、マイグレーションを取り込まなくても動く。

## [6.4.0] - 2026-10-09

**v6.4.0 — `@banto/charts` の `LineChart` に、左の縦軸の範囲に必ず含める値を指定する `includeY` を足した（tyaro/banto-industrial#554）。版の種類: minor（追加のみ。後方互換。指定しなければ描画は変わらない）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`optimizeDeps.exclude` の変更は不要）。経路 B・C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                            |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.3.2` → `v6.4.0`（npm と Rust を同じタグに）。`optimizeDeps.exclude` の変更は不要。`includeY` を使わなければ描画は変わらない |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                        |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                         |

### 消費側への注意

- 既存の `@banto/*` の公開 API は変わらない（追加のみ）。`includeY` を指定しない `LineChart` の描画は v6.3.2 と同じ。
- `includeY` は左の軸の目盛の範囲だけを広げる。データ点・ツールチップ・凡例・系列は増えず、データが無いチャートは空表示のまま。右の軸には効かない。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `d972480`、`workflow_dispatch`）: [run 37946218576](https://github.com/tyaro/banto/actions/runs/37946218576)（success）。
  - タグの push（`v6.4.0`）: [run 37952598880](https://github.com/tyaro/banto/actions/runs/37952598880)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 追加

- `@banto/charts`: `LineChart` に任意の `includeY?: readonly number[]` を追加した。左の縦軸の範囲に必ず含める値を指定でき、左の軸の系列のデータの範囲との和集合で目盛を決める（データが無ければ指定値だけ。非有限の値は無視する）。ビット（0/1）のタグだけの推移で、見えている値が 0.5 の 1 点だけのときに目盛が 0.2〜0.8 になり、0 と 1 しか書かない書式で目盛がすべて空になる問題を、偽のデータ点を入れずに避けるためのもの（tyaro/banto-industrial#554）。データ点・ツールチップ・凡例・系列は増えず、データが無いチャートの空表示も変わらない。指定しなければ描画は従来と同じ。右の軸には効かない。

## [6.3.2] - 2026-10-09

**v6.3.2 — `@banto/charts` の `LineChart` / `ComboChart` / `StackedAreaChart` / `ScatterChart` の左の余白が、左の軸の目盛の文字の幅に合わせて自動で広がるようにした（長い目盛が左で見切れていたのを直した）。版の種類: patch（修正のみ。公開 API の変更は無い）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`optimizeDeps.exclude` の変更は不要）。経路 B・C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                           |
| -------------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.3.1` → `v6.3.2`（npm と Rust を同じタグに）。`optimizeDeps.exclude` の変更は不要。目盛が長いチャートの左の余白が広がる（配線の変更は不要） |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                       |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                        |

### 消費側への注意

- 公開 API は変わらない（修正のみ）。`margins.left` は引き続き指定でき、最小値として扱われる。
- 目盛が左の余白に収まっていたチャートの描画は変わらない。ただし文字幅は推定で見積もるため、6 文字の目盛を持つチャートは余白が約 1px 広がることがある。スナップショットテストや画素比較をしているアプリは、この差を確認する。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `a25b233`、`workflow_dispatch`）: [run 37927931064](https://github.com/tyaro/banto/actions/runs/37927931064)（success）。
  - タグの push（`v6.3.2`）: [run 37928088362](https://github.com/tyaro/banto/actions/runs/37928088362)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Done in ... using pnpm v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 修正

- `@banto/charts`: `LineChart` / `ComboChart` / `StackedAreaChart` / `ScatterChart` の左の余白が、左の軸の目盛（`formatY` を通した後）の文字の幅に合わせて自動で広がるようにした。これまで 48px 固定で、`800,000,000` のような長い目盛が左で見切れていた（tyaro/banto-industrial#550）。余白は左の軸の目盛の幅に合わせて広がるが、上限は 140px とチャート幅の 40% のうち小さい方（巨大な目盛でプロットが消えないようにする）。`LineChart` の右の軸にも同じ上限を付けた。目盛が収まっていたチャートの描画は変わらない（ただし 6 文字の目盛は、文字幅を推定で見積もるため約 1px 広がることがある）。呼び出し側の `margins.left` は最小値として扱う。

## [6.3.1] - 2026-10-09

**v6.3.1 — `banto_server::static_files::static_router` が、どの API ルートにも一致しなかった `/api`・`/api/...` の要求を、SPA の HTML（200）ではなく JSON の 404 で返すようにした。版の種類: patch（修正のみ。公開 API の変更は無い。ただし 1 点、見える挙動が変わる: 存在しない `/api/...` の応答が 200 の HTML から 404 の JSON になる）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`optimizeDeps.exclude` の変更は不要）。経路 B・C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                           |
| -------------------------------- | ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.3.0` → `v6.3.1`（npm と Rust を同じタグに）。`optimizeDeps.exclude` の変更は不要。**見える挙動が 1 点変わる**: 存在しない `/api/...` を呼ぶと、200 の HTML ではなく 404 の JSON が返る（配線の変更は不要） |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                                                                                       |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                        |

### 消費側への注意

- 公開 API は変わらない（修正のみ）。`static_router` を merge しているアプリは、配線の変更なしで反映される。
- **存在しない API パスを呼んでいた画面・クライアントは、応答が変わる**: 従来は 200 の HTML（SPA の `index.html`）が返り、JSON として読もうとして別の場所で失敗していた。今後は 404 の JSON（`{"kind":"not_found","resource":"api","id":"<パス>"}`）が返る。404 を前提にしていなかった呼び出し側は、エラー処理を確認する。`/apiary` など `/api/` で始まらないパスと画面のルートは従来どおり `index.html`。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `8841504`、`workflow_dispatch`）: [run 37896295455](https://github.com/tyaro/banto/actions/runs/37896295455)（success）。
  - タグの push（`v6.3.1`）: [run 37896660250](https://github.com/tyaro/banto/actions/runs/37896660250)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 修正

- `banto_server::static_files::static_router` が、どの API ルートにも一致しなかった `/api`・`/api/...` の要求を SPA のフォールバック（`index.html` を 200 で返す）に落とさず、JSON の 404（`{"kind":"not_found","resource":"api","id":"<パス>"}`）で返すようにした。どのメソッドでも同じ。`/apiary` など `/api/` で始まらないパスと画面のルートは従来どおり `index.html`。派生アプリへの影響: 存在しない `/api/...` が 200 の HTML ではなく 404 になる（`static_router` を merge しているアプリは配線の変更なしで反映される）。banto-industrial#547

## [6.3.0] - 2026-10-08

**v6.3.0 — `@banto/charts` の欠測・開放端しきい値・値なしの表示を足した（#369）: `LineChart` の `gaps`（欠測で線を分ける）、開放端を持てる `OpenThresholdBand`（`bands` のクリップ）、`Gauge` の `value: number | null` と下側しきい値 `warningLow` / `dangerLow`、文字 `messages.gaugeNoValue`。docs のみの変更として ADR-0018 の段階 3 の記録（#367）と README の再構成（#368）を含む。版の種類: minor（追加のみ。後方互換。ただし 1 点、既定の見た目が変わる: プロット領域の外だけのバンドは描かなくなる）。
派生アプリへの影響: 経路 A はタグを上げるだけ（`.svelte.ts` の追加は無く、`optimizeDeps.exclude` の変更は不要）。経路 B・C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                            |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.2.0` → `v6.3.0`（npm と Rust を同じタグに）。`optimizeDeps.exclude` の変更は不要（charts に `.svelte.ts` は無い）。**既定の見た目が 1 点変わる**: `LineChart` の `bands` のうち、y 軸の範囲の外だけにあるバンドは、描かれなくなる（領域内に収まる有限のバンドは変わらない） |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                                                                                                                                                        |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                                                                                         |

### 消費側への注意

- 既存の `@banto/*` の公開 API は変わらない（追加のみ）。`Gauge` の `value` の型が `number | null` に広がるが、`number` を渡す既存の呼び出しはそのまま動く。
- **`LineChart` の `bands` は、プロット領域にクリップされる**。y 軸の範囲の外にあるバンドは描かれなくなる（範囲にまたがるバンドは範囲内だけが描かれ、はみ出さない）。バンドを軸の範囲の外に置いて見せていた画面は、軸の範囲を広げるか、開放端（`from` / `to` に `null`）で書き直す。
- docs のみの変更: ADR-0018 の段階 3 の記録（#367）、README の再構成（#368）。コード・公開 API への影響は無い。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `be031a4`、`workflow_dispatch`）: [run 37755291733](https://github.com/tyaro/banto/actions/runs/37755291733)（success）。
  - タグの push（`v6.3.0`）: [run 37755468457](https://github.com/tyaro/banto/actions/runs/37755468457)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`（どちらの run も runner に入っていた 1.98.1 から更新された後の版）。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 追加（minor、追加のみ）

- feat(charts): `LineChart` に `gaps?: 'join' | 'break'`（既定 `'join'` = 従来どおり）を足した。`'break'` は欠測（null / undefined / NaN。数値化の前に欠測として扱い、0 にはしない）で線とエリアを別の部分パスに分け、欠測をまたいでつながない。軸の範囲とツールチップも欠測を無視する。`'join'`（既定）の値の扱い（`null` は従来どおり 0）は変えていない。純関数 `linePathSegments` / `areaPathSegments` を公開
- feat(charts): `LineChart` の `bands` を `OpenThresholdBand`（`from`/`to` が `number | null`）にし、null・非有限（±Infinity を含む。順序より前に位置で決める: `from` は下端、`to` は上端）を開放端（プロット端まで）として扱い、バンドをプロット領域にクリップする。領域内に収まる有限のバンドの出力は変わらない（領域外だけのバンドは描かなくなる）。純関数 `resolveBand` を公開
- feat(charts): `Gauge` の `value` を `number | null` にした。null・非有限は値の弧を描かず「—」を表示する（文字は `messages.gaugeNoValue`）。`GaugeThresholds` に下側のしきい値 `warningLow` / `dangerLow`（`value <=` で着色）を足した。上側の `warning` / `danger` は変わらない

## [6.2.0] - 2026-10-08

**v6.2.0 — `@banto/ui` の段階 2（#220）: メニュー部品（`Menu`・`MenuGroup`・`MenuItem`・`MenuSeparator`、#361）、フォーカストラップ・フォーカス復帰・window の Esc を備えた `CommandPalette`（#363）、トーストのストア `createToastStore()` と、アクション付きボタンを持つ `ToastHost`（#364）、テーマのトークン `--banto-scrim` と z-index の層（#361）を足した。[ADR-0018](docs/adr/0018-shared-ui-package.md) の段階 1・2 の決定を Accepted にした。版の種類: minor（追加のみ。後方互換）。
派生アプリへの影響: 経路 A は `@banto/ui` を使っているなら **Vite の `optimizeDeps.exclude` に `'@banto/ui'` を足す必要がある**（`@banto/ui` が初めて `.svelte.ts` を持つ。[ADR-0007](docs/adr/0007-derived-app-dev-optimizer-exclude.md)・#478）。経路 B は admin-template から写したメニュー・CommandPalette・トーストを `@banto/ui` からの import に替えられる。経路 C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                           |
| -------------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v6.1.0` → `v6.2.0`（npm と Rust を同じタグに）。**`@banto/ui` を使う派生アプリは Vite の `optimizeDeps.exclude` に `'@banto/ui'` を足す**（必須。足さないと `pnpm dev` が 500 になる）。既存の `@banto/*` の公開 API は変わらない（追加のみ） |
| B. コピーしたテンプレート        | 任意 | admin-template のメニュー・CommandPalette・トーストの写しは `@banto/ui` から import できる。直書きのオーバーレイの値はトークンに置き換えられる。トーストの id は文字列で、アクションの prop は `onAction`                                      |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                                                        |

### 消費側への注意

- 既存の `@banto/*` の公開 API は変わらない（追加のみ）。
- **`@banto/ui` を使う派生アプリは、Vite の `optimizeDeps.exclude` に `'@banto/ui'` を足す**（`toast.svelte.ts` のため。トーストを使わなくても同じ。[ADR-0007](docs/adr/0007-derived-app-dev-optimizer-exclude.md)、[docs/upgrading.md](docs/upgrading.md) 3.1）。`pnpm build` と `pnpm check` ではこの漏れは分からない。`pnpm dev` で画面を開いて確かめる。
- 経路 B の写しは、取り込むなら `@banto/ui` から import し、トークン（`--banto-scrim`・`--banto-z-*`）で直書きを置き換える。トーストの id は数値から文字列、アクションの prop は `onClick` から `onAction`。詳細は下の「追加」の各項と [docs/upgrading.md](docs/upgrading.md) 3.2。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `021c71e`、`workflow_dispatch`）: [run 37706871381](https://github.com/tyaro/banto/actions/runs/37706871381)（success）。
  - タグの push（`v6.2.0`）: [run 37707052116](https://github.com/tyaro/banto/actions/runs/37707052116)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`（どちらの run も runner に入っていた 1.98.1 から更新された後の版）。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 追加（minor、追加のみ）

- feat(ui): メニュー部品（`Menu`・`MenuGroup`・`MenuItem`・`MenuSeparator`）を admin-template の `components/menu/` から `@banto/ui` へ移した（#220 段階 2a、[ADR-0018](docs/adr/0018-shared-ui-package.md)）。DOM・CSS・props は変えていない（`MenuItem` の `icon` の型だけ `UiIconComponent` にした。lucide の部品はそのまま渡せる）。admin-template の `Header` は `@banto/ui` から import し、`components/menu/` は削除した。jsdom テストを足し、`/ui-demo` に Menu の見本を足した（開いていない状態のトリガーだけが画面に出る）。
- feat(theme): オーバーレイのスクリムと z-index の層のトークンを足した（#220 段階 2a）。`--banto-scrim`（`rgb(0 0 0 / 0.35)`。light・dark・glass で共通）と `--banto-z-header`（100）・`--banto-z-sidebar-scrim`（850）・`--banto-z-sidebar`（900）・`--banto-z-modal`（900。Modal / Drawer 用の予約）・`--banto-z-overlay`（1000）・`--banto-z-toast`（1000）。admin-template の直書き（`rgba(0, 0, 0, 0.35)` と z-index）をトークンに置き換えた。値は同じで、見た目も重なり順も変わらない。
  - 消費側への注意: 既存の `@banto/*` の公開 API は変わらない（追加のみ）。**経路 A**: `@banto/ui` を使っていれば、更新だけでメニュー部品が使える。トークンは `@banto/theme/css` を読み込んでいれば自動で入る。**経路 B**: admin-template から写した `components/menu/`（5 ファイル）はそのまま残しても動く。取り込むなら `@banto/ui` から import して写しを消す（[docs/upgrading.md](docs/upgrading.md) 3.2）。生の `rgba()` や z-index の直書きがあれば、新しいトークンへ置き換えられる（任意）。
- feat(ui): コマンドパレットの表示と操作を `@banto/ui` の `CommandPalette` にした（#220 段階 2b、[ADR-0018](docs/adr/0018-shared-ui-package.md) §8・決定 8）。props は `open`（bindable）・`items`・`search?`・`recentIds?`・`onExecute`・`onClose?`・`focusFallback?`・`messages?`。項目の型 `CommandPaletteItem` は admin-core の `PaletteCommand` と構造的に合う。既定の検索 `defaultCommandPaletteSearch` と、文言 `UiMessages` の `commandPalette*`（既定は日本語）を足した。banto-hub（banto-industrial #381）のフォーカストラップ・閉じたら開いた元へフォーカスを戻す・window で受ける Esc（消費済みの Esc と手前の層には譲る）を標準の振る舞いにした。見た目は admin-template の現行のまま。admin-template の `CommandPalette.svelte` は、コマンドの一覧・`searchCommands`・セッションのスコープ（#258）・最近使った記録・通知・Paraglide の文言だけを持つ包みになった。jsdom テストを足し、`/ui-demo` にコマンドパレットの見本（開くボタン）を足した。
  - 利用者に見える違い（admin-template）: 開いている間 Tab がパレットの外へ出ない。閉じると開く前にフォーカスがあった要素（ヘッダーの検索ボタンなど）へフォーカスが戻る（これまでは `<body>` に落ちていた）。フォーカスがパレットの外にあっても Esc で閉じる。それ以外の見た目・並び・操作は同じ。
  - 消費側への注意: 既存の `@banto/*` の公開 API は変わらない（追加のみ）。**経路 A**: `@banto/ui` を使っていれば、更新だけで `CommandPalette` が使える（CommandPalette 自体は `.svelte.ts` を持たないが、同じ v6.2.0 のトーストのストア（#364）で `optimizeDeps.exclude` への `@banto/ui` の追加が必要になった。上の「消費側への注意」を参照）。オーバーレイは `position: fixed` なので、`backdrop-filter` などを持つ要素の外に置く。**経路 B**: 写した `CommandPalette.svelte` はそのまま残しても動く。取り込むなら admin-template の新しい包みを差分として当てる（[docs/upgrading.md](docs/upgrading.md) 3.2）。banto-industrial の写しは段階 3 で置き換える。

- feat(ui): トーストのストアと表示を `@banto/ui` に移した（#220 段階 2c、[ADR-0018](docs/adr/0018-shared-ui-package.md) §8・決定 9。**段階 2 が完了**）。`createToastStore({ autoDismissMs?, maxToasts? })`（runes の `.svelte.ts`）と `ToastHost`（`store`・`messages?`）。`push(kind, message, options?)` は id を返し、`options` は `action?: { label, onAction }`（banto-hub の取り消しボタンを標準にした。`onClick` から改名）・`durationMs?`（既定 4000。`0`・負・`Infinity` は消さない）・`id?`（既存の id は置き換え）。アクションは押すと処理のあとで（例外でも）閉じ、閉じた後は呼ばない。`kind` は `success`・`error`・`info`・`warning`（admin-core の `NotificationKind` と構造的に同じ）。文言は `UiMessages.toastClose`、置き場所は CSS 変数 `--banto-toast-right`・`--banto-toast-bottom`、重なりは `--banto-z-toast`。admin-template の `toast.svelte.ts` は `createToastStore()` の 1 行、`ToastHost.svelte` は `@banto/ui` の薄い包み（Paraglide の「閉じる」）になり、`setup.ts` の `notify` の配線と各画面の `toastStore.push(...)` は変わらない。jsdom テスト（自動で消す時間・置き換え・上限・アクション・読み上げの領域）を足し、`/ui-demo` にトーストの見本（種類ごとのボタンとアクション付き）を足した。
  - 利用者に見える違い（admin-template）: 読み上げが 2 つの常設の領域に分かれた（`error`・`warning` は `role="alert"`、`success`・`info` は `role="status"`。以前は常設の 1 つの `role="status"`）。時間切れ前に閉じたトーストのタイマーは止まる。見た目・出現位置・4000ms は同じ。
  - **消費側への注意（`optimizeDeps.exclude`）**: `@banto/ui` が初めて `.svelte.ts`（`toast.svelte.ts`）を持つ。**`@banto/ui` を使う派生アプリは、Vite の `optimizeDeps.exclude` に `'@banto/ui'` を足す**（足さないと `pnpm dev` の依存オプティマイザが `import type` で 500 になる。[ADR-0007](docs/adr/0007-derived-app-dev-optimizer-exclude.md)、[docs/upgrading.md](docs/upgrading.md) 3.1）。トーストを使わなくても同じ。admin-template の `vite.config.ts`・外部利用 fixture・scaffold（`@banto/ui` は常に残るので `tree-svelte` を外すときの消し方を行ごとにした）・`verify:architecture` の rule `optimizedeps-svelte-source` を同じ変更で更新した。`pnpm build` と `pnpm check` ではこの漏れは分からない。**`pnpm dev` で画面を開いて確かめる。**
  - 消費側への注意: 既存の `@banto/*` の公開 API は変わらない（追加のみ）。**経路 A**: `@banto/ui` を使っていれば、更新と exclude の 1 行でトーストが使える。**経路 B**: 写した `toast.svelte.ts`・`ToastHost.svelte` はそのまま残しても動く。取り込むなら admin-template の薄い版に替え、exclude を足す（[docs/upgrading.md](docs/upgrading.md) 3.2）。banto-industrial の写し（banto-hub・chronogazer）は段階 3 で置き換える（`onClick` → `onAction`、id が数値から文字列）。外部利用 fixture は、v6.2.0 のタグを打つまで（`v6.1.0` に `createToastStore` が無いため）タグの経路だけ落ちていた。v6.2.0 で解消する。

## [6.1.0] - 2026-10-07

**v6.1.0 — 新パッケージ `@banto/ui`（`packages/ui`）を追加し、admin-template の汎用 UI 部品 7 つをそこへ移した（#220 段階 1。`/ui-demo` 見本ページと、`verify:architecture` の rule `package-bare-imports` を含む）。[ADR-0018](docs/adr/0018-shared-ui-package.md) の段階 1 を Accepted にした。版の種類: minor（追加のみ。後方互換）。
派生アプリへの影響: 経路 A は `@banto/ui` を任意の追加依存として足せる。経路 B は admin-template から写した `components/ui/` を `@banto/ui` からの import に替えられる（見本ページの取り込みも任意）。経路 C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                  |
| -------------------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | 任意 | `v6.0.0` → `v6.1.0`（npm と Rust を同じタグに）。新パッケージ `@banto/ui` を任意の追加依存として足せる（既存の `@banto/*` の公開 API は変わらない）   |
| B. コピーしたテンプレート        | 任意 | admin-template のコピーは `components/ui/` を `@banto/ui` から import するように替えられる（`LoadingState` の `label` は明示する）。`/ui-demo` は任意 |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                               |

### 消費側への注意

- 既存の `@banto/*` の公開 API は変わらない。`@banto/ui` を使うときは Git 依存で足す（`.svelte.ts` を持たないので `optimizeDeps.exclude` は増やさない）。詳細は下の「追加」の項と [docs/upgrading.md](docs/upgrading.md) 3.2。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `f8418fa`、`workflow_dispatch`）: [run 37619255296](https://github.com/tyaro/banto/actions/runs/37619255296)（success）。
  - タグの push（`v6.1.0`）: [run 37622287549](https://github.com/tyaro/banto/actions/runs/37622287549)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`（どちらの run も runner に入っていた 1.98.1 から更新された後の版）。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 追加（minor、追加のみ）

- feat(ui): 新パッケージ `@banto/ui`（`packages/ui`）を追加し、admin-template の `components/ui/` にあった汎用 UI 部品 7 つ（EmptyState・ErrorState・IconButton・LoadingState・PageHeader・StatusBadge・SurfaceCard）を移した（#220 段階 1、[ADR-0018](docs/adr/0018-shared-ui-package.md)）。DOM・CSS・props は変えていない。依存は空で、既定のアイコン（lucide の 7 つ）は ISC 表記付きで同梱し、`icon` の型は `UiIconComponent`（lucide の部品もそのまま渡せる）。`LoadingState` の `label` の既定はパッケージの `defaultUiMessages.loading()`（日本語）。admin-template は `@banto/ui` から import し（`components/ui/` は削除）、`LoadingState` の `label` を全箇所で明示する。`/ui-demo` に 7 部品の主要な状態を並べた見本ページを足した（ナビには `VITE_BANTO_DEMO=1` のビルドのときだけ出る。ビジュアル回帰の対象）。`verify:architecture` に rule `package-bare-imports`（`packages/*/src` の素の import は `svelte`・`svelte/*` だけ）を足した。外部利用 fixture に `@banto/ui` を足した。
  - 消費側への注意: 既存の `@banto/*` の公開 API は変わらない。**経路 A**: `@banto/ui` は任意の追加依存（使うなら Git 依存で足す。`.svelte.ts` を持たないので `optimizeDeps.exclude` は増やさない）。**経路 B**: admin-template から写した `components/ui/` はそのまま残しても動く。取り込むなら `@banto/ui` から import し、`LoadingState` の `label` を明示する（[docs/upgrading.md](docs/upgrading.md) 3.2）。

### その他

- docs(adr): 共通 UI 部品を新パッケージ `@banto/ui`（`packages/ui`）に切り出す設計を [ADR-0018](docs/adr/0018-shared-ui-package.md)（段階 1 の判断は 2026-10-07 にオーナー決定で Accepted。段階 2 は未決）として記録した（#220 段階 0）。admin-template の `components/ui/` の 7 部品と、段階 2 の候補（メニュー部品・CommandPalette・ToastHost、banto-industrial の写しとの違い）の棚卸し、公開 API・アイコンの同梱・文言の注入・検査と配布の更新・オーナー判断事項を含む。コードは動かしていない。ADR が名指しする `@banto/ui` を、段階 1 まで `verify-architecture.mjs` の `DOCS_PACKAGE_REF_ALLOWLIST` に入れた。`docs/template-scope.md` §2.1 に提案中の注記を足した。

## [6.0.0] - 2026-10-07

**v6.0.0 — `WindowedListResource` の失敗を、`SnapshotListResource` と同じ形（`failures`・`messages`・`notify`）に変え、2 つのリソースのエラーの型を共通の `ListBlockError` にした（#344。破壊的変更）。あわせて、`tauri-check` への clippy の追加（#346）、`apps/admin-template/core/build.rs` の `rerun-if-changed`（#340）、`industrial-plan` の history 化（#312）。版の種類: major（`WindowedListResource` の `error`・`failedBlocks` の削除と、`SnapshotListError` などの改名）。
派生アプリへの影響: 経路 A は `WindowedListResource` の `error`・`failedBlocks` と、改名した 4 つの型・関数を使っている箇所を置き換える。経路 B は商品一覧のサーバーモードなどコピー済みの利用箇所と `core/build.rs` の取り込みが要る。経路 C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                            |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v5.1.0` → `v6.0.0`（npm と Rust を同じタグに）。`WindowedListResource` の `error`・`failedBlocks` を削除（`failures`・`messages`・`notify` に置き換え）。`SnapshotListError`・`isSnapshotListError`・`SnapshotListFailureCode`・`SnapshotListErrorFailure` を `ListBlockError`・`isListBlockError`・`ListBlockFailureCode`・`ListBlockErrorFailure` に改名（互換用の別名なし） |
| B. コピーしたテンプレート        | あり | 商品一覧のサーバーモード（`ItemsServerGrid.svelte`。`messages` と新しい Paraglide キー `items.loadTimeout`・`items.malformedResult`）、`apps/admin-template/core/build.rs`（#340。migration の `rerun-if-changed`）。詳細は下の「その他」の各項                                                                                                                                 |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                                                                                                                                                                                         |

### 消費側への注意

- 移行の手順書（docs/upgrading.md の例）は v6.0.0 では用意しない。後方互換も保たない（オーナー決定 2026-10-07）。下の「その他」の `WindowedListResource` の項（削除・名前の変更・追加・置き換え先）に従う。banto-industrial は、テストの `isSnapshotListError` を `isListBlockError` に替えるだけで済む。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `bb4bd76`、`workflow_dispatch`）: [run 37577202472](https://github.com/tyaro/banto/actions/runs/37577202472)（success）。
  - タグの push（`v6.0.0`）: [run 37577385697](https://github.com/tyaro/banto/actions/runs/37577385697)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`（タグ前の run では runner に入っていた 1.98.1 から更新された後の版。タグの push の run では更新済みで変更なし）。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### その他

- docs(layout): `docs/industrial-plan.md` を `docs/history/industrial-plan.md` へ移動した（#312 の industrial-plan の history 化）。2026-07-12 時点の初期構想で、banto-industrial の現行の計画は別リポジトリ側（`docs/plan.md`）が持つため、状態行を「履歴」に確定した。banto 側の現行の境界は `docs/template-scope.md` §5 末尾、配布方針は `docs/publishing.md` を参照する。ファイル名は不変なので `industrial-plan.md §2` のようなラベル参照はそのまま有効。参照は同じ PR で新パスに更新済み。過去の節に書かれた旧パスは書き換えない。GitHub 上の旧 blob リンクは追従しない（スタブは置かない）。`.prettierignore` に `docs/history/industrial-plan.md` を追加（移動前と同じく整形対象外）。旧 → 新の対応表:

  | 旧                        | 新                                |
  | ------------------------- | --------------------------------- |
  | `docs/industrial-plan.md` | `docs/history/industrial-plan.md` |

- admin-template の src-tauri の doc コメントが Rust 1.98 の clippy（`doc_lazy_continuation`）に掛かるのを直し、`tauri-check` に `cargo clippy -p admin-template` を足した（#346）。

- fix(admin-template): `apps/admin-template/core` に `build.rs` を足し、`migrations-sqlite`・`migrations-postgres` に `cargo:rerun-if-changed` を出すようにした（#340）。安定版の `sqlx::migrate!` は既存の migration ファイルを `include_str!` で追跡するが、新しい migration ファイルの追加は検知しないため、migration を足しただけの増分ビルドがそれを含まないバイナリを作りうる状態だった。リリース済みの migration ファイルは変えていない（`verify:migrations` 通過）。`sqlx::migrate!` を使う crate は、このリポジトリではこの crate だけ。
  - 派生アプリへの影響: 経路 B は、admin-template の `core` をコピーしたアプリ（banto-industrial など）は `apps/admin-template/core/build.rs` もコピーし、自分の migration のディレクトリ名に合わせる（banto-industrial は `Migrator::dangerous_set_table_name` で独自の migration のディレクトリを使うので、そのディレクトリを `rerun-if-changed` に書く）。scaffold の各プリセットは `core` を残すので `build.rs` も残る。経路 A・C は変更なし。

- feat(admin-core, admin-template)!: **破壊的変更（v6.0.0 で出す）** `WindowedListResource` の失敗を、`SnapshotListResource`（#342）と同じ形にした。種類（コード）で見分けられ、文言を差し替えられ、トーストを止められ、全ブロック分を見られる（#344、[ADR-0015 の追記](docs/adr/0015-snapshot-list-resource.md)）。あわせて、2 つのリソースのエラーの型を共通の名前 `ListBlockError` にした。オーナー決定（2026-10-07）により後方互換は保たず、互換用の別名は残さない。移行の手順書は用意しない（下の置き換え先に従う）。
  - 削除: `WindowedListResource` の `error`（最新の失敗 1 件）と `failedBlocks`。
  - 名前の変更（`SnapshotListResource` の型。中身は同じ）: `SnapshotListError` → `ListBlockError`（`name` も `'ListBlockError'`）、`isSnapshotListError` → `isListBlockError`、`SnapshotListFailureCode` → `ListBlockFailureCode`、`SnapshotListErrorFailure` → `ListBlockErrorFailure`。`SnapshotListFailure`・`SnapshotListExpiredFailure`・`SnapshotListMessages`・`defaultSnapshotListMessages` は名前も中身も変えていない（`SnapshotListMessages` は `ListBlockMessages` を拡張する形にした）。
  - 追加（`WindowedListResource` の状態）: `failures: readonly ListBlockErrorFailure[]`。ブロック順・ブロックごとに 1 件で、`{ block, kind: 'error', code, error }`。消える条件は従来の `failedBlocks` と同じ（そのブロックの取得の成功、`setParams()`）。`refresh()` の間も残り、取り直しが済むと成功なら消え、失敗なら新しい失敗に置き換わる。`refresh()` が表示中の行を世代が落ち着くまで保つ挙動（#212）は変えていない（`failures` は落ち着く前にも更新される）。
  - 追加（`WindowedListResource` のオプション）: `messages`（`timeout(ms)`・`malformed()`。リソースが自分で作る失敗の文言。既定は今の英語の文言。関数が投げたら既定の文言）、`notify`（`true` が既定、`false`、または `ListBlockErrorFailure` を受ける述語。投げた述語は `false` 扱い）。
  - 追加（型・値）: `ListBlockMessages`（`timeout`・`malformed`）と `defaultListBlockMessages`、`ListBlockNotify`（`notify` の型）。
  - 挙動の変更（`WindowedListResource`）: `getList` が投げた `ProviderError` は同じオブジェクトのまま `failures` に入る（`code: 'request'`。これまでも同じオブジェクトだった）。`ProviderError` でない値（`getDataProvider()` が投げた場合も）は、これまでの `ProviderError` の代わりに `ListBlockError('request')` に包む（`message` は従来どおり `String(thrown)`、投げた値は `cause`）。期限切れ・応答の形の不正は `ListBlockError`（`code` が `'timeout'`・`'malformed'`）になる（既定の `message` は従来と同じ）。`getList` が投げた `ListBlockError` は自分の `code` のまま入る。`WindowedListResource` が自分で `'boundaryMismatch'` を作ることは無い。
  - 共通の型にした理由: 2 つのリソースは同じ「ブロックの失敗」を出すので、アプリは `isListBlockError()` と `code` の 1 つの見分け方でどちらの失敗も扱える。`requestFailure`（投げた値の扱い）・文言の解決・`notify` の判定は `blockFetch.ts` の 1 か所に寄せた（`SnapshotListResource` にあった実装を共有にした）。`WindowedListError` を別に作ると、同じ形のクラス・型・判定関数が 2 組になり、`ProviderError` を投げ分けるデータソース（同じ取得関数を両方で使う場合など）で `code` の保ち方が食い違う。
  - admin-template: 商品一覧のサーバーモード（`ItemsServerGrid.svelte`）は `messages` に Paraglide の文言（新しいキー `items.loadTimeout`・`items.malformedResult`、ja/en）を渡し、読み込み失敗の帯を `failures` が空でないときに出す（以前は `error`。トーストの文言が英語の固定文だった）。
  - 派生アプリへの影響: 経路 A は `WindowedListResource` の `failedBlocks`・`error` と、名前を変えた 4 つ（`SnapshotListError`・`isSnapshotListError`・`SnapshotListFailureCode`・`SnapshotListErrorFailure`）を使っている箇所がコンパイルエラーになるので、`failures`・`ListBlockError`・`isListBlockError`・`ListBlockFailureCode`・`ListBlockErrorFailure` に置き換える（`error.name === 'SnapshotListError'` で見分けている箇所はコンパイルエラーにならないので検索して直す）。banto-industrial は `WindowedListResource` を使っておらず、名前の変更の影響は `isSnapshotListError` → `isListBlockError`（banto-hub と ChronoGazer のテスト 3 ファイル）だけ（`SnapshotListMessages`・`SnapshotListFailure` はそのまま）。経路 B は商品一覧（`src/routes/(app)/items/ItemsServerGrid.svelte`）と `messages/{ja,en}.json` の 2 キーを写す。経路 C は変更なし（DB・設定の変更は無い）。

## [5.1.0] - 2026-10-07

**v5.1.0 — banto-server の CSP の `connect-src` を広げる選び方に、接続元と要求の宛先（authority）の両方がループバックの要求だけを選ぶ `request_is_loopback_local` を足した（#349、banto-industrial#505 の続き）。同じホストのリバースプロキシ配下でも、アプリ自身のデスクトップシェルの要求だけを広げられる。版の種類: minor（追加のみ。後方互換）。
派生アプリへの影響: 経路 A は任意（自分のデスクトップシェルが自分の HTTP の画面を開くアプリは、`extra_connect_src_when` の選び方を `request_is_loopback_local` に替えることを推奨）。経路 B・C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                    |
| -------------------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | 任意 | `v5.0.0` → `v5.1.0`（npm と Rust を同じタグに）。`banto-server` に `request_is_loopback_local` を追加（追加のみ）。banto-hub などは `extra_connect_src_when(request_from_loopback_peer)` を `extra_connect_src_when(request_is_loopback_local)` に替える（同じホストのプロキシ配下でも LAN の閲覧者は厳格なままになる） |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                                                                                                                                                                                                |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                                                                                                                                 |

### 消費側への注意

- `request_is_loopback_local` は、プロキシが `Host` を上流のアドレスに書き換える設定では効かない（Caddy の `header_up Host {upstream_hostport}` など）。詳細は下の「その他」の安全性の項。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `076c6a7`、`workflow_dispatch`）: [run 37497619879](https://github.com/tyaro/banto/actions/runs/37497619879)（success）。
  - タグの push（`v5.1.0`）: [run 37497813180](https://github.com/tyaro/banto/actions/runs/37497813180)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`（runner に入っていた 1.98.1 から更新された後の版）。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### その他

- feat(banto-server): セキュリティヘッダーの CSP の `connect-src` を広げる選び方に、接続元と要求の宛先（authority）の両方がループバックの要求だけを選ぶ `request_is_loopback_local` を足した（banto-industrial#505 の続き、2026-10-06 オーナー決定）。版の種類: minor（追加のみ。後方互換。v5.1.0 で出す）。v5.0.0 の `request_from_loopback_peer` だけでは、banto-hub の運用手引きが勧める同じホストの Caddy（`reverse_proxy 127.0.0.1:8722`）の配下ですべての要求の接続元がループバックになり、LAN の閲覧者への応答も広がっていた。
  - 追加: `request_is_loopback_local(&Request) -> bool`。`request_from_loopback_peer` が真で、かつ宛先が `127.0.0.0/8`・`[::1]`・IPv4 射影のループバック（`[::ffff:127.0.0.1]`）の IP リテラルか `localhost`（大文字小文字は区別しない）のときだけ真。宛先は `Host` ヘッダーと URI の authority（HTTP/2 の `:authority`、HTTP/1.1 の絶対形式）から読み、片方だけならそれ、両方あれば一致（大文字小文字は区別しない）が条件で、食い違い・どちらも無い・`Host` が複数・解釈できない（ポートが空や数字以外、閉じていない `[`、userinfo など）は偽（厳格なまま）。`localhost.`（末尾のドット）と `*.localhost` は受け付けない（シェルは自分が bind したアドレスへ移るので要らず、受け付ける名前が増えるほどプロキシ経由の要求がローカルに見える道が増えるため）。`X-Forwarded-Host`・`Forwarded` は見ない。`request_from_loopback_peer` はそのまま残す。
  - 安全性: `Host` は相手が決められるので、それだけで広げる理由にはしない。接続元のループバックとの AND なら狭める方向にしか働かない。ブラウザは移った URL から `Host` を付けるので、`Host` を保つ同じホストのプロキシ（Caddy の既定）経由の LAN の閲覧者は公開名や LAN のアドレスを出して厳格なまま、デスクトップシェルは `http://127.0.0.1:<port>` へ移るので広がる。`Host` を偽る相手は、自分が受け取る応答の CSP を変えるだけ（ただし共有キャッシュが `Host` をまたいで応答を使い回さない前提。下の「共有キャッシュ」を参照）。残る注意: プロキシが `Host` を上流のアドレスに書き換える設定（Caddy の `header_up Host {upstream_hostport}`、nginx の既定の `proxy_set_header Host $proxy_host` で `proxy_pass` が `127.0.0.1`・`localhost` を指す場合）では効かないので、`Host` を保つ（nginx は `proxy_set_header Host $host`）か、広げる設定を入れないか、プロキシで CSP を上書きする。共有キャッシュ: nginx の `proxy_cache`＋`proxy_cache_valid` を明示的に有効にし、公開名とループバックの `Host` を同じ location で受けると、既定の `proxy_cache_key`（`$scheme$proxy_host$request_uri`）は受け取った `Host` を含まないので、`Host: 127.0.0.1` 向けに広がった応答が公開名の閲覧者へ返りうる（banto の静的 HTML は `Cache-Control`・`Vary` を付けない）。共有キャッシュを前段に置かないか、受け取った `Host` ごとに分ける（`proxy_cache_key` に `$host` を含める）。公開側では想定外の `Host` を拒否するか、プロキシで CSP を厳格な値に上書きする（nginx のキャッシュは既定で無効、Caddy の標準構成は影響なし）。詳しくは `security_headers.rs` 冒頭の doc と spec §11.2。
  - 派生アプリへの影響: 経路 A は、自分のデスクトップシェルが自分の HTTP の画面を開くアプリ（banto-industrial の banto-hub など）で `extra_connect_src_when(request_from_loopback_peer)` を `extra_connect_src_when(request_is_loopback_local)` に替える（同じホストのプロキシ配下でも LAN の閲覧者は厳格なままになる）。シェルが `127.0.0.1`・`[::1]`・`localhost` 以外の名前（例: LAN の IP）で自分の画面を開く場合は広がらないので、ループバックのアドレスで開く。経路 B・C は変更なし。

## [5.0.0] - 2026-10-06

**v5.0.0 — `SnapshotListResource` の失敗を、種類（コード）で見分けられ、文言を差し替えられ、トーストを止められ、全ブロック分を見られる形に変えた（#342。破壊的変更）。あわせて、banto-server の CSP の `connect-src` の拡張（#345）、`BASE_PATH` 付きビルドのナビの修正（#332）、docs の `design/`・`reviews/` への移動（#312）、外部利用 fixture の前提の記載（#337）、CI の `verify:migrations`（#339 P1）。版の種類: major（`SnapshotListResource` の `error`・`failedBlocks`・`SNAPSHOT_BOUNDARY_MISMATCH_MESSAGE` の削除）。
派生アプリへの影響: 経路 A は `SnapshotListResource` を使っている箇所を `failures`・`code`・`messages` に置き換える。経路 B は監査ログ画面などコピー済みの利用箇所の取り込みが要る。経路 C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                             |
| -------------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v4.0.0` → `v5.0.0`（npm と Rust を同じタグに）。`SnapshotListResource` の `error`・`failedBlocks`・`SNAPSHOT_BOUNDARY_MISMATCH_MESSAGE` を削除（`failures`・`messages`・`notify` に置き換え）。`banto-server` に `with_security_headers_using` など（追加のみ） |
| B. コピーしたテンプレート        | あり | 監査ログ画面（`SnapshotListResource` の利用箇所。`messages` と新しい Paraglide キー）、`BASE_PATH` のナビの修正（#332）、CSP の照合テスト `core/tests/tauri_window_csp.rs`（#345）。詳細は下の「その他」の各項                                                   |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                                                                          |

### 消費側への注意

- 移行の手順書（docs/upgrading.md の例）は v5.0.0 では用意しない（オーナー決定 2026-10-06）。下の「変更」の `SnapshotListResource` の項（削除・追加・置き換え先）に従う。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `3419112`、`workflow_dispatch`）: [run 37397240508](https://github.com/tyaro/banto/actions/runs/37397240508)（success）。
  - タグの push（`v5.0.0`）: [run 37397380175](https://github.com/tyaro/banto/actions/runs/37397380175)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`（runner に入っていた 1.98.1 から更新された後の版）。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### その他

- feat(banto-server): セキュリティヘッダーの CSP の `connect-src` を、要求ごとに広げられるようにした（banto-industrial#505、2026-10-06 オーナー決定）。アプリ自身のデスクトップシェルが Tauri の WebView でこのサーバーの HTTP の画面へ移ると、その画面には窓の CSP ではなく応答の CSP（`connect-src 'self'`）が掛かり、Tauri IPC（`http://ipc.localhost`）の fetch が止められる（banto-industrial の banto-hub シェルの `/status` で、読み込みのたびに違反が 2 件出ていた。Tauri が postMessage に切り替えるので動作はしていた）。既定の `with_security_headers` は変えていない。
  - 追加: `with_security_headers_using(router, SecurityHeaders)`。`SecurityHeaders::new()` が既定の厳格な CSP で、`extra_connect_src(sources)` で connect-src に足す（`Result<_, InvalidCspSource>`。空・`;`・`,`・空白・制御文字・ASCII 以外は組み立ての時点で拒む）。`extra_connect_src_when(selector)` を付けると、選ばれた要求の応答にだけ足す（付けなければすべての応答）。広げられるのは connect-src だけで、ほかのディレクティブと 3 つのヘッダーは変わらない。
  - 追加: `request_from_loopback_peer`（TCP の接続元がループバックかを `ConnectInfo<SocketAddr>` から見る選び方。無ければ厳格なまま）、`TAURI_IPC_CONNECT_SRC`（`ipc:`・`http://ipc.localhost`）、`CONTENT_SECURITY_POLICY` を公開し、`SecurityHeaders::content_security_policy()` で広げた後の値をそのまま取れるようにした（窓の CSP と比べるテストで、文字列の置き換えが要らない）。
  - 安全性: 普通のブラウザが広げた CSP を受け取っても、`ipc:` は扱えない scheme なので何も起きず、`http://ipc.localhost` は閲覧者自身のループバックの 80 番（http）と 443 番（https。CSP では http の source が https にも一致し、省略した port は接続先 scheme の既定 port に一致する）を指すだけ（外部への持ち出し先にはならない）。それでも LAN のブラウザは厳格なままにするため、`request_from_loopback_peer` で選ぶのを推奨する。リクエストのヘッダー・クエリ・`Host` は相手が決められるので選ぶ材料にしない。詳しくは `security_headers.rs` 冒頭の doc と spec §11.2。
  - admin-template: 窓の CSP（`src-tauri/tauri.conf.json`）を、上の API で作った「応答の CSP ＋ Tauri IPC」と文字列で照合するテスト `core/tests/tauri_window_csp.rs` を足した（`verify-architecture.mjs` rule 12 のディレクティブ単位の検査はそのまま）。admin-template 自身のサーバーの組み立ては変えていない（窓は Tauri のアセットを表示し、HTTP の画面へは移らないため）。
  - 派生アプリへの影響: 経路 A は不要（既定は同じ）。自分のデスクトップシェルが自分の HTTP の画面を開くアプリ（banto-industrial の banto-hub など）は、`with_security_headers(app)` を `with_security_headers_using(app, SecurityHeaders::new().extra_connect_src(TAURI_IPC_CONNECT_SRC)?.extra_connect_src_when(request_from_loopback_peer))` に替える。窓の CSP を比べるテストは、`connect-src 'self'` の置き換えをやめて `content_security_policy()` を使える。注意: 同じホストのリバースプロキシ（ADR-0003 の TLS 終端など）がループバック経由でこのサーバーへつなぐ構成では、すべての要求の接続元がループバックになるので、`request_from_loopback_peer` は LAN のブラウザへの応答も広げてしまう（LAN の閲覧者の画面に注入されたスクリプトから、その閲覧者自身の端末の 80 番（http）と 443 番（https。理由は上と同じ）に届くようになる）。その構成では広げる設定を入れない（シェルは postMessage で動き、残るのは CSP の違反の報告だけ）か、プロキシがループバック以外のアドレスからつなぐようにする。`X-Forwarded-For` などの転送ヘッダーで選ぶのも、プロキシが上書きしない限り相手が決められるので不可。経路 B は、admin-template の CSP の照合テストを写すなら `core/tests/tauri_window_csp.rs` をコピーする。経路 C は変更なし（DB・設定の変更は無い）。

- feat(admin-core, admin-template)!: **破壊的変更（v5.0.0 で出す）** `SnapshotListResource` の失敗を、種類（コード）で見分けられ、文言を差し替えられ、トーストを止められ、全ブロック分を見られる形にした（#342、[ADR-0015 の追記](docs/adr/0015-snapshot-list-resource.md)）。オーナー決定（2026-10-06）により後方互換は保たず、互換用の別名は残さない。`WindowedListResource` は変えていない（同じ形にそろえるのは別 Issue。既定の英語の文言は `blockFetch.ts` で共有した）。
  - 削除: `SnapshotListResource` の `error`（最新の失敗 1 件）と `failedBlocks`、定数 `SNAPSHOT_BOUNDARY_MISMATCH_MESSAGE`。
  - 追加（状態）: `failures: readonly SnapshotListFailure[]`。ブロック順・ブロックごとに 1 件で、`{ block, kind: 'error', code, error }` か `{ block, kind: 'expired' }`。消える条件は従来の `failedBlocks` と同じ（そのブロックの取得の成功、`setParams()`、縮んだ件数の外）。`expired`（今の世代が止まっている）は残した。
  - 追加（型・値）: `SnapshotListFailureCode`（`'request'`・`'timeout'`・`'boundaryMismatch'`・`'malformed'`）、`SnapshotListError`（`ProviderError` の派生、`code` を持つ）と `isSnapshotListError`、`SnapshotListFailure`・`SnapshotListErrorFailure`・`SnapshotListExpiredFailure`、`SnapshotListMessages` と `defaultSnapshotListMessages`。
  - 追加（オプション）: `messages`（`timeout(ms)`・`boundaryMismatch()`・`malformed()`。リソースが自分で作る失敗の文言。関数で受け取り、既定は今の英語の文言。関数が投げたら既定の文言）、`notify`（`true` が既定、`false`、または `SnapshotListErrorFailure` を受ける述語。投げた述語は `false` 扱い。失効は従来どおり通知しない）。
  - 挙動の変更: 取得関数が投げた `ProviderError` は同じオブジェクトのまま `failures` に入る（`code: 'request'`。アプリの派生クラスの情報が残る）。`ProviderError` でない値は、これまでの `ProviderError` の代わりに `SnapshotListError('request')` に包む（`message` は従来どおり `String(thrown)`、投げた値は `cause`）。期限切れ・境界の食い違い・応答の形の不正は `SnapshotListError`（`code` 付き）になる（既定の `message` は従来と同じ）。取得関数が投げた `SnapshotListError` は自分の `code` のまま入る。
  - admin-template: 監査ログ画面は `messages` に Paraglide の文言（新しいキー `audit.loadTimeout`・`audit.boundaryMismatch`・`audit.malformedResult`、ja/en）を渡し、失敗の表示を `failures` の最も前のブロックの `'error'` から出す（以前は英語の固定文がそのまま出ていた）。
  - 派生アプリへの影響: 経路 A は `failedBlocks`・`error`・`SNAPSHOT_BOUNDARY_MISMATCH_MESSAGE` を使っている箇所がコンパイルエラーになるので、`failures`・`code`・`messages` に置き換える（文言のための期限の二重掛けや文字列比較は要らなくなる）。経路 B は監査ログ画面（`src/routes/(app)/audit-log/+page.svelte`）と `messages/{ja,en}.json` の 3 キーを写す。経路 C は変更なし（DB・設定の変更は無い）。

- fix(admin-template): `BASE_PATH`（Pages のデモ）を付けたビルドでも、サイドバーの選択表示・ページ見出し・ナビのバッジが合うようにする（#332）。base を含まない表のパス（`/dashboard`）と base 込みの `page.url.pathname`（`/banto/dashboard`）を直接比べていたため、デモでは一致しなかった。比較を `isPathActive(path, pathname)`（新設 `src/lib/appPath.ts`、`navigation.ts` が再エクスポート）に一本化し、表のパスを `resolveAppPath()` で base 込みにしてから比べる（公開ビューアのガード・設定カテゴリの選択も同じ関数に寄せた）。base が空なら従来と同じ挙動。派生アプリへの影響: 経路 A は不要。経路 B は `navigation.ts` / `Sidebar.svelte` / `navBadges.svelte.ts` をコピーしているなら、新設の `appPath.ts` も一緒にコピーする（`base` を使わない派生アプリでは挙動は変わらない）。
- docs(fixture): 外部利用 fixture の `pnpm check` は、ルートで `pnpm install` 済みでないと `playwright.config.ts` の `@playwright/test` を解決できず失敗する（CI は先にルートを入れるので通る）。前提を docs/upgrading.md 8.3 と fixture の tsconfig.json に明記した。fixture に `@playwright/test` は足さない（2 つ入ると Playwright が二重読み込みで落ちるため）。
- docs(layout): 設計文書 8 本を `docs/` 直下から `docs/design/` へ移動した（#312 の design/ への移動。ファイル名は不変なので `attachments-plan §3.7` のようなラベル参照はそのまま有効）。コード・scripts・CI・docs 内の参照は同じ PR で新パスに更新済み。ただしリリース済みの migration（`apps/admin-template/core/migrations-sqlite/0006_attachments.sql` と `migrations-postgres/0006_attachments.sql`）のコメントは旧パス `docs/attachments-plan.md` のまま残す。SQLx は migration 本文をコメント込みで checksum して DB に記録するため、コメント 1 行の書き換えでも v4.0.0 以前に作った DB が `VersionMismatch(6)` で起動しなくなる。旧パスの残存検索ではこの 2 ファイルを既知の例外として扱う（リリース済み migration の書き換えは新設の `pnpm verify:migrations` が CI で検出する）。過去の節に書かれた旧パスは書き換えない。GitHub 上の旧 blob リンクは追従しない（スタブは置かない）。`.prettierignore` に `docs/design/*.md` を追加（移動前と同じく整形対象外）。旧 → 新の対応表:

  | 旧パス                              | 新パス                                     |
  | ----------------------------------- | ------------------------------------------ |
  | `docs/attachments-plan.md`          | `docs/design/attachments-plan.md`          |
  | `docs/display-preset-plan.md`       | `docs/design/display-preset-plan.md`       |
  | `docs/report-plan.md`               | `docs/design/report-plan.md`               |
  | `docs/scaffold-presets-plan.md`     | `docs/design/scaffold-presets-plan.md`     |
  | `docs/session-controller-design.md` | `docs/design/session-controller-design.md` |
  | `docs/viewer-public-plan.md`        | `docs/design/viewer-public-plan.md`        |
  | `docs/visual-refresh-design.md`     | `docs/design/visual-refresh-design.md`     |
  | `docs/visual-refresh-plan.md`       | `docs/design/visual-refresh-plan.md`       |

- docs(layout): レビュー・調査記録 4 本を `docs/` 直下から `docs/reviews/` へ移動した（#312 の reviews/ への移動。ファイル名は不変なので `M-review 2026-08 §2.1`・`CR-N`・`AD-N`・`choiapp-feedback-2026-09 §3.2` のようなラベル参照はそのまま有効）。コード・scripts・CI・docs 内の参照は同じ PR で新パスに更新済み。過去の節に書かれた旧パスは書き換えない。GitHub 上の旧 blob リンクは追従しない（スタブは置かない）。`.prettierignore` に `docs/reviews/*.md` を追加（移動前と同じく整形対象外）。旧 → 新の対応表:

  | 旧パス                                   | 新パス                                           |
  | ---------------------------------------- | ------------------------------------------------ |
  | `docs/choiapp-feedback-2026-09.md`       | `docs/reviews/choiapp-feedback-2026-09.md`       |
  | `docs/feature-review-2026-08.md`         | `docs/reviews/feature-review-2026-08.md`         |
  | `docs/maintainability-review-2026-07.md` | `docs/reviews/maintainability-review-2026-07.md` |
  | `docs/maintenance-review-2026-08.md`     | `docs/reviews/maintenance-review-2026-08.md`     |

## [4.0.0] - 2026-10-05

**v4.0.0 — SvelteKit 3（`@sveltejs/kit` 3・`@sveltejs/adapter-static` 4）と TypeScript 6（`^6.0.0`）への移行（#325）、配線①のナビゲーション待ちの修正（#326）、docs の誤った spec 参照の修正（#312 PR-B）。版の種類: major（破壊的変更。`@banto/*` の中身は変わらないが、peer の前提が SvelteKit 3・TypeScript 6 に変わる）。
派生アプリへの影響: 経路 A は依存の範囲（`@sveltejs/kit` ^3・`@sveltejs/adapter-static` ^4・`typescript` ^6.0.0）を合わせる。経路 B はコピーしたテンプレートを SvelteKit 3 の形に移す作業が要る（`npx sv migrate sveltekit-3 --tasks all --confirm` の後に写すもの、見直すものがある。下の「消費側への注意」と docs/upgrading.md の例 4）。経路 C は変更なし。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                          |
| -------------------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v3.0.1` → `v4.0.0`（npm と Rust を同じタグに）。`@banto/*` の中身は変わらない（theme の `./css` の型の追加を除く）が、peer の前提が変わる: `@sveltejs/kit` ^3・`@sveltejs/adapter-static` ^4・`typescript` ^6.0.0（7 は kit 3 の対象外）。Rust（`banto-*`）は版数のみ                                                                                                        |
| B. コピーしたテンプレート        | あり | `vite.config.ts`（`svelte.config.js` を廃止して設定を移す）・`tsconfig.json`・`package.json` の `imports`（`#lib`。拡張子必須）・`navigation.ts` の `AppPath` / `resolveAppPath`・`(app)/+layout.ts` の閲覧公開のガード。自動移行の `resolve('')`・`.slice(1)` を見直す。#326 の `navigationSettled.svelte.ts` と配線①。`@banto/theme/css` の `declare module` はもう要らない |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                                                                                                                                                                                                       |

### 消費側への注意

- 経路 A・B とも SvelteKit 3 への移行が前提になる。手順は [docs/upgrading.md](docs/upgrading.md) の「例 4（v3.0.x → v4.0.0）」（経路 A/B/C、`sv migrate sveltekit-3` の後に写すもの、自動移行の `resolve('')`・`.slice(1)` の見直し）に従う。
- SvelteKit 2 に留まる派生アプリは v3.0.x のままにする（v4.0.0 の `@banto/*` は kit 3 を前提にする）。#326 の修正だけが欲しい場合は、経路 B の `navigationSettled.svelte.ts` と配線①の写しを v3.0.1 のまま取り込める（詳細は「修正」の #326 の項）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `4df169c`、`workflow_dispatch`）: [run 37272937503](https://github.com/tyaro/banto/actions/runs/37272937503)（success）。
  - タグの push（`v4.0.0`）: [run 37273113295](https://github.com/tyaro/banto/actions/runs/37273113295)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 3.0.0                          |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | TypeScript         | 6.0.3                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte・TypeScript は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`（runner に入っていた 1.98.1 から更新された後の版）。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### その他

- docs: コード内のコメントにある誤った `spec §3.x` 参照（実体は `attachments-plan` / `report-plan` の節）を
  `attachments-plan §N` / `report-plan §N` に修正した（Rust・TS・Svelte・CSS・e2e のコメントのみ、動作変更なし、#312 PR-B）
- docs: SvelteKit 3 の形に合わせた（#325 PR3）。conventions §5 の機械検査の対象を `#lib`（旧 `$lib`）に、§13 の例を `#lib/paraglide/messages.js` にし、現役の docs・README・コード内のコメントの `$lib` を `#lib` にした（`docs/history/` と ADR・設計記録の当時の記述は凍結のまま）。`docs/architecture-flows.md` の再 load を `refreshAll()` に。`docs/upgrading.md` に v3 → v4 の移行手順（例 4。経路 A/B/C、`sv migrate sveltekit-3` の後に写すもの、自動移行の `resolve('')`・`.slice(1)` の見直し）と、確認する組み合わせに SvelteKit `^3.0`・TypeScript `^6.0` を足した

### 変更

- feat(admin-template)!: **破壊的変更** テンプレートを SvelteKit 3（`@sveltejs/kit` 3.0・`@sveltejs/adapter-static` 4.0）と TypeScript 6（`^6.0.0` に固定。7 は kit 3 の対象外）に上げた（#325 PR1）。`svelte.config.js` を廃止して設定を `vite.config.ts` の `sveltekit({...})` に移し、`$lib` を `#lib`（package.json の `imports`。拡張子が必須）に、`base` を `resolve()` に置き換えた。ナビ・設定カテゴリの表の `path` は `AppPath`（`` `/${Path}` ``）で型付けし、URL にするときは `resolveAppPath()`（`src/lib/navigation.ts`）を通す。自動移行（`sv migrate sveltekit-3`）が閲覧公開のガード（`(app)/+layout.ts`）を `resolve('')`（kit 3 では `base + '/'`）で書き換え、全画面が最初の項目へ戻される（その項目自身でリダイレクトのループ）不具合は直し、単体（`guard.test.ts`）と E2E（public-viewer）で押さえた。非推奨の `invalidateAll`・`error(status, { message })` は #325 PR3 で置き換えた（下の項）。
  - 派生アプリへの影響: **経路 A** の `@banto/*`・`banto-*` は、この項では中身の変更なし（packages の devDependency の `typescript` だけ。theme の型の追加は下の #325 PR3 の項）。**経路 B** はコピーしたテンプレートを kit 3 の形に移す: `npx sv migrate sveltekit-3 --tasks all` を流したうえで、この版の `vite.config.ts`・`tsconfig.json`・`package.json` の `imports`・`navigation.ts` の `AppPath` / `resolveAppPath`・`(app)/+layout.ts` の閲覧公開のガードを写す。自動移行が入れる `resolve('')` や ``resolve(`${path}`.slice(1))`` は必ず見直す。TS 6 は副作用 import を検査するが、`@banto/theme/css` の型は theme が持つようになった（下の #325 PR3 の項）ので、TS から `import '@banto/theme/css'` していても宣言は要らない（v3.x に合わせて自前で置いた `declare module '@banto/theme/css'` は外してよい）。経路 C（DB・設定）は変更なし。
- feat(theme): `@banto/theme/css` の型を theme 自身に持たせた（#325 PR3）。`./css` の export に `types` 条件（`src/css/banto.css.d.ts`、`export {};` だけの空のモジュール）を先頭で足し、`default` は従来どおり CSS。TypeScript 6 の副作用 import の検査（`noUncheckedSideEffectImports`）に対して、利用する側が `declare module` を足さずに `import '@banto/theme/css'` できる。架空の default export やクラス名の型は作らない（実行時の挙動は変えない）。型の解決は `moduleResolution: "bundler"`（kit 3 の `$app/tsconfig` の既定）が前提。外部利用 fixture の `src/ambient.d.ts` は外した（既定状態の fixture は v4.0.0 のタグ後に ref を上げるまでローカルの check が通らない。docs/publishing.md）。
  - 派生アプリへの影響: **経路 A**（theme をタグで上げるだけ。自前の `declare module '@banto/theme/css'` は残っていても害はなく、外してよい）。
- refactor(admin-template): kit 3 で非推奨になった API を置き換えた（#325 PR3）。`$app/navigation` の `invalidateAll()` → `refreshAll()`（`routes/+layout.svelte` の起動待ちのやり直し、`routes/+error.svelte` の「再試行」、`(app)/+layout.svelte` の配線①、`settings/SecuritySection.svelte` の認証設定の保存後）、`error(status, { message, …})` → `error(status, message, { … })`（`#lib/banto/startupGate.ts`・`(app)/+layout.ts`）。kit 3.0 の `refreshAll()` は `invalidateAll()` と同じ `_invalidate()` を通り、違いは `page.state` を消さないことだけ（テンプレートは shallow routing を使わない）。`error()` が投げる本体（`{ status, message, startupPending? }`）も同じ。#326 の `isNavigationSettled()` と #321 の起動待ちのやり直しの条件はそのまま。`@banto/admin-core` の同名の `invalidateAll()`（一覧の再取得の通知）は SvelteKit の API ではないので変えていない。
  - 派生アプリへの影響: **経路 B のみ**。コピーしたテンプレートで同じ置き換えをする（`invalidateAll` は import と呼び出しの名前を変えるだけ。shallow routing の `page.state` を使っている派生アプリは、`refreshAll()` では消えなくなる点だけ確かめる）。
- ci: SvelteKit 3 への移行に合わせた（#325 PR3）。`external-consumer.yml` の PR の paths から廃止した `apps/admin-template/svelte.config.js` を外し（`vite.config.ts` は既に対象）、`deploy-demo.yml` のコメントの `svelte.config.js` を `vite.config.ts` に。`ci.yml` の audit ジョブにあった cookie 0.6.0（GHSA-pxg6-pf52-xh8x、#282）の据え置きの記録を外した: kit 3 で cookie 2.0.1 になり、`pnpm audit`（全依存）は 0 件（2026-10-05 確認）

### 修正

- fix(scripts): scaffold の削除パターン・display の置き換えを SvelteKit 3 の書き方（`#lib`、`.ts` の import は `.js` 付き、`resolve()`）に合わせ、削除パターンが見つからないときに黙って「適用済み」にせず失敗するようにした（初回の適用のみ。工程の印が既に消えている再実行は従来どおり冪等。#325 PR2）。経路 B（scaffold を再実行する派生のみ）。
- fix(admin-template): ナビゲーションの途中でセッションの世代が変わると（別のタブでのログイン・Remember me の切り替え、バックグラウンドで確定した失効など）、移動が失われ、その後の未保存の変更の確認が効かなくなる問題を修正（#326、#321 の続き）。`(app)/+layout.svelte` の配線①（世代が変わったら `invalidateAll()` で確定し直す）がナビゲーションの途中に当たると、SvelteKit 2.70 はそのナビゲーションを途中で終わらせ（URL は元の画面のまま）、内部の「ナビゲーション中」の印を残すため、次のナビゲーションで `beforeNavigate` が呼ばれなかった。配線①は、ナビゲーションが終わるまで（最初のナビゲーションの `afterNavigate` の後、かつ `navigating.to === null`）やり直しを待つ。この判定は新しい `src/lib/banto/navigationSettled.svelte.ts` にまとめ、#321 のルートのレイアウトのやり直しと共有する。世代が変わったら確定し直す本来の動き・ログアウト中（`isLeavingForLogin()`）の抑止は従来どおり。SvelteKit 側の同じ現象は [sveltejs/kit#17114](https://github.com/sveltejs/kit/issues/17114)（3 系の開発版で修正。2.70 には入っていない）。E2E: smoke `13j`（項目の画面から一覧への移動を止めている間に別のタブでログインし直す → 移動が完了し、未保存の確認が出る）。単体: `src/lib/banto/navigationSettled.test.ts`。
  - 派生アプリへの影響: **経路 B のみ**（A の `@banto/*`・`banto-*` と C の DB・設定は変更なし）。配線①をコピーしている派生アプリ（banto-industrial など）は、この修正の入った版の admin-template から次を写す: `src/lib/banto/navigationSettled.svelte.ts`（新規）、`src/routes/+layout.svelte`（`trackFirstNavigation()` の呼び出しと、起動待ちのやり直しの条件を `isNavigationSettled()` に）、`src/routes/(app)/+layout.svelte`（配線①の `$effect` に `if (!isNavigationSettled()) return;`）。#321 を取り込んでいない派生アプリも、ルートのレイアウトで `trackFirstNavigation()` を 1 回呼ぶ（配線①の判定に最初のナビゲーションの終わりが要るため）。

## [3.0.1] - 2026-10-05

**v3.0.1 — 保護画面を直接開いたときのスプラッシュと再接続の修正（#321）と依存の更新。版の種類: patch（後方互換の修正のみ。公開 API の追加・削除・改名は無い）。
派生アプリへの影響: 経路 A はタグの更新だけで済む。保護ルートのガードで `await bantoReady` している派生アプリは、コピーしたテンプレートの 5 ファイルの取り込みが要る（経路 B）。DB・設定の変更は無い。**

| 経路                             | 影響 | 内容                                                                                                                                                                                           |
| -------------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v3.0.0` → `v3.0.1`（npm と Rust を同じタグに）。版数のみ（API 変更なし）。tauri 2.12.1（#318）など依存の更新は workspace 内で完結する                                                         |
| B. コピーしたテンプレート        | あり | #321: `src/lib/banto/startupGate.ts`（新規）・`setup.ts`・`app.d.ts`・`routes/+layout.svelte`・`routes/(app)/+layout.ts`。保護ルートの子の load は `await parent()` してから provider に触れる |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                                                        |

### 消費側への注意

- 経路 A はタグを上げるだけでよい。経路 B は、保護ルートのガードで `await bantoReady` している派生アプリだけが対象（詳細は「修正」の #321 の項）。取り込まなくても動くが、サーバーに届かない間に保護画面を直接開くと真っ白のままになる従来の挙動が残る。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `7eea5bc`、`workflow_dispatch`）: [run 37245443236](https://github.com/tyaro/banto/actions/runs/37245443236)（success）。
  - タグの push（`v3.0.1`）: [run 37245561619](https://github.com/tyaro/banto/actions/runs/37245561619)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 2.70.3                         |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### その他

- **chore(security)（依存監査・JavaScript 側）**: lockfile の変更なし（依存追加・overrides なし）。2026-10-04 時点の `pnpm audit` は low 1 件（cookie 0.6.0、GHSA-pxg6-pf52-xh8x）のみ、`pnpm audit --prod` は 0 件、informational は 0 件。issue 時点の high 2 / moderate 1（brace-expansion 5.0.9）は main で既に 5.0.12 に更新済み（9cb0f5d）。残る cookie は開発依存（@sveltejs/kit 2.70.3 の `cookie ^0.6.0`。adapter-static の配布物に含まれる経路は確認していない）で、0.7.0 以降へは @sveltejs/kit 3.0.0（`cookie ^2.0.1`、typescript ^6 を peer に要求）への移行が必要なため据え置き。根拠と再検討条件は `.github/workflows/ci.yml` の audit ジョブのコメントに記録。dependabot #320（npm-minor-patch 8 件）は @sveltejs/kit・cookie を含まないため、この件とは重複せず、解消にも寄与しない（#282）。
- docs: 文書整理の第 1 弾（#312 PR-A）。`.cargo/audit.toml`・`.gitattributes`・`.githooks/pre-commit` と
  `docs/history/improvements.md` に残っていた旧パス・壊れた相対リンクを修正し、industrial-plan・maintenance-review
  の状態行を実態に合わせ、AGENTS（ja/en）に文書の寿命ルール、roadmap §7 に状態行更新の 1 行を追加。

- chore(deps): 依存の更新。tauri 2.12.1（#318、cargo minor-patch）、taiki-e/install-action（#319）、npm の minor-patch 8 件（#320）。

### 修正

- fix(admin-template): ログインが必要な画面（`(app)` の配下）を直接開いたとき、サーバーに届かない間は真っ白のままで再接続もできなかった問題を修正（#321、#286 の続き）。ガードの `load` が `await bantoReady` で起動判定を待ち、初回の load が終わらないため SvelteKit がルートのレイアウト（スプラッシュ）も描かなかった。ガードは起動判定を待たず、終わっていなければ provider にもセッションにも触れる前に起動待ちの印付きの 503（`startupGate.ts` の `deferUntilStarted`、`App.Error.startupPending`）を投げる。子の load はすべて `await parent()` なので、保護画面の load とコンポーネントは起動判定とセッションの確定より前に動かない。ルートのレイアウトはこの印のあいだエラー画面ではなくスプラッシュ（「起動中…」→「サーバーに接続できません」＋再接続）を出し、起動判定が終わり、その印を出したナビゲーションが終わってから `invalidateAll()` でガードをやり直す（同じ URL が開く。ナビゲーションの途中でやり直すと SvelteKit 2.70 の `beforeNavigate` が以後呼ばれなくなり、未保存の変更の確認が効かなくなるため）。demo への誤判定（#286）・Tauri・demo ビルド・閲覧公開の grant・セッション確認の 503 の再試行は従来どおり。E2E: smoke `13a2`・public-viewer `2a`（`/api` を止めて保護画面を直接開く → 再接続 → その画面に入る）。
  - 派生アプリへの影響: **経路 B のみ**（A の `@banto/*`・`banto-*` と C の DB・設定は変更なし。`resolveStartupTarget`/`startupState` の API も変えていない）。保護ルートのガードで `await bantoReady` している派生アプリは、この修正の入った版（v3.0.0 の次）の admin-template から次を写す: `src/lib/banto/startupGate.ts`（新規）、`src/lib/banto/setup.ts`（`isBantoReady()`）、`src/app.d.ts`（`App.Error.startupPending`）、`src/routes/+layout.svelte`（スプラッシュの継続とやり直し）、`src/routes/(app)/+layout.ts`（`await bantoReady` を `deferUntilStarted(isBantoReady(), …)` に）。保護ルートの子の load は `await parent()` してから provider・セッションに触れること（テンプレートはすべてそうなっている）。単体テストは `src/lib/banto/startupGate.test.ts`・`src/routes/(app)/guard.test.ts`。

## [3.0.0] - 2026-10-04

**v3.0.0 — 資格情報なしのセッション発行を grant に一本化（ADR-0017）。版の種類: major（破壊的変更。閲覧公開専用の API・URL・フィールドと `SessionController.adopt()`/`end()` を削除し、互換用のラッパ・エイリアスは残さない）。
派生アプリへの影響: 経路 A（`@banto/admin-core`・`banto-server`・`banto-admin-services`）の追従と、それを呼ぶ経路 B（コピーした `rest.rs`・保護レイアウト・ログイン画面・e2e）の書き換えがセット。A だけ上げると型エラーになる。DB の移行は無い。**

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                  |
| -------------------------------- | ---- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v2.1.1` → `v3.0.0`（npm と Rust を同じタグに）。`banto-server`（grant の型・ルーター・`AuthState`/`AuthenticatedSession` の変更）、`banto-admin-services`（`delete_user` の引数・`has_admin`）、`@banto/admin-core`（`grantFallback`・`enterGrant`・`Identity.kind`、`adopt()`/`end()` の削除）。他は版数のみ                                                        |
| B. コピーしたテンプレート        | あり | `apps/admin-template/core/src/rest/mod.rs`（`GrantRegistry` の組み立てと `extra_auth_router` の新シグネチャ）、`src-tauri/src/lib.rs`（`revoke_grant_tokens`・`delete_user`）、`src/routes/(app)/+layout.ts`・`src/routes/login/+page.svelte`・`src/lib/session.svelte.ts`、`e2e/`、`scripts/verify-architecture.mjs`。手本は v3.0.0 の admin-template の同名ファイル |
| C. DB・設定・配布資産            | なし | マイグレーション・設定キーの追加は無い（`server.viewer_public` は従来どおり閲覧公開の条件として使う）                                                                                                                                                                                                                                                                 |

### A. 共通パッケージ・クレート — 削除した公開 API と移行先（ADR-0017「削除するもの」）

| 削除                                                                                    | 置き換え                                                                                                                                                                                        |
| --------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `POST /api/auth/public-viewer`                                                          | `POST /api/auth/grant/publicViewer`（`grant_router`。未登録の kind は 404、条件 false・peer 不可・世代不一致は 403）                                                                            |
| `GET /api/auth/status` の `viewerPublic`                                                | `grants: { publicViewer: bool, … }`（`GrantRegistry::availability(peer)`。status と発行で同じ判定）                                                                                             |
| `GET /api/auth/identity` の `publicViewer`                                              | `kind`（`"publicViewer"` / アプリの kind / `"account"`）                                                                                                                                        |
| `AuthenticatedSession.public_viewer: bool`                                              | `AuthenticatedSession.grant: Option<GrantKind>`                                                                                                                                                 |
| `AuthState::issue_public_viewer_token()` / `revoke_public_viewer_tokens()`              | `grant_generation(&kind)` → 判定 → `issue_grant_token(&GrantSpec, GrantGeneration) -> Option<String>` / `revoke_grant_tokens(&GrantKind) -> usize`（世代で直列化。「条件の保存 → revoke」の順） |
| `MAX_PUBLIC_VIEWER_SESSIONS`                                                            | `GrantSpec.max_sessions`（既定 `DEFAULT_GRANT_MAX_SESSIONS` = 256、kind ごとの FIFO）                                                                                                           |
| `extra_auth_router(users, auth, audit, allow_setup, settings, extras)`                  | `extra_auth_router(users, auth, audit, allow_setup, Arc<GrantRegistry>, extras)`（`grant_router` を内包。テンプレートは `GrantSpec::public_viewer(settings)` を登録）                           |
| `UsersService::delete_user(id, acting_user_id: i64)`                                    | `delete_user(id, acting_user_id: Option<i64>)`（`None` は検証済み grant セッションだけ。最後の admin 禁止は維持）。追加: `UsersService::has_admin()`                                            |
| `publicViewerFallback(controller, provider, ticket)` / `DEFAULT_PUBLIC_VIEWER_RETRIES`  | `grantFallback(controller, provider, ticket, { kind: 'publicViewer', available?, maxRetries? })` / `DEFAULT_GRANT_RETRIES`                                                                      |
| `AuthProvider.enterPublicViewer(options?)` / `status().viewerPublic`                    | `enterGrant(kind, options?)` / `status().grants`（HTTP provider は無ければ `{}`）                                                                                                               |
| `Identity.publicViewer` / TS `PUBLIC_VIEWER_ID`                                         | `Identity.kind`（発行元の印。`kindOfResolvedAuth` は `identity.kind` を最優先）                                                                                                                 |
| `sessionOwnerKey` の `public-viewer` と adopt の `${kind}:${id}`                        | grant kind 単独のキー（`publicViewer`・`commissioning`。保存状態の owner が 1 回変わる）                                                                                                        |
| `SessionController.adopt()` / `end()`、epoch だけの `SessionTicket`、「adopt 中」の分岐 | `grantFallback` + provider の答え（S-42 の経路）。`ticket()` は常に `{ epoch, revision }`                                                                                                       |
| `verify-architecture` rule 8 `REST_ONLY` の `POST /api/auth/public-viewer`              | `POST /api/auth/grant/{kind}`                                                                                                                                                                   |

- 追加（Rust、`banto-server`）: `grant` モジュール — `GrantKind`（`[A-Za-z][A-Za-z0-9_-]{0,31}`、`account`/`local` は予約語）・`GrantSpec`（固定 identity・要求ごとの条件・`max_sessions`・`policy`・`require_loopback_peer`）・`GrantRegistry`（登録時に予約語・重複・`max_sessions == 0` を拒否、`availability(peer)`）・`grant_router`・`GrantGeneration`・`is_loopback_peer`。grant セッションはアカウント照合（ADR-0014）を飛ばし、`change-password` を拒否し、SSE の再検証は `revoke_grant_tokens` の後の次の再検証でストリームを閉じる。peer 不明は拒否（status では `false`、発行では 403）。IPv4 射影 IPv6 の loopback も loopback に数える。
- 追加（TS、`@banto/admin-core`）: `grantFallback`・`DEFAULT_GRANT_RETRIES`・`GrantFallbackOptions`・`GrantStatus`、`AuthProvider.enterGrant`。
- 競合テスト（ADR の必須項目）: `auth.rs` の `an_issuance_parked_before_the_insert_loses_to_a_revocation_that_completed_meanwhile`（閲覧公開・任意 kind）、`grant.rs` の `an_issuance_parked_between_the_judgment_and_the_insert_loses_to_a_revocation`（実ルート）。
- 派生アプリの移行手順: [docs/upgrading.md 例 3](docs/upgrading.md#例-3-v21x--v300grant-への一本化a-と-b-がセット破壊的変更)（経路 A/B/C の組み立て）、[ADR-0017「v3.0.0 への移行手順」](docs/adr/0017-credential-less-grant.md)（banto-hub・chronogazer の書き換え箇所）。試運転を grant にする派生アプリは `require_loopback_peer: true`・小さい `max_sessions` を既定にし、同一ホストのリバースプロキシ配下の運用条件（ADR-0017 §6 の 2 点）を導入手順に書く。

### 消費側への注意

- A だけ上げると型エラーになる（削除した API を B のコピーが呼ぶ）。A と B を同じ作業で終え、`docs/upgrading.md` の例 3 の順（A → B → 検証用 DB で起動 → 本番）で進める。DB の移行は無いので、戻すときは依存タグと B のコピーを戻せばよい。
- 閲覧公開（`publicViewer`）を使わない派生アプリも、`SessionController.adopt()`/`end()` を呼んでいれば追従が要る（`grantFallback` + provider の答えへ）。
- 保存状態の `owner` が 1 回変わる（`sessionOwnerKey` の形が変わるため）。初回起動で「別のユーザーでログインされました」が出ないかを確認する。

### セキュリティ（v3.0.0）

- あり。認証なしで通る要求が `POST /api/auth/grant/{kind}` の 1 本に縮み、派生アプリの独自の認証迂回を無くせる（ADR-0017）。影響する利用形態: LAN 公開・閲覧公開・派生アプリの試運転。修正は A（`banto-server`）と B（コピーした `rest.rs`）の両方。admin 相当の grant を `require_loopback_peer: false` で LAN bind に載せない（注意点 2）。リバースプロキシ配下では peer が常にプロキシなので、外部公開の前にロックダウンし、`/api/auth/grant/{kind}` をプロキシから外へ出さない（README「リバースプロキシでのTLS終端」）。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `f0dcece`、`workflow_dispatch`）: [run 37133897926](https://github.com/tyaro/banto/actions/runs/37133897926)（success）。
  - タグの push（`v3.0.0`）: [run 37134004905](https://github.com/tyaro/banto/actions/runs/37134004905)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 2.70.3                         |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### ドキュメント

- docs(adr): ADR-0017「資格情報なしのセッション発行は grant に一本化し、閲覧公開を 1 種類目・派生アプリの試運転を 2 種類目にする」を追加（2026-10-02 オーナー決定、2026-10-03 のレビュー #313 で細目を決定し、後方互換を捨てて **v3.0.0（major）** で一本化する形に改訂。実装は v3.0.0 の PR）。閲覧公開専用の API・URL・フィールド（`/api/auth/public-viewer`、`viewerPublic`、`identity.publicViewer`、`issue_public_viewer_token` など）と `SessionController.adopt()`/`end()` を v3.0.0 で削除し、移行手順を ADR に記載、session-controller-design.md §4.7・§6.2・I-13・I-21 と viewer-public-plan.md に注記。

## [2.1.1] - 2026-10-02

**v2.1.1 — 試運転セッションへの切り替えで誤通知が出る問題（#308）の修正。版の種類: patch（後方互換の修正のみ。公開 API の追加・削除・改名は無い）。
派生アプリへの影響: `@banto/admin-core` を取り込めば解消する。コピーしたテンプレートや DB・設定の変更は無い。**

| 経路                             | 影響 | 内容                                                                                                                                                   |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v2.1.0` → `v2.1.1`（npm と Rust を同じタグに）。`@banto/admin-core` のみ後方互換の修正（#308、`SessionController` の owner 変化の判定）。他は版数のみ |
| B. コピーしたテンプレート        | なし | 変更なし                                                                                                                                               |
| C. DB・設定・配布資産            | なし | 変更なし（DB のマイグレーション・設定キーの追加は無い）                                                                                                |

### 消費側への注意

- banto-hub など `adopt` で commissioning（試運転）を使う派生アプリは、経路 A（`@banto/admin-core` を v2.1.1 に）だけで取り込める。`ownerChange.ts` などコピー側の変更は不要。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `34e65bd`、`workflow_dispatch`）: [run 37005359727](https://github.com/tyaro/banto/actions/runs/37005359727)（success）。
  - タグの push（`v2.1.1`）: [run 37005850859](https://github.com/tyaro/banto/actions/runs/37005850859)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 2.70.3                         |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### 修正

- fix(admin-core): 試運転（`kind: 'commissioning'`、アプリが `adopt()` で確定する合成セッション）への切り替えで「別のユーザーでログインされました」が出ないようにした（#308、S-108。#291 の続き）。`SessionController` は owner の変化を比べる対象を `kind === 'account'` の active だけにした（v2.1.0 までは `publicViewer` と `local` だけを列挙して除外していた）。`account` 以外の active（`publicViewer`・`local`・`commissioning`・今後増える kind）は `pendingOwnerChange` を立てず、最後の具体的な owner も更新しない。`kind` を持たない provider の答えは従来どおり `account` として比べる。本物の別ユーザーへの切り替え（account A → account B）は従来どおり通知する。派生アプリ（banto-industrial の banto-hub など）への取り込み: 経路 A のみ（`@banto/admin-core` を新しいタグへ。`ownerChange.ts` などコピー側の変更は不要）。経路 B の変更は無い。DB・設定の移行なし。

## [2.1.0] - 2026-10-02

**v2.1.0 — レビュー起票分（#277〜#291）の修正とセキュリティ強化。版の種類: minor（後方互換の公開 API 追加 + 消費側に影響する挙動変更）。
派生アプリへの影響: 依存タグの更新だけでも取り込める修正が大半。ただし（1）バックアップの保存先が変わる（#280）、（2）静的ホスティングでデモを公開するアプリはビルド時の設定を推奨（#286）、（3）Excel 向け CSV は opt-in の指定を推奨（#281）。DB の移行は無い。**
公開 API の追加（`toCsv` の `formulaSafe`、`@banto/admin-core` の `invalidateAll`・`InvalidateReason`、`banto_server::bind`・`BoundServer`・`AuthState::revoke_public_viewer_tokens`、`banto_admin_services::settings::auth_server_combination_allowed`・`validate_server_config`・`users::bound_username_for_audit`）はすべて後方互換。
バックアップの保存先の変更（#280）は API の削除・改名を伴わない運用上の挙動変更なので、[publishing.md のバージョニング規約](docs/publishing.md#バージョニング規約)に今回明文化した「2.x 以降の運用上の変更」に従い、消費側の移行手順（下の「消費側への注意」）を明記した上で `minor` とする（旧ファイルは削除せず残るため、手動で移せば失われない）。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| -------------------------------- | ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v2.0.0` → `v2.1.0`（npm と Rust を同じタグに）。`@banto/admin-core`（`invalidateAll`・`InvalidateReason`・購読コールバックの `reason`、`kind: 'local'` を owner の変化の判定から除外）、`@banto/grid-svelte`（`toCsv` の `formulaSafe`）、`banto-server`（SSE 中の `stop()`、`bind`・`BoundServer`、`AuthState::revoke_public_viewer_tokens`）、`banto-admin-services`（初回セットアップ・ログインのスロットル・監査・バックアップ・設定の検証）、`banto-attachments`（サムネイル更新失敗）は後方互換の追加・修正。他は版数のみ |
| B. コピーしたテンプレート        | あり | 起動時の判定（`environment.ts`・`startup.ts`・`StartupSplash.svelte`・`+layout.svelte`、#286）、items 画面（CSV 出力・行単位の保存の直列化・詳細間の遷移、#281・#284・#290）、ナビのバッジ（`navBadges`、#289）、設定の LAN 適用（`serverAdmin.ts`・`ConnectivitySection.svelte`・`src-tauri` の `server_apply`、#287・#288・#294）、`src-tauri` のログイン失敗の監査（`login_body`、#278）。いずれも取り込まなくても動くが、取り込むと修正が入る（セキュリティ関連は推奨）                                                      |
| C. DB・設定・配布資産            | あり | DB のマイグレーションは無い（SQLite・PostgreSQL とも）。設定キーの追加は無い。**SQLite のバックアップ・リストア予約の保存先が変わる（#280。依存タグの更新で入り、旧配置のファイルは自動では引き継がれないので手動で移す）**。デモ配信のビルドは `VITE_BANTO_DEMO=1` を推奨（#286）。`src-tauri/Cargo.toml` にテスト用の dev-dependency（`sqlx`）が増えた（既にグラフ内）                                                                                                                                                         |

### 消費側への注意（必ず確認）

1. **バックアップの保存先が変わった（#280、経路 A・C。本体は `banto-admin-services` の `backup.rs` のみで、コピー側の本番コードの変更は無い）。** SQLite のバックアップ・適用前の安全バックアップ・リストア予約は、DB ファイルごとの
   `<DBの親フォルダ>/backups/<DBファイル名>/`（予約は同ディレクトリの `restore-pending.sqlite3`）へ分離した。**旧共有領域**（`backups/` 直下の `*.sqlite3`・
   親フォルダ直下の `restore-pending.sqlite3`）の既存バックアップ・予約は、所属 DB を判断できないため**一覧に出ず、取得できず、自動適用もされない**
   （削除もしない。起動時に stderr へ警告）。引き続き使うバックアップは新ディレクトリへ**手動で移す**こと。
   手順は [README「SQLite バックアップの保存先」](README.md)。暫定回避策として DB ごとに親フォルダを分ける運用も有効。PostgreSQL は従来どおりバックアップ非対応。
2. **静的ホスティング（GitHub Pages 等）でデモを公開する派生アプリは、ビルド時に `VITE_BANTO_DEMO=1` を設定することを推奨**（#286、経路 B）。
   未設定でも静的ホストの明確な 404 応答で従来どおり demo になる。一方、Tauri・LAN 配信のビルドでは、接続失敗を demo とみなさなくなった（「サーバーに接続できません」画面で再試行する）。
   本リポジトリの `deploy-demo.yml` は設定済み。
3. **Excel 向けの CSV を出力する派生アプリは `toCsv(..., { formulaSafe: true })` を推奨**（#281、経路 A・B。`formulaSafe` は A。items のエクスポートでの有効化は B で、admin-template では有効化済み）。
   既定の出力は不変。再インポート（`parseCsv`）では先頭の `'` が値に残る。Windows 11 + Microsoft 365 の Excel で、数式が評価されず文字列として開かれることを確認済み（#303）。Excel で開くと先頭の `'` はセルに表示されたまま残る。
4. **invalidate の購読コールバックに `(resource, reason)` が渡るようになった**（#289・#297、経路 A）。既存の引数なしコールバックは互換（そのまま動く）。
   ナビの未読バッジ・通知を `onInvalidate` で自作している場合は、`reason === 'resync'`（SSE 再接続後の再取得）を無視すること
   （実変更なしの再接続でバッジが増えるのを防ぐ）。admin-template の `navBadges.noteInvalidation` が手本。
5. **#291（ログイン不要モードの有効化・役割変更で「別のユーザーでログインされました」が出る）は `@banto/admin-core` を上げるだけで取り込める**（経路 A のみ。`ownerChange.ts` などコピー側の変更は不要、経路 B・C の変更は無い）。
6. **セキュリティ修正（#277・#278・#279・#280・#281・#283）は下の「セキュリティ」を参照。** #277・#279・#280・#283 は経路 A（`banto-*` を同じタグに。#280 は加えて C の手動移行）で入る。#278 は A に加え、`src-tauri` の `login_body`（失敗ログインの `actor_username` の切り詰め）が B。
   REST と Tauri の両方を持つアプリは、`src-tauri` の `login_body` のコピー側も確認すること。
7. **LAN 設定の適用**（#287・#288・#294、経路 A・B。#283 の SSE 中の停止は A のみ）: `banto_server::start` は互換のまま、`bind` / `BoundServer::serve` を足した。デスクトップの `server_apply` を自前で持つ派生アプリは、
   「新 listener の bind 成功 → 設定保存 → serve 開始」の順に取り込むこと（失敗時に保存値・実稼働・表示が食い違わない）。認証無効 + LAN 有効 + 閲覧公開の許可判定は
   `auth_server_combination_allowed` に一本化したので、独自に同じ判定を書いている場合はこれへ寄せる。
8. 経路 A の更新で依存の lockfile も更新するとよい（`devalue`・`brace-expansion` の修正版、`event-listener`・`spin`。#282・#295）。

### A. 共通パッケージ・クレート

- 対象:
  - `@banto/admin-core`: `invalidateAll()` と型 `InvalidateReason` を追加・export（#289）。購読コールバックが `(resource, reason)` を受ける（既存の引数なしは互換、#297）。
    `createSseEventProvider` の購読フックに `onReconnected` を追加（#289）。`SessionController` は `kind === 'local'` を owner の変化の判定から外す（#291）。
  - `@banto/grid-svelte`: `toCsv` に opt-in の `formulaSafe`（#281）。
  - `banto-server`: `bind` / `BoundServer` の追加（`start` は互換、#294）、`AuthState::revoke_public_viewer_tokens`、SSE 接続中でも完了する `RunningServer::stop()`（#283）、未認証ログアウトの監査抑止（#278）、ログインの同時検証の上限（#279）。
  - `banto-admin-services`: `settings::auth_server_combination_allowed`・`validate_server_config`（#288・#294）、`users::bound_username_for_audit`（#278）、初回セットアップの原子化（#277）、バックアップの保存先の分離（#280、挙動の変更）。
  - `banto-attachments`: サムネイルの `has_thumbnail` 更新失敗を補助処理の失敗として扱う（#285）。
  - 他の `@banto/*`（attachments・charts・dock-svelte・forms・report・scan-wedge・theme・tree-svelte）と `banto-core`・`banto-storage` は版数のみ。
- 更新: `v2.0.0` → `v2.1.0`（npm と Rust を同じタグに）。
- 追従: 型エラーになる変更は無い。追従が要るのは上の「消費側への注意」1（C の手動移行）・4・7。
- 依存を上げずに留まれるか: できる（`v2.0.0` に固定したままなら従来どおり動く。ただしセキュリティ修正は入らない）。

### B. コピーしたテンプレート

- 対象ファイル・ルート:
  - 起動: `apps/admin-template/src/lib/banto/environment.ts`（`probeBackend`・`isDemoBuild`）・`startup.ts`・`startupState.svelte.ts`・`setup.ts`、`src/lib/components/StartupSplash.svelte`、`src/routes/+layout.svelte`、`messages/{ja,en}.json`（`app.startup.*`）（#286）。
  - items: `src/routes/(app)/items/+page.svelte`・`ItemsClientGrid.svelte`・`ItemsServerGrid.svelte`・`rowSaveQueue.ts`・`[id]/+page.svelte`、`src/routes/(app)/+layout.svelte`（`{#key}` に params、#290）。
  - ナビのバッジ: `src/lib/navBadges.svelte.ts`（#289）。
  - 設定の LAN 適用: `src/lib/banto/serverAdmin.ts`・`src/routes/(app)/settings/ConnectivitySection.svelte`（#287）、`src-tauri/src/lib.rs`（`server_apply`・`start_embedded_server`・`login_body`、#278・#287・#288・#294。#277・#279・#280・#283・#285 の `src-tauri` 側はテストのみで本番コードの変更は無い）。
- 関連 PR: #299（#286）、#298（#284）、#303（#281）、#300（#290）、#297（#289）、#296（#291。テンプレートの変更なし）、#294（#287・#288。#283 は A のみ）、#292（#277）、#293（#278・#279）、#302（#280）、#301（#285）。
- 手で取り込む変更: 上の「消費側への注意」2・3・4・6（`login_body`）・7。
- 派生側の独自変更と衝突しやすい箇所: `src-tauri` の `login_body`・`server_apply`、起動時の demo 判定（`isEmbeddedServer` の独自利用）、`onInvalidate` で作ったバッジ。
- 取り込まなくても動くか: 動く（A だけ上げても動く。ただし B 側のセキュリティ関連（#278 の `src-tauri` の `login_body`・#281 の items の CSV）の修正は入らない）。
- 手本: admin-template の同名ファイル。

### C. DB・設定・配布資産

- マイグレーション: 不要（スキーマの変更は無い。SQLite・PostgreSQL とも）。
- 追加された設定キー: なし。
- 戻せる条件: DB に変更が無いので、依存タグとコピー部分を戻せば戻せる。ただし #280 の新構成で作成したバックアップは新ディレクトリにあるため、旧構成へ戻すと見えない。
- 設定キー・配布物: SQLite のバックアップ・リストア予約の保存先が変わる（#280）。デモ配信のビルドに `VITE_BANTO_DEMO=1` を設定（#286）。配布する `tauri.conf.json` の変更は版数のみ。
- 順序: A・B を先に完成 → 検証用 DB で起動（旧バックアップがある場合は stderr の警告を確認して手動で移す）→ 本番。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（画面が描画されること。静的デモを公開するアプリは `VITE_BANTO_DEMO=1` を付けたビルドで demo が出ること）。
2. バックアップ: 作成・一覧・取得・リストア予約が新ディレクトリで動くこと。旧配置のファイルが残っていれば移すこと。
3. Excel 向け CSV: 先頭が `=` `+` `-` `@` の文字列を含むデータで、出力の先頭に `'` が付くこと。
4. LAN 設定: 設定画面で LAN を有効・無効にし、失敗時に表示が実際の状態と一致すること。
5. Rust: `cargo check` / `cargo test`。

### セキュリティ

アプリ固有のコードには、既知の CVE を直接修正する変更はない。一方、依存関係では公開 advisory への更新を含む（`devalue` の GHSA-j22f-vq7h-c4qm / GHSA-mcm9-63f2-9j32 / GHSA-x5rw-q4pp-hg5g、`brace-expansion`、`event-listener` の RUSTSEC-2026-0221 等。#295・#282/#305。下の「依存の脆弱性」）。アプリ固有のコードでは、レビューで見つかった次の問題を修正した。LAN 公開・複数ユーザー・同じフォルダに複数 DB を置く運用のアプリは更新を推奨する。

- 初回セットアップの並行実行で複数の admin が作られる問題（#277。経路 A。`UsersService::setup_first_user` の空確認と INSERT を DB 側で原子化）。
- 未認証リクエストによる監査ログの増幅（#278。経路 A・B（`src-tauri` の `login_body`）。有効なセッションを終えない `POST /api/auth/logout` は記録しない、失敗ログインの `actor_username` は 32 文字で切り詰める）。
- 並行ログインが失敗確定前のスロットルを通過する問題（#279。経路 A。試行枠の事前予約と、IP 単位 4・全体 8 の同時検証数の上限）。
- 同じフォルダの複数 SQLite DB でバックアップ・リストア予約が共有され、他 DB のバックアップの閲覧や他 DB の次回起動での適用が起き得た問題（#280。経路 A・C。保存先を DB ごとに分離。**消費側への注意 1**）。
- Excel 向け CSV エクスポートの数式（CSV）インジェクション（#281。経路 A・B。`formulaSafe` は A、items のエクスポートでの有効化は B。**消費側への注意 3**）。
- SSE 接続が開いたままだと LAN サーバーの停止が終わらない問題（#283。可用性。経路 A）。
- 依存の脆弱性: `devalue` の high 3 件ほか・`brace-expansion`（#282・#295）、`event-listener`（RUSTSEC-2026-0221）・`spin`（yanked）（#282）。派生アプリは自分の lockfile でも更新するとよい。
- 推奨: A を上げ、B のうち #278（`login_body`）・#281（items の CSV）を取り込み、#280 は C の手動移行を行う。A だけ上げても、コピー済みのテンプレートの部分（B）の修正は入らない。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `463a097`、`workflow_dispatch`）: [run 36987799449](https://github.com/tyaro/banto/actions/runs/36987799449)（success）。
  - タグの push（`v2.1.0`）: [run 36989197884](https://github.com/tyaro/banto/actions/runs/36989197884)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 2.70.3                         |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### Fixed

- fix(auth): 初回セットアップ（`UsersService::setup_first_user`）の並行実行で複数の admin が作られる問題を修正（#277）。空確認と INSERT を DB 側で原子的にした（SQLite は条件付き単一 INSERT、PostgreSQL は `LOCK TABLE users IN SHARE ROW EXCLUSIVE MODE` + 条件付き INSERT）。負けた側は従来どおり「既に初期化されています」を返し、REST/Tauri とも成功監査・セッション発行は起きない。DB マイグレーション不要。
- fix(audit): 未認証リクエストによる監査ログの増幅を防止（#278）。有効なセッションを終えない `POST /api/auth/logout` は監査に記録しない。失敗ログインの `actor_username` は作成時の長さ上限（32 文字）まで切り詰め（末尾 `…`、REST・Tauri 共通）、上限超の username は DB を引かずダミー検証のみ行う。`banto_admin_services::users::bound_username_for_audit` を追加。
- fix(auth): 並行ログインが失敗確定前のスロットルを通過する問題を修正（#279）。verifier を await する前に試行枠を原子的に予約し、処理中の試行も失敗件数と同様にしきい値判定へ数える。IP 単位（4）・全体（8）の同時検証数上限を追加（超過は即時 `RateLimited`）。argon2 の検証は blocking プールで実行。
- fix(backup)（保存先の変更・消費側への注意）: 同一フォルダに複数の SQLite DB を置くと `backups/` と `restore-pending.sqlite3` が共有され、一方のバックアップが他方から一覧・取得でき、一方のリストア予約が他方の次回起動で適用され得た不具合を修正した（#280）。バックアップ・適用前の安全バックアップ・リストア予約を DB ファイルごとの `<親>/backups/<DBファイル名>/`（予約は `<親>/backups/<DBファイル名>/restore-pending.sqlite3`）へ分離し、作成・一覧・取得・予約・状態取得・取消・起動時適用の全てが `scope_dir` の1関数でディレクトリを解決する（REST / Tauri 共通。認可・denied・監査は不変）。**既存配置からの移行**: 旧共有領域（`backups/` 直下の `*.sqlite3`・親フォルダ直下の `restore-pending.sqlite3`）は所属 DB を判断できないため、一覧に出さず・取得させず・自動適用せず（削除もしない）、起動時に stderr へ警告する。必要なバックアップは新ディレクトリへ手動で移動すること（詳細は README「SQLite バックアップの保存先」）。暫定回避策は DB ごとに親フォルダを分けること。PostgreSQL は従来どおりバックアップ非対応。
- fix(security): items の Excel 向け CSV エクスポートで、利用者入力の文字列が数式として評価され得た問題（CSV インジェクション）に対処した（#281）。`@banto/grid-svelte` の `toCsv` に opt-in の `formulaSafe: true` を追加し、**文字列値**の先頭が `=` `+` `-` `@`・TAB・CR・LF・全角 `＝` `＋` `－` `＠` のとき先頭に `'` を付ける（数値・真偽値・null・ヘッダーは対象外）。既定の `toCsv` の出力は不変。items のエクスポート（REST / Tauri / demo 共通の `handleExport`。LAN ダウンロードと Tauri のフォルダ保存は同じ `csv` 文字列を使う）で有効化。注意: 再インポート（`parseCsv`）では先頭 `'` が値に残る。全ての CSV 利用方法に安全な方式ではなく Excel 系ソフト向けの緩和策。Windows 11 + Microsoft 365 の Excel で確認済み（既定出力は `HasFormula=True`、`formulaSafe` では `HasFormula=False`。#303 のコメント）。
- LAN サーバーのライフサイクル修正（#283 / #288 / #287）:
  - `banto-server`: SSE 接続が開いたままでも `RunningServer::stop()` が完了する（サーバ停止シグナルを SSE ストリームへ伝え、安全網として5秒で待ちを打ち切りタスクを中断）。公開 API の変更なし。
  - `banto-admin-services`: 認証無効/LAN 有効/閲覧公開の許可判定を `auth_server_combination_allowed` に一本化し、保存時（`set_server_config`/`set_auth_config`）と起動時で共有（閲覧公開ありの構成が再起動後も LAN 起動する）。`set_server_config` の4キー保存を1トランザクション化し、保存せず検証だけ行う `validate_server_config` を追加。
  - デスクトップ `server_apply`: 新サーバーの bind 成功を確認 → 設定保存 → serve 開始の順で適用し（保存完了までは新 listener がリクエストを受け付けない。`banto-server` に `bind` / `BoundServer::serve` を追加、`start` は互換）、失敗時は未保存のまま旧サーバーを復帰して失敗を監査（`settings_change` / `failed`）。閲覧公開を OFF にする適用の成功時は発行済みの公開閲覧トークンを失効（`AuthState::revoke_public_viewer_tokens`）。最終検証・保存・トークン失効は `auth_config_lock` の下で行い（ロック順は `state.server` → `auth_config_lock`）、認証設定の変更との並行実行で禁止組合せが成立しないようにした。設定画面は失敗後に実際の状態を再取得する（失敗が `[object Object]` と表示される問題の修正を含む、#287）。
- fix(startup): 起動時の一時的な API 接続失敗で実データ用画面が demo モードになる問題を修正（#286）。配信形態と通信状態を分離した: Tauri は従来どおり、意図したデモは `VITE_BANTO_DEMO=1` ビルド（GitHub Pages ワークフローで設定）または静的ホストの明確な 404 応答、実サーバー配信は Banto の応答で判定する。ネットワーク例外・timeout（`PROBE_TIMEOUT_MS`=5s）・Banto 形式でない 5xx（プロキシの HTML 503 等）は demo にせず、上限付き自動再試行（2 回）の後「サーバーに接続できません」画面（再接続ボタン）で待機し、復旧後は実データ provider で初期化する。`environment.ts` に `probeBackend` / `isDemoBuild`、`startup.ts`（純粋な解決ロジック）、`StartupSplash.svelte`、i18n キー `app.startup.*` を追加。派生アプリで Pages 等へ静的デモを公開する場合はビルド時に `VITE_BANTO_DEMO=1` を設定すること。
- fix(admin-core): 変更通知 SSE が切れて再接続した後、切断中に他端末が更新したデータが次の変更通知まで古いまま残る問題を修正（#289）。`createSseEventProvider` の購読フックに `onReconnected`（切断後の再接続成功ごとに1回。初回接続・401/トークン消失/再ログイン後の最初の接続・接続中にトークンが変わった場合は呼ばない）を追加し、`connectEvents` がこれを受けて購読中の全リソースを `resource_changed` と同じ経路で1回ずつ再取得（`invalidateAll()` を新設・export）。セッション終了（`none`）後は再取得しない。サーバー側の履歴再送はしない。`SnapshotListResource` は invalidate 購読を持たないため境界は変わらない。再同期は `invalidate(resource, 'resync')`（新型 `InvalidateReason`、既定 `'change'`、購読コールバックは `(resource, reason)` を受ける）で流し、アプリ層のナビ未読バッジ（`navBadges.noteInvalidation`）は `'resync'` を数えない（実変更なしの再接続でバッジが増えない）。派生アプリで `onInvalidate` を使いバッジ・通知を自作している場合は `reason === 'resync'` を無視すること。
- fix(admin-core): ログイン不要モード（`kind: 'local'` の合成セッション）の有効化・役割の変更で「別のユーザーでログインされました」が出ないようにした（#291、S-107）。`SessionController` は `kind === 'local'` の active を、公開閲覧（S-93）と同じく owner の変化の判定の対象外にし、最後の具体的な owner も更新しない。本物の別ユーザーへの切り替えは従来どおり通知する。派生アプリへの取り込み: 経路 A（`@banto/admin-core` を新しいタグへ。`ownerChange.ts` などコピー側の変更は不要）。経路 B の変更は無い。DB・設定の移行なし。
- fix(items): 商品詳細から別の商品詳細へクライアント遷移（`/items/2` → `/items/1` など同一ルート内の移動）すると、URL だけが切り替わり、フォーム・添付・保存先 ID が直前の商品のまま残り、誤った商品へ保存され得た不具合を修正した（#290）。SvelteKit は同一ルートの別パラメータ間でページコンポーネントを再利用する（`params` が更新されるだけ）ため、`(app)/+layout.svelte` の `{#key}` にルート params を含めて ID ごとにページを作り直す（旧 ID の load 応答は破棄され、未保存変更ガードも従来どおり働く）。回帰 e2e smoke 3f を追加。
- fix(items): 同じ行へ続けて貼り付け/inline 編集すると、後続の保存が古い行スナップショットから全列を送り、先行保存の列を巻き戻す問題を修正（#284）。保存を行 id ごとの直列キュー（`rowSaveQueue.ts`）に集約し、実際の送信直前に直前の確定値へ今回の変更列だけを合成する。失敗した保存は自分の呼び出し元にのみ伝わり、後続は確定値を基に続行する。client / server グリッド共通（ページ側ハンドラ）。
- fix(attachments): 画像添付の本体・メタデータ保存後にサムネイルの `has_thumbnail` DB 更新だけが失敗すると upload 全体がエラーになり、保存済みの添付が残ったまま REST / Tauri の成功監査・変更通知が抜ける問題を修正（#285）。この更新失敗はサムネイルのファイル書込失敗と同じく補助処理の失敗として扱い、警告ログ + 生成済みサムネイルの best-effort 削除のうえ `has_thumbnail = false` で成功を返す（SQLite / PostgreSQL 共通）。本体保存失敗時の行削除クリーンアップは従来どおり。DB マイグレーション不要。

### その他の変更

- chore(deps): `pnpm audit --prod --audit-level high` が新規公開の advisory（devalue の high 3件・moderate 2・low 1）で落ちていたため、ルート `pnpm-lock.yaml` の推移的依存 devalue を 5.9.4（修正版 5.9.3 以降）、brace-expansion を修正版へ更新した（lockfile のみ。`package.json` の変更・overrides の追加は無し。上流 svelte / @sveltejs/kit の範囲内で解決）。派生アプリへの影響なし。#282 の一部（#295）。
- chore(security)（依存監査・Rust 側）: lockfile のみ更新（依存追加なし）— `event-listener` 5.4.1→5.4.2（RUSTSEC-2026-0221 解消、`concurrent-queue` を除去）、`spin` 0.9.8→0.9.9（yanked 解消）。`.cargo/audit.toml` から、依存グラフに存在しなくなった RUSTSEC-2023-0071（rsa）の除外を削除。残存除外は quick-xml 0.39.4（RUSTSEC-2026-0194/0195、plist 1.9.0 が `^0.39.2` で固定、開発者管理の plist のみ処理）。除外なしの警告は glib 0.18.5（unsound）・proc-macro-error 1.0.4（unmaintained）の2件で、いずれも Linux の tauri→gtk 0.18 経由の上流制約（`cargo audit` は警告では失敗しない）。JS 側は `pnpm audit --prod` 0件、開発依存は cookie 0.6.0（low、@sveltejs/kit の上流待ち）のみ（#282、#305）。
- test(admin-template): `systemInfoStore` のテストを import-once にして、負荷時のタイムアウトを解消（#304）。
- docs(publishing): バージョニング規約に「2.x 以降の運用上の変更」を追記した。API の削除・改名を伴わない運用上の挙動変更は、移行手順を「消費側への注意」に明記した上でオーナー判断で `minor` としてよい（v2.1.0 の #280 に適用。#306）。

## [2.0.0] - 2026-10-01

**v2.0.0 — セッション確定の単一書き手化（SessionController）。版の種類: major（破壊的）。
派生アプリへの影響: 依存タグの更新だけでは済まない。旧セッション API の削除と `AuthProvider` の契約変更（A）に加え、
コピー済みのログインガード・ログアウト・503 画面などの取り込み（B）が必要。DB の移行は無い。**
詳細は下の「SessionController 実装-3」の節（削除した公開 API と移行先・挙動の互換性が変わる変更・派生アプリの移行の手順）と、
[upgrading.md 例 2](docs/upgrading.md#例-2-v17x--v200sessioncontroller-a-と-b-がセット破壊的変更)。

| 経路                             | 影響 | 内容                                                                                                                                                                                                                                                                                                                                                                                        |
| -------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. 依存（`@banto/*`・`banto-*`） | あり | `v1.7.3` → `v2.0.0`（npm と Rust を同じタグに）。`@banto/admin-core` は破壊的変更（旧セッション API の削除、`AuthProvider` の `resolve`・`credentialRevision`・`onCredentialChanged` が必須）と一覧状態の保持 API の追加（#215）。`banto-server`・`banto-admin-services` は後方互換の追加・修正（#216 `lan_urls_for_bind`、#248 監査ログのスナップショット取得 `list_as_of`）。他は版数のみ |
| B. コピーしたテンプレート        | あり | `session.svelte.ts`、`(app)/+layout.ts`・`+layout.svelte`、ログイン・ログアウト、503 画面、`providers/demo.ts`、`src-tauri` の認証コマンド（#260・#264〜#266）。一覧の状態の保持（#215・#255）、LAN 接続先 URL の bind に応じた案内（#216）、監査ログ画面のスナップショット取得（#248）、items の CSV 取込プレビュー（#218）、パレット・ヘッダー検索（#258・#217）                          |
| C. DB・設定・配布資産            | あり | DB のマイグレーションは無い（既存の DB をそのまま使える）。設定キー `audit.deletion_epoch` の追加（#248。保持期間で削除したときに書かれ、無ければ 0 として扱う）。認証設定の更新経路の変更（`settings_set` の `auth.` キー拒否、`set_auth_config` の 4 キーを 1 トランザクションで書く）。Tauri のログイン不要モードの有効化・解除でセッションの挙動が変わる                                |

### A. 共通パッケージ・クレート

- 対象:
  - `@banto/admin-core`: 破壊的変更（SessionController、#260）。一覧の状態を保持する API の追加（#215・#255）。
  - `banto-server`: 後方互換の追加。`lan_urls_for_bind(bind, port)`（#216。bind に合う LAN の接続先 URL を返す。旧 `lan_urls(port)` は残るが、bind に合わない URL を案内しうるので `lan_urls_for_bind` へ移ることを推奨）。監査ログの一覧に `?asOfId=`（#248）。
  - `banto-admin-services`: 後方互換の追加。`AuditLogService::list_as_of`・`AuditLogList`・削除の epoch（設定キー `audit.deletion_epoch`。スキーマの変更は無い）（#248）。`SettingsService::is_auth_key`。
  - 他の `@banto/*`（attachments・charts・dock-svelte・forms・grid-svelte・report・scan-wedge・theme・tree-svelte）と `banto-core`・`banto-storage`・`banto-attachments` は版数のみ（charts・grid-svelte はテストの変更だけ）。
- 更新: `v1.7.3` → `v2.0.0`（npm と Rust を同じタグに）。
- 追従: 旧 API（`resolveProtectedSession`・`establishSession`・`beginSession`・`endSession`・`confirmSessionEnded` など）の
  呼び出しが型エラーになる。移行先は下の「削除した公開 API と移行先」の表。`AuthProvider` は `resolve`・`credentialRevision`・
  `onCredentialChanged` が必須（`initBanto`・`createSessionController` は欠けていると `TypeError`）。
  一時的に `adaptLegacyAuthProvider(...)` で包める（移行 PR に「adapter 使用中」と明記）。
- 依存を上げずに留まれるか: できる（`v1.7.3` に固定したままなら従来どおり動く。ただし #255 の一覧状態の所有者照合などの恩恵は受けられない）。

### B. コピーしたテンプレート

- 対象ファイル・ルート: `apps/admin-template/src/lib/session.svelte.ts`・`src/routes/(app)/+layout.ts`・`+layout.svelte`・
  ログイン・ログアウト（`Header.svelte`・コマンドパレット）・503 画面・`providers/demo.ts`、`src-tauri`（認証コマンド）、
  items の CSV 取込、コマンドパレット、ヘッダーの検索表示。一覧画面の状態の保持（#215・#255）、設定の接続先 URL の表示と `src-tauri` の `server_status`（#216）、監査ログ画面（#248）。
- 関連 PR: #260（#264・#265・#266）、#215（#255）、#216（#254）、#248（#256）、#218、#258・#217。
- 手で取り込む変更: 下の「派生アプリの移行の手順」1〜7。
- 派生側の独自変更と衝突しやすい箇所: 自前の `AuthProvider`（手順 7）、独自のセッション再確認（banto-hub の `sessionRecheck.ts` など）、
  独自の認証コマンドを持つ `src-tauri`（`settings_set` が `auth.` キーを拒否する）。
- 取り込まなくても動くか: 動かない（A を上げると旧 API を使うコピー済みコードが型エラーになる）。
- 手本: admin-template の同名ファイル。

### C. DB・設定・配布資産

- マイグレーション: 不要（スキーマの変更は無い）。
- 追加された設定キー: `audit.deletion_epoch`（#248。監査ログの保持期間による削除の世代。既存の settings テーブルに保存し、保持期間で削除したときに書かれる。無ければ 0 として扱う）。
- 戻せる条件: DB に変更が無いので、依存タグとコピー部分を戻せば戻せる。
- 設定キー・配布物: Tauri の設定画面でログイン不要モードを有効にすると、管理者のアカウントのセッションがその場でローカルユーザーに
  置き換わり、解除するとローカルユーザーのセッションが終わる（監査ログに `logout` が残る）。ログイン不要モード中の `auth_login`・`auth_setup`
  は拒否する。汎用の `settings_set` は `auth.` で始まるキーを拒否する（認証モードは `auth_config_apply`、自動ログインは
  `autologin_enable`／`autologin_disable`）。`set_auth_config` は 4 つのキーを 1 トランザクションで書く。
- 順序: A・B を先に完成 → 検証用 DB で起動 → 本番。

### 更新後の確認（この版に関係する範囲）

1. `pnpm check` / `pnpm build` / `pnpm dev`（demo 用の `AuthProvider` を持つアプリは白画面にならないこと）。
2. ログイン・ログアウト（ログアウト後に /login へ移る）、別タブでのログイン・ログアウト、503 画面の「再試行」。
3. Tauri: 設定画面のログイン不要モードの有効化・解除、役割の変更。
4. Rust: `cargo check` / `cargo test`。

### セキュリティ

公表済みの脆弱性の修正は無い。ただし、利用者の切り替え（同じブラウザ・同じ端末での別ユーザーのログイン）で情報が分離されない問題の修正を含むので、複数の利用者が同じ端末を使うアプリは更新を推奨する。

- 影響する利用形態: 同じブラウザや同じ端末で、複数のユーザーがログインする運用（共有 PC、Remember me、公開閲覧と併用する構成）。
- 前のユーザーの一覧の状態（並び・絞り込み）が、次のユーザーに残らないようにした（#255。経路 A と B）。
- 別のタブでユーザーが切り替わったら、このタブも保留して確認し直す。前のユーザーの表示が残らない（#257。経路 A と B）。
- 公開閲覧のトークンの発行が、応答待ちの間に済んだ別のログインのトークンを上書きしないようにした（#259。経路 A）。
- コマンドパレットの「最近使った項目」をユーザーごとに分けた。開いたままユーザーが切り替わったらパレットを閉じる（#258。経路 B）。
- Tauri: 汎用の `settings_set` は `auth.` で始まるキーを拒否する。ログイン不要モードの間は `auth_login`・`auth_setup` でアカウントのセッションを作らない（経路 B の `src-tauri`）。
- 推奨: A と B の両方を取り込む。A だけ上げても、コピー済みのテンプレートの部分（B）の修正は入らない。

### 検証した組み合わせ

- 外部利用（Git 依存 + dev 起動）の検証: タグを打つ前に main の SHA で `external-consumer.yml` を `workflow_dispatch` し、
  タグの push の run でも確認した。[upgrading.md 8.3](docs/upgrading.md#83-候補-commitリリースタグの検証手順)。
  - タグ前（main の `dc61fc1`、`workflow_dispatch`）: [run 36873119458](https://github.com/tyaro/banto/actions/runs/36873119458)（success）。
  - タグの push（`v2.0.0`、`check-versions --tag`）: [run 36873338314](https://github.com/tyaro/banto/actions/runs/36873338314)（success）。
  - 2 つの run の版は同じ（ubuntu-latest、ログの install 行と toolchain 行から取った）:

    | 項目               | 版                             |
    | ------------------ | ------------------------------ |
    | Node.js            | 24.21.0                        |
    | pnpm               | 10.33.0                        |
    | Svelte             | 5.57.1                         |
    | SvelteKit          | 2.70.3                         |
    | Vite               | 8.3.1                          |
    | vite-plugin-svelte | 7.3.1                          |
    | Rust               | 1.99.0（b940084d7 2026-09-28） |

  - 出所: Node.js は `node: v24.21.0`、pnpm は `Successfully updated pnpm to v10.33.0`、Svelte・SvelteKit・Vite・vite-plugin-svelte は fixture の `pnpm install` の出力（`+ svelte 5.57.1` など）、
    Rust は `Setup Rust toolchain` の `rustc 1.99.0`。step summary の表はログに出ないため、同じ値を持つこれらの行を読んだ。

### その他の変更

- chore(deps): tauri 2.11.5 → 2.12.0・tauri-build・thiserror 2.0.21・window-vibrancy 0.8.1（Cargo の minor-patch グループ、#267）。
- 外部利用 fixture の CI（#271）、items の CSV 取込プレビュー（#218）、コマンドパレットの最近使った項目のユーザー別化（#258）・
  ヘッダー検索の文言（#217）。詳細は以降の項目。

- ci(release): 外部利用 fixture を CI 化した（#271）。`fixtures/external-consumer/`（最小の SvelteKit と最小の crate）に
  `@banto/*` を `github:tyaro/banto#<sha>&path:packages/<x>`、`banto-*` を `git` + `rev` で導入し、
  `.github/workflows/external-consumer.yml` が `vite dev` をブラウザ（Playwright）で開いて描画を確かめたうえで
  `pnpm check`・`pnpm build`・`cargo check`（`--all-features` も）を流す。PR は head SHA（同じリポジトリのブランチ
  だけ、`packages/**`・`crates/**` 等を変えたとき）、`workflow_dispatch`、リリースタグの push で走る。
  `optimizeDeps.exclude` を外した診断ジョブ（成功条件にしない）が #150 の再現の有無を step summary に残す。
  対象の一覧（`.svelte.ts` を持つパッケージ・`crates/*`）は `verify:architecture` の rule
  `external-consumer-fixture` が workspace から洗い出して fixture と突き合わせる。ref の書き換えは
  `scripts/external-fixture-set-ref.mjs`。`docs/upgrading.md` §8、`docs/publishing.md`（タグを打つ前に main の SHA
  で workflow_dispatch する。`crates/*` = 公開、`apps/*` = 対象外）、ADR-0007 の検証限界を更新。SSR ありの構成は
  検証対象外。
- fix(admin-template): コマンドパレットの「最近使った項目」をユーザーごとに分けた（#258）。保存時に所有者
  （`sessionOwnerKey`）を記録し、今のユーザーと一致するときだけ読み出す（一覧の状態 `listViewState` と同じ規則。
  owner が null のときは読み書きしない）。旧形式（所有者なし）の履歴は読み出し時に破棄する。ログアウト確定で消し、
  別ユーザー確定で他人の履歴を消す。
- fix(admin-template): ヘッダーの「検索…」を「画面・操作を検索」（英語 "Search pages & actions"）に改め、
  パレットの placeholder・アイコンボタンのラベル・title も用語を揃えた（#217）。Ctrl K の表示は維持。
  visual のスクリーンショット基準（Linux）はヘッダー文言の変更に合わせて再生成した。
- feat(admin-template): items の CSV 取込の確認パネルに、実行前に先頭10行（`IMPORT_PREVIEW_ROW_LIMIT`）の
  プレビュー表（新規/更新・ID・商品名・価格・在庫）と「全N行中 先頭M行を表示」「K件は既存レコードの更新」の
  表示を追加（#218）。表と送信は同じ検証済み行から作る（`importPreview.ts`）。新規/更新は文字ラベルで区別。
  変更前後の比較は、既存値を追加通信なしに得られないため見送り。
- feat(admin-core, admin-template)!: SessionController 実装-3（#260、**v2.0.0 の破壊的変更**。
  [docs/session-controller-design.md](docs/session-controller-design.md) §5.4・§6.1・§6.2、
  [ADR-0016](docs/adr/0016-session-controller-single-writer.md) は Accepted）。セッションの状態（誰がログインして
  いるか）を書くのは SessionController だけになり、状態を書く旧 API を削除した。admin-template は §6.1 の形に
  配線し直した。**下の「削除した公開 API と移行先」「挙動の互換性が変わる変更」「派生アプリの移行の手順」を参照。**
  - **削除した公開 API と移行先**（§5.4）:

    | 削除した名前                                                                                         | 移行先                                                                                                                                                                                                                     |
    | ---------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
    | `resolveProtectedSession`・`ProtectedSessionOutcome`                                                 | `resolveSettled(getSessionController())` → `unverified` は 503、`confirmed` の `none` だけ（公開閲覧があるなら）`publicViewerFallback(controller, provider, result.ticket)` → その `unverified` も 503、`none` なら /login |
    | `establishSession`                                                                                   | `resolveSettled(controller)`。identity・role は `controller.snapshot` から読む（`load` でストアに書かない）                                                                                                                |
    | `beginSession`・`endSession`                                                                         | 画面からは呼ばない。ログイン・ログアウトの後は `resolveSettled()` で確定する（I-10）。アプリ独自の合成セッション（試運転など）だけ `adopt(identity, kind, ticket)`・`end(reason, ticket)`                                  |
    | `confirmSessionEnded`・`createSessionEndConfirmation`・`SessionEndOutcome`・`SessionEndConfirmation` | `getSessionController().signal(reason)`（同期。確認と退避は controller の中）。`connectEvents` は内部でこれを呼ぶ                                                                                                          |
    | `MAX_STALE_RETRIES`                                                                                  | `createSessionController(provider, { maxStaleRetries })`（既定 3）                                                                                                                                                         |
    | `SessionChangedError`（投げる側）                                                                    | もう投げない。`unverified` の `error` に同名のエラーとして入る（`SessionChangedError` の export は残した）                                                                                                                 |
    | `AuthProvider.check`・`AuthProvider.getIdentity`                                                     | 契約から削除（`LegacyAuthProvider` と `adaptLegacyAuthProvider` にだけ残る）。HTTP・Tauri の provider からも削除。答えは `resolve()` の 1 往復                                                                             |

    残した名前: `onSessionEnded`（`subscribe` の上の薄い関数）、`sessionGeneration`・`currentSessionScope`・
    `isCurrentSessionScope`・`isSessionEstablished`（既定の controller の読み取り）、`sessionOwnerKey`。
    `StandardAuthProvider` は `AuthProvider` と同じ型の別名として残した。

  - **挙動の互換性が変わる変更（要対応の可能性あり）**:
    - `AuthProvider` の `resolve`・`credentialRevision`・`onCredentialChanged` は**型で必須**。v1.8 の `initBanto` は
      3 つの無い provider を黙って互換 adapter で包んでいたが、v2.0.0 では `initBanto`・`createSessionController` が
      **`TypeError`** にする（何も置き換えない）。包むならアプリが `adaptLegacyAuthProvider(...)` を明示する。
    - 「確認できない」は reject ではなく `unverified`（`resolveSettled`・`publicViewerFallback` は reject しない）。
      `resolveProtectedSession` の reject（→ 503）に頼っていたガードは `outcome === 'unverified'` を先に処理する。
    - 公開閲覧の方針（`publicViewerFallback`）は、ticket の後に現れたトークンが確認で `none` に戻るたびに方針を
      やり直す（既定 3 回＝最大 4 回）。上限に達したら最後の確定した `none` を返す（/login へ）。旧
      `resolveProtectedSession` は同じ状況で `SessionChangedError` を投げていた（503 だった）。戻り値の型は
      `superseded` を含まない `ResolveResult` に狭めた。
    - **ログアウト**: `logout()` の後に `endSession()` を呼ばず、`resolveSettled()` の確定が `none` のときだけ /login へ
      移る。その間に別タブのログインが確定していれば（S-51）画面は新しいユーザーで作り直され、/login へは行かない。
    - `connectEvents` の失効の確認（`401`・他タブでのトークン消去）は**既定の controller（`getSessionController()`）宛てに
      `signal()` する**背景の確認になり、**`connectEvents` の購読解除では止まらない**（確定すれば止まる。退避は 1 秒から倍々で 30 秒まで、probe の期限 10 秒）。
    - **`sessionEndUnheard` の期待の変化**（実装-2 からの継続、v2.0.0 で確定）: 保護レイアウトの mount 前に確定した
      終了は、再確認（再 probe）ではなく「`onSessionEnded` を購読した時点で `none` なら非同期に 1 回通知」で届く（S-34）。
      `onSessionEnded` は `none` への**遷移**だけを通知し、none を経ない切り替え（別タブのログイン A → unknown → B）は
      通知しない。保護レイアウトの再 load は generation の照合（配線①）で行う。
    - admin-template: `(app)/+layout.ts` はストアに書かない（`sessionStore.load()` は削除。`sessionStore` の
      identity・role・publicViewer・authDisabled は `controller.snapshot` からの `$derived`、`authDisabled` は
      `snapshot.kind === 'local'`＝ Tauri の `auth_resolve` の答え。`auth_config_get` の別読みはしない、S-61）。
      保護レイアウトは 3 本の配線（① generation の照合 → `invalidateAll()`、② 未処理のユーザーの変更
      `pendingOwnerChange` → 通知して `acknowledgeOwnerChange()`、③ 再 load の `unverified` → 503）。②の方針は
      `$lib/banto/ownerChange.ts` の `OWNER_CHANGE_POLICY`（既定 `'rebuild'`＝通知だけ、`'relogin'`＝通知して /login）。
      どちらも共有のトークンは消さない（I-17）。
    - admin-template: 503 画面の「再試行」は `location.reload()` ではなく `invalidateAll()`（controller を維持した画面内の
      再読込。503 の間に確定したユーザーの変更は、再試行で保護レイアウトが mount したときに通知される、S-81。ページ全体の
      再読込では保証しない）。確認できない間は、別タブで切り替わった後も 503 のまま自動では戻らない（S-36・S-60）。
    - admin-template: ログイン・初回セットアップが `superseded`（別のログイン・ログアウトが先に確定）なら、エラーではなく
      「別のセッションが先に確定しました」を通知して /dashboard へ移る（ガードが今の資格情報で確定する）。
    - admin-template: ログアウトが /login に届かなかったとき（`logoutAndLeave` の戻り値 `'stayed'`＝ログインしたまま、
      `'unverified'`＝確認できない）はエラーのトーストで知らせる。`logoutAndLeave` は投げ直さず、戻り値
      `'left' | 'stayed' | 'unverified'` を返す（引数は `(goToLogin, { notify?, provider?, controller? })`）。
    - 公開閲覧から自分でログインした（同じタブ・別タブ）ときは「ユーザーの変更」として扱わない（通知も
      `'relogin'` も出ない、S-93）。
    - **Tauri: 設定画面でログイン不要モードを有効にすると、管理者のアカウントのセッションはその場でローカルユーザー
      （合成セッション）に置き換わる**（#266 オーナーレビュー P1、S-94）。以前はスロットが空のときだけ合成セッションを
      入れていたので、設定は「ログイン不要」なのにアカウントのセッションが残り、`sessionStore.authDisabled` が偽のままだった
      （ログアウトのメニューやパスワード変更欄が残る）。`auth.disabled == true` ⇔ 合成セッション ⇔ `auth_resolve` の
      `kind == "local"` ⇔ `sessionStore.authDisabled` が常に成り立つ。監査ログには `settings_change` に続けて、置き換えた
      アカウントの `logout`（`detail: { "reason": "auth_disabled" }`＝利用者の操作ではない終了）と合成の `login` が残る。
      その間に始まっていたログインは合成セッションを戻さない。
      ログイン不要モードのまま役割（`disabled_role`）だけを変えたときも、合成セッションの役割を書き換えて `seq` を進める
      （古い `auth_resolve` が前の役割を書き戻さない、S-96）。同じ役割の再適用は何も変えない。
      逆に**認証を再び有効にすると（ログイン不要モードを解除）、ローカルユーザーのセッションはその場で終了する**（S-99。以前は
      次の確認まで残っていた）。監査ログには合成ユーザーの `logout`（`detail: { "reason": "auth_enabled" }`）が残り、画面は
      ログイン画面へ移る。
    - **Tauri: 汎用の `settings_set` は `auth.` で始まるキーを拒否する**（BadRequest。認証モードは `auth_config_apply`、自動ログインは
      `autologin_enable`／`autologin_disable` で変える。S-103）。`set_auth_config` は 4 つのキーを 1 トランザクションで書く（S-104）。
    - HTTP provider: `changePassword` が `401` を受けたら、送ったトークンを消して資格情報の変化を通知する（S-106）。`resolve()` は
      答えが届いた時点で保存されているトークンが送ったものと違えば、古いトークンについての答えとして捨てる（S-105）。
    - **Tauri: ログイン不要モード中の `auth_login`／`auth_setup` は拒否する**（#266 オーナー決定、S-95）。
      `LoginResult { success: false, superseded: false, error: "ログイン不要モード中はアカウントでログインできません…" }`
      を返し、スロットも `seq` も変えない（provider は revision を進めず通知しない。ログイン画面はエラーを出す）。入口で
      モードが有効なら検証・アカウントの作成の前に拒否し（監査なし、setup はアカウントを作らない）、検証・作成の後にも
      `auth_config_lock` の中で読み直して、有効になっていれば設置しない（監査は従来どおり検証成功の `login`／作成の `setup`
      が残る）。これで `auth.disabled == true` ⇔ 合成セッション ⇔ `sessionStore.authDisabled` が例外なく成り立つ。
    - admin-template: demo provider（`demo.ts`）は標準の provider（メモリ上の revision、`login`/`logout` で revision を
      進めて通知）。パネルの別ウィンドウ（`routes/panel/[id]`）は `check()` の代わりに `resolveSettled()` で確認する。
  - **派生アプリの移行の手順**（§6.2。banto-industrial の 2 アプリは候補版のコミット参照で検証してから v2.0.0 へ）:
    1. `session.svelte.ts` の `load()` を削除し、identity・role・authDisabled を `getSessionController().snapshot` からの
       `$derived` にする。
    2. `(app)/+layout.ts` を §6.1 の形にする（`resolveSettled` → `unverified` は 503 → `none` は（公開閲覧があれば
       `publicViewerFallback`）/login）。返す generation は、その `load` で確認できたものだけ。
    3. 保護レイアウトに配線①（`controller.snapshot.generation` と `data.sessionGeneration` の照合 → `invalidateAll()`）と
       配線②（`pendingOwnerChange` の通知と `acknowledgeOwnerChange()`）を入れる。`onSessionEnded` だけでは none を経ない
       切り替えを拾えない。
    4. ログアウトは `await provider.logout(); const r = await resolveSettled(controller, { cause: 'signal' });` →
       `r` が `confirmed` かつ `none` のときだけ /login。ログアウトと /login への遷移の間は配線①の `invalidateAll()` を
       止める（`invalidateAll()` が遷移に勝つ競合）。`end()` は呼ばない。
    5. 503 画面の「再試行」を `invalidateAll()` にする。
       任意: ログイン・初回セットアップが `superseded` を返したら、エラーではなく通知して /dashboard へ移す
       （admin-template の `routes/login/+page.svelte` を参照）。
    6. 独自の再確認（banto-hub の `sessionRecheck.ts`）は `controller.signal(...)` と `resolveSettled(...)` に置き換え、
       試運転は `adopt`/`end` の policy runner にする（§6.2）。
    7. **自前の `AuthProvider` を持つ場合**: v2 の `AuthProvider` は `resolve`・`credentialRevision`・
       `onCredentialChanged` が必須なので型エラーになる。(a) 3 つを実装する（推奨。HTTP なら `GET /api/auth/identity`
       を 1 回、`none` で送ったトークンを compare-and-set で消し、答えの `current` で運ぶ。自分の書き込みと別タブの
       `storage` イベントで revision を進めて通知する）、または (b) 一時的に `adaptLegacyAuthProvider(...)` で包む
       （別タブの切り替えの検知・compare-and-set・1 往復は保証されない。§5.2 の表。移行 PR に「adapter 使用中」と明記）。
       メモリ上の demo 用 provider なら admin-template の `src/lib/banto/providers/demo.ts`（標準の 3 つ、revision と通知）を
       手本にできる（banto-industrial では chronogazer の `setup.ts` の `demoAuthProvider` が該当し、放置すると型エラーのうえ
       demo 起動時に `initBanto` の `TypeError` で白画面になる）。
       `getAuthProvider().getIdentity()`／`check()` を直接呼んでいる箇所（banto-hub・chronogazer の `session.svelte.ts`）は、
       `getSessionController().snapshot`（`$derived`）か `resolveSettled(controller)` に置き換える。
       adapter で包んだ provider の `logout()` は、旧 `check()` が `false` を返す状態にすること（ログアウトの確定は
       その後の `resolve()` が行う）。
- feat(admin-core, admin-template): SessionController 実装-2（#260、controller。
  [docs/session-controller-design.md](docs/session-controller-design.md) §5.1・§7.1）。
  **追加 API**: `createSessionController(provider, deps?)`・`getSessionController()`（`initBanto` が
  `authProvider` に結び付ける既定の controller。`resolve`/`credentialRevision`/`onCredentialChanged` を
  持たない provider は `adaptLegacyAuthProvider` で包む）・`resolveSettled(controller, { cause?, deadlineMs? })`・
  `publicViewerFallback(controller, provider, ticket, { maxRetries? })`・`DEFAULT_PUBLIC_VIEWER_RETRIES`・
  `SessionTimeoutError`・`SessionProviderMissingError`、型 `SessionController`・`SessionControllerDeps`・
  `SessionResolveOptions`・`SessionSnapshot`・`SessionTicket`・`ResolveResult`。controller は状態を書く唯一の
  場所で（`commit`）、`resolve()` は reject せず `confirmed`/`unverified`/`superseded` を返し、同時の確認は
  1 本にまとめ（single-flight）、答えは失敗も含めて同じ鮮度の条件で採否を決める。
  **委譲化**: `establishSession`・`beginSession`・`endSession`・`resolveProtectedSession`・
  `confirmSessionEnded`・`createSessionEndConfirmation`・`onSessionEnded`・`sessionGeneration`・
  `currentSessionScope`・`isCurrentSessionScope`・`isSessionEstablished`・`sessionOwnerKey` は既定の controller
  への委譲になった（公開名・呼び方は同じ。v2.0.0 で状態を書く旧 API は削除予定）。**挙動の変化**:
  セッションの確認は `check()` + `getIdentity()` の 2 往復ではなく `AuthProvider.resolve()` の 1 往復
  （HTTP は `GET /api/auth/identity`、Tauri は `auth_resolve`）。`resolveProtectedSession` は発行した公開閲覧の
  セッションも controller で確定する。確認には期限（10 秒）があり、超えたら「確認できない」（再試行画面）。
  別タブのログイン・ログアウト（共有の Remember me トークンの `storage` イベント）で、このタブの active な
  セッションは保留（unknown）になり、確認し直す。**`sessionEndUnheard` の期待の変更**: 保護レイアウトの
  mount 前に確定した終了は、再確認（再 probe）ではなく「購読した時点で `none` なら非同期に 1 回通知」で
  届く（S-34）。`onSessionEnded` は `none` への**遷移**だけを通知する（すでに `none` のときの再確認では通知しない）。
  **admin-template**: `(app)/+layout.svelte` の `onSessionEnded(() => invalidateAll())` を、generation の照合
  （`snapshot.generation !== data.sessionGeneration` なら `invalidateAll()`、同じ generation に二重に出さない）に
  置き換えた（配線①。none を経ない切り替え S-79・同じユーザーの再ログイン S-80 でも画面を作り直す）。ログアウト
  （`Header.svelte`・コマンドパレット）は `logout()` → `endSession()` → `/login` の順で、その間は配線①が再 load しない
  （再 load が公開閲覧を発行して遷移を上書きしないように）。`endSession()` はログアウトの前に取った ticket が
  current のときだけ呼ぶ（その間に別タブのログインなどで確定したセッションを終わらせない）。`initBanto` を**別の** `authProvider` で
  呼び直すと、それまでのセッションは保留（unknown）になり新しい provider で確認し直す（同じ provider なら何もしない）。
  **派生アプリへの申し送り**: 保護レイアウトに配線①（`getSessionController().snapshot.generation` と `load` が
  返した generation の照合 → `invalidateAll()`）を入れること。`onSessionEnded` だけでは、別タブのログインなど
  unknown → active（none を経ない）の切り替えで世代ゲートが画面を隠したままになる。
- feat(admin-core, admin-template): SessionController 実装-1（#260、provider とバックエンド。
  [docs/session-controller-design.md](docs/session-controller-design.md) §7.1）。
  **追加 API**（すべて追加。v1.x では任意）: `AuthProvider.resolve({ signal })`（1 往復で
  `{ status, checked, current, identity?, kind? }` を返す）・`credentialRevision()`・
  `onCredentialChanged(listener)`、型 `CredentialRevision`・`ResolvedAuth`・`SessionKind`・
  `AuthOperationResult`・`LegacyAuthProvider`・`StandardAuthProvider`・`TauriAuthProviderOptions`
  （`opPendingTimeoutMs`）、`StaleAnswerError`/`isStaleAnswerError`、互換 adapter
  `adaptLegacyAuthProvider`/`ADAPTER_REVISION`。`login`/`setup` の戻り値に `superseded?` を追加。
  **変更**: `AuthProvider.enterPublicViewer` は `(options?: { expectRevision? }) =>
Promise<{ success, superseded? }>` になった（旧 `Promise<boolean>`。`resolveProtectedSession` は
  `.success` で判定し、`superseded` なら確認し直す）。HTTP provider は `resolve()` で
  `GET /api/auth/identity` を 1 回だけ呼び（`200 null`/`401` はそのトークンを compare-and-set で
  消す）、`login`/`setup`/`logout`/`enterPublicViewer` のトークンの書き込みを開始時の revision との
  compare-and-set にした（#259。追い越された書き込みは何もしない。`logout` の要求は開始時の
  トークンで送る）。別タブの `storage` イベント（`storageKey` のもの）で revision を進めて通知する。
  **Tauri コマンドの戻り値の変更**（`createTauriAuthProvider` が吸収）: `auth_login`/`auth_setup` の
  `LoginResult` に `superseded`・`seq`、`auth_logout` は `()` から `LogoutResult { seq }`、
  `auth_change_password` は `()` から `ChangePasswordResult { seq }`。`auth_resolve` を追加
  （`{ identity, kind, checked, current, stale }`）。Rust の `state.auth` は `AuthSlot { session, seq }`
  になり、`auth_login`/`auth_setup`/`auth_logout` は入口で読んだ `seq` との compare-and-set で書く
  （遅いログインが完了済みのログアウトを取り消す・遅いログアウトが後のログインを消す、を防ぐ。
  S-16〜S-19）。REST のルートは変えていない。
- chore(deps): 開発依存の vitest を 4.1 から 5.0 へ更新（10 パッケージ/アプリ、dependabot #203 を置き換え）。
  Vitest 5 でモジュールレベルの `bench()` が廃止されたため、`packages/charts/tests/trend.bench.ts` と
  `packages/grid-svelte/tests/virtual.bench.ts` を `bench` フィクスチャ（`test()` の中で使う）へ移行し、
  `bench` スクリプトに `--reporter=verbose` を足して結果表を表示する。利用側の API・版は変わらない。
- docs: 全体構成図とフロー図を追加（`docs/architecture-overview.md` /
  `docs/architecture-flows.md`）。デスクトップと LAN の二形態、レイヤ、
  機能マップ、パッケージ依存、認証・初回起動・開発3経路・add-resource の
  層対応を Mermaid で俯瞰。README / AGENTS からリンク。
- docs(admin-core): セッションの確定を 1 か所（SessionController）に寄せる設計
  （#260）。ADR-0016（Proposed）と設計の本文
  [docs/session-controller-design.md](docs/session-controller-design.md)
  （不変条件 I-1〜I-24・競合のシナリオ S-1〜S-83・generation の数え方の表・API の
  案・実装の分割・テストの設計）。Tauri の Rust 側で `.await` の後に `state.auth` を無条件で書いている
  箇所（`auth_login`・`auth_setup`・`auth_logout`）を特定した。判断点はオーナーの決定
  （2026-09-29）を反映済み（旧 API は削除、`AuthProvider.resolve` 必須、
  `GET /api/auth/session` は新設せず `GET /api/auth/identity` を 1 回、`superseded` の
  `load` は確認できた世代だけを返す、#257 の既定の流れ）。同日のレビュー 10 件も
  反映済み（ticket の原則 I-18、ログアウトは `resolve()` で確定、`seq` は結び付きを
  変える操作でだけ進める、操作の応答で revision を確定して通知、失敗も同じ鮮度の
  照合、Rust のテストはコマンド本体で順序を固定）。統合修正 19 項目（3 回目の
  オーナーレビュー 5 件 ＋ 独立レビュー ＋ 第三者の補足）も反映済み: provider の
  `resolve()` は `{ status, checked, current, identity?, kind? }` を返し中の消去は
  通知しない、provider は標準（3 つ必須）と互換 adapter の 2 階層、adopt 中の ticket は
  epoch だけ、generation は (status, owner, kind) が変わったときだけ +1、画面の再確認は
  レイアウトの `$effect` の generation 照合に統一。4 回目のレビュー（Astra 6 件 ＋
  独立の再レビュー）も反映済み: 保留に移すのは active かつ adopt 中でないときだけ、
  Tauri の revision は不透明な `(observedSeq, local)` の組で `settle_session` は
  `seq_at_entry` と一致しなければ何も書かず stale、policy runner は期限・上限で
  `unverified` かつ `guard`/`recheck` の 2 mode、abort の規則は「採用できないことが
  確定した probe は必ず abort」の 1 つ。5 回目のレビュー（6 件）も反映済み: stale な
  答え（Rust の stale、pending の操作をまたいだ答え）は待たずに `StaleAnswerError` で捨て
  新しい probe で確認し直す（操作の pending には期限）、配線①（generation の照合）は
  実装-2 に前倒し、未処理の owner の変更は `pendingOwnerChange` として同値の再確認で
  上書きしない、policy runner の絶対期限を通常の確認にも引き継ぐ、revision の公開型は
  すべて `CredentialRevision`。6 回目のレビュー（3 件 ＋ オーナーの決定）も反映済み: stale の
  判定は「答えが届いた時点で未完了の状態を変える操作があるか」（開始の前後を問わない）、
  未処理のユーザーの変更は unknown・同じユーザーの再確認で保持し none の確定で破棄、
  503 画面の「再試行」は controller を維持した `invalidateAll()` に変える（ページ全体の
  再読込では通知を保証しない）。**実装時の挙動の変更の予告**: 旧
  `sessionEnded.ts` の「unheard の再確認」は再 probe をやめ、`onSessionEnded` が
  購読した時点で `none` なら非同期に 1 回通知する形に変わる（`sessionEndUnheard` の
  テストの期待は「購読時に none なら 1 回通知」に）。コードの変更は無い。
- feat(admin-core, admin-template)（**挙動の互換性が変わる変更を含む** —
  下の「挙動の互換性が変わる変更」と「派生アプリの移行の手順」を参照）:
  一覧→詳細→保存/戻る→一覧の往復で
  絞り込み・並び順・直前に開いた行を復元する（#215）。一覧を絞り込んで
  複数行を順に確認・修正する操作で、1件保存するたびに一覧条件が
  リセットされ作業対象を探し直す必要があった。
  - 保存先は `sessionStorage`（同一タブ・同一セッションの作業文脈。列設定の
    保存は対象外 — #168 の範囲）。各エントリは**所有者（ログイン中の
    アカウント、または公開閲覧者）付き**で書き、**確定した今の所有者と
    一致するときだけ**復元する。別タブで Remember me のユーザーが切り替わった
    後の再読み込み・公開閲覧者への自動移行・同じタブでの別ユーザーの
    ログインのいずれでも、前のユーザーの検索語・並び順・強調行は出ない。
    所有者が確定しない（`getIdentity()` が `null`・id なし）ときは保存も
    復元もしない（fail closed）。
  - 画面や保存中の処理は、作られたときの**セッションの世代**を持ち、世代が
    変わった後（セッション終了・所有者の変更。同じアカウントの再ログインも
    新しい世代）は書き込めない。admin-template の `(app)/+layout.svelte` は
    世代が変わるとページを作り直す（SvelteKit は load を再実行してもページを
    作り直さないため、旧セッションの GridState・強調行・通知・未保存の入力が
    次のセッションに残っていた）。
  - 編集結果が絞り込み条件から外れた場合はフィルタを解除せず、「商品 #{id}
    は現在の絞り込み条件に当てはまりません」と説明する通知を表示
    （`items.filterExcludedNotice`）。クライアントモードの判定はグリッドと
    同じ派生行（`itemRow.ts` の `toItemRow()`）で行う。直前に開いた行は
    `rowClass`（`items-row-last-opened`）で強調表示。
  - 副次的なバグ修正: `ItemsServerGrid`（サーバーモード）は `GridState` を
    外部から事前設定しても `WindowedListResource.params` が既定値のまま最初の
    取得を行っていたため、復元した条件が取得に効いていなかった。マウント時に
    `windowed.setParams()` で同期する。
  - **派生アプリへの影響（API の追加）**: `@banto/admin-core` に次を追加。
    - 一覧状態: `saveListViewState`/`loadListViewState`/`clearListViewState`/
      `clearAllListViewState`、`saveActiveListMode`/`loadActiveListMode`、
      `saveLastOpenedId`/`loadLastOpenedId`、`noteLastEditedRecord`/
      `takeLastEditedRecord`、型 `ListViewSnapshot`/`LastEditedRecord`。
      `clear*` 以外は**第1引数に `SessionScope` を取る**。
    - セッションの所有者と世代: `establishSession(auth, apply?)`（identity を
      取得し、今のセッションについての応答だと確かめたのと同じ継続で
      `beginSession` と `apply(identity)` を行い、確立した `scope` を返す。古い
      応答は捨てる）/`beginSession(identity)`/`endSession()`、
      `SessionChangedError`/`MAX_STALE_RETRIES`、`currentSessionScope()`/
      `isCurrentSessionScope(scope)`/`sessionGeneration()`/
      `isSessionEstablished()`/`sessionOwnerKey()`、型 `SessionScope`。
    - `initBanto` は `AuthProvider` を**ラップしない**（`getAuthProvider()` は
      渡したオブジェクトそのものを返す。main と同じ）。
  - **挙動の互換性が変わる変更（要対応の可能性あり）**:
    1. **`AuthProvider.getIdentity()` の約束の変更**: `null` を返すのは
       「セッションがない（トークンなし・`401`）か、identity の概念がない」
       ときだけ。サーバーの失敗（`500`）や通信の失敗など、**取得できない
       ときは reject** する（`check()` と同じ分け方。`provider.ts` の doc）。
    2. **HTTP provider（`createHttpAuthProvider`）の `getIdentity()`** は、
       これまで通信の例外・非 2xx をすべて `null` にしていたが、**`401` 以外の
       失敗で `ProviderError` を投げて reject する**ようになった（Tauri
       provider は元から reject）。
    3. **`resolveProtectedSession`** は、`check()` 中にセッションが変わり続けた
       とき（`MAX_STALE_RETRIES` 回）に **`SessionChangedError` で reject
       しうる**。また、セッション無効が確定したときに `endSession()` を呼び、
       `check()` の `false` が確認中に変わった前のセッションについての答えなら
       終了せずに今のセッションを確かめ直す。`confirmSessionEnded` も同じく
       確定したときに `endSession()` を呼び、前のセッションへの `false` では
       終了・通知しない（戻り値の種類は従来どおり）。
    4. **`beginSession(null)`**（所有者を持たないセッション）は、世代を進めて
       保存・復元を止めるが、**他の所有者の保存分は消さない**（消すのは具体的な
       新しい所有者が確定したときと `endSession()` だけ）。
    5. **admin-template**: identity の取得だけが失敗したとき、従来は閲覧者
       扱いの画面になっていたが、**ガードの再試行画面**（「ログイン状態を
       確認できませんでした」、`check()` の失敗と同じ #204 の扱い）になる。
       セッションの所有者・世代・一覧状態は変わらず、再試行で同じ identity が
       確かめられればそのまま復元される。
  - **派生アプリの移行の手順**:
    - `getAuthProvider().getIdentity()` を自前の sessionStore やガードで直接
      呼んでいるアプリは、**reject を受け止める**（ガードの再試行画面に
      つなぐ。admin-template の `(app)/+layout.ts` が `sessionStore.load()` を
      `try` で囲んで `error(503, …)` にしている形を写す）か、
      **`establishSession(getAuthProvider(), apply)` に移す**。reject を
      受け止めないと、identity のエンドポイントが一時的に失敗しただけで
      未処理の例外になる。
    - `resolveProtectedSession` を呼ぶガードは、既存の reject と同じく
      `SessionChangedError` も「確認できない」として扱う（admin-template の
      ガードは変更不要）。
    - 独自の `AuthProvider` は、取得できないときに `null` ではなく reject
      するよう直すことを推奨（`null` のままでも動くが、その間は所有者なしの
      扱いになり、一覧状態の保存・復元が止まり、画面も作り直される）。
    - 一覧状態を使う場合は、ガードで `establishSession`、ログアウト成功後に
      `endSession()`、一覧・詳細ページは生成時に `currentSessionScope()` を
      取って各 API に渡し、画面の作り直しは `(app)/+layout.ts`/
      `+layout.svelte` の配線を写す。手順は
      [docs/recipes/add-resource.md](docs/recipes/add-resource.md)「一覧の
      絞り込み・並び順の保持」。`establishSession`（または `beginSession`）を
      呼ばないアプリでは、一覧状態は保存も復元もされない（安全側に倒れる）。
    - **依存の版だけを先に上げない**こと。上の対応を含む追従の PR として
      上げる。
    - 版の上げ方（メジャーにするか段階的に移行するか）は**リリースのときに
      判断する**（この変更では版を変えていない）。
    - セッション管理（sessionStore・ガード・レイアウトの世代ゲート）の
      共通化は tyaro/banto#260 で扱う。
  - テスト: `packages/admin-core/tests/listViewState.test.ts`（所有者の照合・
    古い世代からの書き込み拒否・形の検証ほか）、`registry.test.ts`（凍結した・
    クラスの・`this` を共有する `AuthProvider` をそのまま保持）、
    `sessionGate.test.ts`/`sessionEnded.test.ts`。E2E はシナリオ 3c〜3e・6・
    6a（同じブラウザの2タブで Remember me のユーザーを切り替え、元のタブを
    再読み込み）と公開閲覧シナリオ 7（失効 → 公開閲覧者 → 並べ替え → 往復）。
  - 経緯: レビュー 2〜3 回目の対応では認証の各経路（`AuthProvider` の
    `Proxy` ラップ・ガード・失効確定）で**消す**方式だったが、経路の見落とし
    （別タブでの切り替え・作り直されない画面からの再保存）と凍結した
    `AuthProvider` での `TypeError` が続いたため、4 回目で上記の
    **所有者で照合する**方式に切り替えた（#255）。5 回目では、scope を始める・
    終わらせる認証の非同期応答（identity の取得・`check()`）も、開始時の
    世代・対象と照合してから適用するようにした（旧セッションへの遅れた応答で
    新しいセッションの所有者・保存状態・画面が失われていた）。6 回目では、
    応答が今のセッションについてのものかの確認と、その適用（`endSession`・
    identity の記録）を間に await を挟まない同じ継続で行うようにし、identity
    を一時的に取れないことを「所有者なし」と区別した。
- fix(admin-template, banto-server): バインドアドレス（`config.bind`）に
  合わないLAN URL・QRを表示する問題を修正（#216）。127.0.0.1（または
  `::1`）にバインドしたまま「LANアクセスを有効にする」を保存・適用しても、
  設定画面が非loopbackのLAN URLと最初のLAN用QRを案内していた——他端末は
  そのURLへ接続できないため、利用者が原因を切り分けにくかった。
  **派生アプリへの影響**: `server_status`/`server_apply`（Tauri コマンド）
  と `banto-serve` の起動時ログが返す/出力する URL 一覧・QR は、これからは
  `bind` に実際に合うものだけになる（形状は変わらず、値のみ補正 —
  loopback bind なら loopback URL のみ、`0.0.0.0` なら従来どおり
  loopback + 非loopback IPv4、特定 IP ならその IP のみ）。この一覧を
  「常にLAN到達可能」という前提で読んでいた派生アプリは読み直しが必要。
  **`banto_server::lan_urls_for_bind` を追加**（`(bind: &str, port: u16) ->
Vec<String>` の純関数）。**派生アプリで `lan_urls(port)` を使って URL を
  案内しているなら、bind を渡す新しい関数に切り替えないと、同じ誤案内が
  残る** — `lan_urls(port)` は互換性のため旧シグネチャ・旧挙動（常に
  `0.0.0.0` 相当）のまま残しており、公開関数の型は変えていない
  （`banto-server` は git タグ/`path:` 依存で消費されるため、シグネチャ
  変更だけで派生アプリのビルドが壊れる。`#[deprecated]` も付けていない —
  派生アプリの多くが `-D warnings` でビルドしており、依存更新だけで
  ビルドが壊れるのを避けるため）。
  - bind の種類（loopback IPv4 / `0.0.0.0` / 特定 IPv4）ごとに URL 集合を
    切り替える（**IPv6 の待受は当面、案内の対象外** — オーナー判断、
    2026-09-29。詳細は本項末尾）。回帰テストを bind の表で追加
    （カウンタープルーフで旧実装への揺り戻しが落ちることも確認済み）。旧
    `lan_urls(port)` の挙動が変わっていないことのテストと、その反証も
    追加。
  - 設定画面（`ConnectivitySection.svelte`）は状態表示を「このPC内で稼働中」
    「同じネットワークの端末から接続できる設定で稼働中」に分け、
    ファイアウォール等による到達性は保証しない旨の注記を追加。バインド
    選択肢の文言を「このPCのみ（127.0.0.1）」「同じネットワークの端末
    （0.0.0.0）」に変更（初期値は変更なし）。判定はプレーンな純関数
    `connectivityScope`（`connectivityScope.ts`）に切り出し、vitest で
    表テスト + カウンタープルーフを追加。
  - `banto-serve`（LANサーバ単体起動バイナリ）の起動時ログも同じ
    修正の対象（`BANTO_BIND` をloopbackに上書きした場合に誤ってLAN URLを
    印字していた）。
  - オーナーレビュー対応（2026-09-28）: 状態表示とQR選択のloopback判定が
    ずれていた問題を修正。`127.0.0.2`（`127.0.0.0/8` のうち代表アドレス
    以外）は状態表示では`'lan'`扱いのまま、QRは`!url.includes('127.0.0.1')`
    という部分文字列一致で選んでいたため、loopbackのURLをLAN用QRに選んで
    しまっていた。`localhost`/`::1` は逆に状態は`'local'`なのにQRは表示
    されていた。`connectivityScope.ts` に単一の loopback 判定
    （`isLoopbackHost` — IPv4 `127.0.0.0/8` 全域・IPv6 loopback・
    `localhost` を正しく判定）を用意し、状態表示（`connectivityScope`）と
    QR選択（`pickPrimaryLanUrl`）の両方がそれを使うようにした（判断: バック
    エンドに loopback フラグを追加する案も検討したが、入力はフロント側で
    完結して判定できるため、状態のJSONは変更していない）。表テスト + 反証
    (旧実装に戻すと落ちる) を追加。
  - オーナーレビュー対応（2026-09-28）: `lan_urls(port)` の互換テストが
    実機のNIC構成に依存していた問題を修正。インターフェース列挙とURL
    組み立てを分離し、固定fixtureでテストするように変更（反証も追加）。
  - オーナーレビュー対応（2026-09-28、3巡目）: 角括弧付きのIPv6ワイルド
    カード（`bind = "[::]"`）を正規化せずURLを組み立てていた問題を修正。
    `start`のリスナーはこの値を有効な待受アドレスとして受け付けるが、
    `"[::]".parse::<IpAddr>()`は失敗するため未知の文字列扱いのfallbackに
    落ち、`["http://[::]:8721"]`という未指定アドレスそのものを返して
    いた（未指定アドレスは接続先に使えない、RFC 4291 §2.5.2）。
    `banto_server::server`に`parse_bind`を追加し、パース前の前後空白
    除去・`[...]`除去・IPv4マップ済みIPv6アドレス（`::ffff:127.0.0.1`等）
    のIPv4への正規化を行うようにした（この正規化自体は以降も残る —
    IPv4マップ済みIPv6アドレスはIPv4として扱われる）。
  - **オーナー判断（2026-09-29、4巡目レビュー後）: IPv6の待受は当面、
    接続先URL・QRの案内対象から外した。** 3巡目の修正でIPv6のwildcard
    （`::`）にloopback + 非loopback IPv4・IPv6の両方を案内するように
    したところ、4巡目のレビューで実装のバグが2件見つかった:
    (1) `start`は`IPV6_V6ONLY=0`を設定しないため、Windowsでは`::`バインド
    がIPv4接続を受け付けず、IPv4のURLを案内すると誤案内になる。
    (2) ゾーンIDの無いリンクローカルIPv6（`fe80::/10`）はどの経路からも
    実際には接続できず、NIC列挙からQRに選ばれてしまう経路があった。
    IPv6を正しく案内し続けるには待受側のdual-stack対応など追加の設計判断
    が要ること、かつこのアプリはIPv6経路を他に何もサポートしていないこと
    から、IPv6固有の案内ロジックを都度直し続けるより「IPv6には今は案内
    しない」方針に倒した方が単純で安全と判断した。
    - `banto_server::lan_urls_for_bind`はIPv4のみを案内する
      （loopback・`0.0.0.0`・特定IPv4）。bindがIPv6（loopback・wildcard・
      特定アドレスいずれも）または解析できない文字列のときはURLを一切
      返さない（生の文字列をそのままURLにしていた旧fallbackも廃止 —
      接続先として使えないURLを案内しないため）。IPv6のNIC列挙・
      dual-stack案内・リンクローカル除外の実装は削除し、コードを縮小。
    - 画面側（`connectivityScope.ts`）も`isLoopbackHost`/
      `isUnspecifiedHost`/`pickPrimaryLanUrl`をIPv4専用に単純化し、
      新設の`isIpv4Bind`でIPv6バインドを判定して「IPv6の待受は接続先の
      案内対象外」という専用の状態文言・注記を表示し、URL一覧・QRは
      出さないようにした（初期値は変更なし）。
    - 固定fixtureの表テスト・反証（Rust・フロント双方）をIPv4専用の設計に
      合わせて全面的に更新。

- fix(admin-core, banto-admin-services, banto-server, admin-template): 監査ログ画面の
  縮小コピー（`AuditLogWindow`）に残っていた #243 と同じ欠陥を直し、ブロックの合間の
  行の増減で重複・欠落しないよう**境界（`asOfId`）付きのブロック読み込み**を入れる
  （#248、[ADR-0015](docs/adr/0015-snapshot-list-resource.md)）。**派生アプリへの影響:
  API の破壊的変更は無い（追加のみ）。ただし監査ログ画面と Tauri の `audit_log_list`
  コマンドは組で更新すること**（新しい画面は応答の `asOfId` を必須とする）。
  - `@banto/admin-core`（追加）: `SnapshotListResource` / `createSnapshotListResource(fetcher,
options)` / `SNAPSHOT_BOUNDARY_MISMATCH_MESSAGE` と型 `SnapshotListFetcher` /
    `SnapshotListRequest` / `SnapshotListResult` / `CreateSnapshotListResourceOptions`。
    取得関数を注入で受け取り（`DataProvider.getList` は変えない）、世代の最初の応答の
    境界を後続のブロックに渡す。境界が決まるまで要求は 1 本だけ。同じ境界の総件数が
    変わったら失効（`expired`）として続きを読まず、`refresh()` で新しい世代にする。
    失敗はブロック単位（`failedBlocks` / `error`）、`{0, 0}` からも回復、応答しない
    要求は `requestTimeoutMs`（既定 30 秒）で失敗にして `AbortSignal` を中断、新しい
    世代は処理中の要求を中断し、世代の違う応答は捨てる。`totalCount` は未取得のあいだ
    `null`（「未取得」「取得失敗」「正常な 0 件」を区別できる）。応答の任意の
    `deletionEpoch` が世代の最初と違っても失効にする。`WindowedListResource`
    の公開 API・挙動は変えていない（内部の小さい判断を `blockFetch.ts` へ共有化）。
  - `banto-admin-services`（追加）: `AuditLogService::list_as_of(params, as_of_id)` と
    `AuditLogList`（`rows` / `totalCount` + `asOfId`）。境界の決定・行・件数を 1 つの
    読み取りトランザクションで行う（PostgreSQL は `REPEATABLE READ, READ ONLY`）。
    `list(params)` の型と結果は従来どおり。並びは `ColumnMap` の一意キー `id` で
    一意（同じ時刻の行も `id` の順。SQLite / PostgreSQL の両方でテスト）。
    **削除の世代**（`AuditLogList::deletion_epoch` / `deletionEpoch`、定数
    `DELETION_EPOCH_KEY` = `settings` の `audit.deletion_epoch`）: `prune` は削除を
    1 つのトランザクションで行い、行を消したときは同じトランザクションで世代を
    1 進める（行数の上限の削除は件数を数える `SELECT` と削除を 1 つの文にまとめた）。
    一覧は行・件数と同じ読み取りトランザクションでそれを読んで返す。PostgreSQL で
    小さい `id` の遅れたコミットと同じ件数の削除が重なっても、件数は同じまま集合が
    入れ替わったことを検出できる（#256 レビュー）。マイグレーションは不要。
  - `banto-server`: `POST /api/audit-log/list` が任意の `?asOfId=` を受け取り、応答に
    `asOfId` と `deletionEpoch` を足す（`rows` / `totalCount` は従来どおり）。**`asOfId` 付きの取得では
    保持期間の削除を走らせない**（上限に張り付くと 2 ブロック目以降がいつも失効する
    ため。banto-industrial #448 / #464 と同じ）。不正な `asOfId` は 400 `bad_request`。
    admin 限定は変えていない。
  - admin-template: Tauri の `audit_log_list` に任意の `asOfId` 引数（REST と同じ
    挙動）。`listAuditLog(params, asOfId?, signal?)` は `AuditLogList` を返す。監査ログ
    画面は `createSnapshotListResource` に置き換え、読み込み失敗の表示・常に押せる
    「再読み込み」・失効の説明・「未取得」「取得失敗」「0 件」の出し分けを追加
    （i18n キー 7 件を ja / en に追加）。
  - banto-industrial（chronogazer / banto-hub）: 自前の `AuditLogService` と
    `blockCache.ts` を持ち、banto の監査ログ API・`AuditLogService` は使っていない
    ため影響なし。`auditBlocks.ts` の失効判定も件数だけに頼っているが、どちらも
    SQLite（書き込みが 1 本ずつで遅れたコミットが無い）なので実害は無い。
    PostgreSQL に移すときは削除の世代が要る。`@banto/admin-core` を上げたあと、`blockCache.ts` /
    `auditBlocks.ts` を `SnapshotListResource` に置き換えるかは任意。

## [1.7.3] - 2026-09-28

**v1.7.3 — 一覧のページングの重複・欠落を直す修正。派生アプリへの影響: 一覧の並びが変わりうる（API の破壊的変更は無い）。**
`banto-storage` の `ORDER BY` に一意キー（既定 `id`）を足すようになり、
`LIMIT`/`OFFSET` を使う一覧で同じ値の行が多い列でも重複・欠落しなくなる。
並べ替えの指定が無いときは一意キーの昇順（従来と同じ向き）。InMemory の
`DataProvider` と grid の client sort も同じ規則にそろえた。追加 API:
`ColumnMap::unique_key` / `without_unique_key` / `unique_key_column`、
`WindowedListResource` の `failedBlocks` / `requestTimeoutMs`。あわせて、
`systemInfoStore.available` がモジュール読み込み時に固定される不具合の
修正と、Dependabot 依存更新を含む。

- 依存更新（Dependabot・#200/#201/#202）: pnpm/action-setup / taiki-e/install-action
  / uuid / npm minor-patch グループ（@playwright/test・eslint・prettier・
  typescript-eslint・vite・jsdom・@lucide/svelte・@inlang/paraglide-js・
  @inlang/plugin-m-function-matcher）。
- fix(admin-template): `systemInfoStore.available` がモジュール読み込み時に
  1 回だけ判定され、`bantoReady` がモードを `'server'` にする前に評価される
  と `false` のまま固定される問題を修正（#244）。System Info のカードが
  出ず、読み込みの effect も走らなかった（E2E 11a がモジュール評価順次第で
  落ちる原因）。`available` をゲッターにして読むたびに再評価する。回帰
  テストを追加（`systemInfoStore.test.ts`、admin-template に vitest 一式を
  新設）。
- fix(banto-storage, admin-core): 一覧のページングで行が重複・欠落する問題と、
  `WindowedListResource` が失敗から回復できなくなる問題を修正（#243）。
  **派生アプリへの影響: 一覧の並びが変わりうる**（API の破壊的変更は無い）。
  - `banto-storage`: `append_order_by`（`apply_list_params`）は `ORDER BY` の
    最後に一意キーを、最後の並べ替えと同じ向きで足す（すでにその列で並べて
    いれば足さない）。並べ替えの指定が無ければ一意キーの昇順で並べる（従来は
    `ORDER BY` 無し。SQLite の rowid 順・InMemory の挿入順と同じ向き）。同じ値の
    行が多い列で `LIMIT`/`OFFSET` を使うと、PostgreSQL では実際にブロック間で
    重複・欠落していた（3000 行・3 値の列で 771 行）。
  - 一意キーは既定で `ColumnMap` に登録された `id`。**`id` が一意でない
    `ColumnMap` は `.without_unique_key()` で外す**か、別の列を
    `.unique_key("field")` で宣言する（追加 API。`unique_key_column()` で確認
    できる）。`id` を登録していない `ColumnMap` は従来どおり（一意キー無し）。
  - `WindowedListResource`: 失敗をブロック単位で持つ（追加: `failedBlocks`。
    `error` はまだ回復していない最新の失敗で、別のブロックの成功では消えない。
    `setParams()` で消え、`refresh()` では再取得が成功するまで残る）。取得世代に
    総件数がまだ無い間は、表示範囲が `{0, 0}` でも先頭ブロックを取りに行く
    （最初の取得の失敗や 0 件の後に、`refresh()`・通知・絞り込みの解除が要求を
    出さなかった）。`setParams()` は最後の範囲を自分で取り直す（呼び出し側の
    `ensureRange()` はその要求に合流する）。`ensureRange()` の Promise は、範囲に
    かかる処理中のブロックの完了も待つ。応答しない要求は `requestTimeoutMs`
    （追加オプション、既定 `DEFAULT_WINDOWED_REQUEST_TIMEOUT_MS` = 30 秒）で
    失敗にし、`loading` が降りなくなることを防ぐ。
  - 取得の合間の行の増減による `OFFSET` のずれ（世代のスナップショット境界）は
    `DataProvider.getList` の API 変更を伴うため入れていない。一般の CRUD 画面は
    SSE の `invalidate` で取り直される。
  - admin-template: `ItemsServerGrid` に読み込み失敗の表示と「再読み込み」を追加。
  - **並びの決まりを JS 側にもそろえた**（レビュー対応）: InMemory の
    `DataProvider` は同順位の行を `idField`（既定 `id`）で最後の並べ替えと同じ
    向きに並べ、並べ替えが無ければ `idField` の昇順で返す（従来は挿入順）。
    grid の client sort（`sortRows`）も同順位の行を行の `id`（無ければ新しい
    第 4 引数 `getRowId`。`BantoGrid` は自分の `getRowId` を渡す）で同じ向きに
    並べる（従来は元の配列の順。並べ替えが無いときは従来どおり配列の順）。
    SQL・InMemory・grid の 3 つが共通の fixture
    （`crates/banto-storage/testdata/list-order-parity.json`）で一致を確かめる。
    **派生アプリへの影響: クライアントモード・InMemory でも、同じ値の行の並びが
    変わりうる**（降順では `id` の大きい行が先）。未知の列の並べ替え（SQL は
    `ColumnMap` に無い列、grid は列定義に無い列、InMemory はどの行にも無い
    フィールド）は、向きを決める前に 3 つとも除く。
  - `WindowedListResource`（レビュー対応）: `getList` が同期的に throw しても、
    処理中の記録が残って `loading` が降りなくなることは無い（記録を先に作って
    から要求を始め、同期の throw は reject した Promise として扱う）。通知
    （`notifier`）の throw や、形の崩れた応答（`rows` が配列でない・`totalCount`
    が 0 以上の整数でない・`totalCount` や書き込み先の末尾が配列の長さの上限
    `2 ** 32 - 1` を超える）もそのブロックの失敗として扱い、状態を取り残さない
    （公開する `totalCount` は常に配列の長さとして有効な値に保つ）。

## [1.7.2] - 2026-09-26

**v1.7.2 — セッション失効（強制ログアウト・パスワード変更・降格）を、開いている画面に即座に伝える修正。破壊的変更は無い。**
`admin-core` の `EventProvider`（SSE）が、失効したセッションで再試行を止め、
`/api/auth/check` の `200 false` でもトークンを消すようになった。**開いている
画面をログイン画面へ移すには、保護ルートのレイアウトに `onSessionEnded` の
購読を 1 行足す**必要がある（下記参照）。足さない場合も、失効したセッションでの
API はサーバーが `401` で拒否するので認可は破られないが、画面への反映は次に
ルートガードが再評価されるとき（再読み込みや明示的な `invalidateAll()` など）に
なる。同じレイアウトの中の通常の画面遷移だけでは、ログイン画面へ移ることは
保証されない（SvelteKit はレイアウトの `load` を再実行しない場合がある）。

- fix(admin-core): 失効したセッションで、SSE（`/api/events`）が再試行を続け、
  `/api/auth/check` の `200 false` でもトークンが残る問題を修正（#241）。
  - `check()`（`createHttpAuthProvider`）は、`401` に加えて `200 false`（失効が
    確認できた）でも保存しているトークンを消す（Remember me の localStorage も）。
    消すのは確認したトークンがまだ保存されているときだけ（確認中に新しくログイン
    したトークンは消さない）。`500`・到達不能では従来どおり消さずに reject する。
  - SSE のクライアントは、再接続が `401` なら、そのトークンでの再試行をやめ、
    別のトークン（再ログイン）が現れるまで要求しない。`500`・到達不能・
    ストリームの終了は従来どおり 3 秒ごとに再試行する。
  - `connectEvents` は SSE の `401` を受けると `check()` で確認し（ここで
    トークンが消える）、`false` のときだけ新しい `onSessionEnded` の購読者に
    知らせる。SSE は失効したトークン・消えたトークンごとに 1 回だけ知らせ、重なった
    確認は、先に通知したあとなら通知しないので、同じ失効の通知は 1 回。確認の
    途中で届いた新しい知らせは、その確認の結果（`valid` を含む）では打ち消さず
    もう一度確認する（#242 の再レビュー対応）。画面の遷移で失効に気付いた経路は
    ルートガードが自分でログイン画面へ移し、トークンの消去は確認したトークンに
    限るので、2 つの経路が互いを巻き戻さない。
  - 確認が照合できない（`500`・到達不能・10 秒応答なし）ときは、失効した
    トークンでの SSE の再送は止めたまま、確認だけを 1 秒から倍々（上限 30 秒）の
    間隔で再試行する（`createSessionEndConfirmation`）。10 秒を過ぎて届いた
    `200 false` はトークンを消し、次の再試行がトークン無しで（要求を送らずに）
    失効を確定して知らせる。`confirmSessionEnded` の戻り値は
    `'ended' | 'valid' | 'unknown'`。
  - 別のタブが Remember me の共有トークン（localStorage）を先に消した場合:
    SSE は再接続のときに「使っていたトークンが消えた」ことを検知し
    （`EventSubscriptionHooks.onTokenCleared`）、同じ確認に渡すので、後のタブも
    ログイン画面へ移る。初回のログイン前の待機と、新しいログインによる置き換えは
    これに当たらない。
  - 購読者がいないとき（最初の保護ルートの読み込み中・ログイン画面）に確定した
    失効は覚えておき、次に `onSessionEnded` を購読したときに `check()` で確認し
    直してから知らせる（#242 の 3 回目のレビュー対応）。確認し直すので、その間に
    新しくログインしていれば古い失効では追い出さない。購読の呼び出しの中では
    購読者を呼ばない（`$effect` の中から購読してよい）。
  - **派生アプリ**: タグを上げるだけで、再試行の停止とトークンの消去は効く。
    **開いている画面をログイン画面へ移すには、保護ルートのレイアウトに
    `onSessionEnded` の購読を 1 行足す**（admin-template は
    `routes/(app)/+layout.svelte` の
    `$effect(() => onSessionEnded(() => void invalidateAll()));`）。ルートガード
    （`resolveProtectedSession`）が再実行され、ログイン画面（公開閲覧が ON なら
    閲覧者セッション）へ移る。足さない場合、画面への反映は次にルートガードが
    再評価されるとき（再読み込みや明示的な `invalidateAll()` など）になり、同じ
    レイアウトの中の通常の画面遷移だけではログイン画面へ移ることは保証されない
    （失効したセッションでの API は、サーバーが `401` で拒否する）。
    `EventProvider` を自前で実装している場合、`subscribe` の第 2 引数
    （`EventSubscriptionHooks`、任意）は無視してかまわない。`connectEvents` の
    戻り値の関数は、購読の解除と一緒に確認の再試行も止める。
  - E2E: 別のブラウザで Remember me ログインした閲覧者の画面が、管理者による
    パスワードのリセットのあとログイン画面へ移り、トークンが消え、SSE の再試行が
    止まることを確かめるシナリオ 13b と、同じブラウザの 2 つのタブで Remember me の
    トークンを共有し、片方が消したあと両方がログイン画面へ移ることを確かめる
    シナリオ 13c、最初の保護ルートの読み込み中（レイアウトが購読を始める前）に
    失効が確定してもログイン画面へ移ることを確かめるシナリオ 13d を追加。

## [1.7.1] - 2026-09-25

**v1.7.1 — グリッドの初回クリック取りこぼしの修正と、`AuthState::revalidate` の公開。破壊的変更は無い。**
v1.7.0 から上げるだけで直り、`@banto/grid-svelte` を使っている派生アプリの
追従作業は不要。`revalidate` の公開は可視性を広げるだけの追加で、派生アプリは
自前の長時間ストリームの再検証に使える（使わなければ変更不要）。

- feat(banto-server): `AuthState::revalidate` を `pub` にした（#239）。
  `authenticate` と同じ照合（再バインドの扱いを含む）をしつつ、無操作期限
  （idle）のタイマーを延ばさない再検証で、`/api/events` の定期再検証
  （#231）が使っているのと同じもの。派生アプリが自前の長時間ストリーム
  （banto-industrial の `/api/tag-stream`・`/api/v1/stream`、
  banto-industrial#430）で同様の再検証をできるようにするための公開。破壊的
  変更ではない（既存の可視性を広げるだけ）。

- fix(grid): グリッドの下端が画面の外に出ているとき（画面を開いた直後に多い）、
  行をクリックするとセルは選択されるのに `onRowClick` が呼ばれない問題を修正
  （#236）。セルの `pointerdown` でグリッドにフォーカスを移す際、グリッドを
  見せようとページがスクロールし、ボタンを離した位置が別の要素になって `click` が
  セルに届いていなかった。フォーカスの移動を `preventScroll` にした（キー操作での
  選択移動のスクロールは従来どおり）。v1.6.0 以前からある挙動で、#222〜#227 の
  変更は原因ではない。単体テスト（読み込み直後・再取得中のクリック）と、ユーザー
  一覧を開いた直後のクリックで編集パネルが開く E2E を追加。

## [1.7.0] - 2026-09-24

**v1.7.0 — セッション失効・添付ストレージの堅牢化とグリッド操作の安定化リリース。**
v1.6.0（2026-09-14）以降の PR #222〜#234（12 件、#204/#205/#206/#207/#208/#209/
#210/#211/#212/#213/#214/#231）をまとめる。

**破壊的変更（派生アプリはタグを上げる前に確認）**:

- **`banto_server::AuthState` の全コンストラクタ（`new`/`with_policy`/
  `with_policies`）が `SessionValidation` を必須引数に取るようになった**（#204）。
  タグを上げると既存の呼び出しはコンパイルエラーになる。**実アカウントを持つ
  アプリでは、アカウントと照合する `SessionValidation::Lookup` を組み込む。**
  `SessionValidation::DisabledNoRevocation` はアカウントの保存先を持たない
  テスト・公開閲覧専用サーバ向けで、削除・降格・パスワード変更によるセッション
  失効は行われない（コンパイルエラーを消すためだけに選ばないこと）。移行手順は
  下記 #204 の項目に手順 1〜6 で記載。
- **PostgreSQL では環境変数 `BANTO_ATTACHMENTS_DIR` が必須になった**（#208）。
  未設定だと `banto-serve` は起動しない（作業ディレクトリ基準の既定値は廃止）。
  SQLite は変更なし。移行手順（旧保存先からのコピー）は下記 #208 の項目に記載。

- feat(forms/settings): 保存型の画面で未保存の変更を示し、保存せずに離れようとしたら
  確認する（#214、P2）。対象は商品の新規作成・詳細、設定の「サーバ・接続」
  「セキュリティ」と「アカウント」のパスワード変更。未保存の間は保存ボタンの横に
  「未保存の変更があります」を出し、商品フォームには「一覧へ戻る」（＝取り消し）、
  設定には「変更を取り消す」を足した。「サーバ・接続」「セキュリティ」には、
  「保存して適用」を押すまで反映されない（外観・言語はすぐ反映される）ことを短く書いた。
  確認は既存の削除確認と同じ `window.confirm`。再読み込み・タブを閉じるは
  ブラウザ標準の確認、Tauri のウィンドウを閉じるときも確認する（未保存の間だけ
  close-requested を購読。capability に `core:window:allow-destroy` を追加）。
  変更なし・値を元に戻した・保存に成功した・取り消した後は確認しない。保存中の
  離脱は確認し、離脱後に保存が終わっても元の画面へ引き戻さない。ログイン画面への
  移動（ログアウト・セッション失効）は確認しない。ドラフトの復元はしない（保存先・
  古いドラフト・複数タブの扱いが要るため、確認のみ）。

  **`@banto/forms` の追加 API**（破壊的変更なし）: `guardUnsavedChanges(options)`
  （コンポーネント初期化中に呼ぶ）、`hasUnsavedChanges()`（リアクティブ。どれか
  1 つでも未保存なら `true`）、`UnsavedChangesNotice`（未保存マーカー）、
  `FormStore.markClean()`（今の値を「保存済み」にする）。判定表は純関数
  `decideLeave` / `runLeaveCheck` で公開。パッケージは SvelteKit に依存しないため、
  `beforeNavigate` は呼び出し側が渡す。同じ画面に複数のガードがあっても、確認は
  1 回だけ出る。`guard.canAutoNavigate` は、離脱を承認して遷移中の間（遷移先の
  読み込み中を含む）とアンマウント後に `false` になり、遷移が中止・失敗すると
  `true` に戻る。保存後の自動遷移はこれを見て行う（`guard.leaving` /
  `guard.disposed` も個別に読める）。

  **保存済みの値を読み込んで下書きと比べる画面**（「サーバ・接続」「セキュリティ」）は、
  保存済みの値が取れるまで入力と保存を無効にし、取得に失敗したら「再読み込み」を出す。
  取得前の下書きは比べる相手がないため、編集を許すと未保存として検知できない。
  派生アプリで同じ作りの画面を守るときも、同じようにすること。

  **派生アプリでの使い方**（タグを上げたあと、保存型の画面ごとに）:

  ```ts
  import { beforeNavigate, goto } from '$app/navigation';
  import { base } from '$app/paths';
  import { guardUnsavedChanges } from '@banto/forms';

  const guard = guardUnsavedChanges({
  	isDirty: () => store.isDirty, // 自前の下書きなら「下書き !== 保存済みの値」
  	isSaving: () => saving, // 保存中も離脱を確認する
  	beforeNavigate,
  	message: () => '保存していない変更があります。変更を破棄してこの画面から移動しますか？',
  	isForced: (nav) => nav.to?.url.pathname === `${base}/login` // ログアウト等は確認しない
  });

  // 保存に成功したら、移動の前に「未保存でない」状態にする（保存中フラグも先に下ろす。
  // 立ったままだと、この goto にも確認が出る）
  store.markClean(); // FormStore の場合。自前の下書きは保存済みの値に揃える
  // 利用者が別の画面を選んだあと（遷移先の読み込み中も含む）は、保存後の自動遷移をしない
  if (guard.canAutoNavigate) await goto(`${base}/list`);
  ```

  マーカーは `<UnsavedChangesNotice pending={guard.pending} label="未保存の変更があります" />`。
  admin-template では `$lib/unsavedChanges.ts` が `beforeNavigate`・文言・
  `isForced` を束ねた薄い包みなので、これを写して使うのが早い。Tauri の
  ウィンドウ終了も確認するなら、`$lib/banto/windowCloseGuard.ts` と
  `(app)/+layout.svelte` の `$effect`（`hasUnsavedChanges()` が `true` の間だけ
  `guardWindowClose` を登録）を写し、capability に `core:window:allow-destroy`
  を足す（close-requested を JS で購読すると、閉じる処理を JS の `destroy()` が
  行うため。足さないと未保存の間はウィンドウが閉じられなくなる）。

- fix(attachments): `BANTO_DB` が PostgreSQL の接続 URL のときも、その文字列を
  ファイルパスとみなして添付の保存先を作っていた問題を修正（#208、P2）。同じ
  サーバーの別の DB（`…/banto_a` と `…/banto_b`）が同じ保存先を共有して、
  id が同じ添付の本体を上書きしていた。パスワードを変えると保存先が変わって
  既存の添付を見失い、保存先のパスには接続の資格情報が入っていた。
  - **PostgreSQL では新しい環境変数 `BANTO_ATTACHMENTS_DIR` が必須**。その下に
    DB ごとのサブディレクトリ `pg_<ホスト>_<ポート>_<DB名>_<ハッシュ16桁>` を作る
    （ユーザー名・パスワードは含めない。変えても保存先は変わらない。ホスト名の
    書き方 `localhost`/`127.0.0.1`、ポート、DB 名を変えると別の保存先になる）。
    **未指定なら `banto-serve` は起動しない**（作業ディレクトリ基準の既定値は
    作らない）。**SQLite は変更なし**（DB ファイルの隣の `attachments`。
    `BANTO_ATTACHMENTS_DIR` は使わず、設定されていれば警告だけ出す）。
  - **本体を上書きしない**: 本体は `create_new` で書き、同じ id のファイルが
    既にあればアップロードを失敗させる（行も残さない）。
  - `banto-serve` の起動ログ（`DB at …`）と、`postgres` feature 無しで PostgreSQL
    URL を渡したときのエラーから、接続の資格情報を除いた（`db::display_target`）。
    形が曖昧な URL（資格情報にエスケープされていない `?`/`#`/`/`/`@` がある等）や、
    スキームの誤った接続文字列は、入力を含まない固定の表記（`postgres://<redacted>` /
    `<redacted>`）で表示する。
  - 追加 API（`banto-attachments`）: `base_dir_for_target` / `postgres_storage_key` /
    `sqlite_base_dir` / `legacy_base_dir`、`AttachmentsService::import_legacy_files`
    と `LegacyImportReport`。`admin-template-core`: `db::display_target`。既存の
    API の変更は無い。

  **移行手順**（PostgreSQL で `banto-serve` を動かしていた場合。SQLite は不要）:
  1. 添付の保存先にするディレクトリを決め、`BANTO_ATTACHMENTS_DIR` に設定する
     （絶対パスを推奨。相対パスは作業ディレクトリ基準になる）。
  2. **これまでと同じ作業ディレクトリ・同じ `BANTO_DB`** で起動する。起動時に、
     旧保存先（作業ディレクトリ下の、接続 URL から作られた `postgres:` /
     `postgresql:` で始まるディレクトリ）から、その DB の添付を新しい保存先へ
     **コピー**する。各ファイルは DB に記録した sha256 と照合し、一致したものだけ
     移す（旧保存先は複数の DB で共有されていたため、別の DB のファイルや上書き
     されたファイルは移さない）。旧保存先のファイルは成功しても失敗しても**消さない**。
     コピーは処理ごとに一意な一時ファイルに書いてからハードリンクで確定するので、
     複数のプロセスが同時に移行しても、既存のファイルを上書きせず、書きかけの
     ファイルも残さない（ハードリンクが使えないファイルシステムでは「失敗」に数え、
     旧保存先に残す）。新しい保存先に既にある本体も sha256 を照合し、DB の値と
     違えば上書きせずに警告として数える。結果は件数でログに出る。移せなかった分
     （サムネイルだけ欠けた分も含む）は、原因を直して再起動すれば再試行される
     （移行済みの分は飛ばす）。旧保存先は**いまの** `BANTO_DB` から求めるので、
     以前ユーザー名やパスワードを変えていて旧保存先が複数あるときは、古いほうの
     中身をいまの旧保存先へコピー（上書きしない）してから再起動する。
  3. 同じ接続先の DB をすべて起動し終え、添付が開けることを確かめたら、旧保存先の
     ディレクトリを手で消す（ディレクトリ名に接続の資格情報が入っている）。
     「別の DB のファイル」が残った添付は、#208 の上書きですでに本体が失われて
     いる可能性がある。
  - **派生アプリ**（`banto-attachments` をタグで使い、自前で `AttachmentsService::new`
    を呼ぶアプリ）: PostgreSQL で動かすなら、保存先を `base_dir_for_target` で
    求め、旧保存先がある場合は `import_legacy_files` を起動時に呼ぶ（`banto-serve.rs`
    の該当箇所が手本）。SQLite だけなら対応は不要。

- fix(auth): ユーザーの削除・降格・パスワード変更・パスワードリセットで既存の
  セッションが失効しなかった問題を修正（#204、P1）。`users.auth_epoch`（認証の世代、
  migration `0007`）を追加し、セッションを確立時の「行 id + 世代」に結び付けて、
  REST（`require_auth`）と Tauri（`require_role`）の両経路で**要求ごとに DB と照合**
  する。アカウントが無い・世代が違えば失効（401）、一致すれば DB の今のロールで
  認可する。変更はどちらの経路から行っても、他方の経路・別プロセス・Remember me の
  セッションにも効く。自分のパスワード変更では、変更した当のセッションだけ残る
  （[ADR-0014](docs/adr/0014-account-bound-session-revocation.md)、conventions §6）。
  **Rust API の破壊的変更（タグを上げると必ずコンパイルエラーになる）**:
  `banto_server::AuthState` のすべてのコンストラクタ（`new`/`with_policy`/
  `with_policies`）が `SessionValidation` を**必須の引数**に取る（既定値は無い）。
  `SessionValidation::Lookup`（アカウントと照合する。実アカウントでは唯一の選択肢）か、
  `SessionValidation::DisabledNoRevocation`（照合しない＝従来の挙動。アカウントの
  保存先を持たないテスト・公開閲覧専用サーバのためだけ）を名前で選ぶ。ほかに
  `banto_admin_services::users::UserIdentity` に `auth_epoch` を追加、
  `UsersService::change_password` が新しい世代（`i64`）を返す、
  `banto_server::LoginOutcome` に `Unavailable` を追加（`POST /api/auth/login` が
  503 を返し得る）。`/api/auth/{check,identity}` は照合中の DB エラーを 500 で
  返す。

  **フロントエンド（`@banto/admin-core`）の挙動変更**: `AuthProvider.check()` は、
  セッションが無効と**確認できたとき**（トークン無し・`401`・`200 false`）だけ
  `false` を返し、サーバーが照合できなかったとき（`500`・接続不能）は
  `ProviderError` で**reject** する（従来は `false`。一時的な DB エラーで
  ログイン画面へ飛ぶ・閲覧公開 ON なら閲覧者トークンで元のトークンを上書きする、
  が起きていた）。保護ルートの判断は新しい `resolveProtectedSession(auth)` に
  まとめた（`'session' | 'publicViewer' | 'login'` を返し、照合できなければ
  reject。reject 時は `status()`・`enterPublicViewer()` を呼ばず、トークンにも
  触れない）。admin-template の `(app)/+layout.ts` は reject を 503 のエラー画面
  （新設の `routes/+error.svelte`、再試行ボタン付き）にし、`panel/[id]` は
  「確認できませんでした」を表示する。Tauri の `auth_check` も DB エラーは
  `Err`（reject）で、同じ区別になる。

  **派生アプリの移行手順**（`banto-server` をタグで使い、`users` テーブル・
  サービス・`src-tauri` を自前で持つアプリ）: タグを上げると `AuthState::new(verifier)`
  などの呼び出しが**コンパイルエラー**になる。そこで、**照合を組み込む**（手順 1〜5）
  か、**明示的に無効化する**（`SessionValidation::DisabledNoRevocation` を渡す。
  失効は起きないまま。実アカウントを持つアプリでは選ばない）かを選ぶ。

  1. **マイグレーション**: 両方の方言に 1 本ずつ足す（既存の行は 0 で始まる。
     セッションはメモリにしか無いので既存セッションの移行は不要）。
     SQLite: `ALTER TABLE users ADD COLUMN auth_epoch INTEGER NOT NULL DEFAULT 0;`
     / PostgreSQL: `ALTER TABLE users ADD COLUMN auth_epoch BIGINT NOT NULL DEFAULT 0;`
  2. **ユーザーサービス**（自前の `users.rs` を持つ場合。`banto_admin_services` の
     `UsersService` を使うなら不要）: `UserIdentity` に `auth_epoch` を持たせ、
     `verify`・`get_by_username` の `SELECT` と作成時の `RETURNING` で読む。
     ロール変更（`auth_epoch = auth_epoch + CASE WHEN role = ? THEN 0 ELSE 1 END`）・
     パスワード変更・パスワードリセットの **`UPDATE` と同じ文で**増やす。
     パスワード変更は `RETURNING auth_epoch` で新しい世代を返す。
  3. **REST の `AuthState`**: `AuthState::new(verifier, SessionValidation::lookup(lookup))`
     にする。`lookup` はユーザー名から `SessionAccount { identity（今のロール）,
stamp: SessionStamp { account_id: 行 id, auth_epoch } }` を返す（無ければ
     `Ok(None)`、DB エラーは `Err`。ログイン時は入力どおりのユーザー名で呼ばれるので、
     ユーザー名を正規化する検証関数なら lookup も同じ正規化をする）。
     `banto_admin_services::UsersService` なら
     `banto_server::routes::user_auth_state(users, audit)` で済む。テストで固定の
     検証関数を使う箇所は `SessionValidation::DisabledNoRevocation` でよい。
  4. **REST のハンドラ**: `require_auth` の**外**でトークンから本人を引く箇所
     （自前の `change-password` など）は `auth.identity_for(token)` をやめ、
     `auth.authenticate(token).await?` を使う。`require_auth` の後ろの
     `identity_for`・自前のロールガードはそのままでよい（照合のたびに今の値へ
     書き戻される。ガードは `req.extensions()` の `AuthenticatedSession` も読める）。
     初期セットアップで作ったアカウントをそのままログインさせる箇所は
     `issue_token` を `issue_account_token(SessionAccount { .. }, false)` に替える
     （世代の無いトークンは拒否される）。自分のパスワード変更の後、そのセッションを
     残すなら `new_epoch == stamp.auth_epoch + 1` のときだけ
     `auth.rotate_session_epoch(token, stamp, new_epoch)` を呼ぶ。
  5. **`src-tauri`**（banto の型では強制できないので、ここは移行手順どおりに行う）:
     ウィンドウのセッションを `Mutex<Option<UserIdentity>>` から admin-template の
     `DesktopSession`（`Account` / `AuthDisabledLocal` の enum）に替える。こうすると
     セッションを作る箇所・読む箇所がすべてコンパイルエラーになり、種類の選択と
     照合の通し忘れを型で拾える。`require_role` の先頭で `current_session` を通し、
     `Account` は `users.get_by_username` で読み直して行 id と `auth_epoch` が
     一致しなければキャッシュを消して `Unauthorized`、一致すれば**読み直した値**
     （今のロール）で判定する。`AuthDisabledLocal` はログイン不要モードが今も ON かを
     読み直す（OFF なら消す）。合成セッションを `id == 0` のような値で判定しない。
     キャッシュの書き換えは、読む前の値と比べてから行う。`auth_check`・
     `auth_identity` も同じ照合を通す `async` コマンドにし、`change_own_password` は
     新しい世代へキャッシュを付け替える（合成セッションからは `Forbidden`）。
     admin-template の `DesktopSession` / `current_session` / `require_role` /
     `change_own_password`（`apps/admin-template/src-tauri/src/lib.rs`）をそのまま
     写せる。組み込みサーバの `rest_auth` も手順 3 の状態で作る。
  6. **フロントのルートガード**（`@banto/admin-core` を更新すると `check()` が
     reject し得るようになる）: `(app)/+layout.ts` をコピーして持っている場合は、
     `check()` → `status()` → `enterPublicViewer()` の手書きの分岐を
     `resolveProtectedSession(getAuthProvider())` に置き換え、reject は
     `/login` への遷移にも閲覧者への切り替えにもせず、エラー画面と再試行にする
     （admin-template の `(app)/+layout.ts` と `routes/+error.svelte`、メッセージ
     キー `app.sessionCheckFailed.*`・`app.error.*` を写せる）。そのままでも
     reject は SvelteKit の既定のエラー画面になり、トークンは消えない。
     `check()` を直接呼ぶ他の画面（admin-template では `panel/[id]`）も reject を
     「未ログイン」と区別する。

- fix(auth): 失効したセッションで開いたままの SSE（`/api/events`）が通知を受け
  続けた問題を修正（#231、#204 の既知の制約）。開いているストリームは keepalive と
  同じ 15 秒（`banto_server::events::REVALIDATE_INTERVAL`）ごとにセッションを
  照合し直し、アカウントの削除・降格・パスワード変更/リセット・ログアウト・期限切れで
  失効していればストリームを終える（失効から最大 1 間隔）。DB が照合に答えられない
  ときは終えず、次の間隔で照合し直す（#204 の「照合できないときはセッションを残す」）。
  照合は 5 秒（`REVALIDATE_TIMEOUT`）で打ち切り、打ち切りも同じ扱い。次の照合は
  前の照合が終わってから 1 間隔後なので、照合が遅くても通知の配信は止まらない。
  照合中に自分のパスワード変更で付け替えられたセッションは、要求と同じ判断で残る。
  この照合はセッションの無操作期限（idle）を延ばさない（開いたタブが無操作の
  セッションを生かし続けない）。公開閲覧のセッションと
  `SessionValidation::DisabledNoRevocation` は DB を読まず、アカウントの変更では
  終わらない（トークン自体が終わったときだけ終わる）。照合するのは
  `SessionValidation::Lookup` のアカウントのセッションで、開いているストリーム 1 本
  につき 15 秒に 1 回の索引読み。**派生アプリの対応は不要**（`sse_route` の
  シグネチャは同じ。フロントの `createSseEventProvider` は、終わったストリームを
  従来どおり再接続し、失効したトークンは `401` になる）
  （[ADR-0014](docs/adr/0014-account-bound-session-revocation.md)）。

- fix(users): 管理者の同時降格・削除で管理者が0人になる競合を修正（#207）。
  SQLite・PostgreSQLの両方で判定から更新までをDBトランザクションで保護し、
  最後の管理者への変更を拒否する。REST・Tauri共通のユーザーサービスに適用。

- fix(auth-ui): username が `public` の通常アカウントを公開閲覧セッションと
  誤判定する問題を修正（#209）。トークン発行元が返す `publicViewer` 属性で区別し、
  通常アカウントは自身のロールで操作できる。合成セッションのパスワード変更も
  同名アカウントの有無によらず拒否する。サーバー・admin-core の型と、派生側に
  コピーした session store の変更を合わせて取り込む必要がある。

- test(grid): 絞り込み入力の矢印・Tab・Enterをセル操作から分離する既存修正
  （PR #224）に、専用の回帰検証を追加（#213）。入力・条件選択の標準キー操作と
  条件適用を保護し、文字カーソル・フォーカス移動はブラウザーE2Eでも確認する。

- fix(users-ui): ユーザーの保存待ち中に選択を切り替えても、古い応答が現在の
  編集対象を戻さないよう修正（#206）。同じユーザーを選び直した場合や新しい入力も
  保護し、パスワードリセットの応答も後続の選択へ反映しない。削除成功時は
  同じユーザーを選び直していても編集パネルを閉じ、別ユーザーの選択と入力は維持する。

- fix(grid): インライン編集を行IDに結び付け、一覧の再取得・並べ替え・前方行の削除で
  入力が別レコードへ保存される問題を修正（#205）。編集対象が一覧から消えた場合は
  編集を中止する。保存待ち中にクリックした別セルの選択は維持し、サーバー表示の
  編集対象検索は取得済み行に限定する。クライアント・サーバー表示とグループ化、
  遅延保存中の選択、疎配列の回帰テストを追加。
- fix(grid): 保存待ち中に別の編集を始めた際、先行保存の成功・失敗で新しい入力が
  消去・上書きされる問題を修正（#210）。保存結果と確定後の移動を編集セッションに
  結び付け、同じセルを開き直した場合も古い応答が干渉しないようにする。
- fix(grid): 非編集時のTab/Shift+Tabでフォーカスがグリッド内に閉じ込められる
  問題を修正（#211）。ブラウザー標準の順序で見出しボタン・行リンクを経て
  グリッド外へ移動できるようにする。セル間移動は矢印キーを使い、編集中の
  Tab/Shift+Tabによる確定・左右移動は維持する。
  移動先の見出し・絞り込み・行リンクのキー操作が選択セルの編集や移動に
  奪われないよう、セル操作をグリッド本体からのキーイベントに限定する。
- fix(grid): Enter・Tabでの編集確定やEscapeでの取消後にフォーカスが外れ、
  キーボードだけで連続操作できない問題を修正（#212）。保存待ち中に他の要素へ
  移動した場合や新しい編集を始めた場合は、そのフォーカスと選択を維持する。
  商品の更新APIが返した行を次の編集へ反映し、一覧再取得が遅れても異なる列の
  連続保存で直前の変更を古い値に戻さない。
  サーバー一覧の再取得結果はまとめて切り替え、途中の空配列で編集・選択が
  解除されることを防ぐ。旧世代の行と新しい取得結果は混在させない。

## [1.6.0] - 2026-09-14

**v1.6.0 — 設定画面のページ分割。** v1.5.0（同日）以降の PR #197・#198 をまとめる。
変更は app 層（`apps/admin-template`）のみで、**`@banto/*` パッケージと `banto-*`
クレートは版数が 1.6.0 に上がるだけで実装内容は v1.5.0 と同一**（公開 API の
変更なし。タグ参照で消費している側に追従作業は無く、v1.5.0 のまま留まっても
差は無い。テンプレートを再同期する派生アプリだけが対象）。後方互換の機能追加の
ため minor。

- 設定画面をカテゴリごとのルート `/settings/{appearance,account,connectivity,data,security}`
  に分割（共通レイアウトに sticky の左レール / 狭い画面は横タブ、`/settings` と
  非可視カテゴリは先頭の可視カテゴリへリダイレクト）。派生アプリは「ルートを足す」
  形で設定を拡張できる。段階 1（section コンポーネント分割、挙動不変）を経て実施
  （[docs/choiapp-feedback-2026-09.md §3.1/§3.2](docs/choiapp-feedback-2026-09.md)）。

- refactor(settings): 設定画面をカテゴリごとの section コンポーネントに分割
  （`AppearanceSection` / `AccountSection` / `ConnectivitySection` /
  `DataSection` / `SecuritySection` + `settings.css` + 共有ストア 2 本。
  `+page.svelte` 1,812 行 → 約 110 行）。挙動・DOM・e2e/visual は不変
  （`main` の outerHTML 比較で `settings-page` クラス追加とコンポーネント境界の
  コメントノード以外に差分なし）。scaffold の glass remover の anchor を
  `AppearanceSection.svelte` に追従（4 プリセット `--dry-run --strict` 通過）。
  ページ分割（カテゴリごとのルート化）の前段
  （[docs/choiapp-feedback-2026-09.md §3.1](docs/choiapp-feedback-2026-09.md)）。
- feat(settings): 設定画面の5カテゴリ（外観・言語/アカウント/サーバ・接続/
  データ管理/セキュリティ）を実ルート（`/settings/{appearance,account,
connectivity,data,security}`）に分割。`/settings` は先頭の可視カテゴリへ
  307 redirect、非可視カテゴリへの直接遷移も同様に先頭へ redirect（挙動:
  URL 構造が変わる - ブックマーク/ディープリンクは新しいパスを使うこと）。
  カテゴリナビは ≥1024px で左レール（sticky）・それ未満で横タブ。
  section コンポーネント/`settings.css`/ストアは移動なし。e2e smoke
  シナリオ 11 と visual/a11y の settings 系エントリを更新
  （[docs/choiapp-feedback-2026-09.md §3.2](docs/choiapp-feedback-2026-09.md)）。

## [1.5.0] - 2026-09-14

**v1.5.0 — 「表示専用アプリを配れる」リリース。** v1.4.0（2026-08-29）以降に
main へ積まれた PR #182〜#184・#191〜#195 と dependabot 更新をまとめる。
**JSON ワイヤは項目追加のみ**（`GET /api/auth/status` の `viewerPublic`、
`SystemInfo.metrics`）で既定挙動は不変だが、**Rust 消費側にはソース互換の
破壊がある**（下記「消費側への注意」の 4 点。いずれもテンプレートからコピーした
`src-tauri/src/lib.rs` / `core/src/rest/mod.rs` が直接触る箇所）。公開 API の
削除・改名は無く、v1.4.0（sqlx 0.9 移行）と同じくオーナー判断で **minor** とする
（1.x 系では「消費側の追従作業を CHANGELOG のリード文に明記した上で minor」
を運用とする。docs/publishing.md「バージョニング規約」参照）。主な内容:

- **閲覧公開モード**（#189、ADR-0012）: LAN 端末がログイン無しで `viewer` 固定の
  合成セッションを得て閲覧できる。書き込みは常にログイン必須。
- **CPU/メモリ使用率の共通 API**（#185、ADR-0013）: `sysinfo` を feature
  `system-metrics` 限定で採用。下流アプリは自前の `sysinfo` 実装を
  `SystemMetricsSampler` に寄せ替えられる。
- **`pnpm scaffold --preset display`**（#190）: items 雛形・管理画面・
  ダッシュボードを外し、ログイン不要 + 閲覧公開 + キオスク表示を初期状態にする
  表示専用アプリ向けプリセット。本体側にはキオスク表示トグル・初回起動 seed 機構・
  `banto.i18n` opt-out が既定 OFF で入る。
- チョイアプリ・フィードバック対応（#182〜#184）: 固定シェル・設定カテゴリ・
  ナビバッジ・「ログインなしで使い始める」。

**消費側への注意（Rust、v1.4.0 → v1.5.0 の追従作業）:**

- `banto_admin_services::settings::ServerSettings` に `viewer_public: bool` が増えた。
  構造体リテラルで組み立てている箇所（テンプレートの `server_apply`）は
  `viewer_public` を足すか `..Default::default()` を使う。
- `banto_server::routes::SystemInfo` に `metrics: Option<SystemMetrics>` が増えた。
  Tauri 側の `system_info` コマンドで組み立てている箇所は `metrics: None`（または
  `system-metrics` feature の `SystemMetricsSampler` で取得した値）を足す。
- `banto_server::routes::extra_auth_router(users, auth, audit, allow_setup)` が
  `(…, allow_setup, settings: SettingsService, status_extras: Option<AuthStatusExtras>)`
  になった。テンプレートどおり `settings.clone()` と `None` を渡す。
- `banto_server::routes::system_info_router(service, auth, audit)` が
  `(…, audit, metrics: Option<MetricsProbe>)` になった。`None` で従来どおり。
- `sysinfo` は Windows で `windows` 0.62 系を引く（`src-tauri` の 0.61 系と並存）。
  不要なら `system-metrics` feature を `default` から外す（README「オプション資産の
  削除」）。

- feat(scaffold): `pnpm scaffold --preset display`（#190、PR-D2、
  [docs/display-preset-plan.md](docs/display-preset-plan.md) §3.2）— カンバン/常設
  ダッシュボード/展示デモ向けの**表示専用アプリ**を1コマンドで作れるようにした。
  `minimal` の7資産に加えて、新 remover **`items`**（デモリソース一式: サービス層・
  REST・Tauri コマンド・マイグレーション・画面・ナビ・文言・`verify-architecture` の
  マニフェスト行）、**`adminPages`**（users / audit-log の**画面のみ**。サービス層・
  REST・Tauri は escape hatch として残す）、**`dashboard`**（`/dashboard` を外し
  ホームを `/monitor` へ）を削除し、唯一の「足す」工程 **`displayDefaults`** が
  `/monitor` ページ雛形（`$effect` + 世代トークンのポーリング例）・ナビ項目
  （`publicViewer: true`）と、PR-D1 で本体に入れたトグルの既定値の反転
  （`FIRST_BOOT_SETTINGS` = 認証無効 + 閲覧公開 + LAN 有効 / `KIOSK_DEFAULT` /
  `banto.i18n = "raw"`）を適用する。e2e は items/users 前提のスイート
  （`tests/smoke.spec.ts` の全シナリオ・`tests-public-viewer/`・`visual/`）を
  シナリオ1本（未ログインの `/` が `/monitor` に着く）に差し替える。
  `template-acceptance.yml` の `presets` matrix に `display` を追加。
  `template-scope.md` §3 は `items` を「デモリソース（display で削除可）」に再分類。
- fix(scaffold): attachments remover が `core/src/rest/tests.rs` を
  「M20 章から EOF まで」削っていたため、その後に追記された閲覧公開スイート
  （Issue #189）まで巻き添えで消えていたのを修正（終端マーカーで範囲を閉じた）。
  `minimal` / `standard` プリセットの `cargo test -p admin-template-core` に
  閲覧公開の 6 テストが戻る。
- feat(shell/scaffold): `--preset display`（#190）の準備 PR-D1 — テンプレート本体に
  既定 OFF のトグルを足す（[docs/display-preset-plan.md](docs/display-preset-plan.md)
  §2「display が足すものは先に本体のトグルにする」）。①初回起動 seed 機構
  `admin_template_core::first_boot::FIRST_BOOT_SETTINGS`（既定は空。`settings`
  テーブルが空のときだけ書き込む。`banto-serve` / Tauri 起動時に M11 の判定より前に
  実行）、②キオスク表示トグル（UI 設定 `shell.kiosk`。ON でサイドバー折り畳み既定・
  ヘッダーコンパクト（`--banto-shell-header-height-compact`）・全画面ボタン
  （ブラウザ Fullscreen API / Tauri `setFullscreen`、capability
  `core:window:allow-set-fullscreen` を追加）。設定画面「外観・言語」に追加、
  visual スペック 1 枚追加 — ベースラインは `visual-baselines.yml` で生成）、
  ③`apps/admin-template/package.json` の `banto.i18n = "keys" | "raw"`
  （`raw` で `raw-jp-in-app` と `check-i18n-nonempty` を理由付きでスキップ、
  conventions §13）、④items デモ区画に `// [scaffold:items] begin/end` マーカー
  （`rest/tests.rs` の items テストを 1 ブロックに集約。挙動不変、テスト件数不変）。
  付随: コマンドパレット remover の Header.svelte anchor をキオスク分岐に追従
  （3 プリセットの `--dry-run --strict` で確認）。

- feat(auth): 閲覧公開モード（viewer-public、#189）— 「認証を外す」を書き込み軸
  （従来の M11、デスクトップ限定）と閲覧公開軸（新設）に分けた。
  `server.viewerPublic` を ON にすると LAN クライアントは
  `POST /api/auth/public-viewer` で **`viewer` 固定の合成セッション**
  （ユーザー名 `public`、同時 256 まで・古い順に失効）を得てログイン無しで
  閲覧でき、`GET /api/auth/status` が `viewerPublic` を返す（アプリ固有
  フィールドを足す `AuthStatusExtras` フックも追加）。「認証無効 + LAN 有効」の
  排他は閲覧公開 ON のときだけ緩む（両方向のバリデーション）。フロントは
  `(app)` のゲートが合成セッションを透過的に取得し、`NavItem.publicViewer`
  の許可リスト（既定 dashboard / items）で画面を絞り、ヘッダは「ログイン」
  ボタンに切り替わる。書き込みは合成セッションから常に 403 + `denied` 監査。
  設計は [docs/viewer-public-plan.md](docs/viewer-public-plan.md)、方式選定は
  [ADR-0012](docs/adr/0012-lan-public-viewer-synthetic-session.md)、
  手順は [docs/recipes/no-login-app.md](docs/recipes/no-login-app.md)。
  `banto-serve` は `BANTO_VIEWER_PUBLIC=1` で seed 可。e2e に
  `public-viewer` プロジェクト（別ポートの 2 本目の banto-serve）を追加。

- feat(system-info): System Info カードに CPU/メモリ（ホスト total/used・
  スワップ・プロセス RSS・CPU%・論理コア数）を追加（Issue #185、
  [ADR-0013](docs/adr/0013-sysinfo-system-metrics-feature.md)）。`sysinfo`
  （`default-features = false, features = ["system"]`）を `banto-admin-services`
  の opt-in feature `system-metrics` に限定して採用 - conventions §3
  「依存を足す側の例外」の2件目（Paraglide/ADR-0005 に続く）。
  `banto_server::routes::SystemInfo` に `metrics: Option<SystemMetrics>` が
  増えるのみで既存フィールドは不変（後方互換、REST/Tauri 対称は維持）。
  テンプレート側（`admin-template-core`/`src-tauri`）は既定でこの feature を
  有効化（README「オプション資産の削除」に外し方）。実測バイナリ増分:
  `admin-template-core --bin banto-serve` の release ビルド（`embed-ui` 無し）
  で 8,996,864 → 9,048,576 bytes（+51,712 bytes、約 +50.5 KiB、+0.6%）。

- ci(visual): スクリーンショット比較の許容を比率から絶対値へ
  （`maxDiffPixelRatio: 0.001` → `maxDiffPixels: 250`）。比率は fullPage の総画素
  基準だったため縦長ページほど検知が甘く（dashboard 約4,700px / items 約1,300px）、
  実測 568〜828px のヘッダチップ追加が全ページで見逃されていた
  （[docs/choiapp-feedback-2026-09.md §6](docs/choiapp-feedback-2026-09.md)）。
  同一環境の再描画差分は 0px のため 250 はアンチエイリアス用のバッファ。
  以後 Playwright/Chromium/ランナー更新で描画が変わるとスイートは赤くなる
  （意図した挙動。差分確認後に `visual-baselines.yml` で再生成する）。

- ci(visual): ベースライン再生成を `--update-snapshots=all` に変更し、通過中の
  スナップショットも必ず作り直すようにした。既定の `changed` モードは失敗した
  分しか書き換えないため、`maxDiffPixelRatio`（0.001）に収まる小さな変更は
  ベースラインが古いまま残り、ズレが蓄積していた（実例: 2026-09 のヘッダ
  ステータスチップは dashboard/items/users で可視だったが許容内で通過し、
  ベースラインは存在しないヘッダを写したままだった）。許容量が fullPage の
  総画素比であることに由来する検知限界も `e2e/visual/README.md` に明記。

- feat(shell/settings): チョイアプリ・フィードバック対応
  （[docs/choiapp-feedback-2026-09.md](docs/choiapp-feedback-2026-09.md)）—
  ①ヘッダ/サイドバーを sticky 化（本文スクロールから独立）、②設定ページを
  5カテゴリ節 + カテゴリジャンプナビに再編（旧 Danger zone は解体し
  データ管理/セキュリティへ、警告色は `.danger-card` で維持）、③サイドバーの
  未確認更新バッジ（`NavItem.badgeResource` + `$lib/navBadges.svelte.ts`、
  smoke シナリオ 13 で SSE 実経路を検証）とヘッダのステータスチップ
  （デモ/ロール）を追加、④初回セットアップ画面（Tauri）に
  「ログインなしで使い始める」を追加 — `auth_config_apply` にユーザー0人の
  ブートストラップ窓を開け、synthetic session をその場で合成して再起動なしで
  M11 ログイン不要モードに入れる（オーナー承認済み、手順は
  [docs/recipes/no-login-app.md](docs/recipes/no-login-app.md)）。ログイン
  不要モードはチョイアプリの常態のためヘッダにチップは出さない（オーナー
  決定）。付随して `StatusBadge` info 変種のコントラスト不足（4.1:1）を
  `--banto-primary-hover` で修正。

## [1.4.0] - 2026-08-29

**v1.4.0 — `sqlx` 0.8→0.9 移行を主とするリリース。** オーナー判断により
**minor** とするが、消費側にとっては破壊的変更を含む: `banto_storage::connect_sqlite`/
`connect_postgres` の戻り値・`storage_error`/`not_found` が受ける `sqlx::Error` は
sqlx 0.9 の型になるため、消費側（banto-industrial 等）は同じ sqlx 0.9 系へ追従する
必要がある。スキーマ・SQL 文の意味・公開 API の形自体は変更なし。また sqlx 0.9 は
**rustc 1.94.0 以上**を要求するため、消費側のツールチェーンにも影響する。

### 追加

- **グリッドの列表示/非表示（列マネージャー UI）**（issue #168、spec §4.4）。
  `GridColumn.hidden` で「定義は持つが既定では出さない」列を表現でき、
  `GridState` が `setColumnHidden` / `toggleColumnHidden` / `isHidden` /
  `allColumns` で表示状態を所有する（`orderedColumns` は可視列のみを返すため、
  セル選択やコピー&ペーストの列インデックスも自動的に追随する）。切り替え UI は
  新コンポーネント `ColumnsMenu`（ページ側ツールバーに置く。BantoGrid のヘッダ行は
  可視列幅から `grid-template-columns` を組むため、ヘッダ内には入れない）。
  admin-template の商品ページのツールバーに配線済み。
- **`columnsFromSchema` の `order` オプション**（issue #168）。一覧の列順を
  スキーマの定義順（＝フォームの入力順）から切り離して指定できる。列の既定非表示は
  `overrides: { code: { hidden: true } }` で表現する。
- **UI 宣言境界と Discussions 運用の ADR 化 + チャート性能ベンチ**。UI 宣言は
  スキーマ駆動の漸進拡張・追加レンダラは REST
  クライアント境界と決めた判断を ADR-0009 に、Discussions を決定前検討専用と
  する運用を ADR-0010 に記録。roadmap §3 のバックログを「チャート性能
  エスカレーション梯子」（SVG 実測→サーバ側間引き→Canvas→WebGL→ネイティブ
  候補ウォッチ）へ拡張し、template-scope §4.2 に非スコープ2行（クロス
  レンダラ共通ウィジェット DSL / 画面エディタ）、conventions §12 に
  Discussion 参照の文法行を追加。`packages/charts/tests/trend.bench.ts` を
  新設し、ルートの `pnpm bench` を recursive 化した。
- **初期ルールの棚卸し（ADR-0011 + トリガー修正 + PG バックアップ案内）**。
  ADR-0011（git タグ配布）を新設して publishing.md の失効理由を修正し、
  roadmap §3 に実需の供給源3系統（外部採用者/banto-industrial/メンテナ実案件）
  の明示と、判断昇格の記録ルール・12ヶ月時限の運用則を追加した。
  template-scope には i18n 辞書層の反転記録（§4.3/§5）と §7 の2026-08 現況を
  追記し、maintenance-review-2026-08 §2.4 に反転プロトコルと「条件付き判断の
  棚卸し」の定型節を追加した。README（ja/en）に PostgreSQL のバックアップ
  運用（`pg_dump`/`pg_restore`）を案内し、設定画面のバックアップ節も
  PostgreSQL 利用時の出し分け表示に対応した。
- **AI 対話による機能作成の設計方向を記録**。タグ定義・トレンドグループ構成・
  帳票テンプレートをシリアライズ可能な DB データとして持ち、AI アシスタント
  （claude CLI サイドカー + MCP → REST）が対話で作成できるようにする設計方向を
  industrial-plan §5 に追記した（宣言データの範囲 = 対話で作れる範囲、
  ADR-0009 の境界と同一線）。

### 変更

- **`sqlx` を 0.8 系から 0.9 系へ移行**。banto-industrial 側の 0.9 移行が
  `banto-storage` の 0.8 固定でブロックされていたための追従。
  `QueryBuilder<'a, DB>` のライフタイム引数削除（`QueryBuilder<DB>`）に
  伴う内部シグネチャ変更と、`sqlx::query`/`query_as`/`query_scalar` が
  `impl SqlSafeStr` を要求するようになったことに伴う `sqlx::AssertSqlSafe`
  ラップ（動的に組み立てる SQL 文のうち、埋め込む断片が `Dialect`
  由来のプレースホルダ／内部定数のみで外部入力を含まないことを確認した
  箇所のみ）を追加。**破壊的変更**: `banto_storage::connect_sqlite`/
  `connect_postgres` の戻り値・`storage_error`/`not_found` が受ける
  `sqlx::Error` は sqlx 0.9 の型になる（消費側の追従が必要）。
  スキーマ・SQL 文の意味・公開 API の形は変更なし。
- **`SerializedGridState` に `hidden: string[]` を追加（破壊的）**。
  `GridState.serialize()` の出力に列の表示状態が含まれるようになり、
  `hydrate()` は `hidden` を持たない旧ペイロードを**受け付けない**（不正な
  ペイロードと同じく無視され、レイアウトは既定値のまま）。永続化した
  グリッドレイアウトを持つ派生アプリは、保存済みの値が一度リセットされる。

### 修正

- **`items` デモを削除した派生アプリでバックアップをリストアできない問題を修正**。
  リストア検証の `REQUIRED_TABLES` を Banto 基盤所有の `settings` / `users` /
  `audit_log` に限定し、派生アプリが差し替え・削除するドメインテーブルを必須条件から
  除外した。ドメインテーブル無しの有効な Banto DB を受理する回帰テストを追加。

## [1.3.0] - 2026-08-20

**v1.3.0 — 保守レビュー 2026-08 の反映テーマ。** 新機能の追加は無く、
maintenance-review 2026-08 で洗い出した修正・対称性是正・テスト増強・
機械検査の追加が中心。**後方互換**（既存の公開 API は削除・改名とも無し、
依存追加ゼロ）のため minor リリース。以下は v1.2.0 以降のマージ分。

なお、クライアントから見えるステータスコードが2箇所変わる（不正な
フィルタ入力が 500 → 400、items import の大きなペイロードが 413 → 422）。
いずれも誤ったレスポンスの是正だが、ステータスコードで分岐している消費側は
確認すること。また `banto-core` の `BantoError` に `BadRequest`
バリアントが増えたため、この enum を網羅 `match` している消費側は
追随が必要（`ErrorBody` 経由で扱っている場合は影響なし）。

### 修正

- **Postgres で数値カラムへの `contains`/`starts_with` フィルタが 500 になるバグを修正**
  （maintenance-review PR-5 / H-3）。`list_query` の LIKE が `LOWER(<数値カラム>)` を
  生成し、Postgres の `lower()` は text 専用のため実行時エラー（500）になっていた
  （SQLite は動的型で暗黙変換するため既存テストが素通り）。`LOWER(CAST(col AS TEXT))`
  に変更（text カラムでは no-op、両バックエンド一致）。SQLite 回帰テスト + 実 Postgres の
  `postgres_tests`（LIKE/数値バインド/NULLS LAST、storage-postgres CI）を新設。
- **items import に明示 body limit を追加し 413 でなく 422 を返す**（maintenance-review
  PR-5 / M-14）。仕様上有効な最大行数のペイロードが axum 既定 2MB に先に当たり 413 で
  落ち得たのを、`items_write_router` に `DefaultBodyLimit::max(MAX_IMPORT_ROWS *
IMPORT_BODY_LIMIT_BYTES_PER_ROW)`（10MiB）を層付けして service 層の行数チェック
  （422）へ到達させる。境界テスト1本（修正を外すと 413 で落ちる回帰ガード）。

- **派生アプリの `pnpm dev` が `.svelte.ts` で 500 になる問題を修正**（issue #150 /
  [ADR-0007](docs/adr/0007-derived-app-dev-optimizer-exclude.md)）。`@banto/*` は
  ソース配布（`.svelte.ts` を生で出荷）のため、git 依存で node_modules 化した派生
  アプリでは Vite 8 dev の依存オプティマイザ（Rolldown）が preprocess せず
  `svelte.compileModule` に渡し `import type` 等で「Unexpected token」→ 500 になって
  いた（`pnpm build`/`check` は成功）。`apps/admin-template/vite.config.ts` の
  `optimizeDeps.exclude` に `.svelte.ts` を持つ5パッケージ（admin-core / dock-svelte /
  forms / grid-svelte / tree-svelte）を列挙して回避。テンプレート本体は workspace
  symlink 解決で元々 prebundle されないため no-op。列挙漏れの再発を
  `verify:architecture`（新 rule `optimizedeps-svelte-source`）で機械検査。
  publishing.md / conventions §14 に不変条件を明文化。

- **両経路の監査記録の非対称を是正**（maintenance-review PR-4 / H-4・M-15）。
  `audit-log/config` の denied 監査が REST=`resource:"audit_log"` /
  Tauri=`resource:"settings"` と食い違い、REST 内でも成功時（`settings`）と
  denied が不一致だった不変条件1違反を是正: REST の `audit_log_router` を
  list（`audit_log`）と config（`settings`）の2ガードに分割し、成功・denied・
  両経路すべてを `settings` に統一（`audit-log/list` は `audit_log` 維持）。
  両ガードの resource タグを `rest/tests.rs` でピン留め。backups restore の
  `entity_id` を canonical 化（対象ファイルの実名。upload は実体名が無いため
  `None`）。conventions §1 に監査 canonical 形状（resource / entity_id /
  denied detail 非対称 / 429 login 非記録）を明文化（ja/en）。
- **クライアント起因の不正入力を 500 でなく 400 で返す**（maintenance-review
  PR-4 / M-4）。`BantoError::BadRequest`（→ HTTP 400）を新設し、`list_query` の
  未知フィルタ列・不正なフィルタ値・`in` の非配列など5箇所を `Other`（500）から
  移行。`ErrorBody` に `bad_request` kind を追加し、フロント（`errors.ts` +
  全 `ERROR_KINDS`）とワイヤ形状パリティテスト（`error.rs`）を追随。サーバ
  エラー監視がクライアント起因の 500 で汚染されなくなる。

### 変更

- **`api_router` の10位置引数を `Services` 構造体へ集約**（maintenance-review M-13）。
  `api_router(items, users, …, auth, events, allow_setup)` を
  `api_router(services, auth, events, allow_setup)` に変更し、7つのサービスハンドル
  （items/users/settings/audit/backup/attachments/system_info）を `rest::Services`
  に束ねた。アプリ作者がサービスを足すコストが「位置引数を全呼び出し箇所へ波及」から
  「構造体フィールド1つ」に下がり、scaffold の attachments 除去も位置依存スロットから
  名前付きフィールドの除去になった。呼び出し箇所（`bin/banto-serve` / `src-tauri` の
  `start_embedded_server` / `rest::tests` の各ルータヘルパ）を追随。振る舞いの変更なし。
- **Tauri 側の監査記録に `record_ok` ヘルパーを導入**（maintenance-review M-1）。
  `src-tauri/lib.rs` の手書き `AuditEntry` 31箇所のうち、成功・アクター付き書き込み
  24箇所を REST の `record_write` に対応する `record_ok(&audit, &actor, action,
resource, entity_id, detail)` へ集約（`origin: "tauri"` / `result: "ok"` を固定）。
  両経路が各サイドのヘルパー経由になり、監査記録の形状ドリフト（conventions §1）を
  抑止。形状が異なる7箇所（import の ok/failed、login_failed、認証無効モードの
  エスケープハッチ書き込み、起動時 restore_applied、denied）は REST 同様に手書きのまま。
  振る舞いの変更なし（着手前提の両経路 detail 一致は maintenance-review §5.3 で実測済み）。

- **`record_write` の `entity_id` を `Option<&str>` に**（maintenance-review
  PR-4 / M-2）。entity_id を持たない mutating ハンドラ4箇所（audit config /
  backups restore-upload・cancel）が手書き `AuditEntry` を複製していたのを
  `record_write` ヘルパーに集約。

- **scaffold にツリーデモの remover を追加**（maintenance-review PR-3 / H-1）。
  v1.2.0 で追加された `@banto/tree-svelte` + `/tree` デモが scaffold 未登録で、
  minimal プリセットでもツリーデモが残っていた（#122 と同型のプリセット定義
  ドリフト）。README の手動4ステップを 1 対 1 で `removeTree()` 化し
  minimal / standard へ登録。`packages/` と scaffold の判断（remover / コア /
  除外）の同期を `scaffold.test.mjs` のトリップワイヤで機械検査化。
- **scaffold のアンカードリフト対策**（maintenance-review PR-3 / H-2）:
  (a) `verify-architecture.mjs` 対象ディレクトリ除去アンカーのカンマ欠落で
  dropBlock が無音スキップしていた実バグを修正。(b) `template-edit.mjs` に
  `--strict` モードを追加（pristine コピーでは「適用済み扱い」= アンカー不一致
  として失敗）し、template-acceptance の presets ジョブで有効化。
  (c) template-acceptance の paths トリガに scaffold のアンカー対象
  （アプリ側ファイル群）を追加 — アプリ側 PR でアンカーが壊れても週次まで
  潜伏せず毎 PR で検出される。

### テスト

- **Tauri の6コマンドを `_body` 分割し監査記録テストを追加**（maintenance-review PR-5 /
  M-5）。items_delete / auth_config_apply / autologin_enable / autologin_disable /
  attachments_upload / attachments_delete を `<cmd>_body(&AppState, …)` に切り出し（1行
  アダプタ）、各 body の監査エントリ（actor/action/resource/detail）を検証。attachments
  テストは scaffold で minimal/standard から除去（cutRegion 1本追加）。
- **pg_smoke に import の round-trip + rollback を追加**（maintenance-review PR-5 /
  M-12）。未実行だった `import_apply_postgres` の commit / rollback 両ブランチを実 Postgres で検証。
- **dock-svelte にドラッグ移動・フロート化のコンポーネントテストを追加**
  （maintenance-review PR-5 / M-8）。grid/tree の @testing-library/svelte + jsdom
  パターンを流用（devDeps + svelteTesting プラグイン追加）。

### 機械検査

- **機械検査を足すかの判断基準を [ADR-0008](docs/adr/0008-machine-check-stop-gate.md)
  に昇格し、rule を2本追加**（maintenance-review PR-7）。maintainability-review §4.1 が
  口伝で持っていた「打ち止め3条件」（背骨 / 静かに壊れる / AI が壊しうる を全て満たす）を
  ADR 化し、保守レビューの9案を選別（採用2・見送り2・却下5。全採否を ADR の台帳に記録）。
  採用分を `verify-architecture.mjs` に実装:
  - **rule 11 `migration-dialect-parity`**: `migrations-{sqlite,postgres}/` のファイル名/
    連番が1対1（片系統だけ足すと PG は smoke CI のみのため静かに欠落。中身の型差は §11 の
    意図的分岐でレビュー担保）。
  - **rule 12 `csp-two-definitions`**: `security_headers.rs` の const と `tauri.conf.json` の
    `app.security.csp` を connect-src の IPC 差分を除きディレクティブ単位で照合（cross-check
    テスト無し + src-tauri 非コンパイルのため片方だけ緩む退行を静かに見逃していた）。
    conventions §6/§11 に機械検査済みの旨を追記。両 rule とも意図的破壊で fail することを実測確認。

### ドキュメント

- **README の利用パッケージ別レシピ3節を `docs/recipes/` へ切り出し**
  （maintenance-review PR-6）。scan-wedge / 通知（トースト）/ tree-svelte の各節
  （計約240行）を `docs/recipes/{scan-wedge,notifications,tree-svelte}.md` へ移し、
  README には紹介 + リンクのスタブを残した（README は「コピー→リネーム→差し替え→
  削除→配信」の背骨に集中。節アンカーへの被参照ゼロを実測して切り出し）。
  欠落していた `packages/tree-svelte/README.md` を新設（他9パッケージと同形式）。
- **`docs/recipes/add-role.md`（ja/en）を新設**（feature-review-2026-08 §2.6 の宿題）。
  RBAC ロール追加のチェックリスト（Role enum → DB CHECK → 両経路の認可床 → rule 8 →
  フロント選択 UI/i18n → 対称テスト）。add-resource.md の姉妹編。AGENTS（ja/en）の
  「タスク別の入り口」に add-role とレシピ群を索引追加。
- **ui-framework-spec の §14/§15 に決着を追記**（maintenance-review PR-6）。§14 の
  解決済み未決2件（ドッキング初期スコープ→M7/M8 段階リリース、REST エラー
  フォーマット→ErrorBody + response.rs のステータス写像。バージョニングは未導入と明記）
  に [x] と決着先を記入。§15 に M0〜M9 完了印と「M10 以降は roadmap」の誘導。
  ヘッダを v0.7 → v0.8。

- 保守レビュー 2026-08（ドキュメント整理統合の実測プラン + 保守性再点検）を
  [docs/maintenance-review-2026-08.md](docs/maintenance-review-2026-08.md) に追加（#148）。
- 消失文書への参照46箇所を実在参照へ修復（#149、maintenance-review PR-1）:
  i18n-plan 参照を conventions §13 / ADR-0005 へ、CR-6/CR-7/AD 系の定義を
  maintainability-review §7 追補へ、spec §6.4「チャートデザインルール」新設、
  `spec §3.7/3.8` → `attachments-plan §3.7/3.8` 正規化、conventions §12 に
  参照文法表。Cargo.lock の v1.2.0 追随も同 PR。
- 追随更新とアーカイブ（maintenance-review PR-2）: review-2026-07-29 /
  improvements / improvement-plan-2026-07 を `docs/history/` へ凍結移動し、
  現役バックログを roadmap §3 に一本化。publishing.md の決着済み経緯を
  `docs/history/publishing-github-packages-2026-07.md` へ切り出し。
  visual-refresh plan/design・scaffold-presets-plan の状態ヘッダを実装済みに
  更新（§7 未決事項の決定結果を追記）。AGENTS.md の CI 記述・オプション一覧・
  不変条件要約（§13）を実態化しレビュー記録の索引を新設。conventions
  §1/§3/§4/§6/§9 のピンポイント追随（CR-6 後の rule 8・CSP 2定義同期・app 層
  生値の例外規約ほか、en 同時）。README の壊れた箇条書き修復 + システム情報
  カード追記、README.en にライブデモ URL と要約宣言。CHANGELOG v1.2.0 節に
  PR 番号を対応付け、版比較リンクを新設。

## [1.2.0] - 2026-08-12

**v1.2.0 — UI / デモ拡充テーマ。** ツリービュー（新規オプションパッケージ
`@banto/tree-svelte` + 削除可能なデモ配線）、システム情報カード + バージョン表示、
PWA（installable-only）、通知 `warning` 種別 + サーバ発通知（`Notice`）レシピ、
積立棒グラフのデモを追加。**いずれも後方互換（追加的で破壊的変更なし。既存の
公開 API・両経路の挙動は不変、依存追加ゼロ）** のため minor リリース。以下は
v1.1.0 以降のマージ分。

### Added

- **積立棒グラフのデモを追加**（#145、`@banto/charts` の `BarChart` stacked）。ダッシュボードに
  「カテゴリ別在庫（価格帯積立）」パネルを追加し、上位カテゴリの在庫を価格帯(低/中/高)で
  積み上げる（集計は `dashboard.ts` の `stockByCategoryPriceBand`、純関数・壁時計非依存）。
  これで README が挙げる全14チャート種が Pages ライブデモで実際に描画される（従来は積立が
  `StackedAreaChart` のみで、棒の stacked バリアントだけデモ未掲載だった）。
- **ツリービュー `@banto/tree-svelte`**（#143 パッケージ + #144 デモ配線。新規オプションパッケージ、利用者要望）。
  依存ゼロのヘッドレスコア（`core/` の純関数: 可視行フラット化・move/reparent・
  三状態チェック計算・リネーム patch、全て単体テスト済み）+ 薄い Svelte 5 (Runes)
  UI。`BantoTree` は展開/折りたたみ・単一/複数選択・三状態チェックボックス・
  遅延読み込み・ドラッグ並べ替え/親子変更・インライン名前変更に対応し、`columns`
  で階層データグリッド（tree-grid）化。`TreeSelect` はポップオーバー型の選択入力
  （`popover="auto"` でトップレイヤ + light-dismiss）。**依存追加ゼロ・パッケージ間
  import なし**（`@banto/grid-svelte`/`forms` の型は構造ミラーで非 import）。
  テンプレート本体には**削除可能なデモ配線**付き（サイドバー「ツリービュー」=
  `/tree` デモページ。ライブデモでも到達可。サンプルデータ `treeSample.ts`・
  `treeMessages()` ブリッジ・`nav.tree`/`tree.*` 文言を含む）。ナビ追加に伴い
  サイドバーが写る認証ページのビジュアル回帰ベースラインを再生成
  （`.github/workflows/visual-baselines.yml`）。テスト 37 件（コア/状態/コンポーネント）。
- **システム情報カード + バージョン表示**（#140、M-review 2026-08 §2.4「縮小版⑤」）。
  設定画面に admin 専用の「システム情報」カードを追加し、稼働中バージョン・
  マイグレーション版・DB 方言/レイテンシ・稼働時間・アクティブ LAN セッション数・
  添付ファイル容量を表示する。バックエンドは新サービス
  `banto_admin_services::system_info::SystemInfoService`（DB 専用・transport 非依存、
  best-effort 項目は None に劣化）と、両経路対称な `GET /api/system/info`（admin、
  読み取りのため非監査）+ Tauri `system_info` コマンド。`AuthState::session_count()`
  を追加。**依存追加ゼロ**（`std::time::Instant` でレイテンシ/稼働時間、既存 sqlx で
  クエリ）。従来 UI のどこにも出ていなかったバージョンをこのカードで可視化。
  なお CI の rust ジョブ（check/clippy/test）に欠落していた `-p banto-admin-services`
  を追加した（theme C でのクレート追加時からの漏れ）。
- **PWA（installable-only）**（#141、M-review 2026-08 §2.8）。LAN ブラウザ配信に
  Web マニフェスト（`static/manifest.webmanifest`）+ アイコン（192/512/512-maskable、
  提灯モチーフ）を同梱し、「ホーム画面に追加」/インストールでアプリのように起動可能に。
  `app.html` に manifest link・apple-touch-icon・theme-color・apple-mobile-web-app
  メタを追加。埋め込み LAN サーバが `.webmanifest` を正しく配信するよう
  `banto-server` の `guess_mime` に `application/manifest+json` arm を追加。
  Service Worker（オフライン）は非対応。**依存追加ゼロ**（アイコンはコミット済み静的
  アセット）。ブラウザはセキュアコンテキストでのみインストールを提供するため、標準の
  平文 HTTP LAN では機能せず HTTPS/localhost/TLS リバースプロキシ配下が前提
  （ADR-0003）。`rename.mjs` が manifest の name/short_name も追随。
- **通知に `warning` 種別を追加 + サーバ発通知（`ServerEvent::Notice`）のレシピ化**
  （#142、M-review 2026-08 §2.5 の「無料部分」）。`@banto/admin-core` の `NotificationKind`
  を `success`/`error`/`info` に **`warning`** を加えた4種に拡張（後方互換な union
  拡張。`events.ts` の `notice` レベル照合と `ToastHost` の `.toast.warning`
  スタイル（warning トークン）を追加）。既に配線済みだが未使用だった
  `ServerEvent::Notice { level, message }` の**発火例**を `banto-server` の doc
  コメント（doctest）+ SSE 配信テストで示し、README に「通知（トースト）」レシピ節
  （自タブ `notify('warning', …)` / 全クライアント一斉 `ServerEvent::Notice`
  ブロードキャスト）を追加。永続通知センターは引き続き非スコープ（§2.5）。**依存追加ゼロ**。

### ドキュメント

- 外部AIレビュー（ChatGPT）の機能スコープ提案を実測で検証・取捨した棚卸しを
  [docs/feature-review-2026-08.md](docs/feature-review-2026-08.md) に追加（#139）。
  roadmap §3 v2 バックログに **API Token / Service Account**（既存ロール紐付け設計）
  を追加し、updater / バックアップアーカイブへ設計上の但し書き参照を付した
  （実装は伴わない実需ドリブンのバックログ整理）。

## [1.1.0] - 2026-07-30

**v1.1.0 — V2 拡張テーマ（PostgreSQL アプリ全体対応 / i18n レイヤ② / コピー面積
縮小）を完了。** [roadmap.md](docs/roadmap.md) §3 の v2 バックログ3テーマを実装。
いずれも**後方互換**（既定は SQLite・表示ロケールは日本語のまま挙動 byte 等価、
移設したサービスは再エクスポートで旧パス保持）のため minor リリース。以下は
v1.0.0 以降のマージ分。

### Added

- **テーマA: PostgreSQL アプリ全体対応**（#106–#109）。サービス層を
  `sqlx::SqlitePool` から `banto_storage::Db`（enum ディスパッチ）へ抽象化し、
  `Dialect` で SQL 方言差（プレースホルダ・日付関数）を吸収。マイグレーションを
  `migrations-sqlite/` + `migrations-postgres/` に方言分割し、`db::init_db_from_target`
  が `BANTO_DB=postgres://…` で PostgreSQL 経路を選択（既定は SQLite で無改変）。
  CI に実 `postgres:16` で app 層 CRUD を検証する `app-postgres` スモークを追加。
  backup/restore は SQLite 専用として維持（Postgres ハンドルは明示エラー）。
- **テーマB: i18n レイヤ②**（#110–#113, #75, [ADR-0005](docs/adr/0005-i18n-paraglide.md)）。
  UI 多言語化ランタイムに **Paraglide JS (inlang)** を採用（ADR-0002 の意図的例外）。
  app 層の可視文言を全キー化（`messages/{en,ja}.json`・英語一次）、設定画面に
  言語切替 UI、ロケール解決/永続化を `locale.ts`（既存 provider 層に相乗り）。
  既定表示は日本語で視覚回帰ゼロ。conventions §13 +「app 層に生の日本語リテラルなし」
  の機械検査 `raw-jp-in-app` を追加。visual ベースライン手動再生成ワークフロー
  `visual-baselines.yml` を追加。
- M24 デモ配線（#74）: `@banto/charts` の積立エリア/ガントをダッシュボードデモに追加。
- 保守者向け中核ドキュメントの英語版（#119）: `conventions.en.md` / `AGENTS.en.md` /
  `recipes/add-resource.en.md` / ADR 各 `.en.md`（日本語一次・英語追随）。

### Changed

- **テーマC: コピー面積縮小**（#114–#117）。テンプレート採用者がコピー保守する
  汎用サービス層を新クレート **`banto-admin-services`**（settings/audit/rbac/users/backup）
  へ、汎用 REST ルータ（auth/users/audit/backups/ui_settings）を **`banto-server::routes`**
  へ移設（約4,700行）。`admin-template-core` は再エクスポートで旧パスを保持し
  REST/Tauri wiring は無改修、両経路対称（rule 8）は移設前と数値一致。依存方向
  `admin-template-core → banto-server → banto-admin-services → banto-storage → banto-core`。
  `items.rs`（デモ固有）は据え置き。
- ドキュメント整合（#118）: V2 リファクタ後の canonical ドキュメント/コード doc
  コメントを実装に合わせて更新（マイグレーションパス・DB 対応状況・クレート一覧・
  移設サービスの所在・`SqlitePool`→`Db`）。
- 依存更新（Dependabot・#47/#50/#55/#57/#59/#96/#97/#105）: vite / vite-plugin-svelte /
  sha2 / npm・cargo minor-patch グループ / GitHub Actions 各種。

### Fixed

リリース前のテンプレート実用性レビュー（`docs/review-2026-07-29.md`）で発見した所見に対応。

- **[出荷ブロッカー] i18n ビルドの CDN 依存 + fail-open**（#121）。inlang/Paraglide の
  コンパイル時プラグインが `project.inlang/settings.json` で jsdelivr CDN URL 参照になっており
  （lockfile 外・毎ビルド取得）、取得失敗時に空カタログを exit 0 で出力（fail-open）→ 実行時に
  画面が落ちる問題を修正。プラグインを devDependency（コンパイル時のみ・実行時依存ゼロ）として
  ローカル化、`scripts/check-i18n-nonempty.mjs` で「メッセージ0件なら異常終了」する fail-closed
  ガードを追加、CI に CDN 遮断ビルドの `i18n-offline` ジョブを追加。閉域網/社内プロキシ（README の
  ターゲット）でのビルド再現性を確保。
- **Tauri コマンドのテストがどの CI でも実行されていなかった**（#122）。`tauri-check.yml` に
  `cargo test -p admin-template` を追加（`cargo check` だけで実行されていなかった 8 テストが
  走るように。両経路対称の認可/監査の実行検証が復活）。
- **`scaffold.mjs` のプリセット除去パターンのドリフト**（#122）。#74（M24 デモ配線）と i18n
  キー化で `removeCharts`/`removeGlass`/report ボタン除去のアンカーが陳腐化し、`--preset
minimal`/`standard` が失敗していたのを現行コードに追随させて修正（3プリセットで
  scaffold→check 緑）。`template-acceptance` がフロントのみの変更で起動しないため潜在していた。
- scaffold をユーザー導線に露出（#122）: `pnpm scaffold` スクリプト + README（日英）/AGENTS
  （日英）に導線。e2e の `afterAll` を `page?.close()` 化、README にセッション再起動消失の注記。

## [1.0.0] - 2026-07-28

**v1.0.0 — 安定版リリース。** 仕様 M0〜M9 + ロードマップ M10〜M24 までの
汎用管理画面テンプレートとしての機能が出そろい、v1 スコープを完了。以降の
拡張テーマ（PostgreSQL アプリ全体対応 / i18n レイヤ②③ / コピー面積縮小）は
[roadmap.md](docs/roadmap.md) §3「v2 / 将来構想バックログ」に集約。0.1.2 からの
差分は破壊的変更なし（安定版としての昇格）。以下は 0.1.2 以降のマージ分。

- feat (P4-5): `banto-storage` に PostgreSQL 接続ヘルパ `postgres.rs`（`connect`、
  接続プール、feature `postgres`）を追加。`list_query` の Postgres 対応（既存）
  と合わせて storage クレートが Postgres 接続可能に（接続のみ）。アプリ層
  （`apps/admin-template/core`）は仕様どおり SQLite 専任のまま（§12.1/§548）。
  CI に `postgres:16` サービスコンテナで実接続する `storage-postgres` ジョブを追加
- feat (P4-9): プリセット・スキャフォールダ `scripts/scaffold.mjs`
  （`--preset minimal|standard|full`）を追加。コピー直後にプリセットで不要な
  オプション資産（charts / dock / Glass+vibrancy / コマンドパレット / 添付 /
  帳票）を README「オプション資産の削除」手順どおりに削除する（ship-full /
  remove-only、コアは非対象）。rename.mjs のファイル編集エンジンを
  `scripts/lib/template-edit.mjs` に共有抽出。`template-acceptance.yml` に
  3プリセット × ビルド緑（scaffold → install → check/build/cargo check /
  verify:architecture）の受け入れマトリクスを追加（依存追加なし）
- fix (P4-9, follow-up #94): `scaffold.mjs` の attachments 除去を
  `apps/admin-template/core/src/rest/tests.rs` にも適用し、全プリセットで
  `cargo test` が緑になるよう修正（従来は minimal/standard で削除済みクレート
  参照によりテストがコンパイル不能だった）。`template-edit.mjs` に章末ブロックを
  EOF ごと消す冪等ヘルパ `cutToEnd` を追加。`template-acceptance.yml` の
  presets マトリクスを `cargo check` → `cargo test` に強化
- feat (scaffold-presets-plan §7.3): `scripts/scaffold.mjs` に `--interactive`
  （`-i`）を追加。プリセット（minimal/standard/full）または資産ごとの
  残す/削除を対話で選ばせた上で、`--preset` と全く同じ削除ロジック・確認表示
  を実行する（`--preset` の非対話動作はバイト単位で不変）。依存追加なし
  （`node:readline/promises` のみ、conventions §3）。pipe された非 TTY stdin
  でも `question()` の既知の取りこぼしを避けるため async イテレータで
  1行ずつ読む方式を採用し、軽量テスト `scripts/scaffold.test.mjs` から
  駆動できるようにした
- feat (#89, AD-2): **GitHub Pages ライブデモを公開**（<https://tyaro.github.io/banto/>、
  InMemory デモ・admin/admin）。アプリを **base-path 対応**にし（`$app/paths` の
  `base` を全内部遷移へ付与。`BASE_PATH` 既定 `''` で Tauri/LAN ビルドは完全不変）、
  `deploy-demo.yml` ワークフロー（`BASE_PATH=/banto` ビルド → deploy-pages）を追加。
  README 冒頭にライブデモリンクを追加
- docs (#90, AD-3): OG ソーシャルプレビュー画像 `docs/assets/og-image.png` を追加
- ci (#91): `deploy-demo.yml` の Pages アクションを Node 24 版へ bump（Node 20 deprecation 解消）
- ci (#92): 全ワークフローの `checkout` / `setup-node` を Node 24（v7）へ bump（Node 20 警告解消）
- ci (#99): `pnpm/action-setup` を v6 へ bump（最後の Node 20 警告を解消）
- docs (#101): `ui-framework-spec.md` §5.3 ウィンドウ分離を「実装済み」に追随更新
  （`panel_open` の real `WebviewWindow` + `popout.ts`、`isTauri()` ガードで両経路対称）
- docs (#102, P4-6): `improvements.md` の履歴分離を完了。解決済み4項目（P3-3/P4-1/
  P4-2/P4-3）を `docs/history/improvements-archive.md` へ移設しスタブ化
- docs (#103): `roadmap.md` §3「v2 / 将来構想バックログ」を新設し大物残項目
  （PostgreSQL 全体対応 / i18n ②③ / コピー面積縮小）を隔離。**v1（M0〜M24）スコープ完了**を宣言

## [0.1.2] - 2026-07-23

- fix (#77, CR-6): `audit_config_get` の両経路ロールを Admin に統一（Tauri が
  Viewer・REST が Admin という看板不変条件「両経路対称」の実バグを修正）。
  `verify:architecture` rule 8 に**ロール床照合**（`require_role`/`RoleGuard` の
  期待ロールを DUAL_PATH/ROLE_READ 宣言と静的照合）を追加
- docs/tooling (#78, CR-7): ドキュメントと実装の整合を是正（チャート14種・
  scan-wedge 記述・`pnpm check` 説明、scan-wedge を tsc 化）+ **バージョン整合検査**
  `check:versions`（全マニフェスト version の相互一致 / タグモードでタグ名照合）を追加
- ci (#79, AD-5): テンプレート受け入れ CI（copy→rename→check）+ `rename.mjs` の
  統合テスト（Node 標準 `node:test`）を追加
- i18n (#81, AD-6 レイヤ①): `@banto/*` 全パッケージの可視文言を**注入対応化**。
  現行日本語をデフォルトに残した `messages` props / メッセージ引数で上書き可能にし
  （`forms/validate.ts` の既存パターンを横展開）、辞書・`t()`・依存追加なし・
  byte-identical・後方互換。②仕組み・③辞書・docs 英語化は実需ドリブンで保留
- docs (#82, AD-4): template-scope §7 コピー面積縮小の着手トリガに「外部採用者
  フィードバック」を追加
- fix (#83, PR-C): Tauri デスクトップ Webview に **CSP を設定**（`app.security.csp` を
  null → LAN 側 `security_headers.rs` と対称。差分は `connect-src` の Tauri IPC のみ）。
  実機 Windows のビルド + スモークで確認。app.html インラインスクリプトは SvelteKit
  ブートストラップのビルド毎ハッシュ変動のため `'unsafe-inline'` を踏襲（LAN と同じ）
- fix (#84): デスクトップの CSV エクスポートを `exports/` フォルダ書き出し +
  フォルダを開く方式に（WebView2 が保存ダイアログを出さない問題。backup と同じ
  流儀・依存追加なし。Tauri コマンド `items_export_csv_to_folder`、`DESKTOP_ONLY` 分類）
- docs (#85, AD-1/AD-2): README に「対象読者 / 非対象」ポジショニング宣言と
  スクリーンショット3枚（`docs/assets/`）を追加（採用者向け導線）
- chore (#86, CR-7): 全マニフェストの version を **0.1.1 に整合**（既存 v0.1.1 タグ /
  CHANGELOG [0.1.1] とのドリフトを解消）

- M24: `@banto/charts` に **積立エリア（`StackedAreaChart`）** と
  **ガントチャート（`GanttChart`）** を追加（全14種）。積立棒は従来どおり
  `BarChart` の `stacked`。積立エリアは既存 `core/stack.ts` を再利用し、境界間
  バンドの新規純関数 `bandAreaPath` で塗る（`LineChart` のズーム/第2Y軸と
  衝突するため専用コンポーネント）。ガントは純関数 `core/gantt.ts`
  （`toMs`/`ganttDomain`/`ganttLayout`）+ 時間軸バー・進捗・「今日」マーカー
  （依存線は非スコープ）。日付は `formatDate` 委譲で日付ライブラリ非同梱
  （依存を足さない）。ユニットテスト14件追加、生色値なし。ダッシュボードデモ
  への配線は visual baseline 再生成が要るため別 PR（roadmap M24）

- docs: 保守性コードレビューの不変条件機械検査化を **CR-1 / CR-2 で打ち止め**と
  決定し、理由を maintainability-review-2026-07.md §4.1 に記録。機械検査の3条件
  （背骨 / 静かに壊れる / AI が無自覚に壊す）に照らし、CR-4 は不採用、CR-5 は
  機会的、CR-3 は実需ドリブンで見送り。ガードレール自体が保守負担・偽の安心感に
  なる手前で止める判断

- ci: `verify:architecture` に rule 9「§6 セキュリティ不変条件」を追加（CR-2）。
  §6 のうち静的テキストで低誤検知に検査できる2件を機械化: (A) `NewAttachment` に
  `mime` フィールドが無い（クライアント申告 MIME を受け取らず、判定は
  `detect_mime` のマジックバイトのみ）、(B) `settings_get`/`settings_set` が同一
  Admin ゲート（「同一ストアでも権限の非対称を作らない」）。順序依存・
  セマンティックな項目（body limit の順序・監査 detail に秘密を入れない等）は
  レビュー/テスト担保のまま。conventions §6 の該当2箇所を [機械検査済み] に更新

- ci: `verify:architecture` に rule 8「REST/Tauri 両経路対称」を追加（CR-1、
  conventions §1）。このテンプレートの背骨の不変条件でありながら従来は機械検査が
  無く、AI が mutating 操作を片方の経路にだけ足しても落ちる検査が無かった
  （`src-tauri` は非コンパイル環境で実行検証も不可）。`DUAL_PATH` マニフェスト
  （20対、所有者確認済み分類）+ 完全性チェックで、未分類の Tauri コマンド /
  REST ルート追加を CI で捕捉する。アンカーは Tauri コマンド定義と
  `rest/mod.rs` の Route table（実 `.route()` 宣言との doc-sync 併設）。依存追加
  なし。conventions §1 を [機械検査済み] に更新

- docs: 保守性コードレビュー（Rustサービス+サーバ層、AI中心保守が前提）の所見と
  不変条件の機械検査化ロードマップ（CR-1〜CR-5）を
  [maintainability-review-2026-07.md](docs/maintainability-review-2026-07.md) に
  記録。人間の保守性とAI保守性の分岐点を整理し、conventions.md のうち機械検査に
  落ちていない不変条件（特に §1 両経路対称）を優先的に検査化する方針。
  improvement-plan-2026-07.md から参照

- ci/docs: `verify:architecture` に「ドキュメント整合性」ルール（rule 7）を追加。
  `docs/`・README・AGENTS・CLAUDE 内の `@banto/*` 参照が実在パッケージのみで
  あることを機械検査し、実在しない `@banto/grid-core` 等の掲載（今回修正した
  ドリフト）を CI で防ぐ。実在パッケージ名は `packages/*/package.json` から
  動的取得するため追加/改名に自動追従。依存追加なし（Node 標準のみ）

- docs: ドキュメントと実装の不整合を修正。(1) ui-framework-spec §2.1 の対象
  パッケージ表から実在しない `@banto/grid-core`/`@banto/dock-core` を除去し、
  ヘッドレスロジックは各 `-svelte` パッケージ内 `src/core/` に内包（§14 決着）と
  明記。(2) 同表の `banto-storage` の PostgreSQL 記述を実装状況（v1 は SQLite
  のみ、postgres は feature 定義止まり — §12.1 注記）に整合。(3) v1後追加の
  オプション拡張パッケージ（report/attachments/scan-wedge、M19〜21）への参照を
  追記。(4) AGENTS.md/CLAUDE.md の E2E 検証コマンドを実在しない
  `pnpm -C apps/admin-template test:e2e` から実際の `pnpm e2e` に修正。
  (5) template-scope のクレート化計画表に、`rest.rs` が P3-1 で `rest/` へ
  分割済みである旨を反映

- P4-9: スキャフォールド・プリセット（`minimal`/`standard`/`full`）の**設計を
  確定**（[docs/scaffold-presets-plan.md](docs/scaffold-presets-plan.md)、設計のみ・
  実装は P2-1 v2 の後）。プリセットは §3 オプション資産の削除手順の自動実行で
  あり、コア（auth/audit/settings/backup/CSV/shell）や runtime 機構には触れない。
  ChatGPT レビュー当初案の "industrial"（別リポジトリ `banto-industrial` と混同）を
  避け命名を是正。remover 関数群 + rename.mjs のエンジン再利用・依存追加なしで
  構成し、各プリセットのビルド緑を受け入れ条件にする方針を明記

- docs: v2 検討事項の決着とドキュメント棚卸し。TLS 本体（組み込み rustls）と
  サーバログ（`tracing`）は、いずれも conventions §3 が退けた依存追加のため
  実装ではなく ADR で決定を記録（[ADR-0003](docs/adr/0003-tls-via-reverse-proxy.md)
  リバースプロキシ終端を正式・組み込み TLS は保留、
  [ADR-0004](docs/adr/0004-server-logging-eprintln.md) `eprintln!` 継続・
  `tracing` は保留）。あわせて improvements.md の「まとめ」から完了済み項目
  （Dependabot/コンポーネントテスト）を除去、改行正規化を実質完了（CRLF 0件）と
  確認、spec §6.1/§6.3 の陳腐化した「v2以降」注記（複合/レーダー/ヒートマップ/
  ゲージ・SVGエクスポート＝M13/M22 で実装済み）を訂正

- P4-2: 仮想スクロールの計測ベンチを追加（`@banto/grid-svelte`、
  `pnpm bench`）。per-frame 処理（`computeWindow` + 可視ウィンドウ slice）が
  総行数に依存しないこと（10k/100k でほぼ同一）を実証し、sort/filter の
  総行数依存コストも計測。vitest bench でホットパスを計測する方式（ブラウザ
  FPS ではなく決定的・CI 非ゲート・依存追加なし）。代表結果はベンチ冒頭に常設

- P4-3: README LAN 節に「同時書き込みとSQLite（WAL）」節を追加。
  デスクトップ + 組み込みサーバは同一プロセス・単一プール共有で書き込みが
  シリアライズされ、DB は WAL モードで開くこと（別プロセスからの同時
  アクセスは避けるべき点も）を明記

- P4-7: ADR（Architecture Decision Record）を `docs/adr/` に導入。README
  （ドキュメント3分類の役割分担: コードコメント / conventions.md / ADR）+
  テンプレート + 最初の ADR 2件（0001 REST/Tauri 二経路対称、0002 依存
  最小化）。ADR は「退けた代替案とその理由」に絞り、conventions.md 冒頭
  から参照。既存判断のバックフィルは一括せず次に触れる時に1件ずつ起こす

- P4-1: `FilterPopover` の dismiss 挙動テストを追加（`@banto/grid-svelte`、
  9件）。実装精査の結果 Tab 巡回型フォーカストラップではなく「Escape /
  外側 pointerdown で閉じる」dismiss 型と判明したため、その実挙動
  （dialog 意味論・apply/clear/Enter 含む）を固定。improvements.md §8 の
  記述も実態に訂正

- fix(backup): `BackupService::create` の `created_at` を、生成した
  ファイルの mtime（`list()` と同一の取得源）から算出するよう修正。
  従来は `datetime('now')` 由来で、`VACUUM INTO` が秒境界をまたぐと
  create と list で最大1秒ずれる不整合があり、Windows で決定論的に
  `create_then_list_then_read_round_trips` を落としていた（P3-3 の CI で
  顕在化）
- P3-3: Svelte コンポーネントテストを導入（`@banto/forms` の `BantoForm`・
  `@banto/grid-svelte` の `BantoGrid` にマウント+基本操作テストを各5件）。
  `@testing-library/svelte` + `jsdom` を両パッケージの devDependencies に
  追加し、component テストのみ `// @vitest-environment jsdom` で opt-in
  （純ロジックテストの環境は不変、dependencies/peerDependencies は空を維持）
- P3-6/P4-4: CI の全サードパーティ Action をコミット SHA に固定し
  （checkout/pnpm-action-setup/setup-node/rust-cache/upload-artifact/
  install-action/github-script の7種。`dtolnay/rust-toolchain@stable` は
  ref がツールチェーン選択を兼ねる仕様のため意図的に非固定）、Dependabot
  （`.github/dependabot.yml`、github-actions/npm/cargo をグループ化週次）を
  導入して追従を自動化
- P4-6: `docs/improvements.md` を「未解決課題の調査記録」に絞り、対応済み
  項目の実装記録を `docs/history/improvements-archive.md` へ分離
  （各項目にスタブ + アーカイブリンクを残し追跡可能に）
- P3-5: アーキテクチャ規約の機械検査 `pnpm verify:architecture` を新設し
  CI の frontend ジョブで強制（サービス層の tauri/axum 非依存・パッケージ間
  import ゼロ・`$lib` import 禁止・`{@html}`/生色値の理由付き許可リスト・
  依存空の6ルール。conventions.md に [機械検査済み] 注記）。charts の
  ズームリセットボタンの生 box-shadow をトークン化
- P2-2: 英語版 README（`README.en.md`、1ページ要約）を追加
- P2-3: 全9パッケージに README を追加（役割・最小コード例・依存ゼロ方針・
  git サブディレクトリ依存での消費方法）
- P2-1: テンプレート初期化スクリプト `scripts/rename.mjs` を新設
  （`--name`/`--title`/`--identifier`/`--repo` で package.json×2・
  `--filter` 参照・tauri.conf.json・ブランド表示・E2E アサーション・
  リポジトリ URL を一括書き換え。Node 標準ライブラリのみ・`--dry-run`
  対応・再実行安全。README「コピーとリネーム」をスクリプト前提に改訂）
- M23: スキーマ→グリッド列の自動導出 `columnsFromSchema` を
  `@banto/grid-svelte` に追加（フォームと同一ルール・同一メッセージの
  バリデータ込み。items 一覧を導出ベースへ書き換え、仕様 §3.1 の
  「スキーマを1つ書けば一覧と編集フォームが両方生える」を実装）
- refactor: `rest.rs`（4,069行）をリソース別モジュールへ分割
  （`rest/mod.rs` = ルート表 doc + 共有ガード + `api_router`、
  `rest/{items,users,auth,ui_settings,audit,backups,attachments}.rs`、
  テストは `rest/tests.rs`。公開 API（`api_router` /
  `audited_credential_verifier`）のパスは不変。improvement-plan P3-1）
- refactor: `setup.ts` を分割し、リソース定義を `resources/items.ts` +
  `resources/index.ts` へ、環境判定を `environment.ts` へ、デモ認証を
  `providers/demo.ts` へ分離（既存の公開エクスポートは `setup.ts` から
  re-export され後方互換。improvement-plan P3-4）
- ci: Tauri compile check ワークフロー `tauri-check.yml` を新設
  （`cargo check -p admin-template` を ubuntu/windows で、Tauri側を触る
  PR/main push + 週次スケジュールで実行。週次失敗時は Issue 自動起票。
  improvement-plan P3-2）
- docs: 改善計画フェーズ1（README 5分クイックスタート・SQLite期待値明記・
  リソース追加レシピ `docs/recipes/add-resource.md` 新設・LAN HTTP警告 +
  Caddy TLS終端例・依存判断基準・AGENTS.md Definition of Done・roadmap
  M23候補登録）
- fix(e2e): vite preview を 127.0.0.1 に明示バインドし、CIのE2Eジョブが
  恒常失敗していた webServer タイムアウトを解消（webServer stdout の
  パイプ化も恒久化）(#37)
- docs: AIレビュー統合の改善計画 `docs/improvement-plan-2026-07.md` を
  新設し、E2E障害の事後記録を improvements.md §4.1 に追記 (#36, #38)
- M18: 基盤整備の残ギャップ解消（M18 完了。CIのRustジョブへ
  `banto-attachments` 追加、E2E visual regression + axe-coreジョブ追加、
  全9パッケージの `publish --dry-run` 確認、template-scope.md §6の
  チェック消込）(#32)
- M19: 帳票/印刷 `@banto/report`（MDテンプレート + データバインド +
  印刷CSS + items日報デモ）(#31)
- M21: バーコード/QR wedge入力検出 `@banto/scan-wedge`（キーボード
  ウェッジ検出ヘッドレスコア + Svelteアクション、テンプレート本体には
  未配線・レシピのみ）(#30)
- M20: 添付ファイル/画像管理 `banto-attachments` + `@banto/attachments`
  （アップロード/サムネイル/一覧 + REST/Tauri/監査ログ配線 + items
  デモ配線）(#29)
- docs: M19〜M21の提供形態を「パッケージ + 削除可能デモ + レシピ」方式に
  決定 (#28)
- a11y: dock-svelte/grid-svelteの既知アクセシビリティ2件を改修し、
  axe-coreスキャンの除外リストを撤去（8スキャン全通過）(#27)
- M22: ビジュアルリフレッシュ検証基盤（Playwright visual regression +
  axe-core、Phase 0）を追加しM22をroadmapに登録 (#26)
- M22: ビジュアルリフレッシュ実装（実装単位1〜6。Modern Operations
  Console化 — トークン拡張・密度軸・共通UI・アイコン統一・シェル刷新・
  View Transitions）(#25)
- docs: メニュー一式を計画へ追記し、実装レベルの設計書
  （visual-refresh-design.md）を新規作成 (#24)
- docs: visual-refresh-plan をレビュー反映で改訂 (#23)

## [0.1.1] - 2026-07-12

- chore: リポジトリ公開化に向けて全パッケージのライセンス表記をMITに
  統一（`packages/*/package.json` の `license` を `UNLICENSED` から
  `MIT` へ戻し、パッケージ個別の `LICENSE` ファイルを削除）(#22)
- docs: パッケージ配布方式をgitサブディレクトリ依存に確定（`@banto`
  スコープがGitHub Packagesで使えないと判明したため、GitHub Packages案は
  棚上げ）(#21)

## [0.1.0] - 2026-07-12

最初のタグ付きリリース。M0〜M18の累積。

**M0〜M9**（[ui-framework-spec.md](docs/ui-framework-spec.md) §15。
バージョンタグ導入前のためPR番号なし、1行要約）:

- M0: モノレポ + テンプレートアプリの骨格（SvelteKit + Tauri v2 +
  シェルレイアウト + ルーティング + テーマ切替/設定画面）
- M1: グリッドコア（クライアントモード、仮想スクロール、ソート/フィルタ、
  列リサイズ/並び替え）
- M2: `admin-core`（リソース定義・`DataProvider`/`AuthProvider`・
  コンポーザブル）+ スキーマ駆動フォーム + CRUDページ雛形（グリッド+
  フォーム+Rustサービス層+sqlxリポジトリ貫通）+ 認証/ログイン雛形
- M3: グリッド セル編集・範囲選択・コピー&ペースト
- M4: チャートv1（折れ線/棒/円/散布図/スパークライン）+
  ダッシュボードページ
- M5: グリッド サーバーモード（`getList`経由のTauri連携）、グルーピング
- M6: 組み込みWebサーバ（サービス層のREST公開、静的配信、
  `HttpDataProvider`、認証のREST対応+CSRF、`SettingsProvider`抽象、
  SSEイベント配信、設定画面トグル+URL/QR表示）
- M7: ドッキングレイアウト（フローティングウィンドウのみ）
- M8: ドッキング（分割・タブ化・スナップ）+ ダッシュボードへの統合
- M9: テーマ層の整理、MITライセンス、npm公開準備、テンプレートの
  ドキュメント整備

補足（M9〜M10のあいだ、2026-07-08、マイルストーン番号なし）: CI導入
（GitHub Actions）、リポジトリを `my-template` から `banto` へ改名、
セッション有効期限・ログインレート制限の実装、Node 24 LTS対応
（[improvements.md](docs/history/improvements.md) §0/§1/§2.1/§2.2/§3.2）。

**M10〜M18**（[roadmap.md](docs/roadmap.md)、PR番号付き）:

- M10（#11）: ユーザー管理UI + RBAC（admin/editor/viewerの3ロール）
- M11（#12）: 自動ログイン（ログイン不要モード + デスクトップkeyring
  自動ログイン + LAN Remember me）
- M12（#13）: Glassテーマプリセット + SettingsProvider移行（UI設定を
  localStorageからSQLite設定DBへ）
- M13（#14）: チャート拡張（ズーム/パン・十字カーソル・しきい値バンド・
  第2Y軸・ストリーミング更新 + ヒストグラム/パレート図/箱ひげ図）
- M14（#15）: 監査ログ（`audit_log`テーブル・サービス層記録点・
  保持ポリシー・閲覧ページ）
- M15（#16）: CSV/Excelエクスポート・インポート（RFC 4180準拠コア +
  バルクインポートAPI + itemsページUI）
- M16（#17）: コマンドパレット（Ctrl+K、ナビ定義からの自動導出 +
  RBAC連動）
- M17（#18）: SQLiteバックアップ/リストア（`VACUUM INTO` +
  ステージング方式リストア）
- M18（#20）: 基盤整備 Phase A〜C（lint/format基盤・Playwrightスモーク
  E2E・パッケージ配布可能化）— 残ギャップは `[Unreleased]` の #32 で解消

[unreleased]: https://github.com/tyaro/banto/compare/v6.9.1...HEAD
[6.10.0]: https://github.com/tyaro/banto/compare/v6.9.1...v6.10.0
[6.9.1]: https://github.com/tyaro/banto/compare/v6.9.0...v6.9.1
[6.9.0]: https://github.com/tyaro/banto/compare/v6.8.0...v6.9.0
[6.8.0]: https://github.com/tyaro/banto/compare/v6.7.2...v6.8.0
[6.7.2]: https://github.com/tyaro/banto/compare/v6.7.1...v6.7.2
[6.7.1]: https://github.com/tyaro/banto/compare/v6.7.0...v6.7.1
[6.7.0]: https://github.com/tyaro/banto/compare/v6.6.0...v6.7.0
[6.6.0]: https://github.com/tyaro/banto/compare/v6.5.0...v6.6.0
[6.5.0]: https://github.com/tyaro/banto/compare/v6.4.0...v6.5.0
[6.4.0]: https://github.com/tyaro/banto/compare/v6.3.2...v6.4.0
[6.3.2]: https://github.com/tyaro/banto/compare/v6.3.1...v6.3.2
[6.3.1]: https://github.com/tyaro/banto/compare/v6.3.0...v6.3.1
[6.3.0]: https://github.com/tyaro/banto/compare/v6.2.0...v6.3.0
[6.2.0]: https://github.com/tyaro/banto/compare/v6.1.0...v6.2.0
[6.1.0]: https://github.com/tyaro/banto/compare/v6.0.0...v6.1.0
[6.0.0]: https://github.com/tyaro/banto/compare/v5.1.0...v6.0.0
[5.1.0]: https://github.com/tyaro/banto/compare/v5.0.0...v5.1.0
[5.0.0]: https://github.com/tyaro/banto/compare/v4.0.0...v5.0.0
[4.0.0]: https://github.com/tyaro/banto/compare/v3.0.1...v4.0.0
[3.0.1]: https://github.com/tyaro/banto/compare/v3.0.0...v3.0.1
[3.0.0]: https://github.com/tyaro/banto/compare/v2.1.1...v3.0.0
[2.1.1]: https://github.com/tyaro/banto/compare/v2.1.0...v2.1.1
[2.1.0]: https://github.com/tyaro/banto/compare/v2.0.0...v2.1.0
[2.0.0]: https://github.com/tyaro/banto/compare/v1.7.3...v2.0.0
[1.7.3]: https://github.com/tyaro/banto/compare/v1.7.2...v1.7.3
[1.7.2]: https://github.com/tyaro/banto/compare/v1.7.1...v1.7.2
[1.7.1]: https://github.com/tyaro/banto/compare/v1.7.0...v1.7.1
[1.7.0]: https://github.com/tyaro/banto/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/tyaro/banto/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/tyaro/banto/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/tyaro/banto/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/tyaro/banto/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/tyaro/banto/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/tyaro/banto/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/tyaro/banto/compare/v0.1.2...v1.0.0
[0.1.2]: https://github.com/tyaro/banto/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/tyaro/banto/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/tyaro/banto/releases/tag/v0.1.0
