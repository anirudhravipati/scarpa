#!/usr/bin/env bash
# Package a staged macOS arm64 payload into:
#   - Scarpa.app/ (Contents/MacOS flat shipped binaries, Contents/Resources/examples/)
#   - scarpa-<ver>-macos-arm64.tar.gz  (contains Scarpa.app/)
#   - Scarpa-<ver>-macos-arm64.dmg     (hdiutil)
#
# Optional 4th arg / SCARPA_MACOS_SETUP_HELPER: path to the native Rust setup helper
# (Scarpa-Setup-<ver>-macos-arm64) to include in the DMG root beside Scarpa.app. The
# tar.gz update archive stays Scarpa.app-only (updater Layout::MacApp).
#
# Optional signing/notarization hooks (environment only; unsigned dev builds otherwise):
#   SCARPA_MACOS_SIGN_IDENTITY            codesign identity (Developer ID Application: ...)
#   SCARPA_MACOS_NOTARY_PROFILE           notarytool keychain profile
#     or SCARPA_MACOS_NOTARY_APPLE_ID + SCARPA_MACOS_NOTARY_TEAM_ID + SCARPA_MACOS_NOTARY_PASSWORD
set -euo pipefail

VERSION="${1:-${SCARPA_VERSION:?missing version}}"
PAYLOAD="${2:-${SCARPA_PAYLOAD_DIR:?missing payload dir}}"
DIST="${3:-${SCARPA_DIST_DIR:?missing dist dir}}"
SETUP_HELPER="${4:-${SCARPA_MACOS_SETUP_HELPER:-}}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="${SCARPA_ROOT:-$(cd "$SCRIPT_DIR/../.." && pwd)}"

[[ -f "$PAYLOAD/scarpa-ui" && -f "$PAYLOAD/scarpa-loop" ]] || {
  echo "payload missing scarpa-ui or scarpa-loop: $PAYLOAD" >&2
  exit 1
}
[[ -f "$PAYLOAD/examples/gallery.json" ]] || {
  echo "payload missing examples/gallery.json: $PAYLOAD" >&2
  exit 1
}
command -v hdiutil >/dev/null 2>&1 || { echo "hdiutil not found (macOS required)" >&2; exit 1; }

mkdir -p "$DIST"
STAGE="$DIST/.package-macos"
rm -rf "$STAGE"
APP="$STAGE/Scarpa.app"
MACOS="$APP/Contents/MacOS"
RESOURCES="$APP/Contents/Resources"
EXAMPLES="$RESOURCES/examples"
mkdir -p "$MACOS" "$EXAMPLES"

# Flat shipped binaries inside Contents/MacOS (shipped layout: flat in one directory).
shopt -s nullglob
for f in "$PAYLOAD"/*; do
  if [[ -f "$f" ]]; then
    cp -p "$f" "$MACOS/$(basename "$f")"
    chmod 755 "$MACOS/$(basename "$f")"
  fi
done
shopt -u nullglob

# Examples live in Contents/Resources/examples/.
cp -R "$PAYLOAD/examples/." "$EXAMPLES/"

# Info.plist with version from VERSION and .scarpa document type.
sed "s/@VERSION@/${VERSION}/g" "$SCRIPT_DIR/Info.plist.in" > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Optional Developer ID signing (only when the environment names an identity).
if [[ -n "${SCARPA_MACOS_SIGN_IDENTITY:-}" ]]; then
  echo "macOS signing: codesign with SCARPA_MACOS_SIGN_IDENTITY"
  codesign --force --deep --options runtime --timestamp --sign "$SCARPA_MACOS_SIGN_IDENTITY" "$APP"
else
  echo "macOS signing: unsigned dev build (set SCARPA_MACOS_SIGN_IDENTITY to codesign)"
fi

TARBALL="$DIST/scarpa-${VERSION}-macos-arm64.tar.gz"
rm -f "$TARBALL"
# Archive contains Scarpa.app/ at its root, matching updater Layout::MacApp
# (install root holds Scarpa.app/ with Contents/MacOS/scarpa-ui).
tar -C "$STAGE" -czf "$TARBALL" Scarpa.app
tar_listing="$(tar -tzf "$TARBALL")"
for required in \
  "Scarpa.app/Contents/Info.plist" \
  "Scarpa.app/Contents/MacOS/scarpa-ui" \
  "Scarpa.app/Contents/Resources/examples/gallery.json"; do
  if ! grep -qx "$required" <<< "$tar_listing"; then
    echo "macOS archive layout check failed: missing '$required' at Scarpa.app root" >&2
    exit 1
  fi
done
echo "wrote $TARBALL"

DMG="$DIST/Scarpa-${VERSION}-macos-arm64.dmg"
DMG_ROOT="$STAGE/dmg"
rm -rf "$DMG_ROOT" "$DMG"
mkdir -p "$DMG_ROOT"
cp -R "$APP" "$DMG_ROOT/Scarpa.app"
ln -s /Applications "$DMG_ROOT/Applications"
if [[ -n "$SETUP_HELPER" ]]; then
  [[ -f "$SETUP_HELPER" ]] || {
    echo "macOS setup helper not found: $SETUP_HELPER" >&2
    exit 1
  }
  helper_name="$(basename "$SETUP_HELPER")"
  cp -p "$SETUP_HELPER" "$DMG_ROOT/$helper_name"
  chmod 755 "$DMG_ROOT/$helper_name"
  echo "macOS DMG includes native setup helper: $helper_name"
fi
hdiutil create -volname "Scarpa ${VERSION}" -srcfolder "$DMG_ROOT" -ov -format UDZO "$DMG" >/dev/null
echo "wrote $DMG"

# Optional notarization (only when environment credentials are supplied).
if [[ -n "${SCARPA_MACOS_NOTARY_PROFILE:-}" ]]; then
  echo "macOS notarization: notarytool submit (keychain profile)"
  xcrun notarytool submit "$DMG" --keychain-profile "$SCARPA_MACOS_NOTARY_PROFILE" --wait
  xcrun stapler staple "$DMG"
elif [[ -n "${SCARPA_MACOS_NOTARY_APPLE_ID:-}" && -n "${SCARPA_MACOS_NOTARY_TEAM_ID:-}" && -n "${SCARPA_MACOS_NOTARY_PASSWORD:-}" ]]; then
  echo "macOS notarization: notarytool submit (apple id)"
  xcrun notarytool submit "$DMG" --apple-id "$SCARPA_MACOS_NOTARY_APPLE_ID" \
    --team-id "$SCARPA_MACOS_NOTARY_TEAM_ID" --password "$SCARPA_MACOS_NOTARY_PASSWORD" --wait
  xcrun stapler staple "$DMG"
else
  echo "macOS notarization: skipped (set SCARPA_MACOS_NOTARY_PROFILE or notary Apple ID env vars)"
fi

# Keep the staged app out of the release artifact directory.
rm -rf "$STAGE"
exit 0
