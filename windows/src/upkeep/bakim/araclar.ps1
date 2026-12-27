$ErrorActionPreference = 'Continue'

$AracSurumu    = '3.1'
$RaporKok      = Join-Path $env:SystemDrive 'BakimRaporlari'
$OrijinalDosya = Join-Path $RaporKok 'orijinal-ayarlar.json'

$BKM = @{
    Klasor        = $null
    Gunluk        = $null
    Yapilanlar    = [System.Collections.Generic.List[string]]::new()
    Uyarilar      = [System.Collections.Generic.List[string]]::new()
    Oneriler      = [System.Collections.Generic.List[string]]::new()
    Orijinal      = @{}
    YenidenBaslat = $false
    GeriYukleme   = $false
    Baslangic     = Get-Date
    BosAlanOnce   = $null
    OtoMod        = $false
    DokumKapali   = $false
    CokmeAnaliziSirada = $false
    BitisSecimi   = 'sor'
    DonanimOzeti  = $null
    BiosDenetimi  = $null
    InternetYok   = $false
}

$SistemOS = Get-CimInstance Win32_OperatingSystem
$SistemCS = Get-CimInstance Win32_ComputerSystem
$SistemCV = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$Derleme  = [int]$SistemOS.BuildNumber
$Win11    = $Derleme -ge 22000
$WinSurum = if ($SistemCV.DisplayVersion) { [string]$SistemCV.DisplayVersion } else { [string]$SistemCV.ReleaseId }
$RamGB    = [int][math]::Round($SistemCS.TotalPhysicalMemory / 1GB)
$Cekirdek = [int]$SistemCS.NumberOfLogicalProcessors
$Dizustu  = @(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue).Count -gt 0
$ZayifPC  = ($RamGB -le 8) -or ($Cekirdek -le 4)
$IslemciAdi = ([string](Get-CimInstance Win32_Processor | Select-Object -First 1).Name).Trim()
$X3DCiftCcd = $IslemciAdi -match '(7900|7950|9900|9950)X3D'

$PlanYuksek         = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c'
$PlanNihaiSablon    = 'e9a42b02-d5df-448d-aa00-03f14749eb61'
$ModEnIyiPerformans = 'ded574b5-45a0-4f42-8737-46345c09c238'
$OzelPlanlar        = @('a1d0c6e4-5b7f-4c2e-9f3a-6e8b2d4f7c10', 'b7e3f2a9-1c4d-4e6b-8a5f-3d9c0e2b6a41')

$LinuxBolumTurleri = @('0fc63daf-8483-4772-8e79-3d69d8477de4', '4f68bce3-e8cd-4db1-96e7-fbcaf984b709',
                       '933ac7e1-2eb4-4f13-b844-0e14e2aef915', '0657fd6d-a4ab-43c4-84e5-0933c84b4f4f',
                       'e6d6d379-f507-44c2-a23c-238f2a3df928', 'a19d880f-05fc-4d3b-a006-743f0f84911e')
$CiftOnyukleme = @(Get-Partition -ErrorAction SilentlyContinue |
    Where-Object { $_.GptType -and ($LinuxBolumTurleri -contains ([string]$_.GptType).Trim('{}').ToLowerInvariant()) }).Count -gt 0
if (-not $CiftOnyukleme) {
    try { $CiftOnyukleme = ((& bcdedit.exe /enum firmware 2>$null) -join ' ') -match 'Linux|CachyOS|GRUB|rEFInd|Limine|systemd' } catch {}
}
$SurumAdi    = 'Oyun Sürümü'
$OzelPlan    = 'a1d0c6e4-5b7f-4c2e-9f3a-6e8b2d4f7c10'
$OzelPlanAdi = 'Oyun - Nihai Performans'
$MenuGeriAl  = 12
$MenuUpdate  = 9
$MenuAg      = 8
$MenuProgramlar = 11
$MenuCokme   = 7
$EkranKartlari = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
    Where-Object { [string]$_.PNPDeviceID -like 'PCI*' } | ForEach-Object { [string]$_.Name })
$EkranKarti = [string](@(@($EkranKartlari | Where-Object { $_ -match 'NVIDIA|Radeon RX|Radeon Pro|Arc' }) + $EkranKartlari) | Select-Object -First 1)
if (-not $EkranKarti) { $EkranKarti = 'ekran kartı bilinmiyor' }
$GorselAnahtarlar = @(
    'REG|HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize|EnableTransparency',
    'REG|HKCU:\Control Panel\Desktop\WindowMetrics|MinAnimate',
    'REG|HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced|TaskbarAnimations',
    'REG|HKCU:\Software\Microsoft\Windows\DWM|EnableAeroPeek'
)

$ChromiumCerezAdlari = @('Network\Cookies', 'Network\Cookies-journal', 'Cookies', 'Cookies-journal')
$FirefoxCerezAdlari  = @('cookies.sqlite', 'cookies.sqlite-wal', 'cookies.sqlite-shm', 'cookies.sqlite-journal')

$IcerikDegerleri = @('SilentInstalledAppsEnabled', 'SystemPaneSuggestionsEnabled', 'SoftLandingEnabled',
                     'PreInstalledAppsEnabled', 'PreInstalledAppsEverEnabled', 'OemPreInstalledAppsEnabled',
                     'RotatingLockScreenOverlayEnabled', 'SubscribedContent-310093Enabled',
                     'SubscribedContent-338387Enabled', 'SubscribedContent-338388Enabled',
                     'SubscribedContent-338389Enabled', 'SubscribedContent-338393Enabled',
                     'SubscribedContent-353694Enabled', 'SubscribedContent-353696Enabled')

function Tamam  { param([string]$Metin) Yaz "[TAMAM] $Metin" 'Green';  $BKM.Yapilanlar.Add($Metin) }

function Bilgi  { param([string]$Metin) Yaz "        $Metin" 'Gray' }

function Baslik { param([string]$Metin) Write-Host ''; Yaz "==== $Metin ====" 'Cyan' }

function BoyutYaz {
    param([double]$Bayt)
    if ($Bayt -ge 1GB) { return ('{0:N1} GB' -f ($Bayt / 1GB)) }
    if ($Bayt -ge 1MB) { return ('{0:N0} MB' -f ($Bayt / 1MB)) }
    return ('{0:N0} KB' -f ($Bayt / 1KB))
}

function BosAlan {
    return [double](Get-CimInstance Win32_LogicalDisk -Filter ("DeviceID='{0}'" -f $env:SystemDrive)).FreeSpace
}

function YeniOturum {
    param([string]$Ad)
    $BKM.Klasor = Join-Path $RaporKok ('{0}_{1}' -f (Get-Date -Format 'yyyy-MM-dd_HH-mm-ss'), $Ad)
    $BKM.Gunluk = Join-Path $BKM.Klasor 'islem-gunlugu.txt'
    try { New-Item -ItemType Directory -Path $BKM.Klasor -Force -ErrorAction Stop | Out-Null } catch {}
    $BKM.Yapilanlar.Clear()
    $BKM.Uyarilar.Clear()
    $BKM.Oneriler.Clear()
    $BKM.YenidenBaslat = $false
    $BKM.GeriYukleme   = $false
    $BKM.Baslangic     = Get-Date
    $BKM.BosAlanOnce   = $null
    $BKM.CokmeAnaliziSirada = $false
    $BKM.IslemAdi      = $Ad
    $BKM.BitisSecimi   = 'sor'
    $BKM.DonanimOzeti  = $null
    $BKM.InternetYok   = $false
}

function UykuyuEngelle {
    param([bool]$Acik)
    try {
        if (-not ('BakimAraci.Guc' -as [type])) {
            Add-Type -Namespace BakimAraci -Name Guc -ErrorAction Stop -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint esFlags);'
        }
        if ($Acik) { [void][BakimAraci.Guc]::SetThreadExecutionState([uint32]2147483651) }
        else       { [void][BakimAraci.Guc]::SetThreadExecutionState([uint32]2147483648) }
    } catch {}
}

function YenidenBaslatmaBekliyor {
    foreach ($yol in @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending',
                       'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')) {
        if (Test-Path -LiteralPath $yol) { return $true }
    }
    return $false
}

function GeriYuklemeNoktasi {
    if ($BKM.GeriYukleme) { return $true }
    Yaz '        Geri yükleme noktası oluşturuluyor (bir sorun olursa bilgisayarı bu âna döndürebilirsin)...'
    $srAnahtar = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore'
    $eskiSiklik = $null
    try { $eskiSiklik = (Get-ItemProperty -LiteralPath $srAnahtar -Name SystemRestorePointCreationFrequency -ErrorAction Stop).SystemRestorePointCreationFrequency } catch {}
    try {
        Enable-ComputerRestore -Drive "$env:SystemDrive\" -ErrorAction Stop
        New-ItemProperty -LiteralPath $srAnahtar -Name SystemRestorePointCreationFrequency -Value 0 -PropertyType DWord -Force | Out-Null
        Checkpoint-Computer -Description ('Bakim Araci {0}' -f (Get-Date -Format 'dd.MM.yyyy HH:mm')) -RestorePointType MODIFY_SETTINGS -ErrorAction Stop
        $BKM.GeriYukleme = $true
        Tamam 'Geri yükleme noktası oluşturuldu.'
    } catch {
        Uyari "Geri yükleme noktası oluşturulamadı: $($_.Exception.Message)"
    } finally {
        if ($null -ne $eskiSiklik) {
            New-ItemProperty -LiteralPath $srAnahtar -Name SystemRestorePointCreationFrequency -Value $eskiSiklik -PropertyType DWord -Force | Out-Null
        } else {
            Remove-ItemProperty -LiteralPath $srAnahtar -Name SystemRestorePointCreationFrequency -ErrorAction SilentlyContinue
        }
    }
    return $BKM.GeriYukleme
}

function KayitDefteriYedegi {
    $hedef = Join-Path $BKM.Klasor 'kayit-defteri-yedegi'
    New-Item -ItemType Directory -Path $hedef -Force | Out-Null
    $anahtarlar = [ordered]@{
        'Masaustu'   = 'HKCU\Control Panel\Desktop'
        'Gezgin'     = 'HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer'
        'Tema'       = 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
        'Icerik'     = 'HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'
        'Reklam'     = 'HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo'
        'Gizlilik'   = 'HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy'
        'Kurulum'    = 'HKCU\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement'
        'Depolama'   = 'HKCU\Software\Microsoft\Windows\CurrentVersion\StorageSense'
        'Ilkeler'    = 'HKCU\Software\Policies\Microsoft\Windows\Explorer'
        'DWM'        = 'HKCU\Software\Microsoft\Windows\DWM'
        'Oyun1'      = 'HKCU\System\GameConfigStore'
        'Oyun2'      = 'HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR'
        'Oyun3'      = 'HKCU\Software\Microsoft\GameBar'
        'GucAyari'   = 'HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Power'
        'Telemetri'  = 'HKLM\SYSTEM\CurrentControlSet\Services\DiagTrack'
        'Fare'       = 'HKCU\Control Panel\Mouse'
        'DirectX'    = 'HKCU\Software\Microsoft\DirectX\UserGpuPreferences'
        'Grafik'     = 'HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers'
        'Cekirdek'   = 'HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard'
    }
    foreach ($ad in $anahtarlar.Keys) {
        & reg.exe export $anahtarlar[$ad] (Join-Path $hedef "$ad.reg") /y 2>$null | Out-Null
    }
    & powercfg.exe /getactivescheme 2>$null | Set-Content -LiteralPath (Join-Path $hedef 'guc-plani.txt') -Encoding UTF8
    Tamam "Kayıt defteri yedeği alındı: $hedef"
}

function OrijinalleriYukle {
    $BKM.Orijinal = @{}
    if (-not (Test-Path -LiteralPath $OrijinalDosya)) { return }
    try {
        $liste = Get-Content -LiteralPath $OrijinalDosya -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($kayit in @($liste)) {
            $anahtar = [string]$kayit.Anahtar
            if ($anahtar) { $BKM.Orijinal[$anahtar] = $kayit }
        }
    } catch { Uyari 'Önceki ayar yedeği okunamadı.' }
}

function OrijinalleriKaydet {
    try {
        New-Item -ItemType Directory -Path $RaporKok -Force | Out-Null
        ConvertTo-Json -InputObject @($BKM.Orijinal.Values) -Depth 4 | Set-Content -LiteralPath $OrijinalDosya -Encoding UTF8
    } catch { Uyari "Ayar yedeği kaydedilemedi: $($_.Exception.Message)" }
}

function KayitOrijinali {
    param([string]$Yol, [string]$Ad)
    $anahtar = "REG|$Yol|$Ad"
    if ($BKM.Orijinal.ContainsKey($anahtar)) { return }
    $kayit = [pscustomobject]@{ Anahtar = $anahtar; Tip = 'Reg'; Yol = $Yol; Ad = $Ad; Var = $false; Deger = $null; Tur = $null }
    try {
        $rk = Get-Item -LiteralPath $Yol -ErrorAction Stop
        if (@($rk.GetValueNames()) -contains $Ad) {
            $kayit.Var   = $true
            $kayit.Deger = $rk.GetValue($Ad, $null, 'DoNotExpandEnvironmentNames')
            $kayit.Tur   = $rk.GetValueKind($Ad).ToString()
        }
    } catch {}
    $BKM.Orijinal[$anahtar] = $kayit
}

function HizmetOrijinali {
    param([string]$Ad)
    $anahtar = "SVC|$Ad"
    if ($BKM.Orijinal.ContainsKey($anahtar)) { return }
    $hizmet = Get-Service -Name $Ad -ErrorAction SilentlyContinue
    if (-not $hizmet) { return }
    $BKM.Orijinal[$anahtar] = [pscustomobject]@{ Anahtar = $anahtar; Tip = 'Hizmet'; Yol = $null; Ad = $Ad; Var = $true; Deger = [string]$hizmet.StartType; Tur = $null }
}

function GucOrijinali {
    $anahtar = 'GUC|plan'
    if ($BKM.Orijinal.ContainsKey($anahtar)) { return }
    $eslesme = [regex]::Match(((& powercfg.exe /getactivescheme) -join ' '), '[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}')
    if ($eslesme.Success) {
        $BKM.Orijinal[$anahtar] = [pscustomobject]@{ Anahtar = $anahtar; Tip = 'Guc'; Yol = $null; Ad = 'plan'; Var = $true; Deger = $eslesme.Value; Tur = $null }
    }
}

function RegYaz {
    param([string]$Yol, [string]$Ad, $Deger, [string]$Tur = 'DWord')
    KayitOrijinali $Yol $Ad
    try {
        if (-not (Test-Path -LiteralPath $Yol)) { New-Item -Path $Yol -Force -ErrorAction Stop | Out-Null }
        New-ItemProperty -LiteralPath $Yol -Name $Ad -Value $Deger -PropertyType $Tur -Force -ErrorAction Stop | Out-Null
    } catch {
        Yaz "        Ayarlanamadı: $Yol -> $Ad ($($_.Exception.Message))" 'DarkYellow'
    }
}

function RegOku {
    param([string]$Yol, [string]$Ad)
    try { return (Get-ItemProperty -LiteralPath $Yol -Name $Ad -ErrorAction Stop).$Ad } catch { return $null }
}

function PrizdeMi {
    if (-not $Dizustu) { return $true }
    return (@(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Where-Object { $_.BatteryStatus -eq 1 }).Count -eq 0)
}

function AktifPlan {
    $eslesme = [regex]::Match(((& powercfg.exe /getactivescheme) -join ' '), '[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}')
    if ($eslesme.Success) { return $eslesme.Value.ToLowerInvariant() }
    return $null
}

function PlanVarMi {
    param([string]$Guid)
    return (((& powercfg.exe /list) -join ' ') -match [regex]::Escape($Guid))
}

function ZamanAsimlariniKopyala {
    param([string]$Kaynak, [string]$Hedef)
    foreach ($ayar in @(@('SUB_VIDEO', 'VIDEOIDLE'), @('SUB_SLEEP', 'STANDBYIDLE'), @('SUB_SLEEP', 'HIBERNATEIDLE'))) {
        $cikti = (& powercfg.exe /query $Kaynak $ayar[0] $ayar[1] 2>$null) -join ' '
        $degerler = @([regex]::Matches($cikti, '0x([0-9a-fA-F]{8})') | ForEach-Object { $_.Groups[1].Value })
        if ($degerler.Count -lt 2) { continue }
        $ac = [Convert]::ToUInt32($degerler[$degerler.Count - 2], 16)
        $dc = [Convert]::ToUInt32($degerler[$degerler.Count - 1], 16)
        & powercfg.exe /setacvalueindex $Hedef $ayar[0] $ayar[1] $ac 2>$null | Out-Null
        & powercfg.exe /setdcvalueindex $Hedef $ayar[0] $ayar[1] $dc 2>$null | Out-Null
    }
}

function GucApiYukle {
    try {
        if (-not ('BakimAraci.GucModu' -as [type])) {
            Add-Type -Namespace BakimAraci -Name GucModu -ErrorAction Stop -MemberDefinition @'
[DllImport("powrprof.dll")] public static extern uint PowerSetActiveOverlayScheme(Guid OverlaySchemeGuid);
[DllImport("powrprof.dll")] public static extern uint PowerGetActualOverlayScheme(out Guid ActualOverlayGuid);
'@
        }
        return $true
    } catch {
        return $false
    }
}

function GucModuOrijinali {
    param([string]$Deger)
    $anahtar = 'MOD|ac'
    if ($BKM.Orijinal.ContainsKey($anahtar)) { return }
    $BKM.Orijinal[$anahtar] = [pscustomobject]@{ Anahtar = $anahtar; Tip = 'Mod'; Yol = $null; Ad = 'ac'; Var = $true; Deger = $Deger; Tur = $null }
}

function GucModuEnIyi {
    $elle = "Ayarlar > Sistem > Güç ve pil > 'Güç modu' bölümünde prize takılıyken kullanılan modu 'En iyi performans' yap."
    if (-not (PrizdeMi)) {
        Bilgi 'Bilgisayar pille çalıştığı için güç modu değiştirilmedi.'
        Oner $elle
        return
    }
    $mevcut = [Guid]::Empty
    if (-not (GucApiYukle) -or ([BakimAraci.GucModu]::PowerGetActualOverlayScheme([ref]$mevcut) -ne 0)) {
        Oner $elle
        return
    }
    if ($mevcut -eq [Guid]$ModEnIyiPerformans) {
        Bilgi "Güç modu zaten 'En iyi performans'."
        return
    }
    GucModuOrijinali $mevcut.ToString()
    if ([BakimAraci.GucModu]::PowerSetActiveOverlayScheme([Guid]$ModEnIyiPerformans) -eq 0) {
        Tamam "Güç modu (prize takılıyken) 'En iyi performans' yapıldı; pildeyken kullanılan ayara dokunulmadı."
    } else {
        Oner $elle
    }
}

function GucPlaniUygula {
    if ($X3DCiftCcd) {
        Bilgi ("{0}: AMD bu işlemcide 'Dengeli' güç planını öneriyor; güç planı değiştirilmedi." -f $IslemciAdi)
        return
    }
    $once = AktifPlan
    GucOrijinali
    $hazir = PlanVarMi $OzelPlan
    if (-not $hazir) {
        foreach ($kaynak in @($PlanNihaiSablon, $PlanYuksek)) {
            & powercfg.exe /duplicatescheme $kaynak $OzelPlan 2>$null | Out-Null
            if (PlanVarMi $OzelPlan) { $hazir = $true; break }
        }
        if ($hazir) { & powercfg.exe /changename $OzelPlan $OzelPlanAdi 'Windows Bakim Araci tarafindan olusturuldu' 2>$null | Out-Null }
    }
    if ($hazir) {
        foreach ($yon in @('/setacvalueindex', '/setdcvalueindex')) {
            & powercfg.exe $yon $OzelPlan '2a737441-1930-4402-8d77-b2bebba308a3' '48e6b7a6-50f5-4782-a5d4-53bb8f07e226' 0 2>$null | Out-Null
            & powercfg.exe $yon $OzelPlan SUB_PCIEXPRESS ASPM 0 2>$null | Out-Null
        }
        if ($once -and ($once -ne $OzelPlan)) { ZamanAsimlariniKopyala $once $OzelPlan }
        & powercfg.exe /setactive $OzelPlan 2>$null | Out-Null
        if ((AktifPlan) -eq $OzelPlan) {
            Tamam ("'{0}' güç planı etkinleştirildi (ekran kapanma ve uyku sürelerin korundu)." -f $OzelPlanAdi)
            return
        }
    }
    Bilgi 'Bu bilgisayar ek güç planlarına izin vermiyor (Modern Bekleme); bunun yerine güç modu ayarlanıyor.'
    GucModuEnIyi
}

function AnlikUygula {
    try {
        if (-not ('BakimAraci.Spi' -as [type])) {
            Add-Type -Namespace BakimAraci -Name Spi -ErrorAction Stop -MemberDefinition '[DllImport("user32.dll", SetLastError = true)] public static extern bool SystemParametersInfo(uint uiAction, uint uiParam, int[] pvParam, uint fWinIni);'
        }
        $fare = Get-ItemProperty -LiteralPath 'HKCU:\Control Panel\Mouse' -ErrorAction Stop
        $degerler = [int[]]@([int]$fare.MouseThreshold1, [int]$fare.MouseThreshold2, [int]$fare.MouseSpeed)
        [void][BakimAraci.Spi]::SystemParametersInfo(0x0004, 0, $degerler, 2)
        $gecikme = [uint32](Get-ItemProperty -LiteralPath 'HKCU:\Control Panel\Desktop' -Name MenuShowDelay -ErrorAction Stop).MenuShowDelay
        [void][BakimAraci.Spi]::SystemParametersInfo(0x006B, $gecikme, $null, 2)
    } catch {}
}

function DirectXAyari {
    param([string]$Ad, [string]$Deger)
    $yol = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
    $mevcut = [string](RegOku $yol 'DirectXUserGlobalSettings')
    $ayarlar = [ordered]@{}
    foreach ($parca in ($mevcut -split ';')) {
        if ($parca -match '^\s*([^=]+?)\s*=\s*(.*?)\s*$') { $ayarlar[$Matches[1]] = $Matches[2] }
    }
    $ayarlar[$Ad] = $Deger
    $yeni = -join @($ayarlar.Keys | ForEach-Object { '{0}={1};' -f $_, $ayarlar[$_] })
    RegYaz $yol 'DirectXUserGlobalSettings' $yeni 'String'
}

function BellekButunluguAcik {
    $ayar = RegOku 'HKLM:\SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity' 'Enabled'
    if ($ayar -eq 0) { return $false }
    if ($ayar -eq 1) { return $true }
    try {
        $dg = Get-CimInstance -Namespace 'root\Microsoft\Windows\DeviceGuard' -ClassName Win32_DeviceGuard -ErrorAction Stop
        return (@($dg.SecurityServicesRunning) -contains 2)
    } catch {
        return $false
    }
}

function GorselGeriYukle {
    $sayi = 0
    foreach ($anahtar in $GorselAnahtarlar) {
        if (-not $BKM.Orijinal.ContainsKey($anahtar)) { continue }
        try {
            KaydiGeriYukle $BKM.Orijinal[$anahtar]
            [void]$BKM.Orijinal.Remove($anahtar)
            $sayi++
        } catch {}
    }
    if ($sayi -gt 0) {
        Tamam 'Şeffaflık ve animasyonlar, aracın eski sürümünden önceki hâline getirildi.'
        $BKM.YenidenBaslat = $true
    }
}

function AyarlariUygula {
    param($Secim)
    OrijinalleriYukle
    KayitDefteriYedegi
    $gelismis = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'

    if ($Secim.Guc) { GucPlaniUygula }
    elseif ($Secim.GucModu) { GucModuEnIyi }
    if ($X3DCiftCcd) {
        Oner "Ryzen X3D için: güç planı 'Dengeli' kalsın, AMD yonga seti sürücüsü güncel olsun, Oyun Modu açık olsun ve Xbox Game Bar kaldırılmasın (oyunları tanımak için gerekli)."
    }

    if ($Secim.Oyun) {
        RegYaz 'HKCU:\Software\Microsoft\GameBar' 'AutoGameModeEnabled' 1
        RegYaz 'HKCU:\Software\Microsoft\GameBar' 'AllowAutoGameMode' 1
        RegYaz 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR' 'HistoricalCaptureEnabled' 0
        Tamam 'Oyun Modu açık; arka planda sürekli oyun kaydı kapalı (elle kayıt ve ekran görüntüsü çalışır).'
    }

    if ($Secim.Hags) {
        RegYaz 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' 'HwSchMode' 2
        Tamam 'Donanım hızlandırmalı GPU zamanlaması açıldı (yeniden başlatınca geçerli; ekran kartı desteklemiyorsa Windows bu ayarı yok sayar).'
        $BKM.YenidenBaslat = $true
    }

    if ($Secim.Pencereli) {
        DirectXAyari 'SwapEffectUpgradeEnable' '1'
        Tamam 'Pencereli ve kenarlıksız oyun optimizasyonu açıldı (oyun yeniden açılınca geçerli).'
    }

    if ($Secim.Fare) {
        RegYaz 'HKCU:\Control Panel\Mouse' 'MouseSpeed' '0' 'String'
        RegYaz 'HKCU:\Control Panel\Mouse' 'MouseThreshold1' '0' 'String'
        RegYaz 'HKCU:\Control Panel\Mouse' 'MouseThreshold2' '0' 'String'
        Tamam 'Fare ivmesi kapatıldı (hemen geçerli; oyunlardaki hassasiyet ayarın tutarlı çalışır).'
    }

    if ($Secim.Menu) {
        RegYaz 'HKCU:\Control Panel\Desktop' 'MenuShowDelay' '100' 'String'
        Tamam 'Menüler gecikmesiz açılıyor (şeffaflık ve animasyonlar olduğu gibi kaldı).'
    }
    if ($Secim.GorselGeri) { GorselGeriYukle }

    if ($Secim.HizliBaslangic) {
        RegYaz 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' 'HiberbootEnabled' 0
        Tamam "Hızlı Başlangıç kapatıldı: artık 'Kapat' dediğinde Windows tamamen kapanıp temiz açılacak."
    }

    if ($Secim.Oneriler) {
        $icerik = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'
        foreach ($deger in $IcerikDegerleri) {
            RegYaz $icerik $deger 0
        }
        RegYaz 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo' 'Enabled' 0
        RegYaz 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Privacy' 'TailoredExperiencesWithDiagnosticDataEnabled' 0
        RegYaz 'HKCU:\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement' 'ScoobeSystemSettingEnabled' 0
        RegYaz $gelismis 'Start_IrisRecommendations' 0
        RegYaz $gelismis 'Start_AccountNotifications' 0
        RegYaz 'HKCU:\Software\Policies\Microsoft\Windows\Explorer' 'DisableSearchBoxSuggestions' 1
        HizmetOrijinali 'DiagTrack'
        Stop-Service -Name DiagTrack -Force -ErrorAction SilentlyContinue
        try { Set-Service -Name DiagTrack -StartupType Disabled -ErrorAction Stop } catch { Uyari 'Telemetri hizmeti (DiagTrack) kapatılamadı.' }
        Tamam 'Reklam kimliği, öneriler, otomatik uygulama kurulumu, Başlat aramasındaki web sonuçları ve telemetri kapatıldı.'
        $BKM.YenidenBaslat = $true
    }

    if ($Secim.Depolama) {
        $depo = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy'
        $acikMi = (Get-ItemProperty -LiteralPath $depo -Name '01' -ErrorAction SilentlyContinue).'01'
        if ($acikMi -eq 1) {
            Bilgi 'Depolama Algılayıcısı zaten açık; ayarlarına dokunulmadı.'
        } else {
            RegYaz $depo '01' 1
            RegYaz $depo '04' 1
            RegYaz $depo '2048' 30
            foreach ($deger in @('08', '32')) {
                if ($null -eq (Get-ItemProperty -LiteralPath $depo -Name $deger -ErrorAction SilentlyContinue)) { RegYaz $depo $deger 0 }
            }
            Tamam 'Depolama Algılayıcısı açıldı: geçici dosyalar ayda bir kendiliğinden temizlenecek (İndirilenler klasörüne dokunmaz).'
        }
    }
    AnlikUygula
    OrijinalleriKaydet
}

function KaydiGeriYukle {
    param($Kayit)
    switch ([string]$Kayit.Tip) {
        'Reg' {
            if ($Kayit.Var) {
                if (-not (Test-Path -LiteralPath $Kayit.Yol)) { New-Item -Path $Kayit.Yol -Force -ErrorAction Stop | Out-Null }
                New-ItemProperty -LiteralPath $Kayit.Yol -Name $Kayit.Ad -Value $Kayit.Deger -PropertyType $Kayit.Tur -Force -ErrorAction Stop | Out-Null
            } else {
                Remove-ItemProperty -LiteralPath $Kayit.Yol -Name $Kayit.Ad -ErrorAction SilentlyContinue
            }
        }
        'Hizmet' {
            Set-Service -Name $Kayit.Ad -StartupType $Kayit.Deger -ErrorAction Stop
            if ($Kayit.Deger -eq 'Automatic') { Start-Service -Name $Kayit.Ad -ErrorAction SilentlyContinue }
        }
        'Guc' {
            $eskiPlan = ([string]$Kayit.Deger).ToLowerInvariant()
            & powercfg.exe /setactive $eskiPlan 2>$null | Out-Null
            if ($LASTEXITCODE -ne 0) { throw ('Güç planı {0} etkinleştirilemedi.' -f $eskiPlan) }
            foreach ($plan in $OzelPlanlar) {
                if ($plan -ne $eskiPlan) { & powercfg.exe /delete $plan 2>$null | Out-Null }
            }
        }
        'Mod' {
            if (-not (PrizdeMi)) { throw 'Güç modu yalnızca bilgisayar prize takılıyken geri alınabilir.' }
            if (-not (GucApiYukle)) { throw 'Güç modu ayarına erişilemedi.' }
            $kod = [BakimAraci.GucModu]::PowerSetActiveOverlayScheme([Guid][string]$Kayit.Deger)
            if ($kod -ne 0) { throw ('Güç modu geri alınamadı (kod {0}).' -f $kod) }
        }
    }
}

function KullaniciProfilleri {
    Get-ChildItem -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList' -ErrorAction SilentlyContinue |
        Where-Object { $_.PSChildName -match '^S-1-5-21-' } |
        ForEach-Object { [string](Get-ItemProperty -LiteralPath $_.PSPath -ErrorAction SilentlyContinue).ProfileImagePath } |
        Where-Object { $_ -and (Test-Path -LiteralPath $_) } |
        Select-Object -Unique
}

function GuvenliTemizle {
    param([string]$Kok, [double]$GunEski = 1)
    $sonuc = [pscustomobject]@{ Bayt = [double]0; Dosya = 0 }
    if ([string]::IsNullOrWhiteSpace($Kok) -or -not (Test-Path -LiteralPath $Kok -PathType Container)) { return $sonuc }
    $tam = ([IO.Path]::GetFullPath($Kok)).TrimEnd('\')
    $yasakli = @($env:SystemDrive, $env:SystemRoot, (Join-Path $env:SystemRoot 'System32'), $env:ProgramFiles,
                 ${env:ProgramFiles(x86)}, $env:ProgramData, $env:USERPROFILE, (Join-Path $env:SystemDrive 'Users')) |
               Where-Object { $_ } | ForEach-Object { ([string]$_).TrimEnd('\') }
    if (($yasakli -contains $tam) -or ($tam.Length -lt 8)) {
        Yaz "        Güvenlik nedeniyle atlandı: $tam" 'Red'
        return $sonuc
    }
    $gercek = AdarevaKok $tam
    if (-not $gercek) { Yaz "        Güvenlik nedeniyle atlandı: $tam" 'Red'; return $sonuc }
    $sinir = (Get-Date).AddDays(-$GunEski)
    $altKlasorler = [System.Collections.Generic.List[string]]::new()
    $yigin = [System.Collections.Generic.Stack[string]]::new()
    $yigin.Push($tam)
    while ($yigin.Count -gt 0) {
        $dizin = $yigin.Pop()
        $ogeler = $null
        try { $ogeler = ([IO.DirectoryInfo]::new($dizin)).GetFileSystemInfos() } catch { continue }
        foreach ($oge in $ogeler) {
            try {
                if ($oge.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { continue }
                if ($oge -is [IO.DirectoryInfo]) {
                    $yigin.Push($oge.FullName)
                    $altKlasorler.Add($oge.FullName)
                    continue
                }
                if ($oge.LastWriteTime -gt $sinir) { continue }
                $boy = $oge.Length
                if ($oge.Attributes.HasFlag([IO.FileAttributes]::ReadOnly)) { $oge.Attributes = [IO.FileAttributes]::Normal }
                AdarevaSil $oge $gercek
                $sonuc.Bayt += $boy
                $sonuc.Dosya++
            } catch {}
        }
    }
    foreach ($klasor in ($altKlasorler | Sort-Object -Property Length -Descending)) {
        try {
            $di = [IO.DirectoryInfo]::new($klasor)
            if ($di.CreationTime -gt $sinir) { continue }
            if ($di.GetFileSystemInfos().Count -eq 0) { AdarevaSil $di $gercek }
        } catch {}
    }
    return $sonuc
}

function GeciciDosyalariTemizle {
    $hedefler = [System.Collections.Generic.List[string]]::new()
    $hedefler.Add((Join-Path $env:SystemRoot 'Temp'))
    foreach ($profil in @(KullaniciProfilleri)) { $hedefler.Add((Join-Path $profil 'AppData\Local\Temp')) }
    $toplam = 0.0
    $adet = 0
    foreach ($hedef in $hedefler) {
        $sonuc = GuvenliTemizle $hedef 1
        $toplam += $sonuc.Bayt
        $adet += $sonuc.Dosya
    }
    Tamam ('Geçici dosyalar temizlendi: {0} dosya, {1} (son 24 saatte kullanılanlara dokunulmadı).' -f $adet, (BoyutYaz $toplam))
}

function ChromiumTarayicilari {
    return @(
        @{ Ad = 'Google Chrome';  Surec = 'chrome';  Onbellek = 'AppData\Local\Google\Chrome\User Data';               Veri = 'AppData\Local\Google\Chrome\User Data' }
        @{ Ad = 'Microsoft Edge'; Surec = 'msedge';  Onbellek = 'AppData\Local\Microsoft\Edge\User Data';              Veri = 'AppData\Local\Microsoft\Edge\User Data' }
        @{ Ad = 'Brave';          Surec = 'brave';   Onbellek = 'AppData\Local\BraveSoftware\Brave-Browser\User Data'; Veri = 'AppData\Local\BraveSoftware\Brave-Browser\User Data' }
        @{ Ad = 'Vivaldi';        Surec = 'vivaldi'; Onbellek = 'AppData\Local\Vivaldi\User Data';                     Veri = 'AppData\Local\Vivaldi\User Data' }
        @{ Ad = 'Opera';          Surec = 'opera';   Onbellek = 'AppData\Local\Opera Software\Opera Stable';           Veri = 'AppData\Roaming\Opera Software\Opera Stable' }
        @{ Ad = 'Opera GX';       Surec = 'opera';   Onbellek = 'AppData\Local\Opera Software\Opera GX Stable';        Veri = 'AppData\Roaming\Opera Software\Opera GX Stable' }
        @{ Ad = 'Yandex Browser'; Surec = 'browser'; Onbellek = 'AppData\Local\Yandex\YandexBrowser\User Data';        Veri = 'AppData\Local\Yandex\YandexBrowser\User Data' }
        @{ Ad = 'Chromium';       Surec = 'chrome';  Onbellek = 'AppData\Local\Chromium\User Data';                    Veri = 'AppData\Local\Chromium\User Data' }
        @{ Ad = 'Thorium';        Surec = 'thorium'; Onbellek = 'AppData\Local\Thorium\User Data';                     Veri = 'AppData\Local\Thorium\User Data' }
    )
}

function FirefoxTarayicilari {
    return @(
        @{ Ad = 'Mozilla Firefox'; Surec = 'firefox';   Klasor = 'Mozilla\Firefox'; Magaza = 'Mozilla.Firefox_*' }
        @{ Ad = 'LibreWolf';       Surec = 'librewolf'; Klasor = 'LibreWolf';       Magaza = '' }
        @{ Ad = 'Zen Browser';     Surec = 'zen';       Klasor = 'zen';             Magaza = '' }
        @{ Ad = 'Waterfox';        Surec = 'waterfox';  Klasor = 'Waterfox';        Magaza = '' }
        @{ Ad = 'Floorp';          Surec = 'floorp';    Klasor = 'Floorp';          Magaza = '' }
    )
}

function OturumProfili {
    $konsol = [string]$SistemCS.UserName
    $calisan = '{0}\{1}' -f $env:USERDOMAIN, $env:USERNAME
    if ($konsol -and $konsol -ne $calisan) {
        try {
            $sid = (New-Object System.Security.Principal.NTAccount($konsol)).Translate([System.Security.Principal.SecurityIdentifier]).Value
            $yol = [string](Get-CimInstance -ClassName Win32_UserProfile -Filter ("SID='{0}'" -f $sid) -ErrorAction Stop).LocalPath
            if ($yol -and (Test-Path -LiteralPath $yol)) { return $yol }
        } catch {}
    }
    return $env:USERPROFILE
}

function ChromiumProfilleri {
    param([string]$Kok)
    @($Kok) +
        @(Get-ChildItem -LiteralPath $Kok -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }) +
        @(Get-ChildItem -LiteralPath (Join-Path $Kok '_side_profiles') -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
}

function FirefoxKokleri {
    param($Tarayici, [string[]]$Profiller, [string]$Tur)
    foreach ($profil in $Profiller) {
        Join-Path $profil ('AppData\{0}\{1}\Profiles' -f $Tur, $Tarayici.Klasor)
        if ($Tarayici.Magaza) {
            Get-ChildItem -LiteralPath (Join-Path $profil 'AppData\Local\Packages') -Directory -Filter $Tarayici.Magaza -ErrorAction SilentlyContinue |
                ForEach-Object { Join-Path $_.FullName ('LocalCache\{0}\{1}\Profiles' -f $Tur, $Tarayici.Klasor) }
        }
    }
}

function CerezDosyalari {
    param([string[]]$Klasorler, [string[]]$Adlar)
    foreach ($klasor in $Klasorler) {
        foreach ($ad in $Adlar) {
            $dosya = Join-Path $klasor $ad
            if (Test-Path -LiteralPath $dosya -PathType Leaf) { $dosya }
        }
    }
}

function TarayiciCerezleri {
    param($Tarayici, [string]$Profil)
    if ($Tarayici.Veri) {
        $kok = Join-Path $Profil $Tarayici.Veri
        if (-not (Test-Path -LiteralPath $kok)) { return }
        CerezDosyalari @(ChromiumProfilleri $kok) $ChromiumCerezAdlari
    } else {
        $kokler = @(FirefoxKokleri $Tarayici @($Profil) 'Roaming' | Where-Object { Test-Path -LiteralPath $_ })
        $profiller = @($kokler | ForEach-Object { Get-ChildItem -LiteralPath $_ -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName } })
        CerezDosyalari $profiller $FirefoxCerezAdlari
    }
}

function TarayiciAdimAdi {
    param([bool]$Cerezler)
    if ($Cerezler) { return 'Tarayıcı önbellekleri ve çerezleri' }
    return 'Tarayıcı önbellekleri'
}

function TarayiciOnbellekleri {
    param([bool]$Cerezler = $false)
    $profiller = @(KullaniciProfilleri)
    $benim = OturumProfili
    $toplam = 0.0
    $cerezSilinen = [System.Collections.Generic.List[string]]::new()
    $cerezKalan = [System.Collections.Generic.List[string]]::new()

    foreach ($t in @(@(ChromiumTarayicilari) + @(FirefoxTarayicilari))) {
        if ($t.Veri) {
            $onbellekKokleri = @($profiller | ForEach-Object { Join-Path $_ $t.Onbellek } | Where-Object { Test-Path -LiteralPath $_ })
        } else {
            $onbellekKokleri = @(FirefoxKokleri $t $profiller 'Local' | Where-Object { Test-Path -LiteralPath $_ })
        }
        $dosyalar = @()
        if ($Cerezler) { $dosyalar = @(TarayiciCerezleri $t $benim) }
        if ($onbellekKokleri.Count -eq 0 -and $dosyalar.Count -eq 0) { continue }
        if (Get-Process -Name $t.Surec -ErrorAction SilentlyContinue) {
            if ($t.Surec -eq 'msedge') {
                Bilgi 'Microsoft Edge açık (ya da arka planda çalışıyor) olduğu için atlandı; Edge > Ayarlar > Sistem ve performans > Başlangıç artırma kapatılabilir.'
            } else {
                Bilgi ('{0} açık olduğu için atlandı (kapatıp bakımı yeniden çalıştırabilirsin).' -f $t.Ad)
            }
            if ($dosyalar.Count -gt 0) { $cerezKalan.Add($t.Ad) }
            continue
        }
        $bayt = 0.0
        foreach ($kok in $onbellekKokleri) {
            if ($t.Veri) {
                foreach ($aday in @(ChromiumProfilleri $kok)) {
                    foreach ($alt in @('Cache', 'Code Cache', 'GPUCache')) {
                        $onbellek = Join-Path $aday $alt
                        if (Test-Path -LiteralPath $onbellek) { $bayt += (GuvenliTemizle $onbellek 0).Bayt }
                    }
                }
            } else {
                foreach ($ffProfil in @(Get-ChildItem -LiteralPath $kok -Directory -ErrorAction SilentlyContinue)) {
                    $onbellek = Join-Path $ffProfil.FullName 'cache2'
                    if (Test-Path -LiteralPath $onbellek) { $bayt += (GuvenliTemizle $onbellek 0).Bayt }
                }
            }
        }
        $toplam += $bayt
        $ek = ''
        if ($dosyalar.Count -gt 0) {
            $hepsi = $true
            foreach ($dosya in $dosyalar) {
                try { Remove-Item -LiteralPath $dosya -Force -ErrorAction Stop } catch { $hepsi = $false }
            }
            if ($hepsi) { $cerezSilinen.Add($t.Ad); $ek = '; çerezler silindi' }
            else { $cerezKalan.Add($t.Ad); $ek = '; çerezlerin bir kısmı silinemedi' }
        }
        Bilgi ('{0}: {1} önbellek temizlendi{2}' -f $t.Ad, (BoyutYaz $bayt), $ek)
    }

    if (-not $Cerezler) {
        Tamam ('Tarayıcı önbellekleri temizlendi: {0} (şifreler, geçmiş, çerezler ve açık sekmeler korunur).' -f (BoyutYaz $toplam))
        return
    }
    if ($cerezSilinen.Count -gt 0) {
        Tamam ('Tarayıcı önbellekleri temizlendi ({0}); çerezleri silinen tarayıcılar: {1}. Bu tarayıcılarda sitelere yeniden giriş yapman gerekecek; şifreler, geçmiş ve yer imleri korunur.' -f (BoyutYaz $toplam), ($cerezSilinen -join ', '))
    } else {
        Tamam ('Tarayıcı önbellekleri temizlendi: {0}.' -f (BoyutYaz $toplam))
    }
    if ($cerezKalan.Count -gt 0) {
        Oner ('Çerezleri silinemeyen tarayıcılar (açıktı): {0}. Kapatıp bakımı yeniden çalıştırabilirsin.' -f ($cerezKalan -join ', '))
    }
}

function OyunBaslaticiOnbellekleri {
    $hedefler = @(
        @{ Ad = 'Steam';      Surec = @('steam', 'steamwebhelper');            Kokler = @('AppData\Local\Steam\htmlcache') },
        @{ Ad = 'Epic Games'; Surec = @('EpicGamesLauncher', 'EpicWebHelper'); Kokler = @('AppData\Local\EpicGamesLauncher\Saved\webcache*') },
        @{ Ad = 'Discord';    Surec = @('Discord');                            Kokler = @('AppData\Roaming\discord') }
    )
    $profiller = @(KullaniciProfilleri)
    $toplam = 0.0
    foreach ($hedef in $hedefler) {
        $kokler = @(foreach ($profil in $profiller) {
            foreach ($alt in $hedef.Kokler) {
                Get-Item -Path (Join-Path $profil $alt) -ErrorAction SilentlyContinue | Where-Object { $_.PSIsContainer } | ForEach-Object { $_.FullName }
            }
        })
        if ($kokler.Count -eq 0) { continue }
        if (Get-Process -Name $hedef.Surec -ErrorAction SilentlyContinue) {
            Bilgi ('{0} açık olduğu için atlandı (kapatıp bakımı yeniden çalıştırabilirsin).' -f $hedef.Ad)
            continue
        }
        $bayt = 0.0
        foreach ($kok in $kokler) {
            $adaylar = @($kok) + @(Get-ChildItem -LiteralPath $kok -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
            foreach ($aday in $adaylar) {
                foreach ($onbellekAdi in @('Cache', 'Code Cache', 'GPUCache')) {
                    $onbellek = Join-Path $aday $onbellekAdi
                    if (Test-Path -LiteralPath $onbellek) { $bayt += (GuvenliTemizle $onbellek 0).Bayt }
                }
            }
        }
        $toplam += $bayt
        Bilgi ('{0}: {1} temizlendi' -f $hedef.Ad, (BoyutYaz $bayt))
    }
    Tamam ('Oyun başlatıcı ve Discord önbellekleri temizlendi: {0} (oturumlar, ayarlar ve oyunlar korunur).' -f (BoyutYaz $toplam))
}

function WUOnbellegiTemizle {
    if (YenidenBaslatmaBekliyor) { Bilgi 'Bekleyen bir güncelleme olduğu için Windows Update önbelleğine dokunulmadı.'; return }
    if (Get-Process -Name TiWorker -ErrorAction SilentlyContinue) { Bilgi 'Şu anda güncelleme kuruluyor; Windows Update önbelleği atlandı.'; return }
    $calisanlar = @(Get-Service -Name wuauserv, bits -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Running' })
    Stop-Service -Name wuauserv, bits -Force -ErrorAction SilentlyContinue
    $sonuc = GuvenliTemizle (Join-Path $env:SystemRoot 'SoftwareDistribution\Download') 0
    foreach ($hizmet in $calisanlar) { Start-Service -Name $hizmet.Name -ErrorAction SilentlyContinue }
    Tamam ('Windows Update indirme önbelleği temizlendi: {0}' -f (BoyutYaz $sonuc.Bayt))
}

function DiskTemizleme {
    param([bool]$WindowsOld)
    $exe = Join-Path $env:SystemRoot 'System32\cleanmgr.exe'
    if (-not (Test-Path -LiteralPath $exe)) { Bilgi 'Disk Temizleme aracı bu Windows sürümünde yok; atlandı.'; return }
    $kok = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches'
    $profilNo = 4242
    $bayrak = 'StateFlags{0:D4}' -f $profilNo
    $secim = @('Active Setup Temp Folders', 'BranchCache', 'Content Indexer Cleaner', 'Delivery Optimization Files',
               'Diagnostic Data Viewer database files', 'Downloaded Program Files', 'Feedback Hub Archive log files',
               'Internet Cache Files', 'Offline Pages Files', 'Old ChkDsk Files', 'RetailDemo Offline Content',
               'Setup Log Files', 'System error memory dump files', 'Temporary Files', 'Temporary Sync Files',
               'Thumbnail Cache', 'Upgrade Discarded Files', 'Windows Defender', 'Windows Error Reporting Files',
               'Windows Reset Log Files', 'Windows Upgrade Log Files')
    if ($WindowsOld) { $secim += 'Previous Installations' }

    Get-ChildItem -LiteralPath $kok -ErrorAction SilentlyContinue | ForEach-Object { Remove-ItemProperty -LiteralPath $_.PSPath -Name $bayrak -ErrorAction SilentlyContinue }
    foreach ($kalem in $secim) {
        $yol = Join-Path $kok $kalem
        if (Test-Path -LiteralPath $yol) { New-ItemProperty -LiteralPath $yol -Name $bayrak -Value 2 -PropertyType DWord -Force | Out-Null }
    }
    Bilgi 'Disk Temizleme çalışıyor (küçük bir pencere açılabilir, kendiliğinden kapanır)...'
    $once = BosAlan
    $sinir = (Get-Date).AddMinutes(60)
    try { Start-Process -FilePath $exe -ArgumentList "/sagerun:$profilNo" -ErrorAction Stop }
    catch { Uyari "Disk Temizleme başlatılamadı: $($_.Exception.Message)"; return }
    Start-Sleep -Seconds 3
    while ((Get-Process -Name cleanmgr -ErrorAction SilentlyContinue) -and ((Get-Date) -lt $sinir)) { Start-Sleep -Seconds 3 }
    $bitmedi = [bool](Get-Process -Name cleanmgr -ErrorAction SilentlyContinue)
    $fark = (BosAlan) - $once
    Get-ChildItem -LiteralPath $kok -ErrorAction SilentlyContinue | ForEach-Object { Remove-ItemProperty -LiteralPath $_.PSPath -Name $bayrak -ErrorAction SilentlyContinue }
    if ($bitmedi) { Uyari 'Disk Temizleme 60 dakikada bitmedi; arka planda çalışmaya devam ediyor ve kendiliğinden kapanacak.' }
    elseif ($fark -gt 0) { Tamam ('Disk Temizleme tamamlandı: {0} yer açıldı.' -f (BoyutYaz $fark)) }
    else { Tamam 'Disk Temizleme tamamlandı.' }
    if ($WindowsOld -and -not $bitmedi) {
        if (Test-Path -LiteralPath (Join-Path $env:SystemDrive 'Windows.old')) { Uyari 'Windows.old tamamen kaldırılamadı; Ayarlar > Sistem > Depolama > Geçici dosyalar bölümünden silebilirsin.' }
        else { Tamam 'Eski Windows kurulumu (Windows.old) kaldırıldı.' }
    }
}

function GeriDonusumKutusu {
    try { Clear-RecycleBin -Force -ErrorAction Stop; Tamam 'Geri Dönüşüm Kutusu boşaltıldı.' }
    catch { Bilgi 'Geri Dönüşüm Kutusu zaten boş ya da boşaltılamadı.' }
}

function DnsTemizle {
    & ipconfig.exe /flushdns | Out-Null
    if ($LASTEXITCODE -eq 0) { Tamam 'DNS önbelleği temizlendi.' }
}

function DismOnar {
    Bilgi 'Windows görüntüsü denetlenip onarılıyor (10-30 dk). Yüzde göstergesi uzun süre aynı yerde durabilir; bu normaldir.'
    & dism.exe /Online /NoRestart /Cleanup-Image /RestoreHealth "/LogPath:$(Join-Path $BKM.Klasor 'dism-onarim.log')"
    $kod = $LASTEXITCODE
    if ($kod -eq 0) { Tamam 'DISM: Windows görüntüsü sağlıklı (gerekiyorsa onarıldı).' }
    elseif ($kod -eq 3010) { Tamam 'DISM: onarım tamamlandı, yeniden başlatma gerekiyor.'; $BKM.YenidenBaslat = $true }
    else {
        $hex = '0x{0:X8}' -f $kod
        Uyari "DISM onarımı tamamlanamadı (hata kodu $hex)."
        if ($hex -in @('0x800F081F', '0x800F0906', '0x800F0907', '0x800F0950')) {
            if ($Win11) { Oner 'DISM onarım dosyalarını indiremedi. İnternet bağlantını kontrol et; sorun sürerse Ayarlar > Sistem > Kurtarma bölümündeki Windows Update ile yeniden yükleme seçeneğiyle Windows dosyalarını kişisel dosyalarına dokunmadan yenileyebilirsin.' }
            else { Oner "DISM onarım dosyalarını indiremedi. İnternet bağlantını kontrol et; sorun sürerse Microsoft'un Medya Oluşturma Aracı ile 'yükselterek onarım' yapabilirsin (dosyaların silinmez)." }
        } else {
            Oner "DISM hatası ($hex): bilgisayarı yeniden başlatıp Bakım penceresinde 'Sistem onarımı'nı yeniden çalıştır."
        }
    }
}

function SfcCalistir {
    Bilgi 'Sistem dosyaları denetleniyor (10-20 dk)...'
    $baslangicZamani = (Get-Date).AddMinutes(-1)
    & sfc.exe /scannow
    $cbs = Join-Path $env:SystemRoot 'Logs\CBS\CBS.log'
    $srSatirlari = [System.Collections.Generic.List[string]]::new()
    try {
        $akis = [IO.FileStream]::new($cbs, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        $okuyucu = [IO.StreamReader]::new($akis)
        while ($null -ne ($satir = $okuyucu.ReadLine())) {
            if (-not $satir.Contains('[SR]') -or $satir.Length -lt 19) { continue }
            $zaman = [datetime]::MinValue
            if ([datetime]::TryParseExact($satir.Substring(0, 19), 'yyyy-MM-dd HH:mm:ss', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$zaman) -and ($zaman -ge $baslangicZamani)) {
                $srSatirlari.Add($satir)
            }
        }
        $okuyucu.Close()
    } catch {}
    if ($srSatirlari.Count -gt 0) { $srSatirlari | Set-Content -LiteralPath (Join-Path $BKM.Klasor 'sfc-ayrintilar.txt') -Encoding UTF8 }
    $onarilamayan = @($srSatirlari | Where-Object { $_ -match 'Cannot repair' })
    $onarilan = @($srSatirlari | Where-Object { $_ -match 'Repairing corrupted file|Repaired file' })
    if ($srSatirlari.Count -eq 0) {
        Uyari 'SFC sonucu günlükten okunamadı.'
    } elseif ($onarilamayan.Count -gt 0) {
        Uyari ('SFC {0} dosyayı onaramadı.' -f $onarilamayan.Count)
        Oner "Bilgisayarı yeniden başlatıp 'Sistem onarımı'nı bir kez daha çalıştır. Sorun sürerse Windows'u kişisel dosyalarına dokunmadan yeniden yükle (Ayarlar > Sistem > Kurtarma)."
        $BKM.YenidenBaslat = $true
    } elseif ($onarilan.Count -gt 0) {
        Tamam 'SFC bozuk sistem dosyalarını buldu ve onardı.'
        $BKM.YenidenBaslat = $true
    } else {
        Tamam 'SFC: sistem dosyalarında bozulma bulunmadı.'
    }
}

function BilesenTemizligi {
    Bilgi 'Eski güncelleme bileşenleri temizleniyor (WinSxS). Bu adım uzun sürebilir.'
    & dism.exe /Online /NoRestart /Cleanup-Image /StartComponentCleanup "/LogPath:$(Join-Path $BKM.Klasor 'dism-bilesen-temizligi.log')"
    if ($LASTEXITCODE -eq 0) { Tamam 'Eski güncelleme bileşenleri temizlendi.' }
    else { Uyari ('Bileşen temizliği tamamlanamadı (kod 0x{0:X8}); yeniden başlattıktan sonra tekrar denenebilir.' -f $LASTEXITCODE) }
}

function DiskleriDenetle {
    param([bool]$Planla)
    foreach ($bolum in @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' -ErrorAction SilentlyContinue | Where-Object { $_.FileSystem -eq 'NTFS' })) {
        $harf = [string]$bolum.DeviceID
        Bilgi ('{0} taranıyor (çevrimiçi tarama; bu sırada bilgisayarı kullanabilirsin)...' -f $harf)
        & chkdsk.exe $harf /scan
        $kod = $LASTEXITCODE
        if ($kod -in 0, 1, 2) {
            Tamam ('{0} dosya sistemi sağlıklı.' -f $harf)
        } else {
            Uyari ('{0} sürücüsünde dosya sistemi hatası bulundu.' -f $harf)
            if ($Planla) {
                & fsutil.exe dirty set $harf | Out-Null
                Tamam ('{0} bir sonraki açılışta onarılacak (o açılış birkaç dakika uzun sürebilir).' -f $harf)
                $BKM.YenidenBaslat = $true
                if ($CiftOnyukleme) { Oner "Disk onarımı bekliyor: bir sonraki açılışta Windows'u seç; onarım bitmeden Linux bu diski bağlamayabilir." }
            } else {
                Oner ("{0} için: yönetici komut isteminde 'chkdsk {0} /spotfix' çalıştırıp yeniden başlat." -f $harf)
            }
        }
    }
}

function DefenderTara {
    $mp = $null
    try { $mp = Get-MpComputerStatus -ErrorAction Stop } catch {}
    if (-not $mp) {
        Bilgi 'Microsoft Defender durumu okunamadı (başka bir antivirüs kullanılıyor olabilir); tarama atlandı.'
        Oner 'Başka bir antivirüs kullanıyorsan onunla bütün diskleri kapsayan tam tarama yap.'
        return
    }
    $mod = [string]$mp.AMRunningMode
    if (-not $mp.AntivirusEnabled -or ($mod -and $mod -ne 'Normal')) {
        Bilgi "Microsoft Defender etkin değil ($mod); tarama atlandı."
        Oner 'Başka bir antivirüs kullanıyorsan onunla bütün diskleri kapsayan tam tarama yap.'
        return
    }
    $sabit = @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' -ErrorAction SilentlyContinue | Where-Object { $_.Size })
    $cikarilabilir = @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=2' -ErrorAction SilentlyContinue | Where-Object { $_.Size })
    $veri = 0.0
    foreach ($d in $sabit) { $veri += [double]$d.Size - [double]$d.FreeSpace }
    Bilgi ('Taranacak diskler: {0} (içlerindeki toplam veri {1})' -f (($sabit | ForEach-Object { $_.DeviceID }) -join ', '), (BoyutYaz $veri))
    if ($cikarilabilir.Count -gt 0) {
        Bilgi ('Takılı USB / çıkarılabilir diskler de taranacak: {0}' -f (($cikarilabilir | ForEach-Object { $_.DeviceID }) -join ', '))
    }
    if ($CiftOnyukleme) {
        Bilgi 'Linux bölümleri (ör. CachyOS) Windows tarafından okunamadığı için buradan taranamaz; ortak NTFS disk taranır.'
    }
    Bilgi 'Virüs tanımları güncelleniyor...'
    try { Update-MpSignature -ErrorAction Stop } catch { Bilgi 'Tanımlar güncellenemedi (internet bağlantısını kontrol et); mevcut tanımlarla taranıyor.' }
    $taramaBasi = Get-Date
    Bilgi 'Tam tarama başladı. Bu sırada bilgisayarı kullanabilirsin; ilerleme Windows Güvenliği > Virüs ve tehdit koruması bölümünde de görünür.'
    $basarili = 0
    if (MpTaramaCalistir @{ ScanType = 'FullScan' } 'Tam tarama (bütün sabit diskler)') { $basarili++ }
    foreach ($surucu in $cikarilabilir) {
        $yol = '{0}\' -f $surucu.DeviceID
        if (MpTaramaCalistir @{ ScanType = 'CustomScan'; ScanPath = $yol } ('{0} sürücüsü' -f $surucu.DeviceID)) { $basarili++ }
    }
    $tehditler = @(Get-MpThreatDetection -ErrorAction SilentlyContinue | Where-Object { $_.InitialDetectionTime -ge $taramaBasi })
    if ($tehditler.Count -gt 0) {
        Uyari ('Microsoft Defender {0} tehdit buldu.' -f $tehditler.Count)
        Oner "Windows Güvenliği > Virüs ve tehdit koruması > Koruma geçmişi bölümünden bulunanları incele. Temizlenemeyen varsa aynı bölümde Tarama seçenekleri > Microsoft Defender çevrimdışı taramasını çalıştır (bilgisayar yeniden başlar)."
    } elseif ($basarili -gt 0) {
        Tamam ('Virüs taraması tamamlandı: {0} diskte tehdit bulunmadı.' -f ($sabit.Count + $cikarilabilir.Count))
    }
}

function HizmetleriOnar {
    $liste = @(
        @{ Ad = 'wuauserv';         Tur = 'demand' },
        @{ Ad = 'bits';             Tur = 'demand' },
        @{ Ad = 'cryptsvc';         Tur = 'auto' },
        @{ Ad = 'TrustedInstaller'; Tur = 'demand' },
        @{ Ad = 'UsoSvc';           Tur = 'delayed-auto' },
        @{ Ad = 'msiserver';        Tur = 'demand' },
        @{ Ad = 'W32Time';          Tur = 'demand' }
    )
    $duzeltilen = 0
    foreach ($oge in $liste) {
        $hizmet = Get-Service -Name $oge.Ad -ErrorAction SilentlyContinue
        if ($hizmet -and ([string]$hizmet.StartType -eq 'Disabled')) {
            & sc.exe config $oge.Ad start= $oge.Tur | Out-Null
            if ($LASTEXITCODE -eq 0) { Tamam ('{0} hizmeti kapatılmıştı; varsayılan hâline döndürüldü.' -f $hizmet.DisplayName); $duzeltilen++ }
            else { Uyari ('{0} hizmeti düzeltilemedi.' -f $hizmet.DisplayName) }
        }
    }
    $bakimYolu = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\Maintenance'
    $bakimKapali = (Get-ItemProperty -LiteralPath $bakimYolu -Name MaintenanceDisabled -ErrorAction SilentlyContinue).MaintenanceDisabled
    if ($bakimKapali -eq 1) {
        Remove-ItemProperty -LiteralPath $bakimYolu -Name MaintenanceDisabled -ErrorAction SilentlyContinue
        Tamam 'Windows otomatik bakımı kapatılmıştı; yeniden açıldı.'
        $duzeltilen++
    }
    if ($duzeltilen -eq 0) { Bilgi 'Windows Update ve bakım hizmetleri doğru ayarlı.' }
}

function SaatEsitle {
    $hizmet = Get-Service -Name W32Time -ErrorAction SilentlyContinue
    if (-not $hizmet) { return }
    if ([string]$hizmet.StartType -eq 'Disabled') { & sc.exe config W32Time start= demand | Out-Null }
    if ([string]$hizmet.Status -ne 'Running') { Start-Service -Name W32Time -ErrorAction SilentlyContinue }
    & w32tm.exe /resync 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) { Start-Sleep -Seconds 2; & w32tm.exe /resync /rediscover 2>$null | Out-Null }
    if ($LASTEXITCODE -eq 0) { Tamam 'Saat internet saatiyle eşitlendi (yanlış saat; güncelleme ve site hatalarına yol açar).' }
    else { Bilgi 'Saat eşitlenemedi (internet yok ya da saat sunucusuna ulaşılamadı).' }
}

function SimgeOnbellegi {
    $exe = Join-Path $env:SystemRoot 'System32\ie4uinit.exe'
    if (Test-Path -LiteralPath $exe) { & $exe -show; Tamam 'Simge önbelleği yenilendi.' }
}

function SurucuOrtami {
    param([string]$Harf)
    try {
        $numara = [string](Get-Partition -DriveLetter $Harf[0] -ErrorAction Stop | Get-Disk -ErrorAction Stop).Number
        $disk = Get-PhysicalDisk -ErrorAction Stop | Where-Object { [string]$_.DeviceId -eq $numara } | Select-Object -First 1
        $ortam = [string]$disk.MediaType
        if ($ortam -eq 'SSD' -or $ortam -eq '4') { return 'SSD' }
        if ($ortam -eq 'HDD' -or $ortam -eq '3') { return 'HDD' }
    } catch {}
    return '?'
}

function SuruculeriOptimizeEt {
    try {
        $trim = (& fsutil.exe behavior query DisableDeleteNotify) -join "`n"
        if ($trim -match 'NTFS DisableDeleteNotify\s*=\s*1') {
            & fsutil.exe behavior set DisableDeleteNotify NTFS 0 | Out-Null
            Tamam 'SSD için TRIM kapatılmıştı, yeniden açıldı.'
        }
    } catch {}
    & schtasks.exe /Change /TN '\Microsoft\Windows\Defrag\ScheduledDefrag' /ENABLE 2>$null | Out-Null
    $hata = 0
    $bolumler = @(Get-CimInstance Win32_Volume -Filter 'DriveType=3' -ErrorAction SilentlyContinue | Where-Object { $_.DriveLetter -and ($_.FileSystem -eq 'NTFS' -or $_.FileSystem -eq 'ReFS') })
    foreach ($bolum in $bolumler) {
        $harf = ([string]$bolum.DriveLetter).TrimEnd(':')
        $tur = SurucuOrtami $harf
        if ($tur -eq 'SSD') {
            Bilgi ('{0}: SSD - TRIM uygulanıyor...' -f $harf)
            & defrag.exe "$($harf):" /L /H /U
        } elseif ($tur -eq 'HDD') {
            $gerekli = $null
            try { $gerekli = [bool](Invoke-CimMethod -InputObject $bolum -MethodName DefragAnalysis -ErrorAction Stop).DefragRecommended } catch {}
            if ($gerekli -eq $false) { Bilgi ('{0}: HDD - parçalanma düşük, birleştirmeye gerek yok.' -f $harf); continue }
            Bilgi ('{0}: HDD - birleştiriliyor (diskin doluluğuna göre uzun sürebilir)...' -f $harf)
            & defrag.exe "$($harf):" /D /H /U
        } else {
            Bilgi ('{0}: optimize ediliyor...' -f $harf)
            & defrag.exe "$($harf):" /O /H /U
        }
        if ($LASTEXITCODE -ne 0) { $hata++ }
    }
    if ($hata -eq 0) { Tamam 'Sürücü optimizasyonu tamamlandı; haftalık otomatik optimizasyon açık.' }
    else { Uyari ('{0} sürücüde optimizasyon tam tamamlanamadı (ayrıntılar işlem günlüğünde).' -f $hata) }
}

function IntelRaptorMasaustu {
    if ($IslemciAdi -notmatch 'i(5-1[34]6|7-1[34]7|9-1[34]9)\d\d') { return $false }
    if ($IslemciAdi -match '\d{5}(H|HX|U|P)\b') { return $false }
    return $true
}

function IntelMikrokodu {
    try {
        $veri = [byte[]](Get-ItemProperty -LiteralPath 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0' -Name 'Update Revision' -ErrorAction Stop).'Update Revision'
    } catch { return $null }
    if ($null -eq $veri -or $veri.Length -lt 8) { return $null }
    return [BitConverter]::ToUInt32($veri, 4)
}

function IntelMikrokodOnerisi {
    return "Anakart üreticisinin destek sayfasından 0x12F (ya da daha yeni) mikrokod içeren en güncel BIOS'u kur ve BIOS'ta 'Intel Default Settings' profilini kullan."
}

function RaporIntelMikrokod {
    param($r)
    if (-not (IntelRaptorMasaustu)) { return }
    $surum = IntelMikrokodu
    if ($null -eq $surum) { return }
    $r.Add(('  Mikrokod        : 0x{0:X}' -f $surum))
    if ($surum -ge 0x100 -and $surum -lt 0x12F) {
        Uyari ('İşlemci mikrokodu eski (0x{0:X}). 13. ve 14. nesil Intel işlemcilerdeki kararsızlık sorununa karşı en az 0x12F gerekiyor.' -f $surum)
        Oner (IntelMikrokodOnerisi)
    }
}

function BaslangicProgramlari {
    $kapali = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($kok in @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved',
                       'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved')) {
        foreach ($alt in @('Run', 'Run32', 'StartupFolder')) {
            try {
                $anahtar = Get-Item -LiteralPath (Join-Path $kok $alt) -ErrorAction Stop
                foreach ($ad in $anahtar.GetValueNames()) {
                    $veri = $anahtar.GetValue($ad)
                    if (($veri -is [byte[]]) -and ($veri.Length -gt 0) -and (($veri[0] -band 1) -eq 1)) { [void]$kapali.Add($ad) }
                }
            } catch {}
        }
    }
    @(Get-CimInstance Win32_StartupCommand -ErrorAction SilentlyContinue | Where-Object {
        [string]$_.Location -notmatch 'S-1-5-(18|19|20)(\\|$)' -and -not ($kapali.Contains([string]$_.Name) -or $kapali.Contains([string]$_.Caption) -or
              $kapali.Contains([string]$_.Command) -or $kapali.Contains(([string]$_.Name) + '.lnk'))
    })
}

function GpuUygulamasi {
    param([string]$Ad)
    if ($Ad -match 'NVIDIA') { return 'NVIDIA App' }
    if ($Ad -match 'AMD|Radeon') { return 'AMD Software: Adrenalin Edition' }
    if ($Ad -match 'Intel') { return 'Intel Graphics Software' }
    return 'üreticinin destek sayfası'
}

function DokumCozucuYukle {
    try {
        if (-not ('BakimAraci.Dokum' -as [type])) {
            Add-Type -ErrorAction Stop -IgnoreWarnings -TypeDefinition @'
    using System;
    using System.Collections.Generic;
    using System.IO;
    using System.Text;

    namespace BakimAraci {
        public class DokumSonucu {
            public bool Gecerli;
            public bool Kucuk;
            public uint Kod;
            public ulong P1;
            public ulong P2;
            public ulong P3;
            public ulong P4;
            public string[] YiginSuruculeri = new string[0];
            public string[] ParametreSuruculeri = new string[0];
            public string BozukSurucu = "";
            public string Not = "";
        }

        public static class Dokum {
            const int UstBilgiBoyu = 0x2000;
            const long EnBuyukKucukDokum = 64L * 1024 * 1024;

            static uint U32(byte[] b, long o) {
                if (o < 0 || o + 4 > b.Length) return 0;
                return BitConverter.ToUInt32(b, (int)o);
            }

            static ulong U64(byte[] b, long o) {
                if (o < 0 || o + 8 > b.Length) return 0;
                return BitConverter.ToUInt64(b, (int)o);
            }

            static bool AdGecerli(string s) {
                if (string.IsNullOrEmpty(s) || s.Length < 5 || s.Length > 64) return false;
                foreach (char c in s) {
                    if (c < (char)0x21 || c > (char)0x7E) return false;
                }
                string l = s.ToLowerInvariant();
                return l.EndsWith(".sys", StringComparison.Ordinal) || l.EndsWith(".dll", StringComparison.Ordinal) ||
                       l.EndsWith(".exe", StringComparison.Ordinal);
            }

            static string Oku(byte[] b, long o, long karakter) {
                if (karakter <= 0 || karakter > 300 || o < 0 || o + karakter * 2 > b.Length) return null;
                string s = Encoding.Unicode.GetString(b, (int)o, (int)(karakter * 2));
                int z = s.IndexOf('\0');
                if (z >= 0) s = s.Substring(0, z);
                int k = s.LastIndexOf('\\');
                return k >= 0 ? s.Substring(k + 1) : s;
            }

            static string Dize(byte[] b, long o) {
                if (o <= 0 || o + 4 > b.Length) return null;
                long n = U32(b, o);
                string s = Oku(b, o + 4, n);
                if (AdGecerli(s)) return s;
                s = Oku(b, o + 4, n / 2);
                return AdGecerli(s) ? s : null;
            }

            static bool Cekirdek(ulong a) {
                return (a >> 47) == 0x1FFFFUL;
            }

            static string Bul(ulong adres, List<string> adlar, List<ulong> tabanlar, List<ulong> sonlar) {
                for (int k = 0; k < adlar.Count; k++) {
                    if (adres >= tabanlar[k] && adres < sonlar[k]) return adlar[k];
                }
                return null;
            }

            static byte[] DosyaOku(FileStream fs, int n) {
                byte[] b = new byte[n];
                int toplam = 0;
                while (toplam < n) {
                    int k = fs.Read(b, toplam, n - toplam);
                    if (k <= 0) break;
                    toplam += k;
                }
                if (toplam < n) Array.Resize(ref b, toplam);
                return b;
            }

            public static DokumSonucu Coz(string yol) {
                return Coz(yol, true);
            }

            public static DokumSonucu Coz(string yol, bool ayrinti) {
                DokumSonucu r = new DokumSonucu();
                try {
                    using (FileStream fs = new FileStream(yol, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) {
                        long uzunluk = fs.Length;
                        byte[] bas = DosyaOku(fs, (int)Math.Min(uzunluk, (long)UstBilgiBoyu));
                        if (bas.Length < 0x60) { r.Not = "kisa dosya"; return r; }
                        if (Encoding.ASCII.GetString(bas, 0, 8) != "PAGEDU64") { r.Not = "64 bit cekirdek dokumu degil"; return r; }
                        r.Kod = U32(bas, 0x38);
                        r.P1 = U64(bas, 0x40);
                        r.P2 = U64(bas, 0x48);
                        r.P3 = U64(bas, 0x50);
                        r.P4 = U64(bas, 0x58);
                        r.Gecerli = true;
                        if (!ayrinti) return r;
                        if (U32(bas, 0xF98) != 4) { r.Not = "kucuk dokum degil"; return r; }
                        if (uzunluk <= UstBilgiBoyu + 0x80 || uzunluk > EnBuyukKucukDokum) { r.Not = "beklenmeyen boyut"; return r; }
                        fs.Position = 0;
                        byte[] b = DosyaOku(fs, (int)uzunluk);
                        if (b.Length == uzunluk) Ayrintilar(b, r);
                    }
                } catch (Exception hata) {
                    r.Not = hata.Message;
                }
                return r;
            }

            static void Ayrintilar(byte[] b, DokumSonucu r) {
                const long T = 0x2000;
                long yiginOff = U32(b, T + 0x28);
                long yiginBoy = U32(b, T + 0x2C);
                long listeOff = U32(b, T + 0x30);
                long adet = U32(b, T + 0x34);
                long havuzOff = U32(b, T + 0x38);
                long bozukOff = U32(b, T + 0x40);
                if (adet < 3 || adet > 4000 || listeOff <= T || listeOff >= b.Length) { r.Not = "surucu listesi yok"; return; }

                int adim = 0;
                long adTabani = -1;
                foreach (long taban in new long[] { 0, havuzOff }) {
                    for (int s = 0x40; s <= 0x200 && adim == 0; s += 8) {
                        if (listeOff + s * adet > b.Length) break;
                        Dictionary<string, bool> farkli = new Dictionary<string, bool>(StringComparer.OrdinalIgnoreCase);
                        bool tamam = true;
                        for (long i = 0; i < adet && tamam; i++) {
                            string ad = Dize(b, taban + U32(b, listeOff + i * s));
                            if (ad == null) tamam = false; else farkli[ad] = true;
                        }
                        if (tamam && farkli.Count * 10L >= adet * 9) { adim = s; adTabani = taban; }
                    }
                    if (adim != 0) break;
                }
                if (adim == 0) { r.Not = "surucu listesi cozumlenemedi"; return; }

                int tabanOff = -1;
                for (int o = 8; o + 20 <= adim && tabanOff < 0; o += 8) {
                    long uygun = 0;
                    for (long i = 0; i < adet; i++) {
                        long e = listeOff + i * adim;
                        ulong a = U64(b, e + o);
                        ulong giris = U64(b, e + o + 8);
                        ulong boy = U32(b, e + o + 16);
                        if (Cekirdek(a) && (a & 0xFFFUL) == 0 && boy >= 0x1000 && boy <= 0x20000000 &&
                            (giris == 0 || (giris >= a && giris < a + boy))) uygun++;
                    }
                    if (uygun * 10 >= adet * 9) tabanOff = o;
                }
                if (tabanOff < 0) { r.Not = "surucu adresleri cozumlenemedi"; return; }

                List<string> adlar = new List<string>();
                List<ulong> tabanlar = new List<ulong>();
                List<ulong> sonlar = new List<ulong>();
                for (long i = 0; i < adet; i++) {
                    long e = listeOff + i * adim;
                    adlar.Add(Dize(b, adTabani + U32(b, e)));
                    ulong a = U64(b, e + tabanOff);
                    tabanlar.Add(a);
                    sonlar.Add(a + U32(b, e + tabanOff + 16));
                }
                r.Kucuk = true;

                List<string> param = new List<string>();
                foreach (ulong p in new ulong[] { r.P1, r.P2, r.P3, r.P4 }) {
                    string ad = Bul(p, adlar, tabanlar, sonlar);
                    if (ad != null && !param.Contains(ad)) param.Add(ad);
                }
                r.ParametreSuruculeri = param.ToArray();

                List<string> yigin = new List<string>();
                if (yiginOff > 0 && yiginBoy > 0 && yiginOff + yiginBoy <= b.Length) {
                    for (long o = yiginOff; o + 8 <= yiginOff + yiginBoy && yigin.Count < 12; o += 8) {
                        ulong v = U64(b, o);
                        if (!Cekirdek(v)) continue;
                        string ad = Bul(v, adlar, tabanlar, sonlar);
                        if (ad != null && !yigin.Contains(ad)) yigin.Add(ad);
                    }
                }
                r.YiginSuruculeri = yigin.ToArray();

                if (bozukOff > 0 && bozukOff < b.Length) {
                    string ad = Dize(b, bozukOff);
                    if (ad != null) r.BozukSurucu = ad;
                }
            }
        }
    }
'@
        }
        return $true
    } catch {
        return $false
    }
}

function DurdurmaKodu {
    param([uint32]$Kod)
    $tablo = @{
        '1'   = @('APC_INDEX_MISMATCH', 'Bir sürücü çekirdek iş parçacığı durumunu bozdu.', 'surucu')
        'A'   = @('IRQL_NOT_LESS_OR_EQUAL', 'Bir sürücü ya da çekirdek bileşeni geçersiz bir bellek adresine erişti.', 'surucu')
        '19'  = @('BAD_POOL_HEADER', 'Çekirdek bellek havuzu bozuldu; çoğunlukla bir sürücü, bazen RAM kaynaklı.', 'bellek')
        '1A'  = @('MEMORY_MANAGEMENT', 'Bellek yönetiminde ciddi hata; çoğunlukla RAM kararsızlığı (XMP/EXPO, hız aşırtma) ya da bir sürücü.', 'bellek')
        '1E'  = @('KMODE_EXCEPTION_NOT_HANDLED', 'Çekirdekte çalışan bir bileşen (genellikle sürücü) yakalanmayan bir hata üretti.', 'surucu')
        '24'  = @('NTFS_FILE_SYSTEM', 'NTFS dosya sisteminde hata; disk ya da dosya sistemi bozulması.', 'disk')
        '2E'  = @('DATA_BUS_ERROR', 'Bellek veri yolunda hata; çoğunlukla RAM.', 'bellek')
        '3D'  = @('INTERRUPT_EXCEPTION_NOT_HANDLED', 'Bir sürücünün donanım kesmesini işleyen parçası hata verdi.', 'surucu')
        '3B'  = @('SYSTEM_SERVICE_EXCEPTION', 'Bir sistem çağrısı sırasında hata oluştu; çoğunlukla sürücü, bazen bellek kaynaklı.', 'surucu')
        '4E'  = @('PFN_LIST_CORRUPT', 'Bellek sayfa listesi bozuldu; RAM ya da bir sürücü.', 'bellek')
        '50'  = @('PAGE_FAULT_IN_NONPAGED_AREA', 'Var olmayan belleğe erişildi; sürücü, RAM ya da disk kaynaklı olabilir.', 'bellek')
        '74'  = @('BAD_SYSTEM_CONFIG_INFO', 'Windows kayıt defterinin sistem bölümü bozuk.', 'sistem')
        '77'  = @('KERNEL_STACK_INPAGE_ERROR', 'Çekirdek verisi sayfa dosyasından okunamadı; disk ya da RAM sorunu.', 'disk')
        '7A'  = @('KERNEL_DATA_INPAGE_ERROR', 'Diskten belleğe veri okunamadı; disk, kablo ya da RAM sorunu.', 'disk')
        '7B'  = @('INACCESSIBLE_BOOT_DEVICE', 'Windows açılırken sistem diskine erişemedi.', 'disk')
        '7C'  = @('BUGCODE_NDIS_DRIVER', 'Ağ (NDIS) sürücüsünde hata.', 'surucu')
        '7E'  = @('SYSTEM_THREAD_EXCEPTION_NOT_HANDLED', 'Bir sistem iş parçacığı (genellikle sürücü) yakalanmayan bir hata üretti.', 'surucu')
        '7F'  = @('UNEXPECTED_KERNEL_MODE_TRAP', 'İşlemci beklenmeyen bir durumla karşılaştı; donanım, hız aşırtma ya da sürücü kaynaklı.', 'donanim')
        '80'  = @('NMI_HARDWARE_FAILURE', 'Donanım ciddi bir hata bildirdi.', 'donanim')
        '9C'  = @('MACHINE_CHECK_EXCEPTION', 'İşlemci donanım hatası bildirdi.', 'donanim')
        '9F'  = @('DRIVER_POWER_STATE_FAILURE', 'Bir sürücü uyku, uyanma ya da kapanma geçişini zamanında tamamlayamadı.', 'surucu')
        'A0'  = @('INTERNAL_POWER_ERROR', 'Güç yönetiminde (uyku / hazırda bekletme) iç hata.', 'surucu')
        'A5'  = @('ACPI_BIOS_ERROR', 'BIOS ile Windows arasındaki güç yönetimi (ACPI) bilgisi hatalı.', 'bios')
        'BE'  = @('ATTEMPTED_WRITE_TO_READONLY_MEMORY', 'Bir sürücü salt okunur belleğe yazmaya çalıştı.', 'surucu')
        'C1'  = @('SPECIAL_POOL_DETECTED_MEMORY_CORRUPTION', 'Bir sürücü ayrılmış belleğin dışına yazdı.', 'surucu')
        'C2'  = @('BAD_POOL_CALLER', 'Bir sürücü çekirdek belleğini hatalı kullandı.', 'surucu')
        'C4'  = @('DRIVER_VERIFIER_DETECTED_VIOLATION', 'Sürücü Doğrulayıcı (Driver Verifier) hatalı bir sürücü yakaladı.', 'surucu')
        'C5'  = @('DRIVER_CORRUPTED_EXPOOL', 'Bir sürücü çekirdek bellek havuzunu bozdu.', 'surucu')
        'CA'  = @('PNP_DETECTED_FATAL_ERROR', 'Tak ve Kullan yöneticisi ciddi bir sürücü hatasıyla karşılaştı.', 'surucu')
        'CE'  = @('DRIVER_UNLOADED_WITHOUT_CANCELLING_PENDING_OPERATIONS', 'Bir sürücü bekleyen işlemlerini kapatmadan kaldırıldı.', 'surucu')
        'D1'  = @('DRIVER_IRQL_NOT_LESS_OR_EQUAL', 'Bir sürücü geçersiz bir bellek adresine erişti (sıklıkla ağ, ses, USB ya da ekran kartı sürücüsü).', 'surucu')
        'D5'  = @('DRIVER_PAGE_FAULT_IN_FREED_SPECIAL_POOL', 'Bir sürücü serbest bırakılmış belleğe erişti.', 'surucu')
        'E6'  = @('DRIVER_VERIFIER_DMA_VIOLATION', 'Bir sürücü ya da aygıt doğrudan bellek erişimini (DMA) hatalı kullandı.', 'surucu')
        'EA'  = @('THREAD_STUCK_IN_DEVICE_DRIVER', 'Ekran kartı sürücüsü sonsuz döngüye girdi.', 'gpu')
        'ED'  = @('UNMOUNTABLE_BOOT_VOLUME', 'Windows sistem bölümünü bağlayamadı.', 'disk')
        'EF'  = @('CRITICAL_PROCESS_DIED', 'Kritik bir Windows işlemi kapandı; sistem dosyası bozulması, disk ya da sürücü kaynaklı.', 'sistem')
        'F4'  = @('CRITICAL_OBJECT_TERMINATION', 'Kritik bir işlem beklenmedik biçimde sona erdi; çoğunlukla disk / depolama sorunu.', 'disk')
        'F7'  = @('DRIVER_OVERRAN_STACK_BUFFER', 'Bir sürücü yığın belleğinin sınırını aştı.', 'surucu')
        'FC'  = @('ATTEMPTED_EXECUTE_OF_NOEXECUTE_MEMORY', 'Bir sürücü çalıştırılamaz bellekteki kodu çalıştırmaya çalıştı.', 'surucu')
        'FE'  = @('BUGCODE_USB_DRIVER', 'USB sürücüsünde hata (USB aygıtı, hub ya da denetleyici).', 'surucu')
        '101' = @('CLOCK_WATCHDOG_TIMEOUT', 'Bir işlemci çekirdeği yanıt vermedi; işlemci kararsızlığı, hız aşırtma ya da BIOS kaynaklı.', 'islemci')
        '109' = @('CRITICAL_STRUCTURE_CORRUPTION', 'Çekirdek veri yapıları bozuldu; sürücü ya da RAM kaynaklı.', 'bellek')
        '10D' = @('WDF_VIOLATION', 'Bir sürücü (KMDF) kurallara aykırı davrandı.', 'surucu')
        '10E' = @('VIDEO_MEMORY_MANAGEMENT_INTERNAL', 'Ekran kartı bellek yönetiminde hata.', 'gpu')
        '113' = @('VIDEO_DXGKRNL_FATAL_ERROR', 'DirectX grafik çekirdeğinde ölümcül hata.', 'gpu')
        '116' = @('VIDEO_TDR_FAILURE', 'Ekran kartı sürücüsü yanıt vermedi ve kurtarılamadı.', 'gpu')
        '117' = @('VIDEO_TDR_TIMEOUT_DETECTED', 'Ekran kartı sürücüsü zaman aşımına uğradı (Windows kurtardı).', 'gpu')
        '119' = @('VIDEO_SCHEDULER_INTERNAL_ERROR', 'Ekran kartı iş zamanlayıcısında hata.', 'gpu')
        '124' = @('WHEA_UNCORRECTABLE_ERROR', 'Donanım düzeltilemeyen bir hata bildirdi (işlemci, RAM, hız aşırtma ya da voltaj).', 'donanim')
        '12B' = @('FAULTY_HARDWARE_CORRUPTED_PAGE', 'Donanım hatası belleği bozdu (çoğunlukla RAM).', 'bellek')
        '133' = @('DPC_WATCHDOG_VIOLATION', 'Bir sürücü işlemciyi çok uzun süre meşgul etti (sıklıkla SSD / depolama, ağ ya da ekran kartı sürücüsü).', 'surucu')
        '139' = @('KERNEL_SECURITY_CHECK_FAILURE', 'Çekirdek veri bütünlüğü bozuldu; sürücü ya da RAM kaynaklı.', 'bellek')
        '13A' = @('KERNEL_MODE_HEAP_CORRUPTION', 'Çekirdek belleği (heap) bozuldu; çoğunlukla bir sürücü.', 'surucu')
        '141' = @('VIDEO_ENGINE_TIMEOUT_DETECTED', 'Ekran kartı motoru zaman aşımına uğradı (Windows kurtardı).', 'gpu')
        '144' = @('BUGCODE_USB3_DRIVER', 'USB 3 sürücüsünde hata (USB aygıtı, kablo ya da denetleyici).', 'surucu')
        '149' = @('REFS_FILE_SYSTEM', 'ReFS dosya sisteminde hata.', 'disk')
        '154' = @('UNEXPECTED_STORE_EXCEPTION', 'Bellek sıkıştırma deposunda hata; çoğunlukla disk, bazen RAM.', 'disk')
        '164' = @('WIN32K_CRITICAL_FAILURE', 'Windows pencere sisteminde kritik hata.', 'sistem')
        '18B' = @('SECURE_KERNEL_ERROR', 'Güvenli çekirdekte (VBS / bellek bütünlüğü) hata; sürücü ya da donanım.', 'surucu')
        '193' = @('VIDEO_DXGKRNL_LIVEDUMP', 'DirectX grafik çekirdeği tanılama dökümü aldı (Windows kurtardı).', 'gpu')
        '1A8' = @('BUGCODE_WIFIADAPTER_DRIVER', 'Wi-Fi sürücüsü yanıt vermedi.', 'surucu')
        '1B0' = @('VIDEO_MINIPORT_FAILED_LIVEDUMP', 'Ekran kartı sürücüsü hata verdi (Windows kurtardı).', 'gpu')
        '1B8' = @('VIDEO_MINIPORT_BLACK_SCREEN_LIVEDUMP', 'Ekran kartı siyah ekran sorunu yaşadı (Windows kurtardı).', 'gpu')
        '1C7' = @('STORE_DATA_STRUCTURE_CORRUPTION', 'Bellek deposu veri yapısı bozuldu; RAM ya da disk.', 'bellek')
        '1C8' = @('MANUALLY_INITIATED_POWER_BUTTON_HOLD', 'Bilgisayar donduğu için güç tuşu basılı tutuldu.', 'donma')
    }
    $anahtar = '{0:X}' -f ([uint32]($Kod -band 0x0FFFFFFF))
    $bilgi = $tablo[$anahtar]
    if ($bilgi) { return [pscustomobject]@{ Ad = $bilgi[0]; Anlam = $bilgi[1]; Tur = $bilgi[2] } }
    return [pscustomobject]@{ Ad = ''; Anlam = "Bu kod için hazır açıklama yok; kodu Microsoft'un 'Bug Check Code Reference' sayfasında arayabilirsin."; Tur = 'diger' }
}

function ModulAciklamasi {
    param([string]$Modul, [string]$Uygulama)
    $m = $Modul.ToLowerInvariant()
    if ($m -match '^(nvwgf2umx?|nvd3dumx?|nvoglv(64|32)|nvldumdx?|nvgpucomp(64|32)|nvapi(64)?|nvcuda(64)?)\.dll$') { return @('NVIDIA ekran kartı sürücüsü (oyun içi bileşen)', 'gpu') }
    if ($m -match '^_?nvngx(_\w+)?\.dll$') { return @('NVIDIA DLSS', 'gpu') }
    if ($m -match '^(atidxx(64|32)|amdxx(64|32)|amdxc(64|32)|atiumd(64|ag|a)|amdvlk(64|32)|atio6axx|amdihk(64|32))\.dll$') { return @('AMD ekran kartı sürücüsü (oyun içi bileşen)', 'gpu') }
    if ($m -match '^(igd10iumd(64|32)|igd12umd(64|32)|igd11dxva(64|32)|igdumdim(64|32)|ig9icd(64|32)|igxelpicd(64|32)|igc(64|32)|igvk(64|32))\.dll$') { return @('Intel grafik sürücüsü (oyun içi bileşen)', 'gpu') }
    if ($m -match '^(d3d11|d3d12|d3d12core|dxgi|d3d9|dxcore|d3dcompiler_47)\.dll$') { return @('DirectX (Windows grafik bileşeni)', 'directx') }
    if ($m -match '^vulkan-1\.dll$') { return @('Vulkan', 'directx') }
    if ($m -match '^gameoverlayrenderer(64)?\.dll$') { return @('Steam katmanı (overlay)', 'katman') }
    if ($m -match '^discordhook(64)?\.dll$') { return @('Discord katmanı (overlay)', 'katman') }
    if ($m -match '^rtsshooks(64)?\.dll$') { return @('RivaTuner / MSI Afterburner katmanı', 'katman') }
    if ($m -match '^nvspcap(64)?\.dll$') { return @('NVIDIA App katmanı (kayıt / ekran görüntüsü)', 'katman') }
    if ($m -match '^igo(64|32)\.dll$') { return @('EA app katmanı (overlay)', 'katman') }
    if ($m -match '^eosovh-win(64|32)-shipping\.dll$') { return @('Epic Games katmanı (overlay)', 'katman') }
    if ($m -match '^graphics-hook(64|32)\.dll$') { return @('OBS oyun yakalama', 'katman') }
    if ($m -match '^(easyanticheat\w*|beclient\w*)\.dll$') { return @('hile önleyici (Easy Anti-Cheat / BattlEye)', 'hileonleyici') }
    if ($m -match '^oo2core_\d+_win(64|32)\.dll$') { return @('Oodle (oyun verisini açan kitaplık)', 'oodle') }
    if ($m -match '^(ucrtbase|vcruntime140(_1)?|msvcp140(_\w+)?|msvcr\d+)\.dll$') { return @('Visual C++ çalışma zamanı', 'calismazamani') }
    if ($m -match '^(clr|coreclr|clrjit)\.dll$') { return @('.NET çalışma zamanı', 'calismazamani') }
    if ($m -match '^(ntdll|kernelbase|kernel32)\.dll$') { return @('Windows çekirdek kitaplığı (genel çökme noktası)', 'genel') }
    if ($m -match '^(audioses|xaudio2_\d+|mmdevapi)\.dll$') { return @('Windows ses bileşeni', 'ses') }
    if (-not $m -or $m -eq 'unknown') { return @('bilinmeyen modül', 'bilinmiyor') }
    if ($m -eq ([string]$Uygulama).ToLowerInvariant() -or $m -match '\.exe$') { return @('programın kendisi', 'program') }
    return @('', 'diger')
}

function IstisnaAciklamasi {
    param([string]$Kod)
    switch ($Kod) {
        'c0000005' { return 'bellek erişim ihlali' }
        'c0000006' { return 'bellek sayfası diskten okunamadı' }
        'c0000409' { return 'güvenlik denetimi / programın kendini acil kapatması' }
        'c0000374' { return 'bellek (heap) bozulması' }
        'c000001d' { return 'geçersiz işlemci komutu; işlemci kararsızlığına da işaret edebilir' }
        'c0000096' { return 'ayrıcalıklı işlemci komutu' }
        'c00000fd' { return 'yığın taşması' }
        'c0000417' { return 'C çalışma zamanına geçersiz parametre' }
        '80000003' { return 'programın kendi hata durdurması' }
        'e0434352' { return '.NET özel durumu' }
        'e06d7363' { return 'C++ özel durumu' }
        '40000015' { return 'program kendini sonlandırdı' }
        'c0000142' { return 'bir DLL başlatılamadı' }
        'c0000135' { return 'gerekli bir DLL bulunamadı' }
        'c06d007e' { return 'gerekli bir DLL bulunamadı' }
        'c0000094' { return 'sıfıra bölme' }
        'c0000602' { return 'programın kendini acil kapatması' }
    }
    return ''
}

function SurucuEtiketi {
    param([string]$Ad)
    $l = $Ad.ToLowerInvariant()
    $tablo = [ordered]@{
        '^nvlddmkm\.sys$'                                                        = 'NVIDIA ekran kartı sürücüsü'
        '^(amdkmdag|atikmdag|atikmpag|amdkmpfd)\.sys$'                           = 'AMD ekran kartı sürücüsü'
        '^igdkmdn?\d*\.sys$'                                                     = 'Intel grafik sürücüsü'
        '^(dxgkrnl|dxgmms1|dxgmms2|watchdog|basicdisplay|basicrender|monitor)\.sys$' = 'Windows grafik çekirdeği (DirectX)'
        '^nvhda64v\.sys$'                                                        = 'NVIDIA HDMI / DP ses sürücüsü'
        '^(nvvad64v|nvvhci)\.sys$'                                               = 'NVIDIA sanal ses / aygıt sürücüsü'
        '^nvpcf\.sys$'                                                           = 'NVIDIA güç denetleyicisi (dizüstü)'
        '^rtkvhd64\.sys$'                                                        = 'Realtek ses sürücüsü'
        '^rt\w*x64\.sys$'                                                        = 'Realtek ağ (Ethernet) sürücüsü'
        '^e[12][a-z]\w*\.sys$'                                                   = 'Intel ağ (Ethernet) sürücüsü'
        '^netw\w+\.sys$'                                                         = 'Intel Wi-Fi sürücüsü'
        '^rtwlan\w*\.sys$'                                                       = 'Realtek Wi-Fi sürücüsü'
        '^mtkwl\w*\.sys$'                                                        = 'MediaTek Wi-Fi sürücüsü'
        '^(athw\w+|qcwlan\w*)\.sys$'                                             = 'Qualcomm Atheros Wi-Fi sürücüsü'
        '^secnvme\.sys$'                                                         = 'Samsung NVMe sürücüsü'
        '^iastor\w*\.sys$'                                                       = 'Intel RST depolama sürücüsü'
        '^(amdpsp|amdgpio2|amdi2c|amdpcidev|amdacpbus|amdsafd)\.sys$'            = 'AMD yonga seti sürücüsü'
        '^(amdfendr|amdfendrmgr)\.sys$'                                          = 'AMD Crash Defender sürücüsü'
        '^vgk\.sys$'                                                             = 'Riot Vanguard (hile önleyici)'
        '^easyanticheat\w*\.sys$'                                                = 'Easy Anti-Cheat (hile önleyici)'
        '^bedaisy\.sys$'                                                         = 'BattlEye (hile önleyici)'
        '^faceit\w*\.sys$'                                                       = 'FACEIT (hile önleyici)'
        '^(asio\d*|asusgio\d*|asupio\d*|asus\w*)\.sys$'                          = 'ASUS yardımcı sürücüsü (Armoury Crate / AI Suite)'
        '^(msio(64|32)|ntiolib\w*)\.sys$'                                        = 'MSI yardımcı sürücüsü (MSI Center)'
        '^gdrv\d?\.sys$'                                                         = 'Gigabyte yardımcı sürücüsü'
        '^rtcore(64|32)\.sys$'                                                   = 'MSI Afterburner / RivaTuner sürücüsü'
        '^winring0\w*\.sys$'                                                     = 'WinRing0 (fan, RGB ya da izleme aracı)'
        '^(hwinfo\w*|cpuz\w*|gpu-?z\w*)\.sys$'                                   = 'donanım izleme aracı (HWiNFO / CPU-Z / GPU-Z)'
        '^ene\w*\.sys$'                                                          = 'RGB aydınlatma kontrol sürücüsü (ENE)'
        '^corsair\w*\.sys$'                                                      = 'Corsair (iCUE) sürücüsü'
        '^(rzudd|rzendpt|razer\w*)\.sys$'                                        = 'Razer aygıt sürücüsü'
        '^(lgbusenum|lgvirhid|lgcorehid|logi_\w+)\.sys$'                         = 'Logitech (G HUB) sürücüsü'
        '^vigembus\.sys$'                                                        = 'ViGEm Bus (oyun kolu öykünücüsü, ör. DS4Windows)'
        '^hidhide\.sys$'                                                         = 'HidHide (oyun kolu gizleme sürücüsü)'
        '^cfosspeed\w*\.sys$'                                                    = 'cFosSpeed ağ hızlandırıcı'
        '^(mbam\w*|mwac\w*)\.sys$'                                               = 'Malwarebytes'
        '^asw\w*\.sys$'                                                          = 'Avast / AVG antivirüs'
        '^(klif|kl1|klflt|kneps|klhk|klwfp)\w*\.sys$'                            = 'Kaspersky'
        '^(bdselfpr|gzflt|trufos|avc3|avckf|bddevflt|bdelam)\.sys$'              = 'Bitdefender'
        '^(eamonm|ehdrv|epfw\w*|edevmon)\.sys$'                                  = 'ESET'
        '^(vboxdrv|vboxnetlwf|vboxsup|vboxusbmon)\.sys$'                         = 'VirtualBox'
        '^(vmci|vmx86|vmnetuserif|hcmon|vmmouse)\.sys$'                          = 'VMware'
        '^(genuineintel|authenticamd)\.sys$'                                     = 'işlemcinin donanım hatası bildirimi (Windows)'
        '^(intelppm|amdppm)\.sys$'                                               = 'işlemci güç yönetimi (Windows)'
        '^(ntfs|refs|fltmgr)\.sys$'                                              = 'Windows dosya sistemi'
        '^(storport|stornvme|storahci|disk|classpnp|partmgr|volmgr|volsnap|spaceport)\.sys$' = 'Windows depolama sürücüsü'
        '^(tcpip|ndis|netio|afd|http|fwpkclnt|netbt|netadaptercx|wificx|ndu|wfplwfs)\.sys$' = 'Windows ağ bileşeni'
        '^(usbxhci|ucx01000|usbhub3|usbport|usbhub|usbccgp|usbstor|hidclass|hidusb|kbdhid|mouhid|kbdclass|mouclass)\.sys$' = 'Windows USB / klavye / fare sürücüsü'
        '^(ks|portcls|hdaudbus|hdaudio)\.sys$'                                   = 'Windows ses sürücüsü'
        '^(bthport|bthusb|bthenum)\.sys$'                                        = 'Windows Bluetooth sürücüsü'
        '^(pci|acpi|wdf01000)\.sys$'                                             = 'Windows donanım sürücüsü (PCI / ACPI / KMDF)'
        '^(wdfilter|wdboot|wdnisdrv)\.sys$'                                      = 'Microsoft Defender'
        '^(win32k|win32kbase|win32kfull)\.sys$'                                  = 'Windows pencere sistemi'
        '^(ntoskrnl|ntkrnlmp|ntkrla57)\.exe$'                                    = 'Windows çekirdeği'
        '^hal\.dll$'                                                             = 'Windows çekirdeği'
    }
    foreach ($desen in $tablo.Keys) {
        if ($l -match $desen) { return ('{0} ({1})' -f $Ad, $tablo[$desen]) }
    }
    return $Ad
}

function SurucuFirmasi {
    param([string]$Ad)
    if (-not $BKM.ContainsKey('SurucuFirmalari')) { $BKM.SurucuFirmalari = @{} }
    if ($BKM.SurucuFirmalari.ContainsKey($Ad)) { return $BKM.SurucuFirmalari[$Ad] }
    if (-not $BKM.ContainsKey('SurucuYollari')) {
        $yollar = @{}
        foreach ($surucu in @(Get-CimInstance Win32_SystemDriver -ErrorAction SilentlyContinue)) {
            $yol = ([string]$surucu.PathName).Trim('"')
            if (-not $yol) { continue }
            $yol = $yol -replace '^\\\?\?\\', '' -replace '^\\SystemRoot\\', ($env:SystemRoot + '\') -replace '^system32\\', ($env:SystemRoot + '\System32\')
            try { $yollar[[IO.Path]::GetFileName($yol)] = $yol } catch {}
        }
        $BKM.SurucuYollari = $yollar
    }
    $firma = ''
    foreach ($yol in @($BKM.SurucuYollari[$Ad], (Join-Path $env:SystemRoot "System32\drivers\$Ad"), (Join-Path $env:SystemRoot "System32\$Ad"))) {
        if ($yol -and (Test-Path -LiteralPath $yol)) {
            try { $firma = [string](Get-Item -LiteralPath $yol -ErrorAction Stop).VersionInfo.CompanyName } catch {}
            break
        }
    }
    $BKM.SurucuFirmalari[$Ad] = $firma
    return $firma
}

function SurucuMicrosoftMu {
    param([string]$Ad)
    if ((SurucuEtiketi $Ad) -match '\((Windows|Microsoft|işlemci)') { return $true }
    return ((SurucuFirmasi $Ad) -match 'Microsoft')
}

function OlayVerisi {
    param($Olay)
    $veri = @{}
    try {
        foreach ($d in @(([xml]$Olay.ToXml()).Event.EventData.Data)) { $veri[[string]$d.Name] = [string]$d.'#text' }
    } catch {}
    return $veri
}

function YenidenBaslatan {
    param([string]$Islem)
    $dosya = ''
    $m = [regex]::Match($Islem, '([^\\\s]+\.[eE][xX][eE])')
    if ($m.Success) { $dosya = $m.Groups[1].Value }
    $kucuk = $dosya.ToLowerInvariant()
    $guncelleme = $kucuk -in 'mousocoreworker.exe', 'usoclient.exe', 'musnotification.exe', 'musnotificationux.exe', 'trustedinstaller.exe', 'wuauclt.exe'
    $aciklama = switch ($kucuk) {
        'explorer.exe'  { 'Başlat menüsünden (kullanıcı)' }
        'winlogon.exe'  { 'oturum ekranından ya da Ctrl+Alt+Del menüsünden' }
        'shutdown.exe'  { 'shutdown komutuyla (bir program ya da zamanlanmış görev)' }
        'setuphost.exe' { 'Windows sürüm yükseltmesi' }
        ''              { 'bilinmeyen işlem' }
        default         { $dosya }
    }
    if ($guncelleme) { $aciklama = 'Windows Update ({0})' -f $dosya }
    return [pscustomobject]@{ Aciklama = $aciklama; Guncelleme = $guncelleme }
}

function CokmeAnalizi {
    param([int]$Gun = 30, [switch]$DokumuSor)
    $BKM.DokumKapali = $false
    Baslik ('Çökme analizi hazırlanıyor (son {0} gün)' -f $Gun)
    Bilgi 'Olay kayıtları ve çökme dökümleri inceleniyor; hiçbir şey değiştirilmez.'
    $simdi = Get-Date
    $sinir = AdarevaSinir $simdi.AddDays(-$Gun)
    $dokumSiniri = AdarevaSinir $simdi.AddDays(-90)
    $cozucu = DokumCozucuYukle
    $uyarilar = [System.Collections.Generic.List[string]]::new()
    $oneriler = [System.Collections.Generic.List[string]]::new()
    $tur = @{}
    $supheli = @{}

    function Olay {
        param([hashtable]$Filtre)
        $Filtre['StartTime'] = $sinir
        try { return @(Get-WinEvent -FilterHashtable $Filtre -MaxEvents 5000 -ErrorAction Stop) } catch { return @() }
    }
    function Say {
        param([string]$Ad, [int]$Kac = 1)
        $tur[$Ad] = [int]$tur[$Ad] + $Kac
    }
    function BsodKaydi {
        param([datetime]$Zaman, [uint32]$Kod, $P, [string]$Dosya)
        return [pscustomobject]@{ Zaman = $Zaman; Kod = $Kod; P = @($P); Dosya = $Dosya; Eslesti = $false; Yigin = @(); Param = @(); Bozuk = ''; Wer = '' }
    }
    function UyariEkle {
        param([string]$Metin)
        if (-not $uyarilar.Contains($Metin)) { $uyarilar.Add($Metin) }
        Uyari $Metin
    }
    function OnerEkle {
        param([string]$Metin)
        if (-not $oneriler.Contains($Metin)) { $oneriler.Add($Metin) }
        Oner $Metin
    }

    $bsodOlay = @(Olay @{ LogName = 'System'; Id = 1001 } | Where-Object { $_.ProviderName -like '*WER-SystemErrorReporting*' -or $_.ProviderName -eq 'BugCheck' })
    $gucOlay  = @(Olay @{ LogName = 'System'; Id = 41 } | Where-Object { $_.ProviderName -like '*Kernel-Power*' })
    $tdrOlay  = @(Olay @{ LogName = 'System'; Id = 4101 } | Where-Object { $_.ProviderName -eq 'Display' })
    $nvOlay   = @(Olay @{ LogName = 'System'; ProviderName = 'nvlddmkm' } | Where-Object { $_.Level -le 2 })
    $wheaOlay = @(Olay @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WHEA-Logger' })
    $diskOlay = @(Olay @{ LogName = 'System'; Id = 7, 51, 153 } | Where-Object { $_.ProviderName -eq 'disk' })
    $ntfsOlay = @(Olay @{ LogName = 'System'; Id = 55 } | Where-Object { $_.ProviderName -like '*Ntfs*' })
    $dokumYok = @(Olay @{ LogName = 'System'; Id = 161, 46 } | Where-Object { $_.ProviderName -eq 'volmgr' })
    $werOlay  = @(Olay @{ LogName = 'Application'; Id = 1001 } | Where-Object { $_.ProviderName -eq 'Windows Error Reporting' })
    $cokme    = @(Olay @{ LogName = 'Application'; Id = 1000 } | Where-Object { $_.ProviderName -eq 'Application Error' })
    $donma    = @(Olay @{ LogName = 'Application'; Id = 1002 } | Where-Object { $_.ProviderName -eq 'Application Hang' })
    $planli   = @(Olay @{ LogName = 'System'; Id = 1074 } | Where-Object { $_.ProviderName -eq 'User32' })

    $bsodlar = [System.Collections.Generic.List[object]]::new()
    foreach ($e in $bsodOlay) {
        $m = [regex]::Match([string]$e.Properties[0].Value, '0x([0-9a-fA-F]+)\s*\(0x([0-9a-fA-F]+),\s*0x([0-9a-fA-F]+),\s*0x([0-9a-fA-F]+),\s*0x([0-9a-fA-F]+)\)')
        if (-not $m.Success) { continue }
        $kodHex = $m.Groups[1].Value
        if ($kodHex.Length -gt 8) { $kodHex = $kodHex.Substring($kodHex.Length - 8) }
        $parametreler = @(2..5 | ForEach-Object {
            $h = $m.Groups[$_].Value
            if ($h.Length -gt 16) { $h = $h.Substring($h.Length - 16) }
            [Convert]::ToUInt64($h, 16)
        })
        $bsodlar.Add((BsodKaydi $e.TimeCreated ([Convert]::ToUInt32($kodHex, 16)) $parametreler ([string]$e.Properties[1].Value)))
    }
    $kapanmalar = [System.Collections.Generic.List[object]]::new()
    foreach ($e in $gucOlay) {
        $veri = OlayVerisi $e
        $kod = [uint32]0
        [void][uint32]::TryParse([string]$veri['BugcheckCode'], [ref]$kod)
        $tus = [string]$veri['PowerButtonTimestamp']
        $uzunBasma = [string]$veri['LongPowerButtonPressDetected']
        $kapanmalar.Add([pscustomobject]@{ Zaman = $e.TimeCreated; Kod = $kod; GucTusu = [bool](($tus -and $tus -ne '0') -or $uzunBasma -eq 'true') })
    }
    $minidumplar = @(Get-ChildItem -LiteralPath (Join-Path $env:SystemRoot 'Minidump') -Filter '*.dmp' -File -ErrorAction SilentlyContinue |
        Where-Object { $_.LastWriteTime -ge $dokumSiniri } | Sort-Object -Property LastWriteTime -Descending)
    foreach ($f in $minidumplar) {
        $c = $null
        if ($cozucu) { try { $c = [BakimAraci.Dokum]::Coz($f.FullName) } catch {} }
        $kayit = @($bsodlar | Where-Object { $_.Dosya -eq $f.FullName }) | Select-Object -First 1
        if (-not $kayit -and $c -and $c.Gecerli) {
            $kayit = @($bsodlar | Where-Object { -not $_.Eslesti -and $_.Kod -eq $c.Kod -and [math]::Abs(($_.Zaman - $f.LastWriteTime).TotalMinutes) -lt 30 }) | Select-Object -First 1
        }
        if (-not $kayit) {
            if (-not $c -or -not $c.Gecerli -or $c.Kod -eq 0) { continue }
            $kayit = BsodKaydi $f.LastWriteTime $c.Kod @($c.P1, $c.P2, $c.P3, $c.P4) $f.FullName
            $bsodlar.Add($kayit)
        }
        if ($c -and $c.Kucuk) {
            $kayit.Yigin = @($c.YiginSuruculeri)
            $kayit.Param = @($c.ParametreSuruculeri)
            $kayit.Bozuk = [string]$c.BozukSurucu
        }
        $kayit.Dosya = $f.FullName
        $kayit.Eslesti = $true
    }
    foreach ($k in @($kapanmalar | Where-Object { $_.Kod -ne 0 })) {
        if (@($bsodlar | Where-Object { [math]::Abs(($_.Zaman - $k.Zaman).TotalMinutes) -lt 30 }).Count -eq 0) {
            $bsodlar.Add((BsodKaydi $k.Zaman $k.Kod @() ''))
        }
    }

    $lke = [System.Collections.Generic.List[object]]::new()
    foreach ($e in $werOlay) {
        $p = @($e.Properties | ForEach-Object { [string]$_.Value })
        $adNo = [array]::IndexOf($p, 'LiveKernelEvent')
        $canli = $adNo -ge 0
        if (-not $canli) { $adNo = [array]::IndexOf($p, 'BlueScreen') }
        if ($adNo -lt 0) { continue }
        $kova = [string]$p[0]
        $modul = ''
        $mm = [regex]::Match($kova, 'IMAGE_([A-Za-z0-9_\-\.]+?\.(?:[sS][yY][sS]|[dD][lL][lL]))')
        if ($mm.Success) { $modul = $mm.Groups[1].Value }
        if ($canli) {
            $hex = ''
            if ($p.Count -gt $adNo + 3) { $hex = [string]$p[$adNo + 3] }
            if ($hex -notmatch '^[0-9a-fA-F]{1,8}$') {
                $mk = [regex]::Match($kova, '0x([0-9a-fA-F]{1,8})')
                $hex = if ($mk.Success) { $mk.Groups[1].Value } else { '' }
            }
            $kod = [uint32]0
            if ($hex) { $kod = [Convert]::ToUInt32($hex, 16) }
            $lke.Add([pscustomobject]@{ Zaman = $e.TimeCreated; Kod = $kod; Modul = $modul; Metin = ($p -join ' ') })
        } elseif ($modul) {
            $yakin = @($bsodlar | Where-Object { [math]::Abs(($_.Zaman - $e.TimeCreated).TotalMinutes) -lt 120 } |
                Sort-Object -Property { [math]::Abs(($_.Zaman - $e.TimeCreated).TotalMinutes) }) | Select-Object -First 1
            if ($yakin -and -not $yakin.Wer) { $yakin.Wer = $modul }
        }
    }
    if ($cozucu) {
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $env:SystemRoot 'LiveKernelReports') -Filter '*.dmp' -File -Recurse -ErrorAction SilentlyContinue |
                Where-Object { $_.LastWriteTime -ge $sinir })) {
            $c = $null
            try { $c = [BakimAraci.Dokum]::Coz($f.FullName, $false) } catch {}
            if (-not $c -or -not $c.Gecerli -or $c.Kod -eq 0) { continue }
            $dosyaAdi = $f.Name
            $ayni = @($lke | Where-Object {
                $_.Metin.IndexOf($dosyaAdi, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or
                ($_.Kod -eq $c.Kod -and [math]::Abs(($_.Zaman - $f.LastWriteTime).TotalMinutes) -lt 30)
            })
            if ($ayni.Count -eq 0) { $lke.Add([pscustomobject]@{ Zaman = $f.LastWriteTime; Kod = $c.Kod; Modul = ''; Metin = '' }) }
        }
    }

    $lke = @(AdarevaTekil $lke $sinir)

    $kayitlar = @($cokme | ForEach-Object {
        $p = $_.Properties
        [pscustomobject]@{
            Uygulama = [string]$p[0].Value
            Modul    = [string]$p[3].Value
            Kod      = (([string]$p[6].Value).ToLowerInvariant() -replace '^0x', '')
            Zaman    = $_.TimeCreated
        }
    })
    $wheaOlumcul = @($wheaOlay | Where-Object { $_.Level -le 2 })
    $wheaDuzeltilmis = @($wheaOlay | Where-Object { $_.Level -eq 3 })
    $diskHata = @($diskOlay | Where-Object { $_.Id -in 7, 51 })
    $diskTekrar = @($diskOlay | Where-Object { $_.Id -eq 153 })
    $gucKesinti = @($kapanmalar | Where-Object { $_.Kod -eq 0 -and -not $_.GucTusu })
    $gucTusu = @($kapanmalar | Where-Object { $_.Kod -eq 0 -and $_.GucTusu })
    $bsodSon = @($bsodlar | Where-Object { $_.Zaman -ge $sinir })

    $r = [System.Collections.Generic.List[string]]::new()
    $r.Add(('ÇÖKME ANALİZİ - {0}' -f $simdi.ToString('dd.MM.yyyy HH:mm')))
    $r.Add(('Bilgisayar: {0}  |  olay kayıtları: son {1} gün  |  döküm dosyaları: son 90 gün' -f $env:COMPUTERNAME, $Gun))
    $r.Add(('=' * 72))
    $r.Add('')
    $r.Add('ÖZET')
    $eskiNot = ''
    if ($bsodlar.Count -gt $bsodSon.Count) { $eskiNot = ('  (+{0} daha eski döküm)' -f ($bsodlar.Count - $bsodSon.Count)) }
    $r.Add(('  Mavi ekran (BSOD)                     : {0}{1}' -f $bsodSon.Count, $eskiNot))
    $r.Add(('  Beklenmedik kapanma                   : {0}' -f $gucKesinti.Count))
    $r.Add(('  Donma sonrası güç tuşuyla kapatma     : {0}' -f $gucTusu.Count))
    $r.Add(('  Planlı yeniden başlatma / kapatma     : {0}' -f $planli.Count))
    $r.Add(('  Ekran kartı sürücüsü sıfırlanması     : {0}' -f $tdrOlay.Count))
    $r.Add(('  Donma raporu (canlı çekirdek dökümü)  : {0}' -f $lke.Count))
    $r.Add(('  Donanım hatası (WHEA)                 : {0} ölümcül, {1} düzeltilmiş' -f $wheaOlumcul.Count, $wheaDuzeltilmis.Count))
    $r.Add(('  Disk / dosya sistemi hatası           : {0}' -f ($diskHata.Count + $ntfsOlay.Count)))
    $r.Add(('  Uygulama / oyun çökmesi               : {0}  (yanıt vermeyip kapanan: {1})' -f $cokme.Count, $donma.Count))

    if ($bsodlar.Count -gt 0) {
        $r.Add('')
        $r.Add('MAVİ EKRANLAR (en yeni 15)')
        foreach ($b in @($bsodlar | Sort-Object -Property Zaman -Descending | Select-Object -First 15)) {
            $kb = DurdurmaKodu $b.Kod
            if ($b.Zaman -ge $sinir) { Say $kb.Tur }
            $r.Add(('  {0}  0x{1:X} {2}' -f $b.Zaman.ToString('dd.MM.yyyy HH:mm'), $b.Kod, $kb.Ad))
            $r.Add(('      Anlamı       : {0}' -f $kb.Anlam))
            if ((([uint32]$b.Kod) -band 0x0FFFFFFF) -eq 0x124 -and @($b.P).Count -ge 1) {
                if ($b.P[0] -eq 0) { $r.Add('      Ayrıntı      : işlemcinin makine denetimi hatası (MCE): işlemci ya da ona bağlı donanım.') }
                elseif ($b.P[0] -eq 4) { $r.Add('      Ayrıntı      : PCI Express hatası: ekran kartı, NVMe disk ya da anakart yuvası.') }
            }
            if ($b.Dosya) { $r.Add(('      Döküm        : {0}' -f $b.Dosya)) } else { $r.Add('      Döküm        : kaydedilmemiş') }
            $adaylar = [System.Collections.Generic.List[string]]::new()
            foreach ($a in @(@($b.Bozuk) + @($b.Param) + @($b.Wer) + @($b.Yigin))) {
                if ($a -and $adaylar -notcontains $a) { $adaylar.Add([string]$a) }
            }
            $ucuncu = @($adaylar | Where-Object { -not (SurucuMicrosoftMu $_) })
            if ($ucuncu.Count -gt 0) {
                $r.Add(('      Olası neden  : {0}' -f (($ucuncu | Select-Object -First 3 | ForEach-Object { SurucuEtiketi $_ }) -join ', ')))
                if ($b.Zaman -ge $sinir) { foreach ($s in $ucuncu) { $supheli[$s] = [int]$supheli[$s] + 1 } }
            } elseif ($adaylar.Count -gt 0) {
                $r.Add(('      Çökme anında : yalnızca Windows bileşenleri ({0})' -f (($adaylar | Select-Object -First 3 | ForEach-Object { SurucuEtiketi $_ }) -join ', ')))
            }
        }
        if (-not $cozucu) { $r.Add('  (Döküm çözücü bu bilgisayarda yüklenemedi; sürücü ayrıntısı gösterilemiyor.)') }
    }

    $kapanmaListesi = @($kapanmalar | Where-Object { $_.Kod -eq 0 } | Sort-Object -Property Zaman -Descending | Select-Object -First 10)
    if ($kapanmaListesi.Count -gt 0) {
        $r.Add('')
        $r.Add('BEKLENMEDİK KAPANMALAR (mavi ekran olmadan; saat, yeniden açılış zamanıdır)')
        foreach ($k in $kapanmaListesi) {
            $aciklama = if ($k.GucTusu) { 'güç tuşuna basılı tutularak kapatılmış (bilgisayar donmuş olabilir)' } else { 'aniden kapanmış: elektrik kesintisi, güç kaynağı, aşırı ısınma ya da reset tuşu' }
            $r.Add(('  {0}  {1}' -f $k.Zaman.ToString('dd.MM.yyyy HH:mm'), $aciklama))
        }
    }

    $planliListe = @($planli | Select-Object -First 10)
    if ($planliListe.Count -gt 0) {
        $r.Add('')
        $r.Add('YENİDEN BAŞLATMA VE KAPATMA GEÇMİŞİ (en yeni 10; kimin başlattığıyla)')
        foreach ($e in $planliListe) {
            $p = @($e.Properties | ForEach-Object { [string]$_.Value })
            $kim = YenidenBaslatan ([string]$p[0])
            $islemTuru = 'yeniden başlatma / kapatma'
            if ($p.Count -gt 4 -and $p[4]) { $islemTuru = $p[4] }
            $nedenYazi = ''
            if ($p.Count -gt 2 -and $p[2]) { $nedenYazi = ' - ' + $p[2] }
            $r.Add(('  {0}  {1} - {2}{3}' -f $e.TimeCreated.ToString('dd.MM.yyyy HH:mm'), $islemTuru, $kim.Aciklama, $nedenYazi))
        }
    }

    if ($tdrOlay.Count -gt 0 -or $lke.Count -gt 0 -or $nvOlay.Count -gt 0) {
        $r.Add('')
        $r.Add('EKRAN KARTI VE DONMA RAPORLARI')
        if ($tdrOlay.Count -gt 0) {
            $tdrSurucu = @($tdrOlay | ForEach-Object { [string]$_.Properties[0].Value } | Where-Object { $_ } | Sort-Object -Unique)
            $ek = ''
            if ($tdrSurucu.Count -gt 0) { $ek = ' - ' + ($tdrSurucu -join ', ') }
            $r.Add(('  Sürücü yanıt vermeyip sıfırlandı (TDR): {0} kez, son {1}{2}' -f $tdrOlay.Count, $tdrOlay[0].TimeCreated.ToString('dd.MM.yyyy HH:mm'), $ek))
        }
        foreach ($g in @($lke | Group-Object -Property Kod | Sort-Object -Property Count -Descending)) {
            $kod = [uint32]$g.Group[0].Kod
            $kb = DurdurmaKodu $kod
            $son = @($g.Group | Sort-Object -Property Zaman -Descending)[0]
            $modulYazi = ''
            $moduller = @($g.Group | ForEach-Object { $_.Modul } | Where-Object { $_ } | Sort-Object -Unique)
            if ($moduller.Count -gt 0) { $modulYazi = ' - ' + (($moduller | ForEach-Object { SurucuEtiketi $_ }) -join ', ') }
            $r.Add(('  Donma raporu 0x{0:X} {1}: {2} kez, son {3}{4}' -f $kod, $kb.Ad, $g.Count, $son.Zaman.ToString('dd.MM.yyyy HH:mm'), $modulYazi))
            $kodNo = [uint32]($kod -band 0x0FFFFFFF)
            if ($kb.Tur -eq 'gpu') { Say 'gpuKurtarildi' $g.Count }
            elseif ($kodNo -eq 0x1A8) { Say 'wifi' $g.Count }
            elseif ($kodNo -in 0x144, 0xFE) { Say 'usb' $g.Count }
            elseif ($kb.Tur -eq 'donma') { Say 'donma' $g.Count }
        }
        if ($nvOlay.Count -gt 0) { $r.Add(('  NVIDIA sürücüsünün hata kayıtları: {0}' -f $nvOlay.Count)) }
    }

    if ($wheaOlay.Count -gt 0) {
        $r.Add('')
        $r.Add('DONANIM HATALARI (WHEA)')
        $r.Add(('  Ölümcül     : {0}' -f $wheaOlumcul.Count))
        foreach ($g in @($wheaDuzeltilmis | Group-Object -Property Id | Sort-Object -Property Count -Descending)) {
            $bilesen = switch ([int]$g.Name) { 17 { 'PCI Express (ekran kartı / NVMe yolu)' } 19 { 'işlemci' } 47 { 'bellek' } default { 'diğer' } }
            $r.Add(('  Düzeltilmiş : {0} kez, son {3} - {1} (olay {2})' -f $g.Count, $bilesen, $g.Name, (@($g.Group | Sort-Object -Property TimeCreated -Descending)[0].TimeCreated.ToString('dd.MM.yyyy HH:mm'))))
        }
    }

    if (($diskOlay.Count + $ntfsOlay.Count + $dokumYok.Count) -gt 0) {
        $r.Add('')
        $r.Add('DİSK')
        if ($diskHata.Count -gt 0) { $r.Add(('  Disk okuma / yazma hatası        : {0}' -f $diskHata.Count)) }
        if ($diskTekrar.Count -gt 0) { $r.Add(('  Tekrar denenen okuma / yazma     : {0}' -f $diskTekrar.Count)) }
        if ($ntfsOlay.Count -gt 0) { $r.Add(('  Dosya sistemi bozulması          : {0}' -f $ntfsOlay.Count)) }
        if ($dokumYok.Count -gt 0) { $r.Add(('  Çökme dökümü yazılamadı / hazırlanamadı : {0}' -f $dokumYok.Count)) }
    }

    $modTur = @{}
    $katmanlar = [System.Collections.Generic.List[string]]::new()
    $genelUyg = 0
    $gecersizKomut = 0
    $eksikDll = 0
    if ($kayitlar.Count -gt 0) {
        $r.Add('')
        $r.Add('UYGULAMA VE OYUN ÇÖKMELERİ (en sık 10)')
        foreach ($g in @($kayitlar | Group-Object -Property Uygulama, Modul | Sort-Object -Property Count -Descending | Select-Object -First 10)) {
            $ilk = $g.Group[0]
            $kod = [string](@($g.Group | Group-Object -Property Kod | Sort-Object -Property Count -Descending)[0].Name)
            $modBilgi = ModulAciklamasi $ilk.Modul $ilk.Uygulama
            $istisna = IstisnaAciklamasi $kod
            $son = @($g.Group | Sort-Object -Property Zaman -Descending)[0].Zaman
            $r.Add(('  {0}  x{1}  (son {2})' -f $ilk.Uygulama, $g.Count, $son.ToString('dd.MM.yyyy')))
            $modYazi = $ilk.Modul
            if ($modBilgi[0]) { $modYazi += ' - ' + $modBilgi[0] }
            $kodYazi = $kod
            if ($istisna) { $kodYazi += ' (' + $istisna + ')' }
            $r.Add(('      Modül: {0}   Hata: {1}' -f $modYazi, $kodYazi))
            $modTur[$modBilgi[1]] = [int]$modTur[$modBilgi[1]] + $g.Count
            if ($modBilgi[1] -eq 'katman' -and -not $katmanlar.Contains($modBilgi[0])) { $katmanlar.Add($modBilgi[0]) }
        }
        $genelUyg = @($kayitlar | Where-Object { $_.Modul.ToLowerInvariant() -in 'ntdll.dll', 'kernelbase.dll' -and $_.Kod -in 'c0000005', 'c0000374', 'c000001d' } |
            ForEach-Object { $_.Uygulama.ToLowerInvariant() } | Sort-Object -Unique).Count
        $gecersizKomut = @($kayitlar | Where-Object { $_.Kod -eq 'c000001d' }).Count
        $eksikDll = @($kayitlar | Where-Object { $_.Kod -in 'c0000135', 'c0000142', 'c06d007e' }).Count
    }

    $ayar = RegOku 'HKLM:\SYSTEM\CurrentControlSet\Control\CrashControl' 'CrashDumpEnabled'
    $ayarYazi = 'varsayılan'
    if ($null -ne $ayar) {
        $ayarYazi = switch ([int]$ayar) { 0 { 'KAPALI' } 1 { 'tam bellek dökümü' } 2 { 'çekirdek bellek dökümü' } 3 { 'küçük bellek dökümü' } 7 { 'otomatik bellek dökümü' } default { [string]$ayar } }
        if ([int]$ayar -eq 0) { $BKM.DokumKapali = $true }
    }
    $r.Add('')
    $r.Add('DÖKÜM AYARI')
    $r.Add(('  Mavi ekranda döküm kaydı : {0}' -f $ayarYazi))
    $r.Add(('  Küçük döküm dosyaları    : {0} (son 90 gün) - {1}' -f $minidumplar.Count, (Join-Path $env:SystemRoot 'Minidump')))

    Write-Host ''
    foreach ($satir in $r) { Write-Host ('  ' + $satir) }
    Write-Host ''

    $kartlar = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
        Where-Object { [string]$_.PNPDeviceID -like 'PCI*' } | ForEach-Object { [string]$_.Name })
    $gpuAdi = [string](@(@($kartlar | Where-Object { $_ -match 'NVIDIA|Radeon RX|Radeon Pro|Arc' }) + $kartlar) | Select-Object -First 1)
    if ($bsodSon.Count -gt 0) { UyariEkle ('Son {0} günde {1} mavi ekran (sistem çökmesi) yaşanmış.' -f $Gun, $bsodSon.Count) }

    $sifirlanma = [math]::Max($tdrOlay.Count, [int]$tur['gpuKurtarildi'])
    if (([int]$tur['gpu'] + $sifirlanma + $nvOlay.Count + [int]$modTur['gpu']) -gt 0) {
        if ([int]$tur['gpu'] -gt 0) { UyariEkle 'Ekran kartı kaynaklı mavi ekran var.' }
        if ($sifirlanma -ge 3) { UyariEkle ('Ekran kartı sürücüsü son {0} günde {1} kez yanıt vermeyip sıfırlanmış (ekranın kararıp geri gelmesi, oyunun çökmesi).' -f $Gun, $sifirlanma) }
        $metin = 'Ekran kartı kaynaklı sorunlar var: sürücüyü {0} ile temiz kurulum seçeneğiyle yeniden kur (sürmezse DDU ile eskisini tamamen kaldırıp kur), ekran kartında hız aşırtma ya da undervolt varsa kapat; sorun tek bir oyundaysa oyun dosyalarını doğrula.' -f (GpuUygulamasi $gpuAdi)
        if ($gpuAdi -match 'RTX\s*(40|50)\d\d') { $metin += ' Kartında 16 pinli (12VHPWR / 12V-2x6) güç girişi varsa kablonun sonuna kadar oturduğundan ve keskin bükülmediğinden emin ol.' }
        OnerEkle $metin
    }

    $cpuDuzeltilmis = @($wheaDuzeltilmis | Where-Object { $_.Id -eq 19 }).Count
    $bellekDuzeltilmis = @($wheaDuzeltilmis | Where-Object { $_.Id -eq 47 }).Count
    $pcieDuzeltilmis = @($wheaDuzeltilmis | Where-Object { $_.Id -eq 17 }).Count
    $donanimSayisi = [int]$tur['donanim'] + [int]$tur['islemci'] + $wheaOlumcul.Count + $cpuDuzeltilmis
    if ($gecersizKomut -ge 2) { $donanimSayisi += $gecersizKomut }
    if ($donanimSayisi -gt 0) {
        UyariEkle 'İşlemci ya da donanım kaynaklı hata kayıtları var (WHEA / makine denetimi).'
        OnerEkle "Donanım hatalarına karşı: BIOS'u güncelle, hız aşırtma / XMP-EXPO / undervolt ayarlarını geçici olarak kapatıp dene ve işlemci sıcaklıklarını kontrol et."
    }
    if ($pcieDuzeltilmis -ge 50) {
        OnerEkle "PCI Express bağlantısında çok sayıda düzeltilmiş hata var: ekran kartının ve NVMe diskin yuvaya tam oturduğunu kontrol et (yükseltici / riser kablo varsa onu da); BIOS'u güncellemek ya da BIOS'ta PCIe hızını bir kademe düşürmek yardımcı olabilir."
    }
    $kararsizlik = $donanimSayisi + [int]$tur['bellek'] + $bellekDuzeltilmis + [int]$modTur['oodle']
    if ((IntelRaptorMasaustu) -and ($kararsizlik -gt 0 -or $genelUyg -ge 3)) {
        $mikrokod = IntelMikrokodu
        if ($null -ne $mikrokod -and $mikrokod -ge 0x100 -and $mikrokod -lt 0x12F) {
            UyariEkle ('Çökmeler ve eski işlemci mikrokodu (0x{0:X}) birlikte görülüyor: 13. ve 14. nesil Intel işlemcilerdeki bilinen kararsızlık sorunu olabilir.' -f $mikrokod)
            OnerEkle (IntelMikrokodOnerisi)
        } else {
            OnerEkle "13. ve 14. nesil Intel işlemcilerde bu tür çökmeler bilinen kararsızlık sorunuyla ilişkili olabilir: BIOS'ta 'Intel Default Settings' profilini kullan; mikrokod güncelken de çökmeler sürüyorsa işlemci kalıcı hasar görmüş olabilir, Intel garantisine başvur."
        }
    }
    if (([int]$tur['bellek'] + $bellekDuzeltilmis) -gt 0) {
        OnerEkle "Bellek kaynaklı olabilecek hatalar var: Bakım penceresinde Araçlar > Bellek testini çalıştır; XMP/EXPO açıksa bir kademe düşük hızda dene; RAM'leri çıkarıp yeniden tak."
    }
    if ([int]$modTur['oodle'] -gt 0) {
        OnerEkle 'Oyunlar, oyun verisini açarken (Oodle) çöküyor: bu çoğunlukla işlemci ya da RAM kararsızlığından olur; hız aşırtma, undervolt ve XMP/EXPO ayarlarını geçici olarak kapatıp dene.'
    }
    if ($supheli.Count -gt 0) {
        $liste = (@($supheli.GetEnumerator() | Sort-Object -Property Value -Descending | Select-Object -First 5) | ForEach-Object { SurucuEtiketi $_.Key }) -join ', '
        UyariEkle ('Mavi ekranlarda adı geçen Microsoft dışı sürücüler: {0}' -f $liste)
        OnerEkle ('Mavi ekranlarda adı geçen sürücüleri üreticinin sitesinden güncelle; ait olduğu programa ihtiyacın yoksa kaldır: {0}.' -f $liste)
    } elseif ([int]$tur['surucu'] -gt 0) {
        OnerEkle 'Sürücü kaynaklı mavi ekranlar var: yonga seti, ağ, ses ve depolama sürücülerini anakart üreticisinin sitesinden güncelle; Windows Update > İsteğe bağlı güncellemeler bölümüne de bak (Bakım penceresinde Araçlar > Sürücü güncellemeleri).'
    }
    if ([int]$tur['wifi'] -gt 0) { OnerEkle 'Wi-Fi sürücüsü donma raporları var: Wi-Fi kartının sürücüsünü dizüstü ya da anakart üreticisinin sitesinden (veya Intel / Realtek / MediaTek) güncelle.' }
    if ([int]$tur['usb'] -gt 0) { OnerEkle "USB donma raporları var: USB çoklayıcı (hub) ya da uzatma kablosu kullanıyorsan çıkarıp dene, yonga seti sürücüsünü anakart üreticisinin sitesinden güncelle." }
    if (([int]$tur['disk'] + $diskHata.Count + $ntfsOlay.Count) -gt 0 -or $diskTekrar.Count -ge 20) {
        UyariEkle 'Disk ya da dosya sistemi hata kayıtları var.'
        OnerEkle "Disk hataları var: önemli dosyalarını yedekle; Bakım penceresinde 'Sistem onarımı' ile diski denetlet, SSD'nin yazılımını (firmware) üreticinin aracıyla güncelle, SATA kablosu varsa değiştirip dene."
    }
    if ([int]$tur['sistem'] -gt 0) { OnerEkle "Kritik bir Windows bileşeni çökmüş: Bakım penceresinde 'Sistem onarımı'nı (DISM + SFC) çalıştır." }
    if ([int]$tur['bios'] -gt 0) { OnerEkle "BIOS kaynaklı mavi ekran var: anakart üreticisinin sitesinden BIOS'u güncelle." }
    if ($gucKesinti.Count -gt 0) {
        UyariEkle ('Son {0} günde {1} kez beklenmedik kapanma var (mavi ekran olmadan).' -f $Gun, $gucKesinti.Count)
        OnerEkle 'Beklenmedik kapanmalar var (fişi çekmediysen ya da reset tuşuna basmadıysan): güç kaynağını (PSU), prizi ve uzatma kablosunu kontrol et; oyun sırasında oluyorsa güç kaynağı yetersiz ya da arızalı olabilir; fanları ve tozu da kontrol et.'
    }
    $guncellemeYb = @($planli | Where-Object { $_.TimeCreated -ge $simdi.AddDays(-3) -and (YenidenBaslatan ([string]$_.Properties[0].Value)).Guncelleme })
    if ($guncellemeYb.Count -gt 0) {
        UyariEkle ('Windows Update bilgisayarı son 3 günde kendiliğinden yeniden başlatmış (son: {0}); o sırada çalışan işlemler yarıda kalır.' -f $guncellemeYb[0].TimeCreated.ToString('dd.MM.yyyy HH:mm'))
        OnerEkle 'Bilgisayarı uzun bir işlem için açık bırakacaksan önce bekleyen güncellemeleri kurup yeniden başlat ya da Ayarlar > Windows Update > Gelişmiş seçenekler > Etkin saatler bölümünü o saatleri kapsayacak şekilde ayarla.'
    }
    if ($gucTusu.Count -gt 0 -or [int]$tur['donma'] -gt 0) {
        OnerEkle 'Bilgisayar donduğu için güç tuşuyla kapatılmış: donmalar sürüyorsa sıcaklıkları, ekran kartı sürücüsünü ve hız aşırtma ayarlarını kontrol et.'
    }
    if ($katmanlar.Count -gt 0) { OnerEkle ('Oyun çökmeleri katman (overlay) bileşenlerinde görülüyor: {0}. Bu katmanları kapatıp dene.' -f ($katmanlar -join ', ')) }
    if ([int]$modTur['hileonleyici'] -gt 0) { OnerEkle 'Çökmeler hile önleyicide: başlatıcıdan oyun dosyalarını doğrula ya da oyunun klasöründeki hile önleyici kurulumunu onar.' }
    if ($eksikDll -gt 0) { OnerEkle 'Bazı programlar gerekli bir DLL dosyasını bulamadığı ya da başlatamadığı için açılamıyor: o programı yeniden kur; Visual C++ Redistributable (x64 ve x86) paketlerini de güncelle.' }
    if ($genelUyg -ge 3) { OnerEkle ('{0} farklı programda Windows çekirdek kitaplığında bellek hatasıyla çökme var: bu, tek bir programdan çok sistem kararsızlığına (RAM, işlemci, hız aşırtma) işaret edebilir.' -f $genelUyg) }
    if ($dokumYok.Count -gt 0) { OnerEkle 'Bazı çökmelerde döküm dosyası yazılamamış: sistem diskinde yeterli boş yer ve sanal bellek (sayfa dosyası) olduğundan emin ol.' }
    if ($BKM.DokumKapali) {
        UyariEkle 'Windows mavi ekranda döküm dosyası kaydetmiyor; ileride çökmelerin nedeni bulunamaz.'
        if (-not $DokumuSor) { OnerEkle ('Mavi ekran döküm kaydını aç (Bakım penceresindeki ayarlarda var).' -f $MenuCokme) }
    }
    if ($uyarilar.Count -eq 0 -and $oneriler.Count -eq 0) {
        Tamam ('Son {0} günde mavi ekran, beklenmedik kapanma ya da önemli bir çökme kaydı yok.' -f $Gun)
    }

    $r.Add('')
    $r.Add('DEĞERLENDİRME')
    if ($uyarilar.Count -eq 0 -and $oneriler.Count -eq 0) { $r.Add('  Önemli bir sorun görünmüyor.') }
    foreach ($u in $uyarilar) { $r.Add("  ! $u") }
    foreach ($o in $oneriler) { $r.Add("  > $o") }
    $r.Add('')
    $r.Add('Not: "Olası neden", çökme anındaki kayıtlardan çıkarılan bir tahmindir; kesin teşhis için döküm dosyası WinDbg ile incelenebilir.')
    $dosya = Join-Path $BKM.Klasor 'cokme-analizi.txt'
    try { $r | Set-Content -LiteralPath $dosya -Encoding UTF8 -ErrorAction Stop } catch {}
    Tamam "Çökme analizi kaydedildi: $dosya"
}

function AcikKapali {
    param([bool]$Acik)
    if ($Acik) { return 'AÇIK' }
    return 'KAPALI'
}

function RaporSecureBootSertifikalari {
    param($r)
    $kek = $false
    $db = $false
    try {
        $kek = [System.Text.Encoding]::ASCII.GetString((Get-SecureBootUEFI -Name KEK -ErrorAction Stop).Bytes).Contains('Microsoft Corporation KEK 2K CA 2023')
        $db = [System.Text.Encoding]::ASCII.GetString((Get-SecureBootUEFI -Name db -ErrorAction Stop).Bytes).Contains('Windows UEFI CA 2023')
    } catch {
        return
    }
    if ($kek -and $db) {
        $r.Add('  SB sertifikası  : 2023 sertifikaları yüklü (güncel)')
        return
    }
    $eksik = @()
    if (-not $kek) { $eksik += 'KEK 2K CA 2023' }
    if (-not $db) { $eksik += 'Windows UEFI CA 2023' }
    $ek = ''
    if ([string](RegOku 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\Servicing' 'UEFICA2023Status') -eq 'InProgress') { $ek = ' (Windows şu an güncelliyor)' }
    $r.Add(('  SB sertifikası  : 2023 sertifikaları eksik: {0}{1}' -f ($eksik -join ', '), $ek))
    $oneri = ("Microsoft'un 2011 tarihli Secure Boot sertifikalarının süresi 2026'da doldu; bu bilgisayarda yeni 2023 sertifikaları eksik ({0}). " +
              'Bilgisayar açılmaya devam eder ama açılışla ilgili güvenlik güncellemeleri artık gelmez. ' +
              'Windows Update bunu çoğu bilgisayarda kendiliğinden yükler (birkaç yeniden başlatma sürebilir); yüklenmezse anakart üreticisinin en son BIOS güncellemesini kur.') -f ($eksik -join ', ')
    if ($CiftOnyukleme) {
        $oneri += " Secure Boot anahtarlarını kendin yüklediysen (Linux için kendi anahtarlarınla), Windows yeni KEK sertifikasını kendisi ekleyemez: Microsoft'un 2023 sertifikalarını kendi anahtar aracınla (ör. sbctl) eklemen gerekir."
    }
    Oner $oneri
}

function WebJson {
    param([string]$Adres, [string]$Referer = '')
    try {
        try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch {}
        $istek = [System.Net.WebRequest]::Create($Adres)
        $istek.Method = 'GET'
        $istek.Timeout = 15000
        $istek.ReadWriteTimeout = 15000
        $istek.UserAgent = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36'
        $istek.Accept = 'application/json, text/plain, */*'
        if ($Referer) { $istek.Referer = $Referer }
        $istek.Headers['Accept-Language'] = 'en-US,en;q=0.9'
        $istek.AutomaticDecompression = [System.Net.DecompressionMethods]::GZip -bor [System.Net.DecompressionMethods]::Deflate
        $yanit = $istek.GetResponse()
        $metin = ''
        try {
            $okuyucu = [System.IO.StreamReader]::new($yanit.GetResponseStream(), [System.Text.Encoding]::UTF8)
            try { $metin = $okuyucu.ReadToEnd() } finally { $okuyucu.Dispose() }
        } finally {
            $yanit.Close()
        }
        if (-not $metin) { return $null }
        return (ConvertFrom-Json -InputObject $metin)
    } catch {
        return $null
    }
}

function TarihCoz {
    param([string]$Metin, [string]$Bicim)
    try { return [datetime]::ParseExact($Metin.Trim(), $Bicim, [Globalization.CultureInfo]::InvariantCulture) } catch { return $null }
}

function BiosListesiAsusRog {
    param([string]$Urun)
    $ad = (([string]$Urun).Trim() -creplace '\s+', ' ').ToLowerInvariant()
    if (-not $ad.StartsWith('rog ')) { return $null }
    $parcalar = $ad.Split(' ')
    if ($parcalar.Count -lt 3) { return $null }
    $seri = 'rog-' + (($parcalar[1] -creplace '[^a-z0-9]+', '-').Trim('-'))
    $kisa = ($ad -creplace '[^a-z0-9]+', '-').Trim('-')
    $sonuc = [pscustomobject]@{
        Kaynak = 'ASUS sitesi'
        Sayfa  = ('https://rog.asus.com/motherboards/{0}/{1}/helpdesk_bios/' -f $seri, $kisa)
        Liste  = [System.Collections.Generic.List[object]]::new()
        Tur    = 'sayi'
    }
    foreach ($aday in @($kisa, ($kisa + '-model'))) {
        $yol = 'motherboards/{0}/{1}/' -f $seri, $aday
        $rota = WebJson ('https://api-rog.asus.com/recent-data/api/v3/Route?WebURL={0}' -f $yol)
        if (-not $rota -or -not $rota.result) { continue }
        $m1 = [string]$rota.result.m1Id
        $seviye = [string]$rota.result.levelTagId
        if (-not $m1 -or $m1 -eq '0') { continue }
        $sonuc.Sayfa = 'https://rog.asus.com/{0}helpdesk_bios/' -f $yol
        $yanit = WebJson ('https://rog.asus.com/support/webapi/ProductV2/GetPDBIOS?website=global&model={0}&pdid=0&m1id={1}&cpu=&LevelTagId={2}&systemCode=rog' -f $aday, $m1, $seviye) $sonuc.Sayfa
        if ($yanit -and $yanit.Result) {
            foreach ($grup in @($yanit.Result.Obj)) {
                if (([string]$grup.Name).Trim().ToUpperInvariant() -ne 'BIOS') { continue }
                foreach ($f in @($grup.Files)) {
                    $surum = ([string]$f.Version).Trim()
                    if (-not $surum) { continue }
                    $beta = ([string]$f.Title + ' ' + $surum).ToLowerInvariant().Contains('beta')
                    $sonuc.Liste.Add([pscustomobject]@{
                        Surum = $surum
                        Tarih = TarihCoz ([string]$f.ReleaseDate) 'yyyy/MM/dd'
                        Resmi = ([string]$f.IsRelease -eq '1') -and -not $beta
                    })
                }
                break
            }
        }
        break
    }
    return $sonuc
}

function BiosListesiMsi {
    param([string]$Urun)
    $ad = ((([string]$Urun).Trim().ToUpperInvariant() -creplace '\(MS-[0-9A-Z]+\)', '') -creplace '\s+', ' ').Trim()
    if (-not $ad -or $ad.StartsWith('MS-')) { return $null }
    $kisa = ($ad -creplace '[^0-9A-Z]+', '-').Trim('-')
    $sonuc = [pscustomobject]@{
        Kaynak = 'MSI sitesi'
        Sayfa  = ('https://www.msi.com/Motherboard/{0}/support#bios' -f $kisa)
        Liste  = [System.Collections.Generic.List[object]]::new()
        Tur    = 'msi'
    }
    $yanit = WebJson ('https://www.msi.com/api/v1/product/support/panel?product={0}&type=bios' -f $kisa)
    if ($yanit -and $yanit.result -and $yanit.result.downloads) {
        foreach ($ozellik in @($yanit.result.downloads.PSObject.Properties)) {
            if (-not ([string]$ozellik.Name).ToUpperInvariant().Contains('BIOS')) { continue }
            foreach ($d in @($ozellik.Value)) {
                $surum = ([string]$d.download_version).Trim()
                if (-not $surum) { continue }
                $sonuc.Liste.Add([pscustomobject]@{
                    Surum = $surum
                    Tarih = TarihCoz ([string]$d.download_release) 'yyyy-MM-dd'
                    Resmi = -not $surum.ToLowerInvariant().Contains('beta')
                })
            }
            break
        }
    }
    return $sonuc
}

function MsiBiosKodu {
    param([string]$Metin)
    $kod = ([string]$Metin) -creplace '[^0-9A-Za-z]', ''
    if (([string]$Metin) -cmatch 'v([0-9A-Za-z]+)') { $kod = $Matches[1] }
    $kod = $kod.ToUpperInvariant()
    if ($kod.Length -eq 2) { $kod += '0' }
    return $kod
}

function BiosKarsilastir {
    param($Bilgi, [string]$Yerel, $YerelTarih)
    $liste = @($Bilgi.Liste)
    if ($liste.Count -eq 0) { return $null }
    $adaylar = @($liste | Where-Object { $_.Resmi })
    if ($adaylar.Count -eq 0) { $adaylar = $liste }
    $tarihli = @($adaylar | Where-Object { $_.Tarih } | Sort-Object -Property Tarih -Descending)
    $en = $adaylar[0]
    if ($tarihli.Count -gt 0) { $en = $tarihli[0] }
    $sonuc = [pscustomobject]@{ Durum = 'bilinmiyor'; EnYeni = [string]$en.Surum; EnYeniTarih = $en.Tarih; Yontem = 'sürüm' }
    if ($Bilgi.Tur -eq 'sayi') {
        $y = 0
        $u = 0
        if ([int]::TryParse($Yerel.Trim(), [ref]$y) -and [int]::TryParse([string]$en.Surum, [ref]$u)) {
            if ($u -gt $y) { $sonuc.Durum = 'var' } else { $sonuc.Durum = 'yok' }
            return $sonuc
        }
    } elseif ($Bilgi.Tur -eq 'msi') {
        $yerelKod = MsiBiosKodu $Yerel
        if ($yerelKod -and $yerelKod -eq (MsiBiosKodu $en.Surum)) { $sonuc.Durum = 'yok'; return $sonuc }
        $yerelKayit = $liste | Where-Object { (MsiBiosKodu $_.Surum) -eq $yerelKod } | Select-Object -First 1
        if ($yerelKod -and $yerelKayit) {
            if ($en.Tarih -and $yerelKayit.Tarih -and ($en.Tarih -le $yerelKayit.Tarih)) { $sonuc.Durum = 'yok' } else { $sonuc.Durum = 'var' }
            return $sonuc
        }
    }
    if ($en.Tarih -and $YerelTarih) {
        $sonuc.Yontem = 'tarih'
        if ($en.Tarih -gt ([datetime]$YerelTarih).AddDays(30)) { $sonuc.Durum = 'var' } else { $sonuc.Durum = 'yok' }
    }
    return $sonuc
}

function WindowsUpdateFirmware {
    $is = $null
    try {
        $is = Start-Job -ScriptBlock {
            $ErrorActionPreference = 'Stop'
            $oturum = New-Object -ComObject Microsoft.Update.Session
            $arayici = $oturum.CreateUpdateSearcher()
            $sonuc = $arayici.Search("IsInstalled=0 and IsHidden=0 and Type='Driver'")
            foreach ($g in $sonuc.Updates) {
                if ([string]$g.DriverClass -eq 'Firmware') { [string]$g.Title }
            }
        }
        if (-not (Wait-Job -Job $is -Timeout 120)) { return $null }
        if ([string]$is.State -ne 'Completed') { return $null }
        return [pscustomobject]@{ Liste = @(Receive-Job -Job $is -ErrorAction SilentlyContinue) }
    } catch {
        return $null
    } finally {
        if ($is) { Remove-Job -Job $is -Force -ErrorAction SilentlyContinue }
    }
}

function AyFarki {
    param([datetime]$Bas, [datetime]$Son)
    return [int][math]::Max(0, (($Son.Year - $Bas.Year) * 12 + $Son.Month - $Bas.Month))
}

function SureYazi {
    param([int]$Ay)
    if ($Ay -lt 1) { return 'bu ay' }
    $yil = [int][math]::Floor($Ay / 12)
    $kalan = $Ay % 12
    if ($yil -gt 0 -and $kalan -gt 0) { return ('{0} yıl {1} ay önce' -f $yil, $kalan) }
    if ($yil -gt 0) { return ('{0} yıl önce' -f $yil) }
    return ('{0} ay önce' -f $kalan)
}

function BiosGuncellemesiDenetle {
    if ($BKM.BiosDenetimi) { return $BKM.BiosDenetimi }
    $bios = Get-CimInstance Win32_BIOS -ErrorAction SilentlyContinue | Select-Object -First 1
    $kart = Get-CimInstance Win32_BaseBoard -ErrorAction SilentlyContinue | Select-Object -First 1
    $d = [pscustomobject]@{
        Uretici     = ([string]$kart.Manufacturer).Trim()
        Urun        = ([string]$kart.Product).Trim()
        Surum       = ([string]$bios.SMBIOSBIOSVersion).Trim()
        Tarih       = $null
        YasAy       = 0
        Durum       = 'bilinmiyor'
        EnYeni      = ''
        EnYeniTarih = $null
        Kaynak      = ''
        Yontem      = ''
        Sayfa       = ''
        Neden       = ''
    }
    if ($bios -and $bios.ReleaseDate) {
        $d.Tarih = [datetime]$bios.ReleaseDate
        $d.YasAy = AyFarki $d.Tarih (Get-Date)
    }
    $uretici = $d.Uretici.ToLowerInvariant()
    $sistemUretici = ([string]$SistemCS.Manufacturer).ToLowerInvariant()
    $aramaAdi = '{0} {1} BIOS' -f $d.Uretici, $d.Urun
    $toplama = $false
    foreach ($ad in @('asus', 'micro-star', 'msi', 'gigabyte', 'asrock', 'biostar', 'system manufacturer', 'to be filled', 'default string', 'o.e.m')) {
        if ($sistemUretici.Contains($ad)) { $toplama = $true; break }
    }
    $agVar = $false
    try { $agVar = [System.Net.NetworkInformation.NetworkInterface]::GetIsNetworkAvailable() } catch {}
    if (-not $agVar) {
        $d.Neden = 'denetlenemedi (internet bağlantısı yok)'
    } else {
        Bilgi 'BIOS güncellemesi denetleniyor...'
        $bilgi = $null
        if ($uretici.Contains('asus')) { $bilgi = BiosListesiAsusRog $d.Urun }
        elseif ($uretici.Contains('micro-star') -or $uretici -eq 'msi') { $bilgi = BiosListesiMsi $d.Urun }
        if ($bilgi) {
            $d.Kaynak = $bilgi.Kaynak
            $d.Sayfa = $bilgi.Sayfa
            $k = BiosKarsilastir $bilgi $d.Surum $d.Tarih
            if ($k) {
                $d.Durum = $k.Durum
                $d.EnYeni = $k.EnYeni
                $d.EnYeniTarih = $k.EnYeniTarih
                $d.Yontem = $k.Yontem
            }
            if ($d.Durum -eq 'bilinmiyor') { $d.Neden = 'denetlenemedi (üreticinin sitesi yanıt vermedi); üreticinin sayfasına bak' }
        } elseif ($Dizustu -or -not $toplama) {
            Bilgi "BIOS güncellemesi Windows Update'te aranıyor (en çok 2 dakika)..."
            $d.Kaynak = 'Windows Update'
            $aramaAdi = '{0} {1} BIOS' -f $SistemCS.Manufacturer, $SistemCS.Model
            $wu = WindowsUpdateFirmware
            if ($null -eq $wu) {
                $d.Neden = 'denetlenemedi (Windows Update yanıt vermedi)'
            } elseif (@($wu.Liste).Count -gt 0) {
                $d.Durum = 'var'
                $d.EnYeni = (@($wu.Liste) -join '; ')
            } else {
                $d.Neden = "Windows Update'te yok; üreticinin sayfasından da bakılabilir"
            }
        } else {
            $d.Neden = 'bu anakart için otomatik denetim yok; üreticinin sayfasına bak'
        }
    }
    if ($d.Durum -eq 'bilinmiyor' -and -not $d.Sayfa) {
        $d.Sayfa = 'https://www.google.com/search?q=' + [uri]::EscapeDataString($aramaAdi.Trim())
    }
    if ($d.Durum -ne 'bilinmiyor') { $BKM.BiosDenetimi = $d }
    return $d
}

function BiosDurumYazisi {
    param($d)
    $tarih = ''
    if ($d.EnYeniTarih) { $tarih = ' (' + ([datetime]$d.EnYeniTarih).ToString('dd.MM.yyyy') + ')' }
    if ($d.Durum -eq 'var') {
        if ($d.Kaynak -eq 'Windows Update') { return ("VAR: Windows Update'te bekliyor ({0})" -f $d.EnYeni) }
        if ($d.Yontem -eq 'tarih') { return ('büyük ihtimalle VAR: {0}{1}; {2} (sürüm adları eşleşmedi, tarihe bakıldı)' -f $d.EnYeni, $tarih, $d.Kaynak) }
        return ('VAR: {0}{1}; {2}' -f $d.EnYeni, $tarih, $d.Kaynak)
    }
    if ($d.Durum -eq 'yok') {
        if ($d.Yontem -eq 'tarih') { return ('yok gibi görünüyor; üreticinin en yenisi {0}{1} ({2})' -f $d.EnYeni, $tarih, $d.Kaynak) }
        return ('yok; en son sürüm yüklü ({0})' -f $d.Kaynak)
    }
    if ($d.Neden) { return $d.Neden }
    return 'denetlenemedi'
}

function BiosSifirlanacaklar {
    $liste = [System.Collections.Generic.List[string]]::new()
    $guvenli = $null
    try { $guvenli = Confirm-SecureBootUEFI -ErrorAction Stop } catch {}
    if ($guvenli -and $CiftOnyukleme) {
        $liste.Add('Secure Boot anahtarları fabrika ayarına dönebilir (Linux için kendi anahtarlarını yüklediysen yeniden yüklemen gerekir)')
    }
    $moduller = @(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue)
    if ($moduller.Count -gt 0) {
        $hiz = [int](($moduller | Measure-Object -Property ConfiguredClockSpeed -Maximum).Maximum)
        $tipKodu = [int]($moduller | Select-Object -First 1).SMBIOSMemoryType
        if (($tipKodu -eq 34 -and $hiz -gt 4800) -or ($tipKodu -eq 26 -and $hiz -gt 2666)) {
            $liste.Add(('RAM şu an {0} MT/s ile çalışıyor (XMP/EXPO ya da elle ayar); BIOS''ta yeniden açman gerekir' -f $hiz))
        }
    }
    try {
        $hacim = Get-CimInstance -Namespace 'root/cimv2/Security/MicrosoftVolumeEncryption' -ClassName Win32_EncryptableVolume -Filter ("DriveLetter='{0}'" -f $env:SystemDrive) -ErrorAction Stop | Select-Object -First 1
        if ($hacim -and [int]$hacim.ProtectionStatus -eq 1) { $liste.Add('BitLocker açık: önce kurtarma anahtarını kaydet (BIOS değişince istenebilir)') }
    } catch {}
    return $liste
}

function EkranKartiBellegi {
    param([string]$Ad)
    $sinif = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
    foreach ($anahtar in @(Get-ChildItem -LiteralPath $sinif -ErrorAction SilentlyContinue)) {
        if ($anahtar.PSChildName -notmatch '^\d{4}$') { continue }
        $deger = Get-ItemProperty -LiteralPath $anahtar.PSPath -ErrorAction SilentlyContinue
        if (-not $deger -or ([string]$deger.DriverDesc).Trim() -ne $Ad.Trim()) { continue }
        $bayt = [double]0
        $q = $deger.'HardwareInformation.qwMemorySize'
        if ($q) { $bayt = [double]$q }
        else {
            $ham = $deger.'HardwareInformation.MemorySize'
            if ($ham -is [byte[]] -and $ham.Length -ge 4) { $bayt = [double][BitConverter]::ToUInt32($ham, 0) }
            elseif ($ham) { $bayt = [double]$ham }
        }
        if ($bayt -gt 0) { return [int][math]::Round($bayt / 1GB) }
    }
    return 0
}

function RaporDonanim {
    param($r, [switch]$DisklerYok)
    $r.Add('')
    $bas = $r.Count
    $r.Add('DONANIM')
    $islemciler = @(Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue)
    if ($islemciler.Count -gt 0) {
        $cekirdek = [int](($islemciler | Measure-Object -Property NumberOfCores -Sum).Sum)
        $mantiksal = [int](($islemciler | Measure-Object -Property NumberOfLogicalProcessors -Sum).Sum)
        $r.Add(('  İşlemci         : {0} ({1} çekirdek, {2} iş parçacığı)' -f ([string]$islemciler[0].Name).Trim(), $cekirdek, $mantiksal))
    }
    RaporIntelMikrokod $r

    $d = BiosGuncellemesiDenetle
    if ($d.Uretici -or $d.Urun) { $r.Add(('  Anakart         : {0} {1}' -f $d.Uretici, $d.Urun)) }
    $ekler = @()
    if ($d.Tarih) {
        $ekler += $d.Tarih.ToString('dd.MM.yyyy')
        $ekler += (SureYazi $d.YasAy)
    }
    $mod = RegOku 'HKLM:\SYSTEM\CurrentControlSet\Control' 'PEFirmwareType'
    if ($mod -eq 2) { $ekler += 'UEFI' } elseif ($mod -eq 1) { $ekler += 'eski BIOS (Legacy) modu' }
    $ekYazi = ''
    if ($ekler.Count -gt 0) { $ekYazi = ' (' + ($ekler -join ', ') + ')' }
    $r.Add(('  BIOS            : {0}{1}' -f $d.Surum, $ekYazi))
    $r.Add(('  Yeni BIOS       : {0}' -f (BiosDurumYazisi $d)))
    if ($d.Sayfa -and $d.Durum -ne 'yok') { $r.Add(('                    Üreticinin sayfası: {0}' -f $d.Sayfa)) }
    BiosGuncellemeNotu $d $r

    $moduller = @(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue)
    if ($moduller.Count -gt 0) {
        $boyutlar = @($moduller | ForEach-Object { [int][math]::Round([double]$_.Capacity / 1GB) })
        $toplam = [int](($boyutlar | Measure-Object -Sum).Sum)
        $farkli = @($boyutlar | Select-Object -Unique)
        if ($farkli.Count -eq 1) { $dizilim = '{0} x {1} GB' -f $boyutlar.Count, $farkli[0] }
        else { $dizilim = (@($boyutlar | ForEach-Object { '{0} GB' -f $_ }) -join ' + ') }
        $tip = switch ([int]($moduller | Select-Object -First 1).SMBIOSMemoryType) { 24 { 'DDR3' } 26 { 'DDR4' } 30 { 'LPDDR4' } 34 { 'DDR5' } 35 { 'LPDDR5' } default { '' } }
        $hiz = [int](($moduller | Measure-Object -Property ConfiguredClockSpeed -Maximum).Maximum)
        $parcaNo = @($moduller | ForEach-Object { ([string]$_.PartNumber).Trim() } | Where-Object { $_ } | Select-Object -Unique)
        $ramYazi = '{0} GB = {1}' -f $toplam, $dizilim
        if ($tip) { $ramYazi += ' ' + $tip }
        if ($hiz -gt 0) { $ramYazi += (', {0} MT/s' -f $hiz) }
        if ($parcaNo.Count -gt 0) { $ramYazi += (' ({0})' -f (@($parcaNo | Select-Object -First 2) -join ', ')) }
        $r.Add(('  RAM             : {0}' -f $ramYazi))
    }

    foreach ($ekran in @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { [string]$_.PNPDeviceID -like 'PCI*' })) {
        $ad = ([string]$ekran.Name).Trim()
        $bellek = EkranKartiBellegi $ad
        $ek = ''
        if ($bellek -gt 0) { $ek = ' ({0} GB)' -f $bellek }
        $r.Add(('  Ekran kartı     : {0}{1}' -f $ad, $ek))
    }

    if (-not $DisklerYok) {
        foreach ($disk in @(Get-PhysicalDisk -ErrorAction SilentlyContinue | Sort-Object -Property { [int]$_.DeviceId })) {
            $ortam = [string]$disk.MediaType
            $tur = ''
            if ($ortam -eq 'SSD' -or $ortam -eq '4') { $tur = 'SSD' } elseif ($ortam -eq 'HDD' -or $ortam -eq '3') { $tur = 'HDD' }
            $veriYolu = [string]$disk.BusType
            if ($veriYolu -eq 'NVMe' -or $veriYolu -eq '17') { $tur = 'NVMe SSD' }
            elseif ($veriYolu -eq 'USB' -or $veriYolu -eq '7') { $tur = ('USB ' + $tur).Trim() }
            if ($tur) { $tur += ', ' }
            $r.Add(('  Disk            : {0} ({1}{2})' -f ([string]$disk.FriendlyName).Trim(), $tur, (BoyutYaz ([double]$disk.Size))))
        }
    }

    $kartlar = @(Get-NetAdapter -Physical -ErrorAction SilentlyContinue |
        Where-Object { [string]$_.InterfaceDescription -notmatch 'Bluetooth' } |
        Sort-Object -Property @{ Expression = { [string]$_.Status -ne 'Up' } }, InterfaceDescription)
    $agYazi = @()
    foreach ($k in @($kartlar | Select-Object -First 4)) {
        $bagli = ([string]$k.Status -eq 'Up')
        $durum = 'bağlı değil'
        if ($bagli) { $durum = '{0}, bağlı' -f $k.LinkSpeed }
        $agYazi += ('{0} ({1})' -f ([string]$k.InterfaceDescription).Trim(), $durum)
        $hizBit = [double]0
        try { $hizBit = [double]$k.ReceiveLinkSpeed } catch {}
        if ($bagli -and ([string]$k.PhysicalMediaType -match '802\.3') -and $hizBit -gt 0 -and $hizBit -le 100000000) {
            Oner ('Kablolu ağ bağlantısı yalnızca {0} hızında çalışıyor ({1}). Kart ve modem 1 Gbps destekliyorsa kablo (Cat5e / Cat6) ya da modem portu sorunlu olabilir; kabloyu değiştirip dene.' -f $k.LinkSpeed, ([string]$k.InterfaceDescription).Trim())
        }
    }
    if ($agYazi.Count -gt 0) { $r.Add(('  Ağ kartları     : {0}' -f ($agYazi -join '; '))) }

    $BKM.DonanimOzeti = @($r.GetRange($bas, $r.Count - $bas))
}

function EkranModlari {
    try {
        if (-not ('BakimAraci.Ekran' -as [type])) {
            Add-Type -ErrorAction Stop -IgnoreWarnings -TypeDefinition @'
    using System;
    using System.Collections.Generic;
    using System.Runtime.InteropServices;

    namespace BakimAraci {
        public static class Ekran {
            [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
            public struct DISPLAY_DEVICE {
                public int cb;
                [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
                [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceString;
                public int StateFlags;
                [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceID;
                [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey;
            }

            [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
            public struct DEVMODE {
                [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
                public short dmSpecVersion;
                public short dmDriverVersion;
                public short dmSize;
                public short dmDriverExtra;
                public int dmFields;
                public int dmPositionX;
                public int dmPositionY;
                public int dmDisplayOrientation;
                public int dmDisplayFixedOutput;
                public short dmColor;
                public short dmDuplex;
                public short dmYResolution;
                public short dmTTOption;
                public short dmCollate;
                [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
                public short dmLogPixels;
                public int dmBitsPerPel;
                public int dmPelsWidth;
                public int dmPelsHeight;
                public int dmDisplayFlags;
                public int dmDisplayFrequency;
                public int dmICMMethod;
                public int dmICMIntent;
                public int dmMediaType;
                public int dmDitherType;
                public int dmReserved1;
                public int dmReserved2;
                public int dmPanningWidth;
                public int dmPanningHeight;
            }

            [DllImport("user32.dll", CharSet = CharSet.Unicode)]
            private static extern bool EnumDisplayDevices(string lpDevice, uint iDevNum, ref DISPLAY_DEVICE lpDisplayDevice, uint dwFlags);

            [DllImport("user32.dll", CharSet = CharSet.Unicode)]
            private static extern bool EnumDisplaySettings(string lpszDeviceName, int iModeNum, ref DEVMODE lpDevMode);

            public static string[] Listele() {
                List<string> sonuc = new List<string>();
                for (uint i = 0; i < 32; i++) {
                    DISPLAY_DEVICE aygit = new DISPLAY_DEVICE();
                    aygit.cb = Marshal.SizeOf(typeof(DISPLAY_DEVICE));
                    if (!EnumDisplayDevices(null, i, ref aygit, 0)) break;
                    if ((aygit.StateFlags & 1) == 0) continue;
                    DEVMODE simdiki = new DEVMODE();
                    simdiki.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
                    if (!EnumDisplaySettings(aygit.DeviceName, -1, ref simdiki)) continue;
                    int enYuksekHz = simdiki.dmDisplayFrequency;
                    for (int m = 0; m < 5000; m++) {
                        DEVMODE mod = new DEVMODE();
                        mod.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
                        if (!EnumDisplaySettings(aygit.DeviceName, m, ref mod)) break;
                        if ((mod.dmDisplayFlags & 2) != 0) continue;
                        if (mod.dmPelsWidth == simdiki.dmPelsWidth && mod.dmPelsHeight == simdiki.dmPelsHeight && mod.dmDisplayFrequency > enYuksekHz) {
                            enYuksekHz = mod.dmDisplayFrequency;
                        }
                    }
                    DISPLAY_DEVICE monitor = new DISPLAY_DEVICE();
                    monitor.cb = Marshal.SizeOf(typeof(DISPLAY_DEVICE));
                    string ad = EnumDisplayDevices(aygit.DeviceName, 0, ref monitor, 0) ? monitor.DeviceString : "";
                    sonuc.Add(aygit.DeviceName + "|" + ad + "|" + aygit.DeviceString + "|" + simdiki.dmPelsWidth + "|" +
                              simdiki.dmPelsHeight + "|" + simdiki.dmDisplayFrequency + "|" + enYuksekHz);
                }
                return sonuc.ToArray();
            }
        }
    }
'@
        }
        return @([BakimAraci.Ekran]::Listele())
    } catch {
        return @()
    }
}

function PingOlc {
    param([string]$Hedef, [int]$Adet = 20)
    $sureler = [System.Collections.Generic.List[double]]::new()
    $ping = [System.Net.NetworkInformation.Ping]::new()
    try {
        for ($i = 0; $i -lt $Adet; $i++) {
            try {
                $yanit = $ping.Send($Hedef, 1000)
                if ($yanit.Status -eq [System.Net.NetworkInformation.IPStatus]::Success) { $sureler.Add([double]$yanit.RoundtripTime) }
            } catch {}
            Start-Sleep -Milliseconds 200
        }
    } finally {
        $ping.Dispose()
    }
    if ($sureler.Count -eq 0) { return $null }
    $olcum = $sureler | Measure-Object -Average -Maximum
    $titreme = 0.0
    for ($i = 1; $i -lt $sureler.Count; $i++) { $titreme += [math]::Abs($sureler[$i] - $sureler[$i - 1]) }
    if ($sureler.Count -gt 1) { $titreme = $titreme / ($sureler.Count - 1) }
    return [pscustomobject]@{
        Ort      = [double]$olcum.Average
        EnYuksek = [double]$olcum.Maximum
        Titreme  = $titreme
        Kayip    = [int][math]::Round((($Adet - $sureler.Count) / $Adet) * 100)
    }
}

function AgSatiri {
    param([string]$Ad, $Olcum)
    if (-not $Olcum) { return ('  {0,-22}: yanıt yok' -f $Ad) }
    return ('  {0,-22}: ortalama {1:N0} ms, en yüksek {2:N0} ms, dalgalanma {3:N1} ms, kayıp %{4}' -f $Ad, $Olcum.Ort, $Olcum.EnYuksek, $Olcum.Titreme, $Olcum.Kayip)
}

function SteamKutuphaneleri {
    $steam = [string](RegOku 'HKCU:\Software\Valve\Steam' 'SteamPath')
    if (-not $steam) { $steam = [string](RegOku 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam' 'InstallPath') }
    if (-not $steam) { return @() }
    $steam = $steam -replace '/', '\'
    $liste = [System.Collections.Generic.List[string]]::new()
    $vdf = Join-Path $steam 'steamapps\libraryfolders.vdf'
    if (Test-Path -LiteralPath $vdf) {
        $icerik = [string](Get-Content -LiteralPath $vdf -Raw -ErrorAction SilentlyContinue)
        foreach ($eslesme in [regex]::Matches($icerik, '"path"\s+"([^"]+)"')) { $liste.Add(($eslesme.Groups[1].Value -replace '\\\\', '\')) }
    }
    if ($liste.Count -eq 0) { $liste.Add($steam) }
    return @($liste | Where-Object { Test-Path -LiteralPath $_ } | Sort-Object -Unique)
}

function OyunKlasorleri {
    $liste = [System.Collections.Generic.List[string]]::new()
    foreach ($kutuphane in @(SteamKutuphaneleri)) { $liste.Add($kutuphane) }
    $manifestler = Join-Path $env:ProgramData 'Epic\EpicGamesLauncher\Data\Manifests'
    foreach ($dosya in @(Get-ChildItem -LiteralPath $manifestler -Filter '*.item' -ErrorAction SilentlyContinue)) {
        try {
            $bilgi = Get-Content -LiteralPath $dosya.FullName -Raw -ErrorAction Stop | ConvertFrom-Json
            if ($bilgi.InstallLocation) { $liste.Add([string]$bilgi.InstallLocation) }
        } catch {}
    }
    foreach ($bolum in @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' -ErrorAction SilentlyContinue)) {
        foreach ($alt in @('XboxGames', 'SteamLibrary', 'Epic Games', 'GOG Games', 'Amazon Games', 'Riot Games',
                           'Program Files\Epic Games', 'Program Files\EA Games', 'Program Files (x86)\GOG Galaxy\Games',
                           'Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games', 'Program Files\Ubisoft\Ubisoft Game Launcher\games')) {
            $yol = Join-Path ('{0}\' -f $bolum.DeviceID) $alt
            if (Test-Path -LiteralPath $yol) { $liste.Add($yol) }
        }
    }
    return @($liste | Sort-Object -Unique)
}

function GorselUygulamaDurumu {
    param([string[]]$Surecler, [string[]]$Yollar)
    $islemler = @()
    if (@($Surecler).Count -gt 0) { $islemler = @(Get-Process -Name $Surecler -ErrorAction SilentlyContinue) }
    if ($islemler.Count -gt 0) {
        $bellek = [double]($islemler | Measure-Object -Property WorkingSet64 -Sum).Sum
        return ('çalışıyor, {0} RAM' -f (BoyutYaz $bellek))
    }
    foreach ($yol in @($Yollar)) {
        if ($yol -and (Test-Path -Path $yol)) { return 'yüklü (şu an kapalı)' }
    }
    return $null
}

function RaporBellek {
    param($r)
    $moduller = @(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue)
    if ($moduller.Count -eq 0) { return }
    $hiz = [int](($moduller | Measure-Object -Property ConfiguredClockSpeed -Maximum).Maximum)
    $tipKodu = [int]($moduller | Select-Object -First 1).SMBIOSMemoryType
    if ($Dizustu) { return }
    if ($moduller.Count -eq 1) {
        Oner 'Tek RAM modülü takılı (tek kanal). Aynı modelden ikinci bir modül takıp çift kanala geçmek oyunlarda belirgin FPS artışı sağlar.'
    }
    if (($tipKodu -eq 26 -and $hiz -gt 0 -and $hiz -le 2666) -or ($tipKodu -eq 34 -and $hiz -gt 0 -and $hiz -le 4800)) {
        Oner ("RAM {0} MT/s ile standart hızda çalışıyor. RAM'in kutusunda daha yüksek bir hız yazıyorsa BIOS'ta XMP/EXPO profilini açmak oyunlarda FPS'i artırır." -f $hiz)
    }
}

function RaporEkranlar {
    param($r)
    $r.Add('')
    $r.Add('EKRANLAR')
    $ekranlar = @(EkranModlari)
    if ($ekranlar.Count -eq 0) { $r.Add('  Bilgi alınamadı.') }
    $no = 0
    foreach ($satir in $ekranlar) {
        $p = [string]$satir -split '\|'
        if ($p.Count -lt 7) { continue }
        $no++
        $hz = [int]$p[5]
        $enHz = [int]$p[6]
        $ad = if ($p[1]) { $p[1] } else { $p[2] }
        $r.Add(('  Ekran {0} ({1}): {2}x{3}, {4} Hz (bu çözünürlükte en fazla {5} Hz)' -f $no, $ad, $p[3], $p[4], $hz, $enHz))
        if ($hz -gt 1 -and ($enHz - $hz) -ge 5) {
            Uyari ('Ekran {0} {1} Hz destekliyor ama {2} Hz ile çalışıyor.' -f $no, $enHz, $hz)
            Oner ("Ekran {0}: Ayarlar > Sistem > Ekran > Gelişmiş ekran > 'Yenileme hızı' bölümünden {1} Hz seç; oyunlar çok daha akıcı görünür (Bakım penceresinde Araçlar > Yenileme hızı)." -f $no, $enHz)
        }
    }
    $kartlar = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { [string]$_.PNPDeviceID -like 'PCI*' })
    if ($Dizustu -and $kartlar.Count -ge 2) {
        Oner "Dizüstünde iki ekran kartı var: oyunları Ayarlar > Sistem > Ekran > Grafik bölümünden 'Yüksek performans' (harici kart) olarak ayarla ve oynarken prize takılı tut (Bakım penceresinde Araçlar > Grafik ayarları)."
    }
    if (@($kartlar | Where-Object { [string]$_.Name -match 'NVIDIA' }).Count -gt 0) {
        Oner "Oyunun yanında video düzenleme de yapıyorsan NVIDIA App'te 'NVIDIA Studio' sürücüsü daha kararlıdır; yalnızca oyun oynuyorsan 'Game Ready' sürücüsü yeni oyunları daha erken destekler."
    }
}

function RaporOyunKutuphanesi {
    param($r)
    $r.Add('')
    $r.Add('OYUN KÜTÜPHANESİ')
    $yollar = @(OyunKlasorleri)
    if ($yollar.Count -eq 0) { $r.Add('  Oyun klasörü bulunamadı.'); return }
    $harfler = @($yollar | ForEach-Object { if ($_ -match '^([A-Za-z]):') { $Matches[1].ToUpperInvariant() } } | Sort-Object -Unique)
    foreach ($harf in $harfler) {
        $bolum = Get-CimInstance Win32_LogicalDisk -Filter ("DeviceID='{0}:'" -f $harf) -ErrorAction SilentlyContinue
        if (-not $bolum) { continue }
        $tur = SurucuOrtami $harf
        $sayi = @($yollar | Where-Object { $_ -like "$($harf):*" }).Count
        $r.Add(('  {0}: ({1}) - {2} oyun klasörü / kütüphanesi, boş {3}' -f $harf, $tur, $sayi, (BoyutYaz $bolum.FreeSpace)))
        if ($tur -eq 'HDD') {
            Oner ('{0}: sürücüsü mekanik disk (HDD) ve oyun içeriyor. Sık oynadığın oyunları SSD''ye taşımak yükleme sürelerini ve oyun içi takılmaları belirgin azaltır.' -f $harf)
        }
        if ([double]$bolum.FreeSpace -lt 50GB) {
            Oner ('{0}: sürücüsünde {1} boş yer kaldı; oyun güncellemeleri ve gölgelendirici önbellekleri için en az 50 GB boş bırak.' -f $harf, (BoyutYaz $bolum.FreeSpace))
        }
    }
}

function RaporBaslaticilar {
    param($Baslangic)
    $desenler = [ordered]@{
        'Steam'           = 'steam\.exe'
        'Epic Games'      = 'EpicGamesLauncher'
        'EA app'          = 'EADesktop|EA Desktop'
        'Ubisoft Connect' = 'upc\.exe|UbisoftConnect|Ubisoft Game Launcher'
        'Amazon Games'    = 'Amazon Games'
        'GOG Galaxy'      = 'GalaxyClient'
        'Battle.net'      = 'Battle\.net'
        'Riot Client'     = 'RiotClient'
        'Discord'         = 'Discord'
    }
    $bulunan = [System.Collections.Generic.List[string]]::new()
    foreach ($ad in $desenler.Keys) {
        $desen = $desenler[$ad]
        if (@($Baslangic | Where-Object { ('{0} {1}' -f $_.Command, $_.Caption) -match $desen }).Count -gt 0) { $bulunan.Add($ad) }
    }
    if ($bulunan.Count -ge 2) {
        Oner ('Açılışta {0} oyun uygulaması başlıyor ({1}). Her biri arka planda RAM ve internet kullanır; yalnızca en sık kullandığını açılışta bırak (Bakım penceresinde Araçlar > Başlangıç uygulamaları).' -f $bulunan.Count, ($bulunan -join ', '))
    }
}

function RaporOyunAyarlari {
    param($r)
    $r.Add('')
    $r.Add('OYUN AYARLARI')
    $planMetni = (& powercfg.exe /getactivescheme) -join ' '
    $planAdi = '?'
    if ($planMetni -match '\(([^)]+)\)\s*$') { $planAdi = $Matches[1] }
    $oyunModu = RegOku 'HKCU:\Software\Microsoft\GameBar' 'AutoGameModeEnabled'
    $arkaKayit = RegOku 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR' 'HistoricalCaptureEnabled'
    $hags = RegOku 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' 'HwSchMode'
    $fare = [string](RegOku 'HKCU:\Control Panel\Mouse' 'MouseSpeed')
    $r.Add(('  Güç planı                : {0}' -f $planAdi))
    $r.Add(('  Oyun Modu                : {0}' -f $(if ($oyunModu -eq 0) { 'KAPALI' } else { 'açık' })))
    $r.Add(('  Arka planda oyun kaydı   : {0}' -f $(if ($arkaKayit -eq 1) { 'AÇIK' } else { 'kapalı' })))
    $r.Add(('  GPU zamanlaması (HAGS)   : {0}' -f $(if ($hags -eq 2) { 'açık' } elseif ($hags -eq 1) { 'kapalı' } else { 'varsayılan' })))
    if ($Win11) {
        $dx = [string](RegOku 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences' 'DirectXUserGlobalSettings')
        $r.Add(('  Pencereli oyun optimiz.  : {0}' -f $(if ($dx -match 'SwapEffectUpgradeEnable=1') { 'açık' } elseif ($dx -match 'SwapEffectUpgradeEnable=0') { 'kapalı' } else { 'varsayılan' })))
    }
    $r.Add(('  Fare ivmesi              : {0}' -f $(if ($fare -eq '0') { 'kapalı' } else { 'AÇIK' })))
    $hvciAcik = BellekButunluguAcik
    $r.Add(('  Bellek bütünlüğü         : {0}' -f $(if ($hvciAcik) { 'açık (hile önleyiciler için önerilir)' } else { 'KAPALI' })))
    if (-not $hvciAcik) { Oner 'Bellek bütünlüğü kapalı: Battlefield 6 gibi çekirdek seviyesinde hile önleyici kullanan oyunlar için açık olması önerilir (Bakım penceresindeki ayarlardan açılır).' }
    if ($oyunModu -eq 0) { Oner 'Oyun Modu kapalı. Açık olması, oyun sırasında Windows Update yüklemelerini ve bildirimleri durdurur (Bakım penceresindeki ayarlarda var).' }
    if ($arkaKayit -eq 1) { Oner 'Arka planda sürekli oyun kaydı açık ve ekran kartını sürekli meşgul ediyor. Kullanmıyorsan kapat (Bakım penceresindeki ayarlarda var).' }
}

function RaporAg {
    param($r)
    $r.Add('')
    $r.Add('AĞ (OYUN GECİKMESİ)')
    $rota = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Sort-Object -Property RouteMetric | Select-Object -First 1
    if (-not $rota) { $r.Add('  İnternet bağlantısı bulunamadı.'); return }
    $kablosuz = $false
    $adaptor = Get-NetAdapter -InterfaceIndex $rota.ifIndex -ErrorAction SilentlyContinue
    if ($adaptor) {
        $kablosuz = ([string]$adaptor.PhysicalMediaType -match '802\.11') -or ([string]$adaptor.InterfaceDescription -match 'Wi-?Fi|Wireless|WLAN')
        $tur = if ($kablosuz) { 'Wi-Fi' } else { 'Kablolu' }
        $r.Add(('  {0,-22}: {1} - {2} ({3})' -f 'Bağlantı', $tur, $adaptor.InterfaceDescription, $adaptor.LinkSpeed))
    }
    Bilgi 'Ağ gecikmesi ölçülüyor (yaklaşık 10 saniye)...'
    $agGecidi = [string]$rota.NextHop
    $yerel = $null
    $yerelOlculdu = $false
    if ($agGecidi -and $agGecidi -ne '0.0.0.0') {
        $yerel = PingOlc $agGecidi
        $yerelOlculdu = $true
    }
    $internet = PingOlc '1.1.1.1'
    if ($yerelOlculdu) { $r.Add((AgSatiri 'Modem / yönlendirici' $yerel)) }
    $r.Add((AgSatiri 'İnternet (1.1.1.1)' $internet))
    if ($kablosuz) {
        Oner 'Oyunda Wi-Fi yerine kablolu (Ethernet) bağlantı kullanmak ping dalgalanmasını ve anlık kopmaları belirgin azaltır.'
    }
    if ($yerel -and ($yerel.Ort -gt 10 -or $yerel.Titreme -gt 5 -or $yerel.Kayip -ge 5)) {
        Uyari 'Modem ile bilgisayar arasındaki bağlantıda gecikme ya da paket kaybı var.'
        Oner 'Wi-Fi kullanıyorsan modeme yaklaş ya da 5 GHz ağa bağlan; kablolu bağlantıda kabloyu ve modem portunu değiştirip dene.'
    }
    if ($internet -and ($internet.Kayip -ge 5 -or $internet.Titreme -gt 15)) {
        Oner 'İnternet bağlantısında paket kaybı ya da dalgalanma var. Modemi 30 saniye kapatıp aç; sürerse internet sağlayıcını ara.'
    }
}

function RaporGorselUygulamalar {
    param($r)
    $yerel = @(KullaniciProfilleri | ForEach-Object { Join-Path $_ 'AppData\Local' })
    $uygulamalar = @(
        [pscustomobject]@{ Ad = 'Lively Wallpaper'; Surec = @('Lively')
            Yollar = @($yerel | ForEach-Object { Join-Path $_ 'Lively Wallpaper'; Join-Path $_ 'Packages\12030rocksdanister.LivelyWallpaper_*' }) },
        [pscustomobject]@{ Ad = 'Wallpaper Engine'; Surec = @('wallpaper32', 'wallpaper64')
            Yollar = @(SteamKutuphaneleri | ForEach-Object { Join-Path $_ 'steamapps\common\wallpaper_engine' }) },
        [pscustomobject]@{ Ad = 'Rainmeter'; Surec = @('Rainmeter'); Yollar = @((Join-Path $env:ProgramFiles 'Rainmeter\Rainmeter.exe')) },
        [pscustomobject]@{ Ad = 'TranslucentTB'; Surec = @('TranslucentTB')
            Yollar = @($yerel | ForEach-Object { Join-Path $_ 'Packages\28017CharlesMilette.TranslucentTB_*' }) },
        [pscustomobject]@{ Ad = 'Windhawk'; Surec = @('windhawk'); Yollar = @((Join-Path $env:ProgramFiles 'Windhawk')) },
        [pscustomobject]@{ Ad = 'StartAllBack'; Surec = @()
            Yollar = @(@((Join-Path $env:ProgramFiles 'StartAllBack')) + @($yerel | ForEach-Object { Join-Path $_ 'StartAllBack' })) },
        [pscustomobject]@{ Ad = 'ExplorerPatcher'; Surec = @(); Yollar = @((Join-Path $env:ProgramFiles 'ExplorerPatcher')) }
    )
    $r.Add('')
    $r.Add('GÖRSEL UYGULAMALAR (ayarlarına dokunulmadı)')
    $ekranSayisi = @(EkranModlari).Count
    $bulunan = 0
    foreach ($uygulama in $uygulamalar) {
        $durum = GorselUygulamaDurumu $uygulama.Surec $uygulama.Yollar
        if (-not $durum) { continue }
        $bulunan++
        $r.Add(('  {0,-17}: {1}' -f $uygulama.Ad, $durum))
        switch ($uygulama.Ad) {
            'Lively Wallpaper' {
                $metin = 'Lively Wallpaper, tam ekran oyunlarda duvar kâğıdını kendiliğinden duraklatır.'
                if ($ekranSayisi -gt 1) {
                    $metin += ' Birden fazla ekranın olduğu için Lively > Ayarlar > Performans bölümünde duraklatmanın bütün ekranlara uygulanmasını seç; yoksa diğer ekrandaki duvar kâğıdı oyun sırasında ekran kartını kullanmaya devam eder.'
                }
                $metin += " Pencere modunda oynadığın oyunları aynı bölümdeki uygulama kurallarına 'Duraklat' olarak ekleyebilirsin."
                Oner $metin
            }
            'Wallpaper Engine' {
                Oner "Wallpaper Engine > Ayarlar > Performans: başka uygulama tam ekrandayken 'Duraklat' seçili olsun; birden fazla ekranda duraklatmayı bütün ekranlara uygula."
            }
            'Rainmeter' {
                Oner 'Rainmeter: sürekli güncellenen skinler (ses görselleştirici, sistem izleme) oyun sırasında işlemci kullanır; ağır skinleri oyundan önce kapatabilirsin.'
            }
            { $_ -in @('Windhawk', 'StartAllBack', 'ExplorerPatcher') } {
                Oner ('{0} Windows görünümünü değiştiriyor: büyük bir Windows güncellemesinden sonra görev çubuğu ya da Başlat menüsü bozulursa önce {0} uygulamasını güncelle.' -f $uygulama.Ad)
            }
        }
    }
    if ($bulunan -eq 0) { $r.Add('  Bulunamadı.') }
}

function BiosGuncellemeNotu {
    param($Denetim, $r)
    if ($Denetim.Durum -ne 'var') { return }
    $bosluk = ' ' * 20
    foreach ($not in @(BiosSifirlanacaklar)) { $r.Add(('{0}Kurarsan: {1}.' -f $bosluk, $not)) }
    if (IntelRaptorMasaustu) {
        $mikrokod = IntelMikrokodu
        if ($null -ne $mikrokod -and $mikrokod -ge 0x12F) {
            $r.Add(('{0}İşlemci mikrokodu güncel (0x{1:X}): kararsızlık düzeltmesi için bu güncelleme şart değil.' -f $bosluk, $mikrokod))
        }
    }
}

function SaglikRaporu {
    Baslik 'Sağlık raporu hazırlanıyor'
    $r = [System.Collections.Generic.List[string]]::new()
    $simdi = Get-Date
    $hafta = AdarevaSinir $simdi.AddDays(-7)
    $isletim = Get-CimInstance Win32_OperatingSystem
    $islemci = [string](Get-CimInstance Win32_Processor | Select-Object -First 1).Name
    $toplamKB = [double]$isletim.TotalVisibleMemorySize
    $ramYuzde = 0
    if ($toplamKB -gt 0) { $ramYuzde = [int][math]::Round((1 - ([double]$isletim.FreePhysicalMemory / $toplamKB)) * 100) }
    $acikSure = $simdi - $isletim.LastBootUpTime

    $r.Add(('OYUN BİLGİSAYARI SAĞLIK RAPORU - {0}' -f $simdi.ToString('dd.MM.yyyy HH:mm')))
    $r.Add(('=' * 64))
    $r.Add('')
    $r.Add('SİSTEM')
    $r.Add(('  Bilgisayar      : {0} {1}' -f $SistemCS.Manufacturer, $SistemCS.Model))
    $r.Add(('  Bilgisayar adı  : {0}' -f $env:COMPUTERNAME))
    $r.Add(('  Windows         : {0} {1} (derleme {2}.{3})' -f $isletim.Caption, $WinSurum, $isletim.BuildNumber, $SistemCV.UBR))
    $r.Add(('  Bellek (RAM)    : {0} GB, şu an %{1} kullanımda' -f $RamGB, $ramYuzde))
    RaporBellek $r
    $r.Add(('  Açık kalma      : {0} gün {1} saat' -f $acikSure.Days, $acikSure.Hours))

    if ($acikSure.TotalDays -ge 7) {
        Oner ("Bilgisayar {0} gündür yeniden başlatılmamış. Haftada en az bir kez 'Yeniden başlat' demek birçok yavaşlığı giderir." -f [int]$acikSure.TotalDays)
    }
    if ($RamGB -lt 8) { Oner "RAM $RamGB GB. Windows 10/11 için en etkili hızlandırma, RAM'i en az 8 GB'a (tercihen 16 GB) çıkarmaktır." }
    elseif ($ramYuzde -ge 85) { Oner "RAM'in %$ramYuzde kadarı dolu. Aynı anda açık program/sekme sayısını azaltmak ya da RAM eklemek hızı belirgin artırır." }

    $destekBitis = $null
    $kurumsal = ([string]$SistemCV.EditionID) -match 'Enterprise|Education|IoT|Server'
    if (-not $kurumsal) {
        if (-not $Win11) { $destekBitis = [datetime]'2025-10-14' }
        else {
            $takvim = @{ '21H2' = '2023-10-10'; '22H2' = '2024-10-08'; '23H2' = '2025-11-11'; '24H2' = '2026-10-13'; '25H2' = '2027-10-12'; '26H2' = '2029-10-09' }
            if ($takvim.ContainsKey($WinSurum)) { $destekBitis = [datetime]$takvim[$WinSurum] }
        }
    }
    if ($destekBitis -and ($simdi -gt $destekBitis)) {
        $r.Add(('  Destek durumu   : DESTEK BİTTİ ({0})' -f $destekBitis.ToString('dd.MM.yyyy')))
        if ($Win11) {
            Uyari ('Windows 11 {0} sürümünün desteği {1} tarihinde bitti; artık güvenlik güncellemesi almıyor.' -f $WinSurum, $destekBitis.ToString('dd.MM.yyyy'))
            Oner 'Ayarlar > Windows Update bölümünden en yeni Windows 11 sürümüne güncelle (dosyaların ve programların silinmez).'
        } else {
            Uyari 'Windows 10 desteği sona erdi; bu bilgisayar artık düzenli güvenlik güncellemesi almıyor.'
            Oner "Bilgisayarın uygunsa Windows 11'e geçmen önerilir (Ayarlar > Windows Update)."
        }
    }

    $planMetni = (& powercfg.exe /getactivescheme) -join ' '
    $planAdi = '?'
    if ($planMetni -match '\(([^)]+)\)\s*$') { $planAdi = $Matches[1] }
    $hiber = (Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' -Name HiberbootEnabled -ErrorAction SilentlyContinue).HiberbootEnabled
    $r.Add(('  Güç planı       : {0}' -f $planAdi))
    $r.Add(('  Hızlı Başlangıç : {0}' -f $(if ($hiber -eq 0) { 'kapalı' } else { 'açık' })))
    if ($CiftOnyukleme) {
        $r.Add('  Çift önyükleme  : var (Windows + Linux)')
        if ($hiber -ne 0) {
            Uyari 'Çift önyükleme var ama Hızlı Başlangıç açık: Linux ile ortak kullanılan diskte veri bozulması riski var.'
            Oner 'Hızlı Başlangıç''ı kapat (Bakım penceresindeki ayarlarda var).'
        }
        if ((RegOku 'HKLM:\SYSTEM\CurrentControlSet\Control\TimeZoneInformation' 'RealTimeIsUniversal') -ne 1) {
            Oner "Linux'tan Windows'a dönünce saat birkaç saat kayıyorsa Windows'un donanım saatini UTC okuması gerekir (kayıt defteri: TimeZoneInformation > RealTimeIsUniversal = 1). Bu araç her bakımda saati internetten de eşitler."
        }
    }

    if (-not $SistemCS.AutomaticManagedPagefile) {
        if (@(Get-CimInstance Win32_PageFileSetting -ErrorAction SilentlyContinue).Count -eq 0) {
            $r.Add('  Sanal bellek    : KAPALI')
            Uyari 'Sanal bellek (sayfa dosyası) kapatılmış; bu, programların çökmesine yol açabilir.'
            Oner "Çalıştır'a (Win+R) SystemPropertiesPerformance yaz > Gelişmiş > Sanal bellek > Değiştir > 'Tüm sürücüler için disk belleği dosyası boyutunu otomatik yönet' seçeneğini aç."
        } else { $r.Add('  Sanal bellek    : elle ayarlanmış') }
    }

    RaporDonanim $r -DisklerYok

    $r.Add('')
    $r.Add('EKRAN KARTI')
    foreach ($ekran in @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { [string]$_.PNPDeviceID -like 'PCI*' })) {
        $surucuTarihi = $ekran.DriverDate
        $tarihYazi = if ($surucuTarihi) { $surucuTarihi.ToString('dd.MM.yyyy') } else { '?' }
        $r.Add(('  {0} - sürücü {1} ({2})' -f $ekran.Name, $ekran.DriverVersion, $tarihYazi))
        if ([string]$ekran.InfFilename -eq 'display.inf') {
            Uyari ('Ekran kartı sürücüsü yüklü değil ({0}); bu durum bilgisayarı ciddi şekilde yavaşlatır.' -f $ekran.Name)
            Oner 'Ekran kartı sürücüsünü üreticinin sitesinden (NVIDIA / AMD / Intel) ya da bilgisayar üreticinin destek sayfasından kur.'
        } elseif ($surucuTarihi -and ($surucuTarihi -lt $simdi.AddMonths(-6))) {
            Oner ('Ekran kartı sürücüsü 6 aydan eski ({0}). Yeni oyunlarda performans ve hata düzeltmeleri için {1} ile güncelle.' -f $ekran.Name, (GpuUygulamasi $ekran.Name))
        }
    }

    RaporEkranlar $r

    $r.Add('')
    $r.Add('DİSKLER')
    $sistemDiski = $null
    try { $sistemDiski = [string](Get-Partition -DriveLetter $env:SystemDrive[0] -ErrorAction Stop | Get-Disk -ErrorAction Stop).Number } catch {}
    foreach ($disk in @(Get-PhysicalDisk -ErrorAction SilentlyContinue)) {
        $ortam = [string]$disk.MediaType
        $tur = 'tür bilinmiyor'
        if ($ortam -eq 'SSD' -or $ortam -eq '4') { $tur = 'SSD' } elseif ($ortam -eq 'HDD' -or $ortam -eq '3') { $tur = 'HDD' }
        $durumKodu = [string]$disk.HealthStatus
        $saglik = 'bilinmiyor'
        if ($durumKodu -eq 'Healthy' -or $durumKodu -eq '0') { $saglik = 'Sağlıklı' }
        elseif ($durumKodu -eq 'Warning' -or $durumKodu -eq '1') { $saglik = 'UYARI' }
        elseif ($durumKodu -eq 'Unhealthy' -or $durumKodu -eq '2') { $saglik = 'SORUNLU' }
        $ekler = [System.Collections.Generic.List[string]]::new()
        $sayac = $null
        try { $sayac = $disk | Get-StorageReliabilityCounter -ErrorAction Stop } catch {}
        if ($sayac) {
            if ($null -ne $sayac.Wear) { $ekler.Add(('aşınma %{0}' -f $sayac.Wear)) }
            if ($sayac.Temperature -gt 0) { $ekler.Add(('{0} °C' -f $sayac.Temperature)) }
            if ($sayac.PowerOnHours -gt 0) { $ekler.Add(('{0} saat çalışmış' -f $sayac.PowerOnHours)) }
            if ($sayac.ReadErrorsUncorrected -gt 0) { $ekler.Add(('{0} düzeltilemeyen okuma hatası' -f $sayac.ReadErrorsUncorrected)) }
        }
        $ekYazi = ''
        if ($ekler.Count -gt 0) { $ekYazi = ', ' + ($ekler -join ', ') }
        $r.Add(('  {0} ({1}, {2}) - {3}{4}' -f $disk.FriendlyName, $tur, (BoyutYaz $disk.Size), $saglik, $ekYazi))
        if ($saglik -eq 'UYARI' -or $saglik -eq 'SORUNLU') {
            Uyari ('Disk sağlık uyarısı: {0} ({1}).' -f $disk.FriendlyName, $saglik)
            Oner 'Önemli dosyalarını hemen harici bir diske ya da buluta yedekle ve sorunlu diski değiştirmeyi planla.'
        }
        if ($sayac -and ($sayac.Wear -ge 80)) {
            Uyari ('{0} ömrünün %{1} kadarını kullanmış.' -f $disk.FriendlyName, $sayac.Wear)
            Oner 'SSD ömrünün sonuna yaklaşıyor; yedek alıp değiştirmeyi planla.'
        }
        if ($sayac -and ($sayac.ReadErrorsUncorrected -gt 0)) {
            Uyari ('{0} üzerinde düzeltilemeyen okuma hataları var.' -f $disk.FriendlyName)
            Oner 'Disk okuma hataları veri kaybının habercisi olabilir; önemli dosyalarını yedekle.'
        }
        if ($tur -eq 'HDD' -and $sistemDiski -and ([string]$disk.DeviceId -eq $sistemDiski)) {
            Oner "Windows mekanik bir diskte (HDD) kurulu. Bilgisayarı en çok hızlandıracak tek değişiklik SSD'ye geçmektir; açılış ve program yükleme birkaç kat hızlanır."
        }
    }
    try {
        $ariza = @(Get-CimInstance -Namespace 'root/wmi' -ClassName MSStorageDriver_FailurePredictStatus -ErrorAction Stop | Where-Object { $_.PredictFailure })
        if ($ariza.Count -gt 0) {
            $r.Add('  !!! SMART ARIZA TAHMİNİ: en az bir disk yakında arızalanabilir !!!')
            Uyari 'DİSK ARIZA UYARISI: Bir diskin kendi arıza tahmini (SMART) olumsuz.'
            Oner 'HEMEN önemli dosyalarını yedekle ve diski değiştir.'
        }
    } catch {}

    $r.Add('')
    $r.Add('SÜRÜCÜLER')
    foreach ($bolum in @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' -ErrorAction SilentlyContinue)) {
        if (-not $bolum.Size) { continue }
        $oran = [int][math]::Round(([double]$bolum.FreeSpace / [double]$bolum.Size) * 100)
        $r.Add(('  {0} {1,-6} toplam {2,-9} boş {3,-9} (%{4})' -f $bolum.DeviceID, $bolum.FileSystem, (BoyutYaz $bolum.Size), (BoyutYaz $bolum.FreeSpace), $oran))
        if (($bolum.DeviceID -eq $env:SystemDrive) -and (($oran -lt 15) -or ([double]$bolum.FreeSpace -lt 20GB))) {
            Uyari ('{0} sürücüsünde yer az: {1} boş (%{2}).' -f $bolum.DeviceID, (BoyutYaz $bolum.FreeSpace), $oran)
            Oner "Sistem sürücüsünde en az %15-20 boş alan bırak: büyük dosyaları başka diske taşı, kullanmadığın programları Ayarlar > Uygulamalar'dan kaldır."
        }
    }

    RaporOyunKutuphanesi $r

    function OlayGetir {
        param([hashtable]$Filtre)
        $Filtre['StartTime'] = $hafta
        try { return @(Get-WinEvent -FilterHashtable $Filtre -ErrorAction Stop) } catch { return @() }
    }
    $kapanma   = @(OlayGetir @{ LogName = 'System'; Id = 41 } | Where-Object { $_.ProviderName -like '*Kernel-Power*' })
    $maviEkran = @(OlayGetir @{ LogName = 'System'; Id = 1001 } | Where-Object { $_.ProviderName -like '*WER-SystemErrorReporting*' -or $_.ProviderName -eq 'BugCheck' })
    $diskOlay  = @(OlayGetir @{ LogName = 'System'; Id = 7, 51, 153 } | Where-Object { $_.ProviderName -eq 'disk' })
    $ntfsOlay  = @(OlayGetir @{ LogName = 'System'; Id = 55 } | Where-Object { $_.ProviderName -like '*Ntfs*' })
    $wheaHata  = @(OlayGetir @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WHEA-Logger' } | Where-Object { $_.Level -le 2 })
    $cokme     = @(OlayGetir @{ LogName = 'Application'; Id = 1000 } | Where-Object { $_.ProviderName -eq 'Application Error' })
    $dokumler  = @(Get-ChildItem -LiteralPath (Join-Path $env:SystemRoot 'Minidump') -Filter '*.dmp' -ErrorAction SilentlyContinue)
    $enCok = @($cokme | ForEach-Object { [string]$_.Properties[0].Value } | Group-Object | Sort-Object -Property Count -Descending | Select-Object -First 3)
    $cokmeYazi = ''
    if ($enCok.Count -gt 0) { $cokmeYazi = '  (en çok: ' + (($enCok | ForEach-Object { '{0} x{1}' -f $_.Name, $_.Count }) -join ', ') + ')' }
    $acilisSn = 0
    $acilisTarihi = $null
    try {
        $acilisOlayi = Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Diagnostics-Performance/Operational'; Id = 100 } -MaxEvents 1 -ErrorAction Stop
        $xml = [xml]$acilisOlayi.ToXml()
        $ms = ($xml.Event.EventData.Data | Where-Object { $_.Name -eq 'BootTime' }).'#text'
        if ($ms) { $acilisSn = [int][math]::Round([double]$ms / 1000); $acilisTarihi = $acilisOlayi.TimeCreated }
    } catch {}

    $r.Add('')
    $r.Add('SON 7 GÜN')
    $r.Add(('  Beklenmedik kapanma       : {0}' -f $kapanma.Count))
    $r.Add(('  Mavi ekran (BSOD)         : {0}  (Minidump klasöründe toplam {1} kayıt)' -f $maviEkran.Count, $dokumler.Count))
    $r.Add(('  Disk okuma/yazma hatası   : {0}' -f $diskOlay.Count))
    $r.Add(('  Dosya sistemi hatası      : {0}' -f $ntfsOlay.Count))
    $r.Add(('  Donanım (WHEA) hatası     : {0}' -f $wheaHata.Count))
    $r.Add(('  Uygulama çökmesi          : {0}{1}' -f $cokme.Count, $cokmeYazi))
    if ($acilisSn -gt 0) { $r.Add(('  Son tam açılış süresi     : {0} sn ({1})' -f $acilisSn, $acilisTarihi.ToString('dd.MM.yyyy'))) }

    if (-not $BKM.CokmeAnaliziSirada) {
        if ($maviEkran.Count -gt 0) { Uyari ('Son 7 günde {0} mavi ekran (sistem çökmesi) yaşanmış.' -f $maviEkran.Count) }
        if (($diskOlay.Count + $ntfsOlay.Count) -gt 0) { Uyari 'Son 7 günde disk / dosya sistemi hataları kaydedilmiş.' }
        if ($wheaHata.Count -gt 0) { Uyari ('Son 7 günde {0} donanım (WHEA) hatası kaydedilmiş.' -f $wheaHata.Count) }
        if (($kapanma.Count + $maviEkran.Count + $diskOlay.Count + $ntfsOlay.Count + $wheaHata.Count) -gt 0) {
            Oner ('Son 7 günde çökme, ani kapanma ya da donanım hatası kayıtları var: olası nedenlerini ve yapman gerekenleri görmek için Bakım penceresinde Çökme analizi işini çalıştır.' -f $MenuCokme)
        }
    }
    if ($acilisSn -gt 60) { Oner ('Son tam açılış {0} saniye sürmüş. Başlangıç uygulamalarını azaltmak açılışı en çok hızlandıran adımdır (Bakım penceresinde Araçlar > Başlangıç uygulamaları).' -f $acilisSn) }

    $sorunlu = @(Get-CimInstance Win32_PnPEntity -ErrorAction SilentlyContinue | Where-Object { $_.ConfigManagerErrorCode -and ($_.ConfigManagerErrorCode -notin 22, 45) })
    $r.Add('')
    $r.Add(('SORUNLU AYGITLAR ({0})' -f $sorunlu.Count))
    foreach ($aygit in $sorunlu) { $r.Add(('  - {0} (hata kodu {1})' -f $aygit.Name, $aygit.ConfigManagerErrorCode)) }
    if ($sorunlu.Count -gt 0) {
        Uyari ('{0} aygıtta sürücü sorunu var (ayrıntılar raporda).' -f $sorunlu.Count)
        Oner 'Aygıt Yöneticisinde sarı ünlemli aygıtlar için: Ayarlar > Windows Update > Gelişmiş seçenekler > İsteğe bağlı güncellemeler (Bakım penceresinde Araçlar > Sürücü güncellemeleri).'
    }

    $baslangic = @(BaslangicProgramlari)
    $r.Add('')
    $r.Add(('AÇILIŞTA ÇALIŞAN PROGRAMLAR ({0})' -f $baslangic.Count))
    foreach ($b in $baslangic) { $r.Add(('  - {0}  [{1}]' -f $b.Caption, $b.Location)) }
    if ($baslangic.Count -ge 10) {
        Oner ("Açılışta {0} program çalışıyor. Gerekmeyenleri Ayarlar > Uygulamalar > Başlangıç'tan kapatmak açılışı hızlandırır (Bakım penceresinde Araçlar > Başlangıç uygulamaları)." -f $baslangic.Count)
    }
    RaporBaslaticilar $baslangic

    RaporOyunAyarlari $r
    RaporAg $r
    RaporGorselUygulamalar $r

    $r.Add('')
    $r.Add('GÜVENLİK')
    try {
        $acikKoruma = $false
        foreach ($av in @(Get-CimInstance -Namespace 'root/SecurityCenter2' -ClassName AntiVirusProduct -ErrorAction Stop)) {
            $urunDurumu = [int64]$av.productState
            $etkin = ($urunDurumu -band 0x1000) -ne 0
            $guncel = ($urunDurumu -band 0x10) -eq 0
            if ($etkin) { $acikKoruma = $true }
            $r.Add(('  Antivirüs       : {0} ({1}, tanımlar {2})' -f $av.displayName, $(if ($etkin) { 'açık' } else { 'kapalı' }), $(if ($guncel) { 'güncel' } else { 'ESKİ' })))
        }
        if (-not $acikKoruma) {
            Uyari 'Açık bir antivirüs koruması bulunamadı!'
            Oner 'Windows Güvenliği > Virüs ve tehdit koruması bölümünden gerçek zamanlı korumayı aç.'
        }
    } catch { $r.Add('  Antivirüs       : bilgi alınamadı') }
    try {
        $kapaliProfil = @(Get-NetFirewallProfile -ErrorAction Stop | Where-Object { [string]$_.Enabled -eq 'False' })
        if ($kapaliProfil.Count -gt 0) {
            $r.Add(('  Güvenlik duvarı : KAPALI ({0})' -f (($kapaliProfil | ForEach-Object { $_.Name }) -join ', ')))
            Uyari 'Windows Güvenlik Duvarı bazı ağ profillerinde kapalı.'
            Oner 'Başka bir güvenlik duvarı kullanmıyorsan Windows Güvenliği > Güvenlik duvarı ve ağ koruması bölümünden aç.'
        } else { $r.Add('  Güvenlik duvarı : açık') }
    } catch {}
    $guvenliAcilis = $null
    try { $guvenliAcilis = [bool](Confirm-SecureBootUEFI -ErrorAction Stop) } catch {}
    if ($null -eq $guvenliAcilis) { $r.Add('  Secure Boot     : desteklenmiyor ya da okunamadı (eski BIOS modu olabilir)') }
    else { $r.Add(('  Secure Boot     : {0}' -f (AcikKapali $guvenliAcilis))) }
    if ($guvenliAcilis -eq $true) { RaporSecureBootSertifikalari $r }
    $tpmSurum = ''
    $tpmAcik = $false
    try {
        $tpm = Get-CimInstance -Namespace 'root\cimv2\Security\MicrosoftTpm' -ClassName Win32_Tpm -ErrorAction Stop | Select-Object -First 1
        if ($tpm) {
            $tpmSurum = ([string]$tpm.SpecVersion -split ',')[0].Trim()
            $tpmAcik = [bool]$tpm.IsEnabled_InitialValue
        }
    } catch {}
    if ($tpmSurum) { $r.Add(('  TPM             : {0} ({1})' -f $tpmSurum, $(if ($tpmAcik) { 'açık' } else { 'KAPALI' }))) }
    else { $r.Add("  TPM             : bulunamadı (BIOS'ta kapalı olabilir)") }
    if ($guvenliAcilis -ne $true -or -not $tpmAcik -or $tpmSurum -notlike '2*') {
        Uyari 'Secure Boot ya da TPM 2.0 hazır değil: Battlefield 6 gibi çekirdek seviyesinde hile önleyici kullanan oyunlar açılmaz.'
        $sbOneri = "BIOS'ta Secure Boot'u ve TPM'yi (Intel PTT / AMD fTPM) aç."
        if ($CiftOnyukleme) { $sbOneri += " Çift önyükleme var: Secure Boot'u açmadan önce Linux'un Secure Boot ile açılabildiğinden emin ol, yoksa Linux başlamayabilir." }
        Oner $sbOneri
    }
    try {
        $sonGuncelleme = Get-HotFix -ErrorAction Stop | Where-Object { $_.InstalledOn } | Sort-Object -Property InstalledOn -Descending | Select-Object -First 1
        if ($sonGuncelleme) {
            $kurulum = [datetime]$sonGuncelleme.InstalledOn
            $r.Add(('  Son güncelleme  : {0} ({1})' -f $sonGuncelleme.HotFixID, $kurulum.ToString('dd.MM.yyyy')))
            if ($kurulum -lt $simdi.AddDays(-45)) {
                Uyari 'Windows 45 günden uzun süredir güncelleme yüklememiş.'
                Oner ('Ayarlar > Windows Update bölümünden güncellemeleri denetle; hata alırsan Bakım penceresinde Sorun giderme > Windows Update sıfırlama işini çalıştır.' -f $MenuUpdate)
            }
        }
    } catch {}
    try {
        $hostsKayit = @(Get-Content -LiteralPath (Join-Path $env:SystemRoot 'System32\drivers\etc\hosts') -ErrorAction Stop | Where-Object { $_ -match '^\s*[^#\s]' })
        if ($hostsKayit.Count -gt 0) {
            $r.Add(('  hosts dosyası   : {0} özel kayıt' -f $hostsKayit.Count))
            Oner ('hosts dosyasında {0} özel kayıt var. Bunları sen ya da tanıdığın bir program eklemediyse kötü amaçlı yazılım işareti olabilir (C:\Windows\System32\drivers\etc\hosts).' -f $hostsKayit.Count)
        }
    } catch {}
    $vekil = Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' -ErrorAction SilentlyContinue
    if ($vekil -and ($vekil.ProxyEnable -eq 1)) {
        $r.Add(('  Proxy           : AÇIK ({0})' -f $vekil.ProxyServer))
        Oner 'Sistemde proxy açık. Bunu sen ya da iş yerin ayarlamadıysa Ayarlar > Ağ ve İnternet > Proxy bölümünden kapat (reklam yazılımları bunu yapabilir).'
    }

    $r.Add('')
    $r.Add('EN ÇOK BELLEK KULLANAN 5 İŞLEM')
    foreach ($islem in @(Get-Process | Sort-Object -Property WorkingSet64 -Descending | Select-Object -First 5)) {
        $r.Add(('  {0,-30} {1}' -f $islem.ProcessName, (BoyutYaz $islem.WorkingSet64)))
    }

    if ($Dizustu) {
        $r.Add('')
        $r.Add('PİL')
        try {
            $tasarim = [double](Get-CimInstance -Namespace 'root/wmi' -ClassName BatteryStaticData -ErrorAction Stop | Select-Object -First 1).DesignedCapacity
            $tamDolu = [double](Get-CimInstance -Namespace 'root/wmi' -ClassName BatteryFullChargedCapacity -ErrorAction Stop | Select-Object -First 1).FullChargedCapacity
            if ($tasarim -gt 0 -and $tamDolu -gt 0) {
                $pilSaglik = [int][math]::Round($tamDolu / $tasarim * 100)
                $r.Add(('  Pil sağlığı     : %{0} (yeni pile göre)' -f $pilSaglik))
                if ($pilSaglik -lt 60) { Oner ('Pil kapasitesi %{0} seviyesine düşmüş; şarj çabuk bitiyorsa pil değişimi gerekir.' -f $pilSaglik) }
            }
        } catch {}
        $pilRaporu = Join-Path $BKM.Klasor 'pil-raporu.html'
        & powercfg.exe /batteryreport /output $pilRaporu 2>$null | Out-Null
        if (Test-Path -LiteralPath $pilRaporu) { $r.Add('  Ayrıntılı rapor : pil-raporu.html') }
    }

    $r.Add('')
    $r.Add('BULGULAR')
    if ($BKM.Uyarilar.Count -eq 0) { $r.Add('  Önemli bir sorun bulunmadı.') }
    else { foreach ($u in $BKM.Uyarilar) { $r.Add("  ! $u") } }
    $r.Add('')
    $r.Add('ÖNERİLER')
    if ($BKM.Oneriler.Count -eq 0) { $r.Add('  -') }
    else { foreach ($o in $BKM.Oneriler) { $r.Add("  > $o") } }

    $raporDosyasi = Join-Path $BKM.Klasor 'saglik-raporu.txt'
    $r | Set-Content -LiteralPath $raporDosyasi -Encoding UTF8
    Write-Host ''
    foreach ($satir in $r) { Write-Host ('  ' + $satir) }
    Tamam "Sağlık raporu kaydedildi: $raporDosyasi"
}

function MasaustuKlasoru {
    $yol = [Environment]::GetFolderPath('Desktop')
    $konsol = [string]$SistemCS.UserName
    $calisan = '{0}\{1}' -f $env:USERDOMAIN, $env:USERNAME
    if ($konsol -and $konsol -ne $calisan) {
        try {
            $sid = (New-Object System.Security.Principal.NTAccount($konsol)).Translate([System.Security.Principal.SecurityIdentifier]).Value
            $profil = [string](Get-CimInstance -ClassName Win32_UserProfile -Filter ("SID='{0}'" -f $sid) -ErrorAction Stop).LocalPath
            $kabuk = ''
            try {
                $anahtar = Get-Item -LiteralPath ('Registry::HKEY_USERS\{0}\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders' -f $sid) -ErrorAction Stop
                $kabuk = [string]$anahtar.GetValue('Desktop', $null, 'DoNotExpandEnvironmentNames')
            } catch {}
            if ($kabuk -and $profil) { $kabuk = [regex]::Replace($kabuk, '%USERPROFILE%', $profil.Replace('$', '$$'), 'IgnoreCase, CultureInvariant') }
            elseif ($profil) { $kabuk = Join-Path $profil 'Desktop' }
            if ($kabuk -and $kabuk -notmatch '%' -and (Test-Path -LiteralPath $kabuk)) { $yol = $kabuk }
        } catch {}
    }
    return $yol
}

function IslemAdiYazi {
    switch ([string]$BKM.IslemAdi) {
        'tam-bakim'           { return 'Tam bakım' }
        'tek-tikla-bakim'     { return 'Tek tıkla bakım' }
        'hizli-temizlik'      { return 'Hızlı temizlik' }
        'oyun-ayarlari'       { return 'Oyun, güç ve gizlilik ayarları' }
        'performans-ayarlari' { return 'Performans ve gizlilik ayarları' }
        'sistem-onarimi'      { return 'Sistem onarımı' }
        'virus-taramasi'      { return 'Virüs taraması' }
        'saglik-raporu'       { return 'Sağlık raporu' }
        'cokme-analizi'       { return 'Çökme analizi' }
        'ag-onarimi'          { return 'İnternet / ağ onarımı' }
        'update-onarimi'      { return 'Windows Update onarımı' }
        'program-guncelleme'  { return 'Program güncelleme' }
        'geri-alma'           { return 'Ayarları geri alma' }
        'araclar'             { return 'Ek araçlar' }
        'donanim-bilgisi'     { return 'Donanım bilgisi ve BIOS güncellemesi' }
    }
    return [string]$BKM.IslemAdi
}

function TcpDene {
    param([string]$Adres, [int]$Port = 443, [int]$Sure = 3000)
    $istemci = New-Object System.Net.Sockets.TcpClient
    try {
        $deneme = $istemci.BeginConnect($Adres, $Port, $null, $null)
        if (-not $deneme.AsyncWaitHandle.WaitOne($Sure)) { return $false }
        $istemci.EndConnect($deneme)
        return $true
    } catch {
        return $false
    } finally {
        $istemci.Close()
    }
}

function WebMetin {
    param([string]$Adres, [int]$Sure = 10000)
    try {
        $istek = [System.Net.WebRequest]::Create($Adres)
        $istek.Timeout = $Sure
        $istek.ReadWriteTimeout = $Sure
        $yanit = $istek.GetResponse()
        try {
            $okuyucu = [System.IO.StreamReader]::new($yanit.GetResponseStream())
            try { return $okuyucu.ReadToEnd() } finally { $okuyucu.Dispose() }
        } finally {
            $yanit.Close()
        }
    } catch {
        return $null
    }
}

function AgDenetimi {
    $d = [pscustomobject]@{
        Sorunlar    = [System.Collections.Generic.List[string]]::new()
        Bilgiler    = [System.Collections.Generic.List[string]]::new()
        InternetVar = $false
    }
    $kartlar = @(Get-NetAdapter -Physical -ErrorAction SilentlyContinue |
        Where-Object { [string]$_.Status -eq 'Up' -and [string]$_.InterfaceDescription -notmatch 'Bluetooth' })
    if ($kartlar.Count -eq 0) {
        $d.Sorunlar.Add('Bağlı ağ kartı yok: ağ kablosu takılı değil ya da Wi-Fi bağlı değil.')
        return $d
    }
    $d.Bilgiler.Add(('Bağlantı: {0}' -f (@($kartlar | ForEach-Object { '{0} ({1})' -f ([string]$_.InterfaceDescription).Trim(), $_.LinkSpeed }) -join '; ')))
    $indeksler = @($kartlar | ForEach-Object { [int]$_.ifIndex })
    $dnsler = @(Get-DnsClientServerAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
        Where-Object { $indeksler -contains [int]$_.InterfaceIndex } | ForEach-Object { $_.ServerAddresses } | Select-Object -Unique)
    if ($dnsler.Count -gt 0) { $d.Bilgiler.Add(('DNS sunucuları: {0}' -f ($dnsler -join ', '))) }
    $proxy = Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' -ErrorAction SilentlyContinue
    $proxyAcik = ($proxy -and [int]$proxy.ProxyEnable -eq 1 -and $proxy.ProxyServer)
    if ($proxyAcik) { $d.Bilgiler.Add(('Proxy açık: {0}' -f $proxy.ProxyServer)) }

    $gecit = ''
    $yapilar = @(Get-NetIPConfiguration -ErrorAction SilentlyContinue |
        Where-Object { $_.IPv4DefaultGateway -and $_.NetAdapter -and [string]$_.NetAdapter.Status -eq 'Up' })
    if ($yapilar.Count -gt 0) { $gecit = [string](@($yapilar[0].IPv4DefaultGateway)[0].NextHop) }

    $ipTamam = (TcpDene '1.1.1.1') -or (TcpDene '8.8.8.8')
    $dnsTamam = $false
    foreach ($ad in @('www.msftconnecttest.com', 'www.google.com')) {
        try {
            if (@(Resolve-DnsName -Name $ad -Type A -DnsOnly -QuickTimeout -ErrorAction Stop).Count -gt 0) { $dnsTamam = $true; break }
        } catch {}
    }
    $webTamam = $false
    if ($dnsTamam) { $webTamam = ([string](WebMetin 'http://www.msftconnecttest.com/connecttest.txt')).Trim() -eq 'Microsoft Connect Test' }
    $d.InternetVar = $webTamam -or ($ipTamam -and $dnsTamam)

    if (-not $gecit -and -not $d.InternetVar) {
        $d.Sorunlar.Add('Modemin adresi (ağ geçidi) alınamadı: bilgisayar modemden otomatik IP adresi alamamış olabilir.')
    }
    if (-not $ipTamam -and -not $dnsTamam) {
        $modemYanit = $false
        if ($gecit) { $modemYanit = Test-Connection -ComputerName $gecit -Count 2 -Quiet -ErrorAction SilentlyContinue }
        if ($gecit -and $modemYanit) {
            $d.Sorunlar.Add(('Modeme ({0}) ulaşılıyor ama internete çıkılamıyor: sorun modemde ya da internet sağlayıcısında olabilir.' -f $gecit))
        } elseif ($gecit) {
            $d.Sorunlar.Add(('Modeme ({0}) ulaşılamıyor: kabloyu, Wi-Fi bağlantısını ve modemin açık olduğunu kontrol et.' -f $gecit))
        }
    } elseif ($ipTamam -and -not $dnsTamam) {
        $d.Sorunlar.Add('İnternet var ama alan adları çözülemiyor (DNS çalışmıyor); internet sitelerine adıyla girilemez.')
    } elseif ($dnsTamam -and -not $webTamam) {
        $neden = 'güvenlik yazılımı, VPN ya da giriş sayfası isteyen bir ağ (otel, okul) olabilir'
        if ($proxyAcik) { $neden = 'açık olan proxy ayarı en olası neden' }
        $d.Sorunlar.Add(('Alan adları çözülüyor ama Windows''un bağlantı testi geçmedi: {0}.' -f $neden))
    }
    return $d
}

function AgDenetimAdimi {
    $d = AgDenetimi
    foreach ($b in $d.Bilgiler) { Bilgi $b }
    if ($d.Sorunlar.Count -eq 0) {
        Tamam 'İnternet bağlantısı sorunsuz (modem, DNS ve web erişimi denetlendi).'
    } else {
        foreach ($s in $d.Sorunlar) { Uyari $s }
        Oner ('İnternet sorunu için önce modemi 30 saniye kapatıp aç; düzelmezse Bakım penceresinde Sorun giderme > Ağ ayarlarını sıfırlama işini çalıştır.' -f $MenuAg)
    }
    $BKM.InternetYok = -not $d.InternetVar
}

function WindowsUpdateDenetimi {
    param([switch]$SunucuYok)
    $sonuc = [pscustomobject]@{ Okundu = $false; GecmisHatasi = ''; Basarisizlar = @(); AramaHatasi = ''; Bekleyen = -1 }
    $is = $null
    try {
        $is = Start-Job -ArgumentList ([bool]$SunucuYok) -ScriptBlock {
            param([bool]$SunucuYok)
            $s = @{ GecmisHatasi = ''; Basarisizlar = @(); AramaHatasi = ''; Bekleyen = -1 }
            try {
                $oturum = New-Object -ComObject Microsoft.Update.Session
                $arayici = $oturum.CreateUpdateSearcher()
            } catch {
                $s.GecmisHatasi = [string]$_.Exception.Message
                return [pscustomobject]$s
            }
            try {
                $toplam = [int]$arayici.GetTotalHistoryCount()
                $sinir = (Get-Date).ToUniversalTime().AddDays(-30)
                $gruplar = @{}
                if ($toplam -gt 0) {
                    foreach ($k in @($arayici.QueryHistory(0, [math]::Min($toplam, 300)))) {
                        if ([int]$k.Operation -ne 1) { continue }
                        $tarih = [datetime]$k.Date
                        if ($tarih -lt $sinir) { continue }
                        $kimlik = ''
                        try { $kimlik = [string]$k.UpdateIdentity.UpdateID } catch {}
                        if (-not $kimlik) { $kimlik = [string]$k.Title }
                        if (-not $gruplar.ContainsKey($kimlik)) {
                            $gruplar[$kimlik] = @{ Baslik = [string]$k.Title; Hata = 0; Kod = 0; SonHata = [datetime]::MinValue; SonBasari = [datetime]::MinValue }
                        }
                        $g = $gruplar[$kimlik]
                        $sonucKodu = [int]$k.ResultCode
                        if ($sonucKodu -eq 2 -or $sonucKodu -eq 3) {
                            if ($tarih -gt $g.SonBasari) { $g.SonBasari = $tarih }
                        } elseif ($sonucKodu -eq 4 -or $sonucKodu -eq 5) {
                            $g.Hata = $g.Hata + 1
                            if ($tarih -gt $g.SonHata) { $g.SonHata = $tarih; $g.Kod = [int]$k.HResult }
                        }
                    }
                }
                $liste = @()
                foreach ($g in $gruplar.Values) {
                    if ($g.Hata -gt 0 -and $g.SonHata -gt $g.SonBasari) {
                        $liste += [pscustomobject]@{ Baslik = $g.Baslik; Sayi = $g.Hata; Kod = ('0x{0:X8}' -f $g.Kod); Son = $g.SonHata.ToLocalTime() }
                    }
                }
                $s.Basarisizlar = $liste
            } catch {
                $s.GecmisHatasi = [string]$_.Exception.Message
            }
            if (-not $SunucuYok) {
                try {
                    $arama = $arayici.Search("IsInstalled=0 and IsHidden=0 and Type='Software'")
                    $onemli = 0
                    foreach ($u in $arama.Updates) { if ($u.AutoSelectOnWebSites) { $onemli++ } }
                    $s.Bekleyen = $onemli
                } catch {
                    $kod = 0
                    try { $kod = [int]$_.Exception.InnerException.HResult } catch {}
                    if (-not $kod) { try { $kod = [int]$_.Exception.HResult } catch {} }
                    $s.AramaHatasi = '0x{0:X8}' -f $kod
                }
            }
            [pscustomobject]$s
        }
        if (-not (Wait-Job -Job $is -Timeout 180)) { return $sonuc }
        $gelen = Receive-Job -Job $is -ErrorAction SilentlyContinue | Select-Object -Last 1
        if ($gelen) {
            $sonuc.Okundu = $true
            $sonuc.GecmisHatasi = [string]$gelen.GecmisHatasi
            $sonuc.Basarisizlar = @($gelen.Basarisizlar | Where-Object { $_ })
            $sonuc.AramaHatasi = [string]$gelen.AramaHatasi
            $sonuc.Bekleyen = [int]$gelen.Bekleyen
        }
    } catch {
    } finally {
        if ($is) { Remove-Job -Job $is -Force -ErrorAction SilentlyContinue }
    }
    return $sonuc
}

function WUKodAciklamasi {
    param([string]$Kod)
    switch ($Kod) {
        '0x80070103' { return 'sürücü zaten yüklü ya da daha yenisi var; genelde zararsızdır' }
        '0x80240017' { return 'güncelleme bu bilgisayara uygun değil; genelde zararsızdır' }
        '0x80070070' { return 'C: sürücüsünde yer kalmamış; önce yer aç' }
        '0x80070643' { return 'çoğunlukla kurtarma bölümü (WinRE) ya da .NET kurulumuyla ilgili; Windows Update''i sıfırlamak çözmez' }
        '0x800F0922' { return 'çoğunlukla sistem ya da kurtarma bölümünün küçük olmasıyla veya açık bir VPN bağlantısıyla ilgili; Windows Update''i sıfırlamak çözmez' }
    }
    return ''
}

function WindowsUpdateHatalariniGoster {
    param($Durum)
    $sifirla = [System.Collections.Generic.List[string]]::new()
    if ($Durum.GecmisHatasi) {
        $m = 'Güncelleme geçmişi okunamadı: Windows Update veritabanı bozuk olabilir.'
        Uyari $m
        $sifirla.Add($m)
    }
    foreach ($b in @($Durum.Basarisizlar | Sort-Object -Property Son -Descending | Select-Object -First 6)) {
        $satir = '{0}: {1} kez kurulamadı (hata {2}, son {3})' -f $b.Baslik, $b.Sayi, $b.Kod, ([datetime]$b.Son).ToString('dd.MM.yyyy')
        $aciklama = WUKodAciklamasi ([string]$b.Kod)
        if ($aciklama) {
            Uyari ('{0}. {1}.' -f $satir, $aciklama)
        } elseif ([int]$b.Sayi -ge 2) {
            Uyari $satir
            $sifirla.Add($satir)
        } else {
            Bilgi ('{0}; bir kez oldu, Windows genelde kendisi yeniden dener.' -f $satir)
        }
    }
    if ($Durum.AramaHatasi) {
        $m = 'Windows Update, Microsoft sunucusuna bağlanamadı (hata {0}).' -f $Durum.AramaHatasi
        Uyari $m
        $sifirla.Add($m)
    }
    return $sifirla
}

function WindowsUpdateSifirla {
    $hizmetler = @('wuauserv', 'UsoSvc', 'bits', 'cryptsvc', 'msiserver')
    Bilgi 'Windows Update hizmetleri durduruluyor...'
    Stop-Service -Name $hizmetler -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
    $ek = Get-Date -Format 'yyyyMMdd-HHmmss'
    foreach ($klasor in @((Join-Path $env:SystemRoot 'SoftwareDistribution'), (Join-Path $env:SystemRoot 'System32\catroot2'))) {
        if (-not (Test-Path -LiteralPath $klasor)) { continue }
        $yeniAd = '{0}.eski-{1}' -f (Split-Path -Path $klasor -Leaf), $ek
        $oldu = $false
        for ($deneme = 0; ($deneme -lt 3) -and (-not $oldu); $deneme++) {
            try { Rename-Item -LiteralPath $klasor -NewName $yeniAd -ErrorAction Stop; $oldu = $true }
            catch { Stop-Service -Name $hizmetler -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 3 }
        }
        if ($oldu) { Tamam ('{0} sıfırlandı (eskisi {1} adıyla saklandı).' -f $klasor, $yeniAd) }
        else { Uyari ('{0} sıfırlanamadı (kullanımda olabilir; yeniden başlatıp tekrar dene).' -f $klasor) }
    }
    Start-Service -Name cryptsvc, bits, wuauserv, UsoSvc -ErrorAction SilentlyContinue
    Tamam 'Windows Update hizmetleri yeniden başlatıldı.'
    $BKM.YenidenBaslat = $true
    Oner "Yeniden başlattıktan sonra Ayarlar > Windows Update'ten güncellemeleri denetle. Her şey düzgün çalışınca C:\Windows içindeki adı '.eski-' ile biten klasörleri silebilirsin."
}

function WindowsUpdateAdimi {
    if (Get-Process -Name TiWorker -ErrorAction SilentlyContinue) {
        Bilgi 'Şu anda güncelleme kuruluyor; Windows Update denetimi atlandı.'
        return
    }
    Bilgi 'Windows Update denetleniyor (en çok 3 dakika)...'
    $durum = WindowsUpdateDenetimi -SunucuYok:([bool]$BKM.InternetYok)
    if (-not $durum.Okundu) {
        Bilgi 'Windows Update 3 dakika içinde yanıt vermedi; denetlenemedi, onarım yapılmadı.'
        Oner ('Güncellemeler yüklenmiyorsa Bakım penceresinde Sorun giderme > Windows Update sıfırlama işini çalıştır.' -f $MenuUpdate)
        return
    }
    if ($BKM.InternetYok) { Bilgi 'İnternet olmadığı için Microsoft sunucusuna bağlantı denetlenmedi.' }
    $sorunlar = @(WindowsUpdateHatalariniGoster $durum)
    if ($sorunlar.Count -eq 0) {
        if ($BKM.InternetYok) { Tamam 'Windows Update geçmişinde tekrar eden kurulum hatası yok.' }
        else { Tamam 'Windows Update sorunsuz: tekrar eden kurulum hatası yok, sunucuya bağlanıyor.' }
        if ($durum.Bekleyen -gt 0) {
            Oner ("Windows Update'te {0} önemli güncelleme yüklenmeyi bekliyor: Ayarlar > Windows Update > Güncelleştirmeleri denetle." -f $durum.Bekleyen)
        }
        return
    }
    if (YenidenBaslatmaBekliyor) {
        Bilgi 'Yeniden başlatma bekleyen bir güncelleme olduğu için Windows Update sıfırlanmadı.'
        Oner ('Bilgisayarı yeniden başlattıktan sonra sorun sürerse Bakım penceresinde Sorun giderme > Windows Update sıfırlama işini çalıştır.' -f $MenuUpdate)
        return
    }
    Bilgi 'Sorun bulunduğu için Windows Update bileşenleri sıfırlanıyor (DISM ve SFC onarımı bakımın sonraki adımlarında).'
    WindowsUpdateSifirla
}

function AramaDiziniSifirla {
    $hizmet = Get-Service -Name WSearch -ErrorAction SilentlyContinue
    if (-not $hizmet -or ([string]$hizmet.StartType -eq 'Disabled')) { Uyari 'Windows Arama hizmeti kapalı; dizin sıfırlanmadı.'; return }
    Stop-Service -Name WSearch -Force -ErrorAction SilentlyContinue
    New-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows Search' -Name SetupCompletedSuccessfully -Value 0 -PropertyType DWord -Force | Out-Null
    Start-Service -Name WSearch -ErrorAction SilentlyContinue
    Tamam 'Arama dizini sıfırlandı. Windows dizini arka planda yeniden oluşturacak; birkaç saat aramalar eksik çıkabilir.'
}

function YaziciKuyrugu {
    Stop-Service -Name Spooler -Force -ErrorAction SilentlyContinue
    Get-ChildItem -LiteralPath (Join-Path $env:SystemRoot 'System32\spool\PRINTERS') -File -Force -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    Start-Service -Name Spooler -ErrorAction SilentlyContinue
    Tamam 'Yazıcı kuyruğu temizlendi ve yazdırma hizmeti yeniden başlatıldı.'
}

function GolgelendiriciOnbellegi {
    Bilgi 'Bu işlem, ekran kartı sürücüsü güncellemesinden sonra takılma, bozuk görüntü ya da çökme yaşayan oyunlar için yararlıdır.'
    Bilgi 'Önbellek silinince oyunlar gölgelendiricileri yeniden derler; ilk açılışlarda kısa süreli takılma normaldir.'
    if (-not (Sor 'Bütün oyunları kapattın mı? Gölgelendirici önbellekleri sıfırlansın mı?' $false)) { return }
    $toplam = 0.0
    foreach ($profil in @(KullaniciProfilleri)) {
        foreach ($alt in @('AppData\Local\D3DSCache', 'AppData\Local\NVIDIA\DXCache', 'AppData\Local\NVIDIA\GLCache',
                           'AppData\LocalLow\NVIDIA\PerDriverVersion\DXCache', 'AppData\LocalLow\NVIDIA\PerDriverVersion\GLCache',
                           'AppData\Local\AMD\DxCache', 'AppData\Local\AMD\DxcCache', 'AppData\Local\AMD\GLCache',
                           'AppData\Local\AMD\VkCache', 'AppData\LocalLow\Intel\ShaderCache')) {
            $yol = Join-Path $profil $alt
            if (Test-Path -LiteralPath $yol) { $toplam += (GuvenliTemizle $yol 0).Bayt }
        }
    }
    Tamam ('Gölgelendirici önbellekleri sıfırlandı: {0}' -f (BoyutYaz $toplam))
}

function WingetListesi {
    $sonuc = [pscustomobject]@{ Durum = 'hata'; Paketler = @() }
    $komut = AdarevaWingetBul
    if (-not $komut) { $sonuc.Durum = 'winget-yok'; return $sonuc }
    $is = $null
    $satirlar = @()
    try {
        $is = Start-Job -ArgumentList ([string]$komut.Source) -ScriptBlock {
            param([string]$Yol)
            try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch {}
            & $Yol upgrade --accept-source-agreements --disable-interactivity 2>&1 | ForEach-Object { [string]$_ }
            '__KOD__:' + $LASTEXITCODE
        }
        if (-not (Wait-Job -Job $is -Timeout 120)) { return $sonuc }
        $satirlar = @(Receive-Job -Job $is -ErrorAction SilentlyContinue)
    } catch {
        return $sonuc
    } finally {
        if ($is) { Remove-Job -Job $is -Force -ErrorAction SilentlyContinue }
    }
    $kod = 0
    $tablo = $false
    $sutunlar = @()
    $onceki = ''
    $paketler = [System.Collections.Generic.List[object]]::new()
    foreach ($ham in $satirlar) {
        $s = (([string]$ham) -split "`r")[-1]
        if ($s.StartsWith('__KOD__:')) { [void][int]::TryParse($s.Substring(8), [ref]$kod); continue }
        if (-not $tablo) {
            if ((($s -replace '\s', '') -match '^-{10,}$') -and $onceki.Trim()) {
                $tablo = $true
                $sutunlar = @([regex]::Matches($onceki, '\S+') | ForEach-Object { $_.Index })
            } else {
                $onceki = $s
            }
            continue
        }
        if (-not $s.Trim()) { break }
        if ($s -match '^\d+\s') { break }
        if ($sutunlar.Count -ge 3 -and $s.Length -gt $sutunlar[1]) {
            $kimlikSonu = [math]::Min($sutunlar[2], $s.Length)
            $paketler.Add([pscustomobject]@{
                Ad     = $s.Substring(0, $sutunlar[1]).Trim()
                Kimlik = $s.Substring($sutunlar[1], $kimlikSonu - $sutunlar[1]).Trim()
            })
        }
    }
    if ($tablo) {
        $sonuc.Durum = 'tamam'
        $sonuc.Paketler = $paketler.ToArray()
    } elseif ($kod -eq 0 -or $kod -eq -1978335189) {
        $sonuc.Durum = 'tamam'
    }
    return $sonuc
}
