use crate::{config, output, run};
use anyhow::{Context, Result, bail};
use std::os::unix::process::CommandExt;
use std::process::Command;

const UNIT: &str = "strivon-session.service";

pub fn start() -> Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some() {
        bail!("Start the Strivon session from a login manager or VT");
    }
    let status = Command::new("/usr/bin/systemctl")
        .args(["--user", "is-active", "--quiet", "graphical-session.target"])
        .status()?;
    if status.success() {
        bail!("A graphical session is already running for this user");
    }
    config::init()?;
    let executable = std::env::current_exe()?;
    let mut command = Command::new("/usr/bin/systemd-run");
    command.args([
        "--user",
        "--wait",
        "--collect",
        "--slice=session.slice",
        "--service-type=notify",
        "--unit",
        UNIT,
        "--property=BindsTo=graphical-session.target",
        "--property=Before=graphical-session.target xdg-desktop-autostart.target",
        "--property=Wants=graphical-session-pre.target xdg-desktop-autostart.target",
        "--property=After=graphical-session-pre.target",
        "--setenv=XDG_SESSION_TYPE=wayland",
        "--setenv=XDG_CURRENT_DESKTOP=niri:Strivon",
        "--setenv=XDG_SESSION_DESKTOP=strivon",
    ]);
    for name in [
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "XDG_DATA_HOME",
        "XDG_DATA_DIRS",
        "XDG_CONFIG_DIRS",
        "XDG_SESSION_ID",
        "XDG_SEAT",
        "XDG_VTNR",
        "PATH",
        "LANG",
        "LC_ALL",
        "LC_MESSAGES",
    ] {
        if let Some(value) = std::env::var_os(name) {
            let mut env = std::ffi::OsString::from(format!("--setenv={name}="));
            env.push(value);
            command.arg(env);
        }
    }
    let status = command
        .arg("--")
        .arg(executable)
        .arg("compositor-runtime")
        .status()?;
    // Niri imports its live display into the user manager at startup. Clean up
    // those scoped values after the compositor and graphical services exit.
    let _ = output(
        "/usr/bin/systemctl",
        &[
            "--user",
            "start",
            "--job-mode=replace-irreversibly",
            "niri-shutdown.target",
        ],
    );
    output(
        "/usr/bin/systemctl",
        &[
            "--user",
            "unset-environment",
            "WAYLAND_DISPLAY",
            "DISPLAY",
            "NIRI_SOCKET",
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_DESKTOP",
            "XDG_SESSION_TYPE",
        ],
    )?;
    if !status.success() {
        bail!("Strivon session ended with {status}. Inspect journalctl --user -u {UNIT}");
    }
    Ok(())
}

pub fn compositor() -> Result<()> {
    let settings = config::read()?;
    let path = config::dir().join("niri.kdl");
    let error = Command::new(settings.compositor)
        .env("STRIVON_EXE", std::env::current_exe()?)
        .env("NIRI_CONFIG", &path)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env_remove("NIRI_SOCKET")
        .arg("--session")
        .arg("--config")
        .arg(path)
        .exec();
    Err(error.into())
}

pub fn register() -> Result<()> {
    let executable = std::env::current_exe()?;
    let desktop = tempfile::NamedTempFile::new()?;
    std::fs::write(desktop.path(), include_str!("../assets/strivon.desktop"))?;
    run("sudo", &["-v"])?;
    run(
        "sudo",
        &[
            "-n",
            "/usr/bin/install",
            "-D",
            "-b",
            "-m755",
            executable.to_str().context("Strivon binary path")?,
            "/usr/local/bin/strivon",
        ],
    )?;
    run(
        "sudo",
        &[
            "-n",
            "/usr/bin/install",
            "-D",
            "-b",
            "-m644",
            desktop.path().to_str().context("session entry path")?,
            "/usr/share/wayland-sessions/strivon.desktop",
        ],
    )?;
    println!("Strivon — /usr/share/wayland-sessions/strivon.desktop");
    Ok(())
}
