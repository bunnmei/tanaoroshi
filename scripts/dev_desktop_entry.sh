#!/usr/bin/env bash
# 開発中（npm run tauri dev）のウィンドウにも Tanaoroshi のアイコンを出す。
#
# Wayland（KDE / GNOME）では、ウィンドウのアイコンは「アプリの ID と同じ名前の .desktop ファイル」から決まる。
# Tauri はアプリの ID に実行ファイル名（tanaoroshi）を使い、deb / rpm には同じ名前で .desktop が入るので
# インストール版は問題ない。開発版は .desktop が無いので既定のアイコンになる。
# そこで、メニューには出さない（NoDisplay）.desktop とアイコンを自分のホームに置く。
#
#   scripts/dev_desktop_entry.sh           入れる
#   scripts/dev_desktop_entry.sh --remove  取り除く
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"
DESKTOP="$APPS/tanaoroshi.desktop"

refresh() {
  command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
  command -v update-desktop-database >/dev/null && update-desktop-database "$APPS" >/dev/null 2>&1 || true
  command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$ICONS" >/dev/null 2>&1 || true
}

if [ "${1:-}" = "--remove" ]; then
  rm -f "$DESKTOP" "$ICONS/scalable/apps/tanaoroshi.svg" "$ICONS/256x256/apps/tanaoroshi.png" "$ICONS/128x128/apps/tanaoroshi.png"
  refresh
  echo "取り除きました"
  exit 0
fi

mkdir -p "$APPS" "$ICONS/scalable/apps" "$ICONS/256x256/apps" "$ICONS/128x128/apps"
cp "$ROOT/src-tauri/icons/icon.svg" "$ICONS/scalable/apps/tanaoroshi.svg"
cp "$ROOT/src-tauri/icons/128x128@2x.png" "$ICONS/256x256/apps/tanaoroshi.png"
cp "$ROOT/src-tauri/icons/128x128.png" "$ICONS/128x128/apps/tanaoroshi.png"
cat > "$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Tanaoroshi (dev)
Comment=開発版のウィンドウにアイコンを出すためのもの（scripts/dev_desktop_entry.sh）
Exec=$ROOT/target/debug/tanaoroshi
Icon=tanaoroshi
StartupWMClass=tanaoroshi
NoDisplay=true
Terminal=false
EOF
refresh
echo "入れました: $DESKTOP"
echo "開いている Tanaoroshi は、閉じて起動し直すとアイコンが変わります。"
