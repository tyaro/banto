# @banto/pdf-viewer-svelte

PDF を画面の中で表示する部品。**オプション**。テンプレートの配線は `/ui-demo` の見本のカードと、添付の PDF の「開く」。
使い方・配り方・CSP の手順は [レシピ](../../docs/recipes/pdf-viewer.md)。
判断（依存を足す例外・代替案・バンドルの増加量）は [ADR-0041](../../docs/adr/0041-pdf-viewer-package.md)。

`@banto/*` で唯一、実行時の依存（[`pdfjs-dist`](https://github.com/mozilla/pdf.js)、Apache-2.0）を持つ。
pdf.js は最初の PDF を渡したときに動的 import で読むので、PDF を開かない画面は重くならない。

## 状態

#1189 の PR1（パッケージ本体と単体試験）と PR2（`/ui-demo` の見本、worker・CMap・標準フォントを配る Vite の
プラグイン、CSP の下での e2e、レシピ）まで。**WebView2（デスクトップの配布版）とタッチの実機での確かめは banto では
していない**（下流で確かめる）。

## 使い方

読み出しと認証は呼び出し側が持つ。部品はバイト列を受け取って描くだけ。

```svelte
<script lang="ts">
	import { PdfViewer, pdfjsAssetUrls } from '@banto/pdf-viewer-svelte';

	// 例: 認証つきの API から読む（apiFetch はアプリのもの）
	let data = $state<ArrayBuffer | null>(null);
	async function open(id: string) {
		const res = await apiFetch(`/api/documents/${id}`);
		data = await res.arrayBuffer();
	}
</script>

<!-- pdfjsAssetUrls('/pdfjs/') = workerSrc・cMapUrl・standardFontDataUrl（`/pdfjs/<版>/...`） -->
<PdfViewer {data} {...pdfjsAssetUrls('/pdfjs/')} />
```

- `data` — `ArrayBuffer` / `Uint8Array` / `null`。**新しい値を渡すと、前の文書を閉じて読み直す**（`null` で閉じる。
  部品を外しても閉じる）。読み込み中・描画中に替えても、古い結果は描かない。部品は写しを取るので、渡した
  バッファはそのまま使える（同じバッファの中身を書き換えても気づかない。新しい値を渡す）。
- `workerSrc`（必須）— `pdfjs-dist/build/pdf.worker.min.mjs` をアプリが配っている URL。pdf.js が全体で 1 つ持つので、
  1 つのアプリで違う URL を混ぜない。
- `cMapUrl` — `pdfjs-dist/cmaps/` を置いたフォルダの URL。**フォントを埋め込んでいない日本語などの PDF に要る**。
- `standardFontDataUrl` — `pdfjs-dist/standard_fonts/` を置いたフォルダの URL（標準 14 フォントを埋め込んでいない PDF）。
- `wasmUrl`・`iccUrl` — `pdfjs-dist/wasm/`・`iccs/` の URL。渡さなければ WebAssembly を使わない（既定）。banto の CSP は
  `'wasm-unsafe-eval'` を許していないので、渡すなら CSP も合わせて決める。
- `page`（`bind:`）— 今のページ（1 始まり）。最初の文書はこの値のページから、替えた文書は 1 ページ目から始まる。
- `zoom`（`bind:`）— 「幅に合わせる」を 1 とした倍率。`zoomSteps`（既定 `0.5, 0.75, 1, 1.25, 1.5, 2, 3`）の段に丸める。
  文書を替えても倍率は残る。
- `messages` — 文言（下記）。
- `onload({ pageCount })`・`onerror({ kind: 'open' | 'render', error })` — 開けた・開けない（または描けない）の通知。
  知らせ自体は部品が出す。

URL はどれも呼び出し側が渡す。パッケージは場所を推測せず、CDN も使わない。ファイルは同じ配信元から配る
（CSP の `script-src 'self'` のまま）。下の Vite のプラグインが配り、URL は `pdfjsAssetUrls()` で作る。

- `pdfjsAssetUrls(base, { wasm })` — プラグインが配るフォルダ（`'/pdfjs/'`。base path つきなら
  `` `${resolve('/')}pdfjs/` ``）から、`workerSrc`・`cMapUrl`・`standardFontDataUrl`（`wasm: true` で `wasmUrl`・`iccUrl` も）を
  作る。**URL には `pdfjs-dist` の版が入る**（`/pdfjs/6.5.438/pdf.worker.min.mjs`）。pdf.js は本体と worker の版が違うと
  開けないので、アプリを更新する前から開いている画面（古い版の本体）が、新しい版の worker を同じ URL で受け取らない
  ようにしている。古い画面は古い版の URL を指し、サーバーにもう無ければ開けず、画面の再読み込みを
  促す知らせが出る（下の「古い画面への知らせ」）。版の無い URL を手で書かない。
- `PDFJS_VERSION` — そのアプリのバンドルに入った `pdfjs-dist` の版（URL のフォルダの名前）。

## worker・CMap・標準フォントを配る（Vite のプラグイン）

```ts
// vite.config.ts
import { pdfjsAssets } from '@banto/pdf-viewer-svelte/vite';

export default defineConfig({ plugins: [pdfjsAssets() /* , sveltekit(), ... */] });
```

- `vite dev` では `/pdfjs/<版>/...` への要求に `pdfjs-dist` のファイルを返し、`vite build` では同じファイルをクライアントの
  出力に `pdfjs/<版>/...`（ハッシュなし）で出す: `pdf.worker.min.mjs`、`cmaps/`、`standard_fonts/`、`LICENSE`（各フォルダの
  LICENSE も）。このパッケージが依存している `pdfjs-dist` から読むので、本体と worker の版がずれない。`<版>` はその
  `pdfjs-dist` の版で、版の入らない URL では配らない（上の `pdfjsAssetUrls()` の理由）。
- `pdfjsAssets({ dir, wasm })` — `dir` は URL のフォルダ（既定 `pdfjs`。版のフォルダはその下）、`wasm: true` で
  `wasm/`・`iccs/` も配る（`pdfjsAssetUrls(base, { wasm: true })` と組で使う。CSP に `'wasm-unsafe-eval'` が要る）。
- `pdfjsAssetFiles({ wasm })` — 「URL の下の名前（版のフォルダから始まる）→ ファイルの場所」の `Map`。Vite で作らない
  アプリが、自分のビルドで静的なファイルのフォルダへ写すのに使う。
- `pdfjsVersion()` — 入っている `pdfjs-dist` の版（`PDFJS_VERSION` と同じ文字列）。
- Node の標準のモジュールだけで書いた素の JavaScript（`vite/index.js`）。依存は増えない。
- `pdf.js` の既定では、Helvetica・Times・Courier などは端末のフォントで描く。`standard_fonts/` を読むのは
  Symbol と ZapfDingbats。

高さは置き場所に従う（`height: 100%`）。ダイアログなどに入れるときは、包みに高さを与える。

## できること・できないこと

- ページ送り（前・次・何ページ目か）、拡大・縮小・幅に合わせる（数値の入力は持たない）。
- `devicePixelRatio` を掛けた大きさで描く。置き場所の幅が変わると描き直す。canvas の面積が上限
  （`MAX_CANVAS_PIXELS`）を超えるときは、画面上の大きさは変えずに密度を落とす。
- **古い画面への知らせ**: 開けなかったときに `workerSrc` をサーバーに確かめ（`cache: 'no-store'`）、404・410 か、代わりに
  HTML の画面が返る（SPA のフォールバック）ときは、`workerMissing` の文（画面の再読み込みの案内）を出す。自分では
  読み込み直さない（未保存の入力を失わないため）。壊れた PDF・パスワードつきと分かる失敗では確かめない。通信できない・
  ほかの状態コード・5 秒以内に応答が無いときは、下の「開けない」の文のまま。開けるときは追加の通信をしない。
- 開けない（壊れている・PDF でない・パスワードつき）と「PDF を開けません」、ページを描けないと
  「このページを表示できません」を出す。
- **できない**: 文字の選択・検索、スクリーンリーダーでの本文の読み上げ（canvas の絵だけで、文字のレイヤーが無い）、
  PDF の中のリンク・フォーム・スクリプト、印刷・保存、パスワードつきの PDF、連続スクロール、ピンチでの拡大。

## 純粋な関数

IO も DOM も無い。部品を使わずに自分の画面を組むときにも使える。

- `clampPage`・`previousPage`・`nextPage`・`canGoPrevious`・`canGoNext`・`normalizePageCount` — ページの範囲。
- `normalizeZoomSteps`・`nearestZoomStep`・`zoomIn`・`zoomOut`・`canZoomIn`・`canZoomOut`・`zoomPercent` — 倍率の段。
- `canvasSize({ pageWidth, pageHeight, containerWidth, zoom, devicePixelRatio, maxPixels? })` — canvas の画素数・
  画面上の大きさ・pdf.js に渡す scale。

## 文言

`PdfViewerMessages` / `defaultPdfViewerMessages` — 文言は関数の束（日本語の既定）。辞書は持たない。アプリが Paraglide から
作って `messages` に渡す（渡さなかった項目は既定のまま）。

## 大きさ

ボタンの 1 辺は CSS 変数 `--banto-pdf-viewer-button-size`（既定 `48px`）。`:root` か包みで上書きする。

## 試験

- `pnpm --filter @banto/pdf-viewer-svelte test` — 純粋な関数と、jsdom の部品の試験。部品の試験は pdf.js を差し替えて、
  文書の寿命（替える・閉じる・外すと destroy）、追い越された読み込み・描画を描かないこと、壊れたデータの知らせを確かめる。
  Vite のプラグインの試験（配るファイルの表、dev の応答、build の出力）もここ。
- `e2e/tests/pdf-viewer.spec.ts`（`pnpm e2e`）— 本物の PDF を、`banto-serve` が返す CSP の下で `/ui-demo` のカードから開く
  （描画、ページ送り、拡大、知らせ、フォントを埋め込んでいない日本語の PDF、遅れた応答を捨てること）。

## 外す

テンプレートの配線（`/ui-demo` のカード、添付の PDF の「開く」、`vite.config.ts` の `pdfjsAssets()`）は、`pnpm scaffold --preset minimal|standard|display`
が外す。手で外す手順と、パッケージごと消す手順（依存・検査の許可リストを含む）は
[remove-optional-assets](../../docs/recipes/remove-optional-assets.md)。
