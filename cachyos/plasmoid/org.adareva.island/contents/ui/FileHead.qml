import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

RowLayout {
    id: head

    required property var island
    property var lot: null

    readonly property string first: lot && lot.dosyalar.length ? lot.dosyalar[0] : ""
    readonly property bool pictured: /\.(png|jpe?g|jfif|bmp|gif|tiff?|webp|heic|heif|avif|mp4|mkv|webm|mov|m4v|avi|wmv|mpe?g|ogv|ts)$/i.test(first)

    spacing: Math.round(Kirigami.Units.gridUnit * 0.6)

    Item {
        Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 2.4)
        Layout.preferredHeight: Layout.preferredWidth
        Image {
            id: picture
            anchors.fill: parent
            visible: status === Image.Ready
            source: head.pictured ? head.island.thumb(head.first) : ""
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            sourceSize.width: 160
        }
        Rectangle {
            anchors.fill: parent
            visible: !picture.visible
            radius: Kirigami.Units.cornerRadius * 1.6
            color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.07)
            AdarevaIcon {
                anchors.centerIn: parent
                width: Math.round(parent.width * 0.56)
                height: width
                name: head.lot ? head.lot.simge : "notlar"
                opacity: 0.7
            }
        }
    }
    ColumnLayout {
        Layout.fillWidth: true
        spacing: 0
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            text: head.lot ? head.lot.ad : Dil.t("Bakılıyor…")
            elide: Text.ElideMiddle
            font.weight: Font.Bold
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.82)
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: text !== ""
            text: head.lot ? [head.lot.bicim, head.lot.boyut].filter(t => t !== "").join("  ·  ") : ""
            elide: Text.ElideRight
            opacity: 0.65
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
        }
    }
}
