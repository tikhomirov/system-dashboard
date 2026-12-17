import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.plasma5support as Plasma5Support
import "Format.js" as Format

// Подробный вид дашборда.
//
// Данные приходят от Rust-коллектора sysdash через executable data engine:
// коллектор печатает JSON-снимок раз в 1000 мс, здесь он разбирается
// и превращается в нормализованную модель `view`. Карточки строятся
// только после первого успешного снимка; до этого показывается
// сообщение ожидания или ошибка.
PlasmaExtras.Representation {
    id: root

    // Нормализованная модель последнего снимка; null, пока данных нет.
    property var view: null

    // Непустая строка, если данные не получены или не разобраны.
    property string errorMessage: ""

    // Глубина истории графиков (точек; при интервале 1 с — секунд).
    readonly property int maxHistory: 60

    readonly property string sysdashCommand: "$HOME/.local/bin/sysdash"

    Layout.minimumWidth: Kirigami.Units.gridUnit * 26
    Layout.preferredWidth: Kirigami.Units.gridUnit * 32
    Layout.minimumHeight: Kirigami.Units.gridUnit * 16
    Layout.preferredHeight: Kirigami.Units.gridUnit * 48

    Plasma5Support.DataSource {
        id: sysdashSource
        engine: "executable"
        connectedSources: [root.sysdashCommand]
        interval: 1000

        onNewData: (sourceName, data) => root.ingest(data["stdout"])
    }

    /// Разбирает stdout коллектора и обновляет модель.
    function ingest(stdoutText) {
        const text = (stdoutText || "").trim();
        if (text === "") {
            root.errorMessage = "Коллектор не вернул данных. Проверьте, что бинарь sysdash "
                + "лежит в ~/.local/bin/sysdash (выполните ./install.sh).";
            return;
        }

        let parsed;
        try {
            parsed = JSON.parse(text);
        } catch (error) {
            root.errorMessage = "Не удалось разобрать данные коллектора: " + error;
            return;
        }

        if (typeof parsed !== "object" || parsed === null
                || typeof parsed.schema_version !== "number") {
            root.errorMessage = "Неожиданный формат данных коллектора.";
            return;
        }

        root.errorMessage = "";
        root.view = root.normalize(parsed);

        // Кормим графики только числовыми значениями: если датчик
        // недоступен (null), график сохранит последнее значение.
        const cpuUsage = root.num(parsed.cpu, "usage_percent");
        if (cpuUsage !== null) {
            cpuChart.value = cpuUsage;
        }
        const memUsage = root.num(parsed.memory, "used_percent");
        if (memUsage !== null) {
            memChart.value = memUsage;
        }
    }

    /// Числовое поле объекта или null (для безопасных привязок).
    function num(object, key) {
        if (!object || typeof object[key] !== "number" || !isFinite(object[key])) {
            return null;
        }
        return object[key];
    }

    /// Приводит JSON-снимок схемы v1 к плоской модели для привязок.
    function normalize(parsed) {
        const cpu = parsed.cpu || {};
        const memory = parsed.memory || {};
        return {
            uptimeSeconds: root.num(parsed, "uptime_seconds"),
            coreCount: root.num(cpu, "core_count"),
            cpuUsage: root.num(cpu, "usage_percent"),
            frequencyMhz: root.num(cpu, "frequency_mhz"),
            load1: root.num(cpu, "load1"),
            load5: root.num(cpu, "load5"),
            load15: root.num(cpu, "load15"),
            temperatureC: root.num(cpu, "temperature_c"),
            memoryTotal: root.num(memory, "total_bytes"),
            memoryUsed: root.num(memory, "used_bytes"),
            memoryUsedPercent: root.num(memory, "used_percent"),
            swapTotal: root.num(memory, "swap_total_bytes"),
            swapUsed: root.num(memory, "swap_used_bytes"),
            swapUsedPercent: root.num(memory, "swap_used_percent"),
            gpus: Array.isArray(parsed.gpus) ? parsed.gpus : [],
            disks: Array.isArray(parsed.disks) ? parsed.disks : [],
        };
    }

    PlasmaComponents.ScrollView {
        id: scroll
        anchors.fill: parent

        // HACK: обход QTBUG-83890, как в виджете plasma-vault.
        PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

        contentWidth: availableWidth

        ColumnLayout {
            id: content
            width: scroll.availableWidth
            spacing: Kirigami.Units.largeSpacing

            // ----- Заголовок -----
            RowLayout {
                Layout.fillWidth: true

                PlasmaComponents.Label {
                    text: "System Dashboard"
                    font.bold: true
                    font.pixelSize: Kirigami.Theme.defaultFont.pixelSize + 2
                }

                Item {
                    Layout.fillWidth: true
                }

                PlasmaComponents.Label {
                    visible: root.view !== null
                    text: root.view !== null && root.view.uptimeSeconds !== null
                        ? "Система работает: " + Format.formatUptime(root.view.uptimeSeconds)
                        : ""
                    font: Kirigami.Theme.smallFont
                    opacity: 0.7
                }
            }

            // ----- Ошибка -----
            PlasmaComponents.Frame {
                visible: root.errorMessage !== ""
                Layout.fillWidth: true

                contentItem: ColumnLayout {
                    spacing: Kirigami.Units.smallSpacing

                    PlasmaComponents.Label {
                        text: root.errorMessage
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        color: Kirigami.Theme.negativeTextColor
                    }
                }
            }

            // ----- Ожидание данных -----
            PlasmaComponents.Label {
                visible: root.view === null && root.errorMessage === ""
                text: "Ожидание данных коллектора…"
                opacity: 0.7
            }

            // ----- Процессор -----
            Card {
                visible: root.view !== null
                title: "Процессор"

                RowLayout {
                    Layout.fillWidth: true

                    PlasmaComponents.Label {
                        text: Format.formatPercent(root.view !== null ? root.view.cpuUsage : null)
                        font.bold: true
                        font.pixelSize: Kirigami.Theme.defaultFont.pixelSize + 6
                    }

                    Item {
                        Layout.fillWidth: true
                    }

                    ColumnLayout {
                        PlasmaComponents.Label {
                            visible: root.view !== null && root.view.coreCount !== null
                            text: root.view !== null ? root.view.coreCount + " ядер" : ""
                            font: Kirigami.Theme.smallFont
                            opacity: 0.7
                        }

                        PlasmaComponents.Label {
                            visible: root.view !== null && root.view.frequencyMhz !== null
                            text: root.view !== null
                                ? Format.formatFrequency(root.view.frequencyMhz)
                                : ""
                            font: Kirigami.Theme.smallFont
                            opacity: 0.7
                        }

                        PlasmaComponents.Label {
                            visible: root.view !== null && root.view.temperatureC !== null
                            text: root.view !== null
                                ? Format.formatTemperature(root.view.temperatureC)
                                : ""
                            font: Kirigami.Theme.smallFont
                        }
                    }
                }

                UsageBar {
                    percent: root.view !== null && root.view.cpuUsage !== null
                        ? root.view.cpuUsage
                        : 0
                }

                PlasmaComponents.Label {
                    visible: root.view !== null
                    text: root.view !== null
                        ? "Средняя загрузка (1 / 5 / 15 мин): "
                            + Format.formatLoad(root.view.load1) + " / "
                            + Format.formatLoad(root.view.load5) + " / "
                            + Format.formatLoad(root.view.load15)
                        : ""
                    font: Kirigami.Theme.smallFont
                    opacity: 0.85
                }

                HistoryLineChart {
                    id: cpuChart
                }
            }

            // ----- Память -----
            Card {
                visible: root.view !== null
                title: "Память"

                RowLayout {
                    Layout.fillWidth: true

                    PlasmaComponents.Label {
                        text: (root.view !== null ? Format.formatBytes(root.view.memoryUsed) : Format.DASH)
                            + " / "
                            + (root.view !== null ? Format.formatBytes(root.view.memoryTotal) : Format.DASH)
                        font.bold: true
                    }

                    Item {
                        Layout.fillWidth: true
                    }

                    PlasmaComponents.Label {
                        text: Format.formatPercent(root.view !== null ? root.view.memoryUsedPercent : null)
                        opacity: 0.85
                    }
                }

                UsageBar {
                    percent: root.view !== null && root.view.memoryUsedPercent !== null
                        ? root.view.memoryUsedPercent
                        : 0
                }

                PlasmaComponents.Label {
                    visible: root.view !== null && root.view.swapTotal !== null && root.view.swapTotal > 0
                    text: "Swap: "
                        + (root.view !== null ? Format.formatBytes(root.view.swapUsed) : Format.DASH)
                        + " / "
                        + (root.view !== null ? Format.formatBytes(root.view.swapTotal) : Format.DASH)
                        + " (" + Format.formatPercent(root.view !== null ? root.view.swapUsedPercent : null) + ")"
                    font: Kirigami.Theme.smallFont
                    opacity: 0.85
                }

                UsageBar {
                    visible: root.view !== null && root.view.swapTotal !== null && root.view.swapTotal > 0
                    percent: root.view !== null && root.view.swapUsedPercent !== null
                        ? root.view.swapUsedPercent
                        : 0
                }

                HistoryLineChart {
                    id: memChart
                }
            }

            // ----- Видеокарты -----
            Repeater {
                model: root.view !== null ? root.view.gpus : []

                delegate: Card {
                    required property var modelData

                    title: modelData.name || "Видеокарта"

                    RowLayout {
                        Layout.fillWidth: true

                        PlasmaComponents.Label {
                            text: Format.formatBytes(modelData.vram_used_bytes) + " / "
                                + Format.formatBytes(modelData.vram_total_bytes)
                                + " (" + Format.formatPercent(modelData.vram_used_percent) + ")"
                            font.bold: true
                        }
                    }

                    UsageBar {
                        percent: typeof modelData.vram_used_percent === "number"
                            ? modelData.vram_used_percent
                            : 0
                    }

                    PlasmaComponents.Label {
                        text: "Видеопамять"
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                    }
                }
            }

            // ----- Диски -----
            Card {
                visible: root.view !== null
                title: "Диски"

                Repeater {
                    model: root.view !== null ? root.view.disks : []

                    delegate: ColumnLayout {
                        required property var modelData

                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        RowLayout {
                            Layout.fillWidth: true

                            PlasmaComponents.Label {
                                text: modelData.target
                                // Точка монтирования — недоверенная строка из вывода df.
                                textFormat: Text.PlainText
                                font.bold: true
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }

                            PlasmaComponents.Label {
                                text: modelData.fstype
                                textFormat: Text.PlainText
                                font: Kirigami.Theme.smallFont
                                opacity: 0.6
                            }

                            Item {
                                Layout.fillWidth: true
                            }

                            PlasmaComponents.Label {
                                text: Format.formatPercent(modelData.used_percent)
                                opacity: 0.85
                            }
                        }

                        UsageBar {
                            percent: typeof modelData.used_percent === "number"
                                ? modelData.used_percent
                                : 0
                        }

                        RowLayout {
                            Layout.fillWidth: true

                            PlasmaComponents.Label {
                                text: Format.formatBytes(modelData.used_bytes) + " / "
                                    + Format.formatBytes(modelData.size_bytes)
                                font: Kirigami.Theme.smallFont
                            }

                            Item {
                                Layout.fillWidth: true
                            }

                            PlasmaComponents.Label {
                                text: Format.formatBytes(modelData.avail_bytes) + " свободно"
                                font: Kirigami.Theme.smallFont
                                opacity: 0.7
                            }
                        }
                    }
                }
            }
        }
    }
}