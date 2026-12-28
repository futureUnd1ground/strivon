import QtQuick
import Quickshell
import Quickshell.Io

Scope {
    id: state
    required property string binary
    readonly property string preferences: (Quickshell.env("XDG_CONFIG_HOME") || Quickshell.env("HOME") + "/.config") + "/strivon/"
    readonly property bool extended: profile === "strivon"
    property string background: "profile"
    property string profile: "omarchy"
    property string clockFormat: "dddd HH:mm"
    property var colors: ({})
    property var hiddenTrayIds: []
    property var caps: ({})
    property var snapshots: ({})
    property var jobs: ({})
    property string detail: ""
    property string error: ""
    property bool initialized: false

    FileView {
        path: state.preferences + "bar-profile"
        printErrors: false
        watchChanges: true
        onFileChanged: reload()
        onLoaded: state.profile = text().trim()
    }
    FileView {
        path: state.preferences + "bar-clock-format"
        printErrors: false
        watchChanges: true
        onFileChanged: reload()
        onLoaded: state.clockFormat = text().trim()
    }
    FileView {
        path: state.preferences + "bar-colors.json"
        printErrors: false
        watchChanges: true
        onFileChanged: reload()
        onLoaded: { try { state.colors = JSON.parse(text()) } catch (_) {} }
    }
    FileView {
        path: state.preferences + "bar-tray-hidden.json"
        printErrors: false
        watchChanges: true
        onFileChanged: reload()
        onLoaded: { try { state.hiddenTrayIds = JSON.parse(text()) } catch (_) {} }
    }
    FileView {
        path: state.preferences + "bar-background"
        printErrors: false
        watchChanges: true
        onFileChanged: reload()
        onLoaded: state.background = text().trim()
    }
    function has(name) { return caps.commands?.[name] === true }
    function read(kind) { return snapshots[kind] || {} }
    function refresh(kind) {
        if (jobs[kind]) return
        jobs[kind] = reader.createObject(state, {kind})
    }
    function show(kind) {
        detail = kind
        error = ""
        if (kind === "network") refresh(kind + "-panel")
        if (kind === "power" || kind === "world-clock" || kind === "display") refresh(kind)
    }
    function execute(args, refreshKind) {
        error = ""
        writer.createObject(state, {args, refreshKind: refreshKind || ""})
    }
    function refreshDetail(kind) {
        refresh(kind)
        if (detail === kind) refresh(kind + "-panel")
    }
    Component.onCompleted: refresh("capabilities")
    Component {
        id: reader
        Process {
            required property string kind
            command: [state.binary, "bar-data", kind]
            running: true
            stdout: StdioCollector { id: result }
            onExited: exitCode => {
                if (exitCode === 0) {
                    try {
                        const value = JSON.parse(result.text)
                        if (kind === "capabilities") {
                            state.caps = value
                            for (const [tool, data] of [["nmcli","network"],["powerprofilesctl","power"],["brightnessctl","brightness"],["checkupdates","updates"]])
                                if (state.has(tool)) state.refresh(data)
                            state.initialized = true
                        } else {
                            state.snapshots = Object.assign({}, state.snapshots, {[kind]: value})
                        }
                    } catch (_) {}
                }
                delete state.jobs[kind]
                destroy()
            }
        }
    }
    Component {
        id: writer
        Process {
            required property var args
            required property string refreshKind
            command: [state.binary, "bar-command"].concat(args)
            running: true
            stderr: StdioCollector { id: errors }
            onExited: exitCode => {
                if (exitCode !== 0) state.error = errors.text.trim()
                if (refreshKind) {
                    if (refreshKind === "network") state.refreshDetail(refreshKind)
                    else state.refresh(refreshKind)
                }
                destroy()
            }
        }
    }
    Timer { id: nmDelay; interval: 180; onTriggered: state.refreshDetail("network") }
    Timer { id: brightnessDelay; interval: 110; onTriggered: state.refresh("brightness") }
    Timer { id: powerDelay; interval: 150; onTriggered: state.refresh("power") }
    Process {
        running: state.has("nmcli")
        command: ["nmcli", "monitor"]
        stdout: SplitParser { onRead: nmDelay.restart() }
    }
    Process {
        running: state.has("brightnessctl") && state.has("udevadm")
        command: ["udevadm", "monitor", "--udev", "--subsystem-match=backlight"]
        stdout: SplitParser { onRead: brightnessDelay.restart() }
    }
    Process {
        running: state.has("powerprofilesctl")
        command: ["gdbus", "monitor", "--system", "--dest", "net.hadess.PowerProfiles"]
        stdout: SplitParser { onRead: powerDelay.restart() }
    }
    Timer {
        interval: 3 * 60 * 60 * 1000
        repeat: true
        running: state.has("checkupdates")
        onTriggered: state.refresh("updates")
    }
    FileView {
        path: (Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state") + "/strivon/packages.log"
        watchChanges: true
        printErrors: false
        onFileChanged: { if (state.has("checkupdates")) state.refresh("updates"); reload() }
    }
}
