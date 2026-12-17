import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PlasmaComponents

// Карточка-секция дашборда: рамка с заголовком и произвольным содержимым.
PlasmaComponents.Frame {
    id: root

    property string title: ""

    // Дочерние элементы виджета-карточки попадают в этот столбец
    // (после заголовка). Цель алиаса задана через contentItem, а не как
    // явный дочерний элемент, — так не возникает самоссылки.
    default property alias content: contentColumn.data

    Layout.fillWidth: true
    padding: Kirigami.Units.largeSpacing

    contentItem: ColumnLayout {
        id: contentColumn
        spacing: Kirigami.Units.smallSpacing

        PlasmaComponents.Label {
            text: root.title
            // Заголовок может содержать недоверенные строки из вывода
            // утилит (имя GPU) — отображаем как есть, без разметки.
            textFormat: Text.PlainText
            font.bold: true
            Layout.fillWidth: true
            elide: Text.ElideRight
        }
    }
}