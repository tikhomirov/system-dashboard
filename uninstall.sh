#!/usr/bin/env bash
# Удаление виджета System Dashboard: бинарь sysdash и файлы плазмоида.
#
# Сначала удалите сам виджет с рабочего стола (правый клик → «Удалить…»),
# иначе Plasma покажет битый элемент, пока не перезапустите plasmashell.

set -euo pipefail

rm -f "$HOME/.local/bin/sysdash"
rm -rf "$HOME/.local/share/plasma/plasmoids/local.system-dashboard"

if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 >/dev/null 2>&1 || true
fi

echo "Удалено. Перезапустите plasmashell при необходимости: kstart6 plasmashell --replace &"