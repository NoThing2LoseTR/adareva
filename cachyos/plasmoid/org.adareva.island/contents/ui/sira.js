.pragma library

function sirala(liste, sira, ad) {
    const yer = x => {
        const i = sira.indexOf(ad(x));
        return i < 0 ? sira.length : i;
    };
    return liste.map((x, i) => [x, i]).sort((a, b) => yer(a[0]) - yer(b[0]) || a[1] - b[1]).map(x => x[0]);
}

function tasi(liste, nereden, nereye) {
    const l = liste.slice();
    if (nereden < 0 || nereden >= l.length) {
        return l;
    }
    const x = l.splice(nereden, 1)[0];
    l.splice(Math.max(0, Math.min(nereye, l.length)), 0, x);
    return l;
}

function yer(x, y, g, h, en, n) {
    if (n <= 0 || g <= 0 || h <= 0) {
        return 0;
    }
    const satir = Math.max(0, Math.min(Math.floor(y / h), Math.ceil(n / en) - 1));
    const sutun = Math.max(0, Math.min(Math.floor(x / g), en - 1));
    return Math.min(satir * en + sutun, n - 1);
}
