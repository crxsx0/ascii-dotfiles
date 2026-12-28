//@ pragma UseQApplication
//@ pragma Env QT_QUICK_CONTROLS_STYLE=Basic
//@ pragma Env QT_QPA_PLATFORMTHEME=

// Opens the overview right away and quits when it closes, so nothing stays in memory.
import "./modules/overview/"
import "./services/"
import QtQuick
import Quickshell

ShellRoot {
    Overview {}

    Component.onCompleted: {
        GlobalStates.overviewSuperHeld = false;
        GlobalStates.overviewOpen = true;
    }

    Connections {
        target: GlobalStates
        function onOverviewOpenChanged() {
            if (!GlobalStates.overviewOpen)
                quit.start();
        }
    }

    // Leaves time to switch workspace first
    Timer {
        id: quit
        interval: 100
        onTriggered: Qt.quit()
    }
}
