import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    readonly property bool onBattery: plain(upower.properties.OnBattery) === true
    readonly property bool saving: plain(profiles.properties.ActiveProfile) === "power-saver"

    function plain(v) {
        return v && typeof v === "object" && v.value !== undefined ? v.value : v;
    }

    DBus.Properties {
        id: upower
        busType: DBus.BusType.System
        service: "org.freedesktop.UPower"
        path: "/org/freedesktop/UPower"
        iface: "org.freedesktop.UPower"
    }
    DBus.Properties {
        id: profiles
        busType: DBus.BusType.System
        service: "org.freedesktop.UPower.PowerProfiles"
        path: "/org/freedesktop/UPower/PowerProfiles"
        iface: "org.freedesktop.UPower.PowerProfiles"
    }
}
