//! Local PostgreSQL restore preflight (postgresql-operations-design §5).
//! This is a point-in-time observation, not permission to restore or a lock.
mod restore;
mod safeguard;
pub use safeguard::Safeguard;
mod space;
mod trial;
pub use restore::IsolatedRestore;
pub use trial::VerifiedTrial;

use sqlx::{
    postgres::{PgConnectOptions, PgSslMode},
    Connection, PgConnection,
};
use std::{path::Path, time::Duration};

type Result<T> = std::result::Result<T, &'static str>;

/// Explicit target, independent of the application's usual BANTO_DB.
/// The first implementation supports a local cluster with default storage only.
pub struct Target<'a> {
    pub database: &'a str,
    pub role: &'a str,
    pub port: u16,
    pub major: i32,
}

/// Identity of the local cluster and database whose privileges were checked.
#[derive(PartialEq, Eq)]
pub struct CheckedDatabase {
    port: u16,
    major: i32,
    started: i64,
    oid: i64,
}

pub struct Capacity {
    pub db_available: u64,
    pub attachment_available: Option<u64>,
    pub attachment_required: Option<u64>,
    pub shared_volume: bool,
}

impl Target<'_> {
    pub async fn inspect(&self, password: &str) -> Result<CheckedDatabase> {
        self.connect_checked(password, Probe::Inspect)
            .await
            .map(|(db, _)| db)
    }

    async fn connect_checked(
        &self,
        password: &str,
        mode: Probe,
    ) -> Result<(CheckedDatabase, PgConnection)> {
        if self.port == 0
            || self.major < 10
            || password.is_empty()
            || matches!(self.database, "postgres" | "template0" | "template1")
            || [self.database, self.role].iter().any(|v| {
                v.is_empty()
                    || v.len() > 63
                    || !v
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            })
        {
            return Err("専用の復元先 DB、ロール、ポート、パスワードを確認してください");
        }
        let options = PgConnectOptions::new_without_pgpass()
            .host("127.0.0.1")
            .port(self.port)
            .database(self.database)
            .username(self.role)
            .password(password)
            .ssl_mode(PgSslMode::Disable);
        if options.get_options().is_some() || options.get_socket().is_some() {
            return Err("復元先の検査では PGOPTIONS やソケットを指定できません");
        }
        tokio::time::timeout(Duration::from_secs(10), self.probe(options, mode))
            .await
            .map_err(|_| "復元先への接続または検査がタイムアウトしました")?
    }

    async fn probe(
        &self,
        options: PgConnectOptions,
        mode: Probe,
    ) -> Result<(CheckedDatabase, PgConnection)> {
        let mut conn = PgConnection::connect_with(&options).await.map_err(|_| {
            "復元先に接続できません。ポート、DB 名、認証情報と CONNECT 権限を確認してください"
        })?;
        const QUERY: &str = "復元先のシステム情報を取得できません";
        if mode != Probe::Inspect
            && !sqlx::query_scalar::<_, bool>(
                "SELECT pg_catalog.pg_try_advisory_lock(1650552436, 1)",
            )
            .fetch_one(&mut conn)
            .await
            .map_err(|_| QUERY)?
        {
            return Err("復元先をほかの処理が使用中です");
        }
        let mut tx = conn.begin().await.map_err(|_| QUERY)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|_| QUERY)?;
        sqlx::query("SET LOCAL search_path = pg_catalog")
            .execute(&mut *tx)
            .await
            .map_err(|_| QUERY)?;
        let (major, started, oid, writable, owner, safe_role, permissions, storage):
            (i32, i64, i64, bool, bool, bool, bool, bool) = sqlx::query_as(
            "SELECT current_setting('server_version_num')::int / 10000,
                    floor(extract(epoch FROM pg_postmaster_start_time()))::bigint,
                    d.oid::bigint,
                    NOT pg_is_in_recovery() AND current_setting('default_transaction_read_only') = 'off',
                    d.datdba = r.oid AND NOT d.datistemplate,
                    NOT (r.rolsuper OR r.rolcreatedb OR r.rolcreaterole OR r.rolreplication OR r.rolbypassrls)
                        AND NOT EXISTS (SELECT FROM pg_auth_members WHERE member = r.oid),
                    has_database_privilege(d.oid, 'CONNECT') AND has_database_privilege(d.oid, 'CREATE')
                        AND to_regnamespace('public') IS NOT NULL
                        AND has_schema_privilege(to_regnamespace('public'), 'USAGE')
                        AND has_schema_privilege(to_regnamespace('public'), 'CREATE')
                        AND has_language_privilege('plpgsql','USAGE'),
                    d.dattablespace = (SELECT oid FROM pg_tablespace WHERE spcname='pg_default')
                        AND current_setting('default_tablespace') IN ('','pg_default')
             FROM pg_database d, pg_roles r
             WHERE d.datname=current_database() AND d.datname=$1 AND r.rolname=current_user
               AND r.rolname=session_user AND r.rolname=$2 AND inet_server_port()=$3
               AND inet_server_addr()='127.0.0.1'::inet")
            .bind(self.database).bind(self.role).bind(i32::from(self.port))
            .fetch_one(&mut *tx).await.map_err(|_| QUERY)?;
        if major != self.major {
            return Err("復元先 PostgreSQL のメジャー版が一致しません");
        }
        if !writable {
            return Err("読み取り専用の復元先は使用できません");
        }
        if !owner || !safe_role {
            return Err(
                "ほかのロールに所属しない、管理権限のない専用の DB 所有者で接続してください",
            );
        }
        if !permissions {
            return Err("DB と public スキーマの権限および plpgsql の利用権限を確認してください");
        }
        if !storage {
            return Err("既定以外のテーブルスペースには対応していません");
        }
        // Check for user objects (FirstNormalObjectId = 16384). Count every
        // other connection: backend_type can be NULL for another role.
        // No probe DDL or sequence increments, even in a rolled-back transaction.
        let (used, defaults, active): (bool, bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT FROM pg_namespace WHERE nspname <> 'public'
                         AND nspname <> 'information_schema' AND nspname !~ '^pg_')
                OR EXISTS (SELECT FROM pg_class WHERE oid >= 16384)
                OR EXISTS (SELECT FROM pg_type WHERE oid >= 16384)
                OR EXISTS (SELECT FROM pg_proc WHERE oid >= 16384)
                OR EXISTS (SELECT FROM pg_extension WHERE extname <> 'plpgsql')
                OR EXISTS (SELECT FROM pg_largeobject_metadata)
                OR EXISTS (SELECT FROM pg_event_trigger)
                OR EXISTS (SELECT FROM pg_publication),
                EXISTS (SELECT FROM pg_default_acl),
                EXISTS (SELECT FROM pg_stat_activity WHERE datname=current_database()
                         AND pid<>pg_backend_pid())",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| QUERY)?;
        tx.rollback().await.map_err(|_| QUERY)?;
        if defaults {
            return Err("復元先に既定の権限設定があります。新しい空 DB を用意してください");
        }
        if used && mode != Probe::Candidate {
            return Err("復元先に既存のオブジェクトがあります。新しい空 DB を用意してください");
        }
        if active {
            return Err("復元先にほかの接続があります");
        }
        Ok((
            CheckedDatabase {
                port: self.port,
                major,
                started,
                oid,
            },
            conn,
        ))
    }
}

impl CheckedDatabase {
    /// Run as the local maintenance operator, not as the server login.
    pub fn check_space(
        &self,
        data_dir: &Path,
        db_budget: u64,
        attachments: Option<(&Path, &[u64])>,
        backup_root: &Path,
    ) -> Result<Capacity> {
        space::inspect(self, data_dir, db_budget, attachments, backup_root)
    }
}

#[derive(PartialEq)]
enum Probe {
    Inspect,
    Restore,
    Candidate,
}
