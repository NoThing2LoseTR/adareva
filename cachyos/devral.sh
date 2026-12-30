#!/usr/bin/env bash
set -Eeuo pipefail

share="${XDG_DATA_HOME:-$HOME/.local/share}"
conf="${XDG_CONFIG_HOME:-$HOME/.config}"
source "$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/dil.sh"
dil_bul ""
ok() { printf '  \e[32m✓\e[0m %s\n' "$(d "$@")"; }
if [[ ${1:-} == --var-mi ]]; then
    [[ -d $share/plasma/plasmoids/org.$2.island || -x /usr/local/bin/$2-sensors || -f $conf/systemd/user/$2-sensors.service ]]
    exit
fi
eski=${1:?}
[[ $eski =~ ^[a-z]+$ ]] || exit 2

if [[ -x /usr/local/bin/$eski-sensors ]]; then
    "/usr/local/bin/$eski-sensors" --kisayollari-kaldir >/dev/null 2>&1 || true
fi
systemctl --user disable --now "$eski-sensors.service" >/dev/null 2>&1 || true
rm -f -- "$conf/systemd/user/$eski-sensors.service"
systemctl --user daemon-reload

if systemctl --user is-active --quiet plasma-plasmashell.service; then
    systemctl --user stop plasma-plasmashell.service
else
    kquitapp6 plasmashell >/dev/null 2>&1 || true
fi
for _ in $(seq 1 40); do
    pgrep -u "$(id -u)" -x plasmashell >/dev/null || break
    sleep 0.25
done

tasi() {
    if [[ -d $1 && ! -e $2 ]]; then
        mkdir -p "$(dirname "$2")"
        mv -- "$1" "$2"
    fi
}
tasi "$share/$eski" "$share/adareva"
tasi "$conf/$eski" "$conf/adareva"
rm -rf -- "${XDG_CACHE_HOME:-$HOME/.cache}/${eski:?}"
if [[ -f $conf/adareva/sensors.conf ]]; then
    sed -i "/^#/{s/$eski-sensors/adareva-sensors/g;s/^# ${eski^}:/# Adareva:/}" "$conf/adareva/sensors.conf"
fi
ok "Ayarlar, notlar ve videolar taşındı" "Settings, notes and videos were moved over"

degis=(
    -e "s/org\\.$eski\\.island/org.adareva.island/g"
    -e "s/org\\.$eski\\.video/org.adareva.video/g"
    -e "s#/$eski/videolar/#/adareva/videolar/#g"
    -e "s/\\b$eski-dosya-/adareva-dosya-/g"
    -e "s/\\b$eski-ayarlari\\b/adareva-ayarlari/g"
    -e "s/\\b$eski-bakim\\b/adareva-bakim/g"
    -e "s/\\]\\[${eski^}\\]/][Adareva]/g"
    -e "/^kisayolSurumu=/d"
)
for f in plasma-org.kde.plasma.desktop-appletsrc kscreenlockerrc; do
    [[ -f $conf/$f ]] && sed -i "${degis[@]}" "$conf/$f"
done
apps="$share/applications"
rm -f -- "$apps/$eski"{-ayarlari,.ayarlar.qml,-bakim,-disk,-kilavuz,.bakim.qml,.yenilikler.qml,.film.qml}.desktop "$apps/net.local.$eski-ada-"*.desktop
for f in "$apps/$eski-dosya-"*.desktop; do
    [[ -e $f ]] && mv -- "$f" "$apps/adareva-dosya-${f##*/"$eski"-dosya-}"
done
kpackagetool6 -t Plasma/Applet -r "org.$eski.island" >/dev/null 2>&1 || rm -rf -- "$share/plasma/plasmoids/org.$eski.island"
kpackagetool6 -t Plasma/Wallpaper -r "org.$eski.video" >/dev/null 2>&1 || rm -rf -- "$share/plasma/wallpapers/org.$eski.video"
ok "Ada, paneller ve duvar kağıtları yeni ada geçti" "The island, the panels and the wallpapers go by the new name"
