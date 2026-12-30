import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import org.kde.plasma.private.kicker as Kicker
import "../sira.js" as Sira
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded

    readonly property var builtIn: [
        {id: "chatgpt", ad: "ChatGPT", adres: "https://chatgpt.com/", soru: "https://chatgpt.com/?q=", renk: "#10a37f", harf: "G"},
        {id: "claude", ad: "Claude", adres: "https://claude.ai/", soru: "https://claude.ai/new?q=", renk: "#d97757", harf: "C"},
        {id: "gemini", ad: "Gemini", adres: "https://gemini.google.com/", renk: "#4f7cff", harf: "Ge"},
        {id: "perplexity", ad: "Perplexity", adres: "https://www.perplexity.ai/", soru: "https://www.perplexity.ai/search?q=", renk: "#20808d", harf: "P"},
        {id: "copilot", ad: "Copilot", adres: "https://copilot.microsoft.com/", renk: "#2b7cd3", harf: "Co"},
        {id: "grok", ad: "Grok", adres: "https://grok.com/", soru: "https://grok.com/?q=", renk: "#26272b", harf: "Gr"},
        {id: "deepseek", ad: "DeepSeek", adres: "https://chat.deepseek.com/", renk: "#4d6bfe", harf: "D"},
        {id: "meta", ad: "Meta AI", adres: "https://www.meta.ai/", renk: "#0866ff", harf: "M"},
        {id: "mistral", ad: "Mistral", adres: "https://chat.mistral.ai/", soru: "https://chat.mistral.ai/chat?q=", renk: "#fa520f", harf: "Mi"},
        {id: "qwen", ad: "Qwen", adres: "https://chat.qwen.ai/", renk: "#615ced", harf: "Q"},
        {id: "kimi", ad: "Kimi", adres: "https://www.kimi.com/", renk: "#1b1b1f", harf: "K"},
        {id: "notebooklm", ad: "NotebookLM", adres: "https://notebooklm.google.com/", renk: "#3c4043", harf: "N"},
        {id: "poe", ad: "Poe", adres: "https://poe.com/", renk: "#5d5cde", harf: "Po"},
        {id: "huggingchat", ad: "HuggingChat", adres: "https://huggingface.co/chat/", soru: "https://huggingface.co/chat/?q=", renk: "#f5a623", harf: "H"}
    ]
    property var extras: []
    readonly property var hidden: Plasmoid.configuration.yzGizli || []
    function tileKey(t) {
        return t.id !== "" ? t.id : "site:" + t.adres;
    }
    readonly property var order: Array.from(Plasmoid.configuration.yzSira || [])
    readonly property var tiles: Sira.sirala(builtIn.filter(b => !hidden.includes(b.id)).concat(extras.map(e => ({id: "", ad: e.ad, adres: e.adres, renk: "#3a4150", harf: String(e.ad || "?").slice(0, 1).toUpperCase()}))), order, tileKey)
    function moveTile(from, to) {
        if (from === to || from < 0 || to < 0) {
            return;
        }
        const now = Sira.tasi(tiles, from, to).map(tileKey);
        Plasmoid.configuration.yzSira = now.concat(order.filter(k => !now.includes(k)));
    }
    function reloadAi() {
        island.loadKept("yapay-zeka", v => page.extras = Array.isArray(v) ? v.filter(e => e && e.ad && /^https?:\/\//.test(e.adres)) : []);
    }

    readonly property real tileMin: Kirigami.Units.gridUnit * 3.8
    readonly property real tileHeight: Math.round(Kirigami.Units.gridUnit * 4.3)
    readonly property int most: Math.max(3, Math.floor((width - Kirigami.Units.smallSpacing * 2 + 2) / tileMin))
    readonly property int rows: Math.ceil(tiles.length / most)
    readonly property int perRow: rows > 0 ? Math.ceil(tiles.length / rows) : 1

    readonly property var web: ({id: "", ad: "Google", adres: "https://www.google.com/", soru: "https://www.google.com/search?q=", renk: "#4285f4", harf: "G"})
    readonly property var askable: [web].concat(tiles)
    readonly property int askedNo: Math.max(0, tiles.findIndex(t => tileKey(t) === Plasmoid.configuration.yzSor) + 1)
    readonly property var asked: askable[askedNo]
    property bool choosing: false
    function choose(i) {
        Plasmoid.configuration.yzSor = i > 0 ? tileKey(askable[i]) : "";
        choosing = false;
        field.forceActiveFocus();
    }
    function ask() {
        const words = field.text.trim();
        if (words === "") {
            return;
        }
        if (askedNo > 0) {
            island.copyText(words);
        }
        const address = asked.soru ? asked.soru + encodeURIComponent(words) : "";
        Qt.openUrlExternally(address !== "" && address.length <= 2000 ? address : asked.adres);
        field.text = "";
        island.expanded = false;
    }

    Kicker.RunnerModel {
        id: runners
        query: field.text
        appletInterface: page.island
        mergeResults: true
    }
    readonly property var results: runners.count ? runners.modelForRow(0) : null
    readonly property bool asking: field.text !== ""
    property bool below: false
    readonly property bool onAsk: below || list.count === 0 && !runners.querying && !/^(~?\/|file:)/.test(field.text.trim())
    onResultsChanged: below = false
    function enter() {
        if (choosing) {
            choosing = false;
        } else if (onAsk) {
            ask();
        } else {
            open(Math.max(0, list.currentIndex));
        }
    }

    readonly property real wantedHeight: Kirigami.Units.smallSpacing * 2 + (ai.visible ? ai.implicitHeight + Kirigami.Units.smallSpacing : 0) + field.implicitHeight + (choosing ? Kirigami.Units.smallSpacing + choices.implicitHeight : asking ? Kirigami.Units.smallSpacing + Kirigami.Units.gridUnit * 15 : 0) + 2

    function open(i) {
        if (results && i >= 0 && i < list.count) {
            results.trigger(i, "", null);
            field.text = "";
            island.expanded = false;
        }
    }

    component Face: Rectangle {
        property var of
        implicitWidth: Math.round(Kirigami.Units.gridUnit * 1.1)
        implicitHeight: implicitWidth
        radius: width * 0.28
        color: of.renk
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            anchors.centerIn: parent
            text: parent.of.harf
            color: "white"
            font.weight: Font.Bold
            font.pixelSize: Math.round(parent.height * 0.46)
        }
    }

    onShownChanged: {
        if (shown) {
            reloadAi();
            field.forceActiveFocus();
        } else {
            choosing = false;
        }
    }
    Component.onCompleted: {
        reloadAi();
        field.forceActiveFocus();
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        Item {
            id: ai
            Layout.fillWidth: true
            implicitHeight: page.rows * page.tileHeight
            visible: page.tiles.length > 0
            readonly property real cellWidth: width / page.perRow
            property int dragged: -1
            property int target: -1
            property bool heldBefore: false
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
            Repeater {
                model: page.tiles
                Item {
                    id: cell
                    required property var modelData
                    required property int index
                    readonly property bool lifted: ai.dragged === index
                    readonly property int slot: ai.slotOf(index)
                    readonly property real homeX: index % page.perRow * width
                    readonly property real homeY: Math.floor(index / page.perRow) * height
                    width: ai.cellWidth
                    height: page.tileHeight
                    x: lifted ? Math.max(0, Math.min(ai.width - width, homeX + mover.activeTranslation.x)) : slot % page.perRow * width
                    y: lifted ? Math.max(0, Math.min(ai.height - height, homeY + mover.activeTranslation.y)) : Math.floor(slot / page.perRow) * height
                    z: lifted ? 1 : 0
                    scale: lifted ? 1.06 : 1
                    Behavior on x {
                        enabled: ai.dragged >= 0 && !cell.lifted
                        NumberAnimation {
                            duration: Kirigami.Units.shortDuration
                            easing.type: Easing.OutCubic
                        }
                    }
                    Behavior on y {
                        enabled: ai.dragged >= 0 && !cell.lifted
                        NumberAnimation {
                            duration: Kirigami.Units.shortDuration
                            easing.type: Easing.OutCubic
                        }
                    }
                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: 2
                        radius: Kirigami.Units.cornerRadius * 2
                        color: cell.lifted ? "#2b2f34" : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, hover.hovered && ai.dragged < 0 ? 0.12 : 0)
                    }
                    DragHandler {
                        id: mover
                        target: null
                        cursorShape: active ? Qt.ClosedHandCursor : Qt.PointingHandCursor
                        onActiveChanged: {
                            if (active) {
                                ai.heldBefore = page.island.holdOpen;
                                page.island.holdOpen = true;
                                ai.target = cell.index;
                                ai.dragged = cell.index;
                                return;
                            }
                            const from = ai.dragged, to = ai.target;
                            ai.dragged = -1;
                            ai.target = -1;
                            page.island.holdOpen = ai.heldBefore;
                            Qt.callLater(() => page.moveTile(from, to));
                        }
                        onActiveTranslationChanged: {
                            if (active && ai.dragged === cell.index) {
                                ai.target = Sira.yer(cell.homeX + activeTranslation.x + cell.width / 2, cell.homeY + activeTranslation.y + cell.height / 2, cell.width, cell.height, page.perRow, page.tiles.length);
                            }
                        }
                    }
                    ColumnLayout {
                        anchors.centerIn: parent
                        width: parent.width - 6
                        spacing: Kirigami.Units.smallSpacing
                        Rectangle {
                            Layout.alignment: Qt.AlignHCenter
                            implicitWidth: Math.round(Kirigami.Units.gridUnit * 2.6)
                            implicitHeight: implicitWidth
                            radius: width * 0.28
                            color: cell.modelData.renk
                            scale: tap.pressed ? 0.92 : 1
                            Behavior on scale {
                                NumberAnimation {
                                    duration: Kirigami.Units.shortDuration
                                }
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                anchors.centerIn: parent
                                text: cell.modelData.harf
                                color: "white"
                                font.weight: Font.Bold
                                font.pixelSize: Math.round(parent.height * 0.4)
                            }
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            text: cell.modelData.ad
                            elide: Text.ElideRight
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                            fontSizeMode: Text.HorizontalFit
                            minimumPixelSize: Math.round(Kirigami.Units.gridUnit * 0.56)
                        }
                    }
                    HoverHandler {
                        id: hover
                        cursorShape: Qt.PointingHandCursor
                    }
                    TapHandler {
                        id: tap
                        onTapped: {
                            Qt.openUrlExternally(cell.modelData.adres);
                            page.island.expanded = false;
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            PlasmaExtras.SearchField {
                id: field
                Layout.fillWidth: true
                placeholderText: Ui.Dil.t("Uygulama, dosya, ayar ya da hesap (ör. 12*7+3)")
                onTextChanged: page.below = false
                Keys.onReturnPressed: event => event.modifiers & Qt.ControlModifier ? page.ask() : page.enter()
                Keys.onEnterPressed: event => event.modifiers & Qt.ControlModifier ? page.ask() : page.enter()
                Keys.onDownPressed: {
                    if (list.currentIndex >= list.count - 1) {
                        page.below = true;
                    } else {
                        list.incrementCurrentIndex();
                    }
                }
                Keys.onUpPressed: {
                    if (page.below) {
                        page.below = false;
                    } else {
                        list.decrementCurrentIndex();
                    }
                }
                Keys.onEscapePressed: {
                    if (page.choosing) {
                        page.choosing = false;
                    } else {
                        text = "";
                    }
                }
            }
            Rectangle {
                id: who
                Layout.preferredHeight: field.implicitHeight
                implicitWidth: whoRow.implicitWidth + Kirigami.Units.smallSpacing * 3
                radius: Kirigami.Units.cornerRadius
                color: Qt.alpha(Kirigami.Theme.textColor, page.choosing || overWho.hovered ? 0.16 : 0.07)
                Accessible.role: Accessible.Button
                Accessible.name: Ui.Dil.t("Kime sorulsun?") + " " + page.asked.ad
                RowLayout {
                    id: whoRow
                    anchors.centerIn: parent
                    spacing: Kirigami.Units.smallSpacing
                    Face {
                        of: page.asked
                    }
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 6
                        text: page.asked.ad
                        elide: Text.ElideRight
                    }
                    Kirigami.Icon {
                        source: page.choosing ? "arrow-up" : "arrow-down"
                        Layout.preferredWidth: Kirigami.Units.iconSizes.small
                        Layout.preferredHeight: Kirigami.Units.iconSizes.small
                    }
                }
                HoverHandler {
                    id: overWho
                    cursorShape: Qt.PointingHandCursor
                }
                TapHandler {
                    onTapped: page.choosing = !page.choosing
                }
                QQC2.ToolTip.text: Ui.Dil.t("Yazdığınız kime sorulsun?")
                QQC2.ToolTip.visible: overWho.hovered && !page.choosing
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
        }

        GridLayout {
            id: choices
            Layout.fillWidth: true
            visible: page.choosing
            columns: Math.max(2, Math.floor(page.width / (Kirigami.Units.gridUnit * 8)))
            uniformCellWidths: true
            columnSpacing: 2
            rowSpacing: 2
            Repeater {
                model: page.choosing ? page.askable : []
                Rectangle {
                    id: choice
                    required property var modelData
                    required property int index
                    readonly property bool here: index === page.askedNo
                    Layout.fillWidth: true
                    implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.9)
                    radius: Kirigami.Units.cornerRadius
                    color: here ? Qt.alpha(Kirigami.Theme.highlightColor, 0.3) : Qt.alpha(Kirigami.Theme.textColor, overChoice.hovered ? 0.12 : 0)
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Kirigami.Units.smallSpacing * 1.5
                        anchors.rightMargin: Kirigami.Units.smallSpacing
                        spacing: Kirigami.Units.smallSpacing * 1.5
                        Face {
                            of: choice.modelData
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: choice.modelData.ad
                            elide: Text.ElideRight
                            font.weight: choice.here ? Font.Bold : Font.Normal
                        }
                    }
                    HoverHandler {
                        id: overChoice
                        cursorShape: Qt.PointingHandCursor
                    }
                    TapHandler {
                        onTapped: page.choose(choice.index)
                    }
                }
            }
        }

        PlasmaComponents.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: page.asking && !page.choosing && list.count > 0

            ListView {
                id: list
                model: page.results
                clip: true
                currentIndex: 0
                highlightMoveDuration: 0
                section.property: "group"
                section.delegate: PlasmaComponents.Label {
                    required property string section
                    text: section
                    opacity: 0.6
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                    font.weight: Font.Bold
                    topPadding: Kirigami.Units.smallSpacing
                }
                delegate: PlasmaComponents.ItemDelegate {
                    id: row
                    required property int index
                    required property var model
                    width: ListView.view.width
                    highlighted: ListView.isCurrentItem && !page.below
                    onClicked: page.open(index)
                    contentItem: RowLayout {
                        spacing: Kirigami.Units.largeSpacing
                        Kirigami.Icon {
                            source: row.model.decoration
                            Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                            Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: row.model.display ?? ""
                                elide: Text.ElideRight
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: row.model.description ?? ""
                                visible: text !== ""
                                elide: Text.ElideRight
                                opacity: 0.65
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                            }
                        }
                    }
                }
            }
        }

        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: page.asking && !page.choosing && list.count === 0
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            text: runners.querying ? Ui.Dil.t("Aranıyor…") : Ui.Dil.t("Sonuç yok")
            opacity: 0.7
        }

        PlasmaComponents.ItemDelegate {
            id: askRow
            Layout.fillWidth: true
            visible: page.asking && !page.choosing
            highlighted: page.onAsk
            onClicked: page.ask()
            contentItem: RowLayout {
                spacing: Kirigami.Units.largeSpacing
                Face {
                    of: page.asked
                    Layout.leftMargin: Kirigami.Units.smallSpacing
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        text: (page.askedNo === 0 ? Ui.Dil.t("Web'de ara: “%1”") : Ui.Dil.t("%2 yardımcısına sor: “%1”").replace("%2", () => page.asked.ad)).replace("%1", () => field.text.trim())
                        elide: Text.ElideRight
                    }
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        visible: page.askedNo > 0
                        text: Ui.Dil.t("Panoya da kopyalanır: sayfa boş açılırsa Ctrl+V ile yapıştırın")
                        elide: Text.ElideRight
                        opacity: 0.65
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                    }
                }
            }
        }

        Item {
            Layout.fillHeight: true
            visible: !page.asking || page.choosing
        }
    }
}
