import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: page

    required property var island
    readonly property bool shown: visible && island.expanded
    readonly property string address: island.service.sayfa
    property var readings: ({})
    property bool reached: false
    property bool asked: false

    function read() {
        island.api("GET", "/sensors.json", null, v => {
            page.asked = true;
            page.reached = v !== null;
            if (v) {
                page.readings = v;
            }
        });
    }

    function num(v, digits) {
        if (v === undefined || v === null || isNaN(v)) {
            return "–";
        }
        return Number(v).toLocaleString(Ui.Dil.yerel, "f", digits ?? 0);
    }

    Timer {
        interval: 2000
        repeat: true
        triggeredOnStart: true
        running: page.shown
        onTriggered: page.read()
    }

    component Tile: Rectangle {
        id: tile
        property string title
        property string big
        property string unit
        property string line1
        property string line2
        Layout.fillWidth: true
        Layout.fillHeight: true
        radius: Kirigami.Units.cornerRadius
        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing
            spacing: 0
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: tile.title
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.75)
                font.weight: Font.Bold
            }
            RowLayout {
                spacing: 2
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    text: tile.big
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 1.7)
                    font.weight: Font.Bold
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    text: tile.unit
                    opacity: 0.7
                    Layout.alignment: Qt.AlignBaseline
                }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: tile.line1
                opacity: 0.85
                visible: text !== ""
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: tile.line2
                opacity: 0.7
                visible: text !== ""
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            Item {
                Layout.fillHeight: true
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing
        visible: page.reached

        GridLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            columns: 3
            rowSpacing: Kirigami.Units.smallSpacing
            columnSpacing: Kirigami.Units.smallSpacing

            readonly property var cpu: page.readings.cpu ?? {}
            readonly property var gpu: page.readings.gpu ?? {}
            readonly property var ram: page.readings.ram ?? {}
            readonly property var net: page.readings.net ?? {}
            readonly property var cool: {
                const c = page.readings.cool ?? {};
                const all = [[Ui.Dil.t("Pompa"), c.pump], [typeof c.pump === "number" ? Ui.Dil.t("Radyatör") : Ui.Dil.t("İşlemci fanı"), c.cpu], [Ui.Dil.t("Kasa"), c.case]];
                return all.filter(x => typeof x[1] === "number");
            }
            readonly property var disks: (page.readings.disks ?? []).map(d => ({ad: d.n, isi: (Array.isArray(d.t) ? d.t : [d.t]).filter(t => typeof t === "number")})).filter(d => d.isi.length > 0)
            function diskText(d) {
                return d.ad + " " + d.isi.map(t => page.num(t) + "°").join(" · ");
            }

            Tile {
                title: Ui.Dil.t("İŞLEMCİ")
                big: page.num(parent.cpu.temp)
                unit: "°C"
                line1: Ui.Dil.t("%%1 yük · %2 W").arg(page.num(parent.cpu.load)).arg(page.num(parent.cpu.power))
                line2: page.num(parent.cpu.clock, 1) + " GHz"
            }
            Tile {
                title: Ui.Dil.t("EKRAN KARTI")
                big: page.num(parent.gpu.temp)
                unit: "°C"
                line1: Ui.Dil.t("%%1 yük · %2 W").arg(page.num(parent.gpu.load)).arg(page.num(parent.gpu.power))
                line2: Ui.Dil.t("%1 GB bellek").arg(page.num(parent.gpu.vram, 1))
            }
            Tile {
                title: Ui.Dil.t("BELLEK")
                big: page.num(parent.ram.used, 1)
                unit: "GB"
                line1: (parent.ram.dimm ?? []).map(d => page.num(d.t) + "°").join(" · ")
                line2: ""
            }
            Tile {
                title: Ui.Dil.t("SOĞUTMA")
                big: page.num(parent.cool.length ? parent.cool[0][1] : null)
                unit: Ui.Dil.en ? "rpm" : "dev/dk"
                line1: parent.cool.length ? parent.cool[0][0] : Ui.Dil.t("Fan bilgisi yok")
                line2: parent.cool.slice(1).map(x => x[0] + " " + page.num(x[1])).join(" · ")
            }
            Tile {
                title: Ui.Dil.t("DİSKLER")
                big: page.num(parent.disks.length ? Math.max(...parent.disks[0].isi) : null)
                unit: "°C"
                line1: parent.disks.length ? parent.diskText(parent.disks[0]) : Ui.Dil.t("Bilgi yok")
                line2: parent.disks.slice(1).map(parent.diskText).join(" · ")
            }
            Tile {
                title: Ui.Dil.t("AĞ")
                big: page.num(parent.net.down, 1)
                unit: "Mbit/s ↓"
                line1: page.num(parent.net.up, 1) + " Mbit/s ↑"
                line2: ""
            }
        }

        RowLayout {
            Layout.fillWidth: true
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: Ui.Dil.t("Telefondaki panelin aynısı")
                opacity: 0.6
                elide: Text.ElideRight
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
            }
            PlasmaComponents.ToolButton {
                icon.name: "internet-web-browser"
                text: Ui.Dil.t("Tarayıcıda aç")
                onClicked: Qt.openUrlExternally(page.address + "/")
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
            }
        }
    }

    ColumnLayout {
        anchors.centerIn: parent
        visible: !page.reached
        spacing: Kirigami.Units.largeSpacing
        width: parent.width * 0.8
        Kirigami.Icon {
            Layout.alignment: Qt.AlignHCenter
            source: "utilities-system-monitor"
            Layout.preferredWidth: Kirigami.Units.iconSizes.huge
            Layout.preferredHeight: Kirigami.Units.iconSizes.huge
            opacity: 0.5
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: page.asked ? Ui.Dil.t("Sensör sunucusu yanıt vermiyor.\nsystemctl --user status adareva-sensors") : Ui.Dil.t("Okunuyor…")
            opacity: 0.7
        }
    }
}
