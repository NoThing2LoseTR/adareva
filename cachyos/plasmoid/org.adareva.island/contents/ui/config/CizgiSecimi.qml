import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import ".." as Ui
import "../cizgi.js" as Cizgi

GridLayout {
    id: cizgiler

    property string secili: "cubuk"
    signal secildi(string id)

    columns: 3
    columnSpacing: Kirigami.Units.smallSpacing * 2
    rowSpacing: Kirigami.Units.smallSpacing * 2
    Repeater {
        model: Cizgi.bicimler
        RehberSecenek {
            id: way
            required property var modelData
            Layout.preferredWidth: Kirigami.Units.gridUnit * 9
            Layout.preferredHeight: Kirigami.Units.gridUnit * 4.2
            ad: Ui.Dil.t(modelData.ad)
            secili: cizgiler.secili === modelData.id
            onSecildi: cizgiler.secildi(modelData.id)
            Ui.SoundLine {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                height: Kirigami.Units.gridUnit * 2
                kind: way.modelData.id
                playing: true
                song: "Adareva"
                accent: Kirigami.Theme.highlightColor
                textColor: Kirigami.Theme.textColor
            }
        }
    }
}
