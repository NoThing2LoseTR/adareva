import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasma5support as P5Support
import ".."

ColumnLayout {
    id: page

    required property var win
    property var d: null
    property double asked: 0
    readonly property bool folders: !!d && d.klasorler
    readonly property int unit: Kirigami.Units.gridUnit
    readonly property int rowHeight: Math.round(unit * 1.9)
    readonly property int dirHeight: Math.round(unit * 2.5)
    readonly property color dim: win.tint(0.65)

    spacing: Kirigami.Units.largeSpacing

    function wanted(all) {
        const first = Math.max(0, Math.floor(files.contentY / rowHeight) - 100);
        const q = {haber: all || !d ? 0 : d.haber, bas: first - first % 50, say: 350, gen: Math.round(map.width), yuk: Math.round(map.height)};
        return Object.keys(q).map(k => k + "=" + q[k]).join("&");
    }
    function took(v) {
        if (!v || v.ayni || !v.haber) {
            return;
        }
        const was = d;
        d = v;
        match(fileRows, v.satirlar ? v.satirlar.hepsi : 0);
        match(dirRows, v.parcalar ? v.parcalar.length : 0);
        match(boxes, v.harita ? v.harita.length : 0);
        if (was && (was.yer !== v.yer || was.klasorler !== v.klasorler)) {
            files.positionViewAtBeginning();
            dirs.positionViewAtBeginning();
        }
        if (was && (was.yer !== v.yer || was.sec !== v.sec)) {
            asked = 0;
        }
    }
    function match(rows, n) {
        if (rows.count < n) {
            rows.append(Array.from({length: n - rows.count}, () => ({bos: 0})));
        } else if (rows.count > n) {
            rows.remove(n, rows.count - n);
        }
    }
    function read(all) {
        win.api("GET", "/api/disk?" + wanted(all), null, took);
    }
    function press(what, no) {
        win.api("POST", "/api/disk", {is: what, no: no, sor: wanted(true)}, (v, status, said) => {
            took(v);
            if (!v) {
                read(true);
            }
            win.warn(v ? "" : said && said.hata || "");
        });
    }
    function fit(way, room) {
        const names = way.split(" › ");
        let out = way;
        for (let from = 2; from < names.length && ruler.advanceWidth(out) > room; from++) {
            out = names[0] + " › … › " + names.slice(from).join(" › ");
        }
        return out;
    }
    FontMetrics {
        id: ruler
        font: page.win.font
    }
    ListModel {
        id: fileRows
    }
    ListModel {
        id: dirRows
    }
    ListModel {
        id: boxes
    }
    onVisibleChanged: {
        asked = 0;
        if (visible) {
            press("gir");
        } else {
            win.warn("");
        }
    }
    Timer {
        interval: page.d && page.d.bitti ? 1500 : 500
        repeat: true
        running: page.visible
        onTriggered: page.read(false)
    }
    Timer {
        id: more
        interval: 40
        onTriggered: page.read(true)
    }
    function row(i) {
        const s = d && d.satirlar;
        return s && s.liste[i - s.bas] || null;
    }
    function check() {
        const s = d && d.satirlar;
        if (!s || !visible) {
            return;
        }
        const from = Math.floor(files.contentY / rowHeight), to = Math.min(s.hepsi, from + Math.ceil(files.height / rowHeight) + 1);
        if (from < s.bas || to > s.bas + s.liste.length) {
            more.restart();
        }
    }
    function open(v) {
        press(v.tur === "klasor" ? "yer" : "sec", v.no);
    }

    P5Support.DataSource {
        id: runner
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            disconnectSource(source);
            if (data["exit code"] !== 0 && page.shows) {
                Qt.openUrlExternally(page.address(page.shows.replace(/\/[^\/]*$/, "")));
            }
        }
    }
    property string shows: ""
    function address(path) {
        return "file://" + path.split("/").map(encodeURIComponent).join("/");
    }
    function show(v) {
        if (v.tur === "klasor") {
            Qt.openUrlExternally(address(v.goster));
        } else {
            shows = v.goster;
            const sq = s => "'" + s.replace(/'/g, "'\\''") + "'";
            runner.connectSource("busctl --user call org.freedesktop.FileManager1 /org/freedesktop/FileManager1 org.freedesktop.FileManager1 ShowItems ass 1 " + sq(address(v.goster)) + " ''");
        }
    }

    component Words: QQC2.Label {
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }
    component Dot: Rectangle {
        implicitWidth: Math.round(page.unit * 0.55)
        implicitHeight: implicitWidth
        radius: 3
    }
    component Card: Rectangle {
        radius: Kirigami.Units.cornerRadius
        color: page.win.tint(0.045)
        border.width: 1
        border.color: page.win.tint(0.07)
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                Words {
                    Layout.fillWidth: true
                    text: Dil.t("Disk alanı")
                    font.pixelSize: Math.round(page.unit * 1.45)
                    font.weight: Font.DemiBold
                }
                Words {
                    Layout.fillWidth: true
                    text: page.d ? page.d.soz : " "
                    opacity: 0.7
                }
            }
            QQC2.Button {
                visible: !!page.d
                text: page.d && page.d.bitti ? Dil.t("Yeniden tara") : Dil.t("Durdur")
                onClicked: page.press(page.d.bitti ? "tara" : "dur")
            }
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 3
            radius: 1.5
            opacity: page.d && !page.d.bitti ? 1 : 0
            color: page.win.tint(0.12)
            Rectangle {
                width: parent.width * (page.d ? page.d.oran : 0)
                height: parent.height
                radius: 1.5
                color: page.win.mark
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: Kirigami.Units.largeSpacing
        Item {
            id: way
            Layout.fillWidth: true
            implicitHeight: steps.implicitHeight
            clip: true
            Row {
                id: steps
                x: Math.min(0, way.width - width)
                spacing: Kirigami.Units.smallSpacing
                Repeater {
                    model: page.d ? page.d.yol : []
                    Row {
                        id: step
                        required property var modelData
                        required property int index
                        readonly property bool last: index === page.d.yol.length - 1
                        spacing: Kirigami.Units.smallSpacing
                        Words {
                            visible: step.index > 0
                            anchors.verticalCenter: parent.verticalCenter
                            text: "›"
                            opacity: 0.55
                        }
                        Words {
                            anchors.verticalCenter: parent.verticalCenter
                            text: step.modelData.ad
                            color: step.last ? page.win.ink : page.win.mark
                            font.weight: step.last ? Font.DemiBold : Font.Normal
                            font.underline: stepOver.hovered
                            HoverHandler {
                                id: stepOver
                                enabled: !step.last
                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                enabled: !step.last
                                onTapped: page.press("yer", step.modelData.no)
                            }
                        }
                    }
                }
            }
        }
        QQC2.ButtonGroup {
            id: views
        }
        Row {
            spacing: -1
            Repeater {
                model: [{id: "dosyalar", ad: Dil.t("Dosyalar")}, {id: "klasorler", ad: Dil.t("Klasörler")}]
                QQC2.Button {
                    required property var modelData
                    QQC2.ButtonGroup.group: views
                    checkable: true
                    checked: (modelData.id === "klasorler") === page.folders
                    text: modelData.ad
                    onClicked: page.press(modelData.id)
                }
            }
        }
    }

    Card {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: !page.folders
        readonly property bool wide: width > page.unit * 34
        readonly property real barRoom: Math.max(Kirigami.Units.largeSpacing * 2.2, bar.width + Kirigami.Units.largeSpacing)
        id: list
        component Cells: RowLayout {
            property bool head: false
            property string name
            property string place
            property string when
            property string size
            property color colour: "transparent"
            readonly property int weight: head ? Font.DemiBold : Font.Normal
            anchors.leftMargin: Kirigami.Units.largeSpacing * 1.5
            anchors.rightMargin: list.barRoom
            spacing: Kirigami.Units.largeSpacing
            id: cells
            Dot {
                color: cells.colour
            }
            Words {
                Layout.fillWidth: true
                Layout.preferredWidth: 52
                text: cells.name
                opacity: cells.head ? 0.65 : 1
                font.weight: cells.head ? Font.DemiBold : Font.Medium
                elide: Text.ElideMiddle
            }
            Words {
                Layout.fillWidth: true
                Layout.preferredWidth: 48
                text: page.fit(cells.place, width)
                opacity: 0.65
                font.weight: cells.weight
            }
            Words {
                visible: list.wide
                Layout.preferredWidth: page.unit * 6
                text: cells.when
                opacity: 0.65
                font.weight: cells.weight
            }
            Words {
                Layout.preferredWidth: page.unit * 4
                horizontalAlignment: Text.AlignRight
                text: cells.size
                opacity: cells.head ? 0.65 : 1
                font.weight: Font.DemiBold
            }
        }
        Cells {
            id: titles
            anchors.left: parent.left
            anchors.right: parent.right
            height: page.rowHeight
            head: true
            name: Dil.t("Dosya")
            place: Dil.t("Nerede")
            when: Dil.t("Son değişme")
            size: Dil.t("Boyut")
        }
        Rectangle {
            anchors.top: titles.bottom
            x: 1
            width: parent.width - 2
            height: 1
            color: page.win.tint(0.1)
        }
        ListView {
            id: files
            anchors.fill: parent
            anchors.topMargin: page.rowHeight + 1
            anchors.bottomMargin: 1
            clip: true
            model: fileRows
            boundsBehavior: Flickable.StopAtBounds
            cacheBuffer: page.rowHeight * 4
            onContentYChanged: page.check()
            onHeightChanged: page.check()
            QQC2.ScrollBar.vertical: QQC2.ScrollBar {
                id: bar
                minimumSize: 0.06
            }
            delegate: Rectangle {
                id: file
                required property int index
                readonly property var r: page.row(index)
                width: files.width
                height: page.rowHeight
                color: page.win.tint(r && page.d.sec === r.no ? 0.14 : fileOver.hovered ? 0.06 : 0)
                Cells {
                    anchors.fill: parent
                    visible: !!file.r
                    name: file.r ? file.r.ad : ""
                    place: file.r ? file.r.yer : ""
                    when: file.r ? file.r.zaman : ""
                    size: file.r ? file.r.boyut : ""
                    colour: file.r ? file.r.renk : "transparent"
                }
                HoverHandler {
                    id: fileOver
                }
                TapHandler {
                    enabled: !!file.r
                    onTapped: page.press("sec", file.r.no)
                }
            }
            footer: Column {
                width: files.width
                topPadding: Kirigami.Units.smallSpacing
                bottomPadding: Kirigami.Units.smallSpacing
                Repeater {
                    model: page.d && page.d.sonlar || []
                    Words {
                        required property string modelData
                        x: Kirigami.Units.largeSpacing * 1.5
                        width: parent.width - 2 * x
                        height: page.rowHeight * 0.85
                        verticalAlignment: Text.AlignVCenter
                        text: modelData
                        opacity: 0.65
                    }
                }
            }
        }
        Words {
            anchors.centerIn: files
            visible: !page.d || fileRows.count === 0
            text: page.d && page.d.bitti ? Dil.t("Burada 1 MB'tan büyük dosya yok") : Dil.t("Aranıyor…")
            opacity: 0.65
        }
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: page.folders
        spacing: Kirigami.Units.largeSpacing
        Card {
            Layout.fillHeight: true
            Layout.preferredWidth: Math.max(page.unit * 13, Math.min(page.unit * 19, page.width * 0.36))
            ListView {
                id: dirs
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                clip: true
                model: dirRows
                boundsBehavior: Flickable.StopAtBounds
                QQC2.ScrollBar.vertical: QQC2.ScrollBar {
                    id: dirBar
                }
                delegate: Rectangle {
                    id: dir
                    required property int index
                    readonly property var r: page.d && page.d.parcalar && page.d.parcalar[index] || null
                    readonly property bool presses: !!r && r.tur !== ""
                    width: dirs.width
                    height: page.dirHeight
                    radius: Kirigami.Units.cornerRadius
                    color: page.win.tint(r && r.tur === "dosya" && page.d.sec === r.no ? 0.14 : presses && dirOver.hovered ? 0.06 : 0)
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Kirigami.Units.largeSpacing
                        anchors.rightMargin: Math.max(Kirigami.Units.largeSpacing * 1.8, dirBar.width + Kirigami.Units.largeSpacing)
                        anchors.topMargin: Kirigami.Units.smallSpacing
                        anchors.bottomMargin: Kirigami.Units.smallSpacing
                        spacing: 0
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.largeSpacing
                            Dot {
                                color: dir.r ? dir.r.renk : "transparent"
                            }
                            Words {
                                Layout.fillWidth: true
                                text: dir.r ? dir.r.ad : ""
                            }
                            Words {
                                text: dir.r ? dir.r.boyut : ""
                                font.weight: Font.DemiBold
                            }
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.largeSpacing
                            Rectangle {
                                Layout.fillWidth: true
                                implicitHeight: 4
                                radius: 2
                                color: page.win.tint(0.1)
                                Rectangle {
                                    width: Math.max(3, parent.width * (dir.r ? dir.r.oran : 0))
                                    height: 4
                                    radius: 2
                                    color: page.win.mark
                                }
                            }
                            Words {
                                Layout.preferredWidth: page.unit * 1.9
                                horizontalAlignment: Text.AlignRight
                                text: dir.r ? dir.r.pay : ""
                                font: Kirigami.Theme.smallFont
                                opacity: 0.65
                            }
                        }
                    }
                    HoverHandler {
                        id: dirOver
                    }
                    TapHandler {
                        enabled: dir.presses
                        onTapped: page.open(dir.r)
                    }
                }
            }
        }
        Rectangle {
            id: map
            Layout.fillWidth: true
            Layout.fillHeight: true
            radius: Kirigami.Units.cornerRadius
            color: page.win.tint(0.06)
            clip: true
            onWidthChanged: more.restart()
            onHeightChanged: more.restart()
            property var under: null
            Repeater {
                model: boxes
                Rectangle {
                    id: box
                    required property int index
                    readonly property var r: page.d && page.d.harita && page.d.harita[index] || null
                    x: r ? r.x + 1 : 0
                    y: r ? r.y + 1 : 0
                    width: r ? r.w - 2 : 0
                    height: r ? r.h - 2 : 0
                    radius: 3
                    color: !r ? "transparent" : r.tutar ? page.win.tint(0.13) : r.renk
                    border.width: r && r.tur === "dosya" && page.d.sec === r.no ? 2 : 0
                    border.color: "white"
                    Rectangle {
                        anchors.fill: parent
                        radius: 3
                        color: "white"
                        opacity: boxOver.containsMouse && box.r && box.r.tur !== "" ? 0.13 : 0
                    }
                    Words {
                        x: 7
                        y: 4
                        width: parent.width - 12
                        visible: box.width > 46 && box.height > 25
                        text: box.r ? box.r.ad : ""
                        color: box.r && box.r.tutar ? page.win.ink : "white"
                        font.weight: Font.Medium
                    }
                    Words {
                        x: 7
                        y: 4 + page.unit
                        width: parent.width - 12
                        visible: box.r && !box.r.tutar && box.width > 58 && box.height > page.unit * 2.4
                        text: box.r ? box.r.boyut : ""
                        color: "white"
                        font: Kirigami.Theme.smallFont
                    }
                    QQC2.ToolTip.text: box.r ? box.r.ad + "  " + box.r.boyut : ""
                    QQC2.ToolTip.visible: boxOver.containsMouse && !(box.r && box.r.tutar)
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    MouseArea {
                        id: boxOver
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: box.r && box.r.tur !== "" ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: {
                            if (box.r && box.r.tur !== "") {
                                page.open(box.r);
                            }
                        }
                    }
                }
            }
        }
    }

    RowLayout {
        id: foot
        Layout.fillWidth: true
        Layout.minimumHeight: page.unit * 3.2
        Layout.maximumHeight: page.unit * 3.2
        spacing: Kirigami.Units.smallSpacing
        readonly property var v: page.d ? page.d.alt : null
        readonly property var act: v && v.is || null
        ColumnLayout {
            Layout.fillWidth: true
            Layout.rightMargin: Kirigami.Units.largeSpacing
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing
                Words {
                    Layout.maximumWidth: foot.width * 0.5
                    text: foot.v ? foot.v.ad : ""
                    font.weight: Font.DemiBold
                    elide: Text.ElideMiddle
                }
                Words {
                    text: foot.v ? foot.v.boyut : ""
                    font.weight: Font.DemiBold
                    opacity: 0.75
                }
                Item {
                    Layout.fillWidth: true
                }
            }
            Words {
                Layout.fillWidth: true
                text: page.asked > 0 ? Dil.t("Çöp kutusundan geri alabilirsin.") : foot.v ? foot.v.not : ""
                font: Kirigami.Theme.smallFont
                opacity: 0.7
                wrapMode: Text.Wrap
                maximumLineCount: 2
            }
        }
        QQC2.Button {
            visible: !!foot.v && !!foot.v.goster
            text: foot.v && foot.v.tur === "dosya" ? Dil.t("Klasöründe göster") : Dil.t("Klasörü aç")
            onClicked: page.show(foot.v)
        }
        QQC2.Button {
            visible: !!foot.act && foot.act.tur === "bakim" && page.win.free(page.win.jobs[foot.act.id])
            text: Dil.t("O işi seç")
            onClicked: page.win.takeJob(foot.act.id)
        }
        QQC2.AbstractButton {
            id: bin
            visible: !!foot.act && foot.act.tur === "cop"
            text: page.asked > 0 ? Dil.t("Evet, çöp kutusuna gönder") : Dil.t("Çöp kutusuna gönder")
            hoverEnabled: true
            padding: Kirigami.Units.smallSpacing * 1.5
            leftPadding: page.unit
            rightPadding: page.unit
            contentItem: Words {
                text: bin.text
                color: "white"
                font.weight: Font.DemiBold
                horizontalAlignment: Text.AlignHCenter
            }
            background: Rectangle {
                radius: Kirigami.Units.cornerRadius
                color: Qt.lighter(page.asked > 0 ? "#d92d20" : "#7a2620", bin.hovered ? 1.15 : 1)
                border.width: bin.visualFocus ? 2 : 0
                border.color: page.win.mark
            }
            onClicked: {
                if (page.asked === 0) {
                    page.asked = Date.now();
                } else if (Date.now() - page.asked >= 600) {
                    page.asked = 0;
                    page.press(foot.v.tur === "klasor" ? "cop-klasor" : "cop-dosya", foot.v.no);
                }
            }
        }
    }
}
