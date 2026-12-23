//! Dialogs with options: compressing, passwords, checksums and pictures.

use std::path::{Path, PathBuf};

use super::glyphs as i;
use eframe::egui::*;

use super::dialogs::{Dialog, Next, buttons};
use super::theme::{bold, font, icon_button, paint_text};
use super::{Action, App};
use crate::analyze::{self, Checksums, Task};
use crate::i18n::{t, tf};
use crate::images::{Convert, Format};
use crate::model::format_size;
use crate::ops::{self, Op};

pub struct Compress {
    from: Vec<PathBuf>,
    dir: PathBuf,
    name: String,
    seven: bool,
    password: String,
    opened: bool,
}

pub struct Sums {
    path: PathBuf,
    size: u64,
    task: Task<Result<Checksums, String>>,
    result: Option<Result<Checksums, String>>,
    expected: String,
}

pub struct Pictures {
    paths: Vec<PathBuf>,
    options: Convert,
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn field(ui: &mut Ui, text: &mut String, width: f32) -> Response {
    ui.add(TextEdit::singleline(text).desired_width(width).margin(Margin::symmetric(8, 6)))
}

impl Dialog {
    pub fn compress(from: Vec<PathBuf>, title: &str) -> Dialog {
        let name = match from.as_slice() {
            [one] => one.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            _ => title.replace([':', '\\', '/'], ""),
        };
        let dir = from.first().and_then(|f| f.parent()).map(Path::to_path_buf).unwrap_or_default();
        Dialog::Compress(Compress { from, dir, name, seven: false, password: String::new(), opened: false })
    }

    pub fn checksums(path: PathBuf) -> Dialog {
        let size = path.metadata().map_or(0, |m| m.len());
        let task = analyze::checksums(path.clone());
        Dialog::Checksums(Sums { path, size, task, result: None, expected: String::new() })
    }

    pub fn convert(paths: Vec<PathBuf>) -> Dialog {
        let options = Convert { format: Format::Jpeg, max_side: None, quality: 88 };
        Dialog::Convert(Pictures { paths, options })
    }
}

impl App {
    pub(super) fn compress_dialog(&self, ui: &mut Ui, state: &mut Compress) -> Next {
        let p = self.p;
        ui.set_width(430.0);
        ui.label(RichText::new(t("zip.title")).font(bold(17.0)));
        ui.add_space(6.0);
        Grid::new("compress").num_columns(2).spacing(vec2(16.0, 10.0)).show(ui, |ui| {
            ui.label(t("col.name"));
            let response = field(ui, &mut state.name, 290.0);
            if !std::mem::replace(&mut state.opened, true) {
                response.request_focus();
            }
            ui.end_row();
            ui.label(t("zip.format"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.seven, false, "ZIP").on_hover_text(t("zip.zip_help"));
                ui.selectable_value(&mut state.seven, true, "7z").on_hover_text(t("zip.7z_help"));
            });
            ui.end_row();
            ui.label(t("zip.password"));
            ui.add(
                TextEdit::singleline(&mut state.password)
                    .password(true)
                    .hint_text(t("zip.no_password"))
                    .desired_width(290.0)
                    .margin(Margin::symmetric(8, 6)),
            );
            ui.end_row();
        });
        let problem = ops::name_problem(&state.name);
        let note = match problem {
            Some(problem) => RichText::new(t(problem)).color(p.danger),
            None if !state.password.is_empty() => RichText::new(t("zip.lost_password")).color(p.weak),
            None => RichText::new(" "),
        };
        ui.add(Label::new(note.size(12.0)).wrap());
        match buttons(ui, &p, t("zip.do"), p.accent, problem.is_none()) {
            Some(true) => {
                let name = format!("{}.{}", state.name, if state.seven { "7z" } else { "zip" });
                let password = (!state.password.is_empty()).then(|| std::mem::take(&mut state.password));
                let archive = state.dir.join(name);
                Next::Do(Action::Start(Op::Compress { from: std::mem::take(&mut state.from), archive, password }))
            }
            Some(false) => Next::Close,
            None => Next::Stay,
        }
    }

    pub(super) fn password_dialog(
        &self,
        ui: &mut Ui,
        archive: &Path,
        to: &Path,
        password: &mut String,
        wrong: bool,
    ) -> Next {
        let p = self.p;
        ui.set_width(380.0);
        ui.label(RichText::new(t("zip.need_password")).font(bold(17.0)));
        ui.add(Label::new(RichText::new(file_name(archive)).color(p.weak)).truncate());
        ui.add_space(6.0);
        let edit = TextEdit::singleline(password).password(true).desired_width(f32::INFINITY);
        ui.add(edit.margin(Margin::symmetric(10, 7))).request_focus();
        let note = if wrong && password.is_empty() { t("zip.wrong_password") } else { " " };
        ui.label(RichText::new(note).size(12.0).color(p.danger));
        match buttons(ui, &p, t("zip.extract"), p.accent, !password.is_empty()) {
            Some(true) => Next::Do(Action::Start(Op::Extract {
                archive: archive.to_path_buf(),
                to: to.to_path_buf(),
                password: Some(std::mem::take(password)),
            })),
            Some(false) => Next::Close,
            None => Next::Stay,
        }
    }

    pub(super) fn checksums_dialog(&mut self, ui: &mut Ui, state: &mut Sums) -> Next {
        let p = self.p;
        ui.set_width(600.0);
        ui.label(RichText::new(t("menu.checksums")).font(bold(17.0)));
        let about = format!("{}  ·  {}", file_name(&state.path), format_size(state.size));
        ui.add(Label::new(RichText::new(about).color(p.weak)).truncate());
        ui.add_space(8.0);
        if state.result.is_none() {
            state.result = state.task.poll();
        }
        match &state.result {
            None => {
                let done = state.task.monitor.bytes.load(std::sync::atomic::Ordering::Relaxed);
                let (rect, _) = ui.allocate_exact_size(vec2(600.0, 6.0), Sense::hover());
                super::theme::progress_bar(ui, rect, &p, done as f32 / state.size.max(1) as f32, p.accent);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(p.danger));
            }
            Some(Ok(sums)) => {
                // People paste these with spaces, or in capitals.
                let expected: String =
                    state.expected.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
                for (name, sum) in sums.all() {
                    let (rect, _) = ui.allocate_exact_size(vec2(600.0, 34.0), Sense::hover());
                    let same = !expected.is_empty() && expected == sum;
                    if same {
                        ui.painter().rect_filled(rect, 4, p.good.gamma_multiply(0.18));
                    }
                    let y = rect.center().y;
                    let left = pos2(rect.left() + 8.0, y);
                    paint_text(ui, left, Align2::LEFT_CENTER, name, bold(12.5), p.text, 80.0);
                    let at = pos2(rect.left() + 88.0, y);
                    paint_text(ui, at, Align2::LEFT_CENTER, sum, FontId::monospace(11.5), p.text, 472.0);
                    let button = Rect::from_min_max(pos2(rect.right() - 34.0, rect.top()), rect.max);
                    ui.scope_builder(UiBuilder::new().id_salt(name).max_rect(button), |ui| {
                        if icon_button(ui, &p, i::COPY, t("menu.copy"), true, false).clicked() {
                            ui.ctx().copy_text(sum.to_string());
                        }
                    });
                }
                ui.add_space(8.0);
                let edit = TextEdit::singleline(&mut state.expected).hint_text(t("sum.expected"));
                ui.add(edit.desired_width(f32::INFINITY).margin(Margin::symmetric(8, 6)));
                let note = if expected.is_empty() {
                    RichText::new(" ")
                } else if sums.all().iter().any(|(_, sum)| expected == *sum) {
                    RichText::new(t("sum.same")).color(p.good)
                } else {
                    RichText::new(t("sum.different")).color(p.danger)
                };
                ui.label(note);
            }
        }
        let mut close = false;
        let row = vec2(ui.available_width(), 32.0);
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            close = super::theme::primary_button(ui, &p, t("ui.ok"), p.accent, true).clicked();
        });
        if close { Next::Close } else { Next::Stay }
    }

    pub(super) fn convert_dialog(&self, ui: &mut Ui, state: &mut Pictures) -> Next {
        let p = self.p;
        ui.set_width(430.0);
        ui.label(RichText::new(tf("img.title", state.paths.len())).font(bold(17.0)));
        ui.add(Label::new(RichText::new(t("img.help")).size(12.0).color(p.weak)).wrap());
        ui.add_space(6.0);
        let options = &mut state.options;
        Grid::new("convert").num_columns(2).spacing(vec2(16.0, 12.0)).show(ui, |ui| {
            ui.label(t("zip.format"));
            ui.horizontal(|ui| {
                for (format, name, _) in Format::ALL {
                    ui.selectable_value(&mut options.format, format, name);
                }
            });
            ui.end_row();
            ui.label(t("img.size"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut options.max_side, None, t("img.original"));
                for side in [3840, 1920, 1280, 640] {
                    ui.selectable_value(&mut options.max_side, Some(side), side.to_string());
                }
            })
            .response
            .on_hover_text(t("img.size_help"));
            ui.end_row();
            if options.format == Format::Jpeg {
                ui.label(t("img.quality"));
                ui.add(Slider::new(&mut options.quality, 40..=100));
                ui.end_row();
            }
        });
        ui.style_mut().override_font_id = Some(font(13.5));
        match buttons(ui, &p, t("img.do"), p.accent, true) {
            Some(true) => Next::Do(Action::Start(Op::Convert(std::mem::take(&mut state.paths), state.options.clone()))),
            Some(false) => Next::Close,
            None => Next::Stay,
        }
    }
}
