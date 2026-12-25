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
    let mut writer = writer.try_clone().unwrap();
    pump.flush(
        move |marker| writer.write_all(marker.as_bytes()).unwrap(),
        WAIT,
    )
}

/// Dummy secrets with no three characters in common with anything else in
/// these tests.
const PASSWORD: &str = "Zq7xKp9wLm3";
const USER: &str = "admin_usr";

/// The shapes the redaction knows.
fn secret_forms() -> Vec<String> {
    vec![
        format!("password='{PASSWORD}'"),
        format!("password={PASSWORD}"),
        format!("password = \"{PASSWORD}\""),
        format!("postgres://{USER}:{PASSWORD}@db.internal/app"),
    ]
}

/// No piece (3 bytes or more) of a dummy secret is in `text`.
fn assert_no_fragment(text: &str, context: &str) {
    for secret in [PASSWORD, USER] {
        for piece in secret.as_bytes().windows(3) {
            let piece = std::str::from_utf8(piece).unwrap();
            assert!(
                !text.contains(piece),
                "`{piece}` is left ({context}): {text}"
            );
        }
    }
}

/// The text of the lines in `pending`, without time and process id.
fn pending_lines(writer: &Writer) -> Vec<String> {
    writer
        .pending
        .lines()
        .map(|line| {
            line.split_once("] ")
                .expect("a formatted line")
                .1
                .to_string()
        })
        .collect()
}

fn new_writer() -> Writer {
    Writer::new(Arc::new(Shared::new()), 1)
}

/// What the reader would queue for `bytes` when nothing is dropped.
fn take_bytes(writer: &mut Writer, bytes: &[u8]) {
    for chunk in bytes.chunks(CHUNK_BYTES) {
        writer
            .shared
            .queued_bytes
            .fetch_add(chunk.len() + MESSAGE_COST, Ordering::Relaxed);
        writer.take(Message::Bytes(chunk.to_vec()));
    }
}

/// Hands out `chunks` one `read` at a time. A chunk marked `true` finds the
/// queue full, so `read_loop` drops it.
struct Script {
    chunks: std::collections::VecDeque<(Vec<u8>, bool)>,
    shared: Arc<Shared>,
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some((chunk, dropped)) = self.chunks.pop_front() else {
            return Ok(0);
        };
        let waiting = if dropped { QUEUE_MAX_BYTES } else { 0 };
        self.shared.queued_bytes.store(waiting, Ordering::Relaxed);
        buf[..chunk.len()].copy_from_slice(&chunk);
        Ok(chunk.len())
    }
}

/// Runs `read_loop` over `chunks`: the messages it queued.
fn read_script(shared: &Arc<Shared>, chunks: &[(&[u8], bool)]) -> Vec<Message> {
    let (tx, rx) = mpsc::channel();
    let mut script = Script {
        chunks: chunks
            .iter()
            .map(|(chunk, dropped)| (chunk.to_vec(), *dropped))
            .collect(),
        shared: shared.clone(),
    };
    read_loop(&mut script, &tx, shared);
    drop(tx);
    // The writer takes its cost off for every message: start high enough.
    shared
        .queued_bytes
        .store(QUEUE_MAX_BYTES, Ordering::Relaxed);
    rx.iter().collect()
}

/// The lines a writer makes of what `read_loop` queued for `chunks`.
fn lines_of_script(chunks: &[(&[u8], bool)]) -> Vec<String> {
    let shared = Arc::new(Shared::new());
    let mut writer = Writer::new(shared.clone(), 1);
    for message in read_script(&shared, chunks) {
        writer.take(message);
    }
    assert_eq!(writer.lost_lines, 0);
    pending_lines(&writer)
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
    let mut emit = |event: LineEvent| out.push(event);
    lines.push(b"first li", &mut emit);
    lines.push(b"ne\r\n\nsecond\nthi", &mut emit);
    lines.push(b"rd \xff\n", &mut emit);
    let line = |text: &str| LineEvent::Line(text.to_string());
    assert_eq!(
        out,
        [line("first line"), line("second"), line("third \u{fffd}")]
    );
}

#[test]
fn a_line_longer_than_the_limit_gives_its_first_part_and_nothing_more() {
    let mut lines = LineAssembler::default();
    let mut out = Vec::new();
    let mut emit = |event: LineEvent| out.push(event);
    // Exactly the limit is still a whole line.
    lines.push(&vec![b'a'; MAX_LINE_BYTES], &mut emit);
    lines.push(b"\n", &mut emit);
    lines.push(&vec![b'b'; MAX_LINE_BYTES + 10], &mut emit);
    lines.push(b"more of it", &mut emit);
    lines.push(b"\nnext\n", &mut emit);
    assert_eq!(
        out,
        [
            LineEvent::Line("a".repeat(MAX_LINE_BYTES)),
            LineEvent::Head("b".repeat(MAX_LINE_BYTES)),
            LineEvent::LongLineEnd(20),
            LineEvent::Line("next".to_string()),
        ]
    );
}

#[test]
fn a_flush_marker_is_found_in_text_that_is_thrown_away() {
    let marker = |seq: u64| format!("{FLUSH_PREFIX}{seq}{FLUSH_END}");
    let mut lines = LineAssembler::default();
    let mut out = Vec::new();
    // In a normal line: answered after the line.
    lines.push(format!("text{}\n", marker(1)).as_bytes(), |event| {
        out.push(event)
    });
    assert_eq!(out.len(), 2);
    assert!(matches!(&out[0], LineEvent::Line(line) if line.starts_with("text")));
    assert_eq!(out[1], LineEvent::Flush(1));
    out.clear();

    // Across the cut of a long line: not part of the first part, answered.
    let whole = marker(2);
    let (start, end) = whole.split_at(5);
    lines.push(&vec![b'c'; MAX_LINE_BYTES - start.len()], |event| {
        out.push(event)
    });
    lines.push(start.as_bytes(), |event| out.push(event));
    lines.push(end.as_bytes(), |event| out.push(event));
    // In the part thrown away, in two pieces.
    let whole = marker(3);
    let (start, end) = whole.split_at(9);
    lines.push(format!("dropped text{start}").as_bytes(), |event| {
        out.push(event)
    });
    lines.push(format!("{end}\n").as_bytes(), |event| out.push(event));
    assert_eq!(
        out,
        [
            LineEvent::Head("c".repeat(MAX_LINE_BYTES - 5)),
            LineEvent::Flush(2),
            LineEvent::Flush(3),
            LineEvent::LongLineEnd(marker(2).len() + 12 + marker(3).len()),
        ]
    );
    out.clear();

    // After a gap, up to the next line end.
    lines.push(b"half a li", |event| out.push(event));
    lines.gap(false, |event| out.push(event));
    lines.push(
        format!("ne's end{}\nwhole\n", marker(4)).as_bytes(),
        |event| out.push(event),
    );
    assert_eq!(
        out,
        [LineEvent::Flush(4), LineEvent::Line("whole".to_string())]
    );

    // What only looks like a marker is none.
    let mut scanner = MarkerScanner::default();
    let near = format!(
        "{FLUSH_PREFIX}x{FLUSH_END}{FLUSH_PREFIX}{FLUSH_END}{}",
        marker(5)
    );
    let found: Vec<_> = near
        .bytes()
        .filter_map(|b| scanner.feed(b, false))
        .collect();
    assert_eq!(found, [(5, false)]);
}

#[test]
fn the_first_part_of_a_long_line_keeps_nothing_of_a_secret_at_the_cut() {
    for secret in secret_forms() {
        // The cut at every place in, before and after the secret.
        for before_cut in 0..=secret.len() + 1 {
            let context = format!("{secret}, {before_cut} bytes before the cut");
            let mut writer = new_writer();
            let mut stream = format!("line before {secret}\n").into_bytes();
            stream.extend(vec![b'-'; MAX_LINE_BYTES - 1 - before_cut]);
            stream.extend(format!(" {secret} tail {}\n", "-".repeat(50)).bytes());
            stream.extend(b"next line ok\n");
            take_bytes(&mut writer, &stream);
            assert_no_fragment(&writer.pending, &context);
            let lines = pending_lines(&writer);
            assert_eq!(lines.len(), 4, "{context}: {lines:?}");
            assert!(lines[0].starts_with("line before "), "{context}");
            assert!(lines[1].starts_with("-----"), "{context}");
            assert!(
                lines[1].ends_with("...（長すぎる行。続きは捨てます）"),
                "{context}: {}",
                lines[1]
            );
            assert!(!lines[1].contains("tail"), "{context}");
            let rest = secret.len() + 56 - before_cut;
            assert_eq!(
                lines[2],
                format!("banto: 長すぎる行の続き（{rest} バイト）を捨てました"),
                "{context}"
            );
            assert_eq!(lines[3], "next line ok", "{context}");
        }
    }
    // A secret wholly in the first part is redacted as in any line, and the
    // text after it stays.
    let mut writer = new_writer();
    let mut stream = format!("postgres://{USER}:{PASSWORD}@host/db kept ").into_bytes();
    stream.extend(vec![b'-'; MAX_LINE_BYTES]);
    stream.push(b'\n');
    take_bytes(&mut writer, &stream);
    assert!(pending_lines(&writer)[0].starts_with("postgres://***@host/db kept ---"));
}

#[test]
fn a_password_value_right_after_the_cut_is_not_written() {
    // The example of the review of #1375: the limit falls between
    // `password=` and its value.
    let mut writer = new_writer();
    let stream = format!("{}password=hunter2\nnext line ok\n", "x".repeat(16_375));
    assert_eq!(16_375 + "password=".len(), MAX_LINE_BYTES);
    take_bytes(&mut writer, stream.as_bytes());
    assert!(!writer.pending.contains("hunter2") && !writer.pending.contains("unter"));
    let lines = pending_lines(&writer);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].ends_with("xxxpassword=*** ...（長すぎる行。続きは捨てます）"));
    assert_eq!(lines[1], "banto: 長すぎる行の続き（7 バイト）を捨てました");
    assert_eq!(lines[2], "next line ok");
}

#[test]
fn a_gap_leaves_nothing_of_a_secret_around_it() {
    for secret in secret_forms() {
        for at in 0..=secret.len() {
            let context = format!("{secret}, split at {at}");
            let (start, end) = secret.split_at(at);
            let tail = format!("{end} end of it\nnext line ok\n");
            // The dropped chunk has the start of the secret: what follows
            // would start in the middle of it.
            let dropped = format!("x{start}");
            let lines = lines_of_script(&[
                (b"before ok\nstart of it ", false),
                (dropped.as_bytes(), true),
                (tail.as_bytes(), false),
            ]);
            assert_no_fragment(&lines.join("\n"), &context);
            assert_eq!(lines.len(), 3, "{context}: {lines:?}");
            assert_eq!(lines[0], "before ok", "{context}");
            assert_eq!(
                lines[1],
                format!(
                    "banto: ログの書き込みが追いつかず、ここで出力の一部（{} バイト）を捨てました",
                    at + 1
                ),
                "{context}"
            );
            assert_eq!(lines[2], "next line ok", "{context}");

            // The dropped chunk has the end of the secret: the start must
            // not be joined to what comes after the gap.
            let head = format!("before ok\nstart of it {start}");
            let lines = lines_of_script(&[
                (head.as_bytes(), false),
                (format!("{end} more").as_bytes(), true),
                (b" end of it\nnext line ok\n", false),
            ]);
            assert_no_fragment(&lines.join("\n"), &context);
            assert_eq!(lines.len(), 3, "{context}: {lines:?}");
            assert_eq!((&*lines[0], &*lines[2]), ("before ok", "next line ok"));
        }
    }
}

#[test]
fn a_gap_that_ends_at_a_line_end_keeps_the_next_line() {
    let lines = lines_of_script(&[
        (b"before ok\nno end he", false),
        (b"re\ndropped\n", true),
        (b"also dropped\n", true),
        (b"next line ok\n", false),
    ]);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "before ok");
    assert!(
        lines[1].contains("（24 バイト）を捨てました"),
        "{}",
        lines[1]
    );
    assert_eq!(lines[2], "next line ok");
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
    let shared = Shared::new();
    // Nobody takes from the queue: 2 chunks fit under the bound, the other
    // 8 are dropped - but the flush marker in the last one still gets through.
    let cost = CHUNK_BYTES + MESSAGE_COST;
    shared
        .queued_bytes
        .store(QUEUE_MAX_BYTES - cost * 2, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    let marker = format!("{FLUSH_PREFIX}9{FLUSH_END}\n");
    let mut input = vec![b'a'; CHUNK_BYTES * 10 - marker.len()];
    input.extend_from_slice(marker.as_bytes());
    read_loop(&mut Cursor::new(input), &tx, &shared);
    assert_eq!(shared.queued_bytes.load(Ordering::Relaxed), QUEUE_MAX_BYTES);
    let queued: Vec<Message> = rx.try_iter().collect();
    assert_eq!(queued.len(), 4);
    assert!(matches!(queued[0], Message::Bytes(_)) && matches!(queued[1], Message::Bytes(_)));
    let dropped = (CHUNK_BYTES * 8) as u64;
    assert!(matches!(queued[2], Message::Gap { bytes, at_line_end: true } if bytes == dropped));
    assert!(matches!(queued[3], Message::ReaderFlush));
    assert_eq!(shared.reader_flush.load(Ordering::SeqCst), 9);
    // The receiver is gone: everything is read and discarded.
    drop(rx);
    let mut input = Cursor::new(vec![b'a'; CHUNK_BYTES * 10]);
    read_loop(&mut input, &tx, &shared);
    assert_eq!(input.position(), (CHUNK_BYTES * 10) as u64);
}

#[test]
fn the_messages_for_dropped_chunks_do_not_pile_up() {
    let marker = |seq: u64| format!("{FLUSH_PREFIX}{seq}{FLUSH_END}\n");
    // 1000 dropped chunks in a row, each with a flush marker, and nobody
    // taking from the queue: one flush message, and the gap on each side.
    let shared = Arc::new(Shared::new());
    let chunks: Vec<Vec<u8>> = (1..=1000).map(|seq| marker(seq).into_bytes()).collect();
    let script: Vec<(&[u8], bool)> = chunks.iter().map(|chunk| (&chunk[..], true)).collect();
    let queued = read_script(&shared, &script);
    assert_eq!(queued.len(), 3);
    assert!(matches!(queued[0], Message::Gap { .. }));
    assert!(matches!(queued[1], Message::ReaderFlush));
    assert!(matches!(queued[2], Message::Gap { .. }));
    assert_eq!(shared.reader_flush.load(Ordering::SeqCst), 1000);
    // The writer answers the highest of them.
    let mut writer = Writer::new(shared.clone(), 1);
    for message in queued {
        writer.take(message);
    }
    assert_eq!(writer.flush_seen, Some(1000));
    assert!(!shared.reader_flush_queued.load(Ordering::SeqCst));

    // Very small chunks: the bound counts each message, not only its bytes.
    let shared = Shared::new();
    let (tx, rx) = mpsc::channel();
    struct OneByte(usize);
    impl Read for OneByte {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.min(1);
            self.0 -= n;
            buf[..n].fill(b'a');
            Ok(n)
        }
    }
    read_loop(&mut OneByte(QUEUE_MAX_BYTES / 8), &tx, &shared);
    let most = QUEUE_MAX_BYTES / (1 + MESSAGE_COST) + 1;
    assert!(rx.try_iter().count() <= most);
}

#[test]
fn a_flush_marker_cut_by_a_dropped_chunk_is_still_answered() {
    let marker = format!("{FLUSH_PREFIX}7{FLUSH_END}\n");
    let (start, end) = marker.as_bytes().split_at(6);
    for (first_dropped, second_dropped) in [(false, true), (true, false), (true, true)] {
        let shared = Arc::new(Shared::new());
        let queued = read_script(
            &shared,
            &[
                (b"a line\n", false),
                (start, first_dropped),
                (end, second_dropped),
            ],
        );
        let mut writer = Writer::new(shared, 1);
        for message in queued {
            writer.take(message);
        }
        assert_eq!(
            writer.flush_seen,
            Some(7),
            "{first_dropped} {second_dropped}"
        );
        assert_eq!(
            pending_lines(&writer).len(),
            2,
            "the line and the gap's note"
        );
    }
}

#[test]
fn a_flush_answers_inside_a_long_line() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path());
    let (pump, mut writer) = pump_on_pipe();
    pump.set_files(files.clone());
    // No line end: the flush marker comes in the part that is thrown away.
    writer.write_all(&vec![b'k'; MAX_LINE_BYTES * 2]).unwrap();
    assert!(flush(&pump, &writer));
    writeln!(writer, "next").unwrap();
    assert!(flush(&pump, &writer));
    let text = read(&files.current_path());
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].ends_with("kkk ...（長すぎる行。続きは捨てます）"));
    assert!(lines[1].contains("長すぎる行の続き（"));
    assert!(lines[2].ends_with("] next"));
    assert!(!text.contains(FLUSH_PREFIX));
}

#[test]
fn flush_returns_in_time_when_the_marker_cannot_be_written() {
    let (pump, _writer) = pump_on_pipe();
    let (release, wait) = mpsc::channel::<()>();
    let started = Instant::now();
    // A write that waits, like a full pipe nobody reads.
    let flushed = pump.flush(
        move |_marker| {
            let _ = wait.recv_timeout(WAIT);
        },
        Duration::from_millis(300),
    );
    let took = started.elapsed();
    drop(release);
    assert!(!flushed);
    assert!(took < Duration::from_secs(3), "{took:?}");
}

/// A pipe's reading end that panics in the next `read` after `armed` is set.
struct PanicsOnce {
    inner: io::PipeReader,
    armed: Arc<AtomicBool>,
}

impl Read for PanicsOnce {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.armed.swap(false, Ordering::SeqCst) {
            panic!("the reading thread panics (a test)");
        }
        self.inner.read(buf)
    }
}

#[test]
fn after_a_panic_of_the_reading_thread_writers_get_out_and_notes_reach_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let files = LogFiles::new(dir.path());
    let (reader, mut writer) = io::pipe().unwrap();
    let armed = Arc::new(AtomicBool::new(false));
    let pump = Arc::new(OnceLock::<LogPump>::new());
    let (ended_tx, ended_rx) = mpsc::channel();
    let pump_at_end = pump.clone();
    let started = LogPump::start(
        PanicsOnce {
            inner: reader,
            armed: armed.clone(),
        },
        move || {
            // What a panic hook can do on the reading thread.
            let pump = pump_at_end.get().expect("set before the panic");
            let noted = pump.note("noted on the reading thread");
            let flushed = pump.flush(|_| unreachable!("the stream is not used"), WAIT);
            ended_tx
                .send((on_reading_thread(), noted, flushed))
                .unwrap();
        },
    )
    .unwrap();
    assert!(pump.set(started).is_ok());
    let pump = pump.get().unwrap();
    pump.set_files(files.clone());
    assert!(!on_reading_thread() && !pump.stream_ended());
    writeln!(writer, "before the panic").unwrap();
    assert!(flush(pump, &writer));

    // Far more than a pipe holds: the writer would wait for good, or fail,
    // if nothing read the pipe after the panic.
    armed.store(true, Ordering::SeqCst);
    let (written_tx, written_rx) = mpsc::channel();
    let mut big_writer = writer.try_clone().unwrap();
    std::thread::spawn(move || {
        let line = format!("{}\n", "w".repeat(1023));
        let result = (0..1024).try_for_each(|_| big_writer.write_all(line.as_bytes()));
        written_tx.send(result.is_ok()).unwrap();
    });
    assert_eq!(ended_rx.recv_timeout(WAIT), Ok((true, true, true)));
    assert_eq!(
        written_rx.recv_timeout(WAIT),
        Ok(true),
        "the writer got out"
    );
    assert!(pump.stream_ended());

    // The stream is thrown away from here on; a note and a flush still work.
    writeln!(writer, "written after the panic").unwrap();
    assert!(pump.note(&format!(
        "noted after the panic password={PASSWORD}\nsecond line"
    )));
    let started = Instant::now();
    assert!(pump.flush(|_| unreachable!("the stream is not used"), WAIT));
    assert!(started.elapsed() < WAIT);
    let text = read(&files.current_path());
    assert!(text.contains("] before the panic\n"), "{text}");
    assert!(text.contains("] noted on the reading thread\n"));
    assert!(text.contains("] noted after the panic password=***\n"));
    assert!(text.contains("] second line\n"));
    assert!(!text.contains("written after the panic") && !text.contains(PASSWORD));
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
