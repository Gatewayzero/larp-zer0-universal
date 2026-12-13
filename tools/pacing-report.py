#!/usr/bin/env python3
"""pacing-report.py -- read a frame log (larp's `LARP_FRAME_LOG` or
`pacing-probe --out`) and say how the frames reached the display.

The columns are read by name, so the probe's shorter file and the layer's
longer one both work:

    frame,t_us,dt_us,begin_us,present_us,air,gpu_wait_us,idle_us,present_count,refresh_count,sync_refresh_count

What it answers:

  * how fast (mean, median, 1 % and 0.1 % lows) -- the frame rate;
  * how evenly (frame-to-frame change of the interval) -- the pacing;
  * at which refresh each frame was shown, and how long it stayed there
    (differences of `refresh_count`, the v-blank DXGI names for it): frames
    held 3, 4 and 5 refreshes in turn are judder even at a steady average;
  * the display's refresh, from `sync_refresh_count` and the clock.

Usage:
    python tools/pacing-report.py frames.csv [--plot pacing.png] [--top 10]
"""

import csv
import statistics
import sys
from collections import Counter

# The probe writes `sync_us`; the layer's log has `t_us` only.
TIME_KEY = ("sync_us", "t_us")


def load(path):
    with open(path, newline="", encoding="utf-8", errors="replace") as f:
        rows = list(csv.DictReader(f))
    if not rows:
        raise SystemExit(f"{path}: no rows")
    # The first presents have no statistics yet (all zero): drop them.
    keep = []
    for r in rows:
        if r.get("refresh_count") in (None, "", "0") and r.get("present_count") in (None, "", "0"):
            continue
        keep.append(r)
    return keep or rows


def number(row, key, default=0.0):
    try:
        return float(row[key])
    except (KeyError, TypeError, ValueError):
        return default


def share_of_lows(values, share):
    """The mean of the slowest `share` of the frames (1 % low, 0.1 % low)."""
    if not values:
        return 0.0
    ordered = sorted(values, reverse=True)
    k = max(1, int(round(len(ordered) * share)))
    return statistics.fmean(ordered[:k])


def main(argv):
    if len(argv) < 2:
        raise SystemExit(__doc__)
    path = argv[1]
    plot = None
    top = 5
    for i, a in enumerate(argv):
        if a == "--plot" and i + 1 < len(argv):
            plot = argv[i + 1]
        if a == "--top" and i + 1 < len(argv):
            top = int(argv[i + 1])

    rows = load(path)
    time_key = next((k for k in TIME_KEY if rows[0].get(k) not in (None, "")), "t_us")

    # Intervals between presents, skipping the first row (no predecessor).
    dt = [number(r, "dt_us") for r in rows[1:] if number(r, "dt_us") > 0]
    if not dt:
        raise SystemExit(f"{path}: no present intervals")
    span_us = number(rows[-1], time_key) - number(rows[0], time_key)
    fps = 1e6 / statistics.fmean(dt)

    print(f"== {path}")
    print(f"   {len(rows)} frames over {span_us / 1e6:.1f} s")
    print()
    print("-- rate")
    print(f"   mean      {fps:7.2f} fps   ({statistics.fmean(dt) / 1e3:6.2f} ms a frame)")
    print(f"   median    {1e6 / statistics.median(dt):7.2f} fps   ({statistics.median(dt) / 1e3:6.2f} ms)")
    one = share_of_lows(dt, 0.01)
    tenth = share_of_lows(dt, 0.001)
    print(f"   1% low    {1e6 / one:7.2f} fps   ({one / 1e3:6.2f} ms)")
    print(f"   0.1% low  {1e6 / tenth:7.2f} fps   ({tenth / 1e3:6.2f} ms)")
    print(f"   shortest  {min(dt) / 1e3:6.2f} ms   longest {max(dt) / 1e3:6.2f} ms   sd {statistics.pstdev(dt) / 1e3:5.2f} ms")

    # Pacing: the change from one interval to the next. This is what motion
    # on screen shows; the average hides it.
    steps = [abs(a - b) for a, b in zip(dt, dt[1:])]
    steps.sort()
    at = lambda s: steps[min(len(steps) - 1, int(round((len(steps) - 1) * s)))]
    print()
    print("-- pacing (change from one frame interval to the next)")
    print(f"   median {at(0.5) / 1e3:6.2f} ms   95th {at(0.95) / 1e3:6.2f} ms   largest {at(1.0) / 1e3:6.2f} ms")
    steady = sum(1 for s in steps if s <= 1000)
    print(f"   frames whose interval moved by <= 1 ms: {100 * steady / len(steps):5.1f} %")

    # The display's side: refreshes each frame stayed on screen.
    refreshes = []
    for a, b in zip(rows, rows[1:]):
        delta = int(number(b, "refresh_count")) - int(number(a, "refresh_count"))
        if 0 < delta < 240:
            refreshes.append(delta)
    print()
    if refreshes:
        counts = Counter(refreshes)
        mode, hits = counts.most_common(1)[0]
        print("-- display (refreshes each frame stayed on screen)")
        print("   " + "  ".join(f"{r}:{100 * c / len(refreshes):.1f}%" for r, c in sorted(counts.items())))
        print(f"   most frames on {mode} refreshes: {100 * hits / len(refreshes):.1f} %")
        stable = 100 * hits / len(refreshes)
        if stable >= 99.0:
            print("   verdict: one cadence -- the display's refreshes divide the frame rate evenly")
        elif stable >= 95.0:
            print("   verdict: nearly one cadence -- occasional frames slip a refresh (light judder)")
        else:
            print("   verdict: several cadences -- the frame rate is not an integer multiple of the refresh, or it jitters across one")
    else:
        print("-- display: no refresh_count in this file")

    # The refresh itself, from the scheduler's samples.
    rates = []
    for a, b in zip(rows, rows[1:]):
        ds = int(number(b, "sync_refresh_count")) - int(number(a, "sync_refresh_count"))
        if time_key == "sync_us":
            dtu = number(b, "sync_us") - number(a, "sync_us")
        else:
            dtu = number(b, "t_us") - number(a, "t_us")
        if 0 < ds < 240 and dtu > 0:
            rates.append(ds * 1e6 / dtu)
    if rates:
        rates.sort()
        print(f"   display: {rates[len(rates) // 2]:.2f} Hz ({1e3 / rates[len(rates) // 2]:.3f} ms a refresh)")

    # What the layer itself measured, when its log has those columns.
    if rows[0].get("gpu_wait_us") not in (None, ""):
        waits = [number(r, "gpu_wait_us") for r in rows[1:]]
        idles = [number(r, "idle_us") for r in rows[1:]]
        waits.sort()
        idles.sort()
        print()
        print("-- the card, as the layer counted it")
        print(f"   submitting thread waited for the card: median {waits[len(waits) // 2] / 1e3:.2f} ms, 95th {waits[int(len(waits) * 0.95)] / 1e3:.2f} ms")
        print(f"   the card's queues idle:                median {idles[len(idles) // 2] / 1e3:.2f} ms, 95th {idles[int(len(idles) * 0.95)] / 1e3:.2f} ms")
        if rows[0].get("begin_us") not in (None, ""):
            begins = sorted(number(r, "begin_us") for r in rows[1:])
            print(f"   title frame begin -> present:           median {begins[len(begins) // 2] / 1e3:.2f} ms, 95th {begins[int(len(begins) * 0.95)] / 1e3:.2f} ms")

    print()
    print(f"-- the {top} longest frames")
    ranked = sorted(enumerate(rows[1:], start=1), key=lambda p: number(p[1], "dt_us"), reverse=True)[:top]
    for i, r in ranked:
        before = rows[i - 1]
        stayed = int(number(r, "refresh_count")) - int(number(before, "refresh_count"))
        print(f"   frame {i:6d}  {number(r, 'dt_us') / 1e3:7.2f} ms   shown for {stayed} refreshes")

    if plot:
        try:
            import matplotlib

            matplotlib.use("Agg")
            import matplotlib.pyplot as plt
        except Exception as e:  # noqa: BLE001 - the report is the point, the plot a bonus
            print(f"\n(no plot: {e})")
        else:
            frames = list(range(1, len(dt) + 1))
            fig, (a1, a2) = plt.subplots(2, 1, figsize=(12, 7), sharex=True)
            a1.plot(frames, [d / 1e3 for d in dt], lw=0.7)
            a1.axhline(statistics.median(dt) / 1e3, color="tab:orange", lw=1, ls="--", label="median")
            a1.set_ylabel("ms between presents")
            a1.legend()
            a1.set_title("frame intervals")
            if refreshes:
                a2.step(frames[: len(refreshes)], refreshes, lw=0.7, where="post")
                a2.set_ylabel("refreshes on screen")
                a2.set_yticks(sorted(set(refreshes)))
            a2.set_xlabel("frame")
            fig.tight_layout()
            fig.savefig(plot, dpi=110)
            print(f"\nplot: {plot}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
