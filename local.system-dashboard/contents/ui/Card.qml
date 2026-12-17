import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Компактная полупрозрачная плитка одного набора метрик.
Rectangle {
    id: root

    property string title: ""
    property string iconName: ""

    default property alias content: contentColumn.data

    Layout.fillWidth: true
    implicitHeight: cardLayout.implicitHeight + Kirigami.Units.largeSpacing * 2
    radius: Kirigami.Units.largeSpacing
    color: Qt.rgba(
        Kirigami.Theme.backgroundColor.r,
        Kirigami.Theme.backgroundColor.g,
        Kirigami.Theme.backgroundColor.b,
        0.15
    )
    border.width: 1
    border.color: Qt.rgba(
        Kirigami.Theme.textColor.r,
        Kirigami.Theme.textColor.g,
        Kirigami.Theme.textColor.b,
        0.10
    )

    ColumnLayout {
        id: cardLayout
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true

            Kirigami.Icon {
                visible: root.iconName !== ""
                source: root.iconName
                implicitWidth: Kirigami.Units.iconSizes.small
                implicitHeight: Kirigami.Units.iconSizes.small
                color: "#ffffff"
            }

            DashboardLabel {
                text: root.title
                textFormat: Text.PlainText
                font.bold: true
                Layout.fillWidth: true
                elide: Text.ElideRight
            }
        }

        ColumnLayout {
            id: contentColumn
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing
        }
    }
}
