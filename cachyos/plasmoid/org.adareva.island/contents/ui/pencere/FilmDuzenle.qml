import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import QtMultimedia
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasma5support as P5Support
import ".."
import "../film.js" as Film

QQC2.ApplicationWindow {
    id: win

    title: film ? film.ad + " - " + Dil.t("Video düzenleyici") : Dil.t("Video düzenleyici")
    onTitleChanged: Application.name = win.title
    width: Math.min(gu * 66, Screen.desktopAvailableWidth * 0.94)
    height: Math.min(gu * 43, Screen.desktopAvailableHeight * 0.9)
    minimumWidth: Math.min(width, gu * 48)
    minimumHeight: Math.min(height, gu * 32)
    visible: false

    readonly property string yol: String(Application.arguments[Application.arguments.length - 2] || "")
    readonly property int port: Number(Application.arguments[Application.arguments.length - 1]) || 8642
    readonly property real gu: Kirigami.Units.gridUnit
    readonly property real gap: Kirigami.Units.largeSpacing
    readonly property color mark: Kirigami.Theme.linkColor
    readonly property color ink: Kirigami.Theme.textColor

    function adres(yol) {
        return encodeURI("file://" + yol).replace(/#/g, "%23").replace(/\?/g, "%3F");
    }
    function goster() {
        kosan.connectSource("busctl --user call org.freedesktop.FileManager1 /org/freedesktop/FileManager1 org.freedesktop.FileManager1 ShowItems ass 1 '" + adres(yapilan).replace(/'/g, "%27") + "' ''");
    }
    P5Support.DataSource {
        id: kosan
        engine: "executable"
        connectedSources: []
        onNewData: source => disconnectSource(source)
    }
    function tint(a) {
        return Qt.rgba(ink.r, ink.g, ink.b, a);
    }

    property var film: null
    property string sorun: ""
    property real bas: 0
    property real son: 0
    property int don: 0
    property bool ayna: false
    property var parca: Film.HEPSI
    property int bicim: 0
    property bool sessiz: false
    property string hedef: "source"
    property int boy: 0
    property bool tam: false
    property string tur: "mp4"
    property var turler: []
    property var sonuc: null

    readonly property bool yan: don % 2 !== 0
    readonly property int resimEn: film ? (yan ? film.boy : film.en) : 16
    readonly property int resimBoy: film ? (yan ? film.en : film.boy) : 9
    readonly property bool kirpik: !Film.hepsiMi(parca)
    readonly property bool kesik: film !== null && (bas > 0.02 || son < film.sure - 0.02)
    readonly property real oran: bicim > 0 ? Film.BICIMLER[bicim][1] * resimBoy / resimEn : 0
    readonly property bool dokunuldu: kirpik || kesik || don % 4 !== 0 || ayna || sessiz || boy > 0 || hedef !== "source" || tur !== "mp4"

    readonly property bool sigar: ["whatsapp", "discord", "mail"].includes(hedef)
    function uyar(b) {
        return !sigar || b <= kisa && !(hedef === "whatsapp" && b > 720);
    }
    function istek() {
        return Object.assign({don: don, ayna: ayna, parca: parca, sessiz: sessiz, hedef: hedef, tam: tam}, tur !== "mp4" ? {tur: tur, an: an} : {}, kesik ? {bas: bas, son: son} : {}, boy ? {boy: boy} : {});
    }
    onDonChanged: sor.restart()
    onAynaChanged: sor.restart()
    onParcaChanged: sor.restart()
    onSessizChanged: sor.restart()
    onHedefChanged: {
        if (!uyar(boy)) {
            boy = 0;
        }
        if (hedef !== "source") {
            tur = "mp4";
        }
        sor.restart();
    }
    onTurChanged: {
        if (tur !== "mp4") {
            hedef = "source";
        }
        sor.restart();
    }
    onBoyChanged: sor.restart()
    onTamChanged: sor.restart()
    onBasChanged: sor.restart()
    onSonChanged: sor.restart()

    Servis {
        id: servis
        port: win.port
    }
    function api(path, body, cb) {
        servis.sor(body ? "POST" : "GET", path, body, (status, v) => cb(status === 200 ? v : null, v && v.hata ? v.hata : Dil.t("Adareva servisine ulaşılamadı")));
    }
    Timer {
        id: sor
        property int no: 0
        interval: 180
        onTriggered: {
            if (!win.film) {
                return;
            }
            const bu = ++no;
            win.api("/api/film/sonuc", {yol: win.yol, istek: win.istek()}, v => {
                if (bu === sor.no) {
                    win.sonuc = v;
                }
            });
        }
    }
    Component.onCompleted: {
        Application.domain = "film.adareva";
        api("/api/film", {yol: yol}, (v, neden) => {
            if (v) {
                Dil.kod = v.dil;
                win.son = v.sure;
                win.film = v;
                win.turler = v.turler;
                ogren.kalan = v.soruluyor ? 20 : 0;
                oynatici.source = win.adres(win.yol);
                sor.restart();
            } else {
                win.sorun = neden;
            }
            win.visible = true;
        });
    }

    Timer {
        id: ogren
        property int kalan: 0
        interval: 1000
        repeat: true
        running: kalan > 0
        onTriggered: {
            kalan--;
            win.api("/api/film", {yol: win.yol}, v => {
                if (v) {
                    win.turler = v.turler;
                    kalan = v.soruluyor ? kalan : 0;
                }
            });
        }
    }

    function dondur(yon) {
        parca = Film.dondur(parca, yon);
        const ters = bicim > 0 ? 1 / Film.BICIMLER[bicim][1] : 0;
        bicim = Math.max(0, Film.BICIMLER.findIndex(b => b[1] > 0 && Math.abs(b[1] - ters) < 0.001));
        don = (don + (ayna ? -yon : yon) + 4) % 4;
    }
    function aynala() {
        parca = Film.aynala(parca);
        ayna = !ayna;
    }
    function bicimle(i) {
        bicim = i;
        parca = i === 0 ? Film.HEPSI : Film.sigan(Film.BICIMLER[i][1], resimEn, resimBoy, parca);
    }
    function sifirla() {
        bicim = 0;
        parca = Film.HEPSI;
        don = 0;
        ayna = false;
        sessiz = false;
        boy = 0;
        tam = false;
        hedef = "source";
        tur = "mp4";
        bas = 0;
        son = film.sure;
    }

    readonly property real an: oynatici.position / 1000
    readonly property bool oynuyor: oynatici.playbackState === MediaPlayer.PlayingState
    function git(s) {
        oynatici.position = Math.round(Film.arada(s, 0, film ? Math.max(0, film.sure - 0.02) : 0) * 1000);
    }
    function oynat() {
        if (oynuyor) {
            oynatici.pause();
            return;
        }
        if (an < bas - 0.05 || an >= son - 0.08) {
            git(bas);
        }
        oynatici.play();
    }
    function adim(yon) {
        oynatici.pause();
        git(an + yon / Math.max(1, film ? film.kare : 25));
    }
    MediaPlayer {
        id: oynatici
        videoOutput: ekran
        audioOutput: AudioOutput {
            muted: win.sessiz
        }
        onMediaStatusChanged: if (mediaStatus === MediaPlayer.LoadedMedia) {
            pause();
        }
        onPositionChanged: if (win.oynuyor && win.film && win.an >= win.son) {
            pause();
            win.git(win.son);
        }
    }

    HoverHandler {
        id: fare
        target: null
        parent: win.contentItem
    }
    Loader {
        id: sira
        source: "SesSirasi.qml"
        onLoaded: item.api = (path, body, cb) => win.api(path, body, cb)
    }
    Binding {
        target: sira.item
        property: "ustunde"
        value: fare.hovered
    }
    Binding {
        target: sira.item
        property: "sessiz"
        value: win.sessiz || !(win.film && win.film.ses)
    }
    Binding {
        target: sira.item
        property: "oynuyor"
        value: win.oynuyor
    }
    Connections {
        target: sira.item
        function onFilm(calsin) {
            if (calsin !== win.oynuyor) {
                win.oynat();
            }
        }
    }
    onVisibilityChanged: nasil => {
        if (nasil === Window.Minimized && sira.item) {
            oynatici.pause();
            sira.item.gitti();
        }
    }
    onClosing: olay => {
        oynatici.pause();
        if (sira.item && sira.item.gitti()) {
            olay.accepted = false;
            win.visible = false;
            kapan.start();
        }
    }
    Timer {
        id: kapan
        interval: 300
        onTriggered: Qt.quit()
    }

    property int is: 0
    property real ilerleme: 0
    property string yapilan: ""
    property string boylar: ""
    property string olmadi: ""
    readonly property bool suruyor: is > 0
    readonly property bool yapilir: film !== null && !suruyor && sonuc !== null && !sonuc.ayni && !sonuc.uzun
    function kaydet() {
        if (!yapilir) {
            return;
        }
        oynatici.pause();
        yapilan = "";
        olmadi = "";
        ilerleme = 0;
        api("/api/film/yap", {yol: yol, istek: istek()}, (v, neden) => {
            if (v) {
                win.is = v.no;
            } else {
                win.olmadi = neden;
            }
        });
    }
    Timer {
        interval: 350
        repeat: true
        running: win.suruyor
        onTriggered: win.api("/api/is?no=" + win.is, null, v => {
            if (!win.suruyor) {
                return;
            }
            if (!v) {
                win.is = 0;
                win.olmadi = Dil.t("Adareva servisine ulaşılamadı");
                return;
            }
            win.ilerleme = v.ilerleme;
            if (v.durum === "suruyor") {
                return;
            }
            win.is = 0;
            if (v.durum === "bitti") {
                win.yapilan = v.yapilan[0];
                win.boylar = v.boylar;
            } else if (v.durum === "hata") {
                win.olmadi = v.hata;
            }
        })
    }
    function durdur() {
        api("/api/is/durdur", {no: is}, () => {});
    }
    onDokunulduChanged: yapilan = ""
    onSonucChanged: if (!suruyor) {
        yapilan = "";
        olmadi = "";
    }

    Shortcut {
        sequences: ["Space"]
        onActivated: win.oynat()
    }
    Shortcut {
        sequences: ["Left"]
        onActivated: win.adim(-1)
    }
    Shortcut {
        sequences: ["Right"]
        onActivated: win.adim(1)
    }
    Shortcut {
        sequences: ["Ctrl+S", "Ctrl+Return"]
        onActivated: win.kaydet()
    }
    Shortcut {
        sequences: ["Escape"]
        onActivated: win.close()
    }

    component Yazi: QQC2.Label {
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }
    component Baslik: Yazi {
        opacity: 0.65
        font.weight: Font.Bold
        font.pixelSize: Math.round(win.gu * 0.68)
    }
    component Simge: QQC2.ToolButton {
        id: simge
        property string resim
        property string ne
        implicitWidth: Math.round(win.gu * 2.1)
        implicitHeight: Math.round(win.gu * 2.1)
        Accessible.name: ne
        contentItem: Item {
            AdarevaIcon {
                anchors.centerIn: parent
                width: Math.round(win.gu * 1.15)
                height: width
                name: simge.resim
                color: simge.checked ? win.mark : win.ink
            }
        }
        QQC2.ToolTip.text: ne
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
    component Secim: Rectangle {
        id: secim
        property string yazi
        property bool secili: false
        property bool acik: true
        signal secildi
        implicitWidth: secimYazi.implicitWidth + win.gu * 1.1
        implicitHeight: Math.round(win.gu * 1.65)
        radius: height / 2
        opacity: acik ? 1 : 0.4
        color: secili ? Qt.rgba(win.mark.r, win.mark.g, win.mark.b, 0.25) : win.tint(uzerinde.hovered && acik ? 0.14 : 0.07)
        border.width: secili ? 1.5 : 0
        border.color: win.mark
        Yazi {
            id: secimYazi
            anchors.centerIn: parent
            text: secim.yazi
            font.pixelSize: Math.round(win.gu * 0.74)
        }
        HoverHandler {
            id: uzerinde
            enabled: secim.acik
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            enabled: secim.acik
            onTapped: secim.secildi()
        }
        Accessible.role: Accessible.RadioButton
        Accessible.name: yazi
        Accessible.checked: secili
    }

    Yazi {
        visible: win.sorun !== ""
        anchors.centerIn: parent
        width: parent.width - win.gu * 6
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: win.sorun
    }

    RowLayout {
        visible: win.film !== null
        anchors.fill: parent
        spacing: 0

        ColumnLayout {
            enabled: !win.suruyor
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: win.gap * 1.5
            spacing: win.gap

            Rectangle {
                id: sahne
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: Kirigami.Units.cornerRadius * 1.5
                color: "#101214"
                clip: true

                Item {
                    id: resim
                    readonly property real pay: win.gu * 0.8
                    readonly property real k: Math.min((sahne.width - pay * 2) / win.resimEn, (sahne.height - pay * 2) / win.resimBoy)
                    anchors.centerIn: parent
                    width: Math.max(1, win.resimEn * k)
                    height: Math.max(1, win.resimBoy * k)

                    Item {
                        anchors.centerIn: parent
                        width: win.yan ? parent.height : parent.width
                        height: win.yan ? parent.width : parent.height
                        transform: [
                            Rotation {
                                origin.x: ekran.width / 2
                                origin.y: ekran.height / 2
                                angle: win.don * 90
                            },
                            Scale {
                                origin.x: ekran.width / 2
                                xScale: win.ayna ? -1 : 1
                            }
                        ]
                        VideoOutput {
                            id: ekran
                            anchors.fill: parent
                            fillMode: VideoOutput.Stretch
                        }
                    }
                    TapHandler {
                        onTapped: win.oynat()
                    }

                    Repeater {
                        model: win.kirpik ? 4 : 0
                        Rectangle {
                            required property int index
                            color: "#a0000000"
                            x: index === 1 ? cerceve.x + cerceve.width : 0
                            y: index === 2 ? 0 : index === 3 ? cerceve.y + cerceve.height : cerceve.y
                            width: index === 0 ? cerceve.x : index === 1 ? resim.width - x : resim.width
                            height: index < 2 ? cerceve.height : index === 2 ? cerceve.y : resim.height - y
                        }
                    }
                    Rectangle {
                        id: cerceve
                        x: win.parca[0] * resim.width
                        y: win.parca[1] * resim.height
                        width: win.parca[2] * resim.width
                        height: win.parca[3] * resim.height
                        color: "transparent"
                        border.width: 1.5
                        border.color: win.kirpik || tut.containsMouse || tut.pressed ? "#ffffff" : "#90ffffff"
                        Repeater {
                            model: tut.pressed ? 4 : 0
                            Rectangle {
                                required property int index
                                color: "#70ffffff"
                                x: index < 2 ? cerceve.width * (index + 1) / 3 : 0
                                y: index < 2 ? 0 : cerceve.height * (index - 1) / 3
                                width: index < 2 ? 1 : cerceve.width
                                height: index < 2 ? cerceve.height : 1
                            }
                        }
                        Repeater {
                            model: 4
                            Item {
                                required property int index
                                readonly property bool sag: index % 2 === 1
                                readonly property bool alt: index > 1
                                x: sag ? cerceve.width - width : 0
                                y: alt ? cerceve.height - height : 0
                                width: Math.min(win.gu * 1.1, cerceve.width / 3)
                                height: Math.min(win.gu * 1.1, cerceve.height / 3)
                                Rectangle {
                                    width: parent.width
                                    height: 3.5
                                    y: parent.alt ? parent.height - height : 0
                                }
                                Rectangle {
                                    width: 3.5
                                    height: parent.height
                                    x: parent.sag ? parent.width - width : 0
                                }
                            }
                        }
                    }
                    MouseArea {
                        id: tut
                        readonly property real pay: win.gu * 0.6
                        property int yonX: 0
                        property int yonY: 0
                        property point ilk
                        property var once: null
                        property bool oynadi: false
                        anchors.fill: parent
                        anchors.margins: -pay
                        hoverEnabled: true
                        cursorShape: {
                            if (yonX && yonY) {
                                return yonX === yonY ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor;
                            }
                            return yonX ? Qt.SizeHorCursor : yonY ? Qt.SizeVerCursor : win.kirpik && icinde ? Qt.SizeAllCursor : Qt.ArrowCursor;
                        }
                        property bool icinde: false
                        function bak(m) {
                            const x = m.x - pay, y = m.y - pay;
                            const l = cerceve.x, t = cerceve.y, r = l + cerceve.width, b = t + cerceve.height;
                            const yakin = (v, kenar, birim) => Math.abs(v - kenar) <= Math.min(pay, birim / 4 + 4);
                            const enIci = x > l - pay && x < r + pay, boyIci = y > t - pay && y < b + pay;
                            yonX = boyIci && yakin(x, l, r - l) ? -1 : boyIci && yakin(x, r, r - l) ? 1 : 0;
                            yonY = enIci && yakin(y, t, b - t) ? -1 : enIci && yakin(y, b, b - t) ? 1 : 0;
                            icinde = x > l && x < r && y > t && y < b;
                        }
                        onPressed: m => {
                            bak(m);
                            ilk = Qt.point(m.x, m.y);
                            once = win.parca;
                            oynadi = false;
                        }
                        onPositionChanged: m => {
                            if (!pressed) {
                                bak(m);
                                return;
                            }
                            if (!oynadi && Math.abs(m.x - ilk.x) + Math.abs(m.y - ilk.y) < 5) {
                                return;
                            }
                            oynadi = true;
                            const dx = (m.x - ilk.x) / resim.width, dy = (m.y - ilk.y) / resim.height;
                            if (yonX || yonY) {
                                const x = (yonX < 0 ? once[0] : once[0] + once[2]) + dx, y = (yonY < 0 ? once[1] : once[1] + once[3]) + dy;
                                win.parca = Film.cek(once, yonX, yonY, x, y, win.oran);
                            } else if (icinde) {
                                win.parca = Film.tasi(once, dx, dy);
                            }
                        }
                        onReleased: if (!oynadi) {
                            win.oynat();
                        }
                    }
                }
                Yazi {
                    visible: oynatici.error !== MediaPlayer.NoError
                    anchors.centerIn: parent
                    width: parent.width - win.gu * 4
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    color: "#d0d4d8"
                    text: Dil.t("Önizleme oynatılamıyor; video yine de hazırlanır.")
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: win.gap

                Simge {
                    resim: win.oynuyor ? "duraklat" : "baslat"
                    ne: win.oynuyor ? Dil.t("Duraklat (Boşluk)") : Dil.t("Oynat (Boşluk)")
                    onClicked: win.oynat()
                }

                Item {
                    id: serit
                    readonly property real kol: Math.round(win.gu * 0.6)
                    readonly property real ic: width - kol * 2
                    readonly property real sure: win.film ? Math.max(0.001, win.film.sure) : 1
                    Layout.fillWidth: true
                    implicitHeight: Math.round(win.gu * 3)

                    function yer(s) {
                        return kol + ic * Film.arada(s / sure, 0, 1);
                    }
                    Row {
                        x: serit.kol
                        width: serit.ic
                        height: parent.height
                        Repeater {
                            model: win.film ? 12 : 0
                            Rectangle {
                                required property int index
                                width: serit.ic / 12
                                height: serit.height
                                color: win.tint(0.08)
                                Image {
                                    anchors.fill: parent
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: true
                                    source: servis.adres + "/api/kare?jeton=" + win.film.jeton + "&an=" + ((parent.index + 0.5) * serit.sure / 12).toFixed(3) + "&yol=" + encodeURIComponent(win.yol)
                                }
                            }
                        }
                    }
                    Rectangle {
                        x: serit.kol
                        width: solKol.x + solKol.width - x
                        height: parent.height
                        color: "#b0000000"
                    }
                    Rectangle {
                        x: sagKol.x
                        width: serit.width - serit.kol - x
                        height: parent.height
                        color: "#b0000000"
                    }
                    MouseArea {
                        anchors.fill: parent
                        function gotur(m) {
                            oynatici.pause();
                            win.git((m.x - serit.kol) / serit.ic * serit.sure);
                        }
                        onPressed: m => gotur(m)
                        onPositionChanged: m => gotur(m)
                    }
                    Rectangle {
                        x: solKol.x
                        width: sagKol.x + sagKol.width - x
                        height: parent.height
                        color: "transparent"
                        radius: 4
                        border.width: 2.5
                        border.color: win.mark
                    }
                    component Kol: Rectangle {
                        id: kol
                        property bool sagda: false
                        width: serit.kol
                        height: serit.height
                        radius: 4
                        color: win.mark
                        Rectangle {
                            anchors.centerIn: parent
                            width: 2
                            height: parent.height * 0.35
                            radius: 1
                            color: "white"
                        }
                        MouseArea {
                            property real tutulan: 0
                            anchors.fill: parent
                            anchors.leftMargin: -4
                            anchors.rightMargin: -4
                            cursorShape: Qt.SizeHorCursor
                            preventStealing: true
                            onPressed: m => {
                                oynatici.pause();
                                tutulan = mapToItem(serit, m.x, 0).x - (kol.sagda ? sagKol.x : solKol.x + serit.kol);
                            }
                            onPositionChanged: m => {
                                const s = (mapToItem(serit, m.x, 0).x - tutulan - serit.kol) / serit.ic * serit.sure;
                                const az = Math.min(0.2, serit.sure);
                                if (kol.sagda) {
                                    win.son = Film.arada(s, win.bas + az, serit.sure);
                                    win.git(win.son);
                                } else {
                                    win.bas = Film.arada(s, 0, win.son - az);
                                    win.git(win.bas);
                                }
                            }
                        }
                    }
                    Kol {
                        id: solKol
                        x: serit.yer(win.bas) - width
                    }
                    Kol {
                        id: sagKol
                        sagda: true
                        x: serit.yer(win.son)
                    }
                    Rectangle {
                        x: serit.yer(win.an) - 1
                        y: -3
                        width: 2.5
                        height: parent.height + 6
                        radius: 1
                        color: "white"
                        border.width: 0.5
                        border.color: "#80000000"
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: win.gap
                Yazi {
                    text: Film.an(win.an, Dil.en)
                    font.features: ({tnum: 1})
                    font.weight: Font.DemiBold
                }
                QQC2.Button {
                    text: Dil.t("Buradan başlat")
                    onClicked: win.bas = Film.arada(win.an, 0, win.son - 0.2)
                }
                QQC2.Button {
                    text: Dil.t("Burada bitir")
                    onClicked: win.son = Film.arada(win.an, win.bas + 0.2, win.film.sure)
                }
                Item {
                    Layout.fillWidth: true
                }
                Yazi {
                    opacity: 0.75
                    font.features: ({tnum: 1})
                    text: win.film ? Dil.t("Kalan: %1 - %2 (%3)").arg(Film.an(win.bas, Dil.en)).arg(Film.an(win.son, Dil.en)).arg(Film.an(win.son - win.bas, Dil.en)) : ""
                }
            }
        }

        Kirigami.Separator {
            Layout.fillHeight: true
        }

        ColumnLayout {
            Layout.fillHeight: true
            Layout.preferredWidth: Math.round(win.gu * 19)
            Layout.maximumWidth: Math.round(win.gu * 19)
            spacing: 0

            Flickable {
                id: kaydir
                enabled: !win.suruyor
                opacity: enabled ? 1 : 0.5
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: ayarlar.height + win.gap * 3
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

                Column {
                    id: ayarlar
                    x: win.gap * 1.5
                    y: win.gap * 1.5
                    width: kaydir.width - win.gap * 3
                    spacing: win.gap * 1.8

                    Column {
                        width: parent.width
                        spacing: win.gap * 0.6
                        Baslik {
                            text: Dil.buyuk(Dil.t("Nereye gidecek"))
                        }
                        Repeater {
                            model: [
                                ["source", "film", Dil.t("Kaynak kalitesi"), Dil.t("görüntüsü bozulmaz")],
                                ["youtube", "oynat", "YouTube", Dil.t("YouTube'un önerdiği gibi")],
                                ["whatsapp", "telefon", "WhatsApp", Dil.t("720p, en çok 64 MB")],
                                ["discord", "sohbet", "Discord", Dil.t("en çok 20 MB")],
                                ["mail", "zarf", Dil.t("E-posta"), Dil.t("en çok 18 MB")]
                            ]
                            Rectangle {
                                id: yerSatir
                                required property var modelData
                                readonly property bool secili: win.hedef === modelData[0]
                                width: parent.width
                                height: Math.round(win.gu * 2.35)
                                radius: Kirigami.Units.cornerRadius * 1.5
                                color: secili ? Qt.rgba(win.mark.r, win.mark.g, win.mark.b, 0.22) : win.tint(yerUstu.hovered ? 0.12 : 0.05)
                                border.width: secili ? 1.5 : 0
                                border.color: win.mark
                                AdarevaIcon {
                                    id: yerSimge
                                    anchors.verticalCenter: parent.verticalCenter
                                    x: win.gu * 0.55
                                    width: Math.round(win.gu * 1.1)
                                    height: width
                                    name: yerSatir.modelData[1]
                                    color: win.mark
                                }
                                Column {
                                    anchors.verticalCenter: parent.verticalCenter
                                    x: win.gu * 2.1
                                    width: parent.width - x - win.gu * 0.4
                                    Yazi {
                                        width: parent.width
                                        text: yerSatir.modelData[2]
                                        font.weight: Font.DemiBold
                                        font.pixelSize: Math.round(win.gu * 0.78)
                                    }
                                    Yazi {
                                        width: parent.width
                                        text: yerSatir.modelData[3]
                                        opacity: 0.65
                                        font.pixelSize: Math.round(win.gu * 0.66)
                                    }
                                }
                                HoverHandler {
                                    id: yerUstu
                                    cursorShape: Qt.PointingHandCursor
                                }
                                TapHandler {
                                    onTapped: win.hedef = yerSatir.modelData[0]
                                }
                                Accessible.role: Accessible.RadioButton
                                Accessible.name: modelData[2]
                                Accessible.checked: secili
                            }
                        }
                    }

                    Column {
                        width: parent.width
                        spacing: win.gap * 0.6
                        Baslik {
                            text: Dil.buyuk(Dil.t("Çözünürlük"))
                        }
                        Flow {
                            width: parent.width
                            spacing: win.gap * 0.6
                            Secim {
                                yazi: win.film ? (win.sigar ? Dil.t("Sığdığı kadar") : Dil.t("Kendi boyu (%1)").arg(win.film.kisa)) : ""
                                secili: win.boy === 0
                                onSecildi: win.boy = 0
                            }
                            Repeater {
                                model: win.film ? win.film.boylar : []
                                Secim {
                                    required property var modelData
                                    visible: win.kisa !== modelData.boy || win.kirpik
                                    yazi: modelData.ad
                                    acik: win.uyar(modelData.boy)
                                    secili: win.boy === modelData.boy
                                    onSecildi: win.boy = modelData.boy
                                }
                            }
                        }
                        Yazi {
                            visible: win.boy > win.kisa
                            width: parent.width
                            wrapMode: Text.Wrap
                            opacity: 0.7
                            font.pixelSize: Math.round(win.gu * 0.7)
                            text: Dil.t("Kendisinden büyük: ekranı doldurur, netliği artmaz.")
                        }
                    }

                    Column {
                        width: parent.width
                        spacing: win.gap * 0.6
                        Baslik {
                            text: Dil.buyuk(Dil.t("Kırp"))
                        }
                        Flow {
                            width: parent.width
                            spacing: win.gap * 0.6
                            Repeater {
                                model: Film.BICIMLER
                                Secim {
                                    required property var modelData
                                    required property int index
                                    yazi: index === 0 ? Dil.t("Serbest") : modelData[0]
                                    secili: win.bicim === index
                                    onSecildi: win.bicimle(index)
                                }
                            }
                        }
                        Yazi {
                            width: parent.width
                            wrapMode: Text.Wrap
                            opacity: 0.7
                            font.pixelSize: Math.round(win.gu * 0.7)
                            text: Dil.t("Görüntünün kenarlarını ve köşelerini fareyle çekin.")
                        }
                    }

                    Column {
                        width: parent.width
                        spacing: win.gap * 0.6
                        Baslik {
                            text: Dil.buyuk(Dil.t("Döndür ve ses"))
                        }
                        Row {
                            spacing: win.gap * 0.6
                            Simge {
                                resim: "sola"
                                ne: Dil.t("Sola döndür")
                                onClicked: win.dondur(-1)
                            }
                            Simge {
                                resim: "saga"
                                ne: Dil.t("Sağa döndür")
                                onClicked: win.dondur(1)
                            }
                            Simge {
                                resim: "ayna"
                                ne: Dil.t("Aynala")
                                checked: win.ayna
                                onClicked: win.aynala()
                            }
                            Simge {
                                visible: win.film !== null && win.film.ses
                                resim: win.sessiz ? "sessiz" : "hoparlor"
                                ne: win.sessiz ? Dil.t("Sesi geri koy") : Dil.t("Sesi kaldır")
                                checked: win.sessiz
                                onClicked: win.sessiz = !win.sessiz
                            }
                        }
                    }

                    Column {
                        visible: win.turler.some(t => t.turler.length > 1)
                        width: parent.width
                        spacing: win.gap * 0.6
                        Baslik {
                            text: Dil.buyuk(Dil.t("Dosya uzantısı"))
                        }
                        Repeater {
                            model: win.turler
                            Column {
                                id: turGrup
                                required property var modelData
                                width: parent.width
                                spacing: win.gap * 0.5
                                bottomPadding: win.gap * 0.5
                                Yazi {
                                    width: parent.width
                                    text: turGrup.modelData.ad
                                    opacity: 0.65
                                    font.pixelSize: Math.round(win.gu * 0.7)
                                }
                                Flow {
                                    width: parent.width
                                    spacing: win.gap * 0.6
                                    Repeater {
                                        model: turGrup.modelData.turler
                                        Secim {
                                            required property var modelData
                                            yazi: modelData.ad
                                            secili: win.tur === modelData.tur
                                            onSecildi: win.tur = modelData.tur
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Kirigami.Separator {
                Layout.fillWidth: true
            }

            ColumnLayout {
                id: alt
                Layout.fillWidth: true
                Layout.margins: win.gap * 1.5
                spacing: win.gap * 0.7

                readonly property var s: win.sonuc
                readonly property string kalan: s !== null && s.kalan || "film"
                readonly property bool kaydi: kalan === "film" && s !== null && s.kopya && win.kesik && Math.abs(s.bas - win.bas) > 0.05

                readonly property bool iner: s !== null && !s.ayni && !!s.once

                component Satir: Yazi {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    elide: Text.ElideNone
                    font.pixelSize: Math.round(win.gu * 0.74)
                }

                Satir {
                    visible: alt.s !== null && !alt.s.uzun
                    font.weight: Font.DemiBold
                    font.pixelSize: Math.round(win.gu * 0.85)
                    text: {
                        if (!alt.s) {
                            return "";
                        }
                        const boy = alt.s.en + " × " + alt.s.boy, sure = Film.an(alt.s.son - alt.s.bas, Dil.en);
                        const kalan = {film: [boy, sure], ses: [sure], hareketli: [sure], kare: [boy], yazi: []}[alt.kalan];
                        const tutar = alt.s.boyut !== "" ? ["≈ " + alt.s.boyut] : alt.s.mb ? [Dil.t("en çok %1 MB").arg(alt.s.mb)] : [];
                        return [...(alt.s.turAd ? [alt.s.turAd] : []), ...kalan, ...tutar].join("  ·  ");
                    }
                }
                Satir {
                    visible: !win.suruyor && win.yapilan === "" && text !== ""
                    opacity: win.olmadi !== "" ? 1 : 0.75
                    color: win.olmadi !== "" ? Kirigami.Theme.neutralTextColor : win.ink
                    text: {
                        if (win.olmadi !== "") {
                            return Dil.t("Olmadı: %1").arg(win.olmadi);
                        }
                        if (!alt.s) {
                            return "";
                        }
                        if (alt.s.uzun) {
                            return Dil.t("%1 MB'a sığmayacak kadar uzun: bir bölümünü seçin.").arg(alt.s.mb);
                        }
                        if (alt.s.ayni) {
                            return win.hedef === "source" ? Dil.t("Henüz bir şey değişmedi.") : Dil.t("Video zaten uygun, olduğu gibi gönderilebilir.");
                        }
                        if (alt.s.turAd && !alt.s.kopya) {
                            return {
                                film: Dil.t("Görüntü bu uzantı için yeniden yazılır."),
                                ses: Dil.t("Yalnız sesi kaydedilir, görüntüsü olmaz."),
                                hareketli: Dil.t("Hareketli, sessiz bir resim olur. Böyle dosyalar büyük tuttuğu için boyu küçültülür."),
                                kare: Dil.t("Tek bir resim kaydedilir: şu an gördüğünüz kare."),
                                yazi: Dil.t("Videonun içindeki altyazı kaydedilir.")
                            }[alt.kalan];
                        }
                        return alt.s.kopya ? Dil.t("Görüntü olduğu gibi alınır: kayıpsız ve çabuk.") : alt.s.mb ? Dil.t("Sığdığı kadar net yapılır.") : Dil.t("Görüntü yeniden yazılır, farkı gözle görülmez.");
                    }
                }
                Satir {
                    visible: alt.iner && !win.suruyor && win.yapilan === ""
                    text: alt.iner ? Dil.t("Önce %1 iner, yalnız bu seferlik (%2 MB).").arg(alt.s.once).arg(alt.s.onceMb) : ""
                }
                Satir {
                    visible: alt.kaydi && !win.suruyor && win.yapilan === ""
                    opacity: 0.75
                    text: alt.s ? Dil.t("Kayıpsız olsun diye %1 anından başlar.").arg(Film.an(alt.s.bas, Dil.en)) : ""
                }
                QQC2.CheckBox {
                    visible: !win.suruyor && win.yapilan === "" && alt.kalan === "film" && win.kesik && win.bas > 0 && (alt.kaydi || win.tam)
                    Layout.fillWidth: true
                    text: Dil.t("Tam seçtiğim yerden başlasın")
                    checked: win.tam
                    onToggled: win.tam = checked
                }

                Satir {
                    visible: win.yapilan !== ""
                    text: Dil.t("Kaydedildi: %1").arg(win.yapilan.replace(/^.*\//, "")) + (win.boylar !== "" ? "\n" + win.boylar : "")
                    color: Kirigami.Theme.positiveTextColor
                }
                RowLayout {
                    visible: win.yapilan !== ""
                    Layout.fillWidth: true
                    QQC2.Button {
                        Layout.fillWidth: true
                        text: Dil.t("Klasöründe göster")
                        onClicked: win.goster()
                    }
                    QQC2.Button {
                        Layout.fillWidth: true
                        text: Dil.t("Aç")
                        onClicked: Qt.openUrlExternally(win.adres(win.yapilan))
                    }
                }

                RowLayout {
                    visible: win.suruyor
                    Layout.fillWidth: true
                    spacing: win.gap
                    QQC2.ProgressBar {
                        Layout.fillWidth: true
                        value: win.ilerleme
                    }
                    Yazi {
                        text: Dil.yuzde(Math.floor(win.ilerleme * 100))
                        font.features: ({tnum: 1})
                    }
                }
                Satir {
                    visible: win.suruyor
                    opacity: 0.75
                    text: Dil.t("Pencereyi kapatabilirsiniz; bitince haber verilir.")
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: win.gap
                    QQC2.Button {
                        visible: !win.suruyor
                        enabled: win.dokunuldu
                        text: Dil.t("Sıfırla")
                        onClicked: win.sifirla()
                    }
                    QQC2.Button {
                        Layout.fillWidth: true
                        highlighted: !win.suruyor
                        enabled: win.suruyor || win.yapilir
                        text: win.suruyor ? Dil.t("Durdur") : alt.iner ? Dil.t("İndir ve kaydet") : Dil.t("Kaydet")
                        onClicked: win.suruyor ? win.durdur() : win.kaydet()
                    }
                }
            }
        }
    }

    readonly property int kisa: film ? Math.min(film.en, film.boy) : 0
}
