use crate::{
    available, config, output,
    picker::{Picker, Row},
    tr, user_directory,
};
use anyhow::{Context, Result, bail};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const RECORD_UNIT: &str = "strivon-screen-recording.service";

pub fn run_mode(mode: &str) -> Result<()> {
    let ui = Picker(true);
    let result = match mode {
        "" => menu(&ui),
        "region" | "screen" | "desktop" => screenshot(&ui, mode),
        "record" => record_menu(&ui, None),
        mode => action(&ui, mode),
    };
    if let Err(error) = result {
        ui.info(
            tr("Capture failed", "Ошибка захвата"),
            &format!("{error:#}"),
        )?;
    }
    Ok(())
}

pub fn menu(ui: &Picker) -> Result<()> {
    let recording = is_recording();
    let choices = [
        tr("Screenshot area", "Снимок области"),
        tr("Screenshot a monitor", "Снимок монитора"),
        tr("Screenshot all monitors", "Снимок всех мониторов"),
        if recording {
            tr("Stop recording", "Остановить запись")
        } else {
            tr("Record screen or region…", "Запись экрана или области…")
        },
        tr("Open screenshots folder", "Папка снимков"),
        tr("Open recordings folder", "Папка записей"),
    ]
    .map(str::to_owned);
    match ui.choose(tr("Screen capture", "Захват экрана"), &choices)? {
        Some(0) => screenshot(ui, "region"),
        Some(1) => screenshot(ui, "screen"),
        Some(2) => screenshot(ui, "desktop"),
        Some(3) => record_menu(ui, None),
        Some(4) => open_folder(screenshots()),
        Some(5) => open_folder(videos()),
        _ => Ok(()),
    }
}

pub fn action(ui: &Picker, mode: &str) -> Result<()> {
    match mode {
        "region" | "screen" | "desktop" | "window" => screenshot(ui, mode),
        "record-region" => record_menu(ui, Some(0)),
        "record-screen" => record_menu(ui, Some(1)),
        "stop" if is_recording() => stop(),
        "stop" => ui.info(
            tr("Recording", "Запись"),
            tr("No active recording", "Запись не запущена"),
        ),
        "color" => {
            let color = output("niri", &["msg", "pick-color"])?;
            ui.info(tr("Color picker", "Пипетка"), &color)
        }
        "files" => open_folder(screenshots()),
        "videos" => open_folder(videos()),
        _ => bail!("Unknown capture operation"),
    }
}

fn screenshots() -> PathBuf {
    user_directory("PICTURES", "Pictures").join("Screenshots")
}
fn videos() -> PathBuf {
    user_directory("VIDEOS", "Videos").join("Screen recordings")
}

fn open_folder(path: PathBuf) -> Result<()> {
    std::fs::create_dir_all(&path)?;
    crate::detached(
        "gio",
        &["open", path.to_str().context("capture directory")?],
    )
}

fn selection(output_only: bool) -> Result<Option<String>> {
    let settings = config::read()?;
    let palette = settings.theme.palette();
    let mut command = Command::new("slurp");
    command.args([
        "-b",
        "#00000066",
        "-c",
        &format!("{}ff", palette.accent),
        "-s",
        "#00000000",
        "-w",
        "2",
        "-F",
        "JetBrains Mono",
    ]);
    if output_only {
        command.args(["-o", "-r", "-f", "%o"]);
    } else {
        command.arg("-d");
    }
    let result = command.output().context("slurp (screen selection)")?;
    if result.status.success() {
        let value = String::from_utf8(result.stdout)?.trim().to_owned();
        return Ok((!value.is_empty()).then_some(value));
    }
    if result.status.code() == Some(1) && result.stderr.is_empty() {
        return Ok(None);
    }
    bail!("{}", String::from_utf8_lossy(&result.stderr).trim())
}

fn choose_target(mode: &str) -> Result<Option<Vec<String>>> {
    Ok(match mode {
        "region" => selection(false)?.map(|region| vec!["-g".into(), region]),
        "screen" => selection(true)?.map(|monitor| vec!["-o".into(), monitor]),
        _ => Some(vec![]),
    })
}

fn timestamp() -> Result<String> {
    Ok(output("date", &["+%Y-%m-%d_%H-%M-%S_%N"])?
        .trim()
        .to_owned())
}

fn screenshot(ui: &Picker, mode: &str) -> Result<()> {
    if !ui.0 || std::env::var_os("WAYLAND_DISPLAY").is_none() {
        bail!(
            "{}",
            tr(
                "Open capture from a Wayland session",
                "Откройте захват в сессии Wayland"
            )
        );
    }
    let Some(target) = choose_target(mode)? else {
        return Ok(());
    };
    let temporary = tempfile::tempdir()?;
    let image = temporary.path().join("capture.png");
    std::thread::sleep(std::time::Duration::from_millis(100));
    let image_text = image.to_str().context("screenshot path")?;
    let mut arguments: Vec<_> = target.iter().map(String::as_str).collect();
    arguments.push(image_text);
    if mode == "window" {
        let Some(id) = crate::actions::select_window(ui)? else {
            return Ok(());
        };
        output(
            "niri",
            &[
                "msg",
                "action",
                "screenshot-window",
                "--id",
                &id.to_string(),
                "--path",
                image_text,
            ],
        )?;
        for _ in 0..50 {
            if image.is_file() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    } else {
        output("grim", &arguments)?;
    }
    use gio::prelude::*;
    let uri = gio::File::for_path(&image).uri().to_string();
    let rows = [
        Row {
            label: tr("Copy to clipboard", "Копировать в буфер").into(),
            image_preview: uri.clone(),
            icon: "󰆏".into(),
            ..Row::default()
        },
        Row {
            label: tr("Save screenshot", "Сохранить снимок").into(),
            image_preview: uri.clone(),
            icon: "󰆓".into(),
            ..Row::default()
        },
        Row {
            label: tr("Save and copy", "Сохранить и скопировать").into(),
            image_preview: uri,
            icon: "󰅍".into(),
            ..Row::default()
        },
    ];
    let Some(choice) = ui.menu(
        tr("Screenshot preview", "Предпросмотр снимка"),
        &rows,
        false,
    )?
    else {
        return Ok(());
    };
    if choice != 0 {
        let folder = screenshots();
        std::fs::create_dir_all(&folder)?;
        let file = folder.join(format!("Screenshot_{}.png", timestamp()?));
        std::fs::copy(&image, &file)?;
        notify(tr("Screenshot saved", "Снимок сохранён"), &file);
    }
    if choice != 1 {
        let mut child = Command::new("wl-copy")
            .args(["--type", "image/png"])
            .stdin(Stdio::piped())
            .spawn()
            .context("wl-copy")?;
        child
            .stdin
            .take()
            .context("clipboard stdin")?
            .write_all(&std::fs::read(image)?)?;
        if !child.wait()?.success() {
            bail!("Could not copy the screenshot");
        }
    }
    Ok(())
}

pub fn prepare_status() -> Result<()> {
    config::write(
        &config::state().join("recording-status"),
        if is_recording() { b"1" } else { b"0" },
    )
}

fn is_recording() -> bool {
    output(
        "systemctl",
        &["--user", "is-active", "--quiet", RECORD_UNIT],
    )
    .is_ok()
}

fn record_menu(ui: &Picker, requested: Option<usize>) -> Result<()> {
    if !ui.0 || std::env::var_os("WAYLAND_DISPLAY").is_none() {
        bail!("Recording requires a Wayland session");
    }
    if is_recording() {
        return stop();
    }
    if !available("wf-recorder") {
        bail!(
            "{}",
            tr(
                "Install wf-recorder to record",
                "Для записи установите wf-recorder"
            )
        );
    }
    let target = [
        tr("Select an area", "Выбрать область"),
        tr("Select a monitor", "Выбрать монитор"),
    ]
    .map(str::to_owned);
    let choice = if requested.is_some() {
        requested
    } else {
        ui.choose(tr("Record", "Запись"), &target)?
    };
    let Some(target) = choice else {
        return Ok(());
    };
    let audio = [
        tr("No audio", "Без звука"),
        tr("System audio", "Системный звук"),
        tr("Microphone", "Микрофон"),
    ]
    .map(str::to_owned);
    let Some(audio) = ui.choose(tr("Recording audio", "Звук записи"), &audio)? else {
        return Ok(());
    };
    let Some(mut arguments) = choose_target(if target == 0 { "region" } else { "screen" })? else {
        return Ok(());
    };
    if audio != 0 {
        let command = if audio == 1 {
            "get-default-sink"
        } else {
            "get-default-source"
        };
        let device = output("pactl", &[command])?;
        let suffix = if audio == 1 { ".monitor" } else { "" };
        arguments.push(format!("--audio={}{suffix}", device.trim()));
    }
    let lock = config::lock("capture.lock")?;
    if is_recording() {
        bail!("A screen recording is already active");
    }
    let folder = videos();
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("Recording_{}.mp4", timestamp()?));
    let file_text = file.to_str().context("recording path")?;
    arguments.extend([
        "-r".into(),
        "30".into(),
        "-c".into(),
        "libx264".into(),
        "-p".into(),
        "preset=veryfast".into(),
        "-f".into(),
        file_text.into(),
    ]);
    let socket = std::env::var("WAYLAND_DISPLAY")?;
    let display = format!("--setenv=WAYLAND_DISPLAY={socket}");
    let state_env = std::env::var("XDG_STATE_HOME")
        .ok()
        .map(|value| format!("--setenv=XDG_STATE_HOME={value}"));
    let exe = std::env::current_exe()?;
    let stop_post = format!(
        "--property=ExecStopPost={} capture-idle",
        config::quote(exe.to_str().context("recorder executable path")?)
    );
    let mut command = vec![
        "--user",
        "--collect",
        "--unit",
        RECORD_UNIT,
        "--service-type=exec",
        &display,
        "--property=KillSignal=SIGINT",
        "--property=TimeoutStopSec=15s",
        &stop_post,
    ];
    if let Some(state_env) = &state_env {
        command.push(state_env);
    }
    command.extend(["--", "wf-recorder"]);
    command.extend(arguments.iter().map(String::as_str));
    config::write(
        &config::state().join("recording-path"),
        file_text.as_bytes(),
    )?;
    config::write(&config::state().join("recording-status"), b"1")?;
    if let Err(error) = output("systemd-run", &command) {
        config::write(&config::state().join("recording-status"), b"0")?;
        return Err(error);
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    if !is_recording() {
        bail!("The recorder stopped. See journalctl --user -u {RECORD_UNIT}");
    }
    drop(lock);
    if available("notify-send") {
        let _ = crate::detached(
            "notify-send",
            &[
                tr("Recording started", "Запись началась"),
                tr(
                    "Press Super+Shift+R again to stop",
                    "Super+Shift+R — остановить запись",
                ),
            ],
        );
    }
    Ok(())
}

fn stop() -> Result<()> {
    let _lock = config::lock("capture.lock")?;
    output("systemctl", &["--user", "stop", RECORD_UNIT])?;
    config::write(&config::state().join("recording-status"), b"0")?;
    if let Ok(path) = std::fs::read_to_string(config::state().join("recording-path")) {
        let file = Path::new(&path);
        if file.metadata().is_ok_and(|info| info.len() > 0) {
            notify(tr("Recording saved", "Запись сохранена"), file);
        } else {
            bail!("No frames were saved. See journalctl --user -u {RECORD_UNIT}");
        }
    }
    Ok(())
}

fn notify(title: &str, path: &Path) {
    if available("notify-send") {
        let _ = crate::detached("notify-send", &[title, &path.to_string_lossy()]);
    }
}
