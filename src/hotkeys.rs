use crate::{
    available,
    config::{self, Settings, quote},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Profile {
    #[default]
    Angelos,
    Strivon,
}

pub type Binding = (String, String, String);

pub fn angelos(spawn: &str) -> Vec<Binding> {
    let own = |args: &str| format!("{spawn} {args}");
    let mut keys: Vec<Binding> = [
        (
            "Mod+Space",
            "Applications",
            own("\"overlay-toggle\" \"All apps\""),
        ),
        ("Mod+T", "Terminal", own("\"open-terminal\"")),
        ("Mod+B", "Browser", own("\"open-browser\"")),
        ("Mod+E", "Files", own("\"open-files\"")),
        ("Mod+S", "Settings", own("\"overlay\" \"Appearance\"")),
        ("Mod+P", "Displays", own("\"overlay\" \"Displays\"")),
        ("Mod+Slash", "Hotkeys", own("\"overlay\" \"Hotkeys\"")),
        (
            "Mod+Shift+Escape",
            "Niri hotkey overlay",
            "show-hotkey-overlay".into(),
        ),
        (
            "Mod+Shift+Return",
            "Wallpaper",
            own("\"overlay\" \"Wallpaper\""),
        ),
        (
            "Mod+Ctrl+W",
            "Choose wallpaper",
            own("\"overlay\" \"Wallpaper\""),
        ),
        ("Mod+Shift+Q", "Session menu", own("\"overlay\" \"System\"")),
        (
            "Ctrl+Alt+Delete",
            "Power menu",
            own("\"overlay\" \"System\""),
        ),
        (
            "Ctrl+Shift+Escape",
            "Task manager",
            own("\"terminal-command\" \"top\""),
        ),
        ("Mod+Alt+L", "Lock screen", "spawn \"swaylock\"".into()),
        ("Mod+Q", "Close window", "close-window".into()),
        ("Alt+F4", "Close window (Alt+F4)", "close-window".into()),
        (
            "Alt+Tab",
            "Previous focused window",
            "focus-window-previous".into(),
        ),
        (
            "Alt+Shift+Tab",
            "Previous focused window (Shift)",
            "focus-window-previous".into(),
        ),
        (
            "Mod+Left",
            "Previous column (arrow)",
            "focus-column-left".into(),
        ),
        ("Mod+H", "Previous column", "focus-column-left".into()),
        (
            "Mod+Right",
            "Next column (arrow)",
            "focus-column-right".into(),
        ),
        ("Mod+L", "Next column", "focus-column-right".into()),
        (
            "Mod+Up",
            "Previous window (arrow)",
            "focus-window-up".into(),
        ),
        ("Mod+K", "Previous window", "focus-window-up".into()),
        (
            "Mod+Down",
            "Next window (arrow)",
            "focus-window-down".into(),
        ),
        ("Mod+J", "Next window", "focus-window-down".into()),
        (
            "Mod+Ctrl+Left",
            "Move column left (arrow)",
            "move-column-left".into(),
        ),
        ("Mod+Ctrl+H", "Move column left", "move-column-left".into()),
        (
            "Mod+Ctrl+Right",
            "Move column right (arrow)",
            "move-column-right".into(),
        ),
        (
            "Mod+Ctrl+L",
            "Move column right",
            "move-column-right".into(),
        ),
        (
            "Mod+Ctrl+Up",
            "Move window up (arrow)",
            "move-window-up".into(),
        ),
        ("Mod+Ctrl+K", "Move window up", "move-window-up".into()),
        (
            "Mod+Ctrl+Down",
            "Move window down (arrow)",
            "move-window-down".into(),
        ),
        ("Mod+Ctrl+J", "Move window down", "move-window-down".into()),
        ("Mod+Home", "First column", "focus-column-first".into()),
        ("Mod+End", "Last column", "focus-column-last".into()),
        (
            "Mod+Ctrl+Home",
            "Move column to start",
            "move-column-to-first".into(),
        ),
        (
            "Mod+Ctrl+End",
            "Move column to end",
            "move-column-to-last".into(),
        ),
        (
            "Mod+BracketLeft",
            "Group with left column",
            "consume-or-expel-window-left".into(),
        ),
        (
            "Mod+BracketRight",
            "Group with right column",
            "consume-or-expel-window-right".into(),
        ),
        (
            "Mod+Comma",
            "Consume into column",
            "consume-window-into-column".into(),
        ),
        (
            "Mod+Period",
            "Expel from column",
            "expel-window-from-column".into(),
        ),
        (
            "Mod+R",
            "Next column width",
            "switch-preset-column-width".into(),
        ),
        (
            "Mod+Alt+R",
            "Previous column width",
            "switch-preset-column-width-back".into(),
        ),
        (
            "Mod+Ctrl+Shift+R",
            "Next window height",
            "switch-preset-window-height".into(),
        ),
        (
            "Mod+Ctrl+R",
            "Reset window height",
            "reset-window-height".into(),
        ),
        ("Mod+Tab", "Overview", "toggle-overview".into()),
        ("Mod+W", "Mission Control", "toggle-overview".into()),
        (
            "Mod+O",
            "Previous workspace",
            "focus-workspace-previous".into(),
        ),
        (
            "Mod+Ctrl+F",
            "Expand column",
            "expand-column-to-available-width".into(),
        ),
        ("Mod+C", "Center column", "center-column".into()),
        (
            "Mod+Ctrl+C",
            "Center visible columns",
            "center-visible-columns".into(),
        ),
        (
            "Mod+Minus",
            "Shrink column",
            "set-column-width \"-10%\"".into(),
        ),
        (
            "Mod+Equal",
            "Widen column",
            "set-column-width \"+10%\"".into(),
        ),
        (
            "Mod+Shift+Minus",
            "Shorter window",
            "set-window-height \"-10%\"".into(),
        ),
        (
            "Mod+Shift+Equal",
            "Taller window",
            "set-window-height \"+10%\"".into(),
        ),
        (
            "Mod+Shift+Space",
            "Toggle floating",
            "toggle-window-floating".into(),
        ),
        (
            "Mod+Alt+V",
            "Focus floating or scrolling",
            "switch-focus-between-floating-and-tiling".into(),
        ),
        ("Mod+F", "Fullscreen", "fullscreen-window".into()),
        ("Mod+Shift+F", "Maximize column", "maximize-column".into()),
        (
            "Mod+Shift+W",
            "Toggle column tabs",
            "toggle-column-tabbed-display".into(),
        ),
        (
            "Mod+M",
            "Maximize window to edges",
            "maximize-window-to-edges".into(),
        ),
        (
            "Mod+Escape",
            "Toggle shortcut inhibitor",
            "toggle-keyboard-shortcuts-inhibit".into(),
        ),
        (
            "Mod+Shift+P",
            "Turn off displays",
            "power-off-monitors".into(),
        ),
        (
            "Mod+Shift+S",
            "Select screenshot region",
            own("\"capture\" \"region\""),
        ),
        (
            "Mod+Shift+R",
            "Screen recording",
            own("\"capture\" \"record\""),
        ),
        ("Print", "Screenshot", own("\"capture\"")),
        (
            "Ctrl+Shift+2",
            "Screenshot screen",
            own("\"capture\" \"desktop\""),
        ),
        (
            "Ctrl+Shift+3",
            "Capture a window region",
            own("\"capture\" \"region\""),
        ),
        (
            "Mod+Alt+T",
            "Switch light or dark theme",
            own("\"toggle-theme\""),
        ),
        (
            "Mod+WheelScrollDown",
            "Next workspace by wheel",
            "focus-workspace-down".into(),
        ),
        (
            "Mod+WheelScrollUp",
            "Previous workspace by wheel",
            "focus-workspace-up".into(),
        ),
        (
            "Mod+Ctrl+WheelScrollDown",
            "Move column to workspace below by wheel",
            "move-column-to-workspace-down".into(),
        ),
        (
            "Mod+Ctrl+WheelScrollUp",
            "Move column to workspace above by wheel",
            "move-column-to-workspace-up".into(),
        ),
        (
            "Mod+WheelScrollRight",
            "Next column by horizontal wheel",
            "focus-column-right".into(),
        ),
        (
            "Mod+WheelScrollLeft",
            "Previous column by horizontal wheel",
            "focus-column-left".into(),
        ),
        (
            "Mod+Shift+WheelScrollDown",
            "Next column by vertical wheel",
            "focus-column-right".into(),
        ),
        (
            "Mod+Shift+WheelScrollUp",
            "Previous column by vertical wheel",
            "focus-column-left".into(),
        ),
        (
            "Mod+Ctrl+WheelScrollRight",
            "Move column right by horizontal wheel",
            "move-column-right".into(),
        ),
        (
            "Mod+Ctrl+WheelScrollLeft",
            "Move column left by horizontal wheel",
            "move-column-left".into(),
        ),
        (
            "Mod+Ctrl+Shift+WheelScrollDown",
            "Move column right by vertical wheel",
            "move-column-right".into(),
        ),
        (
            "Mod+Ctrl+Shift+WheelScrollUp",
            "Move column left by vertical wheel",
            "move-column-left".into(),
        ),
        (
            "XF86Display",
            "Projector settings",
            own("\"overlay\" \"Displays\""),
        ),
    ]
    .into_iter()
    .map(|(key, name, action)| (key.into(), name.into(), action))
    .collect();

    for (key, direction) in [
        ("Left", "left"),
        ("Right", "right"),
        ("Up", "up"),
        ("Down", "down"),
    ] {
        keys.push((
            format!("Mod+Shift+{key}"),
            format!("Focus monitor {direction}"),
            format!("focus-monitor-{direction}"),
        ));
        keys.push((
            format!("Mod+Ctrl+Shift+{key}"),
            format!("Move column to monitor {direction}"),
            format!("move-column-to-monitor-{direction}"),
        ));
    }
    for index in 1..=9 {
        keys.push((
            format!("Mod+{index}"),
            format!("Workspace {index}"),
            format!("focus-workspace {index}"),
        ));
        keys.push((
            format!("Mod+Ctrl+{index}"),
            format!("Move to workspace {index}"),
            format!("move-column-to-workspace {index}"),
        ));
    }
    if available("wpctl") {
        for (key, name, args) in [
            (
                "XF86AudioRaiseVolume",
                "Raise volume",
                "\"set-volume\" \"-l\" \"1.0\" \"@DEFAULT_AUDIO_SINK@\" \"5%+\"",
            ),
            (
                "XF86AudioLowerVolume",
                "Lower volume",
                "\"set-volume\" \"@DEFAULT_AUDIO_SINK@\" \"5%-\"",
            ),
            (
                "XF86AudioMute",
                "Mute audio",
                "\"set-mute\" \"@DEFAULT_AUDIO_SINK@\" \"toggle\"",
            ),
            (
                "XF86AudioMicMute",
                "Mute microphone",
                "\"set-mute\" \"@DEFAULT_AUDIO_SOURCE@\" \"toggle\"",
            ),
        ] {
            keys.push((key.into(), name.into(), format!("spawn \"wpctl\" {args}")));
        }
    }
    if available("playerctl") {
        for (key, command) in [
            ("Next", "next"),
            ("Prev", "previous"),
            ("Play", "play-pause"),
            ("Pause", "pause"),
            ("Stop", "stop"),
        ] {
            keys.push((
                format!("XF86Audio{key}"),
                format!("Media {command}"),
                format!("spawn \"playerctl\" {}", quote(command)),
            ));
        }
    }
    if available("brightnessctl") {
        for (key, kind, name, amount) in [
            (
                "XF86MonBrightnessUp",
                "backlight",
                "Display brighter",
                "+5%",
            ),
            (
                "XF86MonBrightnessDown",
                "backlight",
                "Display dimmer",
                "5%-",
            ),
            ("XF86KbdBrightnessUp", "leds", "Keyboard brighter", "+10%"),
            ("XF86KbdBrightnessDown", "leds", "Keyboard dimmer", "10%-"),
        ] {
            keys.push((
                key.into(),
                name.into(),
                format!(
                    "spawn \"brightnessctl\" \"-c\" {} \"set\" {}",
                    quote(kind),
                    quote(amount)
                ),
            ));
        }
    }
    let quiet_mode = crate::xdg("XDG_BIN_HOME", ".local/bin").join("quiet-mode");
    if quiet_mode.is_file() {
        keys.push(("Super+Shift+F12".into(),"Тихий режим".into(),
            format!("spawn \"/usr/bin/systemd-inhibit\" \"--what=idle:sleep\" \"--who=Тихий режим\" \"--why=Фоновые задачи продолжают работать\" {}",quote(&quiet_mode.to_string_lossy()))));
    }
    if config::clipboard_available() {
        keys.push((
            "Mod+V".into(),
            "Clipboard history".into(),
            own("\"overlay\" \"Clipboard\""),
        ));
    }
    keys
}

pub fn properties(key: &str, action: &str, settings: &Settings) -> &'static str {
    if settings.hotkey_profile != Profile::Angelos {
        return "";
    }
    if key.contains("WheelScroll") {
        return " cooldown-ms=150";
    }
    if key.starts_with("XF86Audio")
        || key.starts_with("XF86MonBrightness")
        || key.starts_with("XF86KbdBrightness")
    {
        return " allow-when-locked=true allow-inhibiting=false";
    }
    if matches!(action, "toggle-keyboard-shortcuts-inhibit") {
        return " allow-inhibiting=false";
    }
    if action.starts_with("spawn ") || matches!(action, "focus-window-previous" | "toggle-overview")
    {
        return " repeat=false";
    }
    ""
}
