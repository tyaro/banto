# @banto/pdf-viewer-svelte

PDF を画面の中で表示する部品。**オプション**。テンプレートのアプリには配線していない。
判断（依存を足す例外・代替案・バンドルの増加量）は [ADR-0041](../../docs/adr/0041-pdf-viewer-package.md)。

`@banto/*` で唯一、実行時の依存（[`pdfjs-dist`](https://github.com/mozilla/pdf.js)、Apache-2.0）を持つ。
pdf.js は最初の PDF を渡したときに動的 import で読むので、PDF を開かない画面は重くならない。

## 状態

PR1（#1189）: パッケージ本体と単体試験まで。**`/ui-demo` の見本、CSP の下での e2e（フォントを埋め込んでいない
CJK の PDF）、worker・CMap の配り方のレシピは次の PR**。タッチの実機での確かめは banto ではしない（下流で確かめる）。

## 使い方

読み出しと認証は呼び出し側が持つ。部品はバイト列を受け取って描くだけ。

```svelte
<script lang="ts">
	import { PdfViewer } from '@banto/pdf-viewer-svelte';

	// 例: 認証つきの API から読む（apiFetch はアプリのもの）
	let data = $state<ArrayBuffer | null>(null);
	async function open(id: string) {
		const res = await apiFetch(`/api/documents/${id}`);
		data = await res.arrayBuffer();
	}
</script>

<PdfViewer
	{data}
	workerSrc="/pdfjs/pdf.worker.min.mjs"
	cMapUrl="/pdfjs/cmaps/"
	standardFontDataUrl="/pdfjs/standard_fonts/"
/>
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

URL はどれも呼び出し側が渡す。パッケージは場所を推測せず、CDN も使わない。ファイルは `pdfjs-dist` から
アプリの静的ファイル（例: `static/pdfjs/`）へ写し、同じ配信元から配る（CSP の `script-src 'self'` のまま）。
`pdfjs-dist` の `LICENSE` と、`cmaps/`・`standard_fonts/` の中の LICENSE のファイルも一緒に置く。

高さは置き場所に従う（`height: 100%`）。ダイアログなどに入れるときは、包みに高さを与える。

## できること・できないこと

- ページ送り（前・次・何ページ目か）、拡大・縮小・幅に合わせる（数値の入力は持たない）。
- `devicePixelRatio` を掛けた大きさで描く。置き場所の幅が変わると描き直す。canvas の面積が上限
  （`MAX_CANVAS_PIXELS`）を超えるときは、画面上の大きさは変えずに密度を落とす。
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
  本物の PDF と CSP の下での確かめは次の PR の e2e。

## 外す

テンプレートには配線していないので、アプリ側に外すものは無い。パッケージごと消す手順（依存・検査の許可リストを含む）は
[remove-optional-assets](../../docs/recipes/remove-optional-assets.md)。
