//! A per-frame record of what the title presented and what the display did
//! with it (`LARP_FRAME_LOG=<file>`): one CSV line per present made on the
//! title's own path.
//!
//! Why: the meter's five-second lines (`host`'s `intervals_line`) say how
//! even the presents were on average; the eye is bothered by the ones that
//! were not. A frame rate that is not an integer number of the display's
//! refreshes -- or one that jitters across a refresh boundary -- shows as
//! frames held 3, 4 and 5 refreshes in turn, which is judder even at a
//! steady average. `IDXGISwapChain::GetFrameStatistics` answers which
//! v-blank each frame was shown at, so the difference between two frames is
//! the number of refreshes it stayed on screen.
//!
//! Columns: `frame,generated,t_us,dt_us,begin_us,present_us,air,gpu_wait_us,idle_us,present_count,refresh_count,sync_refresh_count`
//! -- `t_us` since the log began, `dt_us` since the previous present,
//! `generated` 1 where frame generation presented the frame (its generated
//! pictures are in the same line's refresh count), `begin_us` from the
//! title's frame event (`frame::wait`'s origin token) to the present, `present_us` inside `Present`, `air` the present-copy
//! submissions still in flight, `gpu_wait_us` how long the submitting thread
//! waited for the card in this frame, `idle_us` how long the card's queues
//! stood with nothing of the layer's queued, then DXGI's own counters.
//! `tools/pacing-report.py` reads the file back.
//!
//! The file is opened once, written on the presenting thread, and flushed
//! every second so a run that is killed still leaves its record.

use std::io::Write;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Dxgi::DXGI_FRAME_STATISTICS;

/// What the log is of: the file, the clock its times are from, and the
/// counters of the frame before (for the differences a line holds).
struct Sink {
    file: std::io::BufWriter<std::fs::File>,
    last_present_us: f64,
    last_counters: [u64; 2],
    since_flush: u32,
    lines: u64,
}

/// `LARP_FRAME_LOG`, read once: `None` until the environment was read, and
/// `None` inside when the log is off.
static LOG: OnceLock<Option<Mutex<Sink>>> = OnceLock::new();

fn log() -> Option<&'static Mutex<Sink>> {
    LOG.get_or_init(|| {
        let path = std::env::var("LARP_FRAME_LOG").ok().filter(|p| !p.trim().is_empty())?;
        let file = match std::fs::File::create(path.trim()) {
            Ok(file) => file,
            Err(e) => {
                tracing::warn!(error = %e, path = path.trim(), "frame log: not opened");
                return None;
            }
        };
        let mut file = std::io::BufWriter::new(file);
        let _ = writeln!(
            file,
            "frame,generated,t_us,dt_us,begin_us,present_us,air,gpu_wait_us,idle_us,present_count,refresh_count,sync_refresh_count"
        );
        tracing::info!(path = path.trim(), "frame log: one line per presented frame (LARP_FRAME_LOG)");
        Some(Mutex::new(Sink {
            file,
            last_present_us: 0.0,
            last_counters: [0; 2],
            since_flush: 0,
            lines: 0,
        }))
    })
    .as_ref()
}

/// Whether a frame log is being written (`LARP_FRAME_LOG`): the present path
/// asks this before it reads any counters.
pub(crate) fn on() -> bool {
    log().is_some()
}

fn sink() -> Option<MutexGuard<'static, Sink>> {
    log().map(|l| l.lock().unwrap_or_else(|e| e.into_inner()))
}

/// When the title's frame event handed out its token (the frame began):
/// `frame::wait` notes it, and the frame's present writes the distance.
static BEGIN_US: Mutex<Option<f64>> = Mutex::new(None);
/// The log's clock, for [`title_frame_begin`] (which runs before the first
/// present and needs the same origin).
static ORIGIN: OnceLock<Instant> = OnceLock::new();

fn origin() -> Instant {
    *ORIGIN.get_or_init(Instant::now)
}

fn now_us() -> f64 {
    origin().elapsed().as_secs_f64() * 1e6
}

/// The title's frame began (it took the origin event's token).
pub(crate) fn title_frame_begin() {
    if !on() {
        return;
    }
    *BEGIN_US.lock().unwrap_or_else(|e| e.into_inner()) = Some(now_us());
}

/// A frame was presented on the title's path: one line.
///
/// `air` is how many of the present copies were still in flight, `counters`
/// the running totals of (microseconds spent waiting for the card,
/// microseconds the card's queues stood idle).
#[allow(clippy::too_many_arguments)]
pub(crate) fn frame(
    frame: u64,
    generated: bool,
    present_us: f64,
    air: u64,
    stats: Option<DXGI_FRAME_STATISTICS>,
    counters: [u64; 2],
) {
    let Some(mut sink) = sink() else { return };
    let now = now_us();
    let began = BEGIN_US.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or(now);
    let dt = if sink.last_present_us > 0.0 { now - sink.last_present_us } else { 0.0 };
    let since_begin = (now - began).max(0.0);
    let delta = |i: usize| counters[i].saturating_sub(sink.last_counters[i]) as f64;
    let line = format!(
        "{frame},{},{now:.1},{dt:.1},{since_begin:.1},{present_us:.1},{air},{:.1},{:.1},{},{},{}\n",
        u8::from(generated),
        delta(0),
        delta(1),
        stats.map_or(0, |s| s.PresentCount),
        stats.map_or(0, |s| s.PresentRefreshCount),
        stats.map_or(0, |s| s.SyncRefreshCount),
    );
    let _ = sink.file.write_all(line.as_bytes());
    sink.last_present_us = now;
    sink.last_counters = counters;
    sink.lines += 1;
    sink.since_flush += 1;
    if sink.since_flush >= 60 {
        sink.since_flush = 0;
        let _ = sink.file.flush();
    }
}

/// The log's line count so far (0 when off), for the run summary.
#[cfg(test)]
pub(crate) fn lines() -> u64 {
    sink().map_or(0, |s| s.lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line per present, with the header, the differences and DXGI's
    /// counters where they were given.
    #[test]
    fn writes_one_line_for_each_present() {
        let path = std::env::temp_dir().join("larp-pacing-log-test.csv");
        let _ = std::fs::remove_file(&path);
        // SAFETY: this is the only test in the crate that sets it, and the
        // log is read once, on this thread.
        unsafe { std::env::set_var("LARP_FRAME_LOG", &path) };
        assert!(on(), "the log is on once the variable is set");
        title_frame_begin();
        frame(7, false, 123.0, 0, Some(DXGI_FRAME_STATISTICS { PresentCount: 1, PresentRefreshCount: 10, SyncRefreshCount: 300, ..Default::default() }), [0, 0]);
        if let Some(mut sink) = sink() {
            let _ = sink.file.flush();
        }
        frame(8, true, 456.0, 2, Some(DXGI_FRAME_STATISTICS { PresentCount: 2, PresentRefreshCount: 14, SyncRefreshCount: 304, ..Default::default() }), [1000, 500]);
        if let Some(mut sink) = sink() {
            let _ = sink.file.flush();
        }
        let text = std::fs::read_to_string(&path).expect("the log's file");
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows[0], "frame,generated,t_us,dt_us,begin_us,present_us,air,gpu_wait_us,idle_us,present_count,refresh_count,sync_refresh_count", "header");
        assert_eq!(rows.len(), 3, "header and two frames: {text}");
        assert!(rows[1].starts_with("7,0,"), "the first frame's line: {}", rows[1]);
        assert!(rows[1].ends_with(",1,10,300"), "its DXGI counters: {}", rows[1]);
        assert!(rows[2].starts_with("8,1,"), "the second frame's line (generated): {}", rows[2]);
        // The counters are differences: 1000 us waiting for the card, 500 idle.
        assert!(rows[2].contains(",1000.0,500.0,"), "the frame's counters: {}", rows[2]);
        assert_eq!(lines(), 2);
    }
}
