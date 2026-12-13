# Start it in three steps

1. **Unpack** the ZIP with *Extract all* (do not start it from the ZIP preview — the
   scripts and `bin\` must be real files).
2. **`configure.cmd`** — asks once for the **full path of the title's executable**
   (the `.exe` inside your own copy of the game; in Explorer: hold Shift,
   right-click the file, *Copy as path*, paste) and writes it to `game-exe.txt`.
   Non-interactive: `configure.cmd -Exe "D:\Games\<Title>\<title>.exe"`.
3. **`start.cmd`** — starts the game. Or **`start-gui.cmd`** for the launcher window.

| Command | What it does |
|---|---|
| `start.cmd` | start the game |
| `start.cmd -Check` | bind the title only, do not start (dry run — use this first) |
| `start.cmd -Measure` | start with a frame log in `logsrames.csv` (read it with `tools\pacing-report.py`) |
| `start.cmd -PrintEnv` | print the resolved paths and start nothing |

The package is portable: `cache\` (rebuilt at will) and `data\` (**your saves**)
are created inside this folder. Anything you have already set in your environment
(`LARP_GAME_DIR`, `LARP_CACHE_DIR`, `LARP_DATA_DIR`, …) wins over the defaults here.

The first start translates shaders and builds the pipeline cache — it takes
noticeably longer than later starts.

Saves: `data\<title_id>\saves\`. Copying that folder (or pointing
`LARP_DATA_DIR` at another build's `data`) moves your progress — see
[`README.md`](README.md#savegames-where-they-are-and-moving-them-between-builds)
and [`INSTALL.md`](INSTALL.md) for the details, backups and troubleshooting.

## If something does not load

* **DLSS stays off on NVIDIA:** the layer looks for NVIDIA's NGX core
  (`_nvngx.dll`) in `bin\dlss` first, then in the driver's own folder. If your
  driver keeps none, copy `_nvngx.dll` from the NVIDIA DLSS package into
  `bin\dlss` (only that file is missing here — `nvngx_dlss.dll` and
  `nvngx_dlssg.dll` are already in the package).
* **`larp.exe` does not start at all:** the VC++ runtime it imports
  (`msvcp140.dll`, `vcruntime140*.dll`) ships in `bin\`, so a missing
  redistributable is not the cause; unpack the ZIP with *Extract all*.
* **Paths in use:** `start.cmd -PrintEnv` (and `bin\larp.exe config`).
