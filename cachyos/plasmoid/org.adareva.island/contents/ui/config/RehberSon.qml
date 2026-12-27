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

    readonly property string searchKey: {
        const s = Array.from(h.config.kisayollar || []).find(x => String(x).startsWith("ara="));
        return s ? String(s).slice(4) : "";
    }
    function go(page) {
        if (typeof adarevaAyar !== "undefined") {
            adarevaAyar.leaveGuide(page);
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing * 2
        RehberSatir {
            simge: "search"
            ad: root.searchKey ? Ui.Dil.t("Aramak: %1").arg(root.searchKey) : Ui.Dil.t("Aramak")
            aciklama: Ui.Dil.t("Uygulama, dosya, hesap ve web; adanın Ara sekmesi her yerden açılır.")
            QQC2.Button {
                text: Ui.Dil.t("Kısayollar…")
                onClicked: root.go("ConfigKisayol")
            }
        }
        RehberSatir {
            simge: "help-contents"
            ad: Ui.Dil.t("Kullanım rehberi")
            aciklama: Ui.Dil.t("Her parça resimlerle ve oklarla anlatılır; PDF olarak açılır.")
            QQC2.Button {
                text: Ui.Dil.t("Aç")
                onClicked: h.openGuide("kullanim")
            }
        }
        RehberSatir {
            simge: "document-export"
            ad: Ui.Dil.t("Dosya dönüştürmek")
            aciklama: Ui.Dil.t("Dosyayı adanın üstüne sürükleyip bırakın, biçimini seçin.")
        }
        RehberSatir {
            simge: "preferences-desktop-wallpaper"
            ad: Ui.Dil.t("Videodan duvar kağıdı")
            aciklama: Ui.Dil.t("Her ekrana ayrı bir video; kilit ekranında da oynar.")
            QQC2.Button {
                text: Ui.Dil.t("Seç…")
                onClicked: root.go("ConfigDuvar")
            }
        }
        RehberSatir {
            simge: "applications-all"
            ad: Ui.Dil.t("Uygulamalarınız adada")
            aciklama: Ui.Dil.t("Sık açtıklarınızı Uygulamalar sekmesine ekleyin.")
            QQC2.Button {
                text: Ui.Dil.t("Ekle…")
                onClicked: root.go("ConfigUygulama")
            }
        }
        RehberSatir {
            simge: "run-build-configure"
            ad: Ui.Dil.t("Bakım")
            aciklama: Ui.Dil.t("Karttaki İngiliz anahtarı: güncelleme, temizlik ve denetim. Neyin yapılacağını siz seçersiniz.")
        }
        RehberSatir {
            simge: "configure"
            ad: Ui.Dil.t("Sonradan değiştirmek")
            aciklama: Ui.Dil.t("Karttaki dişli ya da adaya sağ tık → Adareva Ayarları.")
        }
    }
}
