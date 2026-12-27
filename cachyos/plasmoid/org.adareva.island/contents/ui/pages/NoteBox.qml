import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Rectangle {
    id: box

    required property var island

    radius: Kirigami.Units.cornerRadius * 2
    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)

    property var notes: []
    property int current: -1
    property bool loaded: false
    property bool failed: false
    readonly property bool shown: visible && island.expanded

    function title(n) {
        const first = String(n.metin || "").split("\n").map(l => l.trim()).find(l => l !== "");
        return first || Ui.Dil.t("Yeni not");
    }
    function second(n) {
        const lines = String(n.metin || "").split("\n").map(l => l.trim()).filter(l => l !== "");
        return lines.length > 1 ? lines[1] : "";
    }
    function when(ms) {
        const d = new Date(ms);
        const today = new Date();
        if (d.toDateString() === today.toDateString()) {
            return Qt.formatTime(d, "HH:mm");
        }
        return Qt.formatDate(d, "d.MM.yyyy");
    }
    function tidy(list) {
        return list.filter(n => String(n.metin || "").trim() !== "").sort((a, b) => b.zaman - a.zaman);
    }
    function save() {
        island.keep("notlar", tidy(notes));
    }
    function open(i) {
        saving.stop();
        current = i;
        editor.text = i >= 0 && i < notes.length ? notes[i].metin : "";
        if (i >= 0) {
            editor.forceActiveFocus();
        }
    }
    function back() {
        if (saving.running) {
            saving.stop();
        }
        if (current >= 0) {
            save();
        }
        current = -1;
        editor.text = "";
        notes = tidy(notes);
    }
    function newNote() {
        if (!loaded) {
            return;
        }
        notes = [{metin: "", zaman: Date.now()}].concat(tidy(notes)).slice(0, 100);
        open(0);
    }
    function removeCurrent() {
        if (current < 0) {
            return;
        }
        saving.stop();
        notes = notes.filter((_, i) => i !== current);
        current = -1;
        editor.text = "";
        save();
    }
    function load() {
        const was = current >= 0 && current < notes.length ? notes[current].metin : null;
        island.loadKept("notlar", (v, ok) => {
            box.failed = !ok;
            if (!ok || saving.running) {
                return;
            }
            const list = tidy(Array.isArray(v) ? v : []);
            box.loaded = true;
            if (was === null) {
                box.notes = list;
                return;
            }
            let i = list.findIndex(n => n.metin === was);
            if (i < 0 && was === "") {
                list.unshift({metin: "", zaman: Date.now()});
                i = 0;
            }
            box.notes = list;
            box.current = i;
            editor.text = i >= 0 ? list[i].metin : "";
        });
    }
    Component.onCompleted: load()
    onShownChanged: {
        if (!shown && saving.running) {
            saving.stop();
            save();
        } else if (shown) {
            load();
        }
    }

    Timer {
        id: saving
        interval: 1000
        onTriggered: box.save()
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            visible: box.current < 0
            spacing: Kirigami.Units.smallSpacing
            Ui.AdarevaIcon {
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                name: "notlar"
                weight: 2
                opacity: 0.65
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: Ui.Dil.t("NOTLAR") + (box.notes.length ? " · " + box.notes.length : "")
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                font.weight: Font.Bold
            }
            PlasmaComponents.ToolButton {
                icon.name: "list-add"
                text: Ui.Dil.t("Yeni")
                enabled: box.loaded
                onClicked: box.newNote()
            }
        }
        RowLayout {
            Layout.fillWidth: true
            visible: box.current >= 0
            spacing: Kirigami.Units.smallSpacing
            PlasmaComponents.ToolButton {
                icon.name: "go-previous"
                text: Ui.Dil.t("Notlar")
                onClicked: box.back()
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignRight
                text: saving.running ? Ui.Dil.t("Kaydediliyor…") : Ui.Dil.t("Kaydedildi")
                opacity: 0.55
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
            }
            PlasmaComponents.ToolButton {
                icon.name: "edit-delete"
                onClicked: box.removeCurrent()
                QQC2.ToolTip.text: Ui.Dil.t("Notu sil")
                QQC2.ToolTip.visible: hovered
            }
        }

        PlasmaComponents.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: box.current < 0 && box.notes.length > 0
            ListView {
                id: list
                model: box.notes
                clip: true
                spacing: 2
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    required property int index
                    width: ListView.view.width
                    height: rowBody.implicitHeight + Kirigami.Units.smallSpacing * 2
                    radius: Kirigami.Units.cornerRadius
                    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, pick.containsMouse ? 0.09 : 0.04)
                    MouseArea {
                        id: pick
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: box.open(row.index)
                    }
                    ColumnLayout {
                        id: rowBody
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: Kirigami.Units.largeSpacing
                        anchors.rightMargin: Kirigami.Units.smallSpacing
                        spacing: 0
                        RowLayout {
                            Layout.fillWidth: true
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: box.title(row.modelData)
                                elide: Text.ElideRight
                                font.weight: Font.Bold
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                text: box.when(row.modelData.zaman)
                                opacity: 0.55
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.66)
                            }
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: box.second(row.modelData)
                            elide: Text.ElideRight
                            opacity: 0.6
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                        }
                    }
                }
            }
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: box.current < 0 && box.notes.length === 0
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            wrapMode: Text.Wrap
            text: box.failed ? Ui.Dil.t("Adareva servisine ulaşılamadı") : (box.loaded ? Ui.Dil.t("Henüz not yok") : Ui.Dil.t("Yükleniyor…"))
            opacity: 0.6
        }

        PlasmaComponents.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: box.current >= 0
            PlasmaComponents.TextArea {
                id: editor
                wrapMode: TextEdit.Wrap
                placeholderText: Ui.Dil.t("Yazın…")
                onTextChanged: {
                    if (box.current < 0 || box.current >= box.notes.length || box.notes[box.current].metin === text) {
                        return;
                    }
                    const list = box.notes.slice();
                    list[box.current] = {metin: text, zaman: Date.now()};
                    box.notes = list;
                    saving.restart();
                }
            }
        }
    }
}
