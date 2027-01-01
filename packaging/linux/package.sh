#!/usr/bin/env bash
# Package a staged Linux payload into:
#   - scarpa-<ver>-linux-x64.tar.gz / scarpa-<ver>-linux-arm64.tar.gz
#                                     (flat update payload: binaries + examples/ at root;
#                                     manual install extracts it into ~/.local/share/scarpa/bin)
#   - scarpa_<ver>_amd64.deb / scarpa_<ver>_arm64.deb
#                                     (dpkg-deb; payload under /usr/lib/scarpa/bin matching
#                                     the updater's Layout::FlatBin install root /usr/lib/scarpa,
#                                     /usr/bin symlinks -> ../lib/scarpa/bin/*,
#                                     .desktop Exec /usr/lib/scarpa/bin/scarpa-ui %F,
#                                     application/x-scarpa MIME type; package-manager managed)
# Best-effort AppImage recipe: packaging/linux/appimage.sh (run separately when appimagetool exists).
#
# Usage: package.sh <version> <payload_dir> <dist_dir> [target|arch]
#   target/arch defaults to $SCARPA_TARGET_ID or linux-x64; accepts
#   linux-x64|x64|amd64|x86_64 or linux-arm64|arm64|aarch64.
#
# Runtime deps documented in docs/research/install-build.md: Vulkan or OpenGL, Wayland or X11,
# xkbcommon, fontconfig/freetype, glibc >= 2.34 (Ubuntu 24.04+).
set -euo pipefail

VERSION="${1:-${SCARPA_VERSION:?missing version}}"
PAYLOAD="${2:-${SCARPA_PAYLOAD_DIR:?missing payload dir}}"
DIST="${3:-${SCARPA_DIST_DIR:?missing dist dir}}"
TARGET_ARG="${4:-${SCARPA_TARGET_ID:-linux-x64}}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="${SCARPA_ROOT:-$(cd "$SCRIPT_DIR/../.." && pwd)}"

case "$TARGET_ARG" in
  linux-x64|x64|amd64|x86_64)
    TARGET_ID="linux-x64"
    DEB_ARCH="amd64"
    APPIMAGE_ARCH="x86_64"
    ;;
  linux-arm64|arm64|aarch64)
    TARGET_ID="linux-arm64"
    DEB_ARCH="arm64"
    APPIMAGE_ARCH="aarch64"
    ;;
  *)
    echo "linux package: unknown target/arch '$TARGET_ARG' (expected linux-x64|amd64|x86_64 or linux-arm64|arm64|aarch64)" >&2
    exit 1
    ;;
esac

[[ -f "$PAYLOAD/scarpa-ui" && -f "$PAYLOAD/scarpa-loop" ]] || {
  echo "payload missing scarpa-ui or scarpa-loop: $PAYLOAD" >&2
  exit 1
}
[[ -f "$PAYLOAD/examples/gallery.json" ]] || {
  echo "payload missing examples/gallery.json: $PAYLOAD" >&2
  exit 1
}
command -v tar >/dev/null 2>&1 || { echo "tar not found" >&2; exit 1; }

mkdir -p "$DIST"

# --- Tarball: flat update payload (binaries + examples/ at archive root) ---
TARBALL="$DIST/scarpa-${VERSION}-${TARGET_ID}.tar.gz"
rm -f "$TARBALL"
tar_version="$(tar --version 2>/dev/null || true)"
if [[ "$tar_version" == *"GNU tar"* ]]; then
  ( cd "$PAYLOAD" && tar --sort=name --mtime='UTC 1970-01-01' --owner=0 --group=0 --numeric-owner \
      -czf "$TARBALL" $(ls -A) )
else
  ( cd "$PAYLOAD" && tar -czf "$TARBALL" $(ls -A) )
fi
echo "wrote $TARBALL"

# --- Debian package via dpkg-deb ---
command -v dpkg-deb >/dev/null 2>&1 || {
  echo "dpkg-deb not found: cannot build .deb (install dpkg-dev)" >&2
  exit 1
}

STAGE="$DIST/.package-${TARGET_ID}"
rm -rf "$STAGE"
DEBROOT="$STAGE/deb"
mkdir -p "$DEBROOT/DEBIAN" \
  "$DEBROOT/usr/lib/scarpa/bin" \
  "$DEBROOT/usr/bin" \
  "$DEBROOT/usr/share/applications" \
  "$DEBROOT/usr/share/mime/packages" \
  "$DEBROOT/usr/share/doc/scarpa"

# Payload lives in /usr/lib/scarpa/bin so /usr/lib/scarpa is a valid updater
# Layout::FlatBin install root (bin/ swapped with bin.previous/; requires root).
cp -a "$PAYLOAD/." "$DEBROOT/usr/lib/scarpa/bin/"
chmod 755 "$DEBROOT/usr/lib/scarpa/bin"/scarpa-* 2>/dev/null || true

for bin in scarpa-ui scarpa-loop scarpa-speech scarpa-bridge scarpa-relay scarpa-agent scarpa-update; do
  if [[ -f "$DEBROOT/usr/lib/scarpa/bin/$bin" ]]; then
    ln -sf "../lib/scarpa/bin/$bin" "$DEBROOT/usr/bin/$bin"
  fi
done

install -m 644 "$SCRIPT_DIR/scarpa.desktop" "$DEBROOT/usr/share/applications/scarpa.desktop"
install -m 644 "$SCRIPT_DIR/scarpa.xml" "$DEBROOT/usr/share/mime/packages/scarpa.xml"

# Packaging layout checks against the updater contract.
[[ -x "$DEBROOT/usr/lib/scarpa/bin/scarpa-ui" ]] || {
  echo "deb layout check failed: /usr/lib/scarpa/bin/scarpa-ui missing" >&2
  exit 1
}
[[ -f "$DEBROOT/usr/lib/scarpa/bin/examples/gallery.json" ]] || {
  echo "deb layout check failed: /usr/lib/scarpa/bin/examples/gallery.json missing" >&2
  exit 1
}
[[ "$(readlink "$DEBROOT/usr/bin/scarpa-ui")" == "../lib/scarpa/bin/scarpa-ui" ]] || {
  echo "deb layout check failed: /usr/bin/scarpa-ui symlink target is not ../lib/scarpa/bin/scarpa-ui" >&2
  exit 1
}
grep -qx 'Exec=/usr/lib/scarpa/bin/scarpa-ui %F' "$DEBROOT/usr/share/applications/scarpa.desktop" || {
  echo "deb layout check failed: desktop Exec is not /usr/lib/scarpa/bin/scarpa-ui %F" >&2
  exit 1
}

cat > "$DEBROOT/usr/share/doc/scarpa/copyright" <<'EOF'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Scarpa
Source: https://github.com/anirudhravipati/scarpa

Files: *
License: Apache-2.0
EOF

cat > "$DEBROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
# Payload lives in /usr/lib/scarpa/bin (updater Layout::FlatBin root /usr/lib/scarpa).
BIN="/usr/lib/scarpa/bin"
if [ -x "$BIN/scarpa-ui" ]; then
  for b in scarpa-ui scarpa-loop scarpa-speech scarpa-bridge scarpa-relay scarpa-agent scarpa-update; do
    if [ -x "$BIN/$b" ]; then
      ln -sf "../lib/scarpa/bin/$b" "/usr/bin/$b"
    fi
  done
fi
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications || true
fi
exit 0
EOF
chmod 755 "$DEBROOT/DEBIAN/postinst"
cat > "$DEBROOT/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
# Remove /usr/bin links only when they still point into the /usr/lib/scarpa/bin payload.
for b in scarpa-ui scarpa-loop scarpa-speech scarpa-bridge scarpa-relay scarpa-agent scarpa-update; do
  if [ -L "/usr/bin/$b" ]; then
    target="$(readlink "/usr/bin/$b" || true)"
    case "$target" in
      ../lib/scarpa/bin/"$b"|/usr/lib/scarpa/bin/"$b") rm -f "/usr/bin/$b" ;;
    esac
  fi
done
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications || true
fi
exit 0
EOF
chmod 755 "$DEBROOT/DEBIAN/postrm"

INSTALLED_SIZE="$(du -sk "$DEBROOT/usr" | cut -f1)"
cat > "$DEBROOT/DEBIAN/control" <<EOF
Package: scarpa
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6 (>= 2.34), libgcc-s1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-cursor0, libx11-6, libxcb1, libvulkan1 | libgl1, libfontconfig1, libfreetype6
Recommends: mesa-vulkan-drivers | libgl1-mesa-dri
Maintainer: Scarpa maintainers <maintainers@scarpa.invalid>
Description: Scarpa paper-loop drafting shell
 Autonomous paper to computable 2D plan loop: exact plan core, drafting UI,
 agent and phone relay. Ships scarpa-ui, scarpa-loop, scarpa-speech,
 scarpa-bridge, scarpa-relay, scarpa-agent and the on-demand updater.
EOF

DEB="$DIST/scarpa_${VERSION}_${DEB_ARCH}.deb"
rm -f "$DEB"
dpkg-deb --build --root-owner-group "$DEBROOT" "$DEB" >/dev/null
echo "wrote $DEB"

rm -rf "$STAGE"

# Best-effort AppImage: only when explicitly requested and the tooling exists.
if [[ "${SCARPA_BUILD_APPIMAGE:-0}" == "1" ]]; then
  bash "$SCRIPT_DIR/appimage.sh" "$VERSION" "$PAYLOAD" "$DIST" "$TARGET_ID" || true
fi
exit 0
