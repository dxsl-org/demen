#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_SRC="${SCRIPT_DIR}/demen"
if [[ ! -x "$BIN_SRC" ]]; then
  echo "Khong tim thay file thuc thi: $BIN_SRC" >&2
  exit 1
fi

BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
MIME_DIR="${HOME}/.local/share/mime/packages"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$MIME_DIR" "$ICON_DIR"

install -m 0755 "$BIN_SRC" "$BIN_DIR/demen"
install -m 0644 "${SCRIPT_DIR}/demen.svg" "$ICON_DIR/demen.svg"
install -m 0644 "${SCRIPT_DIR}/demen-mime.xml" "$MIME_DIR/demen.xml"

sed "s|^Exec=demen|Exec=${BIN_DIR}/demen|" "${SCRIPT_DIR}/demen.desktop" > "${APP_DIR}/demen.desktop"
chmod 0644 "${APP_DIR}/demen.desktop"

if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database "${HOME}/.local/share/mime" || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" || true
fi

echo "Da cai Demen vao ${BIN_DIR}/demen va lien ket duoi .demen cho user hien tai."
