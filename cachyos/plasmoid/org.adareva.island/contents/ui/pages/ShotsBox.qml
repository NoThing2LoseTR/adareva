import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Rectangle {
    id: box

    required property var island

    readonly property bool shown: visible && island.expanded
    property int most: 6
    property int columns: 3

    radius: Kirigami.Units.cornerRadius * 2
    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)
    implicitHeight: body.implicitHeight + Kirigami.Units.largeSpacing * 2

    property bool missing: false
    property var shots: []
    property string shotDir: ""
    function refreshShots() {
        island.api("GET", "/api/ekran-goruntuleri", null, v => {
            if (v) {
                box.shots = v.dosyalar;
                box.shotDir = v.klasor;
            }
        });
    }
    function shoot(kind) {
        island.expanded = false;
        shooting.kind = kind;
        shooting.restart();
    }
    Timer {
        id: shooting
        property string kind: "alan"
        interval: 400
        onTriggered: box.island.run(kind === "alan" ? "spectacle -b -r" : "spectacle -b -m", (code, out, err) => {
            box.refreshShots();
            box.missing = code === 127;
            if (code !== 0) {
                box.island.notify(Ui.Dil.t("Ekran görüntüsü alınamadı"), box.missing ? Ui.Dil.t("Spectacle kurulu değil. Dosyalar sekmesindeki düğmeyle kurulur.") : err, "spectacle");
            }
        })
    }
    onShownChanged: if (shown) refreshShots()
    Component.onCompleted: refreshShots()

    ColumnLayout {
        id: body
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Ui.AdarevaIcon {
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                name: "araclar"
                weight: 2
                opacity: 0.65
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: Ui.Dil.t("EKRAN GÖRÜNTÜSÜ")
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                font.weight: Font.Bold
                elide: Text.ElideRight
            }
            PlasmaComponents.ToolButton {
                icon.name: "folder-open"
                enabled: box.shotDir !== ""
                onClicked: {
                    Qt.openUrlExternally(box.island.fileUrl(box.shotDir));
                    box.island.expanded = false;
                }
                QQC2.ToolTip.text: Ui.Dil.t("Klasörü aç")
                QQC2.ToolTip.visible: hovered
            }
        }
        Ui.PaketKurucu {
            id: kurucu
            visible: false
            api: box.island.api
            onBitti: tamam => box.missing = !tamam
        }
        PlasmaComponents.Button {
            visible: box.missing
            Layout.fillWidth: true
            icon.name: "download"
            enabled: !kurucu.kuruyor
            text: kurucu.kuruyor ? Ui.Dil.t("Kuruluyor…") : Ui.Dil.t("Spectacle'ı kur")
            onClicked: kurucu.kur(["spectacle"])
        }
        PlasmaComponents.Label {
            visible: box.missing && kurucu.neden !== ""
            Layout.fillWidth: true
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            opacity: 0.8
            text: kurucu.neden
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            PlasmaComponents.Button {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                icon.name: "transform-crop"
                text: Ui.Dil.t("Alan")
                onClicked: box.shoot("alan")
            }
            PlasmaComponents.Button {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                icon.name: "video-display"
                text: Ui.Dil.t("Ekran")
                onClicked: box.shoot("ekran")
            }
        }
        GridLayout {
            id: thumbs
            Layout.fillWidth: true
            visible: box.shots.length > 0
            columns: box.columns
            rowSpacing: Kirigami.Units.smallSpacing
            columnSpacing: Kirigami.Units.smallSpacing
            readonly property real cell: Math.max(10, Math.floor((box.width - Kirigami.Units.largeSpacing * 2 - columnSpacing * (columns - 1)) / columns))
            Repeater {
                model: box.shots.slice(0, box.most)
                Rectangle {
                    id: shot
                    required property string modelData
                    Layout.preferredWidth: thumbs.cell
                    Layout.preferredHeight: Math.round(thumbs.cell * 0.5625)
                    radius: Kirigami.Units.cornerRadius
                    color: "black"
                    clip: true
                    Image {
                        anchors.fill: parent
                        source: box.island.fileUrl(shot.modelData)
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        sourceSize.width: 256
                    }
                    Rectangle {
                        anchors.fill: parent
                        radius: parent.radius
                        color: "transparent"
                        border.color: Qt.rgba(1, 1, 1, look.hovered ? 0.6 : 0.1)
                        border.width: 1
                    }
                    TapHandler {
                        onTapped: {
                            Qt.openUrlExternally(box.island.fileUrl(shot.modelData));
                            box.island.expanded = false;
                        }
                    }
                    HoverHandler {
                        id: look
                        cursorShape: Qt.PointingHandCursor
                    }
                }
            }
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.smallSpacing
            visible: box.shots.length === 0
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: Ui.Dil.t("Henüz ekran görüntüsü yok")
            opacity: 0.6
        }
    }
}
