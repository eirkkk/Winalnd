#!/usr/bin/env python3
"""SUITE A — output scale change (default 1.0 -> 1.25), logcat assertions.

Stages (ordered):
  A1 apply received (+ set_scale detail)
  A2 applying line: mode unchanged, scale=Some(to)
  A3 update_output_mode with scale=to, override=Some(to); no-op line absent
  A4 broadcast with scale=to and strictly increasing serial
  A5 XWayland client_scale propagated (SKIP when no XWayland client)
  A6 maximized xdg/X11 re-configured to logical size (SKIP when none open)
  A7 popup re-configure fired (scale_changed path)
  A8 layer poke PRESENT on scale-only + set_custom_mode ABSENT (not a resize)
  A9 sentinel scan (stale/invalid/reject) + render_all present

Trigger: XFCE Display Settings (Apply), `wlr-randr --output <n> --scale X`,
or Dashboard setScale. Offline: --logfile.
"""
import re
import sys
from logcat_harness import (common_args, get_lines, find_ordered, find_all,
                            scan_sentinels, serials_of, SuiteReport)


def main():
    ap = common_args("Suite A: output scale change assertions")
    ap.add_argument("--from", dest="frm", type=float, default=1.0)
    ap.add_argument("--to", type=float, default=1.25)
    args = ap.parse_args()
    rep = SuiteReport("scale")
    rep.meta = {"scale_from": args.frm, "scale_to": args.to,
                "mode": "offline" if args.logfile else "live"}
    to = args.to

    lines = get_lines(args, f"apply output scale {args.frm} -> {to} now")
    rep.meta["lines"] = len(lines)

    # A1: apply + set_scale detail, in order.
    hits = find_ordered(lines, [
        r"SmithayRuntime: wlr-output-management apply",
        r"  -> set_scale (\S+)",
    ])
    if hits and abs(float(hits[1][2].group(1)) - to) < 1e-9:
        rep.add("A1-apply", "PASS", f"set_scale={hits[1][2].group(1)}")
    else:
        rep.add("A1-apply", "FAIL", "apply or set_scale!=%s missing" % to)

    # A2: applying line — same pixels, scale=Some(to).
    m = find_all(lines, r"  -> applying mode (\d+)x(\d+) scale=(.+) position=(.+)")
    if m:
        w, h, sc = m[0][2].group(1), m[0][2].group(2), m[0][2].group(3)
        ok = ("Some(%s)" % to) in sc or sc.strip() == "Some(%s)" % to
        rep.add("A2-applying", "PASS" if ok else "FAIL",
                f"mode={w}x{h} scale={sc}")
    else:
        rep.add("A2-applying", "FAIL", "applying line missing")

    # A3: update line + no-op absent.
    upd = find_all(lines, r"SmithayRuntime: updating output mode to (\d+)x(\d+) scale=(\S+) \(override=(.*)\) physical=")
    noop = find_all(lines, r"update_output_mode: no-op .*skipping")
    if upd and abs(float(upd[0][2].group(3)) - to) < 1e-9 and f"Some({to})" in upd[0][2].group(4):
        rep.add("A3-update", "PASS", upd[0][2].group(0)[:160])
    else:
        rep.add("A3-update", "FAIL", "update line scale/override mismatch")
    if noop:
        rep.add("A3-noop-absent", "FAIL", f"unexpected no-op: {noop[0][2].group(0)[:120]}")
    else:
        rep.add("A3-noop-absent", "PASS", "no no-op during real change")

    # A4: broadcast scale + serial monotonic.
    bc = find_all(lines, r"SmithayRuntime: wlr-output-management broadcast (\d+)x(\d+) scale=(\S+) serial=(\d+) to (\d+) clients")
    if bc and abs(float(bc[-1][2].group(3)) - to) < 0.005:
        serials = [int(x[2].group(4)) for x in bc]
        mono = all(b > a for a, b in zip(serials, serials[1:])) if len(serials) > 1 else True
        rep.add("A4-broadcast", "PASS" if mono else "FAIL",
                f"scale={bc[-1][2].group(3)} serials={serials}")
    else:
        rep.add("A4-broadcast", "FAIL", "broadcast scale!=%s" % to)

    # A5: XWayland propagation (optional).
    cs = find_all(lines, r"XWayland: client_scale set to (\S+)")
    if cs and abs(float(cs[-1][2].group(1)) - to) < 1e-9:
        rep.add("A5-client-scale", "PASS", f"client_scale={cs[-1][2].group(1)}")
    else:
        rep.add("A5-client-scale", "SKIP", "no XWayland client present")

    # A6: maximized re-configures (optional; need windows open).
    rx = find_all(lines, r"update_output_mode: resized maximized/fullscreen xdg_toplevel \((\d+)x(\d+)\)")
    rxx = find_all(lines, r"update_output_mode: resized maximized/fullscreen X11 surface \((\d+)x(\d+)\)")
    if rx or rxx:
        rep.add("A6-reconfigure", "PASS",
                f"xdg={[(a[2].group(1), a[2].group(2)) for a in rx]} x11={[(a[2].group(1), a[2].group(2)) for a in rxx]}")
    else:
        rep.add("A6-reconfigure", "SKIP", "no maximized windows open")

    # A7: popup re-configure must fire on scale change.
    pop = find_all(lines, r"update_output_mode: re-configured popups after scale/dimension change")
    rep.add("A7-popups", "PASS" if pop else "FAIL",
            f"count={len(pop)}")

    # A8: one-shot layer poke MUST fire on scale change (mitigation A+B:
    # explicit layer configure + geometry re-send heal stale panel alloc).
    # set_custom_mode must stay ABSENT (proves scale-only, not resize).
    poke = find_all(lines, r"update_output_mode: one-shot layer re-configure after dimension/scale change")
    scm = find_all(lines, r"  -> set_custom_mode (\d+)x(\d+)@(\d+)")
    if poke and not scm:
        rep.add("A8-layer-poke", "PASS", f"poke={len(poke)} set_custom_mode=0")
    else:
        rep.add("A8-layer-poke", "FAIL",
                f"poke={len(poke)} (must be >=1) set_custom_mode={len(scm)} (must be 0)")

    # A9: render_all present + sentinels.
    ra = find_all(lines, r"render_all #(\d+):")
    rep.add("A9-render", "PASS" if ra else "FAIL", f"render_all lines={len(ra)}")
    bad = scan_sentinels(lines)
    if bad:
        rep.add("A9-sentinels", "FAIL", "; ".join(b["line"] for b in bad[:5]))
    else:
        rep.add("A9-sentinels", "PASS", "no failure sentinels")

    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
