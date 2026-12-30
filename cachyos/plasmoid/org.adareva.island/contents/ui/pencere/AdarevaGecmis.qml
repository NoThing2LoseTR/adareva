import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import ".."
import "../gecmis.js" as Gecmis

QQC2.ApplicationWindow {
    id: win

    title: Dil.t("Geçmiş")
    onTitleChanged: Application.name = win.title
    width: Math.min(unit * 62, Screen.desktopAvailableWidth * 0.92)
    height: Math.min(unit * 42, Screen.desktopAvailableHeight * 0.88)
    minimumWidth: Math.min(width, unit * 50)
    minimumHeight: Math.min(height, unit * 28)
    visible: false

    readonly property int port: Number(Application.arguments[Application.arguments.length - 1]) || 8642
    readonly property int unit: Kirigami.Units.gridUnit
    readonly property int gap: Kirigami.Units.largeSpacing
    readonly property color ink: Kirigami.Theme.textColor
    readonly property bool light: Kirigami.Theme.backgroundColor.hslLightness > 0.5
    readonly property color mark: Kirigami.Theme.linkColor
    readonly property color warn: Kirigami.Theme.negativeTextColor
    function tint(a) {
        return Qt.rgba(ink.r, ink.g, ink.b, a);
    }
    function strong(c) {
        return light ? Qt.darker(c, 1.55) : c;
    }
    function veil(c, a) {
        const v = Qt.color(c);
        return Qt.rgba(v.r, v.g, v.b, a);
    }

    function points(lines) {
        return lines.map(l => l.map(p => Qt.point(p.x, p.y)));
    }

    property int length: Gecmis.UZUNLUKLAR.length
    readonly property bool whole: length >= Gecmis.UZUNLUKLAR.length
    property double until: 0
    property double at: 0
    property bool moment: false
    property string app: ""
    property string order: "islemci"
    property var seen: null
    property var then: null
    property bool noting: true
    property bool reached: true
    property bool sure: false
    property bool leftOver: false
    property int fronts: -1

    readonly property int long: seen ? Gecmis.uzun(seen.aralik) : 0
    readonly property bool any: !!seen && seen.ilk !== null
    readonly property var columns: !seen ? [] : seen.kendi && seen.kendi.ad === app && app !== "" ? seen.kendi.sutunlar : seen.sutunlar
    readonly property int column: !seen ? -1 : at > 0 ? Gecmis.sutun(seen.aralik, at) : Gecmis.sonDolu(seen.sutunlar)
    readonly property var span: column < 0 ? null : Gecmis.dilim(seen.aralik, column)
    readonly property var strips: Dil.en, seen ? Gecmis.seritler(words, columns) : []
    readonly property bool card: !!seen && Gecmis.encok(seen.sutunlar, Gecmis.EKRAN_EN) !== null
    readonly property var words: ({
        en: Dil.en,
        t: s => Dil.t(s),
        yuzde: n => Dil.yuzde(n),
        sayi: (n, places) => n.toLocaleString(Dil.yerel, "f", places),
        tarih: (ms, how) => new Date(ms).toLocaleString(Dil.yerel, how),
        karsilastir: (a, b) => a.localeCompare(b)
    })

    Servis {
        id: servis
        port: win.port
    }
    property int question: 0
    function clock() {
        return Math.floor(Date.now() / 1000);
    }
    function ask() {
        const no = ++question;
        const parts = [];
        if (!whole) {
            const to = until > 0 ? until : clock();
            parts.push("bas=" + Math.round(to - Gecmis.UZUNLUKLAR[length]), "son=" + Math.round(to));
        }
        if (app !== "") {
            parts.push("uygulama=" + encodeURIComponent(app));
        }
        servis.sor("GET", "/api/gecmis?" + parts.join("&"), null, (status, v) => {
            if (no !== question) {
                return;
            }
            reached = status === 200;
            if (status !== 200 || !v) {
                return;
            }
            noting = v.acik;
            if (at > 0 && !Gecmis.icinde(v.aralik, at)) {
                at = 0;
            }
            seen = v;
            askThen();
        });
    }
    property bool asking: false
    property bool again: false
    function askThen() {
        if (!span) {
            then = null;
            return;
        }
        if (asking) {
            again = true;
            return;
        }
        asking = true;
        const s = span;
        servis.sor("GET", "/api/gecmis/an?bas=" + s[0] + "&son=" + s[1], null, (status, v) => {
            asking = false;
            if (again) {
                again = false;
                askThen();
            } else if (status === 200 && v && span && v.aralik[0] === span[0] && v.aralik[1] === span[1]) {
                then = v;
            }
        });
    }
    Timer {
        interval: win.any ? Math.max(15, Math.min(300, win.long / Gecmis.SUTUN / 2)) * 1000 : 5000
        repeat: true
        running: win.visible && win.until === 0
        onTriggered: win.ask()
    }
    Timer {
        interval: 1000
        repeat: true
        running: true
        triggeredOnStart: true
        onTriggered: servis.sor("GET", "/api/gecmis/pencere", null, (status, v) => {
            if (status !== 200 || !v) {
                win.reached = false;
                win.visible = true;
                return;
            }
            if (v.dil === "tr" || v.dil === "en") {
                Dil.kod = v.dil;
            }
            if (win.noting !== v.acik || !win.reached) {
                win.noting = v.acik;
                win.ask();
            }
            if (v.one !== win.fronts) {
                const first = win.fronts < 0;
                win.fronts = v.one;
                win.front(first);
            }
        })
    }
    function front(first) {
        if (first) {
            ask();
            visible = true;
            return;
        }
        if (visibility === Window.Minimized) {
            showNormal();
        } else if (!active) {
            hide();
            show();
        }
        raise();
        requestActivate();
    }
    Component.onCompleted: {
        Application.domain = "gecmis.adareva";
    }

    function mean(when) {
        const was = column;
        at = when;
        if (column !== was || !then) {
            askThen();
        }
    }
    function under(x) {
        const i = Math.max(0, Math.min(Gecmis.SUTUN - 1, Math.floor(x / plot.width * Gecmis.SUTUN)));
        moment = true;
        mean(Gecmis.orta(Gecmis.dilim(seen.aralik, i)));
    }
    function shift(by) {
        if (whole || !seen) {
            return;
        }
        const now = clock(), all = Gecmis.UZUNLUKLAR[length];
        const least = Math.min((seen.ilk || now) + all / 2, now);
        const to = Math.max((until > 0 ? until : now) + by, least);
        const next = to < now ? Math.round(to) : 0;
        if (next !== until) {
            until = next;
            ask();
        }
    }
    function lengthen(to) {
        const about = moment && at > 0 && span ? Gecmis.orta(span) : 0;
        length = to;
        if (whole) {
            until = 0;
        } else if (about > 0) {
            const end = about + Math.round(Gecmis.UZUNLUKLAR[to] / 2);
            until = end < clock() ? end : 0;
            at = about;
        }
        table.positionViewAtBeginning();
        moments.positionViewAtBeginning();
        ask();
    }
    readonly property int closer: {
        for (let i = Gecmis.UZUNLUKLAR.length - 1; i >= 0; i--) {
            if (Gecmis.UZUNLUKLAR[i] < long) {
                return i;
            }
        }
        return -1;
    }
    function choose(name) {
        app = name === app ? "" : name;
        moments.positionViewAtBeginning();
        ask();
    }
    function step(by) {
        if (!span) {
            return;
        }
        const to = column + by;
        moment = true;
        if (to >= 0 && to < Gecmis.SUTUN) {
            const part = Gecmis.dilim(seen.aralik, to);
            if (part[0] < clock()) {
                mean(Gecmis.orta(part));
            }
        } else {
            shift(by * long / 2);
        }
    }
    function toEnd(by) {
        at = 0;
        shift(by * 1e10);
    }
    function back() {
        if (app !== "") {
            choose("");
        } else if (moment) {
            moment = false;
        } else {
            win.close();
        }
    }
    Shortcut {
        sequences: ["Escape"]
        onActivated: win.back()
    }
    Shortcut {
        sequences: ["Left"]
        onActivated: win.step(-1)
    }
    Shortcut {
        sequences: ["Right"]
        onActivated: win.step(1)
    }
    Shortcut {
        sequences: ["PgUp"]
        onActivated: win.shift(-win.long)
    }
    Shortcut {
        sequences: ["PgDown"]
        onActivated: win.shift(win.long)
    }
    Shortcut {
        sequences: ["Home"]
        onActivated: win.toEnd(-1)
    }
    Shortcut {
        sequences: ["End"]
        onActivated: win.toEnd(1)
    }
    function clear() {
        servis.sor("POST", "/api/gecmis/sil", {}, (status, v) => {
            leftOver = !(status === 200 && v && v.tamam);
            sure = false;
            seen = null;
            then = null;
            app = "";
            at = 0;
            until = 0;
            moment = false;
            ask();
        });
    }
    Timer {
        interval: 4000
        running: win.sure
        onTriggered: win.sure = false
    }

    component Card: Rectangle {
        radius: Kirigami.Units.cornerRadius
        color: win.tint(0.045)
        border.width: 1
        border.color: win.tint(0.07)
    }
    component Words: QQC2.Label {
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }
    component Quiet: Words {
        opacity: 0.68
        font.pixelSize: Math.round(win.unit * 0.7)
    }
    component Choices: Rectangle {
        id: choices
        property var names: []
        property int now: -1
        signal picked(int i)
        radius: Kirigami.Units.cornerRadius
        color: win.tint(0.05)
        border.width: 1
        border.color: win.tint(0.1)
        implicitHeight: Math.round(win.unit * 1.75)
        implicitWidth: line.implicitWidth + 6
        Row {
            id: line
            x: 3
            y: 3
            Repeater {
                model: choices.names
                Rectangle {
                    id: one
                    required property string modelData
                    required property int index
                    readonly property bool on: index === choices.now
                    width: word.implicitWidth + win.unit * 1.2
                    height: choices.height - 6
                    radius: Kirigami.Units.cornerRadius - 1
                    color: on ? win.tint(0.13) : area.containsMouse ? win.tint(0.06) : "transparent"
                    Words {
                        id: word
                        anchors.centerIn: parent
                        text: one.modelData
                        font.weight: one.on ? Font.DemiBold : Font.Normal
                    }
                    Rectangle {
                        visible: one.on
                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: 1
                        width: win.unit * 0.8
                        height: 3
                        radius: 1.5
                        color: win.mark
                    }
                    MouseArea {
                        id: area
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: choices.picked(one.index)
                    }
                    Accessible.role: Accessible.RadioButton
                    Accessible.name: one.modelData
                    Accessible.checked: one.on
                    Accessible.onPressAction: choices.picked(one.index)
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: win.gap * 2
        spacing: win.gap

        RowLayout {
            Layout.fillWidth: true
            spacing: win.gap
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                Words {
                    Layout.fillWidth: true
                    text: win.app !== "" ? win.app : Dil.t("Geçmiş")
                    font.pixelSize: Math.round(win.unit * 1.45)
                    font.weight: Font.DemiBold
                }
                Words {
                    Layout.fillWidth: true
                    opacity: 0.7
                    text: win.any ? (Dil.en, Gecmis.donem(win.words, win.seen.aralik)) : ""
                }
            }
            QQC2.Button {
                visible: win.app !== ""
                icon.name: "edit-clear"
                text: Dil.t("Bütün uygulamalar")
                onClicked: win.choose("")
            }
            RowLayout {
                visible: win.any
                spacing: Kirigami.Units.smallSpacing
                QQC2.Button {
                    enabled: !win.whole && !!win.seen && win.seen.aralik[0] > (win.seen.ilk || 0)
                    icon.name: "go-previous"
                    onClicked: win.shift(-win.long)
                    Accessible.name: Dil.t("Önceki")
                    QQC2.ToolTip.text: Dil.t("Önceki")
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: 700
                }
                QQC2.Button {
                    enabled: win.until > 0
                    text: Dil.t("Şu an")
                    onClicked: win.toEnd(1)
                }
                QQC2.Button {
                    enabled: win.until > 0
                    icon.name: "go-next"
                    onClicked: win.shift(win.long)
                    Accessible.name: Dil.t("Sonraki")
                    QQC2.ToolTip.text: Dil.t("Sonraki")
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: 700
                }
            }
            Choices {
                visible: win.any
                names: [Dil.t("%1 sa").arg(3), Dil.t("Gün"), Dil.t("Hafta"), Dil.t("Ay"), Dil.t("Yıl"), Dil.t("Tümü")]
                now: win.length
                onPicked: i => win.lengthen(i)
            }
        }

        ColumnLayout {
            visible: !win.any
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: win.gap
            Item {
                Layout.fillHeight: true
            }
            Kirigami.Icon {
                Layout.alignment: Qt.AlignHCenter
                source: "view-history"
                implicitWidth: Kirigami.Units.iconSizes.huge
                implicitHeight: Kirigami.Units.iconSizes.huge
                opacity: 0.6
            }
            Words {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                font.pixelSize: Math.round(win.unit * 1.2)
                font.weight: Font.DemiBold
                text: !win.reached ? Dil.t("Adareva servisi yanıt vermiyor") : win.noting ? Dil.t("Daha yeni başladı") : Dil.t("Geçmiş tutulmuyor")
            }
            QQC2.Label {
                textFormat: Text.PlainText
                Layout.alignment: Qt.AlignHCenter
                Layout.maximumWidth: win.unit * 28
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                opacity: 0.75
                text: !win.reached ? Dil.t("Birazdan yeniden denenir.") : win.noting ? Dil.t("Bilgisayarı neyin yorduğu bundan sonra kaydediliyor. İlk dakikalar birazdan burada görünür.") : Dil.t("Açık olunca geriye gidip bilgisayarı neyin, hangi uygulamanın yorduğunu görebilirsiniz.")
            }
            QQC2.Button {
                Layout.alignment: Qt.AlignHCenter
                visible: win.reached && !win.noting
                text: Dil.t("Kaydı aç")
                onClicked: win.turnOn()
            }
            Item {
                Layout.fillHeight: true
            }
        }

        Card {
            id: charts
            visible: win.any
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: win.unit * 20
            readonly property int wordsW: Math.round(win.unit * 8.2)
            readonly property int axis: Math.round(win.unit * 1.4)
            readonly property var here: win.moment && win.column >= 0 ? win.columns[win.column] : Gecmis.hepsi(win.columns)

            Repeater {
                model: win.strips.length
                Item {
                    id: strip
                    required property int index
                    readonly property var s: win.strips[index] || {ad: "", renk: "#888888", orta: [], tepe: [], de: () => "", en: "", sicak: false, ikinci: null}
                    readonly property bool low: height < win.unit * 3.6
                    readonly property string said: charts.here ? s.de(charts.here) : ""
                    readonly property bool only: s.sicak && !win.moment && said !== ""
                    x: 0
                    y: plot.y + index * height
                    width: charts.width
                    height: plot.height / Math.max(1, win.strips.length)
                    Rectangle {
                        visible: strip.index > 0
                        x: win.gap
                        width: parent.width - win.gap * 2
                        height: 1
                        color: win.tint(0.08)
                    }
                    ColumnLayout {
                        x: win.gap + 2
                        width: charts.wordsW - win.gap * 1.5
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 0
                        Quiet {
                            Layout.fillWidth: true
                            text: strip.s.ad
                            opacity: 0.8
                        }
                        Words {
                            Layout.fillWidth: true
                            text: strip.only ? Dil.t("En çok: %1").arg(strip.s.en) : strip.said || "–"
                            color: win.strong(strip.s.renk)
                            font.weight: Font.DemiBold
                            font.pixelSize: Math.round(win.unit * (strip.low ? 0.9 : 1.1))
                            fontSizeMode: Text.HorizontalFit
                            minimumPixelSize: Math.round(win.unit * 0.65)
                        }
                        Quiet {
                            Layout.fillWidth: true
                            visible: !strip.low && !strip.only
                            text: Dil.t("En çok: %1").arg(strip.s.en)
                        }
                    }
                    Shape {
                        id: drawn
                        x: plot.x
                        width: plot.width
                        height: parent.height
                        preferredRendererType: Shape.CurveRenderer
                        readonly property real h: height - 8
                        readonly property var mean: Gecmis.cizgiler(strip.s.orta, width, h, 7)
                        readonly property var peak: Gecmis.cizgiler(strip.s.tepe, width, h, 7)
                        readonly property var second: strip.s.ikinci ? Gecmis.cizgiler(strip.s.ikinci.orta, width, h, 7) : []
                        ShapePath {
                            strokeWidth: -1
                            fillColor: win.veil(strip.s.renk, 0.14)
                            PathMultiline {
                                paths: win.points(Gecmis.dolgular(drawn.peak, drawn.h + 7))
                            }
                        }
                        ShapePath {
                            strokeWidth: -1
                            fillColor: win.veil(strip.s.renk, 0.2)
                            PathMultiline {
                                paths: win.points(Gecmis.dolgular(drawn.mean, drawn.h + 7))
                            }
                        }
                        ShapePath {
                            strokeWidth: 1.5
                            strokeColor: win.strong(strip.s.renk)
                            fillColor: "transparent"
                            joinStyle: ShapePath.RoundJoin
                            PathMultiline {
                                paths: win.points(drawn.mean)
                            }
                        }
                        ShapePath {
                            strokeWidth: 1.5
                            strokeColor: win.strong(strip.s.ikinci ? strip.s.ikinci.renk : "#000000")
                            fillColor: "transparent"
                            joinStyle: ShapePath.RoundJoin
                            PathMultiline {
                                paths: win.points(drawn.second)
                            }
                        }
                    }
                }
            }

            Item {
                id: plot
                x: charts.wordsW
                y: Kirigami.Units.smallSpacing
                width: Math.max(1, parent.width - charts.wordsW - win.gap)
                height: Math.max(1, parent.height - y - charts.axis)
                function xOf(when) {
                    return win.seen ? Math.max(0, Math.min(1, (when - win.seen.aralik[0]) / win.long)) * width : 0;
                }

                Repeater {
                    id: marks
                    model: win.seen ? (Dil.en, Gecmis.isaretler(win.words, win.seen.aralik)) : []
                    Item {
                        id: tick
                        required property var modelData
                        required property int index
                        x: plot.xOf(modelData.an)
                        height: plot.height
                        readonly property real step: marks.count > 1 && index > 0 ? x - plot.xOf(marks.model[index - 1].an) : plot.width
                        readonly property int every: Math.max(1, Math.ceil((label.implicitWidth + win.unit * 0.6) / Math.max(1, step)))
                        Rectangle {
                            width: 1
                            height: parent.height
                            color: win.tint(0.06)
                        }
                        Quiet {
                            id: label
                            x: -width / 2
                            y: plot.height + 3
                            text: tick.modelData.soz
                            visible: tick.index % tick.every === 0 && tick.x + width / 2 <= plot.width + win.gap && tick.x - width / 2 >= -win.gap && !(pill.visible && Math.abs(tick.x - (pill.x + pill.width / 2)) < (width + pill.width) / 2 + 2)
                        }
                    }
                }

                Repeater {
                    model: win.seen ? win.seen.bosluklar : []
                    Item {
                        id: hole
                        required property var modelData
                        x: plot.xOf(modelData.aralik[0])
                        width: plot.xOf(modelData.aralik[1]) - x
                        height: plot.height
                        visible: width >= 2
                        clip: true
                        Rectangle {
                            anchors.fill: parent
                            color: win.tint(0.03)
                        }
                        Shape {
                            anchors.fill: parent
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath {
                                strokeWidth: 1
                                strokeColor: win.tint(0.09)
                                fillColor: "transparent"
                                PathMultiline {
                                    paths: {
                                        const out = [];
                                        for (let x = Math.floor(hole.x / 9) * 9 - hole.height - hole.x; x < hole.width; x += 9) {
                                            out.push([Qt.point(x, hole.height), Qt.point(x + hole.height, 0)]);
                                        }
                                        return hole.visible ? out : [];
                                    }
                                }
                            }
                        }
                        Rectangle {
                            anchors.centerIn: parent
                            visible: hole.width >= width + 6
                            width: reason.implicitWidth + win.unit
                            height: reason.implicitHeight + 6
                            radius: height / 2
                            color: Kirigami.Theme.backgroundColor
                            opacity: 0.92
                            Quiet {
                                id: reason
                                anchors.centerIn: parent
                                text: Dil.en, Gecmis.neden(win.words, hole.modelData.neden)
                            }
                        }
                    }
                }
                Quiet {
                    x: -charts.wordsW + win.gap + 2
                    y: plot.height + 3
                    visible: !win.moment
                    text: Dil.t("Ortalama")
                }

                Rectangle {
                    visible: pill.visible
                    x: win.span ? plot.xOf(Gecmis.orta(win.span)) - width / 2 : 0
                    width: 1.5
                    height: parent.height
                    color: win.tint(0.85)
                }
                Rectangle {
                    id: pill
                    visible: win.moment && !!win.span
                    width: when.implicitWidth + win.unit * 0.8
                    height: when.implicitHeight + 3
                    radius: height / 2
                    color: win.tint(0.92)
                    x: win.span ? Math.max(0, Math.min(plot.width - width, plot.xOf(Gecmis.orta(win.span)) - width / 2)) : 0
                    y: plot.height + 2
                    Words {
                        id: when
                        anchors.centerIn: parent
                        text: win.span ? (Dil.en, Gecmis.etiket(win.words, win.seen.aralik, win.span)) : ""
                        color: Kirigami.Theme.backgroundColor
                        font.pixelSize: Math.round(win.unit * 0.7)
                        font.weight: Font.DemiBold
                    }
                }
                MouseArea {
                    anchors.fill: parent
                    onPressed: m => win.under(m.x)
                    onPositionChanged: m => win.under(m.x)
                    onWheel: w => win.shift(-(w.angleDelta.y || w.angleDelta.x) / 120 * win.long / 8)
                }
            }
        }

        RowLayout {
            visible: win.any
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: win.unit * 15
            spacing: win.gap

            Card {
                id: apps
                Layout.fillWidth: true
                Layout.fillHeight: true
                readonly property int cell: Math.round(win.unit * (Dil.en ? 5.4 : 4.8))
                readonly property int barW: tableBar.visible ? tableBar.width : 0
                readonly property int timeW: win.moment || width < win.unit * 15 + cell * figures.length ? 0 : Math.round(win.unit * 5)
                readonly property bool two: width >= win.unit * 14 + cell * 5 && Gecmis.ayri(win.seen, win.then, win.moment)
                readonly property var figures: [{id: "islemci", ad: Dil.t("İşlemci"), renk: Gecmis.RENK.islemci}, {id: "bellek", ad: Dil.t("Bellek"), renk: Gecmis.RENK.bellek}].concat(win.card ? [{id: "ekran", ad: Dil.t("Ekran kartı"), renk: Gecmis.RENK.ekran}] : [], two ? [{id: "okunan", ad: Dil.t("Okunan"), renk: Gecmis.RENK.disk}, {id: "yazilan", ad: Dil.t("Yazılan"), renk: Gecmis.RENK.disk}] : [{id: "disk", ad: Dil.t("Disk"), renk: Gecmis.RENK.disk}])
                readonly property var rows: Dil.en, Gecmis.satirlar(win.words, win.seen, win.then, win.order, win.moment, win.card)
                onRowsChanged: {
                    const y = table.contentY;
                    table.model = rows;
                    table.contentY = Math.max(0, Math.min(y, table.contentHeight - table.height));
                }
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 1
                    anchors.bottomMargin: Kirigami.Units.smallSpacing
                    spacing: 0
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.margins: win.gap
                        Layout.bottomMargin: Kirigami.Units.smallSpacing
                        spacing: win.gap
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            Words {
                                Layout.fillWidth: true
                                text: win.moment ? (win.span ? (Dil.en, Gecmis.an(win.words, win.span)) : "") : Dil.t("En çok harcayanlar")
                                font.weight: Font.DemiBold
                            }
                            Quiet {
                                Layout.fillWidth: true
                                readonly property var k: win.then && win.then.kare
                                text: !win.moment ? (Dil.en, Gecmis.altYazi(win.words, win.seen, apps.two)) : k ? Dil.t("Disk") + ": " + Gecmis.diskSozu(win.words, k) + " · " + Dil.t("Ağ") + ": ↓ " + Gecmis.hiz(win.words, k[Gecmis.INEN]) + " ↑ " + Gecmis.hiz(win.words, k[Gecmis.GIDEN]) : ""
                            }
                        }
                        QQC2.Button {
                            visible: win.moment && win.closer >= 0
                            icon.name: "zoom-in"
                            text: apps.width > win.unit * 34 ? Dil.t("Yakından bak") : ""
                            Accessible.name: Dil.t("Yakından bak")
                            onClicked: {
                                win.at = Gecmis.orta(win.span);
                                win.lengthen(win.closer);
                            }
                            QQC2.ToolTip.text: Dil.t("Yakından bak")
                            QQC2.ToolTip.visible: hovered && text === ""
                        }
                        Choices {
                            names: [Dil.t("Toplam"), Dil.t("Bu an")]
                            now: win.moment ? 1 : 0
                            onPicked: i => {
                                win.moment = i === 1;
                                table.positionViewAtBeginning();
                            }
                        }
                    }
                    Row {
                        Layout.fillWidth: true
                        height: Math.round(win.unit * 1.3)
                        Repeater {
                            model: [{id: "ad", ad: Dil.t("Ad")}].concat(apps.timeW > 0 ? [{id: "", ad: Dil.t("Etkin süre")}] : [], apps.figures)
                            Item {
                                id: head
                                required property var modelData
                                readonly property bool on: win.order === modelData.id
                                width: modelData.id === "ad" ? apps.width - 2 - apps.barW - apps.timeW - apps.cell * apps.figures.length : modelData.id === "" ? apps.timeW : apps.cell
                                height: parent.height
                                Words {
                                    anchors.fill: parent
                                    anchors.leftMargin: head.modelData.id === "ad" ? win.gap : 2
                                    anchors.rightMargin: win.gap
                                    verticalAlignment: Text.AlignVCenter
                                    horizontalAlignment: head.modelData.id === "ad" ? Text.AlignLeft : Text.AlignRight
                                    text: head.modelData.ad
                                    font.pixelSize: Math.round(win.unit * 0.7)
                                    font.weight: head.on ? Font.DemiBold : Font.Normal
                                    color: head.on ? win.mark : win.ink
                                    opacity: head.on ? 1 : 0.7
                                }
                                MouseArea {
                                    anchors.fill: parent
                                    enabled: head.modelData.id !== ""
                                    onClicked: {
                                        win.order = head.modelData.id;
                                        table.positionViewAtBeginning();
                                    }
                                }
                            }
                        }
                    }
                    ListView {
                        id: table
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        model: []
                        QQC2.ScrollBar.vertical: QQC2.ScrollBar {
                            id: tableBar
                        }
                        Words {
                            anchors.centerIn: parent
                            visible: table.count === 0 && (!win.moment || !!win.then)
                            opacity: 0.65
                            text: {
                                const s = win.span, b = win.seen && s ? win.seen.bosluklar.find(b => b.aralik[0] < s[1] && b.aralik[1] > s[0]) : null;
                                return Dil.en, Gecmis.neden(win.words, b ? b.neden : "");
                            }
                        }
                        delegate: Rectangle {
                            id: row
                            required property var modelData
                            readonly property bool on: win.app === modelData.ad
                            width: ListView.view.width
                            height: Math.round(win.unit * 1.7)
                            color: on ? win.veil(win.mark, 0.2) : touch.containsMouse ? win.tint(0.05) : "transparent"
                            Rectangle {
                                visible: row.on
                                width: 3
                                height: parent.height
                                color: win.mark
                            }
                            Kirigami.Icon {
                                id: picture
                                x: win.gap
                                anchors.verticalCenter: parent.verticalCenter
                                width: Kirigami.Units.iconSizes.smallMedium
                                height: width
                                source: row.modelData.simge
                                fallback: "application-x-executable"
                            }
                            Words {
                                anchors.left: picture.right
                                anchors.leftMargin: win.gap
                                anchors.right: cells.left
                                anchors.rightMargin: 4
                                anchors.verticalCenter: parent.verticalCenter
                                text: row.modelData.ad
                            }
                            Row {
                                id: cells
                                anchors.right: parent.right
                                anchors.rightMargin: apps.barW
                                height: parent.height
                                Words {
                                    visible: apps.timeW > 0
                                    width: apps.timeW
                                    height: parent.height
                                    rightPadding: win.gap
                                    verticalAlignment: Text.AlignVCenter
                                    horizontalAlignment: Text.AlignRight
                                    text: row.modelData.sure
                                    opacity: 0.65
                                }
                                Repeater {
                                    model: apps.figures
                                    Rectangle {
                                        id: cell
                                        required property var modelData
                                        readonly property var what: row.modelData[modelData.id] || ["", 0]
                                        width: apps.cell
                                        height: row.height
                                        color: what[1] < 0.0005 ? "transparent" : win.veil(modelData.renk, 0.1 + 0.42 * Math.sqrt(Math.min(1, what[1])))
                                        Words {
                                            anchors.fill: parent
                                            anchors.rightMargin: win.gap
                                            verticalAlignment: Text.AlignVCenter
                                            horizontalAlignment: Text.AlignRight
                                            text: cell.what[0]
                                            opacity: cell.what[1] < 0.0005 ? 0.6 : 1
                                        }
                                    }
                                }
                            }
                            MouseArea {
                                id: touch
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: win.choose(row.modelData.ad)
                            }
                        }
                    }
                }
            }

            Card {
                Layout.preferredWidth: win.unit * 14
                Layout.maximumWidth: win.unit * 14
                Layout.fillHeight: true
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 1
                    spacing: 0
                    Words {
                        Layout.fillWidth: true
                        Layout.margins: win.gap
                        text: Dil.t("Dikkat çeken anlar")
                        font.weight: Font.DemiBold
                    }
                    ListView {
                        id: moments
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        model: Dil.en, Gecmis.anlar(win.words, win.seen, win.app)
                        QQC2.ScrollBar.vertical: QQC2.ScrollBar {
                            id: momentsBar
                        }
                        Words {
                            width: parent.width
                            y: win.unit
                            horizontalAlignment: Text.AlignHCenter
                            visible: moments.count === 0
                            opacity: 0.65
                            text: Dil.t("Dikkat çeken bir şey yok")
                        }
                        delegate: Rectangle {
                            id: item
                            required property var modelData
                            width: ListView.view.width - (momentsBar.visible ? momentsBar.width : 0)
                            height: Math.round(win.unit * 2.5)
                            color: over.containsMouse ? win.tint(0.05) : "transparent"
                            Rectangle {
                                x: win.gap
                                anchors.verticalCenter: parent.verticalCenter
                                width: 3
                                height: parent.height - win.unit * 0.8
                                radius: 1.5
                                color: item.modelData.renk || win.tint(0.35)
                            }
                            Words {
                                id: value
                                anchors.right: parent.right
                                anchors.rightMargin: win.gap
                                y: win.unit * 0.25
                                text: item.modelData.deger
                                color: item.modelData.renk ? win.strong(item.modelData.renk) : win.ink
                                font.weight: Font.DemiBold
                            }
                            Words {
                                x: win.gap * 2 + 3
                                y: value.y
                                width: value.x - x - 6
                                text: item.modelData.ad
                            }
                            Quiet {
                                x: win.gap * 2 + 3
                                y: win.unit * 1.3
                                width: parent.width - x - win.gap
                                text: item.modelData.alt
                            }
                            MouseArea {
                                id: over
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: {
                                    const a = win.seen.aralik, m = item.modelData.aralik;
                                    win.moment = true;
                                    win.mean(Gecmis.orta([Math.max(a[0], m[0]), Math.min(a[1], m[1])]));
                                }
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            visible: win.any
            Layout.fillWidth: true
            spacing: win.gap
            Quiet {
                Layout.fillWidth: true
                readonly property string since: win.any ? Dil.t("%1 tarihinden beri").arg(Gecmis.gunu(win.words, win.seen.ilk, true)) : ""
                text: win.any ? [since.charAt(0).toUpperCase() + since.slice(1), Dil.t("Bu bilgisayarda durur"), Math.max(1, Math.ceil(win.seen.boyut / 1048576)) + " MB"].concat(win.noting ? [] : [Dil.t("Şu an kaydedilmiyor")], win.leftOver ? [Dil.t("Hepsi silinemedi")] : []).join(" · ") : ""
            }
            QQC2.Button {
                visible: !win.noting
                text: Dil.t("Kaydı aç")
                onClicked: win.turnOn()
            }
            QQC2.Button {
                icon.name: "edit-delete"
                text: win.sure ? Dil.t("Silinsin mi?") : Dil.t("Geçmişi sil")
                Kirigami.Theme.textColor: win.sure ? win.warn : win.ink
                onClicked: win.sure ? win.clear() : win.sure = true
            }
        }
    }
    function turnOn() {
        servis.sor("POST", "/api/ayarlar", {gecmis: "ac"}, () => {});
    }
}
