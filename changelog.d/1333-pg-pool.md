- feat(serve): PostgreSQL の接続プールの大きさを `BANTO_PG_MAX_CONNECTIONS` で指定できる（#1333）。2〜10000、
  未設定・空は今までと同じ 5。不正な値は、ほかの設定の誤りと一緒に DB を開く前に表示して終了コード 2 で
  止まる。SQLite のプールは変わらない。
  - **A（crate を依存に取る）**: `banto-storage` に `postgres::connect_with_max_connections`
    （再公開名 `connect_postgres_with_max_connections`）と `Db::connect_postgres_with_max_connections` を
    足した。既存の関数の署名と動きは変わらず、追従は要らない。
  - **B（コピーしたテンプレート）**: 使うなら `core/src/db.rs`（`init_db_from_target_with_pg_max_connections`）、
    `core/src/bin/banto-serve.rs`、`core/src/bin/banto_serve_parts/server_env.rs`、
    `core/tests/banto_serve_config.rs` を取り込み、`banto-storage` をこの変更を含む版にする。
    取り込むまで動きは変わらない。
