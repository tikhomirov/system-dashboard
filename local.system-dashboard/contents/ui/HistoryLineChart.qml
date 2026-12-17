import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.quickcharts as QuickCharts

// График истории одной величины в диапазоне 0–100 %.
// Каждое изменение значения `value` добавляет точку в историю
// (до maximumHistory точек, старые отбрасываются).
Item {
    id: root

    property alias value: valueSource.value
    property int maximumHistory: 60

    Layout.fillWidth: true
    implicitHeight: Kirigami.Units.gridUnit * 8

    QuickCharts.SingleValueSource {
        id: valueSource
    }

    QuickCharts.LineChart {
        anchors.fill: parent
        interpolate: true
        direction: QuickCharts.XYChart.ZeroAtEnd
        yRange {
            minimum: 0
            maximum: 100
            increment: 50
        }
        valueSources: [
            QuickCharts.HistoryProxySource {
                source: valueSource
                maximumHistory: root.maximumHistory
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