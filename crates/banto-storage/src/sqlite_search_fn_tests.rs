//! Tests of `banto_fold` as SQLite sees it (Issue #1357, ADR-0046,
//! docs/design/search-normalization-design.md §9). The folding rule itself is
//! tested in `banto-core`; here the question is whether the SQL function gives
//! the same answers and behaves at the C boundary.

use super::*;
use crate::error::storage_error;
use crate::sqlite::{connect, connect_memory};
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Connection, SqlitePool};
use std::path::PathBuf;

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../banto-core/testdata/search-fold-parity.json"
    ))
    .expect("search-fold-parity.json")
}

fn list<'a>(fixture: &'a Value, key: &str) -> &'a [Value] {
    let list = fixture[key].as_array().expect(key);
    assert!(!list.is_empty(), "{key} lost its cases");
    list
}

fn text<'a>(case: &'a Value, key: &str) -> &'a str {
    case[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} of {case}"))
}

/// The escaping of `list_query` (`\` is the `ESCAPE` character).
fn escape_like(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

async fn fold_sql(pool: &SqlitePool, input: &str) -> String {
    sqlx::query_scalar::<_, String>("SELECT banto_fold(?)")
        .bind(input)
        .fetch_one(pool)
        .await
        .unwrap_or_else(|err| panic!("banto_fold({input:?}): {err}"))
}

/// A database file of its own for one test, removed again by [`TempDb::remove`].
struct TempDb {
    dir: PathBuf,
    path: PathBuf,
}

impl TempDb {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "banto-storage-search-fn-{}-{test}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("test.sqlite3");
        Self { dir, path }
    }

    fn remove(self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

#[tokio::test]
async fn the_shared_fixture_folds_the_same_in_sql() {
    let pool = connect_memory().await.unwrap();
    let fixture = fixture();
    for case in list(&fixture, "cases") {
        let folded = fold_sql(&pool, text(case, "input")).await;
        assert_eq!(folded, text(case, "folded"), "{case}");
        assert_eq!(
            folded,
            banto_core::search_fold::fold(text(case, "input")),
            "SQL and Rust disagree: {case}"
        );
    }
}

/// The shape the search will use: the column folded in SQL, the word folded
/// in Rust, escaped and bound.
#[tokio::test]
async fn the_shared_fixture_matches_the_same_through_like() {
    let pool = connect_memory().await.unwrap();
    let fixture = fixture();
    for case in list(&fixture, "matches") {
        let needle = banto_core::search_fold::fold(text(case, "query"));
        let pattern = format!("%{}%", escape_like(&needle));
        let hit: i64 = sqlx::query_scalar(r"SELECT banto_fold(?) LIKE ? ESCAPE '\'")
            .bind(text(case, "value"))
            .bind(&pattern)
            .fetch_one(&pool)
            .await
            .unwrap();
        let expected = case["match"]
            .as_bool()
            .unwrap_or_else(|| panic!("match of {case}"));
        assert_eq!(hit == 1, expected, "{case}");
    }
}

#[tokio::test]
async fn null_gives_null_and_the_empty_string_stays_text() {
    let pool = connect_memory().await.unwrap();

    let literal: Option<String> = sqlx::query_scalar("SELECT banto_fold(NULL)")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(literal, None);
    let bound: Option<String> = sqlx::query_scalar("SELECT banto_fold(?)")
        .bind(None::<String>)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(bound, None);

    let (null_type, empty_type, empty): (String, String, String) =
        sqlx::query_as("SELECT typeof(banto_fold(NULL)), typeof(banto_fold('')), banto_fold('')")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(null_type, "null");
    assert_eq!(empty_type, "text", "'' is not NULL");
    assert_eq!(empty, "");

    // A NULL in a column, next to real rows.
    sqlx::query("CREATE TABLE t (v TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO t (v) VALUES ('Ａ'), (NULL), ('')")
        .execute(&pool)
        .await
        .unwrap();
    let rows: Vec<Option<String>> =
        sqlx::query_scalar("SELECT banto_fold(v) FROM t ORDER BY rowid")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(rows, [Some("a".to_owned()), None, Some(String::new())]);
}

#[tokio::test]
async fn a_nul_in_the_middle_does_not_cut_the_text() {
    let pool = connect_memory().await.unwrap();
    let input = "ｱ\0Ｂ\0";
    assert_eq!(fold_sql(&pool, input).await, "ア\0b\0");
    let bytes: i64 = sqlx::query_scalar("SELECT length(CAST(banto_fold(?) AS BLOB))")
        .bind(input)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(bytes, "ア\0b\0".len() as i64);
}

#[tokio::test]
async fn numbers_are_folded_as_their_text() {
    let pool = connect_memory().await.unwrap();
    sqlx::query("CREATE TABLE t (n INTEGER, r REAL)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO t (n, r) VALUES (1234, 1.5)")
        .execute(&pool)
        .await
        .unwrap();
    let (cast_int, cast_real, bare_int, bare_real, kind): (String, String, String, String, String) =
        sqlx::query_as(
            "SELECT banto_fold(CAST(n AS TEXT)), banto_fold(CAST(r AS TEXT)), \
                    banto_fold(n), banto_fold(r), typeof(banto_fold(n)) FROM t",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(cast_int, "1234");
    assert_eq!(cast_real, "1.5");
    assert_eq!(bare_int, "1234", "same as the CAST");
    assert_eq!(bare_real, "1.5", "same as the CAST");
    assert_eq!(kind, "text");

    let hit: i64 =
        sqlx::query_scalar(r"SELECT banto_fold(CAST(n AS TEXT)) LIKE ? ESCAPE '\' FROM t")
            .bind(format!(
                "%{}%",
                escape_like(&banto_core::search_fold::fold("２３"))
            ))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(hit, 1, "a full-width number finds the digits");
}

#[tokio::test]
async fn blobs_and_invalid_utf8_become_valid_text() {
    let pool = connect_memory().await.unwrap();
    let cases: [(&str, &str); 8] = [
        // A BLOB holding valid UTF-8 (Ａ) folds like the text.
        ("banto_fold(x'EFBCA1')", "a"),
        ("banto_fold(x'')", ""),
        ("banto_fold(zeroblob(0))", ""),
        ("banto_fold(zeroblob(2))", "\0\0"),
        // Invalid bytes become U+FFFD; the valid rest is still folded.
        ("banto_fold(x'FF41')", "\u{FFFD}a"),
        ("banto_fold(CAST(x'EFBCA1FF' AS TEXT))", "a\u{FFFD}"),
        // A sequence cut short, and a lone continuation byte.
        ("banto_fold(CAST(x'42E3' AS TEXT))", "b\u{FFFD}"),
        ("banto_fold(x'80EFBDB6')", "\u{FFFD}カ"),
    ];
    for (expr, expected) in cases {
        let (folded, kind): (String, String) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {expr}, typeof({expr})"
        )))
        .fetch_one(&pool)
        .await
        .unwrap_or_else(|err| panic!("{expr}: {err}"));
        assert_eq!(folded, expected, "{expr}");
        assert_eq!(kind, "text", "{expr}");
    }

    // The same through a bound BLOB and a column that holds broken text.
    let bound: String = sqlx::query_scalar("SELECT banto_fold(?)")
        .bind(vec![0xC3u8, 0x28, 0xEF, 0xBC, 0xA2])
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(bound, "\u{FFFD}(b");

    sqlx::query("CREATE TABLE t (v TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO t (v) VALUES (CAST(x'EFBDB1FFEFBDB2' AS TEXT)), ('ｱｲ')")
        .execute(&pool)
        .await
        .unwrap();
    let hits: i64 =
        sqlx::query_scalar(r"SELECT COUNT(*) FROM t WHERE banto_fold(v) LIKE ? ESCAPE '\'")
            .bind("%アイ%")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        hits, 1,
        "the broken row neither fails the query nor matches across the bad byte"
    );
    let hits: i64 =
        sqlx::query_scalar(r"SELECT COUNT(*) FROM t WHERE banto_fold(v) LIKE ? ESCAPE '\'")
            .bind("%ア%")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(hits, 2, "the valid part of the broken row is still found");
}

#[tokio::test]
async fn a_long_text_comes_back_whole() {
    let pool = connect_memory().await.unwrap();
    // 3 MB in, 1 MB out, then a pair that composes at the very end.
    let input = format!("{}ｶﾞ", "Ａ".repeat(1_000_000));
    let expected = format!("{}ガ", "a".repeat(1_000_000));
    let folded = fold_sql(&pool, &input).await;
    assert_eq!(folded.len(), expected.len());
    assert!(folded == expected, "the long text folded differently");
}

#[tokio::test]
async fn like_with_escape_treats_folded_wildcards_as_characters() {
    let pool = connect_memory().await.unwrap();
    sqlx::query("CREATE TABLE t (v TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    for value in [
        "１００％",
        "100円",
        "ａ＿ｂ",
        "a_b",
        "axb",
        "Ｃ：＼ｄｉｒ",
        "c:/dir",
    ] {
        sqlx::query("INSERT INTO t (v) VALUES (?)")
            .bind(value)
            .execute(&pool)
            .await
            .unwrap();
    }
    let found = |needle: &'static str, starts: bool| {
        let pool = pool.clone();
        async move {
            let needle = escape_like(&banto_core::search_fold::fold(needle));
            let pattern = if starts {
                format!("{needle}%")
            } else {
                format!("%{needle}%")
            };
            sqlx::query_scalar::<_, String>(
                r"SELECT v FROM t WHERE banto_fold(v) LIKE ? ESCAPE '\' ORDER BY rowid",
            )
            .bind(pattern)
            .fetch_all(&pool)
            .await
            .unwrap()
        }
    };
    // `％`, `＿` and `＼` fold to the ASCII wildcard and escape characters, and
    // must still be found as characters, from either width.
    assert_eq!(found("％", false).await, ["１００％"]);
    assert_eq!(found("%", false).await, ["１００％"]);
    assert_eq!(found("１００", true).await, ["１００％", "100円"]);
    assert_eq!(found("a_b", false).await, ["ａ＿ｂ", "a_b"]);
    assert_eq!(found("Ａ＿Ｂ", true).await, ["ａ＿ｂ", "a_b"]);
    assert_eq!(found("＼", false).await, ["Ｃ：＼ｄｉｒ"]);
    assert_eq!(found(r"c:\DIR", true).await, ["Ｃ：＼ｄｉｒ"]);
}

#[tokio::test]
async fn the_function_is_deterministic_innocuous_utf8_with_one_argument() {
    let pool = connect_memory().await.unwrap();
    let rows: Vec<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT narg, enc, flags, type FROM pragma_function_list WHERE name = 'banto_fold'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1, "one overload: {rows:?}");
    let (narg, enc, flags, kind) = &rows[0];
    assert_eq!(*narg, 1);
    assert_eq!(enc, "utf8");
    assert_eq!(kind, "s", "a scalar function");
    let wanted = i64::from(ffi::SQLITE_DETERMINISTIC | ffi::SQLITE_INNOCUOUS);
    assert_eq!(flags & wanted, wanted, "flags {flags:#x}");

    let err = sqlx::query("SELECT banto_fold('a', 'b')")
        .fetch_one(&pool)
        .await
        .expect_err("two arguments");
    assert!(err.to_string().contains("banto_fold"), "{err}");
}

#[tokio::test]
async fn every_physical_connection_of_the_pool_has_the_function() {
    let db = TempDb::new("many");
    let pool = connect(&db.path).await.unwrap();

    // Held at the same time, so these are three different connections.
    let mut first = pool.acquire().await.unwrap();
    let mut second = pool.acquire().await.unwrap();
    let mut third = pool.acquire().await.unwrap();
    assert!(pool.size() >= 3, "pool size {}", pool.size());
    for conn in [&mut first, &mut second, &mut third] {
        let folded: String = sqlx::query_scalar("SELECT banto_fold('ｶﾞ')")
            .fetch_one(&mut **conn)
            .await
            .unwrap();
        assert_eq!(folded, "ガ");
    }
    drop((first, second, third));

    // And in parallel, through the pool.
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let pool = pool.clone();
            tokio::spawn(async move { fold_sql(&pool, "Ａｱ").await })
        })
        .collect();
    for task in tasks {
        assert_eq!(task.await.unwrap(), "aア");
    }

    pool.close().await;
    db.remove();
}

#[tokio::test]
async fn a_connection_opened_after_a_disconnect_has_the_function_again() {
    let db = TempDb::new("reconnect");
    let pool = connect(&db.path).await.unwrap();
    assert_eq!(fold_sql(&pool, "Ａ").await, "a");

    // Close every physical connection the pool has; the next query has to
    // open a new one.
    while pool.size() > 0 {
        pool.acquire().await.unwrap().close().await.unwrap();
    }
    assert_eq!(pool.size(), 0);
    assert_eq!(fold_sql(&pool, "Ｂ").await, "b");
    assert_eq!(pool.size(), 1, "a new connection was opened");

    // A whole new pool on the same file.
    pool.close().await;
    let pool = connect(&db.path).await.unwrap();
    assert_eq!(fold_sql(&pool, "Ｃ").await, "c");
    pool.close().await;
    db.remove();
}

/// What a downstream app with its own pool writes: one line in `after_connect`.
#[tokio::test]
async fn a_self_made_pool_registers_with_one_line() {
    let db = TempDb::new("own-pool");
    let pool = SqlitePoolOptions::new()
        .max_connections(2)
        .after_connect(|conn, _meta| Box::pin(crate::register_sqlite_search_functions(conn)))
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&db.path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    let mut first = pool.acquire().await.unwrap();
    let mut second = pool.acquire().await.unwrap();
    for conn in [&mut first, &mut second] {
        let folded: String = sqlx::query_scalar("SELECT banto_fold('ﾊﾟＮ')")
            .fetch_one(&mut **conn)
            .await
            .unwrap();
        assert_eq!(folded, "パn");
    }
    drop((first, second));
    pool.close().await;
    db.remove();
}

#[tokio::test]
async fn a_single_connection_can_register_and_registering_twice_is_harmless() {
    let mut conn = sqlx::SqliteConnection::connect("sqlite::memory:")
        .await
        .unwrap();
    register_search_functions(&mut conn).await.unwrap();
    register_search_functions(&mut conn).await.unwrap();
    let folded: String = sqlx::query_scalar("SELECT banto_fold('がｷﾞ')")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(folded, "ガギ");
    conn.close().await.unwrap();
}

/// Not registered means an error, never a search that quietly matches less.
#[tokio::test]
async fn a_connection_without_the_registration_fails_with_no_such_function() {
    let db = TempDb::new("unregistered");
    connect(&db.path).await.unwrap().close().await;

    // The same file, opened without the registration (as the `sqlite3` shell
    // or a pool built by hand would).
    let plain = SqlitePoolOptions::new()
        .connect_with(SqliteConnectOptions::new().filename(&db.path))
        .await
        .unwrap();
    let err = sqlx::query("SELECT banto_fold('a')")
        .fetch_one(&plain)
        .await
        .expect_err("banto_fold is not registered here");
    assert!(
        err.to_string().contains("no such function: banto_fold"),
        "{err}"
    );
    // The database itself is as usable as ever.
    sqlx::query("CREATE TABLE t (v TEXT)")
        .execute(&plain)
        .await
        .unwrap();
    plain.close().await;
    db.remove();
}

struct Panics;

impl TextFunction for Panics {
    const NAME: &'static CStr = c"banto_test_panics";

    fn apply(text: &str) -> String {
        if text == "boom" {
            panic!("banto_test_panics: asked to panic (expected in this test)");
        }
        text.to_owned()
    }
}

#[tokio::test]
async fn a_panic_becomes_an_sqlite_error_and_the_connection_lives_on() {
    let mut conn = sqlx::SqliteConnection::connect("sqlite::memory:")
        .await
        .unwrap();
    register::<Panics>(&mut conn).await.unwrap();

    let err = sqlx::query("SELECT banto_test_panics('boom')")
        .fetch_one(&mut conn)
        .await
        .expect_err("the panic must surface as an error");
    assert!(
        err.to_string().contains("a search function panicked"),
        "{err}"
    );

    // Same connection, same function, next call.
    let fine: String = sqlx::query_scalar("SELECT banto_test_panics('ok')")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(fine, "ok");
    conn.close().await.unwrap();
}

const LONG_NAME_BYTES: [u8; 301] = {
    let mut bytes = [b'x'; 301];
    bytes[300] = 0;
    bytes
};

/// SQLite refuses a function name longer than 255 bytes.
struct NameTooLong;

impl TextFunction for NameTooLong {
    const NAME: &'static CStr = match CStr::from_bytes_with_nul(&LONG_NAME_BYTES) {
        Ok(name) => name,
        Err(_) => panic!("LONG_NAME_BYTES is NUL-terminated"),
    };

    fn apply(text: &str) -> String {
        text.to_owned()
    }
}

#[tokio::test]
async fn a_failed_registration_is_an_error_and_fails_the_connect() {
    let mut conn = sqlx::SqliteConnection::connect("sqlite::memory:")
        .await
        .unwrap();
    let err = register::<NameTooLong>(&mut conn)
        .await
        .expect_err("SQLite refuses the name");
    assert!(
        err.to_string()
            .contains("could not register the SQLite function"),
        "{err}"
    );
    conn.close().await.unwrap();

    // What `connect` does (here with a short timeout): the pool never hands
    // out the connection, and the error says why, not just "timed out".
    let outcome = connect_pool_with::<NameTooLong>(
        SqlitePoolOptions::new().acquire_timeout(std::time::Duration::from_millis(300)),
        SqliteConnectOptions::new().in_memory(true),
    )
    .await;
    let err = storage_error(outcome.expect_err("the connect must fail"));
    assert!(
        err.to_string()
            .contains("could not register the SQLite function"),
        "{err}"
    );

    // A pool built by hand gets sqlx's own behaviour: no connection, and
    // `PoolTimedOut` after the acquire timeout.
    let outcome = SqlitePoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(300))
        .after_connect(|conn, _meta| Box::pin(register::<NameTooLong>(conn)))
        .connect("sqlite::memory:")
        .await;
    assert!(
        matches!(outcome, Err(sqlx::Error::PoolTimedOut)),
        "{:?}",
        outcome.err()
    );
}
