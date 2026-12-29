import QtQuick

Item {
    id: conv

    required property var island

    property string mode: "bos"
    property var lot: null
    property var chosen: null
    property string step: ""
    property real part: 0
    property int job: 0
    property var made: []
    property string note: ""
    property string sizes: ""
    property string trouble: ""
    readonly property bool doing: !!chosen && chosen.is === true
    property bool small: false

    readonly property bool busy: mode === "suruyor"
    readonly property bool windowOpen: mode !== "bos" && !(busy && small)
    readonly property var offers: lot ? lot.secenekler : []

    function name(p) {
        return String(p).replace(/\/$/, "").replace(/^.*\//, "");
    }
    function madeText() {
        return made.length === 1 ? Dil.t("%1 olarak kaydedildi").arg(name(made[0])) : Dil.t("%1 dosya kaydedildi").arg(made.length);
    }
    readonly property var toInstall: chosen ? chosen.gerek.filter(g => g.paket !== "") : []
    readonly property int toFetch: chosen ? chosen.gerek.reduce((n, g) => n + g.mb, 0) : 0

    function paths(urls) {
        const out = [];
        for (const u of urls) {
            let p = String(u).replace(/^file:\/\//, "");
            try {
                p = decodeURIComponent(p);
            } catch (e) {}
            if (p.startsWith("/")) {
                out.push(p.length > 1 ? p.replace(/\/$/, "") : p);
            }
        }
        return out;
    }
    function ask(list, cb) {
        island.api("POST", "/api/donusturme/teklif", {dosyalar: list}, cb);
    }

    property var over: null
    property string overKey: ""
    readonly property bool overReady: !!over && over.secenekler.length > 0 && !busy
    function dragIn(urls) {
        const list = paths(urls);
        const key = list.join("\n");
        if (key === overKey) {
            return;
        }
        overKey = key;
        over = null;
        if (list.length && !busy) {
            ask(list, v => {
                if (conv.overKey === key && v) {
                    conv.over = v;
                    more.look();
                }
            });
        }
    }
    function dragOut() {
        overKey = "";
        over = null;
    }

    function take(urls, other) {
        if (busy) {
            trouble = Dil.t("Önce süren iş bitsin");
            return;
        }
        const list = paths(urls);
        if (!list.length) {
            return;
        }
        if (over && overKey === list.join("\n")) {
            open(over);
            return;
        }
        mode = "bakiliyor";
        lot = null;
        trouble = "";
        ask(list, v => {
            if (other && v && !v.secenekler.length) {
                conv.mode = "bos";
                other();
            } else {
                conv.open(v);
            }
        });
    }
    function open(v) {
        if (busy) {
            return;
        }
        chosen = null;
        made = [];
        note = "";
        sizes = "";
        if (!v || !v.secenekler.length) {
            mode = "bos";
            lot = null;
            trouble = v ? Dil.t("Bu tür dosyalar dönüştürülemiyor") : Dil.t("Adareva servisine ulaşılamadı");
            return;
        }
        trouble = "";
        lot = v;
        mode = "hazir";
        more.look();
    }
    function choose(offer) {
        if (busy || !lot) {
            return;
        }
        if (offer.hedef === "kendi:edit-video") {
            island.openFilm(lot.dosyalar[0]);
            clear();
            return;
        }
        chosen = offer;
        trouble = "";
        if (offer.gerek.length) {
            mode = "soruyor";
        } else {
            start();
        }
    }
    function start() {
        if (busy || !lot || !chosen) {
            return;
        }
        mode = "suruyor";
        small = false;
        step = Dil.t("Başlıyor");
        part = 0;
        note = "";
        sizes = "";
        island.api("POST", "/api/donusturme", {dosyalar: lot.dosyalar, hedef: chosen.hedef, gerek: chosen.gerek.map(g => g.id)}, v => {
            if (!v) {
                conv.mode = "hazir";
                conv.trouble = Dil.t("İş başlatılamadı");
                return;
            }
            conv.job = v.no;
            conv.island.watchJob(v.no, (p, s) => {
                conv.part = p;
                conv.step = s.adim || conv.step;
            }, r => conv.ended(r));
        });
    }
    function ended(r) {
        const all = r.yapilan || [];
        if (all.length && r.durum !== "durdu") {
            made = all;
            note = r.not || "";
            sizes = r.boylar || "";
            mode = "bitti";
            const title = doing ? (note === "" ? Dil.t("Bitti") : Dil.t("Hepsi olmadı")) : note === "" ? Dil.t("Dönüştürüldü") : Dil.t("Hepsi dönüştürülmedi");
            island.notify(title, sizes === "" ? madeText() : madeText() + "\n" + sizes, "document-export");
            return;
        }
        if (r.durum !== "durdu" && r.eksik && r.eksik.length) {
            chosen = Object.assign({}, chosen, {gerek: r.eksik});
            mode = "soruyor";
            return;
        }
        mode = "hazir";
        if (r.durum !== "durdu") {
            trouble = r.hata || Dil.t("Bu dosya dönüştürülemedi");
            island.notify(doing ? Dil.t("Olmadı") : Dil.t("Dönüştürülmedi"), trouble, "dialog-warning");
        }
        refresh();
    }
    function stop() {
        island.api("POST", "/api/is/durdur", {no: job});
    }
    function again() {
        chosen = null;
        made = [];
        note = "";
        sizes = "";
        mode = "hazir";
        refresh();
    }
    function clear() {
        mode = "bos";
        lot = null;
        chosen = null;
        made = [];
        trouble = "";
    }

    readonly property bool installing: kurucu.kuruyor
    function install() {
        trouble = "";
        kurucu.kur(toInstall.map(g => g.paket).join(" ").split(" "));
    }
    PaketKurucu {
        id: kurucu
        api: conv.island.api
        onBitti: tamam => {
            if (!tamam) {
                conv.trouble = kurucu.neden;
            }
            conv.refresh();
        }
    }
    function installInTerminal() {
        const names = toInstall.map(g => g.paket).join(" ");
        const script = "sudo pacman -S --needed " + names + "; echo; read -rp '" + Dil.t("Bitti. Kapatmak için Enter tuşuna basın.") + " '";
        const quoted = "'" + script.replace(/'/g, "'\\''") + "'";
        island.run("for t in konsole alacritty kitty xterm; do command -v $t >/dev/null && { exec setsid -f $t -e bash -c " + quoted + "; }; done; exit 1", code => {
            if (code !== 0) {
                conv.trouble = Dil.t("Terminal bulunamadı. Komut: %1").arg("sudo pacman -S " + names);
            }
        });
    }

    function refresh() {
        if (!lot) {
            return;
        }
        const asked = lot;
        ask(asked.dosyalar, v => {
            if (!v || conv.lot !== asked || conv.busy || !v.secenekler.length) {
                return;
            }
            conv.lot = v;
            if (conv.mode === "soruyor" && conv.chosen) {
                const left = conv.chosen.gerek.filter(g => !v.kurulu.includes(g.id));
                if (left.length < conv.chosen.gerek.length) {
                    const now = v.secenekler.find(o => o.ad === conv.chosen.ad && o.uzanti === conv.chosen.uzanti && o.is === conv.chosen.is);
                    conv.chosen = Object.assign({}, now || conv.chosen, {gerek: left});
                    if (!left.length) {
                        conv.start();
                        return;
                    }
                }
            }
            more.look();
        });
    }
    Timer {
        id: more
        property int turns: 0
        interval: 700
        function look() {
            const asked = (conv.over && conv.over.soruluyor) || (conv.lot && conv.lot.soruluyor && conv.mode === "hazir");
            if (asked && turns < 40) {
                turns++;
                restart();
            } else {
                turns = 0;
            }
        }
        onTriggered: {
            if (conv.over) {
                const key = conv.overKey;
                conv.ask(conv.over.dosyalar, v => {
                    if (conv.overKey === key && conv.over && v) {
                        conv.over = v;
                    }
                    look();
                });
            } else if (conv.mode === "hazir") {
                conv.refresh();
            }
        }
    }
    Timer {
        interval: 2500
        repeat: true
        running: conv.mode === "soruyor" && conv.toInstall.length > 0
        onTriggered: conv.refresh()
    }
}
