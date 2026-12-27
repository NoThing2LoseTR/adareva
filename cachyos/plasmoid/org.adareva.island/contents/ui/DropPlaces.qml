import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Item {
    id: places

    required property var island
    property real atX: -1
    property real atY: -1

    readonly property var conv: island.converter
    readonly property bool converts: conv.overReady
    readonly property var wanted: converts ? conv.over.secenekler.filter(o => o.onde) : []

    readonly property real gu: Kirigami.Units.gridUnit
    readonly property real gap: Math.round(gu * 0.4)
    readonly property real keepWidth: converts ? Math.max(gu * 7, Math.round(width * 0.27)) : width
    readonly property real gridWidth: width - keepWidth - gap * 2
    readonly property int across: Math.max(1, Math.floor((gridWidth + gap) / (gu * 5.2 + gap)))
    readonly property int mostRows: 4
    readonly property var shown: wanted.slice(0, across * mostRows - 1)
    readonly property int rows: Math.max(1, Math.ceil((shown.length + 1) / across))
    readonly property real cellWidth: (gridWidth + gap) / across - gap
    readonly property real cellHeight: Math.max(gu * 2.3, Math.min(gu * 3.3, (height - grid.y + gap) / rows - gap))

    implicitHeight: converts ? Math.round(gu * 5 + rows * (gu * 2.6 + gap)) : Math.round(gu * 8)

    function placeAt(x, y) {
        if (!converts || x >= width - keepWidth) {
            return {tur: "raf"};
        }
        for (let i = 0; i < shown.length; i++) {
            const cx = (i % across) * (cellWidth + gap), cy = grid.y + Math.floor(i / across) * (cellHeight + gap);
            if (x >= cx && x < cx + cellWidth && y >= cy && y < cy + cellHeight) {
                return {tur: "bicim", secenek: shown[i]};
            }
        }
        return {tur: "hepsi"};
    }
    readonly property var place: atX < 0 ? {tur: converts ? "" : "raf"} : placeAt(atX, atY)

    ColumnLayout {
        id: about
        visible: places.converts
        width: places.gridWidth
        spacing: Kirigami.Units.largeSpacing
        FileHead {
            Layout.fillWidth: true
            island: places.island
            lot: places.conv.over
        }
        PlasmaComponents.Label {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            text: Dil.t("NEYE DÖNÜŞECEKSE ONUN ÜSTÜNE BIRAKIN")
            elide: Text.ElideRight
            opacity: 0.65
            font.pixelSize: Math.round(places.gu * 0.68)
            font.weight: Font.Bold
        }
    }
    Item {
        id: grid
        visible: places.converts
        y: about.height + Kirigami.Units.largeSpacing
        Repeater {
            model: places.converts ? places.shown.length + 1 : 0
            FormatTile {
                required property int index
                readonly property var offer: index < places.shown.length ? places.shown[index] : null
                x: (index % places.across) * (places.cellWidth + places.gap)
                y: Math.floor(index / places.across) * (places.cellHeight + places.gap)
                width: places.cellWidth
                height: places.cellHeight
                label: offer ? offer.ad : Dil.t("Tümü (%1)").arg(places.conv.over.secenekler.length)
                ending: offer && offer.uzanti ? offer.uzanti : ""
                fetched: !!offer && offer.gerek.length > 0
                lit: offer ? places.place.tur === "bicim" && places.place.secenek === offer : places.place.tur === "hepsi"
            }
        }
    }

    Item {
        id: keep
        x: places.width - places.keepWidth
        width: places.keepWidth
        height: places.height
        readonly property bool lit: places.place.tur === "raf"
        readonly property color ink: Kirigami.Theme.textColor
        readonly property color accent: Kirigami.Theme.highlightColor
        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: keep.lit ? keep.accent : Qt.rgba(keep.ink.r, keep.ink.g, keep.ink.b, 0.3)
                strokeWidth: 1.5
                strokeStyle: ShapePath.DashLine
                dashPattern: [5, 4]
                fillColor: keep.lit ? Qt.rgba(keep.accent.r, keep.accent.g, keep.accent.b, 0.18) : Qt.rgba(keep.ink.r, keep.ink.g, keep.ink.b, 0.05)
                PathRectangle {
                    x: 1
                    y: 1
                    width: Math.max(2, keep.width - 2)
                    height: Math.max(2, keep.height - 2)
                    radius: Kirigami.Units.cornerRadius * 2
                }
            }
        }
        ColumnLayout {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.largeSpacing * 2
            spacing: Kirigami.Units.smallSpacing
            AdarevaIcon {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Math.round(places.gu * 1.7)
                Layout.preferredHeight: Layout.preferredWidth
                name: "raf"
                color: keep.lit ? keep.accent : keep.ink
                opacity: keep.lit ? 1 : 0.7
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: Dil.t("Rafta tut")
                font.weight: Font.Bold
                font.pixelSize: Math.round(places.gu * 0.8)
            }
            PlasmaComponents.Label {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: places.conv.busy ? Dil.t("Süren dönüştürme bitince yenisi başlayabilir") : Dil.t("Sonra istediğiniz yere sürükleyin")
                opacity: 0.65
                font.pixelSize: Math.round(places.gu * 0.65)
            }
        }
    }
}
