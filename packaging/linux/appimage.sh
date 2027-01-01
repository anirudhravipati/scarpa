#!/usr/bin/env bash
# Best-effort AppImage recipe for Scarpa on Linux x64 and Linux arm64.
#
# AppImage self-update semantics are explicitly out of scope (see
# docs/paper-loop/install-update.md); tarball and .deb installs use the updater
# directory layout. This recipe is a convenience wrapper for the staged payload.
#
# Usage: appimage.sh <version> <payload_dir> <dist_dir> [target|arch]
#   defaults to $SCARPA_TARGET_ID or linux-x64; accepts the same values as package.sh.
#
# Requirements:
#   appimagetool on PATH (or APPIMAGETOOL=/path/to/appimagetool)
#   an icon: SCARPA_APPIMAGE_ICON=/path/to/scarpa.png (or set SCARPA_APPIMAGE_ICON_SKIP=1)
# Optional:
#   SCARPA_APPIMAGE_OUT  output path (default <dist>/Scarpa-<ver>-<target>.AppImage)
set -euo pipefail

VERSION="${1:-${SCARPA_VERSION:?missing version}}"
PAYLOAD="${2:-${SCARPA_PAYLOAD_DIR:?missing payload dir}}"
DIST="${3:-${SCARPA_DIST_DIR:?missing dist dir}}"
TARGET_ARG="${4:-${SCARPA_TARGET_ID:-linux-x64}}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

case "$TARGET_ARG" in
  linux-x64|x64|amd64|x86_64)
    TARGET_ID="linux-x64"
    APPIMAGE_ARCH="x86_64"
    ;;
  linux-arm64|arm64|aarch64)
    TARGET_ID="linux-arm64"
    APPIMAGE_ARCH="aarch64"
    ;;
  *)
    echo "appimage: unknown target/arch '$TARGET_ARG' (expected linux-x64|amd64|x86_64 or linux-arm64|arm64|aarch64)" >&2
    exit 1
    ;;
esac

TOOL="${APPIMAGETOOL:-appimagetool}"
if ! command -v "$TOOL" >/dev/null 2>&1; then
  echo "appimage: appimagetool not found; skipping best-effort AppImage recipe" >&2
  exit 0
fi
if [[ -z "${SCARPA_APPIMAGE_ICON:-}" && "${SCARPA_APPIMAGE_ICON_SKIP:-0}" != "1" ]]; then
  echo "appimage: set SCARPA_APPIMAGE_ICON to a PNG icon (or SCARPA_APPIMAGE_ICON_SKIP=1); skipping" >&2
  exit 0
fi

STAGE="$DIST/.package-appimage"
rm -rf "$STAGE"
APPDIR="$STAGE/Scarpa.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib/scarpa/bin" "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/mime/packages" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
cp -a "$PAYLOAD/." "$APPDIR/usr/lib/scarpa/bin/"
chmod 755 "$APPDIR/usr/lib/scarpa/bin"/scarpa-* 2>/dev/null || true
for bin in scarpa-ui scarpa-loop scarpa-speech scarpa-bridge scarpa-relay scarpa-agent scarpa-update; do
  if [[ -f "$APPDIR/usr/lib/scarpa/bin/$bin" ]]; then
    ln -sf "../lib/scarpa/bin/$bin" "$APPDIR/usr/bin/$bin"
  fi
done
install -m 644 "$SCRIPT_DIR/scarpa.desktop" "$APPDIR/usr/share/applications/scarpa.desktop"
install -m 644 "$SCRIPT_DIR/scarpa.xml" "$APPDIR/usr/share/mime/packages/scarpa.xml"
cp "$APPDIR/usr/share/applications/scarpa.desktop" "$APPDIR/scarpa.desktop"
if [[ -n "${SCARPA_APPIMAGE_ICON:-}" ]]; then
  install -m 644 "$SCARPA_APPIMAGE_ICON" "$APPDIR/scarpa.png"
  install -m 644 "$SCARPA_APPIMAGE_ICON" "$APPDIR/usr/share/icons/hicolor/256x256/apps/scarpa.png"
fi
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/lib/scarpa/bin/scarpa-ui" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

OUT="${SCARPA_APPIMAGE_OUT:-$DIST/Scarpa-${VERSION}-${TARGET_ID}.AppImage}"
ARCH="${APPIMAGE_ARCH}" "$TOOL" "$APPDIR" "$OUT"
echo "wrote $OUT"
rm -rf "$STAGE"
exit 0
