#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
WIN_PKG_DIR="${REPO_ROOT}/packaging/windows"

VERSION=""
ARCH=""
SKIP_BUILD=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      VERSION="$2"
      shift 2
      ;;
    --arch)
      ARCH="$2"
      shift 2
      ;;
    --skip-build)
      SKIP_BUILD=true
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [[ -z "$VERSION" ]]; then
  VERSION="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)"/\1/p' "${REPO_ROOT}/Cargo.toml" | head -n 1)"
fi
if [[ -z "$VERSION" ]]; then
  echo "Could not determine workspace version from Cargo.toml" >&2
  exit 1
fi

if [[ -z "$ARCH" ]]; then
  case "$(uname -m)" in
    arm64|aarch64) ARCH="arm64" ;;
    x86_64|amd64) ARCH="x86_64" ;;
    *) ARCH="$(uname -m)" ;;
  esac
fi

echo "Packaging Demen v${VERSION} for macOS (${ARCH})..."

if [[ "$SKIP_BUILD" != "true" ]]; then
  (cd "$REPO_ROOT" && cargo build --release --locked -p dw-ui --bin demen)
fi

BIN_PATH="${REPO_ROOT}/target/release/demen"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Release binary not found or not executable: $BIN_PATH" >&2
  exit 1
fi

DIST_DIR="${REPO_ROOT}/dist"
mkdir -p "$DIST_DIR"

WORK_DIR="${DIST_DIR}/macos-stage-${VERSION}-${ARCH}"
rm -rf "$WORK_DIR"
APP_BUNDLE="${WORK_DIR}/Demen.app"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources"

install -m 0755 "$BIN_PATH" "${APP_BUNDLE}/Contents/MacOS/demen"
sed "s/@VERSION@/${VERSION}/g" "${SCRIPT_DIR}/Info.plist.in" > "${APP_BUNDLE}/Contents/Info.plist"
if command -v plutil >/dev/null 2>&1; then
  plutil -lint "${APP_BUNDLE}/Contents/Info.plist"
fi

install -m 0644 "${SCRIPT_DIR}/Demen.icns" "${APP_BUNDLE}/Contents/Resources/Demen.icns"
install -m 0644 "${WIN_PKG_DIR}/mau-bao-cao.demen" "${APP_BUNDLE}/Contents/Resources/mau-bao-cao.demen"
install -m 0644 "${SCRIPT_DIR}/README-portable.txt" "${APP_BUNDLE}/Contents/Resources/README.txt"
install -m 0644 "${REPO_ROOT}/LICENSE-MIT" "${APP_BUNDLE}/Contents/Resources/LICENSE-MIT"
install -m 0644 "${REPO_ROOT}/THIRD_PARTY_NOTICES.md" "${APP_BUNDLE}/Contents/Resources/THIRD_PARTY_NOTICES.md"

if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP_BUNDLE"
fi

# 1. Portable .zip (keeps macOS resource/app metadata via ditto)
PORTABLE_NAME="Demen-Portable-${VERSION}-macos-${ARCH}"
PORTABLE_STAGE="${WORK_DIR}/${PORTABLE_NAME}"
mkdir -p "$PORTABLE_STAGE"
cp -R "$APP_BUNDLE" "${PORTABLE_STAGE}/Demen.app"
install -m 0644 "${SCRIPT_DIR}/README-portable.txt" "${PORTABLE_STAGE}/README.txt"
install -m 0644 "${WIN_PKG_DIR}/mau-bao-cao.demen" "${PORTABLE_STAGE}/mau-bao-cao.demen"
install -m 0644 "${REPO_ROOT}/LICENSE-MIT" "${PORTABLE_STAGE}/LICENSE-MIT"
install -m 0644 "${REPO_ROOT}/THIRD_PARTY_NOTICES.md" "${PORTABLE_STAGE}/THIRD_PARTY_NOTICES.md"

ZIP_PATH="${DIST_DIR}/${PORTABLE_NAME}.zip"
rm -f "$ZIP_PATH"
ditto -c -k --sequesterRsrc --keepParent "$PORTABLE_STAGE" "$ZIP_PATH"
echo "Created macOS portable archive: $ZIP_PATH"

# 2. Disk image .dmg installer
DMG_STAGE="${WORK_DIR}/dmg-root"
mkdir -p "$DMG_STAGE"
cp -R "$APP_BUNDLE" "${DMG_STAGE}/Demen.app"
ln -s /Applications "${DMG_STAGE}/Applications"
install -m 0644 "${WIN_PKG_DIR}/mau-bao-cao.demen" "${DMG_STAGE}/mau-bao-cao.demen"
install -m 0644 "${SCRIPT_DIR}/README-portable.txt" "${DMG_STAGE}/README.txt"

DMG_PATH="${DIST_DIR}/Demen-${VERSION}-macos-${ARCH}.dmg"
rm -f "$DMG_PATH"
hdiutil create -volname "Demen ${VERSION}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_PATH"
echo "Created macOS DMG: $DMG_PATH"

rm -rf "$WORK_DIR"

# 3. SHA256SUMS
SUM_PATH="${DIST_DIR}/SHA256SUMS-macos-${ARCH}.txt"
(
  cd "$DIST_DIR"
  shasum -a 256 "$(basename "$ZIP_PATH")" "$(basename "$DMG_PATH")" > "$(basename "$SUM_PATH")"
)
echo "Generated checksums: $SUM_PATH"
