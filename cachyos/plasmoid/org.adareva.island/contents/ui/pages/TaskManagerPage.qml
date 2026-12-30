import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded
    property var apps: []
    property var totals: ({})
    property var ending: ({})

    function refresh() {
        island.api("GET", "/api/surecler", null, v => {
            if (v) {
                page.apps = v.uygulamalar;
            }
        });
        island.api("GET", "/sensors.json", null, v => {
            if (v) {
                page.totals = v;
            }
        });
    }
    Timer {
        interval: 2000
        repeat: true
        running: page.shown
        triggeredOnStart: true
        onTriggered: page.refresh()
    }
    function size(bytes) {
        const mb = bytes / 1048576;
        return mb >= 1024 ? (mb / 1024).toLocaleString(Ui.Dil.yerel, "f", 1) + " GB" : Math.round(mb) + " MB";
    }
    function end(app, force) {
        const e = Object.assign({}, ending);
        e[app.ad] = force ? "zorla" : "kibar";
        ending = e;
        island.api("POST", "/api/surecler/kapat", {pidler: app.pidler, zorla: force});
        check.app = app;
        check.restart();
    }
    Timer {
        id: check
        property var app: null
        interval: 3000
        onTriggered: page.island.api("POST", "/api/surecler/canli", {pidler: app.pidler}, v => {
            const e = Object.assign({}, page.ending);
            if (v && v.kalan > 0) {
                e[app.ad] = "zorla gerek";
            } else {
                delete e[app.ad];
            }
            page.ending = e;
            page.refresh();
        })
    }

    component Stat: Rectangle {
        id: stat
        property string title
        property string value
        property string note: ""
        property real part: 0
        Layout.fillWidth: true
        implicitHeight: col.implicitHeight + Kirigami.Units.smallSpacing * 2
        radius: Kirigami.Units.cornerRadius
        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)
        ColumnLayout {
            id: col
            anchors.fill: parent
            anchors.margins: Kirigami.Units.smallSpacing
            spacing: 1
            RowLayout {
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: stat.title
                    opacity: 0.65
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
                    font.weight: Font.Bold
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    text: stat.value
                    font.weight: Font.Bold
                }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                visible: stat.note !== ""
                text: stat.note
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
            }
            PlasmaComponents.ProgressBar {
                Layout.fillWidth: true
                from: 0
                to: 1
                value: Math.max(0, Math.min(1, stat.part))
            }
        }
    }
    function percent(v) {
        return Ui.Dil.yuzde(Math.round(v));
    }
    function one(v, unit) {
        return v === undefined || v === null ? "" : v.toLocaleString(Ui.Dil.yerel, "f", v >= 100 ? 0 : 1) + unit;
    }

    RowLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.largeSpacing

        ColumnLayout {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 10
            Layout.maximumWidth: Kirigami.Units.gridUnit * 10
            Layout.fillHeight: true
            spacing: Kirigami.Units.smallSpacing
            Stat {
                readonly property var c: page.totals.cpu || {}
                title: Ui.Dil.t("İŞLEMCİ")
                value: c.load !== undefined ? page.percent(c.load) : "–"
                note: [page.one(c.temp, " °C"), page.one(c.power, " W"), page.one(c.clock, " GHz")].filter(s => s !== "").join(" · ")
                part: (c.load || 0) / 100
            }
            Stat {
                readonly property var r: page.totals.ram || {}
                readonly property real full: (page.totals.pc || {}).ram || 0
                title: Ui.Dil.t("BELLEK")
                value: r.used !== undefined ? page.one(r.used, " GB") : "–"
                note: r.used !== undefined && full > 0 ? Ui.Dil.t("%1 GB'ın %%2'i").arg(Math.round(full)).arg(Math.round(r.used / full * 100)) : ""
                part: full > 0 ? (r.used || 0) / full : 0
            }
            Stat {
                readonly property var g: page.totals.gpu || {}
                title: Ui.Dil.t("EKRAN KARTI")
                value: g.load !== undefined ? page.percent(g.load) : "–"
                note: [page.one(g.temp, " °C"), page.one(g.power, " W"), g.vram !== undefined ? Ui.Dil.t("%1 GB bellek").arg(page.one(g.vram, "")) : ""].filter(s => s !== "").join(" · ")
                part: (g.load || 0) / 100
            }
            Stat {
                readonly property var n: page.totals.net || {}
                title: Ui.Dil.t("AĞ")
                value: n.down !== undefined ? "↓ " + Ui.Dil.t("%1 MB/sn").arg(page.one(n.down, "")) : "–"
                note: n.up !== undefined ? "↑ " + Ui.Dil.t("%1 MB/sn").arg(page.one(n.up, "")) : ""
                part: Math.min(1, (n.down || 0) / 120)
            }
            Item {
                Layout.fillHeight: true
            }
            PlasmaComponents.Button {
                Layout.fillWidth: true
                icon.name: "view-history"
                text: Ui.Dil.t("Geçmiş")
                onClicked: page.island.openPast()
                QQC2.ToolTip.text: Ui.Dil.t("Bilgisayarı neyin yorduğunu geriye gidip görün")
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
            PlasmaComponents.Button {
                Layout.fillWidth: true
                readonly property var app: page.island.tabApp("gorev")
                visible: app !== null
                icon.name: "utilities-system-monitor"
                text: Ui.Dil.t("Görev Yöneticisi")
                onClicked: page.island.openTabApp("gorev")
                QQC2.ToolTip.text: app ? Ui.Dil.t("%1 açılır").arg(app.ad) : ""
                QQC2.ToolTip.visible: hovered
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 2

            RowLayout {
                Layout.fillWidth: true
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: Ui.Dil.t("UYGULAMALAR") + (page.apps.length ? " · " + page.apps.length : "")
                    opacity: 0.65
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
                    font.weight: Font.Bold
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                    horizontalAlignment: Text.AlignRight
                    text: Ui.Dil.t("İŞLEMCİ")
                    opacity: 0.65
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
                    font.weight: Font.Bold
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 3.5
                    horizontalAlignment: Text.AlignRight
                    text: Ui.Dil.t("BELLEK")
                    opacity: 0.65
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
                    font.weight: Font.Bold
                }
                Item {
                    Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                }
            }

            PlasmaComponents.ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                ListView {
                    model: page.apps
                    clip: true
                    spacing: 0
                    delegate: Rectangle {
                        id: row
                        required property var modelData
                        readonly property string state2: page.ending[modelData.ad] || ""
                        width: ListView.view.width
                        height: Math.round(Kirigami.Units.gridUnit * 1.35)
                        radius: Kirigami.Units.cornerRadius
                        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, hover.hovered ? 0.09 : 0.0)
                        HoverHandler {
                            id: hover
                        }
                        Rectangle {
                            anchors.left: parent.left
                            anchors.bottom: parent.bottom
                            height: 2
                            radius: 1
                            width: parent.width * Math.min(1, row.modelData.cpu / 100)
                            color: row.modelData.cpu > 50 ? "#f5b942" : Kirigami.Theme.highlightColor
                            opacity: 0.6
                        }
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.smallSpacing
                            Kirigami.Icon {
                                source: row.modelData.simge
                                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: row.modelData.ad + (row.modelData.pidler.length > 1 ? "  (" + row.modelData.pidler.length + ")" : "")
                                elide: Text.ElideRight
                            }
                            PlasmaComponents.ToolButton {
                                visible: row.state2 !== ""
                                enabled: row.state2 === "zorla gerek"
                                text: row.state2 === "zorla gerek" ? Ui.Dil.t("Zorla kapat") : Ui.Dil.t("Kapatılıyor…")
                                icon.name: row.state2 === "zorla gerek" ? "process-stop" : ""
                                onClicked: page.end(row.modelData, true)
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                                horizontalAlignment: Text.AlignRight
                                text: Ui.Dil.yuzde(row.modelData.cpu.toLocaleString(Ui.Dil.yerel, "f", 1))
                                color: row.modelData.cpu > 50 ? "#f5b942" : Kirigami.Theme.textColor
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.preferredWidth: Kirigami.Units.gridUnit * 3.5
                                horizontalAlignment: Text.AlignRight
                                text: page.size(row.modelData.bellek)
                            }
                            Item {
                                Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                                Layout.fillHeight: true
                                PlasmaComponents.ToolButton {
                                    anchors.centerIn: parent
                                    width: parent.width
                                    height: parent.height
                                    visible: !row.modelData.korumali && hover.hovered && row.state2 === ""
                                    icon.name: "process-stop"
                                    onClicked: page.end(row.modelData, false)
                                    QQC2.ToolTip.text: Ui.Dil.t("Sonlandır")
                                    QQC2.ToolTip.visible: hovered
                                }
                            }
                        }
                    }
                }
            }

            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                visible: page.apps.length === 0
                horizontalAlignment: Text.AlignHCenter
                text: page.island.serverUp ? Ui.Dil.t("Okunuyor…") : Ui.Dil.t("Adareva servisi çalışmıyor (systemctl --user status adareva-sensors)")
                opacity: 0.7
            }
        }
    }
}
