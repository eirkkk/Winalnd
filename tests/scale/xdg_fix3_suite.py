#!/usr/bin/env python3
"""Wave-2 FIX test: xdg #3 — early max/fullscreen remembered, applied at ack.

Baseline (bug): requests arriving before the first acked configure were
lost (Wave-1 guard defers them; without #3 they never apply).
Fixed: `maximize_request deferred` / `fullscreen_request deferred`
followed later by `early state applied` once committed state exists.

Trigger: client requesting maximize with its first commit. Offline.
"""
import sys
from logcat_harness import (common_args, get_lines, find_ordered, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("xdg_fix3: early state")
    args = ap.parse_args()
    rep = SuiteReport("xdg_fix3")
    lines = get_lines(args, "open a client that starts maximized now")
    rep.meta = {"lines": len(lines)}

    seq = find_ordered(lines, [
        r"(maximize_request|fullscreen_request) deferred \(no acked configure yet\)",
        r"early state applied id=.* max=(true|false) full=(true|false)",
    ])
    deferred = find_all(lines, r"(maximize_request|fullscreen_request) deferred")
    if seq:
        rep.add("F3-sequence", "PASS", "deferred -> applied in order")
    elif deferred:
        rep.add("F3-sequence", "FAIL", f"deferred={len(deferred)} but never applied")
    else:
        rep.add("F3-sequence", "SKIP", "no early request observed")
    bad = scan_sentinels(lines)
    rep.add("F3-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
