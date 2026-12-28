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

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing * 2
        RehberSatir {
            simge: "help-contents"
            ad: Ui.Dil.t("Kullanım kılavuzu")
            aciklama: Ui.Dil.t("Her parça resimlerle ve oklarla anlatılır; PDF olarak açılır.")
            QQC2.Button {
                objectName: "kilavuz"
                text: Ui.Dil.t("Aç")
                onClicked: h.openGuide()
            }
        }
        RehberSatir {
            visible: typeof adarevaAyar !== "undefined"
            simge: "help-hint"
            ad: Ui.Dil.t("İlk adımlar")
            aciklama: Ui.Dil.t("Dil, parçalar, görünüş ve tuşlar; sırayla yeniden.")
            QQC2.Button {
                text: Ui.Dil.t("Yeniden göster")
                onClicked: adarevaAyar.startGuide()
            }
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.preferredWidth: Kirigami.Units.gridUnit * 24
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Kılavuz, adanın aramasında ve uygulama menüsünde \"kılavuz\", \"rehber\" ya da \"yardım\" yazınca da çıkar.")
        }
    }
}
