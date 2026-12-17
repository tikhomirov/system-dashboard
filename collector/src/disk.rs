//! Диски: запуск `df` и разбор его вывода.
//!
//! Команда: `df -B1 -l --output=fstype,size,used,avail,target`.
//! Точка монтирования может содержать пробелы, поэтому она идёт последней
//! и собирается из всех остаточных токенов строки.

use crate::util::percent;

/// Файловые системы, которые не имеют смысла показывать в дашборде.
pub const DENIED_FILESYSTEMS: &[&str] = &[
    "tmpfs",
    "devtmpfs",
    "squashfs",
    "overlay",
    "efivarfs",
    "ramfs",
    "autofs",
    "iso9660",
];

/// Монтирование в том виде, в каком оно попадает в JSON-снимок.
#[derive(Debug, Clone, PartialEq)]
pub struct DiskInfo {
    /// Точка монтирования, например `/` или `/boot/efi`.
    pub target: String,
    pub fstype: String,
    pub size_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub used_percent: f64,
}

/// Разбор вывода `df -B1 -l --output=fstype,size,used,avail,target`.
///
/// Первая строка — заголовок; он локализован и всегда пропускается.
/// Пустые/битые строки молча отбрасываются. Результат сортируется по убыванию размера.
pub fn parse_df(stdout: &str) -> Vec<DiskInfo> {
    let mut out = Vec::new();

    for (index, line) in stdout.lines().enumerate() {
        if index == 0 {
            // Заголовок («Type», «1B-blocks», «Mounted on» и т.п.).
            continue;
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 5 {
            continue;
        }
        let fstype = tokens[0];
        if DENIED_FILESYSTEMS.contains(&fstype) {
            continue;
        }
        let Ok(size) = tokens[1].parse::<u64>() else {
            continue;
        };
        let Ok(used) = tokens[2].parse::<u64>() else {
            continue;
        };
        let Ok(avail) = tokens[3].parse::<u64>() else {
            continue;
        };
        let target = tokens[4..].join(" ");

        out.push(DiskInfo {
            target,
            fstype: fstype.to_string(),
            size_bytes: size,
            used_bytes: used,
            avail_bytes: avail,
            used_percent: percent(used, size),
        });
    }

    out.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_DF_OUTPUT: &str = "\
Type        1B-blocks        Used        Avail Mounted on
tmpfs      3301539840     4116480   3297423360 /run
ext4     250584948736 94407786496 143373574144 /
tmpfs     16507682816    62767104  16444915712 /dev/shm
efivarfs       131072       50064        75888 /sys/firmware/efi/efivars
tmpfs      1048576           0      1048576 /run/credentials/systemd-journald.service
vfat      313942016    11132928   302809088 /boot/efi
tmpfs     3301535744      258048   3301277696 /run/user/1000
";

    #[test]
    fn parses_real_output_and_filters_denied() {
        let disks = parse_df(REAL_DF_OUTPUT);
        // Остаются только ext4 (/) и vfat (/boot/efi).
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].target, "/");
        assert_eq!(disks[0].fstype, "ext4");
        assert_eq!(disks[0].size_bytes, 250584948736);
        assert_eq!(disks[0].used_bytes, 94407786496);
        assert_eq!(disks[0].avail_bytes, 143373574144);
        assert!(disks[0].used_percent > 37.6 && disks[0].used_percent < 37.7);
        assert_eq!(disks[1].target, "/boot/efi");
        assert_eq!(disks[1].fstype, "vfat");
    }

    #[test]
    fn handles_target_with_spaces() {
        let output = "\
Type        1B-blocks        Used        Avail Mounted on
ext4    1000000000   500000000   500000000 /media/alex/Extra Disk
";
        let disks = parse_df(output);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].target, "/media/alex/Extra Disk");
    }

    #[test]
    fn skips_broken_lines() {
        let output = "\
Type        1B-blocks        Used        Avail Mounted on
ext4    1000000000   500000000   500000000
ext4    broken   500000000   500000000 /mnt
ext4    1000000000   500000000   500000000 /ok
";
        let disks = parse_df(output);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].target, "/ok");
    }

    #[test]
    fn empty_output_gives_empty_list() {
        assert!(parse_df("").is_empty());
        // Только заголовок.
        assert!(parse_df("Type 1B-blocks Used Avail Mounted on\n").is_empty());
    }

    #[test]
    fn sorts_by_size_descending() {
        let output = "\
Type        1B-blocks        Used        Avail Mounted on
ext4      100000000    50000000    50000000 /small
ext4   200000000000  50000000000 150000000000 /big
";
        let disks = parse_df(output);
        assert_eq!(disks[0].target, "/big");
        assert_eq!(disks[1].target, "/small");
    }
}