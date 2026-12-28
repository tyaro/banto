# レシピ: 画面の中で PDF を表示する（`@banto/pdf-viewer-svelte`）

作成日: 2026-12-10（#1189 PR2。トラックB＝アプリ作者向け）

サーバーに置いた PDF（手順書・資料など）を、**画面の中のダイアログ**で読ませる。アプリが読んだバイト列を
`PdfViewer` に渡すと、pdf.js が 1 ページずつ canvas に描く。ページ送りと、「幅に合わせる」を基準にした拡大・縮小が
できる。パッケージ単体の API は [packages/pdf-viewer-svelte/README.md](../../packages/pdf-viewer-svelte/README.md)、
判断は [ADR-0041](../adr/0041-pdf-viewer-package.md)。

> **テンプレートの配線は 2 つ**: `/ui-demo` の見本のカード（`apps/admin-template/src/routes/(app)/ui-demo/+page.svelte`）と、
> 添付の PDF の「開く」（§4 の最後）。どちらも `[scaffold:pdf-viewer]` の領域と `vite.config.ts` の `pdfjsAssets()` を使う
> （`pnpm scaffold --preset minimal|standard|display` は外す）。自分の画面で使うには、下の手順を**自分のアプリで**行う。
> **WebView2（デスクトップの配布版）とタッチの実機での確かめは、banto ではしていない**（§7）。出す前に自分の端末で確かめる。

手元（PC や共有フォルダ）の PDF を別の窓で開くのは別の仕組み（[open-local-pdf.md](open-local-pdf.md)、デスクトップ版だけ）。
こちらは、ブラウザ版（LAN 配信）でもデスクトップ版でも同じコードで動く。

## 1. 依存を足す

利用するアプリの `package.json`（テンプレートから作ったアプリで `full` のままなら、もう入っている。モノレポ内なら
`workspace:*`、本リポジトリ外からは [../publishing.md](../publishing.md) の git 依存と `path:` 指定）:

```jsonc
{ "dependencies": { "@banto/pdf-viewer-svelte": "workspace:*" } }
```

`pdfjs-dist`（Apache-2.0）が一緒に入る。`@banto/*` で実行時の依存を持つのは、このパッケージだけ。
`.svelte.ts` を持たないので、`vite.config` の `optimizeDeps.exclude` への追加は要らない。

**`@napi-rs/canvas` を入れない設定を勧める。** `pdfjs-dist` の optionalDependencies で、Node で描くときにだけ使う
大きなネイティブのバイナリ。ブラウザーでは使わない。pnpm のワークスペースのルートの
`package.json` に足す（banto のルートでは設定済み）:

```jsonc
{ "pnpm": { "ignoredOptionalDependencies": ["@napi-rs/canvas"] } }
```

## 2. worker・CMap・標準フォントを同じ配信元から配る

pdf.js は、本体のほかに 3 種類のファイルを実行時に読む。**どれも自分のアプリの配信元に置く**（CDN は使わない。
CSP の `script-src 'self'`・`connect-src 'self'` のまま動く）。

| ファイル（`pdfjs-dist` の中）       | 配る URL（既定。`<版>` は `pdfjs-dist` の版） | 要るとき                                                                                        |
| ----------------------------------- | --------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `build/pdf.worker.min.mjs`          | `/pdfjs/<版>/pdf.worker.min.mjs`              | 常に（PDF の解釈は worker でする）                                                              |
| `cmaps/*.bcmap`（169 個）           | `/pdfjs/<版>/cmaps/`                          | **フォントを埋め込んでいない日本語などの PDF**（文字コードを読むのに要る。無いと文字が出ない）  |
| `standard_fonts/*`                  | `/pdfjs/<版>/standard_fonts/`                 | 標準 14 フォントを埋め込んでいない PDF のうち、端末のフォントで代えられないもの（下の注）       |
| `LICENSE`（と各フォルダの LICENSE） | `/pdfjs/<版>/LICENSE` ほか                    | 配るファイルのライセンス（Apache-2.0、Adobe の CMap、Foxit・Liberation のフォント）。一緒に配る |

**URL に `pdfjs-dist` の版が入る**（例: `/pdfjs/6.5.438/pdf.worker.min.mjs`）。pdf.js は、本体と worker の版が違うと
開けない。アプリを更新しても、更新の前から開いている画面は古い版の本体を持ったままなので、版の入らない同じ URL で
配ると、新しい版の worker と組み合わさって開けなくなる。版をフォルダの名前にしておけば、古い画面は古い版の URL を
指す。サーバーにその版がもう無ければ開けず、部品が「アプリが更新された可能性があります。…画面を再読み込みして
ください」の知らせを出す（黙って壊れない。画面を読み込み直すと、新しい版で開ける。§3）。URL は手で書かず、パッケージの `pdfjsAssetUrls()` で作る（§3）。

注: pdf.js の既定では、Helvetica・Times・Courier などは**端末のフォント**で描く（`standard_fonts/` は読まない）。
`standard_fonts/` のファイルを読むのは Symbol と ZapfDingbats（記号）。`/ui-demo` の見本の PDF はこの両方を含む。

### 2.1 Vite のプラグイン（勧める）

パッケージが `pdfjsAssets()` を持っている。`vite.config.ts` に 1 行足す:

```ts
import { pdfjsAssets } from '@banto/pdf-viewer-svelte/vite';

export default defineConfig({
	plugins: [pdfjsAssets() /* tailwindcss(), sveltekit(), ... */]
});
```

- `vite dev` では、`/pdfjs/<版>/...` への要求に `node_modules` の `pdfjs-dist` のファイルを返す。
- `vite build` では、同じファイルをクライアントの出力に `pdfjs/<版>/...` の名前（ハッシュなし）で出す。`adapter-static` の
  `build/`、それを埋め込む `banto-serve`（`embed-ui`）、Tauri のバンドルに、ほかの静的なファイルと同じように入る。
- ファイルは `@banto/pdf-viewer-svelte` が依存している `pdfjs-dist` から読むので、**本体と worker の版がずれない**
  （版がずれると pdf.js は開けない）。ソースの木には何も写さない。
- プラグインは Node の標準のモジュールだけで書いてあり、依存は増えない。
- オプション: `pdfjsAssets({ dir: 'assets/pdfjs' })`（URL のフォルダを変える。版のフォルダはその下にできる）、
  `pdfjsAssets({ wasm: true })`（§5）。
- ビルドの出力は約 3.5 MB（187 ファイル）増える。読むのは PDF を開いたときに要る分だけ（worker と、その PDF が使う CMap・フォント）。

### 2.2 Vite を使わない・自分で写す

`pdfjsAssetFiles()` が「URL の下の名前 → ファイルの場所」の表を返す。名前は版のフォルダから始まる
（`6.5.438/pdf.worker.min.mjs`）ので、そのまま写せば `pdfjsAssetUrls()` の URL と合う。ビルドの前に、静的なファイルの
フォルダへ写す:

```js
// scripts/copy-pdfjs.mjs（例）
import fs from 'node:fs';
import path from 'node:path';
import { pdfjsAssetFiles } from '@banto/pdf-viewer-svelte/vite';

for (const [name, file] of pdfjsAssetFiles()) {
	const to = path.join('static/pdfjs', name);
	fs.mkdirSync(path.dirname(to), { recursive: true });
	fs.copyFileSync(file, to);
}
```

写した先（`static/pdfjs/`）は `.gitignore` に入れ、`pdfjs-dist` を上げたら写し直す（古い版のフォルダは消してよい。
残しておけば、更新の前から開いている画面もそのまま開ける）。版だけが要るときは `pdfjsVersion()` で取れる。

### 2.3 サーバーの MIME

`pdf.worker.min.mjs` は **JavaScript の MIME**（`text/javascript`）で返すこと。`X-Content-Type-Options: nosniff` の下では、
違う MIME の worker は起動しない。`banto-serve`（`banto_server::guess_mime`）と Vite は `.mjs` をそう返す。自分のサーバーや
リバースプロキシから配るときは確かめる。`.bcmap`・`.pfb`・`.ttf` は `application/octet-stream` でよい。

## 3. 表示する

読み出しと認証は呼び出し側が持つ。部品はバイト列を受け取って描くだけ。

```svelte
<script lang="ts">
	import { resolve } from '$app/paths';
	import { PdfViewer, pdfjsAssetUrls } from '@banto/pdf-viewer-svelte';
	import { pdfViewerMessages } from '#lib/banto/pdfViewerMessages.js';

	let { data }: { data: ArrayBuffer | null } = $props();

	// worker・CMap・標準フォントの URL（`/pdfjs/<版>/...`）。プラグインが配るフォルダを渡す。
	// base path つきの配信（`/<base>/pdfjs/...`）でも合うように、アプリの根から作る。
	const assets = pdfjsAssetUrls(`${resolve('/')}pdfjs/`);
	const messages = pdfViewerMessages();
</script>

<div style:height="70vh">
	<PdfViewer {data} {...assets} {messages} />
</div>
```

- **高さは置き場所に従う**（`height: 100%`）。包みに高さを与える。
- `data` に新しい値を渡すと、前の文書を閉じて読み直す。`null` を渡すか、部品を外すと閉じる。
- **URL は `pdfjsAssetUrls(フォルダ)` で作る**（`workerSrc`・`cMapUrl`・`standardFontDataUrl` を返す。`{ wasm: true }` で
  `wasmUrl`・`iccUrl` も）。版は、そのアプリのバンドルに入った `pdfjs-dist` のもの（`PDFJS_VERSION`）なので、開いている
  画面の本体と必ず合う（§2）。`/pdfjs/pdf.worker.min.mjs` のように版の無い URL を手で書かない（配られていない）。
- `workerSrc` は 1 つのアプリで 1 つにする（pdf.js が全体で 1 つ持つ）。
- **更新の前から開いている画面**: 開けなかったときだけ、部品が `workerSrc` をサーバーに確かめる（`cache: 'no-store'`。
  本文は読まない）。404・410 か、ファイルの代わりに HTML の画面が返る（`banto-serve` や Tauri の SPA のフォールバック）
  ときは、`messages` の `workerMissing`（画面の再読み込みの案内）を出す。**自動では読み込み直さない**（未保存の入力を
  失うため）。壊れた PDF・パスワードつきの PDF、通信できないとき、ほかの状態コード、5 秒以内に応答が無いときは
  `openFailed` のまま。`workerSrc` の書き間違いや配り忘れでも同じ案内が出るので、最初に PDF が開くことを確かめる。
- 文言は `messages` で渡す（Paraglide の束）。テンプレートの束は `src/lib/banto/pdfViewerMessages.ts` と
  `messages/{ja,en}.json` の `pdfViewer.*`。渡さなかった項目は、パッケージの日本語の既定になる。
- ボタンの 1 辺は CSS 変数 `--banto-pdf-viewer-button-size`（既定 `48px`）。

## 4. 認証つきの API から読んで、ダイアログで開く

`PdfViewer` は URL を受け取らない。**アプリが認証つきで読んだバイト列**を渡す（bearer token の要る URL は、iframe や
新しいタブには渡せない）。読み方はアプリのもの:

- 添付（`@banto/attachments`）の PDF なら、テンプレートの `getAttachmentBlob(meta)`（`#lib/banto/attachmentsAdmin`）。
  デスクトップ版とブラウザ版の両方で動く。`(await getAttachmentBlob(meta)).arrayBuffer()` を渡す。
- 自分の REST の口なら、ほかの `*Admin.ts` と同じく、`Authorization: Bearer <token>` を付けた `fetch`（下の `apiFetch` は、
  その関数の名前の例）。デスクトップ版では Tauri のコマンドでバイト列を返す口を別に作る（conventions §1 の 2 経路）。

**取得は時間がかかる。その間に利用者は別の PDF を選び直したり、ダイアログを閉じたりする。** 遅れて届いた古い応答で
今の表示を上書きしないように、**呼び出し側で照合する**（部品は、渡された `data` の読み込み・描画の追い越しは捨てるが、
アプリの `fetch` の順番は知らない）。下は世代番号の形:

```svelte
<script lang="ts">
	import { resolve } from '$app/paths';
	import { PdfViewer, pdfjsAssetUrls } from '@banto/pdf-viewer-svelte';
	import { Modal } from '@banto/ui';
	import { pdfViewerMessages } from '#lib/banto/pdfViewerMessages.js';
	import * as m from '#lib/paraglide/messages.js';

	const assets = pdfjsAssetUrls(`${resolve('/')}pdfjs/`);
	const messages = pdfViewerMessages();

	let open = $state(false);
	let status = $state<'loading' | 'ready' | 'missing' | 'failed'>('loading');
	let data = $state.raw<ArrayBuffer | null>(null);
	// 要求の世代。開くたび・閉じるたびに進める。応答は、自分の世代が今の世代のときだけ使う。
	let run = 0;

	export async function show(documentId: string): Promise<void> {
		const mine = ++run;
		open = true;
		status = 'loading';
		data = null; // 前の PDF を残さない（B の読み込み中に A が見えたままにならない）
		try {
			const res = await apiFetch(`/api/documents/${encodeURIComponent(documentId)}`);
			if (mine !== run) return; // 別の PDF に切り替わった・閉じた後の応答は捨てる
			if (res.status === 404) {
				status = 'missing';
				return;
			}
			if (!res.ok) throw new Error(`HTTP ${res.status}`);
			const bytes = await res.arrayBuffer();
			if (mine !== run) return; // 本文を待つ間にも切り替わる
			data = bytes;
			status = 'ready';
		} catch {
			if (mine === run) status = 'failed';
		}
	}

	function close(): void {
		run += 1; // 取得中の応答を無効にする
		open = false;
		data = null; // 文書を閉じる
	}
</script>

<Modal {open} title={m['documents.viewerTitle']()} width="960px" onclose={close}>
	<div style:height="min(70vh, 720px)">
		{#if status === 'ready'}
			<PdfViewer {data} {...assets} {messages} />
		{:else if status === 'loading'}
			<p role="status">{m['documents.loading']()}</p>
		{:else if status === 'missing'}
			<p role="alert">{m['documents.missing']()}</p>
		{:else}
			<p role="alert">{m['documents.failed']()}</p>
		{/if}
	</div>
</Modal>
```

- **A を取得中に B を開く**: `run` が進むので、A の応答は `mine !== run` で捨てる。B を表示した後に A が届いても、B のまま。
- **閉じた後に届く**: `close()` も `run` を進める。応答は捨てられ、ダイアログは開き直らない。
- `await` のたびに照合する（`fetch` の後と、`arrayBuffer()` の後）。
- `AbortController` で要求そのものを止めてもよい（通信を節約できる）。その場合も、**中断が間に合わなかった応答に備えて
  照合は残す**。`AbortError` は失敗の知らせにしない。
- 「無い」（404）と「読めない」（通信・権限・サーバーの失敗）は呼び出し側が出す。**開けない PDF**（壊れている・PDF でない・
  パスワードつき）と、描けないページは、部品が知らせる（`onerror` でも受け取れる）。
- `Modal` は、カードの外（ページの根）に置く。glass プリセットの `SurfaceCard` の中に置くと、`position: fixed` の基準が
  カードになる。
- 大きな PDF は、読み込みの間メモリを 2 倍使う（部品が写しを取る）。

`/ui-demo` のカードは同じ作りで、同梱の見本（`static/ui-demo/pdf/`）を `fetch` で読んでいる。

**添付とつないだ実例**（#1355）: `AttachmentsPanel` の `canOpen`（`item.mime === 'application/pdf'`。サーバーは先頭の
`%PDF-` で決める）と `onOpen` で「開く」を出し（`items/ItemAttachments.svelte`）、`lib/components/AttachmentPdfDialog.svelte`
が表示する。世代とセッションの照合・再試行は `lib/banto/attachmentPdf.ts`。PDF として開けないときは、読んだバイト列を
そのまま保存するボタンを出す。このダイアログは一覧の引き出しやカードの中の部品から開くので、`<body>` に移して描く
（`backdrop-filter`（glass プリセット）の付いた箱の中では、`position: fixed` がその箱に閉じ込められる）。

## 5. CSP

**テンプレートの CSP（`banto_server::security_headers` と `tauri.conf.json` の `app.security.csp`）は変えなくてよい。**

| 読むもの                       | 効く指定                                   | 理由                                                                                         |
| ------------------------------ | ------------------------------------------ | -------------------------------------------------------------------------------------------- |
| pdf.js の本体（動的 import）   | `script-src 'self'`                        | アプリのバンドルのチャンク                                                                   |
| worker（`pdf.worker.min.mjs`） | `script-src 'self'`（`worker-src` は無い） | `worker-src` を書いていないので `script-src` が使われる。同じ配信元の module worker          |
| CMap・標準フォントのファイル   | `connect-src 'self'`                       | `fetch` で読む                                                                               |
| 標準フォントを画面で使う       | （指定は要らない）                         | 読んだバイト列から `FontFace` を作る。URL から読むフォントではないので `font-src` に依らない |
| 描画                           | （指定は要らない）                         | canvas だけ。iframe・object・blob の URL を使わない。`eval` も使わない                       |

確かめ方: `e2e/tests/pdf-viewer.spec.ts`（`banto-serve` が実際に CSP を返す構成）で、応答の CSP が既定のままであること、
worker が `/pdfjs/<版>/pdf.worker.min.mjs` から起動すること、描画中に CSP の違反がコンソールに出ないこと、外の配信元への
要求が無いことを見ている。版のフォルダの外（`/pdfjs/pdf.worker.min.mjs` や別の版）には worker が無いこと、サーバーに無い版を
指す画面や worker が 404 の画面では再読み込みの案内が出ること、壊れた PDF では出ないことも見ている。

**WebAssembly（`wasmUrl`）は既定で使わない。** 渡すと、JPEG 2000・JBIG2 の画像の復号と色の管理に WebAssembly を使うが、
CSP の `script-src` に `'wasm-unsafe-eval'` が要る。banto の CSP は許しておらず、`SecurityHeaders` で広げられるのは
`connect-src` だけなので、**`banto-serve` で配るアプリでは今は使えない**（`wasmUrl` を渡さなければ、pdf.js は WebAssembly を
試さない。その種類の画像は遅くなるか、出ないことがある）。要るなら Issue で相談する（CSP を緩める判断は ADR-0041 の
再検討の条件）。自分のサーバーで CSP を決めているアプリは、`pdfjsAssets({ wasm: true })` で `wasm/`・`iccs/` を配り、
`wasmUrl`・`iccUrl` を渡し、`script-src` に `'wasm-unsafe-eval'` を足す。

## 6. 範囲の外

部品は canvas に絵を描くだけで、次のことはしない（ADR-0041 の帰結）。

- **文字の選択・検索・読み上げ**: 文字のレイヤーが無い。スクリーンリーダーには「PDF の n ページ目」としか伝わらない。
  本文を読み上げる必要がある資料は、PDF 以外の形でも出す。
- **印刷・保存**: ボタンを持たない。要るなら、アプリが同じバイト列から `Blob` を作って `<a download>` で渡す。
- **パスワードつきの PDF**: 開けない（「PDF を開けません」になる）。
- PDF の中のリンク・フォーム・スクリプト、連続スクロール・サムネイル、ピンチでの拡大。
- どの PDF を・どの画面から開くか、PDF の置き場所・登録・差し替え、権限（アプリが決める）。

## 7. 確かめたこと・確かめていないこと

- 確かめた（2026-12-10、Chromium、`banto-serve` の CSP の下、`e2e/tests/pdf-viewer.spec.ts`）: 1 ページ目の描画、ページ送り、
  拡大・縮小、閉じて開き直す、壊れたデータと無いファイルの知らせ、**フォントを埋め込んでいない日本語の PDF の文字が出る**こと
  （CMap を止めると出ないこと）、ZapfDingbats が `standard_fonts/` から描けること、遅れた応答を捨てること。
- **確かめていない**: WebView2（デスクトップの配布版。Tauri の asset protocol が `.mjs` を返す MIME を含む）、Firefox・Safari、
  タッチの実機。**下流で確かめる**（タッチの実機は 2026-12-06 の決定で banto の対象外）。
- 日本語の字形は**端末のフォント**で描かれる（フォントを埋め込んでいない PDF）。日本語のフォントが無い端末では、正しく出ない。

## 8. 外す

`pnpm scaffold --preset minimal|standard|display` はこの配線（見本と、添付の「開く」）を外す。手で外す手順は
[remove-optional-assets.md](remove-optional-assets.md) の「`@banto/pdf-viewer-svelte`」。
