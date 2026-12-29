import QtQuick
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Rectangle {
    id: tile

    required property var offer
    property bool lit: false
    signal clicked

    readonly property color ink: Kirigami.Theme.textColor
    readonly property color accent: Kirigami.Theme.highlightColor
    readonly property real gu: Kirigami.Units.gridUnit

    radius: Kirigami.Units.cornerRadius * 1.6
    color: lit ? Qt.rgba(accent.r, accent.g, accent.b, 0.3) : Qt.rgba(ink.r, ink.g, ink.b, hover.hovered ? 0.13 : 0.06)
    border.width: lit ? 2 : 0
    border.color: accent

    AdarevaIcon {
        id: mark
        anchors.verticalCenter: parent.verticalCenter
        x: Math.round(tile.gu * 0.55)
        width: Math.round(tile.gu * 1.05)
        height: width
        name: tile.offer.simge
        color: tile.accent
    }
    Column {
        anchors.verticalCenter: parent.verticalCenter
        x: mark.x + mark.width + Math.round(tile.gu * 0.45)
        width: tile.width - x - Math.round(tile.gu * (fetch.visible ? 1.1 : 0.4))
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            width: parent.width
            text: tile.offer.ad
            wrapMode: Text.Wrap
            maximumLineCount: tile.offer.alt !== "" ? 1 : 2
            elide: Text.ElideRight
            lineHeight: 0.95
            font.pixelSize: Math.round(tile.gu * 0.72)
            font.weight: Font.DemiBold
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            width: parent.width
            visible: text !== ""
            text: tile.offer.alt
            opacity: 0.65
            font.pixelSize: Math.round(tile.gu * 0.6)
        }
    }
    AdarevaIcon {
        id: fetch
        visible: tile.offer.gerek.length > 0
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: Kirigami.Units.smallSpacing
        width: Math.round(tile.gu * 0.75)
        height: width
        name: "indir"
        weight: 2
        opacity: 0.65
    }
    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler {
        onTapped: tile.clicked()
    }
    Accessible.role: Accessible.Button
    Accessible.name: tile.offer.ad
}
