use crate::{
    output,
    picker::{Picker, Row},
    tr,
};
use anyhow::{Result, bail};
use serde::Deserialize;

#[derive(Deserialize)]
struct Entry {
    id: u32,
    #[serde(rename = "type")]
    kind: String,
    info: Option<Info>,
}

#[derive(Deserialize)]
struct Info {
    #[serde(default)]
    props: serde_json::Value,
}

fn nodes(class: &str) -> Result<Vec<(u32, String)>> {
    let objects: Vec<Entry> = serde_json::from_str(&output("pw-dump", &[])?)?;
    let mut list: Vec<_> = objects
        .into_iter()
        .filter_map(|entry| {
            if entry.kind != "PipeWire:Interface:Node" {
                return None;
            }
            let props = entry.info?.props;
            if props["media.class"].as_str()? != class {
                return None;
            }
            let label = [
                "node.description",
                "application.name",
                "media.name",
                "node.nick",
                "node.name",
            ]
            .iter()
            .find_map(|key| props[*key].as_str().filter(|text| !text.is_empty()))?;
            Some((entry.id, label.to_owned()))
        })
        .collect();
    list.sort_by_key(|(_, name)| name.to_lowercase());
    Ok(list)
}

fn current(role: &str) -> Option<u32> {
    let text = output("wpctl", &["inspect", role]).ok()?;
    text.lines()
        .next()?
        .strip_prefix("id ")?
        .split(',')
        .next()?
        .parse()
        .ok()
}

pub fn choose_device(ui: &Picker, title: &str, input: bool) -> Result<()> {
    let role = if input {
        "@DEFAULT_AUDIO_SOURCE@"
    } else {
        "@DEFAULT_AUDIO_SINK@"
    };
    let default = current(role);
    let list = nodes(if input { "Audio/Source" } else { "Audio/Sink" })?;
    if list.is_empty() {
        return ui.info(
            title,
            tr(
                "No compatible audio devices detected",
                "Аудиоустройства не найдены",
            ),
        );
    }
    let rows: Vec<_> = list
        .iter()
        .map(|(id, name)| {
            let active = Some(*id) == default;
            Row {
                label: if active {
                    format!("{name}  ✓")
                } else {
                    name.clone()
                },
                icon: if input { "󰍬" } else { "󰕾" }.into(),
                initial: active,
                ..Row::default()
            }
        })
        .collect();
    if let Some(index) = ui.menu(title, &rows, false)? {
        output("wpctl", &["set-default", &list[index].0.to_string()])?;
    }
    Ok(())
}

pub fn volume(ui: &Picker, title: &str, key: &str) -> Result<()> {
    let target = match key {
        "volume" => "@DEFAULT_AUDIO_SINK@".to_owned(),
        "mic" => "@DEFAULT_AUDIO_SOURCE@".to_owned(),
        "stream" => {
            let list = nodes("Stream/Output/Audio")?;
            if list.is_empty() {
                return ui.info(
                    title,
                    tr(
                        "No apps are playing audio",
                        "Нет приложений с активным звуком",
                    ),
                );
            }
            let rows: Vec<_> = list.iter().map(|(_, name)| name.clone()).collect();
            let Some(index) = ui.choose(title, &rows)? else {
                return Ok(());
            };
            list[index].0.to_string()
        }
        _ => bail!("Unknown audio target"),
    };
    let status = output("wpctl", &["get-volume", &target])?;
    let current = status
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<f64>().ok())
        .map_or(0, |value| (value * 100.0).round() as u32);
    let muted = status.contains("[MUTED]");
    let mut choices = vec![Row {
        label: if muted {
            tr("Unmute", "Включить звук")
        } else {
            tr("Mute", "Выключить звук")
        }
        .into(),
        ..Row::default()
    }];
    let mut levels: Vec<_> = (0..=100).step_by(5).collect();
    if !levels.contains(&current) {
        levels.push(current);
        levels.sort_unstable();
    }
    choices.extend(levels.iter().map(|value| Row {
        label: format!("{value}%{}", if *value == current { "  ✓" } else { "" }),
        initial: *value == current,
        ..Row::default()
    }));
    match ui.menu(title, &choices, false)? {
        Some(0) => {
            output("wpctl", &["set-mute", &target, "toggle"])?;
        }
        Some(index) => {
            output(
                "wpctl",
                &["set-volume", &target, &format!("{}%", levels[index - 1])],
            )?;
        }
        None => {}
    }
    Ok(())
}
