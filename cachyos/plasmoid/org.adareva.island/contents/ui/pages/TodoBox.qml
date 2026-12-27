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

    property var items: []
    property bool loaded: false
    property bool failed: false

    readonly property var weekdaysEn: ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"]
    readonly property var monthsEn: ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"]
    readonly property var weekdays: ["pazar", "pazartesi", "salı", "çarşamba", "perşembe", "cuma", "cumartesi"]
    readonly property var months: ["ocak", "şubat", "mart", "nisan", "mayıs", "haziran", "temmuz", "ağustos", "eylül", "ekim", "kasım", "aralık"]

    function key(d) {
        return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
    }
    function addDays(n) {
        const d = new Date();
        d.setHours(12, 0, 0, 0);
        d.setDate(d.getDate() + n);
        return d;
    }
    function parse(text) {
        let t = " " + text.trim() + " ";
        let due = null;
        const take = (re, f) => {
            if (due) {
                return;
            }
            const m = t.toLocaleLowerCase("tr").match(re) || t.toLowerCase().match(re);
            if (m) {
                const d = f(m);
                if (d && !isNaN(d.getTime())) {
                    due = d;
                    t = t.slice(0, m.index) + " " + t.slice(m.index + m[0].length);
                }
            }
        };
        take(/\s(bugün|today)(?=\s)/, () => addDays(0));
        take(/\s(yarın|tomorrow)(?=\s)/, () => addDays(1));
        take(/\s(öbür gün|ertesi gün)(?=\s)/, () => addDays(2));
        take(/\s(\d{1,2})[.\/](\d{1,2})(?:[.\/](\d{2,4}))?(?=\s)/, m => {
            if (Number(m[2]) < 1 || Number(m[2]) > 12) {
                return null;
            }
            const now = new Date();
            let y = m[3] ? Number(m[3]) : now.getFullYear();
            if (y < 100) {
                y += 2000;
            }
            const d = new Date(y, Number(m[2]) - 1, Number(m[1]), 12);
            if (!m[3] && d < addDays(-1)) {
                d.setFullYear(y + 1);
            }
            return d.getDate() === Number(m[1]) ? d : null;
        });
        take(new RegExp("\\s(\\d{1,2})\\s(" + months.join("|") + ")(?=\\s)"), m => {
            const now = new Date();
            const d = new Date(now.getFullYear(), months.indexOf(m[2]), Number(m[1]), 12);
            if (d < addDays(-1)) {
                d.setFullYear(d.getFullYear() + 1);
            }
            return d;
        });
        const inYear = (month, day) => {
            const d = new Date(new Date().getFullYear(), month, day, 12);
            if (d < addDays(-1)) {
                d.setFullYear(d.getFullYear() + 1);
            }
            return d.getDate() === day ? d : null;
        };
        take(new RegExp("\\s(\\d{1,2})(?:st|nd|rd|th)?\\s(" + monthsEn.join("|") + ")(?=\\s)"), m => inYear(monthsEn.indexOf(m[2]), Number(m[1])));
        take(new RegExp("\\s(" + monthsEn.join("|") + ")\\s(\\d{1,2})(?:st|nd|rd|th)?(?=\\s)"), m => inYear(monthsEn.indexOf(m[1]), Number(m[2])));
        take(new RegExp("\\s(haftaya\\s|next\\s|on\\s)?(" + weekdays.concat(weekdaysEn).join("|") + ")(?=\\s)"), m => {
            const want = weekdays.concat(weekdaysEn).indexOf(m[2]) % 7;
            const today = new Date().getDay();
            let n = (want - today + 7) % 7;
            if (n === 0 || (m[1] && !m[1].startsWith("on"))) {
                n += 7;
            }
            return addDays(n);
        });
        return {metin: t.replace(/\s+/g, " ").trim() || text.trim(), gun: due ? key(due) : ""};
    }
    function dueText(gun) {
        if (!gun) {
            return "";
        }
        const [y, m, d] = gun.split("-").map(Number);
        const day = new Date(y, m - 1, d, 12);
        const diff = Math.round((day - addDays(0)) / 86400000);
        if (diff === 0) {
            return Ui.Dil.t("Bugün");
        }
        if (diff === 1) {
            return Ui.Dil.t("Yarın");
        }
        if (diff === -1) {
            return Ui.Dil.t("Dün");
        }
        if (diff > 1 && diff < 7) {
            return Ui.Dil.yerel.dayName(day.getDay(), Locale.LongFormat);
        }
        return d + " " + (Ui.Dil.en ? Ui.Dil.yerel.monthName(m - 1, Locale.LongFormat) : months[m - 1]) + (y !== new Date().getFullYear() ? " " + y : "");
    }
    function late(gun) {
        return !!gun && gun < key(new Date());
    }
    readonly property var sorted: items.slice().sort((a, b) => (a.bitti - b.bitti) || ((a.gun || "9999") < (b.gun || "9999") ? -1 : (a.gun || "9999") > (b.gun || "9999") ? 1 : 0) || (b.zaman - a.zaman))
    readonly property int doneCount: items.filter(i => i.bitti).length

    function save() {
        island.keep("yapilacaklar", items);
    }
    function add() {
        const text = field.text.trim();
        if (!text || !loaded) {
            return;
        }
        const p = parse(text);
        items = [{metin: p.metin, gun: p.gun, bitti: false, zaman: Date.now()}].concat(items).slice(0, 300);
        field.text = "";
        save();
    }
    function toggle(item) {
        items = items.map(i => i === item ? Object.assign({}, i, {bitti: !i.bitti}) : i);
        save();
    }
    function remove(item) {
        items = items.filter(i => i !== item);
        save();
    }
    function clearDone() {
        items = items.filter(i => !i.bitti);
        save();
    }
    function load() {
        island.loadKept("yapilacaklar", (v, ok) => {
            failed = !ok;
            if (ok) {
                items = Array.isArray(v) ? v : [];
                loaded = true;
            }
        });
    }
    Component.onCompleted: load()
    readonly property bool shown: visible && island.expanded
    onShownChanged: if (shown) load()

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Ui.AdarevaIcon {
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                name: "yapilacaklar"
                weight: 2
                opacity: 0.65
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: Ui.Dil.t("YAPILACAKLAR") + (box.items.length ? " · " + Ui.Dil.t("%1 kaldı").arg(box.items.length - box.doneCount) : "")
                opacity: 0.65
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                font.weight: Font.Bold
                elide: Text.ElideRight
            }
            PlasmaComponents.ToolButton {
                visible: box.doneCount > 0
                icon.name: "edit-clear-history"
                text: Ui.Dil.t("Temizle")
                onClicked: box.clearDone()
                QQC2.ToolTip.text: Ui.Dil.t("Bitenleri temizle")
                QQC2.ToolTip.visible: hovered
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            PlasmaComponents.TextField {
                id: field
                Layout.fillWidth: true
                placeholderText: Ui.Dil.t("Yeni iş (ör. yarın faturayı öde, cuma spor)")
                enabled: box.loaded
                onAccepted: box.add()
            }
            PlasmaComponents.ToolButton {
                icon.name: "list-add"
                enabled: box.loaded && field.text.trim() !== ""
                onClicked: box.add()
                QQC2.ToolTip.text: Ui.Dil.t("Ekle")
                QQC2.ToolTip.visible: hovered
            }
        }

        PlasmaComponents.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: box.items.length > 0

            ListView {
                id: list
                model: box.sorted
                clip: true
                spacing: 2
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    width: ListView.view.width
                    height: rowLayout.implicitHeight + Kirigami.Units.smallSpacing * 2
                    radius: Kirigami.Units.cornerRadius
                    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, hover.hovered ? 0.09 : 0.04)
                    HoverHandler {
                        id: hover
                    }
                    RowLayout {
                        id: rowLayout
                        anchors.fill: parent
                        anchors.leftMargin: Kirigami.Units.smallSpacing
                        anchors.rightMargin: Kirigami.Units.smallSpacing
                        PlasmaComponents.CheckBox {
                            checked: row.modelData.bitti
                            onToggled: box.toggle(row.modelData)
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: row.modelData.metin
                            wrapMode: Text.Wrap
                            maximumLineCount: 2
                            elide: Text.ElideRight
                            font.strikeout: row.modelData.bitti
                            opacity: row.modelData.bitti ? 0.5 : 1
                        }
                        Rectangle {
                            visible: !!row.modelData.gun
                            radius: height / 2
                            implicitHeight: due.implicitHeight + 4
                            implicitWidth: due.implicitWidth + 14
                            color: box.late(row.modelData.gun) && !row.modelData.bitti ? "#e5484d" : Qt.rgba(0.18, 0.9, 0.9, 0.18)
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                id: due
                                anchors.centerIn: parent
                                text: box.dueText(row.modelData.gun)
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                                font.weight: Font.Bold
                            }
                        }
                        PlasmaComponents.ToolButton {
                            icon.name: "edit-delete"
                            opacity: hover.hovered ? 1 : 0
                            onClicked: box.remove(row.modelData)
                            QQC2.ToolTip.text: Ui.Dil.t("Sil")
                            QQC2.ToolTip.visible: hovered
                        }
                    }
                }
            }
        }

        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: box.items.length === 0
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            wrapMode: Text.Wrap
            text: box.failed ? Ui.Dil.t("Adareva servisine ulaşılamadı") : (box.loaded ? Ui.Dil.t("Yapılacak iş yok") : Ui.Dil.t("Yükleniyor…"))
            opacity: 0.6
        }
    }
}
