mod actions;
mod audio;
mod bar;
mod capture;
mod config;
mod desktop;
mod display;
mod hotkeys;
mod menu;
mod packages;
mod picker;
mod session;
mod theme;
mod wallpaper;

use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn xdg(key: &str, fallback: &str) -> PathBuf {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(fallback))
}

fn user_directory(name: &str, fallback: &str) -> PathBuf {
    output("xdg-user-dir", &[name])
        .ok()
        .map(|path| PathBuf::from(path.trim_end()))
        .filter(|path| path.is_absolute())
        .filter(|path| std::env::var_os("HOME").is_none_or(|home| path.as_os_str() != home))
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(fallback))
}

fn ru() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
        .is_some_and(|locale| locale.starts_with("ru"))
}

fn tr(en: &'static str, ru_text: &'static str) -> &'static str {
    if ru() { ru_text } else { en }
}

fn output(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .with_context(|| format!("{program} {}", args.join(" ")))?;
    if !output.status.success() {
        bail!(
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .with_context(|| program.to_owned())?;
    if !status.success() {
        bail!("{program}: {status}");
    }
    Ok(())
}

fn available(program: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            let file = dir.join(program);
            file.metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
    })
}

fn detached(program: &str, args: &[&str]) -> Result<()> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| program.to_owned())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str).unwrap_or("tui") {
        "overlay-toggle" => {
            let layers = output("niri", &["msg", "layers"])?;
            if layers.contains("\"strivon-launcher\"") {
                let shell = xdg("XDG_CACHE_HOME", ".cache").join("strivon/shell.qml");
                output(
                    "quickshell",
                    &[
                        "ipc",
                        "--path",
                        shell.to_str().context("shell path")?,
                        "call",
                        "strivon-picker",
                        "cancel",
                    ],
                )?;
                Ok(())
            } else {
                menu::launch(true, args.get(1).map_or("All apps", String::as_str))
            }
        }
        "tui" | "overlay" => menu::launch(
            args.first().is_some_and(|s| s == "overlay"),
            args.get(1).map_or("", String::as_str),
        ),
        "init" => config::init(),
        "preview" => preview(),
        "preview-panel" => preview_panel(),
        "bar-sync" => bar::sync(),
        "bar-profile" => bar::profile(args.get(1).context("panel profile")?),
        "bar-theme" => bar::theme(args.get(1).context("Omarchy colors.toml path")?),
        "bar-data" => bar::data(args.get(1).context("panel data source")?),
        "bar-command" => bar::command(&args[1..]),
        "bar-workspace" => focus_workspace(args.get(1).context("workspace id")?.parse()?),
        "angelos-keys" => config::update(|settings| {
            settings.hotkey_profile = hotkeys::Profile::Angelos;
            settings.focus_follows_mouse = true;
            Ok(())
        }),
        "reload-panel" => after_start(),
        "toggle-theme" => {
            config::update(|settings| {
                settings.theme = if settings.theme == theme::Theme::Day {
                    theme::Theme::Night
                } else {
                    theme::Theme::Day
                };
                Ok(())
            })?;
            if config::read()?.panel {
                shell_start()?;
            }
            Ok(())
        }
        "terminal-command" => {
            desktop::spawn_terminal(&args[1..].iter().map(String::as_str).collect::<Vec<_>>())
        }
        "panel-enable" => config::update(|settings| {
            settings.panel = true;
            Ok(())
        }),
        "after-start" => after_start(),
        "validate" => config::validate(&config::dir().join("niri.kdl")),
        "restore" => config::restore(),
        "session" => session::start(),
        "compositor-runtime" => session::compositor(),
        "register-session" => session::register(),
        "open-terminal" => desktop::terminal_command(&[])?
            .status()
            .map(|_| ())
            .map_err(Into::into),
        "open-files" => desktop::open_files(),
        "open-app" => desktop::launch(args.get(1).context("desktop app ID")?),
        "open-browser" => desktop::open_browser(),
        "capture-idle" => config::write(&config::state().join("recording-status"), b"0"),
        "capture" => capture::run_mode(args.get(1).map_or("", String::as_str)),
        "display-watch" => display::watch(args.get(1).context("transaction id")?),
        "package-job" => packages::job(&args[1..].iter().map(String::as_str).collect::<Vec<_>>()),
        "install" => packages::installer(),
        _ => bail!(
            "strivon [tui|overlay|preview|init|validate|restore|session|register-session|install]"
        ),
    }
}

fn service(name: &str, program: &str, args: &[&str]) -> Result<()> {
    let unit = format!("strivon-{name}.service");
    let _ = output("systemctl", &["--user", "stop", &unit]);
    let environment: Vec<_> = [
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "NIRI_SOCKET",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "XDG_SESSION_ID",
        "STRIVON_PREVIEW",
        "LANG",
        "LC_ALL",
        "LC_MESSAGES",
    ]
    .into_iter()
    .filter_map(|key| {
        std::env::var(key)
            .ok()
            .map(|value| format!("--setenv={key}={value}"))
    })
    .collect();
    let mut argv = vec!["--user", "--collect", "--unit", &unit];
    if name == "meta-tap" || name.starts_with("clipboard") {
        argv.push("--property=PartOf=strivon-session.service");
    }
    argv.extend(environment.iter().map(String::as_str));
    let settings = config::read()?;
    let palette = format!(
        "--setenv=STRIVON_PALETTE={}",
        serde_json::to_string(&settings.theme.palette())?
    );
    let opacity = format!("--setenv=STRIVON_PANEL_OPACITY={}", settings.panel_opacity);
    let exe = format!(
        "--setenv=STRIVON_EXE={}",
        std::env::current_exe()?.display()
    );
    let font = format!("--setenv=STRIVON_FONT={}", settings.font);
    argv.extend([&palette, &opacity, &font, &exe, "--", program]);
    argv.extend_from_slice(args);
    for _ in 0..10 {
        match output("systemd-run", &argv) {
            Ok(_) => return Ok(()),
            Err(error) if error.to_string().contains("already loaded") => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(error) => return Err(error),
        }
    }
    bail!("Could not replace the user service {unit}")
}

pub fn shell_start() -> Result<()> {
    let path = xdg("XDG_CACHE_HOME", ".cache").join("strivon/shell.qml");
    bar::prepare(path.parent().context("panel directory")?)?;
    config::write(&path, include_bytes!("../assets/shell.qml"))?;
    config::write(
        &path.with_file_name("picker.qml"),
        include_bytes!("../assets/picker.qml"),
    )?;
    service(
        "panel",
        "quickshell",
        &[
            "--no-duplicate",
            "--path",
            path.to_str().context("shell path")?,
        ],
    )
}

fn start_clipboard() -> Result<()> {
    if !config::clipboard_available() {
        return Ok(());
    }
    std::fs::create_dir_all(config::state())?;
    let database = config::state().join("clipboard.db");
    for (name, kind) in [("clipboard", "text"), ("clipboard-images", "image")] {
        service(
            name,
            "wl-paste",
            &[
                "--type",
                kind,
                "--watch",
                "cliphist",
                "-db-path",
                database.to_str().context("clipboard database path")?,
                "store",
            ],
        )?;
    }
    Ok(())
}

fn after_start() -> Result<()> {
    capture::prepare_status()?;
    wallpaper::start()?;
    start_meta_tap()?;
    if config::read()?.panel {
        shell_start()?;
    }
    start_clipboard()
}

fn start_meta_tap() -> Result<()> {
    if std::env::var_os("STRIVON_PREVIEW").is_some()
        || !std::path::Path::new("/usr/bin/python3").is_file()
        || output("/usr/bin/python3", &["-c", "import evdev"]).is_err()
        || std::env::var_os("WAYLAND_DISPLAY").is_none()
    {
        return Ok(());
    }
    let script = xdg("XDG_CACHE_HOME", ".cache").join("strivon/meta-tap.py");
    config::write(&script, include_bytes!("../assets/meta-tap.py"))?;
    let executable = std::env::current_exe()?;
    service(
        "meta-tap",
        "/usr/bin/python3",
        &[
            script.to_str().context("Meta watcher path")?,
            executable.to_str().context("binary path")?,
        ],
    )
}

fn niri_request(socket: &std::ffi::OsStr, action: serde_json::Value) -> Result<serde_json::Value> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    writeln!(stream, "{action}")?;
    let mut response = String::new();
    BufReader::new(stream).read_line(&mut response)?;
    let result: serde_json::Value = serde_json::from_str(&response)?;
    if let Some(error) = result.get("Err") {
        bail!("Niri: {error}");
    }
    result.get("Ok").cloned().context("missing Niri response")
}

fn focus_workspace(id: u64) -> Result<()> {
    let socket = std::env::var_os("NIRI_SOCKET").context("Niri IPC socket")?;
    niri_request(
        &socket,
        serde_json::json!({"Action": {"FocusWorkspace": {"reference": {"Id": id}}}}),
    )?;
    Ok(())
}

fn preview_panel() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("shell.qml");
    bar::prepare(dir.path())?;
    std::fs::write(&path, include_bytes!("../assets/shell.qml"))?;
    std::fs::write(
        path.with_file_name("picker.qml"),
        include_bytes!("../assets/picker.qml"),
    )?;
    let palette = serde_json::to_string(&config::read()?.theme.palette())?;
    if let Some(renderer_path) = std::env::var_os("STRIVON_RENDERER_PATH") {
        config::write(
            std::path::Path::new(&renderer_path),
            path.as_os_str().as_encoded_bytes(),
        )?;
    }
    let status = Command::new("quickshell")
        .args(["--no-duplicate", "--path"])
        .arg(path)
        .env("STRIVON_EXE", std::env::current_exe()?)
        .env("STRIVON_PALETTE", palette)
        .status()?;
    if !status.success() {
        bail!("Preview panel exited with {status}");
    }
    Ok(())
}

fn preview() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("preview.kdl");
    let executable = std::env::current_exe()?;
    let executable = config::quote(executable.to_str().context("binary path")?);
    std::fs::write(
        &path,
        format!(
            "layout {{ background-color \"#252635\"; }}\n\
         overview {{ backdrop-color \"#252635\"; }}\n\
         hotkey-overlay {{ skip-at-startup; }}\n\
         workspace \"1\"\nworkspace \"2\"\nworkspace \"3\"\nworkspace \"4\"\nworkspace \"5\"\n\
         spawn-at-startup {executable} \"preview-panel\"\n\
         spawn-at-startup {executable} \"overlay\"\n\
         binds {{\n Mod+Space repeat=false {{ spawn {executable} \"overlay-toggle\" \"All apps\"; }}\n Mod+Shift+Escape {{ quit; }}\n }}\n"
        ),
    )?;
    let mut command = Command::new("/usr/bin/niri");
    if let Some(socket) = std::env::var_os("NIRI_SOCKET") {
        command.env("STRIVON_PREVIEW_HOST_SOCKET", socket);
    }
    let status = command
        .env_remove("STRIVON_EXE")
        .env("STRIVON_PREVIEW", "1")
        .env("STRIVON_RENDERER_PATH", temp.path().join("renderer"))
        .env("XDG_CONFIG_HOME", temp.path().join("config"))
        .env("XDG_STATE_HOME", temp.path().join("state"))
        .arg("--config")
        .arg(path)
        .status()?;
    if !status.success() {
        bail!("Nested preview exited with {status}");
    }
    Ok(())
}
