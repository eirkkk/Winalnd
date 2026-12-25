#!/usr/bin/python3
# Winland Camera — minimal GTK3 camera viewer for the Winland cameras.
#
# Plasma Camera (libcamera) has no pipeline handler for this SoC, and
# GNOME Snapshot depends on the xdg-desktop-portal Camera interface,
# which the guest's winland-kde build does not implement. The cameras
# themselves are published on PipeWire as Video/Source nodes
# (winland-camera-front / winland-camera-back) and work through plain
# pipewiresrc, so this app talks to PipeWire directly: device list
# from GstDeviceMonitor, preview via appsink, stills saved as PNG
# into ~/Pictures.

import os
import time

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gst", "1.0")
gi.require_version("GdkPixbuf", "2.0")
try:
    gi.require_version("GstApp", "1.0")
    GSTAPP_OK = True
except ValueError:
    GSTAPP_OK = False
from gi.repository import GLib, Gst, GdkPixbuf, Gtk
if GSTAPP_OK:
    # Importing GstApp registers the AppSink python methods
    # (pull_sample) on elements created afterwards.
    from gi.repository import GstApp  # noqa: F401

Gst.init(None)

PREVIEW_W = 640


def list_cameras():
    mon = Gst.DeviceMonitor.new()
    mon.add_filter("Video/Source", None)
    mon.start()
    ctx = GLib.MainContext.default()
    end = time.time() + 3
    while time.time() < end:
        ctx.iteration(False)
        time.sleep(0.05)
    cams = []
    seen = set()
    for dev in mon.get_devices():
        name = dev.get_display_name() or ""
        low = name.lower()
        if "front" in low and "winland-camera-front" not in seen:
            cams.append(("Front camera", "winland-camera-front"))
            seen.add("winland-camera-front")
        elif "back" in low and "winland-camera-back" not in seen:
            cams.append(("Back camera", "winland-camera-back"))
            seen.add("winland-camera-back")
    mon.stop()
    if not cams:
        # Fallback probes: node names are stable across our images.
        cams = [("Front camera", "winland-camera-front"),
                ("Back camera", "winland-camera-back")]
    return cams


class CameraApp(Gtk.Window):
    def __init__(self):
        super().__init__(title="Camera")
        self.set_default_size(900, 700)
        self.pipe = None
        self.last_pixbuf = None
        self.busy = False
        self.last_frame_ts = 0.0

        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        box.set_margin_top(8)
        box.set_margin_bottom(8)
        box.set_margin_start(8)
        box.set_margin_end(8)
        self.add(box)

        self.image = Gtk.Image()
        self.image.set_size_request(PREVIEW_W, 480)
        box.pack_start(self.image, True, True, 0)

        self.status = Gtk.Label(label="Starting camera…")
        box.pack_start(self.status, False, False, 0)

        bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        box.pack_start(bar, False, False, 0)

        self.combo = Gtk.ComboBoxText()
        for label, _path in list_cameras():
            self.combo.append_text(label)
        self.combo.set_active(0)
        self.combo.connect("changed", self.on_device_changed)
        bar.pack_start(self.combo, False, False, 0)

        shot = Gtk.Button.new_with_label("Take Photo")
        shot.connect("clicked", self.on_capture)
        bar.pack_start(shot, False, False, 0)

        self.cameras = list_cameras()
        if GSTAPP_OK:
            self.start_pipeline()
        else:
            self.status.set_text(
                "GStreamer AppSink bindings missing (gir1.2-gst-plugins-base-1.0)"
            )

    def start_pipeline(self):
        self.stop_pipeline()
        _label, path = self.cameras[self.combo.get_active()]
        desc = (
            "pipewiresrc path=%s ! queue ! videoconvert ! videoscale "
            "! video/x-raw,format=RGB,width=%d ! appsink name=sink "
            "emit-signals=True sync=False max-buffers=2 drop=True"
            % (path, PREVIEW_W)
        )
        try:
            self.pipe = Gst.parse_launch(desc)
        except Exception as e:  # noqa: BLE001 - surface any parse failure
            self.status.set_text("Camera unavailable: %s" % e)
            return
        sink = self.pipe.get_by_name("sink")
        sink.connect("new-sample", self.on_sample)
        bus = self.pipe.get_bus()
        bus.add_signal_watch()
        bus.connect("message", self.on_bus_message)
        ret = self.pipe.set_state(Gst.State.PLAYING)
        if ret == Gst.StateChangeReturn.FAILURE:
            self.status.set_text("Could not start camera")
        else:
            self.status.set_text("Camera running (%s)" % path)

    def stop_pipeline(self):
        if self.pipe is not None:
            self.pipe.set_state(Gst.State.NULL)
            self.pipe = None

    def on_device_changed(self, _combo):
        self.start_pipeline()

    def on_bus_message(self, _bus, msg):
        if msg.type == Gst.MessageType.ERROR:
            err, dbg = msg.parse_error()
            self.status.set_text("Camera error: %s" % err.message)
            GLib.timeout_add(200, lambda: (self.pipe.set_state(Gst.State.NULL), False)[1])

    def on_sample(self, sink, *args):
        if self.busy:
            return Gst.FlowReturn.OK
        # Throttle the GTK preview to ~10 fps: converting and
        # repainting every camera frame saturates the CPU in the
        # guest's software rendering path. The still capture uses
        # the most recent pixbuf either way.
        now = time.monotonic()
        if now - self.last_frame_ts < 0.1:
            return Gst.FlowReturn.OK
        self.last_frame_ts = now
        # GstApp bindings expose pull_sample(); otherwise the sample
        # may arrive as a signal argument on newer GStreamer.
        sample = args[0] if args else sink.pull_sample()
        if sample is None:
            return Gst.FlowReturn.OK
        self.busy = True
        GLib.idle_add(self.apply_sample, sample)
        return Gst.FlowReturn.OK

    def apply_sample(self, sample):
        try:
            buf = sample.get_buffer()
            caps = sample.get_caps()
            struct = caps.get_structure(0)
            okw, w = struct.get_int("width")
            okh, h = struct.get_int("height")
            if not (okw and okh):
                raise ValueError("caps without size")
            data = buf.extract_dup(0, buf.get_size())
            pixbuf = GdkPixbuf.Pixbuf.new_from_bytes(
                GLib.Bytes(data), GdkPixbuf.Colorspace.RGB, False, 8, w, h, w * 3
            )
            self.last_pixbuf = pixbuf
            self.image.set_from_pixbuf(pixbuf)
        except Exception as e:  # noqa: BLE001
            self.status.set_text("Preview error: %s" % e)
        finally:
            # PyGObject owns the sample lifecycle; there is no unref.
            self.busy = False
        return False

    def on_capture(self, _btn):
        if self.last_pixbuf is None:
            self.status.set_text("No frame yet — wait for the preview")
            return
        folder = os.path.join(os.path.expanduser("~"), "Pictures")
        os.makedirs(folder, exist_ok=True)
        name = "winland-camera-%s.png" % time.strftime("%Y%m%d-%H%M%S")
        path = os.path.join(folder, name)
        try:
            self.last_pixbuf.savev(path, "png", [], [])
            self.status.set_text("Saved %s" % path)
        except GLib.Error as e:
            self.status.set_text("Save failed: %s" % e.message)

    def do_destroy(self):
        self.stop_pipeline()


def main():
    win = CameraApp()
    win.connect("destroy", Gtk.main_quit)
    win.show_all()
    Gtk.main()
    # Stop the pipeline before interpreter teardown while its
    # streaming thread may still be active.
    win.stop_pipeline()


if __name__ == "__main__":
    main()
