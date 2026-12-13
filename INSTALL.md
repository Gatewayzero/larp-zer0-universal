# Installing and moving your saves

This build is a translation layer. It contains **no game files, no saves and no
third-party mods** — you point it at your own copy of the title. Everything below
is the same for AMD and NVIDIA; the only differences are the upscaler settings
(see §7).

---

## 1. What you need

| Requirement | Detail |
|---|---|
| Windows | 11 x64 |
| GPU | Direct3D 12 with the features the title asks for. Tested on an RX 7900 XT (RDNA 3); DLSS paths are compiled but **unmeasured** on NVIDIA |
| Your title's files | the executable plus its data, from your own legally obtained copy |
| Free disk | the shader/pipeline cache grows to a few GB on the first runs |

`larp.exe` is a single binary; there is no installer and nothing is written outside
the directories in §3 unless you ask for it.

---

## 2. Lay it out

Any folder works. Two shapes are common:

**A — next to the game (portable)**

```
D:\Games\<Title>\
├── larp.exe                 <- this build
├── <Title>.exe              <- your dump
└── data\ ...                <- the rest of the title's files
```

**B — separate (recommended when you keep several builds)**

```
D:\Larp\v0.1\               <- larp.exe lives here
D:\Games\<Title>\           <- the title's own folder
```

Either way the layer finds the title by the path you give it; nothing has to sit
in a special place.

---

## 3. The three directories

Everything the layer writes goes to one of three places. Each has an environment
variable, and each has a default under `%LOCALAPPDATA%\larp\`:

| Directory | Variable | Default | Holds | Safe to delete? |
|---|---|---|---|---|
| Game | `LARP_GAME_DIR` | – (must be set, or pass the `.exe` path) | the title's own files | no |
| Cache | `LARP_CACHE_DIR` | `%LOCALAPPDATA%\larp\cache` | translated images, shader and pipeline caches, DirectStorage results | **yes** — rebuilt, costs first-run time |
| Data | `LARP_DATA_DIR` | `%LOCALAPPDATA%\larp\data` | **saves**, `settings.ini`, `crashes.log` | **no — this is your progress** |

Inside the data directory the layer keeps one folder per title (named by the
title's build id):

```
%LOCALAPPDATA%\larp\data\<title_id>\
├── settings.ini        <- graphics/controls settings of this layer
├── saves\              <- your game saves
│   └── <container>\v1\, v2\, ...   (the newest complete version wins)
└── crashes.log         <- written only when something went wrong
```

---

## 4. Start it

### Option A — GUI launcher (easiest)

Run `larp-launcher.exe`, point it at your title's executable, set the graphics
options, press **Play**. The launcher writes `settings.ini` and starts `larp.exe`
with the right arguments.

### Option B — command line

```powershell
$env:LARP_GAME_DIR = "D:\Games\<Title>"
.\larp.exe run "D:\Games\<Title>\<Title>.exe" --execute
```

Useful additions:

| Flag / variable | Effect |
|---|---|
| `--console series-x` / `series-s` | which console the title believes it runs on |
| `--stream-budget <MB>` | cap for streamed texture/geometry memory |
| `--card-budget <MB>` | cap for the card's memory use |
| `LARP_FRAME_LOG=<file>` | one CSV line per presented frame (frame pacing, see `docs/frame-pacing.md`) |
| `LARP_FRAME_RATE=30` | present cadence; 30 is the value this build was tuned for |
| `LARP_EVEN_PACING=1` | no catch-up frame after a late one |
| `larp.exe config` | print the directories actually in use |

Without `--execute` the layer binds the title and stops — useful to check that
your dump is recognised before the first real start.

### First start

The first start translates shaders and builds the pipeline cache; it takes
noticeably longer than later starts and writes into the cache directory. Do not
delete the cache between two runs if you want the fast path.

---

## 5. Your saves

### 5.1 Where they are

Saves live **only** in the data directory:

```
%LOCALAPPDATA%\larp\data\<title_id>\saves\
```

(or in `%LARP_DATA_DIR%\<title_id>\saves\` when you set that variable).

Each save is a versioned folder: the layer writes a complete new version and
commits it with a directory rename, so a crash leaves either the old or the new
version — never a mixture. Older complete versions are pruned only after a
readable newer one exists.

### 5.2 Backing them up

Copy the whole `<title_id>` folder somewhere else:

```powershell
Copy-Item -Recurse "$env:LOCALAPPDATA\larp\data\<title_id>" "D:\Backup\larp-<date>"
```

Copy the **whole folder**, not single `v<N>` directories: the newest version is
only usable together with its manifest, and the layer picks the newest complete
one itself.

### 5.3 Moving saves to another build (e.g. from `larp-zer0-amd` or another fork)

Do this **with the game closed**. There are two ways:

**A — reuse the old folder in place (simplest, keeps everything)**

```powershell
# once per session, or set it permanently in the system environment
$env:LARP_DATA_DIR = "C:\path\to\the\old\build\data"
```

The new build then reads the existing `saves\` and `settings.ini` directly. If the
old build kept its data next to its own `larp.exe` (portable layout), that path is
`<old build folder>\data`.

**B — copy the data across**

```powershell
# 1. back up the old data (see 5.2)
# 2. copy the title's folder into the new data directory
Copy-Item -Recurse "C:\old\data\<title_id>" "$env:LOCALAPPDATA\larp\data\<title_id>"
```

The title id is a hash of the executable — it stays the same for the same game
version, so the folder names match. If they do not, the two builds are pointed at
different title executables; then copy the `<title_id>` folder from the build that
did have your saves.

**C — moving to another PC**

Copy the whole `data\` directory (or only `data\<title_id>`) to the same place on
the new machine, or point `LARP_DATA_DIR` at the copied folder.

### 5.4 What not to do

* Do **not** delete `data\` while trying to fix a problem — that is your progress.
  Deleting `cache\` is always safe.
* Do **not** move single files out of `saves\<container>\v<N>\`; a version is a
  unit (manifest plus its blobs).
* Do **not** copy saves while the game is running; a save being written right then
  is an unfinished `.new` folder that the layer discards on the next start.

### 5.5 If a save does not show up

1. Check the folder: `larp.exe config` prints the data directory actually in use
   (an inherited `LARP_DATA_DIR` from another tool is the usual cause).
2. Look for `crashes.log` in `data\<title_id>\` — a parse error there names the
   file the layer refused.
3. Press the title's own "load" menu once after copying: some titles only rescan
   their container list at that point.

---

## 6. Updating the build

Replace `larp.exe` (and the launcher) and keep `data\`. Your saves and settings
survive; the cache may be invalidated by a new build and is rebuilt on the next
start.

---

## 7. NVIDIA notes

* DLSS runs with **preset K** by default (`LARP_DLSS_PRESET=M` switches back).
* Frame generation uses DLSS-G on NVIDIA, FSR-FG on AMD; the pacing switch
  `LARP_FG_PACE_MADE` applies to both.
* There is **no Reflex path** — `LARP_ANTILAG2=1` only works on AMD
  (`amdxc64.dll`); on NVIDIA it logs one line and stays off.
* The static-sampler order fix (blocky shadows, dark skin on repeat starts) is
  active on native Windows NVIDIA and inert on AMD/Intel/Wine.
* The frame pacing rules in `docs/frame-pacing.md` are DXGI-only and apply as
  written.

---

## 8. Troubleshooting

| Symptom | First thing to try |
|---|---|
| "build unknown (<hash>)" | your executable is not a build the layer has offsets for; nothing else will work |
| Long first start, then fine | expected: shader/pipeline translation into the cache |
| Stutter that comes back after a level change | keep the cache; check `LARP_FRAME_LOG` per `docs/frame-pacing.md` |
| A save disappeared after a crash | look for `v<N>.new` leftovers in `saves\<container>\`; the last committed version is still there |
| Nothing starts at all | run without `--execute` to see whether binding succeeds, then check `crashes.log` |

For frame-time diagnosis use `LARP_FRAME_LOG=<file>` and `tools/pacing-report.py`
(read both with `--help`).
