//! Температура процессора из /sys/class/hwmon.
//!
//! ksystemstats не отдаёт датчики самого процессора (k10temp/coretemp),
//! поэтому читаем sysfs напрямую и выбираем датчик ЦП по приоритету.

use std::fs;

/// Один датчик температуры, прочитанный из hwmon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwmonReading {
    /// Имя чипа из файла `name` (k10temp, coretemp, nvme, ...).
    pub chip: String,
    /// Имя датчика: `temp1`, `temp2`, ...
    pub sensor: String,
    /// Подпись из `tempN_label`, если есть (Tctl, Tdie, Package id 0, ...).
    pub label: Option<String>,
    /// Значение в миллиградусах Цельсия.
    pub millis: i64,
}

/// Читает все датчики температуры со всех чипов hwmon.
pub fn read_all() -> Vec<HwmonReading> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return out;
    };

    for entry in entries.flatten() {
        let dir_name = entry.file_name().to_string_lossy().to_string();
        if !is_hwmon_dir(&dir_name) {
            continue;
        }
        let path = entry.path();
        let chip = fs::read_to_string(path.join("name"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        let Ok(temp_files) = fs::read_dir(&path) else {
            continue;
        };
        for file in temp_files.flatten() {
            let file_name = file.file_name().to_string_lossy().to_string();
            // Нас интересуют только файлы tempN_input.
            let Some(index) = file_name
                .strip_prefix("temp")
                .and_then(|rest| rest.strip_suffix("_input"))
            else {
                continue;
            };
            if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let Ok(value) = fs::read_to_string(path.join(&file_name)) else {
                continue;
            };
            let Ok(millis) = value.trim().parse::<i64>() else {
                continue;
            };
            let sensor = format!("temp{}", index);
            let label = fs::read_to_string(path.join(format!("{}_label", sensor)))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            out.push(HwmonReading {
                chip: chip.clone(),
                sensor,
                label,
                millis,
            });
        }
    }
    out
}

fn is_hwmon_dir(name: &str) -> bool {
    match name.strip_prefix("hwmon") {
        Some(suffix) => !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

/// Выбор датчика температуры процессора по приоритету:
///
/// 1. k10temp с подписью Tctl или Tdie (AMD);
/// 2. k10temp temp1 (AMD, без подписи);
/// 3. coretemp с подписью «Package ...» (Intel);
/// 4. coretemp temp1 (Intel, без подписи).
///
/// Возвращает температуру в градусах Цельсия или `None`, если подходящего
/// датчика нет (виджет в этом случае скрывает строку температуры).
pub fn pick_cpu_temperature(readings: &[HwmonReading]) -> Option<f64> {
    let reading = readings
        .iter()
        .find(|r| r.chip == "k10temp" && matches!(r.label.as_deref(), Some("Tctl") | Some("Tdie")))
        .or_else(|| readings.iter().find(|r| r.chip == "k10temp" && r.sensor == "temp1"))
        .or_else(|| {
            readings.iter().find(|r| {
                r.chip == "coretemp"
                    && r.label
                        .as_deref()
                        .is_some_and(|l| l.starts_with("Package"))
            })
        })
        .or_else(|| readings.iter().find(|r| r.chip == "coretemp" && r.sensor == "temp1"))?;
    Some(reading.millis as f64 / 1000.0)
}

/// Прочитать температуру процессора в градусах Цельсия.
pub fn read_cpu_temperature_c() -> Option<f64> {
    pick_cpu_temperature(&read_all())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(chip: &str, sensor: &str, label: Option<&str>, millis: i64) -> HwmonReading {
        HwmonReading {
            chip: chip.to_string(),
            sensor: sensor.to_string(),
            label: label.map(|s| s.to_string()),
            millis,
        }
    }

    #[test]
    fn prefers_k10temp_tctl() {
        let readings = vec![
            reading("nvme", "temp1", Some("Composite"), 42850),
            reading("k10temp", "temp1", Some("Tctl"), 59500),
            reading("acpitz", "temp1", None, 59000),
        ];
        assert_eq!(pick_cpu_temperature(&readings), Some(59.5));
    }

    #[test]
    fn k10temp_tdie_after_tctl() {
        // Если Tctl нет, берём Tdie.
        let readings = vec![reading("k10temp", "temp2", Some("Tdie"), 58000)];
        assert_eq!(pick_cpu_temperature(&readings), Some(58.0));
    }

    #[test]
    fn k10temp_temp1_without_label() {
        let readings = vec![reading("k10temp", "temp1", None, 61250)];
        assert_eq!(pick_cpu_temperature(&readings), Some(61.25));
    }

    #[test]
    fn coretemp_package_fallback() {
        let readings = vec![
            reading("nvme", "temp1", Some("Composite"), 42850),
            reading("coretemp", "temp2", Some("Package id 0"), 55500),
            reading("coretemp", "temp1", Some("core_0"), 50000),
        ];
        assert_eq!(pick_cpu_temperature(&readings), Some(55.5));
    }

    #[test]
    fn coretemp_temp1_last_resort() {
        let readings = vec![reading("coretemp", "temp1", None, 48000)];
        assert_eq!(pick_cpu_temperature(&readings), Some(48.0));
    }

    #[test]
    fn no_cpu_chip_gives_none() {
        // На системе нет ни k10temp, ни coretemp — температура скрыта.
        let readings = vec![
            reading("nvme", "temp1", Some("Composite"), 42850),
            reading("acpitz", "temp1", None, 59000),
            reading("BAT0", "temp1", None, 31000),
        ];
        assert_eq!(pick_cpu_temperature(&readings), None);
    }

    #[test]
    fn hwmon_dir_pattern() {
        assert!(is_hwmon_dir("hwmon6"));
        assert!(!is_hwmon_dir("hwmon"));
        assert!(!is_hwmon_dir("hwmonX"));
        assert!(!is_hwmon_dir("i2c-0"));
    }
}