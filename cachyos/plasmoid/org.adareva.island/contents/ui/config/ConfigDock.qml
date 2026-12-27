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

    readonly property var modes: [
        {id: "hep", ad: Ui.Dil.t("Hep görünsün")},
        {id: "cekil", ad: Ui.Dil.t("Bir pencere gelince çekilsin")},
        {id: "gizle", ad: Ui.Dil.t("Kendiliğinden gizlensin (fare alta inince gelir)")}
    ]
    property string status: ""
    property bool busy: false

    property var others: []
    readonly property var sideModes: modes.concat([{id: "yok", ad: Ui.Dil.t("Bu ekranda görev çubuğu olmasın")}])
    function modeOf(at) {
        const own = String(Array.from(h.config.dockEkranlar || [])[at + 1] || "");
        return sideModes.some(m => m.id === own) ? own : h.config.yanDock ? h.config.dockGorunum : "yok";
    }
    property var chosen: ({})
    Component.onCompleted: h.screens(all => {
        const main = all.findIndex(s => s.ana);
        root.others = all.filter((s, i) => i !== Math.max(0, main)).sort((a, b) => a.x - b.x || a.y - b.y);
    })

    function apply() {
        const ayar = {
            dockYukseklik: Math.round(size.value),
            dockGorunum: modes[Math.max(0, mode.currentIndex)].id,
            dockTepsi: tray.checked,
            yanDock: h.config.yanDock,
            dockEkranlar: Array.from(h.config.dockEkranlar || [])
        };
        if (others.length > 0) {
            ayar.dockEkranlar = [""].concat(others.map((s, i) => chosen[i] || modeOf(i)));
            ayar.yanDock = true;
        }
        busy = true;
        h.applyPanels(ayar, (out, err) => {
            root.busy = false;
            root.status = out ? out : err ? Ui.Dil.t("Plasma ayarı uygulayamadı: %1").arg(err) : Ui.Dil.t("Plasma ayarı uygulayamadı.");
        });
    }
    Timer {
        id: later
        interval: 500
        onTriggered: root.apply()
    }

    Kirigami.FormLayout {
        QQC2.ComboBox {
            id: mode
            Kirigami.FormData.label: root.others.length > 0 ? Ui.Dil.t("Ana ekranda:") : Ui.Dil.t("Görünürlük:")
            Layout.preferredWidth: Kirigami.Units.gridUnit * 20
            model: root.modes.map(m => m.ad)
            currentIndex: Math.max(0, root.modes.findIndex(m => m.id === h.config.dockGorunum))
            onActivated: later.restart()
        }
        ColumnLayout {
            Kirigami.FormData.label: root.others.length === 1 ? Ui.Dil.t("Yan ekranda:") : Ui.Dil.t("Öbür ekranlarda:")
            visible: root.others.length > 0
            Repeater {
                model: root.others
                delegate: RowLayout {
                    id: other
                    required property var modelData
                    required property int index
                    QQC2.ComboBox {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 20
                        model: root.sideModes.map(m => m.ad)
                        currentIndex: Math.max(0, root.sideModes.findIndex(m => m.id === root.modeOf(other.index)))
                        onActivated: index => {
                            root.chosen[other.index] = root.sideModes[index].id;
                            later.restart();
                        }
                    }
                    QQC2.Label {
                        textFormat: Text.PlainText
                        visible: root.others.length > 1
                        text: other.modelData.ad
                        opacity: 0.7
                    }
                }
            }
        }
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Yükseklik:")
            QQC2.Slider {
                id: size
                from: 32
                to: 72
                stepSize: 2
                value: h.config.dockYukseklik
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                onMoved: later.restart()
            }
            QQC2.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.t("%1 piksel").arg(Math.round(size.value))
            }
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.maximumWidth: Kirigami.Units.gridUnit * 26
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Simgeler yükseklikle birlikte küçülür ya da büyür. Eski görev çubuğu 56 pikseldi.")
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Sağdaki araçlar (sistem tepsisi)")
        }
        QQC2.CheckBox {
            id: tray
            Kirigami.FormData.label: Ui.Dil.t("Sistem tepsisi:")
            text: Ui.Dil.t("Ana görev çubuğunun sağında dursun")
            checked: h.config.dockTepsi
            onToggled: later.restart()
        }
        QQC2.Label {
            textFormat: Text.PlainText
            Layout.maximumWidth: Kirigami.Units.gridUnit * 26
            wrapMode: Text.Wrap
            opacity: 0.7
            text: Ui.Dil.t("Hangi simgelerin görüneceğini seçmek için tepsinin sağındaki oka sağ tıklayıp \"Yapılandır: Sistem Tepsisi…\" deyin; \"Girdiler\" listesinde her simge için ayrı seçilir.")
        }

        QQC2.BusyIndicator {
            running: root.busy
            visible: running
        }
        QQC2.Label {
            textFormat: Text.PlainText
            visible: root.status !== ""
            Layout.maximumWidth: Kirigami.Units.gridUnit * 26
            wrapMode: Text.Wrap
            text: root.status
        }
    }
}
