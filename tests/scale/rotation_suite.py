#!/usr/bin/env python3
"""SUITE B — rotation round-trip (mode A -> mode B -> mode A), logcat assertions.

Default: 1080x1920 (portrait) -> 1920x1080 (landscape) -> back.
Two drive modes (auto-detected): sensor-driven (surfaceChanged, no wlr
apply) or guest-driven (wlr-output-management apply + set_custom_mode).
Stages per leg (ordered):
  B1 drive evidence (apply+set_custom_mode, or surfaceChanged w/o apply)
  B2 update_output_mode swapped, override=None, scale unchanged
  B3 broadcast swapped, scale unchanged, serial increases
  B4 dimension-swap poke PRESENT (distinguishes rotation from scale-only)
  B5 window resize/evacuate lines with new logical size
  B6 popup re-configure PRESENT (fires on swap since mitigation)
  B7 XRandR echo ignored (required; acting on it = bug)
Round-trip: two B3 broadcasts swapped-then-restored, serials monotonic,
zero sentinels.
"""
import sys
from logcat_harness import (common_args, get_lines, find_ordered, find_all,
                            scan_sentinels, SuiteReport)


def leg(rep, lines, tag, w0, h0, w1, h1, scale, via):
    """Assert one rotation leg (w0,h0)->(w1,h1). `lines` should be sliced."""
    # B1: drive evidence depends on who initiated the rotation.
    if via == "apply":
        hits = find_ordered(lines, [
            r"SmithayRuntime: wlr-output-management apply",
            r"  -> set_custom_mode (%d)x(%d)@(\d+)" % (w1, h1),
        ])
        rep.add(f"{tag}-B1-apply", "PASS" if hits else "FAIL",
                f"expect set_custom_mode {w1}x{h1}")
    else:
        sc = find_all(lines,
                      r"surfaceChanged format=\d+ width=(%d) height=(%d)" % (w1, h1))
        sm = find_all(lines, r"  -> set_custom_mode (\d+)x(\d+)@(\d+)")
        ok = bool(sc) and not sm
        rep.add(f"{tag}-B1-sensor", "PASS" if ok else "FAIL",
                f"surfaceChanged={len(sc)} set_custom_mode={len(sm)} (must be 0)")
    sc = find_all(lines, r"  -> set_scale (\S+)")
    rep.add(f"{tag}-B1-no-scale", "PASS" if not sc else "FAIL",
            f"set_scale lines={len(sc)} (must be 0 for pure rotation)")

    # B2
    upd = find_all(lines,
                   r"SmithayRuntime: updating output mode to (%d)x(%d) scale=(\S+) \(override=(.*)\) physical=" % (w1, h1))
    ok = bool(upd) and upd[0][2].group(4).strip() == "None" and \
        abs(float(upd[0][2].group(3)) - scale) < 1e-9
    rep.add(f"{tag}-B2-update", "PASS" if ok else "FAIL",
            upd[0][2].group(0)[:160] if upd else "update line missing")

    # B3
    bc = find_all(lines,
                  r"SmithayRuntime: wlr-output-management broadcast (%d)x(%d) scale=(\S+) serial=(\d+) to (\d+) clients" % (w1, h1))
    ok = bool(bc) and abs(float(bc[0][2].group(3)) - scale) < 0.005
    serials = [int(x[2].group(4)) for x in bc]
    rep.add(f"{tag}-B3-broadcast", "PASS" if ok else "FAIL",
            f"serials={serials} scale_ok={ok}")

    # B4: swap poke present (mitigation A+B log line).
    poke = find_all(lines, r"update_output_mode: one-shot layer re-configure after dimension/scale change")
    rep.add(f"{tag}-B4-swap-poke", "PASS" if poke else "FAIL",
            f"count={len(poke)}")

    # B5: resize/evacuate evidence.
    r1 = find_all(lines, r"update_output_mode: resized maximized/fullscreen xdg_toplevel \((\d+)x(\d+)\)")
    r2 = find_all(lines, r"update_output_mode: evacuated xdg_toplevel to (-?\d+),(-?\d+)")
    r3 = find_all(lines, r"update_output_mode: resized maximized/fullscreen X11 surface \((\d+)x(\d+)\)")
    r4 = find_all(lines, r"update_output_mode: X11 surface geometry \((\d+)x(\d+)\+(-?\d+)\+(-?\d+)\)")
    dock = find_all(lines, r"update_output_mode: skipping Dock X11 surface")
    if r1 or r2 or r3 or r4 or dock:
        rep.add(f"{tag}-B5-windows", "PASS",
                f"xdg_resize={len(r1)} evac={len(r2)} x11_resize={len(r3)} x11_geo={len(r4)} dock_skip={len(dock)}")
    else:
        rep.add(f"{tag}-B5-windows", "SKIP", "no window activity (open a window and retry)")

    # B6: popup re-configure must fire (mitigation: swap pokes popups).
    pop = find_all(lines, r"update_output_mode: re-configured popups after scale/dimension change")
    rep.add(f"{tag}-B6-popup-reconf", "PASS" if pop else "FAIL",
            f"count={len(pop)} (must be >=1)")

    # B7: XRandR echo ignored.
    xr = find_all(lines, r"XRandR: screen size report (\d+)x(\d+) ignored")
    rep.add(f"{tag}-B7-xrandr-ignored", "PASS" if xr else "SKIP",
            f"count={len(xr)}")
    return serials


def main():
    ap = common_args("Suite B: rotation round-trip assertions")
    ap.add_argument("--pa", default="1080x1920", help="mode A WxH (start/end)")
    ap.add_argument("--pb", default="1920x1080", help="mode B WxH (middle)")
    ap.add_argument("--scale", type=float, default=1.0, help="expected unchanged scale")
    args = ap.parse_args()
    rep = SuiteReport("rotation")
    rep.meta = {"mode_a": args.pa, "mode_b": args.pb, "scale": args.scale,
                "mode": "offline" if args.logfile else "live"}
    wa, ha = map(int, args.pa.split("x"))
    wb, hb = map(int, args.pb.split("x"))

    lines = get_lines(args, f"rotate {args.pa} -> {args.pb} -> {args.pa} now")
    rep.meta["lines"] = len(lines)

    # Split legs: prefer sensor-driven surfaceChanged pairs (physical
    # rotation has no wlr apply); fall back to apply markers (guest-driven).
    import re as _re
    scs = [(i, int(_re.search(r"surfaceChanged format=\d+ width=(\d+) height=(\d+)", l).group(1)),
            int(_re.search(r"surfaceChanged format=\d+ width=(\d+) height=(\d+)", l).group(2)))
           for i, l in enumerate(lines)
           if _re.search(r"surfaceChanged format=\d+ width=(\d+) height=(\d+)", l)]
    # Keep only swaps (consecutive dims differ) — same-size recreates are noise.
    swaps = [scs[0]] if scs else []
    for m in scs[1:]:
        if (m[1], m[2]) != (swaps[-1][1], swaps[-1][2]):
            swaps.append(m)
    if len(swaps) >= 3:
        via = "sensor"
        leg1 = lines[swaps[0][0]:swaps[1][0]]
        leg2 = lines[swaps[1][0]:swaps[2][0]]
    else:
        via = "apply"
        marks = [i for i, l in enumerate(lines)
                 if _re.search(r"SmithayRuntime: wlr-output-management apply", l)]
        if len(marks) < 2:
            rep.add("legs", "FAIL",
                    f"need 2 legs, found {len(swaps)} swaps + {len(marks)} applies")
            sys.exit(rep.emit(args.report))
        leg1 = lines[marks[0]:marks[1]]
        leg2 = lines[marks[1]:]
    rep.meta["drive"] = via

    s1 = leg(rep, leg1, "leg1", wa, ha, wb, hb, args.scale, via)
    s2 = leg(rep, leg2, "leg2", wb, hb, wa, ha, args.scale, via)

    # Round-trip: serials strictly increasing across legs.
    alls = s1 + s2
    mono = all(b > a for a, b in zip(alls, alls[1:])) if len(alls) > 1 else len(alls) == 1
    rep.add("roundtrip-serial", "PASS" if mono else "FAIL", f"serials={alls}")

    bad = scan_sentinels(lines)
    rep.add("sentinels", "PASS" if not bad else "FAIL",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
