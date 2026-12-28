use crate::{available, config, output, picker::Picker, run, tr};
use anyhow::{Context, Result, bail};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::Command;

type Category = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

pub const CATALOG: &[Category] = &[
    (
        "Browsers",
        "Браузеры",
        &[
            ("Firefox", "firefox"),
            ("Chromium", "chromium"),
            ("Brave", "aur:brave-bin"),
            ("Zen", "aur:zen-browser-bin"),
        ],
    ),
    (
        "Editors",
        "Редакторы",
        &[("Helix", "helix"), ("Neovim", "neovim"), ("Kate", "kate")],
    ),
    (
        "Development",
        "Разработка",
        &[
            ("Git", "git"),
            ("Rust", "rustup"),
            ("VS Code OSS", "code"),
            ("Zed", "zed"),
            ("Neovim", "neovim"),
            ("Helix", "helix"),
            ("Python", "python"),
            ("Node.js", "nodejs"),
            ("Docker", "docker"),
        ],
    ),
    (
        "Gaming",
        "Игры",
        &[
            ("Steam", "steam"),
            ("Wine", "wine"),
            ("Lutris", "lutris"),
            ("Gamescope", "gamescope"),
            ("GameMode", "gamemode"),
            ("Heroic", "aur:heroic-games-launcher-bin"),
            ("MangoHud", "mangohud"),
        ],
    ),
    (
        "Multimedia",
        "Мультимедиа",
        &[
            ("OBS Studio", "obs-studio"),
            ("DaVinci Resolve", "aur:davinci-resolve"),
            ("Kdenlive", "kdenlive"),
            ("Audacity", "audacity"),
            ("VLC", "vlc"),
        ],
    ),
    (
        "Office",
        "Офис",
        &[
            ("LibreOffice", "libreoffice-fresh"),
            ("Obsidian", "obsidian"),
            ("OnlyOffice", "aur:onlyoffice-bin"),
        ],
    ),
    (
        "Graphics",
        "Графика",
        &[
            ("Blender", "blender"),
            ("Krita", "krita"),
            ("GIMP", "gimp"),
            ("Inkscape", "inkscape"),
        ],
    ),
    (
        "Terminal",
        "Терминалы",
        &[
            ("Foot", "foot"),
            ("Kitty", "kitty"),
            ("Alacritty", "alacritty"),
        ],
    ),
    (
        "Communication",
        "Общение",
        &[
            ("Telegram", "telegram-desktop"),
            ("Discord", "discord"),
            ("Element", "element-desktop"),
        ],
    ),
    (
        "Utilities",
        "Утилиты",
        &[
            ("File Roller", "file-roller"),
            ("Baobab", "baobab"),
            ("GParted", "gparted"),
        ],
    ),
    (
        "Fonts",
        "Шрифты",
        &[
            ("JetBrains Mono", "ttf-jetbrains-mono"),
            ("Noto Fonts", "noto-fonts"),
        ],
    ),
];

pub fn browse(ui: &Picker, source: &str, category: Option<usize>) -> Result<()> {
    let (names, labels): (Vec<String>, Vec<String>) = match source {
        "arch" if category.is_some() => CATALOG[category.unwrap()]
            .2
            .iter()
            .map(|(label, name)| (name.to_string(), format!("{label} · {name}")))
            .unzip(),
        "arch" | "remove" | "foreign" | "orphans" => {
            let args = match source {
                "arch" => "-Sl",
                "orphans" => "-Qdtq",
                "foreign" => "-Qm",
                _ => "-Q",
            };
            let text = if source == "orphans" {
                let result = Command::new("pacman")
                    .args([args])
                    .env("LC_ALL", "C")
                    .output()?;
                if !result.status.success()
                    && !(result.status.code() == Some(1) && result.stderr.is_empty())
                {
                    bail!("{}", String::from_utf8_lossy(&result.stderr));
                }
                String::from_utf8(result.stdout)?
            } else {
                output("pacman", &[args])?
            };
            text.lines()
                .filter_map(|line| {
                    let parts: Vec<_> = line.split_whitespace().collect();
                    match source {
                        "arch" if parts.len() >= 3 => Some((
                            format!("{}/{}", parts[0], parts[1]),
                            format!("{} · {} · {}", parts[1], parts[0], parts[2..].join(" ")),
                        )),
                        _ => Some((parts.first()?.to_string(), line.into())),
                    }
                })
                .unzip()
        }
        "flatpak-remove" => output(
            "flatpak",
            &[
                "list",
                "--user",
                "--app",
                "--columns=application,name,version",
            ],
        )?
        .lines()
        .filter_map(|line| Some((line.split_whitespace().next()?.into(), line.into())))
        .unzip(),
        "aur" | "flatpak" => {
            let Some(query) = ui.input(tr("Package search", "Поиск пакетов"))? else {
                return Ok(());
            };
            let text = if source == "aur" {
                output(helper()?, &["-Ssa", "--", &query])?
            } else {
                output(
                    "flatpak",
                    &[
                        "search",
                        "--columns=application,name,version,remotes",
                        "--",
                        &query,
                    ],
                )?
            };
            text.lines()
                .filter_map(|line| {
                    let id = line.split_whitespace().next()?;
                    let id = if source == "aur" {
                        id.strip_prefix("aur/")?
                    } else {
                        id
                    };
                    if !id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "+_.-".contains(c))
                    {
                        return None;
                    }
                    Some((id.into(), line.into()))
                })
                .unzip()
        }
        _ => bail!("Unknown package source"),
    };
    let catalog = source == "arch" && category.is_some();
    loop {
        let queued = read_queue()?;
        let labels: Vec<_> = names
            .iter()
            .zip(&labels)
            .map(|(id, label)| {
                let (origin, id) = if catalog {
                    package_source(id)
                } else {
                    (source, id.as_str())
                };
                if queued
                    .iter()
                    .any(|entry| entry.source == origin && entry.id == id)
                {
                    format!("✓ {label}")
                } else {
                    label.clone()
                }
            })
            .collect();
        let Some(index) = ui.choose(tr("Packages", "Пакеты"), &labels)? else {
            break;
        };
        let (origin, id) = if catalog {
            package_source(&names[index])
        } else {
            (source, names[index].as_str())
        };
        details(ui, origin, id)?;
    }
    Ok(())
}

pub fn package_source(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("arch", id))
}

pub fn details(ui: &Picker, source: &str, id: &str) -> Result<()> {
    let package = id.rsplit('/').next().context("package ID")?;
    let installed = if matches!(source, "flatpak" | "flatpak-remove") {
        output("flatpak", &["info", "--user", "--", id]).is_ok()
    } else {
        output("pacman", &["-Q", "--", package]).is_ok()
    };
    let description = match source {
        "arch" => output("pacman", &["-Si", "--", id])?,
        "aur" => output(helper()?, &["-Sia", "--", id])?,
        "flatpak" | "flatpak-remove" if installed => {
            output("flatpak", &["info", "--user", "--", id])?
        }
        "flatpak" => output(
            "flatpak",
            &[
                "search",
                "--columns=application,description,version,remotes",
                "--",
                id,
            ],
        )?,
        _ => output("pacman", &["-Qi", "--", id])?,
    };
    let remove = matches!(source, "remove" | "foreign" | "orphans" | "flatpak-remove");
    let status = if installed {
        tr("Installed", "Установлен")
    } else {
        tr("Available", "Доступен")
    };
    let operation = if source == "foreign" {
        "remove"
    } else {
        source
    };
    let mut actions = vec![
        if remove {
            tr("Remove package", "Удалить пакет")
        } else {
            tr("Install package", "Установить пакет")
        }
        .to_owned(),
    ];
    if !remove {
        actions.push(tr("Add or remove from queue", "Добавить в очередь или убрать").into());
    }
    if source == "aur" {
        actions.push("PKGBUILD".into());
    }
    let mut rows = actions.clone();
    rows.extend(description.lines().map(str::to_owned));
    loop {
        match ui.choose(&format!("{id} · {source} · {status}"), &rows)? {
            Some(0) => {
                if matches!(operation, "remove" | "orphans") {
                    let affected = removal_plan(&[id])?;
                    ui.info(
                        tr(
                            "Packages that will be removed",
                            "Пакеты, которые будут удалены",
                        ),
                        &affected.join("\n"),
                    )?;
                }
                if ui.confirm(&format!("{} {id}?", actions[0]))? {
                    return dispatch(ui, &[operation, id]);
                }
            }
            Some(1) if !remove => {
                enqueue(source, id)?;
                return Ok(());
            }
            Some(2) if source == "aur" => {
                let script = output(
                    "curl",
                    &[
                        "--fail",
                        "--silent",
                        "--show-error",
                        "--max-time",
                        "20",
                        "--get",
                        "--data-urlencode",
                        &format!("h={id}"),
                        "https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD",
                    ],
                )?;
                ui.info("PKGBUILD", &script)?;
            }
            Some(_) => {}
            None => break,
        }
    }
    Ok(())
}

fn helper() -> Result<&'static str> {
    ["paru", "yay"]
        .into_iter()
        .find(|helper| available(helper))
        .context("AUR requires paru or yay")
}

pub fn dispatch(ui: &Picker, args: &[&str]) -> Result<()> {
    if !ui.0 {
        return job(args);
    }
    let exe = std::env::current_exe()?;
    let mut command = vec![exe.to_str().context("binary path")?, "package-job"];
    command.extend_from_slice(args);
    crate::desktop::spawn_terminal(&command)
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct PendingPackage {
    source: String,
    id: String,
}

fn queue_path() -> std::path::PathBuf {
    config::state().join("package-queue.json")
}

fn read_queue() -> Result<Vec<PendingPackage>> {
    match std::fs::read(queue_path()) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

fn save_queue(queue: &[PendingPackage]) -> Result<()> {
    config::write(&queue_path(), &serde_json::to_vec_pretty(queue)?)
}

fn enqueue(source: &str, id: &str) -> Result<()> {
    let _lock = config::lock("queue.lock")?;
    let mut queue = read_queue()?;
    let item = PendingPackage {
        source: source.into(),
        id: id.into(),
    };
    if let Some(index) = queue.iter().position(|old| old == &item) {
        queue.remove(index);
    } else {
        queue.push(item);
    }
    save_queue(&queue)
}

pub fn queue_menu(ui: &Picker) -> Result<()> {
    loop {
        let queue = read_queue()?;
        if queue.is_empty() {
            return ui.info(
                tr("Install queue", "Очередь установки"),
                tr(
                    "Add packages from their details page",
                    "Добавьте пакеты со страницы описания",
                ),
            );
        }
        let mut rows = vec![tr("Install selected packages", "Установить выбранные пакеты").into()];
        rows.extend(
            queue
                .iter()
                .map(|item| format!("{} · {}  ×", item.source, item.id)),
        );
        match ui.choose(tr("Install queue", "Очередь установки"), &rows)? {
            Some(0)
                if ui.confirm(tr(
                    "Install all queued packages?",
                    "Установить все пакеты в очереди?",
                ))? =>
            {
                return dispatch(ui, &["queue"]);
            }
            Some(0) => {}
            Some(index) => enqueue(&queue[index - 1].source, &queue[index - 1].id)?,
            None => return Ok(()),
        }
    }
}

fn removal_plan(values: &[&str]) -> Result<Vec<String>> {
    let mut args = vec!["-Rns", "--print", "--print-format", "%n", "--"];
    args.extend_from_slice(values);
    let list: Vec<_> = output("pacman", &args)?
        .lines()
        .map(str::to_owned)
        .collect();
    for package in &list {
        if [
            "base",
            "filesystem",
            "glibc",
            "pacman",
            "systemd",
            "niri",
            "strivon",
            "quickshell",
            "quickshell-git",
            "fzf",
            "sudo",
            "pipewire",
            "wireplumber",
            "linux",
            "linux-cachyos",
            "linux-lts",
        ]
        .contains(&package.as_str())
        {
            bail!("Removal would affect a protected package: {package}");
        }
    }
    Ok(list)
}

fn run_queue() -> Result<()> {
    let _runner = config::lock("queue-runner.lock")?;
    for package in read_queue()? {
        execute(&[&package.source, &package.id])?;
        let _lock = config::lock("queue.lock")?;
        let mut queue = read_queue()?;
        queue.retain(|entry| entry != &package);
        save_queue(&queue)?;
    }
    Ok(())
}

pub fn job(args: &[&str]) -> Result<()> {
    let result = match args {
        ["queue"] => run_queue(),
        ["everything"] => update_everything(),
        _ => execute(args),
    };
    if std::env::args().nth(1).as_deref() == Some("package-job") {
        println!(
            "{}",
            tr("Press Enter to close", "Нажмите Enter, чтобы закрыть")
        );
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    result
}

fn update_everything() -> Result<()> {
    execute(&["upgrade"])?;
    if helper().is_ok() {
        execute(&["aur-update"])?;
    }
    if available("flatpak") {
        execute(&["flatpak-update"])?;
    }
    Ok(())
}

fn execute(args: &[&str]) -> Result<()> {
    let source = *args.first().context("operation source")?;
    let values = &args[1..];
    let (command, mut arguments) = match source {
        "arch" => ("sudo", vec!["pacman", "-S", "--needed", "--"]),
        "aur" => (helper()?, vec!["-S", "--needed", "--"]),
        "flatpak" => ("flatpak", vec!["install", "--user", "--"]),
        "flatpak-remove" => ("flatpak", vec!["uninstall", "--user", "--"]),
        "remove" | "orphans" => ("sudo", vec!["pacman", "-Rns", "--"]),
        "local" => ("sudo", vec!["pacman", "-U", "--"]),
        "flatpak-update" if values.is_empty() => ("flatpak", vec!["update", "--user"]),
        "aur-update" if values.is_empty() => (helper()?, vec!["-Sua"]),
        "upgrade" if values.is_empty() => ("sudo", vec!["pacman", "-Syu"]),
        "preset" => ("sudo", vec!["pacman", "-Syu", "--needed", "--"]),
        _ => bail!("Unknown package operation"),
    };
    if !matches!(source, "upgrade" | "aur-update" | "flatpak-update") && values.is_empty() {
        bail!("Missing package");
    }
    arguments.extend_from_slice(values);
    let _lock = config::lock("packages.lock")?;
    if matches!(source, "remove" | "orphans") {
        removal_plan(values)?;
    }
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(config::state().join("packages.log"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    writeln!(log, "{stamp} started {source} {values:?}")?;
    let result = run(command, &arguments);
    match &result {
        Ok(()) => writeln!(log, "{stamp} succeeded")?,
        Err(error) => {
            writeln!(log, "{stamp} failed {error}")?;
            eprintln!("{error}");
        }
    }
    result
}

pub fn installer() -> Result<()> {
    if std::fs::read_to_string("/proc/self/status")?
        .lines()
        .find(|line| line.starts_with("Uid:"))
        .and_then(|line| line.split_whitespace().nth(2))
        == Some("0")
    {
        bail!("Start the installer from a regular user account");
    }
    let ui = Picker(false);
    let presets = [
        "Minimal",
        "Desktop",
        "Gaming",
        "Development",
        "Production",
        "Custom",
    ]
    .map(str::to_owned);
    let Some(index) = ui.choose(tr("Installation preset", "Профиль установки"), &presets)?
    else {
        return Ok(());
    };
    let mut packages = vec!["niri", "quickshell", "fzf", "foot", "thunar"];
    packages.extend([
        "python-evdev",
        "xdg-user-dirs",
        "grim",
        "slurp",
        "wf-recorder",
    ]);
    if index != 0 {
        packages.extend([
            "xwayland-satellite",
            "xdg-desktop-portal-gnome",
            "xdg-desktop-portal-gtk",
            "mako",
            "swaylock",
            "pipewire",
            "wireplumber",
        ]);
    }
    packages.extend_from_slice(match index {
        2 => &["steam", "lutris", "gamescope", "gamemode"],
        3 => &["base-devel", "git", "helix", "rustup"],
        4 => &["obs-studio", "blender", "kdenlive", "krita"],
        _ => &[],
    });
    let custom = if index == 5 {
        ui.input(tr(
            "Additional packages, separated by spaces",
            "Дополнительные пакеты через пробел",
        ))?
        .unwrap_or_default()
    } else {
        String::new()
    };
    packages.extend(custom.split_whitespace());
    if !packages.iter().all(|name| {
        name.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_+./".contains(c))
            && !name.starts_with('-')
    }) {
        bail!("Invalid package name");
    }
    let mut preview = vec!["-Sp", "--needed", "--print-format", "%n %v %s", "--"];
    preview.extend_from_slice(&packages);
    let dependencies = output("pacman", &preview)?;
    ui.info(
        tr(
            "Requested packages and current catalogue resolution",
            "Пакеты и зависимости по текущему каталогу",
        ),
        &format!(
            "{}\n{}\n{}\n/usr/local/bin/strivon\n/usr/share/wayland-sessions/strivon.desktop",
            packages.join(" "),
            dependencies,
            config::dir().display()
        ),
    )?;
    if !ui.confirm(tr(
        "Install Strivon and run a full Arch upgrade?",
        "Установить Strivon и полностью обновить Arch?",
    ))? {
        return Ok(());
    }
    let mut operation = vec!["preset"];
    operation.extend(packages);
    job(&operation)?;
    config::init()?;
    crate::session::register()
}

pub fn local(ui: &Picker) -> Result<()> {
    let Some(path) = ui.input(tr(
        "Path to local Arch package",
        "Путь к локальному пакету Arch",
    ))?
    else {
        return Ok(());
    };
    let path = Path::new(&path).canonicalize()?;
    let path = path.to_str().context("local package path")?;
    ui.info(
        tr("Local package", "Локальный пакет"),
        &output("pacman", &["-Qip", "--", path])?,
    )?;
    if ui.confirm(tr("Install this package?", "Установить этот пакет?"))? {
        dispatch(ui, &["local", path])?;
    }
    Ok(())
}
