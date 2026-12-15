#!/usr/bin/env python3
"""compare_shots.py — stdlib-only screencap comparison (no PIL).

Decodes 8-bit RGB/RGBA PNGs (adb screencap output), then checks:
  DIM-SWAP  : after.png dimensions == before.png transposed?
  FILL      : fraction of near-black pixels (letterbox/pillarbox or dead fill)?
  STRIPS    : black fraction in top/bottom/left/right 5% edge strips.
  QUADS     : mean luminance per quadrant (gross mis-layout detector).

Usage:
  compare_shots.py before.png after.png [--expect-swap] [--report out.json]
Exit: 0 all PASS/INFO, 1 any FAIL. Strip/fill findings are INFO unless
extreme (they need human eyes for final word — paths printed).
"""
import argparse
import json
import struct
import sys
import zlib


def read_png(path):
    with open(path, "rb") as f:
        data = f.read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    pos, w, h, depth, ctype, idat = 8, 0, 0, 0, 0, b""
    while pos < len(data):
        (ln,) = struct.unpack(">I", data[pos:pos + 4])
        typ = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + ln]
        if typ == b"IHDR":
            w, h, depth, ctype, _, _, _ = struct.unpack(">IIBBBBB", chunk)
        elif typ == b"IDAT":
            idat += chunk
        elif typ == b"IEND":
            break
        pos += 12 + ln
    assert depth == 8 and ctype in (2, 6), f"need 8-bit RGB/RGBA, got depth={depth} type={ctype}"
    ch = 3 if ctype == 2 else 4
    raw = zlib.decompress(idat)
    stride = w * ch
    px = bytearray(w * h * ch)
    prev = bytearray(stride)
    p = 0
    for y in range(h):
        f = raw[p]
        p += 1
        cur = bytearray(raw[p:p + stride])
        p += stride
        if f == 1:  # Sub
            for i in range(ch, stride):
                cur[i] = (cur[i] + cur[i - ch]) & 0xFF
        elif f == 2:  # Up
            for i in range(stride):
                cur[i] = (cur[i] + prev[i]) & 0xFF
        elif f == 3:  # Average
            for i in range(stride):
                a = cur[i - ch] if i >= ch else 0
                cur[i] = (cur[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif f == 4:  # Paeth
            for i in range(stride):
                a = cur[i - ch] if i >= ch else 0
                b = prev[i]
                c = prev[i - ch] if i >= ch else 0
                q = a + b - c
                pa, pb, pc = abs(q - a), abs(q - b), abs(q - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                cur[i] = (cur[i] + pr) & 0xFF
        px[y * stride:(y + 1) * stride] = cur
        prev = cur
    return w, h, ch, px


def lum(px, ch, x, y, w):
    o = (y * w + x) * ch
    r, g, b = px[o], px[o + 1], px[o + 2]
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def region_stats(w, h, ch, px, x0, y0, x1, y1, step=None):
    import math
    if step is None:
        # ~65k samples max: full resolution on small images, strided on huge.
        step = max(1, int(math.sqrt(w * h / 65000)) or 1)
    n = dark = 0
    tot = 0.0
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            L = lum(px, ch, x, y, w)
            tot += L
            n += 1
            if L < 12:
                dark += 1
    return {"mean_lum": round(tot / max(n, 1), 1),
            "black_frac": round(dark / max(n, 1), 4), "samples": n}


def analyze(path):
    w, h, ch, px = read_png(path)
    quads = {
        "tl": region_stats(w, h, ch, px, 0, 0, w // 2, h // 2),
        "tr": region_stats(w, h, ch, px, w // 2, 0, w, h // 2),
        "bl": region_stats(w, h, ch, px, 0, h // 2, w // 2, h),
        "br": region_stats(w, h, ch, px, w // 2, h // 2, w, h),
    }
    strips = {
        "top": region_stats(w, h, ch, px, 0, 0, w, max(1, h // 20)),
        "bottom": region_stats(w, h, ch, px, 0, h - max(1, h // 20), w, h),
        "left": region_stats(w, h, ch, px, 0, 0, max(1, w // 20), h),
        "right": region_stats(w, h, ch, px, w - max(1, w // 20), 0, w, h),
    }
    whole = region_stats(w, h, ch, px, 0, 0, w, h)
    return {"path": path, "size": [w, h], "quads": quads,
            "strips": strips, "whole": whole}


def main():
    ap = argparse.ArgumentParser(description="Compare before/after screencaps")
    ap.add_argument("before")
    ap.add_argument("after")
    ap.add_argument("--expect-swap", action="store_true",
                    help="rotation: after dims must be transposed before dims")
    ap.add_argument("--report", default=None)
    args = ap.parse_args()
    A, B = analyze(args.before), analyze(args.after)
    checks = []

    if args.expect_swap:
        ok = B["size"] == [A["size"][1], A["size"][0]]
        checks.append({"check": "DIM-SWAP",
                       "status": "PASS" if ok else "FAIL",
                       "detail": f"before={A['size']} after={B['size']}"})
    else:
        same = B["size"] == A["size"]
        checks.append({"check": "DIM-SAME",
                       "status": "PASS" if same else "INFO",
                       "detail": f"before={A['size']} after={B['size']}"})

    for name, shot in (("before", A), ("after", B)):
        bf = shot["whole"]["black_frac"]
        # Dark themes are legitimately dark: FAIL only on near-total black
        # (dead fill); otherwise INFO for human eyes.
        status = "FAIL" if bf >= 0.85 else "INFO"
        checks.append({"check": f"FILL-{name}",
                       "status": status,
                       "detail": f"black_frac={bf} mean_lum={shot['whole']['mean_lum']}"})
        for sname, s in shot["strips"].items():
            flag = "BAR?" if s["black_frac"] > 0.7 else "ok"
            checks.append({"check": f"STRIP-{name}-{sname}", "status": "INFO",
                           "detail": f"black_frac={s['black_frac']} {flag}"})
    checks.append({"check": "QUADS-after", "status": "INFO",
                   "detail": str({k: v["mean_lum"] for k, v in B["quads"].items()})})

    verdict = "FAIL" if any(c["status"] == "FAIL" for c in checks) else "PASS"
    doc = {"verdict": verdict, "before": A["path"], "after": B["path"],
           "checks": checks}
    print(json.dumps(doc, indent=2))
    if args.report:
        with open(args.report, "w") as f:
            f.write(json.dumps(doc, indent=2) + "\n")
    return 0 if verdict == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main())
