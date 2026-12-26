//! `banto-serve` stops on a setting it cannot use, and on an address it cannot
//! listen on, with a message and an exit code instead of a default or a panic
//! (Issue #1333).

use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(60);

/// Dropping it kills the process, so a failed assertion (or a server that
/// started when it should not) leaves nothing behind.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn banto_serve(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_banto-serve"));
    command
        .current_dir(dir)
        .env("BANTO_DB", dir.join("app.db"))
        .env("BANTO_BIND", "127.0.0.1")
        .env("PORT", "0")
        .env_remove("BANTO_VIEWER_PUBLIC")
        .env_remove("BANTO_PG_MAX_CONNECTIONS")
        .stdin(Stdio::null());
    command
}

/// The exit code and stderr of a run that must end by itself.
fn run(dir: &Path, command: &mut Command) -> (Option<i32>, String) {
    let stderr = dir.join("stderr");
    let mut process = Process(
        command
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(status) = process.0.try_wait().unwrap() {
            return (status.code(), std::fs::read_to_string(stderr).unwrap());
        }
        assert!(Instant::now() < deadline, "banto-serve did not exit");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn wrong_settings_stop_before_the_database_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stderr) = run(
        dir.path(),
        banto_serve(dir.path())
            .env("PORT", "80a")
            .env("BANTO_VIEWER_PUBLIC", "true"),
    );
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("PORT=\"80a\""), "{stderr}");
    assert!(stderr.contains("BANTO_VIEWER_PUBLIC=\"true\""), "{stderr}");
    assert!(!dir.path().join("app.db").exists());
}

/// Unlike an unset one, which listens on every interface (Issue #1333).
#[test]
fn an_empty_bind_address_stops_instead_of_listening_everywhere() {
    for bind in ["", " "] {
        let dir = tempfile::tempdir().unwrap();
        let (code, stderr) = run(dir.path(), banto_serve(dir.path()).env("BANTO_BIND", bind));
        assert_eq!(code, Some(2), "{stderr}");
        assert!(stderr.contains(&format!("BANTO_BIND={bind:?}")), "{stderr}");
        assert!(!dir.path().join("app.db").exists());
    }
}

#[test]
fn a_wrong_pool_size_stops_even_a_sqlite_start() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stderr) = run(
        dir.path(),
        banto_serve(dir.path()).env("BANTO_PG_MAX_CONNECTIONS", "1"),
    );
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains("BANTO_PG_MAX_CONNECTIONS=\"1\""),
        "{stderr}"
    );
    assert!(!dir.path().join("app.db").exists());
}

#[test]
fn a_port_in_use_is_explained_without_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    // Without an account the start is refused before it listens.
    let mut create = Process(
        banto_serve(dir.path())
            .args(["create-admin", "--username", "owner"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut stdin = create.0.stdin.take().unwrap();
    writeln!(stdin, "config-test-password").unwrap();
    drop(stdin);
    assert!(create.0.wait().unwrap().success(), "create-admin");

    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let (code, stderr) = run(
        dir.path(),
        banto_serve(dir.path()).env("PORT", port.to_string()),
    );
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.contains(&format!("127.0.0.1 のポート {port}")),
        "{stderr}"
    );
    assert!(stderr.contains("別のポートを PORT で指定"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(!stderr.contains("RUST_BACKTRACE"), "{stderr}");
}
