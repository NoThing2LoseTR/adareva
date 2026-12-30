import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: root

    property var news: ({})
    readonly property color mark: Kirigami.Theme.linkColor
    spacing: Kirigami.Units.largeSpacing

    component Part: ColumnLayout {
        id: part
        property string name
        property var list: []
        visible: list.length > 0
        spacing: Kirigami.Units.smallSpacing * 1.5
        QQC2.Label {
            text: part.name
            color: root.mark
            font.weight: Font.DemiBold
        }
        Repeater {
            model: part.list
            RowLayout {
                required property string modelData
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing
                Rectangle {
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: Math.round((words.font.pixelSize * 1.35 - height) / 2)
                    implicitWidth: 5
                    implicitHeight: 5
                    radius: 2.5
                    color: root.mark
                }
                QQC2.Label {
                    id: words
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    text: parent.modelData
                    wrapMode: Text.Wrap
                }
            }
        }
    }
    Part {
        Layout.fillWidth: true
        name: Dil.t("Yeni gelenler")
        list: root.news.yeni || []
    }
    Part {
        Layout.fillWidth: true
        name: Dil.t("Düzeltilenler")
        list: root.news.duzelen || []
    }
}
