import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Rectangle {
    id: box

    required property var island
    signal pick

    readonly property var conv: island.converter

    radius: Kirigami.Units.cornerRadius * 2
    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)
    implicitHeight: body.implicitHeight + Kirigami.Units.largeSpacing * 2

    MouseArea {
        id: whole
        anchors.fill: parent
        enabled: box.conv.busy
        hoverEnabled: enabled
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: box.conv.small = false
        Rectangle {
            anchors.fill: parent
            radius: box.radius
            color: box.color
            visible: whole.enabled && whole.containsMouse
        }
    }

    component Small: PlasmaComponents.Label {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.7
        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
    }

    ColumnLayout {
        id: body
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Ui.AdarevaIcon {
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                name: "donustur"
                weight: 2
                opacity: 0.65
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: Ui.Dil.t("DÖNÜŞTÜR")
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                font.weight: Font.Bold
            }
            Ui.AdarevaIcon {
                visible: box.conv.busy
                Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 1.05)
                Layout.preferredHeight: Layout.preferredWidth
                name: "yukari"
            }
        }

        Item {
            id: empty
            visible: !box.conv.busy
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitHeight: emptyBody.implicitHeight + Kirigami.Units.largeSpacing * 2
            readonly property color ink: Kirigami.Theme.textColor
            Shape {
                anchors.fill: parent
                ShapePath {
                    strokeColor: Qt.rgba(empty.ink.r, empty.ink.g, empty.ink.b, 0.22)
                    strokeWidth: 1.5
                    strokeStyle: ShapePath.DashLine
                    dashPattern: [5, 4]
                    fillColor: "transparent"
                    PathRectangle {
                        x: 1
                        y: 1
                        width: empty.width - 2
                        height: empty.height - 2
                        radius: Kirigami.Units.cornerRadius * 2
                    }
                }
            }
            ColumnLayout {
                id: emptyBody
                anchors.centerIn: parent
                width: parent.width - Kirigami.Units.largeSpacing * 2
                spacing: Kirigami.Units.smallSpacing
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    text: Ui.Dil.t("Dosyaları buraya sürükleyin")
                    font.weight: Font.Bold
                }
                Small {
                    horizontalAlignment: Text.AlignHCenter
                    text: box.conv.trouble !== "" ? box.conv.trouble : Ui.Dil.t("Resim, ses, video, belge, arşiv ve daha fazlası; yeni dosya eskisinin yanına kaydedilir.")
                }
                PlasmaComponents.Button {
                    Layout.alignment: Qt.AlignHCenter
                    icon.name: "document-open"
                    text: Ui.Dil.t("Dosya seç…")
                    onClicked: box.pick()
                }
            }
        }

        ColumnLayout {
            visible: box.conv.busy
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: box.conv.lot ? box.conv.lot.ad : ""
                elide: Text.ElideMiddle
                font.weight: Font.Bold
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing * 2
                Small {
                    text: box.conv.step
                }
                Small {
                    Layout.fillWidth: false
                    Layout.alignment: Qt.AlignTop
                    text: Ui.Dil.yuzde(Math.round(box.conv.part * 100))
                }
            }
            PlasmaComponents.ProgressBar {
                Layout.fillWidth: true
                from: 0
                to: 1
                value: box.conv.part
            }
            RowLayout {
                spacing: Kirigami.Units.smallSpacing
                PlasmaComponents.Button {
                    icon.name: "process-stop"
                    text: Ui.Dil.t("Durdur")
                    onClicked: box.conv.stop()
                }
                PlasmaComponents.Button {
                    icon.name: "go-up"
                    text: Ui.Dil.t("Büyüt")
                    onClicked: box.conv.small = false
                }
            }
        }
        Item {
            Layout.fillHeight: true
            visible: box.conv.busy
        }
    }
}
