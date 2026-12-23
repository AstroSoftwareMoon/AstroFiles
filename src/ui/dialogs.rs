//! Dialogs: names, confirmations, settings, shortcuts and the command palette.

use std::path::{Path, PathBuf};

use super::glyphs as i;
use eframe::egui::*;

use super::chrome::select_text;
use super::commands::{COMMANDS, Cmd};
use super::forms::{Compress, Pictures, Sums};
use super::goto::GoTo;
use super::theme::{ACCENTS, Palette, bold, font, paint_text, primary_button};
use super::{Action, App, count_names};
use crate::i18n::{self, LANGUAGES, t, tf};
use crate::model::fold;
use crate::ops::{self, Conflict, Op};
use crate::settings::Theme;

/// Renames many files at once.
#[derive(Default)]
pub struct Batch {
    paths: Vec<PathBuf>,
    pattern: String,
    find: String,
    regex: bool,
    replace: String,
    first: usize,
}

pub enum Dialog {
    Rename {
        path: PathBuf,
        name: String,
        opened: bool,
    },
    New {
        dir: PathBuf,
        name: String,
        folder: bool,
        opened: bool,
    },
    Batch(Batch),
    Delete {
        paths: Vec<PathBuf>,
        forever: bool,
    },
    Conflict {
        from: Vec<PathBuf>,
        to: PathBuf,
        moving: bool,
        taken: Vec<String>,
    },
    Password {
        archive: PathBuf,
        to: PathBuf,
        password: String,
        wrong: bool,
    },
    Compress(Compress),
    Checksums(Sums),
    Convert(Pictures),
    /// Deletes items of the recycle bin.
    Purge(Vec<trash::TrashItem>),
    GoTo(GoTo),
    Palette {
        query: String,
        row: usize,
    },
    Settings,
    Shortcuts,
    About,
    Quit,
}

impl Dialog {
    pub fn rename(path: &Path) -> Dialog {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Dialog::Rename { path: path.to_path_buf(), name, opened: false }
    }

    pub fn new_item(dir: PathBuf, folder: bool) -> Dialog {
        let default =
            if folder { t("ui.new_folder_name").to_string() } else { format!("{}.txt", t("ui.new_file_name")) };
        let free = ops::free_name(&dir.join(default));
        let name = free.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Dialog::New { dir, name, folder, opened: false }
    }

    pub fn batch(paths: Vec<PathBuf>) -> Dialog {
        Dialog::Batch(Batch { paths, pattern: "{name}".into(), first: 1, ..Batch::default() })
    }
}

/// What a dialog wants to happen next.
pub(super) enum Next {
    Stay,
    Close,
    Do(Action),
}

impl App {
    pub fn dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let p = self.p;
        // Each kind has its own id, since a dialog keeps its size between frames.
        let modal = Modal::new(Id::unique(("dialog", std::mem::discriminant(&dialog))))
            .backdrop_color(Color32::from_black_alpha(if p.dark { 120 } else { 70 }))
            .frame(Frame::window(&ctx.global_style()).inner_margin(20));
        let response = modal.show(ctx, |ui| match &mut dialog {
            Dialog::Rename { path, name, opened } => {
                let title = t("menu.rename");
                let is_dir = path.is_dir();
                let (accepted, valid) = self.name_dialog(ui, title, name, is_dir, opened, |n| {
                    let to = path.with_file_name(n);
                    // Changing only the case names the same file on Windows.
                    to.exists() && fold(n) != fold(&path.file_name().unwrap_or_default().to_string_lossy())
                });
                let to = path.with_file_name(name.as_str());
                match accepted {
                    Some(true) if valid && to == *path => Next::Close,
                    Some(true) if valid => Next::Do(Action::Start(Op::Rename(vec![(path.clone(), to)]))),
                    Some(false) => Next::Close,
                    _ => Next::Stay,
                }
            }
            Dialog::New { dir, name, folder, opened } => {
                let title = t(if *folder { "menu.new_folder" } else { "menu.new_file" });
                let (accepted, valid) = self.name_dialog(ui, title, name, *folder, opened, |n| dir.join(n).exists());
                match accepted {
                    Some(true) if valid => {
                        let path = dir.join(name.as_str());
                        let result = if *folder {
                            std::fs::create_dir(&path)
                        } else {
                            std::fs::File::create_new(&path).map(drop)
                        };
                        match result {
                            Ok(()) => {
                                self.undo.push(ops::Undo::Trash(vec![path.clone()]));
                                let id = self.tab().id;
                                self.tab_mut().select_when_loaded = vec![path];
                                self.reload(id);
                            }
                            Err(e) => self.toast(e.to_string(), true),
                        }
                        Next::Close
                    }
                    Some(false) => Next::Close,
                    _ => Next::Stay,
                }
            }
            Dialog::Batch(state) => self.batch_dialog(ui, state),
            Dialog::Delete { paths, forever } => {
                ui.set_width(400.0);
                let title = t(if *forever { "ui.delete_title" } else { "ui.trash_title" });
                ui.label(RichText::new(title).font(bold(17.0)));
                ui.add_space(4.0);
                name_list(
                    ui,
                    &p,
                    paths.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()),
                );
                if *forever {
                    ui.label(RichText::new(t("ui.delete_warning")).color(p.danger));
                }
                let (text, color) = if *forever { (t("menu.delete"), p.danger) } else { (t("menu.trash"), p.accent) };
                match buttons(ui, &p, text, color, true) {
                    Some(true) => {
                        let paths = std::mem::take(paths);
                        Next::Do(Action::Start(if *forever { Op::Delete(paths) } else { Op::Trash(paths) }))
                    }
                    Some(false) => Next::Close,
                    None => Next::Stay,
                }
            }
            Dialog::Conflict { from, to, moving, taken } => {
                ui.set_width(440.0);
                ui.label(RichText::new(tf("ui.conflict_title", taken.len())).font(bold(17.0)));
                ui.add_space(4.0);
                name_list(ui, &p, taken.iter().cloned());
                ui.add_space(4.0);
                let mut next = Next::Stay;
                for (conflict, icon, key) in [
                    (Conflict::KeepBoth, i::COPY, "ui.keep_both"),
                    (Conflict::Skip, i::SKIP_FORWARD, "ui.skip"),
                    (Conflict::Replace, i::SWAP, "ui.replace"),
                ] {
                    let button = Button::new(format!("{icon}   {}", t(key))).min_size(vec2(440.0, 34.0));
                    if ui.add(button).clicked() {
                        let (from, to) = (std::mem::take(from), std::mem::take(to));
                        next = Next::Do(Action::Start(if *moving {
                            Op::Move { from, to, conflict }
                        } else {
                            Op::Copy { from, to, conflict }
                        }));
                    }
                }
                if ui.add(Button::new(t("ui.cancel")).frame(false).min_size(vec2(440.0, 30.0))).clicked() {
                    next = Next::Close;
                }
                next
            }
            Dialog::Password { archive, to, password, wrong } => {
                self.password_dialog(ui, archive, to, password, *wrong)
            }
            Dialog::Compress(state) => self.compress_dialog(ui, state),
            Dialog::Checksums(state) => self.checksums_dialog(ui, state),
            Dialog::Convert(state) => self.convert_dialog(ui, state),
            Dialog::GoTo(state) => self.go_to_dialog(ui, state),
            Dialog::Purge(items) => {
                ui.set_width(400.0);
                ui.label(RichText::new(App::purge_title(items)).font(bold(17.0)));
                ui.add_space(4.0);
                name_list(ui, &p, items.iter().map(|i| i.name.to_string_lossy().into_owned()));
                ui.label(RichText::new(t("ui.delete_warning")).color(p.danger));
                match buttons(ui, &p, t("menu.delete"), p.danger, true) {
                    Some(true) => Next::Do(Action::Start(Op::Purge(std::mem::take(items)))),
                    Some(false) => Next::Close,
                    None => Next::Stay,
                }
            }
            Dialog::Palette { query, row } => self.command_palette(ui, query, row),
            Dialog::Settings => self.settings_dialog(ui),
            Dialog::Shortcuts => {
                shortcuts(ui, &p);
                Next::Stay
            }
            Dialog::About => {
                self.about(ui);
                Next::Stay
            }
            Dialog::Quit => {
                ui.set_width(380.0);
                ui.label(RichText::new(t("ui.quit_title")).font(bold(17.0)));
                ui.label(RichText::new(t("ui.quit_text")).color(p.weak));
                match buttons(ui, &p, t("ui.quit"), p.danger, true) {
                    Some(true) => {
                        for job in &self.jobs {
                            job.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        self.closing = true;
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                        Next::Close
                    }
                    Some(false) => Next::Close,
                    None => Next::Stay,
                }
            }
        });
        let close = response.should_close();
        match response.inner {
            Next::Do(action) => self.actions.push(action),
            Next::Stay if !close => self.dialog = Some(dialog),
            _ => {}
        }
    }

    /// Asks for a file name. Returns what was chosen, and whether the name is fine.
    fn name_dialog(
        &self,
        ui: &mut Ui,
        title: &str,
        name: &mut String,
        is_dir: bool,
        opened: &mut bool,
        taken: impl Fn(&str) -> bool,
    ) -> (Option<bool>, bool) {
        let p = self.p;
        ui.set_width(400.0);
        ui.label(RichText::new(title).font(bold(17.0)));
        ui.add_space(6.0);
        let id = Id::unique("name field");
        ui.add(TextEdit::singleline(name).id(id).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
        if !std::mem::replace(opened, true) {
            ui.memory_mut(|m| m.request_focus(id));
            // Leave the extension out, since it rarely changes.
            let stem = if is_dir { name.len() } else { name.rfind('.').filter(|&n| n > 0).unwrap_or(name.len()) };
            select_text(ui.ctx(), id, 0, name[..stem].chars().count());
        }
        let problem = ops::name_problem(name).or_else(|| taken(name).then_some("err.name_taken"));
        ui.label(RichText::new(problem.map_or(" ", t)).size(12.0).color(p.danger));
        (buttons(ui, &p, t("ui.ok"), p.accent, problem.is_none()), problem.is_none())
    }

    fn batch_dialog(&self, ui: &mut Ui, state: &mut Batch) -> Next {
        let Batch { paths, pattern, find, regex, replace, first } = state;
        let p = self.p;
        ui.set_width(560.0);
        ui.label(RichText::new(tf("ui.batch_title", paths.len())).font(bold(17.0)));
        ui.label(RichText::new(t("ui.batch_help")).size(12.0).color(p.weak));
        ui.add_space(4.0);
        Grid::new("batch").num_columns(2).spacing(vec2(12.0, 8.0)).show(ui, |ui| {
            let field = |ui: &mut Ui, text: &mut String| {
                ui.add(TextEdit::singleline(text).desired_width(400.0).margin(Margin::symmetric(8, 5)))
            };
            ui.label(t("ui.batch_pattern"));
            let first_field = field(ui, pattern);
            if ui.memory(|m| m.focused().is_none()) {
                first_field.request_focus();
            }
            ui.end_row();
            ui.label(t("ui.batch_find"));
            field(ui, find);
            ui.end_row();
            ui.label("");
            ui.checkbox(regex, t("ui.batch_regex")).on_hover_text(t("ui.batch_regex_help"));
            ui.end_row();
            ui.label(t("ui.batch_replace"));
            field(ui, replace);
            ui.end_row();
            ui.label(t("ui.batch_first"));
            ui.add(DragValue::new(first).range(0..=999_999));
            ui.end_row();
        });
        let (found, problem) = match ops::Find::new(find, *regex) {
            Ok(found) => (found, None),
            Err(problem) => (ops::Find::Nothing, Some(problem)),
        };
        if let Some(problem) = &problem {
            ui.add(Label::new(RichText::new(problem).size(12.0).color(p.danger)).truncate());
        }
        let names = ops::batch_names(paths, pattern, &found, replace, *first);
        let counts = count_names(names.iter());
        let bad = |k: usize| {
            let to = paths[k].with_file_name(&names[k]);
            ops::name_problem(&names[k]).is_some()
                || counts[&names[k].to_lowercase()] > 1
                || (to.exists() && !paths.contains(&to))
        };
        let valid = problem.is_none() && !(0..names.len()).any(bad);
        ui.add_space(6.0);
        Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(4).inner_margin(6).show(
            ui,
            |ui| {
                ScrollArea::vertical().max_height(200.0).auto_shrink([false, true]).show_rows(
                    ui,
                    20.0,
                    names.len(),
                    |ui, rows| {
                        for k in rows {
                            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                            let half = rect.width() / 2.0;
                            let old = paths[k].file_name().unwrap_or_default().to_string_lossy();
                            paint_text(
                                ui,
                                rect.left_center(),
                                Align2::LEFT_CENTER,
                                &old,
                                font(12.0),
                                p.weak,
                                half - 20.0,
                            );
                            ui.painter().text(
                                rect.center() - vec2(8.0, 0.0),
                                Align2::CENTER_CENTER,
                                i::ARROW_RIGHT,
                                font(12.0),
                                p.weak,
                            );
                            let color = if bad(k) { p.danger } else { p.text };
                            paint_text(
                                ui,
                                rect.center() + vec2(8.0, 0.0),
                                Align2::LEFT_CENTER,
                                &names[k],
                                font(12.0),
                                color,
                                half - 12.0,
                            );
                        }
                    },
                );
            },
        );
        match buttons(ui, &p, t("menu.rename"), p.accent, valid) {
            Some(true) => {
                let pairs = paths.iter().zip(&names).map(|(p, n)| (p.clone(), p.with_file_name(n))).collect();
                Next::Do(Action::Start(Op::Rename(pairs)))
            }
            Some(false) => Next::Close,
            None => Next::Stay,
        }
    }

    fn command_palette(&self, ui: &mut Ui, query: &mut String, row: &mut usize) -> Next {
        let p = self.p;
        ui.set_width(520.0);
        let edit = TextEdit::singleline(query).hint_text(t("ui.palette_hint")).desired_width(f32::INFINITY);
        // The arrow keys choose a command, and don't move the text cursor.
        let (up, down) = ui.input_mut(|i| {
            (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown))
        });
        let response = ui.add(edit.margin(Margin::symmetric(10, 8)).font(font(15.0)));
        response.request_focus();
        if response.changed() {
            *row = 0;
        }
        let words: Vec<String> = fold(query).split_whitespace().map(str::to_string).collect();
        let matches: Vec<_> = COMMANDS
            .iter()
            .filter(|c| c.cmd != Cmd::Palette && self.enabled(c.cmd))
            .filter(|c| {
                let name = fold(t(c.key));
                words.iter().all(|w| name.contains(w))
            })
            .collect();
        let last = matches.len().saturating_sub(1);
        if down {
            *row += 1;
        } else if up {
            *row = row.saturating_sub(1);
        }
        *row = (*row).min(last);
        let mut next = Next::Stay;
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        ScrollArea::vertical().max_height(340.0).min_scrolled_height(340.0).auto_shrink(false).show(ui, |ui| {
            for (n, command) in matches.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                if n == *row {
                    ui.painter().rect_filled(rect, 4, p.soft);
                    if up || down {
                        response.scroll_to_me(None);
                    }
                } else if response.hovered() {
                    ui.painter().rect_filled(rect, 4, p.hover);
                }
                let y = rect.center().y;
                ui.painter().text(pos2(rect.left() + 18.0, y), Align2::CENTER_CENTER, command.icon, font(16.0), p.weak);
                paint_text(
                    ui,
                    pos2(rect.left() + 38.0, y),
                    Align2::LEFT_CENTER,
                    t(command.key),
                    font(13.5),
                    p.text,
                    330.0,
                );
                paint_text(
                    ui,
                    pos2(rect.right() - 12.0, y),
                    Align2::RIGHT_CENTER,
                    &command.shortcut_text(),
                    font(12.0),
                    p.weak,
                    130.0,
                );
                if response.clicked() {
                    next = Next::Do(Action::Run(command.cmd));
                }
            }
        });
        if ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(command) = matches.get(*row)
        {
            next = Next::Do(Action::Run(command.cmd));
        }
        next
    }

    fn settings_dialog(&mut self, ui: &mut Ui) -> Next {
        let p = self.p;
        ui.set_width(470.0);
        ui.label(RichText::new(t("set.title")).font(bold(17.0)));
        ui.add_space(8.0);
        let s = &mut self.settings;
        let mut resort = false;
        Grid::new("settings").num_columns(2).spacing(vec2(24.0, 14.0)).min_col_width(160.0).show(ui, |ui| {
            ui.label(t("set.language"));
            let name = |code: &Option<String>| match code {
                Some(code) => LANGUAGES.iter().find(|l| l.code == code).map_or("English", |l| l.name),
                None => t("set.system"),
            };
            let before = s.language.clone();
            ComboBox::from_id_salt("language").width(230.0).height(400.0).selected_text(name(&s.language)).show_ui(
                ui,
                |ui| {
                    ui.selectable_value(&mut s.language, None, t("set.system"));
                    for l in LANGUAGES {
                        ui.selectable_value(&mut s.language, Some(l.code.to_string()), l.name);
                    }
                },
            );
            if s.language != before {
                i18n::set_language(s.language.as_deref());
            }
            ui.end_row();

            ui.label(t("set.theme"));
            ui.horizontal(|ui| {
                for (theme, key) in
                    [(Theme::System, "set.system"), (Theme::Light, "set.light"), (Theme::Dark, "set.dark")]
                {
                    ui.selectable_value(&mut s.theme, theme, t(key));
                }
            });
            ui.end_row();

            ui.label(t("set.accent"));
            ui.horizontal(|ui| {
                for (n, (on_dark, on_light)) in ACCENTS.iter().enumerate() {
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 9.0, if p.dark { *on_dark } else { *on_light });
                    if s.accent == n {
                        ui.painter().circle_stroke(rect.center(), 11.5, Stroke::new(1.5, p.text));
                    }
                    if response.clicked() {
                        s.accent = n;
                    }
                }
            });
            ui.end_row();

            ui.label(t("set.zoom"));
            let mut percent = (ui.ctx().zoom_factor() * 100.0).round();
            ui.horizontal(|ui| {
                for (text, delta) in [("−", -10.0), ("+", 10.0)] {
                    if ui.add(Button::new(text).min_size(vec2(30.0, 28.0))).clicked() {
                        percent = (percent + delta).clamp(60.0, 250.0);
                        ui.ctx().set_zoom_factor(percent / 100.0);
                    }
                }
                ui.label(format!("{percent:.0}%"));
            });
            ui.end_row();
        });
        ui.add_space(10.0);
        resort |= ui.checkbox(&mut s.show_hidden, t("menu.hidden")).changed();
        ui.checkbox(&mut s.confirm_trash, t("set.confirm_trash"));
        ui.checkbox(&mut s.restore_tabs, t("set.restore_tabs"));
        if ui.checkbox(&mut s.remember, t("set.remember")).changed() && !s.remember {
            s.visits.clear();
            self.frequent.clear();
        }
        if resort {
            self.resort();
        }
        ui.add_space(8.0);
        let mut close = false;
        let row = vec2(ui.available_width(), 32.0);
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            close = primary_button(ui, &p, t("ui.ok"), p.accent, true).clicked();
            // For those who started with the portable program.
            if cfg!(windows) && !crate::setup::is_installed() {
                let button = Button::new(t("set.install")).min_size(vec2(0.0, 32.0));
                if ui.add(button).clicked() {
                    let started = std::env::current_exe()
                        .and_then(|exe| std::process::Command::new(exe).arg("--install").spawn());
                    if let Err(e) = started {
                        self.toast(e.to_string(), true);
                    }
                    close = true;
                }
            }
        });
        if close { Next::Close } else { Next::Stay }
    }

    fn about(&self, ui: &mut Ui) {
        let p = self.p;
        ui.set_width(340.0);
        ui.vertical_centered(|ui| {
            ui.image((self.icons.logo.id(), Vec2::splat(84.0)));
            ui.label(RichText::new("AstroFiles").font(bold(20.0)));
            ui.label(RichText::new(concat!("v", env!("CARGO_PKG_VERSION"))).color(p.weak));
            ui.add_space(6.0);
            ui.label(t("ui.about_text"));
            ui.add_space(6.0);
            ui.hyperlink_to("GitHub", env!("CARGO_PKG_REPOSITORY"));
        });
    }
}

fn shortcuts(ui: &mut Ui, p: &Palette) {
    ui.set_width(620.0);
    ui.label(RichText::new(t("key.title")).font(bold(17.0)));
    ui.add_space(6.0);
    let with_keys: Vec<_> = COMMANDS.iter().filter(|c| c.shortcut.is_some()).collect();
    let half = with_keys.len().div_ceil(2);
    let (area, _) = ui.allocate_exact_size(vec2(620.0, half as f32 * 24.0), Sense::hover());
    for (n, command) in with_keys.iter().enumerate() {
        let at = area.min + vec2((n / half) as f32 * 318.0, (n % half) as f32 * 24.0 + 12.0);
        paint_text(ui, at, Align2::LEFT_CENTER, t(command.key), font(12.5), p.text, 190.0);
        paint_text(
            ui,
            at + vec2(296.0, 0.0),
            Align2::RIGHT_CENTER,
            &command.shortcut_text(),
            font(12.0),
            p.weak,
            110.0,
        );
    }
}

fn name_list(ui: &mut Ui, p: &Palette, names: impl ExactSizeIterator<Item = String>) {
    let more = names.len().saturating_sub(6);
    for name in names.take(6) {
        ui.add(Label::new(RichText::new(name).color(p.weak)).truncate());
    }
    if more > 0 {
        ui.label(RichText::new(tf("ui.and_more", more)).color(p.weak));
    }
}

/// The accepting button and Cancel. Enter accepts. `None` while undecided.
pub(super) fn buttons(ui: &mut Ui, p: &Palette, text: &str, color: Color32, enabled: bool) -> Option<bool> {
    ui.add_space(8.0);
    let mut chosen = None;
    let row = vec2(ui.available_width(), 32.0);
    ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
        if ui.add(Button::new(t("ui.cancel")).min_size(vec2(90.0, 32.0))).clicked() {
            chosen = Some(false);
        }
        let accept = primary_button(ui, p, text, color, enabled).clicked();
        if accept || (enabled && ui.input(|i| i.key_pressed(Key::Enter)) && chosen.is_none()) {
            chosen = Some(true);
        }
    });
    chosen
}
