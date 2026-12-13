# AMD/NVIDIA test build V0.1.3 — `larp.exe`

First test build after the VODKA 0.7.0 / 0.6.3 comparison (20 subagents, ~500 files compared
line by line, ~4,900 hunks). **Nothing here is measured on a NVIDIA card** — the machine this was
built on has an RX 7900 XT only. The NVIDIA paths are compiled and unit-tested, not run.

`larp.exe` — 14,861,824 bytes (V0.1.1)
sha256 `1eea7ae87a3f78c59acfb14d4321142c700274c5483ecb5f9455f7909fbd1f51`
built 2026-12-13, Rust 1.98.1, `x86_64-pc-windows-msvc`, `--release`

## Package

`larp-zer0-universal-0.1.3.zip` unpacks to one folder and holds everything a run needs:

```
larp-zer0-universal-0.1/
  configure.cmd                 set the title path once (writes game-exe.txt)
  start.cmd                     start the game; -Check dry run, -Measure frame log, -PrintEnv paths
  start-gui.cmd                 the GUI launcher
  SETUP.md                      these three steps, short form
  bin/larp.exe                  the layer (this build)
  bin/msvcp140.dll, bin/vcruntime140*.dll   VC++ runtime the binaries import
  bin/larp-launcher.exe         the GUI launcher
  bin/shader-replace/           replacement shaders produced by this build (158 files)
  bin/D3D12, bin/dlss, bin/fsr, bin/xess   runtime redistributables
  config/options.ini            the title's options file, pre-tuned starting point
  mods/                         empty mod folder (loader rules in mods/README.md)
  docs/frame-pacing.md          measurements, what helps, NVIDIA gaps
  tools/pacing-report.py        reads LARP_FRAME_LOG output
  INSTALL.md, README.md, CHANGELOG.md, LICENSE
  BUILD.txt, SHA256SUMS.txt     what this is, and the hash of every file
```

No game files, no saves, no `settings.ini` (it is written on the first start), no cache, no logs.


**Package** `larp-zer0-universal-0.1.3.zip` — 180.131.454 bytes,
sha256 `046b0160962a174629af92f4603b355b89b72bb6d30e20f9dfcdd0bb63724616`.




## What V0.1.3 fixes (packaging hygiene)

* **The binaries no longer carry the builder's paths.** `rustc` bakes every panic location into
  the binary, so the released `larp.exe` / `larp-launcher.exe` contained 189 and 219 strings of
  the form `C:\Users\<builder>\...` — the user name and the layout of the machine it was built
  on. The release build now uses `--remap-path-prefix`, and the packaged binaries contain none
  of that: `packaging\build-release.cmd` sets the flags, `tools\leakcheck.py` fails a release
  that ships them anyway.
* `crates/larp-core/src/policy.rs` no longer reads `env!("CARGO_MANIFEST_DIR")` at compile time
  (that was the one path `--remap-path-prefix` cannot reach). The rule it enforced - never write
  game-derived data into a source tree - is unchanged: the `.larp-root` marker walk finds the
  build tree and every clone or copy of it.
* `docs/frame-pacing.md` mentioned a local scratch directory; it now says where the data came
  from without naming a path on the builder's machine.
* Whole package checked: `python tools\leakcheck.py <package>` reports
  `189 files scanned, 0 with findings`. The only hits in a package are inside NVIDIA/AMD
  redistributables (`nvngx_dlss.dll` has a build path of NVIDIA's own machine), which ship
  unmodified and are skipped by name.
* Binaries otherwise unchanged from V0.1.1/V0.1.2 (the XeSS frame generation fix is in).

## What V0.1.2 adds

* **`bin\SDL3.dll` ships in the package.** Without it the layer logs
  `gameinput: host pads: from XInput, which sees no DualShock 4 or DualSense: SDL3.dll not
  loaded ... os error 126` and PlayStation pads arrive only as XInput devices.
* Unchanged binaries from V0.1.1 (same `larp.exe`, same `larp-launcher.exe`) - V0.1.1's frame
  generation fix and `LARP_XESS_PATH` are in both.
* `SETUP.md` now lists the `settings.ini` keys this build does not have (they are carried over
  from the larp-Zer0-AMD package and only produce `unknown key ... ignored`).

## Fixed in V0.1.1

* **Frame generation could not be turned off.** With Intel's XeSS presenter generating, the
  per-frame call enabled generation whenever the frame's inputs were tagged — a change of the
  frame generation row (or `frame_generation = off`) reached the layer but never reached Intel's
  swap chain. It now follows what is asked for (`crates/larp-gpu/src/xefg.rs`, `set_enabled(api, r, on())`).
* **XeSS frame generation never started from this package.** `xefg` loads `libxess_fg.dll` from
  `LARP_XESS_PATH` and refuses without it ("LARP_XESS_PATH unset"), after which frame generation
  falls back to FSR. `start.cmd` / `start-gui.cmd` now set it to `bin\xess`.
* `SETUP.md` states which upscalers and generators this build has (there is **no XeSS upscaler**,
  only an XeSS frame generator), that the frame generator choice counts at the next start, and
  that `LARP_UPSCALER` / `LARP_FRAME_GENERATION` / `LARP_FRAME_GENERATOR` in the environment win
  over `settings.ini` — the old `start.ps1` of the larp-Zer0-AMD package sets them.

## Fixed (ported from VODKA)

- Memory target held `budget/16` + 256 MiB back instead of `budget/32` + 160 MiB — about 640 MB of
  VRAM unused on a 20 GB card.
- Staged buffer views' change log kept 4096 changes where the ended set keeps 262 144, so an older
  copy change was invisible to `met_since` and a stale buffer view counted as fresh.
- The range allocator's free-node head check (`title+0xAD_52DB`, `je` → `jbe`) was not patched at
  all: an index at or above the first reserved head could link a list into a head's own node.
- Save games: a provider or version folder that is a junction/symlink was followed, and older
  versions were deleted *before* the newest manifest was validated. Now no link is followed or
  deleted through, a readable version is established first, and a migration removes only the blobs
  it copied.
- `settings.ini` was written through the fixed name `settings.ini.new` with `fs::write`; now
  `<name>.<pid>.new` with `create_new` + `sync_all`.
- The descriptor reader's spin count and its test disagreed (32 vs 2048); one constant now.

## Added

- `pipeline/samplers.rs`: the title's 27 static samplers are made in a fixed order right after the
  device and their places are part of the blob's name. On native Windows NVIDIA the driver's places
  were otherwise whichever pipeline worker came first, so a cached blob could sample through other
  samplers (blocky shadows, dark skin). AMD, Intel and Wine are unaffected.
- DLSS preset K as the default (`LARP_DLSS_PRESET` still wins, `M` stays reachable).
- `docs/frame-pacing.md`: which parts of the frame pacing are vendor neutral, what is missing on
  NVIDIA (no Reflex equivalent to Anti-Lag 2), and the corrected `LARP_FG_PACE_MADE` statement.

## Changed

- The built-in mod loader loads `.dll`/`.asi` from `%LOCALAPPDATA%\larp\mods` only with
  `LARP_MODS_LOCALAPPDATA=1`; `<larp-root>\mods` and `<exe-dir>\mods` are unchanged.
- PSO resident cap on cards with ≥ 12 GiB VRAM: 20 000 (this fork's tested value), was 8192 in the
  rebased upstream line.

## Frame pacing (unchanged from the measured AMD build)

The pacing path is DXGI only — `FLIP_DISCARD`, 2 buffers, `Present(0, ALLOW_TEARING)`,
`GetFrameStatistics` for refreshes per frame, `LARP_EVEN_PACING` for the cadence,
`LARP_FG_PACE_MADE` for frame generation timing. It has no vendor branch, so it applies to NVIDIA
as written. A Reflex path (equivalently to Anti-Lag 2) is **not** implemented.

## Install and saves

Step-by-step installation, the three directories (`LARP_GAME_DIR` / `LARP_CACHE_DIR` /
`LARP_DATA_DIR`) and how to back up and move your saves between builds: see
[`INSTALL.md`](https://github.com/Gatewayzero/larp-zer0-universal/blob/main/INSTALL.md).
Saves live in `%LOCALAPPDATA%\larp\data\<title_id>\saves\`; `data\` is your progress,
only `cache\` is safe to delete.

## Verified

- `cargo check --workspace` → exit 0
- `cargo build --release -p larp` → exit 0
- `cargo test --workspace` → 376 passed, 0 failed, exit 0
- Rebased on the upstream repository's `main` (`3a0daf2`)

## Not in this build

Warm manifest / preload tiers, `DiskIndex`, `ROOT_CACHE`, heap feed shards, the `setnames` ring,
deferred `thin` lists, the 13 k-line optimizer (`opt.rs`), bounded card wait, dstorage priorities,
XMA workers, libdeflate/libopus/mimalloc; descriptor retire block (`Drop for Kept`, `Shifts`
owning its buffer, `residency::settle`, `neutral_for`, `VIEW_SLACK`); shader correctness set
(`v_cmpx` VCC/EXEC, `plain_ints`, `coherent_views`, unfused `v_mac_f32`); Ray Reconstruction,
Streamline/frame warp, XeSS.

## Licence

GPL-3.0-or-later, same as the upstream project. Contains no game files.
