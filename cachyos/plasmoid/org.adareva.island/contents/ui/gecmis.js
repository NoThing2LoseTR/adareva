.pragma library
var SAAT = 3600, GUN = 24 * SAAT, SUTUN = 360;
var UZUNLUKLAR = [3 * SAAT, GUN, 7 * GUN, 30 * GUN, 365 * GUN];
var RENK = {islemci: "#3DAEE9", bellek: "#A78BFA", ekran: "#F472B6", disk: "#F5B942", isi: "#FB923C"};
var CPU = 0, CPU_EN = 1, BELLEK = 2, EKRAN = 3, EKRAN_EN = 4, CPU_ISI = 5, EKRAN_ISI = 6, DISK = 7, INEN = 8, GIDEN = 9, YAZILAN = 10, UYG = 11, UYG_MB = 12;
var EN_SICAK = 110;
var TEPELER = [5, 10, 25, 50];

function uzun(a) {
    return a[1] - a[0];
}
function sutun(a, an) {
    return Math.max(0, Math.min(SUTUN - 1, Math.floor((an - a[0]) / Math.max(1, uzun(a)) * SUTUN)));
}
function dilim(a, i) {
    const kenar = i => a[0] + Math.trunc(uzun(a) * i / SUTUN);
    return [kenar(i), kenar(i + 1)];
}
function orta(a) {
    return a[0] + Math.floor(uzun(a) / 2);
}
function icinde(a, an) {
    return an >= a[0] && an < a[1];
}
function sonDolu(sutunlar) {
    for (let i = sutunlar.length - 1; i >= 0; i--) {
        if (sutunlar[i]) {
            return i;
        }
    }
    return -1;
}

function mb(D, n) {
    return n >= 1024 ? D.sayi(n / 1024, 1) + " GB" : Math.round(n) + " MB";
}
function hiz(D, kb) {
    return kb >= 1024 ? D.t("%1 MB/sn").arg(D.sayi(kb / 1024, kb >= 102400 ? 0 : 1)) : D.t("%1 KB/sn").arg(Math.round(kb));
}
function tasinan(D, kb) {
    const TB = 1024 * 1024 * 1024;
    return kb >= TB ? D.sayi(kb / TB, 1) + " TB" : kb > 0 && kb < 1024 ? Math.ceil(kb) + " KB" : mb(D, kb / 1024);
}
function yuzde1(D, n) {
    return D.yuzde(D.sayi(n, 1));
}
function sure(D, sn) {
    const dk = Math.floor((Math.max(0, sn) + 30) / 60);
    if (dk < 1) {
        return "< " + D.t("%1 dk").arg(1);
    }
    if (dk < 60) {
        return D.t("%1 dk").arg(dk);
    }
    const sa = Math.floor(dk / 60), kalan = sa >= 24 ? 0 : dk % 60;
    return D.t("%1 sa").arg(sa) + (kalan ? " " + D.t("%1 dk").arg(kalan) : "");
}

function saat(D, an) {
    return D.tarih(an * 1000, "HH:mm");
}
function kisa(D, an) {
    return D.tarih(an * 1000, D.en ? "MMM d" : "d MMM") + ", " + saat(D, an);
}
function ayniGun(a, b) {
    const x = new Date(a * 1000), y = new Date(b * 1000);
    return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}
function gunu(D, an, yil) {
    return D.tarih(an * 1000, D.en ? (yil ? "MMMM d, yyyy" : "MMMM d") : (yil ? "d MMMM yyyy" : "d MMMM"));
}
function donem(D, a) {
    const yil = new Date(a[0] * 1000).getFullYear() !== new Date(a[1] * 1000).getFullYear();
    if (uzun(a) > GUN) {
        return gunu(D, a[0], yil) + " – " + gunu(D, a[1], yil);
    }
    if (ayniGun(a[0], a[1])) {
        return gunu(D, a[0], false) + ", " + saat(D, a[0]) + " – " + saat(D, a[1]);
    }
    return gunu(D, a[0], yil) + ", " + saat(D, a[0]) + " – " + gunu(D, a[1], yil) + ", " + saat(D, a[1]);
}
function an(D, a) {
    if (uzun(a) < 600) {
        return gunu(D, a[0], false) + ", " + saat(D, a[0]);
    }
    if (uzun(a) >= GUN / 2 && uzun(a) < GUN * 3 / 2) {
        return gunu(D, orta(a), false);
    }
    return donem(D, a);
}
function etiket(D, a, dilimi) {
    if (uzun(a) <= 2 * GUN) {
        return saat(D, dilimi[0]);
    }
    return uzun(a) <= 8 * GUN ? kisa(D, dilimi[0]) : D.tarih(orta(dilimi) * 1000, D.en ? "MMM d" : "d MMM");
}
function isaretler(D, a) {
    const out = [], bas = new Date(a[0] * 1000);
    const ekle = (d, soz) => {
        const an = Math.floor(d.getTime() / 1000);
        if (icinde(a, an)) {
            out.push({an: an, soz: soz});
        }
    };
    const kisaGun = D.en ? "MMM d" : "d MMM";
    if (uzun(a) <= 2 * GUN) {
        const adim = uzun(a) <= 4 * SAAT ? 30 : 180;
        for (let i = 0; i <= 3 * 24 * 60 / adim; i++) {
            const d = new Date(bas.getFullYear(), bas.getMonth(), bas.getDate(), 0, i * adim);
            if (d.getTime() / 1000 >= a[1]) {
                break;
            }
            ekle(d, D.tarih(d.getTime(), d.getHours() === 0 && d.getMinutes() === 0 ? kisaGun : "HH:mm"));
        }
    } else if (uzun(a) <= 60 * GUN) {
        const adim = uzun(a) <= 8 * GUN ? 1 : 5;
        for (let i = 0; i <= 61; i += adim) {
            const d = new Date(bas.getFullYear(), bas.getMonth(), bas.getDate() + i);
            ekle(d, D.tarih(d.getTime(), adim === 1 ? (D.en ? "ddd d" : "d ddd") : kisaGun));
        }
    } else {
        for (let i = 0; i < 1300; i++) {
            const d = new Date(bas.getFullYear(), bas.getMonth() + i, 1);
            if (d.getTime() / 1000 >= a[1]) {
                break;
            }
            ekle(d, D.tarih(d.getTime(), d.getMonth() === 0 && uzun(a) > 400 * GUN ? "yyyy" : "MMM"));
        }
    }
    return out;
}
function neden(D, n) {
    return n === "uyku" ? D.t("Uykuda") : n === "kapali" ? D.t("Kapalı") : D.t("Kayıt yok");
}

function encok(sutunlar, i) {
    let en = null;
    for (const s of sutunlar) {
        if (s && s[i] !== null && s[i] !== undefined && (en === null || s[i] > en)) {
            en = s[i];
        }
    }
    return en;
}
function ayriTutulan(s) {
    return s[YAZILAN] !== null && s[YAZILAN] !== undefined;
}
function ayriMi(sutunlar) {
    let ayri = 0, bir = 0;
    for (const s of sutunlar) {
        if (s && ayriTutulan(s)) {
            ayri += s[DISK] || 0;
        } else if (s) {
            bir += s[DISK] || 0;
        }
    }
    return ayri >= bir;
}
function hepsi(sutunlar) {
    const out = [], ayri = ayriMi(sutunlar) && sutunlar.some(s => s && ayriTutulan(s));
    for (let i = 0; i <= UYG_MB; i++) {
        let top = 0, n = 0;
        for (const s of sutunlar) {
            if (i === DISK && ayri && s && !ayriTutulan(s)) {
                continue;
            }
            if (s && s[i] !== null && s[i] !== undefined) {
                top += s[i];
                n++;
            }
        }
        out.push(n === 0 ? null : i === CPU_ISI || i === EKRAN_ISI ? encok(sutunlar, i) : top / n);
    }
    return sonDolu(sutunlar) < 0 ? null : out;
}
function seritler(D, sutunlar) {
    const tek = sutunlar.some(s => s && s.length > UYG);
    const al = (i, bolen) => sutunlar.map(s => s && s[i] !== null && s[i] !== undefined ? Math.max(0, Math.min(1, s[i] / bolen)) : null);
    const pay = (ad, renk, ort, en, soz, enSoz) => {
        const m = encok(sutunlar, en) || 0;
        const tepe = tek ? TEPELER.find(t => t >= m) || 100 : 100;
        return {ad: ad, renk: renk, orta: al(ort, tepe), tepe: al(en, tepe), de: soz || (s => s[ort] === null ? "" : D.yuzde(Math.round(s[ort]))), en: enSoz || D.yuzde(Math.round(m)), sicak: false, ikinci: null};
    };
    const uygCpu = tek ? s => s[UYG] === undefined || s[UYG] === null ? "" : yuzde1(D, s[UYG] / 10) : null;
    const uygMb = tek ? s => s[UYG_MB] === undefined || s[UYG_MB] === null ? "" : mb(D, s[UYG_MB]) : null;
    const out = [pay(D.t("İşlemci"), RENK.islemci, CPU, CPU_EN, uygCpu, tek ? yuzde1(D, (encok(sutunlar, UYG) || 0) / 10) : "")];
    if (encok(sutunlar, EKRAN_EN) !== null) {
        out.push(pay(D.t("Ekran kartı"), RENK.ekran, EKRAN, EKRAN_EN));
    }
    out.push(pay(D.t("Bellek"), RENK.bellek, BELLEK, BELLEK, uygMb, tek ? mb(D, encok(sutunlar, UYG_MB) || 0) : ""));
    const cpu = encok(sutunlar, CPU_ISI), ekran = encok(sutunlar, EKRAN_ISI);
    if (cpu !== null || ekran !== null) {
        const kendi = al(cpu !== null ? CPU_ISI : EKRAN_ISI, EN_SICAK);
        out.push({
            ad: D.t("Sıcaklık"), renk: RENK.isi, orta: kendi, tepe: kendi,
            de: s => [s[CPU_ISI], s[EKRAN_ISI]].filter(v => v !== null && v !== undefined).map(v => Math.round(v) + " °C").join(" · "),
            en: Math.max(cpu || 0, ekran || 0) + " °C", sicak: true,
            ikinci: cpu !== null && ekran !== null ? {renk: RENK.ekran, orta: al(EKRAN_ISI, EN_SICAK)} : null
        });
    } else {
        const okunan = s => s && s[YAZILAN] !== null && s[YAZILAN] !== undefined ? Math.max(0, s[DISK] - s[YAZILAN]) : null;
        const yazilan = s => s && s[YAZILAN] !== undefined ? s[YAZILAN] : null;
        const enCok = kac => Math.max(0, ...sutunlar.map(s => kac(s) || 0));
        const cizelge = (ad, kac, tepe) => {
            const d = sutunlar.map(s => kac(s) === null ? null : Math.min(1, kac(s) / Math.max(1024, tepe)));
            out.push({ad: ad, renk: RENK.disk, orta: d, tepe: d, de: s => kac(s) === null ? "" : hiz(D, kac(s)), en: hiz(D, enCok(kac)), sicak: false, ikinci: null});
        };
        if (ayriMi(sutunlar) && sutunlar.some(s => yazilan(s) !== null)) {
            const tepe = Math.max(enCok(okunan), enCok(yazilan));
            cizelge(D.t("Diskten okunan"), okunan, tepe);
            cizelge(D.t("Diske yazılan"), yazilan, tepe);
        } else {
            const disk = s => s ? s[DISK] || 0 : null;
            cizelge(D.t("Disk"), disk, enCok(disk));
        }
    }
    return out;
}
function cizgiler(degerler, w, h, y) {
    const out = [], adim = w / Math.max(1, degerler.length);
    let cizgi = null;
    degerler.forEach((v, i) => {
        if (v === null) {
            cizgi = null;
            return;
        }
        const yy = y + h * (1 - v);
        if (!cizgi) {
            cizgi = [{x: i * adim, y: yy}];
            out.push(cizgi);
        }
        cizgi.push({x: (i + 1) * adim, y: yy});
    });
    return out;
}
function dolgular(cizgiler, taban) {
    return cizgiler.map(c => c.concat([{x: c[c.length - 1].x, y: taban}, {x: c[0].x, y: taban}, {x: c[0].x, y: c[0].y}]));
}

function azalan(f) {
    return (a, b) => f(b) - f(a);
}
function ayri(gorulen, o, buAn) {
    if (buAn) {
        return !o || o.uygulamalar.every(a => a.disk === 0 || a.yazilan !== null);
    }
    const top = k => gorulen ? gorulen.alanlar.reduce((t, a) => t + a[k], 0) : 0;
    return top("disk") === 0 || top("ayrisiz") < top("disk");
}
function altYazi(D, gorulen, ikiSutun) {
    if (!ikiSutun) {
        return D.t("Bütün işin payı; bellek ortalama, disk okunan ve yazılanın toplamı");
    }
    const bilinmeyen = gorulen ? gorulen.alanlar.reduce((t, a) => t + a.ayrisiz, 0) : 0;
    return D.t("Bütün işin payı; bellek ortalama") + (bilinmeyen > 0 ? " · " + D.t("okunan mı yazılan mı bilinmeyen: {}").replace("{}", tasinan(D, bilinmeyen)) : "");
}
function diskSozu(D, s) {
    const y = s[YAZILAN];
    return y === null || y === undefined ? hiz(D, s[DISK]) : D.t("{} okunan, {} yazılan").replace("{}", hiz(D, Math.max(0, s[DISK] - y))).replace("{}", hiz(D, y));
}
function satirlar(D, gorulen, o, sira, buAn, ekranVar) {
    const adla = (a, b) => D.karsilastir(a.ad, b.ad);
    if (buAn) {
        if (!o) {
            return [];
        }
        const bellek = Math.max(1, o.bellek || 2 * Math.max(0, ...o.uygulamalar.map(a => a.bellek)));
        const kiyas = {ad: adla, islemci: azalan(a => a.islemci), bellek: azalan(a => a.bellek), ekran: azalan(a => a.ekran || 0), disk: azalan(a => a.disk), okunan: azalan(a => a.yazilan === null ? -1 : a.disk - a.yazilan), yazilan: azalan(a => a.yazilan === null ? -1 : a.yazilan)}[sira];
        const hizla = kb => kb === null ? ["–", 0] : [hiz(D, kb), Math.min(1, kb / 102400)];
        return o.uygulamalar.slice().sort(kiyas).map(a => ({
            ad: a.ad, simge: a.simge, sure: "",
            islemci: [yuzde1(D, a.islemci / 10), a.islemci / 1000],
            bellek: [mb(D, a.bellek), a.bellek / bellek],
            ekran: ekranVar ? [a.ekran === null ? "–" : D.yuzde(a.ekran), (a.ekran || 0) / 100] : ["", 0],
            disk: hizla(a.disk),
            okunan: hizla(a.yazilan === null ? null : Math.max(0, a.disk - a.yazilan)),
            yazilan: hizla(a.yazilan)
        }));
    }
    if (!gorulen) {
        return [];
    }
    const hep = gorulen.alanlar, kiyas = {ad: adla, islemci: azalan(a => a.islemci), bellek: azalan(a => a.bellek), ekran: azalan(a => a.ekran), disk: azalan(a => a.disk), okunan: azalan(a => a.okunan), yazilan: azalan(a => a.yazilan)}[sira];
    const en = k => Math.max(1, ...hep.map(a => a[k]));
    const enBellek = en("bellek"), enDisk = en("disk"), enYon = Math.max(en("okunan"), en("yazilan"));
    const yon = (a, kb) => a.ayrisiz > 0 && a.ayrisiz === a.disk ? ["–", 0] : [tasinan(D, kb), kb / enYon * 0.4];
    const pay = (v, tum) => {
        const p = tum > 0 ? v / tum : 0;
        return [yuzde1(D, p * 100), p];
    };
    return hep.slice().sort(kiyas).map(a => ({
        ad: a.ad, simge: a.simge, sure: sure(D, a.sure),
        islemci: pay(a.islemci, gorulen.hepsi[0]),
        bellek: [mb(D, a.bellek), a.bellek / enBellek * 0.4],
        ekran: ekranVar ? pay(a.ekran, gorulen.hepsi[1]) : ["", 0],
        disk: [tasinan(D, a.disk), a.disk / enDisk * 0.4],
        okunan: yon(a, a.okunan),
        yazilan: yon(a, a.yazilan)
    }));
}
function anlar(D, gorulen, uygulama) {
    if (!gorulen) {
        return [];
    }
    const tur = {"islemci": [D.t("İşlemci"), RENK.islemci], "ekran": [D.t("Ekran kartı"), RENK.ekran], "bellek": [D.t("Bellek"), RENK.bellek], "islemci-isi": [D.t("İşlemci"), RENK.isi], "ekran-isi": [D.t("Ekran kartı"), RENK.isi]};
    const kisaDonem = uzun(gorulen.aralik) <= GUN;
    const ne = a => (kisaDonem ? saat(D, a[0]) : kisa(D, a[0])) + " · " + sure(D, uzun(a));
    const out = gorulen.anlar.filter(m => !uygulama || m.ad === uygulama).map(m => ({
        aralik: m.aralik, ad: tur[m.ne][0], renk: tur[m.ne][1], deger: m.ne.endsWith("isi") ? m.en + " °C" : D.yuzde(m.en), alt: ne(m.aralik) + (m.ad ? " · " + m.ad : "")
    }));
    if (kisaDonem && !uygulama) {
        for (const b of gorulen.bosluklar) {
            if (uzun(b.aralik) >= 300 && !(gorulen.ilk >= b.aralik[1])) {
                out.push({aralik: b.aralik, ad: neden(D, b.neden), renk: "", deger: "", alt: ne(b.aralik)});
            }
        }
    }
    return out.sort((a, b) => b.aralik[0] - a.aralik[0]);
}
