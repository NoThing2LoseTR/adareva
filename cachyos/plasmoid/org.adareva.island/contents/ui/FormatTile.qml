import QtQuick
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Rectangle {
    id: tile

    property string label
    property string ending: ""
    property bool fetched: false
    property bool lit: false
    signal clicked

    readonly property color ink: Kirigami.Theme.textColor
    readonly property color accent: Kirigami.Theme.highlightColor

    radius: Kirigami.Units.cornerRadius * 1.6
    color: lit ? Qt.rgba(accent.r, accent.g, accent.b, 0.3) : Qt.rgba(ink.r, ink.g, ink.b, hover.hovered ? 0.13 : 0.06)
    border.width: lit ? 2 : 0
    border.color: accent

    Column {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.smallSpacing * 2
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: tile.label
            elide: Text.ElideRight
            fontSizeMode: Text.HorizontalFit
            minimumPixelSize: Math.round(Kirigami.Units.gridUnit * 0.55)
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.78)
            font.weight: Font.DemiBold
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            width: parent.width
            visible: tile.ending !== ""
            horizontalAlignment: Text.AlignHCenter
            text: "." + tile.ending
            opacity: 0.65
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.6)
        }
    }
    AdarevaIcon {
        visible: tile.fetched
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: Kirigami.Units.smallSpacing
        width: Math.round(Kirigami.Units.gridUnit * 0.75)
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
    Accessible.name: tile.label
}
