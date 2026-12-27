- feat(backup): バックアップの残す数（1〜1000）を決めて、作成が成功したあとに古いものを自動で消せるようにした
  （#1331 の第 2 段）。**既定は無制限**で、設定しなければ何も消えない。REST は `GET`・`PUT /api/backups/config`、
  デスクトップは `backups_config_get`・`backups_config_set`（管理者のみ）。消した 1 件ごとに監査ログに
  `delete`・`backups` を残す。使い方は [docs/recipes/database-backup.md](docs/recipes/database-backup.md)。
  - **消費側への注意**: 取り込み（`import_from_bytes`）で、アプリが作成時に付ける形の名前
    （`banto-YYYYMMDD-HHMMSS(-N).sqlite3`）のファイルは、先頭に `imported-` が付くようになった。
  - **B（コピーしたテンプレート）**: `src-tauri/src/lib.rs`（`backups_config_get`・`backups_config_set` と
    `invoke_handler` の登録、`backups_create_body` は `create_backup` を呼ぶ）、`src/lib/banto/backupsAdmin.ts`、
    `settings/BackupRetention.svelte`（新規）・`DataSection.svelte`・`PostgresBackups.svelte`、`messages` の
    `backup.keep*`、`verify-architecture.mjs` を使うなら `DUAL_PATH`・`ROLE_READ` などの行を取り込む。
