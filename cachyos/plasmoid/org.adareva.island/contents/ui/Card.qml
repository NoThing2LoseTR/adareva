import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Item {
    id: card

    required property var island

    Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
    Kirigami.Theme.inherit: false

    property string current: ""
    readonly property var currentTab: island.tabs.find(t => t.id === current) ?? island.tabs[0]
    property Item page: null

    readonly property real zoom: Math.max(0.7, Math.min(1.8, (Plasmoid.configuration.kartBoyutu || 100) / 100))
    readonly property int tabIcon: Math.max(16, Math.min(48, Plasmoid.configuration.sekmeSimgesi || 22))

    readonly property real headHeight: tabRow.implicitHeight + Kirigami.Units.smallSpacing * 2 + 1
    readonly property real usualPage: Kirigami.Units.gridUnit * 19 * zoom
    readonly property real tallest: Math.max(Kirigami.Units.gridUnit * 32 * zoom, Math.min(Kirigami.Units.gridUnit * 48 * zoom, Screen.height * 0.8 - headHeight))
    readonly property real wantWidth: Math.ceil(Math.max(Kirigami.Units.gridUnit * 24 * zoom, tabRow.implicitWidth))
    readonly property real wantHeight: {
        const own = !page ? usualPage : page.wantedHeight > 0 ? page.wantedHeight : page.fitHeight > 0 ? Math.min(usualPage, page.fitHeight) : usualPage;
        const asked = island.filesOver ? Math.max(own, places.implicitHeight + over.room * 2) : own;
        return Math.ceil(headHeight + Math.max(Kirigami.Units.gridUnit * 6, Math.min(tallest, asked)));
    }
    property real minW: 0
    property real maxW: 0
    property real minH: 0
    property real maxH: 0
    Layout.minimumWidth: minW
    Layout.maximumWidth: maxW > 0 ? maxW : Number.POSITIVE_INFINITY
    Layout.preferredWidth: wantWidth
    Layout.minimumHeight: minH
    Layout.maximumHeight: maxH > 0 ? maxH : Number.POSITIVE_INFINITY
    Layout.preferredHeight: wantHeight
    function fitStep() {
        let again = false;
        if (wantWidth > maxW) {
            maxW = wantWidth;
            again = true;
        } else if (wantWidth < minW) {
            minW = wantWidth;
            again = true;
        } else {
            minW = wantWidth;
            maxW = wantWidth;
        }
        if (wantHeight > maxH) {
            maxH = wantHeight;
            again = true;
        } else if (wantHeight < minH) {
            minH = wantHeight;
            again = true;
        } else {
            minH = wantHeight;
            maxH = wantHeight;
        }
        return again;
    }
    function fit() {
        let more = fitStep();
        for (let i = 0; more && i < 4 && !(popup && popup.visible); i++) {
            more = fitStep();
        }
        if (more) {
            fitting.restart();
        }
    }
    Timer {
        id: fitting
        interval: 0
        onTriggered: card.fit()
    }
    onWantWidthChanged: fitting.restart()
    onWantHeightChanged: fitting.restart()

    property int corrections: 0
    function keepSize() {
        const w = popup;
        if (!w || !w.visible || w.appletInterface === undefined) {
            return;
        }
        const wide = Math.max(w.minimumWidth, Math.min(w.maximumWidth, w.width));
        const high = Math.max(w.minimumHeight, Math.min(w.maximumHeight, w.height));
        if ((wide === w.width && high === w.height) || corrections >= 12) {
            return;
        }
        corrections++;
        if (wide !== w.width) {
            w.width = wide;
        }
        if (high !== w.height) {
            w.height = high;
        }
        keeping.interval = 60;
        keeping.restart();
    }
    Timer {
        id: keeping
        interval: 0
        onTriggered: {
            interval = 0;
            card.keepSize();
        }
    }
    Connections {
        target: card.popup
        ignoreUnknownSignals: true
        function onWidthChanged() {
            keeping.restart();
        }
        function onHeightChanged() {
            keeping.restart();
        }
        function onMinimumHeightChanged() {
            keeping.restart();
        }
        function onMaximumHeightChanged() {
            keeping.restart();
        }
        function onVisibleChanged() {
            card.corrections = 0;
            keeping.restart();
        }
    }

    function pick(id) {
        current = id;
        island.currentTab = id;
    }
    function show(asked) {
        const id = island.movedTab(asked);
        if (island.hasTab(id)) {
            corrections = 0;
            pick(id);
            if (!(popup && popup.visible)) {
                fit();
            }
            island.usedTab(id);
            if (id === "bildirim") {
                island.sawNotifications = true;
            }
        }
    }
    function prepare() {
        if (island.expanded || (popup && popup.visible)) {
            return;
        }
        pick(island.nextTab);
        fit();
    }
    Timer {
        id: preparing
        interval: 200
        onTriggered: card.prepare()
    }

    HoverHandler {
        onHoveredChanged: card.island.overCard = hovered
    }

    readonly property bool typing: {
        const f = Window.activeFocusItem;
        return !!f && f.cursorPosition !== undefined && !f.readOnly;
    }
    onTypingChanged: island.holdOpen = typing

    Connections {
        target: card.island
        function onExpandedChanged() {
            if (card.island.expanded) {
                card.show(card.island.nextTab);
                Qt.callLater(card.dressPopup);
            } else {
                preparing.restart();
            }
        }
        function onNextTabChanged() {
            if (!card.island.expanded) {
                preparing.restart();
            }
        }
        function onTabRequested(id) {
            card.show(id);
        }
    }
    Component.onCompleted: {
        pick(island.nextTab);
        minW = maxW = wantWidth;
        minH = maxH = wantHeight;
    }

    readonly property string frameSvg: decodeURIComponent(String(Qt.resolvedUrl("../images/kart.svg")).replace(/^file:\/\//, ""))
    readonly property var popup: Window.window
    onPopupChanged: Qt.callLater(dressPopup)
    property var frameItem: null
    property string themeFrame: ""
    property bool ownFrame: false
    property bool frameFailed: false
    function findFrame(item, mine, depth) {
        const kids = item ? item.children : [];
        for (let i = 0; i < kids.length; i++) {
            const k = kids[i];
            if (!k || mine.includes(k)) {
                continue;
            }
            const path = k.imagePath !== undefined && k.enabledBorders !== undefined ? String(k.imagePath) : "";
            if (path.indexOf("dialogs/background") >= 0 || (path !== "" && path === frameSvg)) {
                return k;
            }
            if (depth > 0) {
                const deeper = findFrame(k, mine, depth - 1);
                if (deeper) {
                    return deeper;
                }
            }
        }
        return null;
    }
    function dressPopup() {
        const w = Window.window;
        if (!w || w.appletInterface === undefined || !w.contentItem) {
            return;
        }
        try {
            if (w.removeBorderStrategy !== undefined && w.removeBorderStrategy !== 0) {
                w.removeBorderStrategy = 0;
            }
            if (w.appletInterface) {
                w.appletInterface = null;
            }
            if (card.parent) {
                card.parent.enabled = true;
            }
            if (w.margin !== undefined && w.margin !== 0) {
                w.margin = 0;
            }
            const host = card.parent;
            const near = host ? host.children : [];
            for (let i = 0; i < near.length; i++) {
                const k = near[i];
                if (k && k !== card && k.elementId !== undefined && String(k.imagePath).indexOf("widgets/line") >= 0 && k.visible) {
                    k.visible = false;
                }
            }
            const mine = [];
            for (let p = card; p; p = p.parent) {
                mine.push(p);
            }
            const frame = findFrame(w.contentItem, mine, 2);
            if (!frame) {
                return;
            }
            if (frame !== frameItem) {
                frameItem = frame;
                frame.imagePathChanged.connect(card.dressLater);
            }
            const path = String(frame.imagePath);
            if (path === frameSvg) {
                if (!frameCheck.running) {
                    ownFrame = true;
                }
            } else if (!frameFailed) {
                themeFrame = path;
                frame.imagePath = frameSvg;
                frameCheck.restart();
            } else {
                ownFrame = false;
            }
        } catch (e) {
            console.warn("adareva-ada: kartın zemini değiştirilemedi: " + e);
        }
    }
    function dressLater() {
        Qt.callLater(dressPopup);
    }
    Timer {
        id: frameCheck
        interval: 250
        onTriggered: {
            const f = card.frameItem;
            if (!f) {
                return;
            }
            const ok = String(f.imagePath) === card.frameSvg && f.margins && f.margins.top > 0;
            if (!ok && card.themeFrame !== "") {
                card.frameFailed = true;
                f.imagePath = card.themeFrame;
                console.warn("adareva-ada: kartın zemini yüklenemedi: " + card.frameSvg);
            }
            card.ownFrame = ok;
        }
    }
    readonly property real padLeft: popup && popup.leftPadding !== undefined ? popup.leftPadding : 0
    readonly property real padTop: popup && popup.topPadding !== undefined ? popup.topPadding : 0
    readonly property real padRight: popup && popup.rightPadding !== undefined ? popup.rightPadding : 0
    readonly property real padBottom: popup && popup.bottomPadding !== undefined ? popup.bottomPadding : 0
    Rectangle {
        visible: !card.ownFrame
        z: -1
        x: -card.padLeft
        y: -card.padTop
        width: card.width + card.padLeft + card.padRight
        height: card.height + card.padTop + card.padBottom
        radius: Kirigami.Units.cornerRadius
        color: "#141414"
        border.color: Qt.rgba(1, 1, 1, 0.08)
        border.width: 1
    }
    Rectangle {
        visible: card.island.pillWidth > 0
        x: Math.round((card.width - card.island.pillWidth) / 2)
        y: -card.padTop - 2
        width: Math.round(card.island.pillWidth)
        height: 4
        color: "#141414"
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            id: tabRow
            Layout.fillWidth: true
            spacing: 0

            Repeater {
                model: card.island.tabs
                AdarevaTab {
                    required property var modelData
                    icon: modelData.id
                    title: modelData.title
                    tint: modelData.renk || ""
                    dot: modelData.id === "bakim" && (card.island.upkeep.bekliyor || card.island.upkeepRunning)
                    iconSize: card.tabIcon
                    checked: card.current === modelData.id
                    onClicked: card.show(modelData.id)
                }
            }
            Item {
                Layout.fillWidth: true
                Layout.minimumWidth: Kirigami.Units.largeSpacing
            }
            AdarevaTab {
                icon: "ayarlar"
                title: Dil.t("Adareva Ayarları")
                iconSize: card.tabIcon
                onClicked: card.island.openSettings()
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: Kirigami.Theme.textColor
            opacity: 0.12
        }

        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: Math.max(0, card.island.tabs.findIndex(t => t.id === card.current))

            Repeater {
                model: card.island.tabs
                Item {
                    id: slot
                    required property var modelData
                    readonly property bool wanted: card.current === modelData.id
                    property bool started: false
                    onWantedChanged: start()
                    Component.onCompleted: start()
                    function start() {
                        if (wanted && !started) {
                            started = true;
                            loader.setSource(Qt.resolvedUrl("pages/" + modelData.page + ".qml"), {island: card.island});
                        }
                        if (wanted) {
                            card.page = loader.item;
                        }
                    }
                    Loader {
                        id: loader
                        anchors.fill: parent
                        onLoaded: {
                            if (slot.wanted) {
                                card.page = item;
                            }
                        }
                    }
                    ColumnLayout {
                        anchors.centerIn: parent
                        width: parent.width * 0.8
                        visible: loader.status === Loader.Error
                        Kirigami.Icon {
                            Layout.alignment: Qt.AlignHCenter
                            source: "dialog-warning"
                            Layout.preferredWidth: Kirigami.Units.iconSizes.large
                            Layout.preferredHeight: Kirigami.Units.iconSizes.large
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.Wrap
                            text: Dil.t("Bu sekme bu Plasma sürümünde açılamadı.")
                            opacity: 0.75
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        id: over
        readonly property real room: Kirigami.Units.largeSpacing
        visible: card.island.filesOver
        y: card.headHeight + Kirigami.Units.smallSpacing
        width: card.width
        height: card.height - y
        color: "#141414"
        DropPlaces {
            id: places
            anchors.fill: parent
            anchors.margins: over.room
            island: card.island
            atX: drops.containsDrag ? drops.drag.x - over.x - over.room : -1
            atY: drops.containsDrag ? drops.drag.y - over.y - over.room : -1
        }
    }
    DropArea {
        id: drops
        anchors.fill: parent
        keys: ["text/uri-list"]
        onEntered: drag => {
            if (drag.hasUrls) {
                card.island.filesEnter(drag.urls);
            }
        }
        onExited: card.island.filesLeave()
        onDropped: drop => {
            if (drop.hasUrls) {
                drop.accept(Qt.CopyAction);
                card.island.filesDrop(drop.urls, places.placeAt(drop.x - over.x - over.room, drop.y - over.y - over.room));
            }
        }
    }

    MouseArea {
        anchors.fill: parent
        z: 1000
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        propagateComposedEvents: true
        onPressed: mouse => {
            card.island.pinned = true;
            mouse.accepted = false;
        }
    }
}
