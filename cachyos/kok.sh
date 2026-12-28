#!/usr/bin/env bash
set -Eeuo pipefail

here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
source "$here/dil.sh"
dil_bul ""
paketler=false eski="" grup="" karar=""
while (($#)); do
    case "$1" in
        --dil) ADAREVA_DIL=${2:-} dil_bul ""; shift ;;
        --grup) grup=${2:-}; shift ;;
        --paketler) paketler=true ;;
        --eski) eski=${2:-}; shift ;;
        --karar) karar=${2:-}; shift ;;
        *) say "Bilinmeyen seçenek: $1" "Unknown option: $1"; exit 2 ;;
    esac
    shift
done
[[ $EUID -eq 0 ]] || { say "Bu dosya yönetici olarak çalışır; siz kur.sh'yi çalıştırın." "This one runs as the administrator; run kur.sh yourself."; exit 1; }
[[ -z $eski || $eski =~ ^[a-z]+$ ]] && [[ -z $grup || $grup =~ ^[0-9]+$ ]] || exit 2
[[ -z $karar || $karar =~ ^/run/user/[0-9]+/adareva-guncelleme-karar$ ]] || exit 2
ok() { printf '  \e[32m✓\e[0m %s\n' "$(d "$@")"; }
warn() { printf '  \e[33m!\e[0m %s\n' "$(d "$@")"; }

if $paketler; then
    source "$here/paketler.sh"
    mapfile -t eksik < <(eksik_paketler "${PAKETLER[@]}")
    if ((${#eksik[@]})) && ! pacman -S --needed --noconfirm "${eksik[@]}"; then
        warn "Paketler kurulamadı: ${eksik[*]}. O zamana kadar yalnız şunlar çalışmaz: $(paketsiz_kalan "${eksik[@]}")." \
            "Packages couldn't be installed: ${eksik[*]}. Until then only these don't work: $(paketsiz_kalan "${eksik[@]}")."
    fi
fi

if [[ -n $eski ]]; then
    systemctl disable --now "$eski-power.service" >/dev/null 2>&1 || true
    rm -f -- "/etc/systemd/system/$eski-power.service" "/etc/modules-load.d/$eski.conf" "/usr/local/bin/$eski-sensors"
    rm -rf -- "/usr/local/share/$eski"
    for d in /var/log /var/lib; do
        if [[ -d $d/$eski-bakim && ! -e $d/adareva-bakim ]]; then
            mv -- "$d/$eski-bakim" "$d/adareva-bakim"
        fi
    done
fi

if [[ -n $grup && -d /var/log/adareva-bakim ]]; then
    chgrp -- "$grup" /var/log/adareva-bakim && chmod 750 /var/log/adareva-bakim
fi
if [[ -d /var/lib/adareva-bakim/ayar-yedek ]]; then
    chmod 700 /var/lib/adareva-bakim/ayar-yedek
fi

if [[ -n $karar ]]; then
    systemctl stop adareva-geri.service 2>/dev/null || true
    bash "$here/geri.sh" sakla
    trap 'bash "$here/geri.sh" getir || true' ERR
fi
install -Dm755 "$here/bin/adareva-sensors" /usr/local/bin/adareva-sensors
install -Dm644 "$here/README.md" /usr/local/share/adareva/README.md
install -Dm644 "$here/BENIOKU.md" /usr/local/share/adareva/BENIOKU.md
install -Dm755 "$here/kaldir.sh" /usr/local/share/adareva/kaldir.sh
rm -f /usr/local/share/adareva/rehber/sensor-{tr,en}.pdf
for f in "$here"/rehber/*.pdf; do
    if [[ -f $f ]]; then install -Dm644 "$f" "/usr/local/share/adareva/rehber/${f##*/}"; fi
done
install -Dm755 "$here/geri.sh" /usr/local/share/adareva/geri.sh
install -Dm644 "$here/dil.sh" /usr/local/share/adareva/dil.sh
install -Dm644 "$here/systemd/adareva-power.service" /etc/systemd/system/adareva-power.service
printf 'drivetemp\nnct6775\n' >/etc/modules-load.d/adareva.conf
modprobe drivetemp 2>/dev/null || warn "drivetemp yüklenemedi (SATA disk sıcaklıkları görünmeyebilir)" "drivetemp couldn't be loaded (temperatures of SATA disks may be missing)"
modprobe nct6775 2>/dev/null || true
systemctl daemon-reload
systemctl enable adareva-power.service >/dev/null 2>&1
if [[ -n $karar ]]; then
    trap - ERR
    systemd-run --quiet --collect --unit=adareva-geri --description="$(d "Adareva: güncellemenin sonucunu bekler" "Adareva: waits for how the update went")" /usr/bin/bash /usr/local/share/adareva/geri.sh bekle "$karar" || true
fi
systemctl restart adareva-power.service || true
sleep 1
if systemctl is-active --quiet adareva-power.service; then
    ok "İşlemci gücünün ve bellek hızının okuyucusu çalışıyor (adareva-power)" "The reader of the processor's power and the memory's speed runs (adareva-power)"
elif systemctl is-failed --quiet adareva-power.service; then
    warn "adareva-power başlamadı; işlemci gücü panelde görünmez (bkz. journalctl -u adareva-power)" "adareva-power didn't start; the panel lacks the processor's power (see journalctl -u adareva-power)"
else
    ok "Bu işlemci gücünü söylemiyor; panel onsuz çalışır" "This processor doesn't tell its power; the panel works without it"
fi
