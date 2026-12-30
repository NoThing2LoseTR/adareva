import QtQuick

Item {
    id: walls

    required property var island

    readonly property var sections: [
        {id: "calm", ad: Dil.t("Sakin")},
        {id: "anime", ad: Dil.t("Anime")},
        {id: "ghibli", ad: Dil.t("Ghibli")},
        {id: "nature", ad: Dil.t("Doğa")},
        {id: "space", ad: Dil.t("Uzay")},
        {id: "city", ad: Dil.t("Şehir")},
        {id: "minimal", ad: Dil.t("Minimal")},
        {id: "today", ad: Dil.t("Bugün")},
        {id: "photos", ad: Dil.t("Fotoğraf")}
    ]

    property var kept: ({})
    readonly property string daily: kept.gunluk || ""
    readonly property var before: Array.isArray(kept.onceki) ? kept.onceki : []
    property var screens: []
    property string section: ""
    property var pictures: []
    property bool looking: false
    property string trouble: ""

    property string running: ""
    property string next: ""
    readonly property string marked: next || running
    property var making: ({})

    readonly property bool hasVideos: screens.some(s => isVideo(s))
    property bool videosStopped: false
    property string videosRest: ""
    readonly property bool videosPlay: hasVideos && !videosStopped && videosRest === ""

    function isVideo(s) {
        return s.eklenti === island.videoPlugin;
    }
    function fileOf(s) {
        const raw = String(s.deger || "").replace(/^file:\/\//, "");
        try {
            return decodeURIComponent(raw);
        } catch (e) {
            return raw;
        }
    }
    function pictureOf(s) {
        const m = s.eklenti === "org.kde.image" ? fileOf(s).match(/\/duvar-kagitlari\/((?:OHR\.|wh-|ps-)[^\/]+)_\d+x\d+\.(?:jpg|png)$/) : null;
        return m ? m[1] : "";
    }
    readonly property string current: {
        for (const s of screens) {
            const id = pictureOf(s);
            if (id) {
                return id;
            }
        }
        return "";
    }
    readonly property string own: {
        const kept = before.map(s => fileOf(s)).concat(screens.filter(s => !pictureOf(s)).map(s => fileOf(s)));
        return (current ? kept : kept.slice(before.length)).find(f => f !== "") || "";
    }
    readonly property bool canGoBack: current === "" || before.length > 0

    function look() {
        trouble = "";
        island.loadKept("duvar", (v, ok) => {
            if (ok) {
                kept = v || {};
            }
            refresh(() => {
                if (section === "") {
                    show(hasVideos ? "video" : kept.bolum || "calm");
                } else if (section !== "video") {
                    ask();
                }
            });
        });
    }
    function refresh(cb) {
        island.screens(list => {
            screens = list;
            island.videoState((any, stopped, resting) => {
                videosStopped = stopped;
                videosRest = resting;
            });
            if (cb) {
                cb();
            }
        });
    }
    property var changes: []
    function change(how, cb) {
        changes.push({how: how, cb: cb});
        if (changes.length === 1) {
            nextChange();
        }
    }
    function nextChange() {
        const c = changes[0];
        island.loadKept("duvar", (v, ok) => {
            if (ok) {
                kept = Object.assign({}, v || {}, typeof c.how === "function" ? c.how(v || {}) : c.how);
                island.keep("duvar", kept);
            }
            changes.shift();
            if (changes.length) {
                nextChange();
            }
            if (c.cb) {
                c.cb(ok);
            }
        });
    }
    function show(id) {
        if (section === id) {
            return;
        }
        section = id;
        trouble = "";
        pictures = [];
        if (id !== "video") {
            ask();
            if (kept.bolum !== id) {
                change({bolum: id});
            }
        }
    }
    function size() {
        const all = screens.map(s => s.piksel).sort((a, b) => b[0] * b[1] - a[0] * a[1]);
        return all[0] || [1920, 1080];
    }
    function list(id, cb) {
        const [w, h] = size();
        island.api("GET", "/api/resimler?bolum=" + id + "&en=" + w + "&boy=" + h, null, v => cb(v ? v.resimler : [], v ? v.hata || "" : Dil.t("Adareva servisine ulaşılamadı.")));
    }
    function ask() {
        const id = section;
        looking = true;
        list(id, (all, why) => {
            if (section !== id) {
                return;
            }
            looking = false;
            pictures = all;
            trouble = why;
        });
    }

    function choose(id) {
        trouble = "";
        if (running) {
            next = id === running ? "" : id;
            return;
        }
        if (id === (current || "seninki")) {
            return;
        }
        running = id;
        const done = why => {
            trouble = why;
            running = "";
            refresh();
            const then = next;
            next = "";
            if (then) {
                choose(then);
            }
        };
        if (id === "seninki") {
            putBack(done);
        } else {
            putUp(id, [], done);
        }
    }
    function remember(cb) {
        island.screens(now => change(v => {
            const was = Array.isArray(v.onceki) ? v.onceki : [];
            const all = now.map(s => pictureOf(s) ? was.find(w => w.ad === s.ad) : {ad: s.ad, eklenti: s.eklenti, deger: s.deger, dolgu: s.dolgu}).filter(s => !!s);
            return {onceki: all.concat(was.filter(w => !now.some(s => s.ad === w.ad)))};
        }, cb));
    }
    function putUp(id, ids, done) {
        const [w, h] = size();
        island.api("POST", "/api/duvar-kagidi", {resim: id, en: w, boy: h}, v => {
            if (!v) {
                done(Dil.t("Adareva servisine ulaşılamadı."));
                return;
            }
            island.watchJob(v.no, null, r => {
                if (r.durum !== "bitti" || !r.yapilan.length) {
                    done(r.hata || Dil.t("Resim indirilemedi."));
                    return;
                }
                remember(ok => {
                    if (!ok) {
                        done(Dil.t("Adareva servisine ulaşılamadı."));
                        return;
                    }
                    island.setPictureWallpaper(ids, r.yapilan[0], ok => done(ok ? "" : Dil.t("Plasma duvar kağıdını değiştiremedi.")));
                });
            });
        });
    }
    function putBack(done) {
        const list = [];
        for (const w of before) {
            const s = screens.find(s => s.ad === w.ad);
            if (s && pictureOf(s)) {
                list.push({id: s.id, eklenti: w.eklenti, deger: w.deger, dolgu: w.dolgu});
            }
        }
        if (daily) {
            change({gunluk: ""});
        }
        island.restoreWallpaper(list, ok => done(ok ? "" : Dil.t("Plasma duvar kağıdını değiştiremedi.")));
    }

    function setDaily(on) {
        trouble = "";
        if (!on) {
            change({gunluk: ""});
            return;
        }
        const id = section;
        const first = pictures.length ? pictures[0].id : "";
        kept = Object.assign({}, kept, {gunluk: id});
        change({gunluk: id, gunlukSon: first ? day() : ""});
        if (first) {
            choose(first);
        } else {
            soon.restart();
        }
    }
    function day() {
        return island.dayKey(new Date());
    }
    function seeToDaily() {
        island.loadKept("duvar", (v, ok) => {
            if (!ok || !v || !v.gunluk || v.gunlukSon === day() || running) {
                return;
            }
            const today = day();
            refresh(() => {
                const free = screens.filter(s => !isVideo(s)).map(s => s.id);
                if (!free.length) {
                    return;
                }
                list(v.gunluk, (all, why) => {
                    if (why || !all.length || running) {
                        return;
                    }
                    putUp(all[0].id, free, why => {
                        if (!why) {
                            change({gunlukSon: today});
                            refresh();
                        }
                    });
                });
            });
        });
    }
    Timer {
        interval: 10 * 60000
        repeat: true
        running: !walls.island.sideScreen
        onTriggered: walls.seeToDaily()
    }
    Timer {
        id: soon
        interval: 60000
        running: !walls.island.sideScreen
        onTriggered: walls.seeToDaily()
    }

    function play(on) {
        island.stopVideos(!on, ok => {
            if (ok) {
                videosStopped = !on;
                videosRest = "";
            }
        });
    }
    function mark(name, what) {
        const m = Object.assign({}, making);
        if (what) {
            m[name] = what;
        } else {
            delete m[name];
        }
        making = m;
    }
    function pickVideo(name, path) {
        const s = screens.find(s => s.ad === name);
        if (!s) {
            return;
        }
        trouble = "";
        const old = making[name];
        if (old && old.no) {
            island.api("POST", "/api/is/durdur", {no: old.no}, null);
        }
        const mine = {oran: 0, hata: "", no: 0, yol: path};
        mark(name, mine);
        const still = () => making[name] && making[name].yol === path;
        const failed = why => still() && mark(name, {oran: -1, hata: why, no: 0, yol: path});
        island.setVideoWallpaper([s.id], path, ok => {
            if (!ok) {
                failed(Dil.t("Plasma duvar kağıdını değiştiremedi."));
                return;
            }
            refresh();
            island.api("POST", "/api/video", {yol: path, genislik: s.piksel[0], yukseklik: s.piksel[1]}, v => {
                if (!v) {
                    failed(Dil.t("Adareva servisine ulaşılamadı."));
                    return;
                }
                if (still()) {
                    mark(name, {oran: 0, hata: "", no: v.no, yol: path});
                }
                island.watchJob(v.no, part => still() && making[name].no === v.no && mark(name, {oran: part, hata: "", no: v.no, yol: path}), r => {
                    if (!still() || making[name].no !== v.no) {
                        return;
                    }
                    if (r.durum !== "bitti" || !r.yapilan.length) {
                        failed(r.hata || Dil.t("Video hazırlanamadı."));
                        return;
                    }
                    putCopy(name, path, r.yapilan[0], ok => {
                        if (ok) {
                            mark(name, null);
                            refresh();
                        } else {
                            failed(Dil.t("Plasma duvar kağıdını değiştiremedi."));
                        }
                    });
                });
            });
        });
    }
    function putCopy(name, path, copy, cb) {
        island.screens(list => {
            const now = list.find(e => e.ad === name);
            if (!now || !isVideo(now) || fileOf(now) !== path) {
                cb(true);
                return;
            }
            island.setVideoWallpaper([now.id], copy, ok => {
                if (!ok) {
                    cb(false);
                    return;
                }
                island.setLockVideo(now, copy, () => cb(true));
            }, true);
        });
    }
    function removeVideo(name) {
        const s = screens.find(s => s.ad === name);
        if (!s) {
            return;
        }
        const old = making[name];
        if (old && old.no) {
            island.api("POST", "/api/is/durdur", {no: old.no}, null);
        }
        mark(name, null);
        island.restoreWallpaper([{id: s.id, eklenti: "org.kde.image", deger: ""}], ok => {
            trouble = ok ? "" : Dil.t("Plasma duvar kağıdını değiştiremedi.");
            refresh();
        });
    }
}
