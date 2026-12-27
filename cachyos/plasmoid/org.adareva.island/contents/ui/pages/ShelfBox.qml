import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Rectangle {
    id: box

    required property var island
    property int mostRows: 2

    radius: Kirigami.Units.cornerRadius * 2
    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)
    implicitHeight: body.implicitHeight + Kirigami.Units.largeSpacing * 2

    readonly property var pictures: ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "avif"]
    readonly property var films: ["mp4", "mkv", "webm", "mov", "avi", "m4v", "wmv"]

    function ending(p) {
        const m = String(p).toLowerCase().match(/\.([a-z0-9]+)$/);
        return m ? m[1] : "";
    }
    function icon(p) {
        const e = ending(p);
        if (pictures.includes(e)) {
            return "image-x-generic";
        }
        if (films.includes(e)) {
            return "video-x-generic";
        }
        if (["mp3", "flac", "wav", "ogg", "m4a", "opus", "aac"].includes(e)) {
            return "audio-x-generic";
        }
        if (e === "pdf") {
            return "application-pdf";
        }
        if (["doc", "docx", "odt", "rtf", "txt", "md"].includes(e)) {
            return "x-office-document";
        }
        if (["xls", "xlsx", "ods", "csv"].includes(e)) {
            return "x-office-spreadsheet";
        }
        if (["ppt", "pptx", "odp"].includes(e)) {
            return "x-office-presentation";
        }
        if (["zip", "rar", "7z", "tar", "gz", "xz", "zst"].includes(e)) {
            return "package-x-generic";
        }
        return e === "" ? "inode-directory" : "text-x-generic";
    }
    function name(p) {
        return String(p).replace(/\/$/, "").replace(/^.*\//, "");
    }

    ColumnLayout {
        id: body
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Ui.AdarevaIcon {
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                name: "raf"
                weight: 2
                opacity: 0.65
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.t("DOSYA RAFI") + (box.island.shelf.length ? " · " + box.island.shelf.length : "")
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                font.weight: Font.Bold
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.smallSpacing
                visible: box.island.shelf.length > 0
                text: Ui.Dil.t("Sürükleyip başka bir yere bırakın · çift tık açar")
                opacity: 0.5
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                elide: Text.ElideRight
            }
            Item {
                Layout.fillWidth: true
                visible: box.island.shelf.length === 0
            }
            PlasmaComponents.ToolButton {
                visible: box.island.shelf.length > 0
                icon.name: "edit-clear-all"
                text: Ui.Dil.t("Boşalt")
                onClicked: {
                    box.island.shelf = [];
                    box.island.keep("raf", []);
                }
                QQC2.ToolTip.text: Ui.Dil.t("Rafı boşalt (dosyalar silinmez)")
                QQC2.ToolTip.visible: hovered
            }
        }

        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: box.island.shelf.length === 0
            wrapMode: Text.Wrap
            text: box.island.shelfLoaded ? Ui.Dil.t("Rafa koymak için dosyaları adanın ya da kartın üstüne sürükleyin.") : Ui.Dil.t("Adareva servisine ulaşılamadı")
            opacity: 0.6
        }

        GridView {
            id: grid
            Layout.fillWidth: true
            visible: box.island.shelf.length > 0
            readonly property int perRow: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 4.6)))
            Layout.preferredHeight: Math.min(box.mostRows, Math.ceil(count / perRow)) * cellHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            cellWidth: Math.floor(width / perRow)
            cellHeight: Math.round(Kirigami.Units.gridUnit * 4.4)
            model: box.island.shelf
            PlasmaComponents.ScrollBar.vertical: PlasmaComponents.ScrollBar {}
            delegate: Item {
                id: cell
                required property string modelData
                width: grid.cellWidth
                height: grid.cellHeight

                Rectangle {
                    anchors.fill: parent
                    anchors.margins: 2
                    radius: Kirigami.Units.cornerRadius * 2
                    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, hover.hovered ? 0.14 : 0.05)

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: Kirigami.Units.smallSpacing
                        spacing: 2
                        Item {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Image {
                                id: picture
                                anchors.fill: parent
                                visible: status === Image.Ready
                                source: box.pictures.includes(box.ending(cell.modelData)) ? box.island.fileUrl(cell.modelData) : (box.films.includes(box.ending(cell.modelData)) ? box.island.thumb(cell.modelData) : "")
                                fillMode: Image.PreserveAspectFit
                                asynchronous: true
                                sourceSize.width: 160
                            }
                            Kirigami.Icon {
                                anchors.centerIn: parent
                                visible: !picture.visible
                                source: box.icon(cell.modelData)
                                width: Kirigami.Units.iconSizes.medium
                                height: width
                            }
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: box.name(cell.modelData)
                            elide: Text.ElideMiddle
                            horizontalAlignment: Text.AlignHCenter
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                        }
                    }

                    Item {
                        id: dragged
                        width: parent.width
                        height: parent.height
                        Drag.active: mouse.drag.active
                        Drag.dragType: Drag.Automatic
                        Drag.supportedActions: Qt.CopyAction | Qt.MoveAction | Qt.LinkAction
                        Drag.mimeData: {"text/uri-list": box.island.fileUrl(cell.modelData) + "\r\n"}
                        Drag.imageSource: picture.visible ? picture.source : ""
                    }
                    MouseArea {
                        id: mouse
                        anchors.fill: parent
                        drag.target: dragged
                        onReleased: {
                            dragged.x = 0;
                            dragged.y = 0;
                        }
                        onDoubleClicked: {
                            Qt.openUrlExternally(box.island.fileUrl(cell.modelData));
                            box.island.expanded = false;
                        }
                    }
                    HoverHandler {
                        id: hover
                    }
                    PlasmaComponents.ToolButton {
                        anchors.top: parent.top
                        anchors.right: parent.right
                        visible: hover.hovered
                        icon.name: "window-close"
                        icon.width: Kirigami.Units.iconSizes.small
                        icon.height: Kirigami.Units.iconSizes.small
                        onClicked: box.island.removeFromShelf(cell.modelData)
                        QQC2.ToolTip.text: Ui.Dil.t("Raftan kaldır")
                        QQC2.ToolTip.visible: hovered
                    }
                }
            }
        }
    }
}
