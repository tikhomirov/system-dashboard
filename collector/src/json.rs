//! Минимальный форматтер JSON-значений.
//!
//! Полноценный сериализатор здесь не нужен: схема снимка фиксирована и
//! собирается в `main.rs`. Здесь только экранирование строк и форматирование
//! чисел, включая корректную обработку `None`/NaN как `null`.

/// Экранирует строку для вставки в JSON.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Форматирует конечное число с указанным числом знаков после запятой.
fn format_f64(v: f64, decimals: usize) -> String {
    format!("{:.*}", decimals, v)
}

/// Число `u64` как JSON-число.
pub fn u64_num(v: u64) -> String {
    v.to_string()
}

/// `f64` как JSON-число; `null`, если значение не конечное.
pub fn f64_num(v: f64) -> String {
    if v.is_finite() {
        format_f64(v, 1)
    } else {
        "null".to_string()
    }
}

/// Необязательное `f64`; `null`, если `None` или значение не конечное.
pub fn opt_f64(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => format_f64(x, 1),
        _ => "null".to_string(),
    }
}

/// То же, что `opt_f64`, но с двумя знаками после запятой.
/// Используется для средних значений загрузки, где один знак — потеря точности.
pub fn opt_f64_2(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => format_f64(x, 2),
        _ => "null".to_string(),
    }
}

/// Необязательное `u64`; `null`, если `None`.
pub fn opt_u64(v: Option<u64>) -> String {
    match v {
        Some(x) => x.to_string(),
        None => "null".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_and_backslashes() {
        assert_eq!(escape("a\"b"), "a\\\"b");
        assert_eq!(escape("c:\\path"), "c:\\\\path");
    }

    #[test]
    fn escapes_control_characters() {
        assert_eq!(escape("a\nb"), "a\\nb");
        assert_eq!(escape("a\tb"), "a\\tb");
        assert_eq!(escape("\u{1}"), "\\u0001");
    }

    #[test]
    fn keeps_plain_text() {
        assert_eq!(escape("NVIDIA GeForce RTX 3060"), "NVIDIA GeForce RTX 3060");
        // Кириллица и обычные пробелы не экранируются.
        assert_eq!(escape("Свободно"), "Свободно");
    }

    #[test]
    fn numbers_render_correctly() {
        assert_eq!(u64_num(42), "42");
        assert_eq!(f64_num(12.47), "12.5");
        assert_eq!(f64_num(f64::NAN), "null");
        assert_eq!(opt_f64(None), "null");
        assert_eq!(opt_f64(Some(63.75)), "63.8");
        assert_eq!(opt_u64(Some(256477)), "256477");
        assert_eq!(opt_u64(None), "null");
    }
}