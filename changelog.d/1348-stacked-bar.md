- feat(admin-template): ダッシュボードの「カテゴリ別在庫（価格帯積立）」を横向きの棒にした（#1348）。縦の棒では狭い画面で
  カテゴリ名が 5 本中 2 本しか出なかった。横向きなら 5 本すべての名前が出る。
  - **B（コピーしたテンプレート）**: `lib/components/dashboard/charts/StackedBarWidget.svelte`（`BarChart` に `horizontal`）。
    試験を写している場合は `e2e/visual/reflow-200.spec.ts`。
