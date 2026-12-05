# レシピ: control-room の見た目を下流の部品に当てる（責任分担つき）

作成日: 2026-11-30（#1000。トラックB＝アプリ作者向け）

temp-scada・banto-industrial など、監視用の部品を持つ**下流のアプリ**が、control-room の外観（濃紺の面・
細い青の線・控えめなシアンの発光）を自分の部品に当てるときの手順と、**Banto と下流の持ち分の境目**。
control-room は**試作**で、トークンの名前と見た目は変わることがある（実際にあるものは各 README が正）。

**前提の版:** control-room と `WorkspaceBackground` を含む Banto の版が要る。v10.1.0 にはまだ無く、**v10.1.0 の次の版から**
入る（CHANGELOG の Unreleased）。

## 責任分担

| 担当                                | 内容                                                                                                                                                                 |
| ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Banto**                           | 配色・枠・陰影・発光・文字・余白のテーマ。公開の装飾スタイル（`.banto-title-plate`）。汎用 UI 部品（`SurfaceCard`・`Button`・`Modal`・grid 等）の見た目と標準の操作  |
| **temp-scada／banto-industrial 側** | 状態ランプ、監視数値、設備・タグと結び付いた表示、状態集計・マトリクス、対象の選択やクリックの通知、詳細画面の呼び出し、トレンド・警報一覧、設備図やキャンバスの背景 |
| **利用アプリ（配線）**              | 画面の組み立て、タグとのバインド、状態と色・名称の対応、画面遷移、実処理（Hub／PLC の取得・判定・保存）への接続                                                      |

Banto は、監視用の状態モデルやクリック通知の API を持たない。「状態・色・名称を受け取ってランプを出し、押された
対象を通知する部品」は、表示とイベントの通知まで下流の担当で、その部品が Banto の色・陰影・装飾クラスを**使う**。
汎用の `Button` のクリックや `Modal` の開閉・フォーカスは Banto の契約のままで、**監視対象の意味を持つ操作と
は区別する**。Banto から下流への依存は足さない。

## 1. プリセットを当てる

```ts
import { onMount } from 'svelte';
import { applyPreset } from '@banto/theme';

onMount(() => applyPreset('control-room')); // <html data-banto-preset="control-room">
```

- `applyPreset` は `document.documentElement` を直接触るので、**ブラウザでだけ走る場所**（`onMount`・イベント）から呼ぶ。
  SSR 中のモジュール直下や `load` では呼ばない。テンプレート（`apps/admin-template`）は、設定の外観
  （`settings.svelte.ts`）と `app.html` の起動時の復元がこの経路なので、**テンプレートのアプリでは設定の外観に
  任せれば自分で呼ばなくてよい**。

- `@banto/theme/css` を読めば `banto-control-room.css` も入る。属性が無ければ何も変えない。
- **明暗に関係なく常に濃色**。`data-theme` の `light` と `dark` で見た目は変わらない。
- `pnpm scaffold` でこのプリセットを外したアプリでは、上の呼び出しと `ThemePreset` の `'control-room'` が無い。
  手順は [remove-optional-assets.md](remove-optional-assets.md)。

## 2. 下流の部品が使えるもの

| 使うもの                                                         | 用途                                                                                                  |
| ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `--banto-*`（面・文字・境界線・角のトークン）                    | 自前の部品の面・文字・線をテーマに揃える。値を直書きしない                                            |
| `--banto-control-room-glow-strength`                             | 発光の強さ（`0` で発光なし）                                                                          |
| `--banto-control-room-hue` / `--banto-control-room-accent-hue`   | 面・線の色相とシアンの色相                                                                            |
| `--banto-control-room-plate-cut`                                 | 見出しの板の右端の斜めの幅                                                                            |
| `.banto-title-plate`・`__text`・`--rule`                         | 下流の独自のパネルの見出しを、control-room のときだけ青い板にする（standard・glass では何も足さない） |
| `--banto-<段>`・`--banto-<段>-fill`・`--banto-<段>-tint(-text)`  | 状態の段の色（success・caution・warning・danger。neutral は下の例外。#1068）                          |
| `WorkspaceBackground`（`@banto/ui`）・`DockHost` の `background` | ワークスペースの最背面の背景（任意。#1000）                                                           |

**neutral の例外:** neutral は `--banto-neutral-fill` だけが段のトークンで、`--banto-neutral` と
`-tint` / `-tint-text` は無い。文字と淡い地は `--banto-text-muted` / `--banto-surface-muted` を使う。

値と名前の一覧は [packages/theme/README.md](../../packages/theme/README.md)（「control-room プリセット」「状態の段のトークン」）、
`WorkspaceBackground` は [packages/ui/README.md](../../packages/ui/README.md) の「WorkspaceBackground」。

### 見出しの板

```html
<section class="my-panel">
	<h2 class="banto-title-plate banto-title-plate--rule">
		<span class="banto-title-plate__text">ライン 1 の状況</span>
	</h2>
</section>
```

### 状態ランプは下流の部品、色は Banto のトークン

```svelte
<script lang="ts">
	// 状態 → 段の対応は下流が決める（Banto は持たない）
	let {
		label,
		tone
	}: { label: string; tone: 'neutral' | 'success' | 'caution' | 'warning' | 'danger' } = $props();
</script>

<span class="lamp" style:--lamp="var(--banto-{tone}-fill)" aria-hidden="true"></span>
<span>{label}</span>

<style>
	.lamp {
		display: inline-block;
		inline-size: 0.8em;
		block-size: 0.8em;
		border-radius: 50%;
		background: var(--lamp); /* fill は文字を載せない色。状態名を隣に書く */
	}
</style>
```

### ワークスペースの背景

```svelte
<DockHost {dock} {panel}>
	{#snippet background()}
		<WorkspaceBackground src={plan} dim={0.6} />
	{/snippet}
</DockHost>
```

画像はアプリが選んで配る（Banto は実設備の画像を同梱しない）。画像なし・読み込めないときはテーマの背景色になる。

## 3. 境界の注意

- **状態の意味に装飾を使わない。** `.banto-title-plate` と装飾のシアン（`--banto-control-room-accent-hue`・発光）は
  装飾と選択の表示だけ。状態は状態の段のトークンで示し、**色だけに頼らず**、状態名・アイコンを併記する。
  control-room でも状態色は暗いテーマのまま変えていない。
- **キャンバス・設備図の背景を上書きしない。** テーマが当たるのは外枠と汎用 UI まで。SCADA のプロジェクトで定義した
  図形の色・キャンバスの背景は下流のもので、背景レイヤー（`WorkspaceBackground`）もそこには触れない。
- **読む面は不透明にする。** 一覧・入力・トレンドの描画面・ダイアログは、不透明な面
  （`--banto-surface-overlay`。glass の `--banto-surface` は半透明なので使わない）の上に置く。背景の画像に可読性を左右させない。
- **入れ子のプリセットは境界になる。** control-room の中に別の `data-banto-preset` を付けた要素を置くと、その中には control-room
  の装飾が当たらない。ただし、止まるのは**装飾だけ**で、面や文字の役割色まで戻すには、その要素に `data-theme` も付ける。さらに**角のトークン（`--banto-radius-*`）と `color-scheme` は戻らない**。戻るもの・戻らないものは
  [theme README「control-room プリセット」](../../packages/theme/README.md#control-room-プリセットv1020-から試作)。
- **操作の契約は変えない。** 外観を当てても、hover・選択・フォーカス・無効の判別とキーボード／タッチ操作は保つ。動きを足すなら
  `prefers-reduced-motion` に対応する。

## 関連

- [packages/theme/README.md](../../packages/theme/README.md) / [packages/ui/README.md](../../packages/ui/README.md)
- [three-pane-dock.md](three-pane-dock.md)（dock に画面を載せる）
- [../downstream-notes.md](../downstream-notes.md)（版ごとの下流への注意）
