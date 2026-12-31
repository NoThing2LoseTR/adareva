import QtCore
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import "../ayarlar.js" as Ayarlar
import "../tarih.js" as Tarih
import ".." as Ui

KCM.SimpleKCM {
    id: root

    Helpers {
        id: h
    }

    property string server: Ui.Dil.t("Bakılıyor…")
    Component.onCompleted: {
        lookAtUpdate();
        askServer();
        askSystem();
        h.api("GET", "/api/surum-notlari", null, v => {
            if (root && v) {
                root.notes = v.surumler;
            }
        });
    }
    property var notes: []
    property int openNote: 0
    function askServer() {
        h.api("GET", "/api/oturum", null, v => root.server = v ? Ui.Dil.t("Çalışıyor (adareva-sensors %1)").arg(v.surum) : Ui.Dil.t("Çalışmıyor: systemctl --user status adareva-sensors"));
    }

    property var usage: ({})
    function takes(name, u) {
        if (!u) {
            return "";
        }
        const part = v => Ui.Dil.yuzde(Number(v).toLocaleString(Ui.Dil.yerel, "f", 1));
        const all = part(u.ortalama);
        const work = u.simdi === null || u.simdi === undefined ? Ui.Dil.t("işlemci ortalama %1").arg(all) : Ui.Dil.t("işlemci şu an %1, ortalama %2").replace(/%[12]/g, m => m === "%1" ? part(u.simdi) : all);
        return name + ": " + u.bellek + " MB, " + work;
    }
    Timer {
        interval: 3000
        repeat: true
        running: root.visible
        triggeredOnStart: true
        onTriggered: h.api("GET", "/api/kullanim", null, v => {
            if (root && v) {
                root.usage = v;
            }
        })
    }

    property var update: ({"var": false})
    function lookAtUpdate() {
        h.api("GET", "/api/guncelleme", null, v => {
            if (v) {
                root.update = v;
                autoUpdate.checked = v.kendisi;
            }
        });
    }
    function askUpdate(what, path) {
        h.api("POST", "/api/guncelleme", {"is": what, "yol": path}, () => root.lookAtUpdate());
    }
    function keepUpdate(change) {
        h.api("POST", "/api/guncelleme/ayar", change, () => root.askUpdate("bak"));
    }
    readonly property bool updating: ["bakiliyor", "aciliyor", "iniyor", "kuruluyor"].includes(update.durum)
    readonly property string updateText: {
        const u = update;
        switch (u.durum) {
        case "bakiliyor":
            return Ui.Dil.t("Bakılıyor…");
        case "guncel":
            return Ui.Dil.t("En yeni sürüm kurulu.");
        case "hazir":
            return u.yeni ? (u.yeni.calismadi ? Ui.Dil.t("Adareva %1 bu bilgisayarda çalışmamıştı; önceki sürüm geri konmuştu.") : Ui.Dil.t("Adareva %1 hazır.")).arg(u.yeni.surum) : "";
        case "aciliyor":
            return Ui.Dil.t("Dosyaya bakılıyor…");
        case "iniyor":
            return Ui.Dil.t("İndiriliyor… %%1").arg(Math.round((u.pay || 0) * 100));
        case "kuruluyor":
            return Ui.Dil.t("Kuruluyor… KDE yönetici şifrenizi soracak, sonra ada kendini yenileyecek.");
        case "olmadi":
            return u.neden || Ui.Dil.t("Güncellenemedi.");
        }
        return "";
    }
    Timer {
        interval: 1000
        repeat: true
        running: root.updating
        onTriggered: root.lookAtUpdate()
    }

    property var os: ({})
    property string card: ""
    function askSystem() {
        h.run(". /etc/os-release 2>/dev/null; printf '%s\\n' \"${ID:-}\" \"${PRETTY_NAME:-Linux}\" \"$(uname -r)\" \"$(plasmashell --version 2>/dev/null | grep -oE '[0-9][0-9.]*' | head -n 1)\" \"${XDG_SESSION_TYPE:-}\"", (code, out) => {
            const l = String(out).split("\n").map(x => x.trim());
            root.os = {id: l[0] || "", ad: l[1] || "", cekirdek: l[2] || "", plasma: l[3] || "", oturum: l[4] || ""};
        });
        h.api("GET", "/api/ayarlar", null, v => root.card = (v && v.bulunan && v.bulunan.gpu) || "");
    }
    readonly property var details: [
        [Ui.Dil.t("Sürüm"), "Adareva " + h.version],
        [Ui.Dil.t("Sistem"), os.ad ? os.ad + " (" + os.cekirdek + ")" : ""],
        ["KDE Plasma", [os.plasma, os.oturum].filter(x => x).join(" · ")],
        [Ui.Dil.t("Dil"), Ui.Dil.en ? "English" : "Türkçe"],
        [Ui.Dil.t("Ekranlar"), Array.from(Qt.application.screens).map(e => Math.round(e.width * e.devicePixelRatio) + " × " + Math.round(e.height * e.devicePixelRatio) + " (" + Math.round(e.devicePixelRatio * 100) + "%)").join(", ")],
        [Ui.Dil.t("Ekran kartı"), card]
    ].filter(x => x[1])
    readonly property string facts: details.map(x => x[0] + ": " + x[1]).join("\n")
    property bool filling: false
    function report() {
        filling = true;
        const system = os.id === "cachyos" ? "CachyOS" : "Other Linux with KDE Plasma 6 · KDE Plasma 6'lı başka bir Linux";
        h.api("POST", "/api/ariza", {sistem: system, ayrintilar: facts}, v => {
            root.filling = false;
            Qt.openUrlExternally(v && v.adres ? v.adres : update.sayfa + "/issues/new?template=sorun.yml");
        });
    }
    function showRecords(inFolder) {
        h.api("POST", "/api/ariza/yaz", {ayrintilar: facts}, v => {
            if (v && v.yol && inFolder) {
                h.showInFolder(v.yol);
            } else if (v && v.yol) {
                Qt.openUrlExternally(h.fileUrl(v.yol));
            }
        });
    }

    property string backupNote: ""
    property bool backupBad: false
    property var waiting: null
    function say(text, bad) {
        backupNote = text;
        backupBad = bad === true;
    }
    function pathOf(url) {
        return decodeURIComponent(url.toString().replace(/^file:\/\//, ""));
    }
    function questionOf(iso) {
        const d = new Date(iso);
        return isNaN(d.getTime()) ? Ui.Dil.t("Bu yedek geri yüklensin mi? Şimdiki ayarlarınızın, notlarınızın, yapılacaklarınızın ve rafınızın yerine geçer.")
            : Ui.Dil.t("%1 tarihli yedek geri yüklensin mi? Şimdiki ayarlarınızın, notlarınızın, yapılacaklarınızın ve rafınızın yerine geçer.").arg(d.toLocaleString(Ui.Dil.yerel, "d MMMM yyyy HH:mm"));
    }
    function saveBackup(path) {
        waiting = null;
        h.api("POST", "/api/yedek", {yol: path, ayarlar: Ayarlar.topla(h.config)}, (v, status, why) => {
            if (v) {
                say(Ui.Dil.t("Kaydedildi: %1. Dosyaya sahip olan herkes içindeki notları okuyabilir.").arg(v.yol));
            } else {
                say(why && why.hata ? Ui.Dil.t("Kaydedilmedi. %1").arg(why.hata) : Ui.Dil.t("Kaydedilmedi: Adareva servisine ulaşılamadı."), true);
            }
        });
    }
    function lookAt(path) {
        waiting = null;
        h.api("POST", "/api/yedek/bak", {yol: path}, (v, status, why) => {
            if (v) {
                say("");
                waiting = {yol: path, tarih: v.tarih};
            } else {
                say(why && why.hata ? why.hata : Ui.Dil.t("Adareva servisine ulaşılamadı."), true);
            }
        });
    }
    function restore() {
        const path = waiting.yol;
        waiting = null;
        h.api("POST", "/api/yedek/yukle", {yol: path, ayarlar: Ayarlar.topla(h.config)}, (v, status, why) => {
            if (!v) {
                say(why && why.hata ? why.hata : Ui.Dil.t("Yedek geri yüklenemedi: Adareva servisine ulaşılamadı. Hiçbir şey değişmedi."), true);
                return;
            }
            for (const k of Ayarlar.ortak) {
                if (k !== "port" && v.ayarlar && v.ayarlar[k] !== undefined && v.ayarlar[k] !== null) {
                    h.config[k] = v.ayarlar[k];
                }
            }
            h.api("POST", "/api/kisayollar", {liste: Ayarlar.kisayolIstekleri(h.config.kisayollar)}, null);
            say(Ui.Dil.t("Yedek geri yüklendi. Önceki hâl şurada duruyor: %1").arg(v.onceki));
        });
    }
    readonly property url documents: StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
    FileDialog {
        id: saver
        currentFolder: root.documents
        title: Ui.Dil.t("Adareva yedeğini kaydet")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "adareva"
        nameFilters: [Ui.Dil.t("Adareva yedeği") + " (*.adareva)"]
        onAccepted: root.saveBackup(root.pathOf(selectedFile))
    }
    FileDialog {
        id: opener
        currentFolder: root.documents
        title: Ui.Dil.t("Adareva yedeğini seç")
        nameFilters: [Ui.Dil.t("Adareva yedeği") + " (*.adareva)", Ui.Dil.t("Bütün dosyalar") + " (*)"]
        onAccepted: root.lookAt(root.pathOf(selectedFile))
    }
    FileDialog {
        id: packer
        currentFolder: StandardPaths.writableLocation(StandardPaths.DownloadLocation)
        title: Ui.Dil.t("Yeni sürümün dosyasını seç")
        nameFilters: [Ui.Dil.t("Adareva paketi") + " (*.tar.gz *.tgz)", Ui.Dil.t("Bütün dosyalar") + " (*)"]
        onAccepted: root.askUpdate("dosya", root.pathOf(selectedFile))
    }

    Kirigami.FormLayout {
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Yedek:")
            QQC2.Button {
                icon.name: "document-save"
                text: Ui.Dil.t("Dışa aktar…")
                onClicked: {
                    saver.selectedFile = root.documents + "/" + Ui.Dil.t("Adareva yedeği") + " " + Tarih.yaz(new Date(), "iso", Ui.Dil.yerel) + ".adareva";
                    saver.open();
                }
            }
            QQC2.Button {
                icon.name: "document-open"
                text: Ui.Dil.t("Geri yükle…")
                onClicked: opener.open()
            }
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Ayarlar, notlar, yapılacaklar, raf, ekran süresi, hava durumunun yeri ve kendi eklediğiniz siteler tek dosyada. Videolar ve panellerin düzeni yedeğe girmez.")
        }
        ColumnLayout {
            visible: root.waiting !== null
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            QQC2.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 24
                wrapMode: Text.Wrap
                text: root.waiting ? root.questionOf(root.waiting.tarih) : ""
            }
            RowLayout {
                QQC2.Button {
                    icon.name: "dialog-ok"
                    text: Ui.Dil.t("Geri yükle")
                    onClicked: root.restore()
                }
                QQC2.Button {
                    icon.name: "dialog-cancel"
                    text: Ui.Dil.t("Vazgeç")
                    onClicked: root.waiting = null
                }
            }
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            visible: root.backupNote !== ""
            type: root.backupBad ? Kirigami.MessageType.Warning : Kirigami.MessageType.Positive
            text: root.backupNote
        }

        Item {
            visible: root.update["var"] === true
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Güncelleme")
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.update["var"] === true
            Kirigami.FormData.label: Ui.Dil.t("Kurulu sürüm:")
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            text: (root.update.surum || h.version) + (root.updateText !== "" ? " · " + root.updateText : "")
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.update["var"] === true && !!root.update.yeni && root.update.yeni.notlar.length > 0
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.8
            text: root.update.yeni ? root.update.yeni.notlar.map(n => "• " + n).join("\n") : ""
        }
        RowLayout {
            visible: root.update["var"] === true
            QQC2.Button {
                visible: !!root.update.yeni && ["hazir", "olmadi"].includes(root.update.durum)
                icon.name: "system-software-update"
                text: Ui.Dil.t("Güncelle")
                onClicked: root.askUpdate("kur")
            }
            QQC2.Button {
                enabled: !root.updating
                icon.name: "view-refresh"
                text: Ui.Dil.t("Şimdi bak")
                onClicked: root.askUpdate("bak")
            }
            QQC2.Button {
                enabled: !root.updating
                icon.name: "document-open"
                text: Ui.Dil.t("Dosyadan kur…")
                onClicked: packer.open()
            }
            QQC2.Button {
                icon.name: "internet-web-browser"
                text: Ui.Dil.t("Proje sayfası")
                onClicked: Qt.openUrlExternally(root.update.oku || root.update.sayfa)
            }
        }
        QQC2.CheckBox {
            id: autoUpdate
            visible: root.update["var"] === true
            text: Ui.Dil.t("Günde bir kez yeni sürüme bak, varsa haber ver (kendiliğinden kurmaz)")
            onToggled: root.keepUpdate({"kendisi": checked})
        }

        Item {
            visible: root.notes.length > 0
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Güncelleme notları")
        }
        ColumnLayout {
            objectName: "notlar"
            visible: root.notes.length > 0
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            spacing: 0
            Repeater {
                model: root.notes
                ColumnLayout {
                    id: note
                    required property int index
                    required property var modelData
                    readonly property bool open: root.openNote === index
                    Layout.fillWidth: true
                    spacing: 0
                    QQC2.ToolButton {
                        icon.name: note.open ? "arrow-down" : "arrow-right"
                        text: Ui.Dil.t("Adareva %1").arg(note.modelData.surum)
                        font.weight: Font.DemiBold
                        Accessible.name: text
                        onClicked: root.openNote = note.open ? -1 : note.index
                    }
                    Ui.SurumNotu {
                        visible: note.open
                        Layout.fillWidth: true
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 24
                        Layout.leftMargin: Kirigami.Units.largeSpacing
                        Layout.bottomMargin: Kirigami.Units.largeSpacing
                        news: note.modelData
                    }
                }
            }
        }

        Item {
            visible: root.update["var"] === true
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Sorun bildir")
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.update["var"] === true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            text: Ui.Dil.t("Bir şey çalışmıyor mu? Projenin sayfasındaki form, aşağıdakiler ve Adareva'nın son kayıtlarıyla dolu açılır; siz yalnız ne olduğunu yazıp gönderirsiniz. Adınız, bilgisayarın adı, ağ adresleri ve dosyalarınızın adları kayıtlardan çıkarılır. Siz göndermeden hiçbir şey gönderilmez.")
        }
        QQC2.Label {
            visible: root.update["var"] === true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: root.facts
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.update["var"] === true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("GitHub giriş yapmanızı ister; hesap açmak ücretsizdir. Özel bir şey yazmayın: herkes okuyabilir.")
        }
        RowLayout {
            visible: root.update["var"] === true
            QQC2.Button {
                icon.name: "tools-report-bug"
                enabled: !root.filling
                text: root.filling ? Ui.Dil.t("Hazırlanıyor…") : Ui.Dil.t("Bildirimi yaz")
                onClicked: root.report()
            }
            QQC2.Button {
                icon.name: "internet-web-browser"
                text: Ui.Dil.t("Başkaları ne bildirmiş")
                onClicked: Qt.openUrlExternally(root.update.sayfa + "/issues")
            }
        }
        RowLayout {
            visible: root.update["var"] === true
            QQC2.Button {
                icon.name: "document-preview"
                text: Ui.Dil.t("Kayıtları gör")
                onClicked: root.showRecords(false)
            }
            QQC2.Button {
                icon.name: "document-open-folder"
                text: Ui.Dil.t("Dosyanın yerini aç")
                onClicked: root.showRecords(true)
            }
        }
        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Durum")
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Kirigami.FormData.label: Ui.Dil.t("Adareva") + ":"
            text: Ui.Dil.t("Sürüm %1").arg(h.version)
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Kirigami.FormData.label: Ui.Dil.t("Adareva servisi:")
            text: root.server
        }
        QQC2.Label {
            objectName: "kullanim"
            textFormat: Text.PlainText
            Kirigami.FormData.label: Ui.Dil.t("Kullandığı:")
            visible: text !== ""
            text: root.takes(Ui.Dil.t("Servis"), root.usage.servis)
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: text !== ""
            text: root.takes(Ui.Dil.t("Plasma'nın tamamı"), root.usage.plasma)
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: !!root.usage.plasma
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Ada ve videolar Plasma'nın içinde çalışır; payları ayrıca ölçülemez.")
        }
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Telefon paneli:")
            QQC2.Button {
                icon.name: "internet-web-browser"
                text: Ui.Dil.t("Paneli aç")
                onClicked: Qt.openUrlExternally(h.service.sayfa + "/")
            }
            QQC2.Button {
                icon.name: "dialog-information"
                text: Ui.Dil.t("Kurulum durumu")
                onClicked: Qt.openUrlExternally(h.service.sayfa + "/kurulum")
            }
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Kirigami.FormData.label: Ui.Dil.t("Veriler:")
            text: Ui.Dil.t("Notlar, yapılacaklar, raf ve ekran süresi: ~/.local/share/adareva/veri")
            opacity: 0.8
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Kirigami.FormData.label: Ui.Dil.t("Kaldırmak için:")
            text: "bash /usr/local/share/adareva/kaldir.sh"
            font.family: "monospace"
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Kirigami.FormData.label: Ui.Dil.t("Yalnız düzeni geri almak için:")
            text: "bash /usr/local/share/adareva/kaldir.sh --sadece-duzen"
            font.family: "monospace"
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Kirigami.FormData.label: Ui.Dil.t("Klavye kısayolu:")
            Layout.maximumWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.8
            text: Ui.Dil.t("Adayı ya da bir sekmesini tuşla açmak için soldaki \"Kısayollar\" sayfasına bakın.")
        }
    }
}
