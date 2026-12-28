use crate::{available, output, theme::Theme, xdg};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub version: u8,
    pub theme: Theme,
    pub layouts: String,
    pub model: String,
    pub xkb_options: String,
    pub delay: u32,
    pub rate: u32,
    pub natural: bool,
    pub tap: bool,
    pub accel: f64,
    pub animations: bool,
    pub gaps: u32,
    pub border_width: u32,
    pub font: String,
    pub cursor: String,
    pub panel: bool,
    pub panel_opacity: u8,
    pub focus_follows_mouse: bool,
    pub minimal_decorations: bool,
    pub hotkey_profile: crate::hotkeys::Profile,
    pub terminal: String,
    pub terminal_desktop: Option<String>,
    pub file_manager: String,
    pub compositor: String,
    pub satellite: String,
    pub displays: BTreeMap<String, Output>,
    pub profiles: BTreeMap<String, BTreeMap<String, Output>>,
    pub hotkeys: BTreeMap<String, String>,
    pub floating_rules: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub off: bool,
    pub mode: Option<String>,
    pub scale: Option<f64>,
    pub transform: Option<String>,
    pub position: Option<[i32; 2]>,
    pub vrr: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            theme: Theme::Night,
            layouts: "us,ru".into(),
            model: String::new(),
            xkb_options: "grp:alt_shift_toggle".into(),
            delay: 400,
            rate: 30,
            natural: false,
            tap: true,
            accel: 0.0,
            animations: true,
            gaps: 10,
            border_width: 2,
            font: "JetBrains Mono".into(),
            cursor: String::new(),
            panel: true,
            panel_opacity: 92,
            focus_follows_mouse: true,
            minimal_decorations: true,
            hotkey_profile: crate::hotkeys::Profile::Angelos,
            terminal: "foot".into(),
            terminal_desktop: None,
            file_manager: "thunar".into(),
            compositor: "/usr/bin/niri".into(),
            satellite: String::new(),
            displays: BTreeMap::new(),
            profiles: BTreeMap::new(),
            hotkeys: BTreeMap::new(),
            floating_rules: BTreeMap::new(),
        }
    }
}

pub fn dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("strivon")
}
pub fn clipboard_available() -> bool {
    ["wl-paste", "wl-copy", "cliphist"]
        .into_iter()
        .all(available)
}

pub fn state() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("strivon")
}

pub fn read() -> Result<Settings> {
    let settings = match fs::read_to_string(dir().join("settings.toml")) {
        Ok(raw) => toml::from_str::<Settings>(&raw).context("settings.toml")?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(error) => return Err(error.into()),
    };
    if settings.version != 1 {
        bail!("Unsupported settings version {}", settings.version);
    }
    Ok(settings)
}

pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("missing parent")?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(data)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path)?;
    Ok(())
}

pub fn quote(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}

pub fn lock(name: &str) -> Result<File> {
    fs::create_dir_all(state())?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(state().join(name))?;
    file.lock()?;
    Ok(file)
}

pub fn init() -> Result<()> {
    let _lock = lock("settings.lock")?;
    crate::display::recover_locked(true)?;
    let settings = read()?;
    if !dir().join("settings.toml").exists() {
        commit(&settings, false)?;
    } else {
        write_niri(&settings)?;
    }
    Ok(())
}

pub fn validate(path: &Path) -> Result<()> {
    validate_using(&read()?.compositor, path)
}

fn validate_using(program: &str, path: &Path) -> Result<()> {
    output(
        program,
        &[
            "validate",
            "--config",
            path.to_str().context("config path")?,
        ],
    )?;
    Ok(())
}

pub fn write_niri(settings: &Settings) -> Result<()> {
    let target = dir();
    fs::create_dir_all(&target)?;
    let mut file = tempfile::NamedTempFile::new_in(&target)?;
    file.write_all(render(settings).as_bytes())?;
    validate_using(&settings.compositor, file.path())?;
    file.as_file().sync_all()?;
    file.persist(target.join("niri.kdl"))?;
    Ok(())
}

pub fn update(change: impl FnOnce(&mut Settings) -> Result<()>) -> Result<()> {
    let _lock = lock("settings.lock")?;
    crate::display::recover_locked(false)?;
    let mut settings = read()?;
    change(&mut settings)?;
    commit(&settings, true)
}

pub fn commit(settings: &Settings, backup: bool) -> Result<()> {
    let settings_path = dir().join("settings.toml");
    let previous = fs::read(&settings_path).ok();
    if backup && let Some(data) = &previous {
        write(&state().join("settings.backup.toml"), data)?;
    }
    let raw = toml::to_string_pretty(settings)?;
    write_niri(settings)?;
    if let Err(error) = write(&settings_path, raw.as_bytes()) {
        if let Some(data) = previous {
            let previous: Settings = toml::from_str(std::str::from_utf8(&data)?)?;
            write_niri(&previous)?;
        }
        return Err(error);
    }
    Ok(())
}

pub fn restore() -> Result<()> {
    let _lock = lock("settings.lock")?;
    crate::display::recover_locked(false)?;
    let settings: Settings =
        toml::from_str(&fs::read_to_string(state().join("settings.backup.toml"))?)?;
    if settings.version != 1 {
        bail!("Unsupported backup version");
    }
    commit(&settings, true)
}

pub fn bindings(settings: &Settings) -> Vec<(String, String, String)> {
    let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("strivon"));
    let spawn = format!("spawn {}", quote(&program.to_string_lossy()));
    let mut values = if settings.hotkey_profile == crate::hotkeys::Profile::Angelos {
        crate::hotkeys::angelos(&spawn)
    } else {
        strivon_bindings(&spawn)
    };
    for (key, name, _) in &mut values {
        if let Some(custom) = settings.hotkeys.get(name) {
            *key = custom.clone();
        }
    }
    values
}

fn strivon_bindings(spawn: &str) -> Vec<crate::hotkeys::Binding> {
    let mut values: Vec<(String, String, String)> = [
        (
            "Space",
            "Launcher",
            format!("{spawn} \"overlay-toggle\" \"All apps\""),
        ),
        (
            "Shift+S",
            "Screenshot",
            format!("{spawn} \"capture\" \"region\""),
        ),
        (
            "Shift+R",
            "Screen recording",
            format!("{spawn} \"capture\" \"record\""),
        ),
        ("I", "Settings", format!("{spawn} \"overlay\" \"Setup\"")),
        ("K", "Hotkeys", "show-hotkey-overlay".into()),
        ("Return", "Terminal", format!("{spawn} \"open-terminal\"")),
        ("E", "Files", format!("{spawn} \"open-files\"")),
        ("W", "Close window", "close-window".into()),
        ("V", "Toggle floating", "toggle-window-floating".into()),
        ("F", "Fullscreen", "fullscreen-window".into()),
        ("H", "Previous column", "focus-column-left".into()),
        ("L", "Next column", "focus-column-right".into()),
        ("J", "Next window", "focus-window-down".into()),
        ("Shift+K", "Previous window", "focus-window-up".into()),
        ("Shift+H", "Move column left", "move-column-left".into()),
        ("Shift+L", "Move column right", "move-column-right".into()),
        ("Tab", "Overview", "toggle-overview".into()),
        (
            "R",
            "Next column width",
            "switch-preset-column-width".into(),
        ),
        ("Shift+Escape", "Quit with confirmation", "quit".into()),
    ]
    .into_iter()
    .map(|(key, name, action)| (format!("Mod+{key}"), name.into(), action))
    .collect();
    for index in 1..=9 {
        values.push((
            format!("Mod+{index}"),
            format!("Workspace {index}"),
            format!("focus-workspace {index}"),
        ));
        values.push((
            format!("Mod+Shift+{index}"),
            format!("Move to workspace {index}"),
            format!("move-window-to-workspace {index}"),
        ));
    }
    values
}

fn render(settings: &Settings) -> String {
    use std::fmt::Write as _;
    let mut kdl = format!(
        "input {{\n keyboard {{\n  xkb {{\n   layout {}\n   model {}\n   options {}\n  }}\n  repeat-delay {}\n  repeat-rate {}\n }}\n mouse {{\n  accel-speed {}\n }}\n touchpad {{\n",
        quote(&settings.layouts),
        quote(&settings.model),
        quote(&settings.xkb_options),
        settings.delay,
        settings.rate,
        settings.accel
    );
    if settings.natural {
        kdl.push_str(" natural-scroll\n");
    }
    if settings.tap {
        kdl.push_str(" tap\n");
    }
    kdl.push_str(" dwt\n }\n");
    if settings.focus_follows_mouse {
        kdl.push_str(" focus-follows-mouse\n");
    }
    if settings.hotkey_profile == crate::hotkeys::Profile::Angelos {
        kdl.push_str(" workspace-auto-back-and-forth\n");
    }
    kdl.push_str("}\n");
    if settings.minimal_decorations {
        kdl.push_str("prefer-no-csd\n");
    }
    let accent = settings.theme.palette().accent;
    let gaps = settings.gaps;
    let border_width = settings.border_width;
    if !settings.cursor.is_empty() {
        let _ = writeln!(
            kdl,
            "cursor {{ xcursor-theme {}; }}",
            quote(&settings.cursor)
        );
    }

    let _ = write!(
        kdl,
        "layout {{\n gaps {gaps}\n center-focused-column \"always\"\n focus-ring {{\n  width {border_width}\n  active-color \"{accent}\"\n }}\n preset-column-widths {{\n"
    );
    for width in ["0.25", "0.33", "0.50", "0.66", "0.75", "1.0"] {
        let _ = writeln!(kdl, "  proportion {width}");
    }
    kdl.push_str(" }\n}\n");
    if !settings.animations {
        kdl.push_str("animations { off; }\n");
    }
    if !settings.satellite.is_empty() {
        let _ = writeln!(
            kdl,
            "xwayland-satellite {{ path {}; }}",
            quote(&settings.satellite)
        );
    }
    for (name, display) in &settings.displays {
        let _ = writeln!(kdl, "output {} {{", quote(name));
        if display.off {
            kdl.push_str(" off\n");
        }
        if let Some(value) = &display.mode {
            let _ = writeln!(kdl, " mode {}", quote(value));
        }
        if let Some(value) = display.scale {
            let _ = writeln!(kdl, " scale {value}");
        }
        if let Some(value) = &display.transform {
            let _ = writeln!(kdl, " transform {}", quote(value));
        }
        if let Some([x, y]) = display.position {
            let _ = writeln!(kdl, " position x={x} y={y}");
        }
        match display.vrr.as_deref() {
            Some("on") => kdl.push_str(" variable-refresh-rate\n"),
            Some("auto") => kdl.push_str(" variable-refresh-rate on-demand=true\n"),
            _ => {}
        }
        kdl.push_str("}\n");
    }
    kdl.push_str("binds {\n");
    for (key, name, command) in bindings(settings) {
        if !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '_' | '-'))
        {
            kdl.push_str(" invalid-hotkey;\n");
            continue;
        }
        let _ = writeln!(
            kdl,
            " {key}{} hotkey-overlay-title={} {{ {command}; }}",
            crate::hotkeys::properties(&key, &command, settings),
            quote(&name)
        );
    }
    kdl.push_str("}\n");
    if available("mako") {
        kdl.push_str("spawn-at-startup \"mako\"\n");
    }
    let command = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("strivon"));
    let _ = writeln!(
        kdl,
        "spawn-at-startup {} \"after-start\"",
        quote(&command.to_string_lossy())
    );
    for (app, floating) in &settings.floating_rules {
        let escaped: String = app
            .chars()
            .flat_map(|ch| {
                let prefix = "\\.^$|?*+()[]{}".contains(ch).then_some('\\');
                prefix.into_iter().chain(std::iter::once(ch))
            })
            .collect();
        let exact = quote(&format!("^{escaped}$"));
        let _ = writeln!(
            kdl,
            "window-rule {{ match app-id={exact}; open-floating {floating}; }}"
        );
    }
    let overrides = dir().join("overrides.kdl");
    if overrides.exists() {
        let _ = writeln!(kdl, "include {}", quote(&overrides.to_string_lossy()));
    }
    kdl
}
