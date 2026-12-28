import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

ShellRoot {
    id: root
    property string url: ""
    property string mode: "fill"
    FileView {
        path: (Quickshell.env("XDG_CONFIG_HOME") || Quickshell.env("HOME") + "/.config") + "/strivon/wallpaper.json"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoadFailed: root.url = ""
        onLoaded: {
            try {
                const state = JSON.parse(text())
                root.url = state.url || ""
                root.mode = state.mode || "fill"
            } catch (_) { root.url = "" }
        }
    }
    Process {
        running: true
        command: ["/usr/bin/niri", "msg", "--json", "event-stream"]
        onExited: Qt.quit()
        stdout: SplitParser { onRead: _ => {} }
    }
    Variants {
        model: Quickshell.screens
        PanelWindow {
            required property var modelData
            screen: modelData
            visible: root.url !== ""
            anchors { top: true; bottom: true; left: true; right: true }
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Background
            WlrLayershell.namespace: "strivon-wallpaper"
            color: "transparent"
            mask: Region {}
            Image {
                anchors.fill: parent
                source: root.url
                asynchronous: true
                sourceSize.width: Math.max(2560, width * Screen.devicePixelRatio)
                sourceSize.height: Math.max(1440, height * Screen.devicePixelRatio)
                fillMode: root.mode === "fit" ? Image.PreserveAspectFit
                    : root.mode === "stretch" ? Image.Stretch : Image.PreserveAspectCrop
            }
        }
    }
}
