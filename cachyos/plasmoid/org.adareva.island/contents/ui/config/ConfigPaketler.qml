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

    property var packs: []
    property bool reached: true
    readonly property bool busy: packs.some(p => p.suruyor)
    function take(v) {
        if (!root) {
            return;
        }
        root.reached = v !== null;
        if (v) {
            root.packs = v.paketler;
        }
    }
    function look() {
        h.api("GET", "/api/ek-paketler", null, root.take);
    }
    function act(id, what) {
        h.api("POST", "/api/ek-paketler", {id: id, "is": what}, root.take);
    }
    Timer {
        interval: root.busy ? 500 : 3000
        repeat: true
        running: root.visible
        triggeredOnStart: true
        onTriggered: root.look()
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        ColumnLayout {
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 36
            Layout.alignment: Qt.AlignHCenter
            spacing: Kirigami.Units.smallSpacing
            Kirigami.Heading {
                Layout.fillWidth: true
                level: 3
                text: Ui.Dil.t("İsteğe bağlı ek paketler")
                wrapMode: Text.Wrap
            }
            QQC2.Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                opacity: 0.8
                text: Ui.Dil.t("Adareva bunlarsız da çalışır; siz istemeden hiçbiri inmez. Dosyaları başka biçimlere çevirmek içindir. İstediğiniz bir iş birini gerektirirse önce sorulur ve bir kez iner. Buradan önceden indirebilir ya da kaldırabilirsiniz. Adareva güncellenince oldukları gibi kalırlar.")
            }
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 36
            Layout.alignment: Qt.AlignHCenter
            visible: !root.reached
            type: Kirigami.MessageType.Warning
            text: Ui.Dil.t("Adareva servisine ulaşılamadı.")
        }

        Repeater {
            model: root.packs.length
            Kirigami.AbstractCard {
                id: card
                required property int index
                readonly property var p: root.packs[index] || ({})
                objectName: "paket-" + (p.id || "")
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 36
                Layout.alignment: Qt.AlignHCenter

                contentItem: ColumnLayout {
                    spacing: Kirigami.Units.smallSpacing
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.largeSpacing
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: card.p.ad || ""
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }
                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: card.p.baslik || ""
                                opacity: 0.7
                                elide: Text.ElideRight
                            }
                        }
                        Kirigami.Icon {
                            visible: card.p["var"] === true
                            source: "emblem-ok-symbolic"
                            fallback: "dialog-ok-apply"
                            implicitWidth: Kirigami.Units.iconSizes.small
                            implicitHeight: implicitWidth
                        }
                        QQC2.Button {
                            id: button
                            readonly property string what: card.p.dugme || ""
                            visible: what !== ""
                            enabled: !rest.running
                            icon.name: ({"indir": "download", "kur": "download", "iptal": "dialog-cancel", "kaldir": "edit-delete"})[what] || ""
                            text: what === "indir" ? Ui.Dil.t("İndir") : what === "kur" ? Ui.Dil.t("Kur") : what === "iptal" ? Ui.Dil.t("İptal") : what === "kaldir" ? Ui.Dil.t("Kaldır") : ""
                            onClicked: {
                                rest.restart();
                                root.act(card.p.id, what);
                            }
                            Timer {
                                id: rest
                                interval: 600
                            }
                        }
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        text: card.p.aciklama || ""
                    }
                    QQC2.ProgressBar {
                        Layout.fillWidth: true
                        visible: card.p.suruyor === true
                        indeterminate: !(card.p.pay > 0)
                        value: card.p.pay || 0
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        opacity: 0.7
                        text: card.p.yazi || ""
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        visible: text !== ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Kirigami.Theme.negativeTextColor
                        text: card.p.hata || ""
                    }
                }
            }
        }
    }
}
