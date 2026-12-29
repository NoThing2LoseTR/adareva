var ISLAND = "org.adareva.island";
var TASKS = ["org.kde.plasma.icontasks", "org.kde.plasma.taskmanager"];
var HIDING = {hep: "none", cekil: "dodgewindows", gizle: "autohide"};
if (typeof ADAREVA === "undefined") {
    var ADAREVA = {};
}
function say(tr, en) {
    return ADAREVA.en ? en : tr;
}

function find(panel, types) {
    var ws = panel.widgets();
    for (var i = 0; i < ws.length; i++) {
        if (types.indexOf(ws[i].type) >= 0) {
            return ws[i];
        }
    }
    return null;
}
function role(panel) {
    panel.currentConfigGroup = ["Adareva"];
    var r = String(panel.readConfig("rol", ""));
    panel.currentConfigGroup = [];
    return r;
}
function tag(panel, r) {
    panel.currentConfigGroup = ["Adareva"];
    panel.writeConfig("rol", r);
    panel.currentConfigGroup = [];
}

function sideIsland(w) {
    w.currentConfigGroup = ["General"];
    var side = String(w.readConfig("yanEkran", "false")) === "true";
    w.currentConfigGroup = [];
    return side;
}

var all = panels();
var islandPanel = null;
var island = null;
for (var p = 0; p < all.length && !island; p++) {
    var found = all[p].widgets(ISLAND);
    for (var f = 0; f < found.length && !island; f++) {
        if (!sideIsland(found[f])) {
            islandPanel = all[p];
            island = found[f];
        }
    }
}

if (!island) {
    print(say("Adareva bulunamadı; paneller olduğu gibi kaldı", "Adareva wasn't found; the panels stay as they are"));
} else {
    island.currentConfigGroup = ["General"];
    var cfg = function (key, def) {
        var v = ADAREVA.ayar && ADAREVA.ayar[key] !== undefined ? ADAREVA.ayar[key] : island.readConfig(key, "");
        return v === "" || v === undefined || v === null ? def : v;
    };
    var height = Math.max(28, Math.min(96, Math.round(Number(cfg("dockYukseklik", 44)) || 44)));
    var look = HIDING[String(cfg("dockGorunum", "hep"))] ? String(cfg("dockGorunum", "hep")) : "hep";
    var hiding = HIDING[look];
    var tray = String(cfg("dockTepsi", true)) !== "false";
    var side = String(cfg("yanDock", true)) !== "false";
    var main = islandPanel.screen;
    var each = cfg("dockEkranlar", []);
    each = typeof each === "string" ? each.split(",") : [].concat(each);
    var order = [];
    for (var o = 0; o < screenCount; o++) {
        if (o !== main) {
            order.push({no: o, yer: screenGeometry(o)});
        }
    }
    order.sort(function (a, b) {
        return a.yer.x - b.yer.x || a.yer.y - b.yer.y;
    });
    function lookOn(screen) {
        for (var i = 0; i < order.length; i++) {
            if (order[i].no === screen) {
                var own = String(each[i + 1] || "");
                return own === "yok" ? "" : HIDING[own] ? own : side ? look : "";
            }
        }
        return side ? look : "";
    }
    var report = [];

    islandPanel.floating = false;
    islandPanel.height = 32;
    if (islandPanel.widgets().length === 1) {
        islandPanel.alignment = "center";
        islandPanel.lengthMode = "fit";
        islandPanel.hiding = "windowsgobelow";
    }
    tag(islandPanel, "ada");

    var dock = null;
    var launchers = [];
    for (var d = 0; d < all.length; d++) {
        var cand = all[d];
        if (cand.location === "bottom" && cand.screen === main && (role(cand) === "dock" || find(cand, TASKS))) {
            dock = cand;
            break;
        }
    }
    if (dock) {
        dock.height = height;
        dock.hiding = hiding;
        tag(dock, "dock");
        var tasks = find(dock, TASKS);
        if (tasks) {
            tasks.currentConfigGroup = ["General"];
            launchers = tasks.readConfig("launchers", []);
        }
        var trays = dock.widgets("org.kde.plasma.systemtray");
        if (!tray) {
            for (var t = 0; t < trays.length; t++) {
                trays[t].remove();
            }
        } else if (trays.length === 0) {
            dock.addWidget("org.kde.plasma.systemtray");
        }
        report.push(say("görev çubuğu " + height + " piksel, ", "taskbar " + height + " pixels, ") + {
            none: say("hep görünür", "always shown"),
            dodgewindows: say("pencere gelince çekilir", "makes way for windows"),
            autohide: say("kendiliğinden gizlenir", "hides by itself")
        }[hiding] + (tray ? "" : say(", sistem tepsisi kaldırıldı", ", without the system tray")));
    } else {
        report.push(say("ana ekranda görev çubuğu bulunamadı", "no taskbar was found on the main screen"));
    }

    var SKIP = ["yanEkran", "ortakHaber", "sonSekme", "dockYukseklik", "dockGorunum", "dockTepsi", "yanDock", "dockEkranlar"];
    var mainKeys = island.configKeys || [];
    var mainConfig = {};
    for (var mk = 0; mk < mainKeys.length; mk++) {
        if (SKIP.indexOf(mainKeys[mk]) < 0) {
            mainConfig[mainKeys[mk]] = island.readConfig(mainKeys[mk]);
        }
    }

    function keep(w, key, value) {
        if (String(w.readConfig(key)) === String(value)) {
            return false;
        }
        w.writeConfig(key, value);
        return true;
    }

    var sideIslands = 0;
    var islands = [island];
    var changed = [false];
    for (var e = 0; e < screenCount; e++) {
        if (e === main) {
            continue;
        }
        var top = null;
        for (var k = 0; k < all.length && !top; k++) {
            var tp = all[k];
            if (tp.location !== "top" || tp.screen !== e) {
                continue;
            }
            var ws = tp.widgets();
            var r = role(tp);
            if (r === "saat" || r === "yan-ada" || (ws.length === 1 && (ws[0].type === "org.kde.plasma.digitalclock" || ws[0].type === ISLAND))) {
                top = tp;
            }
        }
        if (!top) {
            continue;
        }
        var clocks = top.widgets("org.kde.plasma.digitalclock");
        for (var cl = 0; cl < clocks.length; cl++) {
            clocks[cl].remove();
        }
        var mine = top.widgets(ISLAND);
        var sideOne = mine.length ? mine[0] : top.addWidget(ISLAND);
        sideOne.currentConfigGroup = ["General"];
        var other = keep(sideOne, "yanEkran", true);
        for (var key in mainConfig) {
            other = keep(sideOne, key, mainConfig[key]) || other;
        }
        changed.push(other);
        islands.push(sideOne);
        top.floating = false;
        top.height = 32;
        top.alignment = "center";
        top.lengthMode = "fit";
        top.hiding = "windowsgobelow";
        tag(top, "yan-ada");
        sideIslands++;
    }
    if (sideIslands) {
        report.push(say(sideIslands + " yan ekranda ada", "island on " + sideIslands + " side screen" + (sideIslands === 1 ? "" : "s")));
    }
    for (var is = 0; is < islands.length; is++) {
        islands[is].currentConfigGroup = ["General"];
        var docks = {dockYukseklik: height, dockGorunum: look, dockTepsi: tray, yanDock: side, dockEkranlar: each};
        for (var dk in docks) {
            changed[is] = keep(islands[is], dk, docks[dk]) || changed[is];
        }
        if (is > 0 && changed[is]) {
            islands[is].writeConfig("ortakHaber", String(Date.now()));
        }
        islands[is].currentConfigGroup = [];
    }

    var sides = 0;
    for (var s = 0; s < screenCount; s++) {
        if (s === main) {
            continue;
        }
        var own = null;
        for (var q = 0; q < all.length; q++) {
            var c = all[q];
            if (c.location === "bottom" && c.screen === s && (role(c) === "yan-dock" || find(c, TASKS))) {
                own = c;
                break;
            }
        }
        var sideLook = lookOn(s);
        if (!sideLook) {
            if (own && role(own) === "yan-dock") {
                own.remove();
            }
            continue;
        }
        if (!own) {
            own = new Panel();
            own.location = "bottom";
            own.screen = s;
            own.alignment = "center";
            own.lengthMode = "fit";
            own.floating = true;
            own.opacity = "adaptive";
            own.addWidget("org.kde.plasma.kickoff");
            var sideTasks = own.addWidget("org.kde.plasma.icontasks");
            sideTasks.currentConfigGroup = ["General"];
            sideTasks.writeConfig("launchers", launchers);
            sideTasks.writeConfig("showOnlyCurrentScreen", true);
            tag(own, "yan-dock");
        }
        own.height = height;
        own.hiding = HIDING[sideLook];
        sides++;
    }
    if (sides) {
        report.push(say(sides + " yan ekranda görev çubuğu", "taskbar on " + sides + " side screen" + (sides === 1 ? "" : "s")));
    }
    print(say("Paneller düzenlendi: ", "The panels are laid out: ") + report.join(", "));
}
