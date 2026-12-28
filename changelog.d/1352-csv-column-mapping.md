- feat(admin-template): CSV 取り込みで列の対応を選べるようにする（#1352）。見出しは内部名に加えて
  画面の項目名でも一致し、確認パネルの「列の対応を変更」で CSV の列ごとに取り込み先を選べる。
  取り込みに成功した対応は、その端末にユーザーごと・リソースごとに覚える（覚えない選択と、消す操作がある）。
  - **消費側への注意**: 画面の項目名を見出しにした列は、これまで「無視される列」だったが、今回から
    取り込まれる。同じ見出しが 2 列あるときは、後ろではなく先の列を使う。必須の列の不足を知らせる
    文言も変わる。
  - **B（コピーしたテンプレート）**: `lib/resource/csvMapping.ts`・`csvMappingStore.ts`（新規）と
    `csvImport.ts`・`ResourceImportPanel.svelte`・`ResourceListPage.svelte`、`messages/ja.json`・
    `en.json` の `resource.importMapping*` と `resource.importMissingRequiredDetail` を取り込む。
    `buildImportPreview` は、ファイルの文字列ではなく解析済みの行と列の対応を受け取る。
