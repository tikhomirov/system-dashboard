//! sysdash — сборщик системных метрик для плазмоида System Dashboard.
//!
//! Печатает один JSON-снимок в stdout и завершается с кодом 0.
//! Плазмоид запускает бинарь каждые 1000 мс через executable data engine.
//!
//! Внешних зависимостей нет: всё читается из /proc, /sys и стандартных
//! утилит (df, nvidia-smi, lspci). Команды запускаются в отдельных потоках
//! с общим дедлайном, чтобы зависшая утилита не блокировала вывод снимка.

mod disk;
mod gpu;
mod hwmon;
mod json;
mod procfs;
mod util;

use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::disk::parse_df;
use crate::gpu::{collect as collect_gpus, scan_amdgpu_cards};
use crate::procfs::{read_memory, sample_cpu_usage};

/// Общий дедлайн на все внешние команды после окна выборки ЦП.
const COMMAND_DEADLINE: Duration = Duration::from_secs(4);

/// Окно выборки загрузки ЦП (два замера /proc/stat).
const CPU_SAMPLE_WINDOW: Duration = Duration::from_millis(500);

/// Запускает команду в фоне; результат придёт по каналу или таймаут.
fn spawn_command(program: &str, args: &[&str]) -> mpsc::Receiver<Option<String>> {
    let (tx, rx) = mpsc::channel();
    let program = program.to_string();
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    thread::spawn(move || {
        let result = Command::new(&program)
            .args(&args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
        // Получатель мог отвалииться по таймауту — игнорируем ошибку отправки.
        let _ = tx.send(result);
    });
    rx
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn main() {
    // Внешние команды стартуем первыми: они идут параллельно с окном
    // выборки ЦП и почти всегда успевают раньше него.
    let nvidia_rx = spawn_command(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ],
    );
    let lspci_rx = spawn_command("lspci", &["-nn"]);
    let df_rx = spawn_command("df", &["-B1", "-l", "--output=fstype,size,used,avail,target"]);

    // Окно выборки ЦП: 500 мс между двумя замерами счётчиков /proc/stat.
    let cpu_usage = sample_cpu_usage(CPU_SAMPLE_WINDOW);

    // Статические и мгновенные источники.
    let memory = read_memory();
    let core_count = procfs::read_core_count();
    let frequency_mhz = procfs::read_frequency_mhz();
    let (load1, load5, load15) = procfs::read_loadavg();
    let uptime_seconds = procfs::read_uptime_seconds();
    let temperature_c = hwmon::read_cpu_temperature_c();

    // Забираем результаты команд с общим дедлайном.
    let deadline = Instant::now() + COMMAND_DEADLINE;
    let recv = |rx: &mpsc::Receiver<Option<String>>| -> Option<String> {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        rx.recv_timeout(deadline - now).ok().flatten()
    };

    let nvidia_stdout = recv(&nvidia_rx);
    let lspci_stdout = recv(&lspci_rx);
    let df_stdout = recv(&df_rx);

    let amd_cards = scan_amdgpu_cards();
    let gpus = collect_gpus(nvidia_stdout.as_deref(), &amd_cards, lspci_stdout.as_deref());
    let disks = df_stdout.as_deref().map(parse_df).unwrap_or_default();

    println!("{}", build_snapshot_json(&Snapshot {
        uptime_seconds,
        cpu_usage,
        core_count,
        frequency_mhz,
        load1,
        load5,
        load15,
        temperature_c,
        memory,
        gpus,
        disks,
    }));

    // Если какая-то команда зависла, её поток всё ещё жив; явный выход
    // не даёт процессу ждать его завершения.
    std::process::exit(0);
}

/// Всё, что попало в снимок.
struct Snapshot {
    uptime_seconds: Option<u64>,
    cpu_usage: Option<f64>,
    core_count: usize,
    frequency_mhz: Option<f64>,
    load1: Option<f64>,
    load5: Option<f64>,
    load15: Option<f64>,
    temperature_c: Option<f64>,
    memory: procfs::MemoryInfo,
    gpus: Vec<gpu::GpuInfo>,
    disks: Vec<disk::DiskInfo>,
}

/// Собирает JSON-снимок по схеме v1 (см. README).
fn build_snapshot_json(s: &Snapshot) -> String {
    let mut out = String::with_capacity(2048);
    out.push('{');
    out.push_str("\"schema_version\":1,");
    out.push_str(&format!("\"generated_at\":{},", unix_seconds()));
    out.push_str(&format!(
        "\"uptime_seconds\":{},",
        json::opt_u64(s.uptime_seconds)
    ));

    // ЦП
    out.push_str("\"cpu\":{");
    out.push_str(&format!("\"core_count\":{},", s.core_count));
    out.push_str(&format!(
        "\"usage_percent\":{},",
        json::opt_f64(s.cpu_usage)
    ));
    out.push_str(&format!(
        "\"frequency_mhz\":{},",
        json::opt_f64(s.frequency_mhz)
    ));
    out.push_str(&format!("\"load1\":{},", json::opt_f64_2(s.load1)));
    out.push_str(&format!("\"load5\":{},", json::opt_f64_2(s.load5)));
    out.push_str(&format!(
        "\"load15\":{},",
        json::opt_f64_2(s.load15)
    ));
    out.push_str(&format!(
        "\"temperature_c\":{}",
        json::opt_f64(s.temperature_c)
    ));
    out.push_str("},");

    // ОЗУ и swap
    let m = &s.memory;
    out.push_str("\"memory\":{");
    out.push_str(&format!("\"total_bytes\":{},", json::u64_num(m.total_bytes)));
    out.push_str(&format!(
        "\"used_bytes\":{},",
        json::u64_num(m.used_bytes)
    ));
    out.push_str(&format!(
        "\"used_percent\":{},",
        json::f64_num(m.used_percent)
    ));
    out.push_str(&format!(
        "\"swap_total_bytes\":{},",
        json::u64_num(m.swap_total_bytes)
    ));
    out.push_str(&format!(
        "\"swap_used_bytes\":{},",
        json::u64_num(m.swap_used_bytes)
    ));
    out.push_str(&format!(
        "\"swap_used_percent\":{}",
        match m.swap_used_percent {
            Some(p) => json::f64_num(p),
            None => "null".to_string(),
        }
    ));
    out.push_str("},");

    // Видеокарты
    out.push_str("\"gpus\":[");
    for (i, g) in s.gpus.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("{{\"name\":\"{}\",", json::escape(&g.name)));
        out.push_str(&format!(
            "\"vram_total_bytes\":{},",
            json::u64_num(g.vram_total_bytes)
        ));
        out.push_str(&format!(
            "\"vram_used_bytes\":{},",
            json::u64_num(g.vram_used_bytes)
        ));
        out.push_str(&format!(
            "\"vram_used_percent\":{}",
            json::f64_num(g.vram_used_percent)
        ));
        out.push('}');
    }
    out.push_str("],");

    // Диски
    out.push_str("\"disks\":[");
    for (i, d) in s.disks.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("{{\"target\":\"{}\",", json::escape(&d.target)));
        out.push_str(&format!("\"fstype\":\"{}\",", json::escape(&d.fstype)));
        out.push_str(&format!(
            "\"size_bytes\":{},",
            json::u64_num(d.size_bytes)
        ));
        out.push_str(&format!(
            "\"used_bytes\":{},",
            json::u64_num(d.used_bytes)
        ));
        out.push_str(&format!(
            "\"avail_bytes\":{},",
            json::u64_num(d.avail_bytes)
        ));
        out.push_str(&format!(
            "\"used_percent\":{}",
            json::f64_num(d.used_percent)
        ));
        out.push('}');
    }
    out.push_str("]}");

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::percent;

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            uptime_seconds: Some(3607),
            cpu_usage: Some(12.5),
            core_count: 16,
            frequency_mhz: Some(2877.9),
            load1: Some(0.9),
            load5: Some(0.95),
            load15: Some(1.04),
            temperature_c: Some(63.8),
            memory: procfs::MemoryInfo {
                total_bytes: 33015365632,
                used_bytes: 21813948416,
                used_percent: 66.07,
                swap_total_bytes: 4831828992,
                swap_used_bytes: 3813015552,
                swap_used_percent: Some(78.91),
            },
            gpus: vec![gpu::GpuInfo {
                name: "NVIDIA GeForce RTX 3060 Laptop GPU".to_string(),
                vram_total_bytes: 6144 * 1024 * 1024,
                vram_used_bytes: 1555 * 1024 * 1024,
                vram_used_percent: percent(1555, 6144),
            }],
            disks: vec![disk::DiskInfo {
                target: "/".to_string(),
                fstype: "ext4".to_string(),
                size_bytes: 250584948736,
                used_bytes: 94407786496,
                avail_bytes: 143373574144,
                used_percent: 37.67,
            }],
        }
    }

    #[test]
    fn snapshot_contains_required_keys() {
        let json = build_snapshot_json(&sample_snapshot());
        for key in [
            "\"schema_version\":1",
            "\"generated_at\":",
            "\"uptime_seconds\":3607",
            "\"core_count\":16",
            "\"usage_percent\":12.5",
            "\"frequency_mhz\":2877.9",
            "\"load1\":0.90,",
            "\"load5\":0.95,",
            "\"load15\":1.04,",
            "\"temperature_c\":63.8",
            "\"total_bytes\":33015365632",
            "\"used_percent\":66.1",
            "\"swap_used_percent\":78.9",
            "\"vram_total_bytes\":6442450944",
            "\"vram_used_percent\":",
            "\"target\":\"/\"",
            "\"fstype\":\"ext4\"",
            "\"size_bytes\":250584948736",
            "\"avail_bytes\":143373574144",
        ] {
            assert!(json.contains(key), "в JSON нет ключа {}: {}", key, json);
        }
    }

    #[test]
    fn null_values_are_rendered() {
        let mut s = sample_snapshot();
        s.temperature_c = None;
        s.frequency_mhz = None;
        s.cpu_usage = None;
        s.uptime_seconds = None;
        s.gpus.clear();
        s.disks.clear();
        let json = build_snapshot_json(&s);
        assert!(json.contains("\"temperature_c\":null"));
        assert!(json.contains("\"frequency_mhz\":null"));
        assert!(json.contains("\"usage_percent\":null"));
        assert!(json.contains("\"uptime_seconds\":null"));
        assert!(json.contains("\"gpus\":[]"));
        assert!(json.contains("\"disks\":[]"));
    }

    #[test]
    fn strings_are_escaped() {
        let mut s = sample_snapshot();
        s.gpus[0].name = "Card \"X\", y".to_string();
        s.disks[0].target = "/mnt/disk\"1".to_string();
        let json = build_snapshot_json(&s);
        assert!(json.contains("Card \\\"X\\\", y"));
        assert!(json.contains("/mnt/disk\\\"1"));
    }
}