try {
    [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
    [Console]::InputEncoding = New-Object System.Text.UTF8Encoding $false
} catch {}

$ADAREVA = @{
    Dosya = Join-Path $RaporKok 'adareva-durum.json'
    Durum = 'calisiyor'; Adimlar = @(); Adim = 0; AdimBasi = [long]0; Yuzdeli = $false; CiktiBasi = [long]0
    Satir = ''; Kalan = -1; Bitti = [long]0; Durduruldu = $false; Acilan = [double]0; Hata = ''; Evet = $false; Bitis = ''
    Isler = @(); Tarandi = $false; Rapor = ''; Masaustu = ''; Bolumler = ''
    Is = ''; Profiller = $null; Satirlar = @{}; Silinen = @{}; SilinenCokme = [long]0; Gizlenen = [System.Collections.Generic.List[string]]::new()
}
$AdarevaBasladi = [DateTimeOffset]::Now.ToUnixTimeSeconds()

function AdarevaSimdi { return [DateTimeOffset]::Now.ToUnixTimeSeconds() }

function AdarevaYaz {
    $durum = [ordered]@{
        durum         = $ADAREVA.Durum
        ad            = [string]$AdarevaAd
        basladi       = $AdarevaBasladi
        bitti         = $ADAREVA.Bitti
        adimlar       = @($ADAREVA.Adimlar)
        adim          = $ADAREVA.Adim
        adimBasi      = $ADAREVA.AdimBasi
        yuzdeli       = $ADAREVA.Yuzdeli
        ciktiBasi     = $ADAREVA.CiktiBasi
        satir         = [string]$ADAREVA.Satir
        kalan         = $ADAREVA.Kalan
        bitis         = [string]$AdarevaBitis
        bitisNotu     = [string]$ADAREVA.Bitis
        durduruldu    = $ADAREVA.Durduruldu
        yenidenBaslat = [bool]$BKM.YenidenBaslat
        acilan        = [long]$ADAREVA.Acilan
        klasor        = [string]$BKM.Klasor
        rapor         = [string]$ADAREVA.Rapor
        hata          = [string]$ADAREVA.Hata
        yapilanlar    = @($BKM.Yapilanlar)
        uyarilar      = @(AdarevaSatirlar $BKM.Uyarilar)
        oneriler      = @(AdarevaSatirlar $BKM.Oneriler)
        isler         = @($ADAREVA.Isler)
        gizlenen      = @($ADAREVA.Gizlenen)
    }
    $metin = ConvertTo-Json -InputObject $durum -Depth 4 -Compress
    $yeni = $ADAREVA.Dosya + '.yeni'
    $utf8 = New-Object System.Text.UTF8Encoding $false
    for ($i = 0; $i -lt 5; $i++) {
        try {
            [IO.File]::WriteAllText($yeni, $metin, $utf8)
            if ([IO.File]::Exists($ADAREVA.Dosya)) { [IO.File]::Replace($yeni, $ADAREVA.Dosya, [NullString]::Value) }
            else { [IO.File]::Move($yeni, $ADAREVA.Dosya) }
            return
        } catch { Start-Sleep -Milliseconds 40 }
    }
    try { [IO.File]::WriteAllText($ADAREVA.Dosya, $metin, $utf8) } catch {}
}

function AdarevaSatirlar {
    param($Liste)
    foreach ($m in @($Liste)) {
        $s = $ADAREVA.Satirlar[[string]$m]
        if (-not $s) { $s = @{ Zaman = [long]0; Ad = ''; Is = '' } }
        [ordered]@{ metin = [string]$m; zaman = [long]$s.Zaman; ad = [string]$s.Ad; is = [string]$s.Is }
    }
}

function AdarevaDurMu { return [bool]($AdarevaDur -and [IO.File]::Exists($AdarevaDur)) }

function AdarevaCiktiBoyu {
    try { return [long](New-Object IO.FileInfo $AdarevaCikti).Length } catch { return [long]0 }
}

function Yaz {
    param([string]$Metin, [string]$Renk = 'Gray')
    $satir = '[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $Metin
    Write-Host $satir
    if ($BKM.Gunluk) {
        try { Add-Content -LiteralPath $BKM.Gunluk -Value $satir -Encoding UTF8 -ErrorAction Stop } catch {}
    }
    $sade = ($Metin.Trim() -replace '^\[(TAMAM|UYARI)\] ', '')
    if ($sade -and -not $sade.StartsWith('====') -and -not $sade.StartsWith('Süre:')) {
        $ADAREVA.Satir = $sade
        AdarevaYaz
    }
}

function Sor {
    param([string]$Soru, [bool]$Varsayilan = $true, [switch]$Gercek, [string]$Durum = '')
    if ($ADAREVA.Evet) { return $true }
    return $Varsayilan
}
function Read-Host { return '' }
function Clear-Host { }

function MpTaramaCalistir {
    param([hashtable]$Parametre, [string]$Ad)
    if (AdarevaDurMu) { return $false }
    $bas = Get-Date
    $is = $null
    try { $is = Start-MpScan @Parametre -AsJob -ErrorAction Stop } catch { $is = $null }
    if (-not $is) {
        try {
            Start-MpScan @Parametre -ErrorAction Stop
            if ($Parametre.ScanType -eq 'FullScan') { $ADAREVA.Tarandi = $true }
            return $true
        } catch {
            Uyari ('{0} yapılamadı: {1}' -f $Ad, $_.Exception.Message)
            return $false
        }
    }
    $sonNot = Get-Date
    $durduruldu = $false
    while ($is.State -eq 'Running' -or $is.State -eq 'NotStarted') {
        [void](Wait-Job -Job $is -Timeout 3)
        if (-not $durduruldu -and (AdarevaDurMu)) {
            $durduruldu = $true
            Bilgi 'Tarama durduruluyor...'
            $arac = Join-Path $env:ProgramFiles 'Windows Defender\MpCmdRun.exe'
            if (Test-Path -LiteralPath $arac) { & $arac -Scan -Cancel | Out-Null }
            [void](Wait-Job -Job $is -Timeout 30)
            Stop-Job -Job $is -ErrorAction SilentlyContinue
            break
        }
        if (((Get-Date) - $sonNot).TotalMinutes -ge 10) {
            $sonNot = Get-Date
            Bilgi ('{0} sürüyor, geçen süre {1:hh\:mm\:ss}' -f $Ad, ((Get-Date) - $bas))
        }
    }
    $hata = $null
    if (-not $durduruldu) {
        try { [void](Receive-Job -Job $is -ErrorAction Stop) } catch { $hata = $_.Exception.Message }
        if (-not $hata -and ([string]$is.State -eq 'Failed')) { $hata = 'tarama yarıda kaldı' }
    }
    Remove-Job -Job $is -Force -ErrorAction SilentlyContinue
    if ($durduruldu) {
        Uyari ('{0} durduruldu; diskler tamamen taranmadı.' -f $Ad)
        return $false
    }
    if ($hata) {
        Uyari ('{0} tamamlanamadı: {1}' -f $Ad, $hata)
        return $false
    }
    Bilgi ('{0} tamamlandı ({1:hh\:mm\:ss}).' -f $Ad, ((Get-Date) - $bas))
    if ($Parametre.ScanType -eq 'FullScan') { $ADAREVA.Tarandi = $true }
    return $true
}

$AdarevaDosya = $false
try {
    if (-not ('AdarevaBakim.Dosya' -as [type])) {
        Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
namespace AdarevaBakim {
    public static class Dosya {
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern IntPtr CreateFileW(string yol, uint erisim, uint paylasim, IntPtr guvenlik, uint acilis, uint bayrak, IntPtr ornek);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern uint GetFinalPathNameByHandleW(IntPtr dosya, StringBuilder yol, uint boy, uint bayrak);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool SetFileInformationByHandle(IntPtr dosya, int ne, ref byte deger, uint boy);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool DeviceIoControl(IntPtr dosya, uint kod, IntPtr giren, uint girenBoy, byte[] cikan, uint cikanBoy, out uint yazilan, IntPtr zaman);
        [DllImport("kernel32.dll")]
        static extern bool CloseHandle(IntPtr dosya);

        static readonly IntPtr Yok = new IntPtr(-1);
        const uint Oznitelik = 0x80, Silme = 0x10000, Klasor = 0x02000000, Baglanti = 0x00200000;

        static IntPtr Ac(string yol, uint erisim, uint bayrak) {
            string uzun = yol.StartsWith("\\\\") ? yol : "\\\\?\\" + yol;
            return CreateFileW(uzun, erisim, 7, IntPtr.Zero, 3, bayrak, IntPtr.Zero);
        }

        static string Gercek(IntPtr dosya) {
            StringBuilder s = new StringBuilder(1024);
            uint n = GetFinalPathNameByHandleW(dosya, s, 1024, 0);
            if (n >= 1024) {
                s = new StringBuilder((int)n + 1);
                n = GetFinalPathNameByHandleW(dosya, s, n + 1, 0);
            }
            if (n == 0) return "";
            string y = s.ToString();
            if (y.StartsWith("\\\\?\\UNC\\")) return "\\\\" + y.Substring(8);
            return y.StartsWith("\\\\?\\") ? y.Substring(4) : y;
        }

        public static string Yeri(string yol) {
            IntPtr d = Ac(yol, Oznitelik, Klasor);
            if (d == Yok) return "";
            try { return Gercek(d); } finally { CloseHandle(d); }
        }

        public static bool Sil(string yol, string kok) {
            IntPtr d = Ac(yol, Silme | Oznitelik, Klasor | Baglanti);
            if (d == Yok) return false;
            try {
                if (!Gercek(d).StartsWith(kok.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase)) return false;
                byte evet = 1;
                return SetFileInformationByHandle(d, 4, ref evet, 1);
            } finally { CloseHandle(d); }
        }

        public static string[] Kisayol(string yol) {
            IntPtr d = Ac(yol, Oznitelik, Klasor | Baglanti);
            if (d == Yok) return null;
            try {
                byte[] b = new byte[16384];
                uint n;
                if (!DeviceIoControl(d, 0x000900A8, IntPtr.Zero, 0, b, (uint)b.Length, out n, IntPtr.Zero)) return null;
                if (n < 12 || BitConverter.ToUInt32(b, 0) != 0x8000001B) return null;
                return Encoding.Unicode.GetString(b, 12, (int)n - 12).Split('\0');
            } finally { CloseHandle(d); }
        }
    }
}
'@
    }
    $AdarevaDosya = [bool]([AdarevaBakim.Dosya]::Yeri($env:SystemRoot))
} catch {}

function AdarevaKok {
    param([string]$Klasor)
    if (-not $AdarevaDosya) { return $Klasor }
    if (-not $ADAREVA.Profiller) { $ADAREVA.Profiller = @(KullaniciProfilleri | ForEach-Object { ([string]$_).TrimEnd('\') }) }
    $olmali = $Klasor
    foreach ($p in $ADAREVA.Profiller) {
        if ($p -and $Klasor.StartsWith($p + '\', [StringComparison]::OrdinalIgnoreCase)) {
            $yeni = [AdarevaBakim.Dosya]::Yeri($p).TrimEnd('\')
            if ($yeni) { $olmali = $yeni + $Klasor.Substring($p.Length) }
            break
        }
    }
    $yeri = [AdarevaBakim.Dosya]::Yeri($Klasor).TrimEnd('\')
    if ($yeri -and $yeri -eq $olmali) { return $yeri }
    return ''
}

function AdarevaSil {
    param($Oge, [string]$Kok)
    if (-not $AdarevaDosya) { $Oge.Delete(); return }
    if (-not [AdarevaBakim.Dosya]::Sil($Oge.FullName, $Kok)) { throw 'silinemedi' }
}

function AdarevaBaslat {
    param([hashtable]$Nasil)
    $bizim = $env:TEMP
    try {
        if ($AdarevaTemp) { $env:TEMP = $AdarevaTemp; $env:TMP = $AdarevaTemp }
        return (Start-Process @Nasil)
    } finally {
        $env:TEMP = $bizim
        $env:TMP = $bizim
    }
}

function AdarevaWingetBul {
    $asil = Join-Path $env:ProgramFiles 'WindowsApps\Microsoft.DesktopAppInstaller_'
    foreach ($k in @(Get-Command -Name winget.exe -CommandType Application -All -ErrorAction SilentlyContinue)) {
        if (-not $AdarevaDosya) { return $k }
        $yol = [string]$k.Source
        if (-not $yol.StartsWith($asil, [StringComparison]::OrdinalIgnoreCase)) {
            $ne = [AdarevaBakim.Dosya]::Kisayol($yol)
            if (-not $ne -or $ne.Count -lt 3 -or $ne[0] -ne 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe') { continue }
            $yol = [string]$ne[2]
        }
        if ($yol.StartsWith($asil, [StringComparison]::OrdinalIgnoreCase) -and -not $yol.Contains('..')) { return $k }
    }
}

$AdarevaKendiAyarlari = @{
    'HKCU:\Software\Microsoft\GameBar'                                                  = @('AutoGameModeEnabled', 'AllowAutoGameMode')
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR'                           = @('HistoricalCaptureEnabled', 'AppCaptureEnabled')
    'HKCU:\System\GameConfigStore'                                                    = @('GameDVR_Enabled')
    'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'                               = @('DirectXUserGlobalSettings')
    'HKCU:\Control Panel\Mouse'                                                         = @('MouseSpeed', 'MouseThreshold1', 'MouseThreshold2')
    'HKCU:\Control Panel\Desktop'                                                       = @('MenuShowDelay')
    'HKCU:\Control Panel\Desktop\WindowMetrics'                                         = @('MinAnimate')
    'HKCU:\Software\Microsoft\Windows\DWM'                                              = @('EnableAeroPeek')
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'                = @('EnableTransparency')
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'                 = @('Start_IrisRecommendations', 'Start_AccountNotifications', 'TaskbarAnimations')
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'            = $IcerikDegerleri
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo'                   = @('Enabled')
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Privacy'                           = @('TailoredExperiencesWithDiagnosticDataEnabled')
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement'             = @('ScoobeSystemSettingEnabled')
    'HKCU:\Software\Policies\Microsoft\Windows\Explorer'                                = @('DisableSearchBoxSuggestions')
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy' = @('01', '04', '08', '32', '2048')
    'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers'                            = @('HwSchMode')
    'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power'                      = @('HiberbootEnabled')
    'HKLM:\SYSTEM\CurrentControlSet\Control\CrashControl'                               = @('CrashDumpEnabled')
}

function AdarevaKendiAyari {
    param($Kayit)
    $kimlik = '^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$'
    switch ([string]$Kayit.Tip) {
        'Reg'    { return ($AdarevaKendiAyarlari[[string]$Kayit.Yol] -contains [string]$Kayit.Ad) -and (-not $Kayit.Var -or [string]$Kayit.Tur -in 'DWord', 'QWord', 'String', 'ExpandString', 'Binary') }
        'Hizmet' { return ([string]$Kayit.Ad -eq 'DiagTrack') -and ([string]$Kayit.Deger -in 'Automatic', 'AutomaticDelayedStart', 'Manual', 'Disabled') }
        'Guc'    { return ([string]$Kayit.Deger -match $kimlik) }
        'Mod'    { return ([string]$Kayit.Deger -match $kimlik) }
    }
    return $false
}

$AdarevaAracYukle = ${function:OrijinalleriYukle}
function OrijinalleriYukle {
    & $AdarevaAracYukle
    foreach ($a in @($BKM.Orijinal.Keys)) {
        if (AdarevaKendiAyari $BKM.Orijinal[$a]) { continue }
        $BKM.Orijinal.Remove($a)
        Bilgi ('Eski ayarlar listesinde aracın değiştirmediği bir şey vardı, sayılmadı: {0}' -f ([string]$a).Substring(0, [math]::Min(120, ([string]$a).Length)))
    }
}

function AdarevaYerineYaz {
    param([string]$Dosya, [string]$Metin)
    [IO.File]::Delete($Dosya)
    $utf8 = New-Object System.Text.UTF8Encoding $true
    $harfler = $utf8.GetPreamble() + $utf8.GetBytes($Metin)
    $f = [IO.File]::Open($Dosya, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    try { $f.Write($harfler, 0, $harfler.Length) } finally { $f.Dispose() }
}

function SonucuMasaustuneYaz {
    param($Satirlar)
    try {
        $klasor = MasaustuKlasoru
        if (-not $klasor -or -not (Test-Path -LiteralPath $klasor)) { return '' }
        $dosya = Join-Path $klasor 'Bakım Sonucu.txt'
        AdarevaYerineYaz $dosya ((@($Satirlar) -join "`r`n") + "`r`n")
        return $dosya
    } catch {
        return ''
    }
}

try {
    if ($AdarevaSilinen -and [IO.File]::Exists($AdarevaSilinen) -and (New-Object IO.FileInfo $AdarevaSilinen).Length -lt 1MB) {
        $AdarevaSilinenler = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($AdarevaSilinen))
        foreach ($x in @($AdarevaSilinenler.satirlar)) { if ($x.ne) { $ADAREVA.Silinen[[string]$x.ne] = [long]$x.zaman } }
        $ADAREVA.SilinenCokme = [long]$AdarevaSilinenler.cokme
    }
} catch {}

function AdarevaSinir {
    param([datetime]$Tarih)
    if ($ADAREVA.SilinenCokme -gt 0) {
        $silindi = [DateTimeOffset]::FromUnixTimeSeconds($ADAREVA.SilinenCokme).LocalDateTime
        if ($silindi -gt $Tarih) { return $silindi }
    }
    return $Tarih
}

function AdarevaPlanAdi {
    $m = [regex]::Match(((& powercfg.exe /getactivescheme) -join ' ').Trim(), '[0-9a-fA-F]{12}\s*\((.+)\)')
    if ($m.Success) { return $m.Groups[1].Value }
    $kok = 'HKLM:\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes'
    $plan = AktifPlan
    if (-not $plan) { $plan = ([string](RegOku $kok 'ActivePowerScheme')).ToLowerInvariant() }
    if (-not $plan) { return 'okunamadı' }
    $bilinen = @{
        '381b4222-f694-41f0-9685-ff5bb260df2e' = 'Dengeli'
        '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c' = 'Yüksek performans'
        'a1841308-3541-4fab-bc81-f71556f20b4a' = 'Güç tasarrufu'
        'e9a42b02-d5df-448d-aa00-03f14749eb61' = 'Nihai performans'
    }
    if ($bilinen.ContainsKey($plan)) { return $bilinen[$plan] }
    $ad = ([string](RegOku "$kok\$plan" 'FriendlyName') -replace '^@[^,]*,[^,]*,', '').Trim()
    if ($ad -and -not $ad.StartsWith('@')) { return $ad }
    return $plan
}

function AdarevaTekKart {
    param($Kartlar)
    $gorulen = @{}
    foreach ($k in @($Kartlar)) {
        $ad = ([string]$k.InterfaceDescription).Trim()
        if (-not $gorulen.ContainsKey($ad)) { $gorulen[$ad] = $true; $k }
    }
}

function AdarevaBaslangicYeri {
    param([string]$Yer)
    if ($Yer -match '^(HKLM|HKEY_LOCAL_MACHINE|Common Startup)') { return 'bütün kullanıcılar' }
    return 'bu kullanıcı'
}

function AdarevaTekil {
    param($Raporlar, [datetime]$Sinir)
    $hepsi = [System.Collections.Generic.List[object]]::new()
    $kimde = @{}
    foreach ($x in @($Raporlar)) {
        if (-not $x) { continue }
        $metin = [string]$x.Metin
        $dokum = [regex]::Match($metin, '[A-Za-z0-9_.]+-(\d{8})-(\d{4})(-\d+)?\.dmp')
        $adlar = @([regex]::Matches($metin, '(?<![0-9a-fA-F])(?!0{8}-)[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}(?![0-9a-fA-F])') | ForEach-Object { $_.Value })
        if ($dokum.Success) { $adlar += $dokum.Value }
        if ($adlar.Count -eq 0) { $adlar = @('{0}|{1:yyyyMMddHHmm}' -f $x.Kod, $x.Zaman) }
        $bu = $null
        foreach ($a in $adlar) { if ($kimde.ContainsKey($a)) { $bu = $kimde[$a]; break } }
        if (-not $bu) {
            $bu = [pscustomobject]@{ Zaman = [datetime]$x.Zaman; Kod = $x.Kod; Modul = $x.Modul; Metin = $metin; Asil = $false }
            $hepsi.Add($bu)
        }
        foreach ($a in $adlar) { $kimde[$a] = $bu }
        if (-not $bu.Modul) { $bu.Modul = $x.Modul }
        $asil = [datetime]::MinValue
        if (-not $bu.Asil -and $dokum.Success -and [datetime]::TryParseExact($dokum.Groups[1].Value + $dokum.Groups[2].Value, 'yyyyMMddHHmm', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$asil)) {
            $bu.Zaman = $asil; $bu.Metin = $metin; $bu.Asil = $true
        } elseif (-not $bu.Asil -and [datetime]$x.Zaman -lt $bu.Zaman) { $bu.Zaman = [datetime]$x.Zaman }
    }
    return @($hepsi | Where-Object { $_.Zaman -ge $Sinir })
}

function AdarevaMavi  { param([string[]]$Tur) @($bsodSon | Where-Object { $_ -and $Tur -contains (DurdurmaKodu $_.Kod).Tur }) }
function AdarevaDonma { param([string]$Tur) @($lke | Where-Object { $_ -and (DurdurmaKodu $_.Kod).Tur -eq $Tur }) }
function AdarevaWhea  { param([int]$No) @($wheaDuzeltilmis | Where-Object { $_ -and $_.Id -eq $No }) }
$AdarevaOlaylar = @(
    @{ Ne = @('mavi ekran (sistem çökmesi)', 'Mavi ekranlarda adı geçen'); Kim = { $bsodSon; $maviEkran } },
    @{ Ne = @('Ekran kartı kaynaklı mavi ekran'); Kim = { AdarevaMavi 'gpu' } },
    @{ Ne = @('yanıt vermeyip sıfırlanmış'); Kim = { $tdrOlay; AdarevaDonma 'gpu' } },
    @{ Ne = @('Ekran kartı kaynaklı sorunlar'); Kim = { $tdrOlay; $nvOlay; AdarevaDonma 'gpu'; AdarevaMavi 'gpu' } },
    @{ Ne = @('İşlemci ya da donanım kaynaklı', 'Donanım hatalarına karşı'); Kim = { AdarevaMavi 'donanim', 'islemci'; $wheaOlumcul; AdarevaWhea 19 } },
    @{ Ne = @('13. ve 14. nesil Intel', 'eski işlemci mikrokodu'); Kim = { AdarevaMavi 'donanim', 'islemci', 'bellek'; $wheaOlumcul; AdarevaWhea 19; AdarevaWhea 47 } },
    @{ Ne = @('PCI Express bağlantısında'); Kim = { AdarevaWhea 17 } },
    @{ Ne = @('Bellek kaynaklı olabilecek'); Kim = { AdarevaMavi 'bellek'; AdarevaWhea 47 } },
    @{ Ne = @('Sürücü kaynaklı mavi ekranlar'); Kim = { AdarevaMavi 'surucu' } },
    @{ Ne = @('Kritik bir Windows bileşeni'); Kim = { AdarevaMavi 'sistem' } },
    @{ Ne = @('BIOS kaynaklı mavi ekran'); Kim = { AdarevaMavi 'bios' } },
    @{ Ne = @('Wi-Fi sürücüsü donma raporları'); Kim = { $lke | Where-Object { $_ -and ($_.Kod -band 0x0FFFFFFF) -eq 0x1A8 } } },
    @{ Ne = @('USB donma raporları'); Kim = { $lke | Where-Object { $_ -and ($_.Kod -band 0x0FFFFFFF) -in 0x144, 0xFE } } },
    @{ Ne = @('Disk ya da dosya sistemi hata kayıtları', 'Disk hataları var', 'disk / dosya sistemi hataları'); Kim = { AdarevaMavi 'disk'; $diskOlay; $ntfsOlay } },
    @{ Ne = @('beklenmedik kapanma var', 'Beklenmedik kapanmalar var'); Kim = { $gucKesinti } },
    @{ Ne = @('Windows Update bilgisayarı son', 'uzun bir işlem için açık bırakacaksan'); Kim = { $guncellemeYb } },
    @{ Ne = @('donduğu için güç tuşuyla'); Kim = { $gucTusu; AdarevaDonma 'donma' } },
    @{ Ne = @('(Oodle)', 'katman (overlay)', 'Çökmeler hile önleyicide', 'gerekli bir DLL', 'Windows çekirdek kitaplığında bellek'); Kim = { $kayitlar } },
    @{ Ne = @('döküm dosyası yazılamamış'); Kim = { $dokumYok } },
    @{ Ne = @('donanım (WHEA) hatası kaydedilmiş'); Kim = { $wheaHata } },
    @{ Ne = @('çökme, ani kapanma ya da donanım hatası kayıtları'); Kim = { $kapanma; $maviEkran; $diskOlay; $ntfsOlay; $wheaHata } }
)

function AdarevaSonZaman {
    param([string]$Metin)
    foreach ($o in $AdarevaOlaylar) {
        if (@($o.Ne | Where-Object { $Metin.Contains($_) }).Count -eq 0) { continue }
        $son = [datetime]::MinValue
        foreach ($x in @(& $o.Kim)) {
            $t = if ($x -and $x.Zaman) { $x.Zaman } elseif ($x) { $x.TimeCreated } else { $null }
            if ($t -and [datetime]$t -gt $son) { $son = [datetime]$t }
        }
        if ($son -eq [datetime]::MinValue) { return [long]0 }
        return ([DateTimeOffset]$son).ToUnixTimeSeconds()
    }
    return [long]0
}

$AdarevaHep = @('DİSK ARIZA', 'Disk sağlık uyarısı', 'düzeltilemeyen okuma', 'HEMEN önemli', 'Önemli dosyalarını hemen', 'Disk okuma hataları', 'antivirüs koruması', 'gerçek zamanlı koruma', 'Güvenlik Duvarı bazı', 'Başka bir güvenlik duvarı')

function AdarevaSatirAdi {
    param([string]$Metin, [bool]$Oneri)
    foreach ($h in $AdarevaHep) { if ($Metin.Contains($h)) { return '' } }
    $tur = if ($Oneri) { 'öneri: ' } else { '' }
    foreach ($o in $AdarevaOlaylar) { foreach ($n in $o.Ne) { if ($Metin.Contains($n)) { return $tur + $n } } }
    if ($ADAREVA.Is -in 'saglik', 'cokme') {
        if ($Oneri) { return ($Metin -replace '[0-9]+(?:[.,:][0-9]+)*', '#') }
        return $Metin
    }
    if ($Metin.Contains(' kez kurulamadı (hata ')) { return $Metin }
    return ''
}

function AdarevaSatir {
    param([string]$Metin, [bool]$Oneri)
    $ad = AdarevaSatirAdi $Metin $Oneri
    $zaman = AdarevaSonZaman $Metin
    if ($ad -and $ADAREVA.Silinen.ContainsKey($ad) -and ($zaman -eq 0 -or $zaman -le $ADAREVA.Silinen[$ad])) {
        if (-not $ADAREVA.Gizlenen.Contains($ad)) { $ADAREVA.Gizlenen.Add($ad) }
        return $false
    }
    $ADAREVA.Satirlar[$Metin] = @{ Zaman = $zaman; Ad = $ad; Is = $ADAREVA.Is }
    return $true
}

function Uyari {
    param([string]$Metin)
    if (-not (AdarevaSatir $Metin $false)) { return }
    if (-not $BKM.Uyarilar.Contains($Metin)) { $BKM.Uyarilar.Add($Metin) }
    Yaz "[UYARI] $Metin" 'Yellow'
}

function Oner {
    param([string]$Metin)
    if (-not (AdarevaSatir $Metin $true)) { return }
    if (-not $BKM.Oneriler.Contains($Metin)) { $BKM.Oneriler.Add($Metin) }
}

$AdarevaHwinfo = 'REALiX.HWiNFO'
$AdarevaWingetKodu = @{
    '0'           = 'yeni'
    '-1978334967' = 'yeni'
    '-1978334965' = 'yeni'
    '-1978335189' = 'kendi'
    '-1978335215' = 'elle'
    '-1978334964' = 'acik'
    '-1978334975' = 'acik'
    '-1978334973' = 'acik'
    '-1978334959' = 'acik'
}

function AdarevaWinget {
    param([string]$Yol, [string]$Kimlik)
    $kim = if ($Kimlik.EndsWith('…')) { '--id "{0}"' -f $Kimlik.TrimEnd('…') } else { '--id "{0}" --exact' -f $Kimlik }
    $islem = AdarevaBaslat @{ FilePath = $Yol; ArgumentList = ('upgrade {0} --silent --accept-source-agreements --accept-package-agreements --disable-interactivity' -f $kim); NoNewWindow = $true; PassThru = $true; ErrorAction = 'Stop' }
    $null = $islem.Handle
    if (-not $islem.WaitForExit(1200000)) { try { $islem.Kill() } catch {}; return -1 }
    return [int]$islem.ExitCode
}

function AdarevaProgramDosyasi {
    param([string]$Ad)
    foreach ($kok in 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall') {
        foreach ($k in @(Get-ChildItem -LiteralPath $kok -ErrorAction SilentlyContinue)) {
            $u = Get-ItemProperty -LiteralPath $k.PSPath -ErrorAction SilentlyContinue
            if (-not $u -or -not $u.DisplayName) { continue }
            $bu = if ($Ad.EndsWith('…')) { ([string]$u.DisplayName).StartsWith($Ad.TrimEnd('…'), [StringComparison]::OrdinalIgnoreCase) } else { [string]$u.DisplayName -eq $Ad }
            if (-not $bu) { continue }
            $simge = ([string]$u.DisplayIcon -replace ',\s*-?\d+\s*$', '').Trim().Trim('"')
            if ($simge -like '*.exe' -and [IO.File]::Exists($simge)) { return $simge }
        }
    }
    return ''
}

function AdarevaAcikOlanlar {
    param([string]$Exe)
    if ($Exe) { Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { [string]$_.ExecutablePath -eq $Exe } }
}

function AdarevaKapat {
    param([string]$Exe, [bool]$Zorla)
    foreach ($i in @(AdarevaAcikOlanlar $Exe)) { & taskkill.exe /PID $i.ProcessId 2>$null | Out-Null }
    for ($n = 0; $n -lt 16; $n++) {
        if (@(AdarevaAcikOlanlar $Exe).Count -eq 0) { return $true }
        Start-Sleep -Milliseconds 500
    }
    if (-not $Zorla) { return $false }
    foreach ($i in @(AdarevaAcikOlanlar $Exe)) { Stop-Process -Id $i.ProcessId -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 1
    return (@(AdarevaAcikOlanlar $Exe).Count -eq 0)
}

function AdarevaYenidenAc {
    param([string]$Exe, [bool]$Yonetici)
    for ($n = 0; $n -lt 6; $n++) {
        if (@(AdarevaAcikOlanlar $Exe).Count -gt 0) { return $true }
        Start-Sleep -Milliseconds 500
    }
    if (-not [IO.File]::Exists($Exe)) { return $false }
    $korunan = @($env:ProgramFiles, ${env:ProgramFiles(x86)} | Where-Object { $_ -and $Exe.StartsWith($_.TrimEnd('\') + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -and -not $Exe.Contains('..') }).Count -gt 0
    try {
        if ($Yonetici -and $korunan) {
            $dosya = [regex]::Escape((Split-Path -Leaf $Exe))
            $gorev = $null
            foreach ($g in @(Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { [string]$_.State -ne 'Disabled' })) {
                $is = @($g.Actions | ForEach-Object { ('{0} {1}' -f $_.Execute, $_.Arguments).Trim() }) -join ' '
                if ($is -match "$dosya`"?$") { $gorev = $g; break }
            }
            $nasil = @{ FilePath = $Exe; WorkingDirectory = (Split-Path -Parent $Exe); ErrorAction = 'Stop' }
            if ($gorev) {
                Start-ScheduledTask -TaskPath $gorev.TaskPath -TaskName $gorev.TaskName -ErrorAction Stop
                for ($n = 0; $n -lt 16 -and @(AdarevaAcikOlanlar $Exe).Count -eq 0; $n++) { Start-Sleep -Milliseconds 500 }
                if (@(AdarevaAcikOlanlar $Exe).Count -eq 0) { AdarevaBaslat $nasil }
            }
            else { AdarevaBaslat $nasil }
        } else {
            & explorer.exe $Exe
        }
    } catch { return $false }
    for ($n = 0; $n -lt 20; $n++) {
        if (@(AdarevaAcikOlanlar $Exe).Count -gt 0) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

function AdarevaProgramGuncelle {
    param([string]$Winget, $Paket)
    $hwinfo = ($Paket.Kimlik -eq $AdarevaHwinfo)
    $exe = AdarevaProgramDosyasi $Paket.Ad
    if (-not $exe -and $hwinfo) { $exe = [string](Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { [string]$_.ExecutablePath -match '\\HWiNFO(64|32)\.exe$' } | Select-Object -First 1).ExecutablePath }
    $acik = @(AdarevaAcikOlanlar $exe)
    $kapat = $hwinfo
    $kapattik = $false
    $ini = if ($hwinfo -and $exe) { [IO.Path]::ChangeExtension($exe, '.INI') } else { '' }
    $iniEski = if ($ini -and [IO.File]::Exists($ini)) { [IO.File]::ReadAllText($ini) } else { $null }
    for ($deneme = 0; $deneme -lt 2; $deneme++) {
        if ($kapat -and $acik.Count -gt 0) {
            if (-not (AdarevaKapat $exe $hwinfo)) { return 'kapanmadi' }
            $kapattik = $true
        }
        $kod = AdarevaWinget $Winget $Paket.Kimlik
        $ne = [string]$AdarevaWingetKodu[[string]$kod]
        if (-not $ne) { $ne = 'olmadi' }
        if ($ne -eq 'acik' -and ($kapattik -or $acik.Count -eq 0)) { $ne = 'olmadi' }
        if ($ne -eq 'olmadi' -and $acik.Count -gt 0 -and -not $kapattik) { $ne = 'acik' }
        if ($ne -ne 'yeni') { Bilgi ('{0}: winget 0x{1:X8}' -f $Paket.Ad, $kod) }
        if ($ne -ne 'acik' -or $AdarevaAd -ne 'duzeltme') { break }
        $kapat = $true
    }
    if ($kod -in -1978334967, -1978334966, -1978334965) { $BKM.YenidenBaslat = $true }
    if ($null -ne $iniEski -and [IO.File]::Exists($ini) -and [IO.File]::ReadAllText($ini) -ne $iniEski) { try { [IO.File]::WriteAllText($ini, $iniEski) } catch {} }
    if ($acik.Count -gt 0 -and -not (AdarevaYenidenAc $exe $hwinfo)) {
        if ($hwinfo) { Uyari 'HWiNFO yeniden açılamadı: kendin aç, o açılana kadar telefona sensör verisi gitmez.' }
        else { Bilgi ('{0} güncelleme için kapandı; yeniden açılamadı.' -f $Paket.Ad) }
    }
    return $ne
}

function ProgramGuncellemeAdimi {
    if ($BKM.InternetYok) { Bilgi 'İnternet bağlantısı olmadığı için program güncellemeleri atlandı.'; return }
    Bilgi 'Güncellenebilecek programlar aranıyor (winget)...'
    $liste = WingetListesi
    if ($liste.Durum -eq 'winget-yok') {
        Bilgi 'winget bulunamadı; program güncellemeleri atlandı.'
        Oner "Microsoft Store'dan 'Uygulama Yükleyicisi' (App Installer) uygulamasını yükleyip güncelle; sonraki bakımda programlar da güncellenir."
        return
    }
    if ($liste.Durum -ne 'tamam') { Uyari 'winget güncellenebilir programları listeleyemedi; program güncellemeleri atlandı.'; return }
    $paketler = @($liste.Paketler)
    if ($paketler.Count -eq 0) { Tamam 'Yüklü programlar güncel (winget).'; return }
    $yol = [string](AdarevaWingetBul).Source
    Bilgi ('{0} programın yenisi görünüyor: {1}' -f $paketler.Count, (@($paketler | ForEach-Object { $_.Ad }) -join ', '))
    Bilgi 'Güncellenen programlar kısa süre kapanabilir.'
    $sonuc = @{ yeni = @(); kendi = @(); elle = @(); acik = @(); kapanmadi = @(); olmadi = @() }
    $sonSaat = (Get-Date).AddMinutes(60)
    $no = 0
    foreach ($p in $paketler) {
        if (AdarevaDurMu) { break }
        if ((Get-Date) -gt $sonSaat) { Uyari 'Program güncellemeleri 60 dakikada bitmediği için durduruldu.'; break }
        $no++
        Bilgi ('{0}/{1}: {2} güncelleniyor...' -f $no, $paketler.Count, $p.Ad)
        try { $ne = AdarevaProgramGuncelle $yol $p } catch { Bilgi ('{0}: {1}' -f $p.Ad, $_.Exception.Message); $ne = 'olmadi' }
        $sonuc[[string]$ne] += $p.Ad
    }
    if ($sonuc.yeni.Count -gt 0) { Tamam ('{0} program güncellendi: {1}.' -f $sonuc.yeni.Count, ($sonuc.yeni -join ', ')) }
    if ($sonuc.kendi.Count -gt 0) { Bilgi ('Kendi kendini güncelleyenler atlandı: {0}.' -f ($sonuc.kendi -join ', ')) }
    if ($sonuc.yeni.Count -eq 0 -and $sonuc.kendi.Count -eq $paketler.Count) { Tamam 'Yüklü programlar güncel (winget).' }
    if ($sonuc.acik.Count -gt 0) {
        Uyari ('{0} program açık olduğu için güncellenemedi: {1}.' -f $sonuc.acik.Count, ($sonuc.acik -join ', '))
        Oner 'Açık olduğu için kalan programlar: Bakım penceresinde Programları güncelle işini yeniden çalıştır.'
    }
    if ($sonuc.kapanmadi.Count -gt 0) { Uyari ('{0} kapanmadı, güncellenemedi: kaydedilmemiş bir işin olabilir. Kendin kapatıp yeniden dene.' -f ($sonuc.kapanmadi -join ', ')) }
    if ($sonuc.elle.Count -gt 0) { Oner ("Kendi menüsünden güncelle: {0}. Sitesindeki dosya Windows'un kaydına uymadığı için güvenlik gereği kurulmadı." -f ($sonuc.elle -join ', ')) }
    if ($sonuc.olmadi.Count -gt 0) {
        Uyari ('{0} program güncellenemedi: {1}.' -f $sonuc.olmadi.Count, ($sonuc.olmadi -join ', '))
        Oner 'Güncellenemeyen program açıksa kapatıp yeniden dene; olmazsa kendi menüsünden güncelle ya da sitesinden indirip üzerine kur.'
    }
}

function AdarevaDenetim {
    $konsolKullanicisi = [string]$SistemCS.UserName
    $calisanHesap = '{0}\{1}' -f $env:USERDOMAIN, $env:USERNAME
    if ($konsolKullanicisi -and ($konsolKullanicisi -ne $calisanHesap)) {
        Uyari "Bakım '$calisanHesap' hesabıyla çalışıyor, oturum ise '$konsolKullanicisi' hesabına ait. Kişisel ayarlar ve tarayıcı önbelleği '$calisanHesap' için uygulanır."
    }
    if (YenidenBaslatmaBekliyor) { Uyari 'Yarım kalmış bir güncelleme yeniden başlatma bekliyor; bazı onarımlar yeniden başlatınca tamamlanır.' }
    if (-not (PrizdeMi)) { Uyari 'Dizüstü bilgisayar pille çalışıyor; uzun işler için şarj aletini tak.' }
}

function AdarevaDokumKaydi {
    OrijinalleriYukle
    RegYaz 'HKLM:\SYSTEM\CurrentControlSet\Control\CrashControl' 'CrashDumpEnabled' 7
    OrijinalleriKaydet
    Tamam 'Mavi ekran döküm kaydı açıldı (Windows varsayılanı). Bilgisayar bir sonraki yeniden başlatılışında devreye girer.'
}

function AdarevaAgSifirla {
    DnsTemizle
    & netsh.exe winsock reset | Out-Null
    if ($LASTEXITCODE -eq 0) { Tamam 'Winsock sıfırlandı.' } else { Uyari 'Winsock sıfırlanamadı.' }
    & netsh.exe int ip reset (Join-Path $BKM.Klasor 'ipv4-sifirlama.log') | Out-Null
    & netsh.exe int ipv6 reset (Join-Path $BKM.Klasor 'ipv6-sifirlama.log') | Out-Null
    Tamam 'TCP/IP (IPv4 ve IPv6) ayarları sıfırlandı.'
    & netsh.exe winhttp reset proxy | Out-Null
    Tamam 'Sistem proxy ayarı sıfırlandı.'
    $BKM.YenidenBaslat = $true
    Oner 'Yeniden başlattıktan sonra hâlâ internet yoksa modemi 30 saniye kapatıp aç; sorun sürerse Ayarlar > Ağ ve İnternet > Gelişmiş ağ ayarları > Ağ sıfırlama seçeneğini dene.'
}

function AdarevaUpdateSifirla {
    if (Get-Process -Name TiWorker -ErrorAction SilentlyContinue) { Uyari 'Şu anda güncelleme kuruluyor; Windows Update sıfırlanmadı. Bitince yeniden dene.'; return }
    HizmetleriOnar
    WindowsUpdateSifirla
}

function AdarevaGolgelendirici {
    $ADAREVA.Evet = $true
    try { GolgelendiriciOnbellegi } finally { $ADAREVA.Evet = $false }
}

function AdarevaGeriAl {
    OrijinalleriYukle
    if ($BKM.Orijinal.Count -eq 0) { Bilgi 'Değiştirilmiş kayıtlı bir ayar bulunamadı.'; return }
    $toplam = $BKM.Orijinal.Count
    $kalan = @{}
    foreach ($kayit in @($BKM.Orijinal.Values)) {
        try {
            KaydiGeriYukle $kayit
        } catch {
            $kalan[[string]$kayit.Anahtar] = $kayit
            Bilgi ('Geri alınamadı: {0} ({1})' -f $kayit.Anahtar, $_.Exception.Message)
        }
    }
    AnlikUygula
    $yeniAd = 'orijinal-ayarlar.geri-alindi-{0}.json' -f (Get-Date -Format 'yyyyMMdd-HHmmss')
    Rename-Item -LiteralPath $OrijinalDosya -NewName $yeniAd -ErrorAction SilentlyContinue
    $BKM.Orijinal = $kalan
    if ($kalan.Count -gt 0) {
        OrijinalleriKaydet
        Uyari ('{0} ayar geri alınamadı (ayrıntılar günlükte). Bunlar saklandı; sorunu giderince (ör. prize takınca) yeniden dene.' -f $kalan.Count)
        Tamam ('Diğer {0} ayar, bakımdan önceki hâline döndürüldü.' -f ($toplam - $kalan.Count))
    } else {
        Tamam ('{0} ayar, bakımdan önceki hâline döndürüldü.' -f $toplam)
    }
    $BKM.YenidenBaslat = $true
}

function AdarevaAdi {
    param([string]$Ad = [string]$AdarevaAd)
    switch ($Ad) {
        'secilen-isler'  { return 'Seçilen işler' }
        'sorun-giderme'  { return 'Sorun giderme' }
        'duzeltme'       { return 'Düzeltmeler' }
    }
    $simdiki = $BKM.IslemAdi
    $BKM.IslemAdi = $Ad
    try { return (IslemAdiYazi) } finally { $BKM.IslemAdi = $simdiki }
}

function AdarevaSecili { param([string]$Is) return ($AdarevaIsler -contains $Is) }

function AdarevaPlani {
    $plan = [System.Collections.Generic.List[object]]::new()
    if (AdarevaSecili 'geri-al') {
        $plan.Add(@{ No = @('geri-al'); Ad = 'Ayarları geri alma'; Is = { AdarevaGeriAl } })
        return $plan
    }
    $ayar = @{ GeriDonusum = $false; WindowsOld = (AdarevaSecili 'windows-old'); DiskPlanla = (AdarevaSecili 'disk-onar'); Virus = $false
               Guc = ((AdarevaSecili 'guc') -and -not $Dizustu); GucModu = ((AdarevaSecili 'guc') -and $Dizustu); Oyun = (AdarevaSecili 'oyun-modu'); Hags = (AdarevaSecili 'hags')
               Pencereli = (AdarevaSecili 'pencereli'); Fare = (AdarevaSecili 'fare'); Menu = (AdarevaSecili 'menu'); GorselGeri = (AdarevaSecili 'gorsel')
               HizliBaslangic = (AdarevaSecili 'hizli-baslangic'); Oneriler = (AdarevaSecili 'oneriler'); Depolama = (AdarevaSecili 'depolama'); Programlar = $false; Cerezler = $false }
    $ADAREVA.Ayar = $ayar
    $ayarlar = @('guc', 'oyun-modu', 'hags', 'pencereli', 'fare', 'menu', 'gorsel', 'hizli-baslangic', 'oneriler', 'depolama')
    $ayarVar = @($ayarlar | Where-Object { AdarevaSecili $_ }).Count -gt 0
    $degistiren = $ayarVar -or @(@('dokum', 'dism', 'sfc', 'winsxs', 'ag-sifirla', 'update-sifirla') | Where-Object { AdarevaSecili $_ }).Count -gt 0

    if ($degistiren) { $plan.Add(@{ Ad = 'Geri yükleme noktası'; Is = {
        if (-not (GeriYuklemeNoktasi)) { Bilgi 'Bakım geri yükleme noktası olmadan sürüyor; değişen ayarlar yine de Bakım penceresinden geri alınabilir.' }
    } }) }
    if (AdarevaSecili 'saglik')    { $plan.Add(@{ No = @('saglik'); Ad = 'Sağlık raporu (bakım öncesi durum)'; Is = { SaglikRaporu } }) }
    if (AdarevaSecili 'cokme')     { $plan.Add(@{ No = @('cokme'); Ad = 'Çökme analizi'; Is = { CokmeAnalizi } }) }
    if (AdarevaSecili 'internet')  { $plan.Add(@{ No = @('internet'); Ad = 'İnternet bağlantısı denetimi'; Is = { AgDenetimAdimi } }) }
    if (AdarevaSecili 'gecici')    { $plan.Add(@{ No = @('gecici'); Ad = 'Geçici dosyalar'; Is = { GeciciDosyalariTemizle } }) }
    if ((AdarevaSecili 'tarayici') -or (AdarevaSecili 'cerez')) {
        $plan.Add(@{ No = @('tarayici', 'cerez'); Ad = (TarayiciAdimAdi (AdarevaSecili 'cerez')); Is = { TarayiciOnbellekleri (AdarevaSecili 'cerez') } })
    }
    if (AdarevaSecili 'baslatici') { $plan.Add(@{ No = @('baslatici'); Ad = 'Oyun başlatıcı ve Discord önbellekleri'; Is = { OyunBaslaticiOnbellekleri } }) }
    if (AdarevaSecili 'update-onbellek') { $plan.Add(@{ No = @('update-onbellek'); Ad = 'Windows Update indirme önbelleği'; Is = { WUOnbellegiTemizle } }) }
    if ((AdarevaSecili 'disk') -or (AdarevaSecili 'windows-old')) { $plan.Add(@{ No = @('disk', 'windows-old'); Ad = 'Disk Temizleme'; Is = { DiskTemizleme $ADAREVA.Ayar.WindowsOld } }) }
    if (AdarevaSecili 'cop')       { $plan.Add(@{ No = @('cop'); Ad = 'Geri Dönüşüm Kutusu'; Is = { GeriDonusumKutusu } }) }
    if (AdarevaSecili 'hizmet')    { $plan.Add(@{ No = @('hizmet'); Ad = 'Sistem hizmetleri ve saat'; Is = { HizmetleriOnar; SaatEsitle } }) }
    if (AdarevaSecili 'update')    { $plan.Add(@{ No = @('update'); Ad = 'Windows Update denetimi (sorun varsa onarım)'; Is = { WindowsUpdateAdimi } }) }
    if (AdarevaSecili 'update-sifirla') { $plan.Add(@{ No = @('update-sifirla'); Ad = 'Windows Update sıfırlama'; Is = { AdarevaUpdateSifirla } }) }
    if (AdarevaSecili 'dism')      { $plan.Add(@{ No = @('dism'); Ad = 'Windows görüntüsü onarımı (DISM)'; Yuzde = $true; Is = { DismOnar } }) }
    if (AdarevaSecili 'sfc')       { $plan.Add(@{ No = @('sfc'); Ad = 'Sistem dosyası onarımı (SFC)'; Yuzde = $true; Is = { SfcCalistir } }) }
    if (AdarevaSecili 'winsxs')    { $plan.Add(@{ No = @('winsxs'); Ad = 'Eski güncelleme bileşenleri (WinSxS)'; Yuzde = $true; Is = { BilesenTemizligi } }) }
    if (AdarevaSecili 'chkdsk')    { $plan.Add(@{ No = @('chkdsk', 'disk-onar'); Ad = 'Disk denetimi (CHKDSK)'; Yuzde = $true; Is = { DiskleriDenetle $ADAREVA.Ayar.DiskPlanla } }) }
    if ($ayarVar)               { $plan.Add(@{ No = $ayarlar; Ad = 'Oyun, güç ve gizlilik ayarları'; Is = { AyarlariUygula $ADAREVA.Ayar } }) }
    if (AdarevaSecili 'dokum')     { $plan.Add(@{ No = @('dokum'); Ad = 'Mavi ekran döküm kaydı'; Is = { AdarevaDokumKaydi } }) }
    if (AdarevaSecili 'programlar') { $plan.Add(@{ No = @('programlar'); Ad = 'Programların güncellenmesi (winget)'; Is = { ProgramGuncellemeAdimi } }) }
    if (AdarevaSecili 'surucu')    { $plan.Add(@{ No = @('surucu'); Ad = 'Sürücü optimizasyonu (TRIM / birleştirme)'; Yuzde = $true; Is = { SuruculeriOptimizeEt } }) }
    if (AdarevaSecili 'golge')     { $plan.Add(@{ No = @('golge'); Ad = 'Gölgelendirici önbelleği'; Is = { AdarevaGolgelendirici } }) }
    if (AdarevaSecili 'arama')     { $plan.Add(@{ No = @('arama'); Ad = 'Arama dizini'; Is = { AramaDiziniSifirla } }) }
    if (AdarevaSecili 'yazici')    { $plan.Add(@{ No = @('yazici'); Ad = 'Yazıcı kuyruğu'; Is = { YaziciKuyrugu } }) }
    if (AdarevaSecili 'son')       { $plan.Add(@{ No = @('son'); Ad = 'DNS ve simge önbelleği'; Is = { DnsTemizle; SimgeOnbellegi } }) }
    if (AdarevaSecili 'ag-sifirla') { $plan.Add(@{ No = @('ag-sifirla'); Ad = 'Ağ ayarlarını sıfırlama'; Is = { AdarevaAgSifirla } }) }
    if (AdarevaSecili 'virus')     { $plan.Add(@{ No = @('virus'); Ad = 'Virüs taraması (bütün diskler)'; Is = { DefenderTara } }) }
    return $plan
}

function AdarevaIzYaz {
    param([bool]$Tamam)
    $iz = [ordered]@{ tamam = $Tamam; isler = @($ADAREVA.Isler) }
    try { [IO.File]::WriteAllText((Join-Path $BKM.Klasor 'adareva.json'), (ConvertTo-Json -InputObject $iz -Compress), (New-Object System.Text.UTF8Encoding $false)) } catch {}
}

function AdarevaAdimlari {
    param($Plan)
    $ADAREVA.Adimlar = @($Plan | ForEach-Object { [string]$_.Ad })
    $no = 0
    foreach ($adim in $Plan) {
        if (AdarevaDurMu) { $ADAREVA.Durduruldu = $true; break }
        $no++
        $ADAREVA.Adim = $no
        $ADAREVA.AdimBasi = AdarevaSimdi
        $ADAREVA.Yuzdeli = [bool]$adim.Yuzde
        $ADAREVA.CiktiBasi = AdarevaCiktiBoyu
        $ADAREVA.Satir = ''
        $ADAREVA.Is = [string]@($adim.No)[0]
        AdarevaYaz
        Baslik ('[{0}/{1}] {2}' -f $no, $ADAREVA.Adimlar.Count, $adim.Ad)
        $adimBasi = Get-Date
        $yapildi = $true
        try { & $adim.Is }
        catch {
            $yapildi = $false
            Uyari ('{0} adımında beklenmeyen hata: {1}' -f $adim.Ad, $_.Exception.Message)
        }
        if ($adim.No -contains 'virus' -and -not $ADAREVA.Tarandi) { $yapildi = $false }
        if ($yapildi) {
            $ADAREVA.Isler += @($adim.No | Where-Object { $_ -and (AdarevaSecili $_) })
            AdarevaIzYaz $false
        }
        Yaz ('        Süre: {0:hh\:mm\:ss}' -f ((Get-Date) - $adimBasi))
    }
    $ADAREVA.Is = ''
    if (AdarevaDurMu) { $ADAREVA.Durduruldu = $true }
    if ($ADAREVA.Durduruldu) {
        Uyari ('Bakım durduruldu; {0} işten {1} tanesi yapıldı.' -f $ADAREVA.Adimlar.Count, $no)
    }
    AdarevaIzYaz (-not $ADAREVA.Durduruldu)
    $ADAREVA.Yuzdeli = $false
}

$AdarevaRaporlar = Join-Path $RaporKok 'Raporlar'
$AdarevaYedekler = Join-Path $RaporKok 'Yedekler'
$AdarevaKlasorAdi = '^(\d{4}-\d{2}-\d{2})_(\d{2})-(\d{2})-\d{2}_([a-z-]+)$'

$AdarevaAracYedegi = ${function:KayitDefteriYedegi}
function KayitDefteriYedegi {
    $klasor = $BKM.Klasor
    $BKM.Klasor = Join-Path $AdarevaYedekler (Split-Path -Leaf $klasor)
    try { & $AdarevaAracYedegi } finally { $BKM.Klasor = $klasor }
}

function AdarevaOku {
    param([string]$Dosya)
    try { return [IO.File]::ReadAllText($Dosya).Trim() } catch { return '' }
}

function AdarevaMetinYaz {
    param([string]$Dosya, [string]$Metin)
    [IO.File]::WriteAllText($Dosya, $Metin, (New-Object System.Text.UTF8Encoding $true))
}

function AdarevaBolumler {
    param([string]$Klasor)
    $hepsi = [System.Collections.Generic.List[object]]::new()
    $hepsi.Add(@('SAĞLIK RAPORU', (AdarevaOku (Join-Path $Klasor 'saglik-raporu.txt'))))
    $hepsi.Add(@('ÇÖKME ANALİZİ', (AdarevaOku (Join-Path $Klasor 'cokme-analizi.txt'))))
    $sfc = @((AdarevaOku (Join-Path $Klasor 'sfc-ayrintilar.txt')) -split "`r?`n" | Where-Object { $_ -notmatch '\[SR\] (Verifying \d+ components?|Beginning Verify and Repair transaction|Verify complete|Repairing 0 components|Repair complete)\s*$' })
    $hepsi.Add(@('SİSTEM DOSYALARI (SFC)', ($sfc -join "`r`n").Trim()))
    foreach ($g in @(@('WINDOWS GÖRÜNTÜSÜ (DISM): HATA VE UYARILAR', 'dism-onarim.log'), @('ESKİ BİLEŞENLER (DISM): HATA VE UYARILAR', 'dism-bilesen-temizligi.log'))) {
        $satirlar = @((AdarevaOku (Join-Path $Klasor $g[1])) -split "`r?`n" | Where-Object { $_ -match ', (Error|Warning) ' })
        $hepsi.Add(@($g[0], (@($satirlar | Select-Object -Last 60) -join "`r`n")))
    }
    $hepsi.Add(@('AĞ SIFIRLAMA', ((@('ipv4-sifirlama.log', 'ipv6-sifirlama.log') | ForEach-Object { AdarevaOku (Join-Path $Klasor $_) }) -join "`r`n").Trim()))
    $bilinen = @('ozet.txt', 'saglik-raporu.txt', 'cokme-analizi.txt', 'sfc-ayrintilar.txt', 'islem-gunlugu.txt')
    foreach ($f in @(Get-ChildItem -LiteralPath $Klasor -File -Filter '*.txt' -ErrorAction SilentlyContinue | Where-Object { $bilinen -notcontains $_.Name } | Sort-Object Name)) {
        $hepsi.Add(@($f.BaseName, (AdarevaOku $f.FullName)))
    }
    $hepsi.Add(@('İŞLEM GÜNLÜĞÜ', (AdarevaOku (Join-Path $Klasor 'islem-gunlugu.txt'))))
    $m = New-Object System.Text.StringBuilder
    foreach ($b in $hepsi) {
        if ($b[1]) { [void]$m.Append("`r`n`r`n==================== $($b[0]) ====================`r`n`r`n").Append($b[1]) }
    }
    return $m.Append("`r`n").ToString()
}

$AdarevaBasliklar = @('YAPILANLAR|DONE', 'UYARILAR|WARNINGS', 'ÖNERİLER|ADVICE')

function AdarevaTekMetin {
    param([string]$Klasor, [string]$Ozet)
    $ad = Split-Path -Leaf $Klasor
    $p = [regex]::Match($ad, $AdarevaKlasorAdi)
    if (-not $p.Success) { return '' }
    try {
        New-Item -ItemType Directory -Path $AdarevaRaporlar -Force -ErrorAction Stop | Out-Null
        $taban = '{0} {1}.{2} {3}' -f $p.Groups[1].Value, $p.Groups[2].Value, $p.Groups[3].Value, (AdarevaAdi $p.Groups[4].Value)
        $dosyaAdi = "$taban.txt"
        for ($n = 2; [IO.File]::Exists((Join-Path $AdarevaRaporlar $dosyaAdi)); $n++) { $dosyaAdi = "$taban ($n).txt" }
        $dosya = Join-Path $AdarevaRaporlar $dosyaAdi
        $bolumler = AdarevaBolumler $Klasor
        $yedek = Join-Path $Klasor 'kayit-defteri-yedegi'
        if (Test-Path -LiteralPath $yedek) {
            $yeni = Join-Path $AdarevaYedekler $ad
            New-Item -ItemType Directory -Path $yeni -Force -ErrorAction Stop | Out-Null
            Move-Item -LiteralPath $yedek -Destination $yeni -ErrorAction Stop
            $Ozet = $Ozet.Replace($yedek, (Join-Path $yeni 'kayit-defteri-yedegi'))
        }
        $pil = Join-Path $Klasor 'pil-raporu.html'
        if (Test-Path -LiteralPath $pil) {
            $pilAdi = $dosyaAdi -replace '\.txt$', ' - pil.html'
            Move-Item -LiteralPath $pil -Destination (Join-Path $AdarevaRaporlar $pilAdi) -Force -ErrorAction Stop
            $bolumler = $bolumler.Replace('pil-raporu.html', $pilAdi)
        }
        AdarevaMetinYaz $dosya ($Ozet.TrimEnd() + $bolumler)
        $say = { param($Baslik) $e = [regex]::Match($Ozet, "(?m)^(?:$Baslik) \((\d+)\)"); if ($e.Success) { [int]$e.Groups[1].Value } else { 0 } }
        $iz = AdarevaOku (Join-Path $Klasor 'adareva.json')
        if (-not $iz.StartsWith('{')) { $iz = '{"tamam":false,"isler":[]}' }
        $sayi = if ($Ozet -match "(?m)^(?:$($AdarevaBasliklar[0])) \(") { '[{0},{1},{2}]' -f (& $say $AdarevaBasliklar[0]), (& $say $AdarevaBasliklar[1]), (& $say $AdarevaBasliklar[2]) } else { 'null' }
        $satir = '{{"ad":"{0}","rapor":"{1}","sayi":{2},{3}' -f $ad, $dosyaAdi, $sayi, $iz.Substring(1)
        [IO.File]::AppendAllText((Join-Path $RaporKok 'adareva-gecmis.jsonl'), $satir + "`n", (New-Object System.Text.UTF8Encoding $false))
        Remove-Item -LiteralPath $Klasor -Recurse -Force -ErrorAction SilentlyContinue
        $ADAREVA.Bolumler = $bolumler
        return $dosya
    } catch {
        Yaz ('Rapor tek metin yapılamadı: {0}' -f $_.Exception.Message)
        return ''
    }
}

function AdarevaEskileriTopla {
    foreach ($k in @(Get-ChildItem -LiteralPath $RaporKok -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -match $AdarevaKlasorAdi -and $_.FullName -ne $BKM.Klasor -and (Test-Path -LiteralPath (Join-Path $_.FullName 'adareva.json')) })) {
        $ozet = AdarevaOku (Join-Path $k.FullName 'ozet.txt')
        if ($ozet) { $ozet = (@($ozet -split "`r?`n" | Where-Object { -not $_.StartsWith('Ayrıntılı raporlar ve işlem günlüğü:') }) -join "`r`n") }
        else {
            $ne = if ((AdarevaOku (Join-Path $k.FullName 'adareva.json')) -match '"tamam":true') { 'Bu bakım tamamlandı ama özeti yazılamamış; yapılanlar işlem günlüğünde.' }
                  else { 'Bu bakım yarıda kaldı: bilgisayar kapanmış ya da bakım dışarıdan sonlandırılmış.' }
            $ozet = "Adareva Bakım`r`nİşlem: {0}`r`n{1}" -f (AdarevaAdi ([regex]::Match($k.Name, $AdarevaKlasorAdi).Groups[4].Value)), $ne
        }
        [void](AdarevaTekMetin $k.FullName $ozet)
    }
}

function AdarevaOzet {
    $gerekli = [bool]$BKM.YenidenBaslat
    $m = [System.Collections.Generic.List[string]]::new()
    $m.Add(('Adareva Bakım - {0} (Windows Bakım Aracı v{1})' -f $ADAREVA.BitisSaati, $AracSurumu))
    $m.Add(('Bilgisayar: {0}' -f $env:COMPUTERNAME))
    $m.Add(('İşlem: {0}' -f (AdarevaAdi)))
    $m.Add(('Toplam süre: {0}' -f $ADAREVA.Sure))
    if ($ADAREVA.Acilan -gt 0) { $m.Add(('{0} sürücüsünde açılan toplam yer: {1}' -f $env:SystemDrive, (BoyutYaz $ADAREVA.Acilan))) }
    $bitis = ''
    if ($ADAREVA.Bitis) { $bitis = $ADAREVA.Bitis }
    elseif ($ADAREVA.Durduruldu) { $bitis = 'Bakım yarıda durduruldu; bilgisayar açık kaldı.' }
    elseif ($AdarevaBitis -eq 'kapat') { $bitis = 'Bitince: başta seçildiği gibi bilgisayar kapatılıyor.' }
    elseif ($AdarevaBitis -eq 'yeniden' -and $gerekli) { $bitis = 'Bitince: yeniden başlatma gerekti; başta seçildiği gibi bilgisayar yeniden başlatılıyor.' }
    elseif ($AdarevaBitis -eq 'yeniden') { $bitis = 'Bitince: yeniden başlatma gerekmedi; bilgisayar açık kaldı.' }
    elseif ($gerekli) { $bitis = 'YENİDEN BAŞLATMA GEREKİYOR: bazı değişiklikler bilgisayar yeniden başlatılınca tamamlanır (Başlat > Güç > Yeniden başlat).' }
    if ($bitis) { $m.Add($bitis) }
    if ($gerekli -and $CiftOnyukleme -and $AdarevaBitis -ne 'yeniden') { $m.Add("Çift önyükleme: bekleyen işlemlerin tamamlanması için bir sonraki açılışta Windows'u seç.") }
    if ($BKM.DonanimOzeti) {
        $m.Add('')
        foreach ($x in @($BKM.DonanimOzeti)) { $m.Add([string]$x) }
    }
    foreach ($bolum in @(@('UYARILAR', $BKM.Uyarilar, '!'), @('ÖNERİLER', $BKM.Oneriler, '>'), @('YAPILANLAR', $BKM.Yapilanlar, '+'))) {
        if ($bolum[0] -ne 'YAPILANLAR' -and $bolum[1].Count -eq 0) { continue }
        $m.Add('')
        $m.Add(('{0} ({1})' -f $bolum[0], $bolum[1].Count))
        foreach ($x in $bolum[1]) {
            $son = ''
            if ($bolum[0] -ne 'YAPILANLAR' -and $ADAREVA.Satirlar[[string]$x].Zaman) { $son = ' (en son: {0:dd.MM.yyyy HH:mm})' -f [DateTimeOffset]::FromUnixTimeSeconds($ADAREVA.Satirlar[[string]$x].Zaman).LocalDateTime }
            $m.Add(('  {0} {1}{2}' -f $bolum[2], $x, $son))
        }
    }
    return ($m -join "`r`n")
}

function AdarevaRaporla {
    for ($i = 0; $i -lt $BKM.Yapilanlar.Count; $i++) { $BKM.Yapilanlar[$i] = $BKM.Yapilanlar[$i] -replace '^(Sağlık raporu|Çökme analizi) kaydedildi: .*$', '$1 hazırlandı.' }
    if ($null -ne $BKM.BosAlanOnce) { $ADAREVA.Acilan = [math]::Max([double]0, (BosAlan) - $BKM.BosAlanOnce) }
    $ADAREVA.BitisSaati = Get-Date -Format 'dd.MM.yyyy HH:mm'
    $ADAREVA.Sure = '{0:hh\:mm\:ss}' -f ((Get-Date) - $BKM.Baslangic)
    $ozet = AdarevaOzet
    $ADAREVA.Rapor = [string](AdarevaTekMetin $BKM.Klasor $ozet)
    if ($ADAREVA.Rapor) {
        $BKM.Klasor = ''
        $BKM.Gunluk = ''
        $metin = $ozet + $ADAREVA.Bolumler
        $ADAREVA.Masaustu = [string](SonucuMasaustuneYaz @($metin.TrimEnd()))
        $bolumler = $ADAREVA.Bolumler
        AdarevaEskileriTopla
        $ADAREVA.Bolumler = $bolumler
    } else {
        $dosya = Join-Path $BKM.Klasor 'ozet.txt'
        try { AdarevaMetinYaz $dosya $ozet; $ADAREVA.Rapor = $dosya } catch {}
        $ADAREVA.Masaustu = [string](SonucuMasaustuneYaz @($ozet))
    }
}

function AdarevaNot {
    param([string]$Not)
    $ADAREVA.Bitis = $Not
    Yaz $Not
    if ($ADAREVA.Bolumler) { $ADAREVA.Bolumler = "{0}`r`n[{1}] {2}`r`n" -f $ADAREVA.Bolumler.TrimEnd(), (Get-Date -Format 'HH:mm:ss'), $Not }
    $metin = (AdarevaOzet).TrimEnd() + $ADAREVA.Bolumler
    if ($ADAREVA.Rapor) { try { AdarevaMetinYaz $ADAREVA.Rapor $metin } catch {} }
    if ($ADAREVA.Masaustu) { try { AdarevaYerineYaz $ADAREVA.Masaustu $metin } catch {} }
}

function AdarevaBitisi {
    param([string]$Tur)
    $yeniden = ($Tur -eq 'yeniden')
    if ($yeniden) {
        if ($CiftOnyukleme) {
            & bcdedit.exe /set '{fwbootmgr}' bootsequence '{bootmgr}' 2>$null | Out-Null
        }
        & shutdown.exe /r /t 120 /c 'Bakım tamamlandı. Bilgisayar 2 dakika içinde yeniden başlatılacak.' 2>$null | Out-Null
    } else {
        & shutdown.exe /s /t 120 /c 'Bakım tamamlandı. Bilgisayar 2 dakika içinde kapatılacak.' 2>$null | Out-Null
    }
    if ($LASTEXITCODE -ne 0) {
        if ($yeniden) {
            if ($CiftOnyukleme) { & bcdedit.exe /deletevalue '{fwbootmgr}' bootsequence 2>$null | Out-Null }
            AdarevaNot 'Bilgisayar yeniden başlatılamadı; Başlat > Güç > Yeniden başlat ile kendin yeniden başlat.'
        } else {
            AdarevaNot 'Bilgisayar kapatılamadı; Başlat > Güç > Kapat ile kendin kapatabilirsin.'
        }
        return
    }
    $ADAREVA.Durum = 'sayiyor'
    $bitis = (Get-Date).AddSeconds(118)
    while ((Get-Date) -lt $bitis) {
        $kalan = [int][math]::Ceiling(($bitis - (Get-Date)).TotalSeconds)
        if ($kalan -ne $ADAREVA.Kalan) { $ADAREVA.Kalan = $kalan; AdarevaYaz }
        if (AdarevaDurMu) {
            & shutdown.exe /a 2>$null | Out-Null
            $ADAREVA.Kalan = -1
            if ($yeniden) {
                if ($CiftOnyukleme) { & bcdedit.exe /deletevalue '{fwbootmgr}' bootsequence 2>$null | Out-Null }
                AdarevaNot 'Yeniden başlatmadan vazgeçildi; uygun bir zamanda Başlat > Güç > Yeniden başlat ile yeniden başlat.'
            } else {
                AdarevaNot 'Kapatmadan vazgeçildi; bilgisayar açık kaldı.'
            }
            return
        }
        Start-Sleep -Milliseconds 250
    }
    $ADAREVA.Kalan = -1
}

New-Item -ItemType Directory -Path $RaporKok -Force -ErrorAction SilentlyContinue | Out-Null
$AdarevaKilit = $null
for ($i = 0; $i -lt 5 -and -not $AdarevaKilit; $i++) {
    try { $AdarevaKilit = [IO.File]::Open((Join-Path $RaporKok 'adareva-bakim.kilit'), 'OpenOrCreate', 'ReadWrite', 'None') } catch { Start-Sleep -Milliseconds 200 }
}
if (-not $AdarevaKilit) { exit 3 }
$AdarevaCikis = 0
try {
    YeniOturum ([string]$AdarevaAd)
    $BKM.OtoMod = $true
    $BKM.BitisSecimi = [string]$AdarevaBitis
    $BKM.CokmeAnaliziSirada = (AdarevaSecili 'cokme')
    $BKM.BosAlanOnce = BosAlan
    UykuyuEngelle $true
    $AdarevaPlan = @(AdarevaPlani)
    AdarevaDenetim
    AdarevaAdimlari $AdarevaPlan
    try { AdarevaRaporla }
    catch {
        Yaz ('Raporun özeti yazılamadı: {0} (satır {1})' -f $_.Exception.Message, $_.InvocationInfo.ScriptLineNumber)
        $ADAREVA.Rapor = [string](AdarevaTekMetin $BKM.Klasor ("Adareva Bakım`r`nİşlem: {0}`r`nBu bakım tamamlandı ama özeti yazılamadı; yapılanlar işlem günlüğünde." -f (AdarevaAdi)))
        if ($ADAREVA.Rapor) { $BKM.Klasor = ''; $BKM.Gunluk = '' }
    }
    if (-not $ADAREVA.Durduruldu) {
        if ($AdarevaBitis -eq 'kapat') { AdarevaBitisi 'kapat' }
        elseif ($AdarevaBitis -eq 'yeniden' -and $BKM.YenidenBaslat) { AdarevaBitisi 'yeniden' }
    }
    $ADAREVA.Durum = 'bitti'
} catch {
    $ADAREVA.Durum = 'hata'
    $ADAREVA.Hata = [string]$_.Exception.Message
    $AdarevaCikis = 1
    Write-Host ('Beklenmeyen hata: {0} (satır {1})' -f $_.Exception.Message, $_.InvocationInfo.ScriptLineNumber)
} finally {
    UykuyuEngelle $false
    $ADAREVA.Bitti = AdarevaSimdi
    AdarevaYaz
    if ($AdarevaKilit) { $AdarevaKilit.Dispose() }
}
exit $AdarevaCikis
