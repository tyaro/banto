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
