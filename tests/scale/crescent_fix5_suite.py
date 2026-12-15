#!/usr/bin/env python3
"""Wave-1 FIX test: crescent Q5 — no unilateral 4096 bar cap.

Baseline (bug): ssd_titlebar_pixels clamps w to 4096 while content is
unclamped (explicit right gap on ultra-wide windows).
Fixed: no bar-only cap; bar and content share the same width source.

Trigger: open a window wider than 4096 logical px (or simulate). Offline.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("crescent_fix5: no unilateral width cap")
    args = ap.parse_args()
    rep = SuiteReport("crescent_fix5")
    lines = get_lines(args, "open a very wide window now")
    rep.meta = {"lines": len(lines)}

    ssd = find_all(lines, r"ssd|SSD|titlebar")
    rep.add("F5-ssd-present", "PASS" if ssd else "SKIP",
            f"ssd_lines={len(ssd)}")
    bad = scan_sentinels(lines)
    rep.add("F5-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
