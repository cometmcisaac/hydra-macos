#!/usr/bin/env bash
# Release build of Hydra for macOS: assembles Hydra.app (the `hydra` binary,
# the torrent bridge dylib it loads through @loader_path, and 7zz beside it,
# where the app looks for its sidecars), ad-hoc signs it and zips it with
# ditto (which keeps the bundle and its resource fork intact).
#
# Ad-hoc signing is mandatory, not cosmetic: the app is unsigned (no
# Developer ID), and an unsigned Mach-O that was relinked or stripped still
# needs a valid signature to launch. Users clear the quarantine with
# `xattr -cr /Applications/Hydra.app`.
#
# Usage: tools/package/package-macos.sh [--out <dir>] [--skip-build] [--debug]
#
# HYDRA_MACOS_APP_NAME / HYDRA_MACOS_BUNDLE_ID override the bundle's name and
# identifier (defaults: Hydra / gg.hydralauncher.hydra, the production
# identity), e.g. to install a test build beside the shipped app:
#   HYDRA_MACOS_APP_NAME="Hydra v5" HYDRA_MACOS_BUNDLE_ID=gg.hydralauncher.hydra.v5 \
#     tools/package/package-macos.sh --out /tmp/hydra-v5-pkg
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
OUT="$REPO/target/package"
TARGET="${CARGO_TARGET_DIR:-$REPO/target}"
SKIP_BUILD=0
PROFILE=release

while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --debug) PROFILE=debug; shift ;;
    *) echo "unknown argument: $1" >&2; exit 1 ;;
  esac
done

VERSION=$(tr -d '[:space:]' < "$REPO/VERSION")
[ -n "$VERSION" ] || VERSION="0.0.0"
APP_NAME="${HYDRA_MACOS_APP_NAME:-Hydra}"
BUNDLE_ID="${HYDRA_MACOS_BUNDLE_ID:-gg.hydralauncher.hydra}"

# The API, auth and checkout URLs are baked in at build time (hydra-core's
# build script reads them from the environment or a .env). Upstream's CI
# supplies them from repository variables; a build without them ships an
# empty base URL and every API request fails with a reqwest "builder
# error" (achievements sync, leaderboards, cloud saves, ...). The
# production hosts are public config, not secrets, so default them here;
# any preset value (CI vars included) still wins.
export MAIN_VITE_API_URL="${MAIN_VITE_API_URL:-https://api.hydralauncher.gg}"
export MAIN_VITE_AUTH_URL="${MAIN_VITE_AUTH_URL:-https://auth.hydralauncher.gg}"
export MAIN_VITE_CHECKOUT_URL="${MAIN_VITE_CHECKOUT_URL:-https://checkout.hydralauncher.gg}"

if [ "$SKIP_BUILD" -eq 0 ]; then
  if [ "$PROFILE" = "release" ]; then
    cargo build --release --locked -p hydra-gpui --manifest-path "$REPO/Cargo.toml"
  else
    cargo build --locked -p hydra-gpui --manifest-path "$REPO/Cargo.toml"
  fi
fi

EXE="$TARGET/$PROFILE/hydra"
[ -x "$EXE" ] || { echo "no executable at $EXE (build first or drop --skip-build)" >&2; exit 1; }
DYLIB="$TARGET/$PROFILE/libhydra_torrent_bridge.dylib"
[ -f "$DYLIB" ] || { echo "no torrent bridge dylib at $DYLIB" >&2; exit 1; }

APP="$OUT/$APP_NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp "$EXE" "$APP/Contents/MacOS/hydra"
cp "$DYLIB" "$APP/Contents/MacOS/libhydra_torrent_bridge.dylib"
cp "$REPO/binaries/7zz" "$APP/Contents/MacOS/7zz"
chmod +x "$APP/Contents/MacOS/7zz"
cp "$REPO/packaging/macos/icon.icns" "$APP/Contents/Resources/icon.icns"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>$APP_NAME</string>
  <key>CFBundleExecutable</key>
  <string>hydra</string>
  <key>CFBundleIconFile</key>
  <string>icon</string>
  <key>CFBundleIdentifier</key>
  <string>$BUNDLE_ID</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>$APP_NAME</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$VERSION</string>
  <key>CFBundleVersion</key>
  <string>$VERSION</string>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key>
      <string>$BUNDLE_ID</string>
      <key>CFBundleURLSchemes</key>
      <array>
        <string>hydralauncher</string>
      </array>
    </dict>
  </array>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

codesign --force --deep --sign - "$APP"

ZIP="$OUT/$APP_NAME-$VERSION-arm64.zip"
rm -f "$ZIP"
(cd "$OUT" && ditto -c -k --keepParent "$APP_NAME.app" "$(basename "$ZIP")")

echo "App: $APP"
echo "Zip: $ZIP"
