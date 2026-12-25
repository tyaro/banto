use super::*;
use std::io::Cursor;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

const WAIT: Duration = Duration::from_secs(10);

fn read(path: &std::path::Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// A pump on a real pipe, like the app's stderr.
fn pump_on_pipe() -> (LogPump, io::PipeWriter) {
    let (reader, writer) = io::pipe().unwrap();
    (LogPump::start(reader, || {}).unwrap(), writer)
}

fn flush(pump: &LogPump, writer: &io::PipeWriter) -> bool {
    let mut writer = writer;
    pump.flush(|marker| writer.write_all(marker.as_bytes()).unwrap(), WAIT)
}

#[test]
fn rotation_keeps_the_limit_and_the_generations() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path().join("logs")).with_limits(100, 2);
    // 40 bytes each: two fit in a file, the third moves it away.
    for n in 0..9 {
        files.append(&format!("{n}{}\n", "x".repeat(38))).unwrap();
    }
    let firsts = |path: PathBuf| -> Vec<char> {
        read(&path)
            .lines()
            .filter_map(|l| l.chars().next())
            .collect()
    };
    assert_eq!(firsts(files.current_path()), ['8']);
    assert_eq!(firsts(files.generation_path(1)), ['6', '7']);
    assert_eq!(firsts(files.generation_path(2)), ['4', '5']);
    assert!(!files.generation_path(3).exists(), "only 2 earlier files");
    for path in [
        files.current_path(),
        files.generation_path(1),
        files.generation_path(2),
    ] {
        assert!(fs::metadata(path).unwrap().len() <= 100);
    }
}

#[test]
fn no_generations_means_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path()).with_limits(50, 0);
    for n in 0..5 {
        files.append(&format!("{n}{}\n", "x".repeat(28))).unwrap();
    }
    assert_eq!(read(&files.current_path()).lines().count(), 1);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_current_file_that_cannot_be_moved_is_started_over() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path()).with_limits(50, 1);
    // A directory where `app.1.log` should go: the rename fails.
    fs::create_dir_all(files.generation_path(1).join("in-the-way")).unwrap();
    for n in 0..5 {
        files.append(&format!("{n}{}\n", "x".repeat(28))).unwrap();
    }
    assert!(fs::metadata(files.current_path()).unwrap().len() <= 50);
    assert!(read(&files.current_path()).starts_with('4'));
}

#[test]
fn a_line_carries_time_and_pid_and_no_secret() {
    let line = format_line(
        SystemTime::UNIX_EPOCH + Duration::from_secs(86_400),
        42,
        "connect postgres://app:s3cret@db/x password=hunter2 failed",
    );
    assert_eq!(
        line,
        "1970-01-02T00:00:00Z [42] connect postgres://***@db/x password=*** failed\n"
    );
    // A line `report_internal` already redacted comes out the same.
    let again = format_line(
        SystemTime::UNIX_EPOCH,
        1,
        "banto: internal error id=1a2b3c4d: postgres://***@db/x password=***",
    );
    assert!(again.ends_with("id=1a2b3c4d: postgres://***@db/x password=***\n"));
}

#[test]
fn lines_are_cut_at_line_ends_across_chunks() {
    let mut lines = LineAssembler::default();
    let mut out = Vec::new();
    let mut emit = |line: &str| out.push(line.to_string());
    lines.push(b"first li", &mut emit);
    lines.push(b"ne\r\n\nsecond\nthi", &mut emit);
    lines.push(b"rd \xff\n", &mut emit);
    assert_eq!(out, ["first line", "second", "third \u{fffd}"]);
}

#[test]
fn a_line_without_an_end_is_cut_at_the_limit() {
    let mut lines = LineAssembler::default();
    let mut out = Vec::new();
    lines.push(&vec![b'a'; MAX_LINE_BYTES + 10], |line| {
        out.push(line.len())
    });
    lines.push(b"\n", |line| out.push(line.len()));
    assert_eq!(out, [MAX_LINE_BYTES, 10]);
}

#[test]
fn flush_markers_are_taken_out_of_a_line() {
    let marker = |seq: u64| format!("{FLUSH_PREFIX}{seq}{FLUSH_END}");
    assert_eq!(split_flush_markers("plain"), ("plain".to_string(), None));
    assert_eq!(split_flush_markers(&marker(3)), (String::new(), Some(3)));
    assert_eq!(
        split_flush_markers(&format!("half a line{}{}", marker(7), marker(5))),
        ("half a line".to_string(), Some(7))
    );
    let broken = format!("{FLUSH_PREFIX}12");
    assert_eq!(split_flush_markers(&broken), (broken.clone(), None));
}

#[test]
fn the_pump_writes_redacted_lines_and_flush_waits_for_them() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path().join("logs"));
    let (pump, mut writer) = pump_on_pipe();
    // Before the directory is known: kept in memory.
    writeln!(writer, "early postgres://u:secret-pw@h/d").unwrap();
    assert!(flush(&pump, &writer));
    assert!(!files.current_path().exists());

    pump.set_files(files.clone());
    pump.set_files(LogFiles::new(dir.path().join("ignored")));
    writeln!(
        writer,
        "banto: internal error id=1a2b3c4d: password = 'p w' x"
    )
    .unwrap();
    write!(writer, "no line end yet").unwrap();
    assert!(flush(&pump, &writer));

    let text = read(&files.current_path());
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    let pid = std::process::id();
    assert!(lines[0].ends_with(&format!("Z [{pid}] early postgres://***@h/d")));
    assert!(lines[1].ends_with("banto: internal error id=1a2b3c4d: password = *** x"));
    assert!(lines[2].ends_with("no line end yet"));
    assert!(!text.contains("secret-pw") && !text.contains("p w"));
    assert!(!text.contains(FLUSH_PREFIX));
    assert!(!dir.path().join("ignored").exists());
}

#[test]
fn a_directory_that_cannot_be_written_stops_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("a-file");
    fs::write(&blocker, b"x").unwrap();
    let (pump, mut writer) = pump_on_pipe();
    // Under a regular file: the directory cannot be created.
    pump.set_files(LogFiles::new(blocker.join("logs")));
    let started = Instant::now();
    let line = "y".repeat(200);
    // 4 MiB: far more than the pipe and the pending text hold.
    for _ in 0..20_000 {
        writeln!(writer, "{line}").unwrap();
    }
    assert!(
        flush(&pump, &writer),
        "a flush answers after a failed write"
    );
    assert!(started.elapsed() < WAIT);
    assert_eq!(fs::read(&blocker).unwrap(), b"x");
}

#[test]
fn a_failed_write_is_tried_again_without_a_new_line() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("a-file");
    fs::write(&blocker, b"x").unwrap();
    let files = LogFiles::new(blocker.join("logs"));
    let (pump, mut writer) = pump_on_pipe();
    pump.set_files(files.clone());
    writeln!(writer, "kept while the directory was missing").unwrap();
    assert!(flush(&pump, &writer));
    assert!(!files.current_path().exists());
    // The cause goes away; nothing more is written to the stream.
    fs::remove_file(&blocker).unwrap();
    let started = Instant::now();
    while !files.current_path().exists() && started.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(read(&files.current_path()).contains("kept while the directory was missing"));
}

#[test]
fn many_lines_before_the_directory_is_known_do_not_block_and_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path());
    let (pump, mut writer) = pump_on_pipe();
    let line = "z".repeat(1000);
    // 8 MiB with nowhere to go: memory keeps 256 KiB, the rest is counted.
    for n in 0..8192 {
        writeln!(writer, "{n} {line}").unwrap();
    }
    // Everything above has been taken in (kept or counted) once this answers.
    assert!(flush(&pump, &writer));
    pump.set_files(files.clone());
    writeln!(writer, "after").unwrap();
    assert!(flush(&pump, &writer));
    let text = read(&files.current_path());
    assert!(text.len() <= PENDING_MAX_BYTES + 1024, "{}", text.len());
    assert!(text.lines().next().unwrap().contains("] 0 zzz"));
    assert!(text.contains("行を捨てました"), "the loss is noted");
}

#[test]
fn the_reader_never_waits_for_a_full_queue_or_a_gone_writer() {
    let shared = Shared {
        files: OnceLock::new(),
        queued_bytes: AtomicUsize::new(0),
        dropped_chunks: AtomicU64::new(0),
        next_flush: AtomicU64::new(0),
        flushed: Mutex::new(0),
        flushed_changed: Condvar::new(),
    };
    // Nobody takes from the queue: 2 chunks fit under the bound, the other
    // 8 are dropped - but the flush marker in the last one still gets through.
    shared
        .queued_bytes
        .store(QUEUE_MAX_BYTES - CHUNK_BYTES * 2, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    let marker = format!("{FLUSH_PREFIX}9{FLUSH_END}\n");
    let mut input = vec![b'a'; CHUNK_BYTES * 10 - marker.len()];
    input.extend_from_slice(marker.as_bytes());
    read_loop(&mut Cursor::new(input), &tx, &shared);
    assert_eq!(shared.dropped_chunks.load(Ordering::Relaxed), 8);
    assert_eq!(shared.queued_bytes.load(Ordering::Relaxed), QUEUE_MAX_BYTES);
    let queued: Vec<Message> = rx.try_iter().collect();
    assert_eq!(queued.len(), 3);
    assert!(matches!(queued[2], Message::Flush(9)));
    // The receiver is gone: everything is read and discarded.
    drop(rx);
    let mut input = Cursor::new(vec![b'a'; CHUNK_BYTES * 10]);
    read_loop(&mut input, &tx, &shared);
    assert_eq!(input.position(), (CHUNK_BYTES * 10) as u64);
}

#[test]
fn dropped_chunks_are_noted_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path());
    let (pump, mut writer) = pump_on_pipe();
    pump.set_files(files.clone());
    pump.shared.dropped_chunks.store(5, Ordering::Relaxed);
    writeln!(writer, "next").unwrap();
    assert!(flush(&pump, &writer));
    let text = read(&files.current_path());
    assert!(text.contains("（5 回分）を捨てました"), "{text}");
    assert!(text.contains("] next"));
}

#[test]
fn on_reader_end_runs_before_the_reader_is_dropped() {
    struct Ends {
        dropped: Arc<AtomicBool>,
        fail: bool,
    }
    impl Read for Ends {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            if self.fail {
                panic!("a reader that panics");
            }
            Ok(0)
        }
    }
    impl Drop for Ends {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::SeqCst);
        }
    }
    for fail in [false, true] {
        let dropped = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let seen = dropped.clone();
        let _pump = LogPump::start(
            Ends {
                dropped: dropped.clone(),
                fail,
            },
            move || tx.send(seen.load(Ordering::SeqCst)).unwrap(),
        )
        .unwrap();
        let dropped_before = rx.recv_timeout(WAIT).expect("on_reader_end ran");
        assert!(!dropped_before, "fail={fail}");
    }
}

#[test]
fn two_writers_of_the_same_files_do_not_mix_lines() {
    let dir = tempfile::tempdir().unwrap();
    let make = || LogFiles::new(dir.path()).with_limits(4096, 3);
    let threads: Vec<_> = ["aaaa", "bbbb"]
        .into_iter()
        .map(|tag| {
            let files = make();
            std::thread::spawn(move || {
                let line = format!("<{}>\n", tag.repeat(20));
                for _ in 0..400 {
                    // A lost race with the other writer's rotation may fail
                    // one write; it must not damage what is there.
                    let _ = files.append(&line);
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let files = make();
    let mut total = 0;
    for path in
        std::iter::once(files.current_path()).chain((1..=3).map(|n| files.generation_path(n)))
    {
        let text = read(&path);
        // One write of the other writer may land after the size was checked.
        assert!(text.len() <= 4096 + 83, "{}", text.len());
        for line in text.lines() {
            total += 1;
            let whole = line == format!("<{}>", "aaaa".repeat(20))
                || line == format!("<{}>", "bbbb".repeat(20));
            assert!(whole, "a damaged line: {line}");
        }
    }
    assert!(total > 0);
    assert!(!files.generation_path(4).exists());
}
