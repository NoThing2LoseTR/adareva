import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property bool converting: island.converter.windowOpen
    readonly property real wantedHeight: (converting ? window.implicitHeight : column.implicitHeight) + Kirigami.Units.smallSpacing * 2

    function pickFiles() {
        island.dialogUp = true;
        picker.open();
    }
    FileDialog {
        id: picker
        title: Ui.Dil.t("Dönüştürülecek dosyalar")
        fileMode: FileDialog.OpenFiles
        onAccepted: {
            page.island.dialogUp = false;
            page.island.expanded = true;
            page.island.converter.take(selectedFiles);
        }
        onRejected: page.island.dialogUp = false
    }

    ColumnLayout {
        id: column
        visible: !page.converting
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            ShotsBox {
                island: page.island
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
            }
            ConvertBox {
                island: page.island
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                onPick: page.pickFiles()
            }
        }
        ShelfBox {
            island: page.island
            Layout.fillWidth: true
        }
    }
    ConvertWindow {
        id: window
        visible: page.converting
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        island: page.island
        onPick: page.pickFiles()
    }
}
