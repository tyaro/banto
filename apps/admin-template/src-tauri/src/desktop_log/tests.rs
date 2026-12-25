//! The paths that end the process while the pipe is not read (review of
//! #1375). The standard handles of a process are changed, so each scenario
//! runs in a process of its own: this test binary started again with
//! [`child_process`] as its only test and the scenario in the environment.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use admin_template_core::log_file::LogFiles;

use super::{flush, windows, FLUSH_WAIT, PUMP};

const SCENARIO_VAR: &str = "BANTO_TEST_DESKTOP_LOG_SCENARIO";
const DIR_VAR: &str = "BANTO_TEST_DESKTOP_LOG_DIR";
/// The line after which the child's reader fails.
const TRIGGER: &str = "child: the reader fails after this line";
/// Longest a child may take before the parent gives up on it.
const CHILD_LIMIT: Duration = Duration::from_secs(40);

const EXIT_STALL_OK: i32 = 21;
const EXIT_PANIC_OK: i32 = 23;

#[derive(Clone, Copy)]
enum Fault {
    /// Never reads again (and does not end).
    Stall,
    /// Panics on the reading thread, once the pipe had time to fill.
    Panic,
}

/// The pipe's reading end, failing after [`TRIGGER`] went through.
struct Faulty {
    inner: std::io::PipeReader,
    fault: Fault,
    armed: bool,
}

impl Read for Faulty {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.armed {
            self.armed = false;
            match self.fault {
                Fault::Stall => loop {
                    std::thread::park();
                },
                Fault::Panic => {
                    // Time for the filling thread to wait in a write to the
                    // full pipe, holding std's stderr lock.
                    std::thread::sleep(Duration::from_millis(700));
                    panic!("child: the reading thread panics");
                }
            }
        }
        let n = self.inner.read(buf)?;
        if String::from_utf8_lossy(&buf[..n]).contains(TRIGGER) {
            self.armed = true;
        }
        Ok(n)
    }
}

/// The body of a child process; does nothing in a normal test run.
#[test]
fn child_process() {
    let Ok(scenario) = std::env::var(SCENARIO_VAR) else {
        return;
    };
    let dir = std::env::var(DIR_VAR).expect("the parent names the directory");
    std::process::exit(run_child(&scenario, Path::new(&dir)));
}

fn run_child(scenario: &str, dir: &Path) -> i32 {
    let fault = match scenario {
        "stall" => Fault::Stall,
        _ => Fault::Panic,
    };
    let redirected = windows::redirect(false, move |inner| Faulty {
        inner,
        fault,
        armed: false,
    });
    if !redirected {
        return 2;
    }
    let files = LogFiles::new(dir);
    PUMP.get()
        .expect("set by redirect")
        .set_files(files.clone());
    eprintln!("child: before the fault");
    flush();
    eprintln!("{TRIGGER}");

    // 1 MiB to stderr: far more than the pipe holds. `eprintln!` holds std's
    // stderr lock while its write waits.
    let filled = Arc::new(AtomicBool::new(false));
    let filled_by_thread = filled.clone();
    std::thread::spawn(move || {
        let line = "f".repeat(1023);
        for _ in 0..1024 {
            eprintln!("{line}");
        }
        filled_by_thread.store(true, Ordering::SeqCst);
    });

    match fault {
        Fault::Stall => {
            std::thread::sleep(Duration::from_millis(700));
            if filled.load(Ordering::SeqCst) {
                return 3; // the pipe did not fill: the scenario is not what it says
            }
            // The exit path: the flush cannot write its marker (the lock is
            // held, the pipe is full) and has to give up in time.
            let started = Instant::now();
            flush();
            let took = started.elapsed();
            if took > FLUSH_WAIT + Duration::from_secs(3) {
                return 4;
            }
            EXIT_STALL_OK
        }
        Fault::Panic => {
            // The reading thread panicked while the filling thread waited:
            // the hook must not stop, and the filling thread must get out
            // (without a failed write, which would panic it).
            let started = Instant::now();
            while !filled.load(Ordering::SeqCst) {
                if started.elapsed() > Duration::from_secs(20) {
                    return 5;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            // A panic after that: stderr goes nowhere, its text still
            // reaches the file, and the hook's flush is quick.
            let started = Instant::now();
            let _ = std::thread::Builder::new()
                .name("child-late".into())
                .spawn(|| panic!("child: a later panic"))
                .expect("a thread")
                .join();
            flush();
            if started.elapsed() > Duration::from_secs(1) {
                return 6;
            }
            EXIT_PANIC_OK
        }
    }
}

/// Runs a scenario in a child: its exit code (`None` = it had to be killed)
/// and the log it wrote.
fn run_scenario(scenario: &str) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "desktop_log::tests::child_process",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(SCENARIO_VAR, scenario)
        .env(DIR_VAR, dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if started.elapsed() > CHILD_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let log = std::fs::read_to_string(LogFiles::new(dir.path()).current_path()).unwrap_or_default();
    (code, log)
}

#[test]
fn the_exit_path_ends_in_time_when_the_pipe_is_full_and_not_read() {
    let (code, log) = run_scenario("stall");
    assert_eq!(code, Some(EXIT_STALL_OK), "{log}");
    assert!(log.contains("] child: before the fault\n"), "{log}");
}

#[test]
fn a_panic_of_the_reading_thread_stops_nobody_and_is_in_the_file() {
    let (code, log) = run_scenario("panic");
    assert_eq!(code, Some(EXIT_PANIC_OK), "{log}");
    assert!(log.contains("] child: before the fault\n"), "{log}");
    // The text std's hook would have printed, by the direct way.
    assert!(
        log.contains("] thread 'banto-log-read' panicked at "),
        "{log}"
    );
    assert!(
        log.contains("] child: the reading thread panics\n"),
        "{log}"
    );
    assert!(log.contains("] thread 'child-late' panicked at "), "{log}");
    assert!(log.contains("] child: a later panic\n"), "{log}");
}
