# ADR-0046: 検索用の関数を SQLite の接続に登録するため、`banto-storage` が `libsqlite3-sys` を直接の依存にする（`unsafe` は 1 ファイルに限る）

> English: [0046-sqlite-search-function.en.md](0046-sqlite-search-function.en.md)

- 状態: Proposed（方式は 2026-12-31 にオーナーが決定。依存を足す実装は別の PR）
- 日付: 2026-12-31
- 関連: Issue #1357、[設計メモ](../design/search-normalization-design.md)（§3 契約・§4 実測・§7 DB ごとの作り）、
  [conventions.md §3](../conventions.md)、[ADR-0002](0002-minimal-dependencies.md)

## コンテキスト

クイック検索と「含む」「始まる」で、表記のゆれ（半角カナと全角カナ、全角と半角の英数字、ひらがなとカタカナなど）を
同じものとして当てる。保存されている値は変えず、問い合わせのときに列の側も畳む。検索語を畳む Rust の関数
（`banto_core::search_fold::fold`）と同じものを、SQLite の中で列に適用できる必要がある。

sqlx 0.9.1 の安全な口は照合順序の登録（`create_collation`）だけで、SQL の関数を登録する口は無い。登録するには、
`lock_handle().as_raw_handle()` で生のハンドルを取り、`libsqlite3-sys` の `sqlite3_create_function_v2` を呼ぶ
（`unsafe`）。

## 決定

- `banto-storage` が `libsqlite3-sys` を直接の依存にする（feature `sqlite` の内側だけ）。版は sqlx が引く版に揃える
  （今は 0.40.0。`Cargo.lock` に既にあり、ビルドに入る crate は増えない）。
- `unsafe` は、関数の登録を持つ 1 つのファイルに限る。外へは安全な関数だけを出す。
- 登録する関数は、`banto-core` の畳む関数を呼ぶだけにする。`SQLITE_DETERMINISTIC` と `SQLITE_INNOCUOUS` を付け、
  `NULL` には `NULL` を返し、panic を C の側へ出さない。
- この関数を表の定義（索引・生成列・トリガー・ビュー・`CHECK`）には使わない。
- PostgreSQL は別の書き方（`translate` と `replace`）にする。この ADR の依存とは関係しない。

## 検討した代替案

実測は、ファイルの DB、10 万行、文字の列 2 つ、`COUNT(*)`、5 回の最小（作業機、リリースビルド、SQLite 3.54.1。
詳細は設計メモ §4）。比較の基準は、今の `LOWER(…) LIKE LOWER(?)` が当たる語で 107 ミリ秒、当たらない語で 74 ミリ秒。

- **案A（採用）: ユーザー定義の関数**。当たる語で 141 ミリ秒、当たらない語で 166 ミリ秒（今の 1.3〜2.2 倍）。
  表も書き込み口も変えず、規則を後で変えられる。検索語と同じ関数なので食い違わない。欠点は `unsafe` と直接の依存。
- **案B（不採用）: `unicode-normalization` の NFKC**。ひらがなとカタカナは NFKC では揃わず、逆に `①`・`㈱`・`℡` など
  同一視しないと決めた字まで変える。結局は自前の表と除外の表が要る。SQLite だけの既定のビルドには crate が増える。
  SQLite の中で列に適用するには、同じく関数の登録が要る。
- **案C（不採用）: SQL の `replace` を 270 個入れ子にする**。`unsafe` も依存も要らないが、当たる語で 11,064 ミリ秒、
  当たらない語で 12,240 ミリ秒かかり、使えない。
- **案D（不採用）: 畳んだ値を検索用の列に保存する**。35〜42 ミリ秒と速いが、リソースごとに migration（2 方言）と
  既存の行の埋め直しが要り、作成・更新・一括編集・CSV の取り込み・ごみ箱からの復元・生成器の全部で書く。
  書き漏らした行は黙って見つからなくなる。規則を変えると全行を書き直す。下流の表にも同じ作業が出る。

## 帰結

- sqlx を上げるときは、`libsqlite3-sys` の版も一緒に揃える（`links = "sqlite3"` なので、ずれるとビルドが失敗する。
  黙って 2 つの SQLite が入ることは無い）。
- `libsqlite3-sys` を自分の `Cargo.toml` で直接指定している下流は、今までどおり banto と同じ版に揃える。
- 関数を登録していない接続で畳む問い合わせを走らせると、`no such function` で失敗する（黙って素通りしない）。
  下流が自分でプールを作る場合のために、登録だけの関数を公開する。
- 表の定義にこの関数を使わないので、`sqlite3` コマンドやバックアップの検証の接続は、今までどおり DB を読み書きできる。
- 依存を足す PR で、[conventions.md §3](../conventions.md) の例外の一覧にこの ADR を書き足す。

## 見直す条件

sqlx に関数を登録する安全な口ができたら、そちらに移り、直接の依存と `unsafe` を外す。
