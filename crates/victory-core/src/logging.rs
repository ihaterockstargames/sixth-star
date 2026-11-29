//! One tracing setup for every binary.
//!
//! Filter with `VICTORY_LOG` (falls back to `RUST_LOG`), e.g.
//! `VICTORY_LOG=victory_loader=trace,info`. Debug and trace output exist
//! only in builds with the `diagnostics` feature; a plain release build
//! logs info and above whatever the filter asks for.
//!
//! `VICTORY_LOG_FILE=<path>`: every line is added to that file too, without
//! colours (`victory play` names one for each start).

use std::io::Write as _;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

pub fn init(default_level: &str) {
    let filter = std::env::var("VICTORY_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(default_level));
    // (Opened again right after it was made: a virus scanner may hold a new
    // file for a moment, so a refusal is tried again a few times.)
    let open = |path: &std::ffi::OsString| {
        let mut tries = 0;
        loop {
            match std::fs::OpenOptions::new().create(true).append(true).open(path) {
                Ok(file) => return Some(file),
                Err(_) if tries < 20 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => {
                    eprintln!("VICTORY_LOG_FILE: no log file ({e}); this run logs to this window only");
                    return None;
                }
            }
        }
    };
    let file = std::env::var_os("VICTORY_LOG_FILE")
        .filter(|path| !path.is_empty())
        .and_then(|path| open(&path))
        .map(|file| {
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_ansi(false)
                .with_writer(Lines::to(Box::new(file), "victory-log-file"))
        });
    let _ = tracing_subscriber::registry()
        .with(rate_limit())
        .with(CAP)
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_writer(Lines::to(Box::new(std::io::stderr()), "victory-log")),
        )
        .with(file)
        .try_init();
}

/// Where log lines go: a thread of its own writes them (the window, a pipe
/// that a launcher reads, a file), so that a thread that logs never waits for
/// that (`VICTORY_LOG_SYNC=1`: written by the thread that logs, as before).
///
/// The window and the launcher's pipe take a line at their own speed; a
/// burst of lines (one for every shader and pipeline made while a new part
/// of a title loads) held the threads that logged them, the submitting
/// thread among them, until the reader took them. At most [`QUEUED`] lines
/// wait; past that a line below a warning is left out (counted, and said
/// when the writer has caught up), and a warning or an error waits for room.
#[derive(Clone)]
struct Lines {
    to: Option<std::sync::mpsc::SyncSender<Vec<u8>>>,
    sync: Option<std::sync::Arc<std::sync::Mutex<Box<dyn std::io::Write + Send>>>>,
}

/// Lines waiting for a writer thread at most.
const QUEUED: usize = 8192;

/// Lines left out since the writer last said so.
static LEFT_OUT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Lines {
    fn to(mut out: Box<dyn std::io::Write + Send>, name: &str) -> Lines {
        if std::env::var_os("VICTORY_LOG_SYNC").is_some_and(|v| v == "1") {
            return Lines { to: None, sync: Some(std::sync::Arc::new(std::sync::Mutex::new(out))) };
        }
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(QUEUED);
        let spawned = std::thread::Builder::new().name(name.to_owned()).spawn(move || {
            while let Ok(line) = rx.recv() {
                let _ = out.write_all(&line);
                // What came meanwhile, then one flush.
                while let Ok(more) = rx.try_recv() {
                    let _ = out.write_all(&more);
                }
                let left_out = LEFT_OUT.swap(0, std::sync::atomic::Ordering::Relaxed);
                if left_out > 0 {
                    let _ = writeln!(out, "({left_out} log lines left out: the window or file took them slower than they came)");
                }
                let _ = out.flush();
            }
        });
        match spawned {
            Ok(_) => Lines { to: Some(tx), sync: None },
            // No thread: written where they are made, as before.
            Err(_) => Lines { to: None, sync: Some(std::sync::Arc::new(std::sync::Mutex::new(Box::new(std::io::stderr())))) },
        }
    }
}

/// One line, sent when the formatter is done with it.
struct Line {
    lines: Lines,
    bytes: Vec<u8>,
    /// A warning or an error: waits for room rather than being left out.
    keep: bool,
}

impl std::io::Write for Line {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.bytes);
        if let Some(sync) = &self.lines.sync {
            let mut out = sync.lock().unwrap_or_else(|e| e.into_inner());
            let _ = out.write_all(&bytes);
            let _ = out.flush();
            return;
        }
        let Some(to) = &self.lines.to else { return };
        let sent = if self.keep {
            to.send(bytes).is_ok()
        } else {
            !matches!(to.try_send(bytes), Err(std::sync::mpsc::TrySendError::Full(_)))
        };
        if !sent {
            LEFT_OUT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Lines {
    type Writer = Line;
    // A full queue leaves a line out rather than hold the thread: with
    // [`few`] it fills only in a burst of thousands of lines at once.
    fn make_writer(&'a self) -> Line {
        Line { lines: self.clone(), bytes: Vec::new(), keep: false }
    }
}

#[cfg(test)]
#[test]
fn a_line_is_written_whole_by_the_thread() {
    use std::io::Write as _;
    #[derive(Clone, Default)]
    struct Seen(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Seen {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let seen = Seen::default();
    let lines = Lines::to(Box::new(seen.clone()), "test-log");
    {
        let mut line = Line { lines: lines.clone(), bytes: Vec::new(), keep: true };
        write!(line, "one ").unwrap();
        writeln!(line, "line").unwrap();
    }
    for _ in 0..200 {
        if !seen.0.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(seen.0.lock().unwrap().as_slice(), b"one line\n");
}

/// Plain builds log as little as they can: a place in the code that logged
/// [`FIRST`] lines logs one every five seconds after that; errors always. The lines a
/// runtime sums up every five seconds go on as before. Diagnostics builds,
/// and `VICTORY_LOG_ALL=1`, log every line.
/// `event`: the callsite is an event; `error`: of the error level; `at`: the
/// callsite's metadata (one per place in the code).
/// The line limit, innermost: asked only for events the level filters let
/// through. A dynamic filter, asked for every event: `filter_fn` answers once
/// per callsite and has that cached as "always" (tracing-subscriber's
/// `FilterFn::is_callsite_enabled`), after which `few` was never asked again
/// and every line was written.
fn rate_limit() -> impl tracing_subscriber::Layer<tracing_subscriber::Registry> {
    tracing_subscriber::filter::dynamic_filter_fn(|meta, _| {
        few(meta.is_event(), LevelFilter::from_level(*meta.level()) == LevelFilter::ERROR, std::ptr::from_ref(meta) as usize)
    })
}

fn few(event: bool, error: bool, at: usize) -> bool {
    const FIRST: u32 = 20;
    static ALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if cfg!(feature = "diagnostics")
        || !event
        || error
        || *ALL.get_or_init(|| std::env::var_os("VICTORY_LOG_ALL").is_some_and(|v| v == "1"))
    {
        return true;
    }
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    static SEEN: std::sync::Mutex<Option<std::collections::HashMap<usize, (u32, u64)>>> = std::sync::Mutex::new(None);
    let now = EPOCH.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64;
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let (count, last) = seen.get_or_insert_with(Default::default).entry(at).or_insert((0, 0));
    *count = count.saturating_add(1);
    if *count <= FIRST || now.saturating_sub(*last) >= 5000 {
        *last = now;
        return true;
    }
    false
}

