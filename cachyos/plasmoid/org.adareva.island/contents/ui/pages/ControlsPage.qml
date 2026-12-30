import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import "../../code/tepsi.js" as Tepsi
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded
    readonly property real wantedHeight: content.implicitHeight + Kirigami.Units.smallSpacing * 2 + 2

    property real volume: -1
    property bool muted: false
    property bool micMuted: false
    property bool hasMic: false
    function readVolume() {
        if (volumeSlider.pressed) {
            return;
        }
        island.run("wpctl get-volume @DEFAULT_AUDIO_SINK@", (code, out) => {
            const m = out.match(/Volume:\s*([\d.]+)/);
            page.volume = code === 0 && m ? Number(m[1]) : -1;
            page.muted = out.includes("[MUTED]");
        });
        island.run("wpctl get-volume @DEFAULT_AUDIO_SOURCE@", (code, out) => {
            page.hasMic = code === 0 && /Volume:/.test(out);
            page.micMuted = out.includes("[MUTED]");
        });
    }
    Timer {
        id: volumeSet
        interval: 80
        property real value: 0
        onTriggered: page.island.run("wpctl set-volume @DEFAULT_AUDIO_SINK@ " + value.toFixed(2))
    }

    property var displays: []
    function readBrightness() {
        island.busGet("org.kde.ScreenBrightness", "/org/kde/ScreenBrightness", "org.kde.ScreenBrightness", "DisplaysDBusNames", names => {
            if (!Array.isArray(names)) {
                page.displays = [];
                return;
            }
            const out = [];
            let left = names.length;
            for (const n of names) {
                const path = "/org/kde/ScreenBrightness/" + n;
                const d = {ad: n, etiket: n, deger: 0, en: 100};
                out.push(d);
                island.busGet("org.kde.ScreenBrightness", path, "org.kde.ScreenBrightness.Display", "Label", v => {
                    d.etiket = v || n;
                    island.busGet("org.kde.ScreenBrightness", path, "org.kde.ScreenBrightness.Display", "MaxBrightness", m => {
                        d.en = m || 100;
                        island.busGet("org.kde.ScreenBrightness", path, "org.kde.ScreenBrightness.Display", "Brightness", b => {
                            d.deger = b || 0;
                            if (--left === 0) {
                                page.displays = out;
                            }
                        });
                    });
                });
            }
        });
    }
    function setBrightness(name, value) {
        brightnessSet.name = name;
        brightnessSet.value = Math.round(value);
        brightnessSet.restart();
    }
    Timer {
        id: brightnessSet
        interval: 120
        property string name
        property int value
        onTriggered: page.island.bus("org.kde.ScreenBrightness", "/org/kde/ScreenBrightness/" + name, "org.kde.ScreenBrightness.Display", "SetBrightness", "iu", [value, 0])
    }
    onShownChanged: {
        if (shown) {
            readBrightness();
        } else {
            unfold("");
            allNetworks = false;
        }
    }

    property bool wifi: false
    property bool hasWifi: false
    property bool bluetooth: false
    property bool hasBluetooth: false
    property bool nightLight: false
    property bool hasNightLight: false
    function readToggles() {
        island.run("LC_ALL=C nmcli -t -f WIFI-HW,WIFI general", (code, out) => {
            const says = out.trim().split(":");
            page.hasWifi = code === 0 && says[0] !== "missing";
            page.wifi = page.hasWifi && says[1] === "enabled";
        });
        island.busGet("org.bluez", "/org/bluez/hci0", "org.bluez.Adapter1", "Powered", v => {
            page.hasBluetooth = v !== null;
            page.bluetooth = v === true;
        }, true);
        island.busGet("org.kde.KWin", "/org/kde/KWin/NightLight", "org.kde.KWin.NightLight", "enabled", v => {
            page.hasNightLight = v !== null;
            page.nightLight = v === true;
        });
    }
    function refresh() {
        readVolume();
        readToggles();
        readAudio();
        readBluetoothDevices();
        readNetworks(false);
        readMode();
    }
    Timer {
        interval: 4000
        repeat: true
        running: page.shown
        triggeredOnStart: true
        onTriggered: page.refresh()
    }

    property var outputs: []
    property var inputs: []
    property var streams: []
    function readAudio() {
        island.run("pactl get-default-sink; echo ---; pactl -f json list sinks", (code, out) => {
            const at = out.indexOf("---");
            page.outputs = at < 0 ? [] : Tepsi.devices(out.slice(at + 3), out.slice(0, at).trim());
        });
        island.run("pactl get-default-source; echo ---; pactl -f json list sources", (code, out) => {
            const at = out.indexOf("---");
            page.inputs = at < 0 ? [] : Tepsi.devices(out.slice(at + 3), out.slice(0, at).trim());
        });
        if (!streamSet.running) {
            island.run("pactl -f json list sink-inputs", (code, out) => page.streams = code === 0 ? Tepsi.streams(out) : []);
        }
    }
    Timer {
        id: streamSet
        interval: 120
        property int no: -1
        property real value: 0
        onTriggered: page.island.run("pactl set-sink-input-volume " + no + " " + Math.round(value * 100) + "%")
    }

    readonly property var modes: [
        {id: "dengeli", ad: Ui.Dil.t("Dengeli"), simge: "battery-profile-balanced", ne: Ui.Dil.t("Her şey sizin ayarladığınız gibi")},
        {id: "oyun", ad: Ui.Dil.t("Oyun"), simge: "battery-profile-performance", ne: Ui.Dil.t("Tam güç; bildirimler ve videolar bekler")},
        {id: "is", ad: Ui.Dil.t("İş"), simge: "applications-office", ne: Ui.Dil.t("Masaüstündeki videolar durur, bildirimler gelir")},
        {id: "ekonomi", ad: Ui.Dil.t("Ekonomi"), simge: "battery-profile-powersave", ne: Ui.Dil.t("En az güç; videolar ve yalnız süs olanlar durur")}
    ]
    property string mode: ""
    property bool changing: false
    readonly property var modeNow: modes.find(m => m.id === mode) || modes[0]
    function readMode() {
        if (!changing) {
            island.api("GET", "/api/mod", null, v => {
                if (!page.changing) {
                    page.mode = v && v.mod ? v.mod : "";
                }
            });
        }
    }
    function setMode(id) {
        changing = true;
        mode = id;
        island.api("POST", "/api/mod", {mod: id}, () => {
            page.changing = false;
            page.readMode();
        });
    }

    property string listed: ""
    onListedChanged: readBluetoothDevices()
    function unfold(which) {
        listed = listed === which ? "" : which;
        asked = "";
        trouble = ({});
    }

    property var networks: []
    property bool allNetworks: false
    property bool lookingWifi: false
    property string joining: ""
    property string asked: ""
    property var trouble: ({})
    readonly property string joined: networks.length && networks[0].bagli ? networks[0].ad : ""
    function keyOf(n) {
        return (n.kilitli ? "k" : "a") + n.ad;
    }
    function readNetworks(look) {
        if (!wifi) {
            networks = [];
            return;
        }
        lookingWifi = lookingWifi || look;
        island.api("GET", "/api/wifi" + (look ? "?bak=1" : ""), null, v => {
            if (look) {
                page.lookingWifi = false;
            }
            if (v && Array.isArray(v.aglar) && page.asked === "") {
                page.networks = page.wifi ? v.aglar : [];
            }
        });
    }
    onWifiChanged: readNetworks(false)
    Timer {
        interval: 12000
        repeat: true
        triggeredOnStart: true
        running: page.shown && page.wifi && page.listed === "wifi" && page.joining === ""
        onTriggered: page.readNetworks(true)
    }
    function join(n, password) {
        if (n.ayardan && !n.bagli && !n.kayitli) {
            island.startCommand("kcmshell6 kcm_networkmanagement");
            return;
        }
        if (n.kilitli && !n.kayitli && !password) {
            trouble = ({});
            asked = keyOf(n);
            return;
        }
        trouble = ({});
        joining = keyOf(n);
        island.api("POST", "/api/wifi", n.bagli ? {kes: true} : {ad: n.ad, kilitli: n.kilitli, sifre: password || ""}, v => {
            const ok = !!v && v.tamam === true;
            page.joining = "";
            page.asked = !ok && !n.bagli && n.kilitli && !n.ayardan ? page.keyOf(n) : "";
            page.trouble = ok ? ({}) : {ne: page.keyOf(n), yazi: v && v.hata ? v.hata : Ui.Dil.t("Bağlanılamadı")};
            page.readNetworks(false);
        });
    }

    property var btDevices: []
    property var btAround: []
    property var btBusy: ({})
    property bool noScan: false
    function readBluetoothDevices() {
        if (!page.bluetooth) {
            page.btDevices = page.btAround = [];
            return;
        }
        island.run("busctl --system --json=short call org.bluez / org.freedesktop.DBus.ObjectManager GetManagedObjects", (code, out) => {
            page.btDevices = code === 0 ? Tepsi.bluetooth(out) : [];
            page.btAround = code === 0 && page.listed === "bluetooth" ? Tepsi.bluetooth(out, true) : [];
        });
    }
    onBluetoothChanged: readBluetoothDevices()
    property bool lookingBt: false
    readonly property bool scan: shown && bluetooth && listed === "bluetooth" && !noScan
    function lookAround() {
        if (!scan || lookingBt) {
            return;
        }
        lookingBt = true;
        island.run("command -v bluetoothctl >/dev/null || exit 127; exec bluetoothctl --timeout 20 scan on >/dev/null 2>&1 </dev/null", code => {
            page.lookingBt = false;
            page.noScan = code === 127;
            again.restart();
        });
    }
    onScanChanged: lookAround()
    Timer {
        id: again
        interval: 1000
        onTriggered: page.lookAround()
    }
    function deviceDo(d, commands, wrong) {
        const b = Object.assign({}, btBusy);
        b[d.yol] = true;
        btBusy = b;
        trouble = ({});
        island.run(commands, code => {
            const after = Object.assign({}, page.btBusy);
            delete after[d.yol];
            page.btBusy = after;
            if (code !== 0) {
                page.trouble = {ne: d.yol, yazi: wrong};
            }
            page.readBluetoothDevices();
        });
    }
    function toggleDevice(d) {
        deviceDo(d, "busctl --system -- call org.bluez " + island.sq(d.yol) + " org.bluez.Device1 " + (d.bagli ? "Disconnect" : "Connect"), Ui.Dil.t("Bağlanılamadı: aygıt açık ve yakında mı?"));
    }
    function pairDevice(d) {
        const at = "org.bluez " + island.sq(d.yol) + " org.bluez.Device1 ";
        deviceDo(d, "busctl --system --timeout=60 -- call " + at + "Pair && busctl --system -- set-property " + at + "Trusted b true && { busctl --system -- call " + at + "Connect; true; }",
            Ui.Dil.t("Eşleştirilemedi: aygıt eşleştirme kipinde mi?"));
    }

    property var phones: []
    function readPhones() {
        island.run("kdeconnect-cli -a --id-name-only", (code, out) => {
            const list = code === 0 ? Tepsi.phones(out) : [];
            page.phones = list;
            for (const ph of list) {
                const path = "/modules/kdeconnect/devices/" + ph.id + "/battery";
                island.run("busctl --user --json=short -- get-property org.kde.kdeconnect " + island.sq(path) + " org.kde.kdeconnect.device.battery charge isCharging", (c, o) => {
                    const lines = o.split("\n").map(l => {
                        try {
                            return JSON.parse(l).data;
                        } catch (e) {
                            return undefined;
                        }
                    });
                    if (c === 0 && typeof lines[0] === "number") {
                        page.phones = page.phones.map(p => p.id === ph.id ? Object.assign({}, p, {pil: lines[0], sarj: lines[1] === true}) : p);
                    }
                });
            }
        });
    }
    function phoneDo(ph, what) {
        island.run("kdeconnect-cli -d " + island.sq(ph.id) + " --" + what);
    }

    property var commands: []
    readonly property var settingsLinks: [
        {ad: Ui.Dil.t("Ekran düzeni"), simge: "preferences-desktop-display", komut: "kcmshell6 kcm_kscreen"},
        {ad: Ui.Dil.t("Ağ"), simge: "preferences-system-network", komut: "kcmshell6 kcm_networkmanagement"},
        {ad: Ui.Dil.t("Ses"), simge: "audio-volume-high", komut: "kcmshell6 kcm_pulseaudio"},
        {ad: "Bluetooth", simge: "preferences-system-bluetooth", komut: "kcmshell6 kcm_bluetooth"},
        {ad: Ui.Dil.t("Yazıcılar"), simge: "printer", komut: "kcmshell6 kcm_printer_manager"},
        {ad: Ui.Dil.t("Güç"), simge: "preferences-system-power-management", komut: "kcmshell6 kcm_powerdevilprofilesconfig"},
        {ad: Ui.Dil.t("Güncellemeler"), simge: "system-software-update", komut: "plasma-discover --mode update"},
        {ad: Ui.Dil.t("Bilgi Merkezi"), simge: "hwinfo", komut: "kinfocenter"},
        {ad: Ui.Dil.t("Sistem Ayarları"), simge: "systemsettings", komut: "systemsettings"}
    ]
    Component.onCompleted: island.run("for c in kcmshell6 plasma-discover kinfocenter systemsettings kdeconnect-cli; do command -v \"$c\" >/dev/null 2>&1 && echo \"$c\"; done", (code, out) => {
        page.commands = out.split("\n").filter(s => s !== "");
        if (page.shown && page.commands.includes("kdeconnect-cli")) {
            page.readPhones();
        }
    })
    readonly property var links: settingsLinks.filter(l => commands.includes(l.komut.split(" ")[0]))

    Timer {
        interval: 10000
        repeat: true
        running: page.shown
        triggeredOnStart: true
        onTriggered: {
            if (page.commands.includes("kdeconnect-cli")) {
                page.readPhones();
            }
        }
    }

    component Tile: Rectangle {
        id: tile
        property string icon
        property string title
        property string note: ""
        property bool on: false
        property bool available: true
        property bool folds: false
        property bool unfolded: false
        property bool foldsOff: false
        signal clicked
        signal fold
        readonly property bool tight: width < Kirigami.Units.gridUnit * 8
        readonly property bool arrow: folds && (on || foldsOff)
        Layout.fillWidth: true
        Layout.preferredHeight: Math.round(Kirigami.Units.gridUnit * 2.5)
        radius: Kirigami.Units.cornerRadius * 2
        opacity: available ? 1 : 0.45
        color: on ? Qt.rgba(0.18, 0.9, 0.9, 0.22) : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, hoverTile.hovered ? 0.12 : 0.06)
        border.color: on ? "#2ee6e6" : "transparent"
        border.width: on ? 1 : 0
        RowLayout {
            anchors.fill: parent
            anchors.margins: tile.tight ? Kirigami.Units.smallSpacing * 1.5 : Kirigami.Units.largeSpacing
            Kirigami.Icon {
                source: tile.icon
                Layout.preferredWidth: tile.tight ? Kirigami.Units.iconSizes.smallMedium : Kirigami.Units.iconSizes.medium
                Layout.preferredHeight: Layout.preferredWidth
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    Layout.rightMargin: tile.arrow && !tile.tight ? foldButton.width : 0
                    text: tile.title
                    font.weight: Font.Bold
                    fontSizeMode: Text.HorizontalFit
                    minimumPixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                    elide: Text.ElideRight
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    Layout.rightMargin: tile.arrow ? foldButton.width : 0
                    text: tile.note !== "" ? tile.note : (tile.available ? (tile.on ? Ui.Dil.t("Açık") : Ui.Dil.t("Kapalı")) : Ui.Dil.t("Yok"))
                    opacity: 0.7
                    elide: Text.ElideRight
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                }
            }
        }
        Rectangle {
            id: foldButton
            visible: tile.arrow
            width: Math.round(Kirigami.Units.gridUnit * (tile.tight ? 1.15 : 1.4))
            height: width
            anchors.right: parent.right
            anchors.rightMargin: Kirigami.Units.smallSpacing
            y: tile.tight ? parent.height - height - 3 : (parent.height - height) / 2
            radius: height / 2
            color: Qt.alpha(Kirigami.Theme.textColor, hoverFold.hovered ? 0.22 : 0.1)
            Accessible.role: Accessible.Button
            Accessible.name: tile.unfolded ? Ui.Dil.t("Listeyi kapat") : Ui.Dil.t("Listeyi aç")
            Kirigami.Icon {
                anchors.centerIn: parent
                width: Kirigami.Units.iconSizes.small
                height: width
                source: tile.unfolded ? "arrow-up" : "arrow-down"
            }
            HoverHandler {
                id: hoverFold
                cursorShape: Qt.PointingHandCursor
            }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: tile.fold()
            }
            QQC2.ToolTip.text: Accessible.name
            QQC2.ToolTip.visible: hoverFold.hovered && !tile.unfolded
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        HoverHandler {
            id: hoverTile
            cursorShape: tile.available ? Qt.PointingHandCursor : Qt.ArrowCursor
        }
        TapHandler {
            enabled: tile.available
            onTapped: tile.clicked()
        }
    }

    component Caption: PlasmaComponents.Label {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.smallSpacing
        opacity: 0.65
        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.65)
        font.weight: Font.Bold
    }
    component Device: ColumnLayout {
        id: device
        required property var modelData
        property bool fresh: false
        signal pressed
        readonly property bool busy: !!page.btBusy[modelData.yol]
        Layout.fillWidth: true
        spacing: 1
        RowLayout {
            Layout.fillWidth: true
            Kirigami.Icon {
                source: device.modelData.simge
                fallback: "bluetooth"
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                Layout.leftMargin: Kirigami.Units.smallSpacing
                opacity: device.modelData.bagli ? 1 : 0.6
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: device.modelData.ad + (device.modelData.pil !== undefined ? "  " + Ui.Dil.yuzde(device.modelData.pil) : "")
                elide: Text.ElideRight
                font.weight: device.modelData.bagli ? Font.Bold : Font.Normal
            }
            PlasmaComponents.Button {
                enabled: !device.busy
                text: device.busy ? "…" : device.fresh ? Ui.Dil.t("Eşleştir") : device.modelData.bagli ? Ui.Dil.t("Bağlantıyı kes") : Ui.Dil.t("Bağlan")
                onClicked: device.pressed()
            }
        }
        Hint {
            visible: page.trouble.ne === device.modelData.yol
            text: page.trouble.yazi || ""
            color: Kirigami.Theme.neutralTextColor
            opacity: 1
        }
    }
    component Hint: PlasmaComponents.Label {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.smallSpacing
        wrapMode: Text.Wrap
        opacity: 0.7
        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
    }
    component Chip: Rectangle {
        id: chip
        property string icon
        property string title
        signal clicked
        implicitWidth: chipRow.implicitWidth + Kirigami.Units.largeSpacing * 2
        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.8)
        radius: height / 2
        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, chipHover.hovered ? 0.13 : 0.06)
        RowLayout {
            id: chipRow
            anchors.centerIn: parent
            spacing: Kirigami.Units.smallSpacing
            Kirigami.Icon {
                source: chip.icon
                fallback: "application-x-executable"
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: chip.title
            }
        }
        HoverHandler {
            id: chipHover
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            onTapped: chip.clicked()
        }
    }

    Flickable {
        id: scroll
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        contentHeight: content.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        PlasmaComponents.ScrollBar.vertical: PlasmaComponents.ScrollBar {}

        ColumnLayout {
            id: content
            width: scroll.width - Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing

            Item {
                id: columns
                Layout.fillWidth: true
                implicitHeight: Math.max(leftColumn.implicitHeight, rightColumn.implicitHeight)
                readonly property real gap: Kirigami.Units.largeSpacing * 2
                readonly property real half: (width - gap) / 2

                ColumnLayout {
                    id: leftColumn
                    width: columns.half
                    spacing: Kirigami.Units.smallSpacing

                    Caption {
                        text: Ui.Dil.t("SES")
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        PlasmaComponents.ToolButton {
                            icon.name: page.muted || page.volume === 0 ? "audio-volume-muted" : "audio-volume-high"
                            enabled: page.volume >= 0
                            onClicked: page.island.run("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle", () => page.readVolume())
                            QQC2.ToolTip.text: page.muted ? Ui.Dil.t("Sesi aç") : Ui.Dil.t("Sesi kapat")
                            QQC2.ToolTip.visible: hovered
                        }
                        PlasmaComponents.Slider {
                            id: volumeSlider
                            Layout.fillWidth: true
                            from: 0
                            to: 1
                            stepSize: 0.01
                            enabled: page.volume >= 0
                            value: Math.max(0, Math.min(1, page.volume))
                            onMoved: {
                                volumeSet.value = value;
                                volumeSet.restart();
                            }
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 2.2
                            text: page.volume >= 0 ? Ui.Dil.yuzde(Math.round(volumeSlider.value * 100)) : "–"
                        }
                        PlasmaComponents.ToolButton {
                            visible: page.hasMic
                            icon.name: page.micMuted ? "microphone-sensitivity-muted" : "microphone-sensitivity-high"
                            onClicked: page.island.run("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle", () => page.readVolume())
                            QQC2.ToolTip.text: page.micMuted ? Ui.Dil.t("Mikrofonu aç") : Ui.Dil.t("Mikrofonu kapat")
                            QQC2.ToolTip.visible: hovered
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        visible: page.outputs.length > 1
                        Kirigami.Icon {
                            source: "audio-speakers"
                            Layout.preferredWidth: Kirigami.Units.iconSizes.small
                            Layout.preferredHeight: Kirigami.Units.iconSizes.small
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                        }
                        PlasmaComponents.ComboBox {
                            Layout.fillWidth: true
                            model: page.outputs.map(d => d.etiket)
                            currentIndex: page.outputs.findIndex(d => d.varsayilan)
                            onActivated: index => page.island.run("pactl set-default-sink " + page.island.sq(page.outputs[index].ad), () => page.readAudio())
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        visible: page.inputs.length > 1
                        Kirigami.Icon {
                            source: "audio-input-microphone"
                            Layout.preferredWidth: Kirigami.Units.iconSizes.small
                            Layout.preferredHeight: Kirigami.Units.iconSizes.small
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                        }
                        PlasmaComponents.ComboBox {
                            Layout.fillWidth: true
                            model: page.inputs.map(d => d.etiket)
                            currentIndex: page.inputs.findIndex(d => d.varsayilan)
                            onActivated: index => page.island.run("pactl set-default-source " + page.island.sq(page.inputs[index].ad), () => page.readAudio())
                        }
                    }
                    Repeater {
                        model: page.streams
                        RowLayout {
                            id: stream
                            required property var modelData
                            Layout.fillWidth: true
                            PlasmaComponents.ToolButton {
                                icon.name: stream.modelData.sessiz ? "audio-volume-muted" : stream.modelData.simge
                                onClicked: page.island.run("pactl set-sink-input-mute " + stream.modelData.no + " toggle", () => page.readAudio())
                                QQC2.ToolTip.text: (stream.modelData.sessiz ? Ui.Dil.t("Sesini aç: %1") : Ui.Dil.t("Sesini kapat: %1")).arg(stream.modelData.ad)
                                QQC2.ToolTip.visible: hovered
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                PlasmaComponents.Label {
                                    textFormat: Text.PlainText
                                    Layout.fillWidth: true
                                    text: stream.modelData.ad + (stream.modelData.ne ? " · " + stream.modelData.ne : "")
                                    elide: Text.ElideRight
                                    opacity: 0.8
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                                }
                                PlasmaComponents.Slider {
                                    Layout.fillWidth: true
                                    from: 0
                                    to: 1
                                    stepSize: 0.01
                                    value: Math.min(1, stream.modelData.ses)
                                    onMoved: {
                                        streamSet.no = stream.modelData.no;
                                        streamSet.value = value;
                                        streamSet.restart();
                                    }
                                }
                            }
                        }
                    }

                    Caption {
                        visible: page.displays.length > 0
                        text: Ui.Dil.t("PARLAKLIK")
                    }
                    Repeater {
                        model: page.displays
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            Kirigami.Icon {
                                source: "brightness-high"
                                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                                Layout.leftMargin: Kirigami.Units.smallSpacing
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.preferredWidth: Kirigami.Units.gridUnit * 5
                                text: modelData.etiket
                                elide: Text.ElideRight
                                opacity: 0.8
                            }
                            PlasmaComponents.Slider {
                                Layout.fillWidth: true
                                from: 0
                                to: modelData.en
                                value: modelData.deger
                                onMoved: page.setBrightness(modelData.ad, value)
                            }
                        }
                    }
                    Caption {
                        visible: page.links.length > 0
                        text: Ui.Dil.t("AYARLAR")
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing
                        Repeater {
                            model: page.links
                            Chip {
                                required property var modelData
                                icon: modelData.simge
                                title: modelData.ad
                                onClicked: page.island.startCommand(modelData.komut)
                            }
                        }
                    }
                }

                ColumnLayout {
                    id: rightColumn
                    x: columns.half + columns.gap
                    width: columns.half
                    spacing: Kirigami.Units.smallSpacing

                    GridLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: Kirigami.Units.smallSpacing
                        columns: 2
                        rowSpacing: Kirigami.Units.smallSpacing
                        columnSpacing: Kirigami.Units.smallSpacing
                        Tile {
                            icon: "network-wireless"
                            title: "Wi-Fi"
                            note: page.wifi ? page.joined : ""
                            on: page.wifi
                            available: page.hasWifi
                            folds: true
                            unfolded: page.listed === "wifi"
                            onFold: page.unfold("wifi")
                            onClicked: {
                                page.listed = page.wifi ? "" : "wifi";
                                page.asked = "";
                                page.island.run("nmcli radio wifi " + (page.wifi ? "off" : "on"), () => page.readToggles());
                            }
                        }
                        Tile {
                            icon: "preferences-system-bluetooth"
                            title: "Bluetooth"
                            note: page.bluetooth && page.btDevices.length && page.btDevices[0].bagli ? page.btDevices[0].ad : ""
                            on: page.bluetooth
                            available: page.hasBluetooth
                            folds: true
                            unfolded: page.listed === "bluetooth"
                            onFold: page.unfold("bluetooth")
                            onClicked: {
                                page.listed = page.bluetooth ? "" : "bluetooth";
                                page.island.run("busctl --system set-property org.bluez /org/bluez/hci0 org.bluez.Adapter1 Powered b " + (page.bluetooth ? "false" : "true"), () => page.readToggles());
                            }
                        }
                        Tile {
                            icon: page.nightLight ? "redshift-status-on" : "redshift-status-off"
                            title: Ui.Dil.t("Gece ışığı")
                            on: page.nightLight
                            available: page.hasNightLight
                            onClicked: page.island.run("kwriteconfig6 --notify --file kwinrc --group NightColor --key Active " + (page.nightLight ? "false" : "true"), () => {
                                page.nightLight = !page.nightLight;
                                later.restart();
                            })
                        }
                        Tile {
                            icon: page.island.doNotDisturb ? "notifications-disabled" : "notifications"
                            title: Ui.Dil.t("Rahatsız etme")
                            on: page.island.doNotDisturb
                            onClicked: page.island.setDoNotDisturb(!page.island.doNotDisturb)
                        }
                        Tile {
                            Layout.columnSpan: 2
                            icon: page.modeNow.simge
                            title: Ui.Dil.t("Mod")
                            note: page.mode === "" ? "" : page.modeNow.ad
                            on: page.mode !== "" && page.mode !== "dengeli"
                            available: page.mode !== ""
                            folds: available
                            foldsOff: true
                            unfolded: page.listed === "mod"
                            onFold: page.unfold("mod")
                            onClicked: page.unfold("mod")
                        }
                        Tile {
                            icon: "system-lock-screen"
                            title: Ui.Dil.t("Ekranı kilitle")
                            note: Ui.Dil.t("Kilitler")
                            onClicked: {
                                page.island.expanded = false;
                                page.island.bus("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver", "Lock");
                            }
                        }
                        Tile {
                            icon: "system-suspend"
                            title: Ui.Dil.t("Uyku")
                            note: Ui.Dil.t("Bilgisayarı uyutur")
                            onClicked: {
                                page.island.expanded = false;
                                page.island.run("systemctl suspend");
                            }
                        }
                    }

                    Repeater {
                        model: page.listed === "mod" && page.mode !== "" ? page.modes : []
                        Rectangle {
                            id: modeRow
                            required property var modelData
                            readonly property bool here: modelData.id === page.mode
                            Layout.fillWidth: true
                            implicitHeight: modeLine.implicitHeight + Kirigami.Units.smallSpacing * 2
                            radius: Kirigami.Units.cornerRadius * 2
                            color: here ? Qt.rgba(0.18, 0.9, 0.9, 0.16) : Qt.alpha(Kirigami.Theme.textColor, overMode.hovered ? 0.12 : 0.04)
                            Accessible.role: Accessible.RadioButton
                            Accessible.name: modelData.ad
                            Accessible.checked: here
                            RowLayout {
                                id: modeLine
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.leftMargin: Kirigami.Units.largeSpacing
                                anchors.rightMargin: Kirigami.Units.smallSpacing
                                spacing: Kirigami.Units.largeSpacing
                                Kirigami.Icon {
                                    source: modeRow.modelData.simge
                                    Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                                    Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 0
                                    PlasmaComponents.Label {
                                        textFormat: Text.PlainText
                                        Layout.fillWidth: true
                                        text: modeRow.modelData.ad
                                        font.weight: Font.Bold
                                        elide: Text.ElideRight
                                    }
                                    PlasmaComponents.Label {
                                        textFormat: Text.PlainText
                                        Layout.fillWidth: true
                                        text: modeRow.modelData.ne
                                        wrapMode: Text.Wrap
                                        opacity: 0.7
                                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                                    }
                                }
                                Kirigami.Icon {
                                    visible: modeRow.here
                                    source: "checkmark"
                                    Layout.preferredWidth: Kirigami.Units.iconSizes.small
                                    Layout.preferredHeight: Kirigami.Units.iconSizes.small
                                }
                            }
                            HoverHandler {
                                id: overMode
                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                onTapped: page.setMode(modeRow.modelData.id)
                            }
                        }
                    }

                    Caption {
                        visible: page.wifi && page.listed === "wifi"
                        text: Ui.Dil.t("WI-FI AĞLARI")
                    }
                    Hint {
                        visible: page.wifi && page.listed === "wifi" && page.networks.length === 0
                        text: page.lookingWifi ? Ui.Dil.t("Aranıyor…") : Ui.Dil.t("Çevrede ağ bulunamadı")
                    }
                    Repeater {
                        model: page.wifi && page.listed === "wifi" ? page.networks.slice(0, page.allNetworks ? 40 : 6) : []
                        ColumnLayout {
                            id: net
                            required property var modelData
                            readonly property string key: page.keyOf(modelData)
                            readonly property bool busy: page.joining === key
                            readonly property bool asks: page.asked === key && !busy
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing
                            RowLayout {
                                Layout.fillWidth: true
                                Kirigami.Icon {
                                    source: "network-wireless-" + [0, 40, 60, 80, 100][net.modelData.guc] + (net.modelData.kilitli ? "-locked" : "")
                                    fallback: "network-wireless"
                                    Layout.preferredWidth: Kirigami.Units.iconSizes.small
                                    Layout.preferredHeight: Kirigami.Units.iconSizes.small
                                    Layout.leftMargin: Kirigami.Units.smallSpacing
                                }
                                PlasmaComponents.Label {
                                    textFormat: Text.PlainText
                                    Layout.fillWidth: true
                                    text: net.modelData.ad
                                    elide: Text.ElideRight
                                    font.weight: net.modelData.bagli ? Font.Bold : Font.Normal
                                }
                                PlasmaComponents.Button {
                                    visible: !net.asks
                                    enabled: page.joining === ""
                                    text: net.busy ? "…" : net.modelData.bagli ? Ui.Dil.t("Bağlantıyı kes") : net.modelData.ayardan && !net.modelData.kayitli ? Ui.Dil.t("Ayarlarda aç") : Ui.Dil.t("Bağlan")
                                    onClicked: page.join(net.modelData, "")
                                }
                            }
                            RowLayout {
                                visible: net.asks
                                Layout.fillWidth: true
                                Layout.leftMargin: Kirigami.Units.smallSpacing
                                PlasmaComponents.TextField {
                                    id: password
                                    Layout.fillWidth: true
                                    placeholderText: Ui.Dil.t("Wi-Fi şifresi")
                                    echoMode: shown.checked ? TextInput.Normal : TextInput.Password
                                    inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                                    onVisibleChanged: {
                                        text = "";
                                        if (visible) {
                                            forceActiveFocus();
                                        }
                                    }
                                    onAccepted: if (text !== "") page.join(net.modelData, text)
                                    Keys.onEscapePressed: page.asked = ""
                                }
                                PlasmaComponents.ToolButton {
                                    id: shown
                                    checkable: true
                                    icon.name: checked ? "password-show-off" : "password-show-on"
                                    QQC2.ToolTip.text: Ui.Dil.t("Şifreyi göster")
                                    QQC2.ToolTip.visible: hovered
                                }
                                PlasmaComponents.Button {
                                    text: Ui.Dil.t("Bağlan")
                                    enabled: password.text !== ""
                                    onClicked: page.join(net.modelData, password.text)
                                }
                            }
                            Hint {
                                visible: page.trouble.ne === net.key
                                text: page.trouble.yazi || ""
                                color: Kirigami.Theme.neutralTextColor
                                opacity: 1
                            }
                        }
                    }
                    Chip {
                        visible: page.wifi && page.listed === "wifi" && !page.allNetworks && page.networks.length > 6
                        icon: "arrow-down"
                        title: Ui.Dil.t("%1 ağ daha").arg(page.networks.length - 6)
                        onClicked: page.allNetworks = true
                    }

                    Caption {
                        visible: page.bluetooth && page.btDevices.length > 0
                        text: Ui.Dil.t("BLUETOOTH AYGITLARI")
                    }
                    Repeater {
                        model: page.bluetooth ? page.btDevices : []
                        Device {
                            onPressed: page.toggleDevice(modelData)
                        }
                    }
                    Caption {
                        visible: page.bluetooth && page.listed === "bluetooth"
                        text: Ui.Dil.t("ÇEVREDEKİ AYGITLAR")
                    }
                    Hint {
                        visible: page.bluetooth && page.listed === "bluetooth" && page.btAround.length === 0 && !page.noScan
                        text: Ui.Dil.t("Aranıyor… Aygıtı eşleştirme kipine al.")
                    }
                    Repeater {
                        model: page.bluetooth && page.listed === "bluetooth" ? page.btAround.slice(0, 12) : []
                        Device {
                            fresh: true
                            onPressed: page.pairDevice(modelData)
                        }
                    }
                    Chip {
                        visible: page.bluetooth && page.listed === "bluetooth" && page.noScan
                        icon: "preferences-system-bluetooth"
                        title: Ui.Dil.t("Ayarlarda aç")
                        onClicked: page.island.startCommand("kcmshell6 kcm_bluetooth")
                    }

                    Caption {
                        visible: page.phones.length > 0
                        text: Ui.Dil.t("TELEFON (KDE CONNECT)")
                    }
                    Repeater {
                        model: page.phones
                        RowLayout {
                            id: phone
                            required property var modelData
                            Layout.fillWidth: true
                            Kirigami.Icon {
                                source: "smartphone"
                                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                                Layout.leftMargin: Kirigami.Units.smallSpacing
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: phone.modelData.ad + (phone.modelData.pil !== undefined ? "  " + Ui.Dil.yuzde(phone.modelData.pil) + (phone.modelData.sarj ? " ⚡" : "") : "")
                                elide: Text.ElideRight
                            }
                            PlasmaComponents.ToolButton {
                                icon.name: "irc-voice"
                                onClicked: page.phoneDo(phone.modelData, "ring")
                                QQC2.ToolTip.text: Ui.Dil.t("Telefonu çaldır (bul)")
                                QQC2.ToolTip.visible: hovered
                            }
                            PlasmaComponents.ToolButton {
                                icon.name: "dialog-messages"
                                onClicked: page.phoneDo(phone.modelData, "ping")
                                QQC2.ToolTip.text: Ui.Dil.t("Telefona dürtme gönder")
                                QQC2.ToolTip.visible: hovered
                            }
                            PlasmaComponents.ToolButton {
                                readonly property var app: page.island.appById("org.kde.kdeconnect.app")
                                visible: app !== null
                                icon.name: "kdeconnect"
                                onClicked: page.island.launchApp("org.kde.kdeconnect.app")
                                QQC2.ToolTip.text: Ui.Dil.t("KDE Connect'i aç")
                                QQC2.ToolTip.visible: hovered
                            }
                        }
                    }
                }
            }
        }
    }
    Timer {
        id: later
        interval: 1500
        onTriggered: page.readToggles()
    }
}
