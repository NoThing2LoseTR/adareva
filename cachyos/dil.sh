turkce=false
d() { if $turkce || (($# < 2)); then printf '%s' "$1"; else printf '%s' "$2"; fi; }
say() { printf '%s\n' "$(d "$@")"; }

dil_bul() {
    local v="" k
    [[ -f ${1:-} ]] && v=$(sed -nE 's/^[[:space:]]*(dil|language)[[:space:]]*=[[:space:]]*([[:alpha:]]+).*/\2/p' "$1" | tail -n1)
    turkce=false
    case "${v:-${ADAREVA_DIL:-}}" in
        tr) turkce=true; return ;;
        en) return ;;
    esac
    local -a hepsi=("${LANGUAGE:-}" "${LC_ALL:-}" "${LC_MESSAGES:-}" "${LANG:-}" "${LC_TIME:-}" "${LC_NUMERIC:-}" "${LC_MONETARY:-}")
    if [[ -z ${hepsi[0]}${hepsi[1]}${hepsi[2]}${hepsi[3]} && -r /etc/locale.conf ]]; then
        mapfile -t hepsi < <(sed -n 's/^\(LANGUAGE\|LC_ALL\|LC_MESSAGES\|LANG\|LC_TIME\|LC_NUMERIC\|LC_MONETARY\)=//p' /etc/locale.conf | tr -d "\"'")
    fi
    for k in "${hepsi[@]}"; do
        k=${k%%:*}
        [[ ${k,,} =~ ^tr([_.]|$) ]] && turkce=true
    done
    return 0
}
