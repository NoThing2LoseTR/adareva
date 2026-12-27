import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    readonly property bool onBattery: {
        const v = upower.properties.OnBattery;
        return v === true || (!!v && v.value === true);
    }

    DBus.Properties {
        id: upower
        busType: DBus.BusType.System
        service: "org.freedesktop.UPower"
        path: "/org/freedesktop/UPower"
        iface: "org.freedesktop.UPower"
    }
}
