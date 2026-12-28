import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Controls as QQC2
import QtCore
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import ".." as Ui
import "../arama.js" as Arama
import "../sira.js" as Sira

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded
    property bool adding: false
    property string search: ""
    property string trouble: ""
    onShownChanged: {
        if (!shown && !island.dialogUp) {
            adding = false;
        }
    }
    onAddingChanged: {
        trouble = "";
        if (adding) {
            island.loadApps(null);
            searchField.text = "";
            searchField.forceActiveFocus();
        }
    }

    readonly property real pad: Kirigami.Units.smallSpacing
    readonly property real tileHeight: Math.round(Kirigami.Units.gridUnit * 3)
    readonly property int columns: Math.max(1, Math.floor((width - pad * 2 + Kirigami.Units.smallSpacing) / (Kirigami.Units.gridUnit * 10 + Kirigami.Units.smallSpacing)))

    readonly property real wantedHeight: adding ? Kirigami.Units.gridUnit * 18 : column.implicitHeight + pad * 2

    readonly property var found: {
        const q = Arama.katla(search.trim());
        return island.installedApps.filter(a => q === "" || Arama.katla(a.ad + " " + a.id + " " + (a.aciklama || "")).indexOf(q) >= 0);
    }

    FileDialog {
        id: picker
        title: Ui.Dil.t("Uygulamalar sekmesine eklenecek dosya")
        currentFolder: StandardPaths.writableLocation(StandardPaths.HomeLocation)
        nameFilters: [Ui.Dil.t("Betikler ve programlar") + " (*.sh *.py *.AppImage *.appimage *.desktop *.bin *.run)", Ui.Dil.t("Bütün dosyalar") + " (*)"]
        onAccepted: {
            page.island.dialogUp = false;
            page.island.expanded = true;
            page.island.addFile(selectedFile, why => {
                if (why === "") {
                    page.adding = false;
                } else {
                    page.trouble = why;
                }
            });
        }
        onRejected: page.island.dialogUp = false
    }

    component Caption: PlasmaComponents.Label {
        textFormat: Text.PlainText
        opacity: 0.65
        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
        font.weight: Font.Bold
    }

    ColumnLayout {
        id: column
        visible: !page.adding
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: page.pad
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Ui.AdarevaIcon {
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                name: "uygulamalar"
                weight: 2
                opacity: 0.65
            }
            Caption {
                Layout.fillWidth: true
                text: Ui.Dil.t("UYGULAMALAR") + (page.island.chosenApps.length ? " · " + page.island.chosenApps.length : "")
            }
            PlasmaComponents.ToolButton {
                icon.name: "list-add"
                text: Ui.Dil.t("Ekle")
                onClicked: page.adding = true
            }
        }

        Flickable {
            id: rows
            readonly property int most: 4
            readonly property bool slides: contentHeight > height + 1
            Layout.fillWidth: true
            visible: grid.count > 0
            implicitHeight: Math.min(grid.implicitHeight, most * grid.cellHeight - grid.gap)
            contentHeight: grid.implicitHeight
            contentWidth: width
            interactive: false
            clip: slides
            boundsBehavior: Flickable.StopAtBounds
            onContentHeightChanged: contentY = Math.max(0, Math.min(contentY, contentHeight - height))
            function slide(by) {
                contentY = Math.max(0, Math.min(contentHeight - height, contentY + by));
            }
            PlasmaComponents.ScrollBar.vertical: PlasmaComponents.ScrollBar {
                id: bar
                policy: rows.slides ? PlasmaComponents.ScrollBar.AlwaysOn : PlasmaComponents.ScrollBar.AlwaysOff
            }
            WheelHandler {
                enabled: rows.slides
                acceptedDevices: PointerDevice.AllDevices
                onWheel: e => rows.slide(-e.angleDelta.y / 120 * grid.cellHeight * 0.75)
            }
            Timer {
                interval: 16
                repeat: true
                running: rows.slides && grid.dragged >= 0
                onTriggered: {
                    const at = grid.pointerY - rows.contentY, edge = page.tileHeight * 0.6;
                    rows.slide(at < edge ? -6 : at > rows.height - edge ? 6 : 0);
                }
            }

            Item {
                id: grid
                width: rows.width - (rows.slides ? bar.width + Kirigami.Units.smallSpacing : 0)
                height: implicitHeight
                readonly property int count: page.island.chosenApps.length
                readonly property real gap: Kirigami.Units.smallSpacing
                readonly property real cellWidth: (width + gap) / page.columns
                readonly property real cellHeight: page.tileHeight + gap
                implicitHeight: Math.ceil(count / page.columns) * cellHeight - gap
                property int dragged: -1
                property int target: -1
                property bool heldBefore: false
                property real slidFrom: 0
                readonly property real slid: rows.contentY - slidFrom
                property real pointerY: 0
                function slotOf(i) {
                    if (dragged < 0 || target < 0) {
                        return i;
                    }
                    if (i === dragged) {
                        return target;
                    }
                    if (i > dragged && i <= target) {
                        return i - 1;
                    }
                    return i < dragged && i >= target ? i + 1 : i;
                }
                Rectangle {
                    visible: grid.dragged >= 0
                    x: grid.target % page.columns * grid.cellWidth
                    y: Math.floor(grid.target / page.columns) * grid.cellHeight
                    width: grid.cellWidth - grid.gap
                    height: page.tileHeight
                    radius: Kirigami.Units.cornerRadius * 2
                    color: "transparent"
                    border.width: 1
                    border.color: Qt.alpha(Kirigami.Theme.highlightColor, 0.5)
                }
                Repeater {
                    model: page.island.chosenApps
                    Rectangle {
                        id: tile
                        required property var modelData
                        required property int index
                        readonly property bool lifted: grid.dragged === index
                        readonly property int slot: grid.slotOf(index)
                        readonly property real homeX: index % page.columns * grid.cellWidth
                        readonly property real homeY: Math.floor(index / page.columns) * grid.cellHeight
                        width: grid.cellWidth - grid.gap
                        height: page.tileHeight
                        x: lifted ? Math.max(-grid.gap, Math.min(grid.width - width + grid.gap, homeX + mover.activeTranslation.x)) : slot % page.columns * grid.cellWidth
                        y: lifted ? Math.max(-grid.gap, Math.min(grid.height - height + grid.gap, homeY + mover.activeTranslation.y + grid.slid)) : Math.floor(slot / page.columns) * grid.cellHeight
                        z: lifted ? 1 : 0
                        Behavior on x {
                            enabled: grid.dragged >= 0 && !tile.lifted
                            NumberAnimation {
                                duration: Kirigami.Units.shortDuration
                                easing.type: Easing.OutCubic
                            }
                        }
                        Behavior on y {
                            enabled: grid.dragged >= 0 && !tile.lifted
                            NumberAnimation {
                                duration: Kirigami.Units.shortDuration
                                easing.type: Easing.OutCubic
                            }
                        }
                        radius: Kirigami.Units.cornerRadius * 2
                        color: lifted ? Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.textColor, 0.16)) : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, open.containsMouse && grid.dragged < 0 ? 0.13 : 0.06)
                        border.width: lifted ? 1 : 0
                        border.color: Kirigami.Theme.highlightColor
                        scale: lifted ? 1.02 : open.pressed ? 0.98 : 1
                        Behavior on scale {
                            NumberAnimation {
                                duration: Kirigami.Units.shortDuration
                            }
                        }
                        MouseArea {
                            id: open
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: tile.lifted ? Qt.ClosedHandCursor : Qt.PointingHandCursor
                            onClicked: page.island.launchApp(tile.modelData.id)
                        }
                        DragHandler {
                            id: mover
                            target: null
                            enabled: grid.count > 1
                            onActiveChanged: {
                                if (active) {
                                    grid.heldBefore = page.island.holdOpen;
                                    page.island.holdOpen = true;
                                    grid.slidFrom = rows.contentY;
                                    grid.pointerY = tile.homeY + tile.height / 2;
                                    grid.target = tile.index;
                                    grid.dragged = tile.index;
                                    return;
                                }
                                const from = grid.dragged, to = grid.target;
                                grid.dragged = -1;
                                grid.target = -1;
                                page.island.holdOpen = grid.heldBefore;
                                Qt.callLater(() => page.island.moveApp(from, to));
                            }
                            onActiveTranslationChanged: aim()
                            function aim() {
                                if (active && tile.lifted) {
                                    grid.pointerY = tile.homeY + activeTranslation.y + grid.slid + tile.height / 2;
                                    grid.target = Sira.yer(tile.homeX + activeTranslation.x + tile.width / 2, grid.pointerY, grid.cellWidth, grid.cellHeight, page.columns, grid.count);
                                }
                            }
                            readonly property real slid: grid.slid
                            onSlidChanged: aim()
                        }
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Kirigami.Units.largeSpacing
                            anchors.rightMargin: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.largeSpacing
                            Kirigami.Icon {
                                Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                                Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                                source: tile.modelData.simge
                                fallback: "application-x-executable"
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                PlasmaComponents.Label {
                                    textFormat: Text.PlainText
                                    Layout.fillWidth: true
                                    text: tile.modelData.ad
                                    font.weight: Font.Bold
                                    elide: Text.ElideRight
                                }
                                PlasmaComponents.Label {
                                    textFormat: Text.PlainText
                                    Layout.fillWidth: true
                                    visible: text !== ""
                                    text: tile.modelData.aciklama || ""
                                    opacity: 0.6
                                    elide: Text.ElideRight
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                                }
                            }
                            PlasmaComponents.ToolButton {
                                opacity: grid.dragged < 0 && (open.containsMouse || hovered) ? 1 : 0
                                icon.name: "window-close"
                                icon.width: Kirigami.Units.iconSizes.small
                                icon.height: Kirigami.Units.iconSizes.small
                                onClicked: page.island.removeApp(tile.modelData.id)
                                QQC2.ToolTip.text: Ui.Dil.t("Kaldır: %1").arg(tile.modelData.ad)
                                QQC2.ToolTip.visible: hovered
                            }
                        }
                    }
                }
            }
        }

        ColumnLayout {
            visible: page.island.chosenApps.length === 0
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.largeSpacing
            Ui.AdarevaIcon {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.iconSizes.large
                Layout.preferredHeight: Kirigami.Units.iconSizes.large
                name: "uygulamalar"
                weight: 1.5
                opacity: 0.4
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: page.island.appsLoaded ? Ui.Dil.t("Sık kullandığınız uygulamaları buraya ekleyin; tıklayınca açılırlar.") : Ui.Dil.t("Adareva servisine ulaşılamadı")
                opacity: 0.7
            }
            PlasmaComponents.Button {
                Layout.alignment: Qt.AlignHCenter
                icon.name: "list-add"
                text: Ui.Dil.t("Uygulama ekle")
                onClicked: page.adding = true
            }
        }
    }

    ColumnLayout {
        visible: page.adding
        anchors.fill: parent
        anchors.margins: page.pad
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            PlasmaExtras.SearchField {
                id: searchField
                Layout.fillWidth: true
                placeholderText: Ui.Dil.t("Uygulama ara…")
                onTextChanged: page.search = text
                Keys.onEscapePressed: page.adding = false
            }
            PlasmaComponents.Button {
                icon.name: "document-open"
                text: Ui.Dil.t("Dosya seç…")
                onClicked: {
                    page.trouble = "";
                    page.island.dialogUp = true;
                    picker.open();
                }
                QQC2.ToolTip.text: Ui.Dil.t("Listede olmayan bir şey: betik (.sh), AppImage…")
                QQC2.ToolTip.visible: hovered
            }
            PlasmaComponents.Button {
                icon.name: "dialog-ok-apply"
                text: Ui.Dil.t("Bitti")
                onClicked: page.adding = false
            }
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: page.trouble !== ""
            text: page.trouble
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.Wrap
        }
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                id: list
                anchors.fill: parent
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: page.found
                PlasmaComponents.ScrollBar.vertical: PlasmaComponents.ScrollBar {}
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    readonly property bool chosen: page.island.hasApp(modelData.id)
                    width: list.width - Kirigami.Units.largeSpacing
                    height: Math.round(Kirigami.Units.gridUnit * 2.4)
                    radius: Kirigami.Units.cornerRadius
                    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, pick.containsMouse ? 0.1 : 0)
                    MouseArea {
                        id: pick
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: row.chosen ? page.island.removeApp(row.modelData.id) : page.island.addApp(row.modelData.id)
                    }
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Kirigami.Units.smallSpacing
                        anchors.rightMargin: Kirigami.Units.smallSpacing
                        spacing: Kirigami.Units.largeSpacing
                        Kirigami.Icon {
                            Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                            Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                            source: row.modelData.simge
                            fallback: "application-x-executable"
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            text: row.modelData.ad
                            font.weight: row.chosen ? Font.Bold : Font.Normal
                            elide: Text.ElideRight
                            Layout.maximumWidth: list.width * 0.45
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: row.modelData.aciklama || ""
                            opacity: 0.55
                            elide: Text.ElideRight
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                        }
                        Kirigami.Icon {
                            Layout.preferredWidth: Kirigami.Units.iconSizes.small
                            Layout.preferredHeight: Kirigami.Units.iconSizes.small
                            source: row.chosen ? "checkmark" : "list-add"
                            opacity: row.chosen ? 1 : (pick.containsMouse ? 0.8 : 0.3)
                        }
                    }
                }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                anchors.centerIn: parent
                width: parent.width * 0.8
                visible: page.found.length === 0
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: page.island.appsLoaded ? Ui.Dil.t("Bulunamadı") : Ui.Dil.t("Adareva servisine ulaşılamadı")
                opacity: 0.6
            }
        }
    }
}
