//! Standalone dev server for the embedded-server milestone (spec §11): runs
//! the full REST + static stack WITHOUT Tauri, so it can be exercised in
//! any environment - including this repo's containers, which cannot build
//! the `src-tauri` crate because they lack webkit2gtk. This is also a
//! user-facing way to preview LAN mode before the settings-screen toggle
//! (Phase B) wires it into the Tauri app itself.
//!
//! This binary always builds (bins cannot be feature-gated the way a
//! library module can); whether it serves the real frontend or the
//! built-in placeholder page depends on the `embed-ui` feature on
//! `admin_template_core::assets::FrontendAssets`, which is applied
//! internally - this file does not need its own `#[cfg(feature = ...)]`.
//!
//! ```text
//! pnpm --filter admin-template build   # produces apps/admin-template/build
//! cargo run -p admin-template-core --bin banto-serve --features embed-ui
//! ```
//!
//! (Omit `--features embed-ui` to serve the built-in placeholder page
//! instead of the real frontend build - useful for exercising the REST API
//! alone.)
//!
//! Env vars: `PORT` (default `8721`, also when empty; `0` = a free port;
//! surrounding whitespace is ignored), `BANTO_BIND` (an IP address or a host
//! name; an empty value is refused; default `0.0.0.0` when unset, so
//! the LAN-access URLs printed at startup are actually reachable - the
//! Tauri app's default of `127.0.0.1`-only is a setting applied at the
//! settings-screen layer, Phase B, not a property of this dev vehicle),
//! `BANTO_DB` (default `./banto-dev.sqlite3`; a `postgres://`/`postgresql://`
//! URL selects the PostgreSQL backend instead of a SQLite file - the binary
//! must be built `--features postgres` for that to link),
//! `BANTO_ATTACHMENTS_DIR` (required when `BANTO_DB` is PostgreSQL: the root
//! under which each database gets its own attachments subdirectory, Issue
//! #208; ignored for SQLite, whose attachments stay next to the DB file),
//! `BANTO_VIEWER_PUBLIC` (unset, empty, `0` or `false` = off; `1` to
//! seed `server.viewer_public = true` at startup so LAN clients may mint a
//! viewer-public grant session through `POST /api/auth/grant/publicViewer`
//! without logging in - Issue #189, `docs/design/viewer-public-plan.md` §3.1-5,
//! ADR-0012; grants in general: ADR-0017),
//! `BANTO_PG_MAX_CONNECTIONS` (the most connections the PostgreSQL pool opens,
//! 2 to 10000; default `5`, also when empty; surrounding whitespace is ignored;
//! checked but not used for SQLite).
//!
//! Any other value of those four stops the start before the database is
//! opened, naming every wrong one (exit code 2). An address or port that
//! cannot be listened on stops it with what to do next (exit code 1).
//! Issue #1333.
//!
//! ## The first administrator: `banto-serve create-admin`
//!
//! A new database starts in no-login mode with no account (ADR-0034 §5).
//! This server has no local session, and in no-login mode it is read-only and
//! logs nobody in (§6) - so on a new database it refuses to start (unless
//! public viewing is on) and points here:
//!
//! ```text
//! BANTO_DB=./app.sqlite3 banto-serve create-admin --username owner [--display-name NAME] < password.txt
//! ```
//!
//! It creates an administrator account AND requires login, in one transaction,
//! without listening, and exits (0 = done; 1 = no account, no auth setting and
//! no audit row written - the migrations may have been applied; 2 = bad
//! arguments). The password
//! is the first line of standard input - never an argument (process lists and
//! shell histories keep those). Run it with the app and the server stopped.
//! The same command repairs a database the startup refuses for its auth
//! settings. Details: `admin_template_core::first_account` (ADR-0034 §7).
//!
//! ## A backup without a running app: `banto-serve backup --out <path>`
//!
//! ```text
//! BANTO_DB=./app.sqlite3 banto-serve backup --out ./demo.sqlite3
//! ```
//!
//! Writes the built-in backup of `BANTO_DB` (the snapshot plus its attachment
//! files, the file the settings screen makes) to `<path>`, without listening,
//! and exits (0 = written; 1 = not written, nothing left at `<path>`; 2 = bad
//! arguments). `<path>` is never replaced. The app may be running. It applies
//! no migration and no staged restore, and writes one audit row. SQLite only.
//! Details: `admin_template_core::offline_backup` (Issue #1176).
//!
//! ## Checking the attachments: `banto-serve check-attachments`
//!
//! ```text
//! BANTO_DB=./app.sqlite3 banto-serve check-attachments
//! ```
//!
//! Counts the differences between the attachment rows, their files and their
//! parent records, and prints the ids. It reads only: no migration, no seed,
//! nothing created, removed or repaired, no audit row. The server may be
//! running. Exits 0 = no difference; 1 = could not check; 2 = bad arguments;
//! 3 = differences found. PostgreSQL needs `BANTO_ATTACHMENTS_DIR`, as a
//! start does. Details: `admin_template_core::attachment_check` (Issue #1333).
//!
//! `BANTO_VIEWER_PUBLIC` is a dev/e2e entry point: it WRITES the persisted
//! setting (rather than overriding it per-process) because the flag is read live from
//! `SettingsService` by `/api/auth/status` and `/api/auth/grant/publicViewer`, so
//! there is nowhere else for a process-local override to live. Unsetting the
//! variable therefore does NOT turn 閲覧公開 back off - use the settings
//! screen, or a fresh DB. It only ever sets the one flag; `server.enabled`
//! and the bind/port keys are left exactly as they were.
//!
//! ## Stopping
//!
//! Ctrl-C, SIGTERM (`systemctl stop`, `docker stop`) and on Windows also
//! Ctrl-Break, closing the console and a system shutdown take the same way
//! out: no new writes are taken and the accepted ones are waited for, with an
//! upper bound (ADR-0035). The signals, and why SIGHUP and logoff are not
//! among them: `admin_template_core::stop_signal` (Issue #1329).
//!
//! `--features system-metrics` (ON by default, ADR-0013, Issue #185): wires a
//! `SystemMetricsSampler` into the System Info card's `metrics` field. Off
//! (`--no-default-features`), or on an unsupported host, `metrics` is `null`.

// Terminal control for `create-admin` lives with the binary on purpose: it owns
// process-wide state (console mode) and must be called once.
#[path = "banto_serve_parts/password_input.rs"]
mod password_input;
// The checks of `PORT`, `BANTO_BIND`, `BANTO_VIEWER_PUBLIC` and
// `BANTO_PG_MAX_CONNECTIONS` (Issue #1333).
#[path = "banto_serve_parts/server_env.rs"]
mod server_env;

use admin_template_core::assets::FrontendAssets;
use admin_template_core::audit::AuditLogService;
use admin_template_core::backup::BackupService;
use admin_template_core::db::{
    display_target, init_db_from_target_with_pg_max_connections, is_postgres_url,
};
use admin_template_core::events::event_channel;
use admin_template_core::first_account::{create_admin_and_require_login, NewAdmin};
use admin_template_core::first_boot::seed_first_boot_settings;
use admin_template_core::items::ItemsService;
use admin_template_core::offline_backup::backup_to_file;
use admin_template_core::resources::AppResources;
use admin_template_core::rest::{api_router, resources_router, user_auth_state, Services};
use admin_template_core::settings::SettingsService;
use admin_template_core::startup::{self, sqlite_attachments_dir, sqlite_restore_manifest, Wiring};
use admin_template_core::stop_signal::StopSignals;
use admin_template_core::system_info::SystemInfoService;
#[cfg(feature = "system-metrics")]
use admin_template_core::system_metrics::SystemMetricsSampler;
use admin_template_core::users::UsersService;
use banto_attachments::AttachmentsService;
use banto_server::{
    lan_urls_for_bind, static_router, with_security_headers, AuthMode, BoundServer,
};
use std::path::PathBuf;

const DEFAULT_DB_PATH: &str = "./banto-dev.sqlite3";

const USAGE: &str = "使い方:
  banto-serve
      サーバーを起動します（環境変数: BANTO_DB / BANTO_BIND / PORT ほか）。
  banto-serve create-admin --username <名前> [--display-name <表示名>]
      BANTO_DB の DB に管理者のアカウントを作り、同時にログイン必須にします。
      パスワードは、端末からなら非表示で 2 回入力、パイプ・ファイルからなら標準入力の
      1 行目から読みます（引数では受け取りません）。
      アプリとサーバーを止めてから実行してください。
  banto-serve backup --out <出力先のファイル>
      BANTO_DB の DB（SQLite）と、その隣の添付ファイルから、設定画面のバックアップと
      同じ形のファイルを作ります。アプリやサーバーが動いていても実行できます。
      出力先が既にあれば上書きせずに止まります。出力先のフォルダは先に作っておいてください。
  banto-serve check-attachments
      BANTO_DB の DB と添付ファイルの食い違いを数えて id を表示します。読み取りだけで、何も変えません。
      終了コード: 0 = 食い違い無し、1 = 点検できない、2 = 引数の誤り、3 = 食い違いあり。
  banto-serve verify-pg-backup <保管 ID> <復元先 PostgreSQL メジャー版>
      postgres 機能付きビルド専用。BANTO_PG_BACKUP_DIR と BANTO_PG_BACKUP_ID を指定し、
      保存した一式の整合性を検査します。DB への接続や復元は行いません。
  banto-serve check-pg-restore <保管 ID> <復元先 PostgreSQL メジャー版> <DB 用必要容量 MiB>
      ファイル検査後、BANTO_PG_RESTORE_* で指定したローカルの空 DB と空き容量を検査します。
      復元用ロールのパスワードは標準入力で受け取ります。復元は行いません。
  banto-serve restore-pg-isolated <保管 ID> <メジャー版> <DB 用必要容量 MiB> --confirm <空 DB 名>
      信頼済みの隔離コピーを専用 DB と新規の添付先に復元し、全件照合します。切替は行いません。
  banto-serve prepare-pg-cutover <保管 ID> <メジャー版> <DB 用必要容量 MiB> --verified-trial <確認済み試験 DB 名> --confirm <別の空 DB 名>
      試験と同じ保管内容から切替候補を新規復元します。起動・切替は行いません。
  banto-serve safeguard-pg-cutover <保管 ID> <メジャー版> --stopped <現行 DB 名> --candidate <候補 DB 名>
      現行 DB と添付を退避し、候補を再照合します。サービスの停止・切替は行いません。";

#[cfg(feature = "postgres")]
#[derive(Clone, Copy)]
enum TargetOperation<'a> {
    Restore(u64, Option<RestoreConfirmation<'a>>),
    Safeguard {
        current: &'a str,
        candidate: &'a str,
    },
}

#[cfg(feature = "postgres")]
#[derive(Clone, Copy)]
struct RestoreConfirmation<'a> {
    destination: &'a str,
    verified_trial: Option<&'a str>,
}

#[cfg(feature = "postgres")]
async fn check_pg_target(
    major: i32,
    operation: TargetOperation<'_>,
    check: &admin_template_core::backup::postgres::RestoreCheck<'_>,
    set: &admin_template_core::backup::postgres::CompletedBackup,
    attachments: Option<&[u64]>,
) -> Result<(), &'static str> {
    use admin_template_core::pg_restore_target::Target;
    let database = std::env::var("BANTO_PG_RESTORE_DB")
        .map_err(|_| "BANTO_PG_RESTORE_DB を指定してください")?;
    let role = std::env::var("BANTO_PG_RESTORE_USER")
        .map_err(|_| "BANTO_PG_RESTORE_USER を指定してください")?;
    let port = std::env::var("BANTO_PG_RESTORE_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .ok_or("BANTO_PG_RESTORE_PORT を指定してください")?;
    let data = std::env::var_os("BANTO_PG_RESTORE_PGDATA")
        .map(PathBuf::from)
        .ok_or("BANTO_PG_RESTORE_PGDATA を指定してください")?;
    let files = std::env::var_os("BANTO_PG_RESTORE_ATTACHMENTS_DIR").map(PathBuf::from);
    let files = match attachments {
        Some(sizes) => Some((
            files
                .as_deref()
                .ok_or("BANTO_PG_RESTORE_ATTACHMENTS_DIR を指定してください")?,
            sizes,
        )),
        None => None,
    };
    let target = Target {
        database: &database,
        role: &role,
        port,
        major,
    };
    let confirmed = match operation {
        TargetOperation::Restore(_, c) => c.map(|c| c.destination),
        TargetOperation::Safeguard { candidate, .. } => Some(candidate),
    };
    if confirmed.is_some_and(|name| name != database) {
        return Err("確認用の DB 名が復元先と一致しません");
    }
    let secret =
        password_input::restore_password().map_err(|_| "パスワードを読み取れませんでした")?;
    let (budget, confirmation) = match operation {
        TargetOperation::Restore(budget, c) => (budget, c),
        TargetOperation::Safeguard { current, .. } => {
            use admin_template_core::pg_restore_target::Safeguard;
            let path = |name| {
                std::env::var_os(name).map(PathBuf::from).ok_or("BANTO_PG_SAFETY_DIR、BANTO_PG_BIN、BANTO_PG_PASSFILE、BANTO_PG_RESTORE_LOG_DIR を指定してください")
            };
            let current_files = std::env::var_os("BANTO_ATTACHMENTS_DIR").map(PathBuf::from);
            let saved = Safeguard {
                current,
                url: &std::env::var("BANTO_DB").map_err(|_| "現行の BANTO_DB が必要です")?,
                current_files: current_files.as_deref(),
                candidate_files: files.map(|(root, _)| root),
                journal: &path("BANTO_PG_RESTORE_LOG_DIR")?,
                data: &data,
                destination: &path("BANTO_PG_SAFETY_DIR")?,
                bin: &path("BANTO_PG_BIN")?,
                passfile: &path("BANTO_PG_PASSFILE")?,
            }
            .run(&target, &secret, check, set)
            .await?;
            println!(
                "現行データを退避し、候補を再照合しました。退避 ID {}。切替は行っていません。",
                saved.id
            );
            return Ok(());
        }
    };
    let db = target.inspect(&secret).await?;
    let space = db.check_space(&data, budget, files, check.destination)?;
    println!(
        "復元先の接続・権限・主要オブジェクトの有無と容量を確認しました。DB 用必要量 {budget} バイト、空き {} バイト。",
        space.db_available
    );
    if let (Some(free), Some(bytes)) = (space.attachment_available, space.attachment_required) {
        let location = if space.shared_volume {
            "DB と同じドライブ"
        } else {
            "別ドライブ"
        };
        println!("添付の必要量（管理領域の見積もり込み）{bytes} バイト、空き {free} バイト（{location}）。");
    }
    if let Some(confirmation) = confirmation {
        use admin_template_core::pg_restore_target::{IsolatedRestore, VerifiedTrial};
        let logs = std::env::var_os("BANTO_PG_TRIAL_LOG_DIR").map(PathBuf::from);
        let trial_root = std::env::var_os("BANTO_PG_TRIAL_ATTACHMENTS_DIR").map(PathBuf::from);
        let trial = match confirmation.verified_trial {
            Some(name) => Some(VerifiedTrial {
                database: name,
                journal: logs
                    .as_deref()
                    .ok_or("BANTO_PG_TRIAL_LOG_DIR を指定してください")?,
                attachments: trial_root.as_deref(),
            }),
            None => None,
        };
        let path = |name| {
            std::env::var_os(name).map(PathBuf::from)
            .ok_or("BANTO_PG_BIN、BANTO_PG_RESTORE_PASSFILE、BANTO_PG_RESTORE_LOG_DIR を指定してください")
        };
        IsolatedRestore {
            inspected: &db,
            bin: &path("BANTO_PG_BIN")?,
            passfile: &path("BANTO_PG_RESTORE_PASSFILE")?,
            journal: &path("BANTO_PG_RESTORE_LOG_DIR")?,
            data: &data,
            budget,
            attachments: files.map(|(dir, _)| dir),
        }
        .run_with_trial(&target, &secret, check, set, trial.as_ref())
        .await?;
        if trial.is_some() {
            println!("切替候補を新規復元しました。起動・切替は行っていません。");
        } else {
            println!("試験用の隔離 DB の復元と変更履歴の照合が完了しました。切替には使用しないでください。");
        }
        if let Some(count) = set.attachment_count {
            println!("添付 {count} 件と付随するサムネイルを復元し、全件を照合しました。");
        }
    }
    Ok(())
}

#[cfg(feature = "postgres")]
async fn verify_pg_backup(args: &[String], operation: Option<TargetOperation<'_>>) -> i32 {
    use admin_template_core::{backup::postgres::RestoreCheck, db::MIGRATION_SET};
    let [id, major] = args else {
        eprintln!("{USAGE}");
        return 2;
    };
    let (Ok(id), Ok(postgres_major @ 10..)) = (id.parse(), major.parse::<i32>()) else {
        eprintln!("保管 ID は UUID、復元先 PostgreSQL のメジャー版は整数で指定してください");
        return 2;
    };
    let (Some(destination), Some(database_id)) = (
        std::env::var_os("BANTO_PG_BACKUP_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute()),
        std::env::var("BANTO_PG_BACKUP_ID")
            .ok()
            .and_then(|v| v.parse().ok()),
    ) else {
        eprintln!("BANTO_PG_BACKUP_DIR に絶対パス、BANTO_PG_BACKUP_ID に DB 専用の UUID を指定してください");
        return 2;
    };
    let check = RestoreCheck {
        destination: &destination,
        database_id,
        app_id: env!("CARGO_PKG_NAME"),
        app_version: env!("CARGO_PKG_VERSION"),
        migrations: &MIGRATION_SET.postgres_history(),
        postgres_major,
        max_bytes: 8 * 1024 * 1024 * 1024,
    };
    match check.verify_with_attachment_sizes(id).await {
        Ok((result, sizes)) => {
            let attachments = result
                .attachment_count
                .map_or_else(|| "添付対象外".into(), |n| format!("添付 {n} 件"));
            println!(
                "保管 ID {id} のファイル検査に合格しました（{} バイト、{attachments}）。",
                result.payload_bytes
            );
            if matches!(operation, None | Some(TargetOperation::Restore(_, None))) {
                println!("復元は行っていません。");
            }
            if let Some(operation) = operation {
                if let Err(message) = check_pg_target(
                    postgres_major,
                    operation,
                    &check,
                    &result,
                    result.attachment_count.map(|_| sizes.as_slice()),
                )
                .await
                {
                    eprintln!("{message}");
                    return 1;
                }
            }
            0
        }
        Err(err) => {
            eprintln!("ファイル検査に失敗しました。{err}");
            1
        }
    }
}

/// `create-admin`'s arguments. The password is not among them on purpose.
struct CreateAdminArgs {
    username: String,
    display_name: Option<String>,
}

fn parse_create_admin_args(args: &[String]) -> Result<CreateAdminArgs, String> {
    let mut username = None;
    let mut display_name = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let slot = match arg.as_str() {
            "--username" => &mut username,
            "--display-name" => &mut display_name,
            other => return Err(format!("知らない引数です: {other}")),
        };
        match rest.next() {
            Some(value) => *slot = Some(value.clone()),
            None => return Err(format!("{arg} に値がありません")),
        }
    }
    Ok(CreateAdminArgs {
        username: username.ok_or_else(|| "--username が必要です".to_string())?,
        display_name,
    })
}

/// Reads the new admin's password (Issue #866). From a terminal: prompt, echo
/// off, and ask twice (a typo here would lock the only admin out). From a pipe
/// or a file: the first line of stdin, as before (CI and scripts).
fn read_new_password() -> Result<String, String> {
    use crate::password_input as pw;
    if !pw::stdin_is_terminal() {
        return pw::read_password_line(&mut std::io::stdin().lock())
            .map_err(|err| format!("パスワードを読めませんでした: {err}"));
    }
    let (first, second) = pw::read_password_twice_hidden(
        "パスワード（入力は表示されません）: ",
        "パスワード（確認のためもう一度）: ",
    )
    .map_err(|err| {
        format!(
            "パスワードを非表示で読めませんでした: {err}（Git Bash・MSYS などの疑似端末では使えません。\
             PowerShell・cmd・通常の端末で実行するか、パスワードをファイルに書いて < password.txt で渡してください）"
        )
    })?;
    if !pw::confirmation_matches(&first, &second) {
        return Err("2 回の入力が一致しません".to_string());
    }
    Ok(first)
}

/// `banto-serve create-admin` (ADR-0034 §7): no socket, no router. Returns
/// the process exit code.
async fn create_admin(args: &[String], db_target: &str) -> i32 {
    let parsed = match parse_create_admin_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("banto-serve: {message}\n\n{USAGE}");
            return 2;
        }
    };
    let password = match read_new_password() {
        Ok(password) => password,
        Err(message) => {
            eprintln!("banto-serve: {message}。DB には触れていません");
            return 1;
        }
    };
    let password = password.as_str();
    let display_name = parsed.display_name.as_deref().unwrap_or(&parsed.username);
    let created = create_admin_and_require_login(
        db_target,
        NewAdmin {
            username: &parsed.username,
            password,
            display_name,
        },
    )
    .await;
    match created {
        Ok(created) => {
            println!(
                "banto-serve: 管理者のアカウント {} を作り、ログイン必須にしました（DB: {}）",
                created.user.username,
                display_target(db_target)
            );
            if created.seeded {
                println!("banto-serve: 初回起動の既定設定を適用しました");
            }
            0
        }
        Err(err) => {
            // A validation error's own text is generic; the reason is in its
            // field errors (the name is reserved, the password is too short...).
            let reason = match &err {
                banto_core::BantoError::Validation { field_errors } if !field_errors.is_empty() => {
                    field_errors
                        .iter()
                        .map(|field| field.message.as_str())
                        .collect::<Vec<_>>()
                        .join(" / ")
                }
                other => other.to_string(),
            };
            // What the transaction covers, said exactly: the migrations run
            // before it and stay applied (a start would apply them too).
            eprintln!(
                "banto-serve: 管理者のアカウントを作れませんでした: {reason}\n\
                 banto-serve: create-admin としては、アカウント・認証の設定・監査ログを変更していません\
                 （新しい DB の場合、migration は適用済みで、認証の設定の初期値はその migration が入れています）"
            );
            1
        }
    }
}

/// `backup`'s one argument: where to write the file.
fn parse_backup_args(args: &[String]) -> Result<PathBuf, String> {
    let mut out = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--out" => match rest.next() {
                Some(value) if !value.is_empty() => out = Some(PathBuf::from(value)),
                _ => return Err("--out に値がありません".to_string()),
            },
            other => return Err(format!("知らない引数です: {other}")),
        }
    }
    out.ok_or_else(|| "--out が必要です".to_string())
}

/// `banto-serve backup --out <path>` (Issue #1176): no socket, no router.
/// Returns the process exit code.
async fn backup(args: &[String], db_target: &str) -> i32 {
    let out = match parse_backup_args(args) {
        Ok(out) => out,
        Err(message) => {
            eprintln!("banto-serve: {message}\n\n{USAGE}");
            return 2;
        }
    };
    match backup_to_file(db_target, &out).await {
        Ok(done) => {
            let attachments = match done.info.attachment_count {
                Some(count) => format!("添付 {count} 件を含む"),
                None => "添付は含まない".to_string(),
            };
            println!(
                "banto-serve: バックアップを {} に作りました（{} バイト、{attachments}。DB: {}）",
                out.display(),
                done.info.size_bytes,
                display_target(db_target)
            );
            if let Some(err) = done.audit_error {
                eprintln!(
                    "banto-serve: バックアップは作りましたが、監査ログには記録できませんでした: {err}"
                );
            }
            0
        }
        Err(err) => {
            eprintln!(
                "banto-serve: バックアップを作れませんでした: {err}\n\
                 banto-serve: 出力先には何も残していません"
            );
            1
        }
    }
}
// [scaffold:attachments-check] begin
/// `banto-serve check-attachments` (Issue #1333): no socket, no router, no
/// write. Returns the process exit code.
async fn check_attachments(args: &[String], db_target: &str) -> i32 {
    if let Some(other) = args.first() {
        eprintln!("banto-serve: 知らない引数です: {other}\n\n{USAGE}");
        return 2;
    }
    let root = std::env::var_os("BANTO_ATTACHMENTS_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    match admin_template_core::attachment_check::check_attachments(db_target, root.as_deref()).await
    {
        Ok(check) => {
            print!("{}", check.report());
            if check.has_differences() {
                3
            } else {
                0
            }
        }
        Err(err) => {
            eprintln!("banto-serve: 添付を点検できませんでした: {err}");
            1
        }
    }
}
// [scaffold:attachments-check] end

/// Prints a line of the stop sequence. `println!` / `eprintln!` panic when the
/// output is gone (a closed console, a pipe whose reader ended), and that would
/// skip the stop itself (Issue #1329): here a failed write is ignored.
fn print_on_stop(mut out: impl std::io::Write, line: std::fmt::Arguments<'_>) {
    let _ = writeln!(out, "banto-serve: {line}");
}

#[tokio::main]
async fn main() {
    let db_path = std::env::var("BANTO_DB").unwrap_or_else(|_| DEFAULT_DB_PATH.to_string());
    // The CLI comes before everything a server start does: it must not apply
    // a staged restore, and it runs before the checks that stop a startup
    // (it is the way out of them).
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {}
        Some("create-admin") => std::process::exit(create_admin(&args[1..], &db_path).await),
        Some("backup") => std::process::exit(backup(&args[1..], &db_path).await),
        // [scaffold:attachments-check] begin
        Some("check-attachments") => {
            std::process::exit(check_attachments(&args[1..], &db_path).await)
        }
        // [scaffold:attachments-check] end
        #[cfg(feature = "postgres")]
        Some("verify-pg-backup") => std::process::exit(verify_pg_backup(&args[1..], None).await),
        #[cfg(feature = "postgres")]
        Some("safeguard-pg-cutover") => {
            let op = match args.as_slice() {
                [_, _, _, stopped, current, flag, candidate]
                    if stopped == "--stopped"
                        && flag == "--candidate"
                        && current != candidate
                        && !current.is_empty() =>
                {
                    TargetOperation::Safeguard { current, candidate }
                }
                _ => {
                    eprintln!("{USAGE}");
                    std::process::exit(2);
                }
            };
            std::process::exit(verify_pg_backup(&args[1..3], Some(op)).await)
        }
        #[cfg(feature = "postgres")]
        Some("check-pg-restore" | "restore-pg-isolated" | "prepare-pg-cutover") => {
            let confirmation = match args.as_slice() {
                [cmd, _, _, _] if cmd == "check-pg-restore" => None,
                [cmd, _, _, _, flag, name]
                    if cmd == "restore-pg-isolated" && flag == "--confirm" =>
                {
                    Some(RestoreConfirmation {
                        destination: name,
                        verified_trial: None,
                    })
                }
                [cmd, _, _, _, trial, previous, flag, name]
                    if cmd == "prepare-pg-cutover"
                        && trial == "--verified-trial"
                        && flag == "--confirm"
                        && previous != name
                        && !previous.is_empty() =>
                {
                    Some(RestoreConfirmation {
                        destination: name,
                        verified_trial: Some(previous),
                    })
                }
                _ => {
                    eprintln!("{USAGE}");
                    std::process::exit(2);
                }
            };
            let Some(budget) = args
                .get(3)
                .and_then(|v| v.parse::<u64>().ok())
                .and_then(|n| n.checked_mul(1024 * 1024))
                .filter(|&n| n > 0)
            else {
                eprintln!("{USAGE}");
                std::process::exit(2);
            };
            std::process::exit(
                verify_pg_backup(
                    &args[1..3],
                    Some(TargetOperation::Restore(budget, confirmation)),
                )
                .await,
            )
        }
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return;
        }
        Some(other) => {
            eprintln!("banto-serve: 知らない引数です: {other}\n\n{USAGE}");
            std::process::exit(2);
        }
    }

    // Issue #1333: checked here, before the database is opened and before a
    // staged restore is applied. All wrong values are named at once.
    let env = server_env::parse(
        std::env::var_os("PORT").as_deref(),
        std::env::var_os("BANTO_BIND").as_deref(),
        std::env::var_os("BANTO_VIEWER_PUBLIC").as_deref(),
        std::env::var_os("BANTO_PG_MAX_CONNECTIONS").as_deref(),
    );
    let server_env::ServerEnv {
        port,
        bind,
        viewer_public: seed_viewer_public,
        pg_max_connections,
    } = match env {
        Ok(env) => env,
        Err(errors) => {
            for error in errors {
                eprintln!("banto-serve: {error}");
            }
            eprintln!("banto-serve: 環境変数を直してから起動してください（DB には触れていません）");
            std::process::exit(2);
        }
    };

    // What stops THIS entry point's start - and so what a restore candidate
    // is held to before it is swapped in (ADR-0034 §9).
    let wiring = Wiring::Headless { seed_viewer_public };

    let db_path_buf = PathBuf::from(&db_path);

    // Apply any staged restore (spec M17) BEFORE `init_db`/the pool is
    // created - see `BackupService::apply_pending_restore_at_startup`'s doc
    // comment for why this must run first. Best-effort at the top level:
    // a restore that was not applied must not prevent the server from
    // starting at all (the old db and its attachment files are left untouched
    // or put back - `StartupRestoreError::NotApplied`). The one exception is
    // `StartupRestoreError::Unrecovered`, which stops the start below.
    //
    // V2 (backup owner decision D3): the startup restore is a SQLite-file-only
    // concept. When `BANTO_DB` is a `postgres://`/`postgresql://` URL the whole
    // backend is Postgres, so there is no db FILE to swap and `db_path` is a
    // connection string, not a path - skip entirely rather than let it probe
    // for a `restore-pending.sqlite3` next to a URL. The same
    // `db::is_postgres_url` rule drives `init_db_from_target` below, so the two
    // never disagree on which backend is in play.
    let applied_restore = if is_postgres_url(&db_path) {
        None
    } else {
        // ADR-0034 §9: before anything is swapped, the candidate's migration
        // history is checked against this app's migrations, and the checks
        // that stop a startup (`startup::check`, this server's listening
        // condition included) are run on it - a refused candidate leaves the
        // current database in place.
        // Issue #1162: a backup that carries attachment files puts them back
        // into the attachments directory together with the database.
        match BackupService::apply_pending_restore_at_startup_with_attachments(
            &db_path_buf,
            &sqlite_restore_manifest(wiring),
            sqlite_attachments_dir(&db_path_buf).as_deref(),
        )
        .await
        {
            Ok(applied) => applied,
            // A restore that stopped half-way and could not be undone: the
            // attachments directory may not belong to the database. Do not
            // serve from that state (Codex review of #1164) - stop like the
            // other refused starts; the next start tries the recovery again.
            Err(err) if err.must_stop_startup() => {
                eprintln!("banto-serve: 起動できません: {err}");
                std::process::exit(1);
            }
            Err(err) => {
                eprintln!("banto-serve: 起動時のリストア適用に失敗しました: {err}");
                None
            }
        }
    };

    // V2 PR3: `init_db_from_target` selects the backend from `BANTO_DB`'s
    // value - a `postgres://`/`postgresql://` URL runs on PostgreSQL, anything
    // else is a SQLite file path (the default). Either way it returns a
    // backend-agnostic `banto_storage::Db`; every service constructor takes
    // `Db`. (The staged-restore step above is SQLite-file-only; against a
    // Postgres target `db_path_buf` simply names no pending-restore file.)
    // A database that cannot be opened (a pre-v8 one among them) stops the
    // start with one message and exit code 1, like the checks below - not a
    // panic (Issue: v8 pre-release check, #757).
    let db = match init_db_from_target_with_pg_max_connections(&db_path, pg_max_connections).await {
        Ok(db) => db,
        Err(err) => {
            eprintln!("banto-serve: 起動できません: {err}");
            std::process::exit(1);
        }
    };

    let events = event_channel();
    // The resources added by `pnpm banto add resource` (none in the template).
    let resources = AppResources::new(&db, &events);
    let items = ItemsService::new(db.clone())
        .with_events(events.clone())
        .with_trash();
    let settings = SettingsService::new(db.clone());
    // ADR-0034 §4: the grants' fixed ids are reserved as account names (the
    // built-in `admin` always is).
    let users = UsersService::new(db.clone())
        .with_permission_catalog(admin_template_core::permission_catalog())
        .with_reserved_usernames(startup::reserved_usernames(&settings));
    // D1-a (display-preset-plan.md, Issue #190 prep): seed
    // `FIRST_BOOT_SETTINGS` before any `auth_config`/`server_config` read
    // below, so a display-preset app's seeded `auth.disabled = true` (say)
    // takes effect on the very first launch. No-op today: the const ships
    // empty.
    //
    // A seed that could not be written STOPS the start (cross-review of PR
    // #865). Going on without it would leave the database unseeded and
    // unmarked: a later start would then seed over whatever was saved in
    // between - a preset's `auth.disabled = true` over a lock-down. The
    // restore check treats the same failure as "could not check"
    // (`startup::prepare_like_a_startup`), so a start and a candidate agree.
    match seed_first_boot_settings(&settings).await {
        Ok(true) => println!("banto-serve: 初回起動の既定設定を適用しました"),
        Ok(false) => {}
        Err(err) => {
            eprintln!(
                "banto-serve: 起動できません: 初回起動の既定設定を書き込めませんでした: {err}"
            );
            std::process::exit(1);
        }
    }
    // Issue #189: write 閲覧公開 on when asked - before the check below, which
    // reads the STORED flag (no login + no public viewing = this server does
    // not start). The check never takes the variable's word for it: the grant
    // route judges by the stored flag, so if this write fails on a no-login
    // database the start stops instead of listening with no way in. The
    // restore check makes the same write on its working copy
    // (`startup::seed_viewer_public`, one function for both), and goes on
    // after a failed write the same way: the stored value decides.
    if seed_viewer_public {
        if let Err(err) = startup::seed_viewer_public(&settings).await {
            eprintln!("banto-serve: 閲覧公開設定の保存に失敗しました: {err}");
        }
    }
    // ADR-0034 §2/§4/§5/§6: the checks that stop a startup, after the
    // migrations and the seed. A database that fails them is not repaired
    // here - the message names the cause and the remedy (`create-admin`).
    // The SAME function is run on a restore candidate before the swap
    // (`sqlite_restore_manifest`, §9).
    //
    // This server always listens, so the check includes "may it listen":
    // in no-login mode without public viewing it stops here, before any
    // socket is opened (§6-3).
    let started = match startup::check(&db, wiring).await {
        Ok(found) => found,
        Err(err) => {
            eprintln!("banto-serve: 起動できません: {err}");
            std::process::exit(1);
        }
    };
    // [scaffold:config-drafts] begin
    // Config drafts (Issue #938, config-draft-publish-design §4.3): the app's
    // targets, each seeded at version 0 the first time - after the migrations
    // and the checks above. A failure stops the start: without the published
    // rows every write of a target would fail later.
    let config_drafts = match admin_template_core::open_config_drafts(&db).await {
        Ok(service) => service,
        Err(err) => {
            eprintln!("banto-serve: 起動できません: 設定の対象を用意できませんでした: {err}");
            std::process::exit(1);
        }
    };
    // [scaffold:config-drafts] end
    // Message overrides (Issue #1266, ADR-0044): the service checks every
    // save against the standard texts built into this binary. A failure here
    // is a broken build (`messages/*.json`), not a state of the database.
    let message_overrides = match admin_template_core::open_message_overrides(&db) {
        Ok(service) => service,
        Err(err) => {
            eprintln!("banto-serve: 起動できません: 標準の文言を読めませんでした: {err}");
            std::process::exit(1);
        }
    };
    // Issue #1162: with the attachments directory, a backup carries the files
    // its `attachments` rows point at. (PostgreSQL: the service refuses every
    // operation, and `db_path` is a URL - no directory to hand over.)
    let backup = BackupService::new(db_path_buf.clone(), db.clone())
        .with_migrations(sqlite_restore_manifest(wiring))
        .with_attachments_dir(if is_postgres_url(&db_path) {
            None
        } else {
            sqlite_attachments_dir(&db_path_buf)
        });
    // M20 attachments (spec docs/design/attachments-plan.md §3.3): base_dir is the
    // directory `banto_attachments::base_dir_for_target` picks (Issue #208):
    // - SQLite: the DB file's own parent directory + `attachments` (same
    //   sibling-directory convention as `backups/`), exactly as before.
    //   `BANTO_ATTACHMENTS_DIR` does not apply.
    // - PostgreSQL: `BANTO_ATTACHMENTS_DIR` is required, and each database
    //   gets its own subdirectory keyed by host/port/database name (never the
    //   credentials). Unset -> refuse to start rather than invent a location.
    //   Files an older version wrote under the credential-bearing path
    //   derived from the URL are copied over (verified by sha256, originals
    //   never touched) on every start while that old directory exists.
    // Nothing printed here may contain `db_path` itself: it carries the
    // connection credentials.
    let attachments_root = std::env::var_os("BANTO_ATTACHMENTS_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let attachments_on_postgres = is_postgres_url(&db_path);
    if !attachments_on_postgres && attachments_root.is_some() {
        eprintln!(
            "banto-serve: BANTO_ATTACHMENTS_DIR は PostgreSQL のときだけ使います。SQLite の添付は DB ファイルの隣の attachments に保存します"
        );
    }
    let attachments_base_dir = match banto_attachments::base_dir_for_target(
        &db_path,
        attachments_on_postgres,
        attachments_root.as_deref(),
    ) {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("banto-serve: 起動できません: {err}");
            std::process::exit(1);
        }
    };
    if attachments_on_postgres {
        println!(
            "banto-serve: 添付ファイルの保存先: {}",
            attachments_base_dir.display()
        );
        match AttachmentsService::new(db.clone(), attachments_base_dir.clone())
            .import_legacy_files(&banto_attachments::legacy_base_dir(&db_path))
            .await
        {
            Ok(report) if report.is_noteworthy() => {
                println!(
                    "banto-serve: 旧保存先（作業ディレクトリ下の、接続 URL から作られた postgres: で始まるディレクトリ）からの添付の移行: \
                     コピー {} 件 / 移行済み {} 件 / 新しい保存先に内容の違うファイルがある {} 件 / 旧保存先に無い {} 件 / 別の DB のファイル {} 件 / 失敗 {} 件 / サムネイルのコピー {} 件 / サムネイルの失敗 {} 件。\
                     旧保存先のファイルは消していません",
                    report.copied,
                    report.already_present,
                    report.existing_mismatched,
                    report.missing,
                    report.mismatched,
                    report.failed,
                    report.thumbnails_copied,
                    report.thumbnails_failed
                );
            }
            Ok(_) => {}
            Err(err) => eprintln!("banto-serve: 旧保存先からの添付の移行に失敗しました: {err}"),
        }
    }
    #[cfg(feature = "postgres")]
    let pg_backup_attachments = Some(attachments_base_dir.clone());
    let attachments = AttachmentsService::new(db.clone(), attachments_base_dir);
    #[cfg(feature = "postgres")]
    let backup = if let (banto_storage::Db::Postgres(pool), Some(dest)) = (
        &db,
        std::env::var_os("BANTO_PG_BACKUP_DIR").filter(|v| !v.is_empty()),
    ) {
        use admin_template_core::backup::postgres::PostgresBackup;
        let configure = async {
            let required = |key: &str| {
                std::env::var_os(key)
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .ok_or_else(|| format!("{key} に絶対パスを指定してください"))
            };
            let Some(database_id) = std::env::var("BANTO_PG_BACKUP_ID")
                .ok()
                .and_then(|v| v.parse().ok())
            else {
                return Err(
                    "BANTO_PG_BACKUP_ID にデータベース専用の UUID を指定してください".to_string(),
                );
            };
            let worker = PostgresBackup {
                pool: pool.clone(),
                destination: PathBuf::from(dest),
                attachments: pg_backup_attachments,
                bin_dir: required("BANTO_PG_BIN")?,
                passfile: required("BANTO_PG_PASSFILE")?,
                database_id,
                app_id: env!("CARGO_PKG_NAME").to_string(),
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                max_bytes: 8 * 1024 * 1024 * 1024,
                timeout: std::time::Duration::from_secs(1800),
            };
            backup
                .clone()
                .with_postgres_backup(worker)
                .await
                .map_err(|e| e.to_string())
        };
        match tokio::time::timeout(std::time::Duration::from_secs(5), configure).await {
            Ok(Ok(configured)) => configured,
            result => {
                let reason = match result {
                    Ok(Err(reason)) => reason,
                    _ => "設定の確認がタイムアウトしました".to_string(),
                };
                eprintln!("banto-serve: PostgreSQL バックアップのみ無効にします。{reason}");
                backup
            }
        }
    } else {
        backup
    };
    let system_info = SystemInfoService::new(db.clone());
    // ADR-0013 (Issue #185): the sampler is stateful (CPU% needs a delta
    // between refreshes, see `SystemMetricsSampler::sample`'s doc comment),
    // so it is built once here and shared - same lifetime as `system_info`
    // above. Type-erased into a `MetricsProbe` closure because
    // `admin_template_core::rest::Services`/`banto_server::routes::system_info_router`
    // do not depend on `sysinfo` and do not know this feature exists.
    #[cfg(feature = "system-metrics")]
    let metrics: Option<banto_server::routes::MetricsProbe> = {
        let sampler = SystemMetricsSampler::new();
        Some(std::sync::Arc::new(move || sampler.sample()))
    };
    #[cfg(not(feature = "system-metrics"))]
    let metrics: Option<banto_server::routes::MetricsProbe> = None;
    let audit = AuditLogService::new(db);
    // Credential verifier from `admin_template_core::rest` (spec §8.2),
    // backed by `UsersService`'s argon2id-hashed accounts - replaces the old
    // fixed admin/admin check that used to live here directly. Also records
    // `login`/`login_failed` audit entries (spec M14), and re-checks the
    // account on every request so deleting/demoting/re-keying it ends its
    // sessions (Issue #204).
    // ADR-0034 §3: the built-in row's id, read once above by `kind`, is the
    // `actor_id` of every session marked `audit_as_builtin_admin`.
    // (`None` only for a migration set without `users` - ADR-0042 段 B6c;
    // the sessions then carry no `actor_id`.)
    let auth = user_auth_state(users.clone(), audit.clone());
    let auth = match &started.users {
        Some(startup_users) => auth.with_builtin_admin_id(startup_users.builtin_admin_id),
        None => auth,
    };
    // ADR-0034 §6: the stored auth mode, mirrored before the first request.
    // In no-login mode no account logs in and no account token is accepted:
    // what reaches this server is public viewing (read-only, plus the
    // viewer's own UI settings) and the grants a derived app registered.
    // Nothing changes the stored mode while this process runs (the setting
    // has no REST route), so it is mirrored once.
    let auth_mode = if started.auth.disabled {
        AuthMode::NoLogin
    } else {
        AuthMode::LoginRequired
    };
    auth.switch_auth_mode(auth_mode);

    // Spec M17: record `restore_applied` now that a real `AuditLogService`
    // exists - `apply_pending_restore_at_startup` itself cannot do this (it
    // runs before any pool/audit service exists at all).
    if let Some(applied) = applied_restore {
        // No caller exists at startup: the row has no actor.
        banto_server::routes::record_write_as(
            &audit,
            None,
            "rest",
            "restore_applied",
            "backups",
            None,
            Some(serde_json::json!({
                "preRestoreBackupFileName": applied.pre_restore_backup_file_name,
                "restoredAttachmentCount": applied.restored_attachment_count,
            })),
        )
        .await;
        println!(
            "banto-serve: 起動時にリストアを適用しました（適用前の自動バックアップ: {}）",
            applied.pre_restore_backup_file_name
        );
    }

    // Startup prune (spec M14: "サーバ起動時に1回 + list実行時に軽く" - see
    // `audit_log_list`'s doc comment in `rest.rs` for why no dedicated
    // background task is needed beyond this plus that opportunistic prune).
    // Best-effort: a prune failure here must not stop the server from
    // starting.
    match settings.audit_config().await {
        Ok(config) => {
            if let Err(err) = audit
                .prune(config.retention_days, config.retention_rows)
                .await
            {
                eprintln!("banto-serve: 起動時の監査ログの剪定に失敗しました: {err}");
            }
        }
        Err(err) => eprintln!("banto-serve: 監査ログの保持設定の読み取りに失敗しました: {err}"),
    }

    // `with_security_headers` (spec improvements §2.4) wraps LAST/outermost
    // so every response - static UI, `/api/*` JSON, and SSE alike - gets
    // the baseline security headers, regardless of which inner router
    // produced it.
    let added_resources = resources_router(resources.clone(), audit.clone(), auth.clone());
    // [scaffold:config-drafts] begin
    // `/api/config/*` (Issue #938), next to `api_router` like the added
    // resources.
    let added_resources = added_resources.merge(admin_template_core::rest::config_router(
        config_drafts,
        audit.clone(),
        auth.clone(),
        events.clone(),
    ));
    // [scaffold:config-drafts] end
    // [scaffold:comments] begin
    // `/api/comments*` (Issue #1365), next to `api_router` too.
    let added_resources = added_resources.merge(admin_template_core::rest::comments_api_router(
        admin_template_core::comment_wiring::CommentsService::new(resources.db().clone()),
        admin_template_core::comment_wiring::CommentParents::new(items.clone(), resources.clone()),
        audit.clone(),
        auth.clone(),
        events.clone(),
    ));
    // [scaffold:comments] end
    // `/api/message-overrides*` (Issue #1266), next to `api_router` too.
    let added_resources =
        added_resources.merge(admin_template_core::rest::message_overrides_api_router(
            message_overrides,
            audit.clone(),
            auth.clone(),
        ));
    // The trash (Issue #1361): the one wiring the `/api/trash/*` routes call.
    // Its clean-up runs apart from the start - once now, then when a row goes
    // into the trash (`TrashWiring::run`) - so it can neither delay nor stop
    // the start. Subscribed here, before the listener opens.
    let trash = admin_template_core::trash_wiring::TrashWiring::new(
        admin_template_core::trash_wiring::TrashParts {
            // [scaffold:items] begin
            items: items.clone(),
            // [scaffold:items] end
            resources: resources.clone(),
            // [scaffold:attachments] begin
            attachments: attachments.clone(),
            // [scaffold:attachments] end
            // [scaffold:comments] begin
            comments: admin_template_core::comment_wiring::CommentsService::new(
                resources.db().clone(),
            ),
            // [scaffold:comments] end
            audit: audit.clone(),
            events: events.clone(),
            origin: "rest",
        },
    );
    tokio::spawn(trash.clone().run(events.subscribe()));
    let added_resources = added_resources.merge(admin_template_core::rest::trash_api_router(
        trash,
        audit.clone(),
        auth.clone(),
    ));
    let settings_for_messages = settings.clone();
    let backup_shutdown = backup.clone();
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics,
        resources,
    };
    let app = with_security_headers(
        api_router(services, auth, events)
            .merge(added_resources)
            .merge(static_router::<FrontendAssets>()),
    );

    // Issue #1329: the handlers are installed before the listener opens, so no
    // signal is missed once the server can accept a write.
    let stop_signals =
        StopSignals::register().expect("banto-serve: could not register the stop signal handlers");

    // Bound here rather than through `banto_server::start`, so that the kind
    // of a failure is known (Issue #1333). The address text is the same one
    // `banto_server::bind` makes. Nothing runs in the background yet: a backup
    // starts only from a request.
    let server = match tokio::net::TcpListener::bind(format!("{bind}:{port}"))
        .await
        .map_err(|err| server_env::bind_failure_message(&bind, port, &err))
        .and_then(|listener| {
            BoundServer::from_listener(listener)
                .map_err(|err| format!("banto-serve: 起動できません: {err}"))
        }) {
        Ok(bound) => bound.serve(app),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    };

    // Issue #208: never print the connection credentials.
    println!("banto-serve: DB at {}", display_target(&db_path));
    println!("banto-serve: listening at:");
    // Issue #216: scope the printed URLs to `bind` (a loopback `BANTO_BIND`
    // override must not print a LAN URL nobody outside this machine can
    // reach), same fix as the Tauri settings screen's `build_status`.
    for url in lan_urls_for_bind(&bind, server.local_addr().port()) {
        println!("  {url}");
    }
    if started.auth.disabled {
        println!(
            "banto-serve: no-login mode - nobody can log in and nothing can be changed over the network. \
             To manage this server, stop it and run `banto-serve create-admin`"
        );
    }
    // What is stored, not what was asked for: the grant route reads the
    // setting, and the `BANTO_VIEWER_PUBLIC` write above may have failed.
    match settings_for_messages.server_config().await {
        Ok(config) if config.viewer_public => println!(
            "banto-serve: public viewing is ENABLED - POST /api/auth/grant/publicViewer will hand out anonymous viewer sessions"
        ),
        Ok(_) if seed_viewer_public => eprintln!(
            "banto-serve: BANTO_VIEWER_PUBLIC=1 was given, but public viewing is NOT enabled (the setting could not be saved)"
        ),
        Ok(_) => {}
        Err(err) => eprintln!("banto-serve: サーバー設定の読み取りに失敗しました: {err}"),
    }
    println!("banto-serve: press Ctrl-C to stop");

    let signal = stop_signals.wait().await;
    print_on_stop(
        std::io::stdout(),
        format_args!("shutting down ({})", signal.name()),
    );
    backup_shutdown.stop_postgres_backups();
    // Issue #793 / ADR-0035: the stop waits (with an upper bound) for the
    // writes that were accepted. What is still running then ends with the
    // process - a database transaction is either committed or rolled back.
    let (stopped, drained) = tokio::join!(
        server.stop(),
        tokio::time::timeout(
            banto_server::DETACHED_WRITES_STOP_TIMEOUT,
            backup_shutdown.drain_postgres_backups()
        )
    );
    if let Some(remaining) = stopped.remaining() {
        print_on_stop(
            std::io::stderr(),
            format_args!("{} write(s) were still running at exit", remaining.count()),
        );
    }
    if drained.is_err() {
        print_on_stop(
            std::io::stderr(),
            format_args!(
                "バックアップの完了を確認できません。再起動後に保存先と監査記録を確認してください"
            ),
        );
        // Tokio runtime teardown itself can wait indefinitely for blocked
        // filesystem work. The server's shutdown budget is already spent.
        std::process::exit(1);
    }
}
