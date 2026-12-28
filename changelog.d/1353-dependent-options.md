- feat(forms): 選択肢をほかの項目の値で変えられるようにする（#1353）。`FieldDef` に `dependsOn` と
  `optionsFor` を足し、`search` に 3 つ目の引数 `values` を渡す。親を変えると、合わなくなった子の値は空になる。
  `columnsFromSchema` は連動する列とその親をセル編集できなくし、テンプレートの `referenceFrom` は
  `filters` に関数を受け付ける。`/ui-demo` に見本。
  - **消費側への注意**: 追加のみで、`dependsOn` の無いスキーマは変わらない。組み合わせの正しさはサーバーで
    検証する。`FormDraft` と CSV 取り込みでは働かない。
    参照選択の `search` は常に 3 引数で呼ばれるので、引数の完全一致を見る試験があれば直す。
  - **B（コピーしたテンプレート）**: `lib/banto/reference.ts` を取り込む。`/ui-demo` の見本が要るなら
    `routes/(app)/ui-demo/+page.svelte` と `messages/ja.json`・`en.json` の `uiDemo.dependent.*`。
