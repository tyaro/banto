//! `banto-serve` stops cleanly on SIGINT and SIGTERM, and waits for a write it
//! accepted (Issue #1329, ADR-0035). The Windows console events cannot be sent
//! from a test without `unsafe`; they were checked by hand.
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use sqlx::Connection;

const TIMEOUT: Duration = Duration::from_secs(30);

/// A running server on a temporary SQLite database. Dropping it kills the
/// process, so a failed assertion leaves nothing behind.
struct Server {
    child: Child,
    dir: tempfile::TempDir,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// An account that requires login, so that a login attempt is judged (and
/// written to the audit log) and the server starts.
fn create_admin(dir: &Path) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_banto-serve"))
        .args(["create-admin", "--username", "owner"])
        .current_dir(dir)
        .env("BANTO_DB", dir.join("app.db"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "stop-signal-test-password").unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success(), "create-admin");
}

impl Server {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        create_admin(dir.path());
        let child = Command::new(env!("CARGO_BIN_EXE_banto-serve"))
            .current_dir(dir.path())
            .env("BANTO_DB", dir.path().join("app.db"))
            .env("BANTO_BIND", "127.0.0.1")
            .env("PORT", "0")
            .stdin(Stdio::null())
            .stdout(std::fs::File::create(dir.path().join("stdout")).unwrap())
            .stderr(std::fs::File::create(dir.path().join("stderr")).unwrap())
            .spawn()
            .unwrap();
        let mut server = Server {
            child,
            dir,
            port: 0,
        };
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let output = server.output("stdout");
            // Wait for the whole URL line, not only the "listening" one.
            let port = output
                .split_once("listening at:")
                .and_then(|(_, rest)| rest.split_once("http://127.0.0.1:"))
                .and_then(|(_, rest)| rest.split_once('\n'))
                .and_then(|(port, _)| port.trim().trim_end_matches('/').parse().ok());
            if let Some(port) = port {
                server.port = port;
                return server;
            }
            assert!(
                server.child.try_wait().unwrap().is_none(),
                "the server exited: {}",
                server.output("stderr")
            );
            assert!(Instant::now() < deadline, "the server did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn database(&self) -> PathBuf {
        self.dir.path().join("app.db")
    }

    fn output(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    fn signal(&self, name: &str) {
        let status = Command::new("kill")
            .arg(format!("-{name}"))
            .arg(self.child.id().to_string())
            .status()
            .unwrap();
        assert!(status.success(), "kill -{name}");
    }

    fn wait_exit(&mut self) -> ExitStatus {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the server did not stop");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn assert_stopped_cleanly(&mut self, signal_name: &str) {
        let status = self.wait_exit();
        assert_eq!(status.code(), Some(0), "stderr: {}", self.output("stderr"));
        let stdout = self.output("stdout");
        let line = format!("banto-serve: shutting down ({signal_name})");
        assert!(stdout.contains(&line), "stdout: {stdout}");
    }
}

fn stops_on(signal: &str, signal_name: &str) {
    let mut server = Server::start();
    server.signal(signal);
    server.assert_stopped_cleanly(signal_name);
}

#[test]
fn sigterm_stops_with_exit_code_0() {
    stops_on("TERM", "SIGTERM");
}

#[test]
fn sigint_stops_with_exit_code_0() {
    stops_on("INT", "SIGINT");
}

async fn connect(database: &Path) -> sqlx::SqliteConnection {
    sqlx::SqliteConnection::connect(&format!("sqlite://{}", database.display()))
        .await
        .unwrap()
}

/// The client goes away before the signal, so only the wait for accepted
/// writes (not the wait for open connections) can keep the process alive.
#[tokio::test]
async fn sigterm_waits_for_a_write_it_accepted() {
    let mut server = Server::start();
    let mut lock = connect(&server.database()).await;
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut lock)
        .await
        .unwrap();

    // A failed login writes one audit row, which now waits for the lock (the
    // connection's busy timeout is 5 seconds).
    let body = r#"{"username":"nobody","password":"not-a-password"}"#;
    let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port)).unwrap();
    write!(
        socket,
        "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Banto-Client: banto\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    // No answer yet: the request is inside its write.
    socket
        .set_read_timeout(Some(Duration::from_millis(700)))
        .unwrap();
    assert!(socket.read(&mut [0; 1]).is_err(), "the write did not wait");
    drop(socket);

    server.signal("TERM");
    std::thread::sleep(Duration::from_millis(700));
    assert!(
        server.child.try_wait().unwrap().is_none(),
        "exited with a write still running"
    );
    sqlx::query("COMMIT").execute(&mut lock).await.unwrap();

    server.assert_stopped_cleanly("SIGTERM");
    let written: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_log WHERE action = 'login_failed'")
            .fetch_one(&mut lock)
            .await
            .unwrap();
    assert_eq!(written, 1);
}
