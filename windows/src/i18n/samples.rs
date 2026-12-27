const TURKISH: &[(&str, &str)] = &[
    ("Evening over the hills", "Tepelerde akşam"),
    ("The Paper Lanterns", "Kâğıt Fenerler"),
    ("And the lights come on below", "Aşağıda ışıklar yanar"),
    ("One by one by one", "Bir bir, usulca"),
    ("Holiday plan.docx", "Tatil planı.docx"),
    ("Budget.xlsx", "Bütçe.xlsx"),
    ("Photos", "Fotoğraflar"),
    ("Evening.mp3", "Akşam.mp3"),
    ("Notes.txt", "Notlar.txt"),
    ("Invoice.pdf", "Fatura.pdf"),
    ("Holiday photo.jpg", "Tatil.jpg"),
    ("Report 2026.docx", "Rapor.docx"),
    ("Song.mp3", "Şarkı.mp3"),
    ("Sunset.png", "Gün batımı.png"),
    ("Trip plan.pdf", "Gezi planı.pdf"),
    ("Project", "Proje"),
    ("Browser", "Tarayıcı"),
    ("Photo editor", "Fotoğraf düzenleyici"),
    ("Music", "Müzik"),
    ("Mail", "Posta"),
    ("Notes", "Notlar"),
    ("App", "Uygulama"),
    ("Home", "Ev"),
    ("Headphones", "Kulaklıklar"),
    ("Pay rent", "Kirayı öde"),
    ("Call the dentist", "Dişçiyi ara"),
    ("Buy a birthday present for Mira", "Defne'ye doğum günü hediyesi al"),
    ("Water the plants", "Çiçekleri sula"),
    ("Send the report", "Raporu gönder"),
    ("Call Mum", "Annemi ara"),
    ("Dentist", "Dişçi"),
    ("Hand in the report", "Raporu teslim et"),
    ("Film night", "Film gecesi"),
    ("Calendar", "Takvim"),
    ("Your tickets for Saturday", "Cumartesi biletleriniz"),
    ("Two seats, row F. Doors open at 19:30.", "İki koltuk, F sırası. Kapılar 19.30'da açılıyor."),
    ("Book club", "Kitap kulübü"),
    ("Shall we take the one about the lighthouse next?", "Sıradaki, deniz feneri olan mı olsun?"),
    ("Tomorrow at 10:15", "Yarın 10.15"),
    ("Code editor", "Kod düzenleyici"),
    ("Chat", "Sohbet"),
    ("Space Racer: Anniversary Edition Remastered", "Uzay Yarışçısı"),
    ("Notepad", "Not Defteri"),
    ("Bread, olive oil, tomatoes and two lemons for Friday", "Cuma için ekmek, zeytinyağı, domates ve iki limon"),
    ("The train leaves at 9:42 from platform 3", "Tren 9.42'de 3. perondan kalkıyor"),
    ("Lisbon", "İzmir"),
    ("Lake.mp4", "Göl.mp4"),
    ("Calculator", "Hesap Makinesi"),
    ("Settings", "Ayarlar"),
    ("Start Vesktop", "Vesktop Başlat"),
    ("D:\\Holiday\\Beach.png", "D:\\Tatil\\Kaş sahili.png"),
    ("D:\\Holiday\\Beach.webp", "D:\\Tatil\\Kaş sahili.webp"),
    ("Shopping", "Alışveriş"),
    ("Books to read", "Okunacak kitaplar"),
    ("Wi-Fi at the café is slow before noon", "Kahve: 15 gram, 250 ml su, 3 dakika"),
    (
        "Trip to the hills\n\nTickets: coach B, seats 14 and 15\nTake: torch, rain jacket, charger\n\nAsk Mira about the guest house",
        "Yayla gezisi\n\nBiletler: 2. vagon, 14 ve 15 numara\nAl: fener, yağmurluk, şarj aleti\n\nPansiyonu Defne'ye sor",
    ),
];

pub fn in_english(tr: &'static str, en: &'static str) -> &'static str {
    if std::env::var("NP_LANG").is_ok_and(|l| l == "en") { en } else { tr }
}

pub fn made_up(en: &'static str) -> &'static str {
    if super::current() != super::Lang::Tr {
        return en;
    }
    TURKISH.iter().find(|(e, _)| *e == en).map_or(en, |(_, t)| t)
}
