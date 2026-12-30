import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui
import "../../code/tepsi.js" as Tepsi

Item {
    id: page

    required property var island

    function ago(when) {
        if (!when) {
            return "";
        }
        const mins = Math.floor((page.island.now - when) / 60000);
        if (mins < 1) {
            return Ui.Dil.t("şimdi");
        }
        if (mins < 60) {
            return Ui.Dil.t("%1 dk önce").arg(mins);
        }
        const hours = Math.floor(mins / 60);
        if (hours < 24) {
            return Ui.Dil.t("%1 sa önce").arg(hours);
        }
        return when.toLocaleDateString(Ui.Dil.yerel, "d MMM");
    }

    readonly property real fitHeight: (knock ? code.implicitHeight + Kirigami.Units.smallSpacing : 0)
        + (list.count > 0 ? head.implicitHeight + list.contentHeight + Kirigami.Units.smallSpacing * 3 + 2 : knock ? Kirigami.Units.smallSpacing * 2 : idle.implicitHeight + Kirigami.Units.largeSpacing * 6)

    component QuietButton: PlasmaComponents.ToolButton {
        icon.name: page.island.doNotDisturb ? "notifications-disabled" : "notifications"
        text: Ui.Dil.t("Rahatsız etme")
        checked: page.island.doNotDisturb
        onClicked: page.island.setDoNotDisturb(!page.island.doNotDisturb)
        QQC2.ToolTip.text: Ui.Dil.t("Açıkken bildirimler ekrana çıkmaz, yalnız burada toplanır")
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }

    readonly property var knock: island.phoneKnock || null
    property int remaining: 0
    function count() {
        remaining = knock ? Math.max(0, Math.round((knock.bitis - Date.now()) / 1000)) : 0;
    }
    onKnockChanged: count()
    Component.onCompleted: count()
    Timer {
        interval: 1000
        repeat: true
        running: page.knock !== null && page.visible
        onTriggered: page.count()
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        Rectangle {
            id: code
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignTop
            visible: page.knock !== null
            implicitHeight: codeRow.implicitHeight + 2 * Kirigami.Units.largeSpacing
            radius: Kirigami.Units.cornerRadius
            color: Qt.alpha(Kirigami.Theme.highlightColor, 0.16)
            border.width: 1
            border.color: Qt.alpha(Kirigami.Theme.highlightColor, 0.6)
            RowLayout {
                id: codeRow
                anchors {
                    left: parent.left
                    right: parent.right
                    verticalCenter: parent.verticalCenter
                    leftMargin: Kirigami.Units.largeSpacing
                    rightMargin: Kirigami.Units.largeSpacing
                }
                spacing: Kirigami.Units.largeSpacing
                Kirigami.Icon {
                    source: "smartphone"
                    Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                    Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        text: Ui.Dil.t("Sensör ekranına bağlanma kodu")
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                    }
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        text: (page.knock ? page.knock.cihaz + "  ·  " : "") + Math.floor(page.remaining / 60) + ":" + String(page.remaining % 60).padStart(2, "0")
                        elide: Text.ElideRight
                        opacity: 0.7
                    }
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    text: page.knock ? page.knock.rakamlar : ""
                    color: Kirigami.Theme.highlightColor
                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 1.5)
                    font.weight: Font.Bold
                    font.features: ({ "tnum": 1 })
                }
            }
        }

        RowLayout {
            id: head
            Layout.fillWidth: true
            visible: list.count > 0
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: list.count === 1 ? Ui.Dil.t("1 bildirim") : Ui.Dil.t("%1 bildirim").arg(list.count)
                opacity: 0.7
            }
            QuietButton {}
            PlasmaComponents.ToolButton {
                icon.name: "edit-clear-history"
                text: Ui.Dil.t("Temizle")
                onClicked: page.island.clearNotifications()
            }
        }

        PlasmaComponents.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: list.count > 0

            ListView {
                id: list
                model: page.island.history
                spacing: Kirigami.Units.smallSpacing
                clip: true
                reuseItems: true

                delegate: Item {
                    id: note
                    required property int index
                    required property var model
                    width: ListView.view.width
                    implicitHeight: body.implicitHeight + 2 * Kirigami.Units.smallSpacing
                    readonly property var urls: note.model.urls ? Array.from(note.model.urls) : []
                    readonly property string picture: urls.length && /\.(png|jpe?g|webp|gif|bmp)$/i.test(String(urls[0])) ? String(urls[0]) : ""
                    readonly property var app: Tepsi.appOfNote(page.island.installedApps, note.model.desktopEntry, note.model.applicationName)
                    readonly property var actions: Tepsi.noteActions(note.model.actionNames, note.model.actionLabels)
                    readonly property bool opens: urls.length > 0 || !!note.model.hasDefaultAction || app !== null

                    Rectangle {
                        anchors.fill: parent
                        radius: Kirigami.Units.cornerRadius
                        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, hoverNote.hovered && note.opens ? 0.11 : 0.06)
                    }
                    HoverHandler {
                        id: hoverNote
                        cursorShape: note.opens ? Qt.PointingHandCursor : Qt.ArrowCursor
                    }
                    TapHandler {
                        enabled: note.opens
                        onTapped: page.island.openNotification(note.index, note.urls, !!note.model.hasDefaultAction, note.app)
                    }

                    RowLayout {
                        id: body
                        anchors {
                            left: parent.left
                            right: parent.right
                            top: parent.top
                            margins: Kirigami.Units.smallSpacing
                        }
                        spacing: Kirigami.Units.largeSpacing

                        Kirigami.Icon {
                            Layout.alignment: Qt.AlignTop
                            Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                            Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                            source: note.model.applicationIconName || note.model.iconName || "preferences-desktop-notification"
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1
                            RowLayout {
                                Layout.fillWidth: true
                                PlasmaComponents.Label {
                                    textFormat: Text.PlainText
                                    Layout.fillWidth: true
                                    text: note.model.applicationName || ""
                                    elide: Text.ElideRight
                                    opacity: 0.65
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                                }
                                PlasmaComponents.Label {
                                    textFormat: Text.PlainText
                                    text: page.ago(note.model.created)
                                    opacity: 0.65
                                    font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                                }
                            }
                            PlasmaComponents.Label {
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                text: note.model.summary || ""
                                font.weight: Font.Bold
                                elide: Text.ElideRight
                                visible: text !== ""
                            }
                            PlasmaComponents.Label {
                                Layout.fillWidth: true
                                text: Tepsi.resimsiz(note.model.body)
                                textFormat: Text.StyledText
                                wrapMode: Text.Wrap
                                maximumLineCount: 2
                                elide: Text.ElideRight
                                opacity: 0.85
                                visible: text !== ""
                            }
                            Flow {
                                Layout.fillWidth: true
                                Layout.topMargin: 2
                                visible: note.actions.length > 0
                                spacing: Kirigami.Units.smallSpacing
                                Repeater {
                                    model: note.actions
                                    PlasmaComponents.ToolButton {
                                        id: answer
                                        required property var modelData
                                        text: Tepsi.duz(modelData.ad)
                                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                                        leftPadding: Kirigami.Units.largeSpacing
                                        rightPadding: Kirigami.Units.largeSpacing
                                        topPadding: Kirigami.Units.smallSpacing
                                        bottomPadding: Kirigami.Units.smallSpacing
                                        background: Rectangle {
                                            radius: Kirigami.Units.cornerRadius
                                            color: Qt.alpha(Kirigami.Theme.textColor, answer.pressed ? 0.26 : answer.hovered ? 0.2 : 0.12)
                                        }
                                        onClicked: page.island.answerNotification(note.index, modelData.id)
                                    }
                                }
                            }
                        }
                        Image {
                            visible: note.picture !== "" && status === Image.Ready
                            Layout.alignment: Qt.AlignVCenter
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 2.6
                            Layout.preferredWidth: visible ? Kirigami.Units.gridUnit * 4.2 : 0
                            source: note.picture
                            sourceSize.height: Kirigami.Units.gridUnit * 6
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                            clip: true
                        }
                        Item {
                            Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                            Layout.alignment: Qt.AlignTop
                            implicitHeight: Kirigami.Units.iconSizes.medium
                            PlasmaComponents.ToolButton {
                                anchors.fill: parent
                                visible: hoverNote.hovered || hovered
                                icon.name: "window-close"
                                onClicked: page.island.closeNotification(note.index)
                                QQC2.ToolTip.text: Ui.Dil.t("Bildirimi sil")
                                QQC2.ToolTip.visible: hovered
                            }
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        id: idle
        anchors.centerIn: parent
        visible: list.count === 0 && page.knock === null
        spacing: Kirigami.Units.largeSpacing
        Kirigami.Icon {
            Layout.alignment: Qt.AlignHCenter
            source: "notifications"
            Layout.preferredWidth: Kirigami.Units.iconSizes.huge
            Layout.preferredHeight: Kirigami.Units.iconSizes.huge
            opacity: 0.5
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.alignment: Qt.AlignHCenter
            text: Ui.Dil.t("Yeni bildirim yok")
            opacity: 0.7
        }
        QuietButton {
            Layout.alignment: Qt.AlignHCenter
        }
    }
}
