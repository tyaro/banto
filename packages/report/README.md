# @banto/report

Banto の帳票/印刷パッケージ（M19、オプション扱い）。Markdown サブセットの
自前テンプレートパーサ/データバインド/レンダラ（unit A、`renderReport`）と、
プレビュー/印刷用の `ReportView.svelte`（unit B）、印刷用 CSS
（`@banto/report/print.css`）で構成する（docs/design/report-plan.md）。

## 使用例

```svelte
<script lang="ts">
	import { ReportView } from '@banto/report';

	const template = '# {{title}}\n\n合計: {{ total | yen }}';
	const data = { title: '日報', total: 12000 };
</script>

<ReportView {template} {data} title="日報" />
```

ヘッドレスに使う場合は `renderReport` を直接呼び出す:

```ts
import { renderReport } from '@banto/report';

const { html, warnings } = renderReport('# {{title}}', { title: '日報' });
```

## 数値の書式（`locale`）

`ReportView` と `renderReport` の `locale`（任意、BCP 47。例 `'de-DE'`）は、既定の `yen` / `number` の
桁区切りを決める。`¥` は通貨の記号なので変わらず、`date` は常に `YYYY-MM-DD`。渡さなければ端末の言語、
`formatters` で同じ名前を渡せばそちらが優先する。`Intl` が受け付けない文字列（`''` など）は、
値を書式化するときに `RangeError` を投げる。値が `null` / `undefined` のときは、既定の書式はどれも空文字を返す。

```svelte
<ReportView {template} {data} locale="de-DE" />
```

## 依存

`dependencies`/`peerDependencies` は空。`@banto/*` 間の import もゼロ
（オプションパッケージだが他オプションにも依存しない、docs/conventions.md §4・§5）。
Markdown ライブラリも使わず自前パーサ + 全エスケープで実装している
（docs/conventions.md §3）。

## 導入方法

npm レジストリには公開していない。モノレポ内では `workspace:*`、
外部リポジトリからは git サブディレクトリ依存で消費する。詳細は
[../../docs/publishing.md](../../docs/publishing.md) を参照。

## 関連ドキュメント

- 本体リポジトリ: https://github.com/tyaro/banto
- 手順: [1 件の単票と一覧を印刷する](../../docs/recipes/print-reports.md)
- 仕様: [docs/design/report-plan.md](../../docs/design/report-plan.md)（M19: 帳票/印刷 計画書、§3.3 renderReport）
