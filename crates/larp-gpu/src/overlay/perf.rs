//! The performance panel, in the output's top left corner
//! ([`super::show_in_corner`]): the title's frame rate and frame time over
//! the last second (with the rate frame generation presents at, while it
//! runs, in brackets after the title's), a graph of the last frames' times,
//! the slowest hundredth of the last minute's frames, how busy the card is
//! and what a frame copies, how busy the processors are (this process and
//! the whole PC), and the card's memory (VRAM use and limit). Toggled with
//! F9 (`larp_hle`'s gameinput), shown from the start with
//! `LARP_PERF_OVERLAY=1` (simple mode; `full` or `2` starts in full mode,
//! `mini`/`simple` also start simple). The settings menu, in the middle, shows beside
//! it.
//!
//! Hidden, a present reads one atomic here. Shown, each of the title's
//! frames at the host's present notes its time ([`frame`]), and four times a
//! second a worker makes and draws the panel from the recorded times, the
//! frame line's figures ([`second`]), and the system's memory queries.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// The panel's size: off, simple (FPS, frame time, 1% low), or full.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Off = 0,
    Simple = 1,
    Full = 2,
}

impl Size {
    pub fn of(n: u32) -> Size {
        match n % 3 {
            1 => Size::Simple,
            2 => Size::Full,
            _ => Size::Off,
        }
    }
}

/// Presses of F9 so far (`Size::of(TOGGLES)` cycles Off -> Simple -> Full -> Off);
/// [`UNREAD`] until the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let start = match std::env::var("LARP_PERF_OVERLAY").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" | "false" => Size::Off,
        "full" | "2" | "all" => Size::Full,
        "1" | "on" | "true" | "mini" | "small" | "simple" => Size::Simple,
        _ => Size::Full,
    };
    let _ = TOGGLES.compare_exchange(UNREAD, start as u32, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// Cycles the performance overlay: Off -> Simple -> Full -> Off.
pub fn toggle() {
    toggles();
    // Under the sampler's lock, so that a panel being made as it is hidden
    // is not shown after.
    let mut held = sampler::lock();
    let next = TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    match Size::of(next) {
        Size::Off => {
            *held = None;
            sampler::clear();
            super::hide_corner();
        }
        Size::Simple | Size::Full => {
            // Preserve collected frame history when switching Simple -> Full
            // and force an immediate redraw on the next frame.
            if let Some(s) = held.as_mut() {
                s.switch_session(next);
            }
        }
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// Frames shown by a present beyond the one it was given: those Streamline's
/// frame generation adds to it.
pub(crate) fn presented_more(n: u64) {
    PRESENTS.fetch_add(n, Ordering::Relaxed);
}

/// The frame line's figures of its last second, as f32 bits (NaN before
/// the first): the card's busy share in percent, and the megabytes of title
/// memory a frame copied.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static COPIED: AtomicU32 = AtomicU32::new(u32::MAX);

/// Whether Neural Rendering is running, published by the game layer's NR
/// monitor (mounted, switched on, and neural output already seen).
static NR_RUNNING: AtomicBool = AtomicBool::new(false);

/// Reports the current Neural Rendering state for the F9 status row.
pub fn set_nr_running(running: bool) {
    NR_RUNNING.store(running, Ordering::Relaxed);
}

fn nr_running() -> bool {
    NR_RUNNING.load(Ordering::Relaxed)
}

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: f64, copied_mb: f64) {
    BUSY.store((busy_percent as f32).to_bits(), Ordering::Relaxed);
    COPIED.store((copied_mb as f32).to_bits(), Ordering::Relaxed);
}

/// Thread IDs and kernel + user times from a Windows x64 SystemProcessInformation snapshot.
#[cfg(any(test, all(windows, target_arch = "x86_64")))]
fn process_threads(mut buf: &[u8], me: u32) -> Vec<(u32, u64)> {
    const HEADER: usize = 0x100;
    const THREAD: usize = 0x50;
    while buf.len() >= HEADER {
        let next = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
        let end = if next == 0 { buf.len() } else { next };
        if !(HEADER..=buf.len()).contains(&end) {
            break;
        }
        // UniqueProcessId is at +0x50. +0x68 is the process key (#315).
        let pid = u64::from_le_bytes(buf[0x50..0x58].try_into().unwrap());
        if pid == u64::from(me) {
            let count = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
            let mut out = Vec::with_capacity(count.min((end - HEADER) / THREAD));
            for thread in buf[HEADER..end].chunks_exact(THREAD).take(count) {
                let tid = u64::from_le_bytes(thread[0x30..0x38].try_into().unwrap()) as u32;
                if tid != 0 {
                    let kernel = i64::from_le_bytes(thread[..8].try_into().unwrap()).max(0) as u64;
                    let user = i64::from_le_bytes(thread[8..16].try_into().unwrap()).max(0) as u64;
                    out.push((tid, kernel + user));
                }
            }
            return out;
        }
        buf = &buf[end..];
    }
    Vec::new()
}

#[cfg(test)]
#[test]
fn thread_sample_matches_the_process_id_and_stays_within_its_record() {
    let mut buf = [0u8; 0x350];
    buf[..4].copy_from_slice(&0x100u32.to_le_bytes());
    buf[0x68..0x70].copy_from_slice(&42u64.to_le_bytes()); // Decoy process key.
    let process = &mut buf[0x100..];
    process[..4].copy_from_slice(&0x150u32.to_le_bytes());
    process[4..8].copy_from_slice(&2u32.to_le_bytes()); // Only one complete thread fits.
    process[0x50..0x58].copy_from_slice(&42u64.to_le_bytes());
    process[0x100..0x108].copy_from_slice(&7i64.to_le_bytes());
    process[0x108..0x110].copy_from_slice(&11i64.to_le_bytes());
    process[0x130..0x138].copy_from_slice(&17u64.to_le_bytes());
    process[0x180..0x188].copy_from_slice(&99u64.to_le_bytes()); // In the next process.
    assert_eq!(process_threads(&buf, 42), [(17, 18)]);
    assert!(process_threads(&buf, 43).is_empty());
}

type CpuPercentages = (f32, f32, Option<f32>);

/// CPU use over the last second or more: this process's and the whole PC's,
/// in percent of all the PC's logical processors, and the busiest thread of
/// this process, in percent of one processor (near 100% that thread is what
/// holds the frame rate back). `None` until two readings a second apart.
/// The thread percentage needs at least one thread common to both readings.
fn cpu_percent() -> Option<CpuPercentages> {
    use std::sync::Mutex;
    use std::time::Instant;

    /// One reading: when, this process's kernel + user time, and the PC's
    /// idle and kernel + user time (all in 100 ns units).
    #[derive(Clone, Copy)]
    struct Reading {
        at: Instant,
        process: u64,
        idle: u64,
        total: u64,
    }
    /// The last reading, the figures of the last full second, and each
    /// thread's kernel + user time at the last reading.
    static LAST: Mutex<(Option<Reading>, Option<CpuPercentages>, Vec<(u32, u64)>)> = Mutex::new((None, None, Vec::new()));

    /// Each thread of this process: its id and kernel + user time (100 ns units).
    /// Uses `NtQuerySystemInformation(SystemProcessInformation)` directly instead
    /// of `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` so it avoids mapping and
    /// unmapping a kernel section (`ZwUnmapViewOfSection`) and ~100 OpenThread
    /// syscalls every second while the F9 overlay is open.
    #[cfg(all(windows, target_arch = "x86_64"))]
    fn threads() -> Vec<(u32, u64)> {
        use std::ffi::c_void;
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;

        #[link(name = "ntdll", kind = "raw-dylib")]
        unsafe extern "system" {
            fn NtQuerySystemInformation(
                class: u32,
                info: *mut c_void,
                len: u32,
                ret_len: *mut u32,
            ) -> i32;
        }

        const SYSTEM_PROCESS_INFORMATION: u32 = 5;
        const STATUS_INFO_LENGTH_MISMATCH: i32 = -1073741820; // 0xC0000004
        static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        let mut buf = BUF.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if buf.len() < 256 * 1024 {
            buf.resize(256 * 1024, 0);
        }
        let mut ret_len = 0u32;
        for _ in 0..4 {
            // SAFETY: querying SystemProcessInformation into a reusable buffer.
            let st = unsafe {
                NtQuerySystemInformation(
                    SYSTEM_PROCESS_INFORMATION,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut ret_len,
                )
            };
            if st >= 0 {
                // SAFETY: plain process ID query.
                let me = unsafe { GetCurrentProcessId() };
                return process_threads(&buf[..ret_len as usize], me);
            }
            if st == STATUS_INFO_LENGTH_MISMATCH {
                let next_len = (ret_len as usize).max(buf.len() * 2).min(32 * 1024 * 1024);
                buf.resize(next_len, 0);
            } else {
                break;
            }
        }
        Vec::new()
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    fn threads() -> Vec<(u32, u64)> {
        Vec::new()
    }

    #[cfg(windows)]
    fn read() -> Option<Reading> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
        let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let (mut idle, mut sys_kernel, mut sys_user) = (zero, zero, zero);
        // SAFETY: plain queries filling the FILETIMEs given.
        let ok = unsafe {
            GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) != 0
                && GetSystemTimes(&mut idle, &mut sys_kernel, &mut sys_user) != 0
        };
        // The PC's kernel time includes its idle time.
        ok.then(|| Reading {
            at: Instant::now(),
            process: ticks(kernel) + ticks(user),
            idle: ticks(idle),
            total: ticks(sys_kernel) + ticks(sys_user),
        })
    }
    #[cfg(not(windows))]
    fn read() -> Option<Reading> {
        None
    }

    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = read()?;
    match last.0 {
        Some(before) if now.at.duration_since(before.at).as_secs_f32() >= 1.0 => {
            let total = now.total.saturating_sub(before.total);
            let wall = now.at.duration_since(before.at).as_secs_f64() * 1e7;
            let threads = threads();
            if total > 0 {
                let busy = total.saturating_sub(now.idle.saturating_sub(before.idle));
                let process = now.process.saturating_sub(before.process);
                let pct = |part: u64| (part as f64 * 100.0 / total as f64).clamp(0.0, 100.0) as f32;
                let busiest = threads
                    .iter()
                    .filter_map(|&(id, t)| last.2.iter().find(|p| p.0 == id).map(|p| t.saturating_sub(p.1)))
                    .max();
                let one_core = busiest.map(|t| (t as f64 * 100.0 / wall).clamp(0.0, 100.0) as f32);
                last.1 = Some((pct(process), pct(busy), one_core));
            }
            last.0 = Some(now);
            last.2 = threads;
        }
        Some(_) => {}
        None => {
            last.0 = Some(now);
            last.2 = threads();
        }
    }
    last.1
}

pub(crate) use sampler::frame;
pub(super) use sampler::{drawn, off_present};

/// Frame times (ms) for the 1% low, 0.1% low, and longest frame. Uses
/// `select_nth_unstable_by` for the mean duration of the slowest fraction.
pub(super) fn frame_lows(times: impl ExactSizeIterator<Item = f32>) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples: Vec<_> = times.collect();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([
        tail.iter().sum::<f32>() / one as f32,
        tail[..tenth].iter().sum::<f32>() / tenth as f32,
        tail[0],
    ])
}

#[cfg(test)]
#[test]
fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
    for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
        let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
        let got = frame_lows(times.iter().copied());
        if n < 100 {
            assert_eq!(got, None);
            continue;
        }
        times.sort_by(|a, b| b.total_cmp(a));
        let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
        assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
    }
}

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
    use std::time::{Duration, Instant};

    use crate::hostmem::{Place, Pool};

    use super::super::{
        BuildRow, CornerOutput, DeviceRow, LowStat, PerfCard, Place as OverlayPlace, PoolRow, Prepared, Tone,
        VramInfo, mark_shown, prepare_corner,
    };
    use super::{BUSY, COPIED, Ordering, PRESENTS, Size, TOGGLES, toggles};

    /// The full card's graph has a bar for each four of its own columns before
    /// scaling ([`GRAPH`] frames).
    const FULL_COLUMNS: u16 = 32;
    const GRAPH: usize = FULL_COLUMNS as usize * 4;
    /// How often the panel is made anew.
    const REFRESH: Duration = Duration::from_millis(250);
    /// The frames the rate and the time are of: the last second's.
    const RATE_OVER_MS: f32 = 1000.0;
    /// The frames the lows and the longest frame are of: the last minute's.
    const LOWS_OVER_MS: f32 = 60_000.0;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 5;

    /// What the panel is made from, kept while it shows.
    pub(super) struct Sampler {
        /// The [`TOGGLES`] it was started at: shown again, it starts anew.
        toggles: u32,
        last: Instant,
        /// The last frames' times, milliseconds, oldest first.
        times: VecDeque<f32>,
        /// The times of the last [`LOWS_OVER_MS`] of frames, oldest first,
        /// and their sum.
        minute: VecDeque<f32>,
        minute_ms: f32,
        refreshed: Option<Instant>,
        /// The presents' count at the last refreshes, oldest first.
        presents: VecDeque<(Instant, u64)>,
    }

    impl Sampler {
        fn new(toggles: u32, now: Instant) -> Self {
            Self {
                toggles,
                last: now,
                times: VecDeque::with_capacity(GRAPH + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
            }
        }

        pub(super) fn switch_session(&mut self, toggles: u32) {
            self.toggles = toggles;
            // Force refresh on the very next present without discarding samples.
            self.refreshed = Some(self.last.checked_sub(REFRESH).unwrap_or(self.last));
        }

        /// Copies into previously used buffers when the worker has returned them.
        fn copy_from(&mut self, from: &Self) {
            self.toggles = from.toggles;
            self.last = from.last;
            self.minute_ms = from.minute_ms;
            self.refreshed = from.refreshed;
            self.times.clone_from(&from.times);
            self.minute.clone_from(&from.minute);
            self.presents.clone_from(&from.presents);
        }
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The latest work and last prepared upload for the current show of F9.
    /// Rasterization, memory queries, and D3D12 allocation all run outside
    /// this lock.
    #[derive(Default)]
    struct Work {
        session: u32,
        output: Option<CornerOutput>,
        pending: Option<Sampler>,
        spare: Option<Sampler>,
        drawn: Option<Prepared>,
        changed: bool,
    }

    static WORK: Mutex<Work> = Mutex::new(Work {
        session: 0,
        output: None,
        pending: None,
        spare: None,
        drawn: None,
        changed: false,
    });
    static WAKE: Condvar = Condvar::new();
    static WORKER: OnceLock<bool> = OnceLock::new();

    pub(in crate::overlay) fn off_present() -> bool {
        WORKER.get().copied().unwrap_or(false)
    }

    fn start_worker() -> bool {
        *WORKER.get_or_init(|| {
            match std::thread::Builder::new().name("larp-perf-overlay".into()).spawn(draw_panels) {
                Ok(_) => true,
                Err(error) => {
                    tracing::warn!(%error, "performance overlay: falling back to drawing on present");
                    false
                }
            }
        })
    }

    pub(in crate::overlay) fn drawn(output: CornerOutput) -> Option<Prepared> {
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        if Size::of(work.session) == Size::Off {
            return None;
        }
        if work.output == Some(output) {
            return work.drawn.clone();
        }
        work.output = Some(output);
        let previous = work.drawn.take();
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        drop(previous);
        None
    }

    pub(super) fn clear() {
        let previous = {
            let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *work)
        };
        drop(previous);
    }

    fn stage(sampler: &Sampler) {
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        let new_session = work.session != sampler.toggles;
        work.session = sampler.toggles;
        let mut figures = work.pending.take().or_else(|| work.spare.take())
            .unwrap_or_else(|| Sampler::new(sampler.toggles, sampler.last));
        figures.copy_from(sampler);
        work.pending = Some(figures);
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        if new_session {
            mark_shown(OverlayPlace::Corner);
        }
    }

    fn draw_panels() {
        let mut panel = None;
        loop {
            let (session, output, figures) = {
                let work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                let mut work = WAKE.wait_while(work, |work| !work.changed).unwrap_or_else(|e| e.into_inner());
                work.changed = false;
                (work.session, work.output, work.pending.take())
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(figures) = &figures {
                    panel = Some((session, figures.card()));
                }
                let (made_for, panel) = panel.as_ref()?;
                if *made_for != session {
                    return None;
                }
                prepare_corner(panel, output?)
            }));
            let ready = result.unwrap_or_else(|_| {
                tracing::warn!("performance overlay: drawing panicked");
                None
            });
            let previous = {
                let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(figures) = figures
                    && work.spare.is_none()
                {
                    work.spare = Some(figures);
                }
                // A larger panel can fail to fit at the same output size.
                // Clear the previous upload even when preparation returns None.
                if work.session == session && work.output == output {
                    std::mem::replace(&mut work.drawn, ready)
                } else {
                    ready
                }
            };
            drop(previous);
        }
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame() {
        if Size::of(toggles()) == Size::Off {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if Size::of(t) == Size::Off {
            return;
        }
        let now = Instant::now();
        if held.as_ref().is_none_or(|s| s.toggles != t) {
            *held = Some(Sampler::new(t, now));
        }
        let s = held.as_mut().expect("made above");
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            if s.times.len() > GRAPH {
                s.times.pop_front();
            }
            s.minute.push_back(ms);
            s.minute_ms += ms;
            while s.minute.len() > 1 && s.minute_ms - s.minute[0] >= LOWS_OVER_MS {
                s.minute_ms -= s.minute.pop_front().unwrap_or(0.0);
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        if start_worker() {
            stage(s);
        } else {
            super::super::show_in_corner(s.card());
        }
    }

    /// A frame time as the rate it makes and itself: "<rate> fps · <time> ms",
    /// the time with a decimal under 100 ms.
    fn rate_and_time(ms: f32) -> String {
        let time = if ms < 99.95 { format!("{ms:.1}") } else { format!("{ms:.0}") };
        format!("{:.0} fps · {time} ms", 1000.0 / ms.max(0.001))
    }

    fn gb(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 30)
    }

    /// The card's memory in use against its target and budget.
    fn vram_info(used: u64, target: Option<u64>, budget: u64) -> VramInfo {
        let used_gb = gb(used);
        let usage = match target.map(gb) {
            Some(target) => {
                let precision = usize::from(used_gb.max(target) < 99.95);
                if crate::ui_lang::in_english() {
                    format!("used {used_gb:.precision$} / target {target:.precision$} GB")
                } else {
                    format!("已用 {used_gb:.precision$} / 目标 {target:.precision$} GB")
                }
            }
            None => format!("{} {used_gb:.1} GB", crate::ui_lang::t("已用", "used")),
        };
        let against = target.unwrap_or(budget).max(1);
        let percent = (used as f64 / against as f64).clamp(0.0, 1.0) as f32;
        let used_label = format!(
            "{:.0}% {}",
            percent * 100.0,
            crate::ui_lang::t("已用", "used")
        );
        let target_label = match target {
            Some(target) => format!(
                "{} {:.1} GB",
                crate::ui_lang::t("目标", "target"),
                gb(target)
            ),
            None => String::new(),
        };
        VramInfo {
            usage,
            percent,
            used_label,
            target_label,
            over: used > budget,
        }
    }

    /// A size as the pools' rows give it: GB with a decimal from 1 GB on,
    /// else MB.
    fn size(bytes: u64) -> String {
        if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
    }

    fn pool_label(pool: Pool) -> &'static str {
        match pool {
            Pool::Streamed => crate::ui_lang::t("流式资源", "Streamed"),
            Pool::Textures => crate::ui_lang::t("纹理", "Textures"),
            Pool::Copies => crate::ui_lang::t("拷贝", "Copies"),
            Pool::FedHeap => crate::ui_lang::t("输入堆", "Fed heap"),
            Pool::Geometry => crate::ui_lang::t("几何", "Geometry"),
            Pool::RayTracing => crate::ui_lang::t("光追", "Ray tracing"),
            Pool::Bind => crate::ui_lang::t("绑定", "Bind"),
            Pool::FrameGen => crate::ui_lang::t("帧生成", "Frame gen"),
            Pool::Sharpen => crate::ui_lang::t("锐化", "Sharpen"),
            Pool::RayReconstruction => crate::ui_lang::t("光追重建", "Ray recon"),
            Pool::Upload => crate::ui_lang::t("上传", "Upload"),
            Pool::ReadBack => crate::ui_lang::t("回读", "Read back"),
            Pool::Diagnostics => crate::ui_lang::t("诊断", "Diagnostics"),
            Pool::AliasPool => crate::ui_lang::t("别名池", "Alias pool"),
        }
    }

    /// A pool's colour in the card's frosted palette.
    fn colour(pool: Pool) -> [u8; 3] {
        match pool {
            Pool::Streamed => [0xe2, 0xa5, 0x2d],
            Pool::Textures => [0xe1, 0x1b, 0x2d],
            Pool::Copies => [0x4a, 0x9d, 0xf5],
            Pool::FedHeap => [0x38, 0xbd, 0xf8],
            Pool::Geometry => [0x3d, 0xd2, 0x7a],
            Pool::RayTracing => [0xf4, 0x72, 0xb6],
            Pool::Bind => [0x2d, 0xd4, 0xbf],
            Pool::FrameGen => [0xa7, 0x8b, 0xfa],
            Pool::Sharpen => [0x86, 0xef, 0xac],
            Pool::RayReconstruction => [0x81, 0x8c, 0xf8],
            Pool::Upload => [0xa3, 0xe6, 0x35],
            Pool::ReadBack => [0xd6, 0xb2, 0x8a],
            Pool::Diagnostics => [0x74, 0x7a, 0x84],
            Pool::AliasPool => [0xfd, 0xe0, 0x47],
        }
    }

    /// A pool with less than this on the card has no row of its own.
    const ROW_LEAST: u64 = 64 << 20;

    /// The card's memory by the layer's pools, with each pool's share of the
    /// larger of the budget and the memory in use.
    fn memory_pools(budget: u64, used: u64) -> Vec<PoolRow> {
        let free = super::super::free_rgb();
        let other = super::super::other_rgb();
        let unnamed_c = super::super::unnamed_rgb();
        let a = crate::hostmem::now();
        let mut parts: Vec<(&str, u64, [u8; 3])> =
            a.largest(Place::Card).into_iter().map(|(p, bytes)| (pool_label(p), bytes, colour(p))).collect();
        if a.free[Place::Card as usize] > 0 {
            parts.push((crate::ui_lang::t("堆空闲", "Heap free"), a.free[Place::Card as usize], free));
        }
        parts.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
        let named = a.total(Place::Card);
        let unnamed = used.saturating_sub(named);
        if unnamed > 0 {
            let at = parts.iter().position(|p| p.1 < unnamed).unwrap_or(parts.len());
            parts.insert(at, (crate::ui_lang::t("未归类", "Unnamed"), unnamed, unnamed_c));
        }
        let small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
        parts.retain(|p| p.1 >= ROW_LEAST);
        if small > 0 {
            parts.push((crate::ui_lang::t("其他小块", "Other small"), small, other));
        }
        let scale = budget.max(used).max(named).max(1);
        parts
            .into_iter()
            .map(|(name, bytes, c)| PoolRow {
                name: name.to_string(),
                value: size(bytes),
                share: (bytes as f64 / scale as f64) as f32,
                colour: c,
            })
            .collect()
    }

    impl Sampler {
        fn card(&self) -> PerfCard {
            // The title's frames: the last second's rate, large, and its
            // frame time; after the rate, in brackets, what the swap chain
            // was given while frame generation runs.
            let each = crate::dlssfg::generated_each();
            let xess = crate::xefg::status().map(|(_, shown_each)| shown_each);
            let shown = match (self.presents.front(), self.presents.back()) {
                (Some(&(t0, c0)), Some(&(t1, c1))) if (each > 0 || xess.is_some()) && t1 > t0 => {
                    let rate = (c1 - c0) as f64 / t1.duration_since(t0).as_secs_f64();
                    Some(match xess {
                        Some(shown_each) => rate * f64::from(shown_each),
                        None => rate,
                    })
                }
                _ => None,
            };
            let (mut n, mut sum) = (0u32, 0.0f32);
            // At high frame rates the graph covers less than one second.
            for &ms in self.minute.iter().rev() {
                if sum >= RATE_OVER_MS {
                    break;
                }
                (n, sum) = (n + 1, sum + ms);
            }
            let longest = self.times.iter().copied().fold(0.0f32, f32::max);
            let full = Size::of(self.toggles) == Size::Full;
            let nr_running = super::nr_running();
            // With frame generation on, the headline is the rate the player
            // actually sees; the base rate moves into a trailing note.
            let (fps, generated, frame_ms) = if n > 0 {
                let base = n as f32 * 1000.0 / sum;
                match shown {
                    Some(shown) => (
                        Some(format!("{shown:.0}")),
                        Some(if crate::ui_lang::in_english() {
                            format!("(base {base:.0})")
                        } else {
                            format!("(基础 {base:.0})")
                        }),
                        Some(format!("{:.1} ms", 1000.0 / shown)),
                    ),
                    None => (
                        Some(format!("{base:.0}")),
                        None,
                        Some(format!("{:.1} ms", sum / n as f32)),
                    ),
                }
            } else {
                (Some("-".to_string()), None, None)
            };
            let lows_all = super::frame_lows(self.minute.iter().copied());
            if !full {
                let mut sorted: Vec<f32> = self.times.iter().copied().collect();
                sorted.sort_by(f32::total_cmp);
                let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
                let top = longest.max(1000.0 / 30.0);
                let graph: Vec<(u8, [u8; 3])> = self
                    .times
                    .iter()
                    .map(|&ms| {
                        let colour = if ms > 1.5 * median {
                            [0xff, 0x33, 0x41]
                        } else {
                            [0xe1, 0x1b, 0x2d]
                        };
                        ((ms / top * 255.0).clamp(0.0, 255.0) as u8, colour)
                    })
                    .collect();
                let rate_only = |ms: f32| {
                    rate_and_time(ms)
                        .split(" · ")
                        .next()
                        .unwrap_or("-")
                        .to_string()
                };
                let low = match lows_all {
                    Some([one, _, _]) => LowStat {
                        label: crate::ui_lang::t("1% 低帧", "1% low").into(),
                        value: rate_only(one),
                        dot: [0x74, 0x7a, 0x84],
                    },
                    None => LowStat {
                        label: crate::ui_lang::t("1% 低帧", "1% low").into(),
                        value: "-".into(),
                        dot: [0x74, 0x7a, 0x84],
                    },
                };
                let hitches = self.times.iter().filter(|&&ms| ms > 100.0).count();
                let hitch = LowStat {
                    label: crate::ui_lang::t("卡顿", "Hitches").into(),
                    value: hitches.to_string(),
                    dot: [0xff, 0x33, 0x41],
                };
                return PerfCard {
                    full: false,
                    version: "0.5.0p5".into(),
                    fps,
                    generated,
                    frame_ms,
                    render: None,
                    graph,
                    lows: vec![low, hitch],
                    device: Vec::new(),
                    process: None,
                    vram: None,
                    budget: None,
                    pools: Vec::new(),
                    shared: None,
                    build: Vec::new(),
                    nr_running,
                };
            }
            // The full card keeps every figure: graph, the slowest frames,
            // the hardware, memory by pool, and the build state.
            let render = crate::dlss::dispatch_sizes().map(|[rw, rh, ow, oh]| {
                (
                    crate::ui_lang::t("渲染", "Render").to_string(),
                    format!("{rw}x{rh} → {ow}x{oh}"),
                )
            });
            // The frames' times, a bar each, the top of the graph the
            // longest (at least 33.3 ms, a frame at 30 fps); one more than
            // half again as long as the median is a hitch.
            let mut sorted: Vec<f32> = self.times.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
            let top = longest.max(1000.0 / 30.0);
            let graph = self
                .times
                .iter()
                .map(|&ms| {
                    let colour = if ms > 1.5 * median {
                        [0xff, 0x33, 0x41]
                    } else {
                        [0xe1, 0x1b, 0x2d]
                    };
                    ((ms / top * 255.0).clamp(0.0, 255.0) as u8, colour)
                })
                .collect();
            let low_stat = |label: &str, value: Option<f32>, dot: [u8; 3]| LowStat {
                label: label.into(),
                value: value.map_or_else(|| "-".to_string(), rate_and_time),
                dot,
            };
            let (one, tenth, _slowest) = match lows_all {
                Some([one, tenth, slowest]) => (Some(one), Some(tenth), Some(slowest)),
                None => (None, None, None),
            };
            // The third cell counts hitches instead of repeating the slowest
            // frame, which carries exactly the same figure as the 0.1% low.
            let hitches = self.times.iter().filter(|&&ms| ms > 100.0).count();
            let hitch_value = if crate::ui_lang::in_english() {
                format!("{hitches} · >100 ms")
            } else {
                format!("{hitches} 次 · >100 ms")
            };
            let lows = vec![
                low_stat(crate::ui_lang::t("1% 低帧", "1% low"), one, [0xe2, 0xa5, 0x2d]),
                low_stat(crate::ui_lang::t("0.1% 低帧", "0.1% low"), tenth, [0xff, 0x5a, 0x5f]),
                LowStat {
                    label: crate::ui_lang::t("卡顿", "Hitches").into(),
                    value: hitch_value,
                    dot: [0xff, 0x33, 0x41],
                },
            ];
            // The card's last second, from the frame line.
            // Occupancy colours: green while there is headroom, amber near the
            // limit, red when the part is the bottleneck.
            let load_colour = |pct: f32| {
                if pct >= 85.0 {
                    [0xff, 0x33, 0x41]
                } else if pct >= 60.0 {
                    [0xe2, 0xa5, 0x2d]
                } else {
                    [0x31, 0xd0, 0x7a]
                }
            };
            let [busy, copied] = [&BUSY, &COPIED].map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
            let mut device = Vec::new();
            if !busy.is_nan() {
                let value = if crate::ui_lang::in_english() {
                    format!("{busy:.0}% · {copied:.0} MB/frame")
                } else {
                    format!("{busy:.0}% · {copied:.0} MB/帧")
                };
                device.push(DeviceRow {
                    label: crate::ui_lang::t("显卡", "GPU").into(),
                    value,
                    bar: Some(((busy / 100.0).clamp(0.0, 1.0), load_colour(busy))),
                    amber: false,
                });
            } else {
                device.push(DeviceRow {
                    label: crate::ui_lang::t("显卡", "GPU").into(),
                    value: "-".into(),
                    bar: None,
                    amber: false,
                });
            }
            // The processors: this process's share of all of them, and the
            // whole PC's (near 100% the PC is the limit, not the card).
            if let Some((own, pc, busiest)) = super::cpu_percent() {
                let amber = pc >= 90.0;
                let value = if crate::ui_lang::in_english() {
                    format!("{own:.0}% · PC {pc:.0}%")
                } else {
                    format!("{own:.0}% · 整机 {pc:.0}%")
                };
                device.push(DeviceRow {
                    label: crate::ui_lang::t("处理器", "CPU").into(),
                    value,
                    bar: Some(((own / 100.0).clamp(0.0, 1.0), load_colour(own))),
                    amber,
                });
                if let Some(busiest) = busiest {
                    let amber = busiest >= 90.0;
                    device.push(DeviceRow {
                        label: crate::ui_lang::t("最忙线程", "Busiest thread").into(),
                        value: format!("{busiest:.0}%"),
                        bar: Some(((busiest / 100.0).clamp(0.0, 1.0), load_colour(busiest))),
                        amber,
                    });
                } else {
                    device.push(DeviceRow {
                        label: crate::ui_lang::t("最忙线程", "Busiest thread").into(),
                        value: "-".into(),
                        bar: None,
                        amber: false,
                    });
                }
            } else {
                device.push(DeviceRow {
                    label: crate::ui_lang::t("处理器", "CPU").into(),
                    value: "-".into(),
                    bar: None,
                    amber: false,
                });
                device.push(DeviceRow {
                    label: crate::ui_lang::t("最忙线程", "Busiest thread").into(),
                    value: "-".into(),
                    bar: None,
                    amber: false,
                });
            }
            // Reflex 2 Frame Warp metrics (only shown in the full card when enabled).
            if let Some(fw) = crate::framewarp::overlay_stats() {
                for (label, value, tone) in framewarp_rows(fw) {
                    device.push(DeviceRow {
                        label: label.into(),
                        value,
                        bar: None,
                        amber: matches!(tone, Tone::Fixed),
                    });
                }
            }
            // Memory: the process's private memory in the PC's physical
            // memory, the card's own memory in use, the target the layer
            // aims to stay under and the DXGI budget, then that memory by
            // the layer's pools, and the PC's memory shared with the card.
            let process = Some(format!("{:.1} GB", gb(crate::host::private_resident())));
            let mut vram = None;
            let mut budget_text = None;
            let mut pools = Vec::new();
            let mut shared = None;
            if let Some(g) = crate::host::host().and_then(|h| h.video_memory_groups()) {
                let target = crate::cardmem::figures().map(|f| f.target());
                let budget = g[0][0];
                let used = g[0][1];
                vram = Some(vram_info(used, target, budget));
                budget_text = Some(format!("{:.1} GB", gb(budget)));
                pools = memory_pools(budget, used);
                if g[1][1] >= 1 << 29 {
                    shared = Some(format!("{:.1} / {:.1} GB", gb(g[1][1]), gb(g[1][0])));
                }
            }
            let [made, loaded, making, waiting] = crate::pipeline::host_counts();
            let pipeline_value = if crate::ui_lang::in_english() {
                format!("{} total", made + loaded)
            } else {
                format!("{} 条", made + loaded)
            };
            let mut build = vec![BuildRow {
                label: crate::ui_lang::t("管线", "Pipelines").into(),
                value: pipeline_value,
                dot: if waiting > 0 { [0xe2, 0xa5, 0x2d] } else { [0x3d, 0xd2, 0x7a] },
            }];
            if waiting > 0 {
                let value = if crate::ui_lang::in_english() {
                    format!("{making} active · {} queued", waiting.saturating_sub(making))
                } else {
                    format!("{making} 进行 · {} 排队", waiting.saturating_sub(making))
                };
                build.push(BuildRow {
                    label: crate::ui_lang::t("编译中", "Building").into(),
                    value,
                    dot: [0xe2, 0xa5, 0x2d],
                });
            }
            PerfCard {
                full: true,
                version: "0.5.0p5".into(),
                fps,
                generated,
                frame_ms,
                render,
                graph,
                lows,
                device,
                process,
                vram,
                budget: budget_text,
                pools,
                shared,
                build,
                nr_running,
            }
        }
    }

    /// Formats compact Reflex 2 Frame Warp rows guaranteed to fit in [`FULL_COLUMNS`].
    fn framewarp_rows(fw: crate::framewarp::OverlayStats) -> Vec<(&'static str, String, Tone)> {
        let mut out = Vec::with_capacity(2);
        if fw.missing_dll {
            out.push((
                crate::ui_lang::t("帧扭曲", "Frame Warp"),
                crate::ui_lang::t("缺 latewarp DLL", "no latewarp DLL").into(),
                Tone::Fixed,
            ));
            return out;
        }
        if !fw.trusted {
            out.push((
                crate::ui_lang::t("帧扭曲", "Frame Warp"),
                crate::ui_lang::t("校准中", "Calibrating").into(),
                Tone::Dim,
            ));
            return out;
        }
        if fw.backend == 0 && fw.warped_frames == 0 {
            out.push((
                crate::ui_lang::t("帧扭曲", "Frame Warp"),
                crate::ui_lang::t("Reflex 2 就绪", "Reflex 2 ready").into(),
                Tone::Dim,
            ));
            return out;
        }
        out.push((
            crate::ui_lang::t("帧扭曲", "Frame Warp"),
            "Reflex 2".into(),
            Tone::Rgb(super::super::ok_rgb()),
        ));
        out.push((crate::ui_lang::t("输入延迟", "Input latency"), format!("{:.1} ms", fw.age_ms), Tone::Value));
        let gpu_ms = fw.gpu_us as f64 / 1000.0;
        out.push((
            crate::ui_lang::t("扭曲耗时", "Warp time"),
            format!("{gpu_ms:.2} ms  {:.1}°", fw.warp_deg),
            Tone::Value,
        ));
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::framewarp::OverlayStats;

        #[test]
        fn headline_uses_a_second_even_when_the_graph_holds_less() {
            let mut s = Sampler::new(Size::Simple as u32, Instant::now());
            // A 100 ms outlier immediately before the window must stay out.
            s.minute.push_back(100.0);
            s.minute.extend([10.0; 40]);
            s.minute.extend([5.0; 120]);
            s.times.extend([5.0; GRAPH]);
            let card = s.card();
            assert_eq!(card.fps.as_deref(), Some("160"));
            assert_eq!(card.frame_ms.as_deref(), Some("6.2 ms"));

            // At startup only the available intervals contribute.
            s.minute = VecDeque::from([20.0, 30.0]);
            s.times.clone_from(&s.minute);
            let card = s.card();
            assert_eq!(card.fps.as_deref(), Some("40"));
        }

        #[test]
        fn framewarp_overlay_rows_fit_columns() {
            let cases = [
                OverlayStats {
                    backend: 0,
                    missing_dll: true,
                    trusted: false,
                    gpu_us: 0,
                    age_ms: 0.0,
                    warp_deg: 0.0,
                    warped_frames: 0,
                },
                OverlayStats {
                    backend: 0,
                    missing_dll: false,
                    trusted: false,
                    gpu_us: 0,
                    age_ms: 0.0,
                    warp_deg: 0.0,
                    warped_frames: 0,
                },
                OverlayStats {
                    backend: 1,
                    missing_dll: false,
                    trusted: true,
                    gpu_us: 120,
                    age_ms: 21.6,
                    warp_deg: 1.4,
                    warped_frames: 100,
                },
            ];
            for stats in cases {
                for (label, value, _) in framewarp_rows(stats) {
                    assert!(
                        label.len() + 1 + value.len() <= FULL_COLUMNS as usize,
                        "row too wide: '{label}' + '{value}' > {FULL_COLUMNS}"
                    );
                }
            }
        }
    }
}
