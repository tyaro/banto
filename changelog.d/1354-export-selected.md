- feat(admin-template): 一覧で選んだ行だけを CSV に出力できるようにする（#1354）。1 行以上選ぶと
  「…」メニューに「選択したN件をCSVエクスポート」が足される。並びは一覧のとおりで、値は出力時の
  もの。消えた行・条件に合わなくなった行は件数を知らせる。
  - **消費側への注意**: CSV 出力のある一覧では、削除できない人（閲覧者を含む）にも行の
    チェックボックスの列と一括操作バー（削除のボタンは無い）が出る。チェックボックスのある
    グリッドでは、読み取り専用でも Space は行を開かずに選択を切り替える（行を開くのは Enter）。
  - **B（コピーしたテンプレート）**: `lib/resource/ResourceListPage.svelte`・
    `lib/resource/exportRows.ts` と、`messages/ja.json`・`en.json` の
    `resource.exportSelected*`・`resource.exportedSelected*` を取り込む。
