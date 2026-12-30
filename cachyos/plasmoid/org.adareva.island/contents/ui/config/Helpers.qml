import QtQuick
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as P5Support
import "paneller.js" as Paneller
import ".." as Ui

Item {
    id: helpers

    readonly property var config: typeof adarevaAyar !== "undefined" ? adarevaAyar.config : Plasmoid.configuration
    readonly property string version: typeof adarevaAyar !== "undefined" ? adarevaAyar.version : ((Plasmoid.metaData && Plasmoid.metaData.version) || "")
    property int port: config.port || 8642
    readonly property alias service: servis
    Ui.Servis {
        id: servis
        port: helpers.port
    }
    readonly property string videoPlugin: "org.adareva.video"

    P5Support.DataSource {
        id: runner
        engine: "executable"
        connectedSources: []
        property var waiting: ({})
        onNewData: (source, data) => {
            const callbacks = waiting[source] || [];
            delete waiting[source];
            disconnectSource(source);
            for (const cb of callbacks) {
                cb(data["exit code"], data.stdout || "", data.stderr || "");
            }
        }
    }
    function run(cmd, cb) {
        if (runner.waiting[cmd]) {
            if (cb) {
                runner.waiting[cmd].push(cb);
            }
            return;
        }
        runner.waiting[cmd] = cb ? [cb] : [];
        runner.connectSource(cmd);
    }
    function openGuide() {
        Qt.openUrlExternally("file:///usr/local/share/adareva/rehber/kullanim" + (Ui.Dil.en ? "-en.pdf" : "-tr.pdf"));
    }
    function openGuideAt(page) {
        run("adareva-sensors --kilavuz " + Math.floor(Number(page)));
    }
    function sq(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'";
    }
    function bus(service, path, iface, method, sig, args, cb) {
        let cmd = "busctl --user --json=short -- call " + [service, path, iface, method].map(sq).join(" ");
        if (sig) {
            cmd += " " + sq(sig) + " " + args.map(a => sq(a)).join(" ");
        }
        run(cmd, (code, out, err) => {
            let v = null;
            try {
                v = JSON.parse(out);
            } catch (e) {}
            if (cb) {
                cb(code === 0 && v ? v.data : null, err);
            }
        });
    }
    function plasmaScript(js, cb) {
        bus("org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", "s", [js], (d, err) => cb && cb(d ? String(d[0]) : null, err));
    }
    function applyPanels(ayar, cb) {
        for (const k in ayar) {
            config[k] = ayar[k];
        }
        plasmaScript("var ADAREVA = " + JSON.stringify({ayar: ayar, en: Ui.Dil.en}) + ";\n" + Paneller.SOURCE, cb);
    }
    property var life: ({open: true})
    Component.onDestruction: life.open = false
    function api(method, path, body, cb) {
        const mine = life;
        servis.sor(method, path, body, (status, v) => cb && mine.open && cb(status === 200 ? v : null, status, v));
    }
    function watchJob(no, onPart, onDone) {
        const t = poll.createObject(helpers, {no: no, onPart: onPart, onDone: onDone});
        t.start();
    }
    Component {
        id: poll
        Timer {
            property int no
            property var onPart
            property var onDone
            interval: 500
            repeat: true
            onTriggered: helpers.api("GET", "/api/is?no=" + no, null, v => {
                if (!running) {
                    return;
                }
                if (!v || v.durum !== "suruyor") {
                    stop();
                    if (onDone) {
                        onDone(v || {durum: "hata", hata: Ui.Dil.t("Adareva servisine ulaşılamadı"), yapilan: []});
                    }
                    destroy();
                } else if (onPart) {
                    onPart(v.ilerleme);
                }
            })
        }
    }
    function showInFolder(path) {
        bus("org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", "ass", [1, fileUrl(path), ""], d => {
            if (d === null) {
                Qt.openUrlExternally(fileUrl(String(path).replace(/\/[^\/]*$/, "")));
            }
        });
    }
    function fileUrl(path) {
        return "file://" + String(path).replace(/%/g, "%25").replace(/#/g, "%23").replace(/\?/g, "%3F");
    }
    function screens(cb) {
        const js = "var out = []; for (var i = 0; i < screenCount; i++) { var g = screenGeometry(i); var d = desktopForScreen(i); var p = d ? d.wallpaperPlugin : ''; var v = ''; if (d) { d.currentConfigGroup = ['Wallpaper', p, 'General']; v = String(d.readConfig(p == '" + videoPlugin + "' ? 'Video' : 'Image', '')); } out.push({id: i, x: g.x, y: g.y, w: g.width, h: g.height, eklenti: p, deger: v, pilde: d && p == '" + videoPlugin + "' ? String(d.readConfig('PildeDur', 'true')) != 'false' : true}); } print(JSON.stringify(out));";
        plasmaScript(js, out => {
            let plasma = [];
            try {
                plasma = JSON.parse(out || "[]");
            } catch (e) {}
            api("GET", "/api/ekranlar", null, v => {
                const known = v ? v.ekranlar : [];
                for (const s of plasma) {
                    const k = known.find(e => e.x === s.x && e.y === s.y);
                    const q = Array.from(Qt.application.screens).find(e => e.virtualX === s.x && e.virtualY === s.y);
                    const ratio = q ? q.devicePixelRatio : 1;
                    s.piksel = k ? [k.genislik, k.yukseklik] : [Math.round(s.w * ratio), Math.round(s.h * ratio)];
                    if ((s.h > s.w) !== (s.piksel[1] > s.piksel[0])) {
                        s.piksel = [s.piksel[1], s.piksel[0]];
                    }
                    s.ad = k ? k.ad : ((q && q.name) || Ui.Dil.t("Ekran %1").arg(s.id + 1));
                    s.ana = k ? k.ana : s.id === 0;
                    s.dik = s.h > s.w;
                }
                cb(plasma);
            });
        });
    }
    function currentFile(s) {
        if (!s || !s.deger) {
            return "";
        }
        return decodeURIComponent(String(s.deger).replace(/^file:\/\//, ""));
    }
    function setVideoWallpaper(ids, path, cb, copy) {
        const js = "var ids = " + JSON.stringify(ids) + "; var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (ids.length && ids.indexOf(d.screen) < 0) continue; d.wallpaperPlugin = '" + videoPlugin + "'; d.currentConfigGroup = ['Wallpaper', '" + videoPlugin + "', 'General']; d.writeConfig('Video', " + JSON.stringify(fileUrl(path)) + ");" + (copy ? "" : " d.writeConfig('Durdu', false); d.writeConfig('Istendi', '" + Date.now() + "');") + " } print('tamam');";
        plasmaScript(js, (out, err) => cb && cb(out === "tamam", err));
    }
    function putCopy(s, path, copy, cb) {
        screens(list => {
            const now = list.find(e => e.id === s.id);
            if (!now || now.eklenti !== videoPlugin || currentFile(now) !== path) {
                cb(true);
                return;
            }
            setVideoWallpaper([s.id], copy, ok => {
                if (!ok) {
                    cb(false);
                    return;
                }
                setLockVideo(s, copy, () => cb(true));
            }, true);
        });
    }
    function setRestOnBattery(rest, cb) {
        const js = "var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (d.wallpaperPlugin != '" + videoPlugin + "') continue; d.currentConfigGroup = ['Wallpaper', '" + videoPlugin + "', 'General']; d.writeConfig('PildeDur', " + (rest ? "true" : "false") + "); } print('tamam');";
        plasmaScript(js, (out, err) => cb && cb(out === "tamam", err));
    }
    function setPictureWallpaper(ids, path, cb) {
        const js = "var ids = " + JSON.stringify(ids) + "; var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (ids.length && ids.indexOf(d.screen) < 0) continue; d.wallpaperPlugin = 'org.kde.image'; d.currentConfigGroup = ['Wallpaper', 'org.kde.image', 'General']; d.writeConfig('Image', " + JSON.stringify(fileUrl(path)) + "); d.writeConfig('FillMode', 2); } print('tamam');";
        plasmaScript(js, (out, err) => cb && cb(out === "tamam", err));
    }
    readonly property string lockGroup: "--file kscreenlockerrc --group Greeter --group Wallpaper --group org.adareva.video --group General"
    function lockVideos(cb) {
        const read = key => "\"$(kreadconfig6 " + lockGroup + " --key " + key + ")\"";
        run("printf '%s\\n%s\\n%s\\n' " + read("Videolar") + " " + read("Yatay") + " " + read("Dikey"), (code, out) => {
            const lines = String(out).split("\n");
            const urls = [lines[1], lines[2]];
            try {
                const map = JSON.parse(lines[0] || "{}") || {};
                for (const k in map) {
                    urls.push(map[k]);
                }
            } catch (e) {}
            cb(urls.filter(u => !!u).map(u => {
                const raw = String(u).trim().replace(/^file:\/\//, "");
                try {
                    return decodeURIComponent(raw);
                } catch (e) {
                    return raw;
                }
            }));
        });
    }
    function setLockVideo(s, path, cb) {
        run("printf '%s\\n%s\\n' \"$(kreadconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin)\" \"$(kreadconfig6 " + lockGroup + " --key Videolar)\"", (code, out) => {
            const lines = String(out).split("\n");
            const plugin = (lines[0] || "").trim();
            if (plugin !== videoPlugin) {
                if (cb) {
                    cb(false);
                }
                return;
            }
            let map = {};
            try {
                map = JSON.parse((lines[1] || "").trim() || "{}") || {};
            } catch (e) {}
            const url = fileUrl(path);
            map[s.ad] = url;
            const cmd = ["kwriteconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin org.adareva.video",
                         "kwriteconfig6 " + lockGroup + " --key Videolar " + sq(JSON.stringify(map)),
                         "kwriteconfig6 " + lockGroup + " --key " + (s.dik ? "Dikey" : "Yatay") + " " + sq(url)].join(" && ");
            run(cmd, done => {
                if (cb) {
                    cb(done === 0);
                }
            });
        });
    }
}
