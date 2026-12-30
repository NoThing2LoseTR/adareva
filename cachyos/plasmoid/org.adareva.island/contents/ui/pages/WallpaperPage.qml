import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property var walls: island.walls
    readonly property bool shown: visible && island.expanded
    readonly property bool videos: walls.section === "video"
    readonly property color accent: Kirigami.Theme.highlightColor
    readonly property real gap: Kirigami.Units.smallSpacing * 1.5
    readonly property real wantedHeight: videos && walls.screens.length > 0 ? column.implicitHeight + Kirigami.Units.smallSpacing * 2 : 0

    onShownChanged: if (shown) walls.look()
    Component.onCompleted: if (shown) walls.look()

    property string forScreen: ""
    function pick(name) {
        forScreen = name;
        island.dialogUp = true;
        picker.open();
    }
    FileDialog {
        id: picker
        title: Ui.Dil.t("Duvar kağıdı videosu")
        nameFilters: [Ui.Dil.t("Videolar") + " (*.mp4 *.mkv *.webm *.mov *.m4v *.avi *.wmv *.mpg *.mpeg *.ts *.mts *.m2ts *.vob *.flv *.3gp *.ogv *.gif)", Ui.Dil.t("Bütün dosyalar") + " (*)"]
        onAccepted: {
            page.island.dialogUp = false;
            page.island.expanded = true;
            page.walls.pickVideo(page.forScreen, decodeURIComponent(selectedFile.toString().replace(/^file:\/\//, "")));
        }
        onRejected: page.island.dialogUp = false
    }

    function screenName(s) {
        return s.ana ? Ui.Dil.t("Ana ekran") : s.dik ? Ui.Dil.t("Yan (dik) ekran") : Ui.Dil.t("Ekran %1").arg(s.id + 1);
    }

    component Badge: Rectangle {
        property alias icon: mark.source
        implicitWidth: Math.round(Kirigami.Units.gridUnit * 1.1)
        implicitHeight: implicitWidth
        radius: width / 2
        color: Qt.rgba(0, 0, 0, 0.6)
        Kirigami.Icon {
            id: mark
            anchors.centerIn: parent
            width: Math.round(parent.width * 0.62)
            height: width
            color: "white"
            isMask: true
        }
    }
    component Tag: Rectangle {
        property alias text: words.text
        property real most: Number.POSITIVE_INFINITY
        implicitWidth: Math.min(most, words.implicitWidth + Kirigami.Units.smallSpacing * 3)
        implicitHeight: words.implicitHeight + Kirigami.Units.smallSpacing / 2
        radius: height / 2
        color: Qt.rgba(0, 0, 0, 0.6)
        PlasmaComponents.Label {
            id: words
            anchors.fill: parent
            anchors.leftMargin: Kirigami.Units.smallSpacing * 1.5
            anchors.rightMargin: anchors.leftMargin
            textFormat: Text.PlainText
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
            color: "white"
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
            font.weight: Font.DemiBold
        }
    }

    ColumnLayout {
        id: column
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Kirigami.Units.smallSpacing
        height: page.videos ? implicitHeight : parent.height - Kirigami.Units.smallSpacing * 2
        spacing: Kirigami.Units.smallSpacing * 1.5

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
            Flow {
                id: chips
                Layout.fillWidth: true
                spacing: Math.round(Kirigami.Units.smallSpacing / 2)
                Repeater {
                    model: [{id: "video", ad: Ui.Dil.t("Video")}].concat(page.walls.sections)
                    Rectangle {
                        id: chip
                        required property var modelData
                        readonly property bool here: page.walls.section === modelData.id
                        implicitWidth: name.implicitWidth + Kirigami.Units.smallSpacing * 3
                        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.25)
                        radius: height / 2
                        color: here ? Qt.rgba(page.accent.r, page.accent.g, page.accent.b, 0.3) : Qt.rgba(1, 1, 1, over.hovered ? 0.14 : 0.07)
                        PlasmaComponents.Label {
                            id: name
                            anchors.centerIn: parent
                            textFormat: Text.PlainText
                            text: chip.modelData.ad
                            opacity: chip.here ? 1 : 0.75
                            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                            font.weight: Font.DemiBold
                        }
                        Rectangle {
                            visible: page.walls.daily === chip.modelData.id
                            width: 5
                            height: 5
                            radius: 2.5
                            color: page.accent
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: 2
                        }
                        HoverHandler {
                            id: over
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler {
                            onTapped: page.walls.show(chip.modelData.id)
                        }
                    }
                }
            }
            Item {
                id: small
                readonly property bool on: page.videos ? page.walls.videosPlay : page.walls.daily !== "" && page.walls.daily === page.walls.section
                visible: !page.videos || page.walls.hasVideos
                Layout.alignment: Qt.AlignTop
                implicitWidth: line.implicitWidth
                implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.25)
                Accessible.role: Accessible.CheckBox
                Accessible.name: words.text
                Accessible.checked: on
                Row {
                    id: line
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Kirigami.Units.smallSpacing
                    PlasmaComponents.Label {
                        id: words
                        anchors.verticalCenter: parent.verticalCenter
                        textFormat: Text.PlainText
                        text: page.videos ? Ui.Dil.t("Oynat") : Ui.Dil.t("Günlük")
                        opacity: small.on ? 1 : 0.7
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                        font.weight: Font.DemiBold
                    }
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.round(height * 1.76)
                        height: Math.round(Kirigami.Units.gridUnit * 0.94)
                        radius: height / 2
                        color: small.on ? page.accent : Qt.rgba(1, 1, 1, 0.2)
                        Rectangle {
                            width: parent.height - 4
                            height: width
                            radius: width / 2
                            y: 2
                            x: small.on ? parent.width - width - 2 : 2
                            color: "white"
                            Behavior on x {
                                NumberAnimation {
                                    duration: 120
                                }
                            }
                        }
                    }
                }
                property bool told: false
                HoverHandler {
                    id: onSmall
                    cursorShape: Qt.PointingHandCursor
                    onHoveredChanged: small.told = false
                }
                TapHandler {
                    onTapped: {
                        small.told = true;
                        page.videos ? page.walls.play(!small.on) : page.walls.setDaily(!small.on);
                    }
                }
                QQC2.ToolTip.text: page.videos ? (small.on ? Ui.Dil.t("Duvar kağıdı videolarını durdur") : Ui.Dil.t("Duvar kağıdı videolarını oynat")) : Ui.Dil.t("Her gün bu bölümden yeni bir resim")
                QQC2.ToolTip.visible: onSmall.hovered && !small.told
                QQC2.ToolTip.delay: 600
            }
        }

        GridLayout {
            id: films
            visible: page.videos
            Layout.fillWidth: true
            readonly property int n: Math.max(1, page.walls.screens.length)
            columns: Math.min(n, 3)
            columnSpacing: page.gap
            rowSpacing: page.gap
            readonly property real cell: Math.floor(Math.min((column.width - columnSpacing * (columns - 1)) / columns, Kirigami.Units.gridUnit * 22))
            Repeater {
                model: page.videos ? page.walls.screens : []
                ColumnLayout {
                    id: film
                    required property var modelData
                    readonly property bool has: page.walls.isVideo(modelData)
                    readonly property string file: page.walls.fileOf(modelData)
                    readonly property var job: page.walls.making[modelData.ad] || null
                    readonly property string wrong: job ? job.hata : ""
                    Layout.alignment: Qt.AlignTop
                    spacing: 1
                    Rectangle {
                        Layout.preferredWidth: films.cell
                        Layout.preferredHeight: Math.round(films.cell * 0.5625)
                        radius: Kirigami.Units.cornerRadius
                        color: Qt.rgba(1, 1, 1, onFilm.hovered ? 0.14 : 0.08)
                        clip: true
                        Image {
                            id: shot
                            anchors.fill: parent
                            visible: film.has
                            source: film.has ? page.island.thumb(film.file) : ""
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                            opacity: page.walls.videosPlay ? 1 : 0.6
                        }
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            visible: !film.has || shot.status !== Image.Ready
                            width: Kirigami.Units.iconSizes.medium
                            height: width
                            opacity: 0.6
                            source: film.has ? "video-x-generic" : "list-add"
                        }
                        Tag {
                            anchors.left: parent.left
                            anchors.bottom: parent.bottom
                            anchors.margins: Kirigami.Units.smallSpacing
                            most: parent.width - Kirigami.Units.smallSpacing * 2
                            text: page.screenName(film.modelData)
                        }
                        HoverHandler {
                            id: onFilm
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler {
                            onTapped: page.pick(film.modelData.ad)
                        }
                        Badge {
                            visible: film.has
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.smallSpacing
                            icon: film.wrong !== "" ? "emblem-warning" : page.walls.videosPlay ? "media-playback-start" : "media-playback-pause"
                        }
                        Badge {
                            visible: film.has
                            anchors.left: parent.left
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.smallSpacing
                            icon: "window-close"
                            color: Qt.rgba(0, 0, 0, onClose.hovered ? 0.85 : 0.6)
                            HoverHandler {
                                id: onClose
                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                onTapped: page.walls.removeVideo(film.modelData.ad)
                            }
                            QQC2.ToolTip.text: Ui.Dil.t("Videoyu kaldır")
                            QQC2.ToolTip.visible: onClose.hovered
                        }
                        Rectangle {
                            visible: !!film.job && film.job.oran >= 0
                            anchors.left: parent.left
                            anchors.bottom: parent.bottom
                            height: 3
                            width: parent.width * Math.max(0, Math.min(1, film.job ? film.job.oran : 0))
                            color: page.accent
                        }
                    }
                    PlasmaComponents.Label {
                        Layout.preferredWidth: films.cell
                        textFormat: Text.PlainText
                        text: film.has ? film.file.replace(/^.*\//, "").replace(/(-\d+x\d+)?\.[^.]*$/, "") : Ui.Dil.t("Video seç")
                        elide: Text.ElideRight
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                        font.weight: Font.DemiBold
                    }
                    PlasmaComponents.Label {
                        Layout.preferredWidth: films.cell
                        textFormat: Text.PlainText
                        text: film.wrong || (film.job && film.job.oran >= 0 ? Ui.Dil.t("Ekrana göre hazırlanıyor: %1").arg(Ui.Dil.yuzde(Math.round(film.job.oran * 100)))
                            : !film.has ? film.modelData.piksel[0] + " × " + film.modelData.piksel[1]
                            : page.walls.videosStopped ? Ui.Dil.t("Durdu: Oynat'ı açınca oynar")
                            : page.walls.videosRest === "pil" ? Ui.Dil.t("Pilde durdu") : page.walls.videosRest === "mod" ? Ui.Dil.t("Seçilen modda durur") : film.modelData.piksel[0] + " × " + film.modelData.piksel[1])
                        elide: Text.ElideRight
                        color: film.wrong !== "" ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor
                        opacity: film.wrong !== "" ? 1 : 0.65
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.62)
                    }
                }
            }
        }

        Item {
            visible: !page.videos
            Layout.fillWidth: true
            Layout.fillHeight: true
            GridView {
                id: grid
                anchors.fill: parent
                clip: true
                visible: page.walls.pictures.length > 0
                boundsBehavior: Flickable.StopAtBounds
                cacheBuffer: cellHeight
                cellWidth: Math.floor(width / 3)
                cellHeight: Math.round((cellWidth - page.gap) * 0.5625 + page.gap)
                model: {
                    const all = page.walls.pictures.map((p, i) => ({id: p.id, ad: p.ad, ilk: i === 0}));
                    if (page.walls.canGoBack) {
                        all.splice(Math.min(1, all.length), 0, {id: "seninki", ad: "", ilk: false});
                    }
                    return all;
                }
                QQC2.ScrollBar.vertical: PlasmaComponents.ScrollBar {}
                delegate: Item {
                    id: cell
                    required property var modelData
                    readonly property bool mine: modelData.id === "seninki"
                    readonly property bool here: mine ? page.walls.current === "" : page.walls.current === modelData.id
                    width: grid.cellWidth
                    height: grid.cellHeight
                    Rectangle {
                        anchors.fill: parent
                        anchors.rightMargin: page.gap
                        anchors.bottomMargin: page.gap
                        radius: Kirigami.Units.cornerRadius
                        color: cell.here ? page.accent : Qt.rgba(1, 1, 1, 0.08)
                        Image {
                            id: picture
                            anchors.fill: parent
                            anchors.margins: cell.here ? 3 : 0
                            source: cell.mine ? page.island.thumb(page.walls.own) : page.island.smallPicture(cell.modelData.id)
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                            sourceSize.width: 320
                        }
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            visible: picture.status !== Image.Ready
                            width: Kirigami.Units.iconSizes.medium
                            height: width
                            opacity: 0.5
                            source: "image-x-generic"
                        }
                        Rectangle {
                            anchors.fill: parent
                            color: Qt.rgba(1, 1, 1, onPicture.hovered && !cell.here ? 0.12 : 0)
                        }
                        Tag {
                            visible: text !== ""
                            anchors.left: parent.left
                            anchors.bottom: parent.bottom
                            anchors.margins: Kirigami.Units.smallSpacing
                            text: cell.mine ? Ui.Dil.t("Seninki") : cell.modelData.ilk ? Ui.Dil.t("Bugünün") : ""
                        }
                        Badge {
                            visible: cell.here
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Kirigami.Units.smallSpacing
                            icon: "dialog-ok"
                        }
                        Rectangle {
                            anchors.fill: parent
                            visible: page.walls.marked === cell.modelData.id
                            color: Qt.rgba(0, 0, 0, 0.6)
                            PlasmaComponents.Label {
                                anchors.centerIn: parent
                                textFormat: Text.PlainText
                                text: Ui.Dil.t("Değiştiriliyor…")
                                color: "white"
                                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
                                font.weight: Font.DemiBold
                            }
                        }
                        HoverHandler {
                            id: onPicture
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler {
                            onTapped: page.walls.choose(cell.modelData.id)
                        }
                        QQC2.ToolTip.text: cell.modelData.ad
                        QQC2.ToolTip.visible: onPicture.hovered && cell.modelData.ad !== ""
                        QQC2.ToolTip.delay: 600
                    }
                }
            }
            ColumnLayout {
                anchors.centerIn: parent
                width: parent.width
                visible: page.walls.pictures.length === 0
                spacing: Kirigami.Units.smallSpacing
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    opacity: 0.75
                    text: page.walls.looking ? Ui.Dil.t("Bugünün resimleri getiriliyor…") : page.walls.trouble
                }
                PlasmaComponents.Button {
                    Layout.alignment: Qt.AlignHCenter
                    visible: !page.walls.looking
                    icon.name: "view-refresh"
                    text: Ui.Dil.t("Yeniden dene")
                    onClicked: page.walls.ask()
                }
            }
        }

        PlasmaComponents.Label {
            Layout.fillWidth: true
            visible: page.walls.trouble !== "" && (page.videos || page.walls.pictures.length > 0)
            textFormat: Text.PlainText
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: Kirigami.Theme.neutralTextColor
            text: page.walls.trouble
            font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.68)
        }
    }
}
