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

    property bool loaded: false
    property bool reached: true
    property bool changed: false
    property string message: ""
    property string lan: ""
    property var names: []
    property var found: ({})
    property var usual: [70, 85]
    property var devices: []
    property var code: null
    property string usbState: ""
    property int door: 0
    readonly property string address: "http://" + lan + ":" + (door > 0 ? door : port.value)
    property var picture: null
    property int pictureLeft: 0
    property string usbSays: ""
    property bool justInstalled: false
    property string wall: ""

    readonly property int lineWidth: Kirigami.Units.gridUnit * 27
    readonly property var kinds: [
        {tur: "fan", ad: Ui.Dil.t("Fanlar")},
        {tur: "disk", ad: Ui.Dil.t("Diskler")},
        {tur: "bellek", ad: Ui.Dil.t("Bellek")}
    ]

    function load() {
        h.api("GET", "/api/ayarlar", null, v => {
            root.reached = v !== null;
            if (!v) {
                return;
            }
            port.value = v.port;
            root.door = v.kapi || 0;
            wifi.checked = v.wifi;
            usb.checked = v.usb;
            heat.checked = v.isi !== false;
            root.names = (v.adlar || []).map((x, i) => Object.assign({no: i}, x));
            root.found = v.bulunan || {};
            root.usual = v.olagan || [70, 85];
            const number = n => n ? String(n) : "";
            supply.text = number(v.guc);
            cpuMost.text = number(v.islemci);
            gpuMost.text = number(v.ekran);
            memory.text = number(v.bellek);
            yellow.text = v.isik ? number(v.isik[0]) : "";
            red.text = v.isik ? number(v.isik[1]) : "";
            root.loaded = true;
            root.changed = false;
            root.lookAtDevices();
        });
        h.run("ip -4 route get 1.1.1.1", (code, out) => {
            const m = out.match(/src\s+(\d+\.\d+\.\d+\.\d+)/);
            root.lan = m ? m[1] : "";
        });
    }
    function lookAtDevices() {
        h.api("GET", "/api/cihazlar", null, v => {
            if (root && v) {
                root.takeDevices(v);
            }
        });
    }
    function takeDevices(v) {
        if (!v) {
            return;
        }
        if (JSON.stringify(v.cihazlar) !== JSON.stringify(devices)) {
            devices = v.cihazlar;
        }
        code = v.kod;
        if (picture && !v.karekod) {
            picture = null;
        } else if (picture) {
            pictureLeft = v.karekod;
        }
        usbState = v.usb ? v.usb.durum : "";
        usbSays = v.usb ? v.usb.metin : "";
        wall = v.duvar || "";
    }
    Timer {
        interval: 1000
        repeat: true
        running: root.loaded && root.visible && (wifi.checked || usb.checked)
        onTriggered: root.lookAtDevices()
    }

    function showPicture() {
        h.api("POST", "/api/karekod", {ag: lan}, v => {
            root.picture = v && v.cizgi ? v : null;
            root.pictureLeft = v ? v.saniye || 0 : 0;
        });
    }
    function hidePicture() {
        if (picture) {
            picture = null;
            h.api("POST", "/api/karekod/kapat", {}, () => {});
        }
    }
    onVisibleChanged: if (!visible) {
        hidePicture();
    }
    Component.onDestruction: hidePicture()

    QQC2.Popup {
        id: card
        parent: QQC2.Overlay.overlay
        anchors.centerIn: parent
        modal: true
        focus: true
        padding: Kirigami.Units.gridUnit
        visible: root.picture !== null
        onClosed: root.hidePicture()
        contentItem: ColumnLayout {
            spacing: Kirigami.Units.largeSpacing
            Kirigami.Heading {
                Layout.alignment: Qt.AlignHCenter
                level: 3
                text: Ui.Dil.t("Telefonun kamerasını buraya tutun")
            }
            Rectangle {
                id: paper
                readonly property int squares: (root.picture ? root.picture.en : 33) + 8
                readonly property int one: Math.max(1, Math.floor(Kirigami.Units.gridUnit * 16 / squares))
                Layout.alignment: Qt.AlignHCenter
                implicitWidth: squares * one
                implicitHeight: implicitWidth
                color: "white"
                radius: Kirigami.Units.smallSpacing
                Image {
                    objectName: "karekod"
                    anchors.fill: parent
                    sourceSize: Qt.size(width, height)
                    smooth: false
                    source: root.picture ? "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 ' + paper.squares + ' ' + paper.squares + '" shape-rendering="crispEdges"><path d="' + root.picture.cizgi + '" fill="#000"/></svg>') : ""
                }
            }
            QQC2.Label {
                Layout.alignment: Qt.AlignHCenter
                textFormat: Text.PlainText
                horizontalAlignment: Text.AlignHCenter
                text: Ui.Dil.t("Panel kod yazmadan açılır.\nTek cihaz için, %1 kaldı").arg(Math.floor(root.pictureLeft / 60) + ":" + String(root.pictureLeft % 60).padStart(2, "0"))
            }
            Note {
                Layout.alignment: Qt.AlignHCenter
                text: root.picture ? root.picture.adres : ""
            }
            QQC2.Button {
                Layout.alignment: Qt.AlignHCenter
                icon.name: "window-close"
                text: Ui.Dil.t("Kapat")
                onClicked: card.close()
            }
        }
    }

    function listed() {
        const out = [];
        for (const k of kinds) {
            const all = names.filter(x => x.tur === k.tur);
            if (all.some(x => x.yer || x.ad)) {
                for (const x of all) {
                    out.push({ne: x.ne, ad: x.ad});
                }
            }
        }
        return out;
    }
    function save() {
        const body = {
            port: port.value, wifi: wifi.checked, usb: usb.checked, isi: heat.checked, adlar: listed(),
            guc: Number(supply.text) || 0, islemci: Number(cpuMost.text) || 0, ekran: Number(gpuMost.text) || 0, bellek: Number(memory.text) || 0,
            isik: [Number(yellow.text) || 0, Number(red.text) || 0]
        };
        h.api("POST", "/api/ayarlar", body, (v, status, said) => {
            if (!v) {
                root.message = said && said.hata ? said.hata : Ui.Dil.t("Kaydedilemedi");
                return;
            }
            h.config.port = port.value;
            root.changed = false;
            root.message = Ui.Dil.t("Kaydedildi; servis yeniden başladı.");
            again.start();
        });
    }
    function rename(no, text) {
        names.find(x => x.no === no).ad = text.trim();
        changed = true;
    }
    function move(no, by) {
        const x = names.find(y => y.no === no);
        const all = names.filter(y => y.tur === x.tur);
        const at = all.indexOf(x);
        const to = at + by;
        if (at < 0 || to < 0 || to >= all.length) {
            return;
        }
        all.splice(at, 1);
        all.splice(to, 0, x);
        for (const y of all) {
            y.yer = true;
        }
        names = names.filter(y => y.tur !== x.tur).concat(all);
        changed = true;
    }
    Timer {
        id: again
        interval: 2500
        onTriggered: {
            root.message = "";
            root.load();
        }
    }
    Component.onCompleted: load()

    footer: QQC2.Control {
        visible: root.changed || root.message !== ""
        padding: Kirigami.Units.largeSpacing
        background: Rectangle {
            color: Kirigami.Theme.backgroundColor
            Kirigami.Separator {
                anchors {
                    left: parent.left
                    right: parent.right
                    top: parent.top
                }
            }
        }
        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing
            QQC2.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: root.message !== "" ? root.message : Ui.Dil.t("Yazdıklarınız daha kaydedilmedi.")
            }
            QQC2.Button {
                icon.name: "document-save"
                text: Ui.Dil.t("Kaydet")
                highlighted: true
                enabled: root.loaded && root.changed
                onClicked: root.save()
            }
        }
    }

    component Note: QQC2.Label {
        Layout.maximumWidth: root.lineWidth
        wrapMode: Text.Wrap
        opacity: 0.75
        textFormat: Text.PlainText
    }
    component Part: QQC2.Label {
        Layout.maximumWidth: root.lineWidth
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        visible: text !== ""
    }
    component Watts: RowLayout {
        id: watts
        property alias text: field.text
        property alias placeholderText: field.placeholderText
        property string unit: "W"
        property int most: 3000
        QQC2.TextField {
            id: field
            Layout.preferredWidth: Kirigami.Units.gridUnit * 5
            enabled: root.loaded
            maximumLength: String(watts.most).length
            inputMethodHints: Qt.ImhDigitsOnly
            validator: IntValidator {
                bottom: 0
                top: watts.most
            }
            onTextEdited: root.changed = true
        }
        QQC2.Label {
            textFormat: Text.PlainText
            text: watts.unit
        }
    }

    Kirigami.FormLayout {
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: !root.reached
            type: Kirigami.MessageType.Warning
            text: Ui.Dil.t("Adareva'nın servisi çalışmıyor.")
            actions: Kirigami.Action {
                icon.name: "view-refresh"
                text: Ui.Dil.t("Yeniden başlat")
                onTriggered: h.run("systemctl --user restart adareva-sensors.service", () => again.restart())
            }
        }
        QQC2.Button {
            Kirigami.FormData.label: Ui.Dil.t("Kılavuz:")
            icon.name: "help-contents"
            text: Ui.Dil.t("Kullanım kılavuzu")
            onClicked: h.openGuide()
        }
        QQC2.SpinBox {
            id: port
            Kirigami.FormData.label: Ui.Dil.t("Port:")
            from: 1024
            to: 65535
            enabled: root.loaded
            textFromValue: (value, locale) => String(value)
            valueFromText: (text, locale) => Number(text)
            onValueModified: root.changed = true
        }
        Note {
            visible: root.door > 0 && root.door !== port.value && !root.changed
            text: Ui.Dil.t("Bu portu şu an başka bir program kullanıyor; panel şimdilik %1 numarada.").arg(root.door)
        }
        QQC2.CheckBox {
            id: usb
            Kirigami.FormData.label: "USB:"
            text: Ui.Dil.t("USB'ye takılı telefonda panel kendiliğinden açılsın")
            enabled: root.loaded
            onToggled: {
                root.save();
                if (checked) {
                    kurucu.acildi("usb");
                }
            }
        }
        RowLayout {
            visible: usb.checked && root.usbSays !== ""
            spacing: Kirigami.Units.largeSpacing
            Note {
                Layout.maximumWidth: root.lineWidth - (install.visible ? install.width + Kirigami.Units.largeSpacing : 0)
                text: kurucu.neden !== "" ? kurucu.neden : kurucu.kuruyor ? Ui.Dil.t("Kuruluyor… Sorulursa parolanızı girin.")
                    : root.usbState !== "adb-yok" ? root.usbSays
                    : root.justInstalled ? Ui.Dil.t("Kuruldu. Telefon aranıyor…") : Ui.Dil.t("Bunun için Google'ın adb aracı gerekiyor.")
            }
            QQC2.Button {
                id: install
                visible: root.usbState === "adb-yok" && !root.justInstalled
                enabled: !kurucu.kuruyor
                icon.name: "download"
                text: Ui.Dil.t("Kur")
                onClicked: kurucu.kur(["android-tools", "android-udev"])
            }
            Ui.PaketKurucu {
                id: kurucu
                visible: false
                api: h.api
                onBitti: tamam => {
                    root.justInstalled = tamam;
                    seen.restart();
                }
            }
            Timer {
                id: seen
                interval: 15000
                onTriggered: root.justInstalled = false
            }
        }
        QQC2.CheckBox {
            id: wifi
            Kirigami.FormData.label: "Wi-Fi:"
            text: Ui.Dil.t("Evdeki ağdaki cihazlar da açabilsin")
            enabled: root.loaded
            onToggled: {
                root.save();
                if (checked) {
                    duvarci.acildi("wifi");
                }
            }
        }
        ColumnLayout {
            visible: wifi.checked && root.lan !== ""
            spacing: Kirigami.Units.smallSpacing
            Note {
                text: Ui.Dil.t("Telefonun tarayıcısında: %1\nYeni bir cihaz bir kez kod girer.").arg(root.address)
            }
            RowLayout {
                spacing: Kirigami.Units.largeSpacing
                QQC2.Button {
                    id: copy
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 7
                    icon.name: copied.running ? "dialog-ok-apply" : "edit-copy"
                    text: copied.running ? Ui.Dil.t("Kopyalandı") : Ui.Dil.t("Kopyala")
                    onClicked: {
                        clip.text = root.address;
                        clip.selectAll();
                        clip.copy();
                        clip.text = "";
                        copied.restart();
                    }
                }
                QQC2.Button {
                    icon.name: "view-barcode-qr"
                    text: Ui.Dil.t("Karekod")
                    onClicked: root.showPicture()
                }
            }
            TextEdit {
                id: clip
                visible: false
                textFormat: TextEdit.PlainText
            }
            Timer {
                id: copied
                interval: 3000
            }
        }

        RowLayout {
            visible: wifi.checked && (duvarci.kuruyor || duvarci.neden !== "" || root.wall === "baska" || root.wall === "kapali" && root.devices.length === 0)
            spacing: Kirigami.Units.largeSpacing
            Note {
                Layout.maximumWidth: root.lineWidth - letIn.width - Kirigami.Units.largeSpacing
                text: duvarci.neden !== "" ? duvarci.neden : duvarci.kuruyor ? Ui.Dil.t("İzin veriliyor… Sorulursa parolanızı girin.") : Ui.Dil.t("Bu bilgisayarın güvenlik duvarı öteki cihazları içeri almıyor.")
            }
            QQC2.Button {
                id: letIn
                enabled: !duvarci.kuruyor
                icon.name: "security-medium"
                text: Ui.Dil.t("İzin ver")
                onClicked: duvarci.izinVer()
            }
            Ui.PaketKurucu {
                id: duvarci
                visible: false
                api: h.api
                onBitti: root.lookAtDevices()
            }
        }

        Item {
            visible: wifi.checked
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Wi-Fi'deki cihazlar")
        }
        RowLayout {
            visible: wifi.checked && root.code !== null
            spacing: Kirigami.Units.largeSpacing
            QQC2.Label {
                textFormat: Text.PlainText
                text: Ui.Dil.t("Yeni cihaz için kod:")
            }
            Kirigami.Heading {
                textFormat: Text.PlainText
                text: root.code ? root.code.rakamlar : ""
                color: Kirigami.Theme.linkColor
                font.weight: Font.Bold
                font.features: {"tnum": 1}
            }
            QQC2.Label {
                textFormat: Text.PlainText
                opacity: 0.7
                font.features: {"tnum": 1}
                text: root.code ? Math.floor(root.code.saniye / 60) + ":" + String(root.code.saniye % 60).padStart(2, "0") : ""
            }
        }
        Note {
            visible: wifi.checked && root.code === null
            text: Ui.Dil.t("Yeni bir cihazdan kod istenir. Kod burada ve adada yazar.")
        }
        ColumnLayout {
            visible: wifi.checked && root.devices.length > 0
            spacing: 0
            Repeater {
                model: root.devices
                RowLayout {
                    id: device
                    required property var modelData
                    spacing: Kirigami.Units.largeSpacing
                    Kirigami.Icon {
                        source: "smartphone"
                        Layout.preferredWidth: Kirigami.Units.iconSizes.small
                        Layout.preferredHeight: Kirigami.Units.iconSizes.small
                    }
                    QQC2.Label {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                        textFormat: Text.PlainText
                        text: device.modelData.ad
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        textFormat: Text.PlainText
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 10
                        opacity: 0.7
                        text: Ui.Dil.t("%1 tarihinden beri").arg(new Date(device.modelData.zaman * 1000).toLocaleDateString(Ui.Dil.yerel, "d MMMM yyyy"))
                        elide: Text.ElideRight
                    }
                    QQC2.ToolButton {
                        icon.name: "edit-delete-remove"
                        display: QQC2.AbstractButton.IconOnly
                        text: Ui.Dil.t("Bu cihazı unut: yeniden kod girmesi gerekir")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.text: text
                        onClicked: h.api("POST", "/api/cihazlar/unut", {anahtar: device.modelData.anahtar}, v => root.takeDevices(v))
                    }
                }
            }
        }
        Note {
            visible: wifi.checked
            text: root.devices.length ? Ui.Dil.t("Her cihaz, yalnız bu bilgisayarın gösterdiği kodu bir kez girer. Hepsi yalnız bakabilir.") : Ui.Dil.t("Henüz yok. Yukarıdaki adresi bir telefonda ya da tablette açın.")
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Bu bilgisayar")
        }
        Note {
            text: Ui.Dil.t("Kendisi bulur; şimdi ve bir şey değiştiğinde")
        }
        Part {
            Kirigami.FormData.label: Ui.Dil.t("İşlemci") + ":"
            text: root.found.cpu || ""
        }
        Part {
            Kirigami.FormData.label: Ui.Dil.t("Ekran kartı") + ":"
            text: [root.found.gpu || "", root.found.vram ? Math.round(root.found.vram) + " GB" : ""].filter(s => s).join(" · ")
        }
        Part {
            Kirigami.FormData.label: Ui.Dil.t("Bellek") + ":"
            text: [root.found.ram ? Math.round(root.found.ram) + " GB" : "", root.found.ramS || "", root.found.ramM || ""].filter(s => s).join(" · ")
        }
        Repeater {
            model: root.kinds.filter(k => k.tur !== "bellek")
            Part {
                required property var modelData
                Kirigami.FormData.label: modelData.ad + ":"
                text: root.names.filter(x => x.tur === modelData.tur && x.simdi).map(x => x.asil).join(", ")
            }
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Adlar ve sıra")
        }
        Note {
            text: Ui.Dil.t("Panelde göründüğü gibi. Boş bırakırsanız bulunan ad kalır.")
        }
        Note {
            visible: root.loaded && !root.names.some(x => x.tur === "fan" && x.simdi)
            text: Ui.Dil.t("Fanlar şu an okunamıyor. Bazı anakartlarda çekirdeğin bir ayarı gerekiyor: kurulum klasöründe \"bash kur.sh --fanlar\" gerekirse sorup ekler (BENIOKU.md → Fanlar).")
        }
        Repeater {
            model: root.kinds
            ColumnLayout {
                id: group
                required property var modelData
                readonly property var mine: root.names.filter(x => x.tur === modelData.tur)
                visible: mine.length > 0
                Kirigami.FormData.label: modelData.ad + ":"
                Kirigami.FormData.labelAlignment: Qt.AlignTop
                spacing: 0
                Repeater {
                    model: group.mine
                    RowLayout {
                        id: thing
                        required property var modelData
                        required property int index
                        ColumnLayout {
                            spacing: 0
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 11
                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: thing.modelData.asil
                                elide: Text.ElideRight
                                QQC2.ToolTip.visible: over.hovered
                                QQC2.ToolTip.text: thing.modelData.ne
                                HoverHandler {
                                    id: over
                                }
                            }
                            QQC2.Label {
                                Layout.fillWidth: true
                                visible: text !== ""
                                opacity: 0.65
                                font: Kirigami.Theme.smallFont
                                textFormat: Text.PlainText
                                text: [thing.modelData.simdi, thing.modelData.sigmadi ? Ui.Dil.t("panelde yeri yok") : ""].filter(s => s).join(" · ")
                                elide: Text.ElideRight
                            }
                        }
                        QQC2.TextField {
                            text: thing.modelData.ad
                            placeholderText: thing.modelData.asil
                            maximumLength: 40
                            enabled: root.loaded
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 10
                            onTextEdited: root.rename(thing.modelData.no, text)
                        }
                        QQC2.ToolButton {
                            icon.name: "arrow-up"
                            display: QQC2.AbstractButton.IconOnly
                            text: Ui.Dil.t("Yukarı taşı")
                            opacity: thing.index > 0 ? 1 : 0
                            enabled: thing.index > 0
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.text: text
                            onClicked: root.move(thing.modelData.no, -1)
                        }
                        QQC2.ToolButton {
                            icon.name: "arrow-down"
                            display: QQC2.AbstractButton.IconOnly
                            text: Ui.Dil.t("Aşağı taşı")
                            opacity: thing.index < group.mine.length - 1 ? 1 : 0
                            enabled: thing.index < group.mine.length - 1
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.text: text
                            onClicked: root.move(thing.modelData.no, 1)
                        }
                    }
                }
            }
        }

        Item {
            Kirigami.FormData.isSection: true
            Kirigami.FormData.label: Ui.Dil.t("Sınırlar")
        }
        Note {
            text: Ui.Dil.t("Çubukların dolduğu ve ışığın değiştiği yerler. Soluk sayılar kendiliğinden bulundu, kutu boşken onlar geçer. Güç kaynağınınkini hiçbir program okuyamaz, etiketinde yazar.")
        }
        Watts {
            id: cpuMost
            Kirigami.FormData.label: Ui.Dil.t("İşlemci, en çok:")
            placeholderText: root.found.cpuMax ? Math.round(root.found.cpuMax) : ""
        }
        Watts {
            id: gpuMost
            Kirigami.FormData.label: Ui.Dil.t("Ekran kartı, en çok:")
            placeholderText: root.found.gpuMax ? Math.round(root.found.gpuMax) : ""
        }
        Watts {
            id: memory
            Kirigami.FormData.label: Ui.Dil.t("Bellek hızı:")
            unit: "MT/s"
            most: 20000
            placeholderText: parseInt(root.found.ramS) || ""
        }
        Watts {
            id: supply
            Kirigami.FormData.label: Ui.Dil.t("Güç kaynağı:")
        }
        Watts {
            id: yellow
            Kirigami.FormData.label: Ui.Dil.t("Sarı ışık:")
            unit: "°C"
            placeholderText: root.usual[0]
        }
        Watts {
            id: red
            Kirigami.FormData.label: Ui.Dil.t("Kırmızı ışık:")
            unit: "°C"
            placeholderText: root.usual[1]
        }
        QQC2.CheckBox {
            id: heat
            Kirigami.FormData.label: Ui.Dil.t("Isı uyarısı:")
            enabled: root.loaded
            text: Ui.Dil.t("İşlemci ya da ekran kartı bir dakika kırmızıda kalınca haber ver")
            onToggled: root.changed = true
        }

        Item {
            Kirigami.FormData.isSection: true
        }
        QQC2.Button {
            icon.name: "internet-web-browser"
            text: Ui.Dil.t("Kurulum durumu")
            onClicked: Qt.openUrlExternally(h.service.sayfa + "/kurulum")
        }
    }
}
