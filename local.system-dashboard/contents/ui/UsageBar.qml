import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Горизонтальная шкала заполнения: доля от 0 до 100 %.
// Цвет становится тревожным (красным) при 90 % и выше.
Item {
    id: root

    property real percent: 0

    readonly property color fillColor: root.percent >= 90
        ? Kirigami.Theme.negativeTextColor
        : Kirigami.Theme.highlightColor

    Layout.fillWidth: true
    implicitHeight: Kirigami.Units.smallSpacing * 3

    Rectangle {
        id: track
        anchors.fill: parent
        radius: height / 2
        color: Kirigami.ColorUtils.linearInterpolation(
            Kirigami.Theme.backgroundColor,
            Kirigami.Theme.textColor,
            0.15
        )
    }

    Rectangle {
        id: fill
        anchors {
            left: parent.left
            top: parent.top
            bottom: parent.bottom
        }
        width: parent.width * Math.max(0, Math.min(100, root.percent)) / 100
        radius: height / 2
        color: root.fillColor

        Behavior on width {
            NumberAnimation {
                duration: Kirigami.Units.shortDuration
            }
        }
    }
}