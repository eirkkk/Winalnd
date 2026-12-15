#!/usr/bin/env python3
"""SUITE C — per-XFCE-app behavior cards (log evidence + screenshot guidance).

Analyzes a captured logcat (--logfile required: run scale/rotation first
with the target apps open). One app open at a time is recommended because
X11 geometry lines carry no window id.

Cards: panel(Dock), xfdesktop(layers), thunar, appfinder, xwayland-root,
terminal, notifyd, mousepad, ristretto (last four SOURCE-ABSENT: runtime
convention only — patterns verified on-device, mismatches reported).
"""
import re
import sys
from logcat_harness import (common_args, read_logfile, find_all,
                            scan_sentinels, SuiteReport, adb)

# app_id / class patterns (Wayland app_id falls back to argv[0]; X11
# WM_CLASS derives from prgname — match case-insensitively).
APPS = {
    "panel": {
        "match": [r"app_id=xfce4-panel", r"class=.*[Pp]anel"],
        "expect_configure": False,  # Dock must be SKIPPED, not resized
        "dock_skip": r"update_output_mode: skipping Dock X11 surface",
        "notes": "XWayland Dock path (gtk_layer_is_supported=FALSE in 4.20).",
    },
    "xfdesktop": {
        "match": [r"app_id=org\.xfce\.xfdesktop",
                  r"layer_surface created layer="],
        "expect_configure": True,
        "arrange": r"layer-surface arranged",
        "notes": "namespaces 'desktop' + 'desktop-icons'.",
    },
    "thunar": {
        "match": [r"app_id=org\.xfce\.Thunar", r"app_id=[Tt]hunar",
                  r"class=.*[Tt]hunar"],
        "expect_configure": True,
        "notes": "maximized->(uw,uh); floating->move-only.",
    },
    "appfinder": {
        "match": [r"app_id=xfce4-appfinder", r"app_id=xfrun4",
                  r"class=.*[Aa]ppfinder"],
        "expect_configure": False,  # centered floating: evacuate only
        "popup": r"new xdg_popup size=",
        "notes": "watch xdg identity flips appfinder<->xfrun4.",
    },
    "xwayland": {
        "match": [r"XWayland: client_scale set to",
                  r"XWayland: set client_scale="],
        "expect_configure": False,
        "xrandr": r"XRandR: screen size report (\d+)x(\d+) ignored",
        "notes": "root must stay physical size; RandR echo must be ignored.",
    },
    "terminal": {
        "match": [r"app_id=xfce4-terminal", r"app_id=.*[Tt]erminal",
                  r"class=.*[Tt]erminal"],
        "expect_configure": True, "source_absent": True,
        "notes": "SOURCE-ABSENT: verify patterns on-device.",
    },
    "notifyd": {
        "match": [r"app_id=xfce4-notifyd", r"app_id=.*[Nn]otify",
                  r"layer_surface created layer="],
        "expect_configure": True, "source_absent": True,
        "notes": "SOURCE-ABSENT: likely layer-shell top-right bubble.",
    },
    "mousepad": {
        "match": [r"app_id=mousepad", r"app_id=org\.xfce\.mousepad",
                  r"class=.*[Mm]ousepad"],
        "expect_configure": True, "source_absent": True,
        "notes": "SOURCE-ABSENT: verify patterns on-device.",
    },
    "ristretto": {
        "match": [r"app_id=ristretto", r"app_id=org\.xfce\.ristretto",
                  r"class=.*[Rr]istretto"],
        "expect_configure": True, "source_absent": True,
        "notes": "SOURCE-ABSENT: verify patterns on-device.",
    },
}

RECONF_XDG = r"update_output_mode: resized maximized/fullscreen xdg_toplevel \((\d+)x(\d+)\)"
RECONF_X11 = r"update_output_mode: resized maximized/fullscreen X11 surface \((\d+)x(\d+)\)"
EVAC = r"update_output_mode: evacuated xdg_toplevel to (-?\d+),(-?\d+)"
CONFIGURED = r"xdg toplevel configured id=.* app_id=(\S+)"


def main():
    ap = common_args("Suite C: per-app behavior cards")
    ap.add_argument("--apps", default=",".join(APPS),
                    help="comma-separated subset to check")
    ap.add_argument("--screencap-out", default=None,
                    help="save adb screencap PNG here + print region math")
    ap.add_argument("--phys", default="1080x1920", help="physical WxH for region math")
    ap.add_argument("--scale", type=float, default=1.25)
    args = ap.parse_args()
    if not args.logfile:
        print("Suite C needs --logfile (capture with scale/rotation run first).",
              file=sys.stderr)
        sys.exit(2)
    rep = SuiteReport("perapp")
    rep.meta = {"logfile": args.logfile, "scale": args.scale, "phys": args.phys}

    lines = read_logfile(args.logfile)
    rep.meta["lines"] = len(lines)
    w_phys, h_phys = map(int, args.phys.split("x"))
    uw, uh = round(w_phys / args.scale), round(h_phys / args.scale)
    rep.meta["logical"] = f"{uw}x{uh}"

    want = [a.strip() for a in args.apps.split(",") if a.strip() in APPS]
    for app in want:
        card = APPS[app]
        seen = []
        for pat in card["match"]:
            hits = find_all(lines, pat)
            if hits:
                seen.append(f"{pat} x{len(hits)}")
        if not seen:
            flag = "SOURCE-ABSENT?" if card.get("source_absent") else "not-open?"
            rep.add(f"{app}-present", "SKIP", f"no match ({flag}); open the app and retry")
            continue
        rep.add(f"{app}-present", "PASS", "; ".join(seen))

        if app == "panel":
            sk = find_all(lines, card["dock_skip"])
            bad = [x for x in find_all(lines, RECONF_X11)]
            rep.add("panel-dock-skip",
                    "PASS" if sk and not bad else "FAIL",
                    f"skip={len(sk)} forbidden_resizes={len(bad)}")
        elif app == "xfdesktop":
            ar = find_all(lines, card["arrange"])
            rep.add("xfdesktop-arrange", "PASS" if ar else "FAIL",
                    f"arranged={len(ar)}")
        elif app == "xwayland":
            xr = find_all(lines, card["xrandr"])
            rep.add("xwayland-randr", "PASS" if xr else "SKIP",
                    f"ignored_echoes={len(xr)}")
        elif app == "appfinder":
            pp = find_all(lines, card["popup"])
            rep.add("appfinder-popup", "PASS" if pp else "SKIP",
                    f"popups={len(pp)}")

        if card.get("expect_configure"):
            rx = find_all(lines, RECONF_XDG)
            rxx = find_all(lines, RECONF_X11)
            ev = find_all(lines, EVAC)
            if rx or rxx or ev:
                rep.add(f"{app}-reconf", "PASS",
                        f"xdg={len(rx)} x11={len(rxx)} evac={len(ev)}")
            else:
                rep.add(f"{app}-reconf", "SKIP",
                        "no resize/evacuate lines (maximize the window and retry)")

    if args.screencap_out:
        # NOTE: adb exec-out is binary; capture raw bytes (not via text helper).
        import subprocess as _sp
        p = _sp.run(["adb", "-s", args.serial, "exec-out", "screencap", "-p"],
                    capture_output=True, timeout=60)
        with open(args.screencap_out, "wb") as f:
            f.write(p.stdout)
        rep.meta["screenshot"] = args.screencap_out
        print(f"[shot] fullscreen {w_phys}x{h_phys}; usable logical "
              f"{uw}x{uh} -> expect {round(uw*args.scale)}x{round(uh*args.scale)} px; "
              f"panel strip height = round(panel_logical_h*{args.scale})")

    bad = scan_sentinels(lines)
    rep.add("sentinels", "PASS" if not bad else "FAIL",
            "; ".join(b["line"] for b in bad[:5]) if bad else "clean")
    sys.exit(rep.emit(args.report))


if __name__ == "__main__":
    main()
