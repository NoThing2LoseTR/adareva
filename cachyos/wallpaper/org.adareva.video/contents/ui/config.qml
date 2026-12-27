import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Kirigami.FormLayout {
    id: root

    property var configDialog
    property var wallpaperConfiguration: ({})
    property var parentLayout
    property string cfg_Video
    property string cfg_VideoDefault
    property string cfg_Duraklat
    property string cfg_DuraklatDefault
    property bool cfg_PildeDur
    property bool cfg_PildeDurDefault
    property string cfg_Videolar
    property string cfg_VideolarDefault
    property string cfg_Yatay
    property string cfg_YatayDefault
    property string cfg_Dikey
    property string cfg_DikeyDefault

    twinFormLayouts: parentLayout ? [parentLayout] : []

    readonly property bool en: !Qt.locale().name.startsWith("tr")
    function say(tr, en) {
        return root.en ? en : tr;
    }

    RowLayout {
        Kirigami.FormData.label: "Video:"
        QQC2.TextField {
            id: field
            Layout.preferredWidth: Kirigami.Units.gridUnit * 18
            readOnly: true
            text: root.cfg_Video ? decodeURIComponent(String(root.cfg_Video).replace(/^file:\/\//, "")) : ""
            placeholderText: root.say("Seçilmedi", "None chosen")
        }
        QQC2.Button {
            icon.name: "document-open"
            text: root.say("Seç…", "Choose…")
            onClicked: dialog.open()
        }
    }
    QQC2.ComboBox {
        Kirigami.FormData.label: root.say("Video durur:", "The video pauses:")
        readonly property var values: ["buyuk", "tam", "hic"]
        model: [
            root.say("Büyütülmüş ya da tam ekran pencere varken", "While a window is maximised or full screen"),
            root.say("Yalnız tam ekran pencere varken", "Only while a window is full screen"),
            root.say("Hiç durmaz", "Never")
        ]
        currentIndex: Math.max(0, values.indexOf(root.cfg_Duraklat))
        onActivated: index => root.cfg_Duraklat = values[index]
    }
    QQC2.CheckBox {
        Kirigami.FormData.label: root.say("Pil:", "Battery:")
        text: root.say("Dizüstü bilgisayar pille çalışırken de dursun", "Pause while a laptop runs on its battery, too")
        checked: root.cfg_PildeDur
        onToggled: root.cfg_PildeDur = checked
    }
    QQC2.Label {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        Layout.maximumWidth: Kirigami.Units.gridUnit * 26
        wrapMode: Text.Wrap
        opacity: 0.75
        text: root.say("Adareva Ayarları → Duvar kağıdı sayfasından seçilen videolar önce ekranın boyutunda hazırlanır; bilgisayarı daha az yorar. Kilit ekranının videosu da oradan ayarlanır.",
            "Videos chosen in Adareva Settings → Wallpaper are first prepared in the screen's size, which is easier on the PC. The lock screen's video is set there too.")
    }

    FileDialog {
        id: dialog
        title: root.say("Duvar kağıdı videosu", "Wallpaper video")
        nameFilters: [root.say("Videolar", "Videos") + " (*.mp4 *.mkv *.webm *.mov *.avi)", root.say("Bütün dosyalar", "All files") + " (*)"]
        onAccepted: root.cfg_Video = String(selectedFile)
    }
}
