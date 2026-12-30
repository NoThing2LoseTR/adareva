#!/usr/bin/env bash
set -Eeuo pipefail

W=org.adareva.video
W_ESKI=luisbocanegra.smart.video.wallpaper.reborn
data="${XDG_DATA_HOME:-$HOME/.local/share}/adareva"
conf="${XDG_CONFIG_HOME:-$HOME/.config}"
source "$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/dil.sh"
dil_bul "$conf/adareva/sensors.conf"
only_layout=false
case "${1:-}" in
    --sadece-duzen) only_layout=true ;;
    "") ;;
    *) say "Bilinmeyen seçenek: $1 (kullanım: bash kaldir.sh [--sadece-duzen])" "Unknown option: $1 (usage: bash kaldir.sh [--sadece-duzen])"; exit 2 ;;
esac

bold=$'\e[1m' green=$'\e[32m' yellow=$'\e[33m' red=$'\e[31m' off=$'\e[0m'
step() { printf '\n%s▸ %s%s\n' "$bold" "$(d "$@")" "$off"; }
ok() { printf '  %s✓%s %s\n' "$green" "$off" "$(d "$@")"; }
warn() { printf '  %s!%s %s\n' "$yellow" "$off" "$(d "$@")"; }
die() { printf '\n%s✗ %s%s\n' "$red" "$(d "$@")" "$off"; exit 1; }
soru() {
    local a
    read -r -p "$(d "$@")" a || a=""
    [[ ${a,,} == e || ${a,,} == evet || ${a,,} == y || ${a,,} == yes ]]
}

[[ $EUID -ne 0 ]] || die "Lütfen sudo ile değil, kendi kullanıcınızla çalıştırın." "Please run it as yourself, not with sudo."

if $only_layout; then
    question=("KDE düzeni Adareva'dan önceki haline dönsün mü? (Telefon paneli çalışmaya devam eder.) [e/H] " "Put the KDE layout back as it was before Adareva? (The phone panel goes on working.) [y/N] ")
else
    question=("Adareva kaldırılsın ve KDE düzeni Adareva'dan önceki haline dönsün mü? [e/H] " "Uninstall Adareva and put the KDE layout back as it was before it? [y/N] ")
fi
soru "${question[@]}" || { say "Vazgeçildi." "Nothing was done."; exit 0; }

plasma_up() {
    grep -q 'boolean true' <<<"$(dbus-send --session --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus \
        org.freedesktop.DBus.NameHasOwner string:org.kde.plasmashell 2>/dev/null)"
}

step "KDE düzeni geri alınıyor" "Putting the KDE layout back"
backup="$data/yedek/ilk"
if [[ ! -d $backup ]]; then
    warn "Adareva'dan önceki düzenin yedeği bulunamadı ($backup); düzene dokunulmadı." "The backup of the layout from before Adareva wasn't found ($backup); the layout wasn't touched."
else
    via_systemd=false
    if systemctl --user is-active --quiet plasma-plasmashell.service; then
        via_systemd=true
        systemctl --user stop plasma-plasmashell.service
    else
        kquitapp6 plasmashell >/dev/null 2>&1 || true
    fi
    for f in plasma-org.kde.plasma.desktop-appletsrc plasmashellrc kscreenlockerrc; do
        if [[ -f $backup/$f ]]; then
            cp -p -- "$backup/$f" "$conf/$f"
        elif [[ -e $backup/$f.yoktu ]]; then
            rm -f -- "$conf/$f"
        fi
    done
    if $via_systemd; then
        systemctl --user start plasma-plasmashell.service
    else
        (setsid kstart plasmashell >/dev/null 2>&1 &)
    fi
    for _ in $(seq 1 60); do
        sleep 0.5
        plasma_up && break
    done
    plasma_up || warn "Plasma kendiliğinden açılmadı; oturumu kapatıp açın." "Plasma didn't start by itself; sign out and in."
    ok "Paneller, duvar kağıdı ve kilit ekranı Adareva'dan önceki gibi" "Panels, wallpaper and lock screen are as before Adareva"
fi

rm -f -- "${XDG_DATA_HOME:-$HOME/.local/share}/applications/"adareva{-ayarlari,.ayarlar.qml,-bakim,-disk,-gecmis,-kilavuz,.bakim.qml,.yenilikler.qml,.film.qml,.gecmis.qml}.desktop \
    "${XDG_DATA_HOME:-$HOME/.local/share}/applications/"adareva-dosya-*.desktop \
    "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/"{scalable,16x16,22x22,24x24}/apps/adareva.svg
pkgs="${XDG_DATA_HOME:-$HOME/.local/share}/plasma"
if [[ -d $pkgs/plasmoids/org.adareva.island ]]; then
    kpackagetool6 -t Plasma/Applet -r org.adareva.island >/dev/null 2>&1 || rm -rf -- "$pkgs/plasmoids/org.adareva.island"
    ok "Adareva kaldırıldı" "Adareva was removed"
fi
if [[ -d $pkgs/wallpapers/$W ]]; then
    kpackagetool6 -t Plasma/Wallpaper -r "$W" >/dev/null 2>&1 || rm -rf -- "${pkgs:?}/wallpapers/$W"
    if [[ $(kreadconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin 2>/dev/null || true) == "$W" ]]; then
        kwriteconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin --delete
    fi
    ok "Adareva Video kaldırıldı" "Adareva Video was removed"
fi
if [[ -f $data/duvar-kagidi-eklentisi ]]; then
    kpackagetool6 -t Plasma/Wallpaper -r "$W_ESKI" >/dev/null 2>&1 || rm -rf -- "${pkgs:?}/wallpapers/$W_ESKI"
    rm -f -- "$data/duvar-kagidi-eklentisi"
fi

if $only_layout; then
    printf '\n%s%s%s %s\n' "$bold" "$(d "Bitti." "Done.")" "$off" "$(d "Adareva'yı yeniden uygulamak için kurulum klasöründe: bash kur.sh --sadece-duzen" "To apply Adareva again, in the setup folder: bash kur.sh --sadece-duzen")"
    exit 0
fi

step "Adareva'nın servisi kaldırılıyor" "Removing Adareva's service"
say "  Yönetici işlemleri için sudo şifreniz sorulabilir." "  Your sudo password may be asked for."
sudo -v || die "sudo izni alınamadı." "sudo wasn't allowed."
if [[ -x /usr/local/bin/adareva-sensors ]]; then
    /usr/local/bin/adareva-sensors --mod dengeli >/dev/null 2>&1 || true
    /usr/local/bin/adareva-sensors --kisayollari-kaldir >/dev/null 2>&1 || true
fi
rm -f -- "${XDG_DATA_HOME:-$HOME/.local/share}"/applications/net.local.adareva-ada-*.desktop
if [[ -f $conf/systemd/user/adareva-sensors.service ]]; then
    systemctl --user disable --now adareva-sensors.service >/dev/null 2>&1 || true
    rm -f -- "$conf/systemd/user/adareva-sensors.service"
    systemctl --user daemon-reload
fi
ok "Servis durdu" "The service has stopped"
if [[ -f /etc/systemd/system/adareva-power.service ]]; then
    sudo systemctl disable --now adareva-power.service >/dev/null 2>&1 || true
    sudo rm -f /etc/systemd/system/adareva-power.service
    sudo systemctl daemon-reload
fi
ok "İşlemci gücü okuyucusu durdu" "The reader of the processor's power has stopped"

if [[ -f $data/guvenlik-duvari ]]; then
    read -r kind net port <"$data/guvenlik-duvari" || true
    case "${kind:-}" in
        ufw) sudo ufw delete allow from "$net" to any port "$port" proto tcp >/dev/null 2>&1 || true ;;
        firewalld)
            sudo firewall-cmd --permanent --remove-rich-rule="rule family=\"ipv4\" source address=\"$net\" port port=\"$port\" protocol=\"tcp\" accept" >/dev/null 2>&1 || true
            sudo firewall-cmd --reload >/dev/null 2>&1 || true
            ;;
    esac
    ok "Güvenlik duvarındaki izin kaldırıldı" "The firewall's opening was closed"
fi

limine=/etc/default/limine
mark="# Adareva: \\(fanlar için\\|for the fans\\)"
if grep -q "^$mark" "$limine" 2>/dev/null; then
    if soru "  Fanlar için çekirdeğe eklenen \"acpi_enforce_resources=lax\" ayarı da kaldırılsın mı? [e/H] " "  Also take back the kernel's setting that was added for the fans, \"acpi_enforce_resources=lax\"? [y/N] "; then
        sudo cp -p "$limine" "$limine.adareva-yedek"
        sudo sed -i "/^$mark/,+1d" "$limine"
        if sudo limine-mkinitcpio >/dev/null; then
            command -v sbctl >/dev/null && { sudo sbctl sign-all >/dev/null 2>&1 || true; }
            ok "Çekirdek ayarı kaldırıldı (yeniden başlatınca geçerli olur)" "The kernel's setting was removed (counts after a restart)"
        else
            sudo cp -p "$limine.adareva-yedek" "$limine"
            warn "limine-mkinitcpio hata verdi; ayar yerinde bırakıldı." "limine-mkinitcpio failed; the setting was left in place."
        fi
    fi
fi

sudo rm -f /etc/modules-load.d/adareva.conf /usr/local/bin/adareva-sensors
sudo systemctl stop adareva-geri.service >/dev/null 2>&1 || true
sudo rm -rf /usr/local/share/adareva /var/lib/adareva
rm -rf -- "$conf/adareva" "${XDG_CACHE_HOME:-$HOME/.cache}/adareva"
if soru "  Notlarınız, yapılacaklarınız, rafınız, bakım raporları ve hazırlanan videolar/duvar kağıtları da silinsin mi? [e/H] " "  Also delete your notes, tasks, shelf, the maintenance reports and the prepared videos/wallpapers? [y/N] "; then
    rm -rf -- "$data"
    sudo rm -rf /var/log/adareva-bakim /var/lib/adareva-bakim
    ok "Adareva'nın dosyaları, yedekleri ve verileriniz silindi" "Adareva's files, its backups and your data were deleted"
else
    if [[ -d $data ]]; then
        find "$data" -mindepth 1 -maxdepth 1 ! -name veri ! -name videolar ! -name duvar-kagitlari ! -name bakim-son.json -exec rm -rf -- {} +
    fi
    ok "Adareva'nın dosyaları ve yedekleri silindi; verileriniz duruyor: $data" "Adareva's files and backups were deleted; your data is still there: $data"
fi

printf '\n%s%s%s ' "$bold" "$(d "Bitti." "Done.")" "$off"
say "Adareva'nın eklediği paketler (qt6-multimedia, qt6-multimedia-ffmpeg, ffmpeg,
imagemagick, poppler, spectacle, kcalc, android-tools, android-udev, pacman-contrib, fakeroot, smartmontools, libnotify, clamav)
başka programlar da kullanabileceği için bırakıldı." \
    "The packages Adareva added (qt6-multimedia, qt6-multimedia-ffmpeg, ffmpeg,
imagemagick, poppler, spectacle, kcalc, android-tools, android-udev, pacman-contrib, fakeroot, smartmontools, libnotify, clamav)
were left, since other programs may use them."
