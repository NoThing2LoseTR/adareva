#!/usr/bin/env bash
set -euo pipefail

out="${1:-dist}"
here="$(pwd)"
target=x86_64-pc-windows-gnu

if ! command -v x86_64-w64-mingw32-gcc >/dev/null; then
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64 g++-mingw-w64-x86-64 >/dev/null
fi

toolchain="$(rustup show active-toolchain | awk '{print $1}')"
src="$HOME/.rustup/toolchains/$toolchain/lib/rustlib/src/rust"
if ! rustup target list --installed | grep -qx "$target" && [ ! -f "$src/library/backtrace/src/lib.rs" ]; then
    if ! rustup target add "$target" 2>/dev/null; then
        hash="$(rustc -vV | sed -n 's/^commit-hash: //p')"
        lib="$(mktemp -d)/rust"
        git init -q "$lib"
        git -C "$lib" remote add origin https://github.com/rust-lang/rust.git
        git -C "$lib" fetch -q --depth 1 --filter=blob:none origin "$hash"
        git -C "$lib" sparse-checkout set library
        git -C "$lib" -c advice.detachedHead=false checkout -q FETCH_HEAD
        backtrace="$(git -C "$lib" ls-tree HEAD library/backtrace | awk '{print $3}')"
        rm -rf "$lib/library/backtrace"
        git init -q "$lib/library/backtrace"
        git -C "$lib/library/backtrace" remote add origin https://github.com/rust-lang/backtrace-rs.git
        git -C "$lib/library/backtrace" fetch -q --depth 1 origin "$backtrace"
        git -C "$lib/library/backtrace" -c advice.detachedHead=false checkout -q FETCH_HEAD
        mkdir -p "$src"
        ln -sfn "$lib/library" "$src/library"
    fi
fi

if rustup target list --installed | grep -qx "$target"; then
    cargo build --release --target "$target"
else
    RUSTC_BOOTSTRAP=1 cargo build --release -Zbuild-std=std,panic_abort --target "$target"
fi

exe="${CARGO_TARGET_DIR:-$here/target}/$target/release/adareva.exe"
mkdir -p "$out"
setup="$out/Adareva-Setup-$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -n1 | tr + . | sed -E 's/^([0-9]+\.[0-9]+)\.0$/\1/').exe"
cp "$exe" "$setup"
python3 -I "$here/scripts/gnu-loadconfig.py" "$setup"
size="$(x86_64-w64-mingw32-objdump -p "$setup" | awk '/Load Configuration Directory/ {print $4}')"
[ "$size" = "00000070" ] || { echo "the load configuration isn't set" >&2; exit 1; }
echo "$setup"
