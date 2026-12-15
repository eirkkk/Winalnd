#!/usr/bin/env python3
"""Wave-2 FIX test: H2b — Trackpad-cancel clears primary_touch_id.

Extends pointer_fix2_suite.py to the Trackpad path: after
`touch_cancel trackpad`, later TouchDown must flow (not drop).

Trigger: trackpad touch then system-cancel. Offline: --logfile.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("pointer_fix2b: trackpad cancel clears primary")
    args = ap.parse_args()
    rep = SuiteReport("pointer_fix2b")
    lines = get_lines(args, "trackpad touch then cancel now")
    rep.meta = {"lines": len(lines)}

    cancel = find_all(lines, r"touch_cancel trackpad")
    if not cancel:
        rep.add("F2b-cancel", "SKIP", "no trackpad cancel observed")
    else:
        rep.add("F2b-cancel", "PASS", f"cancels={len(cancel)}")
        last = cancel[-1][0]
        tail = lines[last:]
        import re
        dropped = [l for l in tail if re.search(r"abs.*drop|TouchDown.*reject|primary.*stale", l)]
        downs = [l for l in tail if re.search(r"TouchDown|trackpad.*down", l)]
        if downs and not dropped:
            rep.add("F2b-recovery", "PASS", f"downs_after={len(downs)} dropped=0")
        elif not downs:
            rep.add("F2b-recovery", "SKIP", "no down after cancel to judge")
        else:
            rep.add("F2b-recovery", "FAIL", f"dropped_after_cancel={len(dropped)}")
    bad = scan_sentinels(lines)
    rep.add("F2b-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
