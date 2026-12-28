- feat(admin-template): レコードを複製して新規登録できるようにする（#1359）。詳細フォーム
  （ページと引き出し）に「複製」ボタン、一覧の行に文脈メニュー「開く」「複製」を足す。元の値を
  入れた新規フォームが開き、保存するまで登録しない。リソース定義の `duplicate` で有効にする
  （items と生成器の出力は有効）。
  - **消費側への注意**: 複製を有効にした一覧の行では、新規登録の権限がある人にはブラウザ標準の
    右クリックメニューが出なくなる。
  - **B（コピーしたテンプレート）**: `lib/resource/duplicate.ts`・`ResourceDetail.svelte`・
    `ResourceListPage.svelte`・`ResourceServerGrid.svelte`・`ResourceClientGrid.svelte`・
    `columns.ts`・`types.ts` と、`messages/ja.json`・`en.json` の `resource.duplicate`・
    `resource.rowMenuOpen`・`resource.rowMenu` を取り込む。有効にするには定義に `duplicate`、
    `new/+page.svelte` に `copyFrom`（add-resource レシピ）。
