import QtQuick
import Qt.labs.platform

SystemTrayIcon {
    visible: true
    icon.source: trayIcons.source(theme.accent)
    tooltip: "Recast"

    // Fixed for the life of the process: Qt decides it when the app starts.
    Component.onCompleted: shell.trayAvailable = available

    onActivated: reason => {
        if (reason === SystemTrayIcon.Trigger || reason === SystemTrayIcon.DoubleClick)
            shell.togglePopover(true)
    }

    menu: Menu {
        MenuItem {
            text: qsTr("Open Recast")
            onTriggered: shell.openPopover(true)
        }
        MenuItem {
            text: qsTr("Open as a window")
            onTriggered: shell.showWindow()
        }
        MenuItem {
            text: qsTr("Quit Recast")
            onTriggered: shell.quit()
        }
    }
}
