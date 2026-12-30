import QtQuick
import org.kde.plasma.private.mpris as Mpris
import "../nobet.js" as Nobet

Item {
    id: sira

    signal film(bool calsin)
    property bool ustunde: false
    property var api: null
    property bool oynuyor: false
    property bool sessiz: false

    property var durum: Nobet.bastan()
    property bool ugrasir: false
    property bool bizden: false

    Mpris.Mpris2Model {
        id: liste
    }
    Instantiator {
        id: oynaticilar
        model: liste
        delegate: QtObject {
            required property int index
            required property bool isMultiplexer
            required property var container
        }
    }
    function hepsi() {
        const out = [];
        for (let i = 0; i < oynaticilar.count; ++i) {
            const o = oynaticilar.objectAt(i);
            if (o && !o.isMultiplexer && o.container) {
                out.push(o.container);
            }
        }
        return out;
    }
    function numara(o) {
        return o.instancePid + " " + o.desktopEntry + " " + o.identity;
    }
    function calanlar() {
        return hepsi().filter(o => o.playbackStatus === Mpris.PlaybackStatus.Playing).map(numara);
    }
    function yap(isler) {
        for (const [kim, calsin] of isler) {
            if (kim === "film") {
                bizden = !calsin;
                film(calsin);
                continue;
            }
            for (const o of hepsi().filter(o => numara(o) === kim && (o.playbackStatus === Mpris.PlaybackStatus.Playing) !== calsin)) {
                if (calsin) {
                    o.Play();
                } else {
                    o.Pause();
                }
            }
        }
        ugrasir = !Nobet.bos(durum);
    }
    function soyle(ne) {
        yap(Nobet.duy(durum, ne, calanlar()));
    }
    function gitti() {
        const isler = Nobet.duy(durum, "gitti", calanlar());
        yap(isler);
        return isler.length > 0;
    }
    onOynuyorChanged: {
        if (oynuyor) {
            soyle(sessiz ? "sessiz" : "calar");
        } else if (!bizden) {
            soyle("durdu");
        }
        bizden = false;
    }
    onSessizChanged: if (oynuyor) {
        soyle(sessiz ? "sessiz" : "calar");
    }

    property var pencere: ({pid: 0, adlar: []})
    property int no: -1
    property bool soruyor: false
    function altindaki() {
        if (ustunde) {
            return "film";
        }
        const o = hepsi().find(o => Nobet.onun(pencere, {pids: [o.instancePid, o.kdePid], adlar: [o.desktopEntry, o.identity]}));
        return o ? numara(o) : null;
    }
    property var gorulen: null
    Timer {
        interval: 200
        repeat: true
        running: sira.ugrasir
        onRunningChanged: sira.gorulen = sira.durum.altta
        onTriggered: {
            const simdi = sira.altindaki();
            const altta = simdi === sira.gorulen ? simdi : sira.durum.altta;
            sira.gorulen = simdi;
            sira.yap(Nobet.bak(sira.durum, altta, sira.calanlar()));
        }
    }
    function sor() {
        if (soruyor || !ugrasir) {
            return;
        }
        soruyor = true;
        api("/api/film/fare?son=" + no, null, v => {
            soruyor = false;
            if (v) {
                no = v.no;
                pencere = v;
                sor();
            } else {
                yeniden.restart();
            }
        });
    }
    onUgrasirChanged: sor()
    Timer {
        id: yeniden
        interval: 3000
        onTriggered: sira.sor()
    }
}
