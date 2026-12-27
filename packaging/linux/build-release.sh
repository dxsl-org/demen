#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
WIN_PKG_DIR="${REPO_ROOT}/packaging/windows"

VERSION=""
SKIP_BUILD=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      VERSION="$2"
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

ARCH="$(uname -m)"
DEB_ARCH="amd64"
case "$ARCH" in
  x86_64|amd64)
    ARCH="x86_64"
    DEB_ARCH="amd64"
    ;;
  aarch64|arm64)
    ARCH="aarch64"
    DEB_ARCH="arm64"
    ;;
esac

echo "Packaging Demen v${VERSION} for Linux (${ARCH})..."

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

# 1. Portable tar.gz
PORTABLE_NAME="Demen-Portable-${VERSION}-linux-${ARCH}"
STAGE_DIR="${DIST_DIR}/${PORTABLE_NAME}"
rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR"

install -m 0755 "$BIN_PATH" "${STAGE_DIR}/demen"
printf 'portable\n' > "${STAGE_DIR}/portable.flag"
install -m 0644 "${SCRIPT_DIR}/README-portable.txt" "${STAGE_DIR}/README.txt"
install -m 0644 "${WIN_PKG_DIR}/mau-bao-cao.demen" "${STAGE_DIR}/mau-bao-cao.demen"
install -m 0755 "${SCRIPT_DIR}/install-user.sh" "${STAGE_DIR}/install-user.sh"
install -m 0644 "${SCRIPT_DIR}/demen.desktop" "${STAGE_DIR}/demen.desktop"
install -m 0644 "${SCRIPT_DIR}/demen-mime.xml" "${STAGE_DIR}/demen-mime.xml"
install -m 0644 "${SCRIPT_DIR}/demen.svg" "${STAGE_DIR}/demen.svg"
install -m 0644 "${REPO_ROOT}/LICENSE-MIT" "${STAGE_DIR}/LICENSE-MIT"
install -m 0644 "${REPO_ROOT}/THIRD_PARTY_NOTICES.md" "${STAGE_DIR}/THIRD_PARTY_NOTICES.md"

TAR_PATH="${DIST_DIR}/${PORTABLE_NAME}.tar.gz"
tar -C "$DIST_DIR" -czf "$TAR_PATH" "$PORTABLE_NAME"
rm -rf "$STAGE_DIR"
echo "Created portable archive: $TAR_PATH"

# 2. Debian / Ubuntu .deb package (when dpkg-deb is installed)
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_ROOT="${DIST_DIR}/deb-root-${VERSION}"
  rm -rf "$DEB_ROOT"
  mkdir -p \
    "${DEB_ROOT}/DEBIAN" \
    "${DEB_ROOT}/usr/bin" \
    "${DEB_ROOT}/usr/share/applications" \
    "${DEB_ROOT}/usr/share/mime/packages" \
    "${DEB_ROOT}/usr/share/icons/hicolor/scalable/apps" \
    "${DEB_ROOT}/usr/share/doc/demen"

  install -m 0755 "$BIN_PATH" "${DEB_ROOT}/usr/bin/demen"
  install -m 0644 "${SCRIPT_DIR}/demen.desktop" "${DEB_ROOT}/usr/share/applications/demen.desktop"
  install -m 0644 "${SCRIPT_DIR}/demen-mime.xml" "${DEB_ROOT}/usr/share/mime/packages/demen.xml"
  install -m 0644 "${SCRIPT_DIR}/demen.svg" "${DEB_ROOT}/usr/share/icons/hicolor/scalable/apps/demen.svg"
  install -m 0644 "${WIN_PKG_DIR}/mau-bao-cao.demen" "${DEB_ROOT}/usr/share/doc/demen/mau-bao-cao.demen"
  install -m 0644 "${REPO_ROOT}/README.md" "${DEB_ROOT}/usr/share/doc/demen/README.md"
  install -m 0644 "${REPO_ROOT}/LICENSE-MIT" "${DEB_ROOT}/usr/share/doc/demen/LICENSE-MIT"
  install -m 0644 "${REPO_ROOT}/THIRD_PARTY_NOTICES.md" "${DEB_ROOT}/usr/share/doc/demen/THIRD_PARTY_NOTICES.md"

  cat > "${DEB_ROOT}/DEBIAN/control" <<EOF
Package: demen
Version: ${VERSION}
Section: editors
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: dxsl-org <https://github.com/dxsl-org/demen>
Homepage: https://github.com/dxsl-org/demen
Depends: libc6, libfontconfig1
Recommends: xdg-desktop-portal | zenity
Description: Offline living-document office suite for .demen files
 Pure Rust + Lipos office suite unifying formatted prose, reactive DAG
 spreadsheets, LaTeX/Typst math, charts, plots, diagrams, embedded ZIP images,
 and 16:9 fullscreen slide presentations in a single .demen document.
EOF

  cat > "${DEB_ROOT}/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications || true
fi
EOF
  chmod 0755 "${DEB_ROOT}/DEBIAN/postinst"

  cat > "${DEB_ROOT}/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications || true
fi
EOF
  chmod 0755 "${DEB_ROOT}/DEBIAN/postrm"

  DEB_PATH="${DIST_DIR}/Demen-${VERSION}-linux-${DEB_ARCH}.deb"
  dpkg-deb --build --root-owner-group "$DEB_ROOT" "$DEB_PATH"
  rm -rf "$DEB_ROOT"
  echo "Created deb package: $DEB_PATH"
else
  echo "dpkg-deb not found; skipping .deb package build."
fi

# 3. SHA256SUMS
SUM_PATH="${DIST_DIR}/SHA256SUMS-linux-${ARCH}.txt"
(
  cd "$DIST_DIR"
  files=()
  for f in "Demen-Portable-${VERSION}-linux-${ARCH}.tar.gz" "Demen-${VERSION}-linux-${DEB_ARCH}.deb"; do
    [[ -f "$f" ]] && files+=("$f")
  done
  sha256sum "${files[@]}" > "$(basename "$SUM_PATH")"
)
echo "Generated checksums: $SUM_PATH"
