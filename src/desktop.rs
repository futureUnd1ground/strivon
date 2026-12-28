use crate::{
    available, config,
    picker::{Picker, Row},
    tr, xdg,
};
use anyhow::{Context, Result, bail};
use gio::glib::object::Cast;
use gio::prelude::*;
use gio_unix::DesktopAppInfo;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

#[derive(Clone)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub keywords: String,
    info: DesktopAppInfo,
}

impl App {
    fn from_info(info: gio::AppInfo) -> Option<Self> {
        let info = info.downcast::<DesktopAppInfo>().ok()?;
        let id = info.id()?.into();
        Some(Self {
            id,
            name: info.display_name().into(),
            icon: info.string("Icon").map_or_else(String::new, Into::into),
            keywords: info
                .keywords()
                .iter()
                .map(|word| word.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            info,
        })
    }

    fn has_category(&self, category: &str) -> bool {
        self.info
            .categories()
            .is_some_and(|categories| categories.split(';').any(|item| item == category))
    }
}

pub fn applications() -> Vec<App> {
    let mut apps: Vec<_> = gio::AppInfo::all()
        .into_iter()
        .filter(|info| info.should_show())
        .filter_map(App::from_info)
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

/// Installed AUR packages retain PKGBUILD's pkgdesc in the local pacman database.
pub fn application_descriptions(apps: &[App]) -> Vec<String> {
    let paths: Vec<_> = apps
        .iter()
        .filter_map(|app| app.info.filename())
        .filter_map(|path| path.to_str().map(str::to_owned))
        .collect();
    let mut owners = BTreeMap::new();
    if !paths.is_empty()
        && let Ok(result) = Command::new("pacman")
            .args(["-Qo", "--"])
            .args(paths)
            .env("LC_ALL", "C")
            .output()
    {
        for line in String::from_utf8_lossy(&result.stdout).lines() {
            if let Some((path, package)) = line.rsplit_once(" is owned by ")
                && let Some((name, _)) = package.split_once(' ')
            {
                owners.insert(path.to_owned(), name.to_owned());
            }
        }
    }
    let packages: BTreeSet<_> = owners.values().map(String::as_str).collect();
    let mut descriptions = BTreeMap::new();
    if !packages.is_empty()
        && let Ok(info) = crate::output(
            "pacman",
            &[
                &["-Qi", "--"][..],
                &packages.into_iter().collect::<Vec<_>>(),
            ]
            .concat(),
        )
    {
        let mut name = "";
        for line in info.lines() {
            if let Some((key, value)) = line.split_once(':') {
                match key.trim() {
                    "Name" => name = value.trim(),
                    "Description" if !name.is_empty() => {
                        descriptions.insert(name.to_owned(), value.trim().to_owned());
                    }
                    _ => {}
                }
            }
        }
    }
    apps.iter()
        .map(|app| {
            let description = app
                .info
                .filename()
                .as_deref()
                .and_then(Path::to_str)
                .and_then(|path| owners.get(path))
                .and_then(|package| descriptions.get(package))
                .filter(|value| !value.is_empty() && *value != "None");
            description
                .cloned()
                .or_else(|| app.info.description().map(Into::into))
                .unwrap_or_default()
        })
        .collect()
}

fn exec(info: &DesktopAppInfo) -> Option<Vec<String>> {
    let exec = info.commandline()?;
    let mut args = shell_words::split(exec.to_str()?).ok()?;
    args.retain(|arg| !["%f", "%F", "%u", "%U", "%i", "%c", "%k"].contains(&arg.as_str()));
    if args.is_empty() || args.iter().any(|arg| arg.contains('%')) {
        return None;
    }
    Some(args)
}

fn terminal_spec(info: &DesktopAppInfo) -> Option<(Vec<String>, String)> {
    let args = exec(info)?;
    let executable = Path::new(&args[0]).file_name()?.to_str()?;
    if executable == "footclient"
        || args
            .iter()
            .any(|arg| arg == "--server" || arg.starts_with("--server="))
    {
        return None;
    }
    let marker =
        info.string("X-TerminalArgExec")
            .map(String::from)
            .or_else(|| match executable {
                "gnome-terminal" | "kgx" | "ptyxis" | "wezterm" => Some("--".into()),
                "foot" | "xterm" | "alacritty" | "konsole" | "xfce4-terminal" | "mate-terminal"
                | "ghostty" | "kitty" | "st" | "tilix" => Some("-e".into()),
                _ => None,
            })?;
    if !marker.starts_with('-') || marker.chars().any(char::is_whitespace) {
        return None;
    }
    Some((args, marker))
}

pub fn terminal_command(args: &[&str]) -> Result<Command> {
    let settings = config::read()?;
    let (argv, marker) = settings
        .terminal_desktop
        .as_deref()
        .and_then(DesktopAppInfo::new)
        .and_then(|info| terminal_spec(&info))
        .unwrap_or_else(|| (vec![settings.terminal], "-e".into()));
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    if Path::new(&argv[0])
        .file_name()
        .is_some_and(|name| name == "foot")
    {
        let palette_path = xdg("XDG_CACHE_HOME", ".cache").join("strivon/foot.ini");
        config::write(&palette_path, settings.theme.palette().foot().as_bytes())?;
        command.arg("--config").arg(palette_path);
    }
    if !args.is_empty() {
        command.arg(marker).args(args);
    }
    Ok(command)
}

pub fn spawn_terminal(args: &[&str]) -> Result<()> {
    let mut child = terminal_command(args)?
        .spawn()
        .context("Start the selected terminal emulator")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn launch(id: &str) -> Result<()> {
    let app = DesktopAppInfo::new(id)
        .with_context(|| format!("Desktop application unavailable: {id}"))?;
    if app.boolean("Terminal")
        && let Some(argv) = exec(&app)
    {
        return spawn_terminal(&argv.iter().map(String::as_str).collect::<Vec<_>>());
    }
    app.launch(&[], None::<&gio::AppLaunchContext>)?;
    Ok(())
}

pub fn open_browser() -> Result<()> {
    let app = gio::AppInfo::default_for_type("x-scheme-handler/http", false)
        .or_else(|| gio::AppInfo::default_for_type("x-scheme-handler/https", false))
        .context("Choose a default browser first")?;
    app.launch(&[], None::<&gio::AppLaunchContext>)?;
    Ok(())
}

pub fn open_files() -> Result<()> {
    let home = std::env::var_os("HOME").context("HOME")?;
    if let Some(app) = gio::AppInfo::default_for_type("inode/directory", false) {
        app.launch(&[gio::File::for_path(home)], None::<&gio::AppLaunchContext>)?;
        return Ok(());
    }
    crate::detached(&config::read()?.file_manager, &[])
}

struct Role<'a> {
    category: &'static str,
    types: &'a [&'a str],
}

fn registered_types(ui: &Picker) -> Result<Option<String>> {
    let mut types: BTreeSet<String> = gio::content_types_get_registered()
        .into_iter()
        .map(Into::into)
        .collect();
    types.extend(
        gio::AppInfo::all()
            .iter()
            .flat_map(|app| app.supported_types())
            .map(String::from),
    );
    let types: Vec<_> = types.into_iter().collect();
    let rows: Vec<_> = types
        .iter()
        .map(|mime| Row {
            label: mime.clone(),
            detail: gio::content_type_get_description(mime).into(),
            ..Row::default()
        })
        .collect();
    Ok(ui
        .menu(
            tr("File or link type", "Тип файла или ссылки"),
            &rows,
            false,
        )?
        .map(|index| types[index].clone()))
}

pub fn choose_default(ui: &Picker, title: &str, key: &str) -> Result<()> {
    let selected_mime = if key == "mime" {
        let Some(mime) = registered_types(ui)? else {
            return Ok(());
        };
        mime
    } else {
        String::new()
    };
    let single = [selected_mime.as_str()];
    let role = match key {
        "terminal" => Role {
            category: "TerminalEmulator",
            types: &[],
        },
        "files" => Role {
            category: "FileManager",
            types: &["inode/directory"],
        },
        "browser" => Role {
            category: "WebBrowser",
            types: &[
                "x-scheme-handler/http",
                "x-scheme-handler/https",
                "text/html",
            ],
        },
        "editor" => Role {
            category: "TextEditor",
            types: &["text/plain"],
        },
        "audio-player" => Role {
            category: "AudioVideo",
            types: &["audio/mpeg", "audio/flac", "audio/ogg", "audio/wav"],
        },
        "video-player" => Role {
            category: "AudioVideo",
            types: &["video/mp4", "video/webm", "video/x-matroska"],
        },
        "pictures" => Role {
            category: "ImageViewer",
            types: &["image/png", "image/jpeg", "image/webp"],
        },
        "pdf" => Role {
            category: "Viewer",
            types: &["application/pdf"],
        },
        "mail" => Role {
            category: "Email",
            types: &["x-scheme-handler/mailto"],
        },
        "mime" => Role {
            category: "",
            types: &single,
        },
        _ => bail!("Unknown default application category"),
    };

    let terminal = role.types.is_empty();
    let settings = config::read()?;
    let current = if terminal {
        settings
            .terminal_desktop
            .clone()
            .or_else(|| Some(format!("{}.desktop", settings.terminal)))
    } else {
        gio::AppInfo::default_for_type(role.types[0], false)
            .and_then(|app| app.id())
            .map(String::from)
    };
    let candidates: BTreeSet<_> = role
        .types
        .iter()
        .flat_map(|mime| gio::AppInfo::all_for_type(mime))
        .filter_map(|app| app.id().map(String::from))
        .collect();
    let mut apps: Vec<_> = applications()
        .into_iter()
        .filter(|app| {
            if terminal {
                app.has_category(role.category)
                    && terminal_spec(&app.info).is_some()
                    && app
                        .info
                        .executable()
                        .and_then(|path| path.to_str().map(available))
                        .unwrap_or(false)
            } else {
                let category_fallback = matches!(key, "browser" | "files" | "editor" | "mail")
                    && app.has_category(role.category);
                candidates.contains(&app.id)
                    || current.as_ref() == Some(&app.id)
                    || category_fallback
            }
        })
        .collect();
    apps.sort_by_key(|app| current.as_ref() != Some(&app.id));
    if apps.is_empty() {
        return ui.info(
            title,
            tr(
                "No compatible application is installed",
                "Нет установленных совместимых приложений",
            ),
        );
    }

    let rows: Vec<_> = apps
        .iter()
        .map(|app| {
            let active = current.as_ref() == Some(&app.id);
            Row {
                label: if active {
                    format!("{}  ✓", app.name)
                } else {
                    app.name.clone()
                },
                detail: if active {
                    tr("Current default", "Текущее приложение").into()
                } else {
                    app.id.clone()
                },
                keywords: app.keywords.clone(),
                app_icon: app.icon.clone(),
                initial: active,
                ..Row::default()
            }
        })
        .collect();
    let heading = if key == "mime" {
        selected_mime.as_str()
    } else {
        title
    };
    if let Some(index) = ui.menu(heading, &rows, false)? {
        let app = &apps[index];
        if terminal {
            config::update(|settings| {
                settings.terminal_desktop = Some(app.id.clone());
                Ok(())
            })?;
        } else {
            set_default(&app.info, role.types)?;
        }
    }
    Ok(())
}

fn set_default(app: &DesktopAppInfo, types: &[&str]) -> Result<()> {
    let _lock = config::lock("defaults.lock")?;
    let path = xdg("XDG_CONFIG_HOME", ".config").join("mimeapps.list");
    let previous = match std::fs::read(&path) {
        Ok(data) => Some(data),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    for mime in types {
        if let Err(error) = app.set_as_default_for_type(mime) {
            if let Some(previous) = previous.as_deref() {
                config::write(&path, previous)?;
            } else if path.exists() {
                std::fs::remove_file(&path)?;
            }
            return Err(error).with_context(|| format!("Set default for {mime}"));
        }
    }
    Ok(())
}
