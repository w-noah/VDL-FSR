//! One tracing setup for every binary.
//!
//! Filter with `LARP_LOG` (falls back to `RUST_LOG`), e.g.
//! `LARP_LOG=larp_loader=trace,info`. A plain release build logs info
//! and above whatever the filter asks for; a build with the `diagnostics`
//! feature can log every level and by default logs the layer's own debug
//! lines too.
//!
//! Events are formatted and written on a background thread (`larp-log`) so a
//! slow stderr pipe no longer stalls the title or submission thread. Set
//! `LARP_SYNC_LOG=1` to write each event synchronously for debugging.
//!
//! # Levels
//!
//! - `error`: something failed and has consequences the layer cannot
//!   cover (the device is removed, a call with no fallback fails).
//! - `warn`: something went wrong or is not supported and the layer fell
//!   back in a way that may show (a feature refused, a file missing, a view
//!   left null). Once per kind, with a count if it repeats; never for an
//!   expected event.
//! - `info`, what a release build shows: what is running (build, console,
//!   title, device, the settings and switches in effect, the upscaler),
//!   milestones (the world is running, the title exited), and the periodic
//!   frame line with the presents' timing. A few dozen lines at the start,
//!   then a few lines each report.
//! - `debug`, what a diagnostics build shows: the periodic reports of
//!   counters, once-per-kind notes, the debugging switches' states, and
//!   events that come at most a few hundred times a run.
//! - `trace`: one line per object, call or frame beyond that; shown only
//!   when `LARP_LOG` asks for it.
//!
//! # Form
//!
//! - A message starts with its subject and a colon (`copy queue: ...`,
//!   `pipelines: ...`): the thing it is about, in plain words, not the
//!   module, which the target already names.
//! - Then what happened, in plain words. A report says what it counts and
//!   over what (`per frame`, `since the last line`).
//! - Every number has a label and a unit (`sent 12.3 MB/frame`,
//!   `waited 0.4 ms`); identifiers are fields (`hash=...`).
//! - No history and no commentary: no "as before", run names, or why the
//!   code is as it is. That is for comments.
//! - A count that shows a wrong premise when it is not 0 says `expected 0`.
//! - A long report continues on lines indented two spaces; no line much
//!   past 200 characters.

use std::io::{self, BufWriter, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The most verbose level this build can log. Release builds still default to
/// `info`, but honor `LARP_LOG` (e.g. Diagnostic Mode) up to `TRACE`.
const CAP: LevelFilter = LevelFilter::TRACE;

/// The filter without `LARP_LOG`: info, and in a diagnostics build the
/// debug lines of the layer's own crates (every target starting `larp`).
const DEFAULT: &str = if cfg!(feature = "diagnostics") {
    "info,larp=debug"
} else {
    "info"
};

const QUEUE_CAP: usize = 1024;
const BATCH_SIZE: usize = 64;
const FLUSH_TIMEOUT: Duration = Duration::from_millis(500);
const ERROR_TIMEOUT: Duration = Duration::from_millis(250);

static ACTIVE_TX: OnceLock<Arc<Queue>> = OnceLock::new();

fn diagnostic_mode() -> bool {
    std::env::var("LARP_DIAGNOSTIC")
        .ok()
        .is_some_and(|v| {
            let v = v.trim();
            !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false")
        })
}

pub fn init() {
    let diag = diagnostic_mode();
    let filter = std::env::var("LARP_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| {
            if diag {
                EnvFilter::new("info,larp=debug")
            } else {
                EnvFilter::new(DEFAULT)
            }
        });
    let writer = AsyncMakeWriter::new();
    if let Some(queue) = writer.queue.clone() {
        let _ = ACTIVE_TX.set(queue);
    }
    let fmt = tracing_subscriber::fmt::layer()
        .with_target(true)
        .with_thread_ids(diag)
        .with_thread_names(diag)
        .with_file(diag)
        .with_line_number(diag)
        .with_writer(writer);
    let _ = tracing_subscriber::registry()
        .with(CAP)
        .with(filter)
        .with(fmt)
        .try_init();
}

/// Drain events submitted before this call. A stalled pipe must not trap a
/// panic hook or prevent process exit. Never call this in an SEH handler.
pub fn flush() {
    if let Some(queue) = ACTIVE_TX.get()
        && queue.submitted.load(Ordering::Relaxed) & DIRECT_MODE == 0
    {
        queue.flush(FLUSH_TIMEOUT);
    }
}

/// Stop queueing and give the worker one flush deadline to finish. This may
/// also run on the exit watchdog after a thread holding a lock was killed.
pub fn shutdown() {
    if let Some(queue) = ACTIVE_TX.get() {
        queue.shutdown(FLUSH_TIMEOUT);
    }
}

/// Best effort for native crash handlers. Never allocate, lock, or send on
/// the channel: the faulting thread could have interrupted any of those.
pub fn wait_drained_lockfree(max_ms: u64) {
    if let Some(queue) = ACTIVE_TX.get() {
        queue.wait_drained(Duration::from_millis(max_ms.min(150)));
    }
}

enum LogMsg {
    Line(Vec<u8>),
    // The caller can reclaim an error still waiting in the queue on timeout.
    Error(Arc<Mutex<Option<Vec<u8>>>>),
    Flush(SyncSender<()>),
}

// Close admission in the same atomic operation that snapshots the count.
// No producer can slip a new event in between those two steps.
const DIRECT_MODE: u64 = 1 << 63;

thread_local! {
    // Only the exiting thread may resume stderr after a successful drain.
    // Other producers could be terminated while holding the stdio lock.
    static DIRECT_STDERR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Queue {
    // Fields drop in order: close the channel before joining its reader.
    tx: SyncSender<LogMsg>,
    dropped: Arc<AtomicU64>,
    submitted: AtomicU64,
    written: Arc<AtomicU64>,
    // Kept only to join the reader when the queue is dropped.
    _worker: ShutdownGuard,
}

struct ShutdownGuard(Option<JoinHandle<()>>);

impl Drop for ShutdownGuard {
    fn drop(&mut self) {
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}

impl Queue {
    fn start(stderr: impl Write + Send + 'static) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(QUEUE_CAP);
        let dropped = Arc::new(AtomicU64::new(0));
        let count = dropped.clone();
        let written = Arc::new(AtomicU64::new(0));
        let completed = written.clone();
        let worker = thread::Builder::new()
            .name("larp-log".into())
            .spawn(move || {
                drain(rx, &count, &completed, stderr);
            })?;
        Ok(Self {
            tx,
            dropped,
            submitted: AtomicU64::new(0),
            written,
            _worker: ShutdownGuard(Some(worker)),
        })
    }

    fn reserve(&self) -> bool {
        // Count before publishing to the channel, even if the producer is
        // preempted just as the worker starts writing to a blocked pipe.
        self.submitted
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n & DIRECT_MODE == 0).then_some(n + 1)
            })
            .is_ok()
    }

    fn enqueue_line(&self, buf: Vec<u8>) {
        if self.tx.try_send(LogMsg::Line(buf)).is_err() {
            self.submitted.fetch_sub(1, Ordering::Relaxed);
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn wait_drained(&self, timeout: Duration) -> bool {
        let mut target = self.submitted.load(Ordering::Relaxed) & !DIRECT_MODE;
        let start = Instant::now();
        while self.written.load(Ordering::Relaxed) < target {
            if start.elapsed() >= timeout {
                return false;
            }
            thread::yield_now();
            // A drop or fallback can cancel a reservation during the wait. Never
            // extend the deadline or chase new producers during a crash.
            target = target.min(self.submitted.load(Ordering::Relaxed) & !DIRECT_MODE);
        }
        true
    }

    fn shutdown(&self, timeout: Duration) {
        // Bypass the queue immediately. A repeated call (e.g. the watchdog)
        // must not wait again or touch stderr while the reader is stalled.
        if self.submitted.fetch_or(DIRECT_MODE, Ordering::Relaxed) & DIRECT_MODE == 0 {
            DIRECT_STDERR.set(self.wait_drained(timeout));
        }
    }

    fn flush(&self, timeout: Duration) -> bool {
        // Include waiting for a queue slot in the same deadline as the ack.
        let deadline = Instant::now() + timeout;
        let (ack, done) = mpsc::sync_channel(1);
        let mut msg = LogMsg::Flush(ack);
        loop {
            match self.tx.try_send(msg) {
                Ok(()) => {
                    return done
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .is_ok();
                }
                Err(TrySendError::Full(retry)) if Instant::now() < deadline => {
                    msg = retry;
                    thread::sleep(Duration::from_millis(1));
                }
                Err(_) => return false,
            }
        }
    }
}

struct AsyncMakeWriter {
    queue: Option<Arc<Queue>>,
}

impl AsyncMakeWriter {
    fn new() -> Self {
        let queue = if crate::switch::on("LARP_SYNC_LOG") {
            None
        } else {
            match Queue::start(io::stderr()) {
                Ok(queue) => Some(Arc::new(queue)),
                Err(error) => {
                    eprintln!("logging: cannot start worker: {error}, continuing synchronously");
                    None
                }
            }
        };
        Self { queue }
    }

    fn direct(&self, buf: &[u8]) {
        let _ = io::stderr().write_all(buf);
    }

    fn submit(&self, buf: Vec<u8>, urgent: bool) {
        let Some(queue) = &self.queue else {
            return self.direct(&buf);
        };
        if !queue.reserve() {
            if DIRECT_STDERR.get() {
                self.direct(&buf);
            }
            return;
        }
        if !urgent {
            queue.enqueue_line(buf);
            return;
        }

        let pending = Arc::new(Mutex::new(Some(buf)));
        let queued = queue.tx.try_send(LogMsg::Error(pending.clone())).is_ok();
        if !queued || !queue.flush(ERROR_TIMEOUT) {
            let buf = pending.lock().unwrap().take();
            if let Some(buf) = buf {
                // The worker skips reclaimed errors. Keep the reservation
                // until the fallback write finishes, even on a full queue.
                self.direct(&buf);
                queue.submitted.fetch_sub(1, Ordering::Relaxed);
            }
        }
    }
}

impl<'a> MakeWriter<'a> for AsyncMakeWriter {
    type Writer = LineWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        LineWriter {
            output: self,
            buf: Vec::with_capacity(256),
            urgent: false,
        }
    }

    fn make_writer_for(&'a self, meta: &tracing::Metadata<'_>) -> Self::Writer {
        let mut writer = self.make_writer();
        writer.urgent = *meta.level() == tracing::Level::ERROR;
        writer
    }
}

struct LineWriter<'a> {
    output: &'a AsyncMakeWriter,
    buf: Vec<u8>,
    urgent: bool,
}

impl Write for LineWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buf.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for LineWriter<'_> {
    fn drop(&mut self) {
        self.output
            .submit(std::mem::take(&mut self.buf), self.urgent);
    }
}

fn drain(rx: Receiver<LogMsg>, dropped: &AtomicU64, written: &AtomicU64, stderr: impl Write) {
    let mut stderr = BufWriter::new(stderr);
    loop {
        let first = rx.recv().ok();
        let closed = first.is_none();
        let mut ack = None;
        let mut events = 0;
        for msg in first.into_iter().chain(rx.try_iter()).take(BATCH_SIZE) {
            let line = match msg {
                LogMsg::Line(buf) => {
                    events += 1;
                    buf
                }
                LogMsg::Error(pending) => {
                    let Some(buf) = pending.lock().unwrap().take() else {
                        continue;
                    };
                    events += 1;
                    let _ = stderr.write_all(&buf);
                    let _ = stderr.flush();
                    break;
                }
                LogMsg::Flush(done) => {
                    ack = Some(done);
                    break;
                }
            };
            let _ = stderr.write_all(&line);
        }
        let count = dropped.swap(0, Ordering::Relaxed);
        if count != 0 {
            let notice = format!("[logging: dropped {count} events while output was slow]\n");
            let _ = stderr.write_all(notice.as_bytes());
        }
        let _ = stderr.flush();
        written.fetch_add(events, Ordering::Relaxed);
        if let Some(done) = ack {
            let _ = done.send(());
        }
        if closed {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    struct BlockOnce {
        gate: Option<Arc<Barrier>>,
        out: Arc<Mutex<Vec<u8>>>,
    }

    impl Write for BlockOnce {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if let Some(gate) = self.gate.take() {
                gate.wait();
                gate.wait();
            }
            self.out.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn stalled() -> (AsyncMakeWriter, Arc<Barrier>, Arc<Mutex<Vec<u8>>>) {
        let gate = Arc::new(Barrier::new(2));
        let out = Arc::new(Mutex::new(Vec::new()));
        let queue = Queue::start(BlockOnce {
            gate: Some(gate.clone()),
            out: out.clone(),
        })
        .unwrap();
        let writer = AsyncMakeWriter {
            queue: Some(Arc::new(queue)),
        };
        writer.submit(b"stall\n".to_vec(), false);
        gate.wait();
        (writer, gate, out)
    }

    #[test]
    fn bounded_queue_drops_non_error_without_blocking_and_reports_count() {
        let (writer, gate, out) = stalled();
        let queue = writer.queue.clone().unwrap();
        let (done, elapsed) = mpsc::channel();
        let producer = thread::spawn(move || {
            // Time just the producer, independent of the formatter and thread startup.
            let start = Instant::now();
            for _ in 0..QUEUE_CAP + 50 {
                writer.submit(b"info\n".to_vec(), false);
            }
            let _ = done.send(start.elapsed());
        });
        let duration = elapsed.recv_timeout(Duration::from_secs(2));
        let count = queue.dropped.load(Ordering::Relaxed);
        gate.wait();
        producer.join().unwrap();
        assert!(duration.unwrap() < Duration::from_millis(100));
        assert_eq!(count, 50);
        assert!(queue.flush(FLUSH_TIMEOUT));
        let log = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        assert_eq!(log.matches("info\n").count(), QUEUE_CAP);
        assert_eq!(
            log.matches("[logging: dropped 50 events while output was slow]\n")
                .count(),
            1
        );
    }

    #[test]
    fn shutdown_counts_in_flight_reservations_and_rejects_new_ones() {
        let queue = Queue::start(io::sink()).unwrap();
        assert!(queue.reserve());
        queue.shutdown(Duration::ZERO);
        assert!(!DIRECT_STDERR.get());
        assert!(!queue.reserve());
        queue.enqueue_line(b"reserved\n".to_vec());
        assert!(queue.wait_drained(FLUSH_TIMEOUT));
        queue.shutdown(FLUSH_TIMEOUT);
        assert!(!DIRECT_STDERR.get());
    }

    #[test]
    fn lines_are_written_in_order_and_flushed() {
        let out = Arc::new(Mutex::new(Vec::new()));
        struct Shared(Arc<Mutex<Vec<u8>>>);
        impl Write for Shared {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let queue = Queue::start(Shared(out.clone())).unwrap();
        for i in 0..100u32 {
            assert!(queue.reserve());
            queue.enqueue_line(format!("line {i}\n").into_bytes());
        }
        assert!(queue.flush(FLUSH_TIMEOUT));
        assert!(queue.wait_drained(Duration::ZERO));
        let log = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        let expected: String = (0..100u32).map(|i| format!("line {i}\n")).collect();
        assert_eq!(log, expected);
    }
}
