- fix(ui): エラーのトーストを自動で消さないようにした（閉じるまで残る。#1326）。ほかの `kind` は今までどおり
  4 秒。同じエラーが続くと重ねず 1 つにし、積み上がりは画面の半分の高さでスクロールする。モーダルが開いて
  いる間はトーストがクリックとタッチを下へ通す。
  - **消費側への注意**: `@banto/ui` の `createToastStore()` の既定が変わる。時間で消したいエラーは
    `push` の `durationMs` を指定する（ストアの `autoDismissMs` を指定していれば、従来どおり `error` にも
    効く）。同じ `kind`・同じ文の残るトーストは 1 つにまとまり、前の id は使えなくなる（明示の `id` と
    アクション付きは対象外）。`maxToasts` は時間で消えるトーストから先に追い出す。`[role="alert"]` の中の
    トーストが残ることに頼る／困る E2E を確かめる。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/banto/errorToastOwner.ts` と
    `apps/admin-template/src/routes/+layout.svelte` の呼び出し（利用者が替わったらエラーのトーストを消す）。
