import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import ".." as Ui

Item {
    id: page

    required property var island

    readonly property var days: Ui.Dil.en ? ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] : ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"]
    readonly property var months: Ui.Dil.en ? ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"] : ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"]
    readonly property var weekdays: Ui.Dil.en ? ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"] : ["Pazar", "Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi"]

    property int shift: 0
    readonly property date today: island.now
    readonly property int year: new Date(today.getFullYear(), today.getMonth() + shift, 1).getFullYear()
    readonly property int month: new Date(today.getFullYear(), today.getMonth() + shift, 1).getMonth()
    readonly property int lead: (new Date(year, month, 1).getDay() + 6) % 7
    readonly property int length: new Date(year, month + 1, 0).getDate()

    onVisibleChanged: if (visible) shift = 0

    RowLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing * 2

        ColumnLayout {
            Layout.alignment: Qt.AlignVCenter
            Layout.preferredWidth: Kirigami.Units.gridUnit * 8
            spacing: 0
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: Qt.formatTime(page.today, "HH:mm")
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 3)
                font.weight: Font.Bold
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: page.today.getDate() + " " + page.months[page.today.getMonth()] + " " + page.today.getFullYear()
                font.pixelSize: Math.round(Kirigami.Units.gridUnit * 1.05)
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                text: page.weekdays[page.today.getDay()]
                opacity: 0.7
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                PlasmaComponents.ToolButton {
                    icon.name: "go-previous"
                    onClicked: page.shift -= 1
                }
                PlasmaComponents.Label {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: page.months[page.month] + " " + page.year
                    font.weight: Font.Bold
                }
                PlasmaComponents.ToolButton {
                    icon.name: "go-next"
                    onClicked: page.shift += 1
                }
            }

            GridLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                columns: 7
                rowSpacing: 2
                columnSpacing: 2

                Repeater {
                    model: page.days
                    PlasmaComponents.Label {
                        textFormat: Text.PlainText
                        required property string modelData
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        text: modelData
                        opacity: 0.6
                        font.pixelSize: Math.round(Kirigami.Units.gridUnit * 0.72)
                    }
                }

                Repeater {
                    model: 42
                    Item {
                        id: cell
                        required property int index
                        readonly property int day: index - page.lead + 1
                        readonly property bool inMonth: day >= 1 && day <= page.length
                        readonly property bool isToday: inMonth && page.shift === 0 && day === page.today.getDate()
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        implicitHeight: Kirigami.Units.gridUnit * 1.3
                        visible: index < 35 || page.lead + page.length > 35

                        Rectangle {
                            anchors.centerIn: parent
                            width: Math.min(parent.width, parent.height)
                            height: width
                            radius: width / 2
                            color: "#2ee6e6"
                            visible: cell.isToday
                        }
                        PlasmaComponents.Label {
                            textFormat: Text.PlainText
                            anchors.centerIn: parent
                            text: cell.inMonth ? cell.day : ""
                            color: cell.isToday ? "#03051a" : Kirigami.Theme.textColor
                            font.weight: cell.isToday ? Font.Bold : Font.Normal
                            opacity: (cell.index % 7) >= 5 && !cell.isToday ? 0.6 : 1
                        }
                    }
                }
            }
        }
    }
}
