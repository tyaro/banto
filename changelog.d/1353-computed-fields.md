- feat(forms): 値をほかの項目から自動で計算できるようにする（#1353）。`FieldDef` に `compute` を足す。
  `readonly` の欄は計算項目、ほかは手で直せる提案。純関数 `recalculated` を公開し、テンプレートの詳細画面は
  保存の競合で計算項目を計算し直す。`/ui-demo` に見本。
  - **消費側への注意**: 追加のみで、`compute` の無いスキーマは変わらない。正しい値はサーバーで計算・検証する。
    `FormDraft` は `compute` を持つスキーマを受け付けない。CSV 取り込みでは計算しない。
  - **B（コピーしたテンプレート）**: `lib/resource/ResourceDetail.svelte` と `lib/resource/conflict.ts` を取り込む
    （テストも持っていれば `lib/resource/conflict.test.ts`）。取り込まないと、保存の競合で金額などの計算項目が
    入力と合わない値で送られることがある。`/ui-demo` の見本が要るなら `routes/(app)/ui-demo/+page.svelte` と
    `messages/ja.json`・`en.json` の `uiDemo.computed.*`。
