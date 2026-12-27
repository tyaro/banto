- feat(admin-template): ダッシュボードの KPI の帯と月別の推移を見やすくした（#1348）。KPI は帯の幅に応じて 4 列か
  2×2 になり（3 + 1 に崩れず、スマホも 2×2）、小さい折れ線は 72px の幅が取れないときは出さない。途中の月
  （データの最新の日が末日より前の月と、期間が途中から始まる最初の月）は「月別更新件数」の線と KPI の折れ線から
  外し、チャートの下で断る（外すと 2 か月未満になるときは外さず、途中の集計と断る）。月別の面グラフの縦軸は 0 から。
  - **B（コピーしたテンプレート）**: `lib/components/DashboardKpiStrip.svelte`・`lib/components/dashboard/charts/MonthlyWidget.svelte`・
    `lib/banto/{dashboardPeriod,dashboardData.svelte,dashboardKpis}.ts` と `messages/{ja,en}.json`
    （`dashboard.monthPartialExcluded`・`dashboard.monthPartialIncluded` を追加）。`DashboardData` に `range` が増えた
    ので、自分で組み立てている箇所（試験など）は足す。`scripts/scaffold.mjs` も写す。試験を写している場合は
    `e2e/visual/reflow-200.spec.ts`。
