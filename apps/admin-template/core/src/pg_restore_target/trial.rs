//! Local, operator-protected restore records (postgresql-operations-design §5).
//! A successful trial restore plus the operator's confirmation permits only a
//! second isolated restore. It cannot authorize activating either database.
use super::{space, CheckedDatabase, Result, Target};
use crate::backup::postgres::{restore_directory_id, CompletedBackup};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};

const INVALID: &str =
    "試験復元の完了記録と確認した DB 名、保管 ID、保管内容、添付先を確認してください";
const REUSE: &str = "試験用とは別の空 DB、添付ルート、運用記録フォルダーを用意してください";
const LIMIT: u64 = 4096;

/// The operator explicitly attests that the trial login and data checks passed.
pub struct VerifiedTrial<'a> {
    pub database: &'a str,
    pub journal: &'a Path,
    pub attachments: Option<&'a Path>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Attempt {
    backup: String,
    manifest: String,
    database: String,
    port: u16,
    cluster: String,
    oid: i64,
    role: String,
    attachments: Option<String>,
}

impl Attempt {
    pub(super) fn new(
        target: &Target<'_>,
        db: &CheckedDatabase,
        set: &CompletedBackup,
        manifest: &str,
        data: &Path,
        files: Option<&Path>,
    ) -> Result<Self> {
        Ok(Self {
            backup: set.id.to_string(),
            manifest: manifest.into(),
            database: target.database.into(),
            port: target.port,
            cluster: restore_directory_id(&space::folder(data)?),
            oid: db.oid,
            role: target.role.into(),
            attachments: files
                .map(space::folder)
                .transpose()?
                .as_deref()
                .map(restore_directory_id),
        })
    }

    pub(super) fn success(&self) -> &'static str {
        if self.attachments.is_some() {
            "database_verified attachments_verified"
        } else {
            "database_verified attachments_disabled"
        }
    }

    pub(super) fn start(
        &self,
        dir: &Path,
        trial: Option<&VerifiedTrial<'_>>,
        files: Option<&Path>,
    ) -> Result<String> {
        let json = serde_json::to_string(self).map_err(|_| INVALID)?;
        let Some(trial) = trial else {
            return Ok(format!("started trial-v1 {json}"));
        };
        let logs = space::folder(trial.journal)?;
        if space::overlaps(dir, &logs) {
            return Err(REUSE);
        }
        let path = logs.join("restore.log");
        let meta = fs::symlink_metadata(&path).map_err(|_| INVALID)?;
        if !meta.is_file() || meta.len() > LIMIT {
            return Err(INVALID);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(INVALID);
            }
        }
        let mut text = String::new();
        fs::File::open(path)
            .map_err(|_| INVALID)?
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .map_err(|_| INVALID)?;
        let previous = Self::read_trial(&text)?;
        if previous.database != trial.database
            || previous.backup != self.backup
            || previous.manifest != self.manifest
            || previous.attachments.is_some() != self.attachments.is_some()
        {
            return Err(INVALID);
        }
        if previous.database == self.database
            || (previous.cluster == self.cluster && previous.oid == self.oid)
        {
            return Err(REUSE);
        }
        match (previous.attachments, trial.attachments, files) {
            (None, None, None) => {}
            (Some(expected), Some(old), Some(new)) => {
                let old = space::folder(old)?;
                let new = space::folder(new)?;
                if restore_directory_id(&old) != expected {
                    return Err(INVALID);
                }
                if space::overlaps(&old, &new)
                    || space::overlaps(&old, dir)
                    || space::overlaps(&logs, &new)
                {
                    return Err(REUSE);
                }
            }
            _ => return Err(INVALID),
        }
        Ok(format!(
            "started candidate-v1 {} {json}",
            serde_json::to_string(trial.database).map_err(|_| INVALID)?
        ))
    }

    fn read_trial(text: &str) -> Result<Self> {
        if text.len() as u64 > LIMIT || !text.ends_with('\n') {
            return Err(INVALID);
        }
        let mut lines = text.lines();
        let mut next = || {
            let (time, status) = lines.next()?.split_once(' ')?;
            time.parse::<u64>().ok()?;
            Some(status)
        };
        let json = next()
            .and_then(|s| s.strip_prefix("started trial-v1 "))
            .ok_or(INVALID)?;
        let trial: Self = serde_json::from_str(json).map_err(|_| INVALID)?;
        if serde_json::to_string(&trial).map_err(|_| INVALID)? != json
            || trial.oid <= 0
            || trial.port == 0
            || trial.role.is_empty()
            || next() != Some(trial.success())
            || lines.next().is_some()
        {
            return Err(INVALID);
        }
        Ok(trial)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt(name: &str, oid: i64, files: Option<&Path>) -> Attempt {
        Attempt {
            backup: "backup".into(),
            manifest: "verified".into(),
            database: name.into(),
            port: 5432,
            cluster: "cluster".into(),
            oid,
            role: "owner".into(),
            attachments: files.map(|dir| restore_directory_id(&space::folder(dir).unwrap())),
        }
    }

    fn complete(a: &Attempt) -> String {
        format!(
            "1 started trial-v1 {}\n2 {}\n",
            serde_json::to_string(a).unwrap(),
            a.success()
        )
    }

    #[test]
    fn only_complete_trial_records_are_accepted() {
        let record = complete(&attempt("trial", 1, None));
        assert!(Attempt::read_trial(&record).is_ok());
        for bad in [
            record.trim_end().to_string(),
            record.replace("trial-v1", "candidate-v1"),
            record.replace("attachments_disabled", "attachments_verified"),
            record.replace(
                "database_verified attachments_disabled",
                "incomplete attachments",
            ),
            format!("{record}3 incomplete\n"),
            "1 started old-format\n".into(),
            "x".repeat(4097),
        ] {
            assert!(Attempt::read_trial(&bad).is_err());
        }
    }

    #[test]
    fn rejects_changed_snapshot_and_reused_database_or_journal() {
        let log = tempfile::tempdir().unwrap();
        let new = tempfile::tempdir().unwrap();
        let trial = VerifiedTrial {
            database: "trial",
            journal: log.path(),
            attachments: None,
        };
        let first = attempt("trial", 1, None);
        fs::write(log.path().join("restore.log"), complete(&first)).unwrap();
        let mut second = attempt("new", 2, None);
        let dir = space::folder(new.path()).unwrap();
        assert!(second.start(&dir, Some(&trial), None).is_ok());
        assert_eq!(
            second.start(&space::folder(log.path()).unwrap(), Some(&trial), None),
            Err(REUSE)
        );
        for bad in [attempt("trial", 2, None), attempt("renamed", 1, None)] {
            assert_eq!(bad.start(&dir, Some(&trial), None), Err(REUSE));
        }
        second.manifest = "different".into();
        assert_eq!(second.start(&dir, Some(&trial), None), Err(INVALID));
        second.manifest = first.manifest;
        second.backup = "different".into();
        assert_eq!(second.start(&dir, Some(&trial), None), Err(INVALID));
    }

    #[test]
    fn rejects_nested_or_misidentified_attachment_roots() {
        let log = tempfile::tempdir().unwrap();
        let new = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let child = tempfile::tempdir_in(root.path()).unwrap();
        let trial = VerifiedTrial {
            database: "trial",
            journal: log.path(),
            attachments: Some(root.path()),
        };
        fs::write(
            log.path().join("restore.log"),
            complete(&attempt("trial", 1, trial.attachments)),
        )
        .unwrap();
        let dir = space::folder(new.path()).unwrap();
        let second = attempt("new", 2, Some(child.path()));
        assert_eq!(
            second.start(&dir, Some(&trial), Some(child.path())),
            Err(REUSE)
        );
        let wrong = VerifiedTrial {
            attachments: Some(child.path()),
            ..trial
        };
        assert_eq!(
            second.start(&dir, Some(&wrong), Some(child.path())),
            Err(INVALID)
        );
    }
}
