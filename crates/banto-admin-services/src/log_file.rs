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
//!   the bytes are dropped (a line in the file says where, and how many);
//!   when the second thread is gone the first keeps reading and discards.
//!   If the first thread panics it goes on reading and discards, so a writer
//!   never meets a stream nobody reads - **as long as nothing stops that
//!   thread inside its own panic** ([`on_reading_thread`] says what a panic
//!   hook has to do for that).
//! - **Nothing here stops the app.** A directory that cannot be written, a
//!   full disk or a failed rotation loses log lines (a later line says how
//!   many), never more.
//! - **The files are bounded**: [`LogFiles`] keeps the current file and a
//!   fixed number of earlier ones, each up to a byte limit.
//! - **Every line goes through [`banto_core::error::redact_secrets`]**: the
//!   credentials of a connection URL and a `password=` value are not written.
//!   **Only text that is known from the first byte of its line is written**,
//!   because a piece that starts inside a secret would not be recognised: a
//!   line longer than 16 KiB gives its first part (cut so that nothing of a
//!   secret at the cut stays) and the rest is thrown away, and where bytes
//!   were dropped the line around them is thrown away up to the next line
//!   end. Both leave a line that says so. Not covered, as before: a secret
//!   with a line break inside it (lines are redacted one by one).
//! - **[`LogPump::flush`] returns within its time limit** whatever the state
//!   of the stream.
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
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// Default byte limit of one file.
pub const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Default number of earlier files kept next to the current one.
pub const DEFAULT_GENERATIONS: usize = 3;

/// File name stem: `app.log`, `app.1.log` (the one before), `app.2.log`, ...
const FILE_STEM: &str = "app";
/// Of a line longer than this, only the first part is written.
const MAX_LINE_BYTES: usize = 16 * 1024;
/// The read buffer, and so the largest chunk on the queue.
const CHUNK_BYTES: usize = 8 * 1024;
/// Bytes that may wait on the queue between the two threads.
const QUEUE_MAX_BYTES: usize = 4 * 1024 * 1024;
/// Counted on top of a queued chunk's bytes, so a stream that arrives in
/// very small chunks cannot make the queue long either.
const MESSAGE_COST: usize = 64;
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

/// What may be written of the first part of a line whose rest is thrown
/// away: `head` after [`banto_core::error::redact_secrets`], with nothing of
/// a secret the cut went through.
///
/// The redaction reads from left to right, and the cut can only be inside
/// one of two things it looks for:
///
/// - a `password=` value. A value (quoted or not) that has no end in `head`
///   is replaced up to the end, so nothing of it stays.
/// - a URL. Its credentials are only recognised by the `@` after them, which
///   may be in the part thrown away - so when the last word of `head` has a
///   `://`, everything after that `://` goes. (A URL cannot contain white
///   space, so no URL that started earlier reaches the cut.)
fn redacted_head(head: &str) -> String {
    let last_word = head.rsplit(char::is_whitespace).next().unwrap_or("");
    let word_start = head.len() - last_word.len();
    let safe = match last_word.find("://") {
        Some(at) => &head[..word_start + at + "://".len()],
        None => head,
    };
    banto_core::error::redact_secrets(safe)
}

/// Finds the markers of [`LogPump::flush`] in a byte stream, also when one
/// arrives in several pieces. Holds at most one marker's bytes.
#[derive(Default)]
struct MarkerScanner {
    /// The start of a marker seen so far (always a valid start), or empty.
    candidate: Vec<u8>,
    /// Some byte of `candidate` came with `dropped`.
    tainted: bool,
}

impl MarkerScanner {
    /// The digits of a `u64`.
    const MAX_DIGITS: usize = 20;

    /// Takes the next byte of the stream. `Some((number, tainted))` when
    /// this byte ends a marker; `tainted` = part of that marker was fed with
    /// `dropped` (the bytes are not on the queue).
    fn feed(&mut self, byte: u8, dropped: bool) -> Option<(u64, bool)> {
        let prefix = FLUSH_PREFIX.as_bytes();
        self.tainted |= dropped;
        if byte == FLUSH_END as u8 {
            let seq = self
                .candidate
                .get(prefix.len()..)
                .and_then(|digits| std::str::from_utf8(digits).ok())
                .and_then(|digits| digits.parse::<u64>().ok());
            let tainted = self.tainted;
            self.candidate.clear();
            if let Some(seq) = seq {
                self.tainted = false;
                return Some((seq, tainted));
            }
            // Not the end of a marker: it may be the start of one.
            self.candidate.push(byte);
            self.tainted = dropped;
            return None;
        }
        if !self.candidate.is_empty() {
            let at = self.candidate.len();
            let fits = match prefix.get(at) {
                Some(&expected) => byte == expected,
                None => byte.is_ascii_digit() && at < prefix.len() + Self::MAX_DIGITS,
            };
            if fits {
                self.candidate.push(byte);
            } else {
                self.candidate.clear();
            }
        }
        if self.candidate.is_empty() {
            self.tainted = false;
        }
        None
    }

    /// Bytes of an unfinished marker at the end of what was fed.
    fn unfinished(&self) -> usize {
        self.candidate.len()
    }

    fn reset(&mut self) {
        self.candidate.clear();
        self.tainted = false;
    }
}

/// What [`LineAssembler`] finds in the stream.
#[derive(Debug, PartialEq)]
enum LineEvent {
    /// A whole line (without its end; flush markers still in it).
    Line(String),
    /// The first [`MAX_LINE_BYTES`] of a line that is longer. Nothing more
    /// of that line follows: see [`redacted_head`] for what may be written.
    Head(String),
    /// The line of the last `Head` ended; this many bytes of it were thrown
    /// away.
    LongLineEnd(usize),
    /// A flush marker, after the line it was in (or at once, inside a part
    /// that is thrown away).
    Flush(u64),
}

#[derive(Default)]
enum Mode {
    /// Collecting a line.
    #[default]
    Line,
    /// Past [`MAX_LINE_BYTES`]: throwing bytes away (counted) up to the next
    /// line end.
    SkipLongLine(usize),
    /// After a gap that ended inside a line: throwing bytes away up to the
    /// next line end.
    SkipAfterGap,
}

/// Cuts a byte stream into lines. A line is only ever given out from its
/// first byte: a line longer than [`MAX_LINE_BYTES`] gives its first part and
/// then nothing up to its end, and after a gap in the stream
/// ([`LineAssembler::gap`]) the line being collected is thrown away and the
/// stream is taken up again at the next line end. So no piece of text reaches
/// the redaction without the text before it on its line - a piece that
/// starts in the middle of `password='...'` or of a URL's credentials would
/// not be recognised.
#[derive(Default)]
struct LineAssembler {
    partial: Vec<u8>,
    mode: Mode,
    markers: MarkerScanner,
    /// A marker seen in the line being collected; answered after the line.
    line_flush: Option<u64>,
}

impl LineAssembler {
    fn push(&mut self, bytes: &[u8], mut emit: impl FnMut(LineEvent)) {
        for &byte in bytes {
            if let Some((seq, _)) = self.markers.feed(byte, false) {
                match self.mode {
                    Mode::Line => self.line_flush = self.line_flush.max(Some(seq)),
                    _ => emit(LineEvent::Flush(seq)),
                }
            }
            match &mut self.mode {
                Mode::Line if byte == b'\n' => self.end_line(&mut emit),
                Mode::Line => {
                    self.partial.push(byte);
                    if self.partial.len() > MAX_LINE_BYTES {
                        self.cut_long_line(&mut emit);
                    }
                }
                Mode::SkipLongLine(skipped) if byte == b'\n' => {
                    emit(LineEvent::LongLineEnd(*skipped));
                    self.mode = Mode::Line;
                }
                Mode::SkipLongLine(skipped) => *skipped += 1,
                Mode::SkipAfterGap if byte == b'\n' => self.mode = Mode::Line,
                Mode::SkipAfterGap => {}
            }
        }
    }

    /// The stream lost bytes here (the reader could not queue them).
    /// `at_line_end` = the last lost byte was a line end, so the next byte
    /// starts a line.
    fn gap(&mut self, at_line_end: bool, mut emit: impl FnMut(LineEvent)) {
        if let Mode::SkipLongLine(skipped) = self.mode {
            emit(LineEvent::LongLineEnd(skipped));
        }
        // The line being collected lost its end.
        self.partial.clear();
        self.markers.reset();
        if let Some(seq) = self.line_flush.take() {
            emit(LineEvent::Flush(seq));
        }
        self.mode = if at_line_end {
            Mode::Line
        } else {
            Mode::SkipAfterGap
        };
    }

    fn end_line(&mut self, emit: &mut impl FnMut(LineEvent)) {
        let text = String::from_utf8_lossy(&self.partial);
        let line = text.trim_end_matches('\r');
        if !line.is_empty() {
            emit(LineEvent::Line(line.to_string()));
        }
        self.partial.clear();
        if let Some(seq) = self.line_flush.take() {
            emit(LineEvent::Flush(seq));
        }
    }

    fn cut_long_line(&mut self, emit: &mut impl FnMut(LineEvent)) {
        // A marker that is still arriving is not text of the line (the
        // scanner goes on and reports it from the part thrown away).
        let head_len = MAX_LINE_BYTES.min(self.partial.len() - self.markers.unfinished());
        let head = String::from_utf8_lossy(&self.partial[..head_len]).into_owned();
        let skipped = self.partial.len() - head_len;
        self.partial.clear();
        emit(LineEvent::Head(head));
        if let Some(seq) = self.line_flush.take() {
            emit(LineEvent::Flush(seq));
        }
        self.mode = Mode::SkipLongLine(skipped);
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
    /// Bytes of the stream, in order.
    Bytes(Vec<u8>),
    /// The reader could not queue `bytes` bytes that came here in the
    /// stream. `at_line_end` = the last of them was a line end.
    Gap { bytes: u64, at_line_end: bool },
    /// A flush marker was (partly) in bytes the reader could not queue: its
    /// number is in [`Shared::reader_flush`].
    ReaderFlush,
    /// A flush asked for without the stream (see [`LogPump::flush`]).
    Flush(u64),
    /// Text for the file that did not come through the stream
    /// ([`LogPump::note`]).
    Note(String),
    /// Nothing to read; makes the writer look at its state again.
    Wake,
}

struct Shared {
    files: OnceLock<LogFiles>,
    /// What waits on the queue: the bytes of the `Message::Bytes` and
    /// `Message::Note`, plus [`MESSAGE_COST`] for each.
    queued_bytes: AtomicUsize,
    /// Highest marker number the reader found in bytes it could not queue.
    reader_flush: AtomicU64,
    /// A `Message::ReaderFlush` is on the queue (at most one at a time).
    reader_flush_queued: AtomicBool,
    /// The reading thread no longer feeds the queue from the stream.
    reading_ended: AtomicBool,
    next_flush: AtomicU64,
    flushed: Mutex<u64>,
    flushed_changed: Condvar,
}

impl Shared {
    fn new() -> Self {
        Self {
            files: OnceLock::new(),
            queued_bytes: AtomicUsize::new(0),
            reader_flush: AtomicU64::new(0),
            reader_flush_queued: AtomicBool::new(false),
            reading_ended: AtomicBool::new(false),
            next_flush: AtomicU64::new(0),
            flushed: Mutex::new(0),
            flushed_changed: Condvar::new(),
        }
    }
}

const ROLE_READING: u8 = 1;
const ROLE_WRITING: u8 = 2;

thread_local! {
    /// Which of a pump's two threads this is (0 = neither). No destructor,
    /// so it can be read from a panic hook at any time.
    static THREAD_ROLE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// Whether the calling thread is the reading thread of a [`LogPump`].
///
/// For a panic hook of an app whose stderr is the stream: **on this thread
/// the hook must not write to the stream, and must not take a lock a writer
/// of the stream may hold** (std's `eprintln!` and the default panic hook do
/// both). The only thread that empties the stream is the one running the
/// hook, so a full stream - or another thread that waits in a write while
/// holding std's stderr lock - would stop the hook for good. Point stderr
/// away from the stream first, and hand the panic's text to
/// [`LogPump::note`] instead.
pub fn on_reading_thread() -> bool {
    THREAD_ROLE.get() == ROLE_READING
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
    /// `on_reader_end` runs on the reading thread when it stops taking lines
    /// from the stream for any reason (the stream ended or failed, or the
    /// thread panicked), **before `reader` is dropped**: an app that pointed
    /// its stderr at the other end of a pipe puts stderr back there. After
    /// it, the thread goes on reading `reader` and throws the bytes away
    /// until the stream ends or fails: a writer that was already waiting in
    /// a write to a full pipe gets out, with success (closing the reading
    /// end instead would make that write fail, and std's `eprintln!` panics
    /// on a failed write).
    ///
    /// An error means a thread could not be started; nothing reads `reader`
    /// then (it is dropped), and `on_reader_end` is not called.
    pub fn start<R>(reader: R, on_reader_end: impl FnOnce() + Send + 'static) -> io::Result<Self>
    where
        R: Read + Send + 'static,
    {
        let shared = Arc::new(Shared::new());
        // Not a bounded channel: its bound would count chunks, and a pipe
        // hands over chunks of any size. `queued_bytes` is the bound.
        let (tx, rx) = mpsc::channel();

        let writer_shared = shared.clone();
        std::thread::Builder::new()
            .name("banto-log-write".into())
            .spawn(move || {
                THREAD_ROLE.set(ROLE_WRITING);
                Writer::new(writer_shared, std::process::id()).run(rx);
            })?;

        let reader_shared = shared.clone();
        let reader_tx = tx.clone();
        std::thread::Builder::new()
            .name("banto-log-read".into())
            .spawn(move || {
                THREAD_ROLE.set(ROLE_READING);
                let mut reader = reader;
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    read_loop(&mut reader, &reader_tx, &reader_shared);
                }));
                reader_shared.reading_ended.store(true, Ordering::SeqCst);
                on_reader_end();
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    discard(&mut reader);
                }));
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

    /// Whether the reading thread has stopped taking lines from the stream
    /// (it ended or failed, or the thread panicked). What is written to the
    /// stream from then on is thrown away; [`note`](Self::note) still
    /// reaches the file.
    pub fn stream_ended(&self) -> bool {
        self.shared.reading_ended.load(Ordering::SeqCst)
    }

    /// Puts `text` (one or more lines) in the file without the stream. It
    /// goes through the same redaction and limits, and is placed after what
    /// the writing thread has taken from the stream so far. Never waits.
    ///
    /// For what cannot go through the stream: a panic on the reading thread
    /// ([`on_reading_thread`]), or anything after [`stream_ended`](Self::stream_ended).
    ///
    /// `false` = not taken (too much is waiting already, or the writing
    /// thread is gone).
    pub fn note(&self, text: &str) -> bool {
        let cost = text.len() + MESSAGE_COST;
        if self.shared.queued_bytes.load(Ordering::Relaxed) + cost > QUEUE_MAX_BYTES {
            return false;
        }
        self.shared.queued_bytes.fetch_add(cost, Ordering::Relaxed);
        self.wake.send(Message::Note(text.to_string())).is_ok()
    }

    /// Waits until everything written to the stream so far is in the file
    /// (or was given up on). `write_marker` must write the text it is given
    /// to the stream, e.g. `|m| eprint!("{m}")`. For the moments just before
    /// the process ends (a panic hook, an exit path).
    ///
    /// **Returns within `timeout`** (plus the time to start a thread), also
    /// when nothing reads the stream: `write_marker` runs on a thread of its
    /// own, so a write that waits (a full pipe, or std's stderr lock held by
    /// a writer that waits) does not hold the caller. That thread is left
    /// behind if its write never returns. When the thread cannot be started,
    /// nothing is written and the answer is `false` at once.
    ///
    /// On the reading thread, and after [`stream_ended`](Self::stream_ended),
    /// the stream is not used (`write_marker` is not called): the request
    /// goes straight to the writing thread, so it waits for the lines taken
    /// from the stream so far and for [`note`](Self::note).
    ///
    /// `false` = not confirmed in time. Called on the writing thread it
    /// returns `false` at once.
    pub fn flush(
        &self,
        write_marker: impl FnOnce(&str) + Send + 'static,
        timeout: Duration,
    ) -> bool {
        let start = Instant::now();
        let role = THREAD_ROLE.get();
        if role == ROLE_WRITING {
            return false;
        }
        let seq = self.shared.next_flush.fetch_add(1, Ordering::Relaxed) + 1;
        if role == ROLE_READING || self.stream_ended() {
            if self.wake.send(Message::Flush(seq)).is_err() {
                return false;
            }
        } else {
            let marker = format!("{FLUSH_PREFIX}{seq}{FLUSH_END}\n");
            let started = std::thread::Builder::new()
                .name("banto-log-flush".into())
                .spawn(move || write_marker(&marker));
            if started.is_err() {
                return false;
            }
        }
        let guard = self
            .shared
            .flushed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let left = timeout.saturating_sub(start.elapsed());
        let (done, _) = self
            .shared
            .flushed_changed
            .wait_timeout_while(guard, left, |done| *done < seq)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *done >= seq
    }
}

/// A run of chunks the reader could not queue.
#[derive(Default)]
struct Gap {
    bytes: u64,
    at_line_end: bool,
}

/// Tells the writer about the gap, in its place in the queue. One message
/// for a run of dropped chunks, sent when something is queued after it (or
/// the stream ends) - so there is at most one for every other message.
fn close_gap(gap: &mut Option<Gap>, tx: &Sender<Message>) {
    if let Some(gap) = gap.take() {
        let _ = tx.send(Message::Gap {
            bytes: gap.bytes,
            at_line_end: gap.at_line_end,
        });
    }
}

/// Reads and queues, nothing else: this is what keeps the writers of the
/// stream from waiting. Never blocks on the queue: past [`QUEUE_MAX_BYTES`]
/// a chunk is dropped, and the writer is told where ([`Message::Gap`]).
///
/// A flush marker that was (partly) in a dropped chunk is still answered:
/// its number goes to [`Shared::reader_flush`], with one
/// [`Message::ReaderFlush`] on the queue at a time. (When a second such
/// marker comes before the writer reached the first message, both are
/// answered at the first one - the only case where a flush is answered
/// before the writer reached its place.)
fn read_loop(reader: &mut impl Read, tx: &Sender<Message>, shared: &Shared) {
    let mut buf = [0u8; CHUNK_BYTES];
    let mut markers = MarkerScanner::default();
    let mut gap: Option<Gap> = None;
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let chunk = &buf[..n];
                let cost = n + MESSAGE_COST;
                let dropped = shared.queued_bytes.load(Ordering::Relaxed) + cost > QUEUE_MAX_BYTES;
                let mut flush = None;
                for &byte in chunk {
                    if let Some((seq, true)) = markers.feed(byte, dropped) {
                        flush = flush.max(Some(seq));
                    }
                }
                // A failed `send` = the writing thread is gone: keep reading
                // (and discarding), so nobody blocks.
                if dropped {
                    let gap = gap.get_or_insert_with(Gap::default);
                    gap.bytes += n as u64;
                    gap.at_line_end = chunk.last() == Some(&b'\n');
                } else {
                    close_gap(&mut gap, tx);
                    shared.queued_bytes.fetch_add(cost, Ordering::Relaxed);
                    let _ = tx.send(Message::Bytes(chunk.to_vec()));
                }
                if let Some(seq) = flush {
                    shared.reader_flush.fetch_max(seq, Ordering::SeqCst);
                    if !shared.reader_flush_queued.swap(true, Ordering::SeqCst) {
                        close_gap(&mut gap, tx);
                        let _ = tx.send(Message::ReaderFlush);
                    }
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    close_gap(&mut gap, tx);
}

/// Reads and throws away until the stream ends or fails.
fn discard(reader: &mut impl Read) {
    let mut buf = [0u8; CHUNK_BYTES];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return,
            Ok(_) => {}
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
        let mut events = Vec::new();
        let taken = match message {
            Message::Bytes(bytes) => {
                self.lines.push(&bytes, |event| events.push(event));
                bytes.len() + MESSAGE_COST
            }
            Message::Gap { bytes, at_line_end } => {
                self.lines.gap(at_line_end, |event| events.push(event));
                self.events(std::mem::take(&mut events));
                self.add_line(&format!(
                    "banto: ログの書き込みが追いつかず、ここで出力の一部（{bytes} バイト）を捨てました"
                ));
                0
            }
            Message::ReaderFlush => {
                // Cleared before the number is read: a marker the reader
                // finds from here on queues a new message.
                self.shared
                    .reader_flush_queued
                    .store(false, Ordering::SeqCst);
                let seq = self.shared.reader_flush.load(Ordering::SeqCst);
                self.flush_seen = self.flush_seen.max(Some(seq));
                0
            }
            Message::Flush(seq) => {
                self.flush_seen = self.flush_seen.max(Some(seq));
                0
            }
            Message::Note(text) => {
                // Not part of the stream: the line being collected from the
                // stream stays as it is.
                let mut lines = LineAssembler::default();
                lines.push(text.as_bytes(), |event| events.push(event));
                lines.push(b"\n", |event| events.push(event));
                text.len() + MESSAGE_COST
            }
            Message::Wake => 0,
        };
        self.shared.queued_bytes.fetch_sub(taken, Ordering::Relaxed);
        self.events(events);
        taken
    }

    fn events(&mut self, events: Vec<LineEvent>) {
        for event in events {
            match event {
                LineEvent::Line(line) => {
                    let (text, _) = split_flush_markers(&line);
                    if !text.is_empty() {
                        self.add_line(&text);
                    }
                }
                LineEvent::Head(head) => {
                    let (text, _) = split_flush_markers(&head);
                    self.add_line(&format!(
                        "{} ...（長すぎる行。続きは捨てます）",
                        redacted_head(&text)
                    ));
                }
                LineEvent::LongLineEnd(skipped) => self.add_line(&format!(
                    "banto: 長すぎる行の続き（{skipped} バイト）を捨てました"
                )),
                LineEvent::Flush(seq) => self.flush_seen = self.flush_seen.max(Some(seq)),
            }
        }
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
