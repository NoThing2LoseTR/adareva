import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.plasma.private.mpris as Mpris
import org.kde.notificationmanager as NotificationManager
import org.kde.taskmanager as TaskManager
import "ayarlar.js" as Ayarlar
import "sira.js" as Sira
import "sozler.js" as Sozler
import "sure.js" as Sure

PlasmoidItem {
    id: root

    preferredRepresentation: compactRepresentation
    Plasmoid.status: PlasmaCore.Types.ActiveStatus
    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    Plasmoid.constraintHints: Plasmoid.CanFillArea
    toolTipMainText: ""
    toolTipSubText: ""

    readonly property bool inTopPanel: Plasmoid.formFactor === PlasmaCore.Types.Horizontal && Plasmoid.location === PlasmaCore.Types.TopEdge
    function clearPanelBackground() {
        const c = Plasmoid.containment;
        if (inTopPanel && c && c.backgroundHints !== PlasmaCore.Types.NoBackground) {
            c.backgroundHints = PlasmaCore.Types.NoBackground;
        }
    }
    onInTopPanelChanged: clearPanelBackground()
    Connections {
        target: Plasmoid.containment
        ignoreUnknownSignals: true
        function onBackgroundHintsChanged() {
            root.clearPanelBackground();
        }
    }
    readonly property bool sideScreen: Plasmoid.configuration.yanEkran

    readonly property var sharedKeys: Ayarlar.ortak
    property string sharedSnapshot: ""
    property string sharedNews: ""
    function sharedSettings() {
        return JSON.stringify(Ayarlar.topla(Plasmoid.configuration));
    }
    Connections {
        target: Plasmoid.configuration
        function onValueChanged(key, value) {
            if (root.sharedKeys.includes(key)) {
                settingsShare.restart();
            }
        }
    }
    Timer {
        id: settingsShare
        interval: 500
        onTriggered: {
            const now = root.sharedSettings();
            const sum = String(Qt.md5(now));
            const news = String(Plasmoid.configuration.ortakHaber || "");
            if (news !== root.sharedNews) {
                root.sharedNews = news;
                const theirs = news.split(" ")[1];
                if (!theirs || theirs === sum) {
                    root.sharedSnapshot = now;
                }
            }
            if (now === root.sharedSnapshot) {
                return;
            }
            root.sharedSnapshot = now;
            root.api("POST", "/api/ayar-penceresi/guncel", {ayarlar: root.allSettings()}, null);
            root.plasmaScript("var ayar = " + now + "; var ben = " + Plasmoid.id + "; var n = 0; var ps = panels(); for (var i = 0; i < ps.length; i++) { var ws = ps[i].widgets('org.adareva.island'); for (var j = 0; j < ws.length; j++) { if (ws[j].id == ben) { continue; } ws[j].currentConfigGroup = ['General']; for (var k in ayar) { ws[j].writeConfig(k, ayar[k]); } ws[j].writeConfig('ortakHaber', '" + Date.now() + " " + sum + "'); n++; } } print(n);", null);
        }
    }

    function allSettings() {
        const out = {};
        for (const k of Plasmoid.configuration.keys()) {
            if (k === "ortakHaber") {
                continue;
            }
            const v = Plasmoid.configuration[k];
            out[k] = v !== null && typeof v === "object" ? Array.from(v) : v;
        }
        return out;
    }
    function openSettings(guide) {
        expanded = false;
        api("POST", "/api/ayar-penceresi", {ayarlar: allSettings(), surum: Plasmoid.metaData.version}, v => {
            if (!v) {
                root.plasmaSettings();
            } else if (!v.acik) {
                const started = Date.now();
                const file = decodeURIComponent(String(Qt.resolvedUrl("pencere/AdarevaAyarlari.qml")).replace(/^file:\/\//, ""));
                root.run("exec /usr/local/bin/adareva-sensors --ayar-penceresi " + root.sq(file) + " " + Plasmoid.configuration.port + (guide === true ? " rehber" : ""), (code, out, err) => {
                    if (code !== 0 && Date.now() - started < 5000) {
                        console.warn("adareva-ada: ayar penceresi açılamadı: " + err);
                        root.plasmaSettings();
                    }
                });
            }
        });
    }
    function plasmaSettings() {
        Plasmoid.containment.configureRequested(Plasmoid);
    }
    function keepSettings(values) {
        for (const k in values) {
            if (k in Plasmoid.configuration && k !== "yanEkran" && k !== "ortakHaber") {
                Plasmoid.configuration[k] = values[k];
            }
        }
    }
    PlasmaCore.Action {
        id: settingsAction
        text: Dil.t("Adareva Ayarları…")
        icon.name: "configure"
        onTriggered: root.openSettings()
    }

    Component.onCompleted: {
        if (Plasmoid.configuration.dil) {
            Dil.kod = Plasmoid.configuration.dil;
        }
        Plasmoid.setInternalAction("configure", settingsAction);
        clearPanelBackground();
        if (Plasmoid.configuration.sekmeSurumu < 2) {
            const list = Array.from(Plasmoid.configuration.sekmeler || []).filter(id => id !== "duvar");
            if (list.length && !list.includes("donustur")) {
                const at = list.indexOf("araclar");
                list.splice(at >= 0 ? at + 1 : list.length, 0, "donustur");
            }
            Plasmoid.configuration.sekmeler = list;
            Plasmoid.configuration.sekmeSurumu = 2;
        }
        if (Plasmoid.configuration.sekmeSurumu < 4) {
            migrateTabs(Plasmoid.configuration.sekmeSurumu < 3);
        }
        if (Plasmoid.configuration.sekmeSurumu < 5) {
            const list = Array.from(Plasmoid.configuration.sekmeler || []);
            if (list.length && !list.includes("bakim")) {
                Plasmoid.configuration.sekmeler = list.concat(["bakim"]);
            }
            Plasmoid.configuration.sekmeSurumu = 5;
        }
        if (Plasmoid.configuration.sekmeSurumu < 6) {
            const list = Array.from(Plasmoid.configuration.sekmeler || []);
            if (list.length && !list.includes("duvar")) {
                const at = list.indexOf("uygulamalar");
                list.splice(at >= 0 ? at + 1 : list.length, 0, "duvar");
                Plasmoid.configuration.sekmeler = list;
            }
            Plasmoid.configuration.sekmeSurumu = 6;
        }
        sharedSnapshot = sharedSettings();
        sharedNews = String(Plasmoid.configuration.ortakHaber || "");
    }
    readonly property var movedTabs: ({araclar: "dosyalar", donustur: "dosyalar", raf: "dosyalar", yz: "ara", yapilacaklar: "notlar"})
    function movedTab(id) {
        return Object.prototype.hasOwnProperty.call(movedTabs, id) ? movedTabs[id] : id;
    }
    property bool shortcutsMoved: false
    function migrateTabs(addApps) {
        const list = [];
        for (const id of Array.from(Plasmoid.configuration.sekmeler || [])) {
            const now = movedTab(id);
            if (!list.includes(now)) {
                list.push(now);
            }
        }
        if (addApps && list.length && !list.includes("uygulamalar")) {
            const at = list.indexOf("dosyalar");
            list.splice(at >= 0 ? at + 1 : list.length, 0, "uygulamalar");
        }
        Plasmoid.configuration.sekmeler = list;
        Plasmoid.configuration.ilkSekme = movedTab(Plasmoid.configuration.ilkSekme);
        Plasmoid.configuration.sonSekme = movedTab(Plasmoid.configuration.sonSekme);
        const keys = [];
        const seen = [];
        for (const s of Array.from(Plasmoid.configuration.kisayollar || [])) {
            const at = String(s).indexOf("=");
            const tab = String(s).slice(0, at);
            const now = movedTab(tab);
            if (now !== tab) {
                shortcutsMoved = true;
            }
            if (at > 0 && !seen.includes(now)) {
                seen.push(now);
                keys.push(now + String(s).slice(at));
            }
        }
        if (shortcutsMoved) {
            Plasmoid.configuration.kisayollar = keys;
        }
        Plasmoid.configuration.sekmeSurumu = 4;
    }

    readonly property var allTabs: [
        {id: "muzik", title: Dil.t("Müzik"), icon: "view-media-track", page: "MusicPage", renk: "#fe78a0"},
        {id: "ara", title: Dil.t("Ara ve yapay zekâ"), icon: "search", page: "SearchPage", renk: "#5aadfe"},
        {id: "takvim", title: Dil.t("Takvim"), icon: "view-calendar", page: "CalendarPage", renk: "#fe5e51"},
        {id: "notlar", title: Dil.t("Notlar ve yapılacaklar"), icon: "view-pim-notes", page: "NotesPage", renk: "#fcd42f"},
        {id: "ogeler", title: Dil.t("Pencere öğeleri"), icon: "weather-few-clouds", page: "WidgetsPage", renk: "#0fd4bb"},
        {id: "dosyalar", title: Dil.t("Dosyalar"), icon: "folder", page: "FilesPage", renk: "#fe9823"},
        {id: "uygulamalar", title: Dil.t("Uygulamalar"), icon: "applications-all", page: "AppsPage", renk: "#5ada5f"},
        {id: "duvar", title: Dil.t("Duvar kağıtları"), icon: "preferences-desktop-wallpaper", page: "WallpaperPage", renk: "#ff9ecb"},
        {id: "gorev", title: Dil.t("Görev Yöneticisi"), icon: "view-process-all", page: "TaskManagerPage", renk: "#46e1fc"},
        {id: "sure", title: Dil.t("Ekran süresi"), icon: "chronometer", page: "ScreenTimePage", renk: "#8593ff"},
        {id: "pano", title: Dil.t("Pano"), icon: "klipper", page: "ClipboardPage", renk: "#c3cfe2"},
        {id: "bildirim", title: Dil.t("Bildirimler"), icon: "notifications", page: "NotificationsPage", renk: "#ecc194"},
        {id: "denetim", title: Dil.t("Hızlı Denetimler"), icon: "games-config-options", page: "ControlsPage", renk: "#f27fea"},
        {id: "sistem", title: Dil.t("Sistem"), icon: "cpu", page: "SystemPage", renk: "#b688ff"},
        {id: "bakim", title: Dil.t("Bakım"), icon: "run-build-configure", page: "BakimPage", renk: "#bfe336"}
    ]
    readonly property var tabs: {
        const wanted = Plasmoid.configuration.sekmeler || [];
        const list = [];
        for (const id of wanted) {
            const t = allTabs.find(x => x.id === id);
            if (t && !list.includes(t)) {
                list.push(t);
            }
        }
        return list.length ? list : allTabs;
    }
    function hasTab(id) {
        return tabs.some(t => t.id === id);
    }
    property string currentTab: ""
    signal tabRequested(string id)
    property string askedTab: ""
    function openTab(asked) {
        const id = movedTab(asked);
        if (!hasTab(id)) {
            return;
        }
        askedTab = id;
        tabRequested(id);
        pinned = true;
        expanded = true;
    }

    Mpris.Mpris2Model {
        id: mpris
    }
    readonly property alias players: mpris
    readonly property var player: mpris.currentPlayer ?? null
    readonly property int playbackStatus: player ? player.playbackStatus : 0
    readonly property bool playing: playbackStatus === Mpris.PlaybackStatus.Playing
    readonly property bool hasMusic: player !== null && playbackStatus > Mpris.PlaybackStatus.Stopped && track !== ""
    readonly property string track: player ? (player.track ?? "") : ""
    readonly property string artist: player ? (player.artist ?? "") : ""

    function playPause() {
        if (!player) {
            return;
        }
        if (playing) {
            player.Pause();
        } else {
            player.Play();
        }
    }

    readonly property bool lyricsOn: Plasmoid.configuration.sozler === true
    property var lyrics: []
    property int lyricNow: -1
    property string lyricsFor: ""
    property double positionSeen: 0
    readonly property bool lyricsSeen: lyricsOn && hasMusic && lyrics.length > 0 && (Plasmoid.configuration.adadaSoz === true || (expanded && currentTab === "muzik"))
    readonly property string lyricLine: lyricsSeen && lyricNow >= 0 && lyricNow < lyrics.length ? lyrics[lyricNow].s : ""
    readonly property string songKey: lyricsOn && hasMusic ? track + "\n" + artist : ""
    onSongKeyChanged: {
        lyrics = [];
        lyricNow = -1;
        lyricsFor = "";
        positionSeen = 0;
        songSettles.restart();
    }
    Timer {
        id: songSettles
        interval: 900
        onTriggered: {
            const key = root.songKey;
            if (key === "" || key === root.lyricsFor) {
                return;
            }
            root.lyricsFor = key;
            const song = {title: root.track, artist: root.artist, album: root.player ? (root.player.album ?? "") : "", ms: Math.round((root.player ? (root.player.length ?? 0) : 0) / 1000)};
            Sozler.look(root.getJson, song, lines => {
                if (root.lyricsFor === key) {
                    root.lyrics = lines;
                }
            });
        }
    }
    function getJson(url, cb) {
        const x = new XMLHttpRequest();
        x.onreadystatechange = function () {
            if (x.readyState !== XMLHttpRequest.DONE) {
                return;
            }
            let v = null;
            try {
                v = JSON.parse(x.responseText);
            } catch (e) {}
            cb(x.status === 200 ? v : null);
        };
        x.open("GET", url);
        x.send();
    }
    function followLyrics() {
        lyricStep.stop();
        if (!lyricsSeen || !player || (playing && positionSeen === 0)) {
            return;
        }
        const speed = player.rate > 0 ? player.rate : 1;
        const at = (player.position ?? 0) / 1000 + (playing ? (Date.now() - positionSeen) * speed : 0);
        lyricNow = Sozler.lineAt(lyrics, at);
        const next = lyrics[lyricNow + 1];
        if (playing && next) {
            lyricStep.interval = Math.max(40, Math.min(10000, (next.t - at) / speed + 20));
            lyricStep.start();
        }
    }
    Timer {
        id: lyricStep
        onTriggered: root.followLyrics()
    }
    Timer {
        interval: 3000
        repeat: true
        triggeredOnStart: true
        running: root.lyricsSeen && root.playing
        onTriggered: root.player?.updatePosition()
    }
    onLyricsSeenChanged: {
        positionSeen = 0;
        lyricStep.stop();
        if (lyricsSeen) {
            player?.updatePosition();
            followLyrics();
        }
    }
    onPlayingChanged: {
        positionSeen = 0;
        lyricStep.stop();
        if (lyricsSeen) {
            player?.updatePosition();
        }
    }
    Connections {
        target: root.player
        ignoreUnknownSignals: true
        function onPositionChanged() {
            root.positionSeen = Date.now();
            root.followLyrics();
        }
    }

    NotificationManager.Notifications {
        id: notifs
        showExpired: true
        showDismissed: true
        showJobs: false
        sortMode: NotificationManager.Notifications.SortByDate
        groupMode: NotificationManager.Notifications.GroupDisabled
        urgencies: NotificationManager.Notifications.CriticalUrgency | NotificationManager.Notifications.NormalUrgency
    }
    readonly property alias history: notifs
    property int unseen: 0
    readonly property int unread: Math.min(99, (doNotDisturb ? 0 : unseen) + (phoneKnock ? 1 : 0))
    function countUnseen() {
        const N = NotificationManager.Notifications;
        const read = notifs.lastRead;
        let n = 0;
        for (let i = 0; i < notifs.count; i++) {
            const at = notifs.index(i, 0);
            const when = notifs.data(at, N.UpdatedRole) || notifs.data(at, N.CreatedRole);
            n += !notifs.data(at, N.ReadRole) && when && !(read && when <= read) ? 1 : 0;
        }
        unseen = n;
    }
    Connections {
        target: notifs
        function onCountChanged() { Qt.callLater(root.countUnseen); }
        function onDataChanged() { Qt.callLater(root.countUnseen); }
        function onLastReadChanged() { Qt.callLater(root.countUnseen); }
    }
    property bool sawNotifications: false

    function clearNotifications() {
        for (let i = notifs.count - 1; i >= 0; i--) {
            notifs.close(notifs.index(i, 0));
        }
        notifs.clear(NotificationManager.Notifications.ClearExpired);
    }
    function closeNotification(row) {
        notifs.close(notifs.index(row, 0));
    }
    function openNotification(row, urls, hasAction, app) {
        const list = (urls ? Array.from(urls) : []).filter(u => /^(file|https?):/.test(String(u)));
        if (list.length) {
            Qt.openUrlExternally(list[0]);
            expanded = false;
        } else if (hasAction) {
            notifs.invokeDefaultAction(notifs.index(row, 0), NotificationManager.Notifications.Close);
            expanded = false;
        } else if (app) {
            closeNotification(row);
            launchApp(app.id);
        }
    }
    function answerNotification(row, action) {
        notifs.invokeAction(notifs.index(row, 0), action, NotificationManager.Notifications.Close);
        expanded = false;
    }

    NotificationManager.Settings {
        id: notificationSettings
        live: true
    }
    readonly property bool doNotDisturb: {
        const until = notificationSettings.notificationsInhibitedUntil;
        return !!until && !isNaN(until.getTime()) && until.getTime() > now.getTime();
    }
    function setDoNotDisturb(on) {
        if (on) {
            const d = new Date();
            d.setFullYear(d.getFullYear() + 1);
            notificationSettings.notificationsInhibitedUntil = d;
        } else {
            if (sawNotifications) {
                notifs.lastRead = undefined;
            }
            notificationSettings.notificationsInhibitedUntil = undefined;
            notificationSettings.revokeApplicationInhibitions();
        }
        notificationSettings.save();
    }

    property date now: new Date()
    Timer {
        interval: 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            root.now = new Date();
            root.tickTimer();
        }
    }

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
    function sq(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'";
    }

    function busArgs(sig, args) {
        if (!sig) {
            return "";
        }
        return " " + sq(sig) + " " + args.map(a => sq(typeof a === "boolean" ? (a ? "true" : "false") : a)).join(" ");
    }
    function bus(service, path, iface, method, sig, args, cb, system) {
        const cmd = "busctl " + (system ? "--system" : "--user") + " --json=short -- call " + [service, path, iface, method].map(sq).join(" ") + busArgs(sig, args || []);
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
    function busGet(service, path, iface, prop, cb, system) {
        const cmd = "busctl " + (system ? "--system" : "--user") + " --json=short -- get-property " + [service, path, iface, prop].map(sq).join(" ");
        run(cmd, (code, out) => {
            let v = null;
            try {
                v = JSON.parse(out);
            } catch (e) {}
            cb(code === 0 && v ? v.data : null);
        });
    }
    function notify(summary, body, icon) {
        bus("org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", "susssasa{sv}i", ["Adareva", 0, icon || "chronometer", summary, body || "", 0, 0, 8000]);
    }
    function plasmaScript(js, cb) {
        bus("org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", "s", [js], (d, err) => {
            if (cb) {
                cb(d ? String(d[0]) : null, err);
            }
        });
    }

    property var installedApps: []
    property bool appsLoaded: false
    function loadApps(cb) {
        api("GET", "/api/uygulamalar", null, v => {
            if (v && Array.isArray(v.uygulamalar)) {
                root.installedApps = v.uygulamalar;
                root.appsLoaded = true;
            }
            if (cb) {
                cb();
            }
        });
    }
    function appById(id) {
        return installedApps.find(a => a.id === id) || null;
    }
    readonly property var chosenApps: {
        const out = [];
        for (const id of Array.from(Plasmoid.configuration.uygulamalar || [])) {
            const a = appById(id);
            if (a) {
                out.push(a);
            }
        }
        return out;
    }
    function hasApp(id) {
        return Array.from(Plasmoid.configuration.uygulamalar || []).includes(id);
    }
    function addApp(id) {
        const list = Array.from(Plasmoid.configuration.uygulamalar || []);
        if (!list.includes(id)) {
            list.push(id);
            Plasmoid.configuration.uygulamalar = list;
        }
    }
    function removeApp(id) {
        Plasmoid.configuration.uygulamalar = Array.from(Plasmoid.configuration.uygulamalar || []).filter(x => x !== id);
        if (id.startsWith("adareva-dosya-")) {
            api("POST", "/api/uygulamalar/dosya", {sil: id}, () => loadApps(null));
        }
    }
    function moveApp(from, to) {
        if (from === to || from < 0 || to < 0) {
            return;
        }
        const shown = Sira.tasi(chosenApps.map(a => a.id), from, to);
        Plasmoid.configuration.uygulamalar = shown.concat(Array.from(Plasmoid.configuration.uygulamalar || []).filter(x => !shown.includes(x)));
    }
    function addFile(url, cb) {
        api("POST", "/api/uygulamalar/dosya", {yol: decodeURIComponent(String(url).replace(/^file:\/\//, ""))}, (v, status, why) => {
            if (!v) {
                cb(why && why.hata ? why.hata : Dil.t("Eklenemedi: Adareva servisine ulaşılamadı."));
                return;
            }
            loadApps(() => {
                const list = Array.from(Plasmoid.configuration.uygulamalar || []);
                const at = v.yerine ? list.indexOf(v.yerine) : -1;
                if (!list.includes(v.id)) {
                    list.splice(at >= 0 ? at : list.length, at >= 0 ? 1 : 0, v.id);
                    Plasmoid.configuration.uygulamalar = list;
                }
                cb("");
            });
        });
    }
    function launchApp(id) {
        expanded = false;
        run("exec >/dev/null 2>&1; k=$(command -v kstart || command -v kstart6) && exec \"$k\" --application " + sq(id) + " || exec gtk-launch " + sq(id));
    }
    function startCommand(cmd) {
        expanded = false;
        run("exec >/dev/null 2>&1; k=$(command -v kstart || command -v kstart6) && exec \"$k\" -- " + cmd + " || exec setsid -f " + cmd);
    }
    readonly property var suggestedApps: [
        ["org.kde.kcalc", "org.kde.kalk", "org.gnome.Calculator", "io.github.Qalculate.qalculate-qt", "qalculate-qt"],
        ["org.kde.kdeconnect.app", "org.kde.kdeconnect-app"]
    ]
    function suggestApps() {
        if (sideScreen || Plasmoid.configuration.uygulamaOnerisi || !appsLoaded) {
            return;
        }
        const list = Array.from(Plasmoid.configuration.uygulamalar || []);
        for (const group of suggestedApps) {
            const found = group.find(id => appById(id));
            if (found && !list.includes(found)) {
                list.push(found);
            }
        }
        Plasmoid.configuration.uygulamalar = list;
        Plasmoid.configuration.uygulamaOnerisi = true;
    }
    readonly property var tabApps: ({
        gorev: [{id: "org.kde.plasma-systemmonitor"}, {id: "org.kde.ksysguard"}]
    })
    function tabApp(tab) {
        for (const c of (tabApps[tab] || [])) {
            if (c.komut) {
                return c;
            }
            const a = appById(c.id);
            if (a) {
                return a;
            }
        }
        return null;
    }
    function openTabApp(tab) {
        const a = tabApp(tab);
        if (!a) {
            return;
        }
        if (a.komut) {
            startCommand(a.komut);
        } else {
            launchApp(a.id);
        }
    }

    function openNews() {
        api("GET", "/api/yenilikler", null, v => {
            if (v && v.surumler && v.surumler.length) {
                const file = decodeURIComponent(String(Qt.resolvedUrl("pencere/AdarevaYenilikler.qml")).replace(/^file:\/\//, ""));
                root.run("exec /usr/local/bin/adareva-sensors --ayar-penceresi " + root.sq(file) + " " + Plasmoid.configuration.port, null);
            }
        });
    }

    function openFilm(path) {
        expanded = false;
        const started = Date.now();
        const file = decodeURIComponent(String(Qt.resolvedUrl("pencere/FilmDuzenle.qml")).replace(/^file:\/\//, ""));
        root.run("exec /usr/local/bin/adareva-sensors --ayar-penceresi " + root.sq(file) + " " + Plasmoid.configuration.port + " " + root.sq(path), (code, out, err) => {
            if (code !== 0 && Date.now() - started < 5000) {
                root.notify(Dil.t("Video düzenleyici açılamadı"), String(err).trim().split("\n").pop(), "dialog-warning");
            }
        });
    }

    function openPast() {
        expanded = false;
        api("POST", "/api/gecmis/pencere", {}, v => {
            if (!v) {
                root.notify(Dil.t("Geçmiş açılamadı"), Dil.t("Adareva servisi yanıt vermiyor: systemctl --user restart adareva-sensors"), "dialog-warning");
            } else if (!v.acik) {
                const started = Date.now();
                const file = decodeURIComponent(String(Qt.resolvedUrl("pencere/AdarevaGecmis.qml")).replace(/^file:\/\//, ""));
                root.run("exec /usr/local/bin/adareva-sensors --ayar-penceresi " + root.sq(file) + " " + Plasmoid.configuration.port, (code, out, err) => {
                    if (code !== 0 && Date.now() - started < 5000) {
                        root.notify(Dil.t("Geçmiş açılamadı"), String(err).trim().split("\n").pop(), "dialog-warning");
                    }
                });
            }
        });
    }

    property var upkeep: ({asama: "bos", bitisAni: 0, bekliyor: false})
    readonly property bool upkeepRunning: ["soruyor", "calisiyor", "sayiyor"].includes(upkeep.asama)
    readonly property double upkeepLeft: upkeep.asama === "sayiyor" ? Math.max(0, upkeep.bitisAni * 1000 - now.getTime()) : 0
    function openUpkeep(preset) {
        expanded = false;
        api("POST", "/api/bakim/pencere", {hazir: preset || ""}, v => {
            if (!v) {
                root.notify(Dil.t("Bakım açılamadı"), Dil.t("Adareva servisi yanıt vermiyor: systemctl --user restart adareva-sensors"), "dialog-warning");
            } else if (!v.acik) {
                const started = Date.now();
                const file = decodeURIComponent(String(Qt.resolvedUrl("pencere/AdarevaBakim.qml")).replace(/^file:\/\//, ""));
                root.run("exec /usr/local/bin/adareva-sensors --ayar-penceresi " + root.sq(file) + " " + Plasmoid.configuration.port, (code, out, err) => {
                    if (code !== 0 && Date.now() - started < 5000) {
                        root.notify(Dil.t("Bakım penceresi açılamadı"), String(err).trim().split("\n").pop(), "dialog-warning");
                    }
                });
            }
        });
    }

    property var phoneCode: null
    property var phoneKnock: null
    function showCode(code) {
        phoneCode = code.rakamlar ? code : null;
        const left = code.saniye > 0 ? code.saniye : 300;
        phoneKnock = code.rakamlar ? {rakamlar: code.rakamlar, cihaz: code.cihaz || "", bitis: Date.now() + left * 1000} : null;
        if (code.rakamlar) {
            codeOver.restart();
            knockOver.interval = left * 1000;
            knockOver.restart();
        } else if (!sideScreen) {
            notify(Dil.t("Sensör ekranını yeni bir cihaz görüyor"), Dil.t("%1. Ayarlar → Telefon paneli sayfasından silebilirsiniz.").arg(code.cihaz), "smartphone");
        }
    }
    Timer {
        id: codeOver
        interval: 60000
        onTriggered: root.phoneCode = null
    }
    Timer {
        id: knockOver
        onTriggered: root.phoneKnock = null
    }

    property double shortcutNo: -1
    readonly property string screenName: Screen.name || ""
    property bool serviceGone: false
    function waitForShortcut() {
        if (serviceGone) {
            helloServer(v => {
                root.serviceGone = !v;
                shortcutWait.interval = v ? 100 : 3000;
                shortcutWait.restart();
            });
            return;
        }
        const ask = "/api/ada-bekle?" + (shortcutNo >= 0 ? "son=" + shortcutNo + "&" : "") + "ekran=" + encodeURIComponent(screenName);
        api("GET", ask, null, v => {
            if (v && typeof v.no === "number") {
                if (v.sekme && root.shortcutNo >= 0 && v.no > root.shortcutNo) {
                    root.shortcutPressed(v.sekme, v.hedef);
                } else if (v.ayarlar && !root.sideScreen) {
                    root.keepSettings(v.ayarlar);
                } else if (v.bakim) {
                    root.upkeep = v.bakim;
                } else if (v.kod) {
                    root.showCode(v.kod);
                } else if (v.tasima !== undefined) {
                    root.windowCarried = v.tasima === true;
                }
                root.shortcutNo = v.no;
                shortcutWait.interval = 100;
            } else {
                root.serviceGone = true;
                root.windowCarried = false;
                root.phoneCode = null;
                root.phoneKnock = null;
                shortcutWait.interval = 1500;
            }
            shortcutWait.restart();
        });
    }
    Timer {
        id: shortcutWait
        interval: 100
        onTriggered: root.waitForShortcut()
    }
    function shortcutPressed(asked, target) {
        if (target !== screenName && !(target === "ana" && !sideScreen)) {
            return;
        }
        if (asked === "ayarlar" || asked === "rehber") {
            openSettings(asked === "rehber");
            return;
        }
        if (asked === "yenilikler") {
            openNews();
            return;
        }
        if (asked === "bakim-penceresi" || (asked === "bakim" && !hasTab("bakim"))) {
            openUpkeep("");
            return;
        }
        if (asked === "gecmis") {
            openPast();
            return;
        }
        if (asked === "disk-alani") {
            openUpkeep(asked);
            return;
        }
        const tab = movedTab(asked);
        if (expanded && currentTab === tab) {
            expanded = false;
        } else if (hasTab(tab)) {
            openTab(tab);
        } else if (appById(tab)) {
            launchApp(tab);
        }
    }
    function shortcutList() {
        return Array.from(Plasmoid.configuration.kisayollar || []).map(s => {
            const at = String(s).indexOf("=");
            const tab = String(s).slice(0, at);
            const t = allTabs.find(x => x.id === tab);
            const a = appById(tab);
            return {sekme: tab, tus: String(s).slice(at + 1), ad: t ? t.title : (a ? a.ad : tab)};
        }).filter(w => w.sekme !== "" && w.tus !== "");
    }
    function applyShortcuts(first, cb) {
        api("POST", "/api/kisayollar", {liste: shortcutList(), ilk: !!first}, v => {
            if (cb) {
                cb(v ? v.sonuclar : null);
            }
        });
    }
    function firstShortcuts() {
        if (sideScreen || Plasmoid.configuration.kisayolSurumu >= 1) {
            return;
        }
        if (Array.from(Plasmoid.configuration.kisayollar || []).length === 0) {
            Plasmoid.configuration.kisayollar = ["ara=Meta+F"];
        }
        Plasmoid.configuration.kisayolSurumu = 1;
        applyShortcuts(true, null);
    }
    onTokenChanged: {
        if (token === "") {
            return;
        }
        loadApps(() => {
            suggestApps();
            firstShortcuts();
            if (shortcutsMoved && !sideScreen) {
                shortcutsMoved = false;
                applyShortcuts(false, null);
            }
        });
        api("GET", "/api/bakim/kisa", null, v => {
            if (v) {
                root.upkeep = v;
            }
        });
        if (!shortcutWait.running) {
            shortcutWait.interval = 100;
            shortcutWait.start();
        }
    }

    function speak(dil) {
        if (dil !== "tr" && dil !== "en") {
            return;
        }
        Dil.kod = dil;
        const before = Plasmoid.configuration.dil;
        if (before !== dil) {
            Plasmoid.configuration.dil = dil;
            if (before && !sideScreen) {
                applyShortcuts(false, null);
            }
        }
    }

    Servis {
        id: servis
        port: Plasmoid.configuration.port || 8642
    }
    readonly property alias service: servis
    Loader {
        id: power
        source: "Pil.qml"
    }
    readonly property bool onBattery: power.item !== null && power.item.onBattery
    readonly property bool saving: power.item !== null && power.item.saving
    property string token: ""
    property bool serverUp: false
    function api(method, path, body, cb) {
        servis.sor(method, path, body, (status, v) => {
            root.serverUp = status > 0;
            if (cb) {
                cb(status === 200 ? v : null, status, v);
            }
        });
    }
    function helloServer(done) {
        api("GET", "/api/oturum", null, v => {
            if (v && v.jeton) {
                if (root.token === "" && !root.sideScreen) {
                    root.openNews();
                }
                root.token = v.jeton;
                root.speak(v.dil);
            }
            if (done) {
                done(v);
            }
        });
        if (!shelfLoaded) {
            loadShelf(null);
        }
    }
    Timer {
        interval: 15000
        repeat: true
        running: root.token === "" || !root.shelfLoaded
        triggeredOnStart: true
        onTriggered: root.helloServer()
    }
    function thumb(path) {
        return token && path ? servis.adres + "/api/kucuk?yol=" + encodeURIComponent(path) + "&jeton=" + token : "";
    }
    function smallPicture(id) {
        return token && id ? servis.adres + "/api/resim?ad=" + encodeURIComponent(id) + "&jeton=" + token : "";
    }
    function loadKept(name, cb) {
        api("GET", "/api/veri?ad=" + name, null, (v, status) => cb(v ? v.veri : null, status === 200));
    }
    function keep(name, value) {
        api("POST", "/api/veri", {ad: name, veri: value});
    }
    function watchJob(no, onPart, onDone) {
        const t = jobTimer.createObject(root, {no: no, onPart: onPart, onDone: onDone});
        t.start();
    }
    Component {
        id: jobTimer
        Timer {
            property int no
            property var onPart
            property var onDone
            interval: 500
            repeat: true
            onTriggered: root.api("GET", "/api/is?no=" + no, null, v => {
                if (!running) {
                    return;
                }
                if (!v) {
                    stop();
                    if (onDone) {
                        onDone({durum: "hata", hata: Dil.t("Adareva servisine ulaşılamadı"), yapilan: []});
                    }
                    destroy();
                    return;
                }
                if (onPart) {
                    onPart(v.ilerleme, v);
                }
                if (v.durum !== "suruyor") {
                    stop();
                    if (onDone) {
                        onDone(v);
                    }
                    destroy();
                }
            })
        }
    }

    readonly property string videoPlugin: "org.adareva.video"
    function screens(cb) {
        const js = "var out = []; for (var i = 0; i < screenCount; i++) { var g = screenGeometry(i); var d = desktopForScreen(i); var p = d ? d.wallpaperPlugin : ''; var v = ''; if (d) { d.currentConfigGroup = ['Wallpaper', p, 'General']; v = String(d.readConfig(p == '" + videoPlugin + "' ? 'Video' : 'Image', '')); } out.push({id: i, x: g.x, y: g.y, w: g.width, h: g.height, eklenti: p, deger: v, dolgu: d ? Number(d.readConfig('FillMode', 2)) : 2}); } print(JSON.stringify(out));";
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
                    s.ad = k ? k.ad : ((q && q.name) || Dil.t("Ekran %1").arg(s.id + 1));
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
    function showInFolder(path) {
        bus("org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", "ass", [1, fileUrl(path), ""], d => {
            if (d === null) {
                Qt.openUrlExternally(fileUrl(String(path).replace(/\/[^\/]*$/, "")));
            }
        });
    }
    function copyText(text) {
        bus("org.kde.klipper", "/klipper", "org.kde.klipper.klipper", "setClipboardContents", "s", [text]);
    }
    function fileUrl(path) {
        return "file://" + String(path).replace(/%/g, "%25").replace(/#/g, "%23").replace(/\?/g, "%3F");
    }
    function setVideoWallpaper(ids, path, cb, copy) {
        const js = "var ids = " + JSON.stringify(ids) + "; var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (ids.length && ids.indexOf(d.screen) < 0) continue; d.wallpaperPlugin = '" + videoPlugin + "'; d.currentConfigGroup = ['Wallpaper', '" + videoPlugin + "', 'General']; d.writeConfig('Video', " + JSON.stringify(fileUrl(path)) + ");" + (copy ? "" : " d.writeConfig('Durdu', false); d.writeConfig('Istendi', '" + Date.now() + "');") + " } print('tamam');";
        plasmaScript(js, (out, err) => cb && cb(out === "tamam", err));
    }
    property double batterySince: 0
    onOnBatteryChanged: batterySince = onBattery ? Date.now() : 0
    function videoState(cb) {
        const js = "var hepsi = 0, duran = 0, pilde = 0, son = 0, dinlenen = 0; var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (d.screen < 0 || d.wallpaperPlugin != '" + videoPlugin + "') continue; d.currentConfigGroup = ['Wallpaper', '" + videoPlugin + "', 'General']; hepsi++; if (String(d.readConfig('Durdu', false)) == 'true') duran++; if (String(d.readConfig('PildeDur', true)) != 'false') pilde++; son = Math.max(son, Number(d.readConfig('Istendi', '')) || 0); if ((Number(d.readConfig('Dinlen', '')) || 0) > (Number(d.readConfig('Istendi', '')) || 0)) dinlenen++; } print(hepsi + ' ' + duran + ' ' + pilde + ' ' + son + ' ' + dinlenen);";
        plasmaScript(js, out => {
            const n = String(out || "").trim().split(" ").map(Number);
            const any = n[0] > 0;
            cb(any, any && n[1] === n[0], !any ? "" : n[4] === n[0] ? "mod" : root.onBattery && n[2] === n[0] && n[3] < root.batterySince - 60000 ? "pil" : "");
        });
    }
    function stopVideos(stop, cb) {
        const js = "var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (d.wallpaperPlugin != '" + videoPlugin + "') continue; d.currentConfigGroup = ['Wallpaper', '" + videoPlugin + "', 'General']; d.writeConfig('Durdu', " + (stop ? "true" : "false") + ");" + (stop ? "" : " d.writeConfig('Istendi', '" + Date.now() + "');") + " } print('tamam');";
        plasmaScript(js, (out, err) => cb && cb(out === "tamam", err));
    }
    function setPictureWallpaper(ids, path, cb) {
        const js = "var ids = " + JSON.stringify(ids) + "; var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (ids.length && ids.indexOf(d.screen) < 0) continue; d.wallpaperPlugin = 'org.kde.image'; d.currentConfigGroup = ['Wallpaper', 'org.kde.image', 'General']; d.writeConfig('Image', " + JSON.stringify(fileUrl(path)) + "); d.writeConfig('FillMode', 2); } print('tamam');";
        plasmaScript(js, (out, err) => cb && cb(out === "tamam", err));
    }

    function restoreWallpaper(list, cb) {
        const js = "var L = " + JSON.stringify(list) + "; var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; for (var k = 0; k < L.length; k++) { var w = L[k]; if (d.screen != w.id) continue; d.wallpaperPlugin = w.eklenti; d.currentConfigGroup = ['Wallpaper', w.eklenti, 'General']; if (w.deger && w.eklenti == '" + videoPlugin + "') { d.writeConfig('Video', w.deger); d.writeConfig('Durdu', false); d.writeConfig('Istendi', '" + Date.now() + "'); } else if (w.deger && w.eklenti == 'org.kde.image') { d.writeConfig('Image', w.deger); d.writeConfig('FillMode', w.dolgu); } } } print('tamam');";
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

    property double timerEnd: 0
    property double timerLeft: 0
    property bool timerDone: false
    readonly property bool timerRunning: timerEnd > 0
    readonly property double timerRemaining: timerRunning ? Math.max(0, timerEnd - now.getTime()) : timerLeft
    function startTimer(ms) {
        timerDone = false;
        timerLeft = 0;
        timerEnd = Date.now() + ms;
    }
    function pauseTimer() {
        timerLeft = Math.max(0, timerEnd - Date.now());
        timerEnd = 0;
    }
    function resetTimer() {
        timerEnd = 0;
        timerLeft = 0;
        timerDone = false;
    }
    function tickTimer() {
        if (timerRunning && now.getTime() >= timerEnd) {
            timerEnd = 0;
            timerLeft = 0;
            timerDone = true;
            notify(Dil.t("Süre doldu"), Dil.t("Adareva'nın sayacı bitti."), "chronometer");
        }
    }

    TaskManager.TasksModel {
        id: tasks
        filterByVirtualDesktop: false
        filterByScreen: false
        filterByActivity: false
        groupMode: TaskManager.TasksModel.GroupDisabled
    }
    property var screenTime: ({})
    property bool screenTimeLoaded: false
    property bool screenTimeDirty: false
    property bool locked: false
    readonly property bool countingScreenTime: Plasmoid.configuration.ekranSuresiAcik && hasTab("sure") && !sideScreen
    function dayKey(d) {
        return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
    }
    function countScreenTime(seconds) {
        if (!screenTimeLoaded || locked) {
            return;
        }
        const key = dayKey(new Date());
        const day = screenTime[key] || {};
        const seen = {};
        const roles = TaskManager.AbstractTasksModel;
        for (let i = 0; i < tasks.count; i++) {
            const idx = tasks.index(i, 0);
            if (!tasks.data(idx, roles.IsWindow)) {
                continue;
            }
            const name = tasks.data(idx, roles.AppName) || tasks.data(idx, Qt.DisplayRole) || "";
            if (!name) {
                continue;
            }
            const front = !!tasks.data(idx, roles.IsActive);
            const was = seen[name] || 0;
            seen[name] = front ? 2 : Math.max(was, 1);
        }
        for (const name in seen) {
            const row = day[name] || [0, 0];
            row[seen[name] === 2 ? 0 : 1] += seconds;
            day[name] = row;
        }
        screenTime[key] = day;
        screenTimeDirty = true;
    }
    function saveScreenTime() {
        if (!screenTimeDirty) {
            return;
        }
        ageScreenTime();
        keep("ekran-suresi", screenTime);
        screenTimeDirty = false;
    }
    readonly property int recentDays: 14
    property var oldScreenTime: ({})
    property bool oldScreenTimeLoaded: false
    property bool agingScreenTime: false
    property string agedOn: ""
    function loadOldScreenTime() {
        loadKept("ekran-suresi-eski", (v, ok) => {
            if (ok) {
                oldScreenTime = v || {};
                oldScreenTimeLoaded = true;
            }
        });
    }
    function ageScreenTime() {
        const old = Sure.ayir(screenTime, recentDays).eski;
        const out = Object.keys(old);
        const today = new Date();
        if (agingScreenTime || (out.length === 0 && agedOn === dayKey(today))) {
            return;
        }
        agingScreenTime = true;
        const done = kept => {
            agingScreenTime = false;
            agedOn = dayKey(today);
            for (const k of out) {
                delete screenTime[k];
            }
            screenTimeDirty = screenTimeDirty || out.length > 0;
            if (oldScreenTimeLoaded) {
                oldScreenTime = kept;
            }
        };
        loadKept("ekran-suresi-eski", (v, ok) => {
            if (!ok) {
                agingScreenTime = false;
                return;
            }
            const days = Plasmoid.configuration.ekranSuresiSakla || recentDays;
            const kept = days > recentDays ? Sure.buda(Object.assign({}, v || {}, old), days, today) : {};
            if (JSON.stringify(kept) === JSON.stringify(v || {})) {
                done(kept);
                return;
            }
            api("POST", "/api/veri", {ad: "ekran-suresi-eski", veri: kept}, (r, status) => {
                if (status === 200) {
                    done(kept);
                } else {
                    agingScreenTime = false;
                }
            });
        });
    }
    Timer {
        interval: 5000
        repeat: true
        running: root.countingScreenTime
        onTriggered: root.countScreenTime(5)
    }
    Timer {
        interval: 30000
        repeat: true
        running: root.countingScreenTime
        triggeredOnStart: true
        onTriggered: {
            root.bus("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver", "GetActive", "", [], d => root.locked = !!(d && d[0]));
            if (!root.screenTimeLoaded) {
                root.loadKept("ekran-suresi", (v, ok) => {
                    if (ok) {
                        root.screenTime = v || {};
                        root.screenTimeLoaded = true;
                    }
                });
            }
        }
    }
    Timer {
        interval: 60000
        repeat: true
        running: root.countingScreenTime
        onTriggered: root.saveScreenTime()
    }

    property var shelf: []
    property bool shelfLoaded: false
    function loadShelf(then) {
        loadKept("raf", (v, ok) => {
            if (ok) {
                shelf = Array.isArray(v) ? v : [];
                shelfLoaded = true;
            }
            if (then) {
                then();
            }
        });
    }
    function addToShelf(urls) {
        const paths = urls.map(u => decodeURIComponent(String(u).replace(/^file:\/\//, ""))).filter(p => p !== "");
        loadShelf(() => {
            if (!shelfLoaded) {
                return;
            }
            const list = shelf.slice();
            for (const path of paths) {
                if (!list.includes(path)) {
                    list.unshift(path);
                }
            }
            shelf = list.slice(0, 60);
            keep("raf", shelf);
        });
    }
    function removeFromShelf(path) {
        shelf = shelf.filter(p => p !== path);
        loadShelf(() => {
            if (shelfLoaded) {
                shelf = shelf.filter(p => p !== path);
                keep("raf", shelf);
            }
        });
    }
    readonly property Converter converter: Converter {
        island: root
    }
    readonly property Duvarlar walls: Duvarlar {
        island: root
    }
    property bool filesOver: false
    function filesEnter(urls) {
        filesGone.stop();
        if (hasTab("dosyalar")) {
            converter.dragIn(urls);
        }
        filesOver = true;
        expanded = true;
    }
    function filesLeave() {
        filesGone.restart();
    }
    function filesDrop(urls, place) {
        filesGone.stop();
        const known = converter.over;
        if (place.tur === "raf" || converter.busy || !hasTab("dosyalar") || (known && !converter.overReady)) {
            addToShelf(urls);
        } else {
            converter.take(urls, () => addToShelf(urls));
            if (place.tur === "bicim") {
                converter.choose(place.secenek);
            }
        }
        filesOver = false;
        converter.dragOut();
        tabRequested("dosyalar");
        dropped.restart();
    }
    Timer {
        id: filesGone
        interval: 400
        onTriggered: {
            root.filesOver = false;
            root.converter.dragOut();
            closing.restart();
        }
    }
    Timer {
        id: dropped
        interval: 3000
        onTriggered: closing.restart()
    }

    property bool overPill: false
    property bool overCard: false
    property bool pinned: false
    property bool holdOpen: false
    property bool dialogUp: false
    hideOnWindowDeactivate: pinned && !dialogUp
    property double hoverOpenedAt: 0
    Timer {
        id: hoverGrace
        interval: 900
    }

    property bool windowCarried: false
    readonly property bool makesWay: windowCarried && !expanded
    onWindowCarriedChanged: {
        if (windowCarried) {
            opening.stop();
            carriedLong.restart();
            if (!pinned && !holdOpen && !dialogUp) {
                expanded = false;
            }
        } else {
            carriedLong.stop();
            justLetGo.restart();
        }
    }
    Timer {
        id: justLetGo
        interval: 450
    }
    Timer {
        id: carriedLong
        interval: 60000
        onTriggered: root.windowCarried = false
    }

    Timer {
        id: opening
        interval: Math.max(0, Plasmoid.configuration.acilmaGecikmesi)
        onTriggered: {
            if (root.overPill && !root.expanded) {
                root.pinned = false;
                root.hoverOpenedAt = Date.now();
                hoverGrace.restart();
                root.expanded = true;
            }
        }
    }
    Timer {
        id: closing
        interval: 450
        onTriggered: {
            if (hoverGrace.running || dropped.running) {
                closing.restart();
                return;
            }
            if (!root.overPill && !root.overCard && !root.pinned && !root.holdOpen && !root.filesOver && !root.dialogUp) {
                root.expanded = false;
            }
        }
    }
    onOverPillChanged: {
        if (overPill) {
            closing.stop();
            if (Plasmoid.configuration.hoverAcar && !windowCarried && !justLetGo.running) {
                opening.restart();
            }
        } else {
            opening.stop();
            closing.restart();
        }
    }
    onOverCardChanged: {
        if (overCard) {
            closing.stop();
        } else {
            closing.restart();
        }
    }
    onContextualActionsAboutToShow: {
        opening.stop();
        expanded = false;
    }
    onHoldOpenChanged: if (!holdOpen) closing.restart()
    onDialogUpChanged: if (!dialogUp) closing.restart()
    onExpandedChanged: {
        if (expanded) {
            loadShelf(null);
            loadApps(null);
            if (!countingScreenTime) {
                loadKept("ekran-suresi", (v, ok) => {
                    if (ok) {
                        root.screenTime = v || {};
                        root.screenTimeLoaded = true;
                    }
                });
            }
        }
        if (!expanded) {
            if (hoverOpenedAt > 0 && Date.now() - hoverOpenedAt < 1500) {
                console.warn("adareva-ada: üzerine gelince açılan kart " + (Date.now() - hoverOpenedAt) + " ms sonra kapandı (ada: " + overPill + ", kart: " + overCard + ")");
            }
            hoverOpenedAt = 0;
            askedTab = "";
            pinned = false;
            holdOpen = false;
            if (sawNotifications) {
                notifs.lastRead = undefined;
                sawNotifications = false;
            }
            saveScreenTime();
        }
    }

    function toggle() {
        opening.stop();
        if (expanded && pinned) {
            expanded = false;
        } else {
            pinned = true;
            expanded = true;
        }
    }

    readonly property string nextTab: {
        if (askedTab !== "" && hasTab(askedTab)) {
            return askedTab;
        }
        const set = Plasmoid.configuration.ilkSekme;
        if (set && set !== "otomatik" && hasTab(set)) {
            return set;
        }
        if (upkeep.asama === "sayiyor" && hasTab("bakim")) {
            return "bakim";
        }
        if (timerDone && hasTab("ogeler")) {
            return "ogeler";
        }
        if (playing && hasTab("muzik")) {
            return "muzik";
        }
        if (unread > 0 && hasTab("bildirim")) {
            return "bildirim";
        }
        return hasTab(lastTab) ? lastTab : tabs[0].id;
    }
    property string lastTab: Plasmoid.configuration.sonSekme
    function usedTab(id) {
        lastTab = id;
        keepLastTab.restart();
    }
    Timer {
        id: keepLastTab
        interval: 5000
        onTriggered: {
            if (root.expanded) {
                restart();
            } else if (Plasmoid.configuration.sonSekme !== root.lastTab) {
                Plasmoid.configuration.sonSekme = root.lastTab;
            }
        }
    }

    readonly property real pillWidth: compactRepresentationItem ? compactRepresentationItem.width : 0

    compactRepresentation: Pill {
        island: root
    }
    fullRepresentation: Card {
        island: root
    }
}
