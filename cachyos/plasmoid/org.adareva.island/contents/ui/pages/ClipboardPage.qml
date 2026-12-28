import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import ".." as Ui
import "../arama.js" as Arama

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded
    property var items: []
    property bool reached: true
    property string copied: ""

    readonly property var shownItems: {
        const q = Arama.katla(search.text.trim());
        return q ? items.filter(i => Arama.katla(i).includes(q)) : items;
    }

    function refresh() {
        island.bus("org.kde.klipper", "/klipper", "org.kde.klipper.klipper", "getClipboardHistoryMenu", "", [], d => {
            page.reached = d !== null;
            page.items = d && Array.isArray(d[0]) ? d[0].filter(s => String(s).trim() !== "") : [];
        });
    }
    function copy(text) {
        island.bus("org.kde.klipper", "/klipper", "org.kde.klipper.klipper", "setClipboardContents", "s", [text], () => {
            page.copied = text;
            flash.restart();
            page.refresh();
        });
    }
    Timer {
        interval: 3000
        repeat: true
        running: page.shown
        triggeredOnStart: true
        onTriggered: page.refresh()
    }
    Timer {
        id: flash
        interval: 1500
        onTriggered: page.copied = ""
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            PlasmaExtras.SearchField {
                id: search
                Layout.fillWidth: true
                placeholderText: Ui.Dil.t("Panoda ara")
            }
            PlasmaComponents.ToolButton {
                icon.name: "edit-clear-history"
                text: Ui.Dil.t("Temizle")
                enabled: page.items.length > 0
                onClicked: page.island.bus("org.kde.klipper", "/klipper", "org.kde.klipper.klipper", "clearClipboardHistory", "", [], () => page.refresh())
            }
        }

        PlasmaComponents.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: page.shownItems.length > 0
            ListView {
                model: page.shownItems
                clip: true
                spacing: 2
                delegate: PlasmaComponents.ItemDelegate {
                    id: row
                    required property string modelData
                    required property int index
                    width: ListView.view.width
                    onClicked: page.copy(modelData)
                    contentItem: RowLayout {
                        Kirigami.Icon {
                            source: row.index === 0 && search.text === "" ? "edit-paste" : (/^https?:\/\//.test(row.modelData) ? "internet-web-browser" : "text-x-generic")
                            Layout.preferredWidth: Kirigami.Units.iconSizes.small
                            Layout.preferredHeight: Kirigami.Units.iconSizes.small
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: row.modelData.replace(/\s+/g, " ").trim()
                            elide: Text.ElideRight
                            maximumLineCount: 1
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            visible: page.copied === row.modelData
                            text: Ui.Dil.t("Kopyalandı")
                            color: "#2ee6e6"
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                        }
                    }
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: page.shownItems.length === 0
            Item {
                Layout.fillHeight: true
            }
            Kirigami.Icon {
                Layout.alignment: Qt.AlignHCenter
                source: "klipper"
                Layout.preferredWidth: Kirigami.Units.iconSizes.huge
                Layout.preferredHeight: Kirigami.Units.iconSizes.huge
                opacity: 0.4
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.alignment: Qt.AlignHCenter
                text: !page.reached ? Ui.Dil.t("KDE'nin panosuna ulaşılamadı") : (search.text ? Ui.Dil.t("Bulunamadı") : Ui.Dil.t("Pano boş"))
                opacity: 0.7
            }
            Item {
                Layout.fillHeight: true
            }
        }
    }
}
