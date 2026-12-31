import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasma5support as P5Support
import ".."
import "../bakim.js" as Bakim

QQC2.ApplicationWindow {
    id: win

    title: Dil.t("Adareva Bakım")
    onTitleChanged: Application.name = win.title
    width: Math.min(Kirigami.Units.gridUnit * 60, Screen.desktopAvailableWidth * 0.92)
    height: Math.min(Kirigami.Units.gridUnit * 42, Screen.desktopAvailableHeight * 0.88)
    minimumWidth: Math.min(width, Kirigami.Units.gridUnit * 46)
    minimumHeight: Math.min(height, Kirigami.Units.gridUnit * 28)
    visible: false

    readonly property int port: Number(Application.arguments[Application.arguments.length - 1]) || 8642
    property var v: null
    property string seen: ""
    property bool reached: true
    property int fronts: -1
    property string view: "isler"
    readonly property bool busy: Bakim.suruyor(v)
    readonly property bool choosing: !v || v.asama === "bos"
    property var chosen: ({})
    property string end: "acik"
    property bool sure: false
    property bool toFirst: false
    property var rows: ({})
    readonly property color good: Kirigami.Theme.positiveTextColor
    readonly property color mind: Kirigami.Theme.neutralTextColor
    readonly property color mark: Kirigami.Theme.linkColor
    readonly property color ink: Kirigami.Theme.textColor

    function tint(a) {
        return Qt.rgba(ink.r, ink.g, ink.b, a);
    }

    Servis {
        id: servis
        port: win.port
    }
    function api(method, path, body, cb) {
        servis.sor(method, path, body, (status, v) => cb && cb(status === 200 ? v : null, status, v));
    }
    function read() {
        api("GET", "/api/bakim?pencere=1", null, (v, status) => {
            win.reached = !!v;
            if (!v) {
                win.visible = true;
                return;
            }
            if (v.dil === "tr" || v.dil === "en") {
                Dil.kod = v.dil;
            }
            const was = win.v;
            const now = JSON.stringify(Object.assign({}, v, {saat: 0}));
            if (now !== seen) {
                seen = now;
                win.v = v;
                arrange();
            }
            if (was && was.asama !== v.asama) {
                sure = false;
                scroll.contentItem.contentY = 0;
                toFirst = v.asama === "bos";
                if (v.asama !== "bos") {
                    view = "isler";
                }
            }
            if (v.pencere.one !== fronts) {
                const first = fronts < 0;
                fronts = v.pencere.one;
                const page = v.pencere.hazir === "disk-alani";
                if (page) {
                    view = "disk";
                }
                if ((v.pencere.hazir && !page) || first) {
                    if (!page) {
                        view = "isler";
                    }
                    take(page ? "tam-bakim" : v.pencere.hazir || "tam-bakim");
                }
                front(first);
            }
        });
    }
    function warn(text) {
        trouble.text = text;
        trouble.visible = text !== "";
    }
    function tell(what, body) {
        api("POST", "/api/bakim/" + what, body || {}, (v, status, said) => {
            if (!v && said && said.hata) {
                warn(said.hata);
            }
            read();
        });
    }
    property bool copied: false
    function copyReport() {
        api("GET", "/api/bakim/rapor", null, v => {
            if (v) {
                clip.text = v.metin;
                clip.selectAll();
                clip.copy();
                clip.text = "";
                copied = true;
                copiedFor.restart();
            }
        });
    }
    TextEdit {
        id: clip
        visible: false
        textFormat: TextEdit.PlainText
    }
    Timer {
        id: copiedFor
        interval: 2500
        onTriggered: win.copied = false
    }
    function mend(ids) {
        tell("duzelt", {cozumler: ids});
    }
    function drop(lines) {
        tell("sil", {satirlar: lines.map(x => x.metin)});
    }
    function putBack(all) {
        tell("geri-getir", {hepsi: all});
    }
    Timer {
        interval: 1000
        repeat: true
        running: true
        triggeredOnStart: true
        onTriggered: win.read()
    }
    function front(first) {
        if (first) {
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
        Application.domain = "bakim.adareva";
    }

    P5Support.DataSource {
        id: runner
        engine: "executable"
        connectedSources: []
        onNewData: source => disconnectSource(source)
    }
    function open(cmd) {
        runner.connectSource("exec >/dev/null 2>&1; k=$(command -v kstart) && exec \"$k\" -- " + cmd + " || exec setsid -f " + cmd);
    }

    function toolIn(text) {
        return ((v && v.araclar) || []).find(a => (a.sozu || []).some(s => text.includes(s))) || null;
    }

    readonly property var jobs: {
        const m = {};
        for (const i of (v && v.isler) || []) {
            m[i.id] = i;
        }
        return m;
    }
    property var order: []
    property string lastPreset: "tam-bakim"
    function arrange() {
        if (!v || !v.isler) {
            return;
        }
        const preset = v.hazir.find(h => h.id === lastPreset);
        const groups = v.gruplar.map(g => ({id: g.id, ad: g.ad, aciklama: g.aciklama, isler: v.isler.filter(i => i.grup === g.id && i.hal !== "yok").map(i => i.id)})).filter(g => g.isler.length);
        const mine = g => preset && preset.isler.some(id => g.isler.includes(id)) ? 0 : 1;
        const next = groups.filter(g => !mine(g)).concat(groups.filter(g => mine(g)));
        if (JSON.stringify(next) !== JSON.stringify(order)) {
            order = next;
        }
    }
    function take(id) {
        const preset = v && v.hazir.find(h => h.id === id);
        if (!preset) {
            return;
        }
        const c = {};
        for (const i of preset.isler) {
            c[i] = true;
        }
        chosen = c;
        lastPreset = id;
        arrange();
        scroll.contentItem.contentY = 0;
        toFirst = true;
        Qt.callLater(place);
    }
    function takeJob(id) {
        const c = {};
        c[id] = true;
        chosen = c;
        if (!busy && !choosing) {
            tell("tamam");
        }
        view = "isler";
        toFirst = true;
        Qt.callLater(place);
    }
    readonly property string first: {
        for (const g of order) {
            const id = g.isler.find(id => chosen[id] && free(jobs[id]));
            if (id) {
                return id;
            }
        }
        return "";
    }
    function place() {
        const row = rows[first];
        if (!toFirst || !row || !choosing || view !== "isler") {
            return;
        }
        const head = row.index === 0 || jobs[first].grup === "ayarlar";
        const top = head ? row.parent : row;
        const y = top.mapToItem(all, 0, 0).y - (head ? 0 : Kirigami.Units.smallSpacing);
        const list = scroll.contentItem;
        list.contentY = Math.max(0, Math.min(y, list.contentHeight - list.height));
    }
    function flip(id) {
        toFirst = false;
        const c = Object.assign({}, chosen);
        if (c[id]) {
            delete c[id];
        } else {
            c[id] = true;
        }
        chosen = c;
    }
    function free(i) {
        return !!i && i.hal !== "tamam" && i.hal !== "yok";
    }
    readonly property var picked: ((v && v.isler) || []).filter(i => free(i) && chosen[i.id])
    readonly property var preset: v ? v.hazir.find(h => (v.isler || []).filter(i => free(i)).every(i => h.isler.includes(i.id) === !!chosen[i.id])) || null : null
    function start() {
        const undo = view === "geri";
        const trouble = picked.length && picked.every(i => i.grup === "sorun");
        tell("baslat", {
            isler: undo ? ["geri-al"] : picked.map(i => i.id),
            ad: undo ? "geri-alma" : preset ? preset.id : trouble ? "sorun-giderme" : "secilen-isler",
            bitis: undo ? "acik" : end
        });
        end = "acik";
        view = "isler";
    }

    component Card: Rectangle {
        radius: Kirigami.Units.cornerRadius
        color: win.tint(0.045)
        border.width: 1
        border.color: win.tint(0.07)
    }
    component Title: ColumnLayout {
        id: title
        property string text
        property string more
        spacing: 0
        Layout.fillWidth: true
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            text: title.text
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 1.45)
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            text: title.more
            visible: text !== ""
            opacity: 0.7
            wrapMode: Text.Wrap
        }
    }
    component Nav: QQC2.ItemDelegate {
        id: nav
        property string glyph
        property string more
        property bool late: false
        Layout.fillWidth: true
        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.9)
        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing
            AdarevaIcon {
                name: nav.glyph
                color: nav.highlighted ? Kirigami.Theme.highlightedTextColor : win.ink
                implicitWidth: Math.round(Kirigami.Units.gridUnit * 1.05)
            }
            QQC2.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: nav.text
                elide: Text.ElideRight
                color: nav.highlighted ? Kirigami.Theme.highlightedTextColor : win.ink
            }
            QQC2.Label {
                textFormat: Text.PlainText
                text: nav.more
                visible: text !== ""
                font: Kirigami.Theme.smallFont
                color: nav.highlighted ? Kirigami.Theme.highlightedTextColor : nav.late ? win.mind : win.ink
                opacity: nav.late || nav.highlighted ? 1 : 0.6
            }
        }
    }
    component Heading: QQC2.Label {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        font.weight: Font.DemiBold
        opacity: 0.6
        elide: Text.ElideRight
    }
    component Told: ColumnLayout {
        id: told
        property string text
        property var list: []
        property bool mends: false
        readonly property var droppable: mends ? list.filter(x => x.silinir) : []
        property string mark
        property color colour
        Layout.fillWidth: true
        visible: list.length > 0
        spacing: Kirigami.Units.smallSpacing
        RowLayout {
            Layout.fillWidth: true
            QQC2.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: told.text + " (" + told.list.length + ")"
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }
            QQC2.Button {
                visible: told.droppable.length > 1
                text: Dil.t("Hepsini sil")
                onClicked: win.drop(told.droppable)
            }
        }
        Card {
            Layout.fillWidth: true
            implicitHeight: lines.implicitHeight + Kirigami.Units.largeSpacing * 2
            ColumnLayout {
                id: lines
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing * 1.5
                Repeater {
                    model: told.list
                    RowLayout {
                        id: line
                        required property var modelData
                        readonly property string words: typeof modelData === "string" ? modelData : modelData.metin
                        readonly property string fix: (told.mends && modelData.cozum) || ""
                        readonly property var tool: told.mends && !fix ? win.toolIn(words) : null
                        readonly property string more: [modelData.son && !words.includes(modelData.son) ? Dil.t("En son %1").arg(modelData.son) : "", fix ? modelData.nasil : ""].filter(s => s).join(". ")
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.largeSpacing
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignVCenter
                            spacing: Kirigami.Units.largeSpacing
                            QQC2.Label {
                                textFormat: Text.PlainText
                                text: told.mark
                                color: told.colour
                                font.weight: Font.Bold
                                horizontalAlignment: Text.AlignHCenter
                                Layout.preferredWidth: Kirigami.Units.gridUnit
                                Layout.alignment: Qt.AlignTop
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: line.words
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                }
                                QQC2.Label {
                                    textFormat: Text.PlainText
                                    Layout.fillWidth: true
                                    visible: text !== ""
                                    text: line.more
                                    font: Kirigami.Theme.smallFont
                                    opacity: 0.65
                                    wrapMode: Text.Wrap
                                }
                            }
                        }
                        QQC2.Button {
                            visible: line.fix !== "" || !!line.tool
                            Layout.alignment: Qt.AlignVCenter
                            Layout.minimumWidth: Kirigami.Units.gridUnit * 4.5
                            text: line.fix ? Dil.t("Düzelt") : Dil.t("Aç")
                            onClicked: line.fix ? win.mend([line.fix]) : win.open(line.tool.komut)
                        }
                        QQC2.ToolButton {
                            id: cross
                            visible: told.droppable.length > 0
                            enabled: !!line.modelData.silinir
                            opacity: enabled ? 1 : 0
                            Layout.alignment: Qt.AlignVCenter
                            implicitWidth: Math.round(Kirigami.Units.gridUnit * 1.6)
                            implicitHeight: implicitWidth
                            contentItem: Item {
                                AdarevaIcon {
                                    anchors.centerIn: parent
                                    name: "kapat"
                                    color: win.ink
                                    opacity: cross.hovered ? 1 : 0.6
                                    width: Math.round(Kirigami.Units.gridUnit * 0.8)
                                    height: width
                                }
                            }
                            QQC2.ToolTip.text: Dil.t("Sil")
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onClicked: win.drop([line.modelData])
                        }
                    }
                }
            }
        }
    }
    component Notice: Card {
        id: notice
        property string text
        property string more
        property color colour: win.mind
        default property alias buttons: right.data
        Layout.fillWidth: true
        implicitHeight: Math.max(words.implicitHeight, right.implicitHeight) + Kirigami.Units.largeSpacing * 2
        Rectangle {
            x: 1
            y: Kirigami.Units.smallSpacing * 1.5
            width: 3
            height: parent.height - 2 * y
            radius: 1.5
            color: notice.colour
        }
        RowLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing
            anchors.leftMargin: Kirigami.Units.largeSpacing * 2
            spacing: Kirigami.Units.largeSpacing
            ColumnLayout {
                id: words
                Layout.fillWidth: true
                spacing: 0
                QQC2.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: notice.text
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                }
                QQC2.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: notice.more
                    visible: text !== ""
                    opacity: 0.75
                    wrapMode: Text.Wrap
                }
            }
            RowLayout {
                id: right
                spacing: Kirigami.Units.smallSpacing
            }
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Kirigami.Theme.colorSet: Kirigami.Theme.View
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor
            Layout.fillHeight: true
            Layout.preferredWidth: Kirigami.Units.gridUnit * 15
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                spacing: 1
                RowLayout {
                    Layout.margins: Kirigami.Units.smallSpacing
                    Layout.topMargin: Kirigami.Units.largeSpacing
                    Heading {
                        text: Dil.t("Hazır seçimler")
                    }
                    QQC2.Label {
                        textFormat: Text.PlainText
                        text: Dil.t("son yapılan")
                        font: Kirigami.Theme.smallFont
                        opacity: 0.6
                    }
                }
                Repeater {
                    model: win.v ? win.v.hazir : []
                    Nav {
                        required property var modelData
                        text: modelData.ad
                        glyph: modelData.simge
                        more: modelData.sonKisa
                        late: modelData.gec
                        highlighted: win.view === "isler" && (win.choosing ? !!win.preset && win.preset.id === modelData.id : !!win.v.kosu && win.v.kosu.ad === modelData.id)
                        onClicked: {
                            win.view = "isler";
                            if (!win.busy) {
                                if (!win.choosing) {
                                    win.tell("tamam");
                                }
                                win.take(modelData.id);
                            }
                        }
                    }
                }
                Heading {
                    Layout.margins: Kirigami.Units.smallSpacing
                    Layout.topMargin: Kirigami.Units.gridUnit
                    text: Dil.t("Diğer")
                }
                Nav {
                    text: Dil.t("Disk alanı")
                    glyph: "disk"
                    highlighted: win.view === "disk"
                    onClicked: win.view = "disk"
                }
                Nav {
                    text: Dil.t("Araçlar")
                    glyph: "canta"
                    highlighted: win.view === "araclar"
                    onClicked: win.view = "araclar"
                }
                Nav {
                    text: Dil.t("Ayarları geri al")
                    glyph: "geri"
                    highlighted: win.view === "geri"
                    onClicked: win.view = "geri"
                }
                Nav {
                    text: Dil.t("Eski raporlar")
                    glyph: "dosyalar"
                    onClicked: Qt.openUrlExternally(encodeURI("file://" + (win.v ? win.v.klasor : "/var/log/adareva-bakim")))
                }
                Item {
                    Layout.fillHeight: true
                }
                RowLayout {
                    Layout.margins: Kirigami.Units.smallSpacing
                    Layout.bottomMargin: Kirigami.Units.largeSpacing
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        QQC2.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: Dil.t("Ayda bir hatırlat")
                            elide: Text.ElideRight
                        }
                        QQC2.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: !win.v ? "" : !win.v.hatirlat ? Dil.t("Kapalı") : win.v.siradaki ? Dil.t("Sıradaki %1").arg(win.v.siradaki) : Dil.t("Tam bakım zamanı geldi")
                            font: Kirigami.Theme.smallFont
                            opacity: 0.6
                            elide: Text.ElideRight
                        }
                    }
                    QQC2.Switch {
                        checked: !!win.v && win.v.hatirlat
                        onToggled: win.tell("hatirlat", {acik: checked})
                    }
                }
            }
        }
        Kirigami.Separator {
            Layout.fillHeight: true
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.margins: visible ? Kirigami.Units.largeSpacing : 0
                visible: !win.reached
                type: Kirigami.MessageType.Warning
                text: Dil.t("Adareva servisine ulaşılamıyor; yeniden deneniyor. Durumuna bakmak için: systemctl --user status adareva-sensors")
            }
            Kirigami.InlineMessage {
                id: trouble
                Layout.fillWidth: true
                Layout.margins: visible ? Kirigami.Units.largeSpacing : 0
                visible: false
                showCloseButton: true
                type: Kirigami.MessageType.Warning
            }

            DiskAlani {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.margins: Kirigami.Units.gridUnit * 1.2
                Layout.bottomMargin: Kirigami.Units.largeSpacing
                visible: win.view === "disk"
                win: win
            }

            Title {
                visible: win.view !== "disk"
                Layout.margins: Kirigami.Units.gridUnit * 1.2
                Layout.bottomMargin: Kirigami.Units.largeSpacing
                readonly property var k: (win.v && win.v.kosu) || ({})
                text: {
                    if (win.view === "araclar") {
                        return Dil.t("Araçlar");
                    }
                    if (win.view === "geri") {
                        return Dil.t("Ayarları geri al");
                    }
                    if (win.choosing) {
                        return win.preset ? win.preset.ad : Dil.t("Kendi seçimim");
                    }
                    switch (win.v.asama) {
                    case "soruyor":
                        return Dil.t("Bakım başlıyor");
                    case "calisiyor":
                        return Dil.t("%1 sürüyor").arg(k.adi);
                    case "yarida":
                        return Dil.t("Bakım yarıda kaldı");
                    case "olmadi":
                        return Dil.t("Bakım başlamadı");
                    }
                    return k.durduruldu ? Dil.t("Bakım durduruldu") : Dil.t("%1 bitti").arg(k.adi);
                }
                more: {
                    if (win.view === "araclar") {
                        return Dil.t("Bu bilgisayardaki bakımla ilgili programlar");
                    }
                    if (win.view === "geri") {
                        return win.v && win.v.geriAl.length ? Dil.t("Bakımın değiştirdiği ayarlar ilk hâline döner; temizlenen dosyalar geri gelmez") : Dil.t("Bakımın değiştirdiği kayıtlı bir ayar yok");
                    }
                    if (win.choosing) {
                        return win.picked.length === 0 ? Dil.t("Yapılacak bir iş seçilmedi") : win.picked.length === 1 ? Dil.t("1 iş seçili, %1").arg(Bakim.sure(win.picked)) : Dil.t("%1 iş seçili, %2").arg(win.picked.length).arg(Bakim.sure(win.picked));
                    }
                    switch (win.v.asama) {
                    case "soruyor":
                        return Dil.t("KDE yönetici şifreni soruyor (pencerede \"adareva-bakim.service\" yazar). Yazınca bakım başlar; vazgeçersen hiçbir şey yapılmaz.");
                    case "calisiyor":
                        return Dil.t("Başlangıç %1, %2 oldu").arg(k.baslangic).arg(k.gecen);
                    case "yarida":
                        return Dil.t("Bilgisayar kapanmış ya da bakım dışarıdan sonlandırılmış. Son yapılan iş: %1. Yeniden başlatabilirsin; yapılmış olanlar bozulmaz.").arg(k.isAdi || Dil.t("yok"));
                    case "olmadi":
                        return win.v.neden || "";
                    }
                    return k.acilanYazi ? Dil.t("%1, %2 sürdü, %3 yer açıldı").arg(k.sayilar || "").arg(k.surdu || "").arg(k.acilanYazi) : Dil.t("%1, %2 sürdü").arg(k.sayilar || "").arg(k.surdu || "");
                }
            }

            QQC2.ScrollView {
                id: scroll
                visible: win.view !== "disk"
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth
                QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
                Connections {
                    target: scroll.contentItem
                    function onContentHeightChanged() {
                        win.place();
                    }
                    function onHeightChanged() {
                        win.place();
                    }
                    function onMovementStarted() {
                        win.toFirst = false;
                    }
                }
                Connections {
                    target: scroll.QQC2.ScrollBar.vertical
                    function onPressedChanged() {
                        win.toFirst = false;
                    }
                }

                ColumnLayout {
                    id: all
                    x: Kirigami.Units.gridUnit * 1.2
                    width: scroll.availableWidth - 2 * x
                    spacing: Kirigami.Units.smallSpacing
                    WheelHandler {
                        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                        blocking: false
                        onWheel: win.toFirst = false
                    }

                    Repeater {
                        model: win.view === "isler" && win.choosing ? win.order : []
                        ColumnLayout {
                            id: group
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.bottomMargin: Kirigami.Units.largeSpacing
                            spacing: Kirigami.Units.smallSpacing
                            onYChanged: win.place()
                            QQC2.Label {
                                textFormat: Text.PlainText
                                text: group.modelData.ad
                                font.weight: Font.DemiBold
                            }
                            QQC2.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                Layout.topMargin: -Kirigami.Units.smallSpacing
                                text: group.modelData.aciklama
                                font: Kirigami.Theme.smallFont
                                opacity: 0.65
                                elide: Text.ElideRight
                            }
                            Repeater {
                                model: group.modelData.isler
                                Card {
                                    id: job
                                    required property string modelData
                                    required property int index
                                    readonly property var i: win.jobs[modelData] || ({})
                                    readonly property bool free: win.free(i)
                                    readonly property bool on: free && !!win.chosen[modelData]
                                    Layout.fillWidth: true
                                    implicitHeight: row.implicitHeight + Kirigami.Units.largeSpacing * 1.6
                                    color: win.tint(free && over.hovered ? 0.09 : 0.045)
                                    onYChanged: win.place()
                                    Component.onCompleted: win.rows[modelData] = job
                                    Component.onDestruction: {
                                        if (win.rows[modelData] === job) {
                                            delete win.rows[modelData];
                                        }
                                    }
                                    RowLayout {
                                        id: row
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        anchors.verticalCenter: parent.verticalCenter
                                        anchors.leftMargin: Kirigami.Units.largeSpacing
                                        anchors.rightMargin: Kirigami.Units.largeSpacing * 1.5
                                        spacing: Kirigami.Units.largeSpacing
                                        Item {
                                            implicitWidth: Math.max(box.implicitWidth, Kirigami.Units.gridUnit * 1.2)
                                            implicitHeight: box.implicitHeight
                                            QQC2.CheckBox {
                                                id: box
                                                anchors.centerIn: parent
                                                visible: job.i.hal !== "tamam"
                                                enabled: job.free
                                                checked: job.on
                                                onToggled: win.flip(job.modelData)
                                            }
                                            AdarevaIcon {
                                                anchors.centerIn: parent
                                                visible: job.i.hal === "tamam"
                                                name: "onay"
                                                color: win.good
                                                weight: 2.2
                                                width: Kirigami.Units.gridUnit
                                                height: width
                                            }
                                        }
                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 0
                                            QQC2.Label {
                                                textFormat: Text.PlainText
                                                Layout.fillWidth: true
                                                text: job.i.ad || ""
                                                opacity: job.free ? 1 : 0.7
                                                elide: Text.ElideRight
                                            }
                                            QQC2.Label {
                                                Layout.fillWidth: true
                                                text: job.i.aciklama || ""
                                                textFormat: Text.PlainText
                                                font: Kirigami.Theme.smallFont
                                                opacity: 0.65
                                                elide: Text.ElideRight
                                            }
                                        }
                                        QQC2.Label {
                                            Layout.maximumWidth: job.width * 0.4
                                            text: job.i.durum || ""
                                            textFormat: Text.PlainText
                                            color: job.i.hal === "tamam" ? win.good : win.ink
                                            opacity: job.i.hal === "tamam" ? 1 : job.i.hal === "soyler" ? 0.8 : 0.55
                                            elide: Text.ElideRight
                                            horizontalAlignment: Text.AlignRight
                                        }
                                    }
                                    HoverHandler {
                                        id: over
                                        enabled: job.free
                                        cursorShape: Qt.PointingHandCursor
                                    }
                                    TapHandler {
                                        enabled: job.free
                                        onTapped: win.flip(job.modelData)
                                    }
                                }
                            }
                        }
                    }

                    Card {
                        id: step
                        visible: win.view === "isler" && !!win.v && win.v.asama === "calisiyor"
                        readonly property var k: (win.v && win.v.kosu) || ({})
                        Layout.fillWidth: true
                        implicitHeight: stepColumn.implicitHeight + Kirigami.Units.largeSpacing * 3
                        ColumnLayout {
                            id: stepColumn
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.margins: Kirigami.Units.largeSpacing * 1.5
                            spacing: Kirigami.Units.smallSpacing * 1.5
                            RowLayout {
                                QQC2.Label {
                                    textFormat: Text.PlainText
                                    Layout.fillWidth: true
                                    text: Bakim.adimYazi(win.v)
                                    font.weight: Font.DemiBold
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.95)
                                    elide: Text.ElideRight
                                }
                                QQC2.Label {
                                    textFormat: Text.PlainText
                                    text: step.k.adimlar && step.k.adimlar.length ? step.k.adim + " / " + step.k.adimlar.length : ""
                                    opacity: 0.65
                                }
                            }
                            QQC2.ProgressBar {
                                Layout.fillWidth: true
                                value: Bakim.oran(win.v)
                            }
                            QQC2.Label {
                                Layout.fillWidth: true
                                text: step.k.satir || " "
                                textFormat: Text.PlainText
                                font: Kirigami.Theme.smallFont
                                opacity: 0.7
                                elide: Text.ElideRight
                            }
                        }
                    }
                    Card {
                        visible: step.visible && !!step.k.adimlar && step.k.adimlar.length > 0
                        Layout.fillWidth: true
                        Layout.topMargin: Kirigami.Units.smallSpacing
                        implicitHeight: steps.implicitHeight + Kirigami.Units.largeSpacing * 2
                        ColumnLayout {
                            id: steps
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.largeSpacing
                            spacing: Kirigami.Units.smallSpacing * 1.5
                            Repeater {
                                model: step.visible ? step.k.adimlar || [] : []
                                RowLayout {
                                    id: one
                                    required property string modelData
                                    required property int index
                                    readonly property int at: index + 1
                                    Layout.fillWidth: true
                                    spacing: Kirigami.Units.largeSpacing
                                    Item {
                                        implicitWidth: Kirigami.Units.gridUnit
                                        implicitHeight: implicitWidth
                                        AdarevaIcon {
                                            anchors.centerIn: parent
                                            visible: one.at < step.k.adim
                                            name: "onay"
                                            color: win.good
                                            weight: 2.2
                                            width: Kirigami.Units.gridUnit * 0.85
                                            height: width
                                        }
                                        Rectangle {
                                            anchors.centerIn: parent
                                            visible: one.at >= step.k.adim
                                            width: one.at === step.k.adim ? 9 : 7
                                            height: width
                                            radius: width / 2
                                            color: one.at === step.k.adim ? win.mark : "transparent"
                                            border.width: one.at === step.k.adim ? 0 : 1
                                            border.color: win.tint(0.35)
                                        }
                                    }
                                    QQC2.Label {
                                        textFormat: Text.PlainText
                                        Layout.fillWidth: true
                                        text: one.modelData
                                        font.weight: one.at === step.k.adim ? Font.DemiBold : Font.Normal
                                        opacity: one.at === step.k.adim ? 1 : one.at < step.k.adim ? 0.75 : 0.5
                                        elide: Text.ElideRight
                                    }
                                    QQC2.Label {
                                        textFormat: Text.PlainText
                                        visible: one.at === step.k.adim
                                        text: step.k.isGecen || ""
                                        font: Kirigami.Theme.smallFont
                                        opacity: 0.65
                                    }
                                }
                            }
                        }
                    }

                    ColumnLayout {
                        id: result
                        visible: win.view === "isler" && !!win.v && (win.v.asama === "bitti" || win.v.asama === "sayiyor")
                        readonly property var k: (win.v && win.v.kosu) || ({})
                        readonly property int remains: win.v && win.v.asama === "sayiyor" ? Math.max(0, k.bitisAni - win.v.saat) : 0
                        readonly property bool over: !!win.v && win.v.asama === "bitti"
                        readonly property int mendable: over ? Bakim.duzelir(k).length : 0
                        readonly property bool unsigned: Bakim.imzasiz(k)
                        readonly property bool mended: k.ad === "duzeltme"
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.largeSpacing
                        Notice {
                            visible: result.over && !!result.k.olmadi
                            text: Dil.t("Düzeltme başlamadı")
                            more: result.k.olmadi || ""
                        }
                        Notice {
                            visible: !!win.v && win.v.asama === "sayiyor"
                            text: (result.k.bitis === "kapat" ? Dil.t("Bilgisayar %1 sonra kapanacak") : Dil.t("Bilgisayar %1 sonra yeniden başlayacak")).arg(Bakim.kalan(result.remains))
                            more: Dil.t("Açık dosyalarını kaydet, ya da aşağıdan vazgeç.")
                        }
                        Notice {
                            visible: !!result.k.bitisNotu
                            colour: win.tint(0.5)
                            text: result.k.bitisNotu || ""
                        }
                        Notice {
                            visible: result.over && result.unsigned
                            colour: Kirigami.Theme.negativeTextColor
                            text: Dil.t("Önce imzala, sonra yeniden başlat")
                            more: Dil.t("Önyükleyicinin imzası eksik. Secure Boot açıkken bilgisayar bu hâliyle yeniden başlarsa açılmayabilir.")
                            QQC2.Button {
                                text: Dil.t("İmzala")
                                onClicked: win.mend(["imza"])
                            }
                        }
                        Notice {
                            visible: result.mendable > 0
                            colour: win.mark
                            text: result.mendable === 1 ? Dil.t("Bir tanesini Adareva düzeltebilir") : Dil.t("%1 tanesini Adareva düzeltebilir").arg(result.mendable)
                            more: Dil.t("Ne yapılacağı her birinin altında yazıyor. KDE yönetici şifreni bir kez sorar.")
                            QQC2.Button {
                                highlighted: true
                                text: result.mendable === 1 ? Dil.t("Düzelt") : Dil.t("Hepsini düzelt")
                                onClicked: win.mend([])
                            }
                        }
                        Notice {
                            visible: result.over && !result.unsigned && !result.k.bitisNotu && !!result.k.yenidenBaslat && result.k.bitis !== "kapat"
                            text: Dil.t("Yeniden başlatman gerekiyor")
                            more: Dil.t("Bazı değişiklikler bilgisayar yeniden başlayınca tamamlanır.")
                            QQC2.Button {
                                visible: !win.sure
                                text: Dil.t("Yeniden başlat…")
                                onClicked: win.sure = true
                            }
                            QQC2.Button {
                                visible: win.sure
                                text: Dil.t("Evet, şimdi yeniden başlat")
                                onClicked: win.open("systemctl reboot")
                            }
                            QQC2.Button {
                                visible: win.sure
                                text: Dil.t("Vazgeç")
                                onClicked: win.sure = false
                            }
                        }
                        Told {
                            text: Dil.t("Düzeltilenler")
                            list: result.mended && result.k.yapilanlar || []
                            mark: "✓"
                            colour: win.good
                        }
                        Told {
                            text: Dil.t("Uyarılar")
                            list: result.k.uyarilar || []
                            mark: "!"
                            colour: win.mind
                            mends: result.over
                        }
                        Told {
                            text: Dil.t("Öneriler")
                            list: result.k.oneriler || []
                            mark: "›"
                            colour: win.mark
                            mends: result.over
                        }
                        Told {
                            text: Dil.t("Önceki bakımdan kalanlar")
                            list: result.k.kalanlar || []
                            mark: "!"
                            colour: win.mind
                            mends: result.over
                        }
                        Told {
                            text: Dil.t("Yapılanlar")
                            list: !result.mended && result.k.yapilanlar || []
                            mark: "✓"
                            colour: win.good
                        }
                        Notice {
                            visible: result.over && result.k.silinen > 0
                            colour: win.tint(0.35)
                            text: result.k.silinen === 1 ? Dil.t("1 satır silindi") : Dil.t("%1 satır silindi").arg(result.k.silinen)
                            more: Dil.t("Aynısı yeniden olursa sonraki bakımda tarihiyle yazılır.")
                            QQC2.Button {
                                text: Dil.t("Geri getir")
                                onClicked: win.putBack(false)
                            }
                        }
                    }

                    Repeater {
                        model: win.view === "araclar" && win.v ? win.v.araclar : []
                        Card {
                            id: tool
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: toolRow.implicitHeight + Kirigami.Units.largeSpacing * 1.6
                            color: win.tint(toolOver.hovered ? 0.09 : 0.045)
                            RowLayout {
                                id: toolRow
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.margins: Kirigami.Units.largeSpacing * 1.5
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 0
                                    QQC2.Label {
                                        textFormat: Text.PlainText
                                        text: tool.modelData.ad
                                    }
                                    QQC2.Label {
                                        textFormat: Text.PlainText
                                        Layout.fillWidth: true
                                        text: tool.modelData.aciklama
                                        font: Kirigami.Theme.smallFont
                                        opacity: 0.65
                                        elide: Text.ElideRight
                                    }
                                }
                                AdarevaIcon {
                                    name: "pencere"
                                    color: win.ink
                                    opacity: 0.6
                                    implicitWidth: Kirigami.Units.gridUnit
                                }
                            }
                            HoverHandler {
                                id: toolOver
                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                onTapped: win.open(tool.modelData.komut)
                            }
                        }
                    }

                    Notice {
                        visible: win.view === "geri" && !!win.v && win.v.silinen > 0
                        Layout.bottomMargin: Kirigami.Units.largeSpacing
                        colour: win.tint(0.35)
                        text: win.v && win.v.silinen === 1 ? Dil.t("Bakım sonuçlarından 1 satır silinmiş") : Dil.t("Bakım sonuçlarından %1 satır silinmiş").arg(win.v ? win.v.silinen : 0)
                        more: Dil.t("Bunlar yeniden olmadıkça bakımlarda yazılmaz.")
                        QQC2.Button {
                            text: Dil.t("Geri getir")
                            onClicked: win.putBack(true)
                        }
                    }
                    Told {
                        visible: win.view === "geri" && list.length > 0
                        text: Dil.t("Geri dönecekler")
                        list: (win.v && win.v.geriAl) || []
                        mark: "↶"
                        colour: win.mark
                    }
                    Item {
                        implicitHeight: Kirigami.Units.gridUnit
                    }
                }
            }

            Kirigami.Separator {
                Layout.fillWidth: true
                visible: bar.visible
            }
            RowLayout {
                id: bar
                visible: win.view === "geri" ? !!win.v && win.v.geriAl.length > 0 : win.view === "isler" && stage !== "soruyor"
                Layout.margins: Kirigami.Units.largeSpacing
                Layout.leftMargin: Kirigami.Units.gridUnit * 1.2
                Layout.rightMargin: Kirigami.Units.gridUnit * 1.2
                spacing: Kirigami.Units.smallSpacing
                readonly property string stage: win.v ? win.v.asama : ""
                readonly property string report: win.view === "isler" && win.v && win.v.kosu && win.v.kosu.rapor || ""

                QQC2.Label {
                    textFormat: Text.PlainText
                    visible: win.view === "isler" && win.choosing
                    text: Dil.t("İş bitince:")
                    Layout.rightMargin: Kirigami.Units.smallSpacing
                }
                QQC2.ButtonGroup {
                    id: ends
                }
                Repeater {
                    model: win.view === "isler" && win.choosing ? [{id: "acik", ad: Dil.t("Açık kalsın")}, {id: "yeniden", ad: Dil.t("Gerekirse yeniden başlasın")}, {id: "kapat", ad: Dil.t("Kapansın")}] : []
                    QQC2.Button {
                        required property var modelData
                        QQC2.ButtonGroup.group: ends
                        checkable: true
                        checked: win.end === modelData.id
                        text: modelData.ad
                        onClicked: win.end = modelData.id
                    }
                }
                QQC2.Label {
                    textFormat: Text.PlainText
                    visible: text !== ""
                    Layout.fillWidth: true
                    text: win.view === "geri" ? Dil.t("Eski değerler bakımdan önce saklanmıştı.") : bar.stage === "calisiyor" ? (win.v.duruyor ? Dil.t("Şu anki iş bitince duracak; bilgisayar açık kalacak.") : Dil.t("Pencereyi kapatabilirsin, bakım sürer. Durumu adadaki Bakım sekmesinde görünür.")) : ""
                    opacity: 0.7
                    wrapMode: Text.Wrap
                }
                QQC2.Button {
                    visible: bar.report !== ""
                    text: Dil.t("Raporu aç")
                    onClicked: Qt.openUrlExternally(encodeURI("file://" + bar.report))
                }
                QQC2.Button {
                    visible: bar.report !== ""
                    text: win.copied ? Dil.t("Kopyalandı") : Dil.t("Kopyala")
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 6
                    onClicked: win.copyReport()
                }
                Item {
                    Layout.fillWidth: true
                }
                QQC2.Button {
                    visible: win.view === "geri" || win.choosing
                    enabled: win.view === "geri" ? !win.busy && !!win.v && win.v.geriAl.length > 0 : win.picked.length > 0
                    highlighted: true
                    text: win.view === "geri" ? Dil.t("Geri al") : Dil.t("Başlat")
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 7
                    onClicked: win.start()
                }
                QQC2.Button {
                    visible: win.view === "isler" && (bar.stage === "calisiyor" || bar.stage === "sayiyor")
                    enabled: !!win.v && !win.v.duruyor
                    highlighted: bar.stage === "sayiyor"
                    text: bar.stage === "sayiyor" ? (win.v.duruyor ? Dil.t("Vazgeçiliyor…") : Dil.t("Vazgeç, açık kalsın")) : win.v && win.v.duruyor ? Dil.t("Duruyor…") : Dil.t("Durdur")
                    onClicked: win.tell("durdur")
                }
                QQC2.Button {
                    visible: win.view === "isler" && ["bitti", "yarida", "olmadi"].includes(bar.stage)
                    highlighted: !result.mendable
                    text: Dil.t("Tamam")
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 7
                    onClicked: win.tell("tamam")
                }
            }
        }
    }
}
