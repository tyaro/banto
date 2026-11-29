# レシピ: 外部の URL を既定のブラウザで開く（`openExternalUrl`）

作成日: 2026-11-29（#1071。トラックB＝アプリ作者向け）

部品手配のサイト・メーカーの資料のページなど、**アプリの外の URL** を画面のボタンやリンクから開く。
デスクトップ版（Tauri）では OS の既定のブラウザで、ブラウザ版（LAN 配信・デモ）では新しいタブで開く。
呼び出しは 1 つ（`openExternalUrl`）で、経路は中で分かれる。設計と判断は
[ADR-0039](../adr/0039-external-url-opener.md)。

> **手元の PDF・ファイルを開く機能は、この関数には無い**（`file:` は常に拒む）。資料のフォルダの中の PDF だけを開く口は
> 別にある（[open-local-pdf.md](open-local-pdf.md) の `openLocalDocument`）。

## 1. 使い方

テンプレート（`apps/admin-template`）は配線を済ませてある。画面からは `#lib/banto/openExternal` を呼ぶだけ:

```svelte
<script lang="ts">
	import { openExternalUrl } from '#lib/banto/openExternal';
	import * as m from '#lib/paraglide/messages.js';

	let { orderUrl }: { orderUrl: string } = $props();
	let failed = $state(false);

	async function openOrderPage() {
		const result = await openExternalUrl(orderUrl);
		failed = !result.ok; // result.reason で文言を分けてもよい
	}
</script>

<button type="button" onclick={openOrderPage}>{m['parts.openOrderPage']()}</button>
{#if failed}<p role="alert">{m['parts.openOrderPageFailed']()}</p>{/if}
```

- **利用者の操作（クリック）の中から呼ぶ**。ブラウザは、操作の外の `window.open` を止める。
- **例外は投げない**。戻り値は `{ ok: true, url }`（検査を通り、OS／ブラウザに「開く要求を渡した」印。`url` は渡した、正規化した URL）か
  `{ ok: false, reason }`。文言はアプリのキーで出す（`@banto/admin-core` は文言を持たない）。
- **`ok: true` は「開いた」の保証ではない**。Web 版ではポップアップが止められても `ok: true` になる（§4）。
  成功の表示を出したり、再試行の手段（もう一度押す・URL の表示など）を隠したりする根拠にしない。
- URL が表示の時点で決まっている Web の画面なら、`checkExternalUrl` で検査済みの `href` を普通のリンク
  （`<a href target="_blank" rel="noopener noreferrer">`）で案内する選択肢もある。
- ボタンを出すかどうかを先に決めたいときは、開かずに確かめる `checkExternalUrl(url)` を使う。

`reason` の種類:

| `reason`             | 意味                                                                                       |
| -------------------- | ------------------------------------------------------------------------------------------ |
| `invalid-url`        | 文字列でない、または絶対 URL として読めない（相対 URL・`//host/path`・`example.com` など） |
| `forbidden-scheme`   | 常に拒む scheme（`javascript:`・`vbscript:`・`data:`・`blob:`・`file:`）                   |
| `scheme-not-allowed` | 許していない scheme（既定では `https:` 以外）                                              |
| `unavailable`        | 開く手段が無い（`window` が無い、など）                                                    |
| `open-failed`        | 開く側が断った・失敗した（`error` に中身。デスクトップでは capability の範囲の外など）     |

## 2. 許す範囲

- **既定は `https:` だけ**。`http:`・`mailto:`・`tel:` は、アプリが明示して足したときだけ開く（下の 3.）。
- `javascript:`・`vbscript:`・`data:`・`blob:`・`file:` は、**足しても開かない**。
- 絶対 URL だけ。相対 URL と `//host/path` は、アプリ自身の origin に解決せずに拒む（アプリの中の画面へ移るのは
  `goto` や `<a href>` の仕事で、この関数の仕事ではない）。
- 開くのは、渡した文字列そのものではなく **URL として読み直した結果**（`new URL(value).href`）。前後の空白、途中の
  タブ・改行は URL の規則どおり落ち、scheme とホストは小文字になる。確かめた物と開く物が同じになる。
- ホストは絞らない（`https:` ならどこでも開く）。**開いてよい相手かどうかは、URL を作る側で決める**: 利用者が入力した
  URL をそのまま開く画面では、開く前に URL を画面に見せる・保存できる人をロールで絞る、などをアプリで行う。

守りは 2 段:

1. フロントの検査（`@banto/admin-core` の `checkExternalUrl`）。デスクトップとブラウザで同じ。
2. デスクトップだけ、Tauri の capability の scope。opener plugin が Rust の側で URL を照らし、範囲の外は断る
   （`open-failed`）。フロントの検査を通らない呼び出し（`invoke` を直に呼ぶなど）にも効く。

## 3. scheme を足す（`mailto:` など）

**2 か所を同じにする**（片方だけだと、デスクトップで `open-failed` になるか、検査で止まる）。

`apps/admin-template/src/lib/banto/openExternal.ts`:

```ts
export const EXTERNAL_URL_SCHEMES: readonly string[] = ['https:', 'mailto:'];
```

`apps/admin-template/src-tauri/capabilities/default.json`:

```json
{
	"identifier": "opener:allow-open-url",
	"allow": [{ "url": "https://*" }, { "url": "mailto:*" }]
}
```

`https:`・`http:` は `"<scheme>//*"`、ほかは `"<scheme>*"`。`openExternal.test.ts` がこの 2 か所の一致を確かめる
（ずれると落ちる）。特定のサイトだけに絞りたいときは、scope を `{ "url": "https://parts.example.com/*" }` のように
狭め、`openExternal.ts` の側でもホストを確かめる（試験の期待も合わせて直す）。

capability に足してはいけない物: `opener:default`（`http:`・`mailto:`・`tel:` と「ファイルの場所を開く」まで許す）、
`opener:allow-open-path`（任意のパスを既定のアプリで開く）、`opener:allow-reveal-item-in-dir`、scope の無い
`"opener:allow-open-url"`。`openExternal.test.ts` が、opener の permission が scope つきの `allow-open-url` だけで
あることを固定している。

## 4. デスクトップとブラウザの違い

|                    | デスクトップ（Tauri）                                              | ブラウザ（LAN 配信・デモ）                                                                           |
| ------------------ | ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- |
| 開き方             | opener plugin（`plugin:opener\|open_url`）が OS の既定の扱いに渡す | `window.open(url, '_blank', 'noopener,noreferrer')`                                                  |
| 開く先             | OS の既定のブラウザ（`mailto:` は既定のメールソフト）              | 同じブラウザの新しいタブ                                                                             |
| 2 段目の守り       | capability の scope（Rust の側）                                   | 無い（フロントの検査だけ）                                                                           |
| 開けなかったとき   | `open-failed`（範囲の外・既定のブラウザが無い、など）              | **わからない**（`noopener` では、ポップアップが止められても戻り値で区別できない。`ok: true` になる） |
| アプリとのつながり | 別のプロセス。アプリのセッション・cookie は渡らない                | `noopener` で `window.opener` を切り、`noreferrer` で Referer を送らない                             |
| 端末               | アプリを動かしている PC で開く                                     | 見ている端末（タブレットなど）で開く                                                                 |

CSP の変更は要らない（デスクトップは既存の Tauri IPC、ブラウザは新しいタブへの移動で、どちらも今の CSP の範囲）。

## 5. 制限

- キオスク（全画面）のデスクトップでは、既定のブラウザがアプリの**上か後ろ**に開く。戻る手段（タスクバー・
  Alt+Tab）が無い端末では、外部の URL を開くボタンを出さないか、QR コードで手元の端末に渡す形を考える。
- opener plugin は、`<a target="_blank">` のクリックを自動で既定のブラウザへ回す仕組みも持つが、テンプレートは
  **切ってある**（`open_js_links_on_click(false)`）。開くのは `openExternalUrl` を通した物だけ。grid の
  `renderer: 'link'` などの既存のリンクの挙動は変わらない。
- URL の資格情報（`https://user:pass@host/`）やホストの見た目（似た文字）は検査しない。

## 6. テンプレートを写さずに作ったアプリで使う

1. `src-tauri/Cargo.toml` に `tauri-plugin-opener = "2"`。
2. `src-tauri/src/lib.rs` の `tauri::Builder` に
   `.plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())`。
3. `src-tauri/capabilities/*.json` の `"permissions"` に、3. の scope つきの `opener:allow-open-url`。
4. フロントは `@banto/admin-core` の `openExternalUrl(url, { allowedSchemes, isTauri, invoke })` に、アプリの
   `isTauri` と `@tauri-apps/api/core` の `invoke` を渡す（テンプレートの `src/lib/banto/openExternal.ts` が見本）。
   npm の `@tauri-apps/plugin-opener` は要らない。

ブラウザ版だけのアプリは 4. だけでよい（`isTauri`・`invoke` を渡さなければ `window.open` で開く）。
