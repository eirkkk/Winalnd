#!/usr/bin/env python3
"""Wave-2 FIX test: popup P7 — repositioned gated on committed state.

Baseline (bug): repositioned fired immediately, even mid-handshake.
Fixed: `reposition stashed` when no committed state, then
`stashed reposition flushed token=` from commit() once acked.

Trigger: reposition a popup (e.g. rotate/resize with menu open). Offline.
"""
import sys
from logcat_harness import (common_args, get_lines, find_ordered, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("popup_fix7: gated repositioned")
    args = ap.parse_args()
    rep = SuiteReport("popup_fix7")
    lines = get_lines(args, "open a menu then trigger reposition now")
    rep.meta = {"lines": len(lines)}

    seq = find_ordered(lines, [
        r"reposition stashed",
        r"stashed reposition flushed token=",
    ])
    stashed = find_all(lines, r"reposition stashed")
    if seq:
        rep.add("F7-sequence", "PASS", "stashed -> flushed in order")
    elif stashed:
        rep.add("F7-sequence", "FAIL", f"stashed={len(stashed)} but never flushed")
    else:
        rep.add("F7-sequence", "SKIP", "no handshake-race reposition observed")
    bad = scan_sentinels(lines)
    rep.add("F7-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
