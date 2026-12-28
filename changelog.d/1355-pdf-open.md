- feat(admin-template): PDF の添付を画面の中で開けるようにした（#1355）。添付の一覧の PDF に「開く」が出て、ダイアログで読める
  （詳細ページと一覧の引き出し）。PDF として開けないファイルは、ダイアログからダウンロードできる。
  `@banto/attachments` の `AttachmentsPanel` に任意の `canOpen(item)`・`onOpen(item)` を足した（両方を渡した行にだけ「開く」を出す）。
  - **消費側への注意**: `canOpen`・`onOpen` を渡さなければ表示は変わらない。文言の型にキーが増えた（`AttachmentsMessages.open`）。
    `Required<AttachmentsMessages>` を全部埋めるアプリは足す。
  - **B（コピーしたテンプレート）**: `lib/components/AttachmentPdfDialog.svelte`・`lib/banto/attachmentPdf.ts`（と試験）を足し、
    `routes/(app)/items/ItemAttachments.svelte`・`lib/banto/attachmentsMessages.ts`・`messages/ja.json`・`en.json` の
    `attachments.open` を取り込む。`@banto/pdf-viewer-svelte` の依存と `vite.config.ts` の `pdfjsAssets()` が要る
    （`/ui-demo` の見本を外していたら足し直す。[レシピ](docs/recipes/pdf-viewer.md)）。
