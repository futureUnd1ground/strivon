use crate::{
    config::{self, Output},
    picker::Picker,
    tr,
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Deserialize)]
struct Mode {
    width: u32,
    height: u32,
    refresh_rate: u32,
}

impl Mode {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn frequency(&self) -> String {
        let value = format!("{:.3}", f64::from(self.refresh_rate) / 1000.0);
        format!(
            "{} {}",
            value.trim_end_matches('0').trim_end_matches('.'),
            tr("Hz", "Гц")
        )
    }

    fn spec(&self) -> String {
        format!(
            "{}x{}@{}.{:03}",
            self.width,
            self.height,
            self.refresh_rate / 1000,
            self.refresh_rate % 1000
        )
    }
}

#[derive(Deserialize)]
struct LiveOutput {
    make: String,
    model: String,
    serial: Option<String>,
    modes: Vec<Mode>,
    current_mode: Option<usize>,
    vrr_supported: bool,
    logical: Option<Logical>,
}

#[derive(Deserialize)]
struct Logical {
    x: i32,
    y: i32,
    scale: f64,
    width: u32,
    height: u32,
    transform: String,
}

fn live() -> Result<BTreeMap<String, LiveOutput>> {
    let socket = std::env::var_os("STRIVON_PREVIEW_HOST_SOCKET")
        .or_else(|| std::env::var_os("NIRI_SOCKET"))
        .context("Niri IPC socket")?;
    let mut value = crate::niri_request(&socket, "Outputs".into())?;
    Ok(serde_json::from_value(value["Outputs"].take())?)
}

fn preview() -> bool {
    std::env::var_os("STRIVON_PREVIEW_HOST_SOCKET").is_some()
}

pub fn searchable() -> Vec<(String, String)> {
    if std::env::var_os("NIRI_SOCKET").is_none() && !preview() {
        return vec![];
    }
    live()
        .unwrap_or_default()
        .into_iter()
        .map(|(name, display)| {
            let frequencies = display
                .modes
                .iter()
                .map(|mode| format!("{} Hz", (mode.refresh_rate + 500) / 1000))
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(" ");
            (
                name,
                format!(
                    "{} {} {frequencies} герцовка refresh rate частота обновления",
                    display.make, display.model
                ),
            )
        })
        .collect()
}

fn managed_session() -> bool {
    !preview()
        && std::env::var_os("STRIVON_EXE").is_some()
        && std::env::var_os("NIRI_SOCKET").is_some()
}

pub fn edit(ui: &Picker, target: Option<&str>) -> Result<()> {
    let displays = if std::env::var_os("NIRI_SOCKET").is_some() || preview() {
        live()?
    } else {
        BTreeMap::new()
    };
    let settings = config::read()?;
    let mut keys: Vec<_> = displays.keys().cloned().collect();
    if displays.is_empty() {
        keys.extend(settings.displays.keys().cloned());
    }
    let name = match target {
        Some(name) => name.to_owned(),
        None => {
            let mut rows = vec![tr("Display profiles", "Профили мониторов").into()];
            rows.extend(keys.iter().map(|key| {
                let Some(display) = displays.get(key) else {
                    return key.clone();
                };
                let mode = display
                    .current_mode
                    .and_then(|index| display.modes.get(index))
                    .map(|mode| format!("{} × {} · {}", mode.width, mode.height, mode.frequency()))
                    .unwrap_or_else(|| tr("Off", "Выключен").into());
                let position = display
                    .logical
                    .as_ref()
                    .map(|l| format!("({}, {}) · {:.2}×", l.x, l.y, l.scale))
                    .unwrap_or_default();
                format!(
                    "{key} · {} {} · {mode} · {position}",
                    display.make, display.model
                )
            }));
            rows.push(
                tr(
                    "Enter connector for next session",
                    "Указать разъём для следующей сессии",
                )
                .into(),
            );
            match ui.choose(tr("Displays", "Мониторы"), &rows)? {
                None => return Ok(()),
                Some(0) => return profiles(ui),
                Some(index) if index <= keys.len() => keys[index - 1].clone(),
                Some(_) => {
                    let Some(name) =
                        ui.input(tr("Connector, e.g. DP-1", "Разъём, например DP-1"))?
                    else {
                        return Ok(());
                    };
                    name
                }
            }
        }
    };
    let display = displays.get(&name);
    let id = display
        .and_then(|info| {
            info.serial
                .as_ref()
                .filter(|s| !s.is_empty())
                .map(|serial| format!("{} {} {serial}", info.make, info.model))
        })
        .unwrap_or_else(|| name.clone());
    let mut draft = settings
        .displays
        .get(&id)
        .or_else(|| settings.displays.get(&name))
        .cloned()
        .unwrap_or_default();
    let current = display.and_then(|out| out.current_mode.and_then(|idx| out.modes.get(idx)));
    loop {
        let chosen_mode = draft
            .mode
            .as_ref()
            .and_then(|spec| display?.modes.iter().find(|mode| &mode.spec() == spec));
        let effective = chosen_mode.or(current);
        let resolution = effective.map(|mode| format!("{} × {}", mode.width, mode.height));
        let scale = draft
            .scale
            .or_else(|| display?.logical.as_ref().map(|logical| logical.scale));
        let position = draft.position.or_else(|| {
            display?
                .logical
                .as_ref()
                .map(|logical| [logical.x, logical.y])
        });
        let rotation = draft.transform.as_deref().or_else(|| {
            display?
                .logical
                .as_ref()
                .map(|logical| logical.transform.as_str())
        });
        let mut rows = vec![
            format!(
                "{} · {}",
                tr("Enabled", "Включён"),
                if draft.off {
                    tr("No", "Нет")
                } else {
                    tr("Yes", "Да")
                }
            ),
            format!(
                "{} · {}",
                tr("Resolution", "Разрешение"),
                resolution
                    .as_deref()
                    .or(draft.mode.as_deref())
                    .unwrap_or(tr("Automatic", "Автоматически"))
            ),
            format!(
                "{} · {}",
                tr("Refresh rate", "Частота обновления"),
                effective
                    .map(Mode::frequency)
                    .unwrap_or_else(|| tr("Automatic", "Автоматически").into())
            ),
            format!(
                "{} · {}",
                tr("Scale", "Масштаб"),
                scale
                    .map(|value| format!("{:.0}%", value * 100.0))
                    .unwrap_or_else(|| tr("Automatic", "Автоматически").into())
            ),
            format!(
                "{} · {}",
                tr("Rotation", "Поворот"),
                rotation
                    .map(rotation_label)
                    .unwrap_or(tr("Normal", "Обычный"))
            ),
            format!(
                "{} · {}",
                tr("Position", "Расположение"),
                position
                    .map(|[x, y]| format!("{x}, {y}"))
                    .unwrap_or_else(|| tr("Automatic", "Автоматически").into())
            ),
            format!(
                "VRR · {}",
                match draft.vrr.as_deref() {
                    Some("on") => tr("On", "Включён"),
                    Some("auto") => tr("On demand", "По запросу"),
                    _ => tr("Off", "Выключен"),
                }
            ),
            tr("Reset draft", "Сбросить черновик").into(),
            if preview() {
                tr("Save in preview", "Сохранить в превью")
            } else if !managed_session() {
                tr("Save for next session", "Сохранить для следующей сессии")
            } else {
                tr(
                    "Apply · 15 s to confirm",
                    "Применить · 15 с на подтверждение",
                )
            }
            .into(),
        ];
        rows.push(
            tr(
                "HDR and native mirroring availability",
                "Доступность HDR и штатного зеркалирования",
            )
            .into(),
        );
        match ui.choose(&name, &rows)? {
            None => return Ok(()),
            Some(0) => draft.off = !draft.off,
            Some(1) => {
                if let Some(display) = display {
                    let resolutions: Vec<_> = display
                        .modes
                        .iter()
                        .map(Mode::dimensions)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    let mut labels = vec![tr("Automatic", "Автоматически").into()];
                    labels.extend(
                        resolutions
                            .iter()
                            .map(|(width, height)| format!("{width} × {height}")),
                    );
                    match ui.choose(tr("Resolution", "Разрешение"), &labels)? {
                        Some(0) => draft.mode = None,
                        Some(index) => {
                            let dimensions = resolutions[index - 1];
                            let previous = effective.map(|mode| mode.refresh_rate);
                            let modes = display
                                .modes
                                .iter()
                                .filter(|mode| mode.dimensions() == dimensions);
                            if let Some(mode) = modes.max_by_key(|mode| {
                                (Some(mode.refresh_rate) == previous, mode.refresh_rate)
                            }) {
                                draft.mode = Some(mode.spec());
                            }
                        }
                        None => {}
                    }
                } else if let Some(value) = ui.input("1920x1080@60.000 / auto")? {
                    draft.mode = (value != "auto").then_some(value);
                }
            }
            Some(2) => {
                if let Some(display) = display {
                    let Some(dimensions) = effective
                        .or_else(|| display.modes.first())
                        .map(Mode::dimensions)
                    else {
                        ui.info(
                            tr("Refresh rate", "Частота обновления"),
                            tr("No modes advertised", "Монитор не сообщил доступные режимы"),
                        )?;
                        continue;
                    };
                    let mut modes: Vec<_> = display
                        .modes
                        .iter()
                        .filter(|mode| mode.dimensions() == dimensions)
                        .collect();
                    modes.sort_by_key(|mode| std::cmp::Reverse(mode.refresh_rate));
                    modes.dedup_by_key(|mode| mode.refresh_rate);
                    let labels: Vec<_> = modes
                        .iter()
                        .map(|mode| {
                            let mark = if effective
                                .is_some_and(|active| active.refresh_rate == mode.refresh_rate)
                            {
                                "●  "
                            } else {
                                "   "
                            };
                            format!("{mark}{}", mode.frequency())
                        })
                        .collect();
                    if let Some(index) = ui.choose(
                        &format!(
                            "{} × {} · {}",
                            dimensions.0,
                            dimensions.1,
                            tr("Refresh rate", "Частота")
                        ),
                        &labels,
                    )? {
                        draft.mode = Some(modes[index].spec());
                    }
                } else {
                    ui.info(
                        tr("Refresh rate", "Частота обновления"),
                        tr(
                            "Use Resolution to enter an offline mode",
                            "Для отключённого монитора укажите режим в разделе «Разрешение»",
                        ),
                    )?;
                }
            }
            Some(3) => {
                let values = [50, 75, 100, 110, 125, 150, 175, 200, 225, 250, 300, 400];
                let mut labels = vec![tr("Automatic", "Автоматически").into()];
                labels.extend(values.map(|value| format!("{value}%")));
                if let Some(index) = ui.choose(tr("Scale", "Масштаб"), &labels)? {
                    draft.scale = index
                        .checked_sub(1)
                        .map(|index| f64::from(values[index]) / 100.0);
                }
            }
            Some(4) => {
                let values = [
                    "normal",
                    "90",
                    "180",
                    "270",
                    "flipped",
                    "flipped-90",
                    "flipped-180",
                    "flipped-270",
                ];
                let labels = values.map(|value| rotation_label(value).to_owned());
                if let Some(index) = ui.choose(tr("Rotation", "Поворот"), &labels)? {
                    draft.transform = Some(values[index].into());
                }
            }
            Some(5) => {
                draft.position = choose_position(
                    ui,
                    &name,
                    &displays,
                    effective,
                    draft.scale,
                    draft.transform.as_deref(),
                    draft.position,
                )?
            }
            Some(6) => {
                if display.is_some_and(|display| !display.vrr_supported) {
                    ui.info(
                        "VRR",
                        tr(
                            "This monitor does not advertise VRR",
                            "Монитор не сообщает о поддержке VRR",
                        ),
                    )?;
                } else if let Some(index) = ui.choose(
                    "VRR",
                    &[
                        tr("Off", "Выключен"),
                        tr("On", "Включён"),
                        tr("On demand", "По запросу"),
                    ]
                    .map(str::to_owned),
                )? {
                    draft.vrr = Some(["off", "on", "auto"][index].into());
                }
            }
            Some(7) => draft = Output::default(),
            Some(8) => {
                let mut next = settings.displays.clone();
                if name != id {
                    next.remove(&name);
                }
                next.insert(id.clone(), draft.clone());
                apply(ui, next)?;
                return Ok(());
            }
            Some(_) => ui.info(
                "HDR / mirror",
                tr(
                    "Unavailable in the supported Niri configuration",
                    "Недоступно в поддерживаемой конфигурации Niri",
                ),
            )?,
        }
    }
}

fn rotation_label(value: &str) -> &str {
    match value {
        "normal" | "Normal" => tr("Normal", "Обычный"),
        "90" | "Rotate90" => "90°",
        "180" | "Rotate180" => "180°",
        "270" | "Rotate270" => "270°",
        "flipped" | "Flipped" => tr("Flipped", "Отражение"),
        "flipped-90" | "Flipped90" => tr("Flipped 90°", "Отражение 90°"),
        "flipped-180" | "Flipped180" => tr("Flipped 180°", "Отражение 180°"),
        "flipped-270" | "Flipped270" => tr("Flipped 270°", "Отражение 270°"),
        _ => value,
    }
}

fn choose_position(
    ui: &Picker,
    name: &str,
    displays: &BTreeMap<String, LiveOutput>,
    mode: Option<&Mode>,
    scale: Option<f64>,
    transform: Option<&str>,
    old: Option<[i32; 2]>,
) -> Result<Option<[i32; 2]>> {
    let own = displays.get(name).and_then(|out| out.logical.as_ref());
    let scale = scale
        .or_else(|| own.map(|logical| logical.scale))
        .unwrap_or(1.0);
    let sideways = transform
        .or_else(|| own.map(|logical| logical.transform.as_str()))
        .is_some_and(|value| {
            [
                "90",
                "270",
                "flipped-90",
                "flipped-270",
                "Rotate90",
                "Rotate270",
                "Flipped90",
                "Flipped270",
            ]
            .contains(&value)
        });
    let (width, height) = mode.map_or_else(
        || own.map_or((0, 0), |l| (l.width as i32, l.height as i32)),
        |mode| {
            let (w, h) = if sideways {
                (mode.height, mode.width)
            } else {
                (mode.width, mode.height)
            };
            (
                (f64::from(w) / scale).round() as i32,
                (f64::from(h) / scale).round() as i32,
            )
        },
    );
    let mut labels = vec![tr("Automatic", "Автоматически").into(), "0, 0".into()];
    let mut positions = vec![None, Some([0, 0])];
    for (other, output) in displays {
        let Some(logical) = output.logical.as_ref().filter(|_| other != name) else {
            continue;
        };
        labels.extend([
            format!("{} {other}", tr("Right of", "Справа от")),
            format!("{} {other}", tr("Left of", "Слева от")),
            format!("{} {other}", tr("Below", "Ниже")),
            format!("{} {other}", tr("Above", "Выше")),
        ]);
        positions.extend([
            Some([logical.x + logical.width as i32, logical.y]),
            Some([logical.x - width, logical.y]),
            Some([logical.x, logical.y + logical.height as i32]),
            Some([logical.x, logical.y - height]),
        ]);
    }
    labels.push(tr("Custom coordinates…", "Свои координаты…").into());
    match ui.choose(tr("Display arrangement", "Расположение экранов"), &labels)?
    {
        None => Ok(old),
        Some(index) if index < positions.len() => Ok(positions[index]),
        Some(_) => {
            let Some(value) = ui.input("X Y")? else {
                return Ok(old);
            };
            let values: Vec<i32> = value
                .split_whitespace()
                .map(str::parse)
                .collect::<std::result::Result<_, _>>()?;
            Ok(Some(values.try_into().map_err(|_| {
                anyhow::anyhow!("Expected two coordinates")
            })?))
        }
    }
}

fn profiles(ui: &Picker) -> Result<()> {
    let settings = config::read()?;
    let mut rows = vec![
        tr(
            "Save current output settings as profile",
            "Сохранить текущие настройки как профиль",
        )
        .into(),
    ];
    rows.extend(settings.profiles.keys().cloned());
    match ui.choose(tr("Profiles", "Профили"), &rows)? {
        Some(0) => {
            if let Some(name) = ui.input(tr("Profile name", "Имя профиля"))? {
                config::update(|settings| {
                    settings.profiles.insert(name, settings.displays.clone());
                    Ok(())
                })?;
            }
        }
        Some(index) => apply(ui, settings.profiles[&rows[index]].clone())?,
        None => {}
    }
    Ok(())
}

#[derive(serde::Serialize, Deserialize)]
struct Pending {
    id: String,
    deadline: u64,
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
fn journal() -> std::path::PathBuf {
    config::state().join("display-pending.json")
}
fn pending() -> Result<Option<Pending>> {
    match fs::read(journal()) {
        Ok(data) => Ok(Some(serde_json::from_slice(&data)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub fn recover_locked(force: bool) -> Result<()> {
    if let Some(pending) = pending()? {
        if !force && now()? < pending.deadline {
            bail!("A display preview is active");
        }
        config::write_niri(&config::read()?)?;
        fs::remove_file(journal())?;
    }
    Ok(())
}

fn apply(ui: &Picker, displays: BTreeMap<String, Output>) -> Result<()> {
    let lock = config::lock("settings.lock")?;
    recover_locked(false)?;
    let mut next = config::read()?;
    next.displays = displays;
    if !managed_session() {
        let prompt = if preview() {
            tr(
                "Save settings in the isolated preview?",
                "Сохранить настройки в изолированном превью?",
            )
        } else {
            tr(
                "Save outputs for the next login?",
                "Сохранить настройки до следующего входа?",
            )
        };
        if ui.confirm(prompt)? {
            config::commit(&next, true)?;
        }
        return Ok(());
    }
    let connected = live()?;
    if !connected.is_empty()
        && connected.iter().all(|(connector, display)| {
            let id = format!(
                "{} {} {}",
                display.make,
                display.model,
                display.serial.as_deref().unwrap_or("")
            );
            next.displays
                .get(&id)
                .or_else(|| next.displays.get(connector))
                .is_some_and(|conf| conf.off)
        })
    {
        bail!("At least one connected output must stay enabled");
    }
    let id = format!("{}-{}", now()?, std::process::id());
    config::write(
        &journal(),
        &serde_json::to_vec(&Pending {
            id: id.clone(),
            deadline: now()? + 15,
        })?,
    )?;
    let watchdog = Command::new(std::env::current_exe()?)
        .args(["display-watch", &id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut watchdog = match watchdog {
        Ok(child) => child,
        Err(error) => {
            fs::remove_file(journal())?;
            return Err(error.into());
        }
    };
    std::thread::spawn(move || {
        let _ = watchdog.wait();
    });
    if let Err(error) = config::write_niri(&next) {
        recover_locked(true)?;
        return Err(error);
    }
    drop(lock);
    let confirmed = ui.confirm(tr(
        "Keep display settings? (15 s)",
        "Сохранить настройки мониторов? (15 с)",
    ));
    let _lock = config::lock("settings.lock")?;
    let active = pending()?.filter(|entry| entry.id == id);
    if let Some(entry) = active {
        if confirmed.as_ref().is_ok_and(|choice| *choice) && now()? < entry.deadline {
            if let Err(error) = config::commit(&next, true) {
                recover_locked(true)?;
                return Err(error);
            }
            fs::remove_file(journal())?;
        } else {
            recover_locked(true)?;
        }
    } else if confirmed.as_ref().is_ok_and(|choice| *choice) {
        bail!("The display confirmation expired");
    }
    confirmed.map(|_| ())
}

pub fn watch(id: &str) -> Result<()> {
    let duration = pending()?
        .filter(|p| p.id == id)
        .context("display journal")?
        .deadline
        .saturating_sub(now()?);
    std::thread::sleep(Duration::from_secs(duration));
    let _lock = config::lock("settings.lock")?;
    if pending()?.is_some_and(|pending| pending.id == id) {
        recover_locked(true)?;
    }
    Ok(())
}
