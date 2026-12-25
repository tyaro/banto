- fix(ui): エラーのトーストを自動で消さないようにした（閉じるまで残る。#1326）。ほかの `kind` は今までどおり
  4 秒。同じエラーが続くと重ねず 1 つにし、積み上がりは画面の半分の高さでスクロールする。モーダルが開いて
  いる間はトーストがクリックとタッチを下へ通す。
  `alert`（`error`・`warning`）の領域は `status`（`success`・`info`）の上に置き、別々にスクロールするので、
  エラーが溜まっても新しい `success` は見える。閉じるボタンにフォーカスがあるときに同じエラーが来たら、
  新しいトーストの閉じるボタンへフォーカスを移す。
  - 利用者が替わった後に届いた失敗（と「保存しました」）はトーストにしない。`@banto/admin-core` の一覧・
    フォーム・windowed・snapshot は、要求を始めた利用者がログアウトした／別の利用者になったら通知しない
    （同じ利用者の再確認とセッションの無い使い方は今までどおり。公開 API の形は同じ）。`accountId` の無い
    アカウントは、同じログイン名でも再確認のたびに別の利用者とみなす。
  - **消費側への注意**: `@banto/ui` の `createToastStore()` の既定が変わる。時間で消したいエラーは
    `push` の `durationMs` を指定する（ストアの `autoDismissMs` を指定していれば、従来どおり `error` にも
    効く）。`maxToasts: 1` では、いま出した `success` が未読の `error` を追い出す。同じ `kind`・同じ文の残るトーストは 1 つにまとまり、前の id は使えなくなる（明示の `id` と
    アクション付きは対象外）。`maxToasts` は時間で消えるトーストから先に追い出す。`[role="alert"]` の中の
    トーストが残ることに頼る／困る E2E を確かめる。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/banto/errorToastOwner.ts`（利用者が替わったら
    エラーのトーストを消す `watchErrorToastOwner` と、画面の利用者に限る `createUserNotify`）、
    `routes/+layout.svelte` の呼び出し、`createUserNotify` を使うようにした
    `lib/resource/ResourceListPage.svelte`・`lib/resource/ResourceDetail.svelte`・
    `lib/components/CommandPalette.svelte`・`routes/(app)/audit-log/+page.svelte`・
    `routes/(app)/users/+page.svelte`・`routes/(app)/settings/` の `AccountSection`・`AppearanceSection`・
    `DataSection`・`SecuritySection`。自分で足した画面の `notify` も同じに替える。
