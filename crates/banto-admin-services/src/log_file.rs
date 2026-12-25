//! A size-bounded log file fed from a byte stream (Issue #1332).
//!
//! The diagnostic log stays `eprintln!` (ADR-0004); this module only gives
//! those lines somewhere to go when the process has no stderr - the desktop
//! release build on Windows (`windows_subsystem = "windows"`). The app makes
//! a pipe, points its stderr at the write end and hands the read end to
//! [`LogPump::start`]. No call site of `eprintln!` changes, and a panic
//! message arrives the same way. It adds no dependency (std only).
//!
//! What it guarantees:
//!
//! - **The writers of the stream never wait for the disk.** One thread only
//!   reads the stream and puts the bytes on a bounded queue; a second thread
//!   does everything else (lines, redaction, files). When the queue is full
//!   the bytes are dropped and counted; when the second thread is gone the
//!   first keeps reading and discards.
//! - **Nothing here stops the app.** A directory that cannot be written, a
//!   full disk or a failed rotation loses log lines (a later line says how
//!   many), never more.
//! - **The files are bounded**: [`LogFiles`] keeps the current file and a
//!   fixed number of earlier ones, each up to a byte limit.
//! - **Every line goes through [`banto_core::error::redact_secrets`]**: the
//!   credentials of a connection URL and a `password=` value are not written.
//!
//! Several processes may append to the same files (a second start of the app
//! that exits at the instance guard): every write is one append of whole
//! lines to a file opened for that write only, so lines do not mix and a
//! rotation by the other process is followed. Two rotations at the same
//! moment can make one earlier file short, and a file can pass its limit by
//! one write of each other process; neither damages a line.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// Default byte limit of one file.
pub const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Default number of earlier files kept next to the current one.
pub const DEFAULT_GENERATIONS: usize = 3;

/// File name stem: `app.log`, `app.1.log` (the one before), `app.2.log`, ...
const FILE_STEM: &str = "app";
/// A line longer than this is written as several lines.
const MAX_LINE_BYTES: usize = 16 * 1024;
/// The read buffer, and so the largest chunk on the queue.
const CHUNK_BYTES: usize = 8 * 1024;
/// Bytes that may wait on the queue between the two threads.
const QUEUE_MAX_BYTES: usize = 4 * 1024 * 1024;
/// Lines are appended once this much text is ready (or the queue is empty).
const BATCH_BYTES: usize = 64 * 1024;
/// Text kept in memory while there is no directory yet or a write failed.
const PENDING_MAX_BYTES: usize = 256 * 1024;
/// After a write that failed, the next try waits this long (a flush tries
/// at once): a directory that cannot be written is not hit for every line.
const RETRY_WAIT: Duration = Duration::from_secs(1);
/// Starts the marker [`LogPump::flush`] sends through the stream; it ends
/// with the same control character.
const FLUSH_PREFIX: &str = "\u{1e}banto-log-flush:";
const FLUSH_END: char = '\u{1e}';

/// The log files of one directory: `app.log` and up to `generations` earlier
/// files (`app.1.log` is the newest of them).
#[derive(Debug, Clone)]
pub struct LogFiles {
    dir: PathBuf,
    max_bytes: u64,
    generations: usize,
}

impl LogFiles {
    /// Files in `dir` with the default limits ([`DEFAULT_MAX_BYTES`],
    /// [`DEFAULT_GENERATIONS`]). The directory is created on the first write.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            max_bytes: DEFAULT_MAX_BYTES,
            generations: DEFAULT_GENERATIONS,
        }
    }

    /// Other limits: bytes per file, and how many earlier files to keep
    /// (0 = only the current one).
    pub fn with_limits(mut self, max_bytes: u64, generations: usize) -> Self {
        self.max_bytes = max_bytes;
        self.generations = generations;
        self
    }

    /// The file being written.
    pub fn current_path(&self) -> PathBuf {
        self.dir.join(format!("{FILE_STEM}.log"))
    }

    /// The `n`-th earlier file (1 = the one before the current file).
    pub fn generation_path(&self, n: usize) -> PathBuf {
        self.dir.join(format!("{FILE_STEM}.{n}.log"))
    }

    /// Appends `text` (whole lines) with one write. The current file is
    /// moved to `app.1.log` first when `text` would take it past the limit,
    /// so a file only exceeds the limit when a single `text` does.
    pub fn append(&self, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let current = self.current_path();
        if self.would_exceed(text) {
            self.rotate();
            if self.would_exceed(text) {
                // The current file could not be moved away. Start it over
                // instead of growing without a bound.
                OpenOptions::new()
                    .write(true)
                    .truncate(true)
                    .open(&current)?;
            }
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&current)?;
        file.write_all(text.as_bytes())
    }

    fn would_exceed(&self, text: &str) -> bool {
        let len = fs::metadata(self.current_path())
            .map(|m| m.len())
            .unwrap_or(0);
        len > 0 && len.saturating_add(text.len() as u64) > self.max_bytes
    }

    /// Best effort: a step that fails is skipped (`append` handles a current
    /// file that stayed).
    fn rotate(&self) {
        let current = self.current_path();
        if self.generations == 0 {
            let _ = fs::remove_file(&current);
            return;
        }
        let _ = fs::remove_file(self.generation_path(self.generations));
        for n in (1..self.generations).rev() {
            let _ = fs::rename(self.generation_path(n), self.generation_path(n + 1));
        }
        let _ = fs::rename(&current, self.generation_path(1));
    }
}

/// One line of the file: `2026-12-25T01:02:03Z [1234] text` (UTC, process id),
/// after [`banto_core::error::redact_secrets`].
fn format_line(time: SystemTime, pid: u32, line: &str) -> String {
    format!(
        "{} [{pid}] {}\n",
        banto_core::datetime::iso8601_utc_from_system_time(time),
        banto_core::error::redact_secrets(line)
    )
}

/// Cuts a byte stream into lines. A line without an end is held until its
/// end arrives or it reaches [`MAX_LINE_BYTES`].
#[derive(Default)]
struct LineAssembler {
    partial: Vec<u8>,
}

impl LineAssembler {
    fn push(&mut self, bytes: &[u8], mut emit: impl FnMut(&str)) {
        for &byte in bytes {
            if byte == b'\n' {
                self.take(&mut emit);
            } else {
                self.partial.push(byte);
                if self.partial.len() >= MAX_LINE_BYTES {
                    self.take(&mut emit);
                }
            }
        }
    }

    fn take(&mut self, emit: &mut impl FnMut(&str)) {
        let text = String::from_utf8_lossy(&self.partial);
        let line = text.trim_end_matches('\r');
        if !line.is_empty() {
            emit(line);
        }
        self.partial.clear();
    }
}

/// Takes the flush markers out of a line: the text that is left, and the
/// highest marker number found.
fn split_flush_markers(line: &str) -> (String, Option<u64>) {
    let mut text = String::with_capacity(line.len());
    let mut highest = None;
    let mut rest = line;
    while let Some(at) = rest.find(FLUSH_PREFIX) {
        text.push_str(&rest[..at]);
        let after = &rest[at + FLUSH_PREFIX.len()..];
        let Some(end) = after.find(FLUSH_END) else {
            // Not a whole marker: keep the text as it is.
            text.push_str(&rest[at..]);
            rest = "";
            break;
        };
        if let Ok(seq) = after[..end].parse::<u64>() {
            highest = highest.max(Some(seq));
        }
        rest = &after[end + FLUSH_END.len_utf8()..];
    }
    text.push_str(rest);
    (text, highest)
}

enum Message {
    Bytes(Vec<u8>),
    /// A flush marker that was in a chunk the reader had to drop: the flush
    /// is still answered, in its place in the queue.
    Flush(u64),
    /// Nothing to read; makes the writer look at its state again.
    Wake,
}

struct Shared {
    files: OnceLock<LogFiles>,
    /// Bytes of the `Message::Bytes` on the queue.
    queued_bytes: AtomicUsize,
    /// Chunks the reader could not queue since the writer last looked.
    dropped_chunks: AtomicU64,
    next_flush: AtomicU64,
    flushed: Mutex<u64>,
    flushed_changed: Condvar,
}

thread_local! {
    /// Set on the two threads of a pump, so [`LogPump::flush`] called there
    /// (a panic hook) does not wait for itself.
    static IS_PUMP_THREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The two threads between a byte stream and [`LogFiles`]. See the module
/// documentation for what it guarantees.
pub struct LogPump {
    shared: Arc<Shared>,
    wake: Sender<Message>,
}

impl LogPump {
    /// Starts reading `reader`. Lines are kept in memory (up to 256 KiB)
    /// until [`set_files`](Self::set_files) says where they go, so this can
    /// run before the app knows its data directory.
    ///
    /// `on_reader_end` runs on the reading thread when it stops for any
    /// reason (the stream ended or failed, or the thread panicked), **before
    /// `reader` is dropped**: an app that pointed its stderr at the other end
    /// of a pipe puts stderr back there, so `eprintln!` does not start
    /// failing on a pipe nobody reads.
    ///
    /// An error means a thread could not be started; nothing reads `reader`
    /// then (it is dropped), and `on_reader_end` is not called.
    pub fn start<R>(reader: R, on_reader_end: impl FnOnce() + Send + 'static) -> io::Result<Self>
    where
        R: Read + Send + 'static,
    {
        let shared = Arc::new(Shared {
            files: OnceLock::new(),
            queued_bytes: AtomicUsize::new(0),
            dropped_chunks: AtomicU64::new(0),
            next_flush: AtomicU64::new(0),
            flushed: Mutex::new(0),
            flushed_changed: Condvar::new(),
        });
        // Not a bounded channel: its bound would count chunks, and a pipe
        // hands over chunks of any size. `queued_bytes` is the bound.
        let (tx, rx) = mpsc::channel();

        let writer_shared = shared.clone();
        std::thread::Builder::new()
            .name("banto-log-write".into())
            .spawn(move || {
                IS_PUMP_THREAD.with(|flag| flag.set(true));
                Writer::new(writer_shared, std::process::id()).run(rx);
            })?;

        let reader_shared = shared.clone();
        let reader_tx = tx.clone();
        std::thread::Builder::new()
            .name("banto-log-read".into())
            .spawn(move || {
                IS_PUMP_THREAD.with(|flag| flag.set(true));
                let mut reader = reader;
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    read_loop(&mut reader, &reader_tx, &reader_shared);
                }));
                on_reader_end();
                drop(reader);
            })?;

        Ok(Self { shared, wake: tx })
    }

    /// Where the lines go. The first call decides; later calls do nothing.
    /// Returns at once (the files are touched on the writing thread).
    pub fn set_files(&self, files: LogFiles) {
        if self.shared.files.set(files).is_ok() {
            let _ = self.wake.send(Message::Wake);
        }
    }

    /// Waits until everything written to the stream so far is in the file
    /// (or was given up on), at most `timeout`. `write_marker` must write the
    /// text it is given to the stream, e.g. `|m| eprint!("{m}")`. For the
    /// moments just before the process ends (a panic hook, an exit path).
    ///
    /// `false` = not confirmed in time. Called on one of the pump's own
    /// threads it returns `false` at once.
    pub fn flush(&self, write_marker: impl FnOnce(&str), timeout: Duration) -> bool {
        if IS_PUMP_THREAD.with(|flag| flag.get()) {
            return false;
        }
        let seq = self.shared.next_flush.fetch_add(1, Ordering::Relaxed) + 1;
        write_marker(&format!("{FLUSH_PREFIX}{seq}{FLUSH_END}\n"));
        let guard = self
            .shared
            .flushed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (done, _) = self
            .shared
            .flushed_changed
            .wait_timeout_while(guard, timeout, |done| *done < seq)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *done >= seq
    }
}

/// Reads and queues, nothing else: this is what keeps the writers of the
/// stream from waiting. Never blocks on the queue: past [`QUEUE_MAX_BYTES`]
/// a chunk is dropped and counted.
fn read_loop(reader: &mut impl Read, tx: &Sender<Message>, shared: &Shared) {
    let mut buf = [0u8; CHUNK_BYTES];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                let chunk = &buf[..n];
                // A failed `send` = the writing thread is gone: keep reading
                // (and discarding), so nobody blocks.
                if shared.queued_bytes.load(Ordering::Relaxed) + n > QUEUE_MAX_BYTES {
                    shared.dropped_chunks.fetch_add(1, Ordering::Relaxed);
                    let (_, flush) = split_flush_markers(&String::from_utf8_lossy(chunk));
                    if let Some(seq) = flush {
                        let _ = tx.send(Message::Flush(seq));
                    }
                } else {
                    shared.queued_bytes.fetch_add(n, Ordering::Relaxed);
                    let _ = tx.send(Message::Bytes(chunk.to_vec()));
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

struct Writer {
    shared: Arc<Shared>,
    pid: u32,
    lines: LineAssembler,
    /// Formatted lines not yet in the file.
    pending: String,
    /// Lines given up on since the last successful write.
    lost_lines: u64,
    /// Highest flush marker seen and not yet answered.
    flush_seen: Option<u64>,
    /// Set by a failed write: no new try before this.
    retry_at: Option<Instant>,
}

impl Writer {
    fn new(shared: Arc<Shared>, pid: u32) -> Self {
        Self {
            shared,
            pid,
            lines: LineAssembler::default(),
            pending: String::new(),
            lost_lines: 0,
            flush_seen: None,
            retry_at: None,
        }
    }

    fn run(mut self, rx: Receiver<Message>) {
        loop {
            // With a failed write waiting, wake up to try again even when
            // no new line comes.
            let first = match self.retry_at {
                None => match rx.recv() {
                    Ok(message) => Some(message),
                    Err(_) => return,
                },
                Some(_) => match rx.recv_timeout(RETRY_WAIT) {
                    Ok(message) => Some(message),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                },
            };
            let mut taken = first.map_or(0, |message| self.take(message));
            while taken < BATCH_BYTES {
                match rx.try_recv() {
                    Ok(message) => taken += self.take(message),
                    Err(_) => break,
                }
            }
            self.write_out();
        }
    }

    /// Returns the bytes taken off the queue.
    fn take(&mut self, message: Message) -> usize {
        let bytes = match message {
            Message::Bytes(bytes) => bytes,
            Message::Flush(seq) => {
                self.flush_seen = self.flush_seen.max(Some(seq));
                return 0;
            }
            Message::Wake => return 0,
        };
        self.shared
            .queued_bytes
            .fetch_sub(bytes.len(), Ordering::Relaxed);
        let mut found = Vec::new();
        self.lines.push(&bytes, |line| found.push(line.to_string()));
        for line in found {
            let (text, flush) = split_flush_markers(&line);
            self.flush_seen = self.flush_seen.max(flush);
            if !text.is_empty() {
                self.add_line(&text);
            }
        }
        bytes.len()
    }

    fn add_line(&mut self, text: &str) {
        let line = format_line(SystemTime::now(), self.pid, text);
        if self.pending.len() + line.len() > PENDING_MAX_BYTES {
            self.lost_lines += 1;
        } else {
            self.pending.push_str(&line);
        }
    }

    /// Appends what is pending, if there is a place for it, and answers the
    /// flush requests seen so far (also when the write failed: a flush waits
    /// for the attempt, not for the disk to come back).
    fn write_out(&mut self) {
        let may_try =
            self.flush_seen.is_some() || self.retry_at.is_none_or(|at| Instant::now() >= at);
        let shared = self.shared.clone();
        if let Some(files) = shared.files.get().filter(|_| may_try) {
            let dropped = shared.dropped_chunks.swap(0, Ordering::Relaxed);
            if dropped > 0 {
                self.add_line(&format!(
                    "banto: ログの書き込みが追いつかず、出力の一部（{dropped} 回分）を捨てました"
                ));
            }
            if !self.pending.is_empty() {
                let note = if self.lost_lines > 0 {
                    format_line(
                        SystemTime::now(),
                        self.pid,
                        &format!(
                            "banto: ログを書けなかった間の {} 行を捨てました",
                            self.lost_lines
                        ),
                    )
                } else {
                    String::new()
                };
                let text = format!("{}{note}", self.pending);
                if files.append(&text).is_ok() {
                    self.pending.clear();
                    self.lost_lines = 0;
                    self.retry_at = None;
                } else {
                    // The text stays pending (bounded by `add_line`) for
                    // the next try.
                    self.retry_at = Some(Instant::now() + RETRY_WAIT);
                }
            }
        }
        if let Some(seq) = self.flush_seen.take() {
            let mut done = self
                .shared
                .flushed
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *done = (*done).max(seq);
            self.shared.flushed_changed.notify_all();
        }
    }
}

#[cfg(test)]
mod tests;
