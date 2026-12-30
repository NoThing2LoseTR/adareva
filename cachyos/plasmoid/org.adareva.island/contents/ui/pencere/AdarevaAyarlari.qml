import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import ".."
import "../config" as Sayfalar
import "../config/bul.js" as Bul

QQC2.ApplicationWindow {
    id: adarevaAyar

    title: guide ? Dil.t("Adareva'ya hoş geldiniz") : Dil.t("Adareva Ayarları")
    onTitleChanged: Application.name = adarevaAyar.title
    width: Math.min(Kirigami.Units.gridUnit * 54, Screen.desktopAvailableWidth * 0.9)
    height: Math.min(Kirigami.Units.gridUnit * 38, Screen.desktopAvailableHeight * 0.85)
    minimumWidth: Math.min(width, Kirigami.Units.gridUnit * 40)
    minimumHeight: Math.min(height, Kirigami.Units.gridUnit * 20)
    visible: false

    property bool guide: Application.arguments.includes("rehber")
    readonly property var pages: guide ? steps : sections
    readonly property var steps: [
        {ad: Dil.t("Adareva'ya hoş geldiniz"), alt: Dil.t("Dört kısa adım. Buradaki her şey sonradan Adareva Ayarları'ndan değişir."), simge: "preferences-desktop-locale", dosya: "RehberDil"},
        {ad: Dil.t("Parçaları seçin"), alt: Dil.t("İstediklerinizi açın; gerisi ortalıkta görünmez."), simge: "preferences-desktop", dosya: "RehberParcalar", cfg: ["hoverAcar", "ekranSuresiAcik", "sozler"]},
        {ad: Dil.t("Görünüşünü seçin"), alt: Dil.t("Ada hemen değişir."), simge: "preferences-desktop-theme", dosya: "RehberGorunum", cfg: ["adaSekli", "kartBoyutu", "adaTarih", "adaTarihBicimi", "muzikCizgisi"]},
        {ad: Dil.t("Hazır"), alt: Dil.t("Arama tuşu ve ilk denenecek birkaç şey."), simge: "dialog-ok-apply", dosya: "RehberSon"}
    ]
    readonly property var sections: [
        {ad: Dil.t("Ada ve sekmeler"), simge: "preferences-desktop", dosya: "ConfigAda", cfg: ["hoverAcar", "acilmaGecikmesi", "ekranSuresiAcik", "ekranSuresiSakla", "adaTarih", "adaTarihBicimi", "adaSaatBoyutu", "sozler", "adadaSoz", "muzikCizgisi", "sekmeler", "ilkSekme", "adaSekli", "kartBoyutu", "sekmeSimgesi"]},
        {ad: Dil.t("Uygulamalar"), simge: "applications-all", dosya: "ConfigUygulama"},
        {ad: Dil.t("Kısayollar"), simge: "configure-shortcuts", dosya: "ConfigKisayol"},
        {ad: Dil.t("Görev çubuğu"), simge: "panel-fit-width", dosya: "ConfigDock"},
        {ad: Dil.t("Duvar kağıdı"), simge: "preferences-desktop-wallpaper", dosya: "ConfigDuvar"},
        {ad: Dil.t("Telefon paneli"), simge: "smartphone", dosya: "ConfigTelefon"},
        {ad: Dil.t("Yapay zekâ"), simge: "dialog-messages", dosya: "ConfigYapayZeka", cfg: ["yzGizli"]},
        {ad: Dil.t("Ek paketler"), simge: "package-x-generic", dosya: "ConfigPaketler"},
        {ad: Dil.t("Kullanım kılavuzu"), simge: "help-contents", dosya: "ConfigKilavuz"},
        {ad: Dil.t("Yedek ve durum"), simge: "dialog-information", dosya: "ConfigHakkinda"}
    ]
    property int page: -1
    readonly property var current: pages[page] || ({})

    readonly property int port: (config && config.port) || Number(Application.arguments[Application.arguments.length - 1]) || 8642
    property bool reached: true
    Servis {
        id: servis
        port: adarevaAyar.port
    }
    function api(method, path, body, cb) {
        servis.sor(method, path, body, (status, v) => cb(status === 200 ? v : null));
    }

    property var config: null
    property string version: ""
    property var known: ({})
    property var pending: ({})
    function plain(v) {
        return v !== null && typeof v === "object" ? Array.from(v) : v;
    }
    function build(values) {
        const keys = Object.keys(values).filter(k => /^[a-z]\w*$/.test(k));
        const all = Qt.createQmlObject("import QtQml\nQtObject {\n" + keys.map(k => "property var " + k).join("\n") + "\n}", adarevaAyar, "ayarlar");
        for (const k of keys) {
            known[k] = JSON.stringify(values[k]);
            all[k] = values[k];
            all[k + "Changed"].connect(() => adarevaAyar.changed(k));
        }
        config = all;
    }
    function changed(k) {
        const now = JSON.stringify(plain(config[k]));
        if (now === known[k]) {
            return;
        }
        known[k] = now;
        pending[k] = plain(config[k]);
        sending.restart();
    }
    function take(values) {
        for (const k in values) {
            const now = JSON.stringify(values[k]);
            if (config[k] === undefined || now === known[k] || k in pending) {
                continue;
            }
            known[k] = now;
            config[k] = values[k];
            if (view.item && (current.cfg || []).includes(k)) {
                view.item["cfg_" + k] = values[k];
            }
        }
    }
    function send(then) {
        sending.stop();
        const what = pending;
        if (!Object.keys(what).length) {
            if (then) {
                then();
            }
            return;
        }
        pending = {};
        api("POST", "/api/ayar-penceresi/yaz", {ayarlar: what}, v => {
            adarevaAyar.reached = v !== null;
            if (!v) {
                adarevaAyar.pending = Object.assign({}, what, adarevaAyar.pending);
                retry.restart();
            }
            if (then) {
                then();
            }
        });
    }
    Timer {
        id: sending
        interval: 200
        onTriggered: adarevaAyar.send(null)
    }
    Timer {
        id: retry
        interval: 3000
        onTriggered: adarevaAyar.send(null)
    }
    onClosing: close => {
        if (Object.keys(pending).length) {
            close.accepted = false;
            visible = false;
            send(() => Qt.quit());
        }
    }

    function speak(v) {
        if (v.dil === "tr" || v.dil === "en") {
            Dil.kod = v.dil;
        }
    }
    function begin() {
        api("GET", "/api/ayar-penceresi", null, v => {
            if (!v || !v.ayarlar) {
                adarevaAyar.reached = false;
                adarevaAyar.visible = true;
                again.restart();
                return;
            }
            adarevaAyar.reached = true;
            adarevaAyar.speak(v);
            adarevaAyar.version = v.surum || "";
            adarevaAyar.build(v.ayarlar);
            adarevaAyar.openPage(0);
            adarevaAyar.visible = true;
            search.forceActiveFocus();
            adarevaAyar.api("GET", "/api/ayarlar", null, w => adarevaAyar.portable = w !== null && w.pil === true);
            adarevaAyar.listen(v.no);
        });
    }
    Timer {
        id: again
        interval: 2000
        onTriggered: adarevaAyar.begin()
    }
    function listen(no) {
        api("GET", "/api/ayar-penceresi" + (no >= 0 ? "?son=" + no : ""), null, v => {
            if (v) {
                adarevaAyar.speak(v);
                adarevaAyar.take(v.ayarlar || {});
                if (v.one) {
                    adarevaAyar.front();
                }
                adarevaAyar.listen(v.no);
            } else {
                later.no = -1;
                later.restart();
            }
        });
    }
    Timer {
        id: later
        property int no: -1
        interval: 1500
        onTriggered: adarevaAyar.listen(no)
    }
    function front() {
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
        Application.domain = "ayarlar.adareva";
        begin();
    }

    function startGuide() {
        guide = true;
        openPage(0);
    }
    function leaveGuide(file) {
        guide = false;
        openPage(Math.max(0, pages.findIndex(p => p.dosya === file)));
    }
    function openPage(i) {
        const p = pages[i];
        lit.stop();
        const start = {};
        for (const k of p.cfg || []) {
            if (config[k] !== undefined) {
                start["cfg_" + k] = config[k];
            }
        }
        page = i;
        view.setSource(Qt.resolvedUrl("../config/" + p.dosya + ".qml"), start);
    }
    Connections {
        target: Dil
        function onKodChanged() {
            if (adarevaAyar.config) {
                Qt.callLater(() => adarevaAyar.openPage(adarevaAyar.page));
            }
        }
    }
    Connections {
        target: view
        function onLoaded() {
            const item = view.item;
            for (const k of adarevaAyar.current.cfg || []) {
                item["cfg_" + k + "Changed"].connect(() => adarevaAyar.config[k] = adarevaAyar.plain(item["cfg_" + k]));
            }
        }
    }

    property bool portable: false
    readonly property string asked: guide ? "" : search.text.trim()
    readonly property var found: {
        if (asked === "") {
            return [];
        }
        const about = {cokEkran: Application.screens.length > 1, pil: portable};
        return Bul.ayarBul(Dil, sections, asked, about).concat(Bul.kilavuzBul(Dil, asked));
    }
    onAskedChanged: results.currentIndex = 0
    Loader {
        id: helper
        active: adarevaAyar.config !== null
        sourceComponent: Sayfalar.Helpers {}
    }
    function go(what) {
        if (what.tur === "kilavuz") {
            helper.item.openGuideAt(what.no);
            return;
        }
        search.clear();
        openPage(sections.findIndex(p => p.dosya === what.sayfa));
        if (what.yer.length) {
            lit.look(what.yer);
        }
    }
    function rowOf(names) {
        const labelled = c => names.includes(c.Kirigami.FormData.label);
        return first(view.item, c => labelled(c) && !c.Kirigami.FormData.isSection)
            || first(view.item, c => c.height > 0 && (names.includes(c.text) || names.includes(c.ad)))
            || first(view.item, labelled);
    }
    function first(item, right) {
        for (const c of item.children) {
            if (c.visible) {
                const at = right(c) ? c : first(c, right);
                if (at) {
                    return at;
                }
            }
        }
        return null;
    }
    Timer {
        id: lit
        property var names: []
        property int tries: 0
        property Item row: null
        interval: 100
        repeat: true
        function look(what) {
            names = what;
            tries = 0;
            restart();
        }
        onRunningChanged: {
            if (!running) {
                row = null;
            }
        }
        onTriggered: {
            tries++;
            if (!view.item || tries > 26) {
                stop();
                return;
            }
            if (tries <= 15) {
                const found = adarevaAyar.rowOf(names);
                if (found) {
                    adarevaAyar.show(found, row === null);
                    row = found;
                }
            }
        }
    }
    property real scrolledTo: 0
    function show(row, first) {
        const flick = view.item.flickable;
        if (!flick || (!first && Math.abs(flick.contentY - scrolledTo) > 1)) {
            return;
        }
        const y = row.mapToItem(flick.contentItem, 0, 0).y - flick.height / 3;
        const top = flick.originY - flick.topMargin;
        flick.contentY = Math.max(top, Math.min(y, flick.originY + flick.contentHeight + flick.bottomMargin - flick.height));
        scrolledTo = flick.contentY;
    }
    RowLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Kirigami.Theme.colorSet: Kirigami.Theme.View
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor
            Layout.fillHeight: true
            Layout.preferredWidth: Kirigami.Units.gridUnit * 13
            ColumnLayout {
                anchors.fill: parent
                spacing: 0
                Kirigami.SearchField {
                    id: search
                    objectName: "ara"
                    visible: !adarevaAyar.guide
                    enabled: adarevaAyar.config !== null
                    Layout.fillWidth: true
                    Layout.margins: Kirigami.Units.largeSpacing
                    Layout.bottomMargin: Kirigami.Units.smallSpacing
                    placeholderText: Dil.t("Ayarlarda ara")
                    autoAccept: false
                    onAccepted: {
                        if (adarevaAyar.found.length) {
                            adarevaAyar.go(adarevaAyar.found[Math.max(0, results.currentIndex)]);
                        }
                    }
                    Keys.onDownPressed: results.incrementCurrentIndex()
                    Keys.onUpPressed: results.decrementCurrentIndex()
                    Keys.onEscapePressed: clear()
                }
                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    topMargin: Kirigami.Units.smallSpacing
                    clip: true
                    model: adarevaAyar.pages
                    currentIndex: adarevaAyar.page
                    activeFocusOnTab: true
                    keyNavigationEnabled: true
                    delegate: QQC2.ItemDelegate {
                        required property var modelData
                        required property int index
                        width: ListView.view.width
                        icon.name: modelData.simge
                        text: modelData.ad
                        highlighted: adarevaAyar.page === index && adarevaAyar.asked === ""
                        onClicked: {
                            search.clear();
                            if (adarevaAyar.config && adarevaAyar.page !== index) {
                                adarevaAyar.openPage(index);
                            }
                        }
                    }
                }
                QQC2.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    Layout.margins: Kirigami.Units.largeSpacing
                    wrapMode: Text.Wrap
                    font: Kirigami.Theme.smallFont
                    opacity: 0.7
                    text: Dil.t("Değişiklikler hemen uygulanır.")
                }
            }
        }
        Kirigami.Separator {
            Layout.fillHeight: true
        }
        ColumnLayout {
            spacing: 0
            Kirigami.Heading {
                textFormat: Text.PlainText
                Layout.margins: Kirigami.Units.largeSpacing
                Layout.bottomMargin: adarevaAyar.guide ? 0 : Kirigami.Units.largeSpacing
                text: adarevaAyar.asked !== "" ? Dil.t("“%1” için").arg(adarevaAyar.asked) : adarevaAyar.current.ad || ""
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            QQC2.Label {
                visible: adarevaAyar.guide
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                Layout.topMargin: Kirigami.Units.smallSpacing
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                opacity: 0.7
                text: adarevaAyar.current.alt || ""
            }
            Kirigami.Separator {
                Layout.fillWidth: true
            }
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.margins: visible ? Kirigami.Units.largeSpacing : 0
                visible: !adarevaAyar.reached
                type: Kirigami.MessageType.Warning
                text: Dil.t("Adareva servisine ulaşılamıyor; yeniden deneniyor. Durumuna bakmak için: systemctl --user status adareva-sensors")
            }
            Loader {
                id: view
                visible: adarevaAyar.asked === ""
                Layout.fillWidth: true
                Layout.fillHeight: true
                Rectangle {
                    readonly property Item row: lit.row
                    readonly property Item sheet: row && view.item && view.item.flickable ? view.item.flickable.contentItem : null
                    objectName: "isik"
                    z: 5
                    parent: sheet || view
                    visible: row !== null
                    x: Kirigami.Units.smallSpacing
                    width: parent.width - 2 * x
                    y: {
                        lit.tries;
                        return row ? row.mapToItem(parent, 0, 0).y - Kirigami.Units.smallSpacing : 0;
                    }
                    height: row ? Math.max(row.height, Kirigami.Units.gridUnit) + 2 * Kirigami.Units.smallSpacing : 0
                    radius: Kirigami.Units.cornerRadius
                    color: Qt.alpha(Kirigami.Theme.highlightColor, 0.18)
                    border.width: 2
                    border.color: Kirigami.Theme.highlightColor
                    opacity: lit.tries > 19 ? Math.max(0, (26 - lit.tries) / 7) : 1
                    Behavior on opacity {
                        NumberAnimation {
                            duration: 100
                        }
                    }
                }
            }
            QQC2.ScrollView {
                visible: adarevaAyar.asked !== ""
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth
                ListView {
                    id: results
                    objectName: "bulunanlar"
                    clip: true
                    model: adarevaAyar.found
                    topMargin: Kirigami.Units.smallSpacing
                    bottomMargin: Kirigami.Units.smallSpacing
                    highlightMoveDuration: 0
                    delegate: Column {
                        id: one
                        required property var modelData
                        required property int index
                        readonly property bool ofGuide: modelData.tur === "kilavuz"
                        width: ListView.view.width
                        Kirigami.ListSectionHeader {
                            objectName: "kilavuzBasligi"
                            width: parent.width
                            visible: one.ofGuide && (one.index === 0 || adarevaAyar.found[one.index - 1]?.tur !== "kilavuz")
                            text: Dil.t("Kullanım kılavuzunda")
                        }
                        QQC2.ItemDelegate {
                            width: parent.width
                            highlighted: one.ListView.isCurrentItem
                            onClicked: adarevaAyar.go(one.modelData)
                            contentItem: RowLayout {
                                spacing: Kirigami.Units.largeSpacing
                                Kirigami.Icon {
                                    source: one.modelData.simge
                                    Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                                    Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                                }
                                ColumnLayout {
                                    spacing: 0
                                    QQC2.Label {
                                        textFormat: Text.PlainText
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        text: one.modelData.ad
                                    }
                                    QQC2.Label {
                                        textFormat: Text.PlainText
                                        Layout.fillWidth: true
                                        visible: text !== ""
                                        elide: Text.ElideRight
                                        opacity: 0.7
                                        font: Kirigami.Theme.smallFont
                                        text: one.ofGuide ? Dil.t("%1. sayfa").arg(one.modelData.no) : one.modelData.alt
                                    }
                                }
                            }
                        }
                    }
                    Kirigami.PlaceholderMessage {
                        anchors.centerIn: parent
                        width: parent.width - Kirigami.Units.gridUnit * 4
                        visible: adarevaAyar.asked !== "" && results.count === 0
                        icon.name: "edit-none"
                        text: Dil.t("Bir şey bulunamadı")
                        explanation: Dil.t("Başka bir sözcük deneyin. Kullanım kılavuzu her şeyin nasıl yapıldığını gösterir.")
                        helpfulAction: Kirigami.Action {
                            icon.name: "help-contents"
                            text: Dil.t("Kullanım kılavuzu")
                            onTriggered: helper.item.openGuide()
                        }
                    }
                }
            }
            Kirigami.Separator {
                visible: adarevaAyar.guide
                Layout.fillWidth: true
            }
            RowLayout {
                visible: adarevaAyar.guide
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing * 2
                Repeater {
                    model: adarevaAyar.steps.length
                    Rectangle {
                        required property int index
                        width: 7
                        height: 7
                        radius: 3.5
                        color: index === adarevaAyar.page ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, index < adarevaAyar.page ? 0.45 : 0.2)
                    }
                }
                QQC2.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.smallSpacing
                    opacity: 0.7
                    text: (adarevaAyar.page + 1) + " / " + adarevaAyar.steps.length
                }
                QQC2.Button {
                    visible: adarevaAyar.page > 0
                    text: Dil.t("Geri")
                    onClicked: adarevaAyar.openPage(adarevaAyar.page - 1)
                }
                QQC2.Button {
                    readonly property bool last: adarevaAyar.page === adarevaAyar.steps.length - 1
                    enabled: adarevaAyar.config !== null
                    highlighted: true
                    text: last ? Dil.t("Bitir") : Dil.t("İleri")
                    onClicked: last ? adarevaAyar.close() : adarevaAyar.openPage(adarevaAyar.page + 1)
                }
            }
        }
    }
}
