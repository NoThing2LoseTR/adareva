<p align="center"><img src="resimler/afis-tr.jpg" alt="Adareva: ekranın üstünde bir ada, altta görev çubuğu, arkada video duvar kâğıdı ve sensör ekranı olmuş bir telefon" width="100%"></p>

<p align="center"><a href="README.en.md"><img src="resimler/dil-en.svg" alt="Read in English" height="46"></a></p>

<p align="center">
<a href="https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-Setup-0.0.5.zip"><img src="resimler/indir-windows-tr.svg" alt="Windows için indir" height="58"></a>
&nbsp;
<a href="https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-CachyOS-0.0.5.tar.gz"><img src="resimler/indir-cachyos-tr.svg" alt="CachyOS için indir" height="58"></a>
</p>

<p align="center"><a href="kilavuz/Adareva-Kullanim-Kilavuzu.pdf"><img src="resimler/kilavuz-tr.svg" alt="Kullanım kılavuzu (PDF)" height="58"></a></p>

# Adareva

Ekranının üstünde küçük bir ada durur. Saati ve çalan şarkıyı gösterir; fareyle üzerine gelince açılır, içinden müziğin, notların, dosyaların, uygulamaların, hızlı ayarların ve bilgisayarının durumu çıkar. İstersen altta kendi görev çubuğu, pencerelerin arkasında oynayan bir video, yanında da bilgisayarın sensör ekranı olmuş eski bir telefon durur.

Rust ile yazılmış tek ve hafif bir programdır; **Windows 11** ve **CachyOS** (KDE Plasma 6) içindir. Ücretsiz ve açık kaynaklıdır, hesap istemez, hakkında hiçbir yere bir şey göndermez.

<p align="center"><img src="resimler/video-tr.webp" alt="Tanıtım videosundan kesitler" width="100%"></p>

<details>
<summary><b>Tanıtım videosunun tamamını sesli izle</b> (1 dakika 38 saniye)</summary>

https://github.com/user-attachments/assets/b71e5b64-651c-438d-98ee-96322bda0e39

<p align="center">Ses kapalı başlar; oynatıcıdaki hoparlöre basınca açılır. <a href="https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-Tanitim.mp4">Büyük boyunu indir (48 MB)</a></p>

</details>

Çalışmayan bir şey olursa **Ayarlar → Sorun bildir**'den ya da [buradan](https://github.com/NoThing2LoseTR/adareva/issues) yazabilirsin.

<p align="center"><img src="resimler/ada-tr.jpg" alt="Adanın sekmeleri: müzik, yapay zekâ yardımcılarıyla arama, hızlı denetimler, dosyalar, görev yöneticisi ve notlar" width="100%"></p>

<p align="center"><img src="resimler/pencere-tr.jpg" alt="Dört pencere: görev yöneticisi, kurduğun günden beri geçmiş, video düzenleyici ve disk alanı" width="100%"></p>

## İçinde neler var

| | |
| --- | --- |
| **Müzik** | Çalan şarkı ve sesine göre oynayan bir çizgi, yedi ayrı çizimle. Açarsan şarkının sözleri de akar. |
| **Arama ve yapay zekâ** | Uygulama, dosya, ayar ve hesap tek kutuda; ChatGPT, Claude, Gemini ve diğerleri hemen üstünde. Yazdığını onlara da sorarsın: hangisi olacağını satırın kenarından seç. |
| **Dosyalar** | Dosyayı adaya sürükle: neye çevrilebileceğini ve başka ne yapılabileceğini gösterir. 200'e yakın biçim; küçült, birleştir, sayfalara böl, döndür, fotoğraftan konumunu sil. Hepsi kendi bilgisayarında olur, asıl dosya hiç değişmez. Başka yere taşıyacakların için raf ve ekran görüntüsü de burada. |
| **Video düzenleyici** | Videonu adaya bırak: kırp, kes, döndür, sesini kaldır, 4K'dan 720p'ye boyunu seç. YouTube ve e-posta gibi yerler için hazır ayarları var; MKV, WEBM, GIF, MP3 gibi 80 kadar türde kaydeder. Yalnız kestiğin videonun görüntüsü bozulmaz. |
| **Hızlı denetimler** | Ses, her uygulamanın kendi sesi, her ekranın parlaklığı, Wi-Fi ağları, Bluetooth aygıtları, gece ışığı. |
| **Modlar** | Oyun, İş ve Ekonomi: güç, bildirimler ve videolar tek basışta değişir, mod bitince hepsi eski hâline döner. Dizüstü pile geçince Ekonomi'yi sorar. |
| **Notlar, yapılacaklar, takvim** | "Yarın faturayı öde" yazınca kendisi yarına koyar. |
| **Görev yöneticisi** | İşlemci, ekran kartı, bellek, diskler, ağ ve onları kullananlar. **Geçmişi** de var: programı kurduğun günden beri bilgisayarı ne yormuş, diske ne yazılmış; istediğin güne dönüp bakarsın. Windows'ta kendi penceresinde de açılır. |
| **Bakım** | Temizlik, onarım, güncelleme, virüs taraması ve ayarlar; ne yapılacağını sen seçersin, sonunda tek bir rapor çıkar. **Disk alanı** diskini neyin doldurduğunu gösterir: en büyük dosya en üstte, yanında klasörlerin haritası. |
| **Ekran süresi, pano, bildirimler, hava durumu, sayaç, uygulamalar** | Her biri bir sekme; istemediğini kapatır, kalanı istediğin sıraya koyarsın. |
| **Video duvar kâğıtları** | Her ekrana ayrı video; istersen hazır resimler ve her gün yenisi. Oyun ya da büyütülmüş pencere varken ve dizüstü pildeyken kendiliğinden durur. |
| **Görev çubuğu** | Pencerelerin için ayrı bir ada ya da alıştığın görev çubuğu: seçim senin. |
| **Ayarlar** | Aradığını soldaki kutuya kendi sözünle yaz: ayarı bulur, satırını ışıtır, kılavuzun sayfasını da gösterir. |
| **Telefonda sensör ekranı** | Aşağıda. |

**[Kullanım kılavuzu (PDF)](kilavuz/Adareva-Kullanim-Kilavuzu.pdf):** kurmaktan sensör paneline kadar her şey tek belgede, 53 resimli sayfa. Nereye basacağını oklarla gösterir.

CachyOS'ta KDE Plasma 6'nın içinde çalışır: ada, görev çubuğu ve video duvar kâğıdı kendi masaüstünde durur; Adareva'yı kaldırınca eski panellerin geri gelir.

<p align="center"><img src="resimler/kde-tr.jpg" alt="CachyOS'ta Adareva: video duvar kâğıtlı KDE Plasma masaüstünde açılmış ada" width="100%"></p>

## Eski telefondan sensör ekranı

Boşta duran bir Android telefonu bilgisayara tak ya da evdeki Wi-Fi'den bir telefonla, tabletle ya da iPhone'la karekodu okut: sıcaklıkları, yükü, fanları, belleği ve (Windows'ta) kare hızını dört ayrı görünümle, ekranın boyu ne olursa olsun tam sığarak gösterir. Bilgisayar uyuyunca ya da kapanınca telefonun ekranı da kararır.

Bu bölüm sen açana kadar kapalıdır. İlk adımlardan ya da ayarlardan açınca gereken programları (HWiNFO, adb) tek düğmeyle kurar ve ayarlar.

**Telefon yalnız bakabilir.** Ne Wi-Fi'den ne kablodan, ne telefon ne de ağdaki başka bir cihaz bilgisayara bir şey yaptırabilir. Wi-Fi'den bağlanan yeni bir cihaz bilgisayarın ekranındaki karekodu okutur ya da orada yazan kodu girer; bunları görmeyen hiçbir şey göremez. Sayfa Wi-Fi'de şifrelenmeden gider: evindeki ağa girmiş ve özel araç kullanan biri sıcaklıkları okuyabilir; okunacak başka bir şey de yoktur.

<p align="center"><img src="resimler/telefon-tr.jpg" alt="Telefondaki sensör ekranının dört görünümü" width="100%"></p>

Açtığın anda takılı parçaları kendisi bulur (işlemci, ekran kartı, bellek ve hızı, diskler, dönen fanlar) ve ekranı ona göre hazırlar; sende olmayan bir şeyin yeri boş durmaz. Fanlara ve disklere ayarlardan kendi adını verebilirsin.

Windows'ta yük, saat, güç, ekran kartı, bellek ve NVMe disklerin sıcaklığı hemen görünür; işlemcinin sıcaklığı, fanlar, gerilimler ve kare hızı için ücretsiz [HWiNFO](https://www.hwinfo.com) gerekir; ayarlardaki tek düğme onu kurar, içinde panele gereken değerleri kendisi seçer ve Windows'la birlikte açılmasını sağlar. CachyOS'ta hepsi doğrudan Linux'tan okunur.

## Kurulum

**Windows 11** (Windows 10'un 2004 ve sonrasında da çalışır; camı daha sade olur, başka uygulamaların bildirimleri görünmez)

1. [Zip dosyasını indir](https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-Setup-0.0.5.zip), aç ve içindeki `Adareva-Setup`'ı çalıştır.
2. Windows **"Windows kişisel bilgisayarınızı korudu"** diyebilir: program henüz ücretli bir sertifikayla imzalı değil. **Ek bilgi → Yine de çalıştır** ile açılır.
3. Bir kez yönetici izni ister; yalnız başka uygulamaların bildirimlerini adada gösterebilmek içindir. Hayır dersen de gerisi çalışır.

**CachyOS** (KDE Plasma 6 kullanan Arch'ta da çalışması beklenir)

1. [tar.gz dosyasını indir](https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-CachyOS-0.0.5.tar.gz) ve bir klasöre çıkar.
2. O klasörde boş bir yere sağ tıkla, **Burada Uçbirim Aç** de ve `bash kur.sh` yaz. Ne yapacağını söyler, yalnız şifreni sorar. Bugünkü panellerin saklanır; kaldırırsan geri gelir (`bash /usr/local/share/adareva/kaldir.sh`).

İlk açılışta **dört kısa adım** gelir: dil, hangi parçaları istediğin, görünüşü ve tuşlar. Ayarlardan istediğin zaman yeniden açılır.

Bundan sonra Adareva **kendini günceller**: günde bir kez bakar. Windows'ta sen bilgisayarın başında değilken kurar, CachyOS'ta haber verip şifreni sorar. **Yeni bir sürüm bilgisayarında çalışmazsa önceki kendiliğinden geri gelir.** İstersen ayarlardan kapatabilirsin.

## Bilgisayarından ne çıkıyor

Seninle ilgili hiçbir şey; kullanım istatistiği de toplanmaz. Yalnız kullandığın şey için internete çıkar:

- yazdığın şehrin hava durumu ([Open-Meteo](https://open-meteo.com)), açarsan şarkı sözleri ([LRCLIB](https://lrclib.net)),
- yapay zekâya sorduğun ya da internette arattığın yazı: yalnız arama satırındaki o satırı seçince (bilgisayarında bir şey bulunmazsa kendisi seçili gelir), tarayıcında; soru, yapıştırabilesin diye kopyalanır da,
- göz attığın duvar kâğıtları (Bing, Picsum, Wallhaven), bağlantısıyla eklediğin takvimler,
- isteğe bağlı ek paketler: dosya çevirici ([Filee](https://github.com/KnifeLemon/Filee)), FFmpeg ve öbürleri yalnız sen isteyince, bir kez iner (bu sayfadan ya da yapımcısından),
- Bakım'ı çalıştırınca kendi sisteminin güncelleme sunucuları; CachyOS'ta virüs taraması için ClamAV'ın tanımları, AUR denetimi için kurulu AUR paketlerinin adları (aur.archlinux.org) ve Arch'ın ele geçirilen paketler listesi,
- yeni sürüm var mı diye günde bir kez bu sayfa.

Telefon sayfası sen açana kadar kapalıdır. Notların, panon ve ayarların bilgisayarındaki dosyalarda durur.

**Sorun bildirirsen** bu sayfadaki form; sürümün, sistemin ve programın son kayıtları yazılı olarak tarayıcında açılır. Adın, bilgisayarın adı, ağ adresleri ve dosyalarının adları önce çıkarılır; kayıtlara göndermeden bakabilirsin. Oradaki düğmeye sen basınca gönderilir, ondan önce gönderilmez.

## Diller

- **Windows:** Türkçe, İngilizce, Almanca, Fransızca, İspanyolca, Portekizce, Rusça, Basitleştirilmiş ve Geleneksel Çince, Japonca, Korece, Vietnamca, Hintçe, İbranice.
- **CachyOS:** Türkçe ve İngilizce.

Kendiliğinden sisteminin dilini alır, ayarlardan değişir. Telefon ekranı ve Bakım'ın sonunda çıkan rapor Türkçe ya da İngilizcedir.

## Kendin derlemek istersen

- Windows: `windows/scripts/build-gnu.sh` kurulumu Linux'ta derler (Rust, MinGW-w64).
- CachyOS: `cachyos/paketle.sh` paketi yapar (Rust, Python 3).

## Teşekkür ve lisanslar

Adareva [MIT lisanslıdır](LICENSE). Windows sürümü, Rover1218'in [PixelPerch](https://github.com/Rover1218/PixelPerch) programının (MIT) üstüne kuruludur: oradaki ada ve görev çubuğu onun işiyle başladı. Dosyaları KnifeLemon'ın [Filee](https://github.com/KnifeLemon/Filee) programı (MIT) çevirir. Hava durumu: Open-Meteo.com (CC BY 4.0). Yazı tipleri: Inter ve Saira (SIL OFL). Yapay zekâ yardımcılarının simgeleri: Lobe Icons ve Simple Icons; hakları sahiplerinindir. Programın içindeki kütüphaneler [KUTUPHANELER.txt](KUTUPHANELER.txt) dosyasında yazar.
