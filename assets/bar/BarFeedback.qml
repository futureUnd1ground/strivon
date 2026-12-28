import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Wayland
import Quickshell.Services.Notifications

Scope {
    id: feedback
    required property var palette
    required property string fontName
    required property bool notificationServer
    property var screen
    property int volume: -1
    property int brightness: -1
    property bool muted: false
    property bool micMuted: false
    property bool micReady: false
    property bool quiet: false
    property var notices: []
    property var history: []
    property string symbol: ""
    property int level: -1
    property bool osd: false

    function show(icon, value) {
        symbol = icon
        level = value
        osd = true
        hide.restart()
    }
    onVolumeChanged: {
        if (volume >= 0 && volumeReady) show(muted ? "󰝟" : "󰕾", muted ? 0 : volume)
        volumeReady = volume >= 0
    }
    property bool volumeReady: false
    onMutedChanged: if (volumeReady) show(muted ? "󰝟" : "󰕾", muted ? 0 : volume)
    onBrightnessChanged: {
        if (brightness >= 0 && brightnessReady) show("󰃠", brightness)
        brightnessReady = brightness >= 0
    }
    property bool brightnessReady: false
    onMicMutedChanged: if (micReady) show(micMuted ? "󰍭" : "󰍬", -1)
    Timer { id: hide; interval: 1200; onTriggered: feedback.osd = false }
    LazyLoader {
        active: feedback.notificationServer
        NotificationServer {
            actionsSupported: true
            bodySupported: true
            imageSupported: true
            keepOnReload: false
            onNotification: notice => {
                notice.tracked = true
                feedback.history = [{summary: notice.summary, body: notice.body}].concat(feedback.history).slice(0, 40)
                if (feedback.quiet && notice.urgency !== NotificationUrgency.Critical) {
                    notice.expire()
                    return
                }
                const previous = feedback.notices.filter(item => item !== notice)
                const expired = previous.slice(4)
                feedback.notices = [notice].concat(previous.slice(0, 4))
                for (const old of expired) old.expire()
            }
        }
    }
    LazyLoader {
        active: feedback.osd
        PanelWindow {
            screen: feedback.screen
            anchors.bottom: true
            margins.bottom: 42
            implicitWidth: 216
            implicitHeight: 40
            exclusionMode: ExclusionMode.Ignore
            color: "transparent"
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "strivon-bar-osd"
            mask: Region {}
            Rectangle {
                anchors.fill: parent
                color: feedback.palette.background
                border.color: feedback.palette.accent
                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    Text { text: feedback.symbol; color: feedback.palette.foreground; font.family: "Symbols Nerd Font"; font.pixelSize: 16 }
                    Rectangle {
                        visible: feedback.level >= 0
                        Layout.fillWidth: true; height: 5; color: feedback.palette.selection
                        Rectangle { width: parent.width * Math.min(feedback.level, 100) / 100; height: parent.height; color: feedback.palette.accent }
                    }
                    Text { visible: feedback.level >= 0; text: feedback.level + "%"; color: feedback.palette.foreground; font.family: feedback.fontName }
                }
            }
        }
    }
    LazyLoader {
        active: feedback.notices.length > 0
        PanelWindow {
            screen: feedback.screen
            anchors { top: true; right: true }
            margins { top: 34; right: 8 }
            exclusionMode: ExclusionMode.Ignore
            color: "transparent"
            implicitWidth: Math.min(384, (feedback.screen?.width || 400) - 16)
            implicitHeight: notifications.implicitHeight
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "strivon-bar-notifications"
            Column {
                id: notifications
                anchors.fill: parent
                spacing: 6
                Repeater {
                    model: feedback.notices
                    Rectangle {
                        id: toast
                        required property var modelData
                        width: notifications.width
                        height: message.implicitHeight + 24
                        color: feedback.palette.background
                        border.color: feedback.palette.accent
                        function remove() { feedback.notices = feedback.notices.filter(item => item !== modelData) }
                        Timer {
                            running: toast.modelData.urgency !== NotificationUrgency.Critical
                            interval: toast.modelData.expireTimeout > 0 ? toast.modelData.expireTimeout : 5000
                            onTriggered: { toast.modelData.expire(); toast.remove() }
                        }
                        Connections {
                            target: toast.modelData
                            function onClosed() { toast.remove() }
                        }
                        TapHandler { acceptedButtons: Qt.RightButton; onTapped: { toast.modelData.dismiss(); toast.remove() } }
                        Column {
                            id: message
                            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
                            spacing: 4
                            RowLayout {
                                width: parent.width
                                Image {
                                    visible: source.toString() !== ""
                                    Layout.preferredWidth: 24; Layout.preferredHeight: 24
                                    source: toast.modelData.image || Quickshell.iconPath(toast.modelData.appIcon, true)
                                    fillMode: Image.PreserveAspectFit
                                }
                                Text {
                                    Layout.fillWidth: true; text: toast.modelData.summary; wrapMode: Text.Wrap
                                    color: feedback.palette.foreground; font.family: feedback.fontName; font.bold: true; textFormat: Text.PlainText
                                }
                                Text {
                                    text: "×"; color: feedback.palette.accent
                                    TapHandler { onTapped: { toast.modelData.dismiss(); toast.remove() } }
                                }
                            }
                            Text {
                                width: parent.width; visible: text.length > 0; text: toast.modelData.body; wrapMode: Text.Wrap
                                color: feedback.palette.foreground; font.family: feedback.fontName; textFormat: Text.PlainText
                            }
                            Repeater {
                                model: toast.modelData.actions
                                Text {
                                    required property var modelData
                                    text: modelData.text; color: feedback.palette.accent; font.family: feedback.fontName; textFormat: Text.PlainText
                                    TapHandler { onTapped: modelData.invoke() }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
