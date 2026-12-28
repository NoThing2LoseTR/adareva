.pragma library
function anahtar(d) {
    return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
}
function gun(k) {
    const p = String(k).split("-").map(Number);
    return new Date(p[0], p[1] - 1, p[2], 12);
}
function ekle(d, n) {
    return new Date(d.getFullYear(), d.getMonth(), d.getDate() + n, 12);
}

function gunler(kip, kaydir, bugun) {
    let bas, son;
    if (kip === "yil") {
        bas = new Date(bugun.getFullYear() + kaydir, 0, 1, 12);
        son = new Date(bugun.getFullYear() + kaydir, 11, 31, 12);
    } else if (kip === "ay") {
        bas = new Date(bugun.getFullYear(), bugun.getMonth() + kaydir, 1, 12);
        son = new Date(bugun.getFullYear(), bugun.getMonth() + kaydir + 1, 0, 12);
    } else {
        son = ekle(bugun, 7 * kaydir);
        bas = ekle(son, -6);
    }
    const out = [];
    for (let d = bas; d <= son; d = ekle(d, 1)) {
        out.push(anahtar(d));
    }
    return out;
}

function toplam(kayit, gunler) {
    let s = 0;
    for (const g of gunler) {
        const apps = kayit[g] || {};
        for (const a in apps) {
            s += apps[a][0];
        }
    }
    return s;
}

function uygulamalar(kayit, gunler) {
    const all = {};
    for (const g of gunler) {
        const apps = kayit[g] || {};
        for (const a in apps) {
            const row = all[a] || (all[a] = [0, 0]);
            row[0] += apps[a][0];
            row[1] += apps[a][1];
        }
    }
    return Object.keys(all).map(a => ({ad: a, on: all[a][0], arka: all[a][1]})).sort((a, b) => b.on - a.on || b.arka - a.arka);
}

function ilkGun(kayit) {
    return Object.keys(kayit).sort()[0] || "";
}

function fark(kayit, kip, kaydir, bugun) {
    const son = anahtar(bugun);
    const bu = gunler(kip, kaydir, bugun).filter(g => g <= son);
    let once = gunler(kip, kaydir - 1, bugun);
    if (kaydir === 0 && kip !== "hafta") {
        once = once.slice(0, bu.length);
    }
    const ilk = ilkGun(kayit);
    if (!bu.length || !once.length || !ilk || ilk > once[0]) {
        return null;
    }
    const a = toplam(kayit, bu) / bu.length, b = toplam(kayit, once) / once.length;
    return b > 0 ? Math.round((a - b) * 100 / b) : null;
}

function ayir(kayit, kac) {
    const keys = Object.keys(kayit).sort();
    const cut = Math.max(0, keys.length - kac);
    const out = {yeni: {}, eski: {}};
    keys.forEach((k, i) => (i < cut ? out.eski : out.yeni)[k] = kayit[k]);
    return out;
}

function buda(kayit, gunSayisi, bugun) {
    const ilk = anahtar(ekle(bugun, 1 - gunSayisi)), son = anahtar(bugun);
    const out = {};
    for (const k of Object.keys(kayit).sort()) {
        if (k < ilk || k > son) {
            continue;
        }
        const day = {};
        for (const a in kayit[k]) {
            if (kayit[k][a][0] + kayit[k][a][1] >= 60) {
                day[a] = kayit[k][a];
            }
        }
        out[k] = day;
    }
    return out;
}
