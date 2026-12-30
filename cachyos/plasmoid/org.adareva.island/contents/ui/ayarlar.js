.pragma library
.import "dil.js" as Dil
var ortak = ["hoverAcar", "acilmaGecikmesi", "sekmeler", "ilkSekme", "yzGizli", "yzSira", "yzSor", "port", "sayacDakika", "ekranSuresiAcik", "ekranSuresiSakla", "sekmeSurumu", "adaSekli", "kartBoyutu", "sekmeSimgesi", "dockYukseklik", "dockGorunum", "dockTepsi", "yanDock", "dockEkranlar", "adaTarih", "adaTarihBicimi", "adaSaatBoyutu", "sozler", "adadaSoz", "muzikCizgisi", "uygulamalar", "uygulamaOnerisi", "kisayollar", "kisayolSurumu"];

var sekmeAdlari = {
    muzik: "Müzik", ara: "Ara ve yapay zekâ", takvim: "Takvim", notlar: "Notlar ve yapılacaklar", ogeler: "Pencere öğeleri",
    dosyalar: "Dosyalar", uygulamalar: "Uygulamalar", gorev: "Görev Yöneticisi", sure: "Ekran süresi", pano: "Pano",
    bildirim: "Bildirimler", denetim: "Hızlı Denetimler", sistem: "Sistem", bakim: "Bakım"
};

function topla(ayar) {
    const out = {};
    for (const k of ortak) {
        const v = ayar[k];
        out[k] = v !== null && typeof v === "object" ? Array.from(v) : v;
    }
    return out;
}

function kisayolIstekleri(liste) {
    return Array.from(liste || []).map(s => {
        const at = String(s).indexOf("=");
        const sekme = String(s).slice(0, at);
        return {sekme: sekme, tus: String(s).slice(at + 1), ad: Dil.t(sekmeAdlari[sekme] || sekme)};
    }).filter(w => w.sekme !== "" && w.tus !== "");
}
