#!/usr/bin/env bash
set -Eeuo pipefail

saklanan=/var/lib/adareva/onceki.tar
dosyalar=(usr/local/bin/adareva-sensors usr/local/share/adareva etc/systemd/system/adareva-power.service etc/modules-load.d/adareva.conf)
[[ $EUID -eq 0 ]] || { echo "Yönetici olarak çalıştırın / Run it as the administrator: sudo bash $0 ${1:-}" >&2; exit 1; }

sakla() {
    local f var=()
    for f in "${dosyalar[@]}"; do
        if [[ -e /$f ]]; then var+=("$f"); fi
    done
    install -d -m700 /var/lib/adareva
    rm -f -- "$saklanan"
    ((${#var[@]})) || return 0
    (umask 077 && tar -C / -cf "$saklanan.yeni" -- "${var[@]}")
    mv -f -- "$saklanan.yeni" "$saklanan"
}

getir() {
    [[ -s $saklanan ]] || { echo "Saklanan bir sürüm yok / There is no version kept" >&2; return 1; }
    tar -C / -xpf "$saklanan"
    systemctl daemon-reload
    systemctl restart adareva-power.service || true
    rm -f -- "$saklanan"
}

case "${1:-}" in
    sakla) sakla ;;
    getir) getir ;;
    bekle)
        karar=${2:-}
        [[ $karar =~ ^/run/user/[0-9]+/adareva-guncelleme-karar$ ]] || exit 2
        for _ in $(seq 1 1200); do
            sleep 0.5
            [[ -f $karar && ! -L $karar ]] || continue
            case $(head -c 5 -- "$karar" 2>/dev/null | tr -dc a-z) in
                tamam) rm -f -- "$saklanan"; exit 0 ;;
                geri) getir; exit 0 ;;
            esac
        done
        ;;
    *) exit 2 ;;
esac
