//! `pacing-probe`: presents at a scripted cadence on a flip-model swap chain
//! (`DXGI_SWAP_EFFECT_FLIP_DISCARD`, 2 buffers, `ALLOW_TEARING`, `Present(0)`)
//! and records, frame by frame, what the display did with each present.
//!
//! Why: the time between `Present` calls says how fast the title renders; the
//! time between the *v-blanks at which the images are shown* says how the
//! result reads on screen. DXGI answers the second with
//! `IDXGISwapChain::GetFrameStatistics`: `PresentRefreshCount` is the running
//! count of the v-blank at which the last image of each `Present` call was
//! displayed, so the difference between two presents is the number of
//! refreshes the earlier frame stayed on screen. A cadence that is not an
//! integer number of refreshes, or one that jitters across a refresh
//! boundary, shows up there as a spread of 3/4/5 instead of a constant 4.
//!
//! The probe draws nothing: it presents the swap chain's back buffers as they
//! are (black). Only the present path and the display's answer are measured.
//!
//! ```text
//! pacing-probe --interval-ms 33.333 --jitter-ms 8 --seconds 10 --out jitter.csv
//! pacing-probe --interval-ms 33.333 --jitter-ms 0 --seconds 10 --out even.csv
//! ```
//!
//! CSV columns: `frame,t_us,dt_us,present_us,hr,present_count,refresh_count,sync_refresh_count,sync_us`
//! (`t_us` since the first present, `dt_us` since the previous present,
//! `present_us` inside the `Present` call, `hr` its HRESULT,
//! `refresh_count` the v-blank the frame was shown at, `sync_us` the time of
//! the scheduler's last sample).

use std::io::Write;
use std::time::Instant;

use windows::core::{w, Interface};
use windows::Win32::Foundation::{HINSTANCE, HMODULE, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIFactory2, IDXGIFactory5, IDXGISwapChain1, DXGI_CREATE_FACTORY_FLAGS,
    DXGI_FEATURE_PRESENT_ALLOW_TEARING, DXGI_FRAME_STATISTICS, DXGI_PRESENT, DXGI_PRESENT_ALLOW_TEARING,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, RegisterClassW, ShowWindow, TranslateMessage,
    GetSystemMetrics, MSG, PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WS_EX_TOPMOST,
    WNDCLASSW, WS_POPUP, WS_VISIBLE,
};

/// A frame as measured: when its `Present` was called and what the display
/// said afterwards.
struct Frame {
    dt_us: f64,
    present_us: f64,
    hr: i32,
    present_count: u32,
    refresh_count: u32,
    sync_refresh_count: u32,
    sync_us: f64,
}

unsafe extern "system" fn wndproc(hwnd: windows::Win32::Foundation::HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: the plain default handling the window needs to be alive.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// The command line: `--key value` pairs, a bare `--key` meaning `1`.
fn args() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if let Some(k) = a.strip_prefix("--") {
            let (k, v) = match k.split_once('=') {
                Some((k, v)) => (k.to_string(), v.to_string()),
                None => (k.to_string(), it.next().unwrap_or_else(|| "1".into())),
            };
            out.push((k, v));
        }
    }
    out
}

fn arg<T: std::str::FromStr>(opts: &[(String, String)], key: &str, default: T) -> T {
    opts.iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(default)
}

fn main() -> windows::core::Result<()> {
    let opts = args();
    let interval_ms: f64 = arg(&opts, "interval-ms", 33.333);
    let jitter_ms: f64 = arg(&opts, "jitter-ms", 0.0);
    let seconds: f64 = arg(&opts, "seconds", 10.0);
    let buffers: u32 = arg(&opts, "buffers", 2);
    let tearing_wanted: bool = arg::<u32>(&opts, "tearing", 1) != 0;
    let (width, height) = {
        let s: String = arg(&opts, "size", "1280x720".to_string());
        let (w, h) = s.split_once('x').unwrap_or(("1280", "720"));
        (w.parse().unwrap_or(1280), h.parse().unwrap_or(720))
    };
    let out: String = arg(&opts, "out", "pacing-probe.csv".to_string());
    let borderless: bool = arg::<u32>(&opts, "borderless", 0) != 0;
    // The swap chain's sync interval: 0 (no wait; what the layer presents
    // with) or 1 (the display's refresh caps the presents: the panel's own
    // rate, as fast as it can be measured).
    let sync: u32 = arg(&opts, "sync", 0);

    // SAFETY: the standard device, window and swap chain setup below; every
    // `unsafe` call is one Win32/DXGI call with checked results.
    unsafe {
        let mut freq = 0i64;
        QueryPerformanceFrequency(&mut freq)?;
        let now = || {
            let mut c = 0i64;
            // SAFETY: a plain query.
            let _ = QueryPerformanceCounter(&mut c);
            c as f64 * 1e6 / freq as f64
        };

        let module = GetModuleHandleW(None)?;
        let hinstance = HINSTANCE(module.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            lpszClassName: w!("pacing-probe"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            eprintln!("pacing-probe: the window class could not be registered");
            std::process::exit(2);
        }
        // A borderless window over the whole screen, as a fullscreen game
        // presents: a display's variable refresh only follows presents made
        // fullscreen, not those of a small window on the desktop.
        // Before any window or metric: unscaled (a process that declared
        // nothing is told a desktop scaled by its DPI -- 2560x1440 on a 4K
        // screen at 150%, and a present through the compositor's scaling).
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (width, height, x, y) = if borderless {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            (sw as u32, sh as u32, 0, 0)
        } else {
            (width, height, 80, 80)
        };
        let ex = if borderless { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
        let hwnd = CreateWindowExW(
            ex,
            w!("pacing-probe"),
            w!("pacing-probe"),
            WS_POPUP | WS_VISIBLE,
            x,
            y,
            width as i32,
            height as i32,
            None,
            None,
            Some(hinstance),
            None,
        )?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            None,
            windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let device = device.expect("a D3D11 device");

        let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        let supports_tearing = factory
            .cast::<IDXGIFactory5>()
            .and_then(|f| {
                let mut yes = windows::core::BOOL(0);
                f.CheckFeatureSupport(
                    DXGI_FEATURE_PRESENT_ALLOW_TEARING,
                    std::ptr::from_mut(&mut yes).cast(),
                    std::mem::size_of::<windows::core::BOOL>() as u32,
                )?;
                Ok(yes.as_bool())
            })
            .unwrap_or(false);
        let tearing = tearing_wanted && supports_tearing;

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: buffers,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: if tearing { DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32 } else { 0 },
            ..Default::default()
        };
        let chain: IDXGISwapChain1 = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;

        println!(
            "pacing-probe: {width}x{height}, {buffers} buffers, flip discard, tearing={tearing} (system says {supports_tearing}), \
             interval {interval_ms:.3} ms +-{jitter_ms:.1} ms, {seconds:.0} s"
        );

        // `DXGI_PRESENT_ALLOW_TEARING` is only valid with sync interval 0.
        let per_present = if tearing && sync == 0 { DXGI_PRESENT_ALLOW_TEARING } else { DXGI_PRESENT(0) };
        let paced = interval_ms > 0.0;
        let frames_wanted = if paced {
            (seconds * 1000.0 / interval_ms) as u32
        } else {
            // Unpaced: as many as the display gives (at most a thousand a second).
            (seconds * 1000.0) as u32
        };
        let mut frames: Vec<Frame> = Vec::with_capacity(frames_wanted as usize + 8);
        let mut last_stats = DXGI_FRAME_STATISTICS::default();
        let started = Instant::now();
        let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut t0 = now();
        let mut previous = t0;

        for n in 0..frames_wanted {
            // The frame's slot on the cadence, plus this frame's jitter (a
            // drawn offset in +-jitter_ms, never earlier than the slot).
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let unit = (rng >> 11) as f64 / (1u64 << 53) as f64;
            let jitter = jitter_ms * 1000.0 * (unit * 2.0 - 1.0);
            let target = interval_ms * 1000.0 * f64::from(n) + jitter;
            // `--interval-ms 0`: no pacing at all (with `--sync 1` the display
            // itself paces, and the presents' spacing is the panel's refresh).
            let target = if paced { target } else { 0.0 };
            let elapsed = now() - t0;
            let wait_us = target - elapsed;
            if wait_us > 0.0 {
                // Spun, not slept: Windows' `sleep` granularity (about 1 ms at
                // best, 15.6 ms unadjusted) would put the presents off the
                // cadence the probe is meant to measure.
                while now() - t0 < target {
                    std::hint::spin_loop();
                }
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let called = now();
            let hr = chain.Present(0, per_present).0;
            let returned = now();
            let mut stats = DXGI_FRAME_STATISTICS::default();
            let asked = chain.GetFrameStatistics(&mut stats);
            if asked.is_err() {
                stats = last_stats;
            } else {
                last_stats = stats;
            }
            frames.push(Frame {
                dt_us: called - previous,
                present_us: returned - called,
                hr,
                present_count: stats.PresentCount,
                refresh_count: stats.PresentRefreshCount,
                sync_refresh_count: stats.SyncRefreshCount,
                sync_us: stats.SyncQPCTime as f64 * 1e6 / freq as f64,
            });
            previous = called;
        }
        t0 = now() - t0; // the run's length in microseconds
        let _ = started;

        // The record.
        let mut file = std::fs::File::create(&out)?;
        let mut sink = std::io::BufWriter::new(&mut file);
        writeln!(
            sink,
            "frame,t_us,dt_us,present_us,hr,present_count,refresh_count,sync_refresh_count,sync_us"
        )?;
        let mut at = 0.0;
        for (i, f) in frames.iter().enumerate() {
            at += f.dt_us;
            writeln!(
                sink,
                "{i},{at:.1},{:.1},{:.1},{:#010x},{},{},{},{:.1}",
                f.dt_us, f.present_us, f.hr, f.present_count, f.refresh_count, f.sync_refresh_count, f.sync_us
            )?;
        }
        sink.flush()?;
        drop(sink);
        drop(file);
        println!("pacing-probe: {} frames in {:.1} s -> {out}", frames.len(), t0 / 1e6);

        // What the display did: refreshes between two frames' display times.
        let mut spread: std::collections::BTreeMap<i64, u32> = std::collections::BTreeMap::new();
        let mut refresh_hz: Vec<f64> = Vec::new();
        let mut dt: Vec<f64> = frames.iter().skip(1).map(|f| f.dt_us).collect();
        let mut errors = 0;
        for pair in frames.windows(2) {
            if pair[1].hr < 0 {
                errors += 1;
            }
            let dr = i64::from(pair[1].refresh_count.wrapping_sub(pair[0].refresh_count));
            if (1..=64).contains(&dr) {
                *spread.entry(dr).or_insert(0) += 1;
            }
            let ds = i64::from(pair[1].sync_refresh_count.wrapping_sub(pair[0].sync_refresh_count));
            let dt_us = pair[1].sync_us - pair[0].sync_us;
            if ds > 0 && dt_us > 0.0 {
                refresh_hz.push(ds as f64 * 1e6 / dt_us);
            }
        }
        // The presents' own spacing: median and the 5th/95th percentile.
        dt.sort_by(|a, b| a.total_cmp(b));
        let at_share = |share: f64| -> f64 {
            if dt.is_empty() {
                return 0.0;
            }
            dt[((dt.len() - 1) as f64 * share).round() as usize]
        };
        let mean = dt.iter().sum::<f64>() / dt.len().max(1) as f64;
        let sd = (dt.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / dt.len().max(1) as f64).sqrt();
        refresh_hz.sort_by(|a, b| a.total_cmp(b));
        let hz = if refresh_hz.is_empty() {
            f64::NAN
        } else {
            refresh_hz[refresh_hz.len() / 2]
        };
        println!(
            "  presents: median {:.2} ms, 5th {:.2}, 95th {:.2}, min {:.2}, max {:.2}, sd {:.2} ms{}",
            at_share(0.5) / 1e3,
            at_share(0.05) / 1e3,
            at_share(0.95) / 1e3,
            dt.first().copied().unwrap_or(0.0) / 1e3,
            dt.last().copied().unwrap_or(0.0) / 1e3,
            sd / 1e3,
            if errors > 0 { format!(", {errors} presents failed") } else { String::new() }
        );
        println!("  display: {hz:.2} Hz asked of the swap chain's samples ({:.3} ms a refresh)", 1e3 / hz);
        let total: u32 = spread.values().sum();
        print!("  refreshes each frame stayed on screen:");
        for (refreshes, count) in &spread {
            print!(" {refreshes}:{:.1}%", 100.0 * f64::from(*count) / f64::from(total.max(1)));
        }
        println!();
        let shared = spread
            .iter()
            .max_by_key(|(_, c)| **c)
            .map(|(r, c)| (*r, 100.0 * f64::from(*c) / f64::from(total.max(1))))
            .unwrap_or((0, 0.0));
        println!(
            "  verdict: {:.1}% of frames on {} refreshes{}{}",
            shared.1,
            shared.0,
            if spread.len() <= 1 { " (a single cadence: even)" } else { "" },
            if spread.len() > 1 {
                " -- more than one cadence: the frame rate is not an integer number of refreshes, or it jitters across one"
            } else {
                ""
            }
        );
        Ok(())
    }
}
