import QtQuick
import Qt.labs.platform

SystemTrayIcon {
    visible: true
    icon.source: trayIcons.source(theme.accent)
    tooltip: "Recast"

    // Fixed for the life of the process: Qt decides it when the app starts.
    Component.onCompleted: shell.trayAvailable = available

    // Never hides the window: that clears it, and a click meant to find the
    // window again shouldn't cost the text in it.
    onActivated: reason => {
        if (reason === SystemTrayIcon.Trigger || reason === SystemTrayIcon.DoubleClick)
            shell.showWindow()
    }

    menu: Menu {
        MenuItem {
            text: qsTr("Open Recast")
            onTriggered: shell.showWindow()
        }
        MenuItem {
            text: qsTr("Quit Recast")
            onTriggered: shell.quit()
        }
    }
}
