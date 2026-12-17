//! Общие вспомогательные функции.

/// Процент `part` от `total`; 0.0, если total равен нулю.
pub fn percent(part: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        (part as f64 / total as f64) * 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_total_gives_zero() {
        assert_eq!(percent(5, 0), 0.0);
    }

    #[test]
    fn half_is_fifty() {
        assert_eq!(percent(1, 2), 50.0);
    }

    #[test]
    fn real_disk_numbers() {
        // 94407786496 из 250584948736 ≈ 37.67 %
        let p = percent(94407786496, 250584948736);
        assert!(p > 37.6 && p < 37.7, "неожиданный процент: {}", p);
    }
}