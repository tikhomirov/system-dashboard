//! Чтение системных счётчиков из /proc и sysfs.
//!
//! Функции разбора (`parse_*`) чистые: получают текст, возвращают значение.
//! Это позволяет покрыть их юнит-тестами без реальных файлов /proc.

use std::fs;
use std::thread;
use std::time::Duration;

use crate::util::percent;

/// Счётчики времени ЦП из /proc/stat (в тиках ядра).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    /// idle + iowait
    pub idle: u64,
    /// сумма полей user..steal
    pub total: u64,
}

/// Оперативная память и swap.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    /// `None`, если swap отсутствует (total = 0).
    pub swap_used_percent: Option<f64>,
}

impl MemoryInfo {
    fn empty() -> Self {
        MemoryInfo {
            total_bytes: 0,
            used_bytes: 0,
            used_percent: 0.0,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            swap_used_percent: None,
        }
    }
}

/// Разбор агрегированной строки `cpu` из /proc/stat.
///
/// Поля: user nice system idle iowait irq softirq steal [guest guest_nice].
/// guest/guest_nice уже учтены в user, поэтому суммируем только первые восемь.
pub fn parse_cpu_stat(content: &str) -> Option<CpuTimes> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("cpu ") {
            let nums: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .take(8)
                .collect();
            if nums.len() < 4 {
                return None;
            }
            // Сложение с проверкой: битые счётчики из /proc не должны
            // переводить значение по кругу (паника в debug, мусор в release).
            let idle = nums[3].checked_add(nums.get(4).copied().unwrap_or(0));
            let total = nums
                .iter()
                .fold(Some(0u64), |acc, x| acc.and_then(|a| a.checked_add(*x)));
            let (Some(idle), Some(total)) = (idle, total) else {
                return None;
            };
            return Some(CpuTimes { idle, total });
        }
    }
    None
}

/// Загрузка ЦП за интервал между двумя замерами.
pub fn usage_percent(prev: CpuTimes, cur: CpuTimes) -> Option<f64> {
    let dt = cur.total.saturating_sub(prev.total);
    if dt == 0 {
        return None;
    }
    let di = cur.idle.saturating_sub(prev.idle).min(dt);
    Some(((dt - di) as f64 / dt as f64) * 100.0)
}

pub fn read_cpu_times() -> Option<CpuTimes> {
    fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|s| parse_cpu_stat(&s))
}

/// Два замера /proc/stat с интервалом `window`.
pub fn sample_cpu_usage(window: Duration) -> Option<f64> {
    let first = read_cpu_times()?;
    thread::sleep(window);
    let second = read_cpu_times()?;
    usage_percent(first, second)
}

/// Число процессорных ядер по /proc/cpuinfo.
pub fn read_core_count() -> usize {
    if let Ok(content) = fs::read_to_string("/proc/cpuinfo") {
        let n = content
            .lines()
            .filter(|l| l.starts_with("processor"))
            .count();
        if n > 0 {
            return n;
        }
    }
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

fn is_cpu_dir(name: &str) -> bool {
    match name.strip_prefix("cpu") {
        Some(suffix) => !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

/// Средняя частота процессора по всем ядрам, в МГц.
///
/// Основной источник — `scaling_cur_freq` (кГц) из cpufreq; запасной —
/// строки `cpu MHz` в /proc/cpuinfo.
pub fn read_frequency_mhz() -> Option<f64> {
    let mut sum = 0.0f64;
    let mut count = 0u32;
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !is_cpu_dir(&name) {
                continue;
            }
            let path = format!(
                "/sys/devices/system/cpu/{}/cpufreq/scaling_cur_freq",
                name
            );
            if let Ok(value) = fs::read_to_string(path) {
                if let Ok(khz) = value.trim().parse::<f64>() {
                    sum += khz / 1000.0;
                    count += 1;
                }
            }
        }
    }
    if count > 0 {
        return Some(sum / count as f64);
    }

    if let Ok(content) = fs::read_to_string("/proc/cpuinfo") {
        let mut sum = 0.0f64;
        let mut count = 0u32;
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("cpu MHz") {
                if let Some(value) = rest.split(':').nth(1) {
                    if let Ok(mhz) = value.trim().parse::<f64>() {
                        sum += mhz;
                        count += 1;
                    }
                }
            }
        }
        if count > 0 {
            return Some(sum / count as f64);
        }
    }
    None
}

/// Средние значения загрузки (1, 5 и 15 минут) из /proc/loadavg.
pub fn read_loadavg() -> (Option<f64>, Option<f64>, Option<f64>) {
    let parsed = fs::read_to_string("/proc/loadavg").ok().and_then(|s| {
        let nums: Vec<f64> = s
            .split_whitespace()
            .filter_map(|t| t.parse().ok())
            .take(3)
            .collect();
        if nums.len() == 3 {
            Some((Some(nums[0]), Some(nums[1]), Some(nums[2])))
        } else {
            None
        }
    });
    parsed.unwrap_or((None, None, None))
}

/// Время работы системы в секундах.
pub fn read_uptime_seconds() -> Option<u64> {
    let content = fs::read_to_string("/proc/uptime").ok()?;
    let first = content.split_whitespace().next()?;
    let seconds: f64 = first.parse().ok()?;
    if seconds.is_finite() && seconds >= 0.0 {
        Some(seconds.floor() as u64)
    } else {
        None
    }
}

/// ОЗУ и swap из /proc/meminfo.
pub fn read_memory() -> MemoryInfo {
    match fs::read_to_string("/proc/meminfo") {
        Ok(content) => parse_meminfo(&content),
        Err(_) => MemoryInfo::empty(),
    }
}

/// Разбор /proc/meminfo. Занятая память = MemTotal - MemAvailable
/// (современная формула, совпадает с колонкой available у `free`).
pub fn parse_meminfo(content: &str) -> MemoryInfo {
    let mut total_kb: Option<u64> = None;
    let mut available_kb: Option<u64> = None;
    let mut free_kb: Option<u64> = None;
    let mut swap_total_kb: Option<u64> = None;
    let mut swap_free_kb: Option<u64> = None;

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let (Some(key), Some(value)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(key) = key.strip_suffix(':') else {
            continue;
        };
        let Ok(value) = value.parse::<u64>() else {
            continue;
        };
        match key {
            "MemTotal" => total_kb = Some(value),
            "MemAvailable" => available_kb = Some(value),
            "MemFree" => free_kb = Some(value),
            "SwapTotal" => swap_total_kb = Some(value),
            "SwapFree" => swap_free_kb = Some(value),
            _ => {}
        }
    }

    let Some(total_kb) = total_kb else {
        return MemoryInfo::empty();
    };

    let used_kb = total_kb.saturating_sub(available_kb.or(free_kb).unwrap_or(0));
    let swap_total = swap_total_kb.unwrap_or(0);
    let swap_used = swap_total.saturating_sub(swap_free_kb.unwrap_or(0));
    let swap_percent = if swap_total > 0 {
        Some(percent(swap_used, swap_total))
    } else {
        None
    };

    // Перевод КиБ в байты с проверкой переполнения: аномальное значение из
    // /proc отбрасывается в пустую структуру, а не заворачивается по кругу.
    let kb_to_bytes = |kb: u64| kb.checked_mul(1024);
    let (Some(total_bytes), Some(used_bytes)) =
        (kb_to_bytes(total_kb), kb_to_bytes(used_kb))
    else {
        return MemoryInfo::empty();
    };
    let (Some(swap_total_bytes), Some(swap_used_bytes)) =
        (kb_to_bytes(swap_total), kb_to_bytes(swap_used))
    else {
        return MemoryInfo::empty();
    };

    MemoryInfo {
        total_bytes,
        used_bytes,
        used_percent: percent(used_kb, total_kb),
        swap_total_bytes,
        swap_used_bytes,
        swap_used_percent: swap_percent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cpu_stat_line() {
        let content = "cpu  19348412 14350330 7700254 295967567 302554 0 257325 0 0 0\ncpu0 1101710 413773 499019 18824472 17739 0 90324 0 0 0\n";
        let times = parse_cpu_stat(content).expect("строка cpu должна разбираться");
        // idle = 295967567 + 302554
        assert_eq!(times.idle, 296270121);
        let expected_total = 19348412 + 14350330 + 7700254 + 295967567 + 302554 + 0 + 257325 + 0;
        assert_eq!(times.total, expected_total);
    }

    #[test]
    fn cpu_stat_ignores_per_core_lines() {
        let content = "cpu0 1 2 3 4\ncpu  10 0 0 90 0 0 0 0\n";
        let times = parse_cpu_stat(content).expect("должна браться агрегированная строка");
        assert_eq!(times.idle, 90);
        assert_eq!(times.total, 100);
    }

    #[test]
    fn usage_between_two_samples() {
        let prev = CpuTimes { idle: 100, total: 200 };
        // dt = 200, di = 80 => загрузка 60 %
        let cur = CpuTimes { idle: 180, total: 400 };
        let usage = usage_percent(prev, cur).expect("загрузка должна считаться");
        assert!((usage - 60.0).abs() < 0.001, "неожиданная загрузка: {}", usage);
    }

    #[test]
    fn usage_none_when_no_time_passed() {
        let t = CpuTimes { idle: 10, total: 100 };
        assert!(usage_percent(t, t).is_none());
    }

    #[test]
    fn cpu_stat_rejects_overflowing_counters() {
        // Счётчик около u64::MAX: сумма полей переполняется — строка
        // должна отбрасываться, а не заворачиваться по кругу.
        let content = format!("cpu  {} 1 1 1 0 0 0 0\n", u64::MAX);
        assert!(parse_cpu_stat(&content).is_none());
    }

    #[test]
    fn parses_meminfo_fixture() {
        let content = "\
MemTotal:       32241568 kB
MemFree:         1777488 kB
MemAvailable:   10934192 kB
Buffers:          232720 kB
Cached:         9688900 kB
SwapCached:        27548 kB
SwapTotal:       4718584 kB
SwapFree:        1000052 kB
Zswap:                 0 kB
";
        let mem = parse_meminfo(content);
        assert_eq!(mem.total_bytes, 32241568 * 1024);
        assert_eq!(mem.used_bytes, (32241568 - 10934192) * 1024);
        assert!(mem.used_percent > 65.0 && mem.used_percent < 67.0);
        assert_eq!(mem.swap_total_bytes, 4718584 * 1024);
        assert_eq!(mem.swap_used_bytes, (4718584 - 1000052) * 1024);
        let swap_percent = mem.swap_used_percent.expect("swap должен быть");
        assert!(swap_percent > 78.0 && swap_percent < 79.0);
    }

    #[test]
    fn meminfo_without_swap() {
        let content = "MemTotal:       1000 kB\nMemAvailable:    500 kB\n";
        let mem = parse_meminfo(content);
        assert_eq!(mem.swap_total_bytes, 0);
        assert_eq!(mem.swap_used_bytes, 0);
        assert_eq!(mem.swap_used_percent, None);
    }

    #[test]
    fn meminfo_falls_back_to_free() {
        // Старое ядро без MemAvailable.
        let content = "MemTotal:       1000 kB\nMemFree:         400 kB\n";
        let mem = parse_meminfo(content);
        assert_eq!(mem.used_bytes, 600 * 1024);
    }

    #[test]
    fn meminfo_rejects_overflowing_values() {
        // Аномальный MemTotal: перевод КиБ в байты переполняется —
        // возвращаем пустую структуру, а не завёрнутое значение.
        let content = format!("MemTotal:       {} kB\nMemAvailable:    0 kB\n", u64::MAX);
        let mem = parse_meminfo(&content);
        assert_eq!(mem, MemoryInfo::empty());
    }

    #[test]
    fn loadavg_parses_first_three() {
        // Проверяем только разбор; файл читаем опционально.
        let line = "0.90 0.95 1.04 4/4166 586453";
        let nums: Vec<f64> = line
            .split_whitespace()
            .filter_map(|t| t.parse().ok())
            .take(3)
            .collect();
        assert_eq!(nums, vec![0.90, 0.95, 1.04]);
    }
}