- fix(dashboard): 日報・ダッシュボード・ポップアウトの窓で、読み込みの失敗が「0 件」に見えるのを直した（#1326）。失敗の表示（内部エラーなら ID）と再読み込みを出す。
  日報は失敗の間は出さず、印刷もできない。ダッシュボードとポップアウトは、一度も読めていなければ（最初の応答を待つ間も）件数・KPI・ウィジェットを出さず、再読み込みだけが失敗したときは前の値を残して失敗を知らせる。権限の拒否（403・401）では前の値も隠し、次に読めるまで出さない。
  - **B（コピーしたテンプレート）**: `lib/resource/readState.svelte.ts` と `lib/resource/ResourceLoadFailure.svelte`（新規）、`lib/banto/dashboardData.svelte.ts`、`routes/(app)/dashboard/+page.svelte`、`routes/(app)/items/report/+page.svelte`、`routes/panel/[id]/+page.svelte` を取り込む。`DashboardData` に `error` と `loaded` が増えた。
