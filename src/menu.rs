use crate::{
    available, config, desktop, detached, display, output, packages, picker::Picker, run, tr,
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Clone)]
enum Action {
    Page(&'static str),
    Display(Option<String>),
    Package(&'static str, Option<usize>),
    Details(&'static str, String),
    LocalPackage,
    Exec(Vec<String>),
    Desktop(String, String, String),
    Report(&'static str, &'static [&'static str]),
    Change(&'static str),
    Terminal(&'static [&'static str]),
    Confirm(&'static str, &'static [&'static str]),
    Text(&'static str),
    Favorite,
    Capture,
    CaptureMode(&'static str),
}

#[derive(Clone)]
struct Entry {
    id: String,
    label: String,
    keywords: String,
    action: Action,
}

fn row(page: &str, en: &'static str, ru: &'static str, action: Action) -> Entry {
    Entry {
        id: format!("{page}/{en}"),
        label: tr(en, ru).into(),
        keywords: format!("{en} {ru}"),
        action,
    }
}

const ROOT: &[(&str, &str)] = &[
    ("Applications", "Приложения"),
    ("Capture", "Захват"),
    ("Install", "Установка"),
    ("Remove", "Удаление"),
    ("Setup", "Настройки"),
    ("Appearance", "Стиль"),
    ("Toggle", "Переключатели"),
    ("Update", "Обновление"),
    ("System", "Система"),
    ("Learn", "Справка"),
];

fn icon(category: &str) -> &'static str {
    match category {
        "Capture" => "󰄀",
        "Quick settings" => "",
        "Applications" | "app" => "󰀻",
        "Learn" => "󰧑",
        "Windows" => "󰖲",
        "Appearance" => "󰏘",
        "Setup" | "Keyboard" | "Pointer" | "display" => "",
        "Install" | "package" => "󰉉",
        "Remove" => "󰭌",
        "Update" => "",
        "System" | "System menu" => "",
        "Audio" => "󰕾",
        "Network" => "󰖩",
        "Bluetooth" => "󰂯",
        "Power" => "󰁹",
        _ => "›",
    }
}

fn catalog() -> BTreeMap<&'static str, Vec<Entry>> {
    use Action::*;
    let mut pages = BTreeMap::new();
    pages.insert(
        "",
        ROOT.iter()
            .map(|(en, ru)| row("", en, ru, Page(en)))
            .collect::<Vec<_>>(),
    );
    pages.insert(
        "Applications",
        vec![
            row(
                "Applications",
                "All apps",
                "Все приложения",
                Page("All apps"),
            ),
            row("Applications", "Favorites", "Избранное", Page("Favorites")),
            row(
                "Applications",
                "Recently used",
                "Недавние действия",
                Page("Recently used"),
            ),
            row(
                "Applications",
                "Add or remove favorite",
                "Управление избранным",
                Favorite,
            ),
        ],
    );
    pages.insert(
        "Capture",
        [
            ("Screenshot region", "Снимок области", "region"),
            ("Screenshot window", "Снимок окна", "window"),
            ("Screenshot screen", "Снимок монитора", "screen"),
            ("Record region", "Запись области", "record-region"),
            ("Record screen", "Запись монитора", "record-screen"),
            ("Stop recording", "Остановить запись", "stop"),
            ("Color picker", "Пипетка", "color"),
            ("Open screenshots", "Папка снимков", "files"),
            ("Open recordings", "Папка записей", "videos"),
        ]
        .into_iter()
        .map(|(en, ru, mode)| row("Capture", en, ru, CaptureMode(mode)))
        .collect(),
    );
    pages.insert(
        "Toggle",
        vec![
            row(
                "Toggle",
                "Scrolling / Floating",
                "Плавающий режим",
                Confirm("niri", &["msg", "action", "toggle-window-floating"]),
            ),
            row("Toggle", "Status bar", "Панель", Change("panel")),
            row("Toggle", "Window gaps", "Отступы окон", Change("gaps")),
            row(
                "Toggle",
                "Transparency",
                "Прозрачность",
                Change("panel-opacity"),
            ),
            row("Toggle", "Animations", "Анимации", Change("animations")),
            row(
                "Toggle",
                "Focus follows mouse",
                "Фокус следует за мышью",
                Change("pointer-focus"),
            ),
            row("Toggle", "Wi-Fi", "Wi-Fi", Change("wifi")),
            row("Toggle", "Bluetooth", "Bluetooth", Change("bluetooth")),
            row("Toggle", "Do not disturb", "Не беспокоить", Change("dnd")),
        ],
    );
    if let Some(applications) = pages.get_mut("Applications") {
        applications.extend([
            row(
                "Applications",
                "Find files",
                "Поиск файлов",
                Change("find-files"),
            ),
            row(
                "Applications",
                "Find window",
                "Поиск окон",
                Change("find-window"),
            ),
            row(
                "Applications",
                "Workspaces",
                "Рабочие столы",
                Change("find-workspace"),
            ),
            row(
                "Applications",
                "Clipboard history",
                "История буфера",
                Change("clipboard"),
            ),
        ]);
    }
    let mut installs = vec![
        row(
            "Install",
            "Search packages",
            "Поиск пакетов",
            Package("arch", None),
        ),
        row(
            "Install",
            "Install queue",
            "Очередь установки",
            Change("package-queue"),
        ),
        row(
            "Install",
            "Web app",
            "Веб-приложение",
            Change("web-install"),
        ),
        row("Install", "AUR", "AUR", Package("aur", None)),
        row("Install", "Flatpak", "Flatpak", Package("flatpak", None)),
        row(
            "Install",
            "Local Arch package",
            "Локальный пакет Arch",
            LocalPackage,
        ),
    ];
    for (index, (en, ru, _)) in packages::CATALOG.iter().enumerate() {
        installs.push(row("Install", en, ru, Package("arch", Some(index))));
    }
    pages.insert("Install", installs);
    pages.insert(
        "Remove",
        vec![
            row(
                "Remove",
                "Installed packages",
                "Установленные пакеты",
                Package("remove", None),
            ),
            row(
                "Remove",
                "Foreign / AUR packages",
                "Сторонние пакеты / AUR",
                Package("foreign", None),
            ),
            row(
                "Remove",
                "Flatpak applications",
                "Приложения Flatpak",
                Package("flatpak-remove", None),
            ),
            row("Remove", "Web apps", "Веб-приложения", Change("web-remove")),
            row(
                "Remove",
                "Unused dependencies",
                "Неиспользуемые зависимости",
                Package("orphans", None),
            ),
        ],
    );
    pages.insert(
        "Setup",
        vec![
            row("Setup", "Displays", "Мониторы", Display(None)),
            row("Setup", "Keyboard", "Клавиатура", Page("Keyboard")),
            row("Setup", "Mouse", "Мышь", Page("Pointer")),
            row("Setup", "Touchpad", "Тачпад", Page("Touchpad")),
            row("Setup", "Audio", "Звук", Page("Audio")),
            row("Setup", "Wi-Fi", "Wi-Fi", Terminal(&["nmtui", "connect"])),
            row("Setup", "Language and time", "Язык и время", Page("Region")),
            row("Setup", "Network", "Сеть", Page("Network")),
            row("Setup", "Bluetooth", "Bluetooth", Page("Bluetooth")),
            row("Setup", "Printers", "Принтеры", Report("lpstat", &["-t"])),
            row(
                "Setup",
                "Default applications",
                "Приложения по умолчанию",
                Page("Defaults"),
            ),
            row("Setup", "Keybindings", "Горячие клавиши", Change("hotkeys")),
            row(
                "Setup",
                "Window management",
                "Управление окнами",
                Page("Windows"),
            ),
            row("Setup", "Power profiles", "Профили питания", Page("Power")),
            row(
                "Setup",
                "Keyboard backlight",
                "Подсветка клавиатуры",
                Change("keylight"),
            ),
            row(
                "Setup",
                "Display brightness",
                "Яркость экрана",
                Change("brightness"),
            ),
            row(
                "Setup",
                "Compositor for next login",
                "Композитор для следующего входа",
                Change("compositor"),
            ),
            row(
                "Setup",
                "Satellite for next login",
                "Satellite для следующего входа",
                Change("satellite"),
            ),
        ],
    );
    pages.insert(
        "Region",
        vec![
            row(
                "Region",
                "Language",
                "Язык системы",
                Report("localectl", &["status"]),
            ),
            row(
                "Region",
                "Date and time",
                "Дата и время",
                Report("timedatectl", &["status"]),
            ),
            row("Region", "Timezone", "Часовой пояс", Change("timezone")),
        ],
    );
    pages.insert(
        "Keyboard",
        [
            ("Russian / English", "Русский / английский", "layout-us-ru"),
            ("Layouts (XKB)", "Раскладки XKB", "layouts"),
            ("Model (XKB)", "Модель XKB", "model"),
            (
                "Options (Compose, switching, Caps Lock)",
                "Опции (Compose, переключение, Caps Lock)",
                "xkb",
            ),
            ("Repeat delay", "Задержка повтора", "delay"),
            ("Repeat rate", "Скорость повтора", "rate"),
        ]
        .into_iter()
        .map(|(en, ru, key)| row("Keyboard", en, ru, Change(key)))
        .collect(),
    );
    pages.insert(
        "Pointer",
        vec![
            row(
                "Pointer",
                "Mouse acceleration",
                "Ускорение мыши",
                Change("accel"),
            ),
            row(
                "Pointer",
                "Focus follows mouse",
                "Фокус следует за мышью",
                Change("pointer-focus"),
            ),
        ],
    );
    pages.insert(
        "Touchpad",
        vec![
            row(
                "Touchpad",
                "Natural scrolling",
                "Естественная прокрутка",
                Change("natural"),
            ),
            row(
                "Touchpad",
                "Tap to click",
                "Касание для нажатия",
                Change("tap"),
            ),
        ],
    );
    pages.insert(
        "Audio",
        [
            ("Devices and streams", "Устройства и потоки", "audio"),
            ("Output volume", "Громкость выхода", "volume"),
            ("Microphone volume", "Громкость микрофона", "mic"),
            ("Output device", "Устройство вывода", "audio-output"),
            ("Input device", "Устройство ввода", "audio-input"),
            ("Stream volume", "Громкость приложения", "stream"),
        ]
        .into_iter()
        .map(|(en, ru, key)| row("Audio", en, ru, Change(key)))
        .collect(),
    );
    pages.insert(
        "Network",
        vec![
            row(
                "Network",
                "Device status",
                "Состояние устройств",
                Report("nmcli", &["device", "status"]),
            ),
            row(
                "Network",
                "Manage Wi-Fi, Ethernet and VPN",
                "Управление Wi-Fi, Ethernet и VPN",
                Terminal(&["nmtui"]),
            ),
            row(
                "Network",
                "Saved profiles",
                "Сохранённые профили",
                Report("nmcli", &["connection", "show"]),
            ),
        ],
    );
    pages.insert(
        "Bluetooth",
        vec![
            row(
                "Bluetooth",
                "Paired devices",
                "Сопряжённые устройства",
                Report("bluetoothctl", &["devices", "Paired"]),
            ),
            row(
                "Bluetooth",
                "Manage devices",
                "Управление устройствами",
                Terminal(&["bluetoothctl"]),
            ),
        ],
    );
    pages.insert(
        "Defaults",
        [
            ("Terminal", "Терминал", "terminal"),
            ("File manager", "Файловый менеджер", "files"),
            ("Browser", "Браузер", "browser"),
            ("Text editor", "Текстовый редактор", "editor"),
            ("Music player", "Аудиоплеер", "audio-player"),
            ("Video player", "Видеоплеер", "video-player"),
            ("Image viewer", "Просмотр изображений", "pictures"),
            ("PDF viewer", "Открытие PDF", "pdf"),
            ("Email", "Почта", "mail"),
            ("File and link types", "Типы файлов и ссылок", "mime"),
        ]
        .into_iter()
        .map(|(en, ru, key)| row("Defaults", en, ru, Change(key)))
        .collect(),
    );
    pages.insert(
        "Power",
        [
            ("Balanced", "Сбалансированный", "balanced"),
            (
                "Gaming / Performance",
                "Игровой / Производительность",
                "performance",
            ),
            ("Power Saving", "Энергосбережение", "power-saver"),
        ]
        .into_iter()
        .map(|(en, ru, key)| row("Power", en, ru, Change(key)))
        .collect(),
    );
    pages.insert(
        "Appearance",
        vec![
            row("Appearance", "Themes", "Темы", Change("theme")),
            row("Appearance", "Wallpaper", "Обои", Change("wallpaper")),
            row(
                "Appearance",
                "Minimal window decorations",
                "Компактные рамки окон",
                Change("minimal-decorations"),
            ),
            row(
                "Appearance",
                "Transparency",
                "Прозрачность",
                Change("panel-opacity"),
            ),
            row("Appearance", "Animations", "Анимации", Change("animations")),
            row(
                "Appearance",
                "Restore previous settings",
                "Восстановить предыдущие настройки",
                Change("restore"),
            ),
            row("Appearance", "Status bar", "Панель", Change("panel")),
        ],
    );
    pages.insert(
        "Windows",
        vec![
            row(
                "Windows",
                "Scrolling width presets",
                "Ширина колонок",
                Page("Scrolling"),
            ),
            row(
                "Windows",
                "Toggle floating",
                "Переключить плавающий режим",
                Confirm("niri", &["msg", "action", "toggle-window-floating"]),
            ),
            row(
                "Windows",
                "Center window",
                "Центрировать окно",
                Confirm("niri", &["msg", "action", "center-window"]),
            ),
            row(
                "Windows",
                "Workspace overview",
                "Обзор рабочих пространств",
                Confirm("niri", &["msg", "action", "toggle-overview"]),
            ),
            row(
                "Windows",
                "Hotkey editor",
                "Редактор горячих клавиш",
                Change("hotkeys"),
            ),
            row(
                "Windows",
                "Hotkey presets",
                "Пресеты горячих клавиш",
                Change("hotkey-presets"),
            ),
        ],
    );
    pages.insert(
        "Scrolling",
        [
            ("25%", &["msg", "action", "set-column-width", "25%"][..]),
            ("33%", &["msg", "action", "set-column-width", "33%"][..]),
            ("50%", &["msg", "action", "set-column-width", "50%"][..]),
            ("66%", &["msg", "action", "set-column-width", "66%"][..]),
            ("75%", &["msg", "action", "set-column-width", "75%"][..]),
            ("100%", &["msg", "action", "set-column-width", "100%"][..]),
        ]
        .into_iter()
        .map(|(width, args)| row("Scrolling", width, width, Confirm("niri", args)))
        .collect(),
    );
    pages.insert(
        "Update",
        vec![
            row(
                "Update",
                "Full system upgrade and catalogue refresh",
                "Полное обновление системы и каталога",
                Change("upgrade"),
            ),
            row(
                "Update",
                "Package operation history",
                "История операций с пакетами",
                Change("package-history"),
            ),
        ],
    );
    pages.insert(
        "System",
        vec![
            row("System", "Screen capture", "Захват экрана", Capture),
            row(
                "System",
                "Diagnostics",
                "Диагностика",
                Report("systemctl", &["--user", "--failed"]),
            ),
            row(
                "System",
                "Performance",
                "Производительность",
                Terminal(&["top"]),
            ),
            row("System", "Storage", "Хранилище", Report("lsblk", &["-f"])),
            row(
                "System",
                "User services",
                "Пользовательские службы",
                Report(
                    "systemctl",
                    &["--user", "list-units", "--type=service", "--no-pager"],
                ),
            ),
            row(
                "System",
                "Niri logs",
                "Журналы Niri",
                Report(
                    "journalctl",
                    &["--user", "-b", "_COMM=niri", "-n", "120", "--no-pager"],
                ),
            ),
            row(
                "System",
                "Validate configuration",
                "Проверить конфигурацию",
                Change("validate"),
            ),
            row(
                "System",
                "Reload configuration",
                "Перезагрузить конфигурацию",
                Change("reload"),
            ),
            row(
                "System",
                "Restore configuration backup",
                "Восстановить резервную копию",
                Change("restore"),
            ),
            row(
                "System",
                "Start session from TTY",
                "Запустить сессию из TTY",
                Change("session"),
            ),
            row(
                "System",
                "Run a command",
                "Запустить команду",
                Change("command"),
            ),
            row(
                "System",
                "Lock screen",
                "Заблокировать экран",
                Exec(vec!["swaylock".into()]),
            ),
            row(
                "System",
                "Logout",
                "Выйти из сессии",
                Confirm("niri", &["msg", "action", "quit", "--skip-confirmation"]),
            ),
            row(
                "System",
                "Suspend",
                "Спящий режим",
                Confirm("systemctl", &["suspend"]),
            ),
            row(
                "System",
                "Reboot",
                "Перезагрузить компьютер",
                Confirm("systemctl", &["reboot"]),
            ),
            row(
                "System",
                "Shutdown",
                "Выключить компьютер",
                Confirm("systemctl", &["poweroff"]),
            ),
        ],
    );
    pages.insert("Learn", vec![
        row("Learn","Getting started","Начало работы",Text(tr("Super+Space opens the launcher. Ctrl+J/K selects rows, Enter activates, Escape returns. Use the same menu from a VT with strivon tui.","Super+Space открывает лаунчер. Ctrl+J/K выбирают строки, Enter открывает, Esc возвращает. Из TTY запустите strivon tui."))),
        row("Learn","Hotkeys","Горячие клавиши",Change("bindings")),
        row("Learn","Scrolling guide","Управление колонками",Text(tr("Super+H/L focuses columns, Super+J and Super+Shift+K focus windows. Super+R cycles widths, Super+V toggles floating.","Super+H/L переключают колонки, Super+J и Super+Shift+K переключают окна. Super+R меняет ширину, Super+V переключает floating."))),
    ]);
    pages.get_mut("Setup").unwrap().extend([
        row(
            "Setup",
            "Window rules",
            "Правила окон",
            Change("window-rules"),
        ),
        row("Setup", "Autostart", "Автозапуск", Change("autostart")),
        row("Setup", "Session", "Сессия", Page("System")),
    ]);
    pages.get_mut("Keyboard").unwrap().extend([
        row(
            "Keyboard",
            "Add or remove layouts",
            "Добавить или убрать раскладки",
            Change("keyboard-layouts"),
        ),
        row(
            "Keyboard",
            "Switch layouts",
            "Переключение раскладок",
            Change("switch-layout"),
        ),
    ]);
    pages.get_mut("Applications").unwrap().push(row(
        "Applications",
        "Hide applications",
        "Скрыть приложения",
        Change("hidden-apps"),
    ));
    pages.get_mut("Appearance").unwrap().extend([
        row("Appearance", "Font", "Шрифт", Change("font")),
        row("Appearance", "Cursor", "Курсор", Change("cursor")),
        row(
            "Appearance",
            "Window borders",
            "Рамки окон",
            Change("border-width"),
        ),
    ]);
    pages.get_mut("Update").unwrap().insert(
        0,
        row("Update", "Everything", "Обновить всё", Change("everything")),
    );
    if available("qalc") {
        pages.get_mut("Applications").unwrap().push(row(
            "Applications",
            "Calculator",
            "Калькулятор",
            Change("calculator"),
        ));
    }
    pages.get_mut("Appearance").unwrap().push(row(
        "Appearance",
        "Window gaps",
        "Отступы окон",
        Change("gaps"),
    ));
    pages.get_mut("Update").unwrap().extend([
        row("Update", "AUR packages", "Пакеты AUR", Change("aur-update")),
        row("Update", "Flatpak", "Flatpak", Change("flatpak-update")),
        row(
            "Update",
            "Check pending updates",
            "Проверить обновления",
            Change("check-updates"),
        ),
        row(
            "Update",
            "Restore configuration",
            "Восстановить настройки",
            Change("restore"),
        ),
    ]);
    pages.get_mut("System").unwrap().extend([
        row(
            "System",
            "System information",
            "О системе",
            Report("hostnamectl", &["status"]),
        ),
        row("System", "Processes", "Процессы", Terminal(&["top"])),
        row(
            "System",
            "Restart shell",
            "Перезапустить оболочку",
            Change("restart-shell"),
        ),
    ]);
    pages
}

#[derive(Deserialize)]
struct CustomFile {
    commands: Vec<Custom>,
}

#[derive(Deserialize)]
struct Custom {
    id: String,
    name: String,
    name_ru: Option<String>,
    #[serde(default)]
    keywords: String,
    argv: Vec<String>,
}

fn manage_hidden(ui: &Picker) -> Result<()> {
    let hidden = saved("hidden-apps");
    let apps = desktop::applications();
    let rows = apps
        .iter()
        .map(|app| {
            format!(
                "{}{}",
                app.name,
                if hidden.contains(&app.id) {
                    " · hidden / скрыто"
                } else {
                    ""
                }
            )
        })
        .collect::<Vec<_>>();
    if let Some(index) = ui.choose(
        tr(
            "Hide or show applications",
            "Скрыть или показать приложения",
        ),
        &rows,
    )? {
        save("hidden-apps", &apps[index].id, true)?;
    }
    Ok(())
}

fn applications() -> Vec<Entry> {
    let hidden = saved("hidden-apps");
    let apps = desktop::applications();
    let descriptions = desktop::application_descriptions(&apps);
    apps.into_iter()
        .zip(descriptions)
        .filter(|(app, _)| !hidden.contains(&app.id))
        .map(|(app, description)| Entry {
            id: format!("app/{}", app.id),
            label: app.name,
            keywords: format!("{} {}", app.id, app.keywords),
            action: Action::Desktop(app.id, app.icon, description),
        })
        .collect()
}

fn saved(name: &str) -> Vec<String> {
    fs::read_to_string(config::state().join(name))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn save(name: &str, id: &str, toggle: bool) -> Result<()> {
    let _lock = config::lock("history.lock")?;
    let mut ids = saved(name);
    let count = ids.len();
    ids.retain(|entry| entry != id);
    if !toggle || count == ids.len() {
        ids.insert(0, id.into());
    }
    ids.truncate(100);
    config::write(&config::state().join(name), ids.join("\n").as_bytes())
}

fn display_label(entry: &Entry) -> String {
    if matches!(entry.action, Action::Page(_)) {
        format!("{}  ›", entry.label)
    } else {
        entry.label.clone()
    }
}

fn render_entry(entry: &Entry) -> crate::picker::Row {
    let (category, _) = entry.id.split_once('/').unwrap_or(("", ""));

    let route = if category.is_empty() {
        entry.id.trim_start_matches('/')
    } else {
        category
    };
    let detail = ROOT.iter().find(|(en, _)| *en == category).map_or_else(
        || match category {
            "app" => tr("Applications", "Приложения"),
            "package" => tr("Package catalogue", "Каталог пакетов"),
            "custom" => tr("Custom commands", "Свои команды"),
            _ => category,
        },
        |(en, ru)| tr(en, ru),
    );
    crate::picker::Row {
        label: entry.label.clone(),
        keywords: entry.keywords.clone(),
        detail: detail.into(),
        description: match &entry.action {
            Action::Desktop(_, _, description) => description.clone(),
            _ => String::new(),
        },
        icon: icon(route).into(),
        branch: matches!(entry.action, Action::Page(_)),
        target: if let Action::Page(name) = entry.action {
            Some(name.into())
        } else {
            None
        },
        search_only: false,
        initial: false,
        app_icon: match &entry.action {
            Action::Desktop(_, icon, _) => icon.clone(),
            _ => String::new(),
        },
        image_preview: String::new(),
        palette: None,
    }
}

fn page_title(page: &str) -> &str {
    if page.is_empty() {
        "STRIVON"
    } else if page == "Defaults" {
        tr("Default applications", "Приложения по умолчанию")
    } else if let Some((en, ru)) = [
        ("Audio", "Звук"),
        ("Keyboard", "Клавиатура"),
        ("Pointer", "Мышь"),
        ("Touchpad", "Тачпад"),
        ("Network", "Сеть"),
        ("Windows", "Окна"),
        ("Power", "Питание"),
    ]
    .into_iter()
    .find(|(en, _)| *en == page)
    {
        tr(en, ru)
    } else if page == "All apps" {
        tr("Applications", "Приложения")
    } else {
        ROOT.iter()
            .find(|(en, _)| *en == page)
            .map_or(page, |(en, ru)| tr(en, ru))
    }
}

pub fn launch(graphical: bool, initial: &str) -> Result<()> {
    let ui = Picker(graphical);
    match initial {
        "Displays" => return display::edit(&ui, None),
        "Hotkeys" => return change(&ui, tr("Hotkeys", "Горячие клавиши"), "bindings"),
        "Wallpaper" => return crate::wallpaper::menu(&ui),
        "Clipboard" => {
            let database = config::state().join("clipboard.db");
            let database = database.to_str().context("Clipboard database")?;
            let history = if std::path::Path::new(database).exists() {
                output("cliphist", &["-db-path", database, "list"])?
            } else {
                String::new()
            };
            let rows: Vec<_> = history.lines().map(str::to_owned).collect();
            if let Some(index) = ui.choose(tr("Clipboard history", "Буфер обмена"), &rows)?
            {
                let id = rows[index].split('\t').next().context("Clipboard entry")?;
                let data = std::process::Command::new("cliphist")
                    .args(["-db-path", database, "decode", id])
                    .output()?;
                if !data.status.success() {
                    bail!("The clipboard entry could not be decoded");
                }
                let (mime, _) =
                    gio::content_type_guess(None::<&std::path::Path>, Some(data.stdout.as_slice()));
                let is_image = mime.starts_with("image/");
                if is_image && ui.0 {
                    use gio::prelude::*;
                    use std::io::Write;
                    let mut preview = tempfile::NamedTempFile::new()?;
                    preview.write_all(&data.stdout)?;
                    let image = gio::File::for_path(preview.path()).uri().to_string();
                    if ui.menu(
                        tr("Clipboard image", "Изображение из буфера"),
                        &[
                            crate::picker::Row {
                                label: tr("Copy image", "Скопировать изображение").into(),
                                image_preview: image,
                                ..Default::default()
                            },
                            crate::picker::Row {
                                label: tr("Cancel", "Отмена").into(),
                                ..Default::default()
                            },
                        ],
                        false,
                    )? != Some(0)
                    {
                        return Ok(());
                    }
                }
                use std::io::Write;
                let mut copy = std::process::Command::new("wl-copy")
                    .arg("--type")
                    .arg(if is_image {
                        mime.as_str()
                    } else if data.stdout.starts_with(b"file://") {
                        "text/uri-list"
                    } else {
                        "text/plain;charset=utf-8"
                    })
                    .stdin(std::process::Stdio::piped())
                    .spawn()?;
                copy.stdin
                    .take()
                    .context("Clipboard input")?
                    .write_all(&data.stdout)?;
                if !copy.wait()?.success() {
                    bail!("Could not set the clipboard selection");
                }
            }
            return Ok(());
        }
        _ => {}
    }
    let mut page = initial.to_owned();
    let mut stack = Vec::new();
    let mut apps = applications();
    let mut custom = Vec::new();
    match fs::read_to_string(config::dir().join("commands.toml")) {
        Ok(raw) => {
            let file: CustomFile = toml::from_str(&raw).context("commands.toml")?;
            for command in file.commands {
                if command.argv.is_empty()
                    || command.id.is_empty()
                    || command.id.chars().any(char::is_control)
                {
                    continue;
                }
                custom.push(Entry {
                    id: format!("custom/{}", command.id),
                    label: if crate::ru() {
                        command.name_ru.unwrap_or(command.name)
                    } else {
                        command.name
                    },
                    keywords: command.keywords,
                    action: Action::Exec(command.argv),
                });
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let mut pages = catalog();
    if let Some(setup) = pages.get_mut("Setup") {
        for (connector, keywords) in display::searchable() {
            setup.push(Entry {
                id: format!("display/{connector}"),
                label: format!("{} · {connector}", tr("Display", "Монитор")),
                keywords,
                action: Action::Display(Some(connector)),
            });
        }
    }
    loop {
        let mut all: Vec<_> = pages
            .values()
            .flatten()
            .chain(&apps)
            .chain(&custom)
            .cloned()
            .collect();
        for (_, _, entries) in packages::CATALOG {
            for (name, id) in *entries {
                all.push(Entry {
                    id: format!("package/{id}"),
                    label: format!("{name} · {}", tr("Package", "Пакет")),
                    keywords: id.to_string(),
                    action: {
                        let (source, name) = packages::package_source(id);
                        Action::Details(source, name.to_owned())
                    },
                });
            }
        }
        let mut routes = pages.clone();
        routes.insert("All apps", apps.clone());
        for (page, history) in [("Favorites", "favorites"), ("Recently used", "recent")] {
            routes.insert(
                page,
                saved(history)
                    .iter()
                    .filter_map(|id| all.iter().find(|entry| &entry.id == id))
                    .cloned()
                    .collect(),
            );
        }
        let (rows, selection) = if ui.0 {
            let mut rows = Vec::new();
            let mut ids = BTreeMap::new();
            let mut groups = BTreeMap::new();
            let mut titles = BTreeMap::new();
            let mut add = |entry: Entry| {
                *ids.entry(entry.id.clone()).or_insert_with(|| {
                    let index = rows.len();
                    rows.push(entry);
                    index
                })
            };
            for (route, entries) in routes {
                groups.insert(route, entries.into_iter().map(&mut add).collect::<Vec<_>>());
                titles.insert(route, page_title(route));
            }
            all.iter()
                .filter(|entry| entry.id.starts_with("custom/") || entry.id.starts_with("package/"))
                .cloned()
                .for_each(|entry| {
                    add(entry);
                });
            let rendered: Vec<_> = rows.iter().map(render_entry).collect();
            let result = ui.graph(
                &rendered,
                serde_json::json!({"page":page,"parents":stack,
                "groups":groups,"titles":titles}),
            )?;
            if let Some((index, current, parents)) = result {
                page = current;
                stack = parents;
                (rows, Some(index))
            } else {
                return Ok(());
            }
        } else {
            let mut rows = routes.get(page.as_str()).cloned().unwrap_or_default();
            if page.is_empty() {
                rows.extend(
                    all.iter()
                        .filter(|entry| !entry.id.starts_with('/'))
                        .cloned(),
                );
            }
            let rendered: Vec<_> = rows
                .iter()
                .map(|entry| {
                    let mut row = render_entry(entry);
                    row.search_only = page.is_empty() && !entry.id.starts_with('/');
                    row
                })
                .collect();
            let selection = ui.menu(page_title(&page), &rendered, page.is_empty())?;
            (rows, selection)
        };
        let Some(index) = selection else {
            let Some(parent) = stack.pop() else {
                return Ok(());
            };
            page = parent;
            continue;
        };
        let entry = &rows[index];
        if let Action::Page(next) = &entry.action {
            stack.push(page);
            page = next.to_string();
            continue;
        }
        let result = if matches!(entry.action, Action::Favorite) {
            let favorites = saved("favorites");
            let labels: Vec<_> = all
                .iter()
                .map(|item| {
                    let star = if favorites.contains(&item.id) {
                        "★"
                    } else {
                        "☆"
                    };
                    format!("{star} {}", display_label(item))
                })
                .collect();
            ui.choose(tr("Toggle favorite", "Переключить избранное"), &labels)?
                .map_or(Ok(()), |index| save("favorites", &all[index].id, true))
        } else {
            perform(&ui, entry)
        };
        match result {
            Ok(()) => {
                save("recent", &entry.id, false)?;
                if matches!(entry.action, Action::Desktop(_, _, _) | Action::Exec(_)) {
                    return Ok(());
                }
            }
            Err(error) => ui.info(
                tr("Action failed", "Ошибка действия"),
                &format!("{error:#}"),
            )?,
        }
        apps = applications();
    }
}

fn perform(ui: &Picker, entry: &Entry) -> Result<()> {
    use Action::*;
    match &entry.action {
        Display(target) => display::edit(ui, target.as_deref()),
        Package(source, category) => packages::browse(ui, source, *category),
        Details(source, id) => packages::details(ui, source, id),
        LocalPackage => packages::local(ui),
        Exec(args) => detached(
            &args[0],
            &args[1..].iter().map(String::as_str).collect::<Vec<_>>(),
        ),
        Desktop(id, _, _) => desktop::launch(id),
        Report(command, args) => ui.info(&entry.label, &output(command, args)?),
        Confirm(command, args) => {
            if *command == "niri" && args.get(1) == Some(&"action") && args.get(2) != Some(&"quit")
                || ui.confirm(&entry.label)?
            {
                output(command, args)?;
            }
            Ok(())
        }
        Change(key) => change(ui, &entry.label, key),
        Terminal(command) => terminal(ui, command),
        Text(body) => ui.info(&entry.label, body),
        Capture => crate::capture::menu(ui),
        CaptureMode(mode) => crate::capture::action(ui, mode),
        Favorite | Page(_) => unreachable!(),
    }
}

fn terminal(ui: &Picker, command: &[&str]) -> Result<()> {
    if ui.0 {
        desktop::spawn_terminal(command)
    } else {
        run(command[0], &command[1..])
    }
}

fn change(ui: &Picker, title: &str, key: &str) -> Result<()> {
    let settings = config::read()?;
    match key {
        "theme" => {
            let themes = crate::theme::Theme::ALL;
            let rows: Vec<_> = themes
                .iter()
                .map(|theme| {
                    let active = *theme == settings.theme;
                    crate::picker::Row {
                        label: format!("{}{}", theme.name(), if active { "  ✓" } else { "" }),
                        icon: "󰏘".into(),
                        initial: active,
                        palette: Some(theme.palette()),
                        ..Default::default()
                    }
                })
                .collect();
            if let Some(choice) = ui.menu(title, &rows, false)? {
                config::update(|settings| {
                    settings.theme = themes[choice];
                    Ok(())
                })?;
                if settings.panel
                    && (std::env::var_os("STRIVON_EXE").is_some()
                        && std::env::var_os("STRIVON_PREVIEW").is_none())
                {
                    crate::shell_start()?;
                }
            }
        }
        "tap" | "natural" | "animations" | "panel" | "pointer-focus" | "minimal-decorations" => {
            let current = match key {
                "tap" => settings.tap,
                "natural" => settings.natural,
                "panel" => settings.panel,
                "pointer-focus" => settings.focus_follows_mouse,
                "minimal-decorations" => settings.minimal_decorations,
                _ => settings.animations,
            };
            let labels = [tr("Off", "Выкл."), tr("On", "Вкл.")]
                .into_iter()
                .enumerate()
                .map(|(index, text)| {
                    format!(
                        "{} {text}",
                        if (index == 1) == current {
                            "●"
                        } else {
                            "○"
                        }
                    )
                })
                .collect::<Vec<_>>();
            if let Some(index) = ui.choose(title, &labels)? {
                config::update(|settings| {
                    let slot = match key {
                        "tap" => &mut settings.tap,
                        "natural" => &mut settings.natural,
                        "panel" => &mut settings.panel,
                        "pointer-focus" => &mut settings.focus_follows_mouse,
                        "minimal-decorations" => &mut settings.minimal_decorations,
                        _ => &mut settings.animations,
                    };
                    *slot = index == 1;
                    Ok(())
                })?;
                if key == "panel"
                    && (std::env::var_os("STRIVON_EXE").is_some()
                        && std::env::var_os("STRIVON_PREVIEW").is_none())
                {
                    let unit = "strivon-panel.service";
                    if index == 1 {
                        crate::shell_start()?;
                    } else {
                        output("systemctl", &["--user", "stop", unit])?;
                    }
                }
            }
        }
        "panel-opacity" => {
            let levels = [100, 92, 80, 65, 50, 0];
            let rows: Vec<_> = levels
                .iter()
                .map(|value| crate::picker::Row {
                    label: format!(
                        "{} · {value}%",
                        tr("Panel opacity", "Непрозрачность панели")
                    ),
                    initial: *value == settings.panel_opacity,
                    ..Default::default()
                })
                .collect();
            if let Some(index) = ui.menu(title, &rows, false)? {
                config::update(|settings| {
                    settings.panel_opacity = levels[index];
                    Ok(())
                })?;
                if settings.panel
                    && std::env::var_os("STRIVON_EXE").is_some()
                    && std::env::var_os("STRIVON_PREVIEW").is_none()
                {
                    crate::shell_start()?;
                }
            }
        }
        "hidden-apps" => manage_hidden(ui)?,
        "font" => {
            let raw = output("fc-list", &[":spacing=100", "family"])?;
            let fonts: Vec<_> = raw
                .lines()
                .flat_map(|line| line.split(','))
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            if let Some(index) = ui.choose(title, &fonts)? {
                config::update(|settings| {
                    settings.font = fonts[index].clone();
                    Ok(())
                })?;
                if settings.panel
                    && std::env::var_os("STRIVON_EXE").is_some()
                    && std::env::var_os("STRIVON_PREVIEW").is_none()
                {
                    crate::shell_start()?;
                }
            }
        }
        "cursor" => {
            let roots = [
                crate::xdg("XDG_DATA_HOME", ".local/share").join("icons"),
                crate::xdg("HOME", ".").join(".icons"),
                PathBuf::from("/usr/share/icons"),
            ];
            let mut themes: Vec<_> = roots
                .iter()
                .flat_map(|root| fs::read_dir(root).into_iter().flatten().flatten())
                .filter(|file| file.path().join("cursors").is_dir())
                .map(|file| file.file_name().to_string_lossy().into_owned())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            themes.insert(0, tr("System default", "Системный по умолчанию").into());
            if let Some(index) = ui.choose(title, &themes)? {
                config::update(|settings| {
                    settings.cursor = if index == 0 {
                        String::new()
                    } else {
                        themes[index].clone()
                    };
                    Ok(())
                })?;
            }
        }
        "border-width" => {
            let labels = (0..=6)
                .map(|width| {
                    format!(
                        "{width} px{}",
                        if settings.border_width == width {
                            " ✓"
                        } else {
                            ""
                        }
                    )
                })
                .collect::<Vec<_>>();
            if let Some(index) = ui.choose(title, &labels)? {
                config::update(|settings| {
                    settings.border_width = index as u32;
                    Ok(())
                })?;
            }
        }
        "window-rules" => crate::actions::window_rule(ui)?,
        "autostart" => crate::actions::autostart(ui)?,
        "keyboard-layouts" | "switch-layout" => crate::actions::keyboard(ui, key)?,
        "calculator" => {
            if let Some(expression) = ui.input(tr("Expression", "Выражение"))? {
                if expression.is_empty()
                    || !expression
                        .chars()
                        .all(|c| c.is_ascii_digit() || " +-*/^().,%".contains(c))
                {
                    bail!("Use numbers and arithmetic operators");
                }
                ui.info(title, &output("qalc", &["-t", &expression])?)?;
            }
        }
        "package-queue" => packages::queue_menu(ui)?,
        "web-install" | "web-remove" => crate::actions::web_app(ui, key == "web-remove")?,
        "everything" | "aur-update" | "flatpak-update" => {
            if ui.confirm(title)? {
                packages::dispatch(ui, &[key])?;
            }
        }
        "check-updates" => {
            let result = std::process::Command::new("checkupdates")
                .output()
                .context("checkupdates (pacman-contrib)")?;
            if !result.status.success() && result.status.code() != Some(2) {
                bail!("{}", String::from_utf8_lossy(&result.stderr));
            }
            ui.info(title, &String::from_utf8_lossy(&result.stdout))?;
        }
        "find-window" => {
            if let Some(id) = crate::actions::select_window(ui)? {
                output(
                    "niri",
                    &["msg", "action", "focus-window", "--id", &id.to_string()],
                )?;
            }
        }
        "find-workspace" => crate::actions::workspace(ui)?,
        "find-files" => crate::actions::files(ui)?,
        "clipboard" => launch(ui.0, "Clipboard")?,
        "restart-shell" => {
            if ui.confirm(title)? {
                crate::shell_start()?;
            }
        }
        "timezone" => {
            let list = output("timedatectl", &["list-timezones"])?;
            let zones: Vec<_> = list.lines().map(str::to_owned).collect();
            if let Some(index) = ui.choose(title, &zones)? {
                output("timedatectl", &["set-timezone", &zones[index]])?;
            }
        }
        "wifi" | "bluetooth" | "dnd" => crate::actions::toggle(ui, title, key)?,
        "gaps" => {
            let values = [0, 4, 8, 10, 12, 16, 20, 24];
            let labels: Vec<_> = values
                .iter()
                .map(|value| {
                    format!(
                        "{value} px{}",
                        if *value == settings.gaps { " ✓" } else { "" }
                    )
                })
                .collect();
            if let Some(index) = ui.choose(title, &labels)? {
                config::update(|settings| {
                    settings.gaps = values[index];
                    Ok(())
                })?;
            }
        }
        "layout-us-ru" => {
            if ui.confirm(tr(
                "Use English and Russian (Alt+Shift)?",
                "Включить английскую и русскую раскладки (Alt+Shift)?",
            ))? {
                config::update(|settings| {
                    settings.layouts = "us,ru".into();
                    settings.xkb_options = "grp:alt_shift_toggle".into();
                    Ok(())
                })?;
            }
        }
        "layouts" | "model" | "xkb" | "delay" | "rate" | "accel" | "compositor" | "satellite" => {
            let previous = match key {
                "layouts" => settings.layouts,
                "model" => settings.model,
                "xkb" => settings.xkb_options,
                "delay" => settings.delay.to_string(),
                "rate" => settings.rate.to_string(),
                "accel" => settings.accel.to_string(),
                "compositor" => settings.compositor,
                _ => settings.satellite,
            };
            let Some(value) = ui.input(&format!("{title} [{previous}]"))? else {
                return Ok(());
            };
            let value = if value == "-" && matches!(key, "model" | "xkb" | "satellite") {
                String::new()
            } else {
                value
            };
            if value.chars().any(char::is_control) {
                bail!("Control characters are not valid input");
            }
            config::update(|settings| {
                match key {
                    "layouts" => settings.layouts = value,
                    "model" => settings.model = value,
                    "xkb" => settings.xkb_options = value,
                    "delay" => settings.delay = value.parse()?,
                    "rate" => settings.rate = value.parse()?,
                    "accel" => {
                        let value = value.parse()?;
                        if !(-1.0..=1.0).contains(&value) {
                            bail!("Mouse acceleration must be within -1..1");
                        }
                        settings.accel = value;
                    }
                    "compositor" => {
                        if !PathBuf::from(&value).is_absolute() || !available(&value) {
                            bail!("Provide an absolute path to an executable");
                        }
                        settings.compositor = value;
                    }
                    _ => {
                        if !value.is_empty()
                            && (!PathBuf::from(&value).is_absolute() || !available(&value))
                        {
                            bail!("Provide an absolute path to an executable or - for the default");
                        }
                        settings.satellite = value;
                    }
                }
                Ok(())
            })?;
        }
        "hotkeys" => {
            let bindings = config::bindings(&settings);
            let labels: Vec<_> = bindings
                .iter()
                .map(|(key, name, _)| format!("{key:18} {name}"))
                .collect();
            if let Some(index) = ui.choose(title, &labels)? {
                let (old, name, _) = &bindings[index];
                let Some(value) = ui.input(&format!("{name} [{old}] · Mod+X / reset"))? else {
                    return Ok(());
                };
                config::update(|settings| {
                    if value == "reset" {
                        settings.hotkeys.remove(name);
                    } else {
                        settings.hotkeys.insert(name.clone(), value);
                    }
                    Ok(())
                })?;
            }
        }
        "hotkey-presets" => {
            let names = [
                "Strivon",
                "Vim",
                "Windows-friendly",
                "Export TOML",
                "Import TOML",
                "AngelOS Pixel",
            ]
            .map(str::to_owned);
            match ui.choose(title, &names)? {
                Some(0) => config::update(|s| {
                    s.hotkey_profile = crate::hotkeys::Profile::Strivon;
                    s.hotkeys.clear();
                    Ok(())
                })?,
                Some(1) => config::update(|s| {
                    s.hotkey_profile = crate::hotkeys::Profile::Strivon;
                    s.hotkeys = BTreeMap::from([
                        ("Previous window".into(), "Mod+K".into()),
                        ("Hotkeys".into(), "Mod+Shift+Slash".into()),
                    ]);
                    Ok(())
                })?,
                Some(2) => config::update(|s| {
                    s.hotkey_profile = crate::hotkeys::Profile::Strivon;
                    s.hotkeys = BTreeMap::from([
                        ("Previous column".into(), "Mod+Left".into()),
                        ("Next column".into(), "Mod+Right".into()),
                        ("Next window".into(), "Mod+Down".into()),
                        ("Previous window".into(), "Mod+Up".into()),
                    ]);
                    Ok(())
                })?,
                Some(3) => {
                    if let Some(path) = ui.input(tr("Export path", "Путь экспорта"))?
                        && (!PathBuf::from(&path).exists()
                            || ui.confirm(tr("Overwrite existing file?", "Перезаписать файл?"))?)
                    {
                        config::write(
                            &PathBuf::from(path),
                            toml::to_string(&settings.hotkeys)?.as_bytes(),
                        )?;
                    }
                }
                Some(4) => {
                    if let Some(path) = ui.input(tr("Import path", "Путь импорта"))? {
                        let hotkeys: BTreeMap<String, String> =
                            toml::from_str(&fs::read_to_string(path)?)?;
                        if hotkeys.keys().any(|name| {
                            !config::bindings(&settings)
                                .iter()
                                .any(|(_, known, _)| known == name)
                        }) {
                            bail!("The preset contains unknown actions");
                        }
                        config::update(|s| {
                            s.hotkeys = hotkeys;
                            Ok(())
                        })?;
                    }
                }
                Some(5) => config::update(|s| {
                    s.hotkey_profile = crate::hotkeys::Profile::Angelos;
                    s.focus_follows_mouse = true;
                    s.hotkeys.clear();
                    Ok(())
                })?,
                _ => {}
            }
        }
        "bindings" => {
            let body = config::bindings(&settings)
                .into_iter()
                .map(|(key, name, _)| format!("{key:18} {name}"))
                .collect::<Vec<_>>()
                .join("\n");
            ui.info(title, &body)?;
        }
        "audio" => ui.info(title, &output("wpctl", &["status", "-n"])?)?,
        "volume" | "mic" | "stream" => crate::audio::volume(ui, title, key)?,
        "audio-output" | "audio-input" => {
            crate::audio::choose_device(ui, title, key == "audio-input")?
        }
        "balanced" | "performance" | "power-saver" => {
            output("powerprofilesctl", &["set", key])?;
        }
        "keylight" | "brightness" => {
            if let Some(value) = ui.input(tr("Brightness 0–100", "Яркость 0–100"))? {
                let value: u8 = value.parse()?;
                if value > 100 {
                    bail!("Expected 0–100");
                }
                output(
                    "brightnessctl",
                    &[
                        "-c",
                        if key == "keylight" {
                            "leds"
                        } else {
                            "backlight"
                        },
                        "set",
                        &format!("{value}%"),
                    ],
                )?;
            }
        }
        "browser" | "mime" | "terminal" | "files" | "editor" | "audio-player" | "video-player"
        | "pictures" | "pdf" | "mail" => {
            desktop::choose_default(ui, title, key)?;
        }
        "wallpaper" => crate::wallpaper::menu(ui)?,
        "command" => {
            if let Some(command) =
                ui.input(tr("Command (shell syntax)", "Команда (синтаксис shell)"))?
            {
                terminal(ui, &["sh", "-c", &command])?;
            }
        }
        "validate" => {
            config::validate(&config::dir().join("niri.kdl"))?;
            ui.info(
                title,
                tr("Configuration is valid", "Конфигурация корректна"),
            )?;
        }
        "reload" => config::init()?,
        "restore" if ui.confirm(title)? => config::restore()?,
        "restore" => {}
        "session" if !ui.0 => crate::session::start()?,
        "session" => bail!("Run this action from a VT"),
        "upgrade" if ui.confirm(title)? => packages::dispatch(ui, &["upgrade"])?,
        "upgrade" => {}
        "package-history" => ui.info(
            title,
            &fs::read_to_string(config::state().join("packages.log")).unwrap_or_default(),
        )?,
        _ => bail!("Unknown settings action: {key}"),
    }
    Ok(())
}
