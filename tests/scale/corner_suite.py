#!/usr/bin/env python3
"""corner_suite: verify the resize-cursor flip position at a window corner.

Operator procedure (Trackpad mode, STATIC window — no resize mid-sweep!):
  1. Converge the cursor near the target corner with short slow swipes;
     verify each step via `CursorDiag pos=` (taps probe the CURSOR, never
     the finger — see logcat_harness docs; measured gain ~0.88 @1.0).
  2. Sweep SLOWLY (~50px/s) across the visual corner outward, pause ~1s,
     sweep back inward at the same speed.
  3. Optional second round faster (~300px/s) to quantify lag slope.

Analysis (offline --logfile recommended; live works too):
  - frame-agreement: latest space[] (buf,loc[,draw]) + latest HitTest
    detail (lbbox,loc,geoloc) for the same surface must agree on one
    rect within 1px (Endpoint-S premise). SKIP when space[] absent.
  - sweep-coverage: CursorDiag trail must span the expected corner +-40px
    on the approach axis, else remaining stages SKIP (bad sweep).
  - flip-offset: CursorFlip events (emitted on every cursor identity
    transition) vs the expected corner. PASS when every flip lands
    within --tolerance px (Euclidean); FAIL reports signed per-axis
    deltas (dx>0/dy>0 past the corner = outside/late).
  - no-grab-contamination: any ARM lines inside the sweep window mark
    the sweep FLAKY (a grab, not a hover, drove the cursor image).
"""
import re
import sys
from logcat_harness import (common_args, get_lines, SuiteReport, find_all)

HIT_HDR = re.compile(
    r"HitTest: reason=(\S+) point=\((-?\d+),(-?\d+)\).*elements=(\d+)")
HIT_ELEM = re.compile(
    r"HitTest:\s+kind=(.*?) lbbox=(\d+)x(\d+)\+(-?\d+)\+(-?\d+) "
    r"loc=(-?\d+)\+(-?\d+) geoloc=(-?\d+)\+(-?\d+) "
    r"in_bbox=(true|false) surf_under=(true|false)")
SPACE = re.compile(
    r"space\[(\d+)\]: buf=(\d+)x(\d+).*?loc=(-?\d+),(-?\d+)"
    r"(?: draw=(-?\d+),(-?\d+))?")
SPACE_DRAW = re.compile(r"space\[(\d+)\]: .*draw=")
DIAG = re.compile(
    r"CursorDiag: status=(\w+) pos=\((-?\d+),(-?\d+)\) mode=(\w+)")
FLIP = re.compile(
    r"CursorFlip: (.+?) -> (.+?) at \((-?\d+),(-?\d+)\) mode=(\w+)")
ARM = re.compile(r"ARM (ptr|tch) rel=")


def last_hit_frame(lines):
    """(abs_x, abs_y, bw, bh, scale) of the newest HitTest element block."""
    hdr = None
    for i in range(len(lines) - 1, -1, -1):
        m = HIT_HDR.search(lines[i])
        if m:
            hdr = (i, m)
            break
    if not hdr:
        return None
    i, m = hdr
    scale = 1.0
    try:
        sm = re.search(r"scale=(\d+\.?\d*)", lines[i])
        if sm:
            scale = float(sm.group(1))
    except ValueError:
        pass
    for j in range(i + 1, min(i + 40, len(lines))):
        e = HIT_ELEM.search(lines[j])
        if e:
            g = list(e.groups())
            kind, bw, bh, bx, by, lx, ly, gx, gy = (
                g[0], int(g[1]), int(g[2]), int(g[3]), int(g[4]),
                int(g[5]), int(g[6]), int(g[7]), int(g[8]))
            return (bx + lx - gx, by + ly - gy, bw, bh, scale, kind.strip())
        if HIT_HDR.search(lines[j]):
            break
    return None


def last_space_rect(lines):
    """(drawn_x, drawn_y, drawn_w, drawn_h, has_draw) of newest space[] line."""
    for i in range(len(lines) - 1, -1, -1):
        m = SPACE.search(lines[i])
        if m:
            idx, bw, bh, lx, ly = (int(m.group(1)), int(m.group(2)),
                                   int(m.group(3)), int(m.group(4)),
                                   int(m.group(5)))
            if m.group(6) is not None:
                return (int(m.group(6)), int(m.group(7)), bw, bh, True)
            return (lx, ly, bw, bh, False)
    return None


def corner_of(rect, which):
    x, y, w, h = rect
    return {"tl": (x, y), "tr": (x + w, y),
            "bl": (x, y + h), "br": (x + w, y + h)}[which]


def main():
    ap = common_args("corner flip-position verification")
    ap.add_argument("--corner", default="tr", choices=["tl", "tr", "bl", "br"],
                    help="which window corner was swept (default tr)")
    ap.add_argument("--tolerance", type=float, default=8.0,
                    help="PASS radius in logical px around the corner")
    args = ap.parse_args()
    rep = SuiteReport("corner_suite")
    lines = get_lines(args, "hover the target corner SLOWLY outward, pause, sweep back")
    rep.meta = {"lines": len(lines), "corner": args.corner,
                "tolerance": args.tolerance}

    # --- stage 1: frame agreement (drawn == hit) ---
    hit = last_hit_frame(lines)
    spc = last_space_rect(lines)
    if hit is None:
        rep.add("frame-agreement", "SKIP", "no HitTest element block found")
        corner, scale = None, 1.0
    elif spc is None:
        rep.add("frame-agreement", "SKIP", "no space[] line found")
        corner, scale = corner_of(hit[:4], args.corner), hit[4]
    else:
        (ax, ay, bw, bh, hscale, kind) = hit
        (dx, dy, sw, sh, has_draw) = spc
        gap = (abs(ax - dx), abs(ay - dy), abs(bw - sw), abs(bh - sh))
        if not has_draw:
            rep.add("frame-agreement", "SKIP",
                    f"old build (no draw= fields); hit=({ax},{ay}) {bw}x{bh}")
        elif max(gap) <= 1:
            rep.add("frame-agreement", "PASS",
                    f"drawn==hit [({ax},{ay}) {bw}x{bh}] {kind}")
        else:
            rep.add("frame-agreement", "FAIL",
                    f"draw-hit gap dpos=({gap[0]},{gap[1]}) dsize=({gap[2]},{gap[3]}) "
                    f"hit=({ax},{ay}) {bw}x{bh} drawn=({dx},{dy}) {sw}x{sh}")
        corner, scale = corner_of((ax, ay, bw, bh), args.corner), hscale

    # --- collect trail + flips + arms ---
    trail = [(ts, int(x), int(y), st)
             for _, ts, m in find_all(lines, DIAG)
             for (st, x, y) in [(m.group(1), m.group(2), m.group(3))]
             if ts is not None]
    flips = [(ts, a, b, int(x), int(y))
             for _, ts, m in find_all(lines, FLIP)
             for (a, b, x, y) in [(m.group(1), m.group(2), m.group(3), m.group(4))]
             if ts is not None]
    arms = find_all(lines, ARM)

    # --- stage 2: sweep coverage (gates the flip verdict below) ---
    covered = False
    if corner is None or not trail:
        rep.add("sweep-coverage", "SKIP", "no corner reference or no CursorDiag trail")
    else:
        cx, cy = corner
        near = [(x, y) for _, x, y in
                [(t, x, y) for (t, x, y, s) in trail]
                if abs(x - cx) <= 40 and abs(y - cy) <= 40]
        if len(near) < 3:
            rep.add("sweep-coverage", "SKIP",
                    f"trail never came within 40px of corner ({cx},{cy}) — "
                    f"no clean sweep there; flip verdict would be meaningless")
        else:
            covered = True
            xs = [x for x, y in near]
            rep.add("sweep-coverage", "PASS",
                    f"{len(near)} trail pts near corner ({cx},{cy}), "
                    f"x-span [{min(xs)},{max(xs)}]")

    # --- stage 3: flip offset (startup paint excluded: a leading
    # none->X transition is first-paint, not a hover flip) ---
    if corner is None:
        rep.add("flip-offset", "SKIP", "no corner reference")
    elif not covered:
        rep.add("flip-offset", "SKIP",
                "no clean sweep near the reference corner — run the "
                "hover-only protocol (static window, slow cross, no taps) "
                "for a real flip verdict")
    else:
        hover_flips = [f for f in flips if f[1] != "none"]
        skipped = len(flips) - len(hover_flips)
        note = f" (+{skipped} startup paint skipped)" if skipped else ""
        if not hover_flips:
            rep.add("flip-offset", "SKIP",
                    "no CursorFlip lines (cursor image never changed during capture; "
                    "needs the CursorFlip build + a real hover sweep)")
        else:
            cx, cy = corner
            worst, detail = 0.0, []
            for ts, a, b, x, y in hover_flips:
                import math
                d = math.hypot(x - cx, y - cy)
                worst = max(worst, d)
                detail.append(f"{a}->{b}@({x},{y}) d={d:.0f}")
            if worst <= args.tolerance:
                rep.add("flip-offset", "PASS",
                        f"all {len(hover_flips)} flips within {args.tolerance}px "
                        f"(worst {worst:.0f}){note}: " + "; ".join(detail[:6]))
            else:
                rep.add("flip-offset", "FAIL",
                        f"worst flip {worst:.0f}px from corner ({cx},{cy}) "
                        f"(tol {args.tolerance}){note}: " + "; ".join(detail[:6]))

    # --- stage 4: grab contamination ---
    if arms:
        rep.add("no-grab-contamination", "FLAKY",
                f"{len(arms)} ARM lines during capture — a grab (not hover) "
                f"may have driven the cursor image")
    else:
        rep.add("no-grab-contamination", "PASS", "no ARM lines in capture")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
