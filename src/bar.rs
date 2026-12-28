use crate::{available, config, desktop, output};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub fn profile(profile: &str) -> Result<()> {
    if !matches!(profile, "omarchy" | "strivon") {
        bail!("Panel profile must be omarchy or strivon");
    }
    config::write(&config::dir().join("bar-profile"), profile.as_bytes())
}

pub fn theme(path: &str) -> Result<()> {
    let source: toml::Value = toml::from_str(&std::fs::read_to_string(path)?)?;
    let fields = [
        ("background", "background"),
        ("foreground", "foreground"),
        ("accent", "accent"),
        ("selection", "selection"),
        ("muted", "muted"),
        ("border", "accent"),
    ];
    let mut colors = serde_json::Map::new();
    for (target, key) in fields {
        let color = source
            .get(key)
            .and_then(toml::Value::as_str)
            .filter(|value| {
                value.len() == 7
                    && value.starts_with('#')
                    && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
            })
            .with_context(|| format!("Missing RGB color {key} in colors.toml"))?;
        colors.insert(target.into(), color.into());
    }
    config::write(
        &config::dir().join("bar-colors.json"),
        &serde_json::to_vec(&colors)?,
    )
}

pub fn sync() -> Result<()> {
    let dir = crate::xdg("XDG_CACHE_HOME", ".cache").join("strivon");
    prepare(&dir)?;
    config::write(
        &dir.join("shell.qml"),
        include_bytes!("../assets/shell.qml"),
    )?;
    config::write(
        &dir.join("picker.qml"),
        include_bytes!("../assets/picker.qml"),
    )
}

pub fn prepare(dir: &std::path::Path) -> Result<()> {
    let preferences = config::dir();
    for (name, defaults) in [
        ("bar-profile", &b"omarchy"[..]),
        ("bar-background", &b"profile"[..]),
        ("bar-colors.json", &b"{}"[..]),
        ("bar-clock-format", &b"dddd HH:mm"[..]),
        ("bar-tray-hidden.json", &b"[]"[..]),
        ("bar-world-clock.json", &br#"["Etc/UTC"]"#[..]),
    ] {
        let path = preferences.join(name);
        if !path.exists() {
            config::write(&path, defaults)?;
        }
    }
    for (name, contents) in [
        (
            "ClockModel.js",
            &include_bytes!("../assets/bar/ClockModel.js")[..],
        ),
        (
            "BarState.qml",
            &include_bytes!("../assets/bar/BarState.qml")[..],
        ),
        (
            "BarFeedback.qml",
            &include_bytes!("../assets/bar/BarFeedback.qml")[..],
        ),
        (
            "OMARCHY-LICENSE",
            &include_bytes!("../assets/bar/OMARCHY-LICENSE")[..],
        ),
    ] {
        config::write(&dir.join(name), contents)?;
    }
    Ok(())
}

fn fields(line: &str) -> Vec<String> {
    let mut result = vec![String::new()];
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            result.last_mut().unwrap().push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            result.push(String::new());
        } else {
            result.last_mut().unwrap().push(ch);
        }
    }
    result
}

fn network(scan: bool) -> Result<Value> {
    let active = output(
        "nmcli",
        &[
            "-t",
            "-f",
            "NAME,TYPE,UUID",
            "connection",
            "show",
            "--active",
        ],
    )?;
    let connections: Vec<_> = active
        .lines()
        .map(fields)
        .filter(|r| r.len() == 3 && r[1] != "loopback")
        .map(|r| json!({"name":r[0],"kind":r[1],"uuid":r[2]}))
        .collect();
    let wifi_available = output("nmcli", &["-t", "-f", "TYPE", "device", "status"])?
        .lines()
        .any(|kind| kind == "wifi");
    let radio = output("nmcli", &["radio", "wifi"])?.trim() == "enabled";
    let saved = if scan {
        output(
            "nmcli",
            &["-t", "-f", "NAME,TYPE,UUID", "connection", "show"],
        )?
    } else {
        String::new()
    };
    let saved: Vec<_> = saved
        .lines()
        .map(fields)
        .filter(|r| {
            r.len() == 3 && matches!(r[1].as_str(), "802-11-wireless" | "vpn" | "wireguard")
        })
        .map(|r| json!({"name":r[0],"kind":r[1],"uuid":r[2]}))
        .collect();
    Ok(
        json!({"connections":connections,"radio":radio,"wifiAvailable":wifi_available,"saved":saved}),
    )
}

pub fn data(kind: &str) -> Result<()> {
    let value = match kind {
        "network" => network(false)?,
        "network-panel" => network(true)?,
        "power" => {
            let current = output("powerprofilesctl", &["get"])?;
            let raw = output("powerprofilesctl", &["list"])?;
            let profiles: Vec<_> = raw
                .lines()
                .filter_map(|line| {
                    let name = line
                        .trim()
                        .trim_start_matches('*')
                        .trim()
                        .trim_end_matches(':');
                    ["performance", "balanced", "power-saver"]
                        .contains(&name)
                        .then_some(name)
                })
                .collect();
            json!({"active":current.trim(),"profiles":profiles})
        }
        "brightness" => {
            let raw = output("brightnessctl", &["-c", "backlight", "-m", "info"])?;
            let current = raw
                .lines()
                .next()
                .and_then(|line| line.split(',').nth(3))
                .and_then(|value| value.trim_end_matches('%').parse::<u32>().ok());
            json!({"percent":current})
        }
        "display" => serde_json::from_str(&output("niri", &["msg", "--json", "outputs"])?)?,
        "world-clock" => {
            let zones: Vec<String> = serde_json::from_slice(&std::fs::read(
                config::dir().join("bar-world-clock.json"),
            )?)?;
            let cities: Vec<_> = zones
                .iter()
                .filter_map(|zone| {
                    let time = std::process::Command::new("date")
                        .arg("+%H:%M")
                        .env("TZ", zone)
                        .output()
                        .ok()?;
                    time.status.success().then(|| {
                        json!({
                            "zone": zone,
                            "city": zone.rsplit('/').next().unwrap_or(zone).replace('_', " "),
                            "time": String::from_utf8_lossy(&time.stdout).trim(),
                        })
                    })
                })
                .collect();
            json!({"cities": cities})
        }
        "updates" => {
            let result = std::process::Command::new("checkupdates")
                .arg("--nocolor")
                .output()?;
            if !result.status.success() && result.status.code() != Some(2) {
                bail!("{}", String::from_utf8_lossy(&result.stderr).trim());
            }
            json!({"count":String::from_utf8_lossy(&result.stdout).lines().filter(|line| !line.trim().is_empty()).count()})
        }
        "capabilities" => {
            let commands = [
                "nmcli",
                "bluetoothctl",
                "powerprofilesctl",
                "brightnessctl",
                "checkupdates",
                "nmtui",
                "bluetui",
                "pavucontrol",
                "notify-send",
                "udevadm",
            ];
            let caps: serde_json::Map<String, Value> = commands
                .into_iter()
                .map(|name| (name.into(), json!(available(name))))
                .collect();
            let notifications = output(
                "busctl",
                &[
                    "--user",
                    "call",
                    "org.freedesktop.DBus",
                    "/org/freedesktop/DBus",
                    "org.freedesktop.DBus",
                    "NameHasOwner",
                    "s",
                    "org.freedesktop.Notifications",
                ],
            )
            .is_ok_and(|state| state.trim() == "b true");
            json!({"commands":caps,"notificationsOwned":notifications})
        }
        _ => bail!("Unknown panel data source"),
    };
    println!("{value}");
    Ok(())
}

pub fn command(args: &[String]) -> Result<()> {
    let kind = args.first().map(String::as_str).context("panel command")?;
    let arg = args.get(1).map(String::as_str).unwrap_or_default();
    let uuid = |s: &str| s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    match kind {
        "wifi-ask" if !arg.is_empty() && arg.len() <= 128 => {
            desktop::spawn_terminal(&["nmcli", "--ask", "device", "wifi", "connect", "--", arg])
        }
        "network-manage" if available("nmtui") => desktop::spawn_terminal(&["nmtui"]),
        "wifi-scan" => output("nmcli", &["device", "wifi", "rescan"]).map(|_| ()),
        "wifi-radio" if matches!(arg, "on" | "off") => {
            output("nmcli", &["radio", "wifi", arg]).map(|_| ())
        }
        "profile" if matches!(arg, "performance" | "balanced" | "power-saver") => {
            output("powerprofilesctl", &["set", arg]).map(|_| ())
        }
        "brightness" if arg.parse::<u8>().is_ok_and(|v| v <= 100) => output(
            "brightnessctl",
            &["-c", "backlight", "set", &format!("{arg}%")],
        )
        .map(|_| ()),
        "bt-manage" if available("bluetui") => desktop::spawn_terminal(&["bluetui"]),
        "bt-manage" => desktop::spawn_terminal(&["bluetoothctl"]),
        "network-up" if uuid(arg) => {
            desktop::spawn_terminal(&["nmcli", "--ask", "connection", "up", "uuid", arg])
        }
        "network-down" | "network-delete" if uuid(arg) => output(
            "nmcli",
            &[
                "connection",
                kind.trim_start_matches("network-"),
                "uuid",
                arg,
            ],
        )
        .map(|_| ()),
        "clock-format" if ["dddd HH:mm", "HH:mm", "d MMMM 'W'ww yyyy"].contains(&arg) => {
            config::write(&config::dir().join("bar-clock-format"), arg.as_bytes())
        }
        "background" if matches!(arg, "profile" | "opaque" | "transparent") => {
            config::write(&config::dir().join("bar-background"), arg.as_bytes())
        }
        "tray-toggle" if !arg.is_empty() && arg.len() <= 512 => {
            let path = config::dir().join("bar-tray-hidden.json");
            let mut hidden: Vec<String> = serde_json::from_slice(&std::fs::read(&path)?)?;
            if let Some(index) = hidden.iter().position(|id| id == arg) {
                hidden.remove(index);
            } else {
                hidden.push(arg.to_owned());
            }
            config::write(&path, &serde_json::to_vec(&hidden)?)
        }
        "world-clock-add" | "world-clock-remove" => {
            let path = config::dir().join("bar-world-clock.json");
            let mut zones: Vec<String> = serde_json::from_slice(&std::fs::read(&path)?)?;
            if kind == "world-clock-add" {
                let known: Vec<_> = output("timedatectl", &["list-timezones"])?
                    .lines()
                    .filter(|zone| !zones.iter().any(|current| current == zone))
                    .map(str::to_owned)
                    .collect();
                let ui = crate::picker::Picker(true);
                if let Some(index) =
                    ui.choose(crate::tr("Add timezone", "Добавить часовой пояс"), &known)?
                {
                    zones.push(known[index].clone());
                }
            } else {
                zones.retain(|zone| zone != arg);
            }
            config::write(&path, &serde_json::to_vec(&zones)?)
        }
        "timezone" => {
            let ui = crate::picker::Picker(true);
            let zones: Vec<_> = output("timedatectl", &["list-timezones"])?
                .lines()
                .map(str::to_owned)
                .collect();
            if let Some(index) = ui.choose(crate::tr("Timezone", "Часовой пояс"), &zones)?
            {
                output("timedatectl", &["set-timezone", &zones[index]])?;
            }
            Ok(())
        }
        _ => bail!("Unsupported panel command"),
    }
}
