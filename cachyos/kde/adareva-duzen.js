var WALLPAPER = "org.adareva.video";

function say(tr, en) {
    return ADAREVA.en ? en : tr;
}

function geometry(i) {
    var g = screenGeometry(i);
    return {x: g.x, y: g.y, w: g.width, h: g.height};
}
function landscape(i) {
    var g = geometry(i);
    return g.w >= g.h;
}
function sideIsland(w) {
    w.currentConfigGroup = ["General"];
    var side = String(w.readConfig("yanEkran", "false")) === "true";
    w.currentConfigGroup = [];
    return side;
}
function area(i) {
    var g = geometry(i);
    return g.w * g.h;
}

var main = 0;
if (ADAREVA.mainScreen >= 0 && ADAREVA.mainScreen < screenCount) {
    main = ADAREVA.mainScreen;
} else if (!landscape(0)) {
    for (var i = 1; i < screenCount; i++) {
        if (landscape(i) && (main === 0 || area(i) > area(main))) {
            main = i;
        }
    }
}

var report = [];
var launchers = [];

if (ADAREVA.layout) {
    var keep = function (list) {
        if (typeof list === "string") {
            list = list.length ? list.split(",") : [];
        }
        for (var k = 0; list && k < list.length; k++) {
            var l = String(list[k]).trim();
            if (l.length && launchers.indexOf(l) < 0) {
                launchers.push(l);
            }
        }
    };
    var islandConfig = null;
    var old = panels();
    for (var p = 0; p < old.length; p++) {
        var widgets = old[p].widgets();
        for (var w = 0; w < widgets.length; w++) {
            var t = widgets[w].type;
            if (t === "org.kde.plasma.icontasks" || t === "org.kde.plasma.taskmanager") {
                widgets[w].currentConfigGroup = ["General"];
                keep(widgets[w].readConfig("launchers", []));
            } else if (t === "org.adareva.island" && islandConfig === null && !sideIsland(widgets[w])) {
                widgets[w].currentConfigGroup = ["General"];
                var keys = widgets[w].configKeys || [];
                islandConfig = {};
                for (var c = 0; c < keys.length; c++) {
                    islandConfig[keys[c]] = widgets[w].readConfig(keys[c]);
                }
            }
        }
    }
    if (launchers.length === 0) {
        launchers = ["preferred://filemanager", "preferred://browser", "applications:org.kde.konsole.desktop", "applications:systemsettings.desktop"];
    }
    for (var r = 0; r < old.length; r++) {
        old[r].remove();
    }

    var topPanel = function (screen, thickness, floating, role) {
        var panel = new Panel();
        panel.location = "top";
        panel.screen = screen;
        panel.height = thickness;
        panel.alignment = "center";
        panel.lengthMode = "fit";
        panel.floating = floating;
        panel.hiding = "windowsgobelow";
        panel.opacity = "adaptive";
        panel.currentConfigGroup = ["Adareva"];
        panel.writeConfig("rol", role);
        panel.currentConfigGroup = [];
        return panel;
    };

    var island = topPanel(main, 32, false, "ada").addWidget("org.adareva.island");
    if (islandConfig) {
        island.currentConfigGroup = ["General"];
        for (var key in islandConfig) {
            island.writeConfig(key, islandConfig[key]);
        }
    }

    var dock = new Panel();
    dock.location = "bottom";
    dock.screen = main;
    dock.height = 44;
    dock.alignment = "center";
    dock.lengthMode = "fit";
    dock.floating = true;
    dock.hiding = "none";
    dock.opacity = "adaptive";
    dock.currentConfigGroup = ["Adareva"];
    dock.writeConfig("rol", "dock");
    dock.currentConfigGroup = [];
    dock.addWidget("org.kde.plasma.kickoff");
    var tasks = dock.addWidget("org.kde.plasma.icontasks");
    tasks.currentConfigGroup = ["General"];
    tasks.writeConfig("launchers", launchers);
    dock.addWidget("org.kde.plasma.marginsseparator");
    dock.addWidget("org.kde.plasma.systemtray");

    for (var s = 0; s < screenCount; s++) {
        if (s === main) {
            continue;
        }
        var sideOne = topPanel(s, 32, false, "yan-ada").addWidget("org.adareva.island");
        sideOne.currentConfigGroup = ["General"];
        for (var sk in islandConfig || {}) {
            if (sk !== "sonSekme" && sk !== "ortakHaber") {
                sideOne.writeConfig(sk, islandConfig[sk]);
            }
        }
        sideOne.writeConfig("yanEkran", true);
    }
    var g = geometry(main);
    report.push(say("Düzen uygulandı: ana ekran " + g.w + "x" + g.h + ", toplam " + screenCount + " ekran, görev çubuğunda " + launchers.length + " sabit uygulama" + (islandConfig ? ", adanın ayarları korundu" : ""),
        "The layout is in place: main screen " + g.w + "x" + g.h + ", screens: " + screenCount + ", apps pinned to the taskbar: " + launchers.length + (islandConfig ? ", the island's settings were kept" : "")));
}

function wallFor(desk) {
    var list = ADAREVA.walls || [];
    if (desk.screen >= 0 && desk.screen < screenCount) {
        var g = geometry(desk.screen);
        for (var n = 0; n < list.length; n++) {
            if (list[n].x === g.x && list[n].y === g.y) {
                return list[n].url;
            }
        }
        return desk.screen === main ? (ADAREVA.mainWall || "") : "";
    }
    return ADAREVA.mainWall || "";
}
var walls = 0;
var all = desktops();
for (var d = 0; d < all.length; d++) {
    var desk = all[d];
    var url = wallFor(desk);
    if (!url) {
        continue;
    }
    desk.wallpaperPlugin = WALLPAPER;
    desk.currentConfigGroup = ["Wallpaper", WALLPAPER, "General"];
    desk.writeConfig("Video", url);
    if (desk.screen >= 0) {
        walls++;
    }
}
if (walls) {
    report.push(say(walls + " ekranda video duvar kağıdı", "screens with a video wallpaper: " + walls));
}
print(report.length ? report.join("; ") : say("Düzene dokunulmadı", "The layout wasn't touched"));
