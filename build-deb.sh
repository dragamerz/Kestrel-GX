#!/bin/bash
# Build Kestrel GX and package it as a Linux .deb (amd64).
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"

VERSION="1.0.0"
ARCH="amd64"
PKG="kestrel-gx"
OUT="dist/${PKG}_${VERSION}_${ARCH}.deb"
STAGE="build/pkgroot"

command -v cargo >/dev/null 2>&1 || { echo "cargo is required (install Rust)" >&2; exit 1; }
command -v dpkg-deb >/dev/null 2>&1 || { echo "dpkg-deb is required" >&2; exit 1; }

echo "[1/5] Building release binary..."
cargo build --release

BIN="target/release/${PKG}"
[ -x "$BIN" ] || { echo "missing binary: $BIN" >&2; exit 1; }

echo "[2/5] Staging package root..."
rm -rf build
mkdir -p "$STAGE/DEBIAN" \
         "$STAGE/usr/bin" \
         "$STAGE/usr/share/${PKG}/logos" \
         "$STAGE/usr/share/${PKG}/mods" \
         "$STAGE/usr/share/applications" \
         "$STAGE/usr/share/icons/hicolor/scalable/apps" \
         "$STAGE/usr/share/doc/${PKG}"

install -m 0755 "$BIN" "$STAGE/usr/bin/${PKG}"
install -m 0644 assets/ui.html "$STAGE/usr/share/${PKG}/ui.html"
install -m 0644 assets/newtab.html "$STAGE/usr/share/${PKG}/newtab.html"
install -m 0644 assets/mods.html "$STAGE/usr/share/${PKG}/mods.html"
install -m 0644 assets/logos/*.webp "$STAGE/usr/share/${PKG}/logos/"
install -m 0644 themes/*.gxmod "$STAGE/usr/share/${PKG}/mods/"
install -m 0644 assets/kestrel-gx.png "$STAGE/usr/share/${PKG}/kestrel-gx.png"
install -m 0644 assets/kestrel-gx.svg "$STAGE/usr/share/icons/hicolor/scalable/apps/${PKG}.svg"
install -m 0644 packaging/kestrel-gx.desktop "$STAGE/usr/share/applications/${PKG}.desktop"
install -m 0644 packaging/copyright "$STAGE/usr/share/doc/${PKG}/copyright"

SIZE=$(du -sk "$STAGE/usr" | cut -f1)
sed -e "s/@SIZE@/${SIZE}/" -e "s/@VERSION@/${VERSION}/" -e "s/@ARCH@/${ARCH}/" \
    packaging/control > "$STAGE/DEBIAN/control"
chmod 0644 "$STAGE/DEBIAN/control"

echo "[3/5] Building .deb..."
mkdir -p dist
rm -f "$OUT"
dpkg-deb -Zxz -z9 --build --root-owner-group "$STAGE" "$OUT" >/dev/null

echo "[4/5] Checking package..."
dpkg-deb --info "$OUT" | sed -n '1,24p'
echo "Binary dynamically linked libraries:"
ldd "$BIN" | grep -E 'webkit|javascriptcore|gtk-3|not found' || true

echo "[5/5] Done: $OUT"
ls -lh "$OUT"
