use crate::{config, ru, tr, xdg};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::io::Write;
use std::process::{Command, Stdio};

pub struct Picker(pub bool);

#[derive(Default, Serialize)]
pub struct Row {
    pub label: String,
    pub detail: String,
    pub description: String,
    pub keywords: String,
    pub icon: String,
    pub branch: bool,
    pub target: Option<String>,
    pub search_only: bool,
    pub initial: bool,
    pub app_icon: String,
    pub image_preview: String,
    pub palette: Option<crate::theme::Palette>,
}

impl Picker {
    pub fn choose(&self, title: &str, labels: &[String]) -> Result<Option<usize>> {
        let rows: Vec<_> = labels
            .iter()
            .map(|label| Row {
                label: label.clone(),
                ..Row::default()
            })
            .collect();
        self.menu(title, &rows, false)
    }

    pub fn menu(&self, title: &str, rows: &[Row], root_menu: bool) -> Result<Option<usize>> {
        if rows.is_empty() {
            if !self.0 {
                self.info(title, tr("No results", "Нет результатов"))?;
            }
            return Ok(None);
        }
        let index = if self.0 {
            self.graphical(title, rows, root_menu, false, None)?
                .as_u64()
                .map(usize::try_from)
                .transpose()?
        } else {
            let input: Vec<_> = rows
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let arrow = if row.branch { " ›" } else { "" };
                    if !row.description.is_empty() {
                        format!(
                            "{index}\t{} — {}",
                            clean(&row.label),
                            clean(&row.description)
                        )
                    } else if row.search_only {
                        format!(
                            "{index}\t{} / {}{arrow}  {}",
                            clean(&row.detail),
                            clean(&row.label),
                            clean(&row.keywords)
                        )
                    } else {
                        format!("{index}\t{}{arrow}", clean(&row.label))
                    }
                })
                .collect();
            self.terminal(
                title,
                &input.join("\n"),
                false,
                rows.iter().position(|row| row.initial),
            )?
            .map(|line| {
                line.split('\t')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .parse::<usize>()
            })
            .transpose()?
        };
        if index.is_some_and(|index| index >= rows.len()) {
            bail!("Invalid selection");
        }
        Ok(index)
    }

    pub fn input(&self, title: &str) -> Result<Option<String>> {
        if self.0 {
            Ok(self
                .graphical(title, &[], false, true, None)?
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned))
        } else {
            self.terminal(title, "", true, None)
        }
    }

    pub fn info(&self, title: &str, body: &str) -> Result<()> {
        let lines = if body.trim().is_empty() { "—" } else { body };
        let rows: Vec<_> = lines.lines().map(str::to_owned).collect();
        self.choose(title, &rows)?;
        Ok(())
    }

    pub fn confirm(&self, title: &str) -> Result<bool> {
        Ok(self.choose(
            title,
            &[
                tr("Cancel", "Отмена").into(),
                tr("Confirm", "Подтвердить").into(),
            ],
        )? == Some(1))
    }

    pub fn graph(
        &self,
        rows: &[Row],
        graph: serde_json::Value,
    ) -> Result<Option<(usize, String, Vec<String>)>> {
        #[derive(serde::Deserialize)]
        struct Selection {
            index: usize,
            page: String,
            parents: Vec<String>,
        }
        let value = self.graphical("STRIVON", rows, false, false, Some(graph))?;
        if value.is_null() {
            return Ok(None);
        }
        let result: Selection = serde_json::from_value(value)?;
        if result.index >= rows.len() {
            bail!("Invalid launcher selection");
        }
        Ok(Some((result.index, result.page, result.parents)))
    }

    fn graphical(
        &self,
        title: &str,
        rows: &[Row],
        root_menu: bool,
        input: bool,
        graph: Option<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        let cache = xdg("XDG_CACHE_HOME", ".cache").join("strivon/picker.qml");
        let directory = tempfile::tempdir()?;
        let source = directory.path().join("request.json");
        let result = directory.path().join("result.json");
        #[derive(Serialize)]
        struct Indexed<'a> {
            index: usize,
            #[serde(flatten)]
            row: &'a Row,
        }
        #[derive(Serialize)]
        struct Request<'a> {
            rows: Vec<Indexed<'a>>,
            graph: Option<serde_json::Value>,
            title: &'a str,
            root_menu: bool,
            input: bool,
            image_gallery: bool,
            palette: crate::theme::Palette,
            font: String,
            language: &'static str,
        }
        let settings = config::read()?;
        let request = Request {
            rows: rows
                .iter()
                .enumerate()
                .map(|(index, row)| Indexed { index, row })
                .collect(),
            graph,
            title,
            root_menu,
            input,
            image_gallery: rows.iter().any(|row| !row.image_preview.is_empty()),
            palette: settings.theme.palette(),
            font: settings.font,
            language: if ru() { "ru" } else { "en" },
        };
        std::fs::write(&source, serde_json::to_vec(&request)?)?;
        let shell = std::env::var_os("STRIVON_RENDERER_PATH")
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| cache.with_file_name("shell.qml"));
        let screen = std::env::var_os("NIRI_SOCKET")
            .and_then(|socket| crate::niri_request(&socket, "FocusedOutput".into()).ok())
            .and_then(|value| value["FocusedOutput"]["name"].as_str().map(str::to_owned))
            .unwrap_or_default();
        if shell.is_file()
            && let Some(value) = request_resident(&shell, &source, &result, &screen)?
        {
            return Ok(value);
        }
        let template = include_bytes!("../assets/picker.qml");
        let component = directory.path().join("PickerSurface.qml");
        config::write(&component, template)?;
        let wrapper = directory.path().join("shell.qml");
        config::write(
            &wrapper,
            b"import Quickshell\nShellRoot { PickerSurface {} }\n",
        )?;
        let status = Command::new("quickshell")
            .args(["--no-duplicate", "--path"])
            .arg(wrapper)
            .env("STRIVON_PICKER_INPUT", source)
            .env("STRIVON_PICKER_OUTPUT", &result)
            .status()
            .context("quickshell")?;
        if !status.success() {
            bail!("Quickshell exited with {status}");
        }
        match std::fs::read(result) {
            Ok(raw) => Ok(serde_json::from_slice(&raw)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(serde_json::Value::Null)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn terminal(
        &self,
        title: &str,
        rows: &str,
        input: bool,
        initial: Option<usize>,
    ) -> Result<Option<String>> {
        let palette = config::read()?.theme.palette().fzf();
        let mut command = Command::new("fzf");
        command
            .env_remove("FZF_DEFAULT_OPTS")
            .env_remove("FZF_DEFAULT_OPTS_FILE")
            .args([
                "--layout=reverse",
                "--border=sharp",
                "--info=inline",
                "--prompt",
                &format!("{title} > "),
                "--bind=ctrl-j:down,ctrl-k:up",
                "--color",
                &palette,
            ]);
        if let Some(index) = initial {
            command.arg(format!("--bind=start:pos({})", index + 1));
        }
        command.arg(if input {
            "--print-query"
        } else {
            "--with-nth=2.."
        });
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("fzf (requires a terminal)")?;
        let mut stdin = child.stdin.take().context("picker input")?;
        let write_result = stdin.write_all(rows.as_bytes());
        drop(stdin);
        let result = child.wait_with_output()?;
        if let Err(error) = write_result
            && error.kind() != std::io::ErrorKind::BrokenPipe
        {
            return Err(error.into());
        }
        let value = String::from_utf8(result.stdout)?;
        match result.status.code().unwrap_or(-1) {
            0 | 1 if input && !value.trim().is_empty() => Ok(Some(value.trim().to_owned())),
            0 if !value.trim().is_empty() => Ok(Some(value.trim().to_owned())),
            0 | 1 | 130 => Ok(None),
            _ => bail!("Picker exited with {}", result.status),
        }
    }
}

fn clean(label: &str) -> String {
    label
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

fn request_resident(
    shell: &std::path::Path,
    source: &std::path::Path,
    result: &std::path::Path,
    screen: &str,
) -> Result<Option<serde_json::Value>> {
    use gio::prelude::*;
    let context = gio::glib::MainContext::default();
    let directory = gio::File::for_path(result.parent().context("picker directory")?);
    let monitor =
        directory.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)?;
    let loop_ = gio::glib::MainLoop::new(Some(&context), false);
    let completion = loop_.clone();
    let result_file = result.to_path_buf();
    monitor.connect_changed(move |_, _, _, _| {
        if result_file.is_file() {
            completion.quit();
        }
    });
    let invocation = crate::output(
        "quickshell",
        &[
            "ipc",
            "--path",
            shell.to_str().context("shell path")?,
            "call",
            "strivon-picker",
            "present",
            source.to_str().context("picker source")?,
            result.to_str().context("picker result")?,
            screen,
        ],
    );
    let Ok(reply) = invocation else {
        return Ok(None);
    };
    if reply.trim() == "false" {
        return Ok(Some(serde_json::Value::Null));
    }
    if !result.is_file() {
        let abort = loop_.clone();
        let timer =
            gio::glib::timeout_add_local_once(std::time::Duration::from_secs(900), move || {
                abort.quit()
            });
        loop_.run();
        if result.is_file() {
            timer.remove();
        }
    }
    match std::fs::read(result) {
        Ok(raw) => Ok(Some(serde_json::from_slice(&raw)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(Some(serde_json::Value::Null))
        }
        Err(error) => Err(error.into()),
    }
}
