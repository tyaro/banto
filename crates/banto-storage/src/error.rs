//! Maps `sqlx::Error` onto `banto_core::BantoError` so the service layer
//! (app domain crates, Tauri commands, REST handlers) only ever has to deal
//! with the one unified error type crossing the Tauri/REST boundary
//! (spec §10).

use banto_core::BantoError;

/// Map a generic `sqlx::Error` to `BantoError::Storage`.
///
/// Use [`not_found`] instead when the error is a `sqlx::Error::RowNotFound`
/// for a specific resource/id, so the caller gets a proper
/// `BantoError::NotFound` (with resource/id context) instead of an opaque
/// storage error.
///
/// The text is for the server's record and a CLI's output, never for a
/// response: `banto_core::ErrorBody` replaces it with a fixed sentence and a
/// correlation id (Issue #1328). What it keeps and leaves out is decided in
/// [`describe`].
pub fn storage_error(err: sqlx::Error) -> BantoError {
    BantoError::Storage(describe(&err))
}

/// The text of a `sqlx::Error` that may be written down (Issue #1328).
///
/// - A database error keeps its code (SQLSTATE, or SQLite's extended result
///   code) and its message, which names tables, columns and constraints.
///   PostgreSQL's `detail` (it quotes the row) is never included - sqlx's
///   `Display` does not print it, and this does not either.
/// - A PostgreSQL data exception (SQLSTATE class 22: a failed cast, a value
///   out of range, ...) quotes the offending value in the message itself, so
///   only the code is kept.
/// - A decode error's source can quote the value it could not read, so only
///   the column is kept.
/// - Everything else (pool, I/O, TLS, protocol, configuration) is sqlx's own
///   text. The record writer strips URL credentials from whatever arrives.
fn describe(err: &sqlx::Error) -> String {
    match err {
        sqlx::Error::Database(db) => {
            let code = db.code();
            let code = code.as_deref();
            match code {
                Some(code) if is_postgres_data_exception(code) => format!(
                    "error returned from database: (message withheld: a data exception can quote a value) (code {code})"
                ),
                Some(code) => {
                    format!("error returned from database: {} (code {code})", db.message())
                }
                None => format!("error returned from database: {}", db.message()),
            }
        }
        sqlx::Error::ColumnDecode { index, .. } => {
            format!("error occurred while decoding column {index} (source withheld: it can quote a value)")
        }
        sqlx::Error::Decode(_) => {
            "error occurred while decoding (source withheld: it can quote a value)".to_string()
        }
        other => other.to_string(),
    }
}

/// SQLSTATE class 22. A SQLite code is a number of at most four digits, so
/// the length tells the two apart.
fn is_postgres_data_exception(code: &str) -> bool {
    code.len() == 5 && code.starts_with("22")
}

/// Did the database refuse a write because the row would repeat a value that
/// must be unique - a `UNIQUE` constraint or index, or the primary key?
///
/// For a caller that turns this one failure into its own refusal (e.g.
/// restoring a deleted row whose id or unique value has been taken since:
/// HTTP 409, docs/design/trash-design.md §4.3). SQLite: the extended result
/// codes `SQLITE_CONSTRAINT_UNIQUE` (2067) and `SQLITE_CONSTRAINT_PRIMARYKEY`
/// (1555); PostgreSQL: SQLSTATE `23505` (a primary key is a unique index
/// there). Every other constraint (`NOT NULL`, `CHECK`, a foreign key) and
/// every non-database error is `false`.
///
/// It answers yes or no and nothing else, so no value of the row can leave
/// through it. The caller writes its own sentence - never the database's
/// (PostgreSQL's `detail` quotes the value) - and [`storage_error`] is
/// unchanged for everything it does not handle.
pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.is_unique_violation())
}

/// Map a `sqlx::Error` that occurred while looking up a specific
/// `resource`/`id` pair. `sqlx::Error::RowNotFound` becomes
/// `BantoError::NotFound { resource, id }`; anything else becomes
/// `BantoError::Storage`.
pub fn not_found(
    err: sqlx::Error,
    resource: impl Into<String>,
    id: impl Into<String>,
) -> BantoError {
    match err {
        sqlx::Error::RowNotFound => BantoError::NotFound {
            resource: resource.into(),
            id: id.into(),
        },
        other => storage_error(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_not_found_maps_to_banto_not_found_with_context() {
        let err = not_found(sqlx::Error::RowNotFound, "items", "42");
        match err {
            BantoError::NotFound { resource, id } => {
                assert_eq!(resource, "items");
                assert_eq!(id, "42");
            }
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn other_sqlx_errors_map_to_storage() {
        let err = storage_error(sqlx::Error::PoolClosed);
        match err {
            BantoError::Storage(message) => assert!(!message.is_empty()),
            other => panic!("expected Storage, got {other:?}"),
        }
    }

    /// The record keeps what an operator needs: the constraint's table and
    /// column (SQLite's message) and the extended result code.
    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn a_sqlite_constraint_error_keeps_its_names_and_code() {
        let pool = crate::sqlite::connect_memory().await.unwrap();
        sqlx::query("CREATE TABLE t (name TEXT NOT NULL UNIQUE)")
            .execute(&pool)
            .await
            .unwrap();
        let insert = "INSERT INTO t (name) VALUES (?)";
        sqlx::query(insert)
            .bind("secret-row-value")
            .execute(&pool)
            .await
            .unwrap();
        let err = sqlx::query(insert)
            .bind("secret-row-value")
            .execute(&pool)
            .await
            .unwrap_err();
        let BantoError::Storage(message) = storage_error(err) else {
            panic!("expected Storage");
        };
        assert_eq!(
            message,
            "error returned from database: UNIQUE constraint failed: t.name (code 2067)"
        );
    }

    /// Both ways SQLite reports a repeated value - a `UNIQUE` column (2067)
    /// and the primary key (1555) - and nothing else.
    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn sqlite_unique_and_primary_key_violations_are_told_apart() {
        let pool = crate::sqlite::connect_memory().await.unwrap();
        sqlx::query("CREATE TABLE parents (id INTEGER PRIMARY KEY)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE t (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, \
             qty INTEGER CHECK (qty >= 0), parent INTEGER REFERENCES parents(id))",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("CREATE TABLE pairs (a TEXT NOT NULL, b TEXT NOT NULL, PRIMARY KEY (a, b))")
            .execute(&pool)
            .await
            .unwrap();
        for setup in [
            "INSERT INTO t (id, name) VALUES (1, 'taken')",
            "INSERT INTO pairs (a, b) VALUES ('x', 'y')",
        ] {
            sqlx::query(setup).execute(&pool).await.unwrap();
        }

        for (sql, expected) in [
            ("INSERT INTO t (id, name) VALUES (2, 'taken')", true),
            ("INSERT INTO t (id, name) VALUES (1, 'free')", true),
            ("INSERT INTO pairs (a, b) VALUES ('x', 'y')", true),
            ("INSERT INTO t (id, name) VALUES (3, NULL)", false),
            (
                "INSERT INTO t (id, name, qty) VALUES (3, 'free', -1)",
                false,
            ),
            (
                "INSERT INTO t (id, name, parent) VALUES (3, 'free', 99)",
                false,
            ),
            ("INSERT INTO missing_table (id) VALUES (1)", false),
        ] {
            let err = sqlx::query(sql).execute(&pool).await.unwrap_err();
            assert_eq!(is_unique_violation(&err), expected, "{sql}: {err}");
        }
        assert!(!is_unique_violation(&sqlx::Error::RowNotFound));
        assert!(!is_unique_violation(&sqlx::Error::PoolClosed));
    }

    /// PostgreSQL twin (SQLSTATE 23505 for a unique index and for the primary
    /// key of an identity column given an explicit id). Skipped without
    /// `BANTO_TEST_PG_URL`. A temporary table on one connection: nothing is
    /// left behind.
    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn postgres_unique_and_primary_key_violations_are_told_apart() {
        let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
            return;
        };
        let pool = crate::postgres::connect(&url).await.unwrap();
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query(
            "CREATE TEMP TABLE unique_probe (id BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, \
             name TEXT NOT NULL UNIQUE, qty BIGINT CHECK (qty >= 0))",
        )
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query("INSERT INTO unique_probe (id, name) VALUES (1, 'taken')")
            .execute(&mut *conn)
            .await
            .unwrap();

        for (sql, expected) in [
            (
                "INSERT INTO unique_probe (id, name) VALUES (2, 'taken')",
                true,
            ),
            (
                "INSERT INTO unique_probe (id, name) VALUES (1, 'free')",
                true,
            ),
            (
                "INSERT INTO unique_probe (id, name) VALUES (3, NULL)",
                false,
            ),
            (
                "INSERT INTO unique_probe (id, name, qty) VALUES (3, 'free', -1)",
                false,
            ),
            ("INSERT INTO unique_probe_missing (id) VALUES (1)", false),
        ] {
            let err = sqlx::query(sql).execute(&mut *conn).await.unwrap_err();
            assert_eq!(is_unique_violation(&err), expected, "{sql}");
        }
        // `storage_error` still writes the constraint's name and the code,
        // and never the row's value (sqlx does not print `detail`).
        let err = sqlx::query("INSERT INTO unique_probe (id, name) VALUES (2, 'taken')")
            .execute(&mut *conn)
            .await
            .unwrap_err();
        let BantoError::Storage(message) = storage_error(err) else {
            panic!("expected Storage");
        };
        assert!(message.contains("(code 23505)"), "{message}");
        assert!(!message.contains("taken"), "{message}");
        drop(conn);
        pool.close().await;
    }

    #[test]
    fn postgres_data_exceptions_are_told_from_sqlite_codes() {
        assert!(is_postgres_data_exception("22P02"));
        assert!(is_postgres_data_exception("22001"));
        assert!(!is_postgres_data_exception("23505"));
        // SQLite: SQLITE_NOLFS (22), SQLITE_CONSTRAINT_UNIQUE (2067).
        assert!(!is_postgres_data_exception("22"));
        assert!(!is_postgres_data_exception("2067"));
    }

    #[test]
    fn a_decode_error_keeps_the_column_and_not_the_source() {
        let err = sqlx::Error::ColumnDecode {
            index: "\"price\"".to_string(),
            source: "invalid digit found in string: \"12a\"".into(),
        };
        let BantoError::Storage(message) = storage_error(err) else {
            panic!("expected Storage");
        };
        assert!(message.contains("\"price\""), "{message}");
        assert!(!message.contains("12a"), "{message}");

        let BantoError::Storage(message) =
            storage_error(sqlx::Error::Decode("secret-value".into()))
        else {
            panic!("expected Storage");
        };
        assert!(!message.contains("secret-value"), "{message}");
    }

    #[test]
    fn non_row_not_found_via_not_found_helper_maps_to_storage() {
        let err = not_found(sqlx::Error::PoolClosed, "items", "1");
        assert!(matches!(err, BantoError::Storage(_)));
    }
}
