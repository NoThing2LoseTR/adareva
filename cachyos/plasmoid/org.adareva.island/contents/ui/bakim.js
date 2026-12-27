.pragma library
.import "dil.js" as Dil

function kalan(sn) {
    const m = Math.floor(sn / 60), s = Math.floor(sn % 60);
    const saniye = s === 1 ? Dil.t("1 saniye") : Dil.t("%1 saniye").arg(s);
    if (m === 0) {
        return saniye;
    }
    const dakika = m === 1 ? Dil.t("1 dakika") : Dil.t("%1 dakika").arg(m);
    return s === 0 ? dakika : dakika + " " + saniye;
}

function sure(isler) {
    let az = 0, cok = 0, tarama = false;
    for (const i of isler) {
        if (i.id === "virus-tam") {
            tarama = true;
        } else {
            az += i.sure[0];
            cok += i.sure[1];
        }
    }
    const yuvarla = m => m > 10 ? Math.ceil(m / 5) * 5 : m;
    az = yuvarla(az);
    cok = yuvarla(cok);
    const ilk = cok <= 1 ? Dil.t("1 dakikadan az") : az <= 1 ? Dil.t("en çok %1 dakika").arg(cok) : Dil.t("%1–%2 dakika").arg(az).arg(cok);
    if (!tarama) {
        return ilk;
    }
    return isler.length === 1 ? Dil.t("disklerin doluluğuna göre 20 dakika – 3 saat") : Dil.t("%1, bütün disklerin taranması 20 dakika – 3 saat daha").arg(ilk);
}

function oran(v) {
    const k = v && v.kosu;
    if (!k || !k.adimlar || !k.adimlar.length || !k.adim) {
        return 0;
    }
    if (v.asama !== "calisiyor") {
        return 1;
    }
    return (k.adim - 1 + (k.yuzde || 0) / 100) / k.adimlar.length;
}

function adimYazi(v) {
    const k = v && v.kosu;
    if (!k || !k.isAdi) {
        return Dil.t("Hazırlanıyor");
    }
    return k.yuzde === null || k.yuzde === undefined ? k.isAdi : Dil.t("%1, %%2").arg(k.isAdi).arg(k.yuzde);
}

function duzelir(k) {
    const hepsi = [].concat((k && k.uyarilar) || [], (k && k.oneriler) || [], (k && k.kalanlar) || []);
    return hepsi.filter(x => !!x.cozum);
}

function imzasiz(k) {
    return duzelir(k).some(x => x.cozum === "imza");
}

function suruyor(v) {
    return !!v && (v.asama === "soruyor" || v.asama === "calisiyor" || v.asama === "sayiyor");
}
