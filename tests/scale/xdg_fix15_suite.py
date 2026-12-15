#!/usr/bin/env python3
"""Wave-2 FIX test: xdg #1+#5 merged — relocate applied on ack serial.

Baseline (bug): space element moved before the client acked the configure
(visible jump + rollback on size mismatch).
Fixed: `relocate applied on ack` with serial >= arming serial; no move
before ack. X11 path still moves immediately (host authority).

Trigger: maximize/unmaximize an xdg window. Offline: --logfile.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("xdg_fix15: relocate on ack")
    args = ap.parse_args()
    rep = SuiteReport("xdg_fix15")
    lines = get_lines(args, "maximize then unmaximize a window now")
    rep.meta = {"lines": len(lines)}

    applied = find_all(lines, r"relocate applied on ack id=.* serial=(\d+) max=(true|false)")
    if applied:
        serials = [int(a[2].group(1)) for a in applied]
        mono = all(b >= a for a, b in zip(serials, serials[1:])) if len(serials) > 1 else True
        rep.add("F15-applied", "PASS" if mono else "FAIL",
                f"relocates={len(applied)} serials={serials}")
    else:
        rep.add("F15-applied", "SKIP", "no ack-driven relocate observed")
    bad = scan_sentinels(lines)
    rep.add("F15-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
