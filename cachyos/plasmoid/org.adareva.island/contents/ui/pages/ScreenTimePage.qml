import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded
    property var times: ({})
    property string day: island.dayKey(new Date())
    readonly property var names: Ui.Dil.en ? ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] : ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"]

    function refresh() {
        times = JSON.parse(JSON.stringify(island.screenTime || {}));
    }
    Timer {
        interval: 5000
        repeat: true
        running: page.shown
        triggeredOnStart: true
        onTriggered: page.refresh()
    }
    Connections {
        target: page.island
        function onScreenTimeChanged() {
            if (page.shown) {
                page.refresh();
            }
        }
    }

    readonly property var week: {
        const out = [];
        for (let i = 6; i >= 0; i--) {
            const d = new Date();
            d.setDate(d.getDate() - i);
            const key = island.dayKey(d);
            const apps = times[key] || {};
            let front = 0;
            for (const a in apps) {
                front += apps[a][0];
            }
            out.push({key: key, name: i === 0 ? Ui.Dil.t("Bugün") : names[d.getDay()], front: front});
        }
        return out;
    }
    readonly property real most: Math.max(3600, ...week.map(d => d.front))
    readonly property var apps: {
        const today = times[day] || {};
        return Object.keys(today).map(a => ({ad: a, on: today[a][0], arka: today[a][1]})).sort((a, b) => b.on - a.on || b.arka - a.arka).slice(0, 12);
    }
    readonly property real mostApp: Math.max(60, ...apps.map(a => a.on))

    function span(sec) {
        const m = Math.round(sec / 60);
        if (m < 1) {
            return sec > 0 ? Ui.Dil.t("1 dk'dan az") : "–";
        }
        const h = Math.floor(m / 60);
        return h > 0 ? Ui.Dil.t("%1 sa %2 dk").arg(h).arg(m % 60) : Ui.Dil.t("%1 dk").arg(m);
    }

    RowLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.largeSpacing
        visible: Plasmoid.configuration.ekranSuresiAcik

        ColumnLayout {
            Layout.fillWidth: false
            Layout.preferredWidth: Math.round(page.width * 0.48)
            Layout.fillHeight: true
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.t("SON 7 GÜN")
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                font.weight: Font.Bold
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 4
                Repeater {
                    model: page.week
                    ColumnLayout {
                        id: bar
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        Layout.fillHeight: true
                        spacing: 2
                        Item {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Rectangle {
                                anchors.bottom: parent.bottom
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: parent.width * 0.7
                                height: Math.max(3, parent.height * bar.modelData.front / page.most)
                                radius: 4
                                color: page.day === bar.modelData.key ? "#2ee6e6" : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.3)
                            }
                            TapHandler {
                                onTapped: page.day = bar.modelData.key
                            }
                            HoverHandler {
                                cursorShape: Qt.PointingHandCursor
                            }
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.alignment: Qt.AlignHCenter
                            text: bar.modelData.name
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                            font.weight: page.day === bar.modelData.key ? Font.Bold : Font.Normal
                            opacity: page.day === bar.modelData.key ? 1 : 0.7
                        }
                    }
                }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.t("Ekranda: %1").arg(page.span((page.week.find(d => d.key === page.day) || {front: 0}).front))
                font.weight: Font.Bold
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.t("UYGULAMALAR")
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                font.weight: Font.Bold
            }
            PlasmaComponents.ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: page.apps.length > 0
                ListView {
                    model: page.apps
                    clip: true
                    spacing: Kirigami.Units.smallSpacing
                    delegate: ColumnLayout {
                        id: app
                        required property var modelData
                        width: ListView.view.width
                        spacing: 1
                        RowLayout {
                            Layout.fillWidth: true
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: app.modelData.ad
                                elide: Text.ElideRight
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                text: page.span(app.modelData.on)
                                font.weight: Font.Bold
                            }
                        }
                        Rectangle {
                            Layout.preferredWidth: Math.max(3, (parent.width) * app.modelData.on / page.mostApp)
                            implicitHeight: 4
                            radius: 2
                            color: "#2ee6e6"
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            visible: app.modelData.arka >= 60
                            text: Ui.Dil.t("arkada açık: %1").arg(page.span(app.modelData.arka))
                            opacity: 0.6
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
                        }
                    }
                }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: page.apps.length === 0
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                wrapMode: Text.Wrap
                text: page.island.screenTimeLoaded ? Ui.Dil.t("Bu gün için kayıt yok") : Ui.Dil.t("Adareva servisine ulaşılamadı")
                opacity: 0.7
            }
        }
    }

    ColumnLayout {
        anchors.centerIn: parent
        width: parent.width * 0.8
        visible: !Plasmoid.configuration.ekranSuresiAcik
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: Ui.Dil.t("Ekran süresi sayılmıyor.")
        }
        PlasmaComponents.Button {
            Layout.alignment: Qt.AlignHCenter
            text: Ui.Dil.t("Saymaya başla")
            onClicked: Plasmoid.configuration.ekranSuresiAcik = true
        }
    }
}
