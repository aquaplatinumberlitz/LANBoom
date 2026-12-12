"""Private StatusNotifierWatcher for the packaged Linux launcher QA lane."""

import sys
from pathlib import Path

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

WATCH = "org.kde.StatusNotifierWatcher"


class Watcher(dbus.service.Object):
    @dbus.service.method(WATCH, in_signature="s", out_signature="", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, service, sender=None):
        name, path = (sender, service) if service.startswith("/") else (service, "/StatusNotifierItem")
        with registry.open("a") as f:
            print(name, path, file=f)

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, key):
        if interface == WATCH and key == "IsStatusNotifierHostRegistered":
            return dbus.Boolean(True)
        raise dbus.exceptions.DBusException("unknown property")


if __name__ == "__main__":
    DBusGMainLoop(set_as_default=True)
    registry = Path(sys.argv[1])
    bus = dbus.SessionBus()
    owner = dbus.service.BusName(WATCH, bus=bus, do_not_queue=True)
    watcher = Watcher(owner, "/StatusNotifierWatcher")
    registry.touch()
    GLib.MainLoop().run()
