- feat(attachments): 大きいファイルを送るときに進捗を表示するようにした（#1355）。添付パネル（`@banto/attachments`）と `file` 欄（`@banto/forms`。
  保存のあとの `uploadPendingFiles` の間も）。1 件が 500ms を超えると、送った量と棒を出し、送り終えて応答を待つ間は「処理中…」にする。
  続けて送るときは、一度出たら次のファイルからは待たずに出す。
  `AttachmentsClient.upload`・`FileFieldClient.upload` に任意の第 4 引数 `onProgress(sentBytes, totalBytes)` を足した。
  呼ばないクライアント（デスクトップ版を含む）は、量の無い動く棒になる。
  - **消費側への注意**: 3 引数のクライアントはそのまま使える。ただし `upload: uploadAttachment` のように、第 4 引数に別の型を持つ関数を
    そのまま渡していると型が合わない（下の B の形にする）。`upload` の呼び出しを引数まで検査している試験は第 4 引数の分を直す。
    文言の型にキーが増えた（`uploadAmount`・`uploadProcessing`。`AttachmentsMessages` と `FileFieldMessages` の両方）。
    `Required<AttachmentsMessages>` や `FileFieldMessages` を全部埋めるアプリは足す。
  - **B（コピーしたテンプレート）**: `lib/banto/attachmentsAdmin.ts`（ブラウザの送信が `fetch` から `XMLHttpRequest` に変わる）・`attachmentsClient.ts`・
    `attachmentsMessages.ts`・`i18n.ts`、`lib/resource/sessionUpload.ts`、`messages/ja.json`・`en.json` の `attachments.upload*`・`fileField.upload*` の
    追加分を取り込む。
