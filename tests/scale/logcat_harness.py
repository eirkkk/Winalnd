#!/usr/bin/env python3
"""Shared logcat harness for winland scale/rotation/per-app suites (stdlib only).

Provides: adb helpers, logcat capture (live or --logfile offline),
threadtime parsing, ordered-sequence + presence assertions, sentinel
scanning, and JSON reporting.

FIELD CONSTRAINT (measured on-device, do not assume otherwise):
- In Trackpad mode, `input tap X Y` does NOT probe (X,Y): a tap is a
  click at the PARKED cursor position. HitTest/SendPtr lines from a tap
  describe the cursor, not the finger. To probe an arbitrary point you
  must first move the cursor there (relative swipes) and verify with
  `CursorDiag pos=(x,y)`, accounting the measured trackpad gain (~0.88
  logical px per screen px at scale 1.0, NOT the 1.5x code constant).
- Touchscreen taps arrive shifted by the view origin: event coords are
  screen coords minus the SurfaceView offset (measured (0,-104) in
  split-screen; re-measure per layout via EvtIn vs `input tap` coords).
- logcat ring holds ~10s of render spam: dump IMMEDIATELY after acting
  (same command, no sleep) or event lines rotate away.
"""
import argparse
import json
import re
import subprocess
import sys
import time
from datetime import datetime

DEFAULT_SERIAL = "192.168.0.100:43497"

# Any occurrence FAILs the suite outright.
FAILURE_SENTINELS = [
    r"apply with stale serial=.*cancelling",
    r"apply invalid scale .*failed\(\)",
    r"apply invalid mode .*failed\(\)",
    r"rejecting non-positive scale",
    r"rejecting non-positive output mode",
    r"test FAILED",
]


def run(cmd, timeout=60):
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout + p.stderr


def adb(serial, *args, timeout=60):
    return run(["adb", "-s", serial] + list(args), timeout=timeout)


def clear_logcat(serial):
    adb(serial, "logcat", "-c")


def take_shot(serial, out_path):
    """adb exec-out screencap (binary) -> PNG file. Returns path or None."""
    import os
    import subprocess as _sp
    try:
        os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
        p = _sp.run(["adb", "-s", serial, "exec-out", "screencap", "-p"],
                    capture_output=True, timeout=60)
        if p.returncode == 0 and p.stdout[:4] == b"\x89PNG":
            with open(out_path, "wb") as f:
                f.write(p.stdout)
            print(f"[shot] saved {out_path} ({len(p.stdout)}B)", flush=True, file=sys.stderr)
            return out_path
        print(f"[shot] FAILED rc={p.returncode} stderr={p.stderr[:120]!r}",
              flush=True, file=sys.stderr)
        return None
    except Exception as e:  # noqa: BLE001 — best-effort screenshot
        print(f"[shot] FAILED {e}", flush=True, file=sys.stderr)
        return None


def dump_logcat(serial):
    _, out = adb(serial, "logcat", "-d", "-v", "threadtime", timeout=120)
    return out.splitlines()


def read_logfile(path):
    with open(path, "r", errors="replace") as f:
        return f.read().splitlines()


TS_RE = re.compile(r"^(\d\d)-(\d\d)\s+(\d\d):(\d\d):(\d\d)\.(\d\d\d)")


def parse_ts(line):
    """threadtime 'MM-DD HH:MM:SS.mmm' -> epoch seconds (current year)."""
    m = TS_RE.match(line)
    if not m:
        return None
    mo, d, h, mi, s, ms = map(int, m.groups())
    try:
        dt = datetime(datetime.now().year, mo, d, h, mi, s, ms * 1000)
        return dt.timestamp()
    except ValueError:
        return None


class Stage:
    def __init__(self, name, status="PASS", detail=""):
        self.name = name
        self.status = status  # PASS | FAIL | SKIP | TIMEOUT | FLAKY
        self.detail = detail

    def as_dict(self):
        return {"stage": self.name, "status": self.status, "detail": self.detail}


def find_ordered(lines, patterns):
    """Match regex patterns in order. Returns list of (idx, ts, match)."""
    hits = []
    start = 0
    for pat in patterns:
        rx = re.compile(pat)
        found = None
        for i in range(start, len(lines)):
            m = rx.search(lines[i])
            if m:
                found = (i, parse_ts(lines[i]), m)
                start = i + 1
                break
        if found is None:
            return None
        hits.append(found)
    return hits


def find_all(lines, pattern):
    rx = re.compile(pattern)
    return [(i, parse_ts(lines[i]), rx.search(lines[i]))
            for i in range(len(lines)) if rx.search(lines[i])]


def scan_sentinels(lines):
    found = []
    for pat in FAILURE_SENTINELS:
        for i, ts, m in find_all(lines, pat):
            found.append({"pattern": pat, "line_no": i, "line": lines[i][:220]})
    return found


def serials_of(lines, pattern):
    """Extract trailing 'serial=N' ints from matching lines, in order."""
    out = []
    for _, _, m in find_all(lines, pattern):
        try:
            out.append(int(m.group(1)))
        except (IndexError, ValueError):
            pass
    return out


class SuiteReport:
    def __init__(self, suite):
        self.suite = suite
        self.stages = []
        self.meta = {}

    def add(self, name, status="PASS", detail=""):
        self.stages.append(Stage(name, status, detail))

    def verdict(self):
        if any(s.status == "FAIL" for s in self.stages):
            return "FAIL"
        if any(s.status in ("TIMEOUT", "FLAKY") for s in self.stages):
            return "FLAKY"
        return "PASS"

    def as_dict(self):
        return {"suite": self.suite, "verdict": self.verdict(),
                "meta": self.meta,
                "stages": [s.as_dict() for s in self.stages]}

    def emit(self, path=None):
        doc = json.dumps(self.as_dict(), indent=2)
        if path:
            with open(path, "w") as f:
                f.write(doc + "\n")
        print(doc)
        return 0 if self.verdict() == "PASS" else 1


def common_args(desc):
    ap = argparse.ArgumentParser(description=desc)
    ap.add_argument("--serial", default=DEFAULT_SERIAL)
    ap.add_argument("--logfile", default=None,
                    help="offline mode: analyze this logcat file instead of live capture")
    ap.add_argument("--trigger-cmd", default=None,
                    help="optional shell command that performs the change (else interactive)")
    ap.add_argument("--settle", type=float, default=8.0,
                    help="seconds to wait after the change before dumping logcat")
    ap.add_argument("--report", default=None, help="write JSON report to this path")
    ap.add_argument("--shots-dir", default=None,
                    help="live mode: save shot_before.png (post-clear) + "
                         "shot_after.png (post-dump) here via adb screencap")
    return ap


def capture_live(args, prompt):
    """Clear logcat, trigger (cmd or operator), wait, dump. Returns lines."""
    clear_logcat(args.serial)
    shots = getattr(args, "shots_dir", None)
    if shots:
        take_shot(args.serial, f"{shots}/shot_before.png")
    if args.trigger_cmd:
        print(f"[live] running trigger: {args.trigger_cmd}", flush=True, file=sys.stderr)
        run(args.trigger_cmd, timeout=120)
        time.sleep(args.settle)
    else:
        input(f"[live] {prompt}, then press Enter (collecting {args.settle}s settle after)")
        time.sleep(args.settle)
    lines = dump_logcat(args.serial)
    if shots:
        take_shot(args.serial, f"{shots}/shot_after.png")
    return lines


def get_lines(args, prompt):
    if args.logfile:
        print(f"[offline] reading {args.logfile}", flush=True, file=sys.stderr)
        return read_logfile(args.logfile)
    return capture_live(args, prompt)
