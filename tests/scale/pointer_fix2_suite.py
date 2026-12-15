#!/usr/bin/env python3
"""Wave-1 FIX test: pointer H2 — TouchCancel clears primary_touch_id.

Baseline (bug): after TouchCancel, stale primary_touch_id drops every later
pointer_down (input frozen until restart).
Fixed: `touch_cancel touch` clears primary + swallow sets; later TouchDown
flows normally.

Trigger: touch-cancel gesture (e.g. system gesture steals the touch).
Offline: --logfile.
"""
import sys
from logcat_harness import (common_args, get_lines, find_ordered, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("pointer_fix2: TouchCancel clears primary")
    args = ap.parse_args()
    rep = SuiteReport("pointer_fix2")
    lines = get_lines(args, "perform a touch then cancel it now")
    rep.meta = {"lines": len(lines)}

    cancel = find_all(lines, r"touch_cancel touch")
    if not cancel:
        rep.add("F2-cancel", "SKIP", "no TouchCancel observed")
    else:
        rep.add("F2-cancel", "PASS", f"cancels={len(cancel)}")
        # After the last cancel, a later down must NOT be dropped.
        last = cancel[-1][0]
        tail = lines[last:]
        import re
        dropped = [l for l in tail if re.search(r"abs.*drop|TouchDown.*reject|primary.*stale", l)]
        downs = [l for l in tail if re.search(r"TouchDown|abs.*down|touch.*down", l)]
        if downs and not dropped:
            rep.add("F2-recovery", "PASS", f"downs_after={len(downs)} dropped=0")
        elif not downs:
            rep.add("F2-recovery", "SKIP", "no down after cancel to judge")
        else:
            rep.add("F2-recovery", "FAIL", f"dropped_after_cancel={len(dropped)}")

    bad = scan_sentinels(lines)
    rep.add("F2-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
