# Frame pacing: what is measured, what this machine does, what helps

This page collects the measurements of frame times, frame pacing and frame
generation on this build (RX 7900 XT, 3840×2160 @ 120 Hz, Windows 11) and the
tools they were taken with. Code comments in the repository are English, and so
is this document.

## 1. The terms everything hangs on

| Quantity | What it says | How to get it here |
|---|---|---|
| **Frametime** (ms/frame) | how long one frame takes | `dt_us` in the frame log, the `host` line "ms/frame" |
| **FPS** | the reciprocal of the mean frametime — hides outliers | mean of `dt_us` |
| **1% / 0.1% low** | mean of the slowest 1% / 0.1% of frames | F9 panel, `pacing-report.py` |
| **Pacing** | the change from one frametime to the next | differences of `dt_us` |
| **Display change** | when the image **really** was on the panel | `GetFrameStatistics().PresentRefreshCount` |
| **Refreshes per frame** | how many panel refreshes one image stayed up | difference of `PresentRefreshCount` |

The decisive point: **FPS and frametime say nothing about pacing.** A title at
30.0 fps can look smooth (every image exactly 4 refreshes on a 120 Hz panel) or
judder (images alternating 3 and 5 refreshes) without the average FPS changing.
That is exactly the case here.

`PresentRefreshCount` is the only number the display side knows: DXGI calls it
"the running total count of v-blanks at which the last image from each Present
call was displayed". The difference between two frames is therefore the number
of refreshes the earlier image stood on screen.

## 2. Measured facts of this machine

Everything below was taken with `target/release/pacing-probe.exe` or from the
frame log of a real run (kept on the development machine, not part of this repository).

| Quantity | Measured value |
|---|---|
| Panel mode (WMI) | 3840×2160, **120 Hz** |
| Refresh by DXGI samples | **120.00 Hz** = 8.333 ms |
| `DXGI_FEATURE_PRESENT_ALLOW_TEARING` | **true** (tearing allowed) |
| Layer's swap chain | `FLIP_DISCARD`, **2 buffers**, `Present(0, ALLOW_TEARING)` |

And the core measurement — the same present cadence, once steady, once with the
game's jitter (±8 ms, uniformly distributed):

| Cadence | Refreshes per frame | Verdict |
|---|---|---|
| 30.000 fps exact (sd 0.01 ms) | **97.5 %** exactly 4, rest 3/5 | one cadence, smooth |
| 30 fps **±8 ms** | 2:8 %, **3:21 %**, 4:39 %, **5:25 %**, 6:6 % | four cadences, judder |
| 60.000 fps exact | 99.4 % exactly 2 | one cadence |
| 120.000 fps exact | 98.6 % exactly 1 | one cadence |

That means: **the 8 ms spread alone produces the judder.** At ±8 ms a third of
the frames land on 3 refreshes (25 ms) and a quarter on 5 (41.7 ms); the eye
sees a 25/33/42 ms chain instead of a 33 ms chain.

What the game delivers (from `play.log`, rc.4, 4K native, RT on):

```
times between presents over 155 frames: shortest 23.3 ms, median 32.6,
95th percentile 39.7, 99th 43.3, longest 53.5; change from one to the next:
median 4.9 ms, 95th percentile 12.0, largest 30.3
...
30.6 fps, 32.7 ms/frame (... 0.5 ms on the GPU ...), 7479 draws/frame;
the card about 95% busy
```

Median 32.6 ms and a change from frame to frame of median 4.9–9.4 ms (95th
percentile 12–29.8 ms) — that is **exactly the jitter that produces the four
cadences above**. In addition the card is ~96 % busy, i.e. there is no reserve:
every outlier crosses a refresh boundary immediately.

Second point: the title runs with `LARP_FRAME_RATE=60` (a 16.667 ms grid) but
delivers 32.7 ms per frame. Every frame is therefore "late"; `frame::wait`
returns at once, and without `LARP_EVEN_PACING` a 45 ms frame is followed by a
14 ms catch-up frame (see the 20.1 ms shortest and 71.1 ms longest above).

## 3. The tools

### `pacing-probe` (new, `apps/pacing-probe`)

Presents deliberately empty frames on a flip swap chain and writes one CSV line
per present. It draws nothing — it only measures the present path and the
display's answer.

```
target\release\pacing-probe.exe --interval-ms 33.333 --jitter-ms 8 --seconds 8 --out jitter.csv
target\release\pacing-probe.exe --borderless 1 --sync 1 --interval-ms 0 --seconds 4 --out panel.csv
```

Switches: `--interval-ms` (0 = free-running), `--jitter-ms`, `--seconds`,
`--buffers` (default 2), `--tearing 0|1`, `--sync 0|1`, `--borderless 0|1`,
`--size 1280x720`, `--out`.

The interval is **spun, not slept**: Windows' `sleep` has 1–15.6 ms granularity;
with it the 60 fps run was at first only 69 % on 2 refreshes. After the change to
spinning: 99.4 %. (The first fullscreen run was additionally DPI-virtualised —
2560×1440 instead of 3840×2160 — because the process had declared nothing;
`SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` fixes that. The layer does
the same on its swap chain.)

### `LARP_FRAME_LOG=<file>` (new, `crates/larp-gpu/src/pacing.rs`)

One CSV line per presented frame on the title's path:

```
frame,generated,t_us,dt_us,begin_us,present_us,air,gpu_wait_us,idle_us,present_count,refresh_count,sync_refresh_count
```

* `t_us` — time since the log began; `dt_us` — distance to the previous present
* `generated` — 1 where frame generation presented the image
* `begin_us` — from the title's frame event (`frame::wait`, origin token) to the present
* `present_us` — time **inside** `Present()`
* `air` — present-copy submissions still in flight
* `gpu_wait_us` / `idle_us` — how long the submitting thread waited for the card /
  how long the card's queues stood empty (from `SUBMISSION_US` and `CARD_CLOCK_US`)
* `present_count`, `refresh_count`, `sync_refresh_count` — DXGI

Flushed every second; an aborted run leaves the rest of its file behind.

### `tools/pacing-report.py`

Reads both files (columns by name) and computes: rate, 1%/0.1% low, pacing
change, refreshes per frame with a verdict, the panel's refresh, the layer's
card times, the slowest frames. `--plot out.png` additionally draws them (needs
`matplotlib`).

## 4. What actually helps (and what does not)

Sorted by effect, each line with what it changes in *these* measurements:

1. **Turn on FreeSync/VRR.** The probe shows the panel quantises hard to 120 Hz —
   it does **not** follow the presents. With a variable refresh the quantisation
   disappears: a 33 ms image stays up 33 ms, not 4 refreshes. Verifiable with the
   same probe: "refreshes per frame" must then approach 1 instead of spreading
   over 4/3/5. (AMD Adrenalin → Display → FreeSync, and Windows 11 → System →
   Display → Graphics → "Variable refresh rate".) The layer already presents
   borderless with `ALLOW_TEARING`, which is the prerequisite.
2. **Cap at 30 instead of 60.** `frame_rate = 30` (or `LARP_FRAME_RATE=30`). At
   32.7 ms per frame a 60 Hz grid is pure busywork: the wait always runs into its
   timeout and the pacing is effectively the GPU time. A 30 Hz grid (33.33 ms =
   4 refreshes) is the matching grid width.
3. **`LARP_EVEN_PACING=1`.** Prevents the catch-up frame after a late one (45 ms,
   then 14 ms) — exactly the 20.1 ms / 71.1 ms extremes in the log. Without it
   neither a cap nor VRR can take hold cleanly.
4. **Create reserve (GPU headroom).** 96 % card load at 32.7 ms means every
   outlier costs a refresh. Target: GPU time well under 33.3 ms — via FSR Quality
   instead of native (`scaling_mode=1/1` currently means **no** upscaling at 4K),
   RT reflections/shadows one step down. Then "30 fps with 8 ms spread" becomes
   "33 ms ± 2 ms", and the spread no longer crosses a refresh boundary.
5. **Choose tearing deliberately.** `LARP_NO_TEARING=1` turns `ALLOW_TEARING` off;
   Present(0) is then placed at v-blank by the driver. That smooths the display
   but costs frames when the GPU is tight — sensible only with headroom (point 4).
6. **Frame generation** does not change the pacing problem, it multiplies the
   *presented* frames. `LARP_FG_PACE_MADE` paces them from the completion of the
   first generated image instead of from the title's present
   (`crates/larp-gpu/src/dlssfg.rs:1431`, `:1737`; on by default, `=0` restores the
   old timing). Without it the generated image reaches the screen one GPU time
   late while the title's image keeps its slot, so the gaps alternate short and
   long. FSR-FG is the only route on this card (no DLSS-G); on NVIDIA the same
   path runs through `dlssfg`.
7. **Anti-Lag 2** (`LARP_ANTILAG2=1`) lowers latency, not pacing: it moves the
   frame start to just before the input is read. At 30 fps it buys reaction time,
   not image steadiness.

## 5. Results of the measurement series (RX 7900 XT, 4K, 120 Hz panel, VRR)

All runs with `LARP_FRAME_LOG`; "p95" is the median of the 5 s windows' p95
values, "< 8.33 ms" the share of image gaps shorter than one refresh (two images
in one refresh = one is dropped).

| Run | Cap | FG | VRR | Title fps | Images/s | Gap median | p95 | < 8.33 ms | > 25 ms |
|---|---|---|---|---|---|---|---|---|---|
| C | 60 | 2x | off | 32–39 | 78 | 14.5 ms | 23.0 | **38.6 %** | 2.2 % |
| D | 30 | 2x | off | 30.0 | 58.5 | 16.87 ms | 19.10 | 0.40 % | 1.02 % |
| H | 30 | 2x | **on** | 30.0 | 59.5 | 16.70 ms | **17.80** | **0.08 %** | **0.14 %** |

D and H are a clean A/B: same cap, same FG, same load (draws/frame median 5,373
vs 5,834, p95 8,162 vs 8,075), only VRR on/off. VRR buys −6.8 % on p95 and −80 %
on the share of "two images in one refresh".

The FG run at cap 60 is the counter-proof to the "count FPS" view: 78 images/s on
paper, but 38.6 % of them without a refresh of their own.

### VRR behaviour on this panel (measured with `pacing-probe`)

| Presented | Panel refresh (DXGI samples) | Refreshes per image |
|---|---|---|
| 60.0/s | **60.47 Hz** | **1** (79.6 %) |
| 40.0/s | **80.30 Hz** | **2** (76.4 %) |

So VRR does follow the presents — down to its lower bound: at 40 images/s the
panel doubles (LFC) and runs at 80 Hz. Everything below the VRR bound (typically
48 Hz) is doubled; when the image rate falls around that bound, LFC switches on
and off, which is visible as judder (in run F with high settings: title p95
49 ms, image rate ~40/s, share < 8.33 ms 11 %).

**Hence the operating rule for this build:** keep the title's frame time under
33.3 ms (cap 30, `LARP_FRAME_RATE=30`) and produce 60 images/s with FG 2x — then
the panel runs quietly at 60 Hz and every image gets exactly one refresh.

## 6. NVIDIA: what holds without a change here and what is missing

The pacing path is vendor neutral by itself — it runs exclusively through DXGI
and our own clocks:

* **Swap chain**: `FLIP_DISCARD`, 2 buffers, `Present(0, ALLOW_TEARING)`
  (`crates/larp-gpu/src/host.rs:13434-13449`, `:14262`). `ALLOW_TEARING` is the
  prerequisite for VRR and is queried the same way on NVIDIA
  (`CheckFeatureSupport(DXGI_FEATURE_PRESENT_ALLOW_TEARING)`).
* **Frame log** (`pacing.rs`) and **`LARP_EVEN_PACING`** (`frame.rs:77-82`,
  `:214`) read only `GetFrameStatistics`, `Instant` and our own counters
  `SUBMISSION_US`/`CARD_CLOCK_US` — no driver API, no vendor branch.
* **Frame generation pacing** (`LARP_FG_PACE_MADE`, `dlssfg.rs:1431`, `:1737`)
  applies to DLSS-G on NVIDIA exactly as to FSR-FG here.

What does **not** apply or is missing on NVIDIA (as of 2026-12-13):

| Point | Behaviour on NVIDIA |
|---|---|
| `LARP_ANTILAG2=1` (`antilag.rs:184`) | loads `amdxc64.dll`; without it a single log line "Anti-Lag 2 requested but unavailable". A Reflex equivalent (`NvAPI_D3D12_SetSleepMode`/`SetLatencyMarker`) is **not** built in — latency yes, image steadiness no. |
| FSR-FG proxy (`fsrfg.rs`) | AMD path; on NVIDIA `dlssfg` runs (DLSS-G) |
| NIS sharpener (`nis/`) | is NVIDIA's own scaler, runs there |
| Ray Reconstruction, Streamline/frame warp, XeSS | absent from this tree entirely (VODKA 0.7.0 has `rr/` and Streamline) |
| Static samplers | since the port of `pipeline/samplers.rs`: on native Windows NVIDIA the 27 title samplers are made **before** anything else in a fixed order and their places become part of the blob's name; AMD/Intel/Wine unchanged |

Practical consequence: the same build can run on NVIDIA, but DLSS preset, FG
pacing and VRR behaviour are **unverified** there — this machine has only the
RX 7900 XT.

## 7. Sources

* Microsoft, `IDXGISwapChain::GetFrameStatistics` — meaning of `PresentCount` /
  `PresentRefreshCount` / `SyncRefreshCount`, and the caveat "not reliable in many
  multiple monitor scenarios" plus the hint about `DwmFlush` with a hardware flip
  queue.
  <https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-getframestatistics>
* Microsoft, *Variable refresh rate displays* — VRR requires tearing,
  `DXGI_PRESENT_ALLOW_TEARING` only with sync interval 0, `ResizeBuffers` must
  carry the same flag.
  <https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/variable-refresh-rate-displays>
* Microsoft DirectX Developer Blog, *For best performance, use DXGI flip model* —
  flip instead of blt, and why borderless equals fullscreen.
  <https://devblogs.microsoft.com/directx/dxgi-flip-model/>
* Intel PresentMon — `msBetweenPresents` vs. `msBetweenDisplayChange`: "a game can
  submit frames at a steady 16.7 ms rhythm while the display receives them
  unevenly".
  <https://github.com/GameTechDev/PresentMon>
* AMD GPUOpen, *Radeon Anti-Lag 2* — the insertion point before the input is read,
  the optional frame-rate limit, and the special cases with FSR-FG.
  <https://gpuopen.com/learn/integrating-amd-radeon-anti-lag-2-sdk-in-your-game/>
