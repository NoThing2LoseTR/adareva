import QtQuick

Item {
    id: kurucu

    required property var api
    property bool kuruyor: false
    property string neden: ""
    signal bitti(bool tamam)

    function kur(paketler) {
        basla("/api/paket", {paketler: paketler});
    }
    function izinVer() {
        basla("/api/duvar", {});
    }
    function basla(yol, govde) {
        if (kuruyor) {
            return;
        }
        kuruyor = true;
        neden = "";
        api("POST", yol, govde, (v, status, said) => {
            if (v) {
                bak.start();
            } else {
                son(false, said && said.hata ? said.hata : Dil.t("Adareva servisine ulaşılamadı"));
            }
        });
    }
    function son(tamam, why) {
        kuruyor = false;
        neden = why || "";
        bitti(tamam);
    }
    Timer {
        id: bak
        interval: 1000
        onTriggered: kurucu.api("GET", "/api/paket", null, v => {
            if (v && v.durum === "kuruyor") {
                bak.restart();
            } else {
                kurucu.son(v !== null && v.durum === "tamam", v ? v.neden : Dil.t("Adareva servisine ulaşılamadı"));
            }
        })
    }

    property string acilan: ""
    property int kalan: 0
    function acildi(ne) {
        acilan = ne;
        kalan = 8;
        sonra.restart();
    }
    Timer {
        id: sonra
        interval: 1500
        onTriggered: kurucu.api("GET", "/api/cihazlar", null, v => {
            const usb = v && v.usb ? v.usb.durum : "kapali";
            if (kurucu.acilan === "usb" && usb === "adb-yok") {
                kurucu.kur(["android-tools", "android-udev"]);
            } else if (kurucu.acilan === "wifi" && v && (v.duvar === "kapali" && !v.cihazlar.length || v.duvar === "baska")) {
                kurucu.izinVer();
            } else if ((!v || kurucu.acilan === "usb" && (usb === "kapali" || usb === "bakiliyor")) && --kurucu.kalan > 0) {
                sonra.restart();
            }
        })
    }
}
