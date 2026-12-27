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

    property string chosen: ""
    readonly property var languages: [{id: "otomatik", ad: Ui.Dil.t("Sistemin dili")}, {id: "tr", ad: "Türkçe"}, {id: "en", ad: "English"}]
    function ask() {
        h.api("GET", "/api/ayarlar", null, v => {
            if (root && v) {
                root.chosen = v.dil;
            }
        });
    }
    function choose(id) {
        chosen = id;
        h.api("POST", "/api/ayarlar", {dil: id}, v => {
            if (root && !v) {
                root.ask();
            }
        });
    }
    Component.onCompleted: ask()

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing
        QQC2.Label {
            Layout.fillWidth: true
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            text: Ui.Dil.t("Ekranın üstündeki hap, adadır: saati gösterir. Fareyle üstüne gelince müzik, takvim, notlar, arama, dosya dönüştürücü ve daha fazlası açılır; tıklarsanız açık kalır.")
        }
        Kirigami.Heading {
            level: 4
            textFormat: Text.PlainText
            text: Ui.Dil.t("Dil")
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing
            Repeater {
                model: root.languages
                RehberSecenek {
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 3.4
                    ortala: true
                    ad: modelData.ad
                    secili: root.chosen === modelData.id
                    onSecildi: root.choose(modelData.id)
                }
            }
        }
    }
}
