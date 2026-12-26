//! PostgreSQL connection helpers (spec §12.1). Contrasts with
//! [`crate::sqlite`] in two ways: the argument is a `postgres://` URL, not a
//! filesystem path (PostgreSQL is a network service, not a file), and the
//! database itself is pre-provisioned by a DBA/admin - unlike SQLite there is
//! no `create_if_missing`, connecting to a database that doesn't exist yet is
//! an error.
//!
//! `list_query`'s `Postgres` instantiation
//! (`impl_list_query!(postgres, sqlx::Postgres)`) already covers query
//! building; this module only adds the connection helper that was missing.

use std::str::FromStr;

use banto_core::BantoError;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;

use crate::error::storage_error;

/// Maximum number of pooled connections per [`connect`] call; use
/// [`connect_with_max_connections`] to choose another number.
///
/// PostgreSQL, unlike SQLite, is accessed over the network by a connection
/// pool rather than a single serialized writer, so concurrent callers share
/// up to this many live connections instead of contending on one file lock.
/// 5 is a conservative default sized for a single application instance
/// talking to a shared server (as opposed to sqlx's own default of 10).
const DEFAULT_MAX_CONNECTIONS: u32 = 5;

/// Connect to a PostgreSQL server at `url` (a `postgres://user:pass@host/db`
/// connection string), returning a pooled connection ready for concurrent
/// use.
///
/// Takes a `postgres://` URL, NOT a filesystem path: unlike SQLite,
/// PostgreSQL is a server the caller connects to over the network, so the
/// address/credentials/database name all live in the URL rather than in a
/// path on disk. Also unlike [`crate::sqlite::connect`], the target database
/// is expected to already exist - PostgreSQL databases are pre-created by an
/// admin, so there is no `create_if_missing` equivalent here; connecting to
/// a database that doesn't exist yet is a connection error.
pub async fn connect(url: &str) -> Result<PgPool, BantoError> {
    connect_with_max_connections(url, DEFAULT_MAX_CONNECTIONS).await
}

/// [`connect`] with the size of the pool chosen by the caller. Keep the sum
/// over every process below the server's own `max_connections`.
///
/// `0` is an error. The pool reserves room for `max_connections` entries up
/// front, so bound a value that comes from a setting before passing it here.
pub async fn connect_with_max_connections(
    url: &str,
    max_connections: u32,
) -> Result<PgPool, BantoError> {
    if max_connections == 0 {
        return Err(BantoError::Storage(
            "the connection pool needs at least 1 connection".to_string(),
        ));
    }
    let options = PgConnectOptions::from_str(url).map_err(storage_error)?;

    PgPoolOptions::new()
        .max_connections(max_connections)
        .connect_with(options)
        .await
        .map_err(storage_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Connection;
    use sqlx::{AssertSqlSafe, PgConnection, Row};
    use std::time::Duration;

    /// Integration test against a real PostgreSQL server. Skipped (not
    /// failed) when `BANTO_TEST_PG_URL` is unset so a plain `cargo test`
    /// with no PostgreSQL available still passes; CI's `storage-postgres`
    /// job sets the env var against a `postgres:16` service container.
    #[tokio::test]
    async fn connect_gives_a_usable_pool() {
        let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
            return;
        };

        let pool = connect(&url).await.expect("connect should succeed");
        let row = sqlx::query("SELECT 1 AS one")
            .fetch_one(&pool)
            .await
            .expect("query should succeed");
        let value: i32 = row.get("one");
        assert_eq!(value, 1);
        pool.close().await;
    }

    #[tokio::test]
    async fn max_connections_bounds_the_pool() -> Result<(), BantoError> {
        let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
            return Ok(());
        };
        let default = connect(&url).await?;
        assert_eq!(
            default.options().get_max_connections(),
            DEFAULT_MAX_CONNECTIONS
        );
        default.close().await;

        let pool = connect_with_max_connections(&url, 2).await?;
        assert_eq!(pool.options().get_max_connections(), 2);
        let first = pool.acquire().await.map_err(storage_error)?;
        let second = pool.acquire().await.map_err(storage_error)?;
        // Both are taken, so a third caller waits until one comes back.
        let waiting = tokio::time::timeout(Duration::from_millis(500), pool.acquire()).await;
        assert!(waiting.is_err(), "a third connection was handed out");
        drop(first);
        let third = tokio::time::timeout(Duration::from_secs(10), pool.acquire()).await;
        assert!(matches!(third, Ok(Ok(_))), "the freed connection is reused");
        drop((second, third));
        pool.close().await;
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_pool_is_refused() {
        // Refused before the URL is used, so no server is needed.
        let result = connect_with_max_connections("postgres://localhost/unused", 0).await;
        assert!(matches!(result, Err(BantoError::Storage(_))));
    }

    #[tokio::test]
    async fn suspended_login_prevents_pool_reconnect_after_sessions_end(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
            return Ok(());
        };
        let options =
            PgConnectOptions::from_str(&url).map_err(|_| "invalid test connection URL")?;
        let mut admin = PgConnection::connect_with(&options)
            .await
            .map_err(|err| format!("connect test administrator: {}", safe_sqlx_error(&err)))?;
        let (suffix, password): (String, String) = sqlx::query_as(
            "SELECT replace(gen_random_uuid()::text, '-', ''), gen_random_uuid()::text",
        )
        .fetch_one(&mut admin)
        .await
        .map_err(|err| format!("generate test credentials: {}", safe_sqlx_error(&err)))?;
        let name = format!("banto_pool_{suffix}");
        // Both values are generated by PostgreSQL and validated before interpolation.
        assert!(suffix.len() == 32 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(
            password.len() == 36
                && password
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        );
        sqlx::query(AssertSqlSafe(format!(
            "CREATE ROLE {name} LOGIN PASSWORD '{password}'"
        )))
        .execute(&mut admin)
        .await
        .map_err(|err| format!("create test role {name}: {}", safe_sqlx_error(&err)))?;
        let database = sqlx::query(AssertSqlSafe(format!(
            "CREATE DATABASE {name} OWNER {name}"
        )))
        .execute(&mut admin)
        .await;
        let check = if let Err(err) = &database {
            Err(format!(
                "create test database {name}: {}",
                safe_sqlx_error(err)
            ))
        } else {
            let writer = options
                .clone()
                .database(&name)
                .username(&name)
                .password(&password);
            let role = name.clone();
            tokio::spawn(
                async move { exercise_reconnect(options.database(&role), writer, role).await },
            )
            .await
            .map_err(|err| format!("reconnect test for {name}: {err}"))
            .and_then(|result| {
                result
                    .map_err(|err| format!("reconnect test for {name}: {}", safe_sqlx_error(&err)))
            })
        };
        // A failed assertion in the spawned test must not strand its database or role.
        let drop_database = if database.is_ok() {
            sqlx::query(AssertSqlSafe(format!("DROP DATABASE {name} WITH (FORCE)")))
                .execute(&mut admin)
                .await
                .map(|_| ())
        } else {
            Ok(())
        };
        let drop_role = sqlx::query(AssertSqlSafe(format!("DROP ROLE {name}")))
            .execute(&mut admin)
            .await;
        report_pool_test_result(&name, check, drop_database, drop_role.map(|_| ()))?;
        Ok(())
    }

    // Driver messages can include connection details or SQL. Report only safe diagnostics.
    fn safe_sqlx_error(err: &sqlx::Error) -> String {
        match err {
            sqlx::Error::Database(err) => match err.code() {
                Some(code) => format!("PostgreSQL SQLSTATE {code}"),
                None => "PostgreSQL rejected the operation".into(),
            },
            sqlx::Error::Io(err) => format!("I/O error ({:?})", err.kind()),
            sqlx::Error::PoolTimedOut => "timed out acquiring a pooled connection".into(),
            sqlx::Error::PoolClosed => "connection pool closed".into(),
            _ => "SQLx failed to complete the operation".into(),
        }
    }

    fn report_pool_test_result(
        name: &str,
        check: Result<(), String>,
        drop_database: Result<(), sqlx::Error>,
        drop_role: Result<(), sqlx::Error>,
    ) -> Result<(), String> {
        let mut failures: Vec<_> = check.err().into_iter().collect();
        if let Err(err) = drop_database {
            failures.push(format!(
                "drop test database {name}: {}",
                safe_sqlx_error(&err)
            ));
        }
        if let Err(err) = drop_role {
            failures.push(format!("drop test role {name}: {}", safe_sqlx_error(&err)));
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n"))
        }
    }

    #[test]
    fn pool_test_reports_body_and_both_cleanup_errors() {
        let failed_drop = || {
            Err(sqlx::Error::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "postgres://test:secret@localhost/test",
            )))
        };
        let report = report_pool_test_result(
            "banto_pool_test",
            Err("reconnect check failed".into()),
            failed_drop(),
            failed_drop(),
        )
        .expect_err("all failures must be reported");
        assert_eq!(
            report,
            "reconnect check failed\ndrop test database banto_pool_test: I/O error (PermissionDenied)\n\
             drop test role banto_pool_test: I/O error (PermissionDenied)"
        );
    }

    async fn exercise_reconnect(
        admin: PgConnectOptions,
        writer: PgConnectOptions,
        role: String,
    ) -> Result<(), sqlx::Error> {
        let mut admin = PgConnection::connect_with(&admin).await?;
        let pool = PgPoolOptions::new()
            .max_connections(DEFAULT_MAX_CONNECTIONS)
            .acquire_timeout(Duration::from_secs(2))
            .connect_with(writer.clone())
            .await?;
        sqlx::query("CREATE TABLE pool_probe (n integer PRIMARY KEY)")
            .execute(&pool)
            .await?;
        let count = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database()
            AND usename = $1 AND backend_type = 'client backend'";
        let original: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&pool)
            .await?;
        let terminated = terminate_test_sessions(&mut admin, &role).await?;
        assert!(terminated.contains(&original));
        let replacement: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&pool)
            .await?;
        assert!(!terminated.contains(&replacement));
        sqlx::query("INSERT INTO pool_probe VALUES (1)")
            .execute(&pool)
            .await?;

        sqlx::query(AssertSqlSafe(format!("ALTER ROLE {role} NOLOGIN")))
            .execute(&mut admin)
            .await?;
        // NOLOGIN affects authentication only. The existing pooled connection can still write.
        sqlx::query("INSERT INTO pool_probe VALUES (2)")
            .execute(&pool)
            .await?;
        terminate_test_sessions(&mut admin, &role).await?;
        assert_eq!(
            sqlx::query_scalar::<_, i64>(count)
                .bind(&role)
                .fetch_one(&mut admin)
                .await?,
            0
        );

        for _ in 0..2 {
            assert!(sqlx::query("INSERT INTO pool_probe VALUES (3)")
                .execute(&pool)
                .await
                .is_err());
        }
        assert_eq!(
            sqlx::query_scalar::<_, i64>(count)
                .bind(&role)
                .fetch_one(&mut admin)
                .await?,
            0
        );
        let Err(error) = PgConnection::connect_with(&writer).await else {
            panic!("NOLOGIN must reject authentication");
        };
        assert_eq!(
            error
                .as_database_error()
                .and_then(|error| error.code())
                .as_deref(),
            Some("28000")
        );
        assert_eq!(
            sqlx::query_scalar::<_, i32>("SELECT n FROM pool_probe ORDER BY n")
                .fetch_all(&mut admin)
                .await?,
            [1, 2]
        );

        sqlx::query(AssertSqlSafe(format!("ALTER ROLE {role} LOGIN")))
            .execute(&mut admin)
            .await?;
        sqlx::query("INSERT INTO pool_probe VALUES (3)")
            .execute(&pool)
            .await?;
        pool.close().await;
        Ok(())
    }

    async fn terminate_test_sessions(
        admin: &mut PgConnection,
        role: &str,
    ) -> Result<Vec<i32>, sqlx::Error> {
        let sessions: Vec<(i32, bool)> = sqlx::query_as(
            "SELECT pid, pg_terminate_backend(pid, 5000) FROM pg_stat_activity
            WHERE datname = current_database() AND usename = $1 AND backend_type = 'client backend'",
        )
        .bind(role)
        .fetch_all(admin)
        .await?;
        assert!(!sessions.is_empty());
        assert!(sessions.iter().all(|(_, stopped)| *stopped));
        Ok(sessions.into_iter().map(|(pid, _)| pid).collect())
    }
}
