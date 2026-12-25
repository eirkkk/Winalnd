// Managed by Winland: keep the xdg-desktop-portal-kde Screencast
// selection dialog reachable on portrait phone-sized outputs.
//
// That dialog (title "Share screen with") sizes itself for desktop
// landscape outputs; on a tall portrait surface its height exceeds
// the output and the footer actions (Share/Cancel) land below the
// visible area, leaving the portal request hanging forever (apps
// such as OBS show a black preview and an errored source). Shrink
// the dialog to fit its output with a small margin, recomputing on
// geometry changes. The equality guard terminates the re-entry from
// our own frameGeometry assignment.

function isScreencastDialog(window) {
    if (window.caption !== "Share screen with") {
        return false;
    }
    // The portal process owns the dialog window; its resource class
    // is the winland-kde binary name on Wayland.
    const cls = String(window.resourceClass || "");
    return cls.indexOf("portal") !== -1;
}

function fit(window) {
    if (window.deleted || !isScreencastDialog(window)) {
        return;
    }
    const output = window.output;
    if (!output) {
        return;
    }
    const screen = output.geometry;
    const margin = 24;
    const maxW = Math.max(320, screen.width - margin * 2);
    const maxH = Math.max(320, screen.height - margin * 2);
    const frame = window.frameGeometry;
    const w = Math.min(frame.width, maxW);
    const h = Math.min(frame.height, maxH);
    if (Math.abs(w - frame.width) <= 2 && Math.abs(h - frame.height) <= 2) {
        return;
    }
    window.frameGeometry = {
        x: screen.x + Math.round((screen.width - w) / 2),
        y: screen.y + Math.round((screen.height - h) / 2),
        width: w,
        height: h,
    };
}

function watch(window) {
    fit(window);
    window.frameGeometryChanged.connect(() => fit(window));
}

workspace.windowList().forEach(watch);
workspace.windowAdded.connect(watch);
