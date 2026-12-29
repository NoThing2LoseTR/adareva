import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".."
import "../bakim.js" as Bakim

Item {
    id: page

    required property var island
    readonly property bool shown: visible && island.expanded
    property var v: null
    property string seen: ""
    property bool reached: true
    readonly property bool busy: Bakim.suruyor(v)
    readonly property color ink: Kirigami.Theme.textColor
    readonly property color amber: "#fcd116"
    readonly property int small: Math.round(Kirigami.Units.gridUnit * 0.72)
    readonly property int body: Math.round(Kirigami.Units.gridUnit * 0.78)

    readonly property real wantedHeight: Math.max(left.implicitHeight, right.implicitHeight) + Kirigami.Units.largeSpacing * 2 + Kirigami.Units.smallSpacing * 2 + 2

    function read() {
        island.api("GET", "/api/bakim", null, (v, status) => {
            if (!page) {
                return;
            }
            page.reached = status > 0;
            if (!v) {
                return;
            }
            const now = JSON.stringify(Object.assign({}, v, {saat: 0}));
            if (now !== page.seen) {
                page.seen = now;
                page.v = v;
            }
        });
    }
    function tell(what) {
        island.api("POST", "/api/bakim/" + what, {}, () => page.read());
    }
    Timer {
        interval: page.busy ? 1000 : 3000
        repeat: true
        triggeredOnStart: true
        running: page.shown
        onTriggered: page.read()
    }
    Connections {
        target: page.island
        function onUpkeepChanged() {
            if (page.shown) {
                page.read();
            }
        }
    }

    component Box: Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        radius: Kirigami.Units.cornerRadius * 2
        color: Qt.rgba(page.ink.r, page.ink.g, page.ink.b, 0.06)
    }
    component Caption: RowLayout {
        id: caption
        property string icon
        property string text
        property string more
        spacing: Kirigami.Units.smallSpacing * 1.5
        Layout.fillWidth: true
        AdarevaIcon {
            name: caption.icon
            color: page.ink
            opacity: 0.65
            implicitWidth: Math.round(Kirigami.Units.gridUnit * 0.85)
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            text: Dil.buyuk(caption.text)
            opacity: 0.65
            elide: Text.ElideRight
            font.pixelSize: page.small
            font.weight: Font.Bold
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            text: caption.more
            opacity: 0.6
            font.pixelSize: page.small
        }
    }
    component Line: Rectangle {
        id: row
        property bool active: true
        default property alias inside: line.data
        signal picked
        Layout.fillWidth: true
        Layout.leftMargin: -Kirigami.Units.smallSpacing
        Layout.rightMargin: -Kirigami.Units.smallSpacing
        implicitHeight: line.implicitHeight + Kirigami.Units.smallSpacing * 1.6
        radius: Kirigami.Units.cornerRadius
        color: Qt.rgba(page.ink.r, page.ink.g, page.ink.b, active && over.hovered ? 0.09 : 0)
        RowLayout {
            id: line
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: Kirigami.Units.smallSpacing
            anchors.rightMargin: Kirigami.Units.smallSpacing
            anchors.verticalCenter: parent.verticalCenter
            spacing: Kirigami.Units.smallSpacing * 2
        }
        HoverHandler {
            id: over
            enabled: row.active
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            enabled: row.active
            onTapped: row.picked()
        }
    }

    RowLayout {
        id: idle
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing
        visible: page.v !== null && page.v.asama === "bos"

        Box {
            Layout.preferredWidth: 53
            ColumnLayout {
                id: left
                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: 0
                Caption {
                    icon: "bakim"
                    text: Dil.t("Bakımlar")
                    more: Dil.t("Son yapılan")
                }
                Item {
                    implicitHeight: Kirigami.Units.smallSpacing
                }
                Repeater {
                    model: page.v ? page.v.hazir : []
                    Line {
                        id: preset
                        required property var modelData
                        onPicked: page.island.openUpkeep(modelData.id)
                        AdarevaIcon {
                            name: preset.modelData.simge
                            color: page.ink
                            opacity: 0.75
                            implicitWidth: Math.round(Kirigami.Units.gridUnit * 0.9)
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: true
                            text: preset.modelData.ad
                            elide: Text.ElideRight
                            font.pixelSize: page.body
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            text: preset.modelData.son
                            color: preset.modelData.gec ? page.amber : page.ink
                            opacity: preset.modelData.gec ? 1 : 0.6
                            font.pixelSize: page.small
                        }
                    }
                }
                Item {
                    Layout.fillHeight: true
                }
            }
        }
        Box {
            Layout.preferredWidth: 47
            ColumnLayout {
                id: right
                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: 0
                Caption {
                    icon: "gorev"
                    text: Dil.t("Şu an")
                }
                Item {
                    implicitHeight: Kirigami.Units.smallSpacing
                }
                Repeater {
                    model: page.v ? page.v.satirlar : []
                    Line {
                        id: fact
                        required property var modelData
                        active: modelData.dosya !== "" || !!modelData.sayfa
                        onPicked: {
                            if (modelData.sayfa) {
                                page.island.openUpkeep(modelData.sayfa);
                                return;
                            }
                            Qt.openUrlExternally(page.island.fileUrl(modelData.dosya));
                            page.island.expanded = false;
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            text: fact.modelData.ad
                            opacity: 0.65
                            font.pixelSize: page.small
                        }
                        Item {
                            id: rest
                            visible: fact.modelData.serit !== undefined && fact.modelData.serit.length > 0
                            Layout.fillWidth: true
                            implicitHeight: 5
                            Rectangle {
                                id: strip
                                anchors.right: parent.right
                                width: Math.min(parent.width, Kirigami.Units.gridUnit * 5)
                                height: 5
                                radius: 2.5
                                color: Qt.rgba(page.ink.r, page.ink.g, page.ink.b, 0.14)
                                Row {
                                    Repeater {
                                        model: fact.modelData.serit || []
                                        Rectangle {
                                            required property var modelData
                                            width: strip.width * modelData.oran
                                            height: strip.height
                                            color: modelData.renk
                                        }
                                    }
                                }
                            }
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.fillWidth: !rest.visible
                            horizontalAlignment: Text.AlignRight
                            text: fact.modelData.deger
                            color: fact.modelData.dikkat ? page.amber : page.ink
                            elide: Text.ElideRight
                            font.pixelSize: page.small
                            font.weight: Font.Medium
                        }
                    }
                }
                Item {
                    Layout.fillHeight: true
                    Layout.minimumHeight: Kirigami.Units.smallSpacing
                }
                PlasmaComponents.Button {
                    icon.name: "window-new"
                    text: Dil.t("Bakım penceresini aç")
                    onClicked: page.island.openUpkeep("")
                }
            }
        }
    }

    Box {
        id: run
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        visible: page.v !== null && page.v.asama !== "bos"
        readonly property var v: page.v || ({})
        readonly property var k: v.kosu || ({})
        readonly property int remains: v.asama === "sayiyor" ? Math.max(0, Math.round(k.bitisAni - page.island.now.getTime() / 1000)) : 0
        readonly property string caption: ({soruyor: Dil.t("Bakım başlıyor"), calisiyor: k.adi || Dil.t("Bakım"), sayiyor: Dil.t("Bakım bitti"), bitti: k.durduruldu ? Dil.t("Bakım durduruldu") : Dil.t("Bakım bitti"), yarida: Dil.t("Bakım yarıda kaldı"), olmadi: Dil.t("Bakım başlamadı")})[v.asama] || ""
        readonly property string title: {
            switch (v.asama) {
            case "soruyor":
                return Dil.t("KDE yönetici şifreni soruyor");
            case "calisiyor":
                return Bakim.adimYazi(v);
            case "sayiyor":
                return (k.bitis === "kapat" ? Dil.t("Bilgisayar %1 sonra kapanacak") : Dil.t("Bilgisayar %1 sonra yeniden başlayacak")).arg(Bakim.kalan(remains));
            case "bitti":
                return (k.adi || "") + ": " + (k.sayilar || "");
            case "yarida":
                return Dil.t("Son iş: %1").arg(k.isAdi || Dil.t("yok"));
            }
            return v.neden || "";
        }
        readonly property string words: {
            switch (v.asama) {
            case "soruyor":
                return Dil.t("Yazınca başlar; vazgeçersen hiçbir şey yapılmaz.");
            case "calisiyor":
                return v.duruyor ? Dil.t("Şu anki iş bitince duracak.") : (k.satir || "");
            case "sayiyor":
                return v.duruyor ? Dil.t("Vazgeçiliyor…") : Dil.t("Açık dosyalarını kaydet, ya da vazgeç.");
            case "bitti":
                {
                    const n = Bakim.duzelir(k).length;
                    if (Bakim.imzasiz(k)) {
                        return Dil.t("Yeniden başlatmadan önce önyükleyiciyi imzala: Sonucu göster.");
                    }
                    if (k.yenidenBaslat && k.bitis !== "kapat") {
                        return Dil.t("Bazı değişiklikler için yeniden başlatman gerekiyor.");
                    }
                    if (n > 0) {
                        return Dil.t("%1 tanesi tek tıkla düzelir: Sonucu göster.").arg(n);
                    }
                    const ilk = (k.uyarilar || []).concat(k.oneriler || [], k.kalanlar || [])[0];
                    return ilk ? ilk.metin : "";
                }
            case "yarida":
                return Dil.t("Bilgisayar kapanmış ya da bakım dışarıdan sonlandırılmış.");
            }
            return "";
        }
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing * 1.3
            spacing: Kirigami.Units.smallSpacing
            Caption {
                icon: "bakim"
                text: run.caption
                more: run.v.asama === "calisiyor" && run.k.adimlar && run.k.adimlar.length ? run.k.adim + " / " + run.k.adimlar.length : ""
            }
            Item {
                Layout.fillHeight: true
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: run.title
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.95)
                font.weight: Font.DemiBold
            }
            Rectangle {
                visible: run.v.asama === "calisiyor" || run.v.asama === "soruyor"
                Layout.fillWidth: true
                implicitHeight: 5
                radius: 2.5
                color: Qt.rgba(page.ink.r, page.ink.g, page.ink.b, 0.14)
                Rectangle {
                    width: Math.max(run.v.asama === "calisiyor" ? 5 : 0, parent.width * Bakim.oran(run.v))
                    height: parent.height
                    radius: parent.radius
                    color: Kirigami.Theme.highlightColor
                    Behavior on width {
                        NumberAnimation {
                            duration: 300
                        }
                    }
                }
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: run.words
                opacity: 0.7
                elide: Text.ElideRight
                font.pixelSize: page.small
            }
            Item {
                Layout.fillHeight: true
            }
            RowLayout {
                spacing: Kirigami.Units.smallSpacing
                PlasmaComponents.Button {
                    visible: (run.v.asama === "calisiyor" || run.v.asama === "sayiyor") && !run.v.duruyor
                    icon.name: run.v.asama === "sayiyor" ? "dialog-cancel" : "media-playback-stop"
                    text: run.v.asama === "sayiyor" ? Dil.t("Vazgeç, açık kalsın") : Dil.t("Durdur")
                    onClicked: page.tell("durdur")
                }
                PlasmaComponents.Button {
                    visible: ["bitti", "yarida", "olmadi"].includes(run.v.asama)
                    icon.name: "dialog-ok"
                    text: Dil.t("Tamam")
                    onClicked: page.tell("tamam")
                }
                PlasmaComponents.Button {
                    icon.name: "window-new"
                    text: run.v.asama === "bitti" ? Dil.t("Sonucu göster") : Dil.t("Pencereyi aç")
                    onClicked: page.island.openUpkeep("")
                }
            }
        }
    }

    PlasmaComponents.Label {
        textFormat: Text.PlainText
        anchors.centerIn: parent
        width: parent.width * 0.8
        visible: page.v === null
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: page.reached ? Dil.t("Bakılıyor…") : Dil.t("Adareva servisi yanıt vermiyor.\nsystemctl --user restart adareva-sensors")
        opacity: 0.7
    }
}
