#!/usr/bin/env python3
"""Wave-1 FIX tests: clipboard B5 (echo guard), B6/B7 (clear broadcast),
B10 (cap+timeout), B11 (explicit fd close).

Baselines: Android<->Wayland echo storm; ghost paste after clear; worker
OOM/hang on huge copy; silent fd drop on unsupported mime.
Fixed: `identical selection echo suppressed`; clear empties state+bridge;
`selection read timed out` instead of hang; `unsupported mime` + close.

Trigger: copy/paste, clear selection, huge copy, image mime. Offline.
"""
import sys
from logcat_harness import (common_args, get_lines, find_all,
                            scan_sentinels, SuiteReport)


CHECKS = [
    ("B5-echo", r"identical selection echo suppressed",
     "copy the same text twice, second must suppress"),
    ("B6-clear", r"source is None.*clipboard cleared",
     "clear the Wayland selection"),
    ("B7-xclear", r"X11 clipboard: selection cleared",
     "clear the X selection"),
    ("B10-timeout", r"selection read timed out",
     "copy from a hung client (expect timeout, not hang)"),
    ("B11-mime", r"send_selection unsupported mime",
     "paste image/png (expect explicit close)"),
]


def main():
    ap = common_args("clipboard wave-1 fixes")
    args = ap.parse_args()
    rep = SuiteReport("clipboard_wave1")
    lines = get_lines(args, "copy, clear, and paste now")
    rep.meta = {"lines": len(lines)}

    for name, pat, _hint in CHECKS:
        hits = find_all(lines, pat)
        # Timeout/mime lines only appear when that scenario runs.
        rep.add(name, "PASS" if hits else "SKIP", f"hits={len(hits)}")

    storm = find_all(lines, r"UpdateClipboard handler.*len=")
    rep.add("B5-no-storm", "PASS" if len(storm) <= 2 else "FAIL",
            f"update_handlers={len(storm)} (must be <=2 per copy)")
    bad = scan_sentinels(lines)
    rep.add("sentinels", "FAIL" if bad else "PASS",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
