//! Reconcile a verified v1 set with the isolated database and read back each copy.
use super::super::{db, save, sync_directory};
use super::{
    attachment_file, body_file_name, check_kind, exact_entries, fail, io, thumb_file_name,
    verify_file, FileInfo, Result,
};
use sqlx::{Connection, PgConnection};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use tokio::fs;

/// Bound to the manifest checked alongside the dump. The caller supplies a
/// private, stable root and a database-specific child derived by the app.
pub struct VerifiedAttachments {
    pub(super) manifest_sha256: String,
    pub(super) source: PathBuf,
    pub(super) count: Option<u64>,
    pub(super) files: Vec<FileInfo>,
}

fn mismatch() -> banto_core::BantoError {
    fail("復元先の添付情報とバックアップが一致しません")
}

impl VerifiedAttachments {
    /// Fingerprint of the complete, validated v1 manifest, including the dump.
    pub fn manifest_sha256(&self) -> &str {
        &self.manifest_sha256
    }

    // Generate disk names from positive DB ids only, never from manifest strings.
    async fn reconcile(&self, conn: &mut PgConnection) -> Result<Vec<String>> {
        let mut tx = conn.begin().await.map_err(db)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // A policy-filtered subset cannot establish that every row was checked.
        sqlx::query("SET LOCAL row_security = off")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let exists: bool =
            sqlx::query_scalar("SELECT pg_catalog.to_regclass('public.attachments') IS NOT NULL")
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if !exists {
            return self.count.is_none().then(Vec::new).ok_or_else(mismatch);
        }
        let mut names = Vec::with_capacity(self.files.len());
        let mut entries = self.files.iter();
        let mut last = None;
        let mut count = 0;
        loop {
            let rows: Vec<(i64, i64, String, bool)> = sqlx::query_as(
                "SELECT id,size_bytes,sha256,has_thumbnail FROM public.attachments
                 WHERE $1::bigint IS NULL OR id > $1 ORDER BY id LIMIT 256",
            )
            .bind(last)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if rows.is_empty() {
                break;
            }
            for (id, size, hash, thumb) in rows {
                let body = entries.next().ok_or_else(mismatch)?;
                let name = body_file_name(id);
                if id <= 0
                    || body.name != format!("attachments/{name}")
                    || size < 0
                    || size as u64 != body.bytes
                    || hash != body.sha256
                {
                    return Err(mismatch());
                }
                names.push(name);
                if thumb {
                    let name = thumb_file_name(id);
                    if entries.next().ok_or_else(mismatch)?.name != format!("attachments/{name}") {
                        return Err(mismatch());
                    }
                    names.push(name);
                }
                count += 1;
                last = Some(id);
            }
        }
        if entries.next().is_some() || count != self.count.unwrap_or(0) {
            return Err(mismatch());
        }
        tx.rollback().await.map_err(db)?;
        Ok(names)
    }

    /// Only publish after checking every copied file. Keep failed attempts
    /// isolated for diagnosis. Never merge into a previously used directory.
    pub async fn restore(&self, conn: &mut PgConnection, destination: Option<&Path>) -> Result<()> {
        let names = self.reconcile(conn).await?;
        match (self.count, destination) {
            (None, None) => Ok(()),
            (Some(_), Some(dir)) => self.copy_verified(dir, &names).await,
            _ => Err(mismatch()),
        }
    }

    /// Recheck an existing isolated pair without copying, creating or repairing files.
    pub async fn verify_restored(
        &self,
        conn: &mut PgConnection,
        destination: Option<&Path>,
    ) -> Result<()> {
        let names = self.reconcile(conn).await?;
        match (self.count, destination) {
            (None, None) => Ok(()),
            (Some(_), Some(dir)) => self.verify_directory(dir, &names).await,
            _ => Err(mismatch()),
        }
    }

    async fn copy_verified(&self, dir: &Path, names: &[String]) -> Result<()> {
        let root = dir
            .parent()
            .filter(|p| p.is_absolute())
            .ok_or_else(mismatch)?;
        check_kind(root, true).await?;
        exact_entries(root, HashSet::new()).await?;
        check_kind(&self.source, true).await?;
        let stage = root.join(".restore-pending");
        fs::create_dir(&stage).await.map_err(io)?;
        for (name, info) in names.iter().zip(&self.files) {
            let path = self.source.join(name);
            check_kind(&path, false).await?;
            let mut remaining = info.bytes;
            let copied = save(
                attachment_file(&path).await?,
                &stage,
                name.clone(),
                &mut remaining,
            )
            .await?;
            if remaining != 0 || copied.sha256 != info.sha256 {
                return Err(mismatch());
            }
        }
        self.verify_directory(&stage, names).await?;
        sync_directory(&stage).await?;
        exact_entries(root, HashSet::from([".restore-pending".to_owned()])).await?;
        fs::rename(stage, dir).await.map_err(io)?;
        sync_directory(root).await
    }

    async fn verify_directory(&self, dir: &Path, names: &[String]) -> Result<()> {
        check_kind(dir, true).await?;
        exact_entries(dir, names.iter().cloned().collect()).await?;
        let mut buf = vec![0; 65536];
        for (name, info) in names.iter().zip(&self.files) {
            verify_file(&dir.join(name), info, &mut buf).await?;
        }
        Ok(())
    }
}
