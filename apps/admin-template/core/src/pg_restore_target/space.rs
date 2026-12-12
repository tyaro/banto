//! Free bytes available to the local operator, grouped by filesystem.
use super::{Capacity, CheckedDatabase, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

const DISK: &str = "空き容量を確認できません。ローカルの保存先と読み取り権限を確認してください";
const CLUSTER: &str = "復元先の PostgreSQL データディレクトリを確認できません";
const SPACE: &str = "DB 用に指定した容量を確保できません。復元先の空き容量を確認してください";
const STORAGE: &str = "DB と WAL は同一ボリュームの標準配置にしてください";

struct Volume {
    #[cfg(windows)]
    id: Vec<u16>,
    #[cfg(unix)]
    id: u64,
    free: u64,
}

#[cfg(unix)]
fn volume(path: &Path) -> Result<Volume> {
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
    let id = fs::metadata(path).map_err(|_| DISK)?.dev();
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| DISK)?;
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: name is NUL-terminated, and statvfs initializes stats on success.
    let stats = unsafe {
        if libc::statvfs(name.as_ptr(), stats.as_mut_ptr()) != 0 {
            return Err(DISK);
        }
        stats.assume_init()
    };
    if stats.f_flag & libc::ST_RDONLY != 0 {
        return Err(DISK);
    }
    let free = u128::from(stats.f_bavail) * u128::from(stats.f_frsize);
    Ok(Volume {
        id,
        free: free.try_into().map_err(|_| DISK)?,
    })
}

#[cfg(windows)]
fn volume(path: &Path) -> Result<Volume> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut root = vec![0u16; 32768];
    let mut id = vec![0u16; 64];
    let mut free = 0;
    // SAFETY: canonical filesystem paths contain no embedded NUL. Buffers
    // stay live for the calls, lengths are in WCHARs and unused outputs are optional.
    unsafe {
        if GetVolumePathNameW(name.as_ptr(), root.as_mut_ptr(), root.len() as u32) == 0
            || GetVolumeNameForVolumeMountPointW(root.as_ptr(), id.as_mut_ptr(), id.len() as u32)
                == 0
            || GetDiskFreeSpaceExW(
                name.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) == 0
        {
            return Err(DISK);
        }
    }
    Ok(Volume { id, free })
}

fn folder(path: &Path) -> Result<PathBuf> {
    let meta = fs::symlink_metadata(path).map_err(|_| DISK)?;
    if !path.is_absolute() || !meta.is_dir() {
        return Err(DISK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(DISK);
        }
    }
    fs::canonicalize(path).map_err(|_| DISK)
}

// Inspect the operator's access without creating a probe file.
#[cfg(windows)]
fn can_populate(dir: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_FLAG_BACKUP_SEMANTICS,
    };
    fs::OpenOptions::new()
        .access_mode(FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)
        .is_ok()
}

#[cfg(unix)]
fn can_populate(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(name) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: name is a live NUL-terminated path. access never creates a file.
    unsafe { libc::access(name.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

fn overlaps(left: &Path, right: &Path) -> bool {
    left.starts_with(right) || right.starts_with(left)
}

fn capacity(db: Volume, budget: u64, attachments: Option<(Volume, u64)>) -> Result<Capacity> {
    if budget == 0 || db.free < budget {
        return Err(SPACE);
    }
    let mut result = Capacity {
        db_available: db.free,
        attachment_available: None,
        shared_volume: false,
    };
    if let Some((files, bytes)) = attachments {
        result.shared_volume = db.id == files.id;
        result.attachment_available = Some(files.free);
        if result.shared_volume {
            if db.free.min(files.free) < budget.checked_add(bytes).ok_or(SPACE)? {
                return Err("同じドライブに DB と添付の両方を保存する空き容量がありません");
            }
        } else if files.free < bytes {
            return Err("添付の復元先ドライブの空き容量が不足しています");
        }
    }
    Ok(result)
}

pub(super) fn inspect(
    db: &CheckedDatabase,
    data: &Path,
    budget: u64,
    attachments: Option<(&Path, u64)>,
    backup: &Path,
) -> Result<Capacity> {
    let data = folder(data)?;
    let backup = folder(backup)?;
    if overlaps(&data, &backup) {
        return Err("保管元と復元先を分離してください");
    }
    // Do not grant the restore role access to server files. Cross-check the
    // trusted local PGDATA supplied by the operator against the live connection.
    let pid = fs::read_to_string(data.join("postmaster.pid")).map_err(|_| CLUSTER)?;
    let mut lines = pid.lines();
    let location = lines.nth(1).ok_or(CLUSTER)?;
    if fs::canonicalize(location).map_err(|_| CLUSTER)? != data
        || lines.next().and_then(|s| s.parse().ok()) != Some(db.started)
        || lines.next().and_then(|s| s.parse().ok()) != Some(db.port)
        || fs::read_to_string(data.join("PG_VERSION"))
            .map_err(|_| CLUSTER)?
            .trim()
            != db.major.to_string()
    {
        return Err(CLUSTER);
    }
    let base = folder(&data.join("base"))?;
    let dir = folder(&base.join(db.oid.to_string()))?;
    let wal = folder(&data.join("pg_wal"))?;
    let mut disk = volume(&dir)?;
    for other in [volume(&data)?, volume(&wal)?] {
        if other.id != disk.id {
            return Err(STORAGE);
        }
        disk.free = disk.free.min(other.free);
    }
    let files = if let Some((dir, bytes)) = attachments {
        let dir = folder(dir)?;
        if overlaps(&dir, &data)
            || overlaps(&dir, &backup)
            || fs::read_dir(&dir).map_err(|_| DISK)?.next().is_some()
        {
            return Err("添付用に DB と保管元から独立した空のフォルダーを用意してください");
        }
        if !can_populate(&dir) {
            return Err("添付の復元先に書き込む権限を確認してください");
        }
        Some((volume(&dir)?, bytes))
    } else {
        None
    };
    capacity(disk, budget, files)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn disk(n: u16, free: u64) -> Volume {
        Volume {
            #[cfg(windows)]
            id: vec![n],
            #[cfg(unix)]
            id: n.into(),
            free,
        }
    }

    #[test]
    fn observes_local_space_without_writing_to_the_directory() {
        let temp = tempfile::tempdir().unwrap();
        let path = folder(temp.path()).unwrap();
        let available = volume(&path).unwrap();
        assert!(available.free > 0);
        assert!(can_populate(&path));
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    }

    #[test]
    fn groups_space_by_volume_and_fails_closed_on_overflow() {
        assert!(capacity(disk(1, 10), 8, Some((disk(1, 10), 3))).is_err());
        assert!(
            capacity(disk(1, 11), 8, Some((disk(1, 11), 3)))
                .unwrap()
                .shared_volume
        );
        assert!(capacity(disk(1, 8), 8, Some((disk(2, 3), 3))).is_ok());
        assert!(capacity(disk(1, 8), 8, Some((disk(2, 2), 3))).is_err());
        assert!(capacity(disk(1, u64::MAX), u64::MAX, Some((disk(1, u64::MAX), 1))).is_err());
        assert!(capacity(disk(1, 0), 1, None).is_err());
    }
}
