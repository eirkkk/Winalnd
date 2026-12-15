#!/usr/bin/python3
"""Minimal UPower battery provider for the Winland guest.

The guest has no udev daemon, and UPower 1.91 only reports a 0% DisplayDevice
when it cannot enumerate a power supply through udev.  Android already feeds a
stable BAT0/AC tree into /sys/class/power_supply (WinlandBatteryBridge); this
service exposes that same data with the UPower D-Bus API Plasma's battery
applet reads.  It is deliberately small and read-only: logind/Shutdown keep
their own existing D-Bus interfaces.

Set WINLAND_POWER_ROOT to test against a copied tree; otherwise the real
guest bind, then the app-private source tree, are tried in that order.
"""

import os
import sys
import time

import dbus
import dbus.service
import dbus.mainloop.glib
from gi.repository import GLib

SERVICE = "org.freedesktop.UPower"
ROOT_PATH = "/org/freedesktop/UPower"
DISPLAY_PATH = "/org/freedesktop/UPower/devices/DisplayDevice"
BATTERY_PATH = "/org/freedesktop/UPower/devices/battery_BAT0"
DEVICE_IFACE = "org.freedesktop.UPower.Device"
DAEMON_IFACE = "org.freedesktop.UPower"
PROPERTIES_IFACE = "org.freedesktop.DBus.Properties"

ROOTS = [
    os.environ.get("WINLAND_POWER_ROOT", ""),
    "/sys/class/power_supply",
    "/data/user/0/com.winland.server/files/power_supply",
    "/data/data/com.winland.server/files/power_supply",
]


def power_root():
    for root in ROOTS:
        if root and os.path.isdir(os.path.join(root, "BAT0")):
            return root
    return "/sys/class/power_supply"


def read_text(path, default=""):
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as handle:
            return handle.read().strip()
    except OSError:
        return default


def read_number(path, default=0.0):
    try:
        return float(read_text(path, str(default)) or default)
    except (TypeError, ValueError):
        return default


def sample():
    root = power_root()
    battery = os.path.join(root, "BAT0")
    ac = os.path.join(root, "AC")
    capacity = max(0.0, min(100.0, read_number(os.path.join(battery, "capacity"), 0.0)))
    present = read_text(os.path.join(battery, "present"), "1") not in ("0", "false", "no")
    online = read_text(os.path.join(ac, "online"), "0") in ("1", "true", "yes")
    if online and capacity < 99.0:
        state = 1
    elif online:
        state = 4
    elif present:
        state = 2
    elif capacity <= 0.0:
        state = 3
    else:
        state = 0

    energy = read_number(os.path.join(battery, "energy_now"), 0.0) / 1_000_000.0
    energy_full = read_number(os.path.join(battery, "energy_full"), 0.0) / 1_000_000.0
    power = read_number(os.path.join(battery, "power_now"), 0.0) / 1_000_000.0
    voltage = read_number(os.path.join(battery, "voltage_now"), 0.0) / 1_000_000.0

    time_to_empty = 0
    time_to_full = 0
    if power > 0.001:
        if state == 2 and energy > 0.0:
            time_to_empty = int(energy / power * 3600.0)
        elif state == 1 and energy_full > energy:
            time_to_full = int((energy_full - energy) / power * 3600.0)

    if capacity <= 5.0:
        warning = 4
    elif capacity <= 20.0:
        warning = 3
    else:
        warning = 1

    if capacity <= 5.0:
        level = 4  # critical
    elif capacity <= 20.0:
        level = 3  # low
    elif capacity <= 80.0:
        level = 6  # normal
    elif capacity <= 95.0:
        level = 7  # high
    else:
        level = 8  # full

    if state == 1:
        icon = "battery-good-charging-symbolic"
    elif capacity <= 10.0:
        icon = "battery-empty-symbolic"
    elif capacity <= 30.0:
        icon = "battery-caution-symbolic"
    elif capacity <= 80.0:
        icon = "battery-good-symbolic"
    else:
        icon = "battery-full-symbolic"

    now = int(time.time())
    return {
        "Type": dbus.UInt32(2),
        "State": dbus.UInt32(state),
        "Percentage": dbus.Double(capacity),
        "IsPresent": dbus.Boolean(present),
        "IsRechargeable": dbus.Boolean(True),
        "PowerSupply": dbus.Boolean(True),
        "Online": dbus.Boolean(False),
        "Energy": dbus.Double(energy),
        "EnergyFull": dbus.Double(energy_full),
        "EnergyFullDesign": dbus.Double(
            read_number(os.path.join(battery, "energy_full_design"), 0.0) / 1_000_000.0
        ),
        "EnergyEmpty": dbus.Double(0.0),
        "EnergyRate": dbus.Double(power),
        "Voltage": dbus.Double(voltage),
        "Capacity": dbus.Double(100.0),
        "TimeToEmpty": dbus.Int64(time_to_empty),
        "TimeToFull": dbus.Int64(time_to_full),
        "IconName": dbus.String(icon),
        "WarningLevel": dbus.UInt32(warning),
        "BatteryLevel": dbus.UInt32(level),
        "UpdateTime": dbus.UInt64(now),
        "NativePath": dbus.String("/sys/class/power_supply/BAT0"),
        "Model": dbus.String("Android battery"),
        "Vendor": dbus.String("Winland"),
        "Serial": dbus.String("BAT0"),
        "HasHistory": dbus.Boolean(False),
        "HasStatistics": dbus.Boolean(False),
        "ChargeCycles": dbus.Int32(int(read_number(os.path.join(battery, "cycle_count"), 0.0))),
        "Temperature": dbus.Double(read_number(os.path.join(battery, "temp"), 0.0) / 10.0),
        "_online": dbus.Boolean(online),
    }


class PropertiesMixin:
    interface = None

    def properties(self):
        raise NotImplementedError

    def _check_interface(self, interface):
        if self.interface is not None and interface not in (self.interface, "org.freedesktop.DBus.Properties"):
            raise dbus.exceptions.DBusException(
                "unknown interface %s" % interface,
                name="org.freedesktop.DBus.Error.InvalidArgs",
            )

    @dbus.service.method(PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, prop):
        self._check_interface(interface)
        props = self.properties()
        if prop not in props:
            raise dbus.exceptions.DBusException(
                "unknown property %s" % prop,
                name="org.freedesktop.DBus.Error.InvalidArgs",
            )
        return props[prop]

    @dbus.service.method(PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        self._check_interface(interface)
        return dbus.Dictionary(self.properties(), signature="sv")

    @dbus.service.method(PROPERTIES_IFACE, in_signature="ssv")
    def Set(self, interface, prop, value):
        self._check_interface(interface)

    @dbus.service.signal(PROPERTIES_IFACE, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, invalidated):
        pass


class Battery(dbus.service.Object, PropertiesMixin):
    interface = DEVICE_IFACE

    def __init__(self, bus_name, path):
        dbus.service.Object.__init__(self, bus_name, path)
        self._state = sample()

    def properties(self):
        return {key: value for key, value in self._state.items() if not key.startswith("_")}

    def refresh(self):
        new = sample()
        old = self._state
        changed = {
            key: value
            for key, value in new.items()
            if key != "_online" and old.get(key) != value
        }
        self._state = new
        if changed:
            self.PropertiesChanged(DEVICE_IFACE, changed, [])

    @dbus.service.method(DEVICE_IFACE)
    def Refresh(self):
        self.refresh()

    @dbus.service.method(DEVICE_IFACE, in_signature="su", out_signature="a(udu)")
    def GetHistory(self, kind, points):
        return dbus.Array([], signature="(udu)")

    @dbus.service.method(DEVICE_IFACE, out_signature="a(dd)")
    def GetStatistics(self):
        return dbus.Array([], signature="(dd)")


class Daemon(dbus.service.Object, PropertiesMixin):
    interface = DAEMON_IFACE

    def __init__(self, bus_name, battery):
        dbus.service.Object.__init__(self, bus_name, ROOT_PATH)
        self.battery = battery
        self._on_battery = not bool(battery._state.get("_online"))

    def properties(self):
        return {
            "DaemonVersion": dbus.String("1.91.1"),
            "OnBattery": dbus.Boolean(self._on_battery),
            "LidIsClosed": dbus.Boolean(False),
            "LidIsPresent": dbus.Boolean(False),
        }

    @dbus.service.method(DAEMON_IFACE, out_signature="ao")
    def EnumerateDevices(self):
        return dbus.Array([dbus.ObjectPath(BATTERY_PATH)], signature="o")

    @dbus.service.method(DAEMON_IFACE, out_signature="o")
    def GetDisplayDevice(self):
        return dbus.ObjectPath(DISPLAY_PATH)

    @dbus.service.method(DAEMON_IFACE, out_signature="s")
    def GetCriticalAction(self):
        return dbus.String("PowerOff")

    @dbus.service.signal(DAEMON_IFACE, signature="o")
    def DeviceAdded(self, path):
        pass

    @dbus.service.signal(DAEMON_IFACE, signature="o")
    def DeviceRemoved(self, path):
        pass

    def refresh(self):
        on_battery = not bool(self.battery._state.get("_online"))
        if on_battery != self._on_battery:
            self._on_battery = on_battery
            self.PropertiesChanged(DAEMON_IFACE, {"OnBattery": dbus.Boolean(on_battery)}, [])


def main():
    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    bus = dbus.SystemBus()
    name = dbus.service.BusName(SERVICE, bus, do_not_queue=True)
    battery = Battery(name, BATTERY_PATH)
    display = Battery(name, DISPLAY_PATH)
    daemon = Daemon(name, battery)

    def tick():
        battery.refresh()
        display.refresh()
        daemon.refresh()
        return True

    daemon.DeviceAdded(dbus.ObjectPath(BATTERY_PATH))
    GLib.timeout_add_seconds(5, tick)
    print("winland-upower-shim ready root=%s" % power_root(), flush=True)
    GLib.MainLoop().run()


if __name__ == "__main__":
    try:
        main()
    except Exception as error:  # keep a concrete log line for diagnostics
        print("winland-upower-shim failed: %s" % error, file=sys.stderr, flush=True)
        raise
