import QtQuick
import QtQuick.Window
import QtMultimedia
import org.kde.plasma.plasmoid

WallpaperItem {
    id: root

    readonly property string mine: root.configuration.Video || ""
    readonly property bool desktop: mine !== ""
    readonly property var named: {
        try {
            const v = JSON.parse(root.configuration.Videolar || "{}");
            return v && typeof v === "object" ? v : {};
        } catch (e) {
            return {};
        }
    }
    readonly property bool portrait: root.height > root.width
    readonly property string source: desktop ? mine : named[Screen.name] || (portrait ? root.configuration.Dikey || root.configuration.Yatay : root.configuration.Yatay || root.configuration.Dikey) || ""

    readonly property bool covered: windows.item ? windows.item.covered : false
    readonly property bool locked: lock.item ? lock.item.locked : false
    readonly property bool onBattery: battery.item ? battery.item.onBattery : false
    readonly property double askedAt: Number(root.configuration.Istendi || 0)
    property bool asked: false
    readonly property double restSince: Number(root.configuration.Dinlen || 0)
    readonly property bool resting: onBattery && !asked || restSince > askedAt
    function ask() {
        asked = onBattery && Date.now() - askedAt < 60000;
    }
    onAskedAtChanged: ask()
    onOnBatteryChanged: ask()
    readonly property bool stopped: root.configuration.Durdu === true
    readonly property bool still: desktop && (stopped || covered || locked || resting)
    onStillChanged: go()

    function go() {
        if (still) {
            video.pause();
        } else {
            video.play();
        }
    }

    Loader {
        id: windows
        active: root.desktop && root.configuration.Duraklat !== "hic"
        source: "Pencereler.qml"
        onLoaded: item.onlyFullScreen = Qt.binding(() => root.configuration.Duraklat === "tam")
    }
    Loader {
        id: lock
        active: root.desktop
        source: "Kilit.qml"
    }
    Loader {
        id: battery
        active: root.desktop && root.configuration.PildeDur !== false
        source: "Pil.qml"
    }

    Rectangle {
        anchors.fill: parent
        color: "black"
    }
    Video {
        id: video
        anchors.fill: parent
        visible: root.source !== ""
        source: root.source
        muted: true
        loops: MediaPlayer.Infinite
        fillMode: VideoOutput.PreserveAspectCrop
        onSourceChanged: {
            again.left = again.most;
            root.go();
        }
        onErrorOccurred: (error, text) => {
            console.warn("Adareva Video:", source, text);
            again.start();
        }
    }
    Timer {
        id: again
        readonly property int most: 30
        property int left: most
        interval: 10000
        onTriggered: {
            if (left <= 0) {
                return;
            }
            const tries = left - 1;
            root.reopen();
            left = tries;
        }
    }
    function reopen() {
        video.source = "";
        video.source = Qt.binding(() => root.source);
    }
    Timer {
        id: eye
        property int at: -1
        property int stuck: 0
        property int moving: 0
        property int patience: 3
        interval: 4900
        repeat: true
        running: !root.still && root.source !== "" && !again.running
        onRunningChanged: {
            at = -1;
            stuck = moving = 0;
        }
        onTriggered: {
            const before = at;
            at = video.position;
            if (before === -1) {
                return;
            }
            if (at !== before || (video.duration > 0 && video.duration < 1000)) {
                stuck = 0;
                moving++;
                if (moving > 3) {
                    patience = 3;
                }
                return;
            }
            moving = 0;
            stuck++;
            if (stuck >= patience) {
                console.warn("Adareva Video: " + root.source + " duruyordu (" + at + " ms), yeniden açılıyor");
                patience = Math.min(60, patience * 2);
                stuck = 0;
                at = -1;
                root.reopen();
            }
        }
    }
    Component.onCompleted: {
        ask();
        go();
    }
}
