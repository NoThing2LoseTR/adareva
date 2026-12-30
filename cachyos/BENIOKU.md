# Adareva · CachyOS (KDE Plasma 6)

*In English: [README.md](README.md)*

Adareva'nın CachyOS (KDE Plasma 6) sürümü. Türkçe ve İngilizce çalışır; dili sisteminizden alır, Adareva Ayarları → Ada ve sekmeler sayfasından değişir. Bu paket şunları kurar:

- **Telefon sensör paneli:** Dört görünümü var: Kadranlar, Büyük kutular, Odak, Klasik. Bilgisayarda takılı parçaları kendisi bulur ve paneli ona göre hazırlar; değerler Linux'un kendi sensörlerinden okunur. Telefon USB'ye takılınca panel kendiliğinden açılır. Wi-Fi'den de açılabilir: yeni bir cihaz bilgisayardaki karekodu okutur ya da orada yazan kodu bir kez girer. Panel yalnız gösterir; telefondan bilgisayara hiçbir komut gidemez. Bilgisayar kapanınca, uyuyunca ya da gücü kesilince telefonun ekranı da kapanır.
- **Adareva (üstte):** Ekranın üst kenarına yapışık siyah bir damla (ayarlardan yüzen hap da seçilebilir). Saati ve tarihi, çalan şarkıyı, sayacı ve okunmamış bildirim sayısını gösterir. Üzerine gelince altında bir kart açılır: koyu, köşeleri yuvarlak ve adaya bitişik (adanın altı kartın üst kenarına kıvrılarak bağlanır, ikisi tek parça). Kartın boyu açık sekmenin içeriği kadardır (altta boş yer kalmaz), genişliği üstteki sekme satırı kadar. Her sekmenin simgesi ayrı renktedir. Karta ya da adaya tıklarsanız açık kalır, orta tık müziği durdurur ya da sürdürür. Ada yer ayırmaz: büyütülmüş pencereler ekranın en üstüne kadar çıkar, adanın altından geçer. Karttaki sekmeler:
  - **Müzik:** çalan şarkı. Altındaki çizgi müziğin sesine göre oynar; sürükleyince şarkı ileri ya da geri gider. Yedi çizimi var (Ses dalgası, Kıvrımlı çizgi, Ekolayzır, Işık şeridi, Nabız, Zıplayan noktalar, Düz çizgi): çizginin yanındaki küçük düğme sıradakine geçer, ayarlarda hepsi oynarken görünür. Birden çok oynatıcı açıksa (ör. Spotify ve tarayıcı) altındaki düğmelerle hangisinin gösterileceği seçilir. Ayarlardan açılırsa şarkının sözleri de akar
  - **Takvim, Sistem** (sensörler)
  - **Bildirimler:** üzerine gelince çıkan × ile tek tek, "Temizle" ile hepsi silinir; bildirime tıklayınca dosyası (ör. ekran görüntüsü) ya da uygulaması açılır
  - **Ara ve yapay zekâ:** üstte ChatGPT, Claude, Gemini ve diğer yardımcılar tek tıkla (kendi sitelerinizi de ekleyebilirsiniz; kutucukları sürükleyerek istediğiniz sıraya koyarsınız); altında arama: uygulama, dosya, ayar ve hesap makinesi (KDE'nin araması)
  - **Notlar ve yapılacaklar:** solda yapılacaklar (ör. "yarın faturayı öde" ya da "cuma hediye al" yazınca günü anlar), sağda notlar
  - **Pencere öğeleri:** hava durumu, diskler, sayaç
  - **Dosyalar:** üç bölüm bir arada. *Ekran görüntüsü:* bölge ya da ekran; son görüntüler küçük resimlerle. *Dönüştür:* dosyayı adanın üstüne sürükleyince neye çevrilebildiği görünür (aşağıda "Dosya dönüştürme"). *Dosya rafı:* dosyaları adaya sürükleyip "Rafta tut"a bırakın, sonra istediğiniz yere sürükleyin
  - **Uygulamalar:** sık kullandığınız uygulamalar geniş kutucuklar olarak; tıklayınca açılır. "Ekle" ile kurulu uygulamalardan aranıp eklenir, kutucuğun üzerine gelince çıkan × ile kaldırılır; kutucukları sürükleyerek istediğiniz sıraya koyarsınız. Dört satırdan fazlası tekerlekle kayar. Listede olmayan bir şey de eklenebilir: "Dosya seç…" ile bir betik (.sh), AppImage ya da başka bir dosya; adı kurulu bir uygulamanınkiyse o kutucuk artık bu dosyayla açar. İlk açılışta hesap makinesi ve (kuruluysa) KDE Connect durur
  - **Görev Yöneticisi:** solda işlemci, bellek, ekran kartı ve ağ; sağda uygulamalar. "Görev Yöneticisi" düğmesi bilgisayarın asıl görev yöneticisini (Sistem İzleyicisi) açar, "Geçmiş" bilgisayarı bugüne dek neyin yorduğunu gösterir (aşağıda "Geçmiş")
  - **Duvar kağıtları:** ekranların videoları, konularına göre hazır resimler (Bing, Picsum, Wallhaven) ve bilgisayardan seçtiğiniz resim; "Günlük" açıkken her gün yeni bir resim. Sağ üstteki küçük "Oynat" düğmesi videoların hepsini durdurur ya da sürdürür
  - **Ekran süresi, Pano** (kopyalananlar)
  - **Bakım:** bilgisayarın bakımı, her birinin en son ne zaman yapıldığıyla (aşağıda "Bakım")
  - **Hızlı Denetimler:** ses, çıkış ve giriş aygıtı, uygulamaların sesleri, mikrofon, parlaklık, Wi-Fi ve Bluetooth (yanlarındaki ok çevredeki ağları ve aygıtları açar: birine basınca bağlanır, bağlı olana basınca kesilir; ağın şifresi satırında sorulur), gece ışığı, rahatsız etme, kilit, uyku; görev çubuğunun sağındaki tepsiden de KDE Connect'teki telefon (pil, bulmak için çaldırma) ve ayarların kısayolları (ekran düzeni, ağ, ses, Bluetooth, yazıcılar, güç, güncellemeler)
- **Kısayollar:** Meta+F (Windows tuşu + F) kartı Ara sekmesinde açar, yeniden basınca kapatır. Her sekmeye tuş verilebilir (Adareva Ayarları → Kısayollar). Kart, farenin olduğu ekrandaki adada açılır.
- **Görev çubuğu (altta):** Uygulama menüsü, sabitlenmiş uygulamalar ve sistem tepsisi; varsayılan olarak hep görünür. Eski panelinizdeki sabitlenmiş uygulamalar buraya taşınır. Yan ekranda da bir görev çubuğu olur (yalnız o ekrandaki pencerelerle). Boyu, görünürlüğü ve sistem tepsisi Adareva Ayarları → Görev çubuğu sayfasından değişir.
- **Yan ekranda da ada:** Dik duran yan ekranın üstünde ana adanın aynısı: aynı kart, aynı sekmeler. Notlar, yapılacaklar, raf ve ekran süresi iki adada da aynıdır (ekran süresini ana ekrandaki ada sayar).
- **Video duvar kağıdı:** Her ekrana ayrı video verilebilir. Kilit ekranında da her ekranda kendi videosu oynar (Adareva Video). Sesi hep kapalıdır. O ekranda büyütülmüş ya da tam ekran bir pencere (oyun, film) varken video durur. Donup kalan video kendiliğinden yeniden başlar.

## Kurulum ve güncelleme

1. Arşivi açın: Dolphin'de `Adareva-CachyOS-…tar.gz`'ye (adında sürümü yazar) sağ tıklayıp **Çıkar → Arşivi Buraya Çıkar**'ı seçin.
2. Çıkan `Adareva-CachyOS-…` klasöründe boş bir yere sağ tıklayıp **Burada Uçbirim Aç**'ı seçin, sonra şunu yazın:

   ```
   bash kur.sh
   ```

3. sudo şifrenizi yazın. Kurulum başka bir şey sormaz: eksik paketleri kurar. Duvar kağıdınıza dokunulmaz.

İlk kurulumdan sonra **ilk adımlar** penceresi açılır: dil, parçalar (telefon paneli, video duvar kağıdı), görünüş ve ilk denenecek birkaç şey. Adareva Ayarları → Yedek ve durum sayfasından yeniden açabilirsiniz.

Yeni bir sürümü de aynı şekilde kurabilirsiniz: eskisinin üzerine `bash kur.sh`. Paneller, adanın ayarları ve videolarınız olduğu gibi kalır; yalnız şifreniz sorulur. Kurulumdan önce mevcut KDE düzeninin yedeği alınır; Plasma bir kez yeniden başlar (ekran bir an gidip gelir).

**Kendini güncelleme:** Adareva günde bir kez yayın sayfasına bakar; yeni sürüm varsa bildirim gelir. Bildirimdeki (ya da Adareva Ayarları → Yedek ve durum sayfasındaki) **Güncelle** düğmesi onu indirir, dosyanın yayımlanan dosya olduğunu denetim koduyla (SHA-256) doğrular ve kurar; KDE yönetici şifrenizi bir kez sorar. Yeni sürüm önce olduğu yerde denenir, kurulunca da izlenir: servisi cevap vermezse ya da ada açılmazsa önceki sürüm kendiliğinden geri gelir ve size söylenir. Bilgisayar tam o sırada kapanırsa güncelleme yeniden önerilir. Ayarlarınız, notlarınız ve paneller olduğu gibi kalır. Bakmayı kapatabilirsiniz.

- **Düzeni (adalar, görev çubukları) yeniden kurmak:** `bash kur.sh --sadece-duzen`
- **Ekranların videosunu ekranlara göre yeniden hazırlamak:** `bash kur.sh --video`
- **Fanlar okunmuyorsa gereken çekirdek ayarını sormak:** `bash kur.sh --fanlar` (aşağıda "Fanlar")

Ana ekran, KDE'de **birincil** olarak seçili ekrandır (Sistem Ayarları → Ekran). O ekran dik duruyorsa en büyük yatay ekran seçilir.

## Ayarlar

Üç yoldan açılır: **adaya sağ tıklayıp Adareva Ayarları…**, kartın sağ üstündeki **dişli**, ya da uygulama menüsünde **Adareva Ayarları**. Ayarlar kendi penceresinde açılır (masaüstü ve video bu sırada durmaz); her değişiklik hemen uygulanır, ayrıca kaydetmek gerekmez. Ayarlar bütün adalarda ortaktır.

- **Ada ve sekmeler:** programın dili (sistemin dili, Türkçe ya da English); adanın şekli (damla ya da hap), saatin yanında ne yazacağı (yalnız saat, 23 Ara Çar, Çarşamba, 23.12.2026 ya da 2026-12-23), saatin boyu (%150'ye kadar), şarkı sözleri (müzik sekmesinde ve istenirse adada), kartın boyutu, sekme düğmelerinin boyutu; üzerine gelince açılsın mı, ne kadar beklesin, hangi sekmeyle açılsın; hangi sekmeler hangi sırayla görünsün; ekran süresi ile bilgisayarı neyin yorduğu ne kadar saklansın.
- **Görev çubuğu:** hep görünsün / pencere gelince çekilsin / kendiliğinden gizlensin; yüksekliği (simgeler de küçülür); sağdaki sistem tepsisi (tek tek simgeleri seçmek için tepsinin sağındaki oka sağ tıklayıp "Yapılandır: Sistem Tepsisi…"); yan ekranda görev çubuğu.
- **Duvar kağıdı:** her ekrana video ya da resim (adadaki Duvar kağıtları sekmesinden de olur); kullanılmayan video kopyalarını temizleme.
- **Telefon paneli:** port, Wi-Fi, USB; Wi-Fi'den bağlanan cihazlar (yanındaki düğme cihazı unutturur); bulunan parçalar; fanların, disklerin ve belleklerin adı ile sırası; güç kaynağının gücü, işlemcinin ve ekran kartının sınırları, ışığın sarı ve kırmızı olduğu sıcaklıklar. Boş bırakılan yerde bulunan değer kalır. Kaydedince servis kendini yeniden başlatır.
- **Yapay zekâ:** Ara sekmesinin üstünde hangi yardımcıların görüneceği; kendi siteleriniz.
- **Uygulamalar:** Uygulamalar sekmesindeki uygulamalar (bilgisayardaki uygulamalardan aranıp seçilir ya da bir dosya gösterilir) ve sıraları.
- **Kısayollar:** her sekmeye bir tuş birleşimi (ör. Meta+F → Ara). KDE'nin kısayollarına kaydedilir; tuşlar başka bir kısayoldaysa söylenir.
- **Kullanım kılavuzu:** her şeyi resimlerle anlatan tek belge (PDF); adanın aramasında "kılavuz", "rehber" ya da "yardım" yazınca da çıkar.
- **Yedek ve durum:** ayarlarınızı, notlarınızı, yapılacaklarınızı, rafınızı ve ekran sürenizi tek dosyaya yedekler ve geri yükler (geri yüklemeden önceki hâl de saklanır); güncelleme; sorun bildirme; Adareva'nın sürümü ve servisinin durumu.

Şarkı sözleri lrclib.net'ten gelir: açarsanız çalan şarkının adı, sanatçısı ve süresi oraya sorulur. Kapalıyken hiçbir şey sorulmaz (varsayılan kapalı).

Notlarınız, yapılacaklarınız, rafınız ve ekran süreniz `~/.local/share/adareva/veri` klasöründe durur; düzen yeniden kurulsa da kaybolmaz.

## Geçmiş

Adadaki Görev Yöneticisi sekmesinin **Geçmiş** düğmesi (uygulama menüsünde de vardır) bilgisayarı neyin yorduğunu gösterir: işlemci, ekran kartı, bellek, disk, ağ ve sıcaklık eğrileri, altında en çok harcayan uygulamalar ve dikkat çeken anlar. 3 saatten bir yıla kadar, istediğiniz döneme bakar, bir ana basınca o anda ne çalıştığını görürsünüz.

- Servis beş saniyede bir bakar. Son bir hafta ayrıntılı, eskisi seyrek saklanır; bir yıl 7 MB kadar tutar. Kayıt yalnız bu bilgisayarda, `~/.local/share/adareva/history` klasöründedir. Pencere başlıkları ve açtığınız dosyalar yazılmaz, yalnız uygulamaların adı ve ne harcadıkları.
- Ne kadar saklanacağı Adareva Ayarları → Ada ve sekmeler sayfasından seçilir (varsayılan bir yıl). **Kapalı** yenisini yazmaz, eskisini silmez; silmek için pencerede **Geçmişi sil**.
- Uygulama başına ekran kartı yükü, kartın sürücüsü söylüyorsa yazılır.

## Dosya dönüştürme

Dosyayı (ya da klasörü) adanın üstüne sürükleyin: kart açılır, dosyanın çevrilebildiği biçimler kutucuklar hâlinde görünür.

- Birinin üstüne bırakınca hemen çevrilir. **Tümü** ya da boş bir yer, bütün biçimlerin listesini açar. Sağdaki **Rafta tut** dosyayı çevirmeden rafa koyar.
- Yeni dosya eskisinin yanına kaydedilir; eski dosya olduğu gibi kalır, var olan bir dosyanın üstüne yazılmaz ("ad (2)" olur). O klasöre yazılamıyorsa İndirilenler'e gider.
- Dosyalar sekmesindeki **Dosya seç…** ile de olur. İş sürerken kart kapanabilir; bitince bildirim gelir.

Bildik biçimleri bilgisayardaki programlar çevirir (FFmpeg, ImageMagick, Poppler, kuruluysa LibreOffice). Kalanını [Filee](https://github.com/KnifeLemon/Filee) yapar (KnifeLemon, MIT lisansı): isteğe bağlıdır, siz isteyince bir kez iner (61 MB) ve `~/.local/share/adareva/filee` klasöründe durur. Yalnız komut satırı kullanılır; penceresi, menüleri ve kısayolları kurulmaz.

Üzerinde küçük bir ok olan biçimler bir program ister; önce sorulur. Hepsi **Ayarlar → Ek paketler** sayfasında durur: ne işe yaradıkları, boyları, indirme ve kaldırma düğmeleri. Hiçbiri kendiliğinden inmez. FFmpeg, LibreOffice, Tesseract ve Ghostscript CachyOS'un paketlerinden kurulur, parolanız sorulur.

Her şey bu bilgisayarda olur, dosyalarınız hiçbir yere gönderilmez. Parolalı dosyalar çevrilemez.

## Bakım

Karttaki **İngiliz anahtarı** sekmesinde yedi hazır seçim durur (Tam bakım, Hızlı temizlik, Güncelleme, Sistem onarımı, Oyun ve güç ayarları, Virüs taraması, Yalnız raporlar), yanlarında en son ne zaman yapıldıkları yazar. Birine basınca **Adareva Bakım** penceresi onunla açılır (uygulama menüsünde de vardır). Pencerede işler tek tek seçilir; yanlarında bilgisayarın o anki hâli yazar, zaten istendiği gibi olan ayar seçilemez.

- **Başlat**'a basınca KDE yönetici şifrenizi sorar; vermezseniz hiçbir şey yapılmaz. Pencereyi, hatta kartı kapatsanız da bakım sürer: adada küçük bir anahtar görünür, bitince bildirim gelir.
- **İş bitince** ne olacağı baştan seçilir: bilgisayar açık kalsın (varsayılan), gerekirse yeniden başlasın ya da kapansın. Sormadan yeniden başlatılmaz ve kapatılmaz; son ikisinde 2 dakika önceden haber verilir, vazgeçilebilir. **Durdur** şu anki işi bitirip durur, paket kurulumu yarım kalmaz.
- Güncellemeden önce snapper varsa geri dönüş noktası alınır. Belgelerinize, şifrelerinize, tarayıcı geçmişine ve açık sekmelere dokunulmaz; açık olan tarayıcının ve uygulamanın önbelleği atlanır. Kalıcı silen işler (çöp kutusu, sahipsiz paketler) hiçbir hazır seçimde yoktur, siz işaretlersiniz. Fare ve güç ayarları Tam bakım'da da yoktur; yalnız **Oyun ve güç ayarları** seçilince değişir.
- Yeni BIOS ve AUR sürümleri yalnız haber verilir; Secure Boot'un yalnız durumuna bakılır (imzalama ancak siz düğmesine basınca yapılır). Güncellemeden sonra CachyOS'un araçları önyükleyiciyi yenileyip imzalar; bakım onlar bitmeden imzaya bakmaz, bilgisayarı da kapatmaz.
- **Virüs taraması:** ClamAV ile çalışır; kurulu değilse ilk taramada kendisi kurulur, virüs tanımları da o zaman iner (yaklaşık 200 MB).
  - *Hızlı* tarama kötü bir şeyin girdiği ya da başladığı yerlere bakar: çalışan programlar, açılışta başlayanlar, indirilenler, masaüstü, geçici dosyalar, AUR'dan derlenenler. *Bütün diskler* bağlı disklerin tamamını tarar (Windows'unki bağlıysa o da) ve saatler sürebilir. İkisi de öteki programlara öncelik verir ve işlemciyi serin tutar: en çok üçte biri kadar iş alır, en tutumlu çekirdeklerde (Intel'de E çekirdekleri) çalışır, onların saat hızını sıcaklığa göre ayarlar (70 °C civarını hedefler). Öteki çekirdeklerin hızına dokunmaz; tarama bitince, yarıda kalsa da, hız eski hâline döner. İşlemci başka bir iş yüzünden çok ısınırsa soğumasını bekler.
  - ClamAV yalnız tarama sürerken çalışır (yaklaşık 1,5 GB bellek); penceresi yoktur, uygulama menüsünde görünmez. Tararken kapanırsa yeniden açılır ve tarama kaldığı yerden sürer. 100 MB'tan büyük dosyalara, tarayıcı önbelleklerine ve geri dönüş noktalarına bakılmaz.
  - Şüpheli dosya **silinmez**, haber verilir. **Düzelt** onu karantinaya alır: açılamaz ve çalışamaz. Yanlış alarmsa pencerenin **Sorun giderme** bölümünden **Karantinadakileri geri koy** ile eski yerine döner. Bir paketin kendi dosyası karantinaya alınmaz.
  - **AUR paketlerinin denetimi:** 2026 yazında AUR'daki yüzlerce paket ele geçirilip içine zararlı yazılım konmuştu. Kurulu AUR paketleri Arch'ın yayımladığı listeyle ve o günlerin tarihiyle karşılaştırılır, zararlının bıraktığı izler aranır; AUR'dan kaldırılmış ve bakan kimsesi kalmamış paketler de söylenir. Bunun için paketlerin adları aur.archlinux.org'a sorulur. Liste her zararlıyı içermeyebilir.
- **Tek tıkla düzeltme:** bakım bitince Adareva'nın düzeltebileceği uyarının yanında **Düzelt**, hepsi için üstte **Hepsini düzelt** düğmesi durur; ne yapılacağı uyarının altında yazar. KDE yönetici şifrenizi bir kez sorar. Örnekler:
  - *İmzasız önyükleyici:* kendi anahtarınızla (sbctl) yeniden imzalanır ve denetlenir. Düzelmeden yeniden başlatma düğmesi görünmez.
  - *Silinemeyen eski geri dönüş noktaları:* silinmeyi engelleyen bulunur (çoğu zaman içinde başka bir bölüm vardır). Snapper'daki sınırlarınızın içindekilere ve önemli diye işaretlenenlere dokunulmaz.
  - *Güncellemeyle gelen ayar dosyaları (.pacnew):* yenilikler sizin ayarlarınızla birleşir; ikisi de değişmişse sizinki kalır. Oturum açmayla ilgili olanlara (pam, sudoers, ssh) dokunulmaz, sizinki geçerli kalır. Eski hâlleri `/var/lib/adareva-bakim/ayar-yedek` klasöründe saklanır.
  - *Bozulan paket ayarı:* CachyOS'un depoları `/etc/pacman.conf` dosyasından silinmiş ya da bir sunucu listesi boşalmışsa (ör. `pacdiff`'te bir yanlış tuş) hiçbir şey kurulamaz ve güncellenemez. Eski hâli snapper'ın geri dönüş noktasından ya da saklanan bir kopyadan geri gelir; hiçbiri yoksa CachyOS'un kendi satırları yazılır. Aynı biçimde boşalmış öbür ayarlar da (ör. dil listesi) geri gelir. Güncelleme ve kurulum bunu kendisi yapar.
  - *Çöken programlar:* paketi denetlenir, bozuksa yeniden kurulur; bundan sonra yalnız yeni çökmeler sayılır.
- **Silme:** sonuçtaki bir uyarıyı ya da öneriyi yanındaki **×** ile, bir listenin tamamını **Hepsini sil** ile silebilirsiniz. Silinen, sonraki bakımlarda da yazılmaz; aynısı yeniden olursa tarihiyle yine yazılır ve yalnız yenileri sayılır. **Geri getir** (sonucun altında ya da **Ayarları geri al** sayfasında) silinenleri geri getirir. Bir işin sonucu (yapılamayan güncelleme gibi) ve diskin bozulduğunu söyleyen uyarı her bakımda yine yazılır; imzasız önyükleyici uyarısı silinmez.
- Ayarların eski değerleri ilk seferde saklanır; **Ayarları geri al** hepsini eski hâline döndürür.
- **Ayda bir hatırlat** açıkken (varsayılan) son tam bakımın üstünden 30 gün geçince bildirim gelir ve sekmenin köşesinde bir nokta görünür. Penceredeki anahtarla kapatılır.

Her bakımın raporu tek bir metindir (ör. `2026-12-24 02.23 Tam bakım.txt`): özet üstte, ayrıntılar altında, işlem günlüğü en sonda. Bakım bitince **Raporu aç** ile açılır, **Kopyala** ile günlük dışında kalanı panoya alınır. Hepsi `/var/log/adareva-bakim/raporlar` klasöründedir (penceredeki **Eski raporlar**).

## Video duvar kağıtları neden kopyalanıyor?

Seçtiğiniz video, ekranın boyutuna göre kırpılıp küçültülerek (sessiz, en çok 60 kare/sn) `~/.local/share/adareva/videolar` klasörüne kaydedilir; asıl dosyaya dokunulmaz. Böylece 4K bir video dik ekranda boşuna çözülmez.

Videoyu ilk adımlar penceresinden ya da Adareva Ayarları → Duvar kağıdı sayfasından seçersiniz; kopyayı Adareva kendisi hazırlar.

Bunun ikinci bir yararı var: video Windows'un diskinden seçildiyse CachyOS o diski ancak Dolphin'de tıklayınca bağlar. Açılışta disk bağlı olmadığı için video bulunamaz ve duvar kağıdı **siyah** kalır. Kopya CachyOS diskinde durduğu için bu olmaz.

Dik ekranın kopyası dik hazırlanır. Ekranın yönünü sonradan değiştirdiyseniz `bash kur.sh --video` kopyayı yeni yöne göre yeniden hazırlar.

Adareva Ayarları → Duvar kağıdı sayfasındaki **Kullanılmayan kopyaları temizle** düğmesi, hiçbir ekranda ve kilit ekranında kullanılmayan kopyaları çöpe taşır. Kullanımdaki bir kopya silinmez. Çöpe taşınanlar Dolphin'de Çöp'ten geri alınabilir.

Duvar kağıdınız yeniden başlattıktan sonra siyah kaldıysa: Dolphin'de videonun bulunduğu diske bir kez tıklayın, sonra kurulum klasöründe `bash kur.sh --video` çalıştırın. Kurulum, CachyOS diskinde olmayan videoları bulup kendiliğinden kopyalar.

## Telefon

Panel siz açana kadar kapalıdır: Adareva Ayarları → Telefon paneli'nde USB'yi, Wi-Fi'yi ya da ikisini birden açın. Eksik olanı Adareva o anda tamamlar, KDE parolanızı sorar: USB için Google'ın adb aracını kurar, Wi-Fi için güvenlik duvarında yalnız evdeki ağa ve yalnız panele izin verir.

- **USB:** Telefonda Geliştirici seçeneklerinde **USB hata ayıklama** açık olmalı. İlk takışta telefondaki "USB hata ayıklamaya izin ver" sorusuna **Her zaman izin ver** + **Tamam** deyin. Panel kendiliğinden açılır (panel zaten açıksa yeni sekme açılmaz), bilgisayar açıkken ekran kararmaz.
  Bilgisayar kapanınca ya da uyuyunca telefonun ekranı hemen kapanır. Bilgisayar haber veremeden giderse (elektrik kesintisi, donma) telefon sesi kesilince ekranını kendisi kapatır: çoğu zaman bir dakika içinde, en geç beş dakikada. Kablo çekilince de öyle. Bilgisayar açılınca ekran yeniden yanar. Ekran yine açık kalırsa neler olduğu `~/.local/share/adareva/telefon-gunluk.txt` dosyasında yazar.
- **Wi-Fi:** Telefonun ya da tabletin tarayıcısında aynı sayfada yazan adresi açın (`http://<bilgisayarın-ip'si>:8642`); yanındaki **Kopyala** ile alıp telefona gönderebilirsiniz. En kolayı **Karekod**: basın, telefonun kamerasıyla okutun, panel kod sorulmadan açılır (tek cihaz için, 5 dakika). Adresle açılınca kod istenir: adada ve Adareva Ayarları → Telefon paneli sayfasında yazan 6 haneyi girin. Kod 5 dakika geçerlidir ve bir kez işe yarar; art arda yanlış girilirse bir süre yenisi verilmez. Cihaz sonra yeniden sormaz; aynı sayfadan unutturabilirsiniz. Wi-Fi'de Adareva telefonun ekranını yönetemez; bilgisayar susunca yalnız sayfa siyaha döner. Panele bir kez dokununca telefonun ekranı açık kalır ve tarayıcının çubuğu gizlenir; iPhone'da çubuk için Paylaş → **Ana Ekrana Ekle** deyip oradan açın.
- **Güvenlik:** Telefonun ulaştığı kapı yalnız paneli gösterir. Adanın kullandığı istekler ayrı bir kapıdadır (8643); ona ağdan ulaşılamaz, bilgisayarda da yalnız sizin kullanıcınız ulaşır. Wi-Fi'deki sayfa şifrelenmeden gider (http): evinizin ağındaki biri özel araçlarla sıcaklık ve yük değerlerini görebilir, başka bir şey göremez ve bilgisayara bir şey yaptıramaz.
- Bilgisayarda: `http://localhost:8642`. Hangi sensörün okunduğu ve USB'nin durumu: `http://localhost:8642/kurulum`.

Paneldeki birkaç değer Linux'ta Windows'takinden farklıdır:

- **Diskler:** sistem birden çok SSD'de birleşikse (RAID) hepsinin sıcaklığı ayrı ayrı gösterilir. Her disk kendi sensöründen okunur; hangisinin nereden geldiği `http://localhost:8642/kurulum` sayfasında yazar. Bazı SSD'ler sıcaklığı hep aynı bildirir: değer yük altında bile hiç değişmiyorsa sensör sabit bir değer veriyordur.
- **Fanlar:** anakart yongası fanların yalnız numarasını bilir; hangisinin hangi fan olduğunu Adareva Ayarları → Telefon paneli → **Adlar ve sıra** bölümünde yazabilirsiniz. Disklere ve belleklere de oradan ad ve sıra verilir.
- **İşlemci saati:** en hızlı P ve E çekirdeğinin saati (boşta çekirdekler 0,8 GHz'e iner).
- **WHEA** yerine **Hata:** çekirdeğin bu açılıştan beri kaydettiği donanım hataları (makine denetimi, PCIe). 0 olmalı.
- **Ekran kartı:** NVIDIA kartların sıcak nokta ve bellek sıcaklığı Linux'ta verilmez; "--" görünür. AMD kartlarda ikisi de vardır.

## Fanlar, gerilimler ve yonga seti (isteğe bağlı)

Bazı anakartlarda (çoğu ASUS) fan ve gerilim yongası, bilgisayarın kendi yazılımı da kullandığı için Linux'a kapalıdır; bu değerler panelde "--" görünür. Geri kalan her şey (işlemci, ekran kartı, bellek, diskler, ağ) bundan etkilenmez.

Fanları görmek için çekirdeğe `acpi_enforce_resources=lax` ayarı eklenir. Bilgisayarınızda böyle bir engel varsa ve önyükleyiciniz Limine ise kurulum bunu bir kez sorar (varsayılan **Hayır**). Hayır derseniz bir daha sorulmaz; fikriniz değişirse `bash kur.sh --fanlar`. Evet derseniz:

1. `/etc/default/limine` dosyasının yedeği alınır (`/etc/default/limine.adareva-yedek`) ve sonuna şu satır eklenir: `KERNEL_CMDLINE[default]+=" acpi_enforce_resources=lax"`
2. `sudo limine-mkinitcpio` çalışır (çekirdek güncellemelerinde de olan iş), Secure Boot imzaları `sbctl sign-all` ile yeniden atılır.
3. Limine'in imzası denetlenir; bir sorun görülürse ayar kendiliğinden geri alınır.
4. Yeniden başlatınca fanlar ve gerilimler görünür (`http://localhost:8642/kurulum`).

Elle yapmak isterseniz aynı satırı `sudo nano /etc/default/limine` ile ekleyin, `sudo limine-mkinitcpio` çalıştırın ve yeniden başlatmadan önce `sudo sbctl verify` ile Limine'in imzalı olduğuna bakın (Microsoft'un Windows dosyalarında ✗ görünmesi normaldir).

Önyükleyiciniz GRUB ise aynı ayarı `/etc/default/grub` dosyasındaki `GRUB_CMDLINE_LINUX_DEFAULT` satırına ekleyip `sudo grub-mkconfig -o /boot/grub/grub.cfg` çalıştırın; systemd-boot ise `/etc/kernel/cmdline` ya da `/boot/loader/entries` içindeki `options` satırına ekleyin.

Bu ayar, sensör yongasına ACPI'yle birlikte doğrudan erişime izin verir. Çoğu masaüstünde sorunsuzdur. Bir tuhaflık görürseniz eklenen iki satırı silip 2. adımı tekrarlayın (ya da `kaldir.sh` çalıştırın; ayarı kaldırmayı sorar).

## Geri alma

Her şeyi kaldırmak ve KDE düzenini Adareva'dan önceki haline döndürmek için:

```
bash /usr/local/share/adareva/kaldir.sh
```

Notlarınızın ve hazırlanan videoların silinip silinmeyeceği ayrıca sorulur. Yalnız düzeni geri almak için (telefon paneli çalışmaya devam eder):

```
bash /usr/local/share/adareva/kaldir.sh --sadece-duzen
```

## Sorun giderme

Bir şey çalışmıyorsa **Adareva Ayarları → Yedek ve durum → Sorun bildir** projenin sayfasındaki formu, Adareva'nın son kayıtlarıyla dolu açar; siz ne olduğunu yazıp gönderirsiniz. Adınız, bilgisayarın adı, ağ adresleri ve dosyalarınızın adları kayıtlardan çıkarılır; **Kayıtları gör** ile önce bakabilirsiniz. Siz göndermeden hiçbir şey gönderilmez. Ayarlar açılmıyorsa aynı kayıtları Konsole'da `adareva-sensors --kayitlar` yazar.

- **Panel açılmıyor:** `systemctl --user status adareva-sensors` ve `journalctl --user -u adareva-sensors -n 50`.
- **İşlemci gücü "--":** `systemctl status adareva-power`.
- **Adanın Sistem sekmesinde "Sensör sunucusu yanıt vermiyor":** Adareva'nın servisi çalışmıyordur, yukarıdaki ilk maddeye bakın.
- **Duvar kağıdı açılışta siyah:** yukarıdaki "Video duvar kağıtları neden kopyalanıyor?" bölümüne bakın.
- **Ada üzerine gelince açılmıyor:** kartın hemen kapanıp kapanmadığını görmek için `journalctl --user -b | grep adareva-ada` çıktısına bakın; tıklayınca açılma her zaman çalışır.
- **Dönüştürme olmuyor:** Ayarlar → Ek paketler'de Filee'yi kaldırıp yeniden indirin; olmazsa nedeni satırında yazar. Ayrıntı: `journalctl --user -u adareva-sensors | grep filee`.
- **Paketler inmiyor ("depo için sunucu ayarlanmamış"):** Bakım penceresinde Sorun giderme → **Paket depolarını onar**. `bash kur.sh` da kurmadan önce onarır.
- **Bakım başlamıyor ya da yarıda kalıyor:** `journalctl -u adareva-bakim -n 50`; yarıda kalan bakımın günlüğü `/var/log/adareva-bakim` klasöründeki tarihli klasörde `gunluk.txt` (sonraki bakımda o da rapor olur).
- **Bir sekme "açılamadı" diyor ya da ayarlar açılmıyor:** `systemctl --user restart adareva-sensors plasma-plasmashell`. Düzelmezse yukarıdaki gibi bildirin.
- **Video oynamıyor ya da Plasma sürekli çöküyor:** Bir TTY'ye geçin (Ctrl+Alt+F3), oturum açın ve videoları ayarlardan çıkarın, sonra yeniden başlatın:

  ```
  sed -i 's/^Video=.*$/Video=/g' ~/.config/plasma-org.kde.plasma.desktop-appletsrc ~/.config/kscreenlockerrc
  ```

## Lisanslar

- Adareva: MIT (`LICENSE`).
- Dönüştürücü: [Filee](https://github.com/KnifeLemon/Filee), MIT, Copyright (c) 2026 Myeonggu Kim (KnifeLemon) and Filee contributors (`lisanslar/Filee.txt`). İsteğe bağlı ek pakettir, bu pakette yoktur; istenince iner, Pandoc (GPL) da öyle.
- Sunucunun içindeki Rust kütüphaneleri: `lisanslar/rust-kutuphaneleri.txt`.
- Paneldeki yazı tipleri (Inter, Saira): SIL Open Font License (`lisanslar/`).
