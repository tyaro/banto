- feat(attachments): 添付で複数のファイルを選べるようにし、ドラッグ&ドロップと画像の貼り付けでも追加できるようにした（#1355）。
  添付パネル（`@banto/attachments`）と `file` 欄（`@banto/forms`）の両方。パネルは 1 件ずつ順に送り、失敗はファイル名と理由を並べて残りを送る。
  空のファイルと 25 MB を超えるファイルは送る前に断り、サーバーが断ったときはその理由を表示する（これまでは「validation failed」だった）。
  受け口の外に落としたファイルは、ブラウザが開かないようにした。
  - **消費側への注意**: 文言の型にキーが増えた（`AttachmentsMessages` は `uploadFailed`・`folderRefused`・`dropHint`・`addHint`・`pastedName`、
    `FileFieldMessages` は後ろの 4 つ）。`Required<AttachmentsMessages>` や `FileFieldMessages` を全部埋めるアプリは足す。
    ボタンの下に案内が 1 行増えるので、画面の基準画像を持つアプリは作り直す。
  - **B（コピーしたテンプレート）**: `lib/banto/attachmentsAdmin.ts`・`attachmentsMessages.ts`・`i18n.ts`・`fileDropGuard.ts`（新規）、`routes/+layout.svelte`、
    `messages/ja.json`・`en.json` の `attachments.*` と `fileField.*` の追加分、`src-tauri/tauri.conf.json` の窓の `dragDropEnabled: false`
    （無いと Windows のデスクトップ版にドロップが届かない）を取り込む。
