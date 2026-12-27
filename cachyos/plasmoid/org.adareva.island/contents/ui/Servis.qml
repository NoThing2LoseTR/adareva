import QtQuick
import org.kde.plasma.plasma5support as P5Support

Item {
    id: servis

    property int port: 8642
    property int kapi: 0
    property int panel: 0
    readonly property string sayfa: "http://127.0.0.1:" + (panel > 0 ? panel : port)
    readonly property string adres: "http://127.0.0.1:" + (kapi > 0 ? kapi : port < 65535 ? port + 1 : port - 1)

    property string anahtar: ""
    property bool okunuyor: false
    property var bekleyen: []

    P5Support.DataSource {
        id: okur
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            disconnectSource(source);
            const [k, kapilar] = String(data.stdout || "").split("\n");
            servis.anahtar = /^[0-9a-f]{64}$/.test(k) ? k : "";
            const no = String(kapilar || "").trim().split(" ").map(Number);
            servis.kapi = no.length === 2 && no[0] > 0 ? no[0] : 0;
            servis.panel = no.length === 2 && no[1] > 0 ? no[1] : 0;
            servis.okunuyor = false;
            const hepsi = servis.bekleyen;
            servis.bekleyen = [];
            for (const sonra of hepsi) {
                sonra();
            }
        }
    }
    function anahtariOku(sonra) {
        bekleyen.push(sonra);
        if (!okunuyor) {
            okunuyor = true;
            okur.connectSource("cd \"${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/adareva\" 2>/dev/null && cat anahtar && echo && cat kapi");
        }
    }
    function hazir(go) {
        if (anahtar === "") {
            anahtariOku(() => go(true));
        } else {
            go(false);
        }
    }

    function sor(method, path, body, cb) {
        hazir(yeni => gonder(method, path, body, cb, yeni));
    }
    function gonder(method, path, body, cb, yeni) {
        const x = new XMLHttpRequest();
        x.onreadystatechange = () => {
            if (x.readyState !== XMLHttpRequest.DONE) {
                return;
            }
            if ((x.status === 403 || x.status === 0) && !yeni) {
                const eski = anahtar + adres;
                anahtariOku(() => {
                    if (x.status === 403 || anahtar + adres !== eski) {
                        gonder(method, path, body, cb, true);
                    } else if (cb) {
                        cb(0, null);
                    }
                });
                return;
            }
            let v = null;
            try {
                v = JSON.parse(x.responseText);
            } catch (e) {}
            if (cb) {
                cb(x.status, v);
            }
        };
        x.open(method, adres + path);
        x.setRequestHeader("X-Adareva", anahtar);
        if (body) {
            x.setRequestHeader("Content-Type", "application/json");
        }
        x.send(body ? JSON.stringify(body) : null);
    }
}
