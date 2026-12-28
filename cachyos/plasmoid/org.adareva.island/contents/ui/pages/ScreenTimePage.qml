import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui
import "../sure.js" as Sure

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded
    property var times: ({})
    property string kip: "hafta"
    property int kaydir: 0
    property string day: island.dayKey(new Date())
    readonly property var names: Ui.Dil.en ? ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] : ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"]
    readonly property color accent: "#2ee6e6"

    function show(k) {
        kip = k;
        kaydir = 0;
        day = k === "hafta" ? island.dayKey(new Date()) : "";
        if (!island.oldScreenTimeLoaded) {
            island.loadOldScreenTime();
        }
    }
    function move(by) {
        kaydir += by;
        day = "";
    }
    onShownChanged: {
        if (!shown) {
            show("hafta");
        }
    }

    function refresh() {
        times = Object.assign({}, island.oldScreenTime || {}, JSON.parse(JSON.stringify(island.screenTime || {})));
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
        function onOldScreenTimeChanged() {
            if (page.shown) {
                page.refresh();
            }
        }
    }

    readonly property string today: island.dayKey(page.island.now || new Date())
    readonly property string first: Sure.ilkGun(times)
    readonly property var range: Sure.gunler(kip, kaydir, Sure.gun(today))
    readonly property bool canBack: first !== "" && first < range[0]
    readonly property var bars: {
        if (kip !== "yil") {
            return range.map(k => {
                const d = Sure.gun(k);
                return {key: k, name: k === today ? Ui.Dil.t("Bugün") : names[d.getDay()], front: Sure.toplam(times, [k]), later: k > today};
            });
        }
        const year = range[0].slice(0, 4), out = [];
        for (let m = 0; m < 12; m++) {
            const key = year + "-" + String(m + 1).padStart(2, "0");
            out.push({key: key, name: new Date(2026, m, 1).toLocaleDateString(Ui.Dil.yerel, "MMM"), front: Sure.toplam(times, range.filter(k => k.startsWith(key))), later: key > today.slice(0, 7)});
        }
        return out;
    }
    readonly property real most: Math.max(3600, ...bars.map(d => d.front))
    readonly property var picked: day !== "" ? [day] : range.filter(k => k <= today)
    readonly property real total: Sure.toplam(times, picked)
    readonly property int usedDays: picked.filter(k => Sure.toplam(times, [k]) > 0).length
    readonly property var change: day === "" ? Sure.fark(times, kip, kaydir, Sure.gun(today)) : null
    readonly property var apps: Sure.uygulamalar(times, picked).slice(0, 12)
    readonly property real mostApp: Math.max(60, ...apps.map(a => a.on))
    readonly property string rangeName: {
        const d = Sure.gun(range[0]);
        if (day !== "") {
            return Sure.gun(day).toLocaleDateString(Ui.Dil.yerel, Ui.Dil.en ? "dddd, d MMMM" : "d MMMM dddd");
        }
        if (kip === "yil") {
            return range[0].slice(0, 4);
        }
        if (kip === "ay") {
            return d.toLocaleDateString(Ui.Dil.yerel, "MMMM yyyy");
        }
        return kaydir === 0 ? Ui.Dil.t("Son 7 gün") : d.toLocaleDateString(Ui.Dil.yerel, "d MMM") + " – " + Sure.gun(range[6]).toLocaleDateString(Ui.Dil.yerel, "d MMM");
    }
    function changeText(p) {
        return p === 0 ? Ui.Dil.t("Öncekiyle aynı") : p < 0 ? Ui.Dil.t("%1 daha az").arg(Ui.Dil.yuzde(-p)) : Ui.Dil.t("%1 daha fazla").arg(Ui.Dil.yuzde(p));
    }
    function press(d) {
        if (d.later) {
            return;
        }
        if (kip === "yil") {
            const now = Sure.gun(today), at = Sure.gun(d.key + "-01");
            kip = "ay";
            kaydir = (at.getFullYear() - now.getFullYear()) * 12 + at.getMonth() - now.getMonth();
            day = "";
        } else {
            day = day === d.key ? "" : d.key;
        }
    }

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
            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                Repeater {
                    model: [{kip: "hafta", ad: Ui.Dil.t("7 gün")}, {kip: "ay", ad: Ui.Dil.t("Ay")}, {kip: "yil", ad: Ui.Dil.t("Yıl")}]
                    Rectangle {
                        id: pill
                        required property var modelData
                        readonly property bool on: page.kip === modelData.kip
                        implicitWidth: pillWord.implicitWidth + Kirigami.Units.largeSpacing * 2
                        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.25)
                        radius: height / 2
                        color: Qt.alpha(Kirigami.Theme.textColor, on ? 0.18 : overPill.hovered ? 0.1 : 0.05)
                        PlasmaComponents.Label {
                            id: pillWord
                            anchors.centerIn: parent
                            textFormat: Text.PlainText
                            text: pill.modelData.ad
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                            font.weight: pill.on ? Font.Bold : Font.Normal
                        }
                        TapHandler {
                            onTapped: page.show(pill.modelData.kip)
                        }
                        HoverHandler {
                            id: overPill
                            cursorShape: Qt.PointingHandCursor
                        }
                    }
                }
                Item {
                    Layout.fillWidth: true
                }
                PlasmaComponents.ToolButton {
                    icon.name: "go-previous"
                    enabled: page.canBack
                    onClicked: page.move(-1)
                    implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.25)
                    implicitWidth: implicitHeight
                }
                PlasmaComponents.ToolButton {
                    icon.name: "go-next"
                    enabled: page.kaydir < 0
                    onClicked: page.move(1)
                    implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.25)
                    implicitWidth: implicitHeight
                }
            }
            RowLayout {
                visible: page.kip !== "ay"
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: page.kip === "yil" ? 2 : 4
                Repeater {
                    model: page.kip !== "ay" ? page.bars : []
                    ColumnLayout {
                        id: bar
                        required property var modelData
                        readonly property bool on: page.kip === "yil" || page.day === modelData.key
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
                                radius: Math.min(4, height / 2)
                                color: bar.on && bar.modelData.front > 0 ? page.accent : Qt.alpha(Kirigami.Theme.textColor, bar.modelData.later ? 0.1 : 0.3)
                            }
                            TapHandler {
                                onTapped: page.press(bar.modelData)
                            }
                            HoverHandler {
                                enabled: !bar.modelData.later
                                cursorShape: Qt.PointingHandCursor
                            }
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.alignment: Qt.AlignHCenter
                            text: bar.modelData.name
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * (page.kip === "yil" ? 0.52 : 0.62))
                            font.weight: page.day === bar.modelData.key ? Font.Bold : Font.Normal
                            opacity: page.day === bar.modelData.key ? 1 : 0.7
                        }
                    }
                }
            }
            GridLayout {
                id: month
                visible: page.kip === "ay"
                Layout.fillWidth: true
                Layout.fillHeight: true
                columns: 7
                rowSpacing: 2
                columnSpacing: 2
                readonly property int weekStart: Ui.Dil.yerel.firstDayOfWeek % 7
                readonly property int lead: (Sure.gun(page.range[0]).getDay() - weekStart + 7) % 7
                Repeater {
                    model: 7
                    PlasmaComponents.Label {
                        required property int index
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        horizontalAlignment: Text.AlignHCenter
                        text: page.names[(month.weekStart + index) % 7]
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.52)
                        opacity: 0.6
                    }
                }
                Repeater {
                    model: page.kip === "ay" ? month.lead : 0
                    Item {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                    }
                }
                Repeater {
                    model: page.kip === "ay" ? page.bars : []
                    Rectangle {
                        id: cell
                        required property var modelData
                        required property int index
                        readonly property real part: modelData.front / page.most
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 1
                        Layout.preferredHeight: 1
                        radius: 4
                        color: modelData.front > 0 ? Qt.alpha(page.accent, 0.2 + 0.8 * Math.pow(part, 1.5)) : Qt.alpha(Kirigami.Theme.textColor, modelData.later ? 0 : 0.06)
                        border.width: page.day === modelData.key ? 2 : 0
                        border.color: Kirigami.Theme.textColor
                        PlasmaComponents.Label {
                            anchors.centerIn: parent
                            textFormat: Text.PlainText
                            text: String(cell.index + 1)
                            color: cell.modelData.front > 0 && cell.part > 0.55 ? "#101012" : Kirigami.Theme.textColor
                            opacity: cell.modelData.later ? 0.35 : 1
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.58)
                            font.weight: cell.modelData.key === page.today ? Font.Bold : Font.Normal
                        }
                        TapHandler {
                            onTapped: page.press(cell.modelData)
                        }
                        HoverHandler {
                            enabled: !cell.modelData.later
                            cursorShape: Qt.PointingHandCursor
                        }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: Ui.Dil.t("Ekranda: %1").arg(page.span(page.total))
                    elide: Text.ElideRight
                    font.weight: Font.Bold
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    visible: page.change !== null
                    text: page.change !== null ? page.changeText(page.change) : ""
                    opacity: 0.7
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
                }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                elide: Text.ElideRight
                text: page.rangeName + (page.day === "" && page.usedDays > 0 ? "  ·  " + Ui.Dil.t("günde %1").arg(page.span(page.total / page.usedDays)) : "")
                opacity: 0.7
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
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
                text: page.island.screenTimeLoaded ? page.day !== "" ? Ui.Dil.t("Bu gün için kayıt yok") : Ui.Dil.t("Kayıt yok") : Ui.Dil.t("Adareva servisine ulaşılamadı")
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
