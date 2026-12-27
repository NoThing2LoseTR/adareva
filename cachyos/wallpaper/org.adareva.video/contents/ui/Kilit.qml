import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: watch

    property bool locked: false

    DBus.SignalWatcher {
        busType: DBus.BusType.Session
        service: "org.freedesktop.ScreenSaver"
        path: "/org/freedesktop/ScreenSaver"
        iface: "org.freedesktop.ScreenSaver"

        function dbusActiveChanged(active) {
            watch.locked = active === true || (!!active && active.value === true);
        }
    }
}
