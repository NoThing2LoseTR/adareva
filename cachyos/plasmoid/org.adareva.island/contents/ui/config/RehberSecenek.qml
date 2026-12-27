import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: secenek

    property string ad: ""
    property bool secili: false
    property bool ortala: false
    default property alias resim: picture.data
    signal secildi()

    radius: Kirigami.Units.cornerRadius
    color: secili ? Qt.alpha(Kirigami.Theme.highlightColor, 0.16) : Qt.alpha(Kirigami.Theme.textColor, over.hovered ? 0.1 : 0.05)
    border.width: secili ? 2 : 1
    border.color: secili ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.15)

    Item {
        id: picture
        anchors {
            left: parent.left
            right: parent.right
            top: parent.top
            bottom: name.top
            margins: Kirigami.Units.largeSpacing
        }
    }
    QQC2.Label {
        id: name
        textFormat: Text.PlainText
        anchors {
            left: parent.left
            right: parent.right
            bottom: secenek.ortala ? undefined : parent.bottom
            verticalCenter: secenek.ortala ? parent.verticalCenter : undefined
            margins: Kirigami.Units.smallSpacing * 2
        }
        horizontalAlignment: secenek.ortala ? Text.AlignHCenter : Text.AlignLeft
        text: secenek.ad
        font.weight: secenek.secili ? Font.Bold : Font.Normal
        elide: Text.ElideRight
    }
    HoverHandler {
        id: over
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler {
        onTapped: secenek.secildi()
    }
    activeFocusOnTab: true
    Keys.onSpacePressed: secildi()
    Accessible.role: Accessible.RadioButton
    Accessible.name: ad
    Accessible.checked: secili
    Accessible.onPressAction: secildi()
}
