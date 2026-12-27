import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property bool shown: visible && island.expanded

    property var place: null
    property var report: null
    property string weatherError: ""
    property bool asking: false
    readonly property var days: Ui.Dil.en ? ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] : ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"]

    function sky(code, day) {
        const c = Number(code);
        if (c === 0) {
            return [Ui.Dil.t("Açık¦hava"), day ? "weather-clear" : "weather-clear-night"];
        }
        if (c <= 2) {
            return [c === 1 ? Ui.Dil.t("Az bulutlu") : Ui.Dil.t("Parçalı bulutlu"), day ? "weather-few-clouds" : "weather-few-clouds-night"];
        }
        if (c === 3) {
            return [Ui.Dil.t("Kapalı¦hava"), "weather-overcast"];
        }
        if (c === 45 || c === 48) {
            return [Ui.Dil.t("Sisli"), "weather-fog"];
        }
        if (c >= 51 && c <= 57) {
            return [Ui.Dil.t("Çiseliyor"), "weather-showers-scattered"];
        }
        if ((c >= 61 && c <= 67) || (c >= 80 && c <= 82)) {
            return [Ui.Dil.t("Yağmurlu"), "weather-showers"];
        }
        if ((c >= 71 && c <= 77) || c === 85 || c === 86) {
            return [Ui.Dil.t("Karlı"), "weather-snow"];
        }
        if (c >= 95) {
            return [Ui.Dil.t("Fırtına"), "weather-storm"];
        }
        return ["", "weather-clouds"];
    }
    function get(url, cb) {
        const x = new XMLHttpRequest();
        x.onreadystatechange = function () {
            if (x.readyState !== XMLHttpRequest.DONE) {
                return;
            }
            let v = null;
            try {
                v = JSON.parse(x.responseText);
            } catch (e) {}
            cb(x.status === 200 ? v : null);
        };
        x.open("GET", url);
        x.send();
    }
    function findPlace(name) {
        if (!name.trim()) {
            return;
        }
        asking = true;
        weatherError = "";
        get("https://geocoding-api.open-meteo.com/v1/search?count=1&language=tr&format=json&name=" + encodeURIComponent(name.trim()), v => {
            asking = false;
            const r = v && v.results && v.results[0];
            if (!v) {
                weatherError = Ui.Dil.t("İnternete ulaşılamadı");
                return;
            }
            if (!r) {
                weatherError = Ui.Dil.t("Böyle bir yer bulunamadı");
                return;
            }
            place = {yer: name.trim(), ad: r.name, ulke: r.country_code || "", enlem: r.latitude, boylam: r.longitude};
            island.keep("hava", place);
            fetchWeather();
        });
    }
    function fetchWeather() {
        if (!place) {
            return;
        }
        asking = true;
        get("https://api.open-meteo.com/v1/forecast?latitude=" + Number(place.enlem).toFixed(2) + "&longitude=" + Number(place.boylam).toFixed(2) + "&current=temperature_2m,apparent_temperature,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=4", v => {
            asking = false;
            if (!v || !v.current) {
                weatherError = Ui.Dil.t("Hava durumu alınamadı");
                return;
            }
            weatherError = "";
            report = v;
        });
    }
    Timer {
        interval: 30 * 60 * 1000
        repeat: true
        running: page.shown && page.place !== null
        onTriggered: page.fetchWeather()
    }

    property var drives: []
    function fetchDrives() {
        island.api("GET", "/api/diskler", null, v => page.drives = v ? v.diskler : []);
    }
    Timer {
        interval: 30000
        repeat: true
        running: page.shown
        triggeredOnStart: true
        onTriggered: page.fetchDrives()
    }
    function size(bytes) {
        const gb = bytes / 1073741824;
        return gb >= 1000 ? (gb / 1024).toLocaleString(Ui.Dil.yerel, "f", 1) + " TB" : Math.round(gb) + " GB";
    }

    function loadPlace() {
        island.loadKept("hava", v => {
            if (v && v.enlem !== undefined && JSON.stringify(v) !== JSON.stringify(place)) {
                place = v;
                fetchWeather();
            }
        });
    }
    Component.onCompleted: loadPlace()
    onShownChanged: {
        if (shown) {
            loadPlace();
        }
        if (shown && island.timerDone) {
            island.timerDone = false;
        }
    }

    component Box: Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        radius: Kirigami.Units.cornerRadius * 2
        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)
    }
    component Caption: PlasmaComponents.Label {
        textFormat: Text.PlainText
        opacity: 0.65
        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
        font.weight: Font.Bold
    }

    readonly property real wantedHeight: Math.max(weatherColumn.implicitHeight, diskColumn.implicitHeight, timerColumn.implicitHeight) + Kirigami.Units.largeSpacing * 2 + Kirigami.Units.smallSpacing * 2 + 2

    RowLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        Box {
            Layout.preferredWidth: 3
            ColumnLayout {
                id: weatherColumn
                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing
                RowLayout {
                    Layout.fillWidth: true
                    Caption {
                        Layout.fillWidth: true
                        text: page.place ? Ui.Dil.buyuk(Ui.Dil.t("HAVA") + " · " + page.place.ad) : Ui.Dil.t("HAVA DURUMU")
                        elide: Text.ElideRight
                    }
                    PlasmaComponents.ToolButton {
                        visible: page.place !== null
                        icon.name: "document-edit"
                        icon.width: Kirigami.Units.iconSizes.small
                        icon.height: Kirigami.Units.iconSizes.small
                        onClicked: {
                            page.place = null;
                            page.report = null;
                        }
                        QQC2.ToolTip.text: Ui.Dil.t("Yeri değiştir")
                        QQC2.ToolTip.visible: hovered
                    }
                }
                ColumnLayout {
                    visible: page.place === null
                    Layout.fillWidth: true
                    PlasmaComponents.TextField {
                        id: placeField
                        Layout.fillWidth: true
                        placeholderText: Ui.Dil.t("Şehir (ör. İstanbul)")
                        onAccepted: page.findPlace(text)
                    }
                    PlasmaComponents.Button {
                        text: Ui.Dil.t("Göster")
                        enabled: placeField.text.trim() !== "" && !page.asking
                        onClicked: page.findPlace(placeField.text)
                    }
                }
                RowLayout {
                    visible: page.report !== null
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.largeSpacing
                    Kirigami.Icon {
                        source: page.report ? page.sky(page.report.current.weather_code, page.report.current.is_day !== 0)[1] : ""
                        Layout.preferredWidth: Kirigami.Units.iconSizes.huge
                        Layout.preferredHeight: Kirigami.Units.iconSizes.huge
                    }
                    ColumnLayout {
                        spacing: 0
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            text: page.report ? Math.round(page.report.current.temperature_2m) + "°" : ""
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 2.2)
                            font.weight: Font.Bold
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            text: page.report ? Ui.Dil.t("%1 · hissedilen %2°").arg(page.sky(page.report.current.weather_code, true)[0]).arg(Math.round(page.report.current.apparent_temperature)) : ""
                            opacity: 0.8
                        }
                    }
                }
                RowLayout {
                    visible: page.report !== null
                    Layout.fillWidth: true
                    Repeater {
                        model: page.report ? [1, 2, 3] : []
                        ColumnLayout {
                            required property int modelData
                            Layout.fillWidth: true
                            spacing: 0
                            readonly property var daily: page.report.daily
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.alignment: Qt.AlignHCenter
                                text: page.days[new Date(daily.time[modelData] + "T12:00").getDay()]
                                opacity: 0.7
                            }
                            Kirigami.Icon {
                                Layout.alignment: Qt.AlignHCenter
                                source: page.sky(daily.weather_code[modelData], true)[1]
                                Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                                Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.alignment: Qt.AlignHCenter
                                text: Math.round(daily.temperature_2m_max[modelData]) + "° / " + Math.round(daily.temperature_2m_min[modelData]) + "°"
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                            }
                        }
                    }
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    visible: page.weatherError !== "" || page.asking
                    text: page.asking ? Ui.Dil.t("Soruluyor…") : page.weatherError
                    opacity: 0.7
                    wrapMode: Text.Wrap
                }
                Item {
                    Layout.fillHeight: true
                }
            }
        }

        Box {
            Layout.preferredWidth: 2
            ColumnLayout {
                id: diskColumn
                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing
                Caption {
                    text: Ui.Dil.t("DİSKLER")
                }
                Repeater {
                    model: page.drives.slice(0, 5)
                    ColumnLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 2
                        RowLayout {
                            Layout.fillWidth: true
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: modelData.ad
                                elide: Text.ElideRight
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                text: Ui.Dil.t("%1 boş").arg(page.size(modelData.bos))
                                opacity: 0.7
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.7)
                            }
                        }
                        PlasmaComponents.ProgressBar {
                            Layout.fillWidth: true
                            from: 0
                            to: 1
                            value: modelData.toplam > 0 ? 1 - modelData.bos / modelData.toplam : 0
                        }
                    }
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    visible: page.drives.length === 0
                    wrapMode: Text.WordWrap
                    text: page.island.serverUp ? Ui.Dil.t("Disk bulunamadı") : Ui.Dil.t("Adareva servisi çalışmıyor")
                    opacity: 0.7
                }
                Item {
                    Layout.fillHeight: true
                }
            }
        }

        Box {
            Layout.preferredWidth: 2
            ColumnLayout {
                id: timerColumn
                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing
                Caption {
                    text: Ui.Dil.t("SAYAÇ")
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.alignment: Qt.AlignHCenter
                    readonly property double ms: page.island.timerRunning || page.island.timerLeft > 0 ? page.island.timerRemaining : Plasmoid.configuration.sayacDakika * 60000
                    text: {
                        const s = Math.ceil(ms / 1000);
                        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), r = s % 60;
                        return (h > 0 ? h + ":" + String(m).padStart(2, "0") : String(m).padStart(2, "0")) + ":" + String(r).padStart(2, "0");
                    }
                    color: page.island.timerDone ? "#f5b942" : Kirigami.Theme.textColor
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 2.2)
                    font.weight: Font.Bold
                    font.features: {"tnum": 1}
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.alignment: Qt.AlignHCenter
                    visible: page.island.timerDone
                    text: Ui.Dil.t("Süre doldu")
                    color: "#f5b942"
                    font.weight: Font.Bold
                }
                GridLayout {
                    Layout.alignment: Qt.AlignHCenter
                    columns: 3
                    rowSpacing: 2
                    columnSpacing: 2
                    enabled: !page.island.timerRunning
                    Repeater {
                        model: [1, 5, 10, 15, 25, 45]
                        PlasmaComponents.ToolButton {
                            required property int modelData
                            text: Ui.Dil.t("%1 dk").arg(modelData)
                            checked: Plasmoid.configuration.sayacDakika === modelData && !page.island.timerRunning && page.island.timerLeft === 0
                            onClicked: {
                                Plasmoid.configuration.sayacDakika = modelData;
                                page.island.resetTimer();
                            }
                        }
                    }
                }
                RowLayout {
                    Layout.alignment: Qt.AlignHCenter
                    PlasmaComponents.Button {
                        icon.name: page.island.timerRunning ? "media-playback-pause" : "media-playback-start"
                        text: page.island.timerRunning ? Ui.Dil.t("Duraklat") : (page.island.timerLeft > 0 ? Ui.Dil.t("Sürdür") : Ui.Dil.t("Başlat"))
                        onClicked: {
                            if (page.island.timerRunning) {
                                page.island.pauseTimer();
                            } else {
                                page.island.startTimer(page.island.timerLeft > 0 ? page.island.timerLeft : Plasmoid.configuration.sayacDakika * 60000);
                            }
                        }
                    }
                    PlasmaComponents.ToolButton {
                        icon.name: "view-refresh"
                        enabled: page.island.timerRunning || page.island.timerLeft > 0 || page.island.timerDone
                        onClicked: page.island.resetTimer()
                        QQC2.ToolTip.text: Ui.Dil.t("Sıfırla")
                        QQC2.ToolTip.visible: hovered
                    }
                }
                Item {
                    Layout.fillHeight: true
                }
            }
        }
    }
}
