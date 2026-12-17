.pragma library

// Форматирование метрик для отображения.
//
// Весь разбор данных выполняет Rust-коллектор (sysdash); этот модуль —
// только приведение чисел из JSON к человекочитаемым строкам.
// Null/NaN отображаются как «—», чтобы пропуск датчика не ронял вёрстку.

const SIZE_UNITS = ["Б", "КиБ", "МиБ", "ГиБ", "ТиБ", "ПиБ"];

const DASH = "—";

function isNumber(value) {
    return typeof value === "number" && isFinite(value);
}

/// Размер в байтах → «94.4 ГиБ» (двоичные единицы).
function formatBytes(bytes) {
    if (!isNumber(bytes) || bytes < 0) {
        return DASH;
    }
    let value = bytes;
    let unitIndex = 0;
    while (value >= 1024 && unitIndex < SIZE_UNITS.length - 1) {
        value /= 1024;
        unitIndex += 1;
    }
    const decimals = value >= 100 ? 0 : 1;
    return value.toFixed(decimals) + " " + SIZE_UNITS[unitIndex];
}

/// Процент → «37.7 %».
function formatPercent(percent) {
    if (!isNumber(percent)) {
        return DASH;
    }
    return percent.toFixed(1) + " %";
}

/// Температура → «63.8 °C».
function formatTemperature(celsius) {
    if (!isNumber(celsius)) {
        return DASH;
    }
    return celsius.toFixed(1) + " °C";
}

/// Частота в МГц → «2878 МГц».
function formatFrequency(mhz) {
    if (!isNumber(mhz)) {
        return DASH;
    }
    return Math.round(mhz) + " МГц";
}

/// Время работы → «3 дн. 4 ч.» / «2 ч. 15 мин» / «8 мин».
function formatUptime(seconds) {
    if (!isNumber(seconds) || seconds < 0) {
        return DASH;
    }
    const total = Math.floor(seconds);
    const days = Math.floor(total / 86400);
    const hours = Math.floor((total % 86400) / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    if (days > 0) {
        return days + " дн. " + hours + " ч.";
    }
    if (hours > 0) {
        return hours + " ч. " + minutes + " мин";
    }
    return minutes + " мин";
}

/// Загрузка → «0.90».
function formatLoad(load) {
    if (!isNumber(load)) {
        return DASH;
    }
    return load.toFixed(2);
}