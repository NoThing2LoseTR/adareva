import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui

KCM.SimpleKCM {
    id: root

    Helpers {
        id: h
    }

    readonly property var allTabs: [
        {id: "muzik", title: Ui.Dil.t("Müzik")},
        {id: "ara", title: Ui.Dil.t("Ara ve yapay zekâ")},
        {id: "takvim", title: Ui.Dil.t("Takvim")},
        {id: "notlar", title: Ui.Dil.t("Notlar ve yapılacaklar")},
        {id: "ogeler", title: Ui.Dil.t("Pencere öğeleri")},
        {id: "dosyalar", title: Ui.Dil.t("Dosyalar")},
        {id: "uygulamalar", title: Ui.Dil.t("Uygulamalar")},
        {id: "duvar", title: Ui.Dil.t("Duvar kağıtları")},
        {id: "gorev", title: Ui.Dil.t("Görev Yöneticisi")},
        {id: "sure", title: Ui.Dil.t("Ekran süresi")},
        {id: "pano", title: Ui.Dil.t("Pano")},
        {id: "bildirim", title: Ui.Dil.t("Bildirimler")},
        {id: "denetim", title: Ui.Dil.t("Hızlı Denetimler")},
        {id: "sistem", title: Ui.Dil.t("Sistem")},
        {id: "bakim", title: Ui.Dil.t("Bakım")}
    ]
    readonly property var mods: ["Yok", "Meta", "Meta+Shift", "Meta+Alt", "Meta+Ctrl", "Ctrl+Alt", "Ctrl+Shift", "Alt+Shift"]
    readonly property var keys: "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".split("").concat(["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"])

    property var map: ({})
    property var results: ({})
    property string status: ""
    function read() {
        const m = {};
        for (const s of Array.from(h.config.kisayollar || [])) {
            const at = String(s).indexOf("=");
            if (at > 0) {
                m[String(s).slice(0, at)] = String(s).slice(at + 1);
            }
        }
        map = m;
    }
    Component.onCompleted: read()

    function split(keys) {
        if (!keys) {
            return {mod: "Yok", key: "F"};
        }
        const at = keys.lastIndexOf("+");
        return at < 0 ? {mod: "Yok", key: keys} : {mod: keys.slice(0, at), key: keys.slice(at + 1)};
    }
    function set(tab, mod, key) {
        const m = Object.assign({}, map);
        if (mod === "Yok" && !/^F\d+$/.test(key)) {
            delete m[tab];
        } else {
            m[tab] = mod === "Yok" ? key : mod + "+" + key;
        }
        for (const other of Object.keys(m)) {
            if (other !== tab && m[other] === m[tab]) {
                delete m[other];
            }
        }
        map = m;
        applying.restart();
    }
    Timer {
        id: applying
        interval: 600
        onTriggered: root.apply()
    }
    function apply() {
        const list = Object.keys(map).map(tab => tab + "=" + map[tab]);
        h.config.kisayollar = list;
        status = Ui.Dil.t("Kaydediliyor…");
        const wants = Object.keys(map).map(tab => {
            const t = allTabs.find(x => x.id === tab);
            return {sekme: tab, tus: map[tab], ad: t ? t.title : tab};
        });
        h.api("POST", "/api/kisayollar", {liste: wants}, v => {
            if (!v) {
                root.status = Ui.Dil.t("Adareva servisine ulaşılamadı; kısayollar kaydedilemedi.");
                return;
            }
            const r = {};
            for (const x of v.sonuclar || []) {
                r[x.sekme] = x;
            }
            root.results = r;
            const bad = (v.sonuclar || []).filter(x => x.durum !== "tamam");
            root.status = bad.length ? Ui.Dil.t("%1 kısayol kurulamadı (yanlarında yazıyor).").arg(bad.length) : Ui.Dil.t("Kısayollar kaydedildi.");
        });
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: Ui.Dil.t("Bir sekmeye tuş birleşimi verin: basınca kart o sekmede açılır, yeniden basınca kapanır. Meta, klavyedeki Windows tuşudur. Kart, farenin olduğu ekrandaki adada açılır.")
        }

        Repeater {
            model: root.allTabs
            RowLayout {
                id: row
                required property var modelData
                readonly property var keys: root.split(root.map[modelData.id])
                readonly property var result: root.results[modelData.id]
                Layout.fillWidth: true
                QQC2.Label {
                    textFormat: Text.PlainText
                    text: row.modelData.title
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 9
                    font.weight: root.map[row.modelData.id] ? Font.Bold : Font.Normal
                }
                QQC2.ComboBox {
                    id: mod
                    model: root.mods.map(m => m === "Yok" ? Ui.Dil.t("Yok") : m)
                    currentIndex: Math.max(0, root.mods.indexOf(root.map[row.modelData.id] ? row.keys.mod : "Yok"))
                    onActivated: index => root.set(row.modelData.id, root.mods[index], key.choices[key.currentIndex])
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 8
                }
                QQC2.ComboBox {
                    id: key
                    readonly property var choices: root.keys.includes(row.keys.key) ? root.keys : root.keys.concat([row.keys.key])
                    model: choices
                    enabled: mod.currentIndex > 0 || /^F\d+$/.test(choices[currentIndex])
                    currentIndex: Math.max(0, choices.indexOf(row.keys.key))
                    onActivated: index => root.set(row.modelData.id, root.mods[mod.currentIndex], choices[index])
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 5
                }
                QQC2.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    visible: !!row.result && row.result.durum !== "tamam"
                    text: row.result ? (row.result.durum === "kullanımda" ? Ui.Dil.t("Bu tuşlar başka bir kısayolda") : Ui.Dil.t("Kurulamadı: %1").arg(row.result.not || "")) : ""
                    color: Kirigami.Theme.negativeTextColor
                    elide: Text.ElideRight
                }
            }
        }

        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: root.status !== ""
            wrapMode: Text.Wrap
            text: root.status
            opacity: 0.8
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            opacity: 0.65
            text: Ui.Dil.t("Kısayol işlemezse: Sistem Ayarları → Klavye → Kısayollar'da \"Adareva\" girdilerine bakın. Komutla da açılır: adareva-sensors --ada ara")
        }
    }
}
