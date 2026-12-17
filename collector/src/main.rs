//! sysdash — сборщик системных метрик для плазмоида System Dashboard.
//!
//! Печатает один JSON-снимок в stdout и завершается с кодом 0.
//! Плазмоид запускает бинарь каждые 1000 мс через executable data engine.
//!
//! Внешних зависимостей нет: всё читается из /proc, /sys и стандартных
//! утилит (df, nvidia-smi, lspci). Команды запускаются параллельно с общим
//! дедлайном: по истечении дедлайна зависший процесс убивается и осирочивается,
//! поэтому он не может пережить коллектор и не блокирует вывод снимка.

mod disk;
mod gpu;
mod hwmon;
mod json;
mod procfs;
mod util;

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::disk::parse_df;
use crate::gpu::{collect as collect_gpus, scan_amdgpu_cards};
use crate::procfs::{read_memory, sample_cpu_usage};

/// Общий дедлайн на все внешние команды после окна выборки ЦП.
const COMMAND_DEADLINE: Duration = Duration::from_secs(4);

/// Окно выборки загрузки ЦП (два замера /proc/stat).
const CPU_SAMPLE_WINDOW: Duration = Duration::from_millis(500);

/// Запущенная фоновая команда: потомок плюс канал для его stdout.
///
/// `Child` держится в главном потоке, чтобы по таймауту его можно было
/// убить и осиротить (`wait`); stdout вычитывается отдельным потоком,
/// чтобы переполнение pipe не заблокировало ни потомка, ни нас.
struct RunningCommand {
    child: Child,
    rx: mpsc::Receiver<Option<String>>,
}

/// Запускает команду в фоне; результат придёт по каналу или таймаут.
///
/// Возвращает `None`, если программу не удалось запустить (например,
/// `nvidia-smi` не установлен) — это не ошибка, метрика просто не будет.
fn spawn_command(program: &str, args: &[&str]) -> Option<RunningCommand> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        // Ограничение на вывод: защит от программы, которая льёт гигабайты.
        let result = stdout
            .by_ref()
            .take(MAX_COMMAND_OUTPUT)
            .read_to_end(&mut buf)
            .ok()
            .map(|_| String::from_utf8_lossy(&buf).into_owned());
        // Получатель мог отвалииться по таймауту — игнорируем ошибку отправки.
        let _ = tx.send(result);
    });

    Some(RunningCommand { child, rx })
}

/// Максимальный размер stdout одной команды, который мы готов читать.
const MAX_COMMAND_OUTPUT: u64 = 4 * 1024 * 1024;

/// Забирает результат команды до `deadline`.
///
/// Сначала забираем уже готовый результат через `try_recv`: медленная
/// команда не должна лишать времени остальные (иначе после исчерпания
/// дедлайна один `recv` обнуляет их все). Ждём блокирующе, только если
/// канал пуст и время ещё осталось. По таймауту процесс убивается и
/// осирочивается, чтобы не оставлять сирот.
fn collect(mut cmd: RunningCommand, deadline: Instant) -> Option<String> {
    loop {
        // Готовый результат — забираем немедленно, даже после дедлайна.
        match cmd.rx.try_recv() {
            Ok(text) => return finish(cmd, text),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                // Поток-чтенец умер, не прислав результат.
                let _ = cmd.child.wait();
                return None;
            }
        }

        let now = Instant::now();
        if now >= deadline {
            terminate(&mut cmd.child);
            return None;
        }

        match cmd.rx.recv_timeout(deadline - now) {
            Ok(text) => return finish(cmd, text),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                let _ = cmd.child.wait();
                return None;
            }
        }
    }
}

/// Возвращает stdout, только если процесс завершился успешно.
fn finish(mut cmd: RunningCommand, text: Option<String>) -> Option<String> {
    let ok = cmd.child.wait().map(|s| s.success()).unwrap_or(false);
    if ok {
        text
    } else {
        None
    }
}

/// Убивает процесс и осирочивает его (`wait`), чтобы не осталось ни
/// сироты, ни зомби.
fn terminate(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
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
    let nvidia_cmd = spawn_command(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ],
    );
    let lspci_cmd = spawn_command("lspci", &["-nn"]);
    let df_cmd = spawn_command("df", &["-B1", "-l", "--output=fstype,size,used,avail,target"]);

    // Окно выборки ЦП: 500 мс между двумя замерами счётчиков /proc/stat.
    let cpu_usage = sample_cpu_usage(CPU_SAMPLE_WINDOW);

    // Статические и мгновенные источники.
    let memory = read_memory();
    let core_count = procfs::read_core_count();
    let frequency_mhz = procfs::read_frequency_mhz();
    let (load1, load5, load15) = procfs::read_loadavg();
    let uptime_seconds = procfs::read_uptime_seconds();
    let temperature_c = hwmon::read_cpu_temperature_c();

    // Забираем результаты команд с общим дедлайном. Готовые результаты
    // достаются даже после дедлайна одной медленной команды; зависшие
    // процессы убиваются и осирочиваются в collect().
    let deadline = Instant::now() + COMMAND_DEADLINE;
    let nvidia_stdout = nvidia_cmd.and_then(|cmd| collect(cmd, deadline));
    let lspci_stdout = lspci_cmd.and_then(|cmd| collect(cmd, deadline));
    let df_stdout = df_cmd.and_then(|cmd| collect(cmd, deadline));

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

    // Все потомки к этому моменту уже осирочены или убиты в collect(),
    // сирот не остаётся. Явный выход с кодом 0 — просто гарантия чистого
    // кода возврата, даже если потоки-чтенцы ещё доживают.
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

    #[test]
    fn spawn_missing_program_gives_none() {
        assert!(spawn_command("sysdash-no-such-program", &[]).is_none());
    }

    #[test]
    fn collect_returns_stdout_of_successful_command() {
        let cmd = spawn_command("echo", &["hello"]).expect("echo должен запуститься");
        let out = collect(cmd, Instant::now() + Duration::from_secs(5));
        assert_eq!(out.as_deref(), Some("hello\n"));
    }

    #[test]
    fn collect_rejects_failed_command() {
        let cmd = spawn_command("sh", &["-c", "exit 3"]).expect("sh должен запуститься");
        let out = collect(cmd, Instant::now() + Duration::from_secs(5));
        assert_eq!(out, None);
    }

    #[test]
    fn collect_kills_and_reaps_hung_command() {
        // Процесс записывает свой PID в файл и зависает (exec sleep заменяет
        // оболочку, лишнего потомка не остаётся). После дедлайна collect
        // обязан убить процесс и осиротить его: /proc/<pid> исчезнуть.
        let pidfile = std::env::temp_dir().join(format!(
            "sysdash-hang-test-{}.pid",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&pidfile);
        let script = format!("echo $$ > '{}'; exec sleep 30", pidfile.display());
        let cmd = spawn_command("sh", &["-c", &script]).expect("sh должен запуститься");

        // Ждём, пока потомок запишет свой PID (ограниченно, чтобы тест не висел).
        let mut pid = None;
        for _ in 0..100 {
            if let Ok(text) = std::fs::read_to_string(&pidfile) {
                pid = text.trim().parse::<u32>().ok();
            }
            if pid.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let pid = pid.expect("sh должен записать PID в файл");

        let out = collect(cmd, Instant::now() + Duration::from_millis(300));
        assert_eq!(out, None);

        // После возврата collect процесс должен быть мёртв и осирочен:
        // ни /proc/<pid>, ни зомби быть не должно.
        for _ in 0..50 {
            if !std::path::Path::new(&format!("/proc/{}", pid)).exists() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = std::fs::remove_file(&pidfile);
        assert!(
            !std::path::Path::new(&format!("/proc/{}", pid)).exists(),
            "зависший процесс {} должен быть убит и осирочен",
            pid
        );
    }
}