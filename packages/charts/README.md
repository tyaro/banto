# @banto/charts

Banto のチャート。依存ライブラリなしの SVG フルスクラッチ実装
（spec §6, §6.1）。折れ線/エリア・棒・円/ドーナツ・散布図・
スパークラインに加え、複合（棒+折れ線）・レーダー・ヒートマップ・
ゲージ、SPC 系（ヒストグラム・パレート図・箱ひげ図）、積立エリア・
ガントの全14種。

| 種類                   | 部品                                                            |
| ---------------------- | --------------------------------------------------------------- |
| 折れ線/エリア          | `LineChart`（エリアは `area`）                                  |
| 棒・円/ドーナツ        | `BarChart`・`PieChart`（ドーナツは `donut`）                    |
| 散布図・スパークライン | `ScatterChart`・`Sparkline`                                     |
| 複合・レーダー         | `ComboChart`・`RadarChart`                                      |
| ヒートマップ・ゲージ   | `Heatmap`・`Gauge`                                              |
| SPC 系                 | `Histogram`・`ParetoChart`（パレート図）・`BoxPlot`（箱ひげ図） |
| 積立エリア・ガント     | `StackedAreaChart`・`GanttChart`                                |

## 使用例

```svelte
<script lang="ts">
	import { LineChart } from '@banto/charts';

	interface Point {
		month: string;
		value: number;
	}

	const data: Point[] = [
		{ month: '1月', value: 10 },
		{ month: '2月', value: 14 }
	];
</script>

<LineChart
	{data}
	x={(d: Point) => d.month}
	series={[{ id: 'value', label: '売上', y: (d: Point) => d.value }]}
	label="月別売上"
/>
```

### 積立グラフ（積立エリア / 積立棒）

```svelte
<script lang="ts">
	import { StackedAreaChart, BarChart } from '@banto/charts';

	const data = [
		{ q: 'Q1', a: 10, b: 6 },
		{ q: 'Q2', a: 14, b: 9 }
	];
</script>

<!-- 積立折れ線（積立エリア）: series の値アクセサは `y` -->
<StackedAreaChart
	{data}
	x={(d) => d.q}
	series={[
		{ id: 'a', label: '製品A', y: (d) => d.a },
		{ id: 'b', label: '製品B', y: (d) => d.b }
	]}
	label="四半期売上（積立）"
/>

<!-- 積立棒は BarChart の stacked オプション: series の値アクセサは `value` -->
<BarChart
	{data}
	category={(d) => d.q}
	series={[
		{ id: 'a', label: '製品A', value: (d) => d.a },
		{ id: 'b', label: '製品B', value: (d) => d.b }
	]}
	stacked
	label="四半期売上（積立棒）"
/>
```

### ガントチャート

```svelte
<script lang="ts">
	import { GanttChart, type GanttTask } from '@banto/charts';

	const tasks: GanttTask[] = [
		{ id: 'design', label: '設計', start: '2026-01-05', end: '2026-01-15', progress: 1 },
		{ id: 'build', label: '実装', start: '2026-01-12', end: '2026-02-02', progress: 0.6 },
		{ id: 'test', label: '検証', start: '2026-01-28', end: '2026-02-10' }
	];
</script>

<GanttChart {tasks} label="プロジェクト工程" today="2026-01-25" />
```

`start`/`end` は `number`(epoch ms) / `Date` / 文字列のいずれでも可。行の高さは
`rowHeight`、全体の高さはタスク数から自動算出する。時間軸・ツールチップの表示は
`formatDate` で制御する（依存を足さないため日付ライブラリは同梱しない）。

### 既定の書式の言語（`locale`）

値や日付の書式を持つチャート（`Sparkline` と `ScatterChart` 以外）は、任意の `locale`（BCP 47。例 `'de-DE'`）を
受け付ける。**既定の書式**の桁区切り・日付の形だけに効き、`formatValue`・`formatY`・`formatDate` を渡した所は
そちらが優先する（`Histogram` の件数は `formatValue` を渡していても `locale` に従う）。渡さなければ端末の言語。
`Intl` が受け付けない文字列（`''` など）は `RangeError` を投げる。アプリの表示言語に合わせるときは、
その言語を渡す（テンプレートでは `locale={formatLocale()}`）。

### 欠測の扱い・バンドの範囲・ゲージの値なし

```svelte
<!-- gaps="break": 欠測（null/NaN）で線を分け、つながない（既定は 'join'） -->
<LineChart {data} x={...} series={...} label="温度" gaps="break" />

<!-- includeY: 左の縦軸の範囲に必ず含める値。ビット（0/1）のタグだけの推移で、目盛を 0 と 1 にそろえたいとき -->
<LineChart {data} x={...} series={...} label="運転状態" includeY={[0, 1]} />

<!-- formatTooltip: ツールチップの値だけの書式（系列ごと）。目盛は formatY のまま。bit のタグだけ True / False にしたいとき -->
<LineChart {data} x={...} series={...} label="運転状態"
	formatTooltip={(v, s) => (s.id === 'run' ? (v >= 0.5 ? 'True' : 'False') : v.toLocaleString())} />

<!-- bands: from/to が null・±Infinity なら上端/下端まで。プロット領域でクリップされる -->
<LineChart {data} x={...} series={...} label="温度"
	bands={[{ from: 80, to: null, label: '警報', colorVar: 'var(--banto-danger)' }]} />

<!-- Gauge: value に null で値の弧を描かず「—」を表示。warningLow/dangerLow は value <= で着色 -->
<Gauge value={null} min={0} max={100} label="水位"
	thresholds={{ warning: 80, danger: 90, warningLow: 20, dangerLow: 10 }} />
```

- `LineChart` の `gaps?: 'join' | 'break'`（既定 `'join'` = 従来どおり欠測を飛ばしてつなぐ）。
  `'break'` は欠測（null / undefined / NaN。0 にはしない）で `M` から別の部分パスにする。`'join'` では `null` は従来どおり 0 として描く（エリア塗りも部分ごとに閉じる）。
- `LineChart` の `includeY?: readonly number[]`（既定なし = 従来どおりデータの範囲のみ）。
  左の縦軸の範囲を「左の軸の系列のデータの範囲」と指定した値の和集合にする（データが無ければ指定値だけ）。非有限の値は無視する。
  データ点・ツールチップ・凡例・系列は増えず、データが無いチャートは空表示のまま（`includeY` はデータとして数えない）。右の軸には効かない。
- `LineChart` の `formatTooltip?: (value: number, series: { id: string; label: string; axis: 'left' | 'right' }, index: number) => string`（既定なし = 従来どおり `formatY`、右の軸の系列は `formatYRight`）。
  ツールチップの値の書式だけを系列ごとに変える。縦軸の目盛と余白の自動計算には使わない。有限の値にだけ呼ばれ、非有限は従来どおり `-`。
- `LineChart` の `bands`（`OpenThresholdBand`）の `from`/`to` は `number | null`。非有限（±Infinity を含む）は位置で開放端になる（`from` は下端、`to` は上端）。
  バンドはプロット領域にクリップされ、領域外だけのバンドは描かない。
- `Gauge` の `value` は `number | null`。値なしの文字は `messages.gaugeNoValue`（既定 `'—'`）。
  `GaugeThresholds` に `warningLow` / `dangerLow`（`value <=` で warning / danger 色）を追加。
  上側の `warning` / `danger` の挙動は変わらない。

### 印を選べる棒・円（`onMarkActivate` / `markLabel`）

`BarChart` と `PieChart` は、`onMarkActivate` を渡したときだけ、印（棒・扇）を選べる。渡さなければ今までと同じ
（操作なし・入れ物は `role="img"`・DOM も見た目も変わらない）。

```svelte
<BarChart
	data={rows}
	category="category"
	series={[{ id: 'stock', label: '在庫', value: 'stock' }]}
	label="カテゴリ別の在庫数"
	onMarkActivate={(mark) => open(mark.row)}
	markLabel={(mark) => `${mark.category}を一覧で開く`}
/>
```

- `onMarkActivate(mark)`: `mark` は `ChartMark<TRow>`（`row`・`index`（`data` の位置）・`category`（文字列）・`seriesId`（`BarChart` のみ）・
  `value`（`formatValue` を通す前。積み上げは、その区間の値で、積み上げの合計ではない））。クリック・Enter・Space で呼ばれる。
- `markLabel(mark)`: 印の読み上げの名前。既定は `<category>: <formatValue(value)>`（系列が複数の `BarChart` は
  `<category>（<系列名>）: <値>`）。既定の文は `messages.markLabel` / `messages.markLabelWithSeries` で差し替える。
- 渡すと、入れ物は `role="group"`（`aria-label` は `label` のまま）になり、印は `role="button"` になる。
  **Tab で止まるのはチャート 1 つにつき 1 か所**（roving tabindex）。矢印キー（→ ↓ で次、← ↑ で前）・Home・End で
  隣の印へ動き（端で止まり、回り込まない）、Enter / Space で選ぶ。キーボードでフォーカスした印（`:focus-visible`）は、
  ポインターを載せたときと同じツールチップを出し、枠線が `--banto-text` の太い線になる。クリックで入ったフォーカスでは
  ツールチップを残さない（選んだ後もページに残る印で、ポインターが離れてもツールチップが出たままにならないため）。
- `markSelected(mark)`（省略可。`onMarkActivate` と一緒に使う）: その印が「選ばれている」かを返す。渡すと、印は切り替えのボタン
  （`aria-pressed`）になり、1 つでも選ばれている間は、選ばれていない印を薄く描く。**選んだ状態はアプリが持つ**
  （`onMarkActivate` で自分の状態を切り替え、`markSelected` で返す）。チャートは状態を持たない。渡さなければ `aria-pressed` も付かない。
- 棒は帯の幅いっぱい（グループ化した棒は値の軸の向きにも枠いっぱい）が当たり判定になる。積み上げの区間は、その区間の形のまま。
- 描かれる面積のない印（値 0・欠測の扇、幅 0 の積み上げ区間、値 0 の棒）は選べない（見えない Tab の停止点を作らないため）。
  順番から外れるだけで、`mark.index` は元の `data` の位置のまま。
- フォーカスとポインターは別々に持つ。ポインターが別の印へ動いている間はそちらのツールチップ、外れればフォーカス中の印のものを出す。
- 矢印キーの移動先を決める関数（`nextMarkIndex`・`clampMarkIndex`）は、`core/mark-nav.ts` の純関数で、パッケージからも export する。
- ほかのチャート（`ParetoChart`・`Histogram`・`ScatterChart`・`Heatmap` など）はまだ対応しない。

### 表で見る（`tableToggle`）

`Gauge` と `Sparkline` 以外のチャートは、`tableToggle`（既定 `false`）を渡すと、グラフの下に「表で見る」のボタン
（状態は `aria-pressed`）が出て、押すとグラフと同じ高さの表に入れ替わる。値は吹き出しと同じ書式で出る
（長いデータはページに分ける）。渡さなければ、見た目も DOM も変わらない。

```svelte
<LineChart
	data={rows}
	x="time"
	{series}
	label="温度"
	tableToggle
	onTableOpenChange={(open) => (tableOpen = open)}
/>
<button disabled={tableOpen} onclick={exportSvg}>SVG を書き出す</button>
```

- 表を出している間はグラフの `<svg>` が DOM に無い。SVG を書き出すボタンがあるなら、上の例のように
  `onTableOpenChange(open)` を受けて使えなくする。
- 表を開いている間にデータが変わると、表の下に「更新を止める」のボタンが出る。押すと、表は押した時点の内容のまま
  止まる（読んでいる行が古くなって消えない）。もう一度押すか、グラフへ戻して開き直すと、今のデータになる。
  止めた後に開いたページの値は、そのときに書式を通す。`formatY` などの書式の関数は、渡された値だけから文を作り、
  単位などを変えるときは新しい関数を渡す（関数の外の状態を読むと、止めた後に文が変わりうる）。
- 見出しと行は折り返さない。長い名前は横にスクロールして読む。
- 低いグラフや狭い枠でも、見出しと 2 行ぶんの高さは取る。足りないときは、表が `height` より高くなる。
- 文言は `messages` の `table*` などで差し替える。

### 系列の色（16 枠。v8.0.0 から）

系列は並び順に `--banto-chart-1`〜`16` を使う（`seriesColorVar(index)`、`MAX_CHART_SERIES = 16`）。
折り返さないので、17 本目以降は 16 番の色に固定する。`PieChart` の切れ目と、`colorIndex` を渡していない
`GanttChart` の行も、同じ並び順で枠を使う。

- **9 本目以降は色だけで見分けさせない。** 1〜8 番は、色覚シミュレーション（1 型・2 型・3 型）でも
  互いに見分けられるよう検査している。9〜16 番が保証するのは、正常色覚で 1〜16 のどの 2 つも
  OKLab 距離 0.06 以上・面に 3:1 以上、の 2 つだけ（色覚シミュレーションでの距離と状態色との距離は
  保証しない）。9 本以上を 1 つのグラフに描くときは、凡例・線種・マーカーを併用する。
- **9〜16 を持たないテーマでは 8 番の色になる。** `seriesColorVar` は 9〜16 番を
  `var(--banto-chart-N, var(--banto-chart-8))` で返す。旧い `@banto/theme` や、`--banto-chart-1〜8` だけを
  定義した自前のテーマでは、9 本目以降は 8 番の色（`MAX_CHART_SERIES` が 8 だった頃と同じ見た目）に
  なる。SVG の書き出し（`serializeChartSvg`）でも同じ色になる。
  8 番の色に戻るのは、9〜16 のトークンが**まったく無い**ときだけ。新しい `@banto/theme` の CSS を読み、
  その上から 1〜8 だけを上書きしているテーマでは、9〜16 は banto の既定の色のまま残る（8 番には戻らない）。
  自前の 1〜8 と色をそろえたいなら、9〜16 も上書きする。戻り値は CSS の色の値として
  そのまま使う（文字列を解析しない）。
- `MAX_CHART_SERIES` を系列の数の上限として使っているコードは、値が 8 から 16 に変わる。

値と実測は [visual-refresh-plan.md](../../docs/design/visual-refresh-plan.md) の付録 A.3a。

## 試験の下準備（`@banto/charts/testing`）

charts の上に部品を作るアプリの DOM の試験（jsdom）向け。jsdom にはレイアウトが無く、幅が 0 のままだと
チャートは空の表示しか出さない（`ResizeObserver` も無い）。`installChartDom()` が要る差し替えを入れ、
`restore()` が入れる前の状態へ戻す。試験ランナーは import しない（vitest 以外でも使える）。
`jsdom`・`@testing-library/svelte` は使う側の devDependencies に入れる（charts の依存は増えない）。

```ts
// vitest.config.ts
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [svelte(), svelteTesting()],
	test: {
		environment: 'jsdom',
		// @banto/* はソース（.svelte / .ts）で配布されるので、外部化せず変換させる
		server: { deps: { inline: [/@banto\//] } }
	}
});
```

```ts
import { render } from '@testing-library/svelte';
import { LineChart } from '@banto/charts';
import { flushChart, installChartDom } from '@banto/charts/testing';
import { afterEach, beforeEach, expect, it } from 'vitest';

let dom: ReturnType<typeof installChartDom>;
beforeEach(() => (dom = installChartDom({ width: 400, height: 240 })));
afterEach(() => dom.restore());

it('系列を描く', async () => {
	const { container } = render(LineChart, { data, x, series, label: '売上' });
	await flushChart();
	expect(container.querySelectorAll('svg.chart-svg path').length).toBeGreaterThan(0);
});
```

- `installChartDom({ width = 400, height = 240 })`: `HTMLElement` の `clientWidth` / `clientHeight` / `offsetWidth` / `offsetHeight` を固定値にし、何もしない `ResizeObserver` を入れる。幅・高さは 0 より大きい値。`restore()` は元の定義へ戻す（2 回呼んでもよい）。差し替えの途中で失敗したとき（例: 再定義できない `ResizeObserver`）は、途中までの差し替えを戻してから例外を投げる。入れている間にもう一度呼ぶと、重ねると戻す順で差し替えが残るので、明示のエラーで断る（テストごとの setup と共通の setup が重なっていないか確かめ、先に `restore()` する）。
- `flushChart()`: 幅の反映と描画が済むまで待つ。内部で `setTimeout(0)` を待つので、fake timers（`vi.useFakeTimers()` など）の下では止まる。`flushChart()` の前に本物のタイマーへ戻す（`vi.useRealTimers()`）。タイマーを登録するのは最初の `await tick()` の後なので、同期の `vi.advanceTimersByTime(0)` を先に呼んでも効かない。
- 画像の書き出し（canvas の `getContext`）や `getComputedStyle` の差し替えは含まない（使うアプリが自前で足す）。

## 依存

`dependencies`/`peerDependencies` は空。`@banto/*` 間の import もゼロ
（オプションパッケージだが他オプションにも依存しない、docs/conventions.md §4・§5）。

## 導入方法

npm レジストリには公開していない。モノレポ内では `workspace:*`、
外部リポジトリからは git サブディレクトリ依存で消費する。詳細は
[../../docs/publishing.md](../../docs/publishing.md) を参照。

## 関連ドキュメント

- 本体リポジトリ: https://github.com/tyaro/banto
- 仕様: [docs/ui-framework-spec.md §6](../../docs/ui-framework-spec.md)（チャート/グラフ仕様）
