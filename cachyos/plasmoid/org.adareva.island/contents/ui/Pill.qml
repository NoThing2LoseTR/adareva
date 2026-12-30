import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "tarih.js" as Tarih

Item {
    id: pill

    required property var island

    readonly property color cyan: "#2ee6e6"
    readonly property color blue: "#3b82f6"
    readonly property color amber: "#f5b942"
    readonly property int pad: Math.round(Kirigami.Units.gridUnit * 0.9)
    readonly property real clockScale: Math.max(1, Math.min(1.5, (Plasmoid.configuration.adaSaatBoyutu || 100) / 100))
    readonly property bool hanging: Plasmoid.configuration.adaSekli !== "yuzen"
    readonly property real shoulder: hanging ? Math.round(Kirigami.Units.gridUnit * 0.67) : 0
    readonly property real gap: hanging ? 0 : Math.round(Kirigami.Units.smallSpacing * 0.75)
    readonly property real bodyHeight: height - gap
    readonly property real radius: hanging ? Math.min(bodyHeight / 2, Kirigami.Units.gridUnit * 0.95) : bodyHeight / 2
    readonly property color fill: hover.containsMouse || pill.island.expanded ? "#141414" : "#000000"
    property real above: 0
    property real below: 0
    readonly property real reach: pill.island.expanded ? below : 0
    function fitPanel() {
        for (let p = pill.parent; p; p = p.parent) {
            if (p.isAppletContainer && typeof p.getMargins === "function") {
                above = Math.max(0, Number(p.getMargins("top")) || 0);
                below = Math.max(0, Number(p.getMargins("bottom")) || 0);
                break;
            }
        }
        for (let p = pill.parent; p; p = p.parent) {
            if (p.objectName === "org.kde.desktop-CompactApplet" && p.expandedFeedback) {
                p.expandedFeedback.visible = false;
                break;
            }
        }
    }
    onParentChanged: Qt.callLater(fitPanel)
    onHeightChanged: Qt.callLater(fitPanel)
    Component.onCompleted: Qt.callLater(fitPanel)

    property real squeeze: island.makesWay ? 1 : 0
    Behavior on squeeze {
        NumberAnimation { duration: 170; easing.type: Easing.InOutQuad }
    }
    transform: Scale {
        origin.x: pill.width / 2
        origin.y: -pill.above
        xScale: 1 - pill.squeeze * (1 - Math.min(1, Kirigami.Units.gridUnit * 6.5 / Math.max(1, pill.width)))
        yScale: 1 - pill.squeeze * (1 - Math.min(1, 5 / Math.max(1, pill.height + pill.above)))
    }

    implicitWidth: row.implicitWidth + 2 * pad + 2 * shoulder + (hanging ? 0 : bodyHeight * 0.3)
    implicitHeight: Kirigami.Units.gridUnit * 2
    Layout.minimumWidth: implicitWidth
    Layout.preferredWidth: implicitWidth
    Layout.maximumWidth: implicitWidth
    Layout.fillHeight: true

    function clock(ms) {
        const s = Math.ceil(ms / 1000);
        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), r = s % 60;
        return (h > 0 ? h + ":" + String(m).padStart(2, "0") : m) + ":" + String(r).padStart(2, "0");
    }

    Rectangle {
        visible: !pill.hanging
        y: pill.gap
        width: pill.width
        height: pill.bodyHeight + pill.reach
        radius: pill.bodyHeight / 2
        bottomLeftRadius: pill.island.expanded ? 0 : pill.bodyHeight / 2
        bottomRightRadius: pill.island.expanded ? 0 : pill.bodyHeight / 2
        color: pill.fill
    }
    Shape {
        id: shape
        visible: pill.hanging
        opacity: pill.island.expanded ? 0 : 1
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            id: outline
            readonly property real w: pill.width
            readonly property real s: pill.shoulder
            readonly property real top: -pill.above
            readonly property real bottom: pill.height
            readonly property real r: pill.radius
            fillColor: pill.fill
            strokeWidth: -1
            startX: 0
            startY: outline.top
            PathLine { x: outline.w; y: outline.top }
            PathArc {
                x: outline.w - outline.s
                y: outline.top + outline.s
                radiusX: outline.s
                radiusY: outline.s
                direction: PathArc.Counterclockwise
            }
            PathLine { x: outline.w - outline.s; y: outline.bottom - outline.r }
            PathArc {
                x: outline.w - outline.s - outline.r
                y: outline.bottom
                radiusX: outline.r
                radiusY: outline.r
            }
            PathLine { x: outline.s + outline.r; y: outline.bottom }
            PathArc {
                x: outline.s
                y: outline.bottom - outline.r
                radiusX: outline.r
                radiusY: outline.r
            }
            PathLine { x: outline.s; y: outline.top + outline.s }
            PathArc {
                x: 0
                y: outline.top
                radiusX: outline.s
                radiusY: outline.s
                direction: PathArc.Counterclockwise
            }
        }
    }
    Shape {
        visible: pill.hanging
        opacity: pill.island.expanded ? 1 : 0
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            id: joined
            readonly property real w: pill.width
            readonly property real s: pill.shoulder
            readonly property real top: -pill.above
            readonly property real bottom: pill.height + pill.reach
            fillColor: pill.fill
            strokeWidth: -1
            startX: 0
            startY: joined.top
            PathLine { x: joined.w; y: joined.top }
            PathArc {
                x: joined.w - joined.s
                y: joined.top + joined.s
                radiusX: joined.s
                radiusY: joined.s
                direction: PathArc.Counterclockwise
            }
            PathLine { x: joined.w - joined.s; y: joined.bottom - joined.s }
            PathArc {
                x: joined.w
                y: joined.bottom
                radiusX: joined.s
                radiusY: joined.s
                direction: PathArc.Counterclockwise
            }
            PathLine { x: 0; y: joined.bottom }
            PathArc {
                x: joined.s
                y: joined.bottom - joined.s
                radiusX: joined.s
                radiusY: joined.s
                direction: PathArc.Counterclockwise
            }
            PathLine { x: joined.s; y: joined.top + joined.s }
            PathArc {
                x: 0
                y: joined.top
                radiusX: joined.s
                radiusY: joined.s
                direction: PathArc.Counterclockwise
            }
        }
    }

    RowLayout {
        id: row
        opacity: 1 - pill.squeeze
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.verticalCenter: parent.verticalCenter
        anchors.verticalCenterOffset: pill.gap / 2
        spacing: Kirigami.Units.smallSpacing * 2

        Row {
            id: bars
            property int step: 0
            readonly property bool moving: pill.island.playing && visible && !pill.island.saving
            visible: pill.island.hasMusic
            Timer {
                interval: 83
                repeat: true
                running: bars.moving
                onTriggered: bars.step++
            }
            spacing: 2
            Layout.alignment: Qt.AlignVCenter
            Repeater {
                model: 3
                Rectangle {
                    id: bar
                    required property int index
                    width: 3
                    radius: 1.5
                    color: pill.cyan
                    anchors.bottom: parent.bottom
                    readonly property int low: 4 + index
                    readonly property int high: 13 - index * 3
                    height: bars.moving ? Math.round(low + (high - low) * (0.5 - 0.5 * Math.cos(bars.step * 83 / (560 + index * 160) * 2 * Math.PI))) : 6
                }
            }
            height: 14
        }

        PlasmaComponents.Label {
            textFormat: Text.PlainText
            id: time
            text: Qt.formatTime(pill.island.now, "HH:mm")
            color: "white"
            font.weight: Font.Bold
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.95 * pill.clockScale)
            Layout.alignment: Qt.AlignVCenter
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            id: date
            visible: Plasmoid.configuration.adaTarih !== false
            text: Tarih.yaz(pill.island.now, Plasmoid.configuration.adaTarihBicimi, Dil.yerel)
            color: "white"
            opacity: 0.72
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.8 * pill.clockScale)
            Layout.alignment: Qt.AlignVCenter
        }

        PlasmaComponents.Label {
            id: title
            readonly property bool singing: Plasmoid.configuration.adadaSoz === true && pill.island.lyricsSeen
            visible: pill.island.hasMusic && !timer.visible
            text: singing && pill.island.lyricLine !== "" ? pill.island.lyricLine : pill.island.track
            textFormat: Text.PlainText
            color: "white"
            elide: Text.ElideRight
            horizontalAlignment: singing ? Text.AlignHCenter : Text.AlignLeft
            opacity: pill.island.playing ? 0.9 : 0.6
            Layout.preferredWidth: singing ? Kirigami.Units.gridUnit * 17 : -1
            Layout.maximumWidth: Kirigami.Units.gridUnit * (singing ? 17 : 11)
            Layout.alignment: Qt.AlignVCenter
        }

        Rectangle {
            id: timer
            visible: pill.island.timerRunning || pill.island.timerDone
            color: pill.island.timerDone ? pill.amber : Qt.rgba(1, 1, 1, 0.1)
            radius: height / 2
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.1)
            implicitWidth: timerText.implicitWidth + Kirigami.Units.largeSpacing * 1.5
            Layout.alignment: Qt.AlignVCenter
            SequentialAnimation on opacity {
                running: pill.island.timerDone
                loops: Animation.Infinite
                NumberAnimation { to: 0.4; duration: 500 }
                NumberAnimation { to: 1; duration: 500 }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                id: timerText
                anchors.centerIn: parent
                text: pill.island.timerDone ? Dil.t("Süre doldu") : "⏱ " + pill.clock(pill.island.timerRemaining)
                color: pill.island.timerDone ? "#1a1300" : "white"
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                font.weight: Font.Bold
            }
        }

        Rectangle {
            visible: pill.island.phoneCode !== null
            color: pill.blue
            radius: height / 2
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.25)
            implicitWidth: codeRow.implicitWidth + Kirigami.Units.largeSpacing * 2
            Layout.alignment: Qt.AlignVCenter
            Row {
                id: codeRow
                anchors.centerIn: parent
                spacing: Kirigami.Units.smallSpacing
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    anchors.verticalCenter: parent.verticalCenter
                    text: Dil.t("Sensör ekranı kodu")
                    color: "white"
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                }
                PlasmaComponents.Label {
                    anchors.verticalCenter: parent.verticalCenter
                    text: pill.island.phoneCode ? pill.island.phoneCode.rakamlar : ""
                    textFormat: Text.PlainText
                    color: "white"
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.92)
                    font.weight: Font.Bold
                }
            }
        }

        AdarevaIcon {
            visible: pill.island.upkeepRunning && pill.island.upkeepLeft <= 0
            name: "bakim"
            color: pill.amber
            implicitWidth: Math.round(Kirigami.Units.gridUnit * 0.95)
            Layout.alignment: Qt.AlignVCenter
        }
        Rectangle {
            visible: pill.island.upkeepLeft > 0
            color: pill.amber
            radius: height / 2
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.1)
            implicitWidth: leftRow.implicitWidth + Kirigami.Units.largeSpacing * 1.5
            Layout.alignment: Qt.AlignVCenter
            Row {
                id: leftRow
                anchors.centerIn: parent
                spacing: 3
                AdarevaIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    name: "guc"
                    color: "#1a1300"
                    weight: 2.4
                    width: Math.round(Kirigami.Units.gridUnit * 0.72)
                    height: width
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    anchors.verticalCenter: parent.verticalCenter
                    text: pill.clock(pill.island.upkeepLeft)
                    color: "#1a1300"
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                    font.weight: Font.Bold
                }
            }
        }

        Rectangle {
            id: badge
            visible: pill.island.unread > 0
            color: pill.blue
            radius: height / 2
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 0.95)
            implicitWidth: Math.max(implicitHeight, count.implicitWidth + 8)
            Layout.alignment: Qt.AlignVCenter
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                id: count
                anchors.centerIn: parent
                text: pill.island.unread
                color: "white"
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                font.weight: Font.Bold
            }
        }
    }

    MouseArea {
        id: hover
        anchors.fill: parent
        anchors.topMargin: pill.hanging ? -pill.above : 0
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        onContainsMouseChanged: pill.island.overPill = containsMouse
        onClicked: mouse => {
            if (mouse.button === Qt.MiddleButton) {
                pill.island.playPause();
            } else {
                pill.island.toggle();
            }
        }
    }

    DropArea {
        anchors.fill: parent
        keys: ["text/uri-list"]
        onEntered: drag => {
            if (drag.hasUrls) {
                pill.island.filesEnter(drag.urls);
            }
        }
        onExited: pill.island.filesLeave()
        onDropped: drop => {
            if (drop.hasUrls) {
                drop.accept(Qt.CopyAction);
                pill.island.filesDrop(drop.urls, {tur: "hepsi"});
            }
        }
    }
}
