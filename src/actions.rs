use crate::{config, output, picker::Picker, tr};
use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Deserialize)]
struct Window {
    id: u64,
    title: Option<String>,
    app_id: Option<String>,
}

pub fn select_window(ui: &Picker) -> Result<Option<u64>> {
    let windows: Vec<Window> =
        serde_json::from_str(&output("niri", &["msg", "--json", "windows"])?)?;
    let rows: Vec<_> = windows
        .iter()
        .map(|win| {
            format!(
                "{} · {}",
                win.title.as_deref().unwrap_or("—"),
                win.app_id.as_deref().unwrap_or("")
            )
        })
        .collect();
    Ok(ui
        .choose(tr("Open windows", "Открытые окна"), &rows)?
        .map(|index| windows[index].id))
}

pub fn workspace(ui: &Picker) -> Result<()> {
    let result: Vec<serde_json::Value> =
        serde_json::from_str(&output("niri", &["msg", "--json", "workspaces"])?)?;
    let rows: Vec<_> = result
        .iter()
        .map(|ws| {
            format!(
                "{} · {} · {}",
                ws["idx"],
                ws["name"].as_str().unwrap_or("—"),
                ws["output"].as_str().unwrap_or("—")
            )
        })
        .collect();
    if let Some(index) = ui.choose(tr("Workspaces", "Рабочие столы"), &rows)? {
        crate::focus_workspace(result[index]["id"].as_u64().context("workspace id")?)?;
    }
    Ok(())
}

pub fn files(ui: &Picker) -> Result<()> {
    let Some(query) = ui.input(tr("Search files by name", "Поиск файлов по имени"))?
    else {
        return Ok(());
    };
    let home = std::env::var("HOME")?;
    let paths = output(
        "fd",
        &[
            "--color",
            "never",
            "--fixed-strings",
            "--max-results",
            "200",
            "--",
            &query,
            &home,
        ],
    )?;
    let rows: Vec<_> = paths.lines().map(str::to_owned).collect();
    if let Some(index) = ui.choose(tr("Files", "Файлы"), &rows)? {
        crate::detached("gio", &["open", &rows[index]])?;
    }
    Ok(())
}

pub fn toggle(ui: &Picker, title: &str, key: &str) -> Result<()> {
    let enabled = match key {
        "wifi" => output("nmcli", &["radio", "wifi"])?.trim() == "enabled",
        "bluetooth" => output("bluetoothctl", &["show"])?
            .lines()
            .any(|line| line.trim() == "Powered: yes"),
        "dnd" => output("makoctl", &["mode"])?
            .lines()
            .any(|mode| mode == "do-not-disturb"),
        _ => bail!("Unknown toggle {key}"),
    };
    let options = [tr("Off", "Выкл."), tr("On", "Вкл.")]
        .iter()
        .enumerate()
        .map(|(i, label)| format!("{label}{}", if (i == 1) == enabled { " ✓" } else { "" }))
        .collect::<Vec<_>>();
    if let Some(index) = ui.choose(title, &options)? {
        let on = index == 1;
        match key {
            "wifi" => output("nmcli", &["radio", "wifi", if on { "on" } else { "off" }])?,
            "bluetooth" => output("bluetoothctl", &["power", if on { "on" } else { "off" }])?,
            _ => output(
                "makoctl",
                &["mode", if on { "-a" } else { "-r" }, "do-not-disturb"],
            )?,
        };
    }
    Ok(())
}

pub fn web_app(ui: &Picker, remove: bool) -> Result<()> {
    let folder = crate::xdg("XDG_DATA_HOME", ".local/share").join("applications");
    if remove {
        let mut files: Vec<_> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.starts_with("strivon-web-") && s.ends_with(".desktop"))
            })
            .collect();
        files.sort();
        let labels: Vec<_> = files
            .iter()
            .map(|path| {
                path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .trim_start_matches("strivon-web-")
                    .to_owned()
            })
            .collect();
        if let Some(index) = ui.choose(tr("Web apps", "Веб-приложения"), &labels)?
            && ui.confirm(&format!("{} · {}?", tr("Remove", "Удалить"), labels[index]))?
        {
            std::fs::remove_file(&files[index])?;
        }
        return Ok(());
    }
    let Some(name) = ui.input(tr("Web app name", "Название веб-приложения"))?
    else {
        return Ok(());
    };
    let id: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if name.chars().any(|c| c.is_control() || c == '\\') || id.trim_matches('-').is_empty() {
        bail!("Use a name with at least one Latin letter or digit");
    }
    let Some(url) = ui.input(tr("HTTPS address", "Адрес HTTPS"))? else {
        return Ok(());
    };
    if !url
        .strip_prefix("https://")
        .is_some_and(|value| !value.is_empty())
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "\"\\$`".contains(c))
    {
        bail!("Enter an HTTPS URL without spaces");
    }
    let file = folder.join(format!("strivon-web-{id}.desktop"));
    if file.exists() && !ui.confirm(tr("Replace this shortcut?", "Заменить этот ярлык?"))?
    {
        return Ok(());
    }
    let url = url.replace('%', "%%");
    let command = if crate::available("chromium") {
        format!("chromium \"--app={url}\"")
    } else {
        format!("gio open \"{url}\"")
    };
    config::write(&file,format!("[Desktop Entry]\nType=Application\nName={name}\nExec={command}\nIcon=web-browser\nCategories=Network;\n").as_bytes())
}

pub fn window_rule(ui: &Picker) -> Result<()> {
    let settings = config::read()?;
    let mut ids: Vec<_> = settings.floating_rules.keys().cloned().collect();
    if let Ok(raw) = output("niri", &["msg", "--json", "windows"]) {
        for window in serde_json::from_str::<Vec<Window>>(&raw)? {
            if let Some(id) = window.app_id.filter(|id| !ids.contains(id)) {
                ids.push(id);
            }
        }
    }
    ids.sort();
    let mut rows = vec![tr("Enter application ID", "Указать ID приложения").into()];
    rows.extend(ids.iter().map(|id| {
        format!(
            "{id} · {}",
            match settings.floating_rules.get(id) {
                Some(true) => "Floating",
                Some(false) => "Scrolling",
                None => tr("Automatic", "Автоматически"),
            }
        )
    }));
    let Some(index) = ui.choose(tr("Window rules", "Правила окон"), &rows)? else {
        return Ok(());
    };
    let id = if index == 0 {
        let Some(id) = ui.input(tr("Exact application ID", "Точный ID приложения"))?
        else {
            return Ok(());
        };
        id
    } else {
        ids[index - 1].clone()
    };
    if id.is_empty() || id.chars().any(|c| c.is_control()) {
        bail!("Invalid application ID");
    }
    let modes = [
        "Floating".into(),
        "Scrolling".into(),
        tr("Remove rule", "Удалить правило").into(),
    ];
    if let Some(index) = ui.choose(&id, &modes)? {
        config::update(|settings| {
            if index == 2 {
                settings.floating_rules.remove(&id);
            } else {
                settings.floating_rules.insert(id, index == 0);
            }
            Ok(())
        })?;
    }
    Ok(())
}

pub fn autostart(ui: &Picker) -> Result<()> {
    let apps = crate::desktop::applications();
    let directory = crate::xdg("XDG_CONFIG_HOME", ".config").join("autostart");
    let mut candidates = Vec::new();
    let mut rows = Vec::new();
    for app in apps {
        if !app
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            continue;
        }
        let path = directory.join(format!("strivon-autostart-{}", app.id));
        rows.push(format!(
            "{}{}",
            app.name,
            if path.is_file() { " ✓" } else { "" }
        ));
        candidates.push((app.id, path));
    }
    if let Some(index) = ui.choose(
        tr("Autostart next session", "Автозапуск при следующем входе"),
        &rows,
    )? {
        let (id, path) = &candidates[index];
        if path.is_file() {
            std::fs::remove_file(path)?;
        } else {
            let exe = std::env::current_exe()?;
            let exe = exe.to_str().context("executable path")?;
            if !exe
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
            {
                bail!("Unsupported launcher path");
            }
            config::write(path, format!("[Desktop Entry]\nType=Application\nName=Strivon autostart ({id})\nExec={exe} open-app {id}\nOnlyShowIn=Strivon;\n").as_bytes())?;
        }
    }
    Ok(())
}

pub fn keyboard(ui: &Picker, key: &str) -> Result<()> {
    if key == "switch-layout" {
        let options = [
            ("Alt+Shift", "grp:alt_shift_toggle"),
            ("Ctrl+Shift", "grp:ctrl_shift_toggle"),
            ("Caps Lock", "grp:caps_toggle"),
            ("Super+Space", "grp:win_space_toggle"),
            ("None", ""),
        ];
        let current = config::read()?.xkb_options;
        let labels: Vec<_> = options
            .iter()
            .map(|(label, value)| {
                format!(
                    "{label}{}",
                    if current.split(',').any(|part| part == *value) {
                        " ✓"
                    } else {
                        ""
                    }
                )
            })
            .collect();
        if let Some(index) = ui.choose(tr("Switch keyboard layout", "Смена раскладки"), &labels)?
        {
            if options[index].0 == "Super+Space" {
                bail!("Meta+Space is reserved for the app launcher. Use another combination.");
            }
            config::update(|settings| {
                let mut values: Vec<_> = settings
                    .xkb_options
                    .split(',')
                    .filter(|v| !v.starts_with("grp:") && !v.is_empty())
                    .map(str::to_owned)
                    .collect();
                if !options[index].1.is_empty() {
                    values.push(options[index].1.into());
                }
                settings.xkb_options = values.join(",");
                Ok(())
            })?;
        }
        return Ok(());
    }
    let raw = output("localectl", &["list-x11-keymap-layouts"])?;
    let configured = config::read()?.layouts;
    let mut list: Vec<_> = raw.lines().map(str::to_owned).collect();
    list.sort_by_key(|layout| {
        (
            !configured.split(',').any(|item| item == layout),
            layout.clone(),
        )
    });
    let labels: Vec<_> = list
        .iter()
        .map(|layout| {
            format!(
                "{layout}{}",
                if configured.split(',').any(|item| item == layout) {
                    " ✓"
                } else {
                    ""
                }
            )
        })
        .collect();
    if let Some(index) = ui.choose(
        tr("Toggle keyboard layout", "Добавить или убрать раскладку"),
        &labels,
    )? {
        config::update(|settings| {
            let mut active: Vec<_> = settings
                .layouts
                .split(',')
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
                .collect();
            let picked = &list[index];
            if active.contains(picked) {
                if active.len() == 1 {
                    bail!("Keep at least one keyboard layout");
                }
                active.retain(|v| v != picked);
            } else {
                active.push(picked.clone());
            }
            settings.layouts = active.join(",");
            Ok(())
        })?;
    }
    Ok(())
}
