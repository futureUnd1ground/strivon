import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Bluetooth
import Quickshell.Networking
import Quickshell.Wayland
import Quickshell.Services.SystemTray
import Quickshell.Services.Mpris
import Quickshell.Services.Pipewire
import Quickshell.Services.UPower
import "ClockModel.js" as ClockModel

ShellRoot {
    id: root
    readonly property string binary: Quickshell.env("STRIVON_EXE")
    readonly property string barBinary: Quickshell.env("STRIVON_BAR_EXE") || binary
    readonly property var basePalette: JSON.parse(Quickshell.env("STRIVON_PALETTE") || '{"background":"#181923","foreground":"#b9bbcc","accent":"#8fa9db","selection":"#23242f","muted":"#878b9d","border":"#a3acc7"}')
    readonly property var palette: Object.assign({}, basePalette, services.colors)
    readonly property color barBackground: palette.background
    readonly property var locale: Qt.locale((Quickshell.env("LC_ALL") || Quickshell.env("LC_TIME") || Quickshell.env("LANG") || "C").split(".")[0])
    readonly property var streams: Pipewire.nodes.values.filter(node => node.audio && node.isStream && node.isSink)
    readonly property var net: services.read("network")
    readonly property var wifiDevice: Networking.devices.values.find(device => device.type === DeviceType.Wifi) || null
    readonly property var adapter: Bluetooth.defaultAdapter
    readonly property var btDevices: Bluetooth.devices.values
    property bool ownsDiscovery: false
    function stopDiscovery() {
        if (ownsDiscovery && adapter?.discovering) adapter.discovering = false
        ownsDiscovery = false
    }
    readonly property var powerInfo: services.read("power")
    readonly property var brightness: services.read("brightness").percent
    readonly property string fontName: Quickshell.env("STRIVON_FONT") || "JetBrains Mono"
    readonly property string iconFont: "Symbols Nerd Font"
    readonly property bool russian: (Quickshell.env("LC_ALL") || Quickshell.env("LC_MESSAGES") || Quickshell.env("LANG") || locale.name).startsWith("ru")
    property var workspaces: []
    property var workspaceModes: ({})
    property var windows: []
    property var panels: []
    readonly property var hiddenTrayIds: services.hiddenTrayIds
    property var layoutNames: []
    property int layoutIndex: 0
    property var selectedPlayer: null
    readonly property var players: Mpris.players.values
    readonly property var player: selectedPlayer && players.includes(selectedPlayer)
        ? selectedPlayer : players.find(p => p.isPlaying) || players[0] || null
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property var source: Pipewire.defaultAudioSource
    readonly property var outputDevices: Pipewire.nodes.values.filter(node => node.audio && node.isSink && !node.isStream)
    readonly property var inputDevices: Pipewire.nodes.values.filter(node => node.audio && !node.isSink && !node.isStream)
    property bool recording: false

    FileView {
        path: (Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state") + "/strivon/recording-status"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: root.recording = text().trim() === "1"
        onLoadFailed: root.recording = false
    }
    readonly property var battery: UPower.displayDevice

    function t(en, ru) { return russian ? ru : en }
    function launch(page) { Quickshell.execDetached([barBinary, "overlay", page]) }
    function action(name, args) {
        Quickshell.execDetached(["/usr/bin/niri", "msg", "action", name].concat(args || []))
    }
    function focusWorkspace(id) {
        Quickshell.execDetached([binary, "bar-workspace", String(id)])
    }
    function setLayout(id, floating) {
        action(floating ? "move-window-to-floating" : "move-window-to-tiling", ["--id", String(id)])
    }
    function setWorkspaceMode(id, floating) {
        const modes = Object.assign({}, workspaceModes)
        modes[id] = floating
        workspaceModes = modes
        for (const win of windows) {
            if (win.workspace_id === id && win.is_floating !== floating) setLayout(win.id, floating)
        }
    }
    function iconFor(win) {
        if (!win?.app_id) return ""
        const app = DesktopEntries.heuristicLookup(win.app_id)
        return app?.icon ? Quickshell.iconPath(app.icon, true) : Quickshell.iconPath(win.app_id, true)
    }
    function applyEvent(event) {
        if (event.WorkspacesChanged) workspaces = event.WorkspacesChanged.workspaces
        if (event.WorkspaceActivated) {
            const change = event.WorkspaceActivated
            const target = workspaces.find(ws => ws.id === change.id)
            if (target) workspaces = workspaces.map(ws => Object.assign({}, ws, {
                is_active: ws.output === target.output ? ws.id === change.id : ws.is_active,
                is_focused: change.focused ? ws.id === change.id : ws.is_focused
            }))
        }
        if (event.WorkspaceActiveWindowChanged) {
            const update = event.WorkspaceActiveWindowChanged
            workspaces = workspaces.map(ws => ws.id === update.workspace_id
                ? Object.assign({}, ws, {active_window_id: update.active_window_id}) : ws)
        }
        if (event.WorkspaceUrgencyChanged) {
            const update = event.WorkspaceUrgencyChanged
            workspaces = workspaces.map(ws => ws.id === update.id ? Object.assign({}, ws, {is_urgent: update.urgent}) : ws)
        }
        if (event.WindowsChanged) windows = event.WindowsChanged.windows
        if (event.WindowOpenedOrChanged) {
            const win = event.WindowOpenedOrChanged.window
            const newWindow = !windows.some(item => item.id === win.id)
            if (newWindow && workspaceModes[win.workspace_id] === true && !win.is_floating)
                setLayout(win.id, true)
            windows = windows.filter(item => item.id !== win.id)
                .map(item => win.is_focused && item.is_focused ? Object.assign({}, item, {is_focused: false}) : item)
                .concat([win])
        }
        if (event.WindowClosed) windows = windows.filter(win => win.id !== event.WindowClosed.id)
        if (event.WindowFocusChanged)
            windows = windows.map(win => Object.assign({}, win, {is_focused: win.id === event.WindowFocusChanged.id}))
        if (event.KeyboardLayoutsChanged) {
            const keyboard = event.KeyboardLayoutsChanged.keyboard_layouts
            layoutNames = keyboard.names
            layoutIndex = keyboard.current_idx
        }
        if (event.KeyboardLayoutSwitched) layoutIndex = event.KeyboardLayoutSwitched.idx
    }

    BarState { id: services; binary: root.barBinary }
    BarFeedback {
        id: feedback
        palette: root.palette
        fontName: root.fontName
        notificationServer: services.initialized && !services.caps.notificationsOwned && !Quickshell.env("STRIVON_PREVIEW")
        volume: root.sink ? Math.round(root.sink.audio.volume * 100) : -1
        muted: root.sink?.audio.muted ?? false
        brightness: root.brightness ?? -1
        micMuted: root.source?.audio.muted ?? false
        micReady: root.source !== null
        screen: root.panels.find(panel => panel.localWorkspaces.some(ws => ws.is_focused))?.screen || Quickshell.screens[0]
    }
    Loader { source: "picker.qml" }

    SystemClock { id: clock; precision: SystemClock.Minutes }
    PwObjectTracker { objects: [root.sink, root.source].filter(Boolean) }

    Process {
        command: ["/usr/bin/niri", "msg", "--json", "event-stream"]
        running: true
        onExited: Qt.quit()
        stdout: SplitParser {
            onRead: line => {
                let event
                try { event = JSON.parse(line) } catch (_) { return }
                root.applyEvent(event)
            }
        }
    }

    IpcHandler {
        target: "strivon-bar"
        function open(kind: string): void {
            const panel = root.panels.find(p => p.localWorkspaces.some(ws => ws.is_focused)) || root.panels[0]
            if (panel && ["audio","bluetooth","calendar","display","keyboard","layout","media","network","notifications","power","session","tray","windows","workspaces","world-clock"].includes(kind))
                panel.showPopup(kind, null)
        }
    }

    component BarButton: Rectangle {
        id: button
        property string glyph: ""
        property string caption: ""
        property string hint: ""
        property string imageSource: ""
        property bool selected: false
        property color ink: selected ? root.palette.accent : root.palette.foreground
        property int captionLimit: 290
        property bool inlineContent: true
        activeFocusOnTab: enabled && visible
        Keys.onReturnPressed: button.pressed(Qt.LeftButton)
        Keys.onEnterPressed: button.pressed(Qt.LeftButton)
        signal pressed(int mouseButton)
        signal scrolled(int step)
        implicitWidth: Math.max(27, labelRow.implicitWidth + (caption ? 14 : 9))
        implicitHeight: 26
        radius: 0
        color: selected || hover.hovered || activeFocus ? root.palette.selection : "transparent"
        opacity: enabled ? 1 : 0.35

        Row {
            id: labelRow
            visible: button.inlineContent
            anchors.centerIn: parent
            spacing: 7
            Image {
                width: button.imageSource ? 15 : 0
                height: 15
                visible: button.imageSource !== ""
                anchors.verticalCenter: parent.verticalCenter
                source: button.imageSource
                asynchronous: true
            }
            Text {
                visible: button.glyph !== ""
                text: button.glyph
                anchors.verticalCenter: parent.verticalCenter
                color: button.ink
                font.family: root.iconFont
                font.pixelSize: 13
            }
            Text {
                visible: button.caption !== ""
                width: Math.min(implicitWidth, button.captionLimit)
                text: button.caption
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: button.ink
                font.family: root.fontName
                font.pixelSize: 13
            }
        }
        HoverHandler { id: hover; cursorShape: button.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }
        TapHandler { acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton; onTapped: (_, mouse) => button.pressed(mouse) }
        WheelHandler {
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            property real accumulated: 0
            onWheel: event => {
                const delta = event.angleDelta.y || event.angleDelta.x
                    || (event.pixelDelta.y || event.pixelDelta.x) * 3
                if (!delta) return
                accumulated += delta
                if (Math.abs(accumulated) < 120) return
                const step = accumulated > 0 ? 1 : -1
                accumulated %= 120
                button.scrolled(step)
            }
        }
        Controls.ToolTip {
            visible: hover.hovered && button.hint !== ""
            delay: 650
            text: button.hint
            padding: 8
            contentItem: Text { text: button.hint; font.family: root.fontName; color: root.palette.foreground; textFormat: Text.PlainText }
            background: Rectangle { color: root.palette.background; border.color: root.palette.border }
        }
    }

    component PopupRow: BarButton {
        property string label: ""
        property string mark: ""
        inlineContent: false
        captionLimit: Math.max(40, width - 58)
        implicitHeight: 29
        Row {
            anchors.left: parent.left
            anchors.leftMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            spacing: 9
            Text {
                visible: parent.parent.imageSource === ""
                text: parent.parent.mark
                font.family: root.iconFont
                font.pixelSize: 15
                color: parent.parent.ink
                width: 15
            }
            Image { visible: source.toString() !== ""; source: parent.parent.imageSource; width: 15; height: 15; asynchronous: true }
            Text {
                text: parent.parent.label
                textFormat: Text.PlainText
                color: parent.parent.ink
                font.family: root.fontName
                font.pixelSize: 13
                width: parent.parent.captionLimit
                elide: Text.ElideRight
            }
        }
    }

    component ThemeSlider: Controls.Slider {
        id: slider
        implicitHeight: 24
        background: Rectangle {
            x: slider.leftPadding
            y: slider.topPadding + (slider.availableHeight - 3) / 2
            width: slider.availableWidth; height: 3
            color: root.palette.selection
            Rectangle { width: slider.visualPosition * parent.width; height: parent.height; color: root.palette.accent }
        }
        handle: Rectangle {
            x: slider.leftPadding + slider.visualPosition * (slider.availableWidth - width)
            y: slider.topPadding + (slider.availableHeight - height) / 2
            width: 10; height: 10; radius: 5; color: root.palette.accent
        }
    }

    component PopupHeading: Text {
        color: root.palette.foreground
        font.family: root.fontName
        font.pixelSize: 14
        font.bold: true
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    component Detail: Text {
        color: root.palette.muted
        font.family: root.fontName
        font.pixelSize: 12
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    Variants {
        model: Quickshell.screens
        PanelWindow {
            id: panel
            required property var modelData
            screen: modelData
            anchors { top: true; left: true; right: true }
            implicitHeight: 26
            color: Qt.rgba(root.barBackground.r, root.barBackground.g, root.barBackground.b, backgroundAlpha)
            readonly property real backgroundAlpha: services.background === "opaque" ? 1
                : services.background === "transparent" ? 0
                : services.extended ? Math.max(0, Math.min(1, Number(Quickshell.env("STRIVON_PANEL_OPACITY") || "92") / 100)) : 0
            WlrLayershell.namespace: "strivon-bar"
            readonly property var localWorkspaces: root.workspaces.filter(ws => ws.output === screen?.name).sort((a,b) => a.idx - b.idx)
            readonly property var workspace: localWorkspaces.find(ws => ws.is_active)
            readonly property var localWindows: root.windows.filter(win => localWorkspaces.some(ws => ws.id === win.workspace_id))
            readonly property var activeWindow: localWindows.find(win => win.is_focused)
                || localWindows.find(win => win.id === workspace?.active_window_id) || null
            property string popupName: ""
            property real popupX: 0
            property Item popupAnchor: null
            property int monthOffset: 0
            property bool trayExpanded: false
            property var trayMenuItem: null
            property var traySubmenus: []
            readonly property var trayMenuEntries: traySubmenus.length
                ? traySubmenus[traySubmenus.length - 1].children : trayRootMenu.children
            QsMenuOpener { id: trayRootMenu; menu: panel.trayMenuItem?.menu ?? null }
            Component { id: traySubmenu; QsMenuOpener {} }
            function backTrayMenu() {
                const last = traySubmenus[traySubmenus.length - 1]
                traySubmenus = traySubmenus.slice(0, -1)
                last?.destroy()
            }
            property bool powerPercentage: false

            Component.onCompleted: root.panels = root.panels.concat([panel])
            Component.onDestruction: root.panels = root.panels.filter(item => item !== panel)
            function showPopup(kind, item) {
                if (popupName === kind) { dismiss(); return }
                if (popupName) dismiss()
                for (const other of root.panels) if (other !== panel && other.popupName) other.dismiss()
                services.show(kind)
                popupAnchor = item
                popupX = item ? item.mapToItem(barBody, item.width / 2, 0).x : width / 2
                popupName = kind
                monthOffset = 0
                popupKeys.forceActiveFocus()
            }
            function dismiss() {
                if (popupName === "bluetooth") root.stopDiscovery()
                popupName = ""
                popupAnchor = null
                while (traySubmenus.length) backTrayMenu()
                trayMenuItem = null
                services.detail = ""
            }
            function buttonAt(x, y) {
                let item = barBody.childAt(x, y)
                while (item && typeof item.pressed !== "function") {
                    const point = item.mapFromItem(barBody, x, y)
                    item = item.childAt(point.x, point.y)
                }
                return item && item.enabled ? item : null
            }
            function stepWindow(delta) {
                if (!activeWindow) return
                const grouped = activeWindow.app_id
                    ? localWindows.filter(win => win.app_id === activeWindow.app_id) : []
                const candidates = (grouped.length > 1 ? grouped
                    : localWindows.filter(win => win.workspace_id === workspace?.id))
                    .slice().sort((a,b) => a.id - b.id)
                if (candidates.length < 2) return
                const index = candidates.findIndex(win => win.id === activeWindow.id)
                const next = candidates[(index + delta + candidates.length) % candidates.length]
                root.action("focus-window", ["--id", String(next.id)])
            }
            function stepWorkspace(delta) {
                const index = localWorkspaces.findIndex(ws => ws.is_active)
                const next = localWorkspaces[Math.max(0, Math.min(localWorkspaces.length - 1, index + delta))]
                if (next) root.focusWorkspace(next.id)
            }

            Item {
                id: barBody
                anchors.fill: parent

                Row {
                    id: left
                    anchors.left: parent.left
                    anchors.leftMargin: 3
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 2

                    BarButton {
                        id: launcher
                        glyph: "󰆍"
                        hint: root.t("Launcher · Super+Space","Лаунчер · Super+Space")
                        onPressed: mouse => {
                            panel.dismiss()
                            if (mouse === Qt.RightButton) Quickshell.execDetached([root.binary, "open-terminal"])
                            else if (mouse === Qt.MiddleButton) panel.showPopup("session", launcher)
                            else root.launch("")
                        }
                    }
                    Repeater {
                        model: panel.localWorkspaces
                        BarButton {
                            id: wsButton
                            required property var modelData
                            caption: modelData.name || String(modelData.idx)
                            opacity: modelData.is_active || root.windows.some(win => win.workspace_id === modelData.id) ? 1 : 0.55
                            captionLimit: 65
                            selected: modelData.is_active
                            ink: modelData.is_urgent ? "#f7768e" : selected ? root.palette.accent : root.palette.foreground
                            hint: root.t("Workspace","Рабочий стол") + " " + caption
                            onPressed: mouse => {
                                if (mouse === Qt.RightButton) panel.showPopup("workspaces", wsButton)
                                else if (mouse === Qt.MiddleButton) panel.showPopup("layout", wsButton)
                                else root.focusWorkspace(modelData.id)
                            }
                            onScrolled: step => panel.stepWorkspace(-step)
                        }
                    }
                    BarButton {
                        id: overview
                        visible: false
                        glyph: "󰕮"
                        hint: root.t("Workspaces · right click for overview","Рабочие столы · правый клик для обзора")
                        selected: panel.popupName === "workspaces"
                        onPressed: mouse => mouse === Qt.RightButton
                            ? root.action("toggle-overview") : panel.showPopup("workspaces", overview)
                        onScrolled: step => panel.stepWorkspace(-step)
                    }
                    BarButton {
                        id: windowMode
                        visible: false
                        glyph: root.workspaceModes[panel.workspace?.id] === true ? "󰔶" : "󰝥"
                        hint: root.t("Workspace layout","Режим рабочего стола")
                        selected: panel.popupName === "layout"
                        onPressed: panel.showPopup("layout", windowMode)
                    }
                    BarButton {
                        id: activeApp
                        visible: services.extended && panel.activeWindow !== null && captionLimit >= 48
                        imageSource: root.iconFor(panel.activeWindow)
                        glyph: imageSource ? "" : "󰖯"
                        caption: panel.activeWindow?.title || panel.activeWindow?.app_id || ""
                        captionLimit: Math.max(0, Math.min(280, (panel.width - clockButton.width) / 2 - left.x - x - 42))
                        hint: root.t("Click to select a window · scroll to cycle","Клик — окна · ПКМ — режим · колесо — переключение")
                        selected: panel.popupName === "windows"
                        onPressed: mouse => panel.showPopup(mouse === Qt.RightButton ? "layout" : "windows", activeApp)
                        onScrolled: step => panel.stepWindow(-step)
                    }
                }

                BarButton {
                    id: clockButton
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.verticalCenter: parent.verticalCenter
                    caption: services.clockFormat.includes("ww")
                        ? root.locale.toString(clock.date, "d MMMM") + " W" + ClockModel.isoWeek(clock.date.getFullYear(), clock.date.getMonth(), clock.date.getDate()) + " " + clock.date.getFullYear()
                        : root.locale.toString(clock.date, panel.width > 740 ? services.clockFormat : "HH:mm")
                    selected: panel.popupName === "calendar"
                    onPressed: mouse => {
                        if (mouse === Qt.RightButton) {
                            const formats = ["dddd HH:mm", "HH:mm", "d MMMM 'W'ww yyyy"]
                            services.execute(["clock-format", formats[(formats.indexOf(services.clockFormat) + 1) % formats.length]])
                        } else if (mouse === Qt.MiddleButton) services.execute(["timezone"])
                        else panel.showPopup("calendar", clockButton)
                    }
                    onScrolled: step => {
                        if (panel.popupName !== "calendar") panel.showPopup("calendar", clockButton)
                        panel.monthOffset -= step
                    }
                }

                Row {
                    anchors.right: clockButton.left
                    anchors.rightMargin: 4
                    anchors.verticalCenter: parent.verticalCenter
                    BarButton {
                        visible: root.recording
                        glyph: "●"
                        ink: "#f7768e"
                        hint: root.t("Stop recording","Остановить запись")
                        onPressed: Quickshell.execDetached([root.binary, "capture", "record"])
                    }
                    BarButton {
                        id: notifications
                        visible: feedback.quiet || (services.extended && feedback.history.length > 0)
                        glyph: feedback.quiet ? "󰂛" : "󰂚"
                        hint: root.t("Notifications","Уведомления")
                        onPressed: mouse => {
                            if (mouse === Qt.RightButton) feedback.quiet = !feedback.quiet
                            else panel.showPopup("notifications", notifications)
                        }
                    }
                }
                Row {
                    anchors.left: clockButton.right
                    anchors.leftMargin: 4
                    anchors.verticalCenter: parent.verticalCenter
                    BarButton {
                        id: worldClockButton
                        glyph: "󰅐"
                        hint: root.t("World clocks","Мировые часы")
                        selected: panel.popupName === "world-clock"
                        onPressed: panel.showPopup("world-clock", worldClockButton)
                    }
                    BarButton {
                        visible: (services.read("updates").count || 0) > 0
                        glyph: "󰚰"
                        hint: root.t("Package updates: ", "Обновления пакетов: ") + services.read("updates").count
                        onPressed: root.launch("Update")
                    }
                }
                Row {
                    anchors.right: parent.right
                    anchors.rightMargin: 3
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 0

                    BarButton {
                        id: media
                        visible: services.extended && root.player !== null
                        glyph: root.player?.isPlaying ? "󰝚" : "󰎆"
                        caption: panel.width > 990 ? root.player?.trackTitle || root.player?.identity || "" : ""
                        captionLimit: Math.min(165, panel.width * 0.11)
                        hint: root.t("Click for media controls", "Клик — управление медиа")
                        selected: panel.popupName === "media"
                        onPressed: mouse => {
                            if (mouse === Qt.LeftButton || !root.player) panel.showPopup("media", media)
                            else if (mouse === Qt.MiddleButton && root.player?.canGoNext) root.player.next()
                            else if (mouse === Qt.RightButton && root.player?.canTogglePlaying) root.player.togglePlaying()
                        }
                        onScrolled: step => {
                            if (step > 0 && root.player?.canGoPrevious) root.player.previous()
                            if (step < 0 && root.player?.canGoNext) root.player.next()
                        }
                    }
                    Row {
                        id: trayGroup
                        visible: SystemTray.items.values.length > 0
                        property bool hoverExpanded: false
                        readonly property bool revealed: panel.trayExpanded || hoverExpanded || panel.popupName === "tray-item"
                        HoverHandler {
                            onHoveredChanged: {
                                if (hovered) {
                                    hideTray.stop()
                                    trayGroup.hoverExpanded = true
                                } else hideTray.restart()
                            }
                        }
                        Timer { id: hideTray; interval: 240; onTriggered: trayGroup.hoverExpanded = false }
                        Repeater {
                            model: SystemTray.items
                            BarButton {
                                id: trayItem
                                required property var modelData
                                visible: trayGroup.revealed && !root.hiddenTrayIds.includes(modelData.id)
                                imageSource: modelData.icon
                                glyph: imageSource ? "" : "󰘔"
                                hint: [modelData.tooltipTitle || modelData.title, modelData.tooltipDescription].filter(Boolean).join("\n")
                                onPressed: mouse => {
                                    if ((mouse === Qt.RightButton || modelData.onlyMenu) && modelData.hasMenu) {
                                        panel.showPopup("tray-item", trayItem)
                                        if (panel.popupName === "tray-item") panel.trayMenuItem = modelData
                                    } else if (mouse === Qt.MiddleButton) modelData.secondaryActivate()
                                    else modelData.activate()
                                }
                                onScrolled: step => modelData.scroll(step * 120, false)

                            }
                        }
                        BarButton {
                            id: tray
                            glyph: trayGroup.revealed ? "›" : "‹"
                            hint: root.t("System tray", "Системный трей")
                            onPressed: mouse => {
                                if (mouse === Qt.RightButton) panel.showPopup("tray", tray)
                                else panel.trayExpanded = !panel.trayExpanded
                            }
                        }
                    }
                    BarButton {
                        id: keyboard
                        visible: services.extended && root.layoutNames.length > 1
                        caption: root.layoutNames[root.layoutIndex]?.match(/[A-Za-zА-Яа-я]{2}/)?.[0].toUpperCase() || ""
                        hint: root.layoutNames[root.layoutIndex] || ""
                        selected: panel.popupName === "keyboard"
                        onPressed: mouse => mouse === Qt.RightButton ? panel.showPopup("keyboard", keyboard) : root.action("switch-layout", ["next"])
                        onScrolled: step => root.action("switch-layout", [step > 0 ? "prev" : "next"])
                    }
                    BarButton {
                        id: bluetooth
                        visible: root.adapter !== null
                        glyph: !root.adapter?.enabled ? "󰂲" : root.btDevices.some(device => device.connected) ? "󰂱" : "󰂯"
                        hint: !root.adapter?.enabled ? root.t("Bluetooth off","Bluetooth выключен")
                            : root.btDevices.filter(device => device.connected).map(device => device.name).join(", ") || "Bluetooth"
                        selected: panel.popupName === "bluetooth"
                        onPressed: mouse => {
                            if (mouse === Qt.RightButton && root.adapter) root.adapter.enabled = !root.adapter.enabled
                            else panel.showPopup("bluetooth", bluetooth)
                        }
                    }
                    BarButton {
                        id: sound
                        visible: root.sink !== null
                        glyph: root.sink?.audio.muted ? "󰝟" : root.sink?.audio.volume < 0.35 ? "󰕿" : root.sink?.audio.volume < 0.65 ? "󰖀" : "󰕾"
                        hint: (root.sink?.description || root.t("Audio", "Звук")) + " · " + Math.round((root.sink?.audio.volume || 0) * 100) + "%"
                        selected: panel.popupName === "audio"
                        onPressed: mouse => {
                            if (mouse === Qt.RightButton) {
                                const mute = Boolean((root.sink && !root.sink.audio.muted) || (root.source && !root.source.audio.muted))
                                if (root.sink) root.sink.audio.muted = mute
                                if (root.source) root.source.audio.muted = mute
                            } else panel.showPopup("audio", sound)
                        }
                        onScrolled: step => {
                            if (root.sink) root.sink.audio.volume = Math.max(0, Math.min(1, root.sink.audio.volume + step * 0.05))
                        }
                    }
                    BarButton {
                        visible: services.extended && root.source !== null
                        glyph: root.source?.audio.muted ? "󰍭" : "󰍬"
                        hint: (root.source?.description || root.t("Microphone","Микрофон")) + " · " + Math.round((root.source?.audio.volume || 0) * 100) + "%"
                        onPressed: mouse => {
                            if (mouse === Qt.LeftButton && root.source) root.source.audio.muted = !root.source.audio.muted
                            else panel.showPopup("audio", sound)
                        }
                        onScrolled: step => {
                            if (root.source) root.source.audio.volume = Math.max(0, Math.min(1, root.source.audio.volume + step * 0.05))
                        }
                    }
                    BarButton {
                        id: network
                        visible: services.has("nmcli")
                        glyph: root.net.connections?.some(c => c.kind === "802-3-ethernet") ? "󰈀"
                            : root.net.connections?.some(c => c.kind === "802-11-wireless") ? "󰖩" : "󰖪"
                        hint: root.net.connections?.map(c => c.name).join(", ") || root.t("Network disconnected","Нет подключения")
                        selected: panel.popupName === "network"
                        onPressed: mouse => {
                            panel.showPopup("network", network)
                        }
                    }
                    BarButton {
                        id: display
                        glyph: root.brightness != null ? "󰃠" : "󰍹"
                        hint: root.t("Displays", "Мониторы") + (root.brightness == null ? "" : " · " + root.brightness + "%")
                        selected: panel.popupName === "display"
                        onPressed: panel.showPopup("display", display)
                        onScrolled: step => {
                            if (root.brightness != null) services.execute(["brightness", String(Math.max(1, Math.min(100, root.brightness + step * 5)))], "brightness")
                        }
                    }
                    BarButton {
                        id: power
                        visible: (root.battery?.isLaptopBattery ?? false) || Boolean(root.powerInfo.active)
                        glyph: {
                            if (!root.battery?.isLaptopBattery) return "󰐥"
                            if (!UPower.onBattery) return "󰂄"
                            const icons = ["󰂎","󰁺","󰁻","󰁼","󰁽","󰁾","󰁿","󰂀","󰂁","󰂂","󰁹"]
                            return icons[Math.max(0, Math.min(10, Math.round(root.battery.percentage * 10)))]
                        }
                        caption: panel.powerPercentage && root.battery?.isLaptopBattery ? Math.round(root.battery.percentage * 100) + "%" : ""
                        hint: [root.t("Power", "Питание"), root.powerInfo.active].filter(Boolean).join(" · ")
                        selected: panel.popupName === "power"
                        onPressed: mouse => {
                            if (mouse === Qt.RightButton && root.battery?.isLaptopBattery) panel.powerPercentage = !panel.powerPercentage
                            else panel.showPopup("power", power)
                        }
                    }
                }
            }

            PanelWindow {
                id: dropdown
                screen: panel.screen
                visible: panel.popupName !== ""
                anchors { top: true; bottom: true; left: true; right: true }
                color: "transparent"
                exclusionMode: ExclusionMode.Ignore
                WlrLayershell.layer: WlrLayer.Overlay
                WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
                WlrLayershell.namespace: "strivon-panel-dropdown"

                Item {
                    id: popupKeys
                    anchors.fill: parent
                    focus: true
                    Keys.onEscapePressed: {
                        if (panel.popupName === "tray-item" && panel.traySubmenus.length) panel.backTrayMenu()
                        else panel.dismiss()
                    }
                    function moveFocus(forward) {
                        const current = popupKeys.Window.activeFocusItem || popupKeys
                        current.nextItemInFocusChain(forward)?.forceActiveFocus()
                    }
                    Keys.onUpPressed: moveFocus(false)
                    Keys.onDownPressed: moveFocus(true)

                    MouseArea {
                        anchors.fill: parent
                        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                        onClicked: mouse => {
                            const button = mouse.y < panel.implicitHeight ? panel.buttonAt(mouse.x, mouse.y) : null
                            if (!button) { panel.dismiss(); return }
                            if (button !== panel.popupAnchor) panel.dismiss()
                            button.pressed(mouse.button)
                        }
                    }
                    Rectangle {
                        id: card
                        width: Math.min(dropdown.width - 16, ["media","windows","audio"].includes(panel.popupName) ? 330 : 270)
                        height: Math.min(dropdown.height - 44, popupColumn.implicitHeight + 36)
                        x: Math.max(8, Math.min(panel.popupX - width / 2, dropdown.width - width - 8))
                        y: panel.implicitHeight + 2
                        color: root.palette.background
                        border.color: root.palette.accent
                        border.width: 1
                        clip: true
                        opacity: dropdown.visible ? 1 : 0
                        Behavior on opacity { NumberAnimation { duration: 100 } }

                        MouseArea { anchors.fill: parent }
                        Flickable {
                            anchors.fill: parent
                            anchors.margins: 18
                            contentHeight: popupColumn.implicitHeight
                            clip: true
                            boundsBehavior: Flickable.StopAtBounds

                            Column {
                                id: popupColumn
                                width: parent.width
                                spacing: 4
                                Loader {
                                    width: parent.width
                                    sourceComponent: ({
                                        layout: layoutPopup, windows: windowsPopup, workspaces: workspacesPopup,
                                        media: mediaPopup, calendar: calendarPopup, "world-clock": worldClockPopup, audio: audioPopup,
                                        keyboard: keyboardPopup, tray: trayPopup, "tray-item": trayItemPopup, network: networkPopup, bluetooth: bluetoothPopup,
                                        power: powerPopup, display: displayPopup, notifications: notificationPopup, session: sessionPopup
                                    })[panel.popupName] || null
                                }
                            }
                        }
                    }
                }
            }

            Component {
                id: layoutPopup
                Column {
                    id: modeMenu
                    spacing: 10
                    PopupHeading { width: parent.width; text: "󰕰  " + root.t("Workspace layout", "Режим рабочего стола") }
                    RowLayout {
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: [{ floating: false, name: "Scrolling", glyph: "󰝥" },{ floating: true, name: "Floating", glyph: "󰔶" }]
                            BarButton {
                                required property var modelData
                                Layout.fillWidth: true
                                Layout.preferredHeight: 35
                                border.width: 1
                                border.color: selected ? root.palette.accent : root.palette.muted
                                caption: modelData.name
                                glyph: modelData.glyph
                                enabled: panel.workspace !== undefined
                                selected: enabled && (root.workspaceModes[panel.workspace.id] === true) === modelData.floating
                                onPressed: {
                                    const id = panel.workspace?.id
                                    if (id !== undefined) root.setWorkspaceMode(id, modelData.floating)
                                    panel.dismiss()
                                }
                            }
                        }
                    }
                    Rectangle { width: parent.width; height: 1; color: root.palette.selection }
                    Detail { width: parent.width; text: root.t("ACTIVE WINDOW", "АКТИВНОЕ ОКНО") }
                    Detail { width: parent.width; text: panel.activeWindow?.title || root.t("No active window","Нет активного окна") }
                    PopupRow {
                        width: parent.width
                        mark: panel.activeWindow?.is_floating ? "󰝥" : "󰔶"
                        label: panel.activeWindow?.is_floating ? root.t("Move to scrolling","Перевести в scrolling")
                            : root.t("Make floating","Сделать плавающим")
                        enabled: panel.activeWindow !== null
                        onPressed: {
                            const win = panel.activeWindow
                            if (win) root.setLayout(win.id, !win.is_floating)
                            panel.dismiss()
                        }
                    }
                }
            }

            Component {
                id: workspacesPopup
                Column {
                    spacing: 4
                    PopupHeading { width: parent.width; text: root.t("Workspaces","Рабочие столы") }
                    Repeater {
                        model: panel.localWorkspaces
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            label: modelData.name || root.t("Workspace", "Рабочий стол") + " " + modelData.idx
                            mark: modelData.is_active ? "●" : String(modelData.idx)
                            selected: modelData.is_active
                            onPressed: { panel.dismiss(); root.focusWorkspace(modelData.id) }
                        }
                    }
                    PopupRow {
                        width: parent.width; label: root.t("Overview", "Обзор"); mark: "▲"
                        onPressed: { panel.dismiss(); root.action("toggle-overview") }
                    }
                }
            }

            Component {
                id: windowsPopup
                Column {
                    spacing: 4
                    PopupHeading { width: parent.width; text: root.t("Windows on this display", "Окна на этом экране") }
                    Repeater {
                        model: panel.localWindows
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            label: modelData.title || modelData.app_id || root.t("Untitled window","Окно без названия")
                            mark: modelData.is_floating ? "󰉈" : "󰖯"
                            imageSource: root.iconFor(modelData)
                            selected: modelData.id === panel.activeWindow?.id
                            onPressed: { panel.dismiss(); root.action("focus-window", ["--id", String(modelData.id)]) }
                        }
                    }
                }
            }

            Component {
                id: mediaPopup
                Column {
                    id: mediaContent
                    spacing: 8
                    readonly property var playing: root.player
                    RowLayout {
                        width: parent.width
                        spacing: 10
                        Image {
                            Layout.preferredWidth: 55
                            Layout.preferredHeight: 55
                            visible: source.toString() !== ""
                            source: mediaContent.playing?.trackArtUrl || ""
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            PopupHeading { Layout.fillWidth: true; text: mediaContent.playing?.trackTitle || root.t("Nothing playing", "Сейчас ничего не играет") }
                            Detail { Layout.fillWidth: true; text: mediaContent.playing?.trackArtist || mediaContent.playing?.identity || "" }
                        }
                    }
                    Row {
                        anchors.horizontalCenter: parent.horizontalCenter
                        spacing: 10
                        BarButton { glyph: "󰒮"; hint: root.t("Previous", "Предыдущий"); enabled: root.player?.canGoPrevious ?? false; onPressed: root.player.previous() }
                        BarButton { glyph: root.player?.isPlaying ? "󰏤" : "󰐊"; enabled: root.player?.canTogglePlaying ?? false; onPressed: root.player.togglePlaying() }
                        BarButton { glyph: "󰒭"; hint: root.t("Next", "Следующий"); enabled: root.player?.canGoNext ?? false; onPressed: root.player.next() }
                    }
                    ThemeSlider {
                        width: parent.width
                        visible: (root.player?.length || 0) > 0 && (root.player?.canSeek || false)
                        from: 0; to: Math.max(1, root.player?.length || 0)
                        value: root.player?.position || 0
                        onMoved: if (root.player) root.player.position = value
                    }
                    Timer { running: root.player?.isPlaying ?? false; repeat: true; interval: 1000; onTriggered: root.player?.positionChanged() }
                    Repeater {
                        model: root.players.length > 1 ? root.players : []
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            label: modelData.identity
                            mark: "󰝚"
                            selected: modelData === root.player
                            onPressed: root.selectedPlayer = modelData
                        }
                    }
                }
            }

            Component {
                id: audioPopup
                Column {
                    spacing: 5
                    PopupHeading { width: parent.width; text: root.t("Sound", "Звук") }
                    Detail { width: parent.width; text: root.t("OUTPUT", "ВЫВОД") + "   " + Math.round((root.sink?.audio.volume || 0) * 100) + "%" }
                    ThemeSlider {
                        width: parent.width; enabled: root.sink !== null
                        from: 0; to: 1; value: root.sink?.audio.volume || 0
                        onMoved: if (root.sink) root.sink.audio.volume = value
                    }
                    Repeater {
                        model: root.outputDevices
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            label: modelData.description || modelData.nickname || modelData.name
                            mark: modelData === root.sink ? "✓" : "󰕾"
                            selected: modelData === root.sink
                            onPressed: Pipewire.preferredDefaultAudioSink = modelData
                        }
                    }
                    Detail { width: parent.width; text: root.t("INPUT", "ВВОД") + "   " + Math.round((root.source?.audio.volume || 0) * 100) + "%" }
                    ThemeSlider {
                        width: parent.width; enabled: root.source !== null
                        from: 0; to: 1; value: root.source?.audio.volume || 0
                        onMoved: if (root.source) root.source.audio.volume = value
                    }
                    Repeater {
                        model: root.inputDevices
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            label: modelData.description || modelData.nickname || modelData.name
                            mark: modelData === root.source ? "✓" : "󰍬"
                            selected: modelData === root.source
                            onPressed: Pipewire.preferredDefaultAudioSource = modelData
                        }
                    }
                    PopupRow {
                        width: parent.width; mark: "󰕾"; enabled: root.sink !== null
                        label: root.sink?.audio.muted ? root.t("Unmute output","Включить звук") : root.t("Mute output","Выключить звук")
                        onPressed: root.sink.audio.muted = !root.sink.audio.muted
                    }
                    PopupRow {
                        width: parent.width; mark: "󰍬"; enabled: root.source !== null
                        label: root.source?.audio.muted ? root.t("Unmute microphone","Включить микрофон") : root.t("Mute microphone","Выключить микрофон")
                        onPressed: root.source.audio.muted = !root.source.audio.muted
                    }
                    PwObjectTracker { objects: root.streams }
                    Repeater {
                        model: root.streams
                        Column {
                            required property var modelData
                            width: parent.width
                            Detail { width: parent.width; text: parent.modelData.description || parent.modelData.name }
                            ThemeSlider {
                                width: parent.width; from: 0; to: 1; value: parent.modelData.audio.volume
                                onMoved: parent.modelData.audio.volume = value
                            }
                        }
                    }
                    PopupRow {
                        visible: services.has("pavucontrol")
                        width: parent.width; mark: ""; label: root.t("Audio profiles and routing", "Профили и маршрутизация")
                        onPressed: { panel.dismiss(); Quickshell.execDetached(["pavucontrol", "-t", "5"]) }
                    }
                }
            }

            Component {
                id: keyboardPopup
                Column {
                    spacing: 4
                    PopupHeading { text: root.t("Keyboard layout", "Раскладка") }
                    Repeater {
                        model: root.layoutNames
                        PopupRow {
                            required property string modelData
                            required property int index
                            width: parent.width; label: modelData; mark: "󰌌"; selected: index === root.layoutIndex
                            onPressed: { panel.dismiss(); root.action("switch-layout", [String(index)]) }
                        }
                    }
                    PopupRow {
                        width: parent.width; label: root.t("Keyboard settings", "Настройки клавиатуры"); mark: ""
                        onPressed: { panel.dismiss(); root.launch("Keyboard") }
                    }
                }
            }

            Component {
                id: calendarPopup
                Column {
                    id: calendar
                    spacing: 6
                    readonly property date month: new Date(clock.date.getFullYear(), clock.date.getMonth() + panel.monthOffset, 1)
                    readonly property var weeks: ClockModel.monthGrid(month.getFullYear(), month.getMonth(), 1,
                        ClockModel.dateKey(clock.date.getFullYear(), clock.date.getMonth(), clock.date.getDate()))
                    RowLayout {
                        width: parent.width
                        BarButton { caption: "‹"; onPressed: panel.monthOffset-- }
                        PopupHeading { Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; text: root.locale.toString(calendar.month, "MMMM yyyy") }
                        BarButton { caption: "›"; onPressed: panel.monthOffset++ }
                    }
                    Grid {
                        width: parent.width
                        columns: 8
                        Repeater {
                            model: 56
                            Text {
                                required property int index
                                readonly property int column: index % 8
                                readonly property int rowIndex: Math.floor(index / 8) - 1
                                readonly property var day: rowIndex >= 0 && column > 0 ? calendar.weeks[rowIndex].days[column - 1] : null
                                width: parent.width / 8
                                height: 23
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                text: rowIndex < 0 ? (column === 0 ? "#" : root.locale.dayName(column, Locale.ShortFormat))
                                    : column === 0 ? calendar.weeks[rowIndex].week : day.day
                                color: day?.today ? root.palette.accent : !day?.inMonth ? root.palette.muted : root.palette.foreground
                                font.family: root.fontName
                                font.pixelSize: 11
                                font.bold: day?.today ?? false
                            }
                        }
                        WheelHandler { onWheel: event => { if (event.angleDelta.y) panel.monthOffset -= Math.sign(event.angleDelta.y) } }
                    }
                }
            }

            Component {
                id: worldClockPopup
                Column {
                    spacing: 4
                    PopupHeading { width: parent.width; text: root.t("World clocks","Мировые часы") }
                    Repeater {
                        model: services.read("world-clock").cities || []
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            mark: "󰅐"
                            label: modelData.city + "   " + modelData.time
                            hint: root.t("Right click to remove","ПКМ — удалить")
                            onPressed: mouse => {
                                if (mouse === Qt.RightButton) services.execute(["world-clock-remove", modelData.zone], "world-clock")
                            }
                        }
                    }
                    PopupRow {
                        width: parent.width; mark: "+"; label: root.t("Add timezone","Добавить часовой пояс")
                        onPressed: { panel.dismiss(); services.execute(["world-clock-add"]) }
                    }
                    Connections {
                        target: clock
                        function onDateChanged() { services.refresh("world-clock") }
                    }
                }
            }

            Component {
                id: networkPopup
                Column {
                    id: netPopup
                    property var passwordNetwork: null
                    property var forgetNetwork: null
                    property bool scanOwned: false
                    Component.onCompleted: {
                        if (root.wifiDevice && Networking.wifiEnabled && !root.wifiDevice.scannerEnabled) {
                            scanOwned = true
                            root.wifiDevice.scannerEnabled = true
                        }
                    }
                    Component.onDestruction: {
                        if (scanOwned && root.wifiDevice) root.wifiDevice.scannerEnabled = false
                    }
                    spacing: 4
                    readonly property var networkDetails: services.read("network-panel")
                    PopupHeading { width: parent.width; text: root.t("Network", "Сеть") }
                    Detail { width: parent.width; visible: text !== ""; text: services.error; wrapMode: Text.Wrap }
                    Repeater {
                        model: root.net.connections || []
                        PopupRow {
                            required property var modelData
                            width: parent.width; mark: "✓"; label: modelData.name
                            hint: root.t("Right click to disconnect", "ПКМ — отключить")
                            onPressed: mouse => { if (mouse === Qt.RightButton) services.execute(["network-down", modelData.uuid], "network") }
                        }
                    }
                    PopupRow {
                        visible: root.net.wifiAvailable === true
                        width: parent.width; mark: root.net.radio ? "󰖩" : "󰖪"
                        label: root.net.radio ? root.t("Turn off Wi-Fi","Выключить Wi-Fi") : root.t("Turn on Wi-Fi","Включить Wi-Fi")
                        onPressed: services.execute(["wifi-radio", root.net.radio ? "off" : "on"], "network")
                    }
                    PopupRow {
                        visible: root.net.wifiAvailable && root.net.radio === true; width: parent.width; mark: "↻"
                        label: root.t("Scan for Wi-Fi", "Найти сети Wi-Fi")
                        onPressed: services.execute(["wifi-scan"], "network")
                    }
                    Repeater {
                        model: Networking.wifiEnabled && root.wifiDevice
                            ? root.wifiDevice.networks.values.slice().sort((a,b) => Number(b.connected) - Number(a.connected) || b.signalStrength - a.signalStrength) : []
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            mark: modelData.connected ? "✓" : modelData.security === WifiSecurityType.Open ? "󰖩" : "󰌾"
                            label: modelData.name + " · " + Math.round(modelData.signalStrength * 100) + "%" + (modelData.stateChanging ? " …" : "")
                            hint: modelData.known ? root.t("Right click to forget","ПКМ — забыть сеть") : ""
                            onPressed: mouse => {
                                if (mouse === Qt.RightButton && modelData.known) netPopup.forgetNetwork = modelData
                                else if (modelData.connected) return
                                else if (modelData.known || [WifiSecurityType.Open, WifiSecurityType.Owe].includes(modelData.security)) modelData.connect()
                                else if ([WifiSecurityType.Sae, WifiSecurityType.Wpa2Psk, WifiSecurityType.WpaPsk].includes(modelData.security)) {
                                    netPopup.passwordNetwork = modelData
                                    password.clear()
                                    password.forceActiveFocus()
                                } else {
                                    services.execute(["wifi-ask", modelData.name])
                                    panel.dismiss()
                                }
                            }
                            Connections {
                                target: modelData
                                function onConnectionFailed(reason) {
                                    services.error = root.t("Connection failed: ","Ошибка подключения: ") + ConnectionFailReason.toString(reason)
                                }
                            }
                        }
                    }
                    Controls.TextField {
                        id: password
                        visible: netPopup.passwordNetwork !== null
                        width: parent.width
                        echoMode: TextInput.Password
                        placeholderText: netPopup.passwordNetwork?.name || ""
                        font.family: root.fontName
                        color: root.palette.foreground
                        background: Rectangle { color: root.palette.selection; border.color: root.palette.border }
                        onAccepted: {
                            if (!text || !netPopup.passwordNetwork) return
                            netPopup.passwordNetwork.connectWithPsk(text)
                            clear()
                            netPopup.passwordNetwork = null
                            popupKeys.forceActiveFocus()
                        }
                        Keys.onEscapePressed: {
                            clear()
                            netPopup.passwordNetwork = null
                            popupKeys.forceActiveFocus()
                        }
                    }
                    PopupRow {
                        visible: netPopup.forgetNetwork !== null
                        width: parent.width; mark: "×"
                        label: root.t("Confirm forget: ","Забыть сеть: ") + (netPopup.forgetNetwork?.name || "")
                        onPressed: {
                            const device = netPopup.forgetNetwork
                            netPopup.forgetNetwork = null
                            device?.forget()
                        }
                    }
                    Repeater {
                        model: parent.networkDetails.saved?.filter(connection => connection.kind !== "802-11-wireless") || []
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            mark: modelData.kind === "802-11-wireless" ? "󰆓" : "󰒃"
                            label: modelData.name
                            hint: root.t("Click to connect", "Нажмите для подключения")
                            onPressed: { panel.dismiss(); services.execute(["network-up", modelData.uuid]) }
                        }
                    }
                    PopupRow {
                        visible: services.has("nmtui")
                        width: parent.width; mark: ""; label: root.t("Edit connections", "Управление подключениями")
                        onPressed: { panel.dismiss(); services.execute(["network-manage"]) }
                    }
                }
            }

            Component {
                id: bluetoothPopup
                Column {
                    id: btContent
                    property var forgetDevice: null
                    spacing: 4
                    PopupHeading { width: parent.width; text: "Bluetooth" }
                    PopupRow {
                        width: parent.width; mark: root.adapter?.enabled ? "󰂯" : "󰂲"
                        enabled: root.adapter !== null
                        label: root.adapter?.enabled ? root.t("Turn off Bluetooth","Выключить Bluetooth") : root.t("Turn on Bluetooth","Включить Bluetooth")
                        onPressed: root.adapter.enabled = !root.adapter.enabled
                    }
                    PopupRow {
                        visible: root.adapter?.enabled ?? false
                        width: parent.width; mark: "↻"
                        label: root.adapter?.discovering ? root.t("Scanning…","Поиск устройств…") : root.t("Scan for devices","Найти устройства")
                        onPressed: {
                            if (root.ownsDiscovery) root.stopDiscovery()
                            else if (!root.adapter.discovering) {
                                root.ownsDiscovery = true
                                root.adapter.discovering = true
                            }
                        }
                    }
                    Repeater {
                        model: root.adapter?.enabled ? root.btDevices.filter(dev => dev.adapter === root.adapter && (dev.paired || dev.connected || root.adapter.discovering)) : []
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            mark: modelData.connected ? "✓" : (modelData.icon || "").includes("audio") ? "󰋋" : "󰂰"
                            label: (modelData.name || modelData.address) + (modelData.batteryAvailable ? " · " + Math.round(modelData.battery * 100) + "%" : "")
                                + (modelData.pairing ? " …" : "")
                            hint: modelData.connected ? root.t("Disconnect", "Отключить") : modelData.paired
                                ? root.t("Connect · right click to forget","Подключить · ПКМ — забыть") : root.t("Pair device","Сопрячь устройство")
                            onPressed: mouse => {
                                if (mouse === Qt.RightButton && modelData.paired) btContent.forgetDevice = modelData
                                else if (modelData.connected) modelData.disconnect()
                                else if (modelData.pairing) modelData.cancelPair()
                                else if (modelData.paired) modelData.connect()
                                else modelData.pair()
                            }
                        }
                    }
                    PopupRow {
                        visible: btContent.forgetDevice !== null
                        width: parent.width; mark: "×"
                        label: root.t("Confirm forget: ","Забыть устройство: ") + (btContent.forgetDevice?.name || "")
                        onPressed: {
                            const device = btContent.forgetDevice
                            btContent.forgetDevice = null
                            device?.forget()
                        }
                    }
                    PopupRow {
                        visible: services.has("bluetoothctl")
                        width: parent.width; mark: ""; label: root.t("Pair with PIN in terminal", "Сопряжение с PIN в терминале")
                        onPressed: { panel.dismiss(); services.execute(["bt-manage"]) }
                    }
                }
            }

            Component {
                id: powerPopup
                Column {
                    spacing: 4
                    PopupHeading { width: parent.width; text: root.t("Power","Питание") }
                    Detail {
                        width: parent.width; visible: root.battery?.isLaptopBattery ?? false
                        text: {
                            const seconds = UPower.onBattery ? root.battery?.timeToEmpty : root.battery?.timeToFull
                            const time = seconds > 0 ? " · " + Math.floor(seconds / 3600) + ":" + String(Math.floor(seconds / 60) % 60).padStart(2, "0") : ""
                            return Math.round((root.battery?.percentage || 0) * 100) + "% · "
                                + (UPower.onBattery ? root.t("On battery","От батареи") : root.t("Plugged in","От сети")) + time
                        }
                    }
                    Detail { width: parent.width; visible: text !== ""; text: services.error; wrapMode: Text.Wrap }
                    Repeater {
                        model: root.powerInfo.profiles || []
                        PopupRow {
                            required property string modelData
                            width: parent.width
                            mark: selected ? "✓" : "󰐥"
                            label: ({performance: root.t("Performance","Производительность"), balanced: root.t("Balanced","Сбалансированный"), "power-saver": root.t("Power saver","Экономия энергии")})[modelData]
                            selected: root.powerInfo.active === modelData
                            onPressed: services.execute(["profile", modelData], "power")
                        }
                    }
                }
            }

            Component {
                id: displayPopup
                Column {
                    id: outputCard
                    readonly property var output: services.read("display")[panel.screen?.name]
                    readonly property var mode: output?.modes?.[output.current_mode]
                    spacing: 4
                    PopupHeading { width: parent.width; text: root.t("Monitor","Монитор") }
                    Detail { width: parent.width; text: panel.screen?.name || "" }
                    Detail {
                        width: parent.width; visible: Boolean(outputCard.mode)
                        text: outputCard.mode ? outputCard.mode.width + "×" + outputCard.mode.height
                            + " · " + Number((outputCard.mode.refresh_rate / 1000).toFixed(2)) + " Hz"
                            + " · " + (outputCard.output.logical?.scale || 1) + "×" : ""
                    }
                    Detail { width: parent.width; visible: root.brightness != null; text: root.t("Brightness","Яркость") + " · " + root.brightness + "%" }
                    ThemeSlider {
                        visible: root.brightness != null
                        width: parent.width; from: 1; to: 100; value: root.brightness ?? 100
                        onPressedChanged: { if (!pressed) services.execute(["brightness", String(Math.round(value))], "brightness") }
                    }
                    PopupRow {
                        width: parent.width; mark: ""; label: root.t("Display settings","Настройки мониторов")
                        onPressed: { panel.dismiss(); root.launch("Displays") }
                    }
                }
            }

            Component {
                id: trayItemPopup
                Column {
                    spacing: 2
                    PopupHeading { width: parent.width; text: panel.trayMenuItem?.title || root.t("Application menu", "Меню приложения") }
                    PopupRow {
                        visible: panel.traySubmenus.length > 0
                        width: parent.width; mark: "‹"; label: root.t("Back", "Назад")
                        onPressed: panel.backTrayMenu()
                    }
                    Repeater {
                        model: panel.trayMenuEntries
                        Loader {
                            id: trayEntry
                            required property var modelData
                            width: parent.width
                            sourceComponent: modelData.isSeparator ? separator : actionRow
                            Component {
                                id: separator
                                Item {
                                    implicitHeight: 5
                                    Rectangle {
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: parent.width; height: 1; color: root.palette.border; opacity: 0.55
                                    }
                                }
                            }
                            Component {
                                id: actionRow
                                PopupRow {
                                    implicitHeight: 25
                                    enabled: trayEntry.modelData.enabled
                                    mark: trayEntry.modelData.hasChildren ? "›"
                                        : trayEntry.modelData.checkState === Qt.Checked ? "✓" : ""
                                    label: trayEntry.modelData.text.replace(/&(.)/g, "$1")
                                    onPressed: {
                                        const entry = trayEntry.modelData
                                        if (entry.hasChildren) {
                                            const opener = traySubmenu.createObject(panel, {menu: entry})
                                            panel.traySubmenus = panel.traySubmenus.concat([opener])
                                        } else {
                                            entry.triggered()
                                            panel.dismiss()
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Component {
                id: trayPopup
                Column {
                    spacing: 4
                    PopupHeading { width: parent.width; text: root.t("System tray","Системный трей") }
                    Repeater {
                        model: SystemTray.items
                        PopupRow {
                            required property var modelData
                            width: parent.width
                            imageSource: modelData.icon
                            label: (root.hiddenTrayIds.includes(modelData.id) ? root.t("Show ","Показать ") : root.t("Hide ","Скрыть "))
                                + (modelData.title || modelData.id)
                            onPressed: services.execute(["tray-toggle", modelData.id])
                        }
                    }
                }
            }

            Component {
                id: notificationPopup
                Column {
                    spacing: 4
                    PopupHeading { width: parent.width; text: root.t("Notifications","Уведомления") }
                    PopupRow {
                        width: parent.width; mark: feedback.quiet ? "✓" : "󰂚"; label: root.t("Do not disturb","Не беспокоить")
                        onPressed: feedback.quiet = !feedback.quiet
                    }
                    Repeater {
                        model: feedback.history
                        Detail {
                            required property var modelData
                            width: parent.width
                            text: modelData.summary + (modelData.body ? "\n" + modelData.body : "")
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                    }
                }
            }

            Component {
                id: sessionPopup
                Column {
                    spacing: 4
                    PopupHeading { width: parent.width; text: "Strivon" }
                    PopupRow {
                        width: parent.width; mark: "󰐥"; label: root.t("Session controls","Управление сессией")
                        onPressed: { panel.dismiss(); root.launch("System") }
                    }
                    PopupRow {
                        width: parent.width; mark: "󰕮"
                        label: services.extended ? root.t("Use Omarchy profile","Профиль Omarchy") : root.t("Use Strivon profile","Профиль Strivon")
                        onPressed: { panel.dismiss(); Quickshell.execDetached([root.barBinary, "bar-profile", services.extended ? "omarchy" : "strivon"]) }
                    }
                    PopupRow {
                        width: parent.width; mark: "󰏘"
                        label: panel.backgroundAlpha === 1 ? root.t("Make bar transparent", "Сделать панель прозрачной")
                            : root.t("Make bar opaque", "Сделать панель непрозрачной")
                        onPressed: services.execute(["background", panel.backgroundAlpha === 1 ? "transparent" : "opaque"])
                    }
                    PopupRow {
                        visible: feedback.notificationServer
                        width: parent.width; mark: "󰂚"; label: root.t("Notifications","Уведомления")
                        onPressed: panel.showPopup("notifications", null)
                    }
                }
            }
        }
    }
}
