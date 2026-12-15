#!/usr/bin/env python3
"""Wave-1 FIX test: xdg #4 — state requests dropped before first ack.

Baseline (bug): maximize/fullscreen request on a toplevel that never acked
a configure is applied (configure storm / UnconfiguredBuffer risk).
Fixed: a `dropped (no acked configure yet)` line appears and no state is
applied for that surface until its first ack.

Trigger: open a client, send maximize before it commits. Offline: --logfile.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("xdg_fix4: initialized-guard assertions")
    args = ap.parse_args()
    rep = SuiteReport("xdg_fix4")
    lines = get_lines(args, "request maximize on a fresh toplevel now")
    rep.meta = {"lines": len(lines)}

    dropped = find_all(lines, r"(maximize|unmaximize|fullscreen|unfullscreen|minimize)_request dropped \(no acked configure yet\)")
    if dropped:
        rep.add("F4-guard", "PASS", f"dropped={len(dropped)}")
    else:
        rep.add("F4-guard", "FAIL", "no dropped-guard line found")

    bad = scan_sentinels(lines)
    rep.add("F4-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
