<script lang="ts">
	// 外部利用 fixture（#271）の本体。`.svelte.ts` をソース配布する 7 パッケージを
	// それぞれ import し、ブラウザがモジュールグラフを最後まで読み込めたことを
	// `data-testid="banto-loaded"` の描画で示す。#150 が再現すると、dev の依存
	// オプティマイザがここで import する `.svelte.ts` を js_parse_error にし、
	// このマーカーは描画されない（SvelteKit のクライアント側 500 画面になる）。
	//
	// import するのは、現行リリースタグ（v1.7.3）と main の両方にある export だけ
	// （存在の確認だけをする）。fixture が特定の版の API に縛られないようにするため。
	// 例外: `@banto/ui` の `createToastStore` / `ToastHost`（#220 段階 2c）は v6.1.0 には無い。
	// 次のリリースタグが切られるまで、タグの経路（v6.1.0 を依存にする）はここで落ちる。
	// SHA の経路（PR・main）は通る。`@banto/image-assets`（#438）は v6.8.0 で初めて入ったので、
	// v6.8.0 より前のタグを依存にする経路ではここで落ちる。
	// 新しく `.svelte.ts` を持つパッケージを足したら、ここに import を 1 行足す
	// （verify:architecture の rule `external-consumer-fixture` が漏れを落とす）。
	import { createListResource } from '@banto/admin-core';
	// @banto/comments（#1365）は `.svelte.ts` を持たない（optimizeDeps.exclude は不要）が、`.svelte` を
	// ソース配布するので、Git 依存（path:）で入り import が解決することを確かめる。v17.0.0 で初めて
	// 入ったので、それより前のタグを依存にする経路ではここで落ちる。
	import { CommentsPanel, MAX_COMMENT_CHARS } from '@banto/comments';
	import { createDockState } from '@banto/dock-svelte';
	import { BantoForm, createFormStore } from '@banto/forms';
	import { BantoGrid, GridState } from '@banto/grid-svelte';
	// @banto/image-assets（#438 PR-14）はアプリに配線しないオプションだが、`createImageStore`
	// が `.svelte.ts` なので exclude の対象。ストアを作り、`$state` を持つ実体が動くことも確かめる。
	import { createImageStore } from '@banto/image-assets';
	// @banto/touch-keys-svelte（#937）は `.svelte.ts` を持たない（optimizeDeps.exclude は不要）が、
	// `.svelte` をソース配布するので、Git 依存（path:）で入り import が解決することを確かめる。
	import { NumberKeypad, touchKeys } from '@banto/touch-keys-svelte';
	// @banto/pdf-viewer-svelte（ADR-0041 §5）は `.svelte.ts` を持たないが、`@banto/*` で唯一
	// 実行時の依存 `pdfjs-dist` を持つ。Git 依存（path:）で入ったとき `pdfjs-dist` が解決され、
	// 型の確認とビルドが通ることを確かめる（vite.config の `pdfjsAssets()` も同じ経路で読む）。
	import { PdfViewer, pdfjsAssetUrls } from '@banto/pdf-viewer-svelte';
	import { BantoTree, TreeState } from '@banto/tree-svelte';
	import { resolveTheme } from '@banto/theme';
	// @banto/ui（#220）は `createToastStore()`（段階 2c）が `.svelte.ts` なので 6 つ目の
	// exclude 対象。Git 依存（path:）で入り、dev・svelte-check・vite build がストアと
	// ToastHost を通ることを確かめるため、ストアを作って実際に描画する。
	import { PageHeader, StatusBadge, ToastHost, createToastStore } from '@banto/ui';

	const toastStore = createToastStore();
	toastStore.push('info', 'toast', { durationMs: 0 });
	const pdfAssets = pdfjsAssetUrls('/pdfjs/');
	let pdfData = $state<ArrayBuffer | null>(null);

	const loaded = [
		typeof createListResource,
		typeof CommentsPanel,
		MAX_COMMENT_CHARS,
		typeof createDockState,
		typeof createFormStore,
		typeof BantoForm,
		typeof GridState,
		typeof BantoGrid,
		typeof NumberKeypad,
		typeof touchKeys,
		typeof TreeState,
		typeof BantoTree,
		typeof PdfViewer,
		pdfAssets.workerSrc,
		typeof createToastStore,
		typeof createImageStore,
		createImageStore({ maxTotalBytes: 1 }).count,
		resolveTheme('light')
	].join(',');
</script>

<p data-testid="banto-loaded">{loaded}</p>
<PageHeader title="external consumer" />
<StatusBadge variant="success" label="ok" />
<ToastHost store={toastStore} />
<label>
	PDF
	<input
		type="file"
		accept="application/pdf"
		onchange={async (event) => {
			const file = event.currentTarget.files?.[0];
			pdfData = file ? await file.arrayBuffer() : null;
		}}
	/>
</label>
{#if pdfData}
	<PdfViewer data={pdfData} {...pdfAssets} />
{/if}
