use crate::{
    available, config,
    picker::{Picker, Row},
    tr, user_directory, xdg,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize)]
struct Wallpaper {
    url: String,
    mode: String,
}

fn path() -> PathBuf {
    config::dir().join("wallpaper.json")
}

fn read() -> Result<Wallpaper> {
    match fs::read(path()) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let Ok(legacy) = fs::read_to_string(config::dir().join("wallpaper")) else {
                return Ok(Wallpaper::default());
            };
            let wallpaper = Wallpaper {
                url: uri(Path::new(&legacy)),
                mode: "fill".into(),
            };
            config::write(&path(), &serde_json::to_vec(&wallpaper)?)?;
            Ok(wallpaper)
        }
        Err(error) => Err(error.into()),
    }
}

fn uri(file: &Path) -> String {
    use gio::prelude::*;
    gio::File::for_path(file).uri().into()
}

pub fn start() -> Result<()> {
    let saved = read()?;
    if !path().exists() {
        config::write(&path(), &serde_json::to_vec(&saved)?)?;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none() || std::env::var_os("NIRI_SOCKET").is_none() {
        return Ok(());
    }
    let is_preview = std::env::var_os("STRIVON_PREVIEW").is_some();
    let service = if is_preview {
        "wallpaper-preview"
    } else {
        "wallpaper"
    };
    let unit = format!("strivon-{service}.service");
    if crate::output("systemctl", &["--user", "is-active", "--quiet", &unit]).is_ok() {
        return Ok(());
    }
    let runtime = if is_preview {
        xdg("XDG_CACHE_HOME", ".cache").join("strivon/background-preview.qml")
    } else {
        xdg("XDG_CACHE_HOME", ".cache").join("strivon/background.qml")
    };
    config::write(&runtime, include_bytes!("../assets/background.qml"))?;
    crate::service(
        service,
        "quickshell",
        &[
            "--no-duplicate",
            "--path",
            runtime.to_str().context("background path")?,
        ],
    )
}

pub fn menu(ui: &Picker) -> Result<()> {
    loop {
        let active = read()?;
        let pictures = user_directory("PICTURES", "Pictures");
        let home = xdg("XDG_DATA_HOME", ".local/share");
        let home_pictures =
            PathBuf::from(std::env::var_os("HOME").context("HOME")?).join("Pictures");
        let mut places: Vec<_> = [
            (
                tr("Wallpapers", "Коллекция обоев"),
                home_pictures.join("wallpapers"),
            ),
            (tr("Pictures", "Изображения"), pictures.clone()),
            (
                tr("Home Pictures", "Домашняя папка Pictures"),
                home_pictures,
            ),
            (
                tr("Downloaded images", "Загрузки"),
                user_directory("DOWNLOAD", "Downloads"),
            ),
            (
                tr("System wallpapers", "Системные обои"),
                PathBuf::from("/usr/share/backgrounds"),
            ),
            (
                tr("User wallpapers", "Пользовательские обои"),
                home.join("wallpapers"),
            ),
        ]
        .into_iter()
        .filter(|(_, path)| path.is_dir())
        .collect();
        let mut seen = std::collections::BTreeSet::new();
        places.retain(|(_, path)| seen.insert(path.clone()));
        let mut rows: Vec<_> = places
            .iter()
            .map(|(label, _)| Row {
                label: (*label).into(),
                branch: true,
                icon: "󰉋".into(),
                ..Row::default()
            })
            .collect();
        let file_picker = ui.0 && available("zenity");
        if file_picker {
            rows.insert(
                0,
                Row {
                    label: tr("Choose an image…", "Выбрать изображение…").into(),
                    icon: "󰋩".into(),
                    image_preview: active.url.clone(),
                    ..Row::default()
                },
            );
        }
        let count = rows.len();
        rows.push(Row {
            label: format!(
                "{} · {}",
                tr("Image fit", "Размещение"),
                match active.mode.as_str() {
                    "fit" => tr("Fit", "Вписать"),
                    "stretch" => tr("Stretch", "Растянуть"),
                    _ => tr("Fill", "Заполнить"),
                }
            ),
            branch: true,
            ..Row::default()
        });
        if !active.url.is_empty() {
            rows.push(Row {
                label: tr("Remove wallpaper", "Убрать обои").into(),
                ..Row::default()
            });
        }
        match ui.menu(tr("Wallpaper", "Обои"), &rows, false)? {
            None => return Ok(()),
            Some(0) if file_picker => {
                let selection = std::process::Command::new("zenity")
                    .args([
                        "--file-selection",
                        "--title",
                        tr("Choose wallpaper", "Выбрать обои"),
                        "--file-filter",
                        "Images | *.png *.jpg *.jpeg *.webp *.bmp *.avif *.PNG *.JPG *.JPEG *.WEBP",
                        "--filename",
                        &format!("{}/", pictures.display()),
                    ])
                    .output()?;
                if selection.status.success() {
                    let text =
                        std::str::from_utf8(&selection.stdout)?.trim_end_matches(['\r', '\n']);
                    apply_image(ui, Path::new(text), &active.mode)?;
                } else if selection.status.code() != Some(1) {
                    bail!("The picture chooser could not start");
                }
            }
            Some(index) if index < count => {
                let position = index - usize::from(file_picker);
                if let Some(selected) = browse(ui, &places[position].1)? {
                    apply_image(ui, &selected, &active.mode)?;
                }
            }
            Some(index) if index == count => {
                let labels = [
                    tr("Fill", "Заполнить"),
                    tr("Fit", "Вписать"),
                    tr("Stretch", "Растянуть"),
                ]
                .map(str::to_owned);
                if let Some(index) = ui.choose(tr("Image fit", "Размещение"), &labels)? {
                    save(Wallpaper {
                        mode: ["fill", "fit", "stretch"][index].into(),
                        ..active
                    })?;
                }
            }
            Some(_) => {
                if ui.confirm(tr("Remove wallpaper?", "Убрать обои?"))? {
                    save(Wallpaper {
                        url: String::new(),
                        ..active
                    })?;
                }
            }
        }
    }
}

fn browse(ui: &Picker, start: &Path) -> Result<Option<PathBuf>> {
    let mut folder = start.to_path_buf();
    loop {
        let mut files: Vec<_> = fs::read_dir(&folder)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|file| {
                file.file_name()
                    .is_some_and(|name| !name.to_string_lossy().starts_with('.'))
            })
            .filter(|file| file.is_dir() || valid_image(file))
            .collect();
        files.sort_by_key(|file| {
            (
                !file.is_dir(),
                file.file_name()
                    .map(|name| name.to_string_lossy().to_lowercase()),
            )
        });
        let mut rows = vec![Row {
            label: tr("Parent folder", "На папку выше").into(),
            icon: "󰁝".into(),
            branch: true,
            ..Row::default()
        }];
        rows.extend(files.iter().map(|file| {
            Row {
                label: file
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                icon: if file.is_dir() { "󰉋" } else { "󰋩" }.into(),
                branch: file.is_dir(),
                image_preview: if file.is_dir() {
                    String::new()
                } else {
                    uri(file)
                },
                ..Row::default()
            }
        }));
        match ui.menu(&folder.to_string_lossy(), &rows, false)? {
            None => return Ok(None),
            Some(0) => {
                if let Some(parent) = folder.parent() {
                    folder = parent.to_path_buf();
                }
            }
            Some(index) if files[index - 1].is_dir() => folder = files[index - 1].clone(),
            Some(index) => return Ok(Some(files[index - 1].clone())),
        }
    }
}

fn valid_image(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["png", "jpeg", "jpg", "webp", "bmp", "avif"]
                    .contains(&ext.to_ascii_lowercase().as_str())
            })
}

fn apply_image(ui: &Picker, file: &Path, mode: &str) -> Result<()> {
    let file = file.canonicalize()?;
    if !valid_image(&file) {
        bail!("Choose a PNG, JPEG, WebP, BMP or AVIF image");
    }
    let image = uri(&file);
    if ui.menu(
        tr("Wallpaper preview", "Предпросмотр обоев"),
        &[
            Row {
                label: tr("Apply wallpaper", "Установить обои").into(),
                icon: "✓".into(),
                image_preview: image.clone(),
                ..Row::default()
            },
            Row {
                label: tr("Cancel", "Отмена").into(),
                ..Row::default()
            },
        ],
        false,
    )? == Some(0)
    {
        save(Wallpaper {
            url: image,
            mode: mode.to_owned(),
        })?;
    }
    Ok(())
}

fn save(wallpaper: Wallpaper) -> Result<()> {
    config::write(&path(), &serde_json::to_vec(&wallpaper)?)?;
    start()
}
