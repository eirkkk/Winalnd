#!/usr/bin/env python3
"""Wave-2 VERIFY test: xdg #6 — foreign-toplevel reads committed state.

Fixed: tasklist states come from acked (committed) state, pending only as
fallback before the first ack — no false maximized flashes on configure.

Trigger: maximize/unmaximize with a tasklist visible. Offline: --logfile.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


def main():
    ap = common_args("xdg_fix6: committed foreign states")
    args = ap.parse_args()
    rep = SuiteReport("xdg_fix6")
    lines = get_lines(args, "maximize then unmaximize a window now")
    rep.meta = {"lines": len(lines)}

    resend = find_all(lines, r"foreign-toplevel|wlr-foreign|ext-foreign")
    rep.add("F6-traffic", "PASS" if resend else "SKIP",
            f"foreign_lines={len(resend)}")
    bad = scan_sentinels(lines)
    rep.add("F6-sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
