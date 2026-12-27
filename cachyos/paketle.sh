#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/../cikti}
mkdir -p "$out" && out=$(cd "$out" && pwd)
surum=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/sensors/Cargo.toml" | head -n1 | tr + . | sed -E 's/^([0-9]+\.[0-9]+)\.0$/\1/')
ad="Adareva-CachyOS-$surum"
stage="$out/$ad"
rm -rf "$stage" && mkdir -p "$stage"/{bin,kde,systemd,plasmoid,duvar-kagidi,lisanslar,rehber}
(cd "$here/sensors" && { cargo build --release --offline --quiet 2>/dev/null || cargo build --release --quiet; })
install -m755 "${CARGO_TARGET_DIR:-$here/sensors/target}/release/adareva-sensors" "$stage/bin/adareva-sensors"
[[ $("$stage/bin/adareva-sensors" --version) == "adareva-sensors $surum" ]] || { echo "adareva-sensors başka bir sürüm" >&2; exit 1; }
install -m755 "$here/kur.sh" "$here/kok.sh" "$here/geri.sh" "$here/kaldir.sh" "$stage/"
install -m644 "$here/paketler.sh" "$here/dil.sh" "$stage/"
if ! grep -q '^ESKI_AD=""' "$here/kur.sh"; then install -m755 "$here/devral.sh" "$stage/"; fi
install -m644 "$here/README.md" "$here/BENIOKU.md" "$stage/"
for d in tr en; do
    install -m644 "$here/../windows/res/guides/guide-$d.pdf" "$stage/rehber/kullanim-$d.pdf"
    install -m644 "$here/../windows/res/guides/sensors-$d.pdf" "$stage/rehber/sensor-$d.pdf"
done
install -m644 "$here/kde/adareva-duzen.js" "$here/kde/adareva-paneller.js" "$here/kde/"*.desktop "$stage/kde/"
for f in "$here/kde/"*.svg; do [[ -e $f ]] && install -m644 "$f" "$stage/kde/"; done
install -m644 "$here/systemd/"*.service "$stage/systemd/"
python3 "$here/kde/make-paneller-qml.py" "$here/kde/adareva-paneller.js" "$here/plasmoid/org.adareva.island/contents/ui/config/paneller.js"
cp -R "$here/plasmoid/org.adareva.island" "$stage/plasmoid/"
cp -R "$here/wallpaper/org.adareva.video" "$stage/duvar-kagidi/"
install -m644 "$here/LICENSE" "$stage/LICENSE"
install -m644 "$here/sensors/src/fonts/OFL.txt" "$stage/lisanslar/OFL-yazi-tipleri.txt"
install -m644 "$here/lisanslar/Filee.txt" "$stage/lisanslar/"
python3 "$here/../araclar/lisanslar.py" "$here/sensors" x86_64-unknown-linux-gnu "$stage/lisanslar/rust-kutuphaneleri.txt" >/dev/null
find "$stage" -type d -exec chmod 755 {} + && find "$stage" -type f ! -perm -u+x -exec chmod 644 {} +
tar -C "$out" --owner=0 --group=0 --numeric-owner -czf "$out/$ad.tar.gz" "$ad"
echo "$out/$ad.tar.gz"
