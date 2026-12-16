# レシピ: 画面の文言の実行時の上書き（画面側の仕組み）

作成日: 2026-12-16（#1266 段階 2。トラックB＝アプリ作者向け）

管理者が再ビルドなしに画面の文言を変えるための仕組みのうち、**画面側**（差し替え口・起動時の読み込み・控え）の説明。
設計と判断は [ADR-0044](../adr/0044-runtime-message-overrides.md)。サーバー側（表・REST・Tauri コマンド・検査）は
`crates/banto-admin-services/src/message_overrides.rs` の先頭の doc にある。

> **編集画面はまだ無い**（段階 3）。今は `PUT /api/message-overrides`（管理者）か Tauri の `message_overrides_save` で
> 保存した文言が、次にページを開いたときに出る。

## 1. 構成（3 ファイル + 配線 2 行）

| ファイル                                                      | 役割                                                                                                                                                                                                  |
| ------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `apps/admin-template/vite/messageOverrides.ts`                | Vite プラグイン。Paraglide が生成した `src/lib/paraglide/messages/*.js` の関数それぞれに「上書きがあればそれを返す」2 行を足し、**照合値**をビルド時の定数 `__BANTO_MESSAGE_FINGERPRINT__` として渡す |
| `apps/admin-template/src/lib/banto/messageOverrides.ts`       | 実行時の本体。上書きを持ち、`{name}` を差し込んで返す。生成コードの全関数から呼ばれる                                                                                                                 |
| `apps/admin-template/src/lib/banto/messageOverridesLoader.ts` | 起動時の読み込みと控え（localStorage）                                                                                                                                                                |
| `vite.config.ts` の `messageOverrides()`                      | プラグインの登録。**`paraglideVitePlugin` の後ろ**に置く                                                                                                                                              |
| `src/lib/banto/setup.ts` の `startMessageOverrides(...)`      | `bantoReady` の中（Tauri・サーバーの分岐）で 1 回だけ読む。demo は読まない                                                                                                                            |

- `m['キー']()` の呼び出し側・キーの型・標準の文言は変わらない。
- **文言はただの文字列**。`{name}` を置き換えるだけで、HTML としては扱わない（`<b>` と書けば `<b>` と表示される）。
- 文言の値が文字列でないキー（variants）は上書きの対象外（サーバーも配信しない）。
- Vitest は別の設定（`vitest.config.ts`）なので差し替え口を通らない。単体試験の文言は常に標準の文言。

### 生成コードの形が変わったとき

プラグインは、生成コードが想定の形（`export { 関数 as "キー" }` が 1 つ、`const locale = …` の行が 1 つ、関数の頭が
`((inputs = {}, options = {}) => {` か `((i, options = {}) => {`）でなければ **ビルドを止める**。ビルドの終わりには、
上書きできるキーの数だけ差し替え口が入ったかも確かめる。Paraglide の更新で `unexpected Paraglide output` や
`hooked N of M messages` が出たら、プラグインの正規表現を新しい形に合わせる（黙って通すと、機能だけが消える）。
`apps/admin-template/vite/messageOverrides.test.ts` が、いま入っている Paraglide の生成物の全ファイルで同じ確認をする。

### 照合値

サーバーと画面が、基準の言語（`project.inlang/settings.json` の `baseLocale`）の `messages/<baseLocale>.json` から同じ値を計算する
（キーと差し込み名の一覧の SHA-256。文言そのものは含めない）。画面は、配信と控えの照合値が自分のビルドの値と違えば使わない。
**キーや差し込み名を変えたら、画面とサーバーの両方をビルドし直す**（片方だけ新しいと、上書きは出ず標準の文言になる）。
dev server は、`messages/<baseLocale>.json` の変更で照合値が変わると自分で再起動する。

## 2. 起動時の読み込みと控え

- 読むのは 1 ページにつき 1 回。**上限は 2 秒**（`MESSAGE_OVERRIDES_TIMEOUT_MS`）。その間は起動中の表示のままで、
  過ぎたら待つのをやめて開く。ページを開いている間は文言を変えない（保存した変更は、次にページを開いたときに出る）。
- **取得に成功したら、その結果で決める**。照合値が合えば配信された上書きを使い、合わなければ標準の文言で開く。
  どちらの場合も控えを配信の内容で置き換える（空でも、照合値が違っても）。標準へ戻したあとに通信が切れても、
  古い上書きは戻らない。
- **控えを使うのは、取得に失敗したか、2 秒で終わらなかったときだけ**（通信できない、サーバーが古くて口が無い＝404、
  壊れた応答）。控えの照合値がビルドの値と違えば使わず、標準の文言で開く。
- 2 秒を過ぎて届いた結果（Tauri の `invoke` は中断できない）は、その画面では使わないが控えには保存する。
- 控えは**読み込みごとに別のキー**へ書き、その読み込みを始めたときにあった控えだけを消す。2 つのタブが重なると控えが複数残ることがある。
  内容が違えばどれが新しいか分からないので**どれも使わず**、次に取得できるまで、通信なしの起動は標準の文言になる。
  書く順番や時計には左右されない。
- 控えの置き場所は `localStorage` の `banto.messageOverrides.<tauri|server>:<ベースパス>#<読み込みごとの番号>`。配備先（ベースパス）ごと、
  動かし方ごとに分かれる。`localStorage` が使えない・満杯・中身が壊れているときは、控えが無いものとして起動する
  （新しい控えを書けなかったときは、古い控えを消す）。
- どの失敗も起動を止めない。サーバーに接続できないときの起動画面と再試行（`startup.ts`）は、この読み込みより前に終わっていて、
  変わらない。
- 起動画面（`bantoReady` を待つ間の表示）の文言は、読み込みより前に出るので標準の文言のままになる。

## 3. 標準の文言で開き直す（そのタブだけ）

上書きのせいで画面が使いにくくなったとき（メニューの名前が分からなくなった、など）のための手段。

| すること                   | URL                                                                                                                           |
| -------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| このタブを標準の文言で開く | アプリのどの URL でもよいので `?banto-messages=standard` を付けて開く（例: `http://host:8721/login?banto-messages=standard`） |
| 元（管理者の文言）へ戻す   | `?banto-messages=custom` を付けて開く。またはタブを閉じる                                                                     |

- 指定は `sessionStorage`（`banto.messageOverrides.standard`）に残るので、**そのタブの中の再読み込み・画面の移動・URL の打ち直しでは
  効き続ける**。ほかのタブ・ほかの利用者・保存済みの上書きには影響しない。タブを複製すると、複製先にも引き継がれる。
- 標準の文言で開いている間は、上書きを読みに行かず、控えも変えない。
- Tauri のウィンドウには URL 欄が無い。検索欄のコマンドは編集画面（段階 3）と一緒に入る。それまでは
  `setStandardMessagesForTab(true)`（`messageOverridesLoader.ts`）を呼んでから再読み込みする関数だけがある。

## 4. `banto.i18n` が `"raw"` のアプリ・機能を外す

- `package.json` の `banto.i18n` が `"raw"`（`pnpm scaffold --preset display`。[conventions §13](../conventions.md#i18n-messages)）の
  アプリでは、プラグインは**何もしない**（差し替え口も照合値も入らない）。照合値が無いので、画面は上書きを読みにも行かない。
  手を入れる所は無い。
- `"keys"` のアプリで機能を外すには、`vite.config.ts` の `messageOverrides(),` の 1 行（と import）を消す。これだけで
  差し替え口も読み込みも止まる。ファイルごと消すなら、あわせて `vite/messageOverrides.ts`・`vite/messageOverrides.test.ts`、
  `src/lib/banto/messageOverrides*.ts`、`setup.ts` の `startMessageOverrides` の 2 行と import、
  `e2e/visual/message-overrides.spec.ts`、`tsconfig.json` の `include` の `"vite"` を消す。サーバー側は残してよい。

## 5. 確かめ方

- 単体: `pnpm --filter admin-template exec vitest run vite/ src/lib/banto/messageOverrides`
- 画面: `pnpm --filter admin-template build` のあと
  `BANTO_E2E_SERVERS=visual pnpm exec playwright test --config=e2e/playwright.config.ts --project=visual-ui message-overrides`
