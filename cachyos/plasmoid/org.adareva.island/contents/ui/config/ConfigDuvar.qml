import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui

KCM.SimpleKCM {
    id: root

    Helpers {
        id: h
    }

    property var screens: []
    property bool all: false
    property int forScreen: -1
    property string status: ""
    property real part: -1

    property bool portable: false

    function refresh() {
        h.screens(list => root.screens = list);
    }
    Component.onCompleted: {
        refresh();
        h.api("GET", "/api/ayarlar", null, v => root.portable = v !== null && v.pil === true);
    }

    function name(p) {
        return String(p).replace(/^.*\//, "");
    }
    function cleanCopies() {
        h.api("GET", "/api/videolar", null, v => {
            if (!v) {
                root.status = Ui.Dil.t("Adareva servisine ulaşılamadı.");
                return;
            }
            h.lockVideos(locked => {
                const used = root.screens.map(s => h.currentFile(s)).filter(f => f !== "").concat(locked);
                const free = v.videolar.filter(x => x.hazir && !used.includes(x.yol)).map(x => x.yol);
                if (!free.length) {
                    root.status = Ui.Dil.t("Kullanılmayan kopya yok.");
                    return;
                }
                h.api("POST", "/api/cop", {yollar: free}, r => {
                    root.status = r ? Ui.Dil.t("%1 kopya çöpe taşındı (Dolphin'de Çöp'ten geri alınabilir).").arg(r.tasindi) : Ui.Dil.t("Kopyalar silinemedi.");
                });
            });
        });
    }
    function applyVideo(path, targets) {
        if (!targets.length) {
            return;
        }
        h.setVideoWallpaper(targets.map(s => s.id), path, ok => {
            if (!ok) {
                root.status = Ui.Dil.t("Plasma duvar kağıdını değiştiremedi.");
                return;
            }
            root.refresh();
            root.makeCopies(path, targets);
        });
    }
    function makeCopies(path, targets) {
        let i = 0;
        const next = () => {
            if (i >= targets.length) {
                root.status = Ui.Dil.t("Video duvar kağıdı kondu.");
                root.part = -1;
                root.refresh();
                return;
            }
            const s = targets[i++];
            root.status = Ui.Dil.t("Oynuyor; ekrana göre hazırlanıyor: %1 (%2)").arg(s.ana ? Ui.Dil.t("ana ekran") : Ui.Dil.t("yan ekran")).arg(s.piksel[0] + "×" + s.piksel[1]);
            root.part = 0;
            h.api("POST", "/api/video", {yol: path, genislik: s.piksel[0], yukseklik: s.piksel[1]}, v => {
                if (!v) {
                    root.status = Ui.Dil.t("Adareva servisine ulaşılamadı.");
                    root.part = -1;
                    return;
                }
                h.watchJob(v.no, p => root.part = p, r => {
                    if (r.durum !== "bitti" || !r.yapilan.length) {
                        root.status = r.hata || Ui.Dil.t("Video hazırlanamadı.");
                        root.part = -1;
                        return;
                    }
                    h.putCopy(s, path, r.yapilan[0], ok => {
                        if (!ok) {
                            root.status = Ui.Dil.t("Plasma duvar kağıdını değiştiremedi.");
                            root.part = -1;
                            return;
                        }
                        next();
                    });
                });
            });
        };
        next();
    }

    FileDialog {
        id: videoPicker
        title: Ui.Dil.t("Duvar kağıdı videosu")
        nameFilters: [Ui.Dil.t("Videolar") + " (*.mp4 *.mkv *.webm *.mov *.m4v *.avi *.wmv *.mpg *.mpeg *.ts *.mts *.m2ts *.vob *.flv *.3gp *.ogv *.gif)", Ui.Dil.t("Bütün dosyalar") + " (*)"]
        onAccepted: {
            const path = decodeURIComponent(selectedFile.toString().replace(/^file:\/\//, ""));
            root.applyVideo(path, root.forScreen < 0 ? root.screens : root.screens.filter(s => s.id === root.forScreen));
        }
    }
    FileDialog {
        id: picturePicker
        title: Ui.Dil.t("Duvar kağıdı resmi")
        nameFilters: [Ui.Dil.t("Resimler") + " (*.png *.jpg *.jpeg *.webp *.avif *.bmp)", Ui.Dil.t("Bütün dosyalar") + " (*)"]
        onAccepted: {
            const path = decodeURIComponent(selectedFile.toString().replace(/^file:\/\//, ""));
            h.setPictureWallpaper(root.forScreen < 0 ? [] : [root.forScreen], path, ok => {
                root.status = ok ? Ui.Dil.t("Resim duvar kağıdı kondu.") : Ui.Dil.t("Plasma duvar kağıdını değiştiremedi.");
                root.refresh();
            });
        }
    }

    Kirigami.FormLayout {
        ColumnLayout {
            Kirigami.FormData.label: Ui.Dil.t("Ekranlar:")
            spacing: Kirigami.Units.largeSpacing
            QQC2.Label {
                textFormat: Text.PlainText
                visible: root.screens.length === 0
                text: Ui.Dil.t("Ekranlar okunuyor…")
                opacity: 0.7
            }
            Repeater {
            model: root.screens
            ColumnLayout {
                required property var modelData
                QQC2.Label {
                    textFormat: Text.PlainText
                    text: modelData.ana ? Ui.Dil.t("Ana ekran") : (modelData.dik ? Ui.Dil.t("Yan (dik) ekran") : Ui.Dil.t("Ekran %1").arg(modelData.id + 1))
                    font.bold: true
                }
                QQC2.Label {
                    textFormat: Text.PlainText
                    text: modelData.ad + " · " + modelData.piksel[0] + "×" + modelData.piksel[1] + " · " + (modelData.eklenti === h.videoPlugin ? Ui.Dil.t("video: %1") : Ui.Dil.t("resim: %1")).arg(h.currentFile(modelData) ? root.name(h.currentFile(modelData)) : "–")
                    opacity: 0.8
                }
                RowLayout {
                    QQC2.Button {
                        icon.name: "folder-videos"
                        text: Ui.Dil.t("Video seç…")
                        enabled: root.part < 0
                        onClicked: {
                            root.forScreen = modelData.id;
                            videoPicker.open();
                        }
                    }
                    QQC2.Button {
                        icon.name: "folder-pictures"
                        text: Ui.Dil.t("Resim seç…")
                        enabled: root.part < 0
                        onClicked: {
                            root.forScreen = modelData.id;
                            picturePicker.open();
                        }
                    }
                }
            }
            }
        }
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Hazır kopyalar:")
            QQC2.Button {
                icon.name: "edit-clear-all"
                text: Ui.Dil.t("Kullanılmayan kopyaları temizle")
                enabled: root.part < 0
                onClicked: root.cleanCopies()
            }
        }
        QQC2.CheckBox {
            visible: root.portable && root.screens.some(s => s.eklenti === h.videoPlugin)
            Kirigami.FormData.label: Ui.Dil.t("Pil:")
            text: Ui.Dil.t("Şarj aleti takılı değilken videolar dursun")
            checked: root.screens.every(s => s.pilde !== false)
            onToggled: h.setRestOnBattery(checked, () => root.refresh())
        }
        RowLayout {
            visible: root.screens.length > 1
            Kirigami.FormData.label: Ui.Dil.t("Bütün ekranlar:")
            QQC2.Button {
                icon.name: "folder-videos"
                text: Ui.Dil.t("Hepsine aynı video…")
                enabled: root.part < 0 && root.screens.length > 0
                onClicked: {
                    root.forScreen = -1;
                    videoPicker.open();
                }
            }
        }
        QQC2.ProgressBar {
            visible: root.part >= 0
            from: 0
            to: 1
            value: root.part
            Layout.preferredWidth: Kirigami.Units.gridUnit * 16
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.status !== ""
            text: root.status
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.maximumWidth: Kirigami.Units.gridUnit * 26
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Video hemen oynar; bu arada ekranın boyutuna göre küçültülüp sessiz olarak ~/.local/share/adareva/videolar klasörüne kaydedilir, asıl dosyaya dokunulmaz. Oyun ya da film tam ekrandayken video durur; adadaki Duvar kağıtları sekmesinden de durdurabilirsin. Kilit ekranında da her ekranda kendi videosu oynar.")
        }
    }
}
