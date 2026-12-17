import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid

PlasmoidItem {
    id: root

    // Виджет рассчитан на рабочий стол: всегда открывается подробный вид.
    preferredRepresentation: fullRepresentation

    fullRepresentation: FullRepresentation {}

    // Минимальный облик на случай, если виджет окажется на панели.
    compactRepresentation: Item {
        implicitWidth: Kirigami.Units.iconSizes.smallMedium
        implicitHeight: Kirigami.Units.iconSizes.smallMedium

        Kirigami.Icon {
            anchors.centerIn: parent
            width: parent.width
            height: parent.height
            source: "utilities-system-monitor"
        }
    }

    // Фон дашборда рисуется самим компонентом с прозрачностью,
    // чтобы не добавлять вторую непрозрачную рамку Plasma.
    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    Plasmoid.title: "System Dashboard"
}
