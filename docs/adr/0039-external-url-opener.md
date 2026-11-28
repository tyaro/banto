# ADR-0039: 外部の URL は、scheme を限った 1 つの関数と、範囲を絞った opener plugin で開く

> English: [0039-external-url-opener.en.md](0039-external-url-opener.en.md)

- 状態: Proposed
- 日付: 2026-11-29
- 関連: Issue #1071（前半。手元の PDF を開く後半は別の PR・別の判断）/
  [conventions.md](../conventions.md) §3・§5・§6・§10 / [ADR-0002](0002-minimal-dependencies.md)・
  [ADR-0037](0037-tauri-panel-plugin.md) / [レシピ](../recipes/open-external-url.md)

## コンテキスト

デスクトップ版（Tauri）の業務画面には、部品手配のサイトなど**外部の URL を既定のブラウザで開く**操作がある。
テンプレートの `src-tauri` には opener・shell 系の plugin が無く、capability も無い。下流がアプリごとに opener を
足すと、**開いてよい範囲の制限**（任意の scheme・任意のパスを開かせない）をアプリごとに作ることになる。
Tauri の opener plugin の既定の permission（`opener:default`）は `http:`・`mailto:`・`tel:` と「ファイルの場所を開く」まで
許すので、そのまま写すと広い。

同じ画面はブラウザ（LAN 配信）でも動く。呼び出しは 1 つにして、経路の違いを画面に漏らさない（conventions §10）。

## 決定

### 1. 規則と経路の切り替えは `@banto/admin-core` の `openExternalUrl` に置く

`packages/admin-core/src/externalUrl.ts`。`checkExternalUrl`（検査だけ）と `openExternalUrl`（検査して開く）。

- 絶対 URL だけ（`new URL(value)` を base なしで読む）。相対 URL・`//host/path` は、アプリの origin に解決せずに拒む。
- scheme は `allowedSchemes` にある物だけ。**既定は `https:` だけ**。
- `javascript:`・`vbscript:`・`data:`・`blob:`・`file:` は、`allowedSchemes` に書いても拒む。
- 開くのは渡した文字列ではなく、読み直した `href`。確かめた物と開く物を同じにする（前後の空白・途中のタブと改行・
  大文字の scheme は、URL の規則どおり正規化される）。
- **例外を投げず、`{ ok: true, url }` か `{ ok: false, reason }` を返す**。理由（`invalid-url`・`forbidden-scheme`・
  `scheme-not-allowed`・`unavailable`・`open-failed`）ごとの文言はアプリが持つ（conventions §13）。
- Tauri の中（注入した `isTauri()` が真）では `invoke('plugin:opener|open_url', { url })`、それ以外は
  `window.open(url, '_blank', 'noopener,noreferrer')`。

### 2. `isTauri`・`invoke` は注入し、npm の `@tauri-apps/plugin-opener` は足さない

admin-core は `svelte` 以外を import できない（conventions §5、rule `package-bare-imports`）。`panelWindow.ts` と同じく
`isTauri`・`invoke` を受け取り、コマンド名（`OPEN_URL_COMMAND`）を定数で持つ。テンプレートの
`src/lib/banto/openExternal.ts` が、アプリの `isTauri` と `@tauri-apps/api/core` の `invoke` を渡す。

`@tauri-apps/plugin-opener` の `openUrl(url)` がすることは、この 1 行の `invoke` だけ。npm の依存を足すと、Rust の
crate と版を揃え続ける手間と、外部利用 fixture・dependabot の追従が増える。コマンド名と引数（`open_url`・`url`）は
plugin の permission（`allow-open-url`）と対の公開の形で、v2 の間は変わらない前提にする。

### 3. Rust の側は公式の `tauri-plugin-opener` を使い、capability は scope つきの `allow-open-url` だけ

```json
{ "identifier": "opener:allow-open-url", "allow": [{ "url": "https://*" }] }
```

- `opener:default`・`opener:allow-open-path`・`opener:allow-reveal-item-in-dir`・`opener:allow-default-urls` と、scope の
  無い `"opener:allow-open-url"` は入れない。
- scope の entry は `url` だけ（`app` を書かないので、開くプログラムを指定した呼び出しは通らない。`path` の entry は
  ファイルを開く側なので書かない）。
- scope の照合は大文字小文字を区別する glob。フロントは正規化した `href`（scheme は小文字）を送るので合う。
- フロントの `EXTERNAL_URL_SCHEMES` と scope が同じ scheme を指すことを、テンプレートの
  `src/lib/banto/openExternal.test.ts` が固定する（`src-tauri` は frontend の job でコンパイルされないので、JSON を読む）。
  opener の permission が上の 1 つだけであることも同じ試験が固定する。
- plugin が持つ「`<a target="_blank">` のクリックを自動で opener へ回す」script は切る
  （`Builder::open_js_links_on_click(false)`）。検査を通る道を 1 つにし、既存のリンク（grid の `renderer: 'link'` など）の
  挙動を変えないため。

### 4. CSP は変えない

デスクトップは既存の Tauri IPC（`connect-src` の `ipc:`）、ブラウザは新しいタブへの移動で、どちらも今の CSP の範囲。

### 5. 依存の例外（conventions §3 の 8 件目）

`apps/admin-template/src-tauri` が `tauri-plugin-opener`（2.x）を直接の依存にする。`Cargo.lock` に増える crate は 33:
`tauri-plugin-opener`・`open`（とその Linux・WSL 向けの `is-wsl`・`is-docker`）のほかは、Linux で「ファイルの場所を開く」に
使う `zbus` の系統（約 30）。**Windows のビルドに新しく入るのは `tauri-plugin-opener` と `open` の 2 つ**（`glob`・`dunce`・
`windows` は既にある）。`src-tauri` だけの依存なので、headless の crate（`banto-serve` など）には入らない。

判断基準（conventions §3）への当てはめ: セキュリティの境界に関わる（OS に URL を渡す所。自前だと OS ごとの
引数の扱いを自力で追う）・成熟している（Tauri の公式 plugin）・capability の scope という既製の 2 段目の守りが付く。
欠点は Linux のビルドに `zbus` の系統が入ること（使わない `reveal_item_in_dir` のため。feature で外せない）。

## 検討した代替案

- **案 A（採用）**: admin-core の関数 + 公式の opener plugin を scope つきで。
- **案 B（不採用）**: 自前の Tauri コマンド（Windows は `ShellExecuteW`、ほかは `xdg-open`・`open`）。
  依存は増えないが、OS に文字列を渡す所を自前で持つことになり（引数の注入・OS ごとの違い）、Rust の側の検査も
  自前で書く。capability の scope のような宣言的な 2 段目も無い。conventions §3 の「セキュリティの境界は依存を前向きに」に当たる。
- **案 C（不採用）**: `tauri-plugin-shell` の `open`。opener plugin に置き換えられた古い口で、プロセスの起動の機能と
  同じ plugin に入っている。
- **案 D（不採用）**: デスクトップでも `window.open` / `<a target="_blank">` に任せる（plugin の自動の script）。
  アプリの検査を通らない道ができ、既存のリンクの挙動も変わる。
- **npm の `@tauri-apps/plugin-opener` を使う案**: 決定 §2 のとおり退けた。plugin のコマンドの形が変わったら
  （major の更新）、`OPEN_URL_COMMAND` と引数を直す。
- **既定に `http:`・`mailto:`・`tel:` も入れる案**: 退けた。狭く始めて、要るアプリが 2 か所（関数と scope）に足す。
- **例外を投げる案**: 退けた。開けなかった理由を画面の文言に写すのが主な使い方で、`try`/`catch` と理由の判別を
  画面ごとに書かせない。

## 帰結

- テンプレートを写したアプリは、`src-tauri` の 3 か所（`Cargo.toml`・`lib.rs` の `.plugin(...)`・capability）と
  `src/lib/banto/openExternal.ts` を取り込むと使える。取り込まないアプリには影響しない。
- scheme を足すときは `EXTERNAL_URL_SCHEMES` と capability の scope の 2 か所（試験が一致を見る）。
- ブラウザでは、ポップアップが止められても `ok: true` になる（`noopener` の `window.open` は結果を返さない）。
- 実機で確かめること（CI はコンパイルまで）: デスクトップで https の URL が既定のブラウザで開く、scope の外
  （`http:`）を `invoke` で直に呼んでも断られる、`<a target="_blank">` の挙動が前と同じ。
- ホストは絞らない。開いてよい相手かどうかは URL を作る側（アプリ）が決める。
- 手元のファイルを開く口（Issue #1071 の後半）は、この関数に足さない（`file:` は常に拒む）。別の口と別の範囲の決め方にする。
