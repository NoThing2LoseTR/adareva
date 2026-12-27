pragma Singleton
import QtQuick
import "dil.js" as Sozluk

QtObject {
    property string kod: Qt.locale().name.startsWith("tr") ? "tr" : "en"
    readonly property bool en: kod === "en"
    readonly property var yerel: Qt.locale(en ? "en_US" : "tr_TR")

    onEnChanged: Sozluk.en = en
    Component.onCompleted: Sozluk.en = en

    function t(s) {
        Sozluk.en = en;
        return Sozluk.t(s);
    }
    function buyuk(s) {
        return String(s).toLocaleUpperCase(en ? "en" : "tr");
    }
    function yuzde(n) {
        return en ? n + "%" : "%" + n;
    }
}
