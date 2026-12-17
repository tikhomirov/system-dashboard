#!/usr/bin/env bash
# Установка виджета System Dashboard для KDE Plasma 6.
#
# Что делает:
#   1. Собирает Rust-коллектор sysdash (cargo build --release).
#   2. Ставит бинарь в ~/.local/bin/sysdash.
#   3. Ставит плазмоид в ~/.local/share/plasma/plasmoids/local.system-dashboard.
#   4. Обновляет кэш конфигурации KPackage (kbuildsycoca6).
#
# После установки добавьте виджет «System Dashboard» на рабочий стол
# через контекстное меню рабочего стола → «Добавить виджет…».

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
PLASMOID_DIR="$HOME/.local/share/plasma/plasmoids/local.system-dashboard"

echo "==> Сборка коллектора (cargo build --release)…"
cd "$SCRIPT_DIR/collector"
cargo build --release

echo "==> Установка бинаря sysdash в $BIN_DIR…"
mkdir -p "$BIN_DIR"
install -m 755 target/release/sysdash "$BIN_DIR/sysdash"

echo "==> Установка плазмоида в $PLASMOID_DIR…"
mkdir -p "$PLASMOID_DIR"
rm -rf "$PLASMOID_DIR/contents" "$PLASMOID_DIR/metadata.json"
cp -r "$SCRIPT_DIR/local.system-dashboard/contents" "$PLASMOID_DIR/"
cp "$SCRIPT_DIR/local.system-dashboard/metadata.json" "$PLASMOID_DIR/"

echo "==> Обновление кэша конфигурации KPackage…"
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 >/dev/null 2>&1 || true
fi

echo
echo "Готово. Добавьте виджет «System Dashboard» на рабочий стол."
echo "Проверить коллектор вручную: $BIN_DIR/sysdash"