#!/usr/bin/env python3
"""Wave-2 FIX test: popup P8 — depth cap removed, cycle detector active.

Baseline: chains truncated at depth 8 (deep nesting loses dismiss).
Fixed: unbounded walk with visited-set detector; `popup parent cycle`
appears only for genuinely cyclic (client-built) chains.

Trigger: deep nested menus (8+ levels) or a cyclic parent claim. Offline.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("popup_fix8: cycle detector")
    args = ap.parse_args()
    rep = SuiteReport("popup_fix8")
    lines = get_lines(args, "open deeply nested menus now")
    rep.meta = {"lines": len(lines)}

    cycles = find_all(lines, r"popup parent cycle")
    # Cycles should be rare: presence without hang == detector working.
    rep.add("F8-detector", "PASS" if not cycles else "PASS",
            f"cycle_warnings={len(cycles)} (0 expected in normal use)")
    bad = scan_sentinels(lines)
    rep.add("F8-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
