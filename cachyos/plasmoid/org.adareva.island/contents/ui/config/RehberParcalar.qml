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

    property alias cfg_hoverAcar: hover.checked
    property alias cfg_ekranSuresiAcik: screenTime.checked
    property alias cfg_sozler: lyrics.checked
    readonly property var docks: [
        {id: "hep", ad: Ui.Dil.t("Hep görünsün")},
        {id: "cekil", ad: Ui.Dil.t("Bir pencere gelince çekilsin")},
        {id: "gizle", ad: Ui.Dil.t("Kendiliğinden gizlensin")}
    ]
    property bool releases: false

    Component.onCompleted: {
        h.api("GET", "/api/ayarlar", null, v => {
            if (root && v) {
                phone.checked = v.usb;
                phone.enabled = true;
            }
        });
        h.api("GET", "/api/guncelleme", null, v => {
            if (root && v) {
                root.releases = v.var;
                news.checked = v.kendisi;
            }
        });
    }

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing * 2
        RehberSatir {
            simge: "input-mouse"
            ad: Ui.Dil.t("Üstüne gelince açılsın")
            aciklama: Ui.Dil.t("Kapalıyken ada yalnız tıklayınca açılır.")
            QQC2.Switch {
                id: hover
            }
        }
        RehberSatir {
            simge: "panel-fit-width"
            ad: Ui.Dil.t("Görev çubuğu")
            aciklama: Ui.Dil.t("Ekranın altındaki çubuk")
            QQC2.ComboBox {
                model: root.docks.map(d => d.ad)
                currentIndex: Math.max(0, root.docks.findIndex(d => d.id === h.config.dockGorunum))
                onActivated: index => h.applyPanels({dockYukseklik: h.config.dockYukseklik, dockGorunum: root.docks[index].id, dockTepsi: h.config.dockTepsi, yanDock: h.config.yanDock}, null)
            }
        }
        RehberSatir {
            simge: "smartphone"
            ad: Ui.Dil.t("Telefon sensör ekranı olsun")
            aciklama: kurucu.neden !== "" ? kurucu.neden : kurucu.kuruyor ? Ui.Dil.t("Kuruluyor… Sorulursa parolanızı girin.") : Ui.Dil.t("USB'ye takılı, hata ayıklaması açık bir Android telefon bilgisayarın sıcaklıklarını ve yükünü gösterir.")
            QQC2.Switch {
                id: phone
                enabled: false
                onToggled: {
                    h.api("POST", "/api/ayarlar", {usb: checked}, null);
                    if (checked) {
                        kurucu.acildi("usb");
                    }
                }
            }
            Ui.PaketKurucu {
                id: kurucu
                visible: false
                api: h.api
            }
        }
        RehberSatir {
            simge: "view-media-lyrics"
            ad: Ui.Dil.t("Şarkı sözleri")
            aciklama: Ui.Dil.t("Müzik sekmesinde akar. Sözler lrclib.net'ten gelir: çalan şarkının adı, sanatçısı ve süresi oraya sorulur.")
            QQC2.Switch {
                id: lyrics
            }
        }
        RehberSatir {
            simge: "chronometer"
            ad: Ui.Dil.t("Ekran süresi")
            aciklama: Ui.Dil.t("Hangi uygulamanın ne kadar açık kaldığı sayılır; bilgisayardan dışarı çıkmaz.")
            QQC2.Switch {
                id: screenTime
            }
        }
        RehberSatir {
            visible: root.releases
            simge: "system-software-update"
            ad: Ui.Dil.t("Yeni sürüm çıkınca haber versin")
            aciklama: Ui.Dil.t("Günde bir kez bakar; kurmadan önce size sorar.")
            QQC2.Switch {
                id: news
                onToggled: h.api("POST", "/api/guncelleme/ayar", {kendisi: checked}, null)
            }
        }
    }
}
