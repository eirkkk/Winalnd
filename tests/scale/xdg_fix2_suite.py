#!/usr/bin/env python3
"""Wave-2 FIX test: xdg #2 — map deferred until first sized commit.

Baseline (bug): floating toplevel mapped at (0,reserved_top) with zero size
before its first commit (flash of empty frame).
Fixed: no space mapping until initial_placement_step places it;
req_max/req_full still map immediately (real size known).

Trigger: open a floating client. Offline: --logfile.
"""
import sys
from logcat_harness import (common_args, get_lines, find_ordered, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("xdg_fix2: deferred map")
    args = ap.parse_args()
    rep = SuiteReport("xdg_fix2")
    lines = get_lines(args, "open a floating window now")
    rep.meta = {"lines": len(lines)}

    placed = find_all(lines, r"floating window placed (\d+)x(\d+) at (\d+),(\d+)")
    if placed:
        rep.add("F2-placed", "PASS",
                f"placed={len(placed)} last={placed[-1][2].group(0)[:80]}")
    else:
        rep.add("F2-placed", "SKIP", "no floating placement observed")
    timeouts = find_all(lines, r"initial placement timeout -> maximized")
    rep.add("F2-no-timeout", "PASS" if not timeouts else "FAIL",
            f"timeouts={len(timeouts)} (must be 0 for healthy clients)")
    bad = scan_sentinels(lines)
    rep.add("F2-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
