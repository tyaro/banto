import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { sveltekit } from '@sveltejs/kit/vite';
import { pdfjsAssets } from '@banto/pdf-viewer-svelte/vite';
import { defineConfig } from 'vite';

// 派生アプリが置く `optimizeDeps.exclude`（ADR-0007、#150）。`.svelte.ts` を
// ソース配布する `@banto/*` を dev の依存オプティマイザから外す。一覧は
// apps/admin-template/vite.config.ts の分に、テンプレートのアプリが依存しない
// `@banto/image-assets`（#438）を足したもの。verify:architecture（rule
// `external-consumer-fixture`）が「packages/ のうち .svelte.ts を持つもの」との
// 一致を検査する。
//
// `BANTO_FIXTURE_NO_EXCLUDE=1` のときだけ exclude を外す。CI の診断ジョブ
// （成功条件にしない）が #150 がまだ再現するかを記録するためのもの。
const noExclude = process.env.BANTO_FIXTURE_NO_EXCLUDE === '1';

export default defineConfig({
	plugins: [
		sveltekit({
			preprocess: vitePreprocess(),
			adapter: adapter({ pages: 'build', assets: 'build', fallback: 'index.html' })
		}),
		// ADR-0041 §5: pdf.js の worker・CMap・標準フォントを自分の配信元から配るプラグイン。
		// Git 依存で入ったパッケージの `./vite` が読め、ビルドで配れることを確かめる。
		pdfjsAssets()
	],
	optimizeDeps: noExclude
		? {}
		: {
				exclude: [
					'@banto/admin-core',
					'@banto/dock-svelte',
					'@banto/forms',
					'@banto/grid-svelte',
					'@banto/image-assets',
					'@banto/tree-svelte',
					'@banto/ui'
				]
			},
	server: {
		host: '127.0.0.1',
		port: 4319,
		strictPort: true
	},
	clearScreen: false
});
