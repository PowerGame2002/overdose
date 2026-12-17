//! The session log behind the launcher's Performance page: when
//! `LARP_PERF_LOG` names a file, each second of play appends one CSV line
//! to it with the second's figures, the same ones the F9 panel shows: the
//! title's frame rate and its 1% low, the rate presents reach the screen
//! (frame generation's frames with the title's), how busy the card was,
//! this process's and the whole PC's CPU use, the card's memory in use and
//! its budget, and the process's private memory.
//!
//! Unset or empty, nothing is recorded: a title frame then costs one
//! relaxed atomic read here. Set, a frame also notes its time under a lock
//! that only this module and the once-a-second writer take. A write that
//! fails turns the log off for the rest of the run.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

/// The CSV header, one name per column.
pub(crate) const HEADER: &str = "t_s,fps,low1_fps,shown_fps,gpu_pct,cpu_pct,pc_cpu_pct,vram_mb,vram_budget_mb,ram_mb";

const UNREAD: u8 = 0;
const OFF: u8 = 1;
const ON: u8 = 2;

/// Whether the log is on; [`UNREAD`] until the environment was read.
static STATE: AtomicU8 = AtomicU8::new(UNREAD);

struct Log {
    out: BufWriter<File>,
    start: Instant,
    /// When the last line was written, and the present count then.
    at: Instant,
    presents: u64,
    /// When the title's last frame reached the present, and the frame
    /// times (ms) since the last line.
    last_frame: Option<Instant>,
    times: Vec<f32>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

fn on() -> bool {
    match STATE.load(Ordering::Acquire) {
        ON => true,
        OFF => false,
        _ => open(),
    }
}

/// Reads `LARP_PERF_LOG` once and opens the file it names.
fn open() -> bool {
    let mut held = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    if STATE.load(Ordering::Acquire) != UNREAD {
        return STATE.load(Ordering::Acquire) == ON;
    }
    let opened = std::env::var_os("LARP_PERF_LOG").filter(|p| !p.is_empty()).and_then(|path| {
        let path = std::path::PathBuf::from(path);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut out = BufWriter::new(File::create(&path).ok()?);
        writeln!(out, "{HEADER}").ok()?;
        out.flush().ok()?;
        let now = Instant::now();
        Some(Log { out, start: now, at: now, presents: super::perf::presents(), last_frame: None, times: Vec::new() })
    });
    let on = opened.is_some();
    *held = opened;
    STATE.store(if on { ON } else { OFF }, Ordering::Release);
    on
}

/// One of the title's frames reached the host's present.
pub(crate) fn frame() {
    if !on() {
        return;
    }
    let now = Instant::now();
    let mut held = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(log) = held.as_mut() {
        if let Some(before) = log.last_frame {
            // A second's frames at most a few hundred; a stall past the
            // writer's second keeps a bounded list.
            if log.times.len() < 4096 {
                log.times.push(now.duration_since(before).as_secs_f32() * 1000.0);
            }
        }
        log.last_frame = Some(now);
    }
}

/// The figures of one line, apart from the time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Line {
    pub fps: f32,
    pub low1_fps: f32,
    pub shown_fps: f32,
    pub gpu_pct: Option<f32>,
    pub cpu_pct: Option<f32>,
    pub pc_cpu_pct: Option<f32>,
    pub vram_mb: Option<u64>,
    pub vram_budget_mb: Option<u64>,
    pub ram_mb: Option<u64>,
}

/// The mean of the slowest 1% of `times` (ms), at least the one slowest.
/// Unlike `perf::frame_lows`, which wants 100 frames, this works on one
/// second's frames at any rate: below 100 fps it is that second's worst frame.
fn slowest_percent(times: &[f32]) -> Option<f32> {
    if times.is_empty() {
        return None;
    }
    let mut sorted = times.to_vec();
    sorted.sort_unstable_by(|a, b| b.total_cmp(a));
    let one = times.len().div_ceil(100);
    Some(sorted[..one].iter().sum::<f32>() / one as f32)
}

/// The title's frame rate and 1% low from a second's frame times (ms), and
/// the rate presents reached over `secs`.
pub(crate) fn rates(times: &[f32], secs: f64, presents: u64) -> (f32, f32, f32) {
    let total: f32 = times.iter().sum();
    let fps = if total > 0.0 { times.len() as f32 * 1000.0 / total } else { 0.0 };
    let low = slowest_percent(times).map_or(0.0, |ms| if ms > 0.0 { 1000.0 / ms } else { 0.0 });
    let shown = if secs > 0.0 { (presents as f64 / secs) as f32 } else { 0.0 };
    (fps, low, shown)
}

/// One CSV line for `line` at `t_s` seconds; figures not known stay empty.
pub(crate) fn csv(t_s: f64, line: &Line) -> String {
    let opt_f = |v: Option<f32>| v.map_or(String::new(), |v| format!("{v:.1}"));
    let opt_u = |v: Option<u64>| v.map_or(String::new(), |v| v.to_string());
    format!(
        "{t_s:.1},{:.1},{:.1},{:.1},{},{},{},{},{},{}",
        line.fps,
        line.low1_fps,
        line.shown_fps,
        opt_f(line.gpu_pct),
        opt_f(line.cpu_pct),
        opt_f(line.pc_cpu_pct),
        opt_u(line.vram_mb),
        opt_u(line.vram_budget_mb),
        opt_u(line.ram_mb),
    )
}

/// The second just counted (`perf::second`, the host's meter): writes its line.
pub(crate) fn second(busy_percent: f64) {
    if !on() {
        return;
    }
    let now = Instant::now();
    let presents = super::perf::presents();
    let mut held = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(log) = held.as_mut() else { return };
    let secs = now.duration_since(log.at).as_secs_f64();
    if secs < 0.5 {
        return;
    }
    let (fps, low1_fps, shown_fps) = rates(&log.times, secs, presents.saturating_sub(log.presents));
    log.times.clear();
    log.presents = presents;
    log.at = now;
    let cpu = super::perf::cpu_now();
    let mb = |bytes: u64| bytes / (1024 * 1024);
    let groups = crate::host::host().and_then(|h| h.video_memory_groups());
    let line = Line {
        fps,
        low1_fps,
        shown_fps,
        gpu_pct: busy_percent.is_finite().then_some(busy_percent as f32),
        cpu_pct: cpu.map(|c| c.0),
        pc_cpu_pct: cpu.map(|c| c.1),
        vram_mb: groups.map(|g| mb(g[0][1])),
        vram_budget_mb: groups.map(|g| mb(g[0][0])),
        ram_mb: Some(mb(crate::host::private_resident())),
    };
    let text = csv(now.duration_since(log.start).as_secs_f64(), &line);
    if writeln!(log.out, "{text}").and_then(|()| log.out.flush()).is_err() {
        *held = None;
        STATE.store(OFF, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_give_the_title_rate_its_low_and_the_shown_rate() {
        // 99 frames of 10 ms and one of 50 ms: 100 frames over 1.04 s.
        let mut times = vec![10.0_f32; 99];
        times.push(50.0);
        let (fps, low, shown) = rates(&times, 1.0, 200);
        assert!((fps - 96.15).abs() < 0.1, "{fps}");
        assert!((low - 20.0).abs() < 0.1, "{low}");
        assert!((shown - 200.0).abs() < 0.01, "{shown}");
        assert_eq!(rates(&[], 1.0, 0), (0.0, 0.0, 0.0));
    }

    #[test]
    fn the_low_is_known_below_a_hundred_frames_a_second() {
        // 49 frames of 20 ms and one of 40 ms: about 49 fps, worst frame 25 fps.
        let mut times = vec![20.0_f32; 49];
        times.push(40.0);
        let (fps, low, _) = rates(&times, 1.0, 100);
        assert!((fps - 49.02).abs() < 0.1, "{fps}");
        assert!((low - 25.0).abs() < 0.01, "{low}");
        // 250 frames: the slowest three (1%, rounded up) are averaged.
        let mut times = vec![4.0_f32; 247];
        times.extend([10.0, 20.0, 30.0]);
        let (_, low, _) = rates(&times, 1.0, 250);
        assert!((low - 50.0).abs() < 0.01, "{low}");
    }

    #[test]
    fn csv_lines_match_the_header_and_leave_unknown_figures_empty() {
        let line = Line { fps: 60.0, low1_fps: 41.26, shown_fps: 120.0, gpu_pct: Some(97.0), vram_mb: Some(6615), ..Line::default() };
        let text = csv(12.0, &line);
        assert_eq!(text, "12.0,60.0,41.3,120.0,97.0,,,6615,,");
        assert_eq!(text.split(',').count(), HEADER.split(',').count());
    }
}
