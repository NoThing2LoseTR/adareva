import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import ".."

QQC2.ApplicationWindow {
    id: win

    title: Dil.t("Yenilikler")
    onTitleChanged: Application.name = win.title
    width: Math.min(Kirigami.Units.gridUnit * 28, Screen.desktopAvailableWidth * 0.92)
    height: Math.min(head.implicitHeight + lines.implicitHeight + foot.implicitHeight + gap * 4, Kirigami.Units.gridUnit * 34, Screen.desktopAvailableHeight * 0.88)
    minimumWidth: Math.min(width, Kirigami.Units.gridUnit * 20)
    minimumHeight: Kirigami.Units.gridUnit * 12
    visible: false

    readonly property int port: Number(Application.arguments[Application.arguments.length - 1]) || 8642
    readonly property real gap: Kirigami.Units.largeSpacing * 2
    readonly property color mark: Kirigami.Theme.linkColor
    property var v: null
    property bool told: false

    Servis {
        id: servis
        port: win.port
    }
    Component.onCompleted: {
        Application.domain = "yenilikler.adareva";
        servis.sor("GET", "/api/yenilikler", null, (status, v) => {
            if (status !== 200 || !v || !v.surumler || !v.surumler.length) {
                Qt.quit();
                return;
            }
            Dil.kod = v.dil;
            win.v = v;
            win.visible = true;
        });
    }
    onClosing: close => {
        if (!told) {
            told = true;
            close.accepted = false;
            giveUp.start();
            servis.sor("POST", "/api/yenilikler", {}, () => Qt.quit());
        }
    }
    Timer {
        id: giveUp
        interval: 3000
        onTriggered: Qt.quit()
    }
    Shortcut {
        sequences: ["Escape", "Return", "Enter"]
        onActivated: win.close()
    }

    component Part: ColumnLayout {
        id: part
        property string name
        property var list: []
        visible: list.length > 0
        spacing: Kirigami.Units.smallSpacing * 1.5
        QQC2.Label {
            text: part.name
            color: win.mark
            font.weight: Font.DemiBold
        }
        Repeater {
            model: part.list
            RowLayout {
                required property string modelData
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing
                Rectangle {
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: Math.round((words.font.pixelSize * 1.35 - height) / 2)
                    implicitWidth: 5
                    implicitHeight: 5
                    radius: 2.5
                    color: win.mark
                }
                QQC2.Label {
                    id: words
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    text: parent.modelData
                    wrapMode: Text.Wrap
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ColumnLayout {
            id: head
            Layout.fillWidth: true
            Layout.margins: win.gap
            Layout.bottomMargin: win.gap / 2
            spacing: Kirigami.Units.smallSpacing
            Kirigami.Heading {
                level: 1
                text: Dil.t("Adareva %1").arg(win.v ? win.v.surum : "")
                font.weight: Font.DemiBold
            }
            QQC2.Label {
                text: Dil.t("Güncellendi. Bu sürümle değişenler:")
                opacity: 0.7
            }
        }
        QQC2.ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
            ColumnLayout {
                id: lines
                x: win.gap
                width: scroll.availableWidth - win.gap * 2
                spacing: win.gap
                Repeater {
                    model: win.v ? win.v.surumler : []
                    ColumnLayout {
                        id: one
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.largeSpacing * 1.5
                        Kirigami.Heading {
                            level: 3
                            visible: win.v.surumler.length > 1
                            text: one.modelData.surum
                            font.weight: Font.DemiBold
                        }
                        Part {
                            Layout.fillWidth: true
                            name: Dil.t("Yeni gelenler")
                            list: one.modelData.yeni
                        }
                        Part {
                            Layout.fillWidth: true
                            name: Dil.t("Düzeltilenler")
                            list: one.modelData.duzelen
                        }
                    }
                }
            }
        }
        Kirigami.Separator {
            Layout.fillWidth: true
        }
        RowLayout {
            id: foot
            Layout.fillWidth: true
            Layout.margins: win.gap / 2
            Layout.rightMargin: win.gap
            Item {
                Layout.fillWidth: true
            }
            QQC2.Button {
                text: Dil.t("Tamam")
                highlighted: true
                implicitWidth: Math.max(implicitContentWidth + leftPadding + rightPadding, Kirigami.Units.gridUnit * 6)
                onClicked: win.close()
            }
        }
    }
}
