use std::fs::OpenOptions;
use std::path::Path;

/// Claims a "only once" flag. `true` only for the call that created the file.
/// `false` when it already exists, or when it (or its parent directory) cannot
/// be created - so a notice guarded by this is dropped rather than repeated.
///
/// The file is created atomically: concurrent calls get at most one `true`.
pub fn claim_once_flag(path: &Path) -> bool {
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    #[test]
    fn claimed_once_and_creates_the_parent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("tray-hint-shown");
        assert!(claim_once_flag(&path), "first call");
        assert!(path.exists());
        assert!(!claim_once_flag(&path), "second call");
    }

    /// The parent cannot be created (a file is in the way): not claimed.
    #[test]
    fn not_claimed_when_it_cannot_be_written() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        assert!(!claim_once_flag(&blocker.join("tray-hint-shown")));
    }

    #[test]
    fn concurrent_calls_claim_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("flag");
        let barrier = Barrier::new(16);
        let claimed = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..16)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        claim_once_flag(&path)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .filter(|claimed| *claimed)
                .count()
        });
        assert_eq!(claimed, 1);
    }
}
