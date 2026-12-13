# Frame pacing: was gemessen wird, was diese Maschine tut, was hilft

Diese Seite sammelt die Messungen zu Frame-Zeiten, Frame Pacing und Frame
Generation auf diesem Build (RX 7900 XT, 3840×2160 @ 120 Hz, Windows 11) und
die Werkzeuge, mit denen sie entstanden sind. Code-Kommentare im Repo bleiben
englisch; dieses Dokument ist deutsch, weil es Arbeitspapier ist.

## 1. Die Begriffe, an denen alles hängt

| Größe | Was sie sagt | Wie man sie hier bekommt |
|---|---|---|
| **Frametime** (ms/Frame) | wie lange ein Frame dauert | `dt_us` im Frame-Log, `host`-Zeile „ms/frame" |
| **FPS** | Kehrwert der mittleren Frametime — verdeckt Ausreißer | `dt_us`-Mittel |
| **1 % / 0,1 % Low** | Mittel der langsamsten 1 % / 0,1 % der Frames | F9-Panel, `pacing-report.py` |
| **Pacing** | Änderung von einer Frametime zur nächsten | `dt_us`-Differenzen |
| **Display-Change** | wann das Bild **wirklich** am Panel war | `GetFrameStatistics().PresentRefreshCount` |
| **Refreshes pro Frame** | wie viele Panel-Refreshes ein Bild stehen blieb | Differenz von `PresentRefreshCount` |

Der entscheidende Punkt: **FPS und Frametime sagen nichts über Pacing.** Ein
Titel mit 30,0 fps kann flüssig aussehen (jedes Bild genau 4 Refreshes auf
einem 120-Hz-Panel) oder ruckeln (Bilder abwechselnd 3 und 5 Refreshes), ohne
dass sich die Durchschnitts-FPS ändert. Genau das ist hier der Fall.

`PresentRefreshCount` ist die einzige Zahl, die die Anzeige-Seite kennt:
DXGI nennt sie „the running total count of v-blanks at which the last image
from each Present call was displayed". Die Differenz zweier Frames ist damit
die Zahl der Refreshes, die das frühere Bild auf dem Schirm stand.

## 2. Gemessene Fakten dieser Maschine

Alles unten ist mit `target/release/pacing-probe.exe` bzw. aus dem Frame-Log
eines echten Laufs entstanden (Rohdaten in `%LOCALAPPDATA%\hermes\cache\scratch\pacing\`).

| Größe | Messwert |
|---|---|
| Panel-Modus (WMI) | 3840×2160, **120 Hz** |
| Refresh laut DXGI-Samples | **120,00 Hz** = 8,333 ms |
| `DXGI_FEATURE_PRESENT_ALLOW_TEARING` | **true** (Tearing erlaubt) |
| Swap-Chain des Layers | `FLIP_DISCARD`, **2 Buffers**, `Present(0, ALLOW_TEARING)` |

Und die Kernmessung — derselbe Present-Takt, einmal ruhig, einmal mit dem
Jitter des Spiels (±8 ms, gleichverteilt):

| Takt | Refreshes pro Frame | Urteil |
|---|---|---|
| 30,000 fps exakt (sd 0,01 ms) | **97,5 %** genau 4, Rest 3/5 | ein Takt, flüssig |
| 30 fps **±8 ms** | 2:8 %, **3:21 %**, 4:39 %, **5:25 %**, 6:6 % | vier Takte, Ruckeln |
| 60,000 fps exakt | 99,4 % genau 2 | ein Takt |
| 120,000 fps exakt | 98,6 % genau 1 | ein Takt |

Das heißt: **die 8-ms-Streuung allein erzeugt das Ruckeln.** Bei ±8 ms liegt
ein Drittel der Frames auf 3 Refreshes (25 ms) und ein Viertel auf 5 (41,7 ms);
das Auge sieht eine 25/33/42-ms-Kette statt einer 33-ms-Kette.

Was das Spiel liefert (aus `play.log`, rc.4, 4K nativ, RT an):

```
times between presents over 155 frames: shortest 23.3 ms, median 32.6,
95th percentile 39.7, 99th 43.3, longest 53.5; change from one to the next:
median 4.9 ms, 95th percentile 12.0, largest 30.3
...
30.6 fps, 32.7 ms/frame (... 0.5 ms on the GPU ...), 7479 draws/frame;
the card about 95% busy
```

Median 32,6 ms und Änderung von Frame zu Frame median 4,9–9,4 ms (95. Perzentil
12–29,8 ms) — also **genau der Jitter, der oben die vier Takte erzeugt**.
Zusätzlich: die Karte ist zu ~96 % beschäftigt, d. h. es gibt keine Reserve,
jeder Ausreißer fällt sofort über eine Refresh-Grenze.

Zweiter Punkt: der Titel läuft mit `LARP_FRAME_RATE=60` (Raster 16,667 ms),
liefert aber 32,7 ms pro Frame. Jeder Frame ist damit „zu spät"; `frame::wait`
kehrt sofort zurück und ohne `LARP_EVEN_PACING` folgt auf einen 45-ms-Frame
ein 14-ms-Nachholer (siehe die 20,1-ms-Shortest und 71,1-ms-Longest oben).

## 3. Die Werkzeuge

### `pacing-probe` (neu, `apps/pacing-probe`)

Präsentiert absichtlich leere Frames auf einer Flip-Swap-Chain und schreibt
pro Present eine CSV-Zeile. Es zeichnet nichts — es misst nur den Present-Pfad
und die Antwort der Anzeige.

```
target\release\pacing-probe.exe --interval-ms 33.333 --jitter-ms 8 --seconds 8 --out jitter.csv
target\release\pacing-probe.exe --borderless 1 --sync 1 --interval-ms 0 --seconds 4 --out panel.csv
```

Schalter: `--interval-ms` (0 = ungetaktet), `--jitter-ms`, `--seconds`,
`--buffers` (Default 2), `--tearing 0|1`, `--sync 0|1`, `--borderless 0|1`,
`--size 1280x720`, `--out`.

Gemessen wird **gespinnt, nicht geschlafen**: Windows' `sleep` hat 1–15,6 ms
Granularität; damit war der 60-fps-Lauf zunächst nur zu 69 % auf 2 Refreshes.
Nach dem Umbau auf Spin: 99,4 %. (Der erste Vollbild-Lauf war zusätzlich
DPI-virtualisiert — 2560×1440 statt 3840×2160 — weil der Prozess nichts
deklariert hatte; `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`
behebt das. Der Layer macht das an seiner Swap-Chain genauso.)

### `LARP_FRAME_LOG=<datei>` (neu, `crates/larp-gpu/src/pacing.rs`)

Eine CSV-Zeile pro präsentiertem Frame auf dem Pfad des Titels:

```
frame,t_us,dt_us,begin_us,present_us,air,gpu_wait_us,idle_us,present_count,refresh_count,sync_refresh_count
```

* `t_us` — Zeit seit Logbeginn; `dt_us` — Abstand zum vorigen Present
* `begin_us` — vom Frame-Event des Titels (`frame::wait`, Origin-Token) bis zum Present
* `present_us` — Zeit **in** `Present()`
* `air` — noch fliegende Present-Copy-Submissions
* `gpu_wait_us` / `idle_us` — wie lange der Submitting-Thread auf die Karte
  wartete / wie lange die Queues der Karte leer standen (aus `SUBMISSION_US`
  und `CARD_CLOCK_US`)
* `present_count`, `refresh_count`, `sync_refresh_count` — DXGI

Geflusht wird jede Sekunde; ein abgebrochener Lauf lässt seinen Rest stehen.

### `tools/pacing-report.py`

Liest beide Dateien (Spalten per Name) und rechnet: Rate, 1 %/0,1 % Low,
Pacing-Änderung, Refreshes pro Frame mit Urteil, Refresh des Panels, die
Karten-Zeiten des Layers, die langsamsten Frames. `--plot out.png` zeichnet
zusätzlich (braucht `matplotlib`).

## 4. Was tatsächlich hilft (und was nicht)

Nach Wirkung sortiert, jede Zeile mit dem, was sie an *diesen* Messwerten ändert:

1. **FreeSync/VRR einschalten.** Die Probe zeigt: das Panel quantisiert
   fest auf 120 Hz — es folgt den Presents **nicht**. Mit variablem Refresh
   verschwindet die Quantisierung: ein 33-ms-Bild bleibt 33 ms stehen, nicht
   4 Refreshes. Prüfbar mit derselben Probe: „Refreshes pro Frame" muss dann
   gegen 1 gehen, statt 4/3/5 zu streuen. (AMD Adrenalin → Anzeige →
   FreeSync, und Windows 11 → System → Bildschirm → Grafik → „Variable
   Bildwiederholfrequenz".) Der Layer präsentiert bereits randlos mit
   `ALLOW_TEARING`, was die Voraussetzung ist.
2. **Cap auf 30 statt 60.** `frame_rate = 30` (bzw. `LARP_FRAME_RATE=30`).
   Bei 32,7 ms/Frametime ist ein 60-Hz-Raster reine Beschäftigung: der Wait
   läuft immer ins Time-out, das Pacing ist faktisch die GPU-Zeit. Ein
   30-Hz-Raster (33,33 ms = 4 Refreshes) ist die passende Rasterweite.
3. **`LARP_EVEN_PACING=1`.** Verhindert den Nachholer nach einem späten
   Frame (45 ms, dann 14 ms) — genau die 20,1-ms/71,1-ms-Extrema im Log.
   Ohne das kann kein Cap und kein VRR sauber greifen.
4. **Reserve schaffen (GPU-Headroom).** 96 % Kartenlast bei 32,7 ms heißt:
   jeder Ausreißer kostet einen Refresh. Ziel: GPU-Zeit deutlich unter
   33,3 ms — über FSR Quality statt nativ (`scaling_mode=1/1` heißt aktuell
   **kein** Upscaling bei 4K), RT-Reflexionen/Schatten eine Stufe runter.
   Dann wird aus „30 fps mit 8 ms Streuung" ein „33 ms ± 2 ms", und die
   Streuung kreuzt keine Refresh-Grenze mehr.
5. **Tearing bewusst wählen.** `LARP_NO_TEARING=1` schaltet `ALLOW_TEARING`
   ab; Present(0) wird dann vom Treiber an den V-Blank gelegt. Das glättet
   die Anzeige, kostet aber Frames, wenn die GPU knapp ist — nur mit
   Headroom (Punkt 4) sinnvoll.
6. **Frame Generation** ändert am Pacing-Grundproblem nichts, sie
   vervielfacht die *präsentierten* Frames. `LARP_FG_PACE_MADE` taktet sie
   ab Fertigstellung des ersten generierten Bildes statt ab dem Present des
   Titels (`crates/larp-gpu/src/dlssfg.rs:1431`, `:1737`; Standard an,
   `=0` stellt die alte Taktung her). Ohne sie erreicht das generierte Bild
   den Schirm eine GPU-Zeit spät, während das Titelbild seinen Slot behält —
   die Abstände wechseln dann kurz/lang. FSR-FG ist auf dieser Karte der
   einzige Weg (kein DLSS-G), auf NVIDIA läuft derselbe Pfad über
   `dlssfg`.
7. **Anti-Lag 2** (`LARP_ANTILAG2=1`) senkt die Latenz, nicht das Pacing:
   es legt den Frame-Start kurz vor das Abfragen der Eingabe. Bei 30 fps
   bringt es Reaktionszeit, keine Bildruhe.

## 6. Ergebnisse der Messreihen (RX 7900 XT, 4K, 120-Hz-Panel, VRR)

Alle Läufe mit `LARP_FRAME_LOG`; „p95" ist der Median der p95-Werte der 5-s-Fenster,
„< 8,33 ms" der Anteil der Bildabstände, die kürzer als ein Refresh sind (zwei Bilder
im selben Refresh = eins fällt weg).

| Lauf | Cap | FG | VRR | Titel-fps | Bilder/s | Abstand median | p95 | < 8,33 ms | > 25 ms |
|---|---|---|---|---|---|---|---|---|---|
| C | 60 | 2x | aus | 32–39 | 78 | 14,5 ms | 23,0 | **38,6 %** | 2,2 % |
| D | 30 | 2x | aus | 30,0 | 58,5 | 16,87 ms | 19,10 | 0,40 % | 1,02 % |
| H | 30 | 2x | **an** | 30,0 | 59,5 | 16,70 ms | **17,80** | **0,08 %** | **0,14 %** |

D und H sind ein sauberes A/B: gleicher Cap, gleiches FG, gleiche Last (Draws/frame
median 5.373 vs 5.834, p95 8.162 vs 8.075), nur VRR an/aus. VRR bringt −6,8 % auf
p95 und −80 % auf den Anteil „zwei Bilder in einem Refresh".

Der FG-Lauf mit Cap 60 ist der Gegenbeweis zur „FPS-zählen"-Sicht: 78 Bilder/s auf
dem Papier, aber 38,6 % davon ohne eigenen Refresh.

### VRR-Verhalten an diesem Panel (gemessen mit `pacing-probe`)

| präsentiert | Panel-Refresh (DXGI-Samples) | Refreshes pro Bild |
|---|---|---|
| 60,0/s | **60,47 Hz** | **1** (79,6 %) |
| 40,0/s | **80,30 Hz** | **2** (76,4 %) |

VRR folgt also den Presents — bis zur unteren Grenze: bei 40 Bildern/s verdoppelt
das Panel (LFC) und läuft mit 80 Hz. Alles unterhalb der VRR-Grenze (typisch 48 Hz)
wird verdoppelt; fällt die Bilderrate um diese Grenze, schaltet LFC an und aus, was
als Ruckeln sichtbar ist (im F-Lauf mit hohen Einstellungen: Titel p95 49 ms,
Bilderrate ~40/s, Anteil < 8,33 ms 11 %).

**Daraus die Betriebsregel für diesen Build:** Titel-Frame-Zeit unter 33,3 ms halten
(Cap 30, `LARP_FRAME_RATE=30`) und mit FG 2x 60 Bilder/s erzeugen — dann läuft das
Panel ruhig auf 60 Hz und jedes Bild bekommt genau einen Refresh.

## 8. NVIDIA: was hier ohne Änderung gilt und was fehlt

Der Pacing-Pfad ist von sich aus herstellerneutral — er geht ausschließlich über
DXGI und eigene Uhren:

* **Swap-Chain**: `FLIP_DISCARD`, 2 Buffers, `Present(0, ALLOW_TEARING)`
  (`crates/larp-gpu/src/host.rs:13434-13449`, `:14262`). `ALLOW_TEARING` ist
  Voraussetzung für VRR und wird bei NVIDIA genauso abgefragt
  (`CheckFeatureSupport(DXGI_FEATURE_PRESENT_ALLOW_TEARING)`).
* **Frame-Log** (`pacing.rs`) und **`LARP_EVEN_PACING`** (`frame.rs:77-82`,
  `:214`) lesen nur `GetFrameStatistics`, `Instant` und die eigenen Zähler
  `SUBMISSION_US`/`CARD_CLOCK_US` — keine Treiber-API, kein Vendor-Zweig.
* **Frame-Generation-Taktung** (`LARP_FG_PACE_MADE`, `dlssfg.rs:1431`, `:1737`)
  gilt für DLSS-G auf NVIDIA genauso wie für FSR-FG hier.

Was auf NVIDIA **nicht** greift oder fehlt (Stand 13.12.2026):

| Punkt | Verhalten auf NVIDIA |
|---|---|
| `LARP_ANTILAG2=1` (`antilag.rs:184`) | lädt `amdxc64.dll`; ohne sie eine Logzeile „Anti-Lag 2 requested but unavailable". Ein Reflex-Äquivalent (`NvAPI_D3D12_SetSleepMode`/`SetLatencyMarker`) ist **nicht** eingebaut — Latenz ja, Bildruhe nein. |
| FSR-FG-Proxy (`fsrfg.rs`) | AMD-Pfad; auf NVIDIA läuft `dlssfg` (DLSS-G) |
| NIS-Sharpener (`nis/`) | ist NVIDIAs eigener Scalers, läuft dort |
| Ray Reconstruction, Streamline/Frame-Warp, XeSS | fehlen in diesem Baum vollständig (VODKA 0.7.0 hat `rr/` und Streamline) |
| Statische Sampler | seit dem Port von `pipeline/samplers.rs`: auf nativen Windows-NVIDIA werden die 27 Titel-Sampler **vor** allem anderen in fester Reihenfolge angelegt und ihre Plätze Teil des Blob-Namens; AMD/Intel/Wine unverändert |

Praktische Folge: derselbe Build kann auf NVIDIA laufen, aber DLSS-Preset,
FG-Taktung und VRR-Verhalten sind dort **unverifiziert** — auf dieser Maschine
ist nur die RX 7900 XT vorhanden.

## 9. Quellen

* Microsoft, `IDXGISwapChain::GetFrameStatistics` — Bedeutung von
  `PresentCount` / `PresentRefreshCount` / `SyncRefreshCount`, und die
  Einschränkung „not reliable in many multiple monitor scenarios" sowie der
  Hinweis auf `DwmFlush` bei Hardware Flip Queue.
  <https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-getframestatistics>
* Microsoft, *Variable refresh rate displays* — VRR setzt Tearing voraus,
  `DXGI_PRESENT_ALLOW_TEARING` nur mit Sync-Intervall 0, `ResizeBuffers`
  muss dasselbe Flag tragen.
  <https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/variable-refresh-rate-displays>
* Microsoft DirectX Developer Blog, *For best performance, use DXGI flip
  model* — Flip statt Blt, warum randlos = fullscreen ist.
  <https://devblogs.microsoft.com/directx/dxgi-flip-model/>
* Intel PresentMon — `msBetweenPresents` vs. `msBetweenDisplayChange`:
  „a game can submit frames at a steady 16.7 ms rhythm while the display
  receives them unevenly".
  <https://github.com/GameTechDev/PresentMon>
* AMD GPUOpen, *Radeon Anti-Lag 2* — Einfügepunkt vor dem Abfragen der
  Eingabe, optionale Frame-Rate-Begrenzung, Sonderfälle mit FSR-FG.
  <https://gpuopen.com/learn/integrating-amd-radeon-anti-lag-2-sdk-in-your-game/>
