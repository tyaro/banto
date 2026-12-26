//! Read-only consistency check between the `attachments` rows and the files in
//! `base_dir` (Issue #1333). A row is inserted before its body is written and
//! deleted before its files are removed, so a killed process or a failed
//! cleanup can leave the two apart.
//!
//! [`AttachmentsService::check_files`] never writes, removes or creates
//! anything. It compares names and sizes only: file contents are not read, so
//! a body of the right size with other bytes is not detected.

use std::collections::HashSet;
use std::path::Path;

use banto_core::BantoError;
use banto_storage::Db;

use crate::{io_err, storage_error, AttachmentsService};

/// Which record one attachment row belongs to. Carries no file name: the
/// uploaded name can hold anything, and a report is read and pasted around.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRef {
    pub id: i64,
    pub resource: String,
    pub resource_id: String,
}

/// A body whose length is not the row's `size_bytes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeMismatch {
    pub attachment: AttachmentRef,
    pub recorded: i64,
    pub actual: u64,
}

/// What [`AttachmentsService::check_files`] found. Lists are sorted (rows by
/// id, names by text).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileCheck {
    /// Rows in the table.
    pub row_count: usize,
    /// Whether `base_dir` exists.
    pub directory_exists: bool,
    /// Rows with no body file.
    pub missing_bodies: Vec<AttachmentRef>,
    /// Rows whose body has another length.
    pub size_mismatches: Vec<SizeMismatch>,
    /// Names of body / thumbnail files (`{id}`, `{id}.thumb.jpg`) with no row.
    pub orphan_files: Vec<String>,
    /// Every other entry of `base_dir`: a temporary file a legacy import left
    /// (`*.import-*.tmp`), a sub-directory, something put there by hand. This
    /// service does not use any of them.
    pub unrecognized_names: Vec<String>,
}

pub(crate) const THUMBNAIL_SUFFIX: &str = ".thumb.jpg";

/// The id a body / thumbnail file name belongs to; `None` for a name this
/// service never writes (`007`, `+7`, `7.bak`, ...).
fn id_of_file_name(name: &str) -> Option<i64> {
    let digits = name.strip_suffix(THUMBNAIL_SUFFIX).unwrap_or(name);
    let id: i64 = digits.parse().ok()?;
    (id > 0 && id.to_string() == digits).then_some(id)
}

/// The body's length, or `None` when there is no regular file (followed like a
/// download follows it).
async fn body_len(path: &Path) -> Result<Option<u64>, BantoError> {
    match tokio::fs::metadata(path).await {
        Ok(meta) => Ok(meta.is_file().then_some(meta.len())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_err("添付ファイルを調べられません", err)),
    }
}

impl AttachmentsService {
    /// Every row's id and parent, in id order.
    pub async fn record_refs(&self) -> Result<Vec<AttachmentRef>, BantoError> {
        Ok(self
            .sized_refs()
            .await?
            .into_iter()
            .map(|(attachment, _)| attachment)
            .collect())
    }

    async fn sized_refs(&self) -> Result<Vec<(AttachmentRef, i64)>, BantoError> {
        const SQL: &str =
            "SELECT id, resource, resource_id, size_bytes FROM attachments ORDER BY id";
        let rows: Vec<(i64, String, String, i64)> = match &self.db {
            Db::Sqlite(pool) => sqlx::query_as(SQL).fetch_all(pool).await,
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => sqlx::query_as(SQL).fetch_all(pool).await,
        }
        .map_err(storage_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, resource, resource_id, size)| {
                let attachment = AttachmentRef {
                    id,
                    resource,
                    resource_id,
                };
                (attachment, size)
            })
            .collect())
    }

    /// Compare the rows with the files (see this module's doc comment).
    ///
    /// It may run next to a live server. Whatever looks wrong is looked at a
    /// second time, against rows read again, and only what is still wrong is
    /// reported. An upload or delete in flight at that moment can still show.
    pub async fn check_files(&self) -> Result<FileCheck, BantoError> {
        let rows = self.sized_refs().await?;
        let ids: HashSet<i64> = rows.iter().map(|(row, _)| row.id).collect();

        let mut suspects = Vec::new();
        for (row, size) in &rows {
            let len = body_len(&self.body_path(row.id)).await?;
            if len.is_none_or(|len| i64::try_from(len) != Ok(*size)) {
                suspects.push(row.id);
            }
        }

        let mut report = FileCheck {
            row_count: rows.len(),
            ..FileCheck::default()
        };
        let mut orphans = Vec::new();
        const LIST_FAILED: &str = "添付ファイルのフォルダを読めません";
        match tokio::fs::read_dir(&self.base_dir).await {
            Ok(mut entries) => {
                report.directory_exists = true;
                while let Some(entry) = entries
                    .next_entry()
                    .await
                    .map_err(|err| io_err(LIST_FAILED, err))?
                {
                    let name = entry.file_name();
                    let is_dir = entry
                        .file_type()
                        .await
                        .map_err(|err| io_err(LIST_FAILED, err))?
                        .is_dir();
                    match name.to_str().and_then(id_of_file_name) {
                        Some(id) if !is_dir => {
                            if !ids.contains(&id) {
                                orphans.push((id, name.to_string_lossy().into_owned()));
                            }
                        }
                        _ => report
                            .unrecognized_names
                            .push(name.to_string_lossy().into_owned()),
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(io_err(LIST_FAILED, err)),
        }

        // The second look.
        if !suspects.is_empty() || !orphans.is_empty() {
            let now = self.sized_refs().await?;
            for (row, size) in &now {
                if suspects.binary_search(&row.id).is_err() {
                    continue;
                }
                match body_len(&self.body_path(row.id)).await? {
                    None => report.missing_bodies.push(row.clone()),
                    Some(len) if i64::try_from(len) != Ok(*size) => {
                        report.size_mismatches.push(SizeMismatch {
                            attachment: row.clone(),
                            recorded: *size,
                            actual: len,
                        });
                    }
                    Some(_) => {}
                }
            }
            let now_ids: HashSet<i64> = now.iter().map(|(row, _)| row.id).collect();
            for (id, name) in orphans {
                if !now_ids.contains(&id) && body_len(&self.base_dir.join(&name)).await?.is_some() {
                    report.orphan_files.push(name);
                }
            }
        }
        report.orphan_files.sort();
        report.unrecognized_names.sort();
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{new_attachment, service};

    async fn upload(svc: &AttachmentsService, bytes: &[u8]) -> i64 {
        svc.upload(new_attachment("items", "1", "secret-name", bytes.to_vec()))
            .await
            .unwrap()
            .id
    }

    fn reference(id: i64) -> AttachmentRef {
        AttachmentRef {
            id,
            resource: "items".to_string(),
            resource_id: "1".to_string(),
        }
    }

    fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                (name, std::fs::read(entry.path()).unwrap_or_default())
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn only_the_names_the_service_writes_have_an_id() {
        assert_eq!(id_of_file_name("7"), Some(7));
        assert_eq!(id_of_file_name("7.thumb.jpg"), Some(7));
        for name in ["0", "-1", "+7", "007", "7.bak", "a", ".thumb.jpg", ""] {
            assert_eq!(id_of_file_name(name), None, "{name:?}");
        }
        assert_eq!(id_of_file_name("7.import-1-0.tmp"), None);
    }

    /// Two rows sharing one body by a hard link are not a difference.
    #[tokio::test]
    async fn consistent_rows_and_shared_bodies_report_nothing() {
        let (svc, _dir) = service().await;
        upload(&svc, b"same").await;
        upload(&svc, b"same").await;
        upload(&svc, b"other").await;
        assert_eq!(
            svc.check_files().await.unwrap(),
            FileCheck {
                row_count: 3,
                directory_exists: true,
                ..FileCheck::default()
            }
        );
    }

    #[tokio::test]
    async fn each_difference_is_reported_and_nothing_is_changed() {
        let (svc, _dir) = service().await;
        let missing = upload(&svc, b"missing").await;
        let shorter = upload(&svc, b"shorter").await;
        let healthy = upload(&svc, b"healthy").await;
        std::fs::remove_file(svc.body_path(missing)).unwrap();
        std::fs::write(svc.body_path(shorter), b"cut").unwrap();
        std::fs::write(svc.body_path(900), b"left").unwrap();
        std::fs::write(svc.thumbnail_path(901), b"left").unwrap();
        std::fs::write(svc.base_dir.join("3.import-1-0.tmp"), b"tmp").unwrap();
        std::fs::create_dir(svc.base_dir.join("902")).unwrap();
        let before = (files(&svc.base_dir), svc.record_refs().await.unwrap());

        let report = svc.check_files().await.unwrap();

        assert_eq!(report.row_count, 3);
        assert_eq!(report.missing_bodies, vec![reference(missing)]);
        assert_eq!(
            report.size_mismatches,
            vec![SizeMismatch {
                attachment: reference(shorter),
                recorded: 7,
                actual: 3,
            }]
        );
        assert_eq!(report.orphan_files, ["900", "901.thumb.jpg"]);
        assert_eq!(report.unrecognized_names, ["3.import-1-0.tmp", "902"]);
        assert_eq!(
            (files(&svc.base_dir), svc.record_refs().await.unwrap()),
            before
        );
        assert_eq!(svc.read_body(healthy).await.unwrap().1, b"healthy");
    }

    #[tokio::test]
    async fn a_missing_directory_is_not_created() {
        let (svc, _dir) = service().await;
        assert_eq!(svc.check_files().await.unwrap(), FileCheck::default());
        assert!(!svc.base_dir.exists());

        let id = upload(&svc, b"body").await;
        std::fs::remove_dir_all(&svc.base_dir).unwrap();
        let report = svc.check_files().await.unwrap();
        assert!(!report.directory_exists);
        assert_eq!(report.missing_bodies, vec![reference(id)]);
        assert!(!svc.base_dir.exists());
    }
}
