import QtQuick
import QtQuick.Window
import org.kde.taskmanager as TaskManager

Item {
    id: watch

    property bool onlyFullScreen: false
    property bool covered: false
    onOnlyFullScreenChanged: later.restart()

    TaskManager.VirtualDesktopInfo {
        id: desktops
        onCurrentDesktopChanged: later.restart()
    }
    TaskManager.ActivityInfo {
        id: activities
        onCurrentActivityChanged: later.restart()
    }
    TaskManager.TasksModel {
        id: tasks
        virtualDesktop: desktops.currentDesktop
        activity: activities.currentActivity
        screenGeometry: Qt.rect(watch.Screen.virtualX, watch.Screen.virtualY, watch.Screen.width, watch.Screen.height)
        filterByVirtualDesktop: true
        filterByActivity: true
        filterByScreen: true
        groupMode: TaskManager.TasksModel.GroupDisabled
        onCountChanged: later.restart()
        onDataChanged: later.restart()
        onScreenGeometryChanged: later.restart()
    }
    Timer {
        id: later
        interval: 150
        running: true
        onTriggered: watch.look()
    }

    function look() {
        const roles = TaskManager.AbstractTasksModel;
        let found = false;
        for (let i = 0; i < tasks.count && !found; i++) {
            const at = tasks.index(i, 0);
            const is = role => tasks.data(at, role) === true;
            found = is(roles.IsWindow) && !is(roles.IsMinimized) && !is(roles.IsHidden) && (is(roles.IsFullScreen) || (!onlyFullScreen && is(roles.IsMaximized)));
        }
        covered = found;
    }
}
