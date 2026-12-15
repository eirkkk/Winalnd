#!/usr/bin/env python3
"""Wave-1 FIX test: pointer H10 — identical motion deduped.

Baseline (bug): every absolute-pointer event emits motion+frame even with
unchanged coordinates (wl_pointer.motion noise, hover redraws).
Fixed: `abs_mouse_move_dedup` appears for repeats; no client motion storm.

Trigger: hold pointer still (duplicate events) or jitter-free hover.
Offline: --logfile.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("pointer_fix10: motion dedup")
    args = ap.parse_args()
    rep = SuiteReport("pointer_fix10")
    lines = get_lines(args, "hold the pointer still now")
    rep.meta = {"lines": len(lines)}

    moves = find_all(lines, r"abs_mouse_move id=")
    dedup = find_all(lines, r"abs_mouse_move_dedup id=")
    if not moves and not dedup:
        rep.add("F10-traffic", "SKIP", "no abs motion observed")
    else:
        rep.add("F10-traffic", "PASS" if dedup else "FAIL",
                f"moves={len(moves)} deduped={len(dedup)}")
    bad = scan_sentinels(lines)
    rep.add("F10-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
