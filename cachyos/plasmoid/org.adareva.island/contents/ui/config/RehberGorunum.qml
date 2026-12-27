import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui
import "../tarih.js" as Tarih

KCM.SimpleKCM {
    id: root

    property string cfg_adaSekli: "asili"
    property alias cfg_kartBoyutu: cardSize.value
    property bool cfg_adaTarih: true
    property string cfg_adaTarihBicimi: "tarih"
    property string cfg_muzikCizgisi: "cubuk"
    readonly property var dates: [{id: "yok", ad: Ui.Dil.t("Yalnız saat")}].concat(Tarih.bicimler.map(b => ({id: b.id, ad: Tarih.yaz(new Date(), b.id, Ui.Dil.yerel)})))

    component Screen: Rectangle {
        property bool floating: false
        anchors.fill: parent
        clip: true
        radius: 4
        gradient: Gradient {
            GradientStop {
                position: 0
                color: Qt.darker(Kirigami.Theme.highlightColor, 1.6)
            }
            GradientStop {
                position: 1
                color: Qt.darker(Kirigami.Theme.highlightColor, 3)
            }
        }
        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            y: parent.floating ? 6 : -height / 2
            width: Math.min(parent.width * 0.5, 96)
            height: parent.floating ? 18 : 36
            radius: parent.floating ? 9 : 12
            color: "#0b0c0e"
            QQC2.Label {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.parent.floating ? (parent.height - height) / 2 : parent.height / 2 + (parent.height / 2 - height) / 2
                textFormat: Text.PlainText
                font.pixelSize: 10
                font.weight: Font.DemiBold
                color: "#f2f3f5"
                text: "12:45"
            }
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing
            RehberSecenek {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 6
                ad: Ui.Dil.t("Üst kenara yapışık damla")
                secili: root.cfg_adaSekli !== "yuzen"
                onSecildi: root.cfg_adaSekli = "asili"
                Screen {}
            }
            RehberSecenek {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 6
                ad: Ui.Dil.t("Yüzen hap")
                secili: root.cfg_adaSekli === "yuzen"
                onSecildi: root.cfg_adaSekli = "yuzen"
                Screen {
                    floating: true
                }
            }
        }
        RehberSatir {
            simge: "zoom-in"
            ad: Ui.Dil.t("Kart boyutu")
            aciklama: Ui.Dil.t("Ada açılınca çıkan kart ve içindeki yazılar")
            QQC2.Slider {
                id: cardSize
                from: 70
                to: 180
                stepSize: 5
                Layout.preferredWidth: Kirigami.Units.gridUnit * 10
            }
            QQC2.Label {
                textFormat: Text.PlainText
                Layout.preferredWidth: Kirigami.Units.gridUnit * 2.6
                horizontalAlignment: Text.AlignRight
                text: Ui.Dil.yuzde(Math.round(cardSize.value))
            }
        }
        RehberSatir {
            simge: "view-calendar"
            ad: Ui.Dil.t("Saatin yanında")
            QQC2.ComboBox {
                model: root.dates.map(d => d.ad)
                currentIndex: root.cfg_adaTarih ? Math.max(1, root.dates.findIndex(d => d.id === root.cfg_adaTarihBicimi)) : 0
                onActivated: index => {
                    root.cfg_adaTarih = index > 0;
                    if (index > 0) {
                        root.cfg_adaTarihBicimi = root.dates[index].id;
                    }
                }
            }
        }
        Kirigami.Heading {
            level: 4
            textFormat: Text.PlainText
            text: Ui.Dil.t("Şarkının altındaki çizgi")
        }
        CizgiSecimi {
            secili: root.cfg_muzikCizgisi
            onSecildi: id => root.cfg_muzikCizgisi = id
        }
    }
}
