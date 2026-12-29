import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: win

    required property var island
    signal pick

    readonly property var conv: island.converter
    readonly property real gu: Kirigami.Units.gridUnit
    readonly property real gap: Math.round(gu * 0.4)
    readonly property bool choosing: conv.mode === "hazir"

    implicitHeight: choosing ? head.height + (alarm.visible ? alarm.height + gap * 2 : 0) + list.height + foot.height + gap * 4 : Math.round(gu * 15)

    readonly property var usual: conv.offers.filter(o => o.onde && !o.is)
    readonly property var tasks: conv.offers.filter(o => o.is && o.onde)
    readonly property var otherTasks: conv.offers.filter(o => o.is && !o.onde)
    readonly property var groups: {
        const out = [];
        for (const o of conv.offers) {
            if (o.onde || o.is) {
                continue;
            }
            const last = out.length ? out[out.length - 1] : null;
            if (last && last[0] === o.grup) {
                last[1].push(o);
            } else {
                out.push([o.grup, [o]]);
            }
        }
        return out;
    }

    component Small: PlasmaComponents.Label {
        textFormat: Text.PlainText
        opacity: 0.65
        font.pixelSize: Math.round(win.gu * 0.68)
    }
    component Heading: PlasmaComponents.Label {
        textFormat: Text.PlainText
        opacity: 0.65
        font.pixelSize: Math.round(win.gu * 0.68)
        font.weight: Font.Bold
    }
    component Chips: Flow {
        id: chips
        property var offers: []
        spacing: win.gap
        Repeater {
            model: chips.offers
            Rectangle {
                id: chip
                required property var modelData
                width: chipRow.width + Math.round(win.gu * 1.1)
                height: Math.round(win.gu * 1.55)
                radius: height / 2
                color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, chipHover.hovered ? 0.14 : 0.07)
                Row {
                    id: chipRow
                    anchors.centerIn: parent
                    spacing: Kirigami.Units.smallSpacing
                    Ui.AdarevaIcon {
                        visible: chip.modelData.gerek.length > 0
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.round(win.gu * 0.72)
                        height: width
                        name: "indir"
                        weight: 2
                        opacity: 0.7
                    }
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        anchors.verticalCenter: parent.verticalCenter
                        text: chip.modelData.uzanti ? chip.modelData.ad + " (" + chip.modelData.uzanti.toUpperCase() + ")" : chip.modelData.ad
                        font.pixelSize: Math.round(win.gu * 0.7)
                    }
                }
                HoverHandler {
                    id: chipHover
                    cursorShape: Qt.PointingHandCursor
                }
                TapHandler {
                    onTapped: win.conv.choose(chip.modelData)
                }
            }
        }
    }
    component Corner: Item {
        id: corner
        property string icon
        property string tip
        signal clicked
        implicitWidth: Math.round(win.gu * 1.6)
        implicitHeight: implicitWidth
        Rectangle {
            anchors.fill: parent
            radius: height / 2
            color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, cornerHover.hovered ? 0.12 : 0)
        }
        Ui.AdarevaIcon {
            anchors.centerIn: parent
            width: Math.round(win.gu * 1.05)
            height: width
            name: corner.icon
        }
        HoverHandler {
            id: cornerHover
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            onTapped: corner.clicked()
        }
        QQC2.ToolTip.text: corner.tip
        QQC2.ToolTip.visible: cornerHover.hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
    component Middle: ColumnLayout {
        id: middle
        property string icon: ""
        property string title
        property string detail: ""
        anchors.centerIn: parent
        anchors.verticalCenterOffset: Math.round(win.gu * 0.8)
        width: Math.min(parent.width, Math.round(win.gu * 27))
        spacing: Kirigami.Units.smallSpacing
        Ui.AdarevaIcon {
            visible: middle.icon !== ""
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: Math.round(win.gu * 1.9)
            Layout.preferredHeight: Layout.preferredWidth
            name: middle.icon
            color: Kirigami.Theme.highlightColor
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideMiddle
            text: middle.title
            font.weight: Font.Bold
            font.pixelSize: Math.round(win.gu * 0.88)
        }
        Small {
            Layout.fillWidth: true
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: middle.detail
        }
    }

    RowLayout {
        id: head
        width: parent.width
        spacing: Kirigami.Units.smallSpacing
        Ui.FileHead {
            Layout.fillWidth: true
            island: win.island
            lot: win.conv.lot
        }
        PlasmaComponents.Button {
            visible: win.choosing
            Layout.alignment: Qt.AlignTop
            icon.name: "document-open"
            text: Ui.Dil.t("Başka dosyalar")
            onClicked: win.pick()
        }
        Corner {
            Layout.alignment: Qt.AlignTop
            icon: win.conv.busy ? "asagi" : "kapat"
            tip: win.conv.busy ? Ui.Dil.t("Küçült") : Ui.Dil.t("Kapat")
            onClicked: win.conv.busy ? win.conv.small = true : win.conv.clear()
        }
    }

    Rectangle {
        id: alarm
        readonly property color ink: Kirigami.Theme.neutralTextColor
        visible: win.choosing && win.conv.trouble !== ""
        anchors.top: head.bottom
        anchors.topMargin: win.gap * 2
        width: parent.width
        height: alarmText.implicitHeight + win.gap * 2
        radius: Kirigami.Units.cornerRadius * 1.6
        color: Qt.rgba(ink.r, ink.g, ink.b, 0.16)
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            id: alarmText
            anchors.verticalCenter: parent.verticalCenter
            x: win.gap * 1.5
            width: parent.width - win.gap * 3
            wrapMode: Text.Wrap
            text: Ui.Dil.t("Olmadı: %1").arg(win.conv.trouble)
            font.pixelSize: Math.round(win.gu * 0.72)
        }
    }

    Flickable {
        id: flick
        visible: win.choosing
        anchors.top: alarm.visible ? alarm.bottom : head.bottom
        anchors.topMargin: win.gap * 2
        anchors.bottom: foot.top
        anchors.bottomMargin: win.gap
        width: parent.width
        clip: true
        contentHeight: list.height
        boundsBehavior: Flickable.StopAtBounds
        PlasmaComponents.ScrollBar.vertical: PlasmaComponents.ScrollBar {}

        Column {
            id: list
            width: flick.width
            spacing: win.gap * 2

            Column {
                visible: win.usual.length > 0
                width: parent.width
                spacing: win.gap
                Heading {
                    visible: win.tasks.length > 0
                    text: Ui.Dil.buyuk(Ui.Dil.t("Neye dönüşsün"))
                }
                Grid {
                    id: tiles
                    width: parent.width
                    columns: Math.max(1, Math.floor((width + win.gap) / (win.gu * 5.2 + win.gap)))
                    spacing: win.gap
                    readonly property real cell: (width + win.gap) / columns - win.gap
                    Repeater {
                        model: win.choosing ? win.usual : []
                        Ui.FormatTile {
                            required property var modelData
                            width: tiles.cell
                            height: Math.round(win.gu * 2.3)
                            label: modelData.ad
                            ending: modelData.uzanti || ""
                            fetched: modelData.gerek.length > 0
                            onClicked: win.conv.choose(modelData)
                        }
                    }
                }
            }
            Column {
                visible: win.tasks.length + win.otherTasks.length > 0
                width: parent.width
                spacing: win.gap
                Heading {
                    text: Ui.Dil.buyuk(Ui.Dil.t("Ya da şunu yap"))
                }
                Grid {
                    id: taskTiles
                    visible: win.tasks.length > 0
                    width: parent.width
                    columns: Math.max(1, Math.floor((width + win.gap) / (win.gu * 7.6 + win.gap)))
                    spacing: win.gap
                    readonly property real cell: (width + win.gap) / columns - win.gap
                    Repeater {
                        model: win.choosing ? win.tasks : []
                        Ui.TaskTile {
                            required property var modelData
                            offer: modelData
                            width: taskTiles.cell
                            height: Math.round(win.gu * 2.3)
                            onClicked: win.conv.choose(modelData)
                        }
                    }
                }
                Chips {
                    visible: offers.length > 0
                    width: parent.width
                    offers: win.choosing ? win.otherTasks : []
                }
            }
            Repeater {
                model: win.choosing ? win.groups : []
                Column {
                    id: group
                    required property var modelData
                    width: list.width
                    spacing: win.gap
                    Heading {
                        text: Ui.Dil.buyuk(group.modelData[0])
                    }
                    Chips {
                        width: parent.width
                        offers: group.modelData[1]
                    }
                }
            }
        }
    }
    RowLayout {
        id: foot
        visible: win.choosing
        anchors.bottom: parent.bottom
        width: parent.width
        spacing: Kirigami.Units.smallSpacing
        Small {
            Layout.fillWidth: true
            elide: Text.ElideRight
            text: win.conv.lot && win.conv.lot.indirme > 0 ? Ui.Dil.t("İlk seferde dönüştürücü bir kez indirilir: %1 MB").arg(win.conv.lot.indirme)
                : Ui.Dil.t("Yeni dosya eskisinin yanına kaydedilir; eski dosya olduğu gibi kalır")
        }
        Ui.AdarevaIcon {
            visible: legend.visible
            Layout.preferredWidth: Math.round(win.gu * 0.72)
            Layout.preferredHeight: Layout.preferredWidth
            name: "indir"
            weight: 2
            opacity: 0.65
        }
        Small {
            id: legend
            visible: win.conv.offers.some(o => o.gerek.length > 0)
            text: Ui.Dil.t("bir indirme daha gerekir")
        }
    }

    Middle {
        visible: win.conv.mode === "bakiliyor"
        title: Ui.Dil.t("Bakılıyor…")
    }

    Middle {
        id: asking
        visible: win.conv.mode === "soruyor"
        readonly property var needs: win.conv.chosen ? win.conv.chosen.gerek : []
        readonly property bool packages: win.conv.toInstall.length > 0
        icon: "indir"
        title: Ui.Dil.t("%1 için %2 gerekiyor").arg(win.conv.chosen ? win.conv.chosen.ad : "").arg(needs.map(g => g.ad).join(" + "))
        detail: win.conv.trouble !== "" ? win.conv.trouble
            : win.conv.installing ? Ui.Dil.t("Kuruluyor… Sorulursa parolanızı girin; bitince iş kendiliğinden başlar.")
            : packages ? Ui.Dil.t("CachyOS'un paketlerinden bir kez kurulur. Açılan pencere parolanızı sorar; kurulunca iş kendiliğinden başlar.")
            : Ui.Dil.t("Bir kez indirilir (%1 MB), sonra hep hazır olur.").arg(win.conv.toFetch)
        Flow {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing * 2
            PlasmaComponents.Button {
                icon.name: "download"
                text: asking.packages ? Ui.Dil.t("Kur") : win.conv.doing ? Ui.Dil.t("İndir ve sürdür") : Ui.Dil.t("İndir ve dönüştür")
                enabled: !win.conv.installing
                onClicked: asking.packages ? win.conv.install() : win.conv.start()
            }
            PlasmaComponents.Button {
                visible: asking.packages && win.conv.trouble !== ""
                icon.name: "utilities-terminal"
                text: Ui.Dil.t("Terminalde kur")
                onClicked: win.conv.installInTerminal()
            }
            PlasmaComponents.Button {
                text: win.conv.doing ? Ui.Dil.t("Başka bir şey seç") : Ui.Dil.t("Başka bir biçim seç")
                onClicked: win.conv.again()
            }
        }
    }

    Middle {
        visible: win.conv.busy
        title: win.conv.step
        detail: Ui.Dil.yuzde(Math.round(win.conv.part * 100))
        PlasmaComponents.ProgressBar {
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.smallSpacing
            from: 0
            to: 1
            value: win.conv.part
        }
        PlasmaComponents.Button {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: Kirigami.Units.largeSpacing
            icon.name: "process-stop"
            text: Ui.Dil.t("Durdur")
            onClicked: win.conv.stop()
        }
    }

    Middle {
        id: ready
        visible: win.conv.mode === "bitti"
        readonly property string first: win.conv.made.length ? win.conv.made[0] : ""
        icon: "onay"
        title: win.conv.madeText()
        detail: win.conv.note !== "" ? win.conv.note : win.conv.sizes !== "" ? win.conv.sizes : Ui.Dil.t("Eski dosyanın yanına kaydedildi; eski dosya değişmedi")
        Rectangle {
            id: result
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.largeSpacing
            implicitHeight: Math.round(win.gu * 2.8)
            radius: Kirigami.Units.cornerRadius * 2
            color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, resultHover.hovered ? 0.11 : 0.06)
            RowLayout {
                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.largeSpacing
                Ui.AdarevaIcon {
                    Layout.preferredWidth: Math.round(win.gu * 1.4)
                    Layout.preferredHeight: Layout.preferredWidth
                    name: "notlar"
                    opacity: 0.75
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        text: win.conv.name(ready.first)
                        elide: Text.ElideMiddle
                        font.weight: Font.DemiBold
                        font.pixelSize: Math.round(win.gu * 0.75)
                    }
                    Small {
                        Layout.fillWidth: true
                        text: Ui.Dil.t("Tutup istediğiniz yere sürükleyin")
                        elide: Text.ElideRight
                    }
                }
            }
            HoverHandler {
                id: resultHover
                cursorShape: Qt.OpenHandCursor
            }
            Item {
                id: dragged
                width: parent.width
                height: parent.height
                Drag.active: mouse.drag.active
                Drag.dragType: Drag.Automatic
                Drag.supportedActions: Qt.CopyAction | Qt.MoveAction | Qt.LinkAction
                Drag.mimeData: {"text/uri-list": win.conv.made.map(p => win.island.fileUrl(p)).join("\r\n") + "\r\n"}
            }
            MouseArea {
                id: mouse
                anchors.fill: parent
                drag.target: dragged
                onReleased: {
                    dragged.x = 0;
                    dragged.y = 0;
                }
                onDoubleClicked: win.openMade()
            }
        }
        Flow {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: Kirigami.Units.smallSpacing
            spacing: Kirigami.Units.smallSpacing
            PlasmaComponents.Button {
                icon.name: "document-open"
                text: Ui.Dil.t("Aç")
                onClicked: win.openMade()
            }
            PlasmaComponents.Button {
                icon.name: "folder-open"
                text: Ui.Dil.t("Göster")
                onClicked: {
                    win.island.showInFolder(ready.first);
                    win.island.expanded = false;
                }
            }
            PlasmaComponents.Button {
                icon.name: "bookmark-new"
                text: Ui.Dil.t("Rafta tut")
                onClicked: {
                    win.island.addToShelf(win.conv.made.map(p => win.island.fileUrl(p)));
                    win.conv.clear();
                }
            }
            PlasmaComponents.Button {
                icon.name: "document-export"
                text: win.conv.doing ? Ui.Dil.t("Başka bir şey yap") : Ui.Dil.t("Başka biçim")
                onClicked: win.conv.again()
            }
        }
    }
    function openMade() {
        Qt.openUrlExternally(island.fileUrl(ready.first));
        island.expanded = false;
    }
}
