import QtQuick
import "cizgi.js" as Cizgi

Canvas {
    id: line

    property string kind: "cubuk"
    property bool playing: false
    property var part: () => 0.6
    property real position: 0
    property bool held: false
    property real dragged: 0
    property string song: ""
    property color accent: "#3daee9"
    property color textColor: "white"
    property var service: null
    property bool sparing: false
    property bool still: false

    readonly property var motion: Cizgi.hareket(service === null)
    property var heard: Cizgi.sessiz()
    property real heardAt: 0
    property var request: null
    property int readTo: 0

    readonly property string shape: still ? "duz" : kind
    readonly property bool listening: visible && playing && service !== null && shape !== "duz"
    onListeningChanged: listening ? ask() : hangUp()
    Component.onCompleted: if (listening) {
        ask();
    }
    Component.onDestruction: hangUp()
    onShapeChanged: requestPaint()
    onPositionChanged: requestPaint()
    onDraggedChanged: requestPaint()
    onHeldChanged: requestPaint()
    onSongChanged: requestPaint()
    onAccentChanged: requestPaint()
    onTextColorChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    function ask() {
        hangUp();
        service.hazir(() => {
            if (listening && request === null) {
                hear();
            }
        });
    }
    function hear() {
        const x = new XMLHttpRequest();
        request = x;
        readTo = 0;
        x.onreadystatechange = function () {
            if (line.request !== x) {
                return;
            }
            if (x.readyState >= XMLHttpRequest.LOADING) {
                const all = x.responseText;
                const end = all.lastIndexOf("\n");
                if (end > line.readTo) {
                    const s = Cizgi.oku(all.slice(all.lastIndexOf("\n", end - 1) + 1, end));
                    line.readTo = end;
                    if (s) {
                        line.heard = s;
                        line.heardAt = Date.now();
                    }
                }
            }
            if (x.readyState === XMLHttpRequest.DONE) {
                line.request = null;
                if (x.status === 403) {
                    line.service.anahtar = "";
                }
                if (line.listening) {
                    again.interval = x.status === 200 ? 1 : 3000;
                    again.restart();
                }
            }
        };
        x.open("GET", service.adres + "/api/ses");
        x.setRequestHeader("X-Adareva", service.anahtar);
        x.send();
    }
    function hangUp() {
        again.stop();
        const x = request;
        request = null;
        if (x) {
            x.abort();
        }
    }
    Timer {
        id: again
        onTriggered: if (line.listening) {
            line.ask();
        }
    }

    function sound(now) {
        return service !== null && now - heardAt < 1500 ? heard : Cizgi.uydur(now);
    }

    FrameAnimation {
        id: frames
        property real drawn: 0
        property bool moving: false
        running: line.visible && line.shape !== "duz" && (line.playing || moving)
        onTriggered: {
            const now = Date.now();
            if (now - drawn < (line.sparing ? 31 : 15)) {
                return;
            }
            drawn = now;
            Cizgi.ilerle(line.motion, now, line.playing, line.sound(now));
            moving = !Cizgi.duruyor(line.motion, line.playing);
            line.requestPaint();
        }
    }

    onPaint: {
        const c = getContext("2d");
        c.reset();
        Cizgi.ciz(c, width, height, {kind: shape, played: held ? dragged : part(), seed: Cizgi.tohum(song), accent: accent, text: textColor, held: held}, motion);
    }
}
