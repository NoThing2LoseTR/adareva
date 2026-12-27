PAKETLER=(qt6-multimedia qt6-multimedia-ffmpeg ffmpeg imagemagick poppler spectacle kcalc pacman-contrib fakeroot smartmontools libnotify)
TELEFON_PAKETLERI=(android-tools android-udev)

eksik_paketler() { pacman -T "$@" 2>/dev/null || true; }

sunucusuz_depo() {
    local depo
    command -v pacman-conf >/dev/null || return 0
    while read -r depo; do
        if [[ -n $depo && -z $(pacman-conf --repo "$depo" Server 2>/dev/null) ]]; then
            printf '%s\n' "$depo"
            return 0
        fi
    done < <(pacman-conf --repo-list 2>/dev/null)
}

paketsiz_kalan() {
    local p is
    local -A dendi=()
    for p in "$@"; do
        case $p in
            qt6-multimedia* | ffmpeg) is=$(d "video duvar kağıtları" "video wallpapers") ;;
            imagemagick | poppler) is=$(d "dosya dönüştürme" "converting files") ;;
            spectacle) is=$(d "ekran görüntüsü" "screenshots") ;;
            kcalc) is=$(d "hesap makinesi" "the calculator") ;;
            android-*) is=$(d "USB kablosuyla telefon paneli" "the phone panel by USB cable") ;;
            libnotify) is=$(d "bildirimler" "notifications") ;;
            *) is=$(d "Bakım'ın bazı işleri" "some of the maintenance") ;;
        esac
        [[ -n ${dendi[$is]:-} ]] && continue
        [[ ${#dendi[@]} -gt 0 ]] && printf ', '
        dendi[$is]=1
        printf '%s' "$is"
    done
}
