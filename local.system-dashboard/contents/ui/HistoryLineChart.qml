import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.quickcharts as QuickCharts

// График истории одной величины в диапазоне 0–100 %.
// Точка добавляется в историю каждую секунду (по таймеру, даже когда
// значение не меняется); старых точек больше maximumHistory.
Item {
    id: root

    property alias value: valueSource.value
    property int maximumHistory: 60

    Layout.fillWidth: true
    implicitHeight: Kirigami.Units.gridUnit * 2.5

    QuickCharts.SingleValueSource {
        id: valueSource
    }

    QuickCharts.LineChart {
        anchors.fill: parent
        interpolate: true
        direction: QuickCharts.XYChart.ZeroAtEnd
        yRange {
            // Фиксированный диапазон 0–100 %: границы задаются через
            // from/to (свойства maximum у диапазона нет).
            automatic: false
            from: 0
            to: 100
            increment: 50
        }
        valueSources: [
            QuickCharts.HistoryProxySource {
                source: valueSource
                maximumHistory: root.maximumHistory
                // Выборка по таймеру: точка добавляется каждую секунду,
                // даже когда значение не меняется (иначе повторяющиеся
                // значения не двигали бы историю).
                interval: 1000
                fillMode: QuickCharts.HistoryProxySource.FillFromStart
            }
        ]
        colorSource: QuickCharts.ArraySource {
            array: [Kirigami.Theme.highlightColor]
        }
        fillColorSource: QuickCharts.ArraySource {
            array: [Qt.lighter(Kirigami.Theme.highlightColor, 1.4)]
        }
    }
}
