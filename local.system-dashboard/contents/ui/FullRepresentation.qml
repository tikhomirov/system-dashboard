import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.plasma5support as Plasma5Support
import "Format.js" as Format

// Компактный полупрозрачный дашборд из четырёх плиток.
PlasmaExtras.Representation {
    id: root

    property var view: null
    property string errorMessage: ""
    readonly property int maxHistory: 60
    readonly property string sysdashCommand: "$HOME/.local/bin/sysdash"

    Layout.minimumWidth: Kirigami.Units.gridUnit * 24
    Layout.preferredWidth: Kirigami.Units.gridUnit * 28
    Layout.minimumHeight: Kirigami.Units.gridUnit * 20
    Layout.preferredHeight: Kirigami.Units.gridUnit * 22

    function num(object, key) {
        if (!object || typeof object[key] !== "number" || !isFinite(object[key])) {
            return null;
        }
        return object[key];
    }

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

    function ingest(stdoutText) {
        const text = (stdoutText || "").trim();
        if (text === "") {
            root.errorMessage = "Коллектор не вернул данные. Проверьте установку sysdash.";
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

        const cpuUsage = root.num(parsed.cpu, "usage_percent");
        if (cpuUsage !== null) {
            cpuChart.value = cpuUsage;
        }
        const memUsage = root.num(parsed.memory, "used_percent");
        if (memUsage !== null) {
            memChart.value = memUsage;
        }
    }

    Plasma5Support.DataSource {
        id: sysdashSource
        engine: "executable"
        connectedSources: [root.sysdashCommand]
        interval: 1000
        onNewData: (sourceName, data) => root.ingest(data["stdout"])
    }

    Item {
        id: surface
        anchors.fill: parent

        PlasmaComponents.ScrollView {
            id: scroll
            anchors.fill: parent
            anchors.margins: Kirigami.Units.smallSpacing
            contentWidth: availableWidth
            PlasmaComponents.ScrollBar.horizontal.policy: PlasmaComponents.ScrollBar.AlwaysOff

            ColumnLayout {
                width: scroll.availableWidth
                spacing: Kirigami.Units.smallSpacing

                DashboardLabel {
                    Layout.fillWidth: true
                    visible: root.errorMessage !== ""
                    text: root.errorMessage
                    wrapMode: Text.WordWrap
                    color: Kirigami.Theme.negativeTextColor
                }

                DashboardLabel {
                    visible: root.view === null && root.errorMessage === ""
                    text: "Ожидание данных…"
                    opacity: 0.7
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    rowSpacing: Kirigami.Units.smallSpacing
                    columnSpacing: Kirigami.Units.smallSpacing

                    Card {
                        Layout.preferredHeight: Kirigami.Units.gridUnit * 10
                        title: "Процессор"
                        iconName: "utilities-system-monitor"

                        RowLayout {
                            Layout.fillWidth: true

                            DashboardLabel {
                                text: Format.formatPercent(
                                    root.view !== null ? root.view.cpuUsage : null
                                )
                                font.bold: true
                                font.pixelSize: Kirigami.Theme.defaultFont.pixelSize + 9
                            }

                            Item {
                                Layout.fillWidth: true
                            }

                            DashboardLabel {
                                visible: root.view !== null && root.view.temperatureC !== null
                                text: root.view !== null
                                    ? Format.formatTemperature(root.view.temperatureC)
                                    : ""
                                font.bold: true
                                color: "#ffffff"
                            }
                        }

                        UsageBar {
                            percent: root.view !== null && root.view.cpuUsage !== null
                                ? root.view.cpuUsage
                                : 0
                        }

                        HistoryLineChart {
                            id: cpuChart
                        }

                        DashboardLabel {
                            Layout.fillWidth: true
                            text: root.view === null
                                ? ""
                                : (root.view.coreCount !== null
                                    ? root.view.coreCount + " ядер"
                                    : "")
                                    + (root.view.frequencyMhz !== null
                                        ? "  ·  " + Format.formatFrequency(root.view.frequencyMhz)
                                        : "")
                                    + (root.view.load1 !== null
                                        ? "  ·  средняя " + Format.formatLoad(root.view.load1)
                                        : "")
                            font: Kirigami.Theme.smallFont
                            opacity: 0.72
                            elide: Text.ElideRight
                        }
                    }

                    Card {
                        Layout.preferredHeight: Kirigami.Units.gridUnit * 10
                        title: "Память"
                        iconName: "memory"

                        RowLayout {
                            Layout.fillWidth: true

                            DashboardLabel {
                                text: root.view !== null
                                    ? Format.formatBytes(root.view.memoryUsed)
                                        + " / " + Format.formatBytes(root.view.memoryTotal)
                                    : "—"
                                font.bold: true
                                font.pixelSize: Kirigami.Theme.defaultFont.pixelSize + 2
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }

                            DashboardLabel {
                                text: Format.formatPercent(
                                    root.view !== null ? root.view.memoryUsedPercent : null
                                )
                                font.bold: true
                                color: "#ffffff"
                            }
                        }

                        UsageBar {
                            percent: root.view !== null && root.view.memoryUsedPercent !== null
                                ? root.view.memoryUsedPercent
                                : 0
                        }

                        HistoryLineChart {
                            id: memChart
                        }

                        DashboardLabel {
                            Layout.fillWidth: true
                            visible: root.view !== null && root.view.swapTotal !== null
                                && root.view.swapTotal > 0
                            text: root.view !== null
                                ? "Swap  " + Format.formatBytes(root.view.swapUsed)
                                    + " / " + Format.formatBytes(root.view.swapTotal)
                                : ""
                            font: Kirigami.Theme.smallFont
                            opacity: 0.72
                            elide: Text.ElideRight
                        }

                        UsageBar {
                            visible: root.view !== null && root.view.swapTotal !== null
                                && root.view.swapTotal > 0
                            percent: root.view !== null && root.view.swapUsedPercent !== null
                                ? root.view.swapUsedPercent
                                : 0
                        }
                    }

                    Card {
                        Layout.preferredHeight: Kirigami.Units.gridUnit * 10
                        title: "Видеопамять"
                        iconName: "video-display"

                        Repeater {
                            model: root.view !== null ? root.view.gpus : []

                            delegate: ColumnLayout {
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: Kirigami.Units.smallSpacing

                                RowLayout {
                                    Layout.fillWidth: true

                                    DashboardLabel {
                                        Layout.fillWidth: true
                                        text: modelData.name || "Видеокарта"
                                        textFormat: Text.PlainText
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                    }

                                    DashboardLabel {
                                        text: Format.formatPercent(modelData.vram_used_percent)
                                        font.bold: true
                                    }
                                }

                                UsageBar {
                                    percent: typeof modelData.vram_used_percent === "number"
                                        ? modelData.vram_used_percent
                                        : 0
                                }
                            }
                        }

                        DashboardLabel {
                            visible: root.view !== null && root.view.gpus.length === 0
                            text: "Нет данных о видеокарте"
                            font: Kirigami.Theme.smallFont
                            opacity: 0.68
                        }
                    }

                    Card {
                        Layout.preferredHeight: Kirigami.Units.gridUnit * 10
                        title: "Диски"
                        iconName: "drive-harddisk"

                        Repeater {
                            model: root.view !== null ? root.view.disks.slice(0, 3) : []

                            delegate: ColumnLayout {
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: Kirigami.Units.smallSpacing

                                RowLayout {
                                    Layout.fillWidth: true

                                    DashboardLabel {
                                        Layout.fillWidth: true
                                        text: modelData.target
                                        textFormat: Text.PlainText
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                    }

                                    DashboardLabel {
                                        text: Format.formatPercent(modelData.used_percent)
                                        font: Kirigami.Theme.smallFont
                                    }
                                }

                                UsageBar {
                                    percent: typeof modelData.used_percent === "number"
                                        ? modelData.used_percent
                                        : 0
                                }
                            }
                        }

                        DashboardLabel {
                            visible: root.view !== null && root.view.disks.length === 0
                            text: "Нет данных о дисках"
                            font: Kirigami.Theme.smallFont
                            opacity: 0.68
                        }
                    }
                }
            }
        }
    }
}
