//! Read-only checks for the local operator (postgresql-operations-design §5).
//! A digest in the same directory detects damage, not an untrusted producer.
//! Require a private, stable source and recheck the staged copy before restore.
use super::{attachment_file, fail, io, CompletedBackup, FileInfo, Index, Manifest, Result};
use crate::backup::embedded::{body_file_name, sha256_hex, thumb_file_name};
use banto_core::datetime::{is_iso_date, is_iso_time};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, path::Path};
use tokio::{fs, io::AsyncReadExt};
use uuid::Uuid;

/// Trusted local configuration. No connection, credentials or tools are needed.
pub struct RestoreCheck<'a> {
    pub destination: &'a Path,
    pub database_id: Uuid,
    pub app_id: &'a str,
    pub app_version: &'a str,
    pub postgres_major: i32,
    pub migrations: &'a [(i64, Vec<u8>, bool)],
    pub max_bytes: u64,
}

mod restore;
#[cfg(test)]
mod tests;
pub use restore::VerifiedAttachments;

fn valid_utc(value: &str) -> bool {
    value.len() == 19
        && value.is_ascii()
        && value.as_bytes()[10] == b' '
        && value.as_bytes()[16] == b':'
        && is_iso_date(&value[..10])
        && is_iso_time(&value[11..16])
        && value[17..].bytes().all(|b| b.is_ascii_digit())
        && &value[17..] < "60"
}

fn invalid() -> banto_core::BantoError {
    fail("バックアップの構成または管理情報が不正です")
}

async fn check_kind(path: &Path, directory: bool) -> Result<()> {
    let meta = fs::symlink_metadata(path).await.map_err(io)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            // FILE_ATTRIBUTE_REPARSE_POINT
            return Err(invalid());
        }
    }
    if (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(invalid());
    }
    Ok(())
}

async fn json<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> Result<T> {
    check_kind(path, false).await?;
    let mut bytes = Vec::new();
    attachment_file(path)
        .await?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(io)?;
    if bytes.len() as u64 > limit || bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{')
    {
        return Err(invalid());
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

// Reject extra files, pending indexes, alternate spellings and nested directories.
// Never use a filename from the manifest to construct a filesystem path.
async fn exact_entries(dir: &Path, mut expected: HashSet<String>) -> Result<()> {
    let mut entries = fs::read_dir(dir).await.map_err(io)?;
    while let Some(entry) = entries.next_entry().await.map_err(io)? {
        if !expected.remove(entry.file_name().to_str().ok_or_else(invalid)?) {
            return Err(invalid());
        }
    }
    if !expected.is_empty() {
        return Err(invalid());
    }
    Ok(())
}

async fn verify_file(path: &Path, info: &FileInfo, buf: &mut [u8]) -> Result<fs::File> {
    check_kind(path, false).await?;
    let mut file = attachment_file(path).await?;
    let damaged = || fail("バックアップのファイルサイズまたは SHA-256 が一致しません");
    if file.metadata().await.map_err(io)?.len() != info.bytes {
        return Err(damaged());
    }
    let mut hash = Sha256::new();
    let mut remaining = info.bytes;
    loop {
        let n = file.read(buf).await.map_err(io)?;
        if n == 0 {
            break;
        }
        remaining = remaining.checked_sub(n as u64).ok_or_else(damaged)?;
        hash.update(&buf[..n]);
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if remaining != 0 || digest != info.sha256 {
        return Err(damaged());
    }
    Ok(file)
}

impl RestoreCheck<'_> {
    /// Verify the layout and bytes of one completed v1 set. This does not
    /// execute the dump or establish that the destination can restore it.
    pub async fn verify(&self, id: Uuid) -> Result<CompletedBackup> {
        self.verify_with_attachment_sizes(id)
            .await
            .map(|(set, _)| set)
    }

    /// Keep each verified body and thumbnail separate for allocation rounding.
    pub async fn verify_with_attachment_sizes(
        &self,
        id: Uuid,
    ) -> Result<(CompletedBackup, Vec<u64>)> {
        self.open_verified_dump(id)
            .await
            .map(|(set, sizes, _)| (set, sizes))
    }

    /// Keep the exact handle that was hashed for pg_restore's standard input.
    /// The operator must keep the isolated copy private and immutable throughout.
    pub async fn open_verified_dump(
        &self,
        id: Uuid,
    ) -> Result<(CompletedBackup, Vec<u64>, std::fs::File)> {
        self.open_restore(id)
            .await
            .map(|(set, sizes, dump, _)| (set, sizes, dump))
    }

    /// Retain the verified metadata for the subsequent database and disk checks.
    pub async fn open_restore(
        &self,
        id: Uuid,
    ) -> Result<(
        CompletedBackup,
        Vec<u64>,
        std::fs::File,
        VerifiedAttachments,
    )> {
        if !self.destination.is_absolute()
            || self.migrations.is_empty()
            || self.migrations.iter().any(|row| !row.2)
            || self.postgres_major < 10
        {
            return Err(invalid());
        }
        check_kind(self.destination, true).await?;
        let dir = self.destination.join(id.to_string());
        check_kind(&dir, true).await?;
        let index: Index = json(&dir.join("history.json"), 8192).await?;
        let manifest: Manifest =
            json(&dir.join("manifest.json"), super::MANIFEST_LIMIT as u64).await?;
        let major = |v: &str| v.split('.').next()?.parse::<i32>().ok();
        if manifest.format != 1 {
            return Err(fail("未対応のバックアップ形式です"));
        }
        if manifest.app_id != self.app_id || manifest.app_version != self.app_version {
            return Err(fail(
                "バックアップを作成したアプリと同じアプリ・版を使用してください",
            ));
        }
        if manifest.database_id != self.database_id.to_string() {
            return Err(fail("バックアップの DB 識別子が設定と一致しません"));
        }
        if manifest.server_version / 10000 != self.postgres_major
            || major(&manifest.pg_dump) != Some(self.postgres_major)
            || major(&manifest.pg_restore) != Some(self.postgres_major)
        {
            return Err(fail("PostgreSQL のメジャー版が一致しません"));
        }
        if manifest.migrations_sha256
            != sha256_hex(&serde_json::to_vec(self.migrations).map_err(io)?)
        {
            return Err(fail("テーブルの変更履歴がアプリと一致しません"));
        }
        if index.id != id.to_string()
            || index.app_id != manifest.app_id
            || index.database_id != manifest.database_id
            || index.finished_utc != manifest.finished_utc
            || index.attachment_count != manifest.attachment_count
            || !valid_utc(&manifest.started_utc)
            || !valid_utc(&manifest.finished_utc)
            || manifest.finished_utc < manifest.started_utc
        {
            return Err(invalid());
        }
        let (dump, attachments) = manifest.files.split_first().ok_or_else(invalid)?;
        let dump_name = format!("{id}.dump");
        if dump.name != dump_name || dump.bytes == 0 {
            return Err(invalid());
        }
        let mut root = HashSet::from([
            "manifest.json".into(),
            "history.json".into(),
            dump_name.clone(),
        ]);
        let mut paths = vec![dir.join(dump_name)];
        if let Some(count) = manifest.attachment_count {
            root.insert("attachments".into());
            let folder = dir.join("attachments");
            check_kind(&folder, true).await?;
            let mut expected = HashSet::new();
            let mut last = 0;
            let mut bodies = 0;
            for file in attachments {
                let name = file.name.strip_prefix("attachments/").ok_or_else(invalid)?;
                // The v1 writer emits ascending positive IDs, each body
                // immediately followed by its optional thumbnail.
                let canonical = if let Ok(n) = name.parse::<i64>() {
                    if n <= last {
                        return Err(invalid());
                    }
                    last = n;
                    bodies += 1;
                    body_file_name(n)
                } else {
                    if last == 0 || file.bytes == 0 {
                        return Err(invalid());
                    }
                    thumb_file_name(last)
                };
                if canonical != name || !expected.insert(canonical.clone()) {
                    return Err(invalid());
                }
                paths.push(folder.join(canonical));
            }
            if count != bodies {
                return Err(invalid());
            }
            exact_entries(&folder, expected).await?;
        } else if !attachments.is_empty() {
            return Err(invalid());
        }
        exact_entries(&dir, root).await?;
        let total = manifest
            .files
            .iter()
            .try_fold(0u64, |sum, f| sum.checked_add(f.bytes))
            .ok_or_else(invalid)?;
        if total != index.payload_bytes || total > self.max_bytes {
            return Err(invalid());
        }
        let mut buffer = vec![0; 65536];
        let dump_file = verify_file(&paths[0], dump, &mut buffer).await?;
        for (path, file) in paths[1..].iter().zip(attachments) {
            verify_file(path, file, &mut buffer).await?;
        }
        let mut input = dump_file.into_std().await;
        std::io::Seek::rewind(&mut input).map_err(io)?;
        Ok((
            CompletedBackup {
                id,
                attachment_count: manifest.attachment_count,
                payload_bytes: total,
            },
            attachments.iter().map(|file| file.bytes).collect(),
            input,
            VerifiedAttachments {
                manifest_sha256: sha256_hex(&serde_json::to_vec(&manifest).map_err(io)?),
                source: dir.join("attachments"),
                count: manifest.attachment_count,
                files: manifest.files.into_iter().skip(1).collect(),
            },
        ))
    }
}
