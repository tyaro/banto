// Keep the CI test target when scaffold removes the attachment-specific tests.

//! Issue #208: attachment storage on PostgreSQL is per database and does not
//! depend on the connection credentials.
//!
//! Before #208, `banto-serve` derived the attachments directory from the
//! `BANTO_DB` URL as if it were a file path, so two databases on one server
//! shared a directory (the second database's attachment `1` overwrote the
//! first's) and changing the password moved the directory. These tests drive
//! the same `banto_attachments::base_dir_for_target` call `banto-serve` makes,
//! against real databases.
//!
//! Gated like `pg_smoke.rs`: compiled only with feature `postgres`, and a
//! no-op unless `BANTO_TEST_PG_URL` is set. That URL is used as an
//! administrative connection: each test creates its own databases (and role)
//! with a per-process suffix and drops them again at the end, so it needs
//! `CREATEDB`/`CREATEROLE` (the CI service container's `postgres` superuser
//! has both). It never touches the database named in the URL.
#![cfg(feature = "postgres")]

use std::path::Path;
use std::str::FromStr;

use admin_template_core::attachment_check::check_attachments;
use admin_template_core::db::init_db_from_target;
use banto_attachments::{base_dir_for_target, AttachmentsService, NewAttachment};
use sqlx::postgres::{PgConnectOptions, PgPool};
use sqlx::ConnectOptions;

fn admin_url() -> Option<String> {
    match std::env::var("BANTO_TEST_PG_URL") {
        Ok(url) => Some(url),
        Err(_) => {
            eprintln!("pg_attachments: BANTO_TEST_PG_URL unset - skipping (no PostgreSQL server)");
            None
        }
    }
}

/// `admin_url` with the database (and optionally user/password) swapped.
fn url_for(admin_url: &str, database: &str, credentials: Option<(&str, &str)>) -> String {
    let mut options = PgConnectOptions::from_str(admin_url)
        .expect("BANTO_TEST_PG_URL parses")
        .database(database);
    if let Some((user, password)) = credentials {
        options = options.username(user).password(password);
    }
    options.to_url_lossy().to_string()
}

async fn admin_pool(admin_url: &str) -> PgPool {
    PgPool::connect(admin_url)
        .await
        .expect("connect with BANTO_TEST_PG_URL")
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .unwrap_or_else(|err| panic!("{sql}: {err}"));
}

/// Drops every database and role whose name starts with `prefix` - run
/// before each test (sweeping leftovers of a run that panicked before its own
/// cleanup, whatever its process id was) and after it. Each test has its own
/// prefix, so the two tests in this file never sweep each other.
async fn cleanup(pool: &PgPool, prefix: &str) {
    let pattern = format!("{prefix}%");
    let databases: Vec<String> =
        sqlx::query_scalar("SELECT datname FROM pg_database WHERE datname LIKE $1")
            .bind(&pattern)
            .fetch_all(pool)
            .await
            .expect("list test databases");
    for db in databases {
        exec(
            pool,
            &format!("DROP DATABASE IF EXISTS \"{db}\" WITH (FORCE)"),
        )
        .await;
    }
    let roles: Vec<String> =
        sqlx::query_scalar("SELECT rolname FROM pg_roles WHERE rolname LIKE $1")
            .bind(&pattern)
            .fetch_all(pool)
            .await
            .expect("list test roles");
    for role in roles {
        exec(pool, &format!("DROP ROLE IF EXISTS \"{role}\"")).await;
    }
}

fn attachment(bytes: &[u8]) -> NewAttachment {
    NewAttachment {
        resource: "items".to_string(),
        resource_id: "1".to_string(),
        file_name: "body.bin".to_string(),
        created_by: None,
        bytes: bytes.to_vec(),
    }
}

/// What `banto-serve` does: `BANTO_DB` + `BANTO_ATTACHMENTS_DIR` -> service.
async fn open(url: &str, root: &Path) -> (banto_storage::Db, AttachmentsService) {
    let db = init_db_from_target(url)
        .await
        .expect("migrations-postgres on the test database");
    let dir = base_dir_for_target(url, true, Some(root)).expect("base dir");
    (db.clone(), AttachmentsService::new(db, dir))
}

async fn close(db: banto_storage::Db) {
    if let banto_storage::Db::Postgres(pool) = db {
        pool.close().await;
    }
}

#[tokio::test]
async fn two_databases_on_one_server_keep_their_attachments_apart() {
    let Some(admin) = admin_url() else { return };
    let pool = admin_pool(&admin).await;
    let suffix = std::process::id();
    let prefix = "banto208_sep_";
    let (name_a, name_b) = (format!("{prefix}a_{suffix}"), format!("{prefix}b_{suffix}"));
    cleanup(&pool, prefix).await;
    exec(&pool, &format!("CREATE DATABASE \"{name_a}\"")).await;
    exec(&pool, &format!("CREATE DATABASE \"{name_b}\"")).await;

    let root = tempfile::tempdir().expect("tempdir");
    let (db_a, a) = open(&url_for(&admin, &name_a, None), root.path()).await;
    let (db_b, b) = open(&url_for(&admin, &name_b, None), root.path()).await;

    // Both databases hand out id 1 first - the collision the issue describes.
    let in_a = a.upload(attachment(b"database A")).await.expect("upload A");
    let in_b = b.upload(attachment(b"database B")).await.expect("upload B");
    assert_eq!(in_a.id, in_b.id, "precondition: the ids collide");

    assert_eq!(a.read_body(in_a.id).await.unwrap().1, b"database A");
    assert_eq!(b.read_body(in_b.id).await.unwrap().1, b"database B");

    // Deleting in B leaves A's body alone.
    b.delete(in_b.id).await.expect("delete B");
    assert_eq!(a.read_body(in_a.id).await.unwrap().1, b"database A");

    close(db_a).await;
    close(db_b).await;
    cleanup(&pool, prefix).await;
    pool.close().await;
}

#[tokio::test]
async fn changing_the_password_keeps_the_existing_attachments_reachable() {
    let Some(admin) = admin_url() else { return };
    let pool = admin_pool(&admin).await;
    let suffix = std::process::id();
    let prefix = "banto208_pw_";
    let name = format!("{prefix}db_{suffix}");
    let role = format!("{prefix}role_{suffix}");
    cleanup(&pool, prefix).await;
    exec(
        &pool,
        &format!("CREATE ROLE \"{role}\" LOGIN PASSWORD 'first-password'"),
    )
    .await;
    exec(
        &pool,
        &format!("CREATE DATABASE \"{name}\" OWNER \"{role}\""),
    )
    .await;

    let root = tempfile::tempdir().expect("tempdir");
    let before_url = url_for(&admin, &name, Some((&role, "first-password")));
    let (db, service) = open(&before_url, root.path()).await;
    let stored = service
        .upload(attachment(b"kept across the rotation"))
        .await
        .expect("upload with the first password");
    close(db).await;

    exec(
        &pool,
        &format!("ALTER ROLE \"{role}\" PASSWORD 'second-password'"),
    )
    .await;

    // Reconnect with the new password (and, for good measure, as a different
    // user entirely): same database, same directory, same file.
    let after_url = url_for(&admin, &name, Some((&role, "second-password")));
    let (db, service) = open(&after_url, root.path()).await;
    assert_eq!(
        service
            .read_body(stored.id)
            .await
            .expect("read after rotation")
            .1,
        b"kept across the rotation"
    );
    close(db).await;
    let (db, service) = open(&url_for(&admin, &name, None), root.path()).await;
    assert_eq!(
        service.read_body(stored.id).await.expect("read as admin").1,
        b"kept across the rotation"
    );
    close(db).await;

    // No credential made it into the directory layout.
    for entry in walk(root.path()) {
        let text = entry.to_string_lossy();
        assert!(
            !text.contains("password") && !text.contains("role_"),
            "credential in path: {text}"
        );
    }

    cleanup(&pool, prefix).await;
    pool.close().await;
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        }
        out.push(path);
    }
    out
}

/// Requires a disposable local postgres instance, matching client binaries
/// and a password file supplied by the test runner. Never restore over a DB.
#[tokio::test]
async fn pg_backup_round_trip() {
    use banto_admin_services::backup::postgres::PostgresBackup;
    use std::{
        env, fs,
        process::Command,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    let Some(bin) = env::var_os("BANTO_TEST_PG_BIN") else {
        return;
    };
    let passfile = env::var_os("BANTO_TEST_PG_PASSFILE").expect("test password file");
    let admin = admin_url().expect("test admin URL");
    let opts = PgConnectOptions::from_str(&admin).unwrap();
    assert_eq!(opts.get_host(), "127.0.0.1");
    let admin_pool = admin_pool(&admin).await;
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let src = format!("backup_src_{run}");
    let dst = format!("backup_dst_{run}");
    for name in [&src, &dst] {
        exec(&admin_pool, &format!("CREATE DATABASE {name}")).await;
    }
    let root = tempfile::tempdir().unwrap();
    let url = url_for(&admin, &src, None);
    let (database, svc) = open(&url, root.path()).await;
    let banto_storage::Db::Postgres(pool) = &database else {
        panic!()
    };
    let dir = base_dir_for_target(&url, true, Some(root.path())).unwrap();
    assert!(!dir.exists(), "no upload yet");
    let account_uid = restore_smoke::prepare(&database).await;
    let destination = root.path().join("sets");
    fs::create_dir(&destination).unwrap();
    let mut backup = PostgresBackup {
        pool: pool.clone(),
        bin_dir: bin.into(),
        passfile: passfile.into(),
        attachments: Some(dir.clone()),
        destination: destination.clone(),
        database_id: "1e3b7be1-283a-4a51-8c55-c2df0e0b50d1".parse().unwrap(),
        app_id: env!("CARGO_PKG_NAME").into(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        max_bytes: 16 * 1024 * 1024,
        timeout: Duration::from_secs(30),
    };
    let mut guard = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(1650552436,1)")
        .execute(&mut *guard)
        .await
        .unwrap();
    assert!(backup.create().await.is_err());
    guard.rollback().await.unwrap();
    let empty = backup.create().await.unwrap();
    assert_eq!(empty.attachment_count, Some(0));
    backup.attachments = None;
    let disabled = backup.create().await.unwrap();
    assert_eq!(disabled.attachment_count, None);
    let migrations = admin_template_core::db::MIGRATION_SET.postgres_history();
    let check = banto_admin_services::backup::postgres::RestoreCheck {
        destination: &destination,
        database_id: backup.database_id,
        app_id: env!("CARGO_PKG_NAME"),
        app_version: env!("CARGO_PKG_VERSION"),
        postgres_major: sqlx::query_scalar(
            "SELECT current_setting('server_version_num')::int/10000",
        )
        .fetch_one(pool)
        .await
        .unwrap(),
        migrations: &migrations,
        max_bytes: backup.max_bytes,
    };
    let empty_files = check.open_restore(empty.id).await.unwrap().3;
    let disabled_files = check.open_restore(disabled.id).await.unwrap().3;
    let empty_root = tempfile::tempdir().unwrap();
    let empty_dir = empty_root.path().join("empty");
    {
        let mut conn = pool.acquire().await.unwrap();
        disabled_files.restore(&mut conn, None).await.unwrap();
        assert!(!empty_dir.exists());
        empty_files
            .restore(&mut conn, Some(&empty_dir))
            .await
            .unwrap();
        assert_eq!(fs::read_dir(&empty_dir).unwrap().count(), 0);
        assert!(empty_files
            .restore(&mut conn, Some(&empty_dir))
            .await
            .is_err());
    }
    let body = b"backup test";
    let id = svc.upload(attachment(body)).await.unwrap().id;
    assert!(disabled_files
        .restore(&mut pool.acquire().await.unwrap(), None)
        .await
        .is_err());
    assert!(backup.create().await.is_err());
    backup.attachments = Some(root.path().join("missing"));
    assert!(backup.create().await.is_err());
    backup.attachments = Some(destination.clone());
    assert!(backup.create().await.is_err());
    backup.attachments = Some(dir.clone());
    sqlx::query("UPDATE attachments SET has_thumbnail=true WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    let thumbnail = format!("{id}.thumb.jpg");
    assert!(backup.create().await.is_err());
    fs::write(dir.join(&thumbnail), b"test-thumbnail").unwrap();
    fs::write(dir.join(id.to_string()), b"backup Test").unwrap();
    assert!(backup.create().await.is_err());
    fs::write(dir.join(id.to_string()), body).unwrap();
    for name in [id.to_string(), thumbnail.clone()] {
        let path = dir.join(name);
        let link = root.path().join("outside");
        fs::hard_link(&path, &link).unwrap();
        assert!(backup.create().await.is_err());
        fs::remove_file(link).unwrap();
    }
    let limit = backup.max_bytes;
    backup.max_bytes = 1;
    assert!(backup.create().await.is_err());
    backup.max_bytes = limit;
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 2);
    backup.pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    // The migration query runs after snapshot export, before pg_dump.
    // Hold it here until a concurrent file removal or insert has finished.
    let mut completed = None;
    for remove in [true, false] {
        let mut fence = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE public._sqlx_migrations IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *fence)
            .await
            .unwrap();
        let change = async {
            tokio::time::timeout(Duration::from_secs(10),async{
                loop {
                    let blocked:bool=sqlx::query_scalar(
                        "SELECT EXISTS(SELECT FROM pg_locks WHERE relation='public._sqlx_migrations'::regclass
                            AND NOT granted AND pg_backend_pid()=ANY(pg_blocking_pids(pid)))"
                    ).fetch_one(&mut *fence).await.unwrap();
                    if blocked {break}
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                sqlx::query("SELECT 1").execute(&backup.pool).await.unwrap();
            }).await.expect("snapshot barrier and ordinary read with one pool slot");
            if remove {
                fs::remove_file(dir.join(id.to_string())).unwrap();
            } else {
                svc.upload(attachment(b"after snapshot")).await.unwrap();
            }
            fence.rollback().await.unwrap();
        };
        let (result, ()) = tokio::join!(backup.create(), change);
        if remove {
            assert!(result.is_err());
            assert_eq!(fs::read_dir(&destination).unwrap().count(), 2);
            fs::write(dir.join(id.to_string()), body).unwrap();
        } else {
            completed = Some(result.unwrap());
        }
    }
    backup.pool.close().await;
    let saved = completed.unwrap();
    assert_eq!(saved.attachment_count, Some(1));
    exec(
        pool,
        "UPDATE items SET name='changed after backup' WHERE id=1",
    )
    .await;
    // The source has an extra row committed after the dump snapshot.
    let snapshot = check.open_restore(saved.id).await.unwrap().3;
    let extra = tempfile::tempdir().unwrap();
    assert!(snapshot
        .restore(
            &mut pool.acquire().await.unwrap(),
            Some(&extra.path().join("unexpected"))
        )
        .await
        .is_err());
    assert_eq!(fs::read_dir(extra.path()).unwrap().count(), 0);
    let set = destination.join(saved.id.to_string());
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(set.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["files"].as_array().unwrap().len(), 3);
    assert_eq!(manifest["attachment_count"], 1);
    let major = (manifest["server_version"].as_i64().unwrap() / 10000).to_string();
    let verify = |version: &str| {
        Command::new(env!("CARGO_BIN_EXE_banto-serve"))
            .env("BANTO_DB", "postgres://invalid")
            .env("BANTO_PG_BACKUP_DIR", &destination)
            .env("BANTO_PG_BACKUP_ID", backup.database_id.to_string())
            .args(["verify-pg-backup", &saved.id.to_string(), version])
            .output()
            .unwrap()
    };
    let checked = verify(&major);
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert_eq!(verify("999").status.code(), Some(1));
    check_restore_target(
        &admin_pool,
        &admin,
        &backup,
        &saved.id.to_string(),
        major.parse().unwrap(),
        root.path(),
        &account_uid,
    )
    .await;
    let thumb = set.join("attachments").join(&thumbnail);
    let original = fs::read(&thumb).unwrap();
    fs::write(&thumb, vec![0; original.len()]).unwrap();
    assert_eq!(verify(&major).status.code(), Some(1));
    fs::write(&thumb, original).unwrap();
    svc.delete(id).await.unwrap();
    restore_test_dump(
        &backup,
        &opts,
        &dst,
        &set.join(format!("{}.dump", saved.id)),
    );
    let restored_url = url_for(&admin, &dst, None);
    let restored_dir = base_dir_for_target(&restored_url, true, Some(root.path())).unwrap();
    fs::create_dir_all(&restored_dir).unwrap();
    for name in [id.to_string(), thumbnail] {
        fs::copy(set.join("attachments").join(&name), restored_dir.join(name)).unwrap();
    }
    let (restored, other) = open(&restored_url, root.path()).await;
    assert_eq!(other.list_for_record("items", "1").await.unwrap().len(), 1);
    assert_eq!(other.read_body(id).await.unwrap().1, body);
    assert_eq!(other.read_thumbnail(id).await.unwrap(), b"test-thumbnail");
    assert!(other.upload(attachment(b"next")).await.unwrap().id > id);
    check_backup_jobs(&database, backup).await;
    server_survives_missing_backup_directory(&url, root.path());
    close(restored).await;
    close(database).await;
    for name in [&src, &dst] {
        exec(&admin_pool, &format!("DROP DATABASE {name}")).await;
    }
    admin_pool.close().await;
}

fn restore_test_dump(
    backup: &banto_admin_services::backup::postgres::PostgresBackup,
    opts: &PgConnectOptions,
    dst: &str,
    dump: &Path,
) {
    assert!(std::process::Command::new(
        backup
            .bin_dir
            .join(format!("pg_restore{}", std::env::consts::EXE_SUFFIX))
    )
    .env("PGPASSFILE", &backup.passfile)
    .env_remove("PGPASSWORD")
    .args([
        "--no-password",
        "--exit-on-error",
        "--no-owner",
        "--no-privileges",
        "-h",
        "127.0.0.1",
        "-p",
        &opts.get_port().to_string(),
        "-U",
        opts.get_username(),
        "-d",
        dst
    ])
    .arg(dump)
    .status()
    .unwrap()
    .success());
}

async fn check_restore_target(
    pool: &PgPool,
    admin: &str,
    backup: &banto_admin_services::backup::postgres::PostgresBackup,
    id: &str,
    major: i32,
    root: &Path,
    account_uid: &str,
) {
    use admin_template_core::pg_restore_target::Target;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let suffix = id.replace('-', "");
    let role = format!("restore_user_{suffix}");
    let db = format!("restore_db_{suffix}");
    let password = format!("test_{suffix}");
    exec(
        pool,
        &format!("CREATE ROLE {role} LOGIN PASSWORD '{password}'"),
    )
    .await;
    exec(pool, &format!("CREATE DATABASE {db} OWNER {role}")).await;
    let port = PgConnectOptions::from_str(admin).unwrap().get_port();
    let target = Target {
        database: &db,
        role: &role,
        port,
        major,
    };
    let checked = target
        .inspect(&password)
        .await
        .expect("empty dedicated restore database");
    assert!((Target {
        major: major + 1,
        ..target
    })
    .inspect(&password)
    .await
    .is_err());
    // CI provides the local cluster directory. Developers without access to
    // PGDATA can still exercise the SQL checks with a direct loopback connection.
    if let Some(data) = std::env::var_os("BANTO_TEST_PG_DATA") {
        let files = root.join("empty-attachments");
        std::fs::create_dir(&files).unwrap();
        assert!(checked
            .check_space(root, 1, None, &backup.destination)
            .is_err());
        assert!(checked
            .check_space(Path::new(&data), u64::MAX, None, &backup.destination)
            .is_err());
        let log = root.join("restore-log");
        std::fs::create_dir(&log).unwrap();
        let passfile = root.join("restore-pass");
        let mut opts = std::fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut pass = opts.write(true).create_new(true).open(&passfile).unwrap();
        writeln!(pass, "127.0.0.1:{port}:{db}:{role}:{password}").unwrap();
        drop(pass);
        let invoke = |pw: &str, confirm: Option<&str>| {
            let cmd = if confirm.is_some() {
                "restore-pg-isolated"
            } else {
                "check-pg-restore"
            };
            let mut child = Command::new(env!("CARGO_BIN_EXE_banto-serve"))
                .env("BANTO_PG_BIN", &backup.bin_dir)
                .env("BANTO_PG_RESTORE_PASSFILE", &passfile)
                .env("BANTO_PG_RESTORE_LOG_DIR", &log)
                .env("BANTO_DB", "postgres://invalid")
                .env("BANTO_PG_BACKUP_DIR", &backup.destination)
                .env("BANTO_PG_BACKUP_ID", backup.database_id.to_string())
                .env("BANTO_PG_RESTORE_DB", &db)
                .env("BANTO_PG_RESTORE_USER", &role)
                .env("BANTO_PG_RESTORE_PORT", port.to_string())
                .env("BANTO_PG_RESTORE_PGDATA", &data)
                .env("BANTO_PG_RESTORE_ATTACHMENTS_DIR", &files)
                .args([cmd, id, &major.to_string(), "1"])
                .args(confirm.into_iter().flat_map(|name| ["--confirm", name]))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let _ = writeln!(child.stdin.take().unwrap(), "{pw}");
            let out = child.wait_with_output().unwrap();
            assert!(!String::from_utf8_lossy(&out.stderr).contains(pw));
            assert!(!String::from_utf8_lossy(&out.stdout).contains(pw));
            out
        };
        let run = |pw: &str| invoke(pw, None);
        let ok = run(&password);
        assert!(
            ok.status.success(),
            "{}",
            String::from_utf8_lossy(&ok.stderr)
        );
        assert_eq!(run("invalid-secret").status.code(), Some(1));
        let journal = log.join("restore.log");
        assert_eq!(invoke(&password, Some("wrong")).status.code(), Some(1));
        assert!(!journal.exists());
        let credentials = std::fs::read(&passfile).unwrap();
        std::fs::write(&passfile, b"").unwrap();
        let failed = invoke(&password, Some(&db));
        assert_eq!(failed.status.code(), Some(1));
        assert!(std::fs::read_to_string(&journal)
            .unwrap()
            .contains("incomplete pg_restore"));
        std::fs::rename(&log, root.join("failed-restore-log")).unwrap();
        std::fs::create_dir(&log).unwrap();
        std::fs::write(&passfile, credentials).unwrap();
        let restored = invoke(&password, Some(&db));
        assert!(
            restored.status.success(),
            "{}",
            String::from_utf8_lossy(&restored.stderr)
        );
        let record = std::fs::read_to_string(&journal).unwrap();
        assert!(
            record.contains(id)
                && record.contains("database_verified attachments_verified")
                && !record.contains(&password)
        );
        assert_eq!(invoke(&password, Some(&db)).status.code(), Some(1));
        let restored_url = url_for(admin, &db, None);
        let restored = PgPool::connect(&restored_url).await.unwrap();
        let restored_dir = base_dir_for_target(&restored_url, true, Some(&files)).unwrap();
        let attachment_id: i64 = sqlx::query_scalar("SELECT id FROM public.attachments")
            .fetch_one(&restored)
            .await
            .unwrap();
        assert_eq!(std::fs::read_dir(&restored_dir).unwrap().count(), 2);
        assert_eq!(
            std::fs::read(restored_dir.join(attachment_id.to_string())).unwrap(),
            b"backup test"
        );
        assert_eq!(
            std::fs::read(restored_dir.join(format!("{attachment_id}.thumb.jpg"))).unwrap(),
            b"test-thumbnail"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM public.attachments")
                .fetch_one(&restored)
                .await
                .unwrap(),
            1
        );
        restore_smoke::check(
            &url_for(admin, &db, Some((&role, &password))),
            &files,
            attachment_id,
            account_uid,
        );
        check_attachment_mismatch(&restored, backup, id, major).await;
        // The trial has now been used for login and its attachment row deleted.
        // A candidate must come from the saved set, never from this database.
        check_cutover_candidate(pool, admin, backup, id, root, &target, &password).await;
        restored.close().await;
        std::fs::rename(&files, root.join("verified-attachments")).unwrap();
        std::fs::create_dir(&files).unwrap();
        exec(pool, &format!("DROP DATABASE {db}")).await;
        exec(pool, &format!("CREATE DATABASE {db} OWNER {role}")).await;
        assert_eq!(invoke(&password, Some(&db)).status.code(), Some(1));
        assert_eq!(std::fs::read_to_string(journal).unwrap(), record);
        assert!(run(&password).status.success());
        // A self-consistent file set with different body bytes passes the
        // offline check, but must not be published beside the restored DB.
        std::fs::rename(&log, root.join("verified-log")).unwrap();
        std::fs::create_dir(&log).unwrap();
        let set = backup.destination.join(id);
        let manifest = set.join("manifest.json");
        let original = std::fs::read(&manifest).unwrap();
        let body = set.join("attachments").join(attachment_id.to_string());
        let mut changed: serde_json::Value = serde_json::from_slice(&original).unwrap();
        let replacement = b"backup Test";
        std::fs::write(&body, replacement).unwrap();
        changed["files"][1]["sha256"] =
            serde_json::json!("319472de034d00d9d58232048c016e69bcfd104771209a45ddf0eeba9e816df0");
        std::fs::write(&manifest, serde_json::to_vec(&changed).unwrap()).unwrap();
        assert!(run(&password).status.success());
        assert_eq!(invoke(&password, Some(&db)).status.code(), Some(1));
        assert!(std::fs::read_to_string(log.join("restore.log"))
            .unwrap()
            .contains("incomplete attachments"));
        std::fs::write(&manifest, original).unwrap();
        std::fs::write(&body, b"backup test").unwrap();
        exec(pool, &format!("DROP DATABASE {db}")).await;
        exec(pool, &format!("CREATE DATABASE {db} OWNER {role}")).await;
        assert_eq!(std::fs::read_dir(&files).unwrap().count(), 0);
        std::fs::write(files.join("existing"), b"keep").unwrap();
        assert_eq!(run(&password).status.code(), Some(1));
        assert_eq!(std::fs::read(files.join("existing")).unwrap(), b"keep");
    }
    exec(pool, &format!("ALTER ROLE {role} CREATEDB")).await;
    assert!(target.inspect(&password).await.is_err());
    exec(pool, &format!("ALTER ROLE {role} NOCREATEDB")).await;
    exec(
        pool,
        &format!("ALTER ROLE {role} SET default_transaction_read_only = on"),
    )
    .await;
    assert!(matches!(
        target.inspect(&password).await,
        Err("読み取り専用の復元先は使用できません")
    ));
    exec(
        pool,
        &format!("ALTER ROLE {role} RESET default_transaction_read_only"),
    )
    .await;
    let permission = PgPool::connect(&url_for(admin, &db, None)).await.unwrap();
    // No tables yet, but a restore with --no-privileges would still apply
    // this role's default grants to newly created tables.
    exec(
        &permission,
        &format!("ALTER DEFAULT PRIVILEGES FOR ROLE {role} GRANT SELECT ON TABLES TO PUBLIC"),
    )
    .await;
    permission.close().await;
    assert!(matches!(
        target.inspect(&password).await,
        Err("復元先に既定の権限設定があります。新しい空 DB を用意してください")
    ));
    let permission = PgPool::connect(&url_for(admin, &db, None)).await.unwrap();
    exec(
        &permission,
        &format!("ALTER DEFAULT PRIVILEGES FOR ROLE {role} REVOKE SELECT ON TABLES FROM PUBLIC"),
    )
    .await;
    exec(
        &permission,
        "REVOKE CREATE ON SCHEMA public FROM PUBLIC, pg_database_owner",
    )
    .await;
    permission.close().await;
    assert!(matches!(
        target.inspect(&password).await,
        Err("DB と public スキーマの権限および plpgsql の利用権限を確認してください")
    ));
    let existing = PgPool::connect(&url_for(admin, &db, None)).await.unwrap();
    exec(
        &existing,
        &format!("GRANT CREATE ON SCHEMA public TO {role}"),
    )
    .await;
    // Non-admin roles cannot see backend_type for another user's session.
    assert!(matches!(
        target.inspect(&password).await,
        Err("復元先にほかの接続があります")
    ));
    exec(&existing, "CREATE TABLE preserve_me (id int)").await;
    existing.close().await;
    assert!(matches!(
        target.inspect(&password).await,
        Err("復元先に既存のオブジェクトがあります。新しい空 DB を用意してください")
    ));
    exec(pool, &format!("DROP DATABASE {db}")).await;
    exec(pool, &format!("DROP ROLE {role}")).await;
}

async fn check_cutover_candidate(
    pool: &PgPool,
    admin: &str,
    backup: &banto_admin_services::backup::postgres::PostgresBackup,
    id: &str,
    root: &Path,
    trial: &admin_template_core::pg_restore_target::Target<'_>,
    password: &str,
) {
    use std::{
        fs,
        io::Write,
        process::{Command, Stdio},
    };
    let name = format!("candidate_{}", id.replace('-', ""));
    exec(
        pool,
        &format!("CREATE DATABASE {name} OWNER {}", trial.role),
    )
    .await;
    let log = root.join("candidate-log");
    let files = root.join("candidate-files");
    fs::create_dir(&log).unwrap();
    fs::create_dir(&files).unwrap();
    let passfile = root.join("restore-pass");
    writeln!(
        fs::OpenOptions::new().append(true).open(&passfile).unwrap(),
        "127.0.0.1:{}:{name}:{}:{password}",
        trial.port,
        trial.role
    )
    .unwrap();
    let prepare = |trial_name: &str, trial_log: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_banto-serve"))
            .env("BANTO_DB", "postgres://invalid")
            .env("BANTO_PG_BIN", &backup.bin_dir)
            .env("BANTO_PG_BACKUP_DIR", &backup.destination)
            .env("BANTO_PG_BACKUP_ID", backup.database_id.to_string())
            .env("BANTO_PG_RESTORE_DB", &name)
            .env("BANTO_PG_RESTORE_USER", trial.role)
            .env("BANTO_PG_RESTORE_PORT", trial.port.to_string())
            .env(
                "BANTO_PG_RESTORE_PGDATA",
                std::env::var_os("BANTO_TEST_PG_DATA").unwrap(),
            )
            .env("BANTO_PG_RESTORE_PASSFILE", &passfile)
            .env("BANTO_PG_RESTORE_LOG_DIR", &log)
            .env("BANTO_PG_RESTORE_ATTACHMENTS_DIR", &files)
            .env("BANTO_PG_TRIAL_LOG_DIR", root.join(trial_log))
            .env(
                "BANTO_PG_TRIAL_ATTACHMENTS_DIR",
                root.join("empty-attachments"),
            )
            .args([
                "prepare-pg-cutover",
                id,
                &trial.major.to_string(),
                "1",
                "--verified-trial",
                trial_name,
                "--confirm",
                &name,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = writeln!(child.stdin.take().unwrap(), "{password}");
        child.wait_with_output().unwrap()
    };
    assert_eq!(prepare(&name, "restore-log").status.code(), Some(2));
    assert_eq!(prepare("wrong", "restore-log").status.code(), Some(1));
    assert_eq!(
        prepare(trial.database, "failed-restore-log").status.code(),
        Some(1)
    );
    // This thumbnail has the same length and a matching replacement digest.
    // The DB stores only its presence. The trial must bind the entire manifest.
    let set = backup.destination.join(id);
    let manifest = set.join("manifest.json");
    let original = fs::read(&manifest).unwrap();
    let mut changed: serde_json::Value = serde_json::from_slice(&original).unwrap();
    let thumb = fs::read_dir(set.join("attachments"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|s| s == "jpg"))
        .unwrap();
    fs::write(&thumb, b"Test-thumbnail").unwrap();
    changed["files"][2]["sha256"] =
        serde_json::json!("67ec928e64bf0bf1bc2bccd4277a40975d719fc213540cd1a6ef74a08ba4a46e");
    fs::write(&manifest, serde_json::to_vec(&changed).unwrap()).unwrap();
    let mismatch = prepare(trial.database, "restore-log");
    assert_eq!(mismatch.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("試験復元の完了記録"));
    fs::write(&manifest, original).unwrap();
    fs::write(&thumb, b"test-thumbnail").unwrap();
    assert!(!log.join("restore.log").exists());
    assert_eq!(fs::read_dir(&files).unwrap().count(), 0);
    let output = prepare(trial.database, "restore-log");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let record = fs::read_to_string(log.join("restore.log")).unwrap();
    assert!(
        record.contains("started candidate-v1")
            && record.contains(trial.database)
            && record.contains("database_verified attachments_verified")
            && !record.contains(password)
            && !record.contains(&root.to_string_lossy().to_string())
    );
    let url = url_for(admin, &name, None);
    let candidate = PgPool::connect(&url).await.unwrap();
    let row: i64 = sqlx::query_scalar("SELECT id FROM public.attachments")
        .fetch_one(&candidate)
        .await
        .unwrap();
    let dir = base_dir_for_target(&url, true, Some(&files)).unwrap();
    assert_eq!(fs::read(dir.join(row.to_string())).unwrap(), b"backup test");
    assert_eq!(
        fs::read(dir.join(format!("{row}.thumb.jpg"))).unwrap(),
        b"test-thumbnail"
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT name FROM public.items WHERE id=1")
            .fetch_one(&candidate)
            .await
            .unwrap(),
        "saved before backup"
    );
    candidate.close().await;
    let candidate_target = admin_template_core::pg_restore_target::Target {
        database: &name,
        ..*trial
    };
    check_safeguard(pool, admin, backup, id, root, &candidate_target, password).await;
    exec(pool, &format!("DROP DATABASE {name}")).await;
}

async fn check_safeguard(
    pool: &PgPool,
    admin: &str,
    backup: &banto_admin_services::backup::postgres::PostgresBackup,
    id: &str,
    root: &Path,
    target: &admin_template_core::pg_restore_target::Target<'_>,
    password: &str,
) {
    use std::{
        fs,
        io::Write,
        process::{Command, Stdio},
    };
    let current = format!("live_{}", id.replace('-', ""));
    exec(pool, &format!("CREATE DATABASE {current}")).await;
    let url = url_for(admin, &current, None);
    let current_root = root.join("live-files");
    let (db, svc) = open(&url, &current_root).await;
    exec(
        db.as_postgres().unwrap(),
        "UPDATE items SET name='live before cutover' WHERE id=1",
    )
    .await;
    let item = svc.upload(attachment(b"current attachment")).await.unwrap();
    let files = root.join("candidate-files");
    let dest = root.join("safety");
    fs::create_dir(&dest).unwrap();
    let run = |name: &str, log: &str, pass: &Path| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_banto-serve"))
            .env("BANTO_DB", &url)
            .env("BANTO_ATTACHMENTS_DIR", &current_root)
            .env("BANTO_PG_BIN", &backup.bin_dir)
            .env("BANTO_PG_PASSFILE", pass)
            .env("BANTO_PG_BACKUP_DIR", &backup.destination)
            .env("BANTO_PG_BACKUP_ID", backup.database_id.to_string())
            .env("BANTO_PG_RESTORE_DB", target.database)
            .env("BANTO_PG_RESTORE_USER", target.role)
            .env("BANTO_PG_RESTORE_PORT", target.port.to_string())
            .env(
                "BANTO_PG_RESTORE_PGDATA",
                std::env::var_os("BANTO_TEST_PG_DATA").unwrap(),
            )
            .env("BANTO_PG_RESTORE_LOG_DIR", root.join(log))
            .env("BANTO_PG_RESTORE_ATTACHMENTS_DIR", &files)
            .env("BANTO_PG_SAFETY_DIR", &dest)
            .args([
                "safeguard-pg-cutover",
                id,
                &target.major.to_string(),
                "--stopped",
                name,
                "--candidate",
                target.database,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = writeln!(child.stdin.take().unwrap(), "{password}");
        let result = child.wait_with_output().unwrap();
        assert!(!String::from_utf8_lossy(&result.stderr).contains(password));
        result
    };
    let save = || run(&current, "candidate-log", &backup.passfile);
    // The live pool is still connected.
    assert_eq!(save().status.code(), Some(1));
    close(db).await;
    assert_eq!(
        run("wrong", "candidate-log", &backup.passfile)
            .status
            .code(),
        Some(1)
    );
    assert_eq!(
        run(&current, "restore-log", &backup.passfile).status.code(),
        Some(1)
    );
    let candidate_dir =
        base_dir_for_target(&url_for(admin, target.database, None), true, Some(&files)).unwrap();
    let thumb = fs::read_dir(&candidate_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|s| s == "jpg"))
        .unwrap();
    fs::write(&thumb, b"Test-thumbnail").unwrap();
    assert_eq!(save().status.code(), Some(1));
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    fs::write(&thumb, b"test-thumbnail").unwrap();
    let log = dest.join("cutover.log");
    assert_eq!(
        run(
            &current,
            "candidate-log",
            &root.join("missing-password-file")
        )
        .status
        .code(),
        Some(1)
    );
    let failed = fs::read_to_string(&log).unwrap();
    assert!(failed.contains("incomplete backup") && !failed.contains("safeguard_verified"));
    fs::rename(&dest, root.join("failed-safety")).unwrap();
    fs::create_dir(&dest).unwrap();
    let result = save();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let record = fs::read_to_string(&log).unwrap();
    assert!(
        record.contains("safeguard_verified")
            && record.contains(target.database)
            && record.contains(&current)
            && !record.contains(password)
            && !record.contains(&url)
    );
    let saved = record
        .lines()
        .last()
        .unwrap()
        .split_whitespace()
        .nth(2)
        .unwrap();
    assert_ne!(saved, id);
    assert_eq!(
        fs::read(
            dest.join(saved)
                .join("attachments")
                .join(item.id.to_string())
        )
        .unwrap(),
        b"current attachment"
    );
    assert_eq!(fs::read(&thumb).unwrap(), b"test-thumbnail");
    assert_eq!(save().status.code(), Some(1));
    assert_eq!(record, fs::read_to_string(log).unwrap());
    let recovered = format!("recovered_{}", id.replace('-', ""));
    exec(pool, &format!("CREATE DATABASE {recovered}")).await;
    restore_test_dump(
        backup,
        &PgConnectOptions::from_str(admin).unwrap(),
        &recovered,
        &dest.join(saved).join(format!("{saved}.dump")),
    );
    let restored = PgPool::connect(&url_for(admin, &recovered, None))
        .await
        .unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM public.items WHERE id=1")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(name, "live before cutover");
    restored.close().await;
    exec(pool, &format!("DROP DATABASE {recovered}")).await;
    exec(pool, &format!("DROP DATABASE {current}")).await;
}

async fn check_attachment_mismatch(
    restored: &PgPool,
    backup: &banto_admin_services::backup::postgres::PostgresBackup,
    id: &str,
    major: i32,
) {
    let check = banto_admin_services::backup::postgres::RestoreCheck {
        destination: &backup.destination,
        database_id: backup.database_id,
        app_id: &backup.app_id,
        app_version: &backup.app_version,
        postgres_major: major,
        migrations: &admin_template_core::db::MIGRATION_SET.postgres_history(),
        max_bytes: backup.max_bytes,
    };
    let files = check.open_restore(id.parse().unwrap()).await.unwrap().3;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("restored");
    let mut conn = restored.acquire().await.unwrap();
    let row: i64 = sqlx::query_scalar("SELECT id FROM public.attachments")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    let thumb = backup
        .destination
        .join(id)
        .join("attachments")
        .join(format!("{row}.thumb.jpg"));
    let original = std::fs::read(&thumb).unwrap();
    std::fs::write(&thumb, vec![0; original.len()]).unwrap();
    assert!(files.restore(&mut conn, Some(&dir)).await.is_err());
    assert!(!dir.exists());
    assert!(root.path().join(".restore-pending").exists());
    std::fs::write(&thumb, original).unwrap();
    let clean = tempfile::tempdir().unwrap();
    let dir = clean.path().join("restored");
    for change in [
        "UPDATE public.attachments SET has_thumbnail=false",
        "UPDATE public.attachments SET has_thumbnail=true, size_bytes=size_bytes+1",
        "UPDATE public.attachments SET size_bytes=size_bytes-1, sha256=repeat('0',64)",
        "DELETE FROM public.attachments",
    ] {
        exec(restored, change).await;
        assert!(files.restore(&mut conn, Some(&dir)).await.is_err());
        assert_eq!(std::fs::read_dir(clean.path()).unwrap().count(), 0);
    }
}

// End-to-end exercise of the disposable restored pair only. A real application
// startup and login may write settings and audit entries (design §5).
mod restore_smoke {
    use admin_template_core::first_account::{create_admin_and_require_login_on, NewAdmin};
    use std::{
        io::{Read, Write},
        net::{Ipv4Addr, TcpStream},
        path::Path,
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };

    const USER: &str = "trial_owner";
    const PASSWORD: &str = "test-only-restored-owner";
    const TIMEOUT: Duration = Duration::from_secs(20);

    pub(super) async fn prepare(db: &banto_storage::Db) -> String {
        let created = create_admin_and_require_login_on(
            db,
            &[],
            NewAdmin {
                username: USER,
                password: PASSWORD,
                display_name: "Trial owner",
            },
        )
        .await
        .unwrap();
        let result =
            sqlx::query("UPDATE items SET name='saved before backup', stock=731 WHERE id=1")
                .execute(db.as_postgres().unwrap())
                .await
                .unwrap();
        assert_eq!(result.rows_affected(), 1);
        created.user.account_uid.expect("fixture account id")
    }

    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    // HTTP/1.0 + close avoids chunked transfer for these small fixed responses.
    // Keep credentials and response bodies out of test failure messages.
    fn request(
        port: u16,
        path: &str,
        token: Option<&str>,
        body: Option<&str>,
        expected: u16,
    ) -> Vec<u8> {
        let mut socket =
            TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), TIMEOUT).unwrap();
        socket.set_read_timeout(Some(TIMEOUT)).unwrap();
        socket.set_write_timeout(Some(TIMEOUT)).unwrap();
        let method = if body.is_some() { "POST" } else { "GET" };
        let auth = token
            .map(|value| format!("Authorization: Bearer {value}\r\n"))
            .unwrap_or_default();
        let data = body.unwrap_or_default();
        write!(socket,"{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nX-Banto-Client: banto\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{data}",data.len()).unwrap();
        let mut bytes = Vec::new();
        socket.take(65536).read_to_end(&mut bytes).unwrap();
        let split = bytes
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("HTTP headers");
        let status = std::str::from_utf8(&bytes[..split])
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        assert_eq!(status, expected, "{path}");
        bytes.split_off(split + 4)
    }

    pub(super) fn check(url: &str, root: &Path, id: i64, account_uid: &str) {
        let work = tempfile::tempdir().unwrap();
        let out = work.path().join("stdout");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_banto-serve"));
        cmd.env_clear().current_dir(work.path());
        #[cfg(windows)]
        for key in ["SystemRoot", "TEMP", "TMP"] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        let mut server = Server(
            cmd.env("BANTO_DB", url)
                .env("BANTO_ATTACHMENTS_DIR", root)
                .env("BANTO_BIND", "127.0.0.1")
                .env("PORT", "0")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .stdout(std::fs::File::create(&out).unwrap())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + TIMEOUT;
        let port: u16 = loop {
            assert!(
                server.0.try_wait().unwrap().is_none(),
                "isolated server exited"
            );
            let output = std::fs::read_to_string(&out).unwrap_or_default();
            if output.contains("press Ctrl-C") {
                break output
                    .lines()
                    .find_map(|line| line.trim().strip_prefix("http://127.0.0.1:")?.parse().ok())
                    .expect("loopback listener");
            }
            assert!(
                Instant::now() < deadline,
                "isolated server startup timed out"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        let download = format!("/api/attachments/{id}/download");
        request(port, "/api/items/1", None, None, 401);
        request(port, &download, None, None, 401);
        let credentials = serde_json::json!({"username":USER,"password":PASSWORD}).to_string();
        let login: serde_json::Value = serde_json::from_slice(&request(
            port,
            "/api/auth/login",
            None,
            Some(&credentials),
            200,
        ))
        .unwrap();
        assert_eq!(login["success"], true);
        let token = Some(login["token"].as_str().expect("login token"));
        let identity: serde_json::Value =
            serde_json::from_slice(&request(port, "/api/auth/identity", token, None, 200)).unwrap();
        assert_eq!(identity["role"], "admin");
        assert_eq!(identity["accountId"], account_uid);
        let item: serde_json::Value =
            serde_json::from_slice(&request(port, "/api/items/1", token, None, 200)).unwrap();
        assert_eq!(item["name"], "saved before backup");
        assert_eq!(item["stock"], 731);
        assert_eq!(request(port, &download, token, None, 200), b"backup test");
        assert_eq!(
            request(
                port,
                &format!("/api/attachments/{id}/thumbnail"),
                token,
                None,
                200
            ),
            b"test-thumbnail"
        );
        request(port, "/api/auth/logout", token, Some("{}"), 200);
        request(port, "/api/items/1", token, None, 401);
    }
}

fn server_survives_missing_backup_directory(url: &str, root: &Path) {
    use std::{
        fs,
        process::Command,
        time::{Duration, Instant},
    };
    let stdout = root.join("server.out");
    let stderr = root.join("server.err");
    let mut child = Command::new(env!("CARGO_BIN_EXE_banto-serve"))
        .env("BANTO_DB", url)
        .env("BANTO_BIND", "127.0.0.1")
        // Fresh no-login DBs need an access path (ADR-0034 §6).
        .env("BANTO_VIEWER_PUBLIC", "1")
        .env("PORT", "0")
        .env("BANTO_ATTACHMENTS_DIR", root)
        .env("BANTO_PG_BACKUP_DIR", root.join("missing-destination"))
        .env(
            "BANTO_PG_BIN",
            std::env::var_os("BANTO_TEST_PG_BIN").unwrap(),
        )
        .env(
            "BANTO_PG_PASSFILE",
            std::env::var_os("BANTO_TEST_PG_PASSFILE").unwrap(),
        )
        .env("BANTO_PG_BACKUP_ID", "1e3b7be1-283a-4a51-8c55-c2df0e0b50d1")
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let listening = loop {
        if child.try_wait().unwrap().is_some() || Instant::now() >= deadline {
            break false;
        }
        if fs::read_to_string(&stdout)
            .unwrap_or_default()
            .contains("press Ctrl-C")
        {
            break true;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = child.kill();
    child.wait().unwrap();
    assert!(listening, "backup misconfiguration stopped the app");
    assert!(fs::read_to_string(stderr)
        .unwrap()
        .contains("バックアップのみ無効"));
}

async fn check_backup_jobs(
    db: &banto_storage::Db,
    worker: banto_admin_services::backup::postgres::PostgresBackup,
) {
    use axum::{body::Body, http::Request};
    use banto_admin_services::{
        audit::{AuditActor, AuditLogService},
        backup::{pg_jobs::Phase, BackupService},
    };
    use banto_server::{
        routes::{backups_router, start_postgres_backup},
        AuthState, Identity, SessionValidation,
    };
    use tower::ServiceExt;
    let partial = worker
        .destination
        .join(".e5812812-104f-4b02-ba12-7bd828d959ce.partial");
    std::fs::create_dir(&partial).unwrap();
    // Issue #1356: with no set yet, the answer comes from `installed_on`. A
    // database that was just set up is not due; a date that cannot be read is.
    let empty = partial.parent().unwrap().with_file_name("empty-sets");
    std::fs::create_dir(&empty).unwrap();
    let fresh = BackupService::new("unused".into(), db.clone())
        .with_postgres_backup(banto_admin_services::backup::postgres::PostgresBackup {
            pool: worker.pool.clone(),
            bin_dir: worker.bin_dir.clone(),
            passfile: worker.passfile.clone(),
            destination: empty,
            attachments: worker.attachments.clone(),
            app_id: worker.app_id.clone(),
            app_version: worker.app_version.clone(),
            database_id: worker.database_id,
            max_bytes: worker.max_bytes,
            timeout: worker.timeout,
        })
        .await
        .unwrap();
    let age = fresh.reminder_status().await.unwrap();
    assert!(age.available && !age.history_unavailable);
    assert!(age.last_backup_at.is_none() && !age.due);
    // For the run after the stop, which closes `service` for good.
    let spare = banto_admin_services::backup::postgres::PostgresBackup {
        pool: worker.pool.clone(),
        bin_dir: worker.bin_dir.clone(),
        passfile: worker.passfile.clone(),
        destination: worker.destination.clone(),
        attachments: worker.attachments.clone(),
        app_id: worker.app_id.clone(),
        app_version: worker.app_version.clone(),
        database_id: worker.database_id,
        max_bytes: worker.max_bytes,
        timeout: worker.timeout,
    };
    let service = BackupService::new("unused".into(), db.clone())
        .with_postgres_backup(worker)
        .await
        .unwrap();
    let audit = AuditLogService::new(db.clone());
    let auth = AuthState::new(
        |_: String, _: String| {
            Box::pin(async {
                Some(Identity {
                    id: "manager".into(),
                    name: "test".into(),
                    role: "admin".into(),
                    account_id: None,
                })
            })
        },
        SessionValidation::DisabledNoRevocation,
    );
    let token = auth.login("manager", "test").await.unwrap();
    let router = backups_router(service.clone(), audit.clone(), auth);
    let request = || {
        Request::post("/api/postgres-backups")
            .header("Authorization", format!("Bearer {token}"))
            .header("X-Banto-Client", "banto")
            .body(Body::empty())
            .unwrap()
    };
    let before = service.postgres_status().await.unwrap().history.len();
    let root = partial.parent().unwrap();
    let moved = root.with_file_name("temporarily-unavailable");
    std::fs::rename(root, &moved).unwrap();
    let failed = service.reserve_postgres_backup().unwrap();
    assert!(failed.run().await.is_err());
    failed.finish(false).await;
    let status = service.postgres_status().await.unwrap();
    assert!(status.history_unavailable);
    assert_eq!(status.operation.unwrap().phase, Phase::Failed);
    std::fs::rename(&moved, root).unwrap();
    assert!(!service.postgres_status().await.unwrap().history_unavailable);
    assert_eq!(before, 3);
    assert_eq!(service.postgres_status().await.unwrap().partial_count, 1);
    let permit = service.reserve_postgres_backup().unwrap();
    assert!(tokio::time::timeout(
        std::time::Duration::from_millis(10),
        service.drain_postgres_backups()
    )
    .await
    .is_err());
    let conflict = router.clone().oneshot(request()).await.unwrap();
    assert_eq!(conflict.status(), 409);
    let bytes = axum::body::to_bytes(conflict.into_body(), 4096)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["current"]["id"],
        permit.id()
    );
    permit.run().await.unwrap();
    drop(permit);
    let interrupted = service.postgres_status().await.unwrap();
    assert_eq!(interrupted.partial_count, 2);
    assert_eq!(interrupted.history.len(), before);
    assert_eq!(interrupted.operation.unwrap().phase, Phase::Interrupted);
    let accepted = router.clone().oneshot(request()).await.unwrap();
    assert_eq!(accepted.status(), 202);
    let body = axum::body::to_bytes(accepted.into_body(), 4096)
        .await
        .unwrap();
    let op: serde_json::Value = serde_json::from_slice(&body).unwrap();
    service.drain_postgres_backups().await;
    let status = service.postgres_status().await.unwrap();
    assert_eq!(status.operation.unwrap().phase, Phase::Completed);
    assert_eq!(status.history.len(), before + 1);
    assert!(status.history.iter().any(|s| s.id == op["id"]));
    let actor = AuditActor::account("manager", 1, None, "admin");
    start_postgres_backup(&service, &audit, actor.clone(), "tauri").unwrap();
    service.drain_postgres_backups().await;
    // A different connection holds the advisory lock: both origins must
    // record a failure, not success at admission.
    let banto_storage::Db::Postgres(pool) = db else {
        panic!()
    };
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(1650552436,1)")
        .execute(&mut *lock)
        .await
        .unwrap();
    assert_eq!(
        router.clone().oneshot(request()).await.unwrap().status(),
        202
    );
    service.drain_postgres_backups().await;
    start_postgres_backup(&service, &audit, actor.clone(), "tauri").unwrap();
    service.drain_postgres_backups().await;
    lock.rollback().await.unwrap();
    let status = service.postgres_status().await.unwrap();
    assert_eq!(status.operation.unwrap().phase, Phase::Failed);
    assert_eq!(status.history.len(), before + 2);
    let log = audit
        .list(banto_core::ListParams::default())
        .await
        .unwrap()
        .rows;
    for origin in ["tauri", "rest"] {
        let entries: Vec<_> = log
            .iter()
            .filter(|r| r.origin == origin && r.resource == "backups" && r.action == "backup")
            .collect();
        assert_eq!(entries.len(), 2);
        assert!(entries
            .iter()
            .any(|r| r.result == "ok" && r.entity_id.as_ref().unwrap().ends_with(".dump")));
        assert!(entries
            .iter()
            .any(|r| r.result == "failed" && r.entity_id.is_none()));
    }
    // A successful dump without an acknowledged audit stays pending.
    let closed = PgPool::connect_lazy_with((*pool.connect_options()).clone());
    closed.close().await;
    let unavailable = AuditLogService::new(banto_storage::Db::Postgres(closed));
    start_postgres_backup(&service, &unavailable, actor.clone(), "rest").unwrap();
    service.drain_postgres_backups().await;
    let status = service.postgres_status().await.unwrap();
    assert_eq!(status.operation.unwrap().phase, Phase::AuditUnconfirmed);
    assert_eq!(status.history.len(), before + 2);
    assert_eq!(status.partial_count, 3);

    // Block the real pg_dump until the server asks it to stop. It must
    // exit before the lock is released and leave no completed entry.
    let mut fence = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE public.attachments IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *fence)
        .await
        .unwrap();
    start_postgres_backup(&service, &audit, actor, "rest").unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let blocked: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT FROM pg_locks WHERE relation='public.attachments'::regclass
                 AND NOT granted AND pg_backend_pid()=ANY(pg_blocking_pids(pid)))",
            )
            .fetch_one(&mut *fence)
            .await
            .unwrap();
            if blocked {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("dump should be blocked");
    service.stop_postgres_backups();
    tokio::time::timeout(
        banto_server::DETACHED_WRITES_STOP_TIMEOUT,
        service.drain_postgres_backups(),
    )
    .await
    .unwrap();
    assert!(service.reserve_postgres_backup().is_err());
    fence.rollback().await.unwrap();
    let status = service.postgres_status().await.unwrap();
    assert_eq!(status.operation.unwrap().phase, Phase::Failed);
    assert_eq!(status.history.len(), before + 2);

    // Issue #1331: a set the real pg_dump wrote, attachments included, goes
    // as a whole, and only that one. The second delete finds nothing.
    let id = op["id"].as_str().unwrap();
    let partial_count = status.partial_count;
    for expected in [204, 404] {
        let delete = Request::delete(format!("/api/postgres-backups/{id}"))
            .header("Authorization", format!("Bearer {token}"))
            .header("X-Banto-Client", "banto")
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(delete).await.unwrap();
        assert_eq!(response.status(), expected);
    }
    let status = service.postgres_status().await.unwrap();
    assert_eq!(status.history.len(), before + 1);
    assert!(status.history.iter().all(|s| s.id != id));
    assert_eq!(status.partial_count, partial_count);
    assert!(!root.join(id).exists());
    let log = audit
        .list(banto_core::ListParams::default())
        .await
        .unwrap()
        .rows;
    let deleted: Vec<_> = log
        .iter()
        .filter(|r| r.resource == "backups" && r.action == "delete")
        .collect();
    assert_eq!(deleted.len(), 1);
    assert_eq!(deleted[0].result, "ok");
    assert_eq!(deleted[0].entity_id, Some(format!("{id}.dump")));

    // Issue #1331: with a saved number, a finished run deletes the older sets
    // and records each. `service` was stopped above, so another one runs it.
    let backup = BackupService::new("unused".into(), db.clone())
        .with_postgres_backup(spare)
        .await
        .unwrap();
    let actor = AuditActor::account("manager", 1, None, "admin");
    // Issue #1356: changing the days alone leaves the number to keep.
    type Update = banto_admin_services::settings::BackupSettingsUpdate;
    let (keep, days) = (
        Update {
            keep_count: Some(100),
            reminder_days: None,
        },
        Update {
            keep_count: None,
            reminder_days: Some(14),
        },
    );
    backup.save_backup_config(&keep).await.unwrap();
    let saved = backup.save_backup_config(&days).await.unwrap();
    assert_eq!((saved.keep_count, saved.reminder_days), (Some(100), 14));
    let config = Update {
        keep_count: Some(1),
        ..Default::default()
    };
    banto_server::routes::apply_backup_config(&backup, &audit, &actor, "tauri", config)
        .await
        .unwrap();
    let older = status.history.len();
    let created = start_postgres_backup(&backup, &audit, actor, "tauri").unwrap();
    backup.drain_postgres_backups().await;
    let status = backup.postgres_status().await.unwrap();
    assert_eq!(status.operation.unwrap().phase, Phase::Completed);
    assert_eq!(status.history.len(), 1);
    assert_eq!(status.history[0].id, created.id);
    let log = audit
        .list(banto_core::ListParams::default())
        .await
        .unwrap()
        .rows;
    let swept = log
        .iter()
        .filter(|r| r.action == "delete" && r.origin == "tauri" && r.result == "ok")
        .count();
    assert_eq!(swept, older);

    // Another process holds the lock: the clean-up and a delete by hand wait
    // for it, and the set that was not there to protect stops the clean-up.
    let mut other = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(1650552436,2)")
        .execute(&mut *other)
        .await
        .unwrap();
    let mut delete = tokio::spawn({
        let (backup, id) = (backup.clone(), created.id.clone());
        async move { backup.delete_postgres_backup(&id).await }
    });
    let wait = std::time::Duration::from_millis(500);
    assert!(tokio::time::timeout(wait, &mut delete).await.is_err());
    assert_eq!(backup.postgres_status().await.unwrap().history.len(), 1);
    other.rollback().await.unwrap();
    delete.await.unwrap().unwrap();
    assert!(backup.delete_next_expired(&created.id, &[]).await.is_none());
}

/// `banto-serve check-attachments` on PostgreSQL (Issue #1333): a database
/// without the tables is refused and left as it is, and the differences are
/// counted against the parent records.
#[tokio::test]
async fn the_attachment_check_counts_differences_and_migrates_nothing() {
    let Some(admin) = admin_url() else { return };
    let pool = admin_pool(&admin).await;
    let prefix = "banto1333_check_";
    let name = format!("{prefix}{}", std::process::id());
    cleanup(&pool, prefix).await;
    exec(&pool, &format!("CREATE DATABASE \"{name}\"")).await;
    let url = url_for(&admin, &name, None);
    let root = tempfile::tempdir().expect("tempdir");

    check_attachments(&url, Some(root.path()))
        .await
        .expect_err("an empty database is refused");
    let empty = PgPool::connect(&url).await.expect("connect");
    let tables: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pg_tables WHERE schemaname = 'public'")
            .fetch_one(&empty)
            .await
            .expect("count tables");
    assert_eq!(tables, 0);
    empty.close().await;

    let (db, service) = open(&url, root.path()).await;
    let kept = service.upload(attachment(b"kept")).await.expect("upload");
    let lost = service.upload(attachment(b"lost")).await.expect("upload");
    let dir = base_dir_for_target(&url, true, Some(root.path())).expect("base dir");
    std::fs::remove_file(dir.join(lost.id.to_string())).expect("remove a body");
    let orphan = (lost.id + 100).to_string();
    std::fs::write(dir.join(&orphan), b"left").expect("orphan");

    let found = check_attachments(&url, Some(root.path()))
        .await
        .expect("check");
    assert_eq!(found.files.row_count, 2);
    let missing: Vec<i64> = found.files.missing_bodies.iter().map(|r| r.id).collect();
    assert_eq!(missing, [lost.id]);
    assert_eq!(found.files.orphan_files, [orphan]);
    assert!(found.missing_parents.is_empty(), "items 1 is seeded");
    assert!(dir.join(kept.id.to_string()).exists());

    close(db).await;
    cleanup(&pool, prefix).await;
    pool.close().await;
}

/// Issue #1361 (docs/design/trash-design.md §7) on PostgreSQL, through the
/// same guards REST and Tauri call: while a parent is in the trash (also
/// while it is being purged) its attachments are out of reach and kept, a
/// restore brings them back, an upload whose parent goes to the trash
/// meanwhile is taken back, and `check-attachments` does not count a parent
/// in the trash as missing. The SQLite twins are in `attachment_wiring.rs`
/// and `banto_serve_check_attachments.rs`. Its own database, so no other
/// test's rows are in any count.
#[tokio::test]
async fn a_parent_in_the_trash_hides_its_attachments_on_postgres() {
    use admin_template_core::attachment_wiring::{
        attachment_not_found, attachment_parent_not_found, deletable_attachment, delete_attachment,
        list_attachments, read_attachment_body, upload_attachment,
        with_before_upload_recheck_for_tests, AttachmentCaller, AttachmentParents,
        BeforeUploadRecheck,
    };
    use admin_template_core::events::event_channel;
    use admin_template_core::items::{ItemInput, ItemsService};
    use admin_template_core::resources::AppResources;
    use admin_template_core::users::{Role, SessionPermissions};
    use banto_admin_services::trash::TrashService;

    let Some(admin) = admin_url() else { return };
    let pool = admin_pool(&admin).await;
    let prefix = "banto1361_attach_";
    let name = format!("{prefix}{}", std::process::id());
    cleanup(&pool, prefix).await;
    exec(&pool, &format!("CREATE DATABASE \"{name}\"")).await;
    let url = url_for(&admin, &name, None);
    let root = tempfile::tempdir().expect("tempdir");
    let (db, attachments) = open(&url, root.path()).await;
    let dir = base_dir_for_target(&url, true, Some(root.path())).expect("base dir");

    let items = ItemsService::new(db.clone()).with_trash();
    let parents = AttachmentParents::new(items.clone(), AppResources::new(&db, &event_channel()));
    let permissions = SessionPermissions::none();
    let caller = AttachmentCaller {
        username: "eve",
        role: Role::Editor,
        permissions: &permissions,
    };
    let same = |actual: &banto_core::BantoError, expected: banto_core::BantoError| {
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
    };
    let new_item = |name: &'static str| {
        let items = items.clone();
        async move {
            items
                .create(ItemInput {
                    name: name.to_string(),
                    price: 1,
                    stock: 1,
                    version: None,
                })
                .await
                .expect("create an item")
                .id
        }
    };
    let file_for = |item: i64, bytes: &'static [u8]| NewAttachment {
        resource: "items".to_string(),
        resource_id: item.to_string(),
        file_name: "a.bin".to_string(),
        created_by: None,
        bytes: bytes.to_vec(),
    };
    let ids_of = |resource: &'static str, item: i64| {
        let attachments = attachments.clone();
        async move {
            let mut ids: Vec<i64> = attachments
                .list_for_record(resource, &item.to_string())
                .await
                .expect("rows of the record")
                .into_iter()
                .map(|meta| meta.id)
                .collect();
            ids.sort_unstable();
            ids
        }
    };

    let gone = new_item("pg trash gone").await;
    let stays = new_item("pg trash stays").await;
    let kept = upload_attachment(&attachments, &parents, file_for(gone, b"kept"))
        .await
        .expect("upload");
    let other = upload_attachment(&attachments, &parents, file_for(stays, b"other"))
        .await
        .expect("upload");
    // The same id under another resource is another parent.
    let same_id = attachments
        .upload(NewAttachment {
            resource: "orders".to_string(),
            ..file_for(gone, b"orders")
        })
        .await
        .expect("upload");

    let mut trash_id = items
        .delete_as(gone, None, Some("eve"))
        .await
        .expect("delete to the trash")
        .trash_id
        .expect("a trash id");
    for purging in [false, true] {
        if purging {
            trash_id = items
                .delete_as(gone, None, Some("eve"))
                .await
                .expect("delete again")
                .trash_id
                .expect("a trash id");
            TrashService::new(db.clone())
                .begin_purge(&[trash_id], std::time::SystemTime::now())
                .await
                .expect("begin_purge");
        }
        let listed = list_attachments(&attachments, &parents, &caller, "items", &gone.to_string())
            .await
            .expect("list");
        assert!(listed.is_empty(), "purging {purging}: {listed:?}");
        same(
            &read_attachment_body(&attachments, &parents, &caller, kept.id)
                .await
                .expect_err("out of reach"),
            attachment_not_found(kept.id),
        );
        same(
            &deletable_attachment(&attachments, &parents, &caller, kept.id)
                .await
                .expect_err("not Ok(None): nothing was refused"),
            attachment_not_found(kept.id),
        );
        assert_eq!(ids_of("items", gone).await, [kept.id], "kept in the trash");
        assert!(dir.join(kept.id.to_string()).exists());
        // Other parents are not affected.
        for (resource, item, id) in [("items", stays, other.id), ("orders", gone, same_id.id)] {
            let listed =
                list_attachments(&attachments, &parents, &caller, resource, &item.to_string())
                    .await
                    .expect("list");
            assert_eq!(listed.len(), 1, "{resource}/{item}");
            assert!(
                deletable_attachment(&attachments, &parents, &caller, id)
                    .await
                    .expect("guard")
                    .is_some(),
                "{resource}/{item}"
            );
        }

        // `check-attachments`: a parent in the trash is not a missing parent
        // (the `orders` row is a kind this app cannot look up).
        let found = check_attachments(&url, Some(root.path()))
            .await
            .expect("check");
        assert!(
            found.missing_parents.is_empty(),
            "purging {purging}: {:?}",
            found.missing_parents
        );
        assert_eq!(found.unverifiable_parents, 1);

        if !purging {
            items.restore(&[trash_id]).await.expect("restore");
            let listed =
                list_attachments(&attachments, &parents, &caller, "items", &gone.to_string())
                    .await
                    .expect("list");
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].id, kept.id);
            let (_, bytes) = read_attachment_body(&attachments, &parents, &caller, kept.id)
                .await
                .expect("readable again");
            assert_eq!(bytes, b"kept");
        }
    }

    // The trash row gone with an attachment left behind (what a purge that
    // lost track would leave): now it is a missing parent.
    assert_eq!(
        TrashService::new(db.clone())
            .finish_purge(
                &[trash_id],
                std::time::SystemTime::now() + std::time::Duration::from_secs(25 * 60 * 60),
            )
            .await
            .expect("finish_purge"),
        1
    );
    let found = check_attachments(&url, Some(root.path()))
        .await
        .expect("check");
    let missing: Vec<i64> = found.missing_parents.iter().map(|row| row.id).collect();
    assert_eq!(missing, [kept.id]);
    // And an attachment of a parent that is nowhere can be cleaned up.
    assert!(
        deletable_attachment(&attachments, &parents, &caller, kept.id)
            .await
            .expect("guard")
            .is_some()
    );
    delete_attachment(&attachments, &parents, kept.id)
        .await
        .expect("delete");

    // An upload whose parent goes to the trash before the second look.
    let racing = new_item("pg trash racing").await;
    let interrupt: BeforeUploadRecheck = {
        let items = items.clone();
        std::sync::Arc::new(move |meta| {
            let items = items.clone();
            Box::pin(async move {
                items
                    .delete_as(meta.resource_id.parse().unwrap(), None, None)
                    .await
                    .expect("delete to the trash");
            })
        })
    };
    let answer = with_before_upload_recheck_for_tests(
        interrupt,
        upload_attachment(&attachments, &parents, file_for(racing, b"racing")),
    )
    .await
    .expect_err("the parent is gone");
    same(
        &answer,
        attachment_parent_not_found("items", &racing.to_string()),
    );
    assert!(ids_of("items", racing).await.is_empty());
    let found = check_attachments(&url, Some(root.path()))
        .await
        .expect("check");
    assert!(found.files.orphan_files.is_empty(), "{:?}", found.files);
    assert!(found.missing_parents.is_empty());

    close(db).await;
    cleanup(&pool, prefix).await;
    pool.close().await;
}

/// Issue #1361 (design sections 7 and 11): removing for good and the
/// clean-up on PostgreSQL, through the same `TrashWiring` both servers use -
/// the 24-hour and 30-day edges with the clock passed in, a file that cannot
/// be removed, one audit entry however often the clean-up runs, and two
/// servers cleaning up at the same moment. The SQLite twins are in
/// `src/trash_wiring_tests.rs`. Its own database, so no other test's rows
/// are in any count.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn purging_and_the_cleanup_on_postgres() {
    use admin_template_core::audit::AuditLogService;
    use admin_template_core::events::event_channel;
    use admin_template_core::items::{ItemInput, ItemsService};
    use admin_template_core::resources::AppResources;
    use admin_template_core::trash_wiring::{CleanupReport, PurgeResult, TrashParts, TrashWiring};
    use banto_core::{BantoError, ListParams};
    use serde_json::json;
    use std::time::{Duration, SystemTime};

    const HOUR: u64 = 60 * 60;
    const DAY: u64 = 24 * HOUR;

    let Some(admin) = admin_url() else { return };
    let pool = admin_pool(&admin).await;
    let prefix = "banto1361_purge_";
    let name = format!("{prefix}{}", std::process::id());
    cleanup(&pool, prefix).await;
    exec(&pool, &format!("CREATE DATABASE \"{name}\"")).await;
    let url = url_for(&admin, &name, None);
    let root = tempfile::tempdir().expect("tempdir");
    let dir = base_dir_for_target(&url, true, Some(root.path())).expect("base dir");

    // One "server": its own pool and wiring on the same database and files.
    let server = |db: banto_storage::Db, attachments: AttachmentsService| {
        let events = event_channel();
        let items = ItemsService::new(db.clone())
            .with_events(events.clone())
            .with_trash();
        let audit = AuditLogService::new(db.clone());
        let trash = TrashWiring::new(TrashParts {
            items: items.clone(),
            resources: AppResources::new(&db, &events),
            attachments,
            // [scaffold:comments] begin
            comments: admin_template_core::comment_wiring::CommentsService::new(db.clone()),
            // [scaffold:comments] end
            audit: audit.clone(),
            events,
            origin: "rest",
        });
        (items, audit, trash)
    };
    let (db, attachments) = open(&url, root.path()).await;
    let (items, audit, trash) = server(db.clone(), attachments.clone());
    let (other_db, other_attachments) = open(&url, root.path()).await;
    let (_, _, other_trash) = server(other_db.clone(), other_attachments);
    let pg = db.as_postgres().expect("a PostgreSQL pool").clone();

    let after = |start: SystemTime, seconds: u64| start + Duration::from_secs(seconds);
    // An item with one attachment, deleted to the trash:
    // `(item id, trash id, attachment id)`.
    let trashed = |name: String| {
        let (items, attachments) = (items.clone(), attachments.clone());
        async move {
            let item = items
                .create(ItemInput {
                    name,
                    price: 1,
                    stock: 1,
                    version: None,
                })
                .await
                .expect("create an item")
                .id;
            let file = attachments
                .upload(NewAttachment {
                    resource: "items".to_string(),
                    resource_id: item.to_string(),
                    file_name: "a.bin".to_string(),
                    created_by: None,
                    bytes: format!("file of {item}").into_bytes(),
                })
                .await
                .expect("upload")
                .id;
            let trash_id = items
                .delete_as(item, None, Some("eve"))
                .await
                .expect("delete to the trash")
                .trash_id
                .expect("a trash id");
            (item, trash_id, file)
        }
    };
    let files_of = |item: i64| {
        let attachments = attachments.clone();
        async move {
            attachments
                .list_for_record("items", &item.to_string())
                .await
                .expect("rows of the record")
                .len()
        }
    };
    // `Some(marked)` while the trash row exists.
    let row = |trash_id: i64| {
        let pg = pg.clone();
        async move {
            sqlx::query_scalar::<_, Option<String>>("SELECT purging_at FROM trash WHERE id = $1")
                .bind(trash_id)
                .fetch_optional(&pg)
                .await
                .expect("read the trash row")
                .map(|purging_at| purging_at.is_some())
        }
    };
    let deleted_before = |trash_id: i64, now: SystemTime, seconds: u64| {
        let pg = pg.clone();
        async move {
            let at = banto_core::datetime::iso8601_utc_from_system_time(
                now - Duration::from_secs(seconds),
            );
            sqlx::query("UPDATE trash SET deleted_at = $1 WHERE id = $2")
                .bind(at)
                .bind(trash_id)
                .execute(&pg)
                .await
                .expect("move deleted_at");
        }
    };
    let listed = || {
        let trash = trash.clone();
        async move {
            let mut ids: Vec<i64> = trash
                .list(ListParams::default())
                .await
                .expect("list")
                .rows
                .into_iter()
                .map(|row| row.id)
                .collect();
            ids.sort_unstable();
            ids
        }
    };
    // `(entity, entity_id, actor, detail)` of the `purge` entries, oldest first.
    let purge_entries = || {
        let audit = audit.clone();
        async move {
            let mut rows = audit
                .list(ListParams::default())
                .await
                .expect("audit list")
                .rows;
            rows.retain(|row| row.action == "purge");
            rows.sort_by_key(|row| row.id);
            rows.into_iter()
                .map(|row| {
                    let detail: serde_json::Value =
                        serde_json::from_str(row.detail.as_deref().expect("a detail")).unwrap();
                    (row.resource, row.entity_id, row.actor_username, detail)
                })
                .collect::<Vec<_>>()
        }
    };

    // --- the admin's purge, a stuck file, and the 24 hours ---
    let (gone, gone_trash, gone_file) = trashed("pg purge gone".to_string()).await;
    let (stuck, stuck_trash, stuck_file) = trashed("pg purge stuck".to_string()).await;
    let (kept, kept_trash, _) = trashed("pg purge kept".to_string()).await;
    // A body that `remove_file` cannot remove: a directory that is not empty.
    let stuck_body = dir.join(stuck_file.to_string());
    std::fs::remove_file(&stuck_body).expect("remove the body");
    std::fs::create_dir(&stuck_body).expect("a directory in its place");
    std::fs::write(stuck_body.join("keep"), b"x").expect("a file inside");
    // The attachments are a day old by then.
    let t0 = after(SystemTime::now(), 25 * HOUR);

    match trash
        .purge_at(&[gone_trash, gone_trash + 100_000], t0)
        .await
    {
        Err(BantoError::NotFound { resource, id }) => {
            assert_eq!(resource, "trash");
            assert_eq!(id, (gone_trash + 100_000).to_string());
        }
        other => panic!("expected NotFound, got {other:?}"),
    }
    assert_eq!(row(gone_trash).await, Some(false), "all or nothing");

    let purged = trash
        .purge_at(&[gone_trash, stuck_trash], t0)
        .await
        .expect("purge");
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 1,
            attachments_pending: 1
        }
    );
    assert_eq!(purged.audit_entity(), "items");
    assert_eq!(purged.audit_entity_id(), None);
    assert_eq!(
        purged.audit_detail(),
        json!({
            "count": 2,
            "ids": [gone, stuck],
            "attachmentsRemoved": 1,
            "attachmentsPending": 1,
        })
    );
    assert_eq!(files_of(gone).await, 0);
    assert!(!dir.join(gone_file.to_string()).exists());
    assert_eq!(files_of(stuck).await, 1);
    assert_eq!(files_of(kept).await, 1);
    assert_eq!(listed().await, [kept_trash]);
    assert!(matches!(
        items.restore(&[gone_trash]).await,
        Err(BantoError::NotFound { .. })
    ));
    assert!(matches!(
        items.restore(&[stuck_trash]).await,
        Err(BantoError::NotFound { .. })
    ));

    // One second short of 24 hours both marked rows stay; at 24 hours the one
    // with nothing left goes and the stuck one stays.
    let early = trash.cleanup(after(t0, DAY - 1)).await;
    assert_eq!(
        early,
        CleanupReport {
            attachments_pending: 1,
            ..CleanupReport::default()
        }
    );
    assert_eq!(row(gone_trash).await, Some(true));
    let at_a_day = trash.cleanup(after(t0, DAY)).await;
    assert_eq!(
        at_a_day,
        CleanupReport {
            finished: 1,
            attachments_pending: 1,
            ..CleanupReport::default()
        }
    );
    assert_eq!(row(gone_trash).await, None);
    assert_eq!(row(stuck_trash).await, Some(true));
    // Nothing new happened in those runs: no entry (the request's own entry
    // is the route's to write).
    assert!(purge_entries().await.is_empty());

    std::fs::remove_dir_all(&stuck_body).expect("remove the directory");
    let unstuck = trash.cleanup(after(t0, DAY + 1)).await;
    assert_eq!(
        unstuck,
        CleanupReport {
            attachments_removed: 1,
            finished: 1,
            ..CleanupReport::default()
        }
    );
    assert_eq!(files_of(stuck).await, 0);
    assert_eq!(row(stuck_trash).await, None);
    assert_eq!(
        purge_entries().await,
        [(
            "trash".to_string(),
            None,
            None,
            json!({ "count": 0, "ids": [], "attachmentsRemoved": 1 })
        )]
    );

    // --- the retention period ---
    let now = after(t0, 2 * DAY);
    let (old, old_trash, _) = trashed("pg purge expired".to_string()).await;
    let (_, edge_trash, _) = trashed("pg purge exactly 30 days".to_string()).await;
    deleted_before(old_trash, now, 30 * DAY + 1).await;
    deleted_before(edge_trash, now, 30 * DAY).await;
    let first = trash.cleanup(now).await;
    assert_eq!(
        first,
        CleanupReport {
            expired: 1,
            attachments_removed: 1,
            ..CleanupReport::default()
        }
    );
    assert_eq!(listed().await, [kept_trash, edge_trash]);
    assert_eq!(files_of(old).await, 0);
    let entries = purge_entries().await;
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!(
        entries[1],
        (
            "items".to_string(),
            Some(old.to_string()),
            None,
            json!({ "count": 1, "ids": [old], "attachmentsRemoved": 1 })
        )
    );
    // The marked row comes back at every clean-up; it is audited once.
    assert_eq!(trash.cleanup(now).await, CleanupReport::default());
    assert_eq!(
        other_trash.cleanup(now).await,
        CleanupReport::default(),
        "the other server finds nothing new either"
    );
    assert_eq!(purge_entries().await.len(), 2);

    // --- two servers at the same moment ---
    let mut expected = vec![];
    for n in 0..10 {
        let (item, trash_id, _) = trashed(format!("pg purge both {n}")).await;
        deleted_before(trash_id, now, 31 * DAY).await;
        expected.push(item);
    }
    let (a, b) = tokio::join!(
        tokio::spawn({
            let trash = trash.clone();
            async move { trash.cleanup(now).await }
        }),
        tokio::spawn({
            let trash = other_trash.clone();
            async move { trash.cleanup(now).await }
        }),
    );
    let (a, b) = (a.expect("join"), b.expect("join"));
    assert!(!a.failed && !b.failed, "{a:?} {b:?}");
    assert_eq!(a.expired + b.expired, expected.len());
    assert_eq!(a.attachments_removed + b.attachments_removed, 10);
    let mut audited: Vec<i64> = Vec::new();
    let mut removed = 0;
    for (_, _, actor, detail) in purge_entries().await.into_iter().skip(2) {
        assert_eq!(actor, None);
        removed += detail["attachmentsRemoved"].as_u64().unwrap();
        audited.extend(
            detail["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_i64().unwrap()),
        );
    }
    audited.sort_unstable();
    assert_eq!(audited, expected, "each expired row is in one entry");
    assert_eq!(removed, 10);
    assert_eq!(listed().await, [kept_trash, edge_trash]);

    // Both again, a day later: every marked row is deleted once, the row
    // deleted exactly 30 days before `now` has expired meanwhile, and the
    // fresh one is still there to restore.
    let entries_before = purge_entries().await.len();
    let later = after(now, DAY);
    let (a, b) = tokio::join!(
        tokio::spawn({
            let trash = trash.clone();
            async move { trash.cleanup(later).await }
        }),
        tokio::spawn({
            let trash = other_trash.clone();
            async move { trash.cleanup(later).await }
        }),
    );
    let (a, b) = (a.expect("join"), b.expect("join"));
    assert!(!a.failed && !b.failed, "{a:?} {b:?}");
    assert_eq!(a.finished + b.finished, 11, "{a:?} {b:?}");
    assert_eq!(a.expired + b.expired, 1, "{a:?} {b:?}");
    assert!(purge_entries().await.len() > entries_before);
    assert_eq!(listed().await, [kept_trash]);
    assert_eq!(
        items.restore(&[kept_trash]).await.expect("restore")[0].id,
        kept
    );
    assert_eq!(files_of(kept).await, 1);

    close(db).await;
    close(other_db).await;
    cleanup(&pool, prefix).await;
    pool.close().await;
}
