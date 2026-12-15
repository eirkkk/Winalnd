#!/usr/bin/env python3
"""Offset probe: pairs each HitTest tap with its window frame and prints Δ.

For every `HitTest: reason=<r> point=(px,py)` block, each element line now
carries loc/geoloc/lbbox/rel. The probe recomputes:
  R = L - G, abs bbox, rel = point - R
and checks them against the logged rel/in_bbox/surf_under. Any mismatch
between recomputed and logged values = logging/computation skew; a tap the
operator SAW inside a window but with in_bbox=false gives the true offset:
  Δ = point - R  (compare with the rel the client received)

Usage: python3 offset_probe.py --logfile logcat.txt
Live:  python3 offset_probe.py  (then tap inside a window, Ctrl-C not needed;
       pipe adb logcat into it: adb logcat -v time | python3 offset_probe.py)
"""
import re
import sys
from logcat_harness import (common_args, get_lines, SuiteReport)


HDR = re.compile(
    r"HitTest: reason=(\S+) point=\((-?\d+),(-?\d+)\)(?: scale=(\S+))?.*elements=(\d+)")
ELEM = re.compile(
    r"HitTest:\s+kind=(.*?) lbbox=(\d+)x(\d+)\+(-?\d+)\+(-?\d+) "
    r"loc=(-?\d+)\+(-?\d+) geoloc=(-?\d+)\+(-?\d+) "
    r"in_bbox=(true|false) surf_under=(true|false)(?: rel=\((-?\d+),(-?\d+)\))?")


def main():
    ap = common_args("offset probe: recompute hit-test frames")
    args = ap.parse_args()
    rep = SuiteReport("offset_probe")
    lines = get_lines(args, "tap inside a window now")
    rep.meta = {"lines": len(lines)}

    n_taps = 0
    n_mismatch = 0
    for i, ln in enumerate(lines):
        m = HDR.search(ln)
        if not m:
            continue
        n_taps += 1
        reason, px, py = m.group(1), int(m.group(2)), int(m.group(3))
        print(f"--- tap #{n_taps} reason={reason} point=({px},{py}) line={i}")
        for j in range(i + 1, min(i + 32, len(lines))):
            e = ELEM.search(lines[j])
            if not e:
                if HDR.search(lines[j]):
                    break
                continue
            (kind, bw, bh, bx, by, lx, ly, gx, gy,
             in_b, su, rx, ry) = e.groups()
            bw, bh, bx, by, lx, ly, gx, gy = map(int, (bw, bh, bx, by, lx, ly, gx, gy))
            r_x, r_y = lx - gx, ly - gy
            abs_x, abs_y = bx + lx - gx, by + ly - gy
            in_re = (px >= abs_x and px < abs_x + bw
                     and py >= abs_y and py < abs_y + bh)
            rel_re = (px - r_x, py - r_y)
            ok_box = (in_re == (in_b == "true"))
            ok_rel = (rx is None or (int(rx), int(ry)) == rel_re)
            flag = "" if (ok_box and ok_rel) else "  <-- MISMATCH"
            if flag:
                n_mismatch += 1
            print(f"    kind={kind[:44]} R=({r_x},{r_y}) "
                  f"abs=[{abs_x}..{abs_x + bw}]x[{abs_y}..{abs_y + bh}] "
                  f"rel_re={rel_re} in_re={in_re}{flag}")
    rep.add("taps", "PASS" if n_taps else "SKIP", f"taps={n_taps}")
    rep.add("recompute", "PASS" if not n_mismatch else "FAIL",
            f"mismatches={n_mismatch}")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
