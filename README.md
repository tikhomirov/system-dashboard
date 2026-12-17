# System Dashboard — виджет-дашборд для KDE Plasma 6

Виджет рабочего стола, показывающий состояние системы:

- **Процессор**: загрузка (%), частота, температура, средняя загрузка (1/5/15 мин),
  график загрузки в реальном времени;
- **Память**: занято/всего (ОЗУ и swap), график занятости ОЗУ;
- **Видеопамять**: по каждой видеокарте — занято/всего и процент;
- **Диски**: для каждого смонтированного раздела — занято/всего, свободно, процент.

![System Dashboard — плитки ЦП, памяти, видеопамяти и дисков](screenshots/system-dashboard.png)

## Архитектура

Гибрид: вся логика сбора данных — на Rust, QML только отображает.

```
┌─────────────────────────────┐        JSON в stdout         ┌──────────────────────────┐
│ collector/ (бинарь sysdash) │ ───────────────────────────► │ local.system-dashboard   │
│ /proc, /sys, df, nvidia-smi │   один снимок раз ~0.5–0.6 с │ (QML, Plasma 6)          │
│ юнит-тесты на парсеры       │   запуск каждые 1000 мс      │ executable data engine   │
└─────────────────────────────┘                              └──────────────────────────┘
```

- `collector/` — Rust-крейт без внешних зависимостей. Читает `/proc/stat`,
  `/proc/meminfo`, `/proc/loadavg`, `/proc/uptime`, `/proc/cpuinfo`,
  `/sys/class/hwmon` (температура ЦП: k10temp/coretemp), `/sys/class/drm`
  (видеопамять AMD amdgpu), запускает `nvidia-smi` (NVIDIA), `lspci`
  (имя карты AMD), `df` (диски). Печатает один JSON-снимок и выходит.
- `local.system-dashboard/` — плазмоид. `FullRepresentation.qml` запускает
  `$HOME/.local/bin/sysdash` через `Plasma5Support.DataSource` (engine
  `executable`, интервал 1000 мс), разбирает JSON с обработкой ошибок и
  строит карточки; графики истории — `org.kde.quickcharts`.
- Парсеры покрыты юнит-тестами на реальных фикстурах вывода (`cargo test`).

## Схема JSON (v1)

```json
{
  "schema_version": 1,
  "generated_at": 1765958400,
  "uptime_seconds": 123456,
  "cpu": {
    "core_count": 16,
    "usage_percent": 12.5,
    "frequency_mhz": 2877.9,
    "load1": 0.9, "load5": 0.95, "load15": 1.04,
    "temperature_c": 63.8
  },
  "memory": {
    "total_bytes": 33015365632,
    "used_bytes": 21813948416,
    "used_percent": 66.1,
    "swap_total_bytes": 4831828992,
    "swap_used_bytes": 3813015552,
    "swap_used_percent": 78.9
  },
  "gpus": [
    {
      "name": "NVIDIA GeForce RTX 3060 Laptop GPU",
      "vram_total_bytes": 6442450944,
      "vram_used_bytes": 1630547968,
      "vram_used_percent": 25.3
    }
  ],
  "disks": [
    {
      "target": "/",
      "fstype": "ext4",
      "size_bytes": 250584948736,
      "used_bytes": 94407786496,
      "avail_bytes": 143373574144,
      "used_percent": 37.7
    }
  ]
}
```

Пропуски датчиков передаются как `null` (например, температура без
поддерживаемого чипа hwmon, swap при его отсутствии); QML такие значения
скрывает.

## Установка

Требуется: KDE Plasma 6, Rust (cargo), опционально `nvidia-smi` и `lspci`.

```bash
./install.sh
```

Скрипт соберёт коллектор, поставит бинарь в `~/.local/bin/sysdash`,
плазмоид в `~/.local/share/plasma/plasmoids/` и обновит кэш KPackage.
Затем: правый клик по рабочему столу → «Добавить виджет…» →
**System Dashboard**.

## Удаление

```bash
./uninstall.sh
```

Сначала удалите виджет с рабочего стола, потом запускайте скрипт.

## Разработка

```bash
cd collector
cargo test          # юнит-тесты парсеров
cargo run           # запустить коллектор и увидеть JSON
```

Проверить вывод коллектора на живой системе:

```bash
~/.local/bin/sysdash | python3 -m json.tool
```

После правок QML перезапустите plasmashell (`kstart6 plasmashell --replace &`)
или выключите и включите виджет.
