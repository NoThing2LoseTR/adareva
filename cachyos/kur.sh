#!/usr/bin/env bash
set -Eeuo pipefail

here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
W=org.adareva.video
W_ESKI=luisbocanegra.smart.video.wallpaper.reborn
ESKI_AD="nova"
data="${XDG_DATA_HOME:-$HOME/.local/share}/adareva"
conf="${XDG_CONFIG_HOME:-$HOME/.config}"
mode=full update=false paket="" ozet=""
yenilendi=false yarim_yeni=false karar="/run/user/$(id -u)/adareva-guncelleme-karar"
source "$here/dil.sh"
dil_bul "$conf/adareva/sensors.conf"
surum() { "$1" --version 2>/dev/null | awk '$1 == "adareva-sensors" {print $2}' || true; }
yeni=$(surum "$here/bin/adareva-sensors")
kurulu=$(surum /usr/local/bin/adareva-sensors)
eskisi=$kurulu
[[ $kurulu == 0.9.* && $yeni == 0.0* ]] && eskisi=0
turkce_kalsin=false
if [[ -n $ESKI_AD ]] && bash "$here/devral.sh" --var-mi "$ESKI_AD"; then
    if ! grep -qE '^[[:space:]]*(dil|language)[[:space:]]*=' "$conf/adareva/sensors.conf" 2>/dev/null; then
        turkce_kalsin=true turkce=true
    fi
fi
case "${1:-}" in
    --sadece-duzen) mode=layout ;;
    --video) mode=video ;;
    --fanlar) mode=fans ;;
    --guncelle) update=true paket=${2:-} ozet=${3:-} ;;
    "") ;;
    *) say "Bilinmeyen seçenek: $1 (kullanım: bash kur.sh [--sadece-duzen | --video | --fanlar | --guncelle])" "Unknown option: $1 (usage: bash kur.sh [--sadece-duzen (layout only) | --video | --fanlar (fans) | --guncelle (update)])"; exit 2 ;;
esac
if $update; then
    mkdir -p "$data"
    exec >"$data/guncelleme-gunluk.txt" 2>&1 </dev/null
    rm -f -- "$data/guncelleme.txt"
fi
sonuc() {
    $update || return 0
    printf '%s %s\n' "$1" "$2" >"$data/guncelleme.txt"
    if [[ $1 == tamam ]]; then
        notify-send -a Adareva -i system-software-update "$(d "Adareva güncellendi" "Adareva was updated")" "$(d "Şimdi $2 kurulu." "$2 is installed now.")" 2>/dev/null || true
    else
        notify-send -a Adareva -i dialog-warning "$(d "Adareva güncellenemedi" "Adareva couldn't be updated")" "$2" 2>/dev/null || true
    fi
}

bold=$'\e[1m' dim=$'\e[2m' green=$'\e[32m' yellow=$'\e[33m' red=$'\e[31m' off=$'\e[0m'
step() { printf '\n%s▸ %s%s\n' "$bold" "$(d "$@")" "$off"; }
ok() { printf '  %s✓%s %s\n' "$green" "$off" "$(d "$@")"; }
warn() { printf '  %s!%s %s\n' "$yellow" "$off" "$(d "$@")"; }
devralindi=false
die() {
    local neden
    neden=$(d "$@")
    printf '\n%s✗ %s%s\n' "$red" "$neden" "$off"
    if $yenilendi; then geri_don; fi
    if $update; then rm -f -- "$data/onceki.tar"; fi
    if $yarim_yeni; then rm -f -- "$data/guncelleme-yarim.txt"; fi
    if $devralindi; then systemctl --user start plasma-plasmashell.service 2>/dev/null || true; fi
    sonuc olmadı "$neden"
    exit 1
}
trap 'die "Kurulum yarıda kaldı (satır $LINENO). Yukarıdaki iletiye bakın; düzeni geri almak için: bash /usr/local/share/adareva/kaldir.sh --sadece-duzen" "The setup was broken off (line $LINENO). Look at the message above; to undo the layout: bash /usr/local/share/adareva/kaldir.sh --sadece-duzen"' ERR

[[ $EUID -ne 0 ]] || die "Lütfen sudo ile değil, kendi kullanıcınızla çalıştırın: bash kur.sh" "Please run it as yourself, not with sudo: bash kur.sh"
command -v pacman >/dev/null || die "Bu kurulum CachyOS / Arch içindir (pacman bulunamadı)." "This setup is for CachyOS / Arch (pacman wasn't found)."
plasma=$(plasmashell --version 2>/dev/null | awk '{print $2}') || true
[[ ${plasma%%.*} == 6 ]] || die "KDE Plasma 6 bulunamadı (plasmashell sürümü: ${plasma:-yok})." "KDE Plasma 6 wasn't found (version of plasmashell: ${plasma:-none})."
for f in bin/adareva-sensors kok.sh geri.sh dil.sh paketler.sh kde/adareva-duzen.js kde/adareva-paneller.js kde/adareva-ayarlari.desktop kde/adareva.ayarlar.qml.desktop kde/adareva-bakim.desktop kde/adareva-disk.desktop kde/adareva-kilavuz.desktop kde/adareva.bakim.qml.desktop kde/adareva.yenilikler.qml.desktop kde/adareva.film.qml.desktop plasmoid/org.adareva.island/metadata.json duvar-kagidi/org.adareva.video/metadata.json systemd/adareva-sensors.service systemd/adareva-power.service kaldir.sh; do
    [[ -e $here/$f ]] || die "Paket eksik: $f. Arşivi yeniden açıp klasörün içinden çalıştırın." "The package lacks $f. Unpack the archive again and run this from its folder."
done

plasma_up() {
    grep -q 'boolean true' <<<"$(dbus-send --session --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus \
        org.freedesktop.DBus.NameHasOwner string:org.kde.plasmashell 2>/dev/null)"
}
in_kde=false
if [[ ${XDG_CURRENT_DESKTOP:-} == *KDE* ]] && plasma_up; then
    in_kde=true
fi
if [[ $mode == layout || $mode == video ]] && ! $in_kde; then
    die "Bu iş yalnız KDE masaüstünde açılan bir Konsole penceresinden yapılabilir." "This can only be done from a Konsole window on the KDE desktop."
fi

yes_no() {
    local a
    if [[ ! -t 0 ]]; then
        [[ $1 == e ]]
        return
    fi
    read -r -p "$(d "${@:2}")" a || a=""
    a=${a,,}
    [[ -z $a ]] && a=$1
    [[ $a == e || $a == evet || $a == y || $a == yes ]]
}

printf '%s%s%s %s(Plasma %s)%s\n' "$bold" "$(d "Adareva · CachyOS kurulumu" "Adareva · setup for CachyOS")" "$off" "$dim" "$plasma" "$off"
ilk=false
if [[ $mode == full && ! -e /usr/local/bin/adareva-sensors && ! -f $conf/adareva/sensors.conf ]] && [[ -z $ESKI_AD || ! -x /usr/local/bin/$ESKI_AD-sensors ]]; then
    ilk=true
    echo
    say "Kurulunca:" "What it does:"
    say "  • Ekranın üstüne ada, altına Adareva'nın görev çubuğu gelir. Bugünkü panelleriniz saklanır; kaldırınca geri gelir." \
        "  • The island comes to the top of the screen, Adareva's taskbar to the bottom. Your panels of today are kept and come back when you uninstall it."
    say "  • Yalnız eksik olan paketler pacman ile kurulur (video oynatma, ekran görüntüsü, disk sağlığı gibi); kurulu olanlara dokunulmaz." \
        "  • Only packages that are missing are installed with pacman (for playing videos, screenshots, the disks' health and so on); installed ones aren't touched."
    say "  • Plasma bir kez yeniden başlar; açık programlarınız etkilenmez." "  • Plasma restarts once; your open programs aren't touched."
    say "  • Dil, parçalar ve görünüş kurulunca açılan pencereden seçilir; telefon paneli o zamana kadar kapalıdır." "  • The language, the parts and the look are chosen in a window that opens then; the phone panel is off until you switch it on."
    echo
fi
if [[ $mode == full || $mode == fans ]] && ! $update; then
    if [[ $mode == full ]]; then
        say "Yönetici işlemleri (paketler, sensör hizmeti, güvenlik duvarı) için sudo şifreniz sorulacak. Vazgeçmek için Ctrl+C." "Your sudo password is asked for, for what needs the administrator (packages, the sensor service, the firewall). Ctrl+C calls it off."
    fi
    sudo -v || die "sudo izni alınamadı." "sudo wasn't allowed."
fi

json_str() {
    local s=$1
    s=${s//\\/\\\\}
    s=${s//\"/\\\"}
    printf '"%s"' "$s"
}
clean_path() {
    local p=$1
    if [[ $p == file://* ]]; then
        p=${p#file://}
        p=$(printf '%b' "${p//%/\\x}")
    fi
    printf '%s' "$p"
}
to_url() {
    local p=$1
    p=${p//%/%25}
    p=${p//#/%23}
    p=${p//\?/%3F}
    printf 'file://%s' "$p"
}
port() {
    local f="$conf/adareva/sensors.conf" v=""
    [[ -f $f ]] && v=$(sed -n 's/^[[:space:]]*port[[:space:]]*=[[:space:]]*\([0-9]\{1,5\}\).*/\1/p' "$f" | tail -n1)
    printf '%s' "${v:-8642}"
}
plasma_eval() {
    local out
    out=$(dbus-send --session --print-reply --dest=org.kde.plasmashell /PlasmaShell \
        org.kde.PlasmaShell.evaluateScript "string:$1" 2>&1) || { printf '%s\n' "$out" >&2; return 1; }
    printf '%s\n' "$out" | sed -n '/^ *string "/,$p' | sed '1s/^ *string "//; $s/"$//'
}
plasma_ac() {
    if systemctl --user is-active --quiet plasma-plasmashell.service || { $devralindi && systemctl --user cat plasma-plasmashell.service >/dev/null 2>&1; } || systemctl --user is-failed --quiet plasma-plasmashell.service; then
        systemctl --user reset-failed plasma-plasmashell.service 2>/dev/null || true
        systemctl --user restart plasma-plasmashell.service || return 1
    else
        kquitapp6 plasmashell >/dev/null 2>&1 || true
        (setsid kstart plasmashell >/dev/null 2>&1 &)
    fi
    for _ in $(seq 1 60); do
        sleep 0.5
        if plasma_up; then return 0; fi
    done
    return 1
}
restart_plasma() {
    plasma_ac || die "Plasma yeniden açılmadı. Oturumu kapatıp açın, sonra: bash \"$here/kur.sh\" --sadece-duzen" "Plasma didn't start again. Sign out and in, then: bash \"$here/kur.sh\" --sadece-duzen"
    sleep 3
}
adareva_bin=/usr/local/bin/adareva-sensors
[[ -x $adareva_bin ]] || adareva_bin="$here/bin/adareva-sensors"

share="${XDG_DATA_HOME:-$HOME/.local/share}"
benim=("$share/plasma/plasmoids/org.adareva.island" "$share/plasma/wallpapers/$W" "$conf/systemd/user/adareva-sensors.service"
    "$share/applications/"adareva{-ayarlari,-bakim,-disk,-kilavuz,.ayarlar.qml,.bakim.qml,.yenilikler.qml,.film.qml}.desktop "$share/icons/hicolor/"{scalable,16x16,22x22,24x24}/apps/adareva.svg)
benimkini_sakla() {
    local f var=()
    for f in "${benim[@]}"; do
        if [[ -e $f ]]; then var+=("$f"); fi
    done
    rm -f -- "$data/onceki.tar"
    if ((${#var[@]})); then tar -cPf "$data/onceki.tar" -- "${var[@]}"; fi
}
durum() { timeout 20 "$here/bin/adareva-sensors" --durum 2>/dev/null || true; }
geri_don() {
    trap - ERR
    set +e
    yenilendi=false
    local geldi=false
    step "Önceki sürüm geri geliyor ($kurulu)" "The version from before comes back ($kurulu)"
    printf 'geri\n' >"$karar"
    for _ in $(seq 1 80); do
        if [[ $(surum /usr/local/bin/adareva-sensors) == "$kurulu" ]]; then geldi=true; break; fi
        sleep 0.5
    done
    if [[ -s $data/onceki.tar ]]; then
        rm -rf -- "${benim[@]:?}"
        tar -xPf "$data/onceki.tar"
    fi
    systemctl --user daemon-reload
    systemctl --user reset-failed adareva-sensors.service 2>/dev/null
    systemctl --user restart adareva-sensors.service
    if $in_kde; then plasma_ac; fi
    printf '%s\n' "$paketteki" >"$data/guncelleme-olmadi.txt"
    rm -f -- "$data/onceki.tar" "$data/guncelleme-yarim.txt" "$karar"
    if $geldi; then
        neden=$(d "Adareva $paketteki bu bilgisayarda çalışmadı; $kurulu geri geldi." "Adareva $paketteki didn't work on this PC; $kurulu is back.")
    else
        neden=$(d "Adareva $paketteki bu bilgisayarda çalışmadı ve önceki sürüm kendiliğinden geri konamadı. Önceki paketi yeniden kurun." "Adareva $paketteki didn't work on this PC, and the version from before couldn't be put back by itself. Install its package again.")
    fi
    printf '  %s\n' "$neden"
    sonuc olmadı "$neden"
    exit 1
}

if [[ $mode == full && -n $yeni ]]; then
    if [[ -z $kurulu ]]; then
        say "Kurulacak sürüm: $yeni" "Version to install: $yeni"
    elif [[ $kurulu == "$yeni" ]]; then
        say "Sürüm $yeni zaten kurulu; yeniden kuruluyor. Yenisini indirdiyseniz onun klasöründen çalıştırın." "Version $yeni is installed already; it is installed again. If you have downloaded a newer one, run this from its folder."
    elif [[ $(printf '%s\n%s\n' "$eskisi" "$yeni" | sort -V | tail -n1) == "$eskisi" ]]; then
        warn "Bu paket eski: $yeni. Bilgisayarda daha yenisi var: $kurulu." "This package is old: $yeni. The PC has a newer one: $kurulu."
        $update && die "Bilgisayarda daha yeni bir sürüm var: $kurulu." "The PC has a newer version: $kurulu."
        yes_no h "  Yine de eski sürüm kurulsun mu? [e/H] " "  Install the old version all the same? [y/N] " || { say "Kurulmadı. Yeni paketin klasöründen çalıştırın." "Not installed. Run this from the new package's folder."; exit 0; }
    else
        say "Güncelleniyor: $kurulu → $yeni" "Updating: $kurulu → $yeni"
    fi
fi

paketteki=$(sed -n 's/.*"Version": *"\([0-9.]*\)".*/\1/p' "$here/plasmoid/org.adareva.island/metadata.json" | head -n1)
onceki_ada=0
if $update; then
    if [[ -z $yeni ]] || { ! timeout 90 "$here/bin/adareva-sensors" --check >/dev/null 2>&1 && timeout 90 /usr/local/bin/adareva-sensors --check >/dev/null 2>&1; }; then
        printf '%s\n' "$paketteki" >"$data/guncelleme-olmadi.txt"
        die "Adareva $paketteki bu bilgisayarda çalışmıyor; hiçbir şey değişmedi." "Adareva $paketteki doesn't run on this PC; nothing was changed."
    fi
    read -r _ onceki_ada _ < <(durum) || true
fi

kok=(--dil "$(d tr en)" --grup "$(id -g)" --paketler)
if [[ $mode == full ]] && ! $update; then
    step "Gerekli paketler" "Packages it needs"
    source "$here/paketler.sh"
    if grep -qsE '^usb[[:space:]]*=[[:space:]]*(evet|yes|1)' "$conf/adareva/sensors.conf"; then
        PAKETLER+=("${TELEFON_PAKETLERI[@]}")
    fi
    onarildi=false kod=0
    bozuk=$(ADAREVA_DIL=$(d tr en) "$here/bin/adareva-sensors" --depolar 2>/dev/null) || kod=$?
    if ((kod == 3)); then
        warn "Bu bilgisayarda bozulmuş sistem ayarları var: $bozuk." "Some of this PC's system settings are broken: $bozuk."
        say "  Eski hâline getiriliyor; şimdiki de saklanır." "  They are put back as they were; the current ones are kept too."
        if sudo env ADAREVA_DIL="$(d tr en)" "$here/bin/adareva-sensors" --depolar onar; then
            onarildi=true
        fi
    elif ((kod == 4)); then
        say "  CachyOS'un paket depoları pacman ayarında yok; elle çıkarılmış gibi göründüğü için dokunulmadı. Siz çıkarmadıysanız: Adareva Bakım → \"Paket depolarını onar\"." "  CachyOS' package repositories aren't in pacman's settings; they look taken out by hand, so nothing was touched. If that wasn't you: Adareva Maintenance → \"Repair the package repositories\"."
    fi
    mapfile -t eksik < <(eksik_paketler "${PAKETLER[@]}")
    if ((${#eksik[@]})); then
        say "  Eksik olanlar: ${eksik[*]}" "  Missing: ${eksik[*]}"
        depo=$(sunucusuz_depo)
        if [[ -n $depo ]]; then
            warn "Bu bilgisayarda paket sunucularının listesi boş ($depo): hiçbir program indirilemez, sistem de güncellenemez." \
                "The list of package servers is empty on this PC ($depo): no program can be downloaded, nor the system updated."
            if command -v cachyos-rate-mirrors >/dev/null; then
                say "  En hızlı sunucular bulunup liste yenileniyor (birkaç dakika sürer)…" "  The fastest servers are looked for and the list is renewed (it takes a few minutes)…"
                sudo cachyos-rate-mirrors || true
                depo=$(sunucusuz_depo)
            fi
        fi
        if $onarildi; then
            say "  Depolar yeni geri geldi: bunlarla birlikte sistem de güncellenecek." "  The repositories have just come back: the system is updated together with these."
            sudo pacman -Syu --needed --noconfirm "${eksik[@]}" || true
        elif [[ -z $depo ]]; then
            sudo pacman -S --needed --noconfirm "${eksik[@]}" || true
        fi
        mapfile -t eksik < <(eksik_paketler "${eksik[@]}")
        if ((${#eksik[@]})); then
            warn "Kurulamadı: ${eksik[*]}. Kurulum sürüyor; o zamana kadar yalnız şunlar çalışmaz: $(paketsiz_kalan "${eksik[@]}")." \
                "Couldn't be installed: ${eksik[*]}. The setup goes on; until then only these don't work: $(paketsiz_kalan "${eksik[@]}")."
            say "    Sonradan kurmak için: sudo pacman -Syu ${eksik[*]}" "    To install them later: sudo pacman -Syu ${eksik[*]}"
        else
            ok "Paketler hazır" "The packages are ready"
        fi
    else
        ok "Gereken programların hepsi zaten kurulu; hiçbirine dokunulmadı" "Everything it needs is installed already; nothing was touched"
        if $onarildi; then
            ok "Sistem yine güncellenebilir: adada Bakım > Güncelleme" "The system can be updated again: Maintenance > Update on the island"
        fi
    fi
    kok=(--dil "$(d tr en)" --grup "$(id -g)")
fi

if [[ $mode == full && -n $ESKI_AD ]] && bash "$here/devral.sh" --var-mi "$ESKI_AD"; then
    step "${ESKI_AD^} kurulu; yerine Adareva geçiyor" "${ESKI_AD^} is installed; Adareva takes its place"
    devralindi=true
    ADAREVA_DIL=$(d tr en) bash "$here/devral.sh" "$ESKI_AD"
fi

bizdeydi=false
if [[ -n $kurulu || -f $data/duvar-kagidi-eklentisi ]] || $devralindi; then bizdeydi=true; fi

if [[ $mode != fans ]]; then
    step "KDE düzeninin yedeği" "Backup of the KDE layout"
    mkdir -p "$data/yedek"
    stamp=$(date +%Y%m%d-%H%M%S)
    save_backup() {
        local dir=$1 f
        mkdir -p "$dir"
        for f in plasma-org.kde.plasma.desktop-appletsrc plasmashellrc kscreenlockerrc; do
            if [[ -f $conf/$f ]]; then
                cp -p -- "$conf/$f" "$dir/$f"
            else
                : >"$dir/$f.yoktu"
            fi
        done
    }
    if [[ ! -d $data/yedek/ilk ]]; then
        save_backup "$data/yedek/ilk"
        ok "Adareva'dan önceki düzen saklandı: $data/yedek/ilk" "The layout from before Adareva was kept: $data/yedek/ilk"
    fi
    save_backup "$data/yedek/$stamp"
    ok "Şu anki düzen de saklandı: $data/yedek/$stamp" "The current layout was kept too: $data/yedek/$stamp"
    mapfile -t old_backups < <(find "$data/yedek" -mindepth 1 -maxdepth 1 -type d -name '20*' | sort | head -n -10)
    if ((${#old_backups[@]})); then
        rm -rf -- "${old_backups[@]}"
    fi
fi

if [[ $mode == full ]]; then
    step "Adareva'nın servisi (adareva-sensors)" "Adareva's service (adareva-sensors)"
    if $devralindi; then
        kok+=(--eski "$ESKI_AD")
    fi
    if $update; then
        benimkini_sakla
        rm -f -- "$karar"
        if [[ ! -s $data/guncelleme-yarim.txt ]]; then
            printf '%s\n' "$kurulu" >"$data/guncelleme-yarim.txt"
            yarim_yeni=true
        fi
        kok+=(--karar "$karar")
        SYSTEMD_BUS_TIMEOUT=600 systemd-run --quiet --wait --pipe --collect --unit=adareva-guncelleme --description="$(d "Adareva: güncelleme" "Adareva: update")" /usr/local/bin/adareva-sensors --guncelle-kok "$paket" "$ozet" "${kok[@]}" ||
            die "Yönetici şifresi verilmedi ya da kurulum tamamlanamadı." "The administrator password wasn't given, or the installation couldn't be completed."
        yenilendi=true
    else
        sudo bash "$here/kok.sh" "${kok[@]}"
    fi
    adareva_bin=/usr/local/bin/adareva-sensors
    install -Dm644 "$here/systemd/adareva-sensors.service" "$conf/systemd/user/adareva-sensors.service"
    systemctl --user daemon-reload
    systemctl --user enable adareva-sensors.service >/dev/null 2>&1
    if $ilk || $turkce_kalsin; then
        [[ -f $conf/adareva/sensors.conf ]] || ADAREVA_DIL="$(d tr en)" "$adareva_bin" --check >/dev/null 2>&1 || true
    fi
    if $ilk && [[ -f $conf/adareva/sensors.conf ]]; then
        sed -i -E "s/^(wifi|usb)[[:space:]]*=.*/\\1 = $(d hayır no)/" "$conf/adareva/sensors.conf"
    fi
    if $turkce_kalsin && [[ -f $conf/adareva/sensors.conf ]]; then
        printf '\ndil = tr\n' >>"$conf/adareva/sensors.conf"
    fi
    systemctl --user restart adareva-sensors.service
    sleep 2
    if [[ -f $here/ek-ayar.conf ]] && ! grep -qE '^[[:space:]]*(ad|name)[[:space:]]*=' "$conf/adareva/sensors.conf" 2>/dev/null; then
        mkdir -p "$conf/adareva"
        printf '\n' | cat - "$here/ek-ayar.conf" >>"$conf/adareva/sensors.conf"
        systemctl --user restart adareva-sensors.service
        sleep 1
        ok "Fan ve disk adlarınız eklendi" "Your names for fans and disks were added"
    fi
    if $update; then
        cevap=""
        for _ in $(seq 1 40); do
            read -r cevap _ < <(durum) || true
            if [[ $cevap == "$yeni" ]]; then break; fi
            sleep 0.5
        done
        [[ $cevap == "$yeni" ]] || die "Yeni sürümün servisi cevap vermiyor." "The new version's service doesn't answer."
    fi
    if systemctl --user is-active --quiet adareva-sensors.service; then
        ok "Servis çalışıyor, oturum açılınca kendiliğinden başlar" "The service runs, and starts by itself when you sign in"
    else
        warn "Servis başlamadı: journalctl --user -u adareva-sensors" "The service didn't start: journalctl --user -u adareva-sensors"
    fi
    apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    install -Dm644 "$here/kde/adareva-ayarlari.desktop" "$apps/adareva-ayarlari.desktop"
    install -Dm644 "$here/kde/adareva-bakim.desktop" "$apps/adareva-bakim.desktop"
    install -Dm644 "$here/kde/adareva-disk.desktop" "$apps/adareva-disk.desktop"
    install -Dm644 "$here/kde/adareva-kilavuz.desktop" "$apps/adareva-kilavuz.desktop"
    if [[ -f $here/kde/adareva.svg ]]; then
        icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"
        install -Dm644 "$here/kde/adareva.svg" "$icons/scalable/apps/adareva.svg"
        for px in 16 22 24; do install -Dm644 "$here/kde/adareva-kucuk.svg" "$icons/${px}x$px/apps/adareva.svg"; done
    fi
    install -Dm644 "$here/kde/adareva.ayarlar.qml.desktop" "$apps/adareva.ayarlar.qml.desktop"
    install -Dm644 "$here/kde/adareva.bakim.qml.desktop" "$apps/adareva.bakim.qml.desktop"
    install -Dm644 "$here/kde/adareva.yenilikler.qml.desktop" "$apps/adareva.yenilikler.qml.desktop"
    install -Dm644 "$here/kde/adareva.film.qml.desktop" "$apps/adareva.film.qml.desktop"
    ok "Uygulama menüsüne \"Adareva Ayarları\" ve \"Adareva Bakım\" eklendi" "\"Adareva Settings\" and \"Adareva Maintenance\" are in the app menu now"

    if ! $update; then
        step "Dosya dönüştürücü (Filee)" "File converter (Filee)"
        say "  Adaya sürüklenen dosyaları 200'e yakın biçime çevirir. Yalnız ilk seferde indirilir (143 MB, diskte 310 MB)." "  It turns files dropped on the island into close to 200 formats. It is downloaded only the first time (143 MB, 310 MB on the disk)."
        if converter=$("$adareva_bin" --donusturucu); then
            ok "Dönüştürücü hazır ve denendi (${converter:-Filee})" "The converter is ready and was tried (${converter:-Filee})"
        else
            warn "Dönüştürücü şimdi hazırlanamadı; ilk dönüştürmede yeniden denenir. Bildik biçimler onsuz da çalışır." "The converter couldn't be made ready now; the first conversion tries again. The usual formats work without it."
        fi

        step "Güvenlik duvarı (telefon Wi-Fi ile açabilsin)" "Firewall (so that a phone can open the panel over Wi-Fi)"
        p=$(port)
        wifi=$(sed -n 's/^[[:space:]]*wifi[[:space:]]*=[[:space:]]*//p' "$conf/adareva/sensors.conf" 2>/dev/null | tail -n1) || true
        dev=$(ip -4 route show default 2>/dev/null | awk '{for (i = 1; i < NF; i++) if ($i == "dev") {print $(i + 1); exit}}') || true
        net=""
        [[ -n $dev ]] && net=$(ip -4 -o route show dev "$dev" scope link 2>/dev/null | awk '$1 ~ /\// {print $1; exit}') || true
        if [[ ${wifi,,} =~ ^(hay|no|false|0|kapal) ]]; then
            ok "Panel Wi-Fi'ye kapalı; güvenlik duvarına dokunulmadı" "The panel isn't open to Wi-Fi; the firewall wasn't touched"
        elif [[ -z $net ]]; then
            warn "Ev ağı bulunamadı; güvenlik duvarına dokunulmadı (USB ile panel yine çalışır)." "The home network wasn't found; the firewall wasn't touched (by USB the panel works all the same)."
        elif command -v ufw >/dev/null && grep -q 'Status: active' <<<"$(sudo env LC_ALL=C ufw status 2>/dev/null)"; then
            sudo ufw allow from "$net" to any port "$p" proto tcp comment 'Adareva telefon paneli' >/dev/null
            printf 'ufw %s %s\n' "$net" "$p" >"$data/guvenlik-duvari"
            ok "ufw: $net ağından $p portuna izin verildi (yalnız panel; yeni cihaz kod girer)" "ufw: port $p is open to $net (the panel only; a new device gives a code)"
        elif systemctl is-active --quiet firewalld 2>/dev/null; then
            sudo firewall-cmd --permanent --add-rich-rule="rule family=\"ipv4\" source address=\"$net\" port port=\"$p\" protocol=\"tcp\" accept" >/dev/null
            sudo firewall-cmd --reload >/dev/null
            printf 'firewalld %s %s\n' "$net" "$p" >"$data/guvenlik-duvari"
            ok "firewalld: $net ağından $p portuna izin verildi (yalnız panel; yeni cihaz kod girer)" "firewalld: port $p is open to $net (the panel only; a new device gives a code)"
        else
            ok "Etkin güvenlik duvarı yok; bir şey yapmaya gerek yok" "No firewall is on; there is nothing to do"
        fi
    fi

    step "Adareva ve video duvar kağıdı eklentisi" "Adareva and the video wallpaper plugin"
    if [[ -d ${XDG_DATA_HOME:-$HOME/.local/share}/plasma/plasmoids/org.adareva.island ]]; then
        kpackagetool6 -t Plasma/Applet -u "$here/plasmoid/org.adareva.island" >/dev/null
        ok "Adareva güncellendi" "Adareva was updated"
    else
        kpackagetool6 -t Plasma/Applet -i "$here/plasmoid/org.adareva.island" >/dev/null
        ok "Adareva kuruldu" "Adareva was installed"
    fi
    if [[ -d ${XDG_DATA_HOME:-$HOME/.local/share}/plasma/wallpapers/$W ]]; then
        kpackagetool6 -t Plasma/Wallpaper -u "$here/duvar-kagidi/$W" >/dev/null
    else
        kpackagetool6 -t Plasma/Wallpaper -i "$here/duvar-kagidi/$W" >/dev/null
    fi
    ok "Adareva Video kuruldu (masaüstünde ve kilit ekranında her ekrana kendi videosu)" "Adareva Video was installed (each screen its own video, on the desktop and the lock screen)"
fi

layout=false
if $in_kde && [[ $mode == full || $mode == layout ]]; then
    step "Plasma yeniden başlatılıyor (yeni Adareva yüklensin)" "Restarting Plasma (to load the new Adareva)"
    once=$(date +%s%3N)
    restart_plasma
    ok "Plasma açıldı" "Plasma is up"
    if $update; then
        acildi=false
        for _ in $(seq 1 60); do
            gunluk=$(journalctl --user -u plasma-plasmashell.service --since "@$((once / 1000))" --no-pager -o cat 2>/dev/null || true)
            if grep -qE "[Ee]rror (when )?loading .*(org\.adareva\.island|$W)" <<<"$gunluk"; then acildi=false; break; fi
            if $acildi || ((onceki_ada == 0)); then acildi=true; break; fi
            read -r _ _ acilali < <(durum) || acilali=""
            if [[ $acilali =~ ^[0-9]+$ ]] && ((acilali < $(date +%s%3N) - once)); then acildi=true; fi
            sleep 1
        done
        $acildi || die "Yeni sürümün adası ya da duvar kağıdı eklentisi açılmıyor." "The new version's island or its wallpaper plugin doesn't come up."
        ok "Ada açıldı" "The island is up"
    fi
    islands=$(plasma_eval 'var n = 0; var ps = panels(); for (var i = 0; i < ps.length; i++) { n += ps[i].widgets("org.adareva.island").length; } print(n);' 2>/dev/null || echo 0)
    moved=""
    if $bizdeydi; then
        moved=$(plasma_eval "var ds = desktops(), n = 0; for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (d.wallpaperPlugin != '$W_ESKI') continue; d.currentConfigGroup = ['Wallpaper', '$W_ESKI', 'General']; var f = ''; try { f = JSON.parse(String(d.readConfig('VideoUrls', '[]')))[0].filename; } catch (e) {} if (!f) continue; d.wallpaperPlugin = '$W'; d.currentConfigGroup = ['Wallpaper', '$W', 'General']; d.writeConfig('Video', f); if (d.screen >= 0) n++; } print(n);" 2>/dev/null || echo "")
    fi
    [[ ${moved:-0} =~ ^[1-9] ]] && ok "$moved ekranın videosu artık Adareva Video ile oynuyor" "Adareva Video plays the video of $moved screen(s) now"
    if [[ -n $moved && -f $data/duvar-kagidi-eklentisi ]]; then
        kpackagetool6 -t Plasma/Wallpaper -r "$W_ESKI" >/dev/null 2>&1 || true
        rm -f -- "$data/duvar-kagidi-eklentisi"
    fi
    if [[ $mode == layout ]]; then
        layout=true
    elif $update; then
        ok "Paneller ve adanın ayarları olduğu gibi kalır" "The panels and the island's settings stay as they are"
    elif [[ ${islands//[!0-9]/} =~ ^[1-9] ]]; then
        ok "Adareva düzeni zaten kurulu; paneller ve adanın ayarları olduğu gibi kalır (baştan kurmak için: bash kur.sh --sadece-duzen)" "Adareva's layout is there already; the panels and the island's settings stay as they are (to lay them out anew: bash kur.sh --sadece-duzen)"
    else
        layout=true
    fi
elif [[ $mode == full ]]; then
    warn "KDE masaüstünde değilsiniz; düzen ve videolar uygulanmadı. Masaüstünde Konsole açıp şunu çalıştırın:" "You aren't on the KDE desktop; the layout and the videos weren't applied. Open Konsole on the desktop and run:"
    warn "  bash \"$here/kur.sh\" --sadece-duzen"
fi

declare -A source_at=()
walls="" main_wall=""
if $in_kde && ! $update && [[ $mode == full || $mode == video || $mode == layout ]]; then
    step "Video duvar kağıtları" "Video wallpapers"
    mapfile -t screen_lines < <("$adareva_bin" --ekranlar 2>/dev/null || true)
    current=$(plasma_eval "var ds = desktops(); var out = []; for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (d.screen < 0 || d.wallpaperPlugin != '$W') continue; d.currentConfigGroup = ['Wallpaper', '$W', 'General']; var f = String(d.readConfig('Video', '')); var g = screenGeometry(d.screen); if (f) out.push(g.x + ' ' + g.y + ' ' + f); } print(out.join('\\n'));" 2>/dev/null || true)
    declare -A size_at=()
    for line in "${screen_lines[@]}"; do
        read -r _ sx sy sw sh _ <<<"$line"
        size_at["$sx $sy"]="${sw}x$sh"
    done
    while read -r x y url <&3; do
        [[ -n ${url:-} && -n ${size_at["$x $y"]:-} ]] || continue
        f=$(clean_path "$url")
        if [[ $f == "$data/videolar/"* ]]; then
            have=$(sed -n 's/.*-\([0-9]\{2,5\}x[0-9]\{2,5\}\)\.[A-Za-z0-9]*$/\1/p' <<<"$f")
            if [[ -n $have && ${size_at["$x $y"]} != "$have" && -f $f ]]; then
                source_at["$x $y"]=$f
            fi
            continue
        fi
        if [[ ! -f $f ]]; then
            warn "Bir ekranın videosu şu an bulunamıyor: $f" "The video of a screen can't be found now: $f"
            say "    Diski bağlı değilse Dolphin'de bir kez açın, sonra: bash kur.sh --video. Ya da Adareva Ayarları → Duvar kağıdı'ndan başka video seçin." \
                "    If its disk isn't mounted, open it once in Dolphin, then: bash kur.sh --video. Or choose another video in Adareva Settings → Wallpaper."
            continue
        fi
        fs=$(findmnt -n -o FSTYPE --target "$f" 2>/dev/null || true)
        case "$fs:$f" in
            ntfs*:* | fuseblk:* | vfat:* | exfat:* | *:/run/media/* | *:/media/* | *:/mnt/*) source_at["$x $y"]=$f ;;
        esac
    done 3<<<"$current"
    for line in "${screen_lines[@]}"; do
        read -r role x y w h name <<<"$line"
        src=${source_at["$x $y"]:-}
        [[ -n $src ]] || continue
        label=$(d "Ana ekran" "Main screen")
        [[ $role == ana ]] || label=$(d "Yan ekran" "Side screen")
        say "  $label ($name, ${w}x$h): ${src##*/} hazırlanıyor…" "  $label ($name, ${w}x$h): preparing ${src##*/}…"
        if ready=$("$adareva_bin" --video-hazirla "$src" "$w" "$h"); then
            ok "$label: ${ready##*/}"
        else
            warn "$label için video hazırlanamadı; asıl dosya kullanılacak." "$label: the video couldn't be prepared; the original file is used."
            ready=$src
        fi
        url=$(to_url "$ready")
        walls+="${walls:+, }{\"x\": $x, \"y\": $y, \"url\": $(json_str "$url")}"
        if [[ $role == ana ]]; then
            main_wall=$url
        fi
    done
    if [[ -z $walls && -z $main_wall ]]; then
        ok "Duvar kağıtları olduğu gibi kalıyor (değiştirmek için: Adareva Ayarları → Duvar kağıdı)" "The wallpapers stay as they are (to change them: Adareva Settings → Wallpaper)"
    fi
fi

if $in_kde && { $layout || [[ -n $walls || -n $main_wall ]]; }; then
    if $layout; then
        step "KDE düzeni: her ekranın üstünde Adareva, altında görev çubuğu" "KDE layout: Adareva at the top of each screen, a taskbar at the bottom"
    else
        step "Duvar kağıtları konuyor" "Setting the wallpapers"
    fi
    screen=-1
    [[ ${ADAREVA_ANA_EKRAN:-} =~ ^[0-9]$ ]] && screen=$ADAREVA_ANA_EKRAN
    js="var ADAREVA = {en: $(d false true), layout: $layout, mainScreen: $screen, walls: [$walls], mainWall: $(json_str "$main_wall")};
$(cat "$here/kde/adareva-duzen.js")"
    if out=$(plasma_eval "$js"); then
        ok "${out:-$(d "Uygulandı" "Done")}"
    else
        die "Plasma düzeni uygulayamadı. Pencere öğeleri kilitliyse masaüstüne sağ tıklayıp kilidi açın ve tekrar deneyin." "Plasma couldn't apply the layout. If the widgets are locked, right-click the desktop, unlock them and try again."
    fi
fi

if $in_kde && [[ $mode == full || $mode == layout ]]; then
    step "Paneller ve kilit ekranı" "Panels and lock screen"
    if out=$(plasma_eval "var ADAREVA = {en: $(d false true)};
$(cat "$here/kde/adareva-paneller.js")"); then
        ok "${out:-$(d "Paneller düzenlendi" "The panels are laid out")}"
    else
        warn "Paneller düzenlenemedi; Adareva Ayarları → Görev çubuğu sayfasından yeniden deneyin." "The panels couldn't be laid out; try again in Adareva Settings → Taskbar."
    fi
fi

if $in_kde && ! $update && [[ $mode != fans ]]; then
    lock_plugin=$(kreadconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin 2>/dev/null || true)
    if [[ -n $walls || -n $main_wall || $lock_plugin == "$W" ]] || { $bizdeydi && [[ $lock_plugin == "$W_ESKI" ]]; }; then
        current=$(plasma_eval "var ds = desktops(); var out = []; for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (d.screen < 0 || d.wallpaperPlugin != '$W') continue; d.currentConfigGroup = ['Wallpaper', '$W', 'General']; var f = String(d.readConfig('Video', '')); var g = screenGeometry(d.screen); if (f) out.push(g.x + ' ' + g.y + ' ' + (g.height > g.width ? 'dik' : 'yatay') + ' ' + f); } print(out.join('\\n'));" 2>/dev/null || true)
        lock_map="" lock_wide="" lock_tall=""
        while read -r x y shape url; do
            [[ -n ${url:-} ]] || continue
            name=""
            for line in "${screen_lines[@]}"; do
                read -r _ sx sy _ _ sname <<<"$line"
                if [[ $sx == "$x" && $sy == "$y" ]]; then
                    name=$sname
                fi
            done
            [[ -n $name ]] && lock_map+="${lock_map:+, }$(json_str "$name"): $(json_str "$url")"
            if [[ $shape == dik ]]; then
                [[ -n $lock_tall ]] || lock_tall=$url
            else
                [[ -n $lock_wide ]] || lock_wide=$url
            fi
        done <<<"$current"
        if [[ -n $lock_map || -n $lock_wide || -n $lock_tall ]]; then
            lock=(--file kscreenlockerrc --group Greeter --group Wallpaper --group "$W" --group General)
            kwriteconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin "$W"
            kwriteconfig6 "${lock[@]}" --key Videolar "{$lock_map}"
            kwriteconfig6 "${lock[@]}" --key Yatay "${lock_wide:-$lock_tall}"
            kwriteconfig6 "${lock[@]}" --key Dikey "${lock_tall:-$lock_wide}"
            ok "Kilit ekranında her ekran kendi videosunu oynatır" "On the lock screen each screen plays its own video"
        fi
    fi
fi

if [[ $mode == video ]]; then
    printf '\n%s%s%s %s\n' "$bold" "$(d "Bitti." "Done.")" "$off" "$(d "Videolar $data/videolar klasöründe." "The videos are in $data/videolar.")"
    exit 0
fi

step "Bu bilgisayarın panele verdikleri" "What this PC gives the panel"
report=""
if [[ -x $adareva_bin ]]; then
    report=$(ADAREVA_DIL=$(d tr en) "$adareva_bin" --check 2>/dev/null || true)
    printf '%s\n' "$report"
fi

limine=/etc/default/limine
istenmedi=$data/fan-ayari-istenmedi
mark=$(d "# Adareva: fanlar için (kaldırmak için bu satırı ve alttakini silin)" "# Adareva: for the fans (to undo it, delete this line and the one below)")
fans_manual() {
    warn "Elle eklemek için BENIOKU.md'deki \"Fanlar\" bölümüne bakın." "To add it by hand, see \"Fans\" in README.md."
}
limine_signed() {
    local v
    command -v sbctl >/dev/null || return 0
    v=$(sudo sbctl verify 2>/dev/null || true)
    [[ $(grep -i 'limine' <<<"$v" || true) != *✗* ]]
}
chip_kept() {
    grep -qw 'acpi_enforce_resources=lax' /proc/cmdline 2>/dev/null || grep -q 'acpi_enforce_resources=lax' "$limine" 2>/dev/null ||
        [[ $(journalctl -k -b -q --no-pager 2>/dev/null | grep -ciE 'conflicts with OpRegion|ACPI: OSL: Resource conflict' || true) != 0 ]]
}
if [[ $mode == fans ]] && ! grep -qE '^  – ([^:]*, )?(Fanlar|Fans)' <<<"$report"; then
    ok "Fanlar okunuyor; bir şey yapmaya gerek yok" "The fans are read; there is nothing to do"
elif [[ $mode == fans ]] && ! chip_kept; then
    warn "Fanlar okunamıyor ama sebebi bu ayar değil: çekirdek yongayı tanımıyor. BENIOKU.md'deki \"Fanlar\" bölümüne bakın." "The fans can't be read, but not for this setting: the kernel doesn't know the chip. See \"Fans\" in README.md."
elif [[ $mode == full && -e $istenmedi ]] && ! grep -qw 'acpi_enforce_resources=lax' /proc/cmdline 2>/dev/null; then
    :
elif [[ $mode == full || $mode == fans ]] && ! $update && grep -qE '^  – ([^:]*, )?(Fanlar|Fans)' <<<"$report" && chip_kept; then
    step "Fanlar, gerilimler ve yonga seti (isteğe bağlı)" "Fans, voltages and chipset (optional)"
    if grep -qw 'acpi_enforce_resources=lax' /proc/cmdline 2>/dev/null; then
        warn "Çekirdek ayarı açık ama yonga yine okunamadı. Şuna bakın: sudo dmesg | grep -i nct" "The kernel's setting is on, but the chip still can't be read. Look at: sudo dmesg | grep -i nct"
    elif grep -q 'acpi_enforce_resources=lax' "$limine" 2>/dev/null; then
        ok "Çekirdek ayarı eklenmiş; bilgisayarı yeniden başlatınca fanlar ve gerilimler görünür." "The kernel's setting is in place; fans and voltages show once the PC has restarted."
    elif [[ ! -f $limine ]] || ! command -v limine-mkinitcpio >/dev/null || [[ ! -t 0 ]]; then
        warn "Fanlar, gerilimler ve yonga seti \"--\" görünüyor; çekirdeğe bir ayar eklenmesi gerekiyor." "Fans, voltages and the chipset show as \"--\"; the kernel needs a setting for them."
        fans_manual
    else
        say "  Fanların, gerilimlerin ve yonga setinin okunması için çekirdeğe \"acpi_enforce_resources=lax\" eklenir.
  Bunun için $limine dosyasına bir satır eklenir ve \"limine-mkinitcpio\" çalıştırılır (çekirdek
  güncellemelerinde de olan iş). Önce dosyanın yedeği alınır. Secure Boot açıksa imzalar yeniden atılıp denetlenir." \
            "  To read the fans, the voltages and the chipset, \"acpi_enforce_resources=lax\" is given to the kernel.
  For that a line is added to $limine and \"limine-mkinitcpio\" is run (as every kernel update
  does). The file is backed up first. If Secure Boot is on, the signatures are made and checked again."
        if yes_no h "  Bu ayar eklensin mi? [e/H] " "  Add this setting? [y/N] "; then
            rm -f -- "$istenmedi"
            if ! limine_signed; then
                warn "sbctl, Limine'i şu an da imzasız gösteriyor; önyükleyiciye dokunulmadı." "sbctl shows Limine as unsigned already; the boot loader wasn't touched."
                fans_manual
            else
                sudo cp -p "$limine" "$limine.adareva-yedek"
                printf '\n%s\nKERNEL_CMDLINE[default]+=" acpi_enforce_resources=lax"\n' "$mark" | sudo tee -a "$limine" >/dev/null
                if sudo limine-mkinitcpio; then
                    command -v sbctl >/dev/null && { sudo sbctl sign-all >/dev/null 2>&1 || true; }
                fi
                if sudo grep -qs 'acpi_enforce_resources=lax' /boot/limine.conf /boot/limine/limine.conf /boot/EFI/limine/limine.conf /efi/limine.conf /efi/EFI/limine/limine.conf && limine_signed; then
                    ok "Eklendi. Bilgisayarı yeniden başlatınca fanlar ve gerilimler panelde görünür." "Added. Fans and voltages show on the panel once the PC has restarted."
                    command -v sbctl >/dev/null && say "  ${dim}İmzalar: sudo sbctl verify (Microsoft'un Windows dosyalarında ✗ görünmesi normaldir)${off}" "  ${dim}The signatures: sudo sbctl verify (a ✗ at Windows' own files, by Microsoft, is normal)${off}"
                else
                    warn "Önyükleyici güncellenemedi ya da imza denetimi geçmedi; ayar geri alınıyor." "The boot loader couldn't be updated, or the check of its signature failed; the setting is taken back."
                    sudo cp -p "$limine.adareva-yedek" "$limine"
                    sudo limine-mkinitcpio >/dev/null 2>&1 || true
                    command -v sbctl >/dev/null && { sudo sbctl sign-all >/dev/null 2>&1 || true; }
                    if limine_signed; then
                        ok "Eski hali geri geldi." "It is as it was before."
                    else
                        warn "Limine'in imzası doğrulanamadı. Yeniden başlatmadan önce \"sudo sbctl verify\" çıktısına bakın;" "Limine's signature couldn't be confirmed. Before you restart, look at \"sudo sbctl verify\";"
                        warn "Limine satırında ✗ varsa \"sudo sbctl sign-all\" çalıştırıp yeniden bakın." "if Limine's line has a ✗, run \"sudo sbctl sign-all\" and look again."
                    fi
                fi
            fi
        else
            mkdir -p "$data" && : >"$istenmedi"
            ok "Eklenmedi; bir daha sorulmaz. Fikriniz değişirse: bash kur.sh --fanlar" "Not added, and you won't be asked again. Should you change your mind: bash kur.sh --fanlar"
        fi
    fi
fi

if [[ $mode == fans ]]; then
    exit 0
fi

if $update; then
    if [[ $(systemctl --user show -P NRestarts adareva-sensors.service 2>/dev/null || echo 0) != 0 ]] || ! systemctl --user is-active --quiet adareva-sensors.service; then
        die "Yeni sürümün servisi kapanıp duruyor." "The new version's service keeps ending."
    fi
    yenilendi=false
    printf 'tamam\n' >"$karar"
    rm -f -- "$data/onceki.tar" "$data/guncelleme-yarim.txt" "$data/guncelleme-olmadi.txt"
fi
sonuc tamam "${yeni:-$(d "yeni sürüm" "the new version")}"
if [[ $mode == full && -n $yeni ]]; then
    haber=$data/yenilikler-soylendi.txt
    if [[ ! -s $haber ]]; then
        mkdir -p "$data"
        if [[ -z $kurulu || $eskisi == 0 ]]; then printf '%s\n' "$yeni" >"$haber"; else printf '%s\n' "$kurulu" >"$haber"; fi
    fi
    if $in_kde; then "$adareva_bin" --yenilikler >/dev/null 2>&1 || true; fi
fi
p=$(port)
ip=$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for (i = 1; i < NF; i++) if ($i == "src") {print $(i + 1); exit}}') || true
printf '\n%s%s%s%s\n' "$bold" "$(d "Bitti." "Done.")" "$off" "${yeni:+ $(d "Adareva $yeni kurulu." "Adareva $yeni is installed.")}"
if ! grep -qsE '^(wifi|usb)[[:space:]]*=[[:space:]]*(evet|yes|1|true|açık)' "$conf/adareva/sensors.conf"; then
    say "  Telefonu sensör ekranı yapmak isterseniz: Adareva Ayarları → Telefon paneli." "  To make a phone the sensor screen: Adareva Settings → Phone panel."
else
    say "  Telefon USB'de: USB hata ayıklama açıksa panel kendiliğinden açılır." "  A phone on USB: the panel opens by itself when USB debugging is on."
    [[ -n $ip ]] && say "  Telefon Wi-Fi'de: tarayıcıda http://$ip:$p (ilk seferinde adada yazan kodu girin)" "  A phone on Wi-Fi: http://$ip:$p in its browser (the first time, type the code the island shows)"
fi
if $ilk && $in_kde && "$adareva_bin" --rehber >/dev/null 2>&1; then
    say "  İlk adımlar penceresi açıldı: dil, parçalar ve görünüş oradan seçilir." "  The first steps are open in a window: choose the language, the parts and the look there."
fi
say "  Bilgisayarda: http://localhost:$p · kurulum durumu: http://localhost:$p/kurulum" "  On this PC: http://localhost:$p · what was found: http://localhost:$p/kurulum"
say "  Ada: saatin üzerine gelin (tıklarsanız açık kalır; orta tık müziği durdurur)." "  The island: point at the clock (a click keeps it open; a middle click pauses the music)."
say "  Ayarlar: karttaki dişli, adaya sağ tıklayın → Adareva Ayarları…, ya da uygulama menüsünde \"Adareva Ayarları\"." "  Settings: the gear on the card, a right click on the island → Adareva Settings…, or \"Adareva Settings\" in the app menu."
say "  Bakım: karttaki İngiliz anahtarı ya da uygulama menüsünde \"Adareva Bakım\"; yapılacak işler pencerede seçilir." "  Maintenance: the wrench on the card, or \"Adareva Maintenance\" in the app menu; you choose the jobs in its window."
say "  Görev çubuğunun boyu, görünürlüğü ve sistem tepsisi: Adareva Ayarları → Görev çubuğu." "  The taskbar's height, when it shows, and the system tray: Adareva Settings → Taskbar."
say "  Dil: Adareva Ayarları → Ada ve sekmeler." "  Language: Adareva Settings → Island and tabs."
say "  Geri almak için: bash /usr/local/share/adareva/kaldir.sh   (yalnız düzen: --sadece-duzen)" "  To uninstall: bash /usr/local/share/adareva/kaldir.sh   (the layout only: --sadece-duzen)"
