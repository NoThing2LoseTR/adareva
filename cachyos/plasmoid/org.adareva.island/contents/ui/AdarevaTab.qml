import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Item {
    id: tab

    property string icon
    property string title
    property bool checked: false
    property bool dot: false
    property string tint: ""
    property int iconSize: 22
    signal clicked

    readonly property color accent: tint !== "" ? tint : Kirigami.Theme.highlightColor
    readonly property color ink: Kirigami.Theme.textColor

    implicitWidth: iconSize + Math.round(iconSize * 0.75)
    implicitHeight: iconSize + Math.round(iconSize * 0.6)

    Rectangle {
        anchors.fill: parent
        radius: Math.min(height / 2.4, Kirigami.Units.cornerRadius * 2.5)
        color: tab.checked ? Qt.rgba(tab.accent.r, tab.accent.g, tab.accent.b, 0.18) : Qt.rgba(tab.ink.r, tab.ink.g, tab.ink.b, hover.hovered ? 0.09 : 0)
        Behavior on color {
            ColorAnimation {
                duration: Kirigami.Units.shortDuration
            }
        }
    }
    AdarevaIcon {
        anchors.centerIn: parent
        anchors.verticalCenterOffset: tab.checked ? -1 : 0
        width: tab.iconSize
        height: tab.iconSize
        name: tab.icon
        color: tab.checked || tab.tint !== "" ? tab.accent : tab.ink
        opacity: tab.checked || hover.hovered ? 1 : tab.tint !== "" ? 0.88 : 0.72
    }
    Rectangle {
        visible: tab.dot && !tab.checked
        x: parent.width / 2 + tab.iconSize * 0.36
        y: parent.height / 2 - tab.iconSize * 0.56
        width: Math.max(6, Math.round(tab.iconSize * 0.3))
        height: width
        radius: width / 2
        color: "#3b82f6"
    }
    Rectangle {
        visible: tab.checked
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 2
        width: Math.round(tab.iconSize * 0.5)
        height: 2
        radius: 1
        color: tab.accent
    }
    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler {
        onTapped: tab.clicked()
    }
    QQC2.ToolTip.text: tab.title
    QQC2.ToolTip.visible: hover.hovered && tab.title !== ""
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    Accessible.role: Accessible.PageTab
    Accessible.name: tab.title
}
