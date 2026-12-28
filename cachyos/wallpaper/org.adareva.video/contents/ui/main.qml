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
    readonly property bool resting: onBattery && !asked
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
            video.source = "";
            video.source = Qt.binding(() => root.source);
            left = tries;
        }
    }
    Component.onCompleted: {
        ask();
        go();
    }
}
