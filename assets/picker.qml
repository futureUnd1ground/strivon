import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

Scope {
    id: root
    property var request: ({rows: [], title: "", input: false, language: "en", palette: { background: "#181923", foreground: "#b9bbcc", muted: "#878b9d", accent: "#8fa9db", selection: "#23242f", border: "#a3acc7" }})
    property var results: []
    property string query: ""
    property int cursor: 0
    property bool completed: false
    property string page: ""
    property var parents: []
    readonly property string title: request.graph ? (request.graph.titles[page] || page) : request.title
    property int pinnedTop: -1
    Timer {
        id: handoff
        interval: 450
        onTriggered: { panel.visible = false; root.pinnedTop = -1 }
    }
    readonly property bool standalone: !!Quickshell.env("STRIVON_PICKER_INPUT")
    IpcHandler {
        target: "strivon-picker"
        function present(input: string, output: string, outputName: string): bool {
            if (panel.visible && !root.completed) return false
            handoff.stop()
            if (!panel.visible) root.pinnedTop = -1
            source.path = input
            destination.path = output
            panel.screen = Quickshell.screens.find(screen => screen.name === outputName) || null
            return root.loadRequest()
        }
        function cancel(): void { root.finish(null, false) }
    }
    readonly property bool russian: request.language === "ru"
    readonly property var palette: results[cursor]?.palette || request.palette
    readonly property color foreground: palette.foreground
    readonly property color muted: palette.muted
    readonly property color accent: palette.accent
    readonly property color background: palette.background
    readonly property color selection: palette.selection

    function loadRequest() {
        try { request = JSON.parse(source.text()) } catch (_) { return false }
        completed = false
        page = request.graph?.page || ""
        parents = request.graph?.parents || []
        field.text = ""
        filter("")
        panel.visible = true
        field.forceActiveFocus()
        return true
    }

    FileView {
        id: source
        path: Quickshell.env("STRIVON_PICKER_INPUT")
        blockLoading: true
        blockAllReads: true
        printErrors: true
    }

    FileView {
        id: destination
        path: Quickshell.env("STRIVON_PICKER_OUTPUT")
        blockWrites: true
        printErrors: false
    }

    Component.onCompleted: if (standalone) Qt.callLater(loadRequest)

    function finish(value, keepSurface) {
        if (completed || !panel.visible) return
        completed = true
        if (keepSurface && !standalone) {
            pinnedTop = card.y
            handoff.restart()
        } else {
            panel.visible = false
            pinnedTop = -1
        }
        destination.setText(JSON.stringify(value))
        if (standalone) Qt.quit()
    }

    function openPage(target) {
        if (pinnedTop < 0) pinnedTop = card.y
        page = target
        field.text = ""
        filter("")
        field.forceActiveFocus()
    }

    function back() {
        if (request.graph && parents.length) {
            const target = parents[parents.length - 1]
            parents = parents.slice(0, -1)
            openPage(target)
        } else finish(null, false)
    }

    function activate(row) {
        if (!row || completed) return
        if (!request.graph) { finish(row.index, row.branch); return }
        if (row.target !== null && row.target !== undefined) {
            parents = parents.concat([page])
            openPage(row.target)
        } else finish({index: row.index, page, parents}, false)
    }

    function rank(haystack, term) {
        const direct = haystack.indexOf(term)
        if (direct >= 0) return 100 - Math.min(60, direct)
        let previous = -1
        let score = 30
        for (const letter of term) {
            const next = haystack.indexOf(letter, previous + 1)
            if (next < 0) return -1
            if (previous >= 0) score -= Math.min(6, next - previous - 1)
            previous = next
        }
        return Math.max(0, score)
    }

    function filter(value) {
        query = value
        const terms = value.toLowerCase().trim().split(/\s+/).filter(Boolean)
        const here = request.graph ? (request.graph.groups[page] || []).map(index => request.rows[index]) : request.rows
        let items = request.graph && page === "All apps" ? here : request.rows
        if (!terms.length) items = here.filter(row => !row.search_only)
        else {
            const scored = []
            for (const row of items) {
                const haystack = (row.label + " " + row.keywords + " " + (row.description || "") + " " + row.detail).toLowerCase()
                const label = row.label.toLowerCase()
                let score = 0
                let matches = true
                for (const term of terms) {
                    const value = rank(haystack, term)
                    if (value < 0) { matches = false; break }
                    score += value + (label.startsWith(term) ? 70 : 0)
                }
                if (matches) scored.push({ row, score })
            }
            scored.sort((a,b) => b.score - a.score)
            items = scored.map(item => item.row)
        }
        results = items
        cursor = terms.length ? 0 : Math.max(0, items.findIndex(row => row.initial))
        list.positionViewAtBeginning()
        if (cursor > 0) list.positionViewAtIndex(cursor, ListView.Contain)
    }

    function move(delta) {
        if (!results.length) return
        cursor = (cursor + delta + results.length) % results.length
        list.positionViewAtIndex(cursor, ListView.Contain)
    }

    function choose() {
        if (request.input) finish(query)
        else if (results.length) activate(results[cursor])
    }

    PanelWindow {
        id: panel
        visible: false
        color: "transparent"
        anchors { top: true; bottom: true; left: true; right: true }
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
        WlrLayershell.namespace: "strivon-launcher"

        Rectangle {
            anchors.fill: parent
            color: "#31000000"
            MouseArea {
                anchors.fill: parent
                onClicked: event => {
                    if (event.x < card.x || event.x >= card.x + card.width
                            || event.y < card.y || event.y >= card.y + card.height)
                        root.finish(null, false)
                }
            }
        }

        Rectangle {
            id: card
            anchors.horizontalCenter: parent.horizontalCenter
            y: root.pinnedTop < 0 ? Math.max(12, (parent.height - height) / 2)
                : Math.max(12, Math.min(root.pinnedTop, parent.height - height - 12))
            readonly property bool gallery: !!root.request.image_gallery && panel.width > 620
            width: Math.min(panel.width - 30, gallery ? 820 : (root.request.root_menu || root.request.graph && !root.page) ? 345 : root.request.input ? 430 : 400)
            height: Math.min(panel.height - 30, 20 + 38 + (root.request.input ? 0 : 6 + Math.max(gallery ? 230 : 50, list.height)) + 38)
            color: root.background
            border.width: 2
            border.color: root.palette.border
            clip: true
            opacity: panel.visible ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 110; easing.type: Easing.OutCubic } }
            Text {
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 9
                anchors.horizontalCenter: parent.horizontalCenter
                text: root.russian ? "↑↓ Выбор   Enter Открыть   Esc Назад" : "↑↓ Select   Enter Open   Esc Back"
                font.family: root.request.font || "JetBrains Mono"
                font.pixelSize: 10
                color: root.muted
            }
            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.RightButton
                onClicked: root.finish(null, false)
            }

            Text {
                anchors.left: field.left
                anchors.verticalCenter: field.verticalCenter
                text: root.request.root_menu ? (root.russian ? "Поиск…" : "Go…") : root.title + "…"
                color: root.muted
                font.family: root.request.font || "JetBrains Mono"
                font.pixelSize: 15
                visible: !field.text
                width: field.width
                elide: Text.ElideRight
            }

            TextInput {
                id: field
                anchors.top: parent.top
                anchors.topMargin: 18
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 20
                anchors.rightMargin: card.gallery ? Math.floor(card.width * 0.53) : 20
                height: 39
                focus: true
                clip: true
                color: root.foreground
                selectionColor: root.selection
                font.family: root.request.font || "JetBrains Mono"
                font.pixelSize: 15
                verticalAlignment: TextInput.AlignVCenter
                onTextEdited: root.filter(text)
                Keys.onPressed: event => {
                    const ctrl = event.modifiers & Qt.ControlModifier
                    const letter = event.text.toLowerCase()
                    if (event.key === Qt.Key_Escape || (!text && (event.key === Qt.Key_Backspace || event.key === Qt.Key_Left))) root.back()
                    else if (event.key === Qt.Key_Down || (ctrl && (event.key === Qt.Key_J || event.key === Qt.Key_N || letter === "о" || letter === "т"))) root.move(1)
                    else if (event.key === Qt.Key_Up || (ctrl && (event.key === Qt.Key_K || event.key === Qt.Key_P || letter === "л" || letter === "з"))) root.move(-1)
                    else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || (!text && event.key === Qt.Key_Right)) root.choose()
                    else if (event.key === Qt.Key_PageDown) root.move(6)
                    else if (event.key === Qt.Key_PageUp) root.move(-6)
                    else return
                    event.accepted = true
                }
            }

            ListView {
                id: list
                anchors.top: field.bottom
                anchors.topMargin: 1
                anchors.left: field.left
                anchors.right: field.right
                height: Math.min(contentHeight, panel.height - 125, root.request.root_menu ? 540 : 480)
                visible: !root.request.input
                model: root.results
                spacing: 3
                clip: true
                boundsBehavior: Flickable.StopAtBounds

                // Pointer position is measured against the list viewport. Moving a
                // delegate under the mouse must not change the keyboard selection.
                HoverHandler {
                    cursorShape: Qt.PointingHandCursor
                    property point previous: Qt.point(-1, -1)
                    onPointChanged: {
                        if (!hovered) return
                        const pos = point.position
                        if (pos.x === previous.x && pos.y === previous.y) return
                        previous = pos
                        const index = list.indexAt(pos.x + list.contentX, pos.y + list.contentY)
                        if (index >= 0) root.cursor = index
                    }
                }

                delegate: Rectangle {
                    id: row
                    required property int index
                    required property var modelData
                    readonly property bool selected: root.cursor === index
                    width: list.width
                    height: detail.visible ? 58 : 50
                    color: selected ? root.selection : "transparent"

                    Text {
                        anchors.left: parent.left
                        anchors.leftMargin: 9
                        anchors.verticalCenter: parent.verticalCenter
                        width: 35
                        horizontalAlignment: Text.AlignHCenter
                        visible: !appIcon.visible
                        text: row.modelData.icon
                        color: row.selected ? root.accent : root.foreground
                        font.family: "Symbols Nerd Font"
                        font.pixelSize: 18
                    }

                    Image {
                        id: appIcon
                        anchors.left: parent.left
                        anchors.leftMargin: 17
                        anchors.verticalCenter: parent.verticalCenter
                        width: 18
                        height: 18
                        sourceSize.width: 24
                        sourceSize.height: 24
                        source: !row.modelData.app_icon ? "" : row.modelData.app_icon.startsWith("/")
                            ? "file://" + row.modelData.app_icon : Quickshell.iconPath(row.modelData.app_icon, true)
                        visible: status === Image.Ready
                        asynchronous: true
                    }

                    Column {
                        anchors.left: parent.left
                        anchors.leftMargin: row.modelData.icon || row.modelData.app_icon ? 49 : 14
                        anchors.right: parent.right
                        anchors.rightMargin: 23
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 2
                        Text {
                            width: parent.width
                            text: row.modelData.label
                            color: row.selected ? root.accent : root.foreground
                            font.family: root.request.font || "JetBrains Mono"
                            font.pixelSize: 16
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                        }
                        Text {
                            id: detail
                            width: parent.width
                            visible: !!row.modelData.description || (!!root.query && !!row.modelData.detail)
                            text: row.modelData.description || row.modelData.detail
                            color: root.muted
                            font.family: root.request.font || "JetBrains Mono"
                            font.pixelSize: 12
                            elide: row.modelData.description ? Text.ElideRight : Text.ElideLeft
                            textFormat: Text.PlainText
                        }
                    }

                    Text {
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        anchors.verticalCenter: parent.verticalCenter
                        text: row.modelData.branch ? "›" : ""
                        color: root.muted
                        font.pixelSize: 17
                    }


                }
            }

            MouseArea {
                anchors.fill: list
                visible: list.visible
                acceptedButtons: Qt.LeftButton
                cursorShape: Qt.PointingHandCursor
                onClicked: event => {
                    const index = list.indexAt(event.x + list.contentX, event.y + list.contentY)
                    if (index >= 0) root.activate(root.results[index])
                }
                onWheel: event => {
                    const delta = event.pixelDelta.y || event.angleDelta.y / 2
                    const end = list.originY + Math.max(0, list.contentHeight - list.height)
                    list.contentY = Math.max(list.originY, Math.min(end, list.contentY - delta))
                    event.accepted = true
                }
            }

            Rectangle {
                visible: card.gallery
                anchors.top: parent.top
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.margins: 20
                width: Math.floor(card.width * 0.48)
                color: root.selection
                Image {
                    anchors.fill: parent
                    anchors.margins: 3
                    source: root.results[root.cursor]?.image_preview || ""
                    fillMode: Image.PreserveAspectFit
                    sourceSize.width: 700
                    sourceSize.height: 450
                    asynchronous: true
                    cache: false
                }
            }

            Text {
                anchors.left: field.left
                anchors.top: field.bottom
                anchors.topMargin: 12
                visible: !root.request.input && !root.results.length
                text: root.russian ? "Нет совпадений" : "No results"
                color: root.muted
                font.family: root.request.font || "JetBrains Mono"
                font.pixelSize: 14
            }
        }
    }
}
