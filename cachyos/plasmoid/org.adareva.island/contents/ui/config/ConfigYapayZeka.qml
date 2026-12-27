import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import ".." as Ui

KCM.SimpleKCM {
    id: root

    property var cfg_yzGizli: []

    Helpers {
        id: h
    }

    readonly property var builtIn: [
        {id: "chatgpt", ad: "ChatGPT"}, {id: "claude", ad: "Claude"}, {id: "gemini", ad: "Gemini"}, {id: "perplexity", ad: "Perplexity"},
        {id: "copilot", ad: "Copilot"}, {id: "grok", ad: "Grok"}, {id: "deepseek", ad: "DeepSeek"}, {id: "meta", ad: "Meta AI"},
        {id: "mistral", ad: "Mistral"}, {id: "qwen", ad: "Qwen"}, {id: "kimi", ad: "Kimi"}, {id: "notebooklm", ad: "NotebookLM"},
        {id: "poe", ad: "Poe"}, {id: "huggingchat", ad: "HuggingChat"}
    ]
    property var extras: []
    property bool reached: true

    function load() {
        h.api("GET", "/api/veri?ad=yapay-zeka", null, v => {
            root.reached = v !== null;
            root.extras = v && Array.isArray(v.veri) ? v.veri : [];
        });
    }
    function saveExtras(list) {
        h.api("POST", "/api/veri", {ad: "yapay-zeka", veri: list}, v => {
            if (v) {
                root.extras = list;
            }
        });
    }
    function add() {
        let address = urlField.text.trim();
        if (!/^https?:\/\//.test(address)) {
            address = "https://" + address;
        }
        if (!nameField.text.trim() || address === "https://") {
            return;
        }
        saveExtras(extras.concat([{ad: nameField.text.trim().slice(0, 24), adres: address}]).slice(0, 21));
        nameField.text = "";
        urlField.text = "";
    }
    Component.onCompleted: load()

    Kirigami.FormLayout {
        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Gösterilen yardımcılar")
        }
        GridLayout {
            columns: 3
            Repeater {
                model: root.builtIn
                QQC2.CheckBox {
                    required property var modelData
                    text: modelData.ad
                    checked: !(root.cfg_yzGizli || []).includes(modelData.id)
                    onToggled: {
                        const hidden = Array.from(root.cfg_yzGizli || []).filter(x => x !== modelData.id);
                        if (!checked) {
                            hidden.push(modelData.id);
                        }
                        root.cfg_yzGizli = hidden;
                    }
                }
            }
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Kendi ekledikleriniz")
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: !root.reached
            type: Kirigami.MessageType.Warning
            text: Ui.Dil.t("Adareva servisine ulaşılamadı; eklenenler kaydedilemez.")
        }
        ColumnLayout {
            Kirigami.FormData.label: root.extras.length ? Ui.Dil.t("Eklenenler:") : ""
            visible: root.extras.length > 0
            Repeater {
            model: root.extras
            RowLayout {
                required property var modelData
                required property int index
                QQC2.Label {
                    textFormat: Text.PlainText
                    text: modelData.ad
                    font.bold: true
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 8
                }
                QQC2.Label {
                    textFormat: Text.PlainText
                    text: modelData.adres
                    elide: Text.ElideRight
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 14
                    opacity: 0.75
                }
                QQC2.ToolButton {
                    icon.name: "edit-delete"
                    onClicked: root.saveExtras(root.extras.filter((_, i) => i !== index))
                }
            }
            }
        }
        RowLayout {
            Kirigami.FormData.label: Ui.Dil.t("Yeni:")
            QQC2.TextField {
                id: nameField
                placeholderText: Ui.Dil.t("Adı (ör. Le Chat)")
                Layout.preferredWidth: Kirigami.Units.gridUnit * 8
            }
            QQC2.TextField {
                id: urlField
                placeholderText: Ui.Dil.t("Adresi (ör. https://…)")
                Layout.preferredWidth: Kirigami.Units.gridUnit * 14
                onAccepted: root.add()
            }
            QQC2.Button {
                icon.name: "list-add"
                text: Ui.Dil.t("Ekle")
                enabled: root.reached && nameField.text.trim() !== "" && urlField.text.trim() !== ""
                onClicked: root.add()
            }
        }
    }
}
