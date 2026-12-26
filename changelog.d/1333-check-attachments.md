- feat(attachments): 添付の行・ファイル・親の記録の食い違いを数える読み取り専用の
  `banto-serve check-attachments` を足す（#1333）。行はあるのに本体が無い・大きさが違う・行の無いファイル・
  親の記録の無い行を、件数と id で表示する。行もファイルも変えない。終了コードは 0 = 食い違い無し、
  1 = 点検できない、2 = 引数の誤り、3 = 食い違いあり（[使い方](docs/recipes/database-backup.md)）。
  - **A（crate を依存に取る）**: `banto-attachments` に `AttachmentsService::check_files`・`record_refs` と
    型 `FileCheck`・`AttachmentRef`・`SizeMismatch` を足した。追加だけで、追従は要らない。
  - **B（コピーしたテンプレート）**: 使うなら `core/src/attachment_check.rs`（新規）と
    `core/tests/banto_serve_check_attachments.rs`（新規）を追加し、`core/src/lib.rs`（`pub mod attachment_check;`）、
    `core/src/bin/banto-serve.rs`（サブコマンド）、`core/tests/pg_attachments.rs` を取り込む。取り込むまで
    動きは変わらない。
