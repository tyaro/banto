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
    unit: u64,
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
        // Prefer the larger block size for a conservative estimate.
        unit: u128::from(stats.f_frsize)
            .max(u128::from(stats.f_bsize))
            .try_into()
            .map_err(|_| DISK)?,
    })
}

#[cfg(windows)]
fn volume(path: &Path) -> Result<Volume> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDiskFreeSpaceW, GetVolumeNameForVolumeMountPointW,
        GetVolumePathNameW,
    };
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut root = vec![0u16; 32768];
    let mut id = vec![0u16; 64];
    let mut free = 0;
    let (mut sectors, mut bytes, mut unused_free, mut unused_total) = (0, 0, 0, 0);
    // SAFETY: canonical filesystem paths contain no embedded NUL. Buffers
    // stay live for the calls, lengths are in WCHARs and unused outputs are optional.
    unsafe {
        if GetVolumePathNameW(name.as_ptr(), root.as_mut_ptr(), root.len() as u32) == 0
            || GetDiskFreeSpaceW(
                root.as_ptr(),
                &mut sectors,
                &mut bytes,
                &mut unused_free,
                &mut unused_total,
            ) == 0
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
    Ok(Volume {
        id,
        free,
        unit: u64::from(sectors) * u64::from(bytes),
    })
}

pub(super) fn folder(path: &Path) -> Result<PathBuf> {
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

pub(super) fn overlaps(left: &Path, right: &Path) -> bool {
    left.starts_with(right) || right.starts_with(left)
}

// Round each body and thumbnail separately. Allow one additional allocation
// unit per file for metadata and one for the new attachment directory.
fn attachment_budget(sizes: &[u64], unit: u64) -> Result<u64> {
    if unit == 0 {
        return Err(DISK);
    }
    let blocks = sizes.iter().try_fold(1u64, |total, size| {
        total.checked_add(size.div_ceil(unit))?.checked_add(1)
    });
    blocks
        .and_then(|n| n.checked_mul(unit))
        .ok_or("添付の必要容量を計算できません")
}

fn capacity(db: Volume, budget: u64, attachments: Option<(Volume, &[u64])>) -> Result<Capacity> {
    if budget == 0 || db.free < budget {
        return Err(SPACE);
    }
    let mut result = Capacity {
        db_available: db.free,
        attachment_available: None,
        attachment_required: None,
        shared_volume: false,
    };
    if let Some((files, sizes)) = attachments {
        let bytes = attachment_budget(sizes, files.unit)?;
        result.attachment_required = Some(bytes);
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

// PostgreSQL writes MyStartTime to the lock file before recording PgStartTime
// (postmaster.c). Allow that sequence to cross one whole-second boundary.
fn same_start(pid_time: i64, server_time: i64) -> bool {
    pid_time > 0 && matches!(server_time.checked_sub(pid_time), Some(0 | 1))
}

pub(super) fn inspect(
    db: &CheckedDatabase,
    data: &Path,
    budget: u64,
    attachments: Option<(&Path, &[u64])>,
    backup: &Path,
) -> Result<Capacity> {
    let data = folder(data)?;
    let backup = folder(backup)?;
    if overlaps(&data, &backup) {
        return Err("保管元と復元先を分離してください");
    }
    let disk = cluster_volume(db, &data)?;
    let files = if let Some((dir, sizes)) = attachments {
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
        Some((volume(&dir)?, sizes))
    } else {
        None
    };
    capacity(disk, budget, files)
}

pub(super) fn verify_cluster(db: &CheckedDatabase, data: &Path) -> Result<()> {
    cluster_volume(db, &folder(data)?).map(|_| ())
}

fn cluster_volume(db: &CheckedDatabase, data: &Path) -> Result<Volume> {
    // Do not grant the restore role access to server files. Cross-check the
    // trusted local PGDATA supplied by the operator against the live connection.
    let pid = fs::read_to_string(data.join("postmaster.pid")).map_err(|_| CLUSTER)?;
    let mut lines = pid.lines();
    let location = lines.nth(1).ok_or(CLUSTER)?;
    let pid_time = lines.next().and_then(|s| s.parse().ok()).ok_or(CLUSTER)?;
    if fs::canonicalize(location).map_err(|_| CLUSTER)? != data
        || !same_start(pid_time, db.started)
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
    for other in [volume(data)?, volume(&wal)?] {
        if other.id != disk.id {
            return Err(STORAGE);
        }
        disk.free = disk.free.min(other.free);
    }
    Ok(disk)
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
            unit: 4096,
        }
    }

    #[test]
    fn startup_can_cross_a_second_but_not_reverse_or_drift() {
        assert!(same_start(100, 100));
        assert!(same_start(100, 101));
        assert!(!same_start(100, 99));
        assert!(!same_start(100, 102));
        assert!(!same_start(0, 0));
    }

    #[test]
    fn observes_local_space_without_writing_to_the_directory() {
        let temp = tempfile::tempdir().unwrap();
        let path = folder(temp.path()).unwrap();
        let available = volume(&path).unwrap();
        assert!(available.free > 0);
        assert!(available.unit > 0);
        assert!(can_populate(&path));
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    }

    #[test]
    fn groups_space_by_volume_and_fails_closed_on_overflow() {
        let tiny = [1; 100];
        let required = 201 * 4096;
        for id in [1, 2] {
            let limit = if id == 1 { required + 8 } else { required };
            let check = |free| capacity(disk(1, limit), 8, Some((disk(id, free), &tiny)));
            assert!(check(limit - 1).is_err());
            let ok = check(limit).unwrap();
            assert_eq!(ok.shared_volume, id == 1);
            assert_eq!(ok.attachment_required, Some(required));
        }
        assert!(capacity(disk(1, u64::MAX), u64::MAX, Some((disk(1, u64::MAX), &[1]))).is_err());
        assert!(capacity(disk(1, 0), 1, None).is_err());
    }

    #[test]
    fn rounds_files_individually_and_reserves_metadata() {
        assert_eq!(attachment_budget(&[], 4096).unwrap(), 4096);
        assert_eq!(attachment_budget(&[0, 4096, 4097], 4096).unwrap(), 7 * 4096);
        assert!(attachment_budget(&[1], 0).is_err());
        assert!(attachment_budget(&[u64::MAX], 1).is_err());
        assert!(attachment_budget(&[u64::MAX], 4096).is_err());
    }
}
