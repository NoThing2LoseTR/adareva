import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui
import "../tarih.js" as Tarih

KCM.SimpleKCM {
    id: root

    Helpers {
        id: h
    }

    property alias cfg_hoverAcar: hover.checked
    property alias cfg_acilmaGecikmesi: delay.value
    property alias cfg_ekranSuresiAcik: screenTime.checked
    property int cfg_ekranSuresiSakla: 14
    property bool cfg_adaTarih: true
    property string cfg_adaTarihBicimi: "tarih"
    property alias cfg_adaSaatBoyutu: clockSize.value
    property alias cfg_sozler: lyrics.checked
    property alias cfg_adadaSoz: islandLyrics.checked
    property string cfg_muzikCizgisi: "cubuk"
    readonly property var dates: [{id: "yok", ad: Ui.Dil.t("Yalnız saat")}].concat(Tarih.bicimler.map(b => ({id: b.id, ad: Tarih.yaz(new Date(), b.id, Ui.Dil.yerel)})))
    property var cfg_sekmeler: []
    property string cfg_ilkSekme: "otomatik"
    property string cfg_adaSekli: "asili"
    property alias cfg_kartBoyutu: cardSize.value
    property int cfg_sekmeSimgesi: 22
    readonly property var iconSizes: [{text: Ui.Dil.t("Küçük"), px: 16}, {text: Ui.Dil.t("Orta"), px: 22}, {text: Ui.Dil.t("Büyük"), px: 32}, {text: Ui.Dil.t("Çok büyük"), px: 40}]

    readonly property var allTabs: [
        {id: "muzik", title: Ui.Dil.t("Müzik"), icon: "view-media-track"},
        {id: "ara", title: Ui.Dil.t("Ara ve yapay zekâ"), icon: "search"},
        {id: "takvim", title: Ui.Dil.t("Takvim"), icon: "view-calendar"},
        {id: "notlar", title: Ui.Dil.t("Notlar ve yapılacaklar"), icon: "view-pim-notes"},
        {id: "ogeler", title: Ui.Dil.t("Pencere öğeleri"), icon: "weather-few-clouds"},
        {id: "dosyalar", title: Ui.Dil.t("Dosyalar (ekran görüntüsü, dönüştür, raf)"), icon: "folder"},
        {id: "uygulamalar", title: Ui.Dil.t("Uygulamalar"), icon: "applications-all"},
        {id: "duvar", title: Ui.Dil.t("Duvar kağıtları"), icon: "preferences-desktop-wallpaper"},
        {id: "gorev", title: Ui.Dil.t("Görev Yöneticisi"), icon: "view-process-all"},
        {id: "sure", title: Ui.Dil.t("Ekran süresi"), icon: "chronometer"},
        {id: "pano", title: Ui.Dil.t("Pano"), icon: "klipper"},
        {id: "bildirim", title: Ui.Dil.t("Bildirimler"), icon: "notifications"},
        {id: "denetim", title: Ui.Dil.t("Hızlı Denetimler"), icon: "games-config-options"},
        {id: "sistem", title: Ui.Dil.t("Sistem"), icon: "cpu"},
        {id: "bakim", title: Ui.Dil.t("Bakım"), icon: "run-build-configure"}
    ]
    property var order: []
    function rebuild() {
        const shown = Array.from(cfg_sekmeler || []);
        order = shown.filter(id => allTabs.some(t => t.id === id)).concat(allTabs.map(t => t.id).filter(id => !shown.includes(id)));
    }
    Component.onCompleted: {
        rebuild();
        askService();
    }
    function setShown(id, on) {
        const shown = Array.from(cfg_sekmeler || []);
        const next = order.filter(x => x === id ? on : shown.includes(x));
        cfg_sekmeler = next.length ? next : shown.slice();
    }
    function move(id, by) {
        const i = order.indexOf(id);
        const j = i + by;
        if (j < 0 || j >= order.length) {
            return;
        }
        const o = order.slice();
        o.splice(i, 1);
        o.splice(j, 0, id);
        order = o;
        const shown = Array.from(cfg_sekmeler || []);
        cfg_sekmeler = order.filter(x => shown.includes(x));
    }

    readonly property var languages: ["otomatik", "tr", "en"]
    property bool portable: false
    function askService() {
        h.api("GET", "/api/ayarlar", null, v => {
            if (v) {
                language.currentIndex = Math.max(0, root.languages.indexOf(v.dil));
                language.enabled = true;
                past.currentIndex = past.model.findIndex(m => m.id === v.gecmis);
                past.enabled = past.currentIndex >= 0;
                root.portable = v.pil === true;
                asks.checked = v.pil_sor !== false;
            }
        });
    }

    Kirigami.FormLayout {
        QQC2.ComboBox {
            id: language
            Kirigami.FormData.label: Ui.Dil.t("Dil:")
            enabled: false
            model: [Ui.Dil.t("Sistemin dili"), "Türkçe", "English"]
            onActivated: index => h.api("POST", "/api/ayarlar", {dil: root.languages[index]}, v => {
                if (!v) {
                    root.askService();
                }
            })
        }
        QQC2.ComboBox {
            Kirigami.FormData.label: Ui.Dil.t("Ada şekli:")
            model: [Ui.Dil.t("Üst kenara yapışık damla"), Ui.Dil.t("Yüzen hap")]
            currentIndex: root.cfg_adaSekli === "yuzen" ? 1 : 0
            onActivated: index => root.cfg_adaSekli = index === 1 ? "yuzen" : "asili"
        }
        QQC2.ComboBox {
            Kirigami.FormData.label: Ui.Dil.t("Saatin yanında:")
            model: root.dates.map(d => d.ad)
            currentIndex: root.cfg_adaTarih ? Math.max(1, root.dates.findIndex(d => d.id === root.cfg_adaTarihBicimi)) : 0
            onActivated: index => {
                root.cfg_adaTarih = index > 0;
                if (index > 0) {
                    root.cfg_adaTarihBicimi = root.dates[index].id;
                }
            }
        }
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Saatin boyu:")
            QQC2.Slider {
                id: clockSize
                from: 100
                to: 150
                stepSize: 5
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            }
            QQC2.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.yuzde(Math.round(clockSize.value))
            }
        }
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Kart boyutu:")
            QQC2.Slider {
                id: cardSize
                from: 70
                to: 180
                stepSize: 5
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            }
            QQC2.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.yuzde(Math.round(cardSize.value))
            }
        }
        QQC2.ComboBox {
            Kirigami.FormData.label: Ui.Dil.t("Sekme düğmeleri:")
            model: root.iconSizes.map(s => Ui.Dil.t("%1 (%2 piksel)").arg(s.text).arg(s.px))
            currentIndex: Math.max(0, root.iconSizes.findIndex(s => s.px === root.cfg_sekmeSimgesi))
            onActivated: index => root.cfg_sekmeSimgesi = root.iconSizes[index].px
        }

        QQC2.CheckBox {
            id: hover
            Kirigami.FormData.label: Ui.Dil.t("Açılma:")
            text: Ui.Dil.t("Fare adanın üstüne gelince kart açılsın")
        }
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Bekleme:")
            enabled: hover.checked
            QQC2.SpinBox {
                id: delay
                from: 0
                to: 2000
                stepSize: 50
            }
            QQC2.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.t("milisaniye")
            }
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Tıklayınca kart açık kalır; orta tık müziği durdurur. Bir yere yazı yazarken kart kapanmaz.")
        }
        QQC2.ComboBox {
            Kirigami.FormData.label: Ui.Dil.t("İlk sekme:")
            model: [{text: Ui.Dil.t("Kendiliğinden (müzik çalıyorsa müzik, bildirim varsa bildirimler, yoksa son kullanılan)"), id: "otomatik"}].concat(root.allTabs.map(t => ({text: t.title, id: t.id})))
            textRole: "text"
            currentIndex: Math.max(0, model.findIndex(m => m.id === root.cfg_ilkSekme))
            onActivated: index => root.cfg_ilkSekme = model[index].id
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
        }
        QQC2.CheckBox {
            id: screenTime
            Kirigami.FormData.label: Ui.Dil.t("Ekran süresi:")
            text: Ui.Dil.t("Hangi uygulamanın ne kadar açık kaldığı sayılsın")
        }
        QQC2.ComboBox {
            Kirigami.FormData.label: Ui.Dil.t("Ne kadar saklansın:")
            enabled: screenTime.checked
            model: [{text: Ui.Dil.t("2 hafta"), gun: 14}, {text: Ui.Dil.t("3 ay"), gun: 92}, {text: Ui.Dil.t("1 yıl"), gun: 366}, {text: Ui.Dil.t("2 yıl"), gun: 731}]
            textRole: "text"
            currentIndex: Math.max(0, model.findIndex(m => m.gun === root.cfg_ekranSuresiSakla))
            onActivated: index => root.cfg_ekranSuresiSakla = model[index].gun
        }
        ColumnLayout {
            Kirigami.FormData.label: Ui.Dil.t("Bilgisayarı neyin yorduğunu sakla:")
            Kirigami.FormData.buddyFor: past
            spacing: Kirigami.Units.smallSpacing
            QQC2.ComboBox {
                id: past
                enabled: false
                model: [{text: Ui.Dil.t("Kapalı"), id: "off"}, {text: Ui.Dil.t("1 hafta"), id: "1 week"}, {text: Ui.Dil.t("3 ay"), id: "3 months"}, {text: Ui.Dil.t("1 yıl"), id: "1 year"}, {text: Ui.Dil.t("2 yıl"), id: "2 years"}, {text: Ui.Dil.t("Süresiz"), id: "forever"}]
                textRole: "text"
                onActivated: index => h.api("POST", "/api/ayarlar", {gecmis: model[index].id}, v => {
                    if (!v) {
                        root.askService();
                    }
                })
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 24
                text: Ui.Dil.t("Görev Yöneticisi'nin Geçmiş penceresi için; bu bilgisayardan çıkmaz. Kapalı: yenisi kaydedilmez, eskisi silinmez.")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font: Kirigami.Theme.smallFont
                opacity: 0.7
            }
        }

        QQC2.CheckBox {
            id: asks
            visible: root.portable
            Kirigami.FormData.label: Ui.Dil.t("Pilde Ekonomi modu:")
            text: Ui.Dil.t("Dizüstü fişten çıkınca sorulsun")
            onToggled: h.api("POST", "/api/ayarlar", {pil_sor: checked}, v => {
                if (!v) {
                    root.askService();
                }
            })
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Şarkı sözleri")
        }
        QQC2.CheckBox {
            id: lyrics
            Kirigami.FormData.label: Ui.Dil.t("Müzik sekmesinde:")
            text: Ui.Dil.t("Çalan şarkının sözleri aksın")
        }
        QQC2.CheckBox {
            id: islandLyrics
            Kirigami.FormData.label: Ui.Dil.t("Adada:")
            enabled: lyrics.checked
            text: Ui.Dil.t("Şarkının adı yerine o an söylenen satır")
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Sözler lrclib.net'ten gelir: çalan şarkının adı, sanatçısı ve süresi oraya sorulur. Orada olmayan şarkılarda söz görünmez.")
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Şarkının altındaki çizgi")
        }
        CizgiSecimi {
            secili: root.cfg_muzikCizgisi
            onSecildi: id => root.cfg_muzikCizgisi = id
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.maximumWidth: Kirigami.Units.gridUnit * 28
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Bilgisayarda çalan sese göre oynar. Adareva yalnız Müzik sekmesi açıkken dinler, hiçbir şey saklamaz.")
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Sekmeler")
        }
        ColumnLayout {
            Kirigami.FormData.label: Ui.Dil.t("Gösterilenler ve sırası:")
            spacing: 0
            Repeater {
                model: root.order
                RowLayout {
                    id: row
                    required property string modelData
                    required property int index
                    readonly property var tab: root.allTabs.find(t => t.id === modelData)
                    QQC2.CheckBox {
                        checked: (root.cfg_sekmeler || []).includes(row.modelData)
                        onToggled: root.setShown(row.modelData, checked)
                    }
                    Ui.AdarevaIcon {
                        name: row.modelData
                        Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                        Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                    }
                    QQC2.Label {
                        textFormat: Text.PlainText
                        text: row.tab ? row.tab.title : row.modelData
                        elide: Text.ElideRight
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 15
                    }
                    QQC2.ToolButton {
                        icon.name: "go-up"
                        enabled: row.index > 0
                        onClicked: root.move(row.modelData, -1)
                    }
                    QQC2.ToolButton {
                        icon.name: "go-down"
                        enabled: row.index < root.order.length - 1
                        onClicked: root.move(row.modelData, 1)
                    }
                }
            }
        }
    }
}
