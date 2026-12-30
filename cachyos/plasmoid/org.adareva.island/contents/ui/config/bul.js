.pragma library
.import "kilavuz-dizin.js" as Dizin

var AD = 1;
var SOZ = 0.95;
var SAYFA = 0.6;
var ALT = 0.5;
var EN_COK = 8;
var EN_COK_KILAVUZ = 4;
var YAKIN = 0.55;

var BOS = ("nasil nedir neden niye nerede nereden nerde nereye hangi bir bu su ve ile icin mi mu da de ki ne ben benim bana beni bunu istiyorum olsun olur oluyor "
    + "yapilir yapabilirim yaparim yapilabilir var yok gibi daha cok ama ya veya "
    + "how to do does did the an is are can my me of in on at it its and or what where when why with for be want make this that from you your there").split(" ");

function ayarlar(Dil) {
    return [
        {sayfa: "ConfigAda", soz: "ada kart island"},
        {sayfa: "ConfigAda", yer: [Dil.t("Dil:")], soz: "dili değiştir ingilizce türkçe yap change language english turkish"},
        {sayfa: "ConfigAda", yer: [Dil.t("Ada şekli:")], alt: Dil.t("Üst kenara yapışık damla") + ", " + Dil.t("Yüzen hap"), soz: "çentik görünüm notch floating look"},
        {sayfa: "ConfigAda", yer: [Dil.t("Saatin yanında:")], soz: "tarih gün göster date day"},
        {sayfa: "ConfigAda", yer: [Dil.t("Saatin boyu:")], soz: "saati büyüt küçült büyük yazı clock bigger smaller larger text"},
        {sayfa: "ConfigAda", yer: [Dil.t("Kart boyutu:")], soz: "adayı büyüt küçült büyüklük bigger smaller island size"},
        {sayfa: "ConfigAda", yer: [Dil.t("Sekme düğmeleri:")], soz: "simgeleri büyüt küçült tab icons bigger smaller"},
        {sayfa: "ConfigAda", yer: [Dil.t("Açılma:")], alt: Dil.t("Fare adanın üstüne gelince kart açılsın"), soz: "ada kendiliğinden yanlışlıkla açılıyor tıklayınca island opens by itself mistake click"},
        {sayfa: "ConfigAda", yer: [Dil.t("Bekleme:")], soz: "ada çok çabuk hızlı açılıyor gecikme island opens too quickly delay"},
        {sayfa: "ConfigAda", yer: [Dil.t("İlk sekme:")], soz: "açılınca hangi sekme first default tab"},
        {sayfa: "ConfigAda", yer: [Dil.t("Ekran süresi:")], alt: Dil.t("Hangi uygulamanın ne kadar açık kaldığı sayılsın"), soz: "screen time how long an app was used"},
        {sayfa: "ConfigAda", yer: [Dil.t("Ne kadar saklansın:")], soz: "ekran süresi geçmişi keep screen time history"},
        {sayfa: "ConfigAda", yer: [Dil.t("Bilgisayarı neyin yorduğunu sakla:")], alt: Dil.t("Görev Yöneticisi'nin Geçmiş penceresi için; bu bilgisayardan çıkmaz. Kapalı: yenisi kaydedilmez, eskisi silinmez."), soz: "görev yöneticisi geçmişi kasıyor yavaşlatan ne harcamış task manager history what slowed the pc down"},
        {sayfa: "ConfigAda", yer: [Dil.t("Pilde Ekonomi modu:")], alt: Dil.t("Dizüstü fişten çıkınca sorulsun"), pil: true, soz: "güç tasarrufu pil oyun modu iş modu laptop power saving battery saver game mode work mode"},
        {sayfa: "ConfigAda", yer: [Dil.t("Müzik sekmesinde:")], ad: Dil.t("Şarkı sözleri"), alt: Dil.t("Çalan şarkının sözleri aksın"), soz: "müzik karaoke music lyrics song words"},
        {sayfa: "ConfigAda", yer: [Dil.t("Adada:")], ad: Dil.t("Şarkı sözleri") + ", " + etiket(Dil.t("Adada:")), alt: Dil.t("Şarkının adı yerine o an söylenen satır"), soz: "karaoke lyrics on the island"},
        {sayfa: "ConfigAda", yer: [Dil.t("Şarkının altındaki çizgi")], soz: "ekolayzer ses dalgası müzik çubukları equalizer sound wave visualizer music bars"},
        {sayfa: "ConfigAda", yer: [Dil.t("Gösterilenler ve sırası:")], ad: Dil.t("Sekmeler"), alt: etiket(Dil.t("Gösterilenler ve sırası:")), soz: "sekme gizle kapat ekle kaldır sırala hide add remove tab order"},
        {sayfa: "ConfigUygulama", soz: "uygulama ekle kaldır program kısayolu add remove app launcher"},
        {sayfa: "ConfigUygulama", yer: [Dil.t("Uygulama ekle")], soz: "program oyun betik appimage add app game script"},
        {sayfa: "ConfigKisayol", soz: "klavye kısayolu tuş ata arama tuşu ekran görüntüsü tuşu adayı aç shortcut hotkey keyboard search key screenshot key open island"},
        {sayfa: "ConfigDock", soz: "dock panel taskbar"},
        {sayfa: "ConfigDock", yer: [Dil.t("Görünürlük:"), Dil.t("Ana ekranda:")], ad: etiket(Dil.t("Görünürlük:")), alt: Dil.t("Hep görünsün") + ", " + Dil.t("Bir pencere gelince çekilsin") + ", " + Dil.t("Kendiliğinden gizlensin (fare alta inince gelir)"),
            soz: "görev çubuğu gizleme otomatik gizle kayboluyor hep görünsün gizlemeyi kapat sürekli açık kalsın auto-hide hide taskbar hiding disappears keep in sight always show"},
        {sayfa: "ConfigDock", yer: [Dil.t("Yan ekranda:"), Dil.t("Öbür ekranlarda:")], cokEkran: true, soz: "ikinci monitör öteki ekranda görev çubuğu second monitor other screen taskbar"},
        {sayfa: "ConfigDock", yer: [Dil.t("Yükseklik:")], alt: Dil.t("Simgeler yükseklikle birlikte küçülür ya da büyür. Eski görev çubuğu 56 pikseldi."), soz: "görev çubuğunu küçült büyüt boyut simge boyutu taskbar smaller larger size icon size height"},
        {sayfa: "ConfigDock", yer: [Dil.t("Sistem tepsisi:")], alt: Dil.t("Ana görev çubuğunun sağında dursun"), soz: "saatin yanındaki simgeler gizli simgeler bildirim alanı system tray hidden icons by the clock notification area"},
        {sayfa: "ConfigDuvar", soz: "arka plan masaüstü resmi background desktop picture"},
        {sayfa: "ConfigDuvar", yer: [Dil.t("Ekranlar:")], alt: Dil.t("Video seç…") + " " + Dil.t("Resim seç…"), soz: "canlı duvar kağıdı hareketli arka plan videoyu değiştir live wallpaper moving animated background change video picture"},
        {sayfa: "ConfigDuvar", yer: [Dil.t("Hazır kopyalar:")], alt: Dil.t("Kullanılmayan kopyaları temizle"), soz: "yer aç video kopyalarını sil free space delete copies"},
        {sayfa: "ConfigDuvar", yer: [Dil.t("Pil:")], alt: Dil.t("Şarj aleti takılı değilken videolar dursun"), pil: true, soz: "pil ömrü dizüstü battery life laptop"},
        {sayfa: "ConfigDuvar", yer: [Dil.t("Bütün ekranlar:")], alt: Dil.t("Hepsine aynı video…"), cokEkran: true, soz: "same video on every screen"},
        {sayfa: "ConfigTelefon", soz: "telefonda sıcaklık sensör ekranı tablet sensor screen temperatures on the phone"},
        {sayfa: "ConfigTelefon", yer: ["USB:"], ad: "USB", soz: "kablo telefon bağla cable connect phone"},
        {sayfa: "ConfigTelefon", yer: ["Wi-Fi:"], ad: "Wi-Fi", soz: "kablosuz telefon bağla karekod adres wireless connect phone qr code address"},
        {sayfa: "ConfigTelefon", yer: [Dil.t("Wi-Fi'deki cihazlar")], soz: "telefonu çıkar izinli cihaz remove a phone allowed devices"},
        {sayfa: "ConfigTelefon", yer: [Dil.t("Port:")], soz: "bağlantı noktası port number"},
        {sayfa: "ConfigTelefon", yer: [Dil.t("Bu bilgisayar")], alt: [Dil.t("İşlemci"), Dil.t("Ekran kartı"), Dil.t("Bellek")].join(", "), soz: "bulunan parçalar parts that were found"},
        {sayfa: "ConfigTelefon", yer: [Dil.t("Adlar ve sıra")], soz: "fan disk adı değiştir sırala rename fans disks order names"},
        {sayfa: "ConfigTelefon", yer: [Dil.t("Sınırlar")], soz: "çubuk sarı kırmızı ışık en çok limits red yellow light maximum"},
        {sayfa: "ConfigTelefon", yer: [Dil.t("Güç kaynağı:")], soz: "watt psu power supply"},
        {sayfa: "ConfigTelefon", yer: [Dil.t("Isı uyarısı:")], soz: "sıcaklık ısınma aşırı ısınıyor bildirim temperature overheating hot heat warning"},
        {sayfa: "ConfigYapayZeka", soz: "asistan yardımcı ai assistant"},
        {sayfa: "ConfigYapayZeka", yer: [Dil.t("Gösterilen yardımcılar")], soz: "asistan chatgpt claude gemini copilot perplexity grok deepseek hide show assistants"},
        {sayfa: "ConfigYapayZeka", yer: [Dil.t("Yeni:")], ad: Dil.t("Kendi ekledikleriniz"), soz: "yapay zekâ ekle site adresi add your own ai website"},
        {sayfa: "ConfigPaketler", soz: "isteğe bağlı eklenti dosya çevirme dönüştürme converter optional downloads change the format"},
        {sayfa: "ConfigPaketler", ad: "Filee", soz: "dosya çevirici dosya dönüştürme biçim değiştirme file converter convert files change the format"},
        {sayfa: "ConfigPaketler", ad: "FFmpeg", soz: "video düzenleyici video açılmıyor codec video editor videos won't open"},
        {sayfa: "ConfigPaketler", ad: "LibreOffice", soz: "doc dosyası açma odt ofis belgesi open a doc file office documents"},
        {sayfa: "ConfigPaketler", ad: "Pandoc", soz: "latex word'den powerpoint powerpoint from word"},
        {sayfa: "ConfigPaketler", ad: "calibre", soz: "kindle e-kitap mobi azw3 e-book"},
        {sayfa: "ConfigPaketler", ad: "Tesseract", soz: "ocr taranmış pdf resimdeki yazı dvd altyazısı scanned pdf text in a picture dvd subtitles"},
        {sayfa: "ConfigPaketler", ad: "Ghostscript", soz: "eps postscript baskı dosyası print file"},
        {sayfa: "ConfigKilavuz", soz: "yardım rehber nasıl kullanılır pdf help manual how to use"},
        {sayfa: "ConfigKilavuz", yer: [Dil.t("İlk adımlar")], alt: Dil.t("Dil, parçalar, görünüş ve tuşlar; sırayla yeniden."), soz: "ilk kurulum baştan first steps setup again"},
        {sayfa: "ConfigHakkinda", soz: "hakkında bilgi about"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Yedek:")], soz: "yedek al geri yükle dışa aktar içe aktar taşı format backup restore export import move"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Kurulu sürüm:")], ad: Dil.t("Güncelleme"), soz: "yeni sürüm güncelle yenilikler update new version what is new"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Güncelleme notları")], soz: "yenilikler ne değişti sürümler neler eklendi what's new what changed update notes versions"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Sorun bildir")], soz: "hata arıza çöküyor kayıtlar bug error crash report a problem records"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Kullandığı:")], soz: "ram bellek kullanımı işlemci yavaş memory use processor slow"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Adareva servisi:")], soz: "çalışıyor mu durum service running status"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Veriler:")], soz: "dosyalar klasör nerede data folder files"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Kaldırmak için:")], soz: "sil programı kaldır uninstall remove"},
        {sayfa: "ConfigHakkinda", yer: [Dil.t("Yalnız düzeni geri almak için:")], soz: "eski görev çubuğunu geri getir kde düzeni old taskbar back layout"}
    ];
}

function duz(s) {
    return String(s).toLowerCase().replace(/ı/g, "i").normalize("NFD").replace(/[\u0300-\u036f]/g, "");
}
var AYRAC = /[^a-z0-9\u00df-\uffff]+|[\u2000-\u206f\u3000-\u303f]+/;
function parca(s) {
    return s.split(AYRAC).filter(w => w !== "");
}
function sozcukler(s) {
    const metin = duz(s);
    let hepsi = parca(metin);
    for (const w of metin.split(/\s+/)) {
        if (w.indexOf("-") > 0) {
            hepsi = hepsi.concat(parca(w.replace(/-/g, "")));
        }
    }
    return hepsi;
}
var YUMUSAK = {k: "g", t: "d", p: "b"};
function surcme(a, b) {
    let i = 0;
    while (i < a.length && i < b.length && a[i] === b[i]) {
        i++;
    }
    const x = a.slice(i), y = b.slice(i);
    if (x.length === y.length) {
        return x === "" || x.slice(1) === y.slice(1) || (x.length > 1 && x[0] === y[1] && x[1] === y[0] && x.slice(2) === y.slice(2));
    }
    return x.length === y.length + 1 ? x.slice(1) === y : x.length + 1 === y.length ? x === y.slice(1) : false;
}
function benzer(q, w) {
    if (q === w) {
        return 1;
    }
    if (w.startsWith(q)) {
        return q.length > 2 ? 0.9 : 0.6;
    }
    let ortak = 0;
    while (ortak < q.length && ortak < w.length && q[ortak] === w[ortak]) {
        ortak++;
    }
    if (w.length >= 3 && q.length > w.length && q.length - w.length <= 6
            && (ortak === w.length || (ortak === w.length - 1 && q[ortak] === (YUMUSAK[w[ortak]] || w[ortak])))) {
        return 0.8;
    }
    if (ortak >= 4 && ortak * 2 >= q.length) {
        return 0.65;
    }
    if (q.length >= 5 && (surcme(q, w.slice(0, q.length)) || surcme(q, w))) {
        return 0.5;
    }
    return q.length >= 4 && w.includes(q) ? 0.4 : 0;
}

function puan(yerler, q) {
    let en = 0, kac = 0, adinda = 0;
    yerler.forEach((y, i) => {
        for (const w of y[1]) {
            const s = benzer(q, w);
            en = Math.max(en, y[0] * s);
            if (s >= 0.8) {
                kac++;
                adinda += i === 0 ? 1 : 0;
            }
        }
    });
    return en === 0 ? 0 : en + 0.01 * Math.min(kac, 10) + 0.1 * adinda / Math.max(1, yerler[0][1].length);
}
function enIyiler(seyler, yazilan, kac) {
    let sorulan = sozcukler(yazilan).filter((w, i, a) => a.indexOf(w) === i);
    const dolu = sorulan.filter(w => !BOS.includes(w));
    if (dolu.length) {
        sorulan = dolu;
    }
    if (sorulan.every(w => w.length < 2)) {
        return [];
    }
    const toplam = seyler.map(() => 0);
    for (const q of sorulan) {
        const her = seyler.map(s => puan(s.yerler, q));
        const en = Math.max.apply(null, her.concat([0]));
        if (en === 0) {
            continue;
        }
        const agir = Math.max(0.1, Math.log((seyler.length + 1) / her.filter(p => p >= 0.7 * en).length));
        her.forEach((p, i) => toplam[i] += agir * p);
    }
    const tepe = Math.max.apply(null, toplam.concat([0]));
    return tepe === 0 ? [] : seyler.map((s, i) => [i, toplam[i]]).filter(x => x[1] >= tepe * YAKIN)
        .sort((a, b) => b[1] - a[1] || a[0] - b[0]).slice(0, kac).map(x => seyler[x[0]]);
}

function etiket(s) {
    return String(s).replace(/:$/, "");
}
function ayarBul(Dil, sayfalar, yazilan, bilgi) {
    const seyler = ayarlar(Dil).filter(a => (!a.cokEkran || bilgi.cokEkran) && (!a.pil || bilgi.pil)).map(a => {
        const s = sayfalar.find(x => x.dosya === a.sayfa);
        const ad = a.yer ? a.ad || etiket(a.yer[0]) : s.ad;
        return {tur: "ayar", sayfa: a.sayfa, yer: a.yer || [], simge: s.simge, ad: ad, alt: a.yer ? s.ad + (a.alt ? "  ·  " + a.alt : "") : "",
            yerler: [[AD, sozcukler(ad)], [SOZ, sozcukler(a.soz || "")], [SAYFA, sozcukler(a.yer ? s.ad : "")], [ALT, sozcukler(a.alt || "")]]};
    });
    return enIyiler(seyler, yazilan, EN_COK);
}
var kilavuz = {};
function kilavuzBul(Dil, yazilan) {
    const dil = Dil.en ? "en" : "tr";
    if (!kilavuz[dil]) {
        kilavuz[dil] = Dizin.SAYFALAR[dil].filter(s => !/Windows|HWiNFO/.test(s[1])).map(s => ({tur: "kilavuz", no: s[0], ad: s[1], simge: "help-contents",
            yerler: [[AD, sozcukler(s[1])], [ALT, sozcukler(s[2])]]}));
    }
    return enIyiler(kilavuz[dil], yazilan, EN_COK_KILAVUZ);
}
