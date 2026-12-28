- feat(generator): `pnpm banto add resource` で足すリソースでも機械トークンを使えるようにする（#1364）。定義の
  一番上に `"machineTokens": true` を書くと、生成する REST の 5 つの口が受ける。`banto-server` に共通部品
  `require_auth_or_machine`・`MachineAccess`（`routes::machine_tokens`）を公開し、items もこれを使う。
  [手順](docs/recipes/add-resource.md)。
  - **消費側への注意**: 追加のみで、既定は無効。指定の無い定義の生成物は変わらない。トークンはリソースごとに
    限定できないので、有効にすると発行済みのトークンがそのロールのまま新しいリソースにも使える。
  - **B（コピーしたテンプレート）**: 生成器で使うなら `scripts/lib/add-resource.mjs`・`add-resource-names.mjs`・
    `add-resource-rust.mjs` を取り込み、依存の `banto-server` も上げる。`core/src/rest/items.rs` の置き換えは
    任意で、今のままでも動く。
