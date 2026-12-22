#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
INSTALL_DIR="$DATA_HOME/sklad"
DESKTOP_DIR="$DATA_HOME/applications"
ICON_DIR="$DATA_HOME/icons/hicolor/128x128/apps"

SERVER_BIN="${1:-$ROOT/release/sklad}"
DESKTOP_BIN="${2:-$ROOT/release/sklad-desktop}"
if [[ ! -x "$DESKTOP_BIN" && -x "$ROOT/apps/desktop/src-tauri/target/release/sklad-desktop" ]]; then
  DESKTOP_BIN="$ROOT/apps/desktop/src-tauri/target/release/sklad-desktop"
fi

if [[ ! -x "$SERVER_BIN" ]]; then
  echo "Не найден серверный бинарник: $SERVER_BIN" >&2
  exit 1
fi
if [[ ! -x "$DESKTOP_BIN" ]]; then
  echo "Не найден desktop-бинарник: $DESKTOP_BIN" >&2
  exit 1
fi

install -d "$INSTALL_DIR" "$DESKTOP_DIR" "$ICON_DIR"
install -m 755 "$SERVER_BIN" "$INSTALL_DIR/sklad"
install -m 755 "$DESKTOP_BIN" "$INSTALL_DIR/sklad-desktop"

if [[ -f "$ROOT/release/.env" && ! -f "$INSTALL_DIR/.env" ]]; then
  install -m 600 "$ROOT/release/.env" "$INSTALL_DIR/.env"
elif [[ -f "$ROOT/.env" && ! -f "$INSTALL_DIR/.env" ]]; then
  install -m 600 "$ROOT/.env" "$INSTALL_DIR/.env"
fi

if [[ -f "$ROOT/apps/desktop/src-tauri/icons/128x128.png" ]]; then
  install -m 644 "$ROOT/apps/desktop/src-tauri/icons/128x128.png" "$ICON_DIR/sklad.png"
fi

DESKTOP_FILE="$DESKTOP_DIR/ru.boryan.sklad.desktop"
cat > "$DESKTOP_FILE" <<DESKTOP
[Desktop Entry]
Type=Application
Version=1.0
Name=SKLAD
Name[ru]=СКЛАД
Comment=Warehouse and sales accounting
Comment[ru]=Складской учёт и продажи
Exec="$INSTALL_DIR/sklad-desktop"
Icon=sklad
Terminal=false
Categories=Office;Finance;
StartupNotify=true
StartupWMClass=sklad-desktop
DESKTOP
chmod 644 "$DESKTOP_FILE"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$DATA_HOME/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "SKLAD установлен:"
echo "  приложение: $INSTALL_DIR/sklad-desktop"
echo "  сервер:     $INSTALL_DIR/sklad"
echo "  ярлык:      $DESKTOP_FILE"
echo "Запуск: из меню приложений «СКЛАД» или командой $INSTALL_DIR/sklad-desktop"
