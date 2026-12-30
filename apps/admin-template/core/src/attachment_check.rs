//! `banto-serve check-attachments` (Issue #1333): count the differences between
//! the attachment rows, their files and their parent records, and say what to
//! do next. It changes nothing: there is no option that removes or repairs.
//!
//! - The database is opened as it is: no migration, no seed, a SQLite file
//!   read-only, and a file that does not exist is an error. A database whose
//!   migration history is not exactly this version's is refused.
//! - The attachments directory is the one a start uses
//!   (`banto_attachments::base_dir_for_target`); it is not created.
//! - No audit row, like the other subcommands that only read
//!   (`verify-pg-backup`, ...).
//!
//! The rows and files are compared by `AttachmentsService::check_files`; the
//! parent records by [`validate_attachment_parent`], so a parent an app adds
//! there is checked here too. A parent that is in the trash (Issue #1361) is
//! not a missing parent, whatever its resource: its attachments wait there
//! with it. The trash is read only after the migration history was found to
//! be this version's, so the table is always there.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use banto_attachments::{AttachmentRef, AttachmentsService, FileCheck};
use banto_core::BantoError;
use banto_storage::Db;

use crate::attachment_wiring::{
    attachment_parent_in_trash, validate_attachment_parent, AttachmentParents,
};
use crate::db::{display_target, is_postgres_url, MIGRATION_SET};
use crate::events::event_channel;
use crate::items::ItemsService;
use crate::resources::AppResources;

/// How many entries of one kind are listed; the rest are only counted.
const LIST_LIMIT: usize = 20;

/// What [`check_attachments`] found.
#[derive(Debug)]
pub struct AttachmentCheck {
    pub files: FileCheck,
    /// Rows whose parent record does not exist.
    pub missing_parents: Vec<AttachmentRef>,
    /// Rows whose parent this app cannot look up (a kind it does not know, an
    /// id it cannot read). Not a difference.
    pub unverifiable_parents: usize,
    /// `BANTO_DB` as it may be shown.
    pub database: String,
    /// The attachments directory; `None` when showing it would show a
    /// `BANTO_DB` that may not be shown.
    pub directory: Option<PathBuf>,
    pub is_postgres: bool,
}

/// Check the database `target` names (`BANTO_DB`'s value). `attachments_root`
/// is `BANTO_ATTACHMENTS_DIR`, used for PostgreSQL only. `Err` means the check
/// could not be made.
pub async fn check_attachments(
    target: &str,
    attachments_root: Option<&Path>,
) -> Result<AttachmentCheck, BantoError> {
    let is_postgres = is_postgres_url(target);
    // Before connecting: a URL that cannot be parsed is refused here, without
    // being quoted.
    let base_dir = banto_attachments::base_dir_for_target(target, is_postgres, attachments_root)?;
    let database = display_target(target);
    let directory = (is_postgres || database == target).then(|| base_dir.clone());
    let db = open_as_it_is(target).await?;
    let outcome = compare(&db, base_dir).await;
    // Windows keeps an open SQLite file locked.
    if let Some(pool) = db.as_sqlite() {
        pool.close().await;
    }
    let (files, missing_parents, unverifiable_parents) = outcome?;
    Ok(AttachmentCheck {
        files,
        missing_parents,
        unverifiable_parents,
        database,
        directory,
        is_postgres,
    })
}

async fn open_as_it_is(target: &str) -> Result<Db, BantoError> {
    if is_postgres_url(target) {
        #[cfg(feature = "postgres")]
        return Db::connect_postgres(target).await;
        #[cfg(not(feature = "postgres"))]
        return Err(BantoError::Other(
            "このビルドは PostgreSQL に対応していません（feature `postgres` が無効）".to_string(),
        ));
    }
    let path = Path::new(target);
    if !tokio::fs::metadata(path)
        .await
        .is_ok_and(|meta| meta.is_file())
    {
        return Err(BantoError::Other(format!(
            "DB のファイル {} がありません（BANTO_DB を確かめてください）",
            display_target(target)
        )));
    }
    // Not `Db::connect_sqlite`: that one creates a missing file and sets the
    // journal mode.
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(path)
        .read_only(true);
    sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map(Db::Sqlite)
        .map_err(banto_storage::storage_error)
}

/// Refuse a database whose tables are not this version's.
async fn require_current_schema(db: &Db) -> Result<(), BantoError> {
    const SQL: &str = "SELECT version, success, checksum FROM _sqlx_migrations ORDER BY version";
    let expected: Vec<(i64, bool, Vec<u8>)> = match db {
        Db::Sqlite(_) => MIGRATION_SET
            .sqlite_migrator()
            .iter()
            .filter(|m| !m.migration_type.is_down_migration())
            .map(|m| (m.version, true, m.checksum.to_vec()))
            .collect(),
        #[cfg(feature = "postgres")]
        Db::Postgres(_) => MIGRATION_SET
            .postgres_history()
            .into_iter()
            .map(|(version, checksum, success)| (version, success, checksum))
            .collect(),
    };
    let applied: Result<Vec<(i64, bool, Vec<u8>)>, sqlx::Error> = match db {
        Db::Sqlite(pool) => sqlx::query_as(SQL).fetch_all(pool).await,
        #[cfg(feature = "postgres")]
        Db::Postgres(pool) => sqlx::query_as(SQL).fetch_all(pool).await,
    };
    let applied = applied.map_err(|err| {
        BantoError::Other(format!(
            "DB の移行の履歴を読めません。このアプリの DB か確かめてください: {err}"
        ))
    })?;
    if applied == expected {
        return Ok(());
    }
    let behind = applied.len() < expected.len() && expected.starts_with(&applied);
    Err(BantoError::Other(if behind {
        "DB の移行が済んでいません。この版のサーバー（またはアプリ）を一度起動してから実行してください"
            .to_string()
    } else {
        "DB の表がこの版と違います（別の版か、別のアプリの DB です）".to_string()
    }))
}

/// Whether the parent record is missing (`Some(true)`), there (`Some(false)`)
/// or cannot be looked up (`None`).
///
/// A parent in the trash - waiting to be restored or being purged - is
/// **there** (Issue #1361): its attachments are kept on purpose, and go with
/// it when it is purged. It is looked up after the parent's own table, so a
/// record deleted between the two looks is seen in the trash; one restored in
/// between is caught by the second look of [`compare`].
async fn parent_is_missing(
    parents: &AttachmentParents,
    row: &AttachmentRef,
) -> Result<Option<bool>, BantoError> {
    match validate_attachment_parent(parents, &row.resource, &row.resource_id).await {
        Ok(()) => Ok(Some(false)),
        Err(BantoError::NotFound { .. }) => Ok(Some(
            !attachment_parent_in_trash(parents, &row.resource, &row.resource_id).await?,
        )),
        Err(BantoError::BadRequest(_) | BantoError::Validation { .. }) => Ok(None),
        Err(err) => Err(err),
    }
}

async fn compare(
    db: &Db,
    base_dir: PathBuf,
) -> Result<(FileCheck, Vec<AttachmentRef>, usize), BantoError> {
    require_current_schema(db).await?;
    let service = AttachmentsService::new(db.clone(), base_dir);
    let files = service.check_files().await?;

    let events = event_channel();
    let parents = AttachmentParents::new(
        ItemsService::new(db.clone()),
        AppResources::new(db, &events),
    );
    let mut seen = HashMap::new();
    let mut suspects = Vec::new();
    let mut unverifiable = 0;
    for row in service.record_refs().await? {
        let key = (row.resource.clone(), row.resource_id.clone());
        let missing = match seen.get(&key) {
            Some(missing) => *missing,
            None => {
                let missing = parent_is_missing(&parents, &row).await?;
                seen.insert(key, missing);
                missing
            }
        };
        match missing {
            Some(true) => suspects.push(row),
            Some(false) => {}
            None => unverifiable += 1,
        }
    }

    // The second look: a record and its attachments may have been deleted
    // while this ran.
    let mut missing_parents = Vec::new();
    if !suspects.is_empty() {
        let now = service.record_refs().await?;
        for row in suspects {
            if now.contains(&row) && parent_is_missing(&parents, &row).await? == Some(true) {
                missing_parents.push(row);
            }
        }
    }
    Ok((files, missing_parents, unverifiable))
}

fn describe(row: &AttachmentRef) -> String {
    format!(
        "id {}（親: {}/{}）",
        row.id,
        row.resource.escape_debug(),
        row.resource_id.escape_debug()
    )
}

/// One kind's entries, the first [`LIST_LIMIT`] of them.
fn list(out: &mut String, title: &str, lines: impl ExactSizeIterator<Item = String>) {
    let count = lines.len();
    if count == 0 {
        return;
    }
    let _ = writeln!(out, "\n{title}: {count} 件");
    for line in lines.take(LIST_LIMIT) {
        let _ = writeln!(out, "  {line}");
    }
    if count > LIST_LIMIT {
        let _ = writeln!(out, "  ほか {} 件", count - LIST_LIMIT);
    }
}

impl AttachmentCheck {
    /// Whether any of the four differences was found. Unrecognized names and
    /// unverifiable parents do not count.
    pub fn has_differences(&self) -> bool {
        !self.files.missing_bodies.is_empty()
            || !self.files.size_mismatches.is_empty()
            || !self.files.orphan_files.is_empty()
            || !self.missing_parents.is_empty()
    }

    /// The report `banto-serve` prints. No uploaded file name is in it.
    pub fn report(&self) -> String {
        let files = &self.files;
        let mut out = String::new();
        let _ = writeln!(out, "添付の点検（読み取りだけ。何も変えていません）");
        let _ = writeln!(out, "DB: {}", self.database);
        if let Some(directory) = &self.directory {
            let note = if files.directory_exists {
                ""
            } else {
                "（このフォルダはありません）"
            };
            let _ = writeln!(out, "添付のフォルダ: {}{note}", directory.display());
        }
        let _ = writeln!(
            out,
            "添付の行: {} 件\n\
             1. 行はあるのに本体が無い: {} 件\n\
             2. 本体の大きさが記録と違う: {} 件\n\
             3. ファイルはあるのに行が無い: {} 件\n\
             4. 親の記録が無い: {} 件\n\
             親を確かめられない（知らない種類など）: {} 件\n\
             中身の照合（SHA-256）はしていません。大きさが同じで中身だけが違うものは分かりません。",
            files.row_count,
            files.missing_bodies.len(),
            files.size_mismatches.len(),
            files.orphan_files.len(),
            self.missing_parents.len(),
            self.unverifiable_parents,
        );
        list(
            &mut out,
            "1. 行はあるのに本体が無い",
            files.missing_bodies.iter().map(describe),
        );
        list(
            &mut out,
            "2. 本体の大きさが記録と違う",
            files.size_mismatches.iter().map(|m| {
                format!(
                    "{} 記録 {} バイト、実際 {} バイト",
                    describe(&m.attachment),
                    m.recorded,
                    m.actual
                )
            }),
        );
        let name = |name: &String| name.escape_debug().to_string();
        list(
            &mut out,
            "3. ファイルはあるのに行が無い",
            files.orphan_files.iter().map(name),
        );
        list(
            &mut out,
            "4. 親の記録が無い",
            self.missing_parents.iter().map(describe),
        );
        list(
            &mut out,
            "参考: 添付の名前の規則に合わないもの（アプリは使いません。食い違いに数えません）",
            files.unrecognized_names.iter().map(name),
        );

        if !self.has_differences() {
            let _ = writeln!(out, "\n食い違いはありません。");
            if self.unverifiable_parents > 0 {
                let _ = writeln!(
                    out,
                    "ただし、親を確かめられない添付が {} 件あります。それらの親の記録があるかは分かりません。",
                    self.unverifiable_parents
                );
            }
            return out;
        }
        let _ = writeln!(out, "\n次にすること:");
        let _ = writeln!(
            out,
            "- 消したり置き換えたりする前に、{}と、添付のフォルダのコピーを取ってください。",
            if self.is_postgres {
                "書き込みを止めて pg_dump での DB の控え"
            } else {
                "アプリとサーバーを止めて DB のファイルのコピー"
            }
        );
        if !files.missing_bodies.is_empty() || !files.size_mismatches.is_empty() {
            let _ = writeln!(
                out,
                "- 1・2: このあいだは、添付込みのバックアップの作成が失敗することがあります（SQLite は必ず失敗します）。\n  \
                 本体の控えから戻すなら、サーバーを止め、控えの大きさと SHA-256 が行の記録と同じことを確かめてから、\n  \
                 ファイルごと置き換えます。今あるファイルを開いて上書きしないでください（同じ中身のほかの添付と\n  \
                 ファイルを共有していて、そちらの中身も変わります）。手順は docs/recipes/database-backup.md にあります。\n  \
                 控えが無ければ、親の記録の画面の添付の欄からその添付を削除すると行が消えます（本体が無くても削除できます）。"
            );
        }
        if !files.orphan_files.is_empty() {
            let _ = writeln!(
                out,
                "- 3: この DB はどの行からも使っていません。サーバーを止めてもう一度点検し、残ったものを、控えを取ってから手で消します。"
            );
            if !self.is_postgres {
                let _ = writeln!(
                    out,
                    "  注意: 同じフォルダにほかの SQLite の DB があると添付のフォルダを共有し、そちらの添付もここに出ます。\n  \
                     消す前に、ほかの DB が使っていないことを確かめてください。"
                );
            }
        }
        if !self.missing_parents.is_empty() {
            let _ = writeln!(
                out,
                "- 4: 親の記録の画面が無いので、API の DELETE /api/attachments/{{id}}（editor 以上）で削除します。"
            );
        }
        let _ = writeln!(
            out,
            "- サーバーが動いているあいだの実行では、保存や削除の途中のものが出ることがあります。もう一度実行して確かめてください。"
        );
        out
    }
}
