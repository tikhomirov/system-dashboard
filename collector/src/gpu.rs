//! Видеокарты и их видеопамять.
//!
//! Источники:
//! - NVIDIA — утилита `nvidia-smi` (её нет — карточка просто не появится);
//! - AMD — sysfs драйвера amdgpu (`mem_info_vram_total/used`), читаются без root.
//!
//! Маркетинговое имя карты AMD берём из `lspci`, чтобы не завести таблицу
//! PCI-идентификаторов; если lspci нет — используем запасное имя.

use std::fs;
use std::path::PathBuf;

use crate::util::percent;

/// Видеокарта в том виде, в каком она попадает в JSON-снимок.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuInfo {
    pub name: String,
    pub vram_total_bytes: u64,
    pub vram_used_bytes: u64,
    pub vram_used_percent: f64,
}

/// Карта AMD, найденная в /sys/class/drm до получения имени.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmdCard {
    /// PCI-адрес с доменом, например `0000:06:00.0`.
    pub slot: String,
    pub vram_total_bytes: u64,
    pub vram_used_bytes: u64,
}

/// Искать карты с драйвером amdgpu в /sys/class/drm.
pub fn scan_amdgpu_cards() -> Vec<AmdCard> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return out;
    };

    // Сортировка по имени даёт детерминированный порядок card1, card2, ...
    let mut cards: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if is_drm_card(&name) {
                Some((name, entry.path()))
            } else {
                None
            }
        })
        .collect();
    cards.sort_by(|a, b| a.0.cmp(&b.0));

    for (_name, path) in cards {
        // Драйвер должен быть amdgpu: у NVIDIA-карт в drm он nvidia,
        // они обрабатываются через nvidia-smi.
        let driver_is_amdgpu = fs::read_link(path.join("device/driver"))
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
            .is_some_and(|f| f == "amdgpu");
        if !driver_is_amdgpu {
            continue;
        }

        let Some(total) = read_u64_file(path.join("device/mem_info_vram_total")) else {
            continue;
        };
        let Some(used) = read_u64_file(path.join("device/mem_info_vram_used")) else {
            continue;
        };
        let slot = fs::read_link(path.join("device"))
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
            .unwrap_or_default();

        out.push(AmdCard {
            slot,
            vram_total_bytes: total,
            vram_used_bytes: used,
        });
    }
    out
}

/// Собрать список видеокарт из всех источников.
pub fn collect(
    nvidia_stdout: Option<&str>,
    amd_cards: &[AmdCard],
    lspci_stdout: Option<&str>,
) -> Vec<GpuInfo> {
    let mut out = Vec::new();

    if let Some(stdout) = nvidia_stdout {
        for line in stdout.lines() {
            if let Some(gpu) = parse_nvidia_line(line) {
                out.push(gpu);
            }
        }
    }

    for card in amd_cards {
        let name = lspci_stdout
            .and_then(|stdout| lspci_name_for_slot(stdout, &card.slot))
            .unwrap_or_else(|| "AMD GPU".to_string());
        out.push(GpuInfo {
            name,
            vram_total_bytes: card.vram_total_bytes,
            vram_used_bytes: card.vram_used_bytes,
            vram_used_percent: percent(card.vram_used_bytes, card.vram_total_bytes),
        });
    }

    out
}

/// Разбор строки `nvidia-smi --query-gpu=name,memory.used,memory.total
/// --format=csv,noheader,nounits` (значения в МиБ).
///
/// Имя карты может содержать запятые, поэтому числовые поля берём с конца.
pub fn parse_nvidia_line(line: &str) -> Option<GpuInfo> {
    let parts: Vec<&str> = line.split(',').map(|p| p.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    let total_mib: u64 = parts[parts.len() - 1].parse().ok()?;
    let used_mib: u64 = parts[parts.len() - 2].parse().ok()?;
    let name = parts[..parts.len() - 2].join(", ");
    if name.is_empty() || total_mib == 0 {
        return None;
    }
    let total_bytes = mib_to_bytes(total_mib)?;
    let used_bytes = mib_to_bytes(used_mib)?;
    Some(GpuInfo {
        name,
        vram_total_bytes: total_bytes,
        vram_used_bytes: used_bytes,
        vram_used_percent: percent(used_mib, total_mib),
    })
}

/// МиБ → байты; `None` при переполнении (строчка с абсурдным числом
/// отбрасывается, а не переводит значение по кругу).
fn mib_to_bytes(mib: u64) -> Option<u64> {
    mib.checked_mul(1024)?.checked_mul(1024)
}

/// Имя устройства из вывода `lspci -nn` по PCI-адресу слота.
///
/// `slot` — адрес с доменом (`0000:06:00.0`), lspci печатает его без домена.
pub fn lspci_name_for_slot(stdout: &str, slot: &str) -> Option<String> {
    let short_slot = slot.split_once(':').map_or(slot, |(_, rest)| rest);
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix(short_slot).filter(|r| r.starts_with(' ')) {
            return clean_lspci_name(rest);
        }
    }
    None
}

/// Превращает остаток строки lspci после класса устройства в читаемое имя.
///
/// Пример: `VGA compatible controller [0300]: Advanced Micro Devices, Inc.
/// [AMD/ATI] Cezanne [Radeon Vega Series / Radeon Vega Mobile Series]
/// [1002:1638] (rev c5)` → `Radeon Vega Series / Radeon Vega Mobile Series`.
fn clean_lspci_name(rest: &str) -> Option<String> {
    // Отрезаем часть с классом устройства: всё до первого "]: ".
    let after_class = rest.split_once("]: ").map_or(rest, |(_, r)| r);
    let mut s = after_class.trim();

    // Снимаем хвостовой "(rev a1)", если он там есть.
    if s.ends_with(')') {
        if let Some(i) = s.rfind('(') {
            if s[i..].starts_with("(rev") {
                s = &s[..i];
            }
        }
    }
    s = s.trim_end();

    // Снимаем хвостовой "[1002:1638]" (vendor:device).
    if s.ends_with(']') {
        if let Some(open) = s.rfind('[') {
            let inner = &s[open + 1..s.len() - 1];
            let looks_like_ids = !inner.is_empty()
                && inner.contains(':')
                && inner.chars().all(|c| c == ':' || c.is_ascii_hexdigit());
            if looks_like_ids {
                s = &s[..open];
            }
        }
    }
    s = s.trim();

    // Из «Vendor Model [Маркетинговое имя]» предпочитаем маркетинговое имя.
    if s.ends_with(']') {
        if let Some(open) = s.rfind('[') {
            let candidate = s[open + 1..s.len() - 1].trim();
            if !candidate.is_empty() {
                return Some(candidate.to_string());
            }
        }
    }

    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

/// Только каталоги вида `cardN` (без разъёмов card1-DP-1 и т.п.).
fn is_drm_card(name: &str) -> bool {
    match name.strip_prefix("card") {
        Some(suffix) => !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

fn read_u64_file(path: PathBuf) -> Option<u64> {
    let content = fs::read_to_string(path).ok()?;
    content.trim().parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nvidia_line() {
        let gpu = parse_nvidia_line("NVIDIA GeForce RTX 3060 Laptop GPU, 1555, 6144")
            .expect("строка должна разбираться");
        assert_eq!(gpu.name, "NVIDIA GeForce RTX 3060 Laptop GPU");
        assert_eq!(gpu.vram_total_bytes, 6144 * 1024 * 1024);
        assert_eq!(gpu.vram_used_bytes, 1555 * 1024 * 1024);
        assert!(gpu.vram_used_percent > 25.0 && gpu.vram_used_percent < 26.0);
    }

    #[test]
    fn parses_nvidia_line_with_comma_in_name() {
        // Имя с запятой: числовые поля всё равно берутся с конца.
        let gpu = parse_nvidia_line("GPU, Inc. Super Card, 100, 200").expect("разбор");
        assert_eq!(gpu.name, "GPU, Inc. Super Card");
        assert_eq!(gpu.vram_used_bytes, 100 * 1024 * 1024);
        assert_eq!(gpu.vram_total_bytes, 200 * 1024 * 1024);
    }

    #[test]
    fn rejects_broken_nvidia_lines() {
        assert!(parse_nvidia_line("").is_none());
        assert!(parse_nvidia_line("name, 100").is_none());
        assert!(parse_nvidia_line("name, abc, 100").is_none());
        assert!(parse_nvidia_line("name, 100, 0").is_none());
    }

    #[test]
    fn rejects_overflowing_nvidia_values() {
        // Абсурдные числа парсятся как u64, но перевод в байты переполняется:
        // такая строка должна отбрасываться, а не считать переполненный объём.
        assert!(parse_nvidia_line("Card, 18446744073709551615, 18446744073709551615").is_none());
        assert!(parse_nvidia_line("Card, 1, 18446744073709551615").is_none());
    }

    #[test]
    fn lspci_name_for_amd_slot() {
        let stdout = "01:00.0 VGA compatible controller [0300]: NVIDIA Corporation GA106M [GeForce RTX 3060 Mobile / Max-Q] [10de:2520] (rev a1)\n\
06:00.0 VGA compatible controller [0300]: Advanced Micro Devices, Inc. [AMD/ATI] Cezanne [Radeon Vega Series / Radeon Vega Mobile Series] [1002:1638] (rev c5)\n";
        let name = lspci_name_for_slot(stdout, "0000:06:00.0").expect("имя должно найтись");
        assert_eq!(name, "Radeon Vega Series / Radeon Vega Mobile Series");
    }

    #[test]
    fn lspci_name_for_nvidia_slot() {
        let stdout = "01:00.0 VGA compatible controller [0300]: NVIDIA Corporation GA106M [GeForce RTX 3060 Mobile / Max-Q] [10de:2520] (rev a1)\n";
        let name = lspci_name_for_slot(stdout, "0000:01:00.0").expect("имя должно найтись");
        assert_eq!(name, "GeForce RTX 3060 Mobile / Max-Q");
    }

    #[test]
    fn lspci_missing_slot_gives_none() {
        let stdout = "06:00.0 VGA compatible controller [0300]: Some Card [1002:1638]\n";
        assert!(lspci_name_for_slot(stdout, "0000:99:00.0").is_none());
    }

    #[test]
    fn drm_card_pattern() {
        assert!(is_drm_card("card1"));
        assert!(is_drm_card("card12"));
        assert!(!is_drm_card("card"));
        assert!(!is_drm_card("card1-DP-1"));
        assert!(!is_drm_card("card2-eDP-2"));
        assert!(!is_drm_card("renderD128"));
    }
}