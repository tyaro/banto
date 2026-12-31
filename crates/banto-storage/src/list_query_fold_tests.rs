//! Tests of the folded text columns (`ColumnMap::folded_text_column`, Issue
//! #1357, docs/design/search-normalization-design.md §7, §9).
//!
//! - The shared cases `testdata/list-search-fold-parity.json` run on SQLite
//!   and on PostgreSQL.
//! - The PostgreSQL expression is checked three ways: its text (the literals
//!   read back are the tables it was built from), a model of `translate` and
//!   `replace` in Rust against `banto_core::search_fold::fold`, and - only
//!   with a server, `BANTO_TEST_PG_URL`, which CI's `storage-postgres` job
//!   sets - the real thing against `fold`.

use super::postgres_fold::{self, Tables};
use super::*;
use banto_core::search_fold::fold;
use std::collections::HashMap;

/// The shared contract of the folded text columns.
mod fixture {
    use super::super::ColumnMap;
    use banto_core::{FilterState, ListParams};
    use serde_json::Value;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../testdata/list-search-fold-parity.json"))
            .expect("fixture is JSON")
    }

    /// One fixture row: `(id, name, note, code, price)`.
    pub type Row = (i64, String, Option<String>, String, i64);

    pub fn rows() -> Vec<Row> {
        fixture()["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|r| {
                (
                    r["id"].as_i64().expect("id"),
                    r["name"].as_str().expect("name").to_string(),
                    r["note"].as_str().map(str::to_string),
                    r["code"].as_str().expect("code").to_string(),
                    r["price"].as_i64().expect("price"),
                )
            })
            .collect()
    }

    /// `(name, params, expected ids)` per case.
    pub fn cases() -> Vec<(String, ListParams, Vec<i64>)> {
        let cases: Vec<_> = fixture()["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .map(|c| {
                let filters: Vec<FilterState> = match c.get("filters") {
                    Some(f) => serde_json::from_value(f.clone()).expect("filters"),
                    None => Vec::new(),
                };
                let ids = c["expectedIds"]
                    .as_array()
                    .expect("expectedIds")
                    .iter()
                    .map(|id| id.as_i64().expect("id"))
                    .collect();
                let params = ListParams {
                    filters,
                    search: c["search"].as_str().map(str::to_string),
                    ..Default::default()
                };
                (c["name"].as_str().expect("name").to_string(), params, ids)
            })
            .collect();
        assert!(cases.len() > 40, "the fixture lost its cases");
        cases
    }

    fn names(v: &Value, key: &str) -> Vec<String> {
        v[key]
            .as_array()
            .expect(key)
            .iter()
            .map(|f| f.as_str().expect("field").to_string())
            .collect()
    }

    /// `name` and `note` (under another SQL name) are folded text columns,
    /// `code` a plain text column, `price` a plain column.
    pub fn columns() -> ColumnMap {
        let v = fixture();
        assert_eq!(names(&v, "textFields"), ["name", "note", "code"]);
        assert_eq!(names(&v, "foldedFields"), ["name", "note"]);
        ColumnMap::new()
            .column("id", "id")
            .folded_text_column("name", "name")
            .folded_text_column("note", "note_text")
            .text_column("code", "code")
            .column("price", "price")
    }
}

fn fold_fixture() -> Value {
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

// ---------------------------------------------------------------------------
// ColumnMap
// ---------------------------------------------------------------------------

#[test]
fn a_folded_text_column_is_a_text_column() {
    let columns = ColumnMap::new()
        .column("id", "id")
        .text_column("code", "code")
        .folded_text_column("name", "name_sql")
        .text_column("note", "note");
    assert_eq!(
        columns.text_columns().collect::<Vec<_>>(),
        ["code", "name_sql", "note"]
    );
    assert_eq!(columns.resolve("name"), Some("name_sql"));
    assert!(columns.is_folded("name"));
    assert!(!columns.is_folded("code"));
    assert!(!columns.is_folded("id"));
    assert!(!columns.is_folded("unknown"));
}

#[test]
fn registering_a_field_again_replaces_the_earlier_registration() {
    type Register = fn(ColumnMap, &str, &str) -> ColumnMap;
    // (register, is a text column, is folded)
    let kinds: [(Register, bool, bool); 3] = [
        (|map, field, column| map.column(field, column), false, false),
        (
            |map, field, column| map.text_column(field, column),
            true,
            false,
        ),
        (
            |map, field, column| map.folded_text_column(field, column),
            true,
            true,
        ),
    ];
    for (first, _, _) in kinds {
        for (second, is_text, is_folded) in kinds {
            let columns = ColumnMap::new().text_column("other", "other");
            let columns = second(first(columns, "name", "old"), "name", "new");
            assert_eq!(columns.resolve("name"), Some("new"));
            assert_eq!(columns.is_folded("name"), is_folded);
            let expected: &[&str] = if is_text {
                &["other", "new"]
            } else {
                &["other"]
            };
            assert_eq!(columns.text_columns().collect::<Vec<_>>(), expected);
        }
    }
}

// ---------------------------------------------------------------------------
// The PostgreSQL expression, without a server
// ---------------------------------------------------------------------------

/// Reads one `E'..'` constant as PostgreSQL does (`\\` and `''` only) and
/// returns its value and the rest of the input.
fn read_literal(sql: &str) -> (String, &str) {
    let body = sql
        .strip_prefix("E'")
        .unwrap_or_else(|| panic!("no E'..' constant at {:?}", &sql[..sql.len().min(20)]));
    let mut value = String::new();
    let mut chars = body.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some((_, '\\')) => value.push('\\'),
                other => panic!("a backslash escapes {other:?}"),
            },
            '\'' => match body[at + 1..].chars().next() {
                Some('\'') => {
                    chars.next();
                    value.push('\'');
                }
                _ => return (value, &body[at + 1..]),
            },
            c => value.push(c),
        }
    }
    panic!("the constant does not end");
}

/// `open` + column + `close` read back as its column and constants.
fn read_expression(
    sql: &postgres_fold::Sql,
    pairs: usize,
) -> (String, String, Vec<(String, String)>) {
    assert_eq!(
        sql.open,
        format!("{}translate(CAST(", "replace(".repeat(pairs))
    );
    let rest = sql
        .close
        .strip_prefix(" AS TEXT) COLLATE \"C\", ")
        .expect("the cast");
    let (from, rest) = read_literal(rest);
    let (to, mut rest) = read_literal(rest.strip_prefix(", ").expect("a comma"));
    rest = rest.strip_prefix(')').expect("the end of translate");
    let mut read = Vec::new();
    while !rest.is_empty() {
        let (pair_from, after) = read_literal(rest.strip_prefix(", ").expect("a comma"));
        let (pair_to, after) = read_literal(after.strip_prefix(", ").expect("a comma"));
        rest = after.strip_prefix(')').expect("the end of replace");
        read.push((pair_from, pair_to));
    }
    (from, to, read)
}

#[test]
fn the_postgres_expression_is_the_tables_and_nothing_else() {
    let tables = postgres_fold::tables();
    let sql = postgres_fold::sql();
    // Built once.
    assert!(std::ptr::eq(sql, postgres_fold::sql()));
    let (from, to, pairs) = read_expression(sql, tables.pairs.len());
    assert_eq!(from, tables.from);
    assert_eq!(to, tables.to);
    assert_eq!(pairs, tables.pairs);

    // The tables are banto-core's, in full.
    assert_eq!(tables.pairs.len(), 31);
    assert_eq!(tables.from.chars().count(), tables.to.chars().count());
    let mappings: Vec<(char, char)> = banto_core::search_fold::single_char_mappings().collect();
    assert_eq!(
        tables
            .from
            .chars()
            .zip(tables.to.chars())
            .collect::<Vec<_>>(),
        mappings
    );
    // `translate` takes the first of a repeated character: there is none.
    let distinct: std::collections::HashSet<char> = tables.from.chars().collect();
    assert_eq!(distinct.len(), mappings.len());
    // The two characters that need care in a constant are really in there.
    assert!(tables.to.contains('\\') && tables.to.contains('\''));
    assert!(sql.close.contains(r"\\") && sql.close.contains("''"));
    // No function whose answer depends on the locale.
    let whole = format!("{}c{}", sql.open, sql.close).to_lowercase();
    assert!(!whole.contains("lower(") && !whole.contains("normalize("));
}

#[test]
fn a_constant_doubles_backslashes_and_quotes() {
    assert_eq!(postgres_fold::literal(""), "E''");
    assert_eq!(postgres_fold::literal("a"), "E'a'");
    assert_eq!(postgres_fold::literal(r"\"), r"E'\\'");
    assert_eq!(postgres_fold::literal("'"), "E''''");
    assert_eq!(postgres_fold::literal(r"\'"), r"E'\\'''");
    assert_eq!(postgres_fold::literal(r"'\"), r"E'''\\'");
    for value in [
        "",
        "'",
        r"\",
        r"\'",
        r"'\",
        r"a\\b''c",
        "'; DROP TABLE t; --",
    ] {
        let constant = postgres_fold::literal(value);
        let (read, rest) = read_literal(&constant);
        assert_eq!((read.as_str(), rest), (value, ""));
    }
}

/// PostgreSQL's `translate`: the n-th character of `from` becomes the n-th
/// of `to` (the first occurrence in `from` decides), and a character of
/// `from` beyond the length of `to` is removed.
fn model_translate(text: &str, from: &str, to: &str) -> String {
    let to: Vec<char> = to.chars().collect();
    let mut index: HashMap<char, usize> = HashMap::new();
    for (i, c) in from.chars().enumerate() {
        index.entry(c).or_insert(i);
    }
    text.chars()
        .filter_map(|c| match index.get(&c) {
            Some(i) => to.get(*i).copied(),
            None => Some(c),
        })
        .collect()
}

/// The expression as PostgreSQL evaluates it: `translate`, then each
/// `replace` from the innermost out.
fn model_expression(text: &str, tables: &Tables) -> String {
    let translated = model_translate(text, &tables.from, &tables.to);
    tables.pairs.iter().fold(translated, |text, (from, to)| {
        // `replace` of an empty `from` changes nothing in PostgreSQL.
        assert!(!from.is_empty());
        text.replace(from, to)
    })
}

/// Inputs worth asking the real server too: every mapped character, every
/// pair in each spelling, every mapped character before each mark, and the
/// characters of the Basic Multilingual Plane (PostgreSQL has no NUL).
fn probe_inputs() -> Vec<String> {
    let tables = postgres_fold::tables();
    let marks = ["\u{3099}", "\u{309A}", "\u{FF9E}", "\u{FF9F}"];
    let mut inputs: Vec<String> = ('\u{1}'..='\u{FFFF}').map(String::from).collect();
    inputs.extend(["𠮷", "😀", "\u{10FFFF}"].map(String::from));
    for c in tables.from.chars().chain(tables.to.chars()) {
        for mark in marks {
            inputs.push(format!("{c}{mark}"));
            inputs.push(format!("x{c}{mark}{mark}y"));
        }
    }
    for (pair, composed) in &tables.pairs {
        inputs.push(pair.clone());
        inputs.push(format!("{pair}{pair}{composed}{pair}"));
    }
    for case in list(&fold_fixture(), "cases") {
        inputs.push(text(case, "input").to_string());
    }
    for case in list(&fold_fixture(), "matches") {
        inputs.push(text(case, "query").to_string());
        inputs.push(text(case, "value").to_string());
    }
    for (_, name, note, code, _) in fixture::rows() {
        inputs.extend([name, code]);
        inputs.extend(note);
    }
    inputs
}

#[test]
fn the_model_of_the_postgres_expression_folds_like_rust() {
    let tables = postgres_fold::tables();
    let mut reversed = tables.clone();
    reversed.pairs.reverse();
    // Any order of the `replace`s: the first half moved behind the second.
    let mut rotated = tables.clone();
    rotated.pairs.rotate_left(tables.pairs.len() / 2);
    for case in list(&fold_fixture(), "cases") {
        let folded = model_expression(text(case, "input"), &tables);
        assert_eq!(folded, text(case, "folded"), "{case}");
    }
    // A line per input, a block at a time (the model copies the text once
    // per `replace`): a line break keeps the inputs apart.
    for block in probe_inputs().chunks(4096) {
        let lines = block.join("\n");
        let folded = fold(&lines);
        for tables in [&tables, &reversed, &rotated] {
            assert!(
                model_expression(&lines, tables) == folded,
                "one of the lines from {:?}",
                block[0]
            );
        }
    }
    for case in list(&fold_fixture(), "matches") {
        let value = model_expression(text(case, "value"), &tables);
        let found = value.contains(&fold(text(case, "query")));
        assert_eq!(found, case["match"].as_bool().expect("match"), "{case}");
    }
}

// ---------------------------------------------------------------------------
// SQLite
// ---------------------------------------------------------------------------

#[cfg(feature = "sqlite")]
mod sqlite_tests {
    use super::*;
    use crate::sqlite::connect_memory;
    use serde_json::json;
    use sqlx::{QueryBuilder, Row, SqlitePool};

    fn contains(field: &str, value: Value) -> FilterState {
        FilterState {
            field: field.to_string(),
            op: FilterOp::Contains,
            value,
        }
    }

    async fn ids(
        pool: &SqlitePool,
        table: &str,
        columns: &ColumnMap,
        params: &ListParams,
    ) -> Vec<i64> {
        let mut builder = QueryBuilder::new(format!("SELECT id FROM {table}"));
        sqlite::apply_list_params(&mut builder, columns, params).expect("apply params");
        let ids: Vec<i64> = builder
            .build()
            .fetch_all(pool)
            .await
            .expect("query")
            .into_iter()
            .map(|r| r.get::<i64, _>(0))
            .collect();

        let mut count = QueryBuilder::new(format!("SELECT COUNT(*) FROM {table}"));
        sqlite::append_list_where(&mut count, columns, params).expect("count where");
        let total: i64 = count
            .build_query_scalar()
            .fetch_one(pool)
            .await
            .expect("count");
        assert_eq!(total as usize, ids.len(), "the count and the rows disagree");
        ids
    }

    async fn seeded() -> SqlitePool {
        let pool = connect_memory().await.expect("connect");
        sqlx::query(
            "CREATE TABLE things (id INTEGER PRIMARY KEY, name TEXT NOT NULL, \
             note_text TEXT, code TEXT NOT NULL, price INTEGER NOT NULL)",
        )
        .execute(&pool)
        .await
        .expect("create table");
        for (id, name, note, code, price) in fixture::rows() {
            sqlx::query(
                "INSERT INTO things (id, name, note_text, code, price) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(name)
            .bind(note)
            .bind(code)
            .bind(price)
            .execute(&pool)
            .await
            .expect("insert row");
        }
        pool
    }

    #[tokio::test]
    async fn folded_columns_match_the_shared_fixture() {
        let pool = seeded().await;
        let columns = fixture::columns();
        for (name, params, expected) in fixture::cases() {
            assert_eq!(
                ids(&pool, "things", &columns, &params).await,
                expected,
                "{name}"
            );
        }
    }

    /// One page of a folded search is a slice of the whole result, and the
    /// count is the whole result's.
    #[tokio::test]
    async fn a_page_of_a_folded_search_is_a_slice_of_all_of_it() {
        let pool = seeded().await;
        let columns = fixture::columns();
        let search = ListParams {
            search: Some("あぶら".to_string()),
            ..Default::default()
        };
        assert_eq!(ids(&pool, "things", &columns, &search).await, [1, 2, 3]);
        let mut paged = Vec::new();
        for offset in 0..4 {
            let params = ListParams {
                pagination: Some(Pagination { offset, limit: 1 }),
                ..search.clone()
            };
            let mut builder = QueryBuilder::new("SELECT id FROM things");
            sqlite::apply_list_params(&mut builder, &columns, &params).expect("apply params");
            let page: Vec<i64> = builder
                .build()
                .fetch_all(&pool)
                .await
                .expect("query")
                .into_iter()
                .map(|r| r.get::<i64, _>(0))
                .collect();
            paged.extend(page);
        }
        assert_eq!(paged, [1, 2, 3]);
    }

    #[test]
    fn the_sql_folds_only_what_it_should() {
        let params = ListParams {
            filters: vec![
                contains("name", json!("ｱﾌﾞﾗ")),
                FilterState {
                    field: "note".to_string(),
                    op: FilterOp::StartsWith,
                    value: json!("x' OR 1=1 --"),
                },
                FilterState {
                    field: "name".to_string(),
                    op: FilterOp::Eq,
                    value: json!("アブラ"),
                },
                contains("code", json!("a")),
            ],
            search: Some("Ｗ％".to_string()),
            sort: vec![SortState {
                field: "name".to_string(),
                direction: SortDirection::Asc,
            }],
            ..Default::default()
        };
        let mut builder = QueryBuilder::<sqlx::Sqlite>::new("SELECT id FROM things");
        sqlite::apply_list_params(&mut builder, &fixture::columns(), &params).expect("apply");
        assert_eq!(
            builder.sql().as_str(),
            "SELECT id FROM things WHERE \
             banto_fold(CAST(name AS TEXT)) LIKE ? ESCAPE '\\' AND \
             banto_fold(CAST(note_text AS TEXT)) LIKE ? ESCAPE '\\' AND \
             name = ? AND \
             LOWER(CAST(code AS TEXT)) LIKE LOWER(?) ESCAPE '\\' AND (\
             banto_fold(CAST(name AS TEXT)) LIKE ? ESCAPE '\\' OR \
             banto_fold(CAST(note_text AS TEXT)) LIKE ? ESCAPE '\\' OR \
             LOWER(CAST(code AS TEXT)) LIKE LOWER(?) ESCAPE '\\') \
             ORDER BY name ASC NULLS LAST, id ASC NULLS LAST"
        );
    }

    /// A number column may be a folded text column: it is read as its text.
    /// An empty operand matches every value that is not NULL, as it does in a
    /// plain text column.
    #[tokio::test]
    async fn numbers_nulls_and_an_empty_operand() {
        let pool = connect_memory().await.expect("connect");
        sqlx::query("CREATE TABLE nums (id INTEGER PRIMARY KEY, qty INTEGER, label TEXT)")
            .execute(&pool)
            .await
            .expect("create table");
        for (id, qty, label) in [
            (1, Some(2024), Some("ａ")),
            (2, Some(120), None),
            (3, None, Some("")),
            (4, Some(-5), Some("A_%")),
        ] {
            sqlx::query("INSERT INTO nums (id, qty, label) VALUES (?, ?, ?)")
                .bind(id)
                .bind(qty)
                .bind(label)
                .execute(&pool)
                .await
                .expect("insert row");
        }
        let folded = ColumnMap::new()
            .column("id", "id")
            .folded_text_column("qty", "qty")
            .folded_text_column("label", "label");
        let plain = ColumnMap::new()
            .column("id", "id")
            .text_column("qty", "qty")
            .text_column("label", "label");
        let filter = |field: &str, op: FilterOp, value: Value| ListParams {
            filters: vec![FilterState {
                field: field.to_string(),
                op,
                value,
            }],
            ..Default::default()
        };
        let search = |term: &str| ListParams {
            search: Some(term.to_string()),
            ..Default::default()
        };

        for (params, expected) in [
            (filter("qty", FilterOp::Contains, json!("２０")), vec![1, 2]),
            (filter("qty", FilterOp::Contains, json!(20)), vec![1, 2]),
            (filter("qty", FilterOp::StartsWith, json!("１２")), vec![2]),
            (filter("qty", FilterOp::StartsWith, json!("－")), vec![4]),
            (filter("qty", FilterOp::Eq, json!(120)), vec![2]),
            (filter("label", FilterOp::Contains, json!("Ａ")), vec![1, 4]),
            (filter("label", FilterOp::Contains, json!("＿％")), vec![4]),
            (filter("label", FilterOp::Contains, json!("%_")), vec![]),
            (filter("label", FilterOp::IsNull, Value::Null), vec![2]),
            (search("２０２"), vec![1]),
            (search("a"), vec![1, 4]),
        ] {
            assert_eq!(
                ids(&pool, "nums", &folded, &params).await,
                expected,
                "{params:?}"
            );
        }
        for field in ["qty", "label"] {
            for op in [FilterOp::Contains, FilterOp::StartsWith] {
                let params = filter(field, op, json!(""));
                let with_fold = ids(&pool, "nums", &folded, &params).await;
                assert_eq!(with_fold, ids(&pool, "nums", &plain, &params).await);
                assert_eq!(with_fold.len(), 3, "NULL is not matched: {field}");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// PostgreSQL
// ---------------------------------------------------------------------------

#[cfg(feature = "postgres")]
mod postgres_tests {
    use super::*;
    use serde_json::json;
    use sqlx::{PgPool, QueryBuilder, Row};

    /// The idiom of `list_query::postgres_tests`: without `BANTO_TEST_PG_URL`
    /// (a plain `cargo test`) the test returns early. CI's `storage-postgres`
    /// job sets it.
    async fn pool_or_skip() -> Option<PgPool> {
        let url = std::env::var("BANTO_TEST_PG_URL").ok()?;
        Some(
            crate::postgres::connect(&url)
                .await
                .expect("connect to BANTO_TEST_PG_URL should succeed"),
        )
    }

    /// The expression around the bind `$1`.
    fn expression_of_bind() -> String {
        let sql = postgres_fold::sql();
        format!("{}$1{}", sql.open, sql.close)
    }

    #[test]
    fn the_sql_folds_only_what_it_should() {
        let params = ListParams {
            filters: vec![
                FilterState {
                    field: "note".to_string(),
                    op: FilterOp::StartsWith,
                    value: json!("x' OR 1=1 --"),
                },
                FilterState {
                    field: "name".to_string(),
                    op: FilterOp::Eq,
                    value: json!("アブラ"),
                },
            ],
            search: Some("Ｗ％".to_string()),
            ..Default::default()
        };
        let mut builder = QueryBuilder::<sqlx::Postgres>::new("SELECT id FROM things");
        postgres::append_list_where(&mut builder, &fixture::columns(), &params).expect("where");
        let folded = |column: &str| {
            let sql = postgres_fold::sql();
            format!("{}{column}{} LIKE ", sql.open, sql.close)
        };
        let expected = format!(
            "SELECT id FROM things WHERE {note}$1 ESCAPE E'\\\\' AND name = $2 AND \
             ({name}$3 ESCAPE E'\\\\' OR {note}$4 ESCAPE E'\\\\' OR \
             LOWER(CAST(code AS TEXT)) LIKE LOWER($5) ESCAPE '\\')",
            name = folded("name"),
            note = folded("note_text"),
        );
        let sql = builder.sql().as_str().to_string();
        assert_eq!(sql, expected);
        assert!(sql.contains("translate(CAST(name AS TEXT) COLLATE \"C\", E'"));
        // The words of the request are bound, never written into the SQL.
        assert!(!sql.contains("OR 1=1"));
    }

    async fn ids(pool: &PgPool, table: &str, columns: &ColumnMap, params: &ListParams) -> Vec<i64> {
        let mut builder = QueryBuilder::new(format!("SELECT id FROM {table}"));
        postgres::apply_list_params(&mut builder, columns, params).expect("apply params");
        let ids: Vec<i64> = builder
            .build()
            .fetch_all(pool)
            .await
            .expect("query")
            .into_iter()
            .map(|r| r.get::<i64, _>(0))
            .collect();

        let mut count = QueryBuilder::new(format!("SELECT COUNT(*) FROM {table}"));
        postgres::append_list_where(&mut count, columns, params).expect("count where");
        let total: i64 = count
            .build_query_scalar()
            .fetch_one(pool)
            .await
            .expect("count");
        assert_eq!(total as usize, ids.len(), "the count and the rows disagree");
        ids
    }

    /// (Re)creates `table` (a literal of this module, never input) with the
    /// rows of the shared fixture.
    async fn seed(pool: &PgPool, table: &str) {
        // AssertSqlSafe: `table` is a hardcoded literal of the calling test.
        sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE IF EXISTS {table}")))
            .execute(pool)
            .await
            .expect("drop table");
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TABLE {table} (id BIGINT PRIMARY KEY, name TEXT NOT NULL, \
             note_text TEXT, code TEXT NOT NULL, price BIGINT NOT NULL)"
        )))
        .execute(pool)
        .await
        .expect("create table");
        for (id, name, note, code, price) in fixture::rows() {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO {table} (id, name, note_text, code, price) VALUES ($1, $2, $3, $4, $5)"
            )))
            .bind(id)
            .bind(name)
            .bind(note)
            .bind(code)
            .bind(price)
            .execute(pool)
            .await
            .expect("insert row");
        }
    }

    #[tokio::test]
    async fn folded_columns_match_the_shared_fixture() {
        let Some(pool) = pool_or_skip().await else {
            return;
        };
        let table = "lq_pg_fold_search";
        seed(&pool, table).await;
        let columns = fixture::columns();
        for (name, params, expected) in fixture::cases() {
            assert_eq!(
                ids(&pool, table, &columns, &params).await,
                expected,
                "{name}"
            );
        }
    }

    /// The expression gives what `banto_core::search_fold::fold` gives: the
    /// shared cases, every mapped character, the 31 pairs and the rest of
    /// [`probe_inputs`], asked in arrays.
    #[tokio::test]
    async fn the_expression_folds_like_rust() {
        let Some(pool) = pool_or_skip().await else {
            return;
        };
        let one = format!("SELECT {}", expression_of_bind());
        for case in list(&fold_fixture(), "cases") {
            let folded: String = sqlx::query_scalar(sqlx::AssertSqlSafe(one.clone()))
                .bind(text(case, "input"))
                .fetch_one(&pool)
                .await
                .unwrap_or_else(|err| panic!("{case}: {err}"));
            assert_eq!(folded, text(case, "folded"), "{case}");
        }

        let sql = postgres_fold::sql();
        let many = format!(
            "SELECT input, {}input{} FROM unnest($1::text[]) AS t(input)",
            sql.open, sql.close
        );
        let inputs = probe_inputs();
        let mut asked = 0;
        for chunk in inputs.chunks(8192) {
            let rows = sqlx::query(sqlx::AssertSqlSafe(many.clone()))
                .bind(chunk.to_vec())
                .fetch_all(&pool)
                .await
                .expect("fold an array");
            for row in rows {
                let input: String = row.get(0);
                let folded: String = row.get(1);
                assert_eq!(folded, fold(&input), "{input:?}");
                asked += 1;
            }
        }
        assert_eq!(asked, inputs.len());
    }

    /// The comparison the list query writes, on the shared `matches`.
    #[tokio::test]
    async fn the_expression_matches_like_rust() {
        let Some(pool) = pool_or_skip().await else {
            return;
        };
        let sql = format!("SELECT {} LIKE $2 ESCAPE E'\\\\'", expression_of_bind());
        for case in list(&fold_fixture(), "matches") {
            let pattern = format!("%{}%", escape_like(&fold(text(case, "query"))));
            let hit: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone()))
                .bind(text(case, "value"))
                .bind(&pattern)
                .fetch_one(&pool)
                .await
                .unwrap_or_else(|err| panic!("{case}: {err}"));
            assert_eq!(hit, case["match"].as_bool().expect("match"), "{case}");
        }
    }

    /// A column with a nondeterministic collation (here one that ignores case
    /// and accents) is folded and compared like any other: the expression sets
    /// its own collation. `code` is a plain text column and keeps the default
    /// collation, since its `LIKE` is not changed here.
    #[tokio::test]
    async fn a_nondeterministic_collation_of_the_column_does_not_matter() {
        let Some(pool) = pool_or_skip().await else {
            return;
        };
        let table = "lq_pg_fold_nondet";
        seed(&pool, table).await;
        for sql in [
            "CREATE COLLATION IF NOT EXISTS lq_pg_fold_ci \
             (provider = icu, locale = 'und-u-ks-level1', deterministic = false)",
            "ALTER TABLE lq_pg_fold_nondet \
             ALTER COLUMN name TYPE TEXT COLLATE lq_pg_fold_ci, \
             ALTER COLUMN note_text TYPE TEXT COLLATE lq_pg_fold_ci",
            "INSERT INTO lq_pg_fold_nondet (id, name, note_text, code, price) \
             VALUES (99, 'É', NULL, '-', 0)",
        ] {
            sqlx::query(sql).execute(&pool).await.expect(sql);
        }
        let columns = fixture::columns();
        let filter = |op: FilterOp, value: &str| ListParams {
            filters: vec![FilterState {
                field: "name".to_string(),
                op,
                value: json!(value),
            }],
            ..Default::default()
        };

        // The column really has that collation: `=` still follows it.
        let equal = ids(&pool, table, &columns, &filter(FilterOp::Eq, "é")).await;
        assert!(equal.contains(&99), "the collation is not in effect");
        // The folded comparisons do not.
        for op in [FilterOp::Contains, FilterOp::StartsWith] {
            let found = ids(&pool, table, &columns, &filter(op, "é")).await;
            assert!(!found.contains(&99), "{op:?}");
            let found = ids(&pool, table, &columns, &filter(op, "É")).await;
            assert!(found.contains(&99), "{op:?}");
        }

        sqlx::query("DELETE FROM lq_pg_fold_nondet WHERE id = 99")
            .execute(&pool)
            .await
            .expect("delete");
        // The other operators (`eq`, ...) follow the column's collation.
        let mut asked = 0;
        for (name, params, expected) in fixture::cases() {
            let folded_only = params
                .filters
                .iter()
                .all(|f| matches!(f.op, FilterOp::Contains | FilterOp::StartsWith));
            if folded_only {
                let found = ids(&pool, table, &columns, &params).await;
                assert_eq!(found, expected, "{name}");
                asked += 1;
            }
        }
        assert!(asked > 30, "the fixture lost its folded cases");
    }

    /// The constants read the same with `standard_conforming_strings` off
    /// and on: the fixture on one connection, in each setting.
    ///
    /// Only folded columns are asked. A plain text column writes
    /// `ESCAPE '\'`, which is not a complete constant with the setting off -
    /// as before #1357, and not changed here.
    #[tokio::test]
    async fn the_setting_of_standard_conforming_strings_does_not_matter() {
        let Some(pool) = pool_or_skip().await else {
            return;
        };
        let table = "lq_pg_fold_scs";
        seed(&pool, table).await;
        let columns = ColumnMap::new()
            .column("id", "id")
            .folded_text_column("name", "name")
            .folded_text_column("note", "note_text")
            .folded_text_column("code", "code")
            .column("price", "price");
        let mut cases: Vec<(String, ListParams)> = fixture::cases()
            .into_iter()
            .map(|(name, params, _)| (name, params))
            .collect();
        for term in ["'", "''", r"\'", r"C:\", "x' OR 1=1 --"] {
            let params = ListParams {
                search: Some(term.to_string()),
                ..Default::default()
            };
            cases.push((format!("search {term:?}"), params));
        }
        let mut conn = pool.acquire().await.expect("acquire");
        let mut answers: Vec<Vec<Vec<i64>>> = Vec::new();
        for setting in ["off", "on"] {
            // AssertSqlSafe: `setting` is one of the two literals above.
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "SET standard_conforming_strings = {setting}"
            )))
            .execute(&mut *conn)
            .await
            .expect("set");
            let mut answer = Vec::new();
            for (name, params) in &cases {
                let mut builder = QueryBuilder::new(format!("SELECT id FROM {table}"));
                postgres::apply_list_params(&mut builder, &columns, params).expect("apply");
                let ids: Vec<i64> = builder
                    .build()
                    .fetch_all(&mut *conn)
                    .await
                    .unwrap_or_else(|err| panic!("{name} ({setting}): {err}"))
                    .into_iter()
                    .map(|r| r.get::<i64, _>(0))
                    .collect();
                answer.push(ids);
            }
            answers.push(answer);
        }
        // The pool hands this connection out again: leave it as it was.
        sqlx::query("RESET standard_conforming_strings")
            .execute(&mut *conn)
            .await
            .expect("reset");
        assert_eq!(answers[0], answers[1]);
        let answer_of = |wanted: &str| {
            let at = cases.iter().position(|(name, _)| name == wanted);
            answers[0][at.unwrap_or_else(|| panic!("no case {wanted:?}"))].clone()
        };
        // With `code` folded too: `ｶﾞ` (row 6) and `パリ` (row 9) fold there.
        assert_eq!(answer_of("backslash is literal"), [6]);
        assert_eq!(
            answer_of("a full-width backslash is a literal backslash"),
            [6]
        );
        assert_eq!(answer_of(r#"search "C:\\""#), [6]);
        assert_eq!(answer_of(r#"search "x' OR 1=1 --""#), Vec::<i64>::new());
        assert_eq!(
            answer_of("the kana without the mark does not find the composed one"),
            Vec::<i64>::new()
        );
    }

    /// As `sqlite_tests::numbers_nulls_and_an_empty_operand`.
    #[tokio::test]
    async fn numbers_nulls_and_an_empty_operand() {
        let Some(pool) = pool_or_skip().await else {
            return;
        };
        sqlx::query("DROP TABLE IF EXISTS lq_pg_fold_nums")
            .execute(&pool)
            .await
            .expect("drop table");
        sqlx::query("CREATE TABLE lq_pg_fold_nums (id BIGINT PRIMARY KEY, qty BIGINT, label TEXT)")
            .execute(&pool)
            .await
            .expect("create table");
        for (id, qty, label) in [
            (1_i64, Some(2024_i64), Some("ａ")),
            (2, Some(120), None),
            (3, None, Some("")),
            (4, Some(-5), Some("A_%")),
        ] {
            sqlx::query("INSERT INTO lq_pg_fold_nums (id, qty, label) VALUES ($1, $2, $3)")
                .bind(id)
                .bind(qty)
                .bind(label)
                .execute(&pool)
                .await
                .expect("insert row");
        }
        let folded = ColumnMap::new()
            .column("id", "id")
            .folded_text_column("qty", "qty")
            .folded_text_column("label", "label");
        let plain = ColumnMap::new()
            .column("id", "id")
            .text_column("qty", "qty")
            .text_column("label", "label");
        let filter = |field: &str, op: FilterOp, value: Value| ListParams {
            filters: vec![FilterState {
                field: field.to_string(),
                op,
                value,
            }],
            ..Default::default()
        };
        let search = |term: &str| ListParams {
            search: Some(term.to_string()),
            ..Default::default()
        };
        let table = "lq_pg_fold_nums";

        for (params, expected) in [
            (filter("qty", FilterOp::Contains, json!("２０")), vec![1, 2]),
            (filter("qty", FilterOp::Contains, json!(20)), vec![1, 2]),
            (filter("qty", FilterOp::StartsWith, json!("１２")), vec![2]),
            (filter("qty", FilterOp::StartsWith, json!("－")), vec![4]),
            (filter("qty", FilterOp::Eq, json!(120)), vec![2]),
            (filter("label", FilterOp::Contains, json!("Ａ")), vec![1, 4]),
            (filter("label", FilterOp::Contains, json!("＿％")), vec![4]),
            (filter("label", FilterOp::Contains, json!("%_")), vec![]),
            (filter("label", FilterOp::IsNull, Value::Null), vec![2]),
            (search("２０２"), vec![1]),
            (search("a"), vec![1, 4]),
        ] {
            assert_eq!(
                ids(&pool, table, &folded, &params).await,
                expected,
                "{params:?}"
            );
        }
        for field in ["qty", "label"] {
            for op in [FilterOp::Contains, FilterOp::StartsWith] {
                let params = filter(field, op, json!(""));
                let with_fold = ids(&pool, table, &folded, &params).await;
                assert_eq!(with_fold, ids(&pool, table, &plain, &params).await);
                assert_eq!(with_fold.len(), 3, "NULL is not matched: {field}");
            }
        }
    }
}
