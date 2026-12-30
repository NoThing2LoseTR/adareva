.pragma library
function bastan() {
    return {film: "", tutulan: [], altta: null};
}

function bos(d) {
    return d.tutulan.length === 0 && d.film !== "calar" && d.film !== "bekler";
}

function birak(d) {
    const hepsi = d.tutulan;
    d.tutulan = [];
    return hepsi.map(t => [t.no, true]);
}

function duy(d, ne, calanlar) {
    if (ne === "calar") {
        d.film = "calar";
        const yeni = calanlar.filter(c => d.tutulan.every(t => t.no !== c || t.sustu));
        d.tutulan = d.tutulan.filter(t => !yeni.includes(t.no)).concat(yeni.map(no => ({no: no, sustu: false})));
        return yeni.map(no => [no, false]);
    }
    d.film = ne === "sessiz" ? ne : "";
    return ne === "durdu" ? [] : birak(d);
}

function bekle(d, isler) {
    if (d.film === "calar") {
        d.film = "bekler";
        isler.push(["film", false]);
    }
}

function bak(d, altta, calanlar) {
    const isler = [];
    for (const t of d.tutulan) {
        t.sustu = t.sustu || !calanlar.includes(t.no);
    }
    const baslayan = calanlar.filter(c => d.tutulan.every(t => t.no !== c || t.sustu));
    d.tutulan = d.tutulan.filter(t => !baslayan.includes(t.no));
    if (baslayan.length) {
        bekle(d, isler);
    }
    if (altta !== d.altta) {
        if (altta === "film" && d.film === "bekler") {
            d.film = "";
            isler.push(["film", true]);
        } else if (d.tutulan.some(t => t.no === altta)) {
            bekle(d, isler);
            d.tutulan = d.tutulan.filter(t => t.no !== altta);
            isler.push([altta, true]);
        }
        d.altta = altta;
    }
    return isler;
}

function adi(s) {
    return String(s || "").toLowerCase().replace(/\.desktop$/, "");
}

function onun(pencere, oynatici) {
    if (pencere.pid > 1 && oynatici.pids.includes(pencere.pid)) {
        return true;
    }
    const gecer = (uzun, kisa) => kisa.length > 2 && uzun.split(".").includes(kisa);
    const onunkiler = oynatici.adlar.map(adi).filter(a => a !== "");
    return pencere.adlar.map(adi).some(p => p !== "" && onunkiler.some(o => p === o || gecer(p, o) || gecer(o, p)));
}
