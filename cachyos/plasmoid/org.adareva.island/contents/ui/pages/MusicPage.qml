import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui
import "../cizgi.js" as Cizgi
import "../../code/tepsi.js" as Tepsi

Item {
    id: page

    required property var island
    readonly property var player: island.player
    readonly property bool shown: visible && island.expanded
    readonly property real length: player ? (player.length ?? 0) : 0
    readonly property real position: player ? (player.position ?? 0) : 0
    property real positionAt: Date.now()
    onPositionChanged: positionAt = Date.now()
    Connections {
        target: page.island
        function onPlayingChanged() {
            page.player?.updatePosition();
            page.positionAt = Date.now();
            page.readSound();
        }
        function onTrackChanged() {
            page.player?.updatePosition();
            page.positionAt = Date.now();
        }
    }
    function part() {
        if (length <= 0) {
            return 0;
        }
        const rate = player && player.rate > 0 ? player.rate : 1;
        const gone = island.playing ? Math.min(5000, Date.now() - positionAt) * 1000 * rate : 0;
        return Math.min(1, (position + gone) / length);
    }

    property var sound: null
    property int soundTurn: 0
    function readSound() {
        if (!shown || !player || volume.pressed || soundSet.running) {
            return;
        }
        const turn = ++soundTurn;
        const who = {pids: [player.kdePid ?? 0, player.instancePid ?? 0], adlar: [player.desktopEntry ?? "", player.identity ?? ""], parca: island.track, caliyor: island.playing};
        island.run("pactl -f json list sink-inputs; echo; echo ---; ps -eo pid=,ppid=", (code, out) => {
            if (turn === page.soundTurn) {
                page.sound = Tepsi.playerStreams(out, who);
            }
        });
    }
    function setSound(v) {
        const s = sound;
        if (!s) {
            return;
        }
        soundTurn++;
        sound = {nolar: s.nolar, ses: v, sessiz: false};
        soundSet.unmute = soundSet.unmute || s.sessiz;
        if (!soundSet.running) {
            soundSet.start();
        }
    }
    function muteSound() {
        const s = sound;
        if (!s) {
            return;
        }
        soundTurn++;
        sound = {nolar: s.nolar, ses: s.ses, sessiz: !s.sessiz};
        island.run(s.nolar.map(n => "pactl set-sink-input-mute " + n + (s.sessiz ? " 0" : " 1")).join("; "));
    }
    Timer {
        id: soundSet
        property bool unmute: false
        interval: 100
        onTriggered: {
            if (page.sound) {
                const at = Math.round(page.sound.ses * 100) + "%";
                page.island.run(page.sound.nolar.map(n => (unmute ? "pactl set-sink-input-mute " + n + " 0; " : "") + "pactl set-sink-input-volume " + n + " " + at).join("; "));
            }
            unmute = false;
        }
    }
    onPlayerChanged: {
        sound = null;
        soundTurn++;
        soundSet.stop();
        readSound();
    }
    Timer {
        interval: 2500
        repeat: true
        running: page.shown && page.island.hasMusic
        triggeredOnStart: true
        onTriggered: page.readSound()
    }

    function go(us) {
        const from = part() * length;
        try {
            player.position = us;
        } catch (e) {
            player.Seek(us - from);
        }
        positionAt = Date.now();
        player.updatePosition();
    }

    function clock(us) {
        const s = Math.max(0, Math.floor(us / 1000000));
        const m = Math.floor(s / 60);
        return m + ":" + String(s % 60).padStart(2, "0");
    }

    readonly property color accent: {
        const c = art.visible && vivid(cover.highlight) ? cover.highlight : Kirigami.Theme.highlightColor;
        return vivid(c) ? Qt.hsla(c.hslHue, Math.max(0.55, c.hslSaturation), Math.min(0.78, Math.max(0.66, c.hslLightness)), 1) : Kirigami.Theme.textColor;
    }
    function vivid(c) {
        return c.hslHue >= 0 && c.hslSaturation > 0.12;
    }
    Kirigami.ImageColors {
        id: cover
        source: art
    }

    Timer {
        interval: 1000
        repeat: true
        running: page.shown && page.island.playing
        triggeredOnStart: true
        onTriggered: page.player?.updatePosition()
    }

    readonly property real wantedHeight: page.island.hasMusic ? playing.implicitHeight + Kirigami.Units.largeSpacing * 2 : idle.implicitHeight + Kirigami.Units.largeSpacing * 6

    component Chip: Rectangle {
        property alias text: words.text
        property color ink: Kirigami.Theme.textColor
        implicitWidth: words.implicitWidth + Kirigami.Units.largeSpacing * 2
        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.15)
        radius: height / 2
        color: Qt.alpha(ink, 0.12)
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            id: words
            anchors.centerIn: parent
            width: Math.min(implicitWidth, parent.width - Kirigami.Units.largeSpacing)
            elide: Text.ElideRight
            color: parent.ink
            opacity: 0.85
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
        }
    }

    ColumnLayout {
        id: playing
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        visible: page.island.hasMusic
        spacing: Kirigami.Units.largeSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing * 2

            Rectangle {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 5
                Layout.preferredHeight: Kirigami.Units.gridUnit * 5
                radius: Kirigami.Units.cornerRadius * 2
                color: Qt.alpha(Kirigami.Theme.textColor, 0.08)
                Kirigami.ShadowedImage {
                    id: art
                    anchors.fill: parent
                    radius: parent.radius
                    color: "transparent"
                    source: page.player ? (page.player.artUrl ?? "") : ""
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    sourceSize.width: 256
                    sourceSize.height: 256
                    visible: status === Image.Ready
                    onStatusChanged: if (status === Image.Ready) {
                        cover.update();
                    }
                }
                Rectangle {
                    anchors.fill: parent
                    visible: art.visible
                    radius: parent.radius
                    color: "black"
                    opacity: page.island.playing ? 0 : 0.4
                    Behavior on opacity {
                        NumberAnimation {
                            duration: Kirigami.Units.longDuration
                        }
                    }
                }
                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: Kirigami.Units.iconSizes.large
                    height: width
                    source: "media-album-cover"
                    visible: !art.visible
                    opacity: 0.6
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: page.island.track
                    font.weight: Font.Bold
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 1.15)
                    elide: Text.ElideRight
                    maximumLineCount: 2
                    wrapMode: Text.Wrap
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: page.island.artist
                    visible: text !== ""
                    elide: Text.ElideRight
                    color: page.accent
                    font.weight: Font.DemiBold
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing
                    Chip {
                        visible: text !== ""
                        text: page.player ? (page.player.identity ?? "") : ""
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 9
                        readonly property bool raises: !!(page.player && page.player.canRaise)
                        TapHandler {
                            enabled: parent.raises
                            onTapped: {
                                page.player.Raise();
                                page.island.expanded = false;
                            }
                        }
                        HoverHandler {
                            id: overPlayer
                            enabled: parent.raises
                            cursorShape: Qt.PointingHandCursor
                        }
                        QQC2.ToolTip.text: Ui.Dil.t("Penceresini aç")
                        QQC2.ToolTip.visible: overPlayer.hovered
                    }
                    Chip {
                        visible: !page.island.playing
                        ink: page.accent
                        text: Ui.Dil.t("Duraklatıldı")
                    }
                    Item {
                        Layout.fillWidth: true
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: false
                Layout.alignment: Qt.AlignVCenter
                spacing: Kirigami.Units.smallSpacing
                RowLayout {
                    Layout.alignment: Qt.AlignHCenter
                    spacing: Kirigami.Units.largeSpacing * 2
                    PlasmaComponents.ToolButton {
                        icon.name: "media-skip-backward"
                        icon.width: Kirigami.Units.iconSizes.smallMedium
                        icon.height: Kirigami.Units.iconSizes.smallMedium
                        enabled: page.player ? page.player.canGoPrevious : false
                        onClicked: page.player.Previous()
                    }
                    Rectangle {
                        id: play
                        Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 2.6)
                        Layout.preferredHeight: Layout.preferredWidth
                        radius: width / 2
                        color: press.pressed ? Qt.darker(page.accent, 1.15) : over.hovered ? Qt.lighter(page.accent, 1.08) : page.accent
                        scale: press.pressed ? 0.95 : 1
                        Behavior on scale {
                            NumberAnimation {
                                duration: Kirigami.Units.shortDuration
                            }
                        }
                        Row {
                            anchors.centerIn: parent
                            visible: page.island.playing
                            spacing: Math.round(play.width * 0.11)
                            Repeater {
                                model: 2
                                Rectangle {
                                    width: Math.round(play.width * 0.11)
                                    height: Math.round(play.width * 0.36)
                                    radius: width / 2
                                    color: "#141414"
                                }
                            }
                        }
                        Canvas {
                            anchors.centerIn: parent
                            anchors.horizontalCenterOffset: Math.round(play.width * 0.03)
                            width: Math.round(play.width * 0.42)
                            height: width
                            visible: !page.island.playing
                            onPaint: {
                                const c = getContext("2d");
                                c.reset();
                                c.fillStyle = c.strokeStyle = "#141414";
                                c.lineWidth = 3;
                                c.lineJoin = "round";
                                c.beginPath();
                                c.moveTo(width * 0.2, height * 0.14);
                                c.lineTo(width * 0.86, height * 0.5);
                                c.lineTo(width * 0.2, height * 0.86);
                                c.closePath();
                                c.fill();
                                c.stroke();
                            }
                        }
                        HoverHandler {
                            id: over
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler {
                            id: press
                            onTapped: page.island.playPause()
                        }
                        Accessible.role: Accessible.Button
                        Accessible.name: page.island.playing ? Ui.Dil.t("Duraklat") : Ui.Dil.t("Çal")
                        Accessible.onPressAction: page.island.playPause()
                    }
                    PlasmaComponents.ToolButton {
                        icon.name: "media-skip-forward"
                        icon.width: Kirigami.Units.iconSizes.smallMedium
                        icon.height: Kirigami.Units.iconSizes.smallMedium
                        enabled: page.player ? page.player.canGoNext : false
                        onClicked: page.player.Next()
                    }
                }
                RowLayout {
                    id: volumeRow
                    objectName: "calaninSesi"
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.round(Kirigami.Units.gridUnit * 1.3)
                    spacing: Kirigami.Units.smallSpacing
                    opacity: page.sound ? 1 : 0
                    enabled: page.sound !== null
                    readonly property bool silent: !!page.sound && (page.sound.sessiz || page.sound.ses === 0)
                    Ui.AdarevaIcon {
                        Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 1.05)
                        Layout.preferredHeight: Layout.preferredWidth
                        name: volumeRow.silent ? "sessiz" : "hoparlor"
                        opacity: 0.75
                        HoverHandler {
                            id: overMute
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler {
                            onTapped: page.muteSound()
                        }
                        QQC2.ToolTip.text: page.sound && page.sound.sessiz ? Ui.Dil.t("Çalanın sesini aç") : Ui.Dil.t("Çalanın sesini kapat")
                        QQC2.ToolTip.visible: overMute.hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                    PlasmaComponents.Slider {
                        id: volume
                        Layout.fillWidth: true
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                        from: 0
                        to: 1
                        stepSize: 0.01
                        value: page.sound && !page.sound.sessiz ? Math.min(1, page.sound.ses) : 0
                        onMoved: page.setSound(value)
                        Accessible.name: Ui.Dil.t("Çalanın sesi")
                    }
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Ui.SoundLine {
                id: seek
                Layout.fillWidth: true
                Layout.preferredHeight: 44
                visible: page.shown && page.island.hasMusic
                kind: Plasmoid.configuration.muzikCizgisi || "cubuk"
                playing: page.island.playing
                song: page.island.track + "\n" + page.island.artist
                accent: page.accent
                textColor: Kirigami.Theme.textColor
                service: page.island.service
                sparing: page.island.onBattery
                still: page.island.saving
                part: page.part
                position: page.position
                MouseArea {
                    anchors.fill: parent
                    enabled: page.length > 0 && page.player !== null && page.player.canSeek === true
                    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                    preventStealing: true
                    function at(m) {
                        return Math.min(1, Math.max(0, m.x / width));
                    }
                    onPressed: m => {
                        seek.dragged = at(m);
                        seek.held = true;
                    }
                    onPositionChanged: m => {
                        if (seek.held) {
                            seek.dragged = at(m);
                        }
                    }
                    onReleased: m => {
                        seek.held = false;
                        page.go(Math.round(at(m) * page.length));
                    }
                    onCanceled: seek.held = false
                }
            }
            Item {
                Layout.fillWidth: true
                implicitHeight: way.implicitHeight
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    anchors.left: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    text: page.length > 0 ? page.clock(seek.held ? seek.dragged * page.length : page.position) : "--:--"
                    opacity: 0.7
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.75)
                    font.features: ({"tnum": 1})
                }
                Rectangle {
                    id: way
                    objectName: "cizim"
                    anchors.centerIn: parent
                    implicitWidth: wayRow.implicitWidth + Kirigami.Units.largeSpacing * 2
                    implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.2)
                    radius: height / 2
                    color: Qt.alpha(Kirigami.Theme.textColor, wayTap.pressed ? 0.18 : wayOver.hovered ? 0.14 : 0.08)
                    Row {
                        id: wayRow
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing
                        Ui.AdarevaIcon {
                            anchors.verticalCenter: parent.verticalCenter
                            width: Math.round(Kirigami.Units.gridUnit * 0.75)
                            height: width
                            name: "gorev"
                            weight: 2
                            opacity: 0.7
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            text: Ui.Dil.t(Cizgi.adi(seek.kind))
                            opacity: 0.7
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                        }
                    }
                    property bool known: false
                    HoverHandler {
                        id: wayOver
                        cursorShape: Qt.PointingHandCursor
                        onHoveredChanged: way.known = false
                    }
                    TapHandler {
                        id: wayTap
                        onTapped: {
                            way.known = true;
                            Plasmoid.configuration.muzikCizgisi = Cizgi.sonraki(seek.kind);
                        }
                    }
                    QQC2.ToolTip.text: Ui.Dil.t("Çizginin çizimini değiştir")
                    QQC2.ToolTip.visible: wayOver.hovered && !known
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    text: page.length > 0 ? page.clock(page.length) : "--:--"
                    opacity: 0.7
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.75)
                    font.features: ({"tnum": 1})
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: page.island.lyricsOn && page.island.lyrics.length > 0
            spacing: 0
            PlasmaComponents.Label {
                id: line
                readonly property int at: page.island.lyricNow
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: (at >= 0 && at < page.island.lyrics.length ? page.island.lyrics[at].s : "") || "♪"
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font.weight: Font.Bold
            }
            PlasmaComponents.Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: (line.at + 1 < page.island.lyrics.length ? page.island.lyrics[line.at + 1].s : "") || " "
                textFormat: Text.PlainText
                elide: Text.ElideRight
                opacity: 0.6
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.75)
            }
        }

        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            visible: sources.count > 2
            spacing: Kirigami.Units.smallSpacing
            Repeater {
                id: sources
                model: page.island.players
                PlasmaComponents.ToolButton {
                    required property int index
                    required property string iconName
                    required property string identity
                    required property bool isMultiplexer
                    readonly property bool narrow: sources.count > 4
                    text: isMultiplexer ? Ui.Dil.t("Kendiliğinden") : identity.replace(/</g, "‹")
                    display: narrow ? QQC2.AbstractButton.IconOnly : QQC2.AbstractButton.TextBesideIcon
                    icon.name: isMultiplexer && !narrow ? "" : iconName
                    icon.width: Kirigami.Units.iconSizes.small
                    icon.height: Kirigami.Units.iconSizes.small
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 8
                    checked: page.island.players.currentIndex === index
                    onClicked: page.island.players.currentIndex = index
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: narrow && hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
            }
        }

        Item {
            Layout.fillHeight: true
        }
    }

    ColumnLayout {
        id: idle
        anchors.centerIn: parent
        visible: !page.island.hasMusic
        spacing: Kirigami.Units.largeSpacing
        Kirigami.Icon {
            Layout.alignment: Qt.AlignHCenter
            source: "media-playback-stopped"
            Layout.preferredWidth: Kirigami.Units.iconSizes.huge
            Layout.preferredHeight: Kirigami.Units.iconSizes.huge
            opacity: 0.5
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.alignment: Qt.AlignHCenter
            text: Ui.Dil.t("Şu an bir şey çalmıyor")
            opacity: 0.7
        }
    }
}
