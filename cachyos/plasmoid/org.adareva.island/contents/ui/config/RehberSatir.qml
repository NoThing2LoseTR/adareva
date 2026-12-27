import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: satir

    property string simge: ""
    property string ad: ""
    property string aciklama: ""
    default property alias sagdaki: right.data

    Layout.fillWidth: true
    implicitWidth: Kirigami.Units.gridUnit * 24
    implicitHeight: line.implicitHeight + Kirigami.Units.largeSpacing * 2
    radius: Kirigami.Units.cornerRadius
    color: Qt.alpha(Kirigami.Theme.textColor, 0.05)
    border.width: 1
    border.color: Qt.alpha(Kirigami.Theme.textColor, 0.1)

    RowLayout {
        id: line
        anchors {
            left: parent.left
            right: parent.right
            verticalCenter: parent.verticalCenter
            leftMargin: Kirigami.Units.largeSpacing
            rightMargin: Kirigami.Units.largeSpacing
        }
        spacing: Kirigami.Units.largeSpacing
        Kirigami.Icon {
            visible: satir.simge !== ""
            source: satir.simge
            Layout.preferredWidth: Kirigami.Units.iconSizes.medium
            Layout.preferredHeight: Kirigami.Units.iconSizes.medium
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            QQC2.Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.weight: Font.DemiBold
                text: satir.ad
            }
            QQC2.Label {
                Layout.fillWidth: true
                visible: text !== ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                opacity: 0.7
                text: satir.aciklama
            }
        }
        RowLayout {
            id: right
        }
    }
}
