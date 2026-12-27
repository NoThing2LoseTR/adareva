import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Controls as QQC2
import QtCore
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui

KCM.SimpleKCM {
    id: root

    Helpers {
        id: h
    }

    property var installed: []
    property bool loading: true
    property string search: ""
    readonly property var chosen: Array.from(h.config.uygulamalar || [])

    function load() {
        loading = true;
        h.api("GET", "/api/uygulamalar", null, v => {
            root.installed = v && Array.isArray(v.uygulamalar) ? v.uygulamalar : [];
            root.loading = false;
        });
    }
    Component.onCompleted: load()

    function app(id) {
        return installed.find(a => a.id === id) || {id: id, ad: id, simge: "application-x-executable", aciklama: Ui.Dil.t("Bulunamadı (kaldırılmış olabilir)")};
    }
    function save(list) {
        h.config.uygulamalar = list;
    }
    function add(id) {
        if (!chosen.includes(id)) {
            save(chosen.concat([id]));
        }
    }
    function remove(id) {
        save(chosen.filter(x => x !== id));
        if (id.startsWith("adareva-dosya-")) {
            h.api("POST", "/api/uygulamalar/dosya", {sil: id}, () => root.load());
        }
    }
    property string trouble: ""
    function addFile(url) {
        trouble = "";
        h.api("POST", "/api/uygulamalar/dosya", {yol: decodeURIComponent(String(url).replace(/^file:\/\//, ""))}, (v, status, why) => {
            if (!v) {
                root.trouble = why && why.hata ? why.hata : Ui.Dil.t("Eklenemedi: Adareva servisine ulaşılamadı.");
                return;
            }
            const list = root.chosen.slice();
            const at = v.yerine ? list.indexOf(v.yerine) : -1;
            if (!list.includes(v.id)) {
                list.splice(at >= 0 ? at : list.length, at >= 0 ? 1 : 0, v.id);
                root.save(list);
            }
            root.load();
        });
    }
    FileDialog {
        id: picker
        title: Ui.Dil.t("Uygulamalar sekmesine eklenecek dosya")
        currentFolder: StandardPaths.writableLocation(StandardPaths.HomeLocation)
        nameFilters: [Ui.Dil.t("Betikler ve programlar") + " (*.sh *.py *.AppImage *.appimage *.desktop *.bin *.run)", Ui.Dil.t("Bütün dosyalar") + " (*)"]
        onAccepted: root.addFile(selectedFile)
    }
    function move(id, by) {
        const list = chosen.slice();
        const i = list.indexOf(id);
        const j = i + by;
        if (i < 0 || j < 0 || j >= list.length) {
            return;
        }
        list.splice(i, 1);
        list.splice(j, 0, id);
        save(list);
    }
    readonly property var matches: {
        const s = search.trim().toLocaleLowerCase(Qt.locale("tr_TR"));
        return installed.filter(a => !chosen.includes(a.id) && (s === "" || a.ad.toLocaleLowerCase(Qt.locale("tr_TR")).includes(s) || a.id.toLowerCase().includes(s) || (a.aciklama || "").toLocaleLowerCase(Qt.locale("tr_TR")).includes(s)));
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: Ui.Dil.t("Seçtiğiniz uygulamalar kartın Uygulamalar sekmesinde durur; tıklayınca uygulama açılır. Sekmedeki \"Ekle\" ile de eklenir.")
        }

        Kirigami.Heading {
            textFormat: Text.PlainText
            level: 4
            text: Ui.Dil.t("Uygulamalar sekmesindekiler (bu sırayla)")
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.chosen.length === 0
            opacity: 0.7
            text: Ui.Dil.t("Henüz uygulama yok. Aşağıdan ekleyin.")
        }
        Repeater {
            model: root.chosen
            RowLayout {
                id: row
                required property string modelData
                required property int index
                readonly property var a: root.app(modelData)
                Layout.fillWidth: true
                Kirigami.Icon {
                    source: row.a.simge
                    fallback: "application-x-executable"
                    Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                    Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    QQC2.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        text: row.a.ad
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: row.a.aciklama || ""
                        elide: Text.ElideRight
                        opacity: 0.6
                    }
                }
                QQC2.ToolButton {
                    icon.name: "go-up"
                    enabled: row.index > 0
                    onClicked: root.move(row.modelData, -1)
                }
                QQC2.ToolButton {
                    icon.name: "go-down"
                    enabled: row.index < root.chosen.length - 1
                    onClicked: root.move(row.modelData, 1)
                }
                QQC2.ToolButton {
                    icon.name: "list-remove"
                    onClicked: root.remove(row.modelData)
                    QQC2.ToolTip.text: Ui.Dil.t("Sekmeden kaldır")
                    QQC2.ToolTip.visible: hovered
                }
            }
        }

        Kirigami.Heading {
            textFormat: Text.PlainText
            level: 4
            text: Ui.Dil.t("Uygulama ekle")
        }
        RowLayout {
            Layout.fillWidth: true
            Kirigami.SearchField {
                Layout.fillWidth: true
                placeholderText: Ui.Dil.t("Ara (ör. hesap, müzik)")
                onTextChanged: root.search = text
            }
            QQC2.Button {
                icon.name: "document-open"
                text: Ui.Dil.t("Dosya seç…")
                onClicked: picker.open()
                QQC2.ToolTip.text: Ui.Dil.t("Listede olmayan bir şey: betik (.sh), AppImage…")
                QQC2.ToolTip.visible: hovered
            }
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: root.trouble !== ""
            text: root.trouble
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.Wrap
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.loading || (!root.loading && root.installed.length === 0)
            opacity: 0.7
            text: root.loading ? Ui.Dil.t("Uygulamalar okunuyor…") : Ui.Dil.t("Uygulamalar okunamadı (Adareva servisi çalışıyor mu?)")
        }
        Repeater {
            model: root.matches.slice(0, 60)
            QQC2.ItemDelegate {
                id: pick
                required property var modelData
                Layout.fillWidth: true
                onClicked: root.add(modelData.id)
                contentItem: RowLayout {
                    Kirigami.Icon {
                        source: pick.modelData.simge
                        fallback: "application-x-executable"
                        Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                        Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                    }
                    QQC2.Label {
                        textFormat: Text.PlainText
                        text: pick.modelData.ad
                    }
                    QQC2.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        text: pick.modelData.aciklama || ""
                        elide: Text.ElideRight
                        opacity: 0.6
                    }
                    Kirigami.Icon {
                        source: "list-add"
                        Layout.preferredWidth: Kirigami.Units.iconSizes.small
                        Layout.preferredHeight: Kirigami.Units.iconSizes.small
                    }
                }
            }
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.matches.length > 60
            opacity: 0.7
            text: Ui.Dil.t("Daha fazlası var; aramayı daraltın.")
        }
    }
}
