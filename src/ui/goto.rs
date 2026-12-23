//! "Go to": jumps to any file or folder by typing a part of its name.

use std::path::PathBuf;

use eframe::egui::*;

use super::dialogs::{Dialog, Next};
use super::icons::Icon;
use super::theme::{font, paint_text};
use super::{Action, App};
use crate::i18n::{t, tf};
use crate::index::{Hit, Index};
use crate::model::{Kind, ext_of};

/// Where names are kept in memory for this many seconds after the last use.
const KEPT: f64 = 600.0;
/// Older ones are read again.
const FRESH: f64 = 90.0;

#[derive(Default)]
pub struct GoTo {
    query: String,
    row: usize,
    hits: Vec<Hit>,
    /// The query and the number of names that `hits` is for.
    found_for: Option<(String, usize)>,
}

impl App {
    pub fn open_go_to(&mut self) {
        let now = self.ctx.input(|i| i.time);
        if self.new_index.is_none() && (self.index.is_none() || now - self.index_at > FRESH) {
            let mut roots: Vec<PathBuf> = dirs::home_dir().into_iter().collect();
            roots.extend(self.settings.favorites.iter().cloned());
            // Other drives usually hold the person's own files too.
            let home = roots.first().cloned().unwrap_or_default();
            let drives = self.drives.iter().filter(|d| d.kind == crate::platform::DriveKind::Fixed);
            roots.extend(drives.map(|d| d.path.clone()).filter(|d| !home.starts_with(d)));
            self.new_index = Some(Index::start(roots));
        }
        self.index_at = now;
        self.dialog = Some(Dialog::GoTo(GoTo::default()));
    }

    pub fn poll_index(&mut self, now: f64) {
        if self.new_index.as_ref().is_some_and(|new| new.is_done() || self.index.is_none()) {
            self.index = self.new_index.take();
        }
        if self.index.is_some() && now - self.index_at > KEPT && !matches!(self.dialog, Some(Dialog::GoTo(_))) {
            self.index = None;
        }
    }

    pub(super) fn go_to_dialog(&mut self, ui: &mut Ui, state: &mut GoTo) -> Next {
        let p = self.p;
        ui.set_width(620.0);
        let (up, down, open) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.key_pressed(Key::Enter).then_some(i.modifiers.command),
            )
        });
        let edit = TextEdit::singleline(&mut state.query).hint_text(t("goto.hint")).desired_width(f32::INFINITY);
        let response = ui.add(edit.margin(Margin::symmetric(12, 10)).font(font(16.0)));
        response.request_focus();
        if response.changed() {
            state.row = 0;
        }
        let len = self.index.as_ref().map_or(0, |i| i.len());
        let done = self.index.as_ref().is_none_or(|i| i.is_done());
        if !done {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if state.found_for.as_ref().is_none_or(|(q, n)| *q != state.query || *n != len) {
            let mut hits = match &self.index {
                Some(index) => index.find(&state.query, &self.settings.frequent(), 60),
                None => Vec::new(),
            };
            // A complete path works too.
            let typed = super::chrome::expand(state.query.trim().trim_matches('"'));
            if typed.is_absolute() && typed.exists() {
                hits.retain(|h| h.path != typed);
                hits.insert(0, Hit::exact(typed));
            }
            state.hits = hits;
            state.found_for = Some((state.query.clone(), len));
        }
        let last = state.hits.len().saturating_sub(1);
        if down {
            state.row += 1;
        } else if up {
            state.row = state.row.saturating_sub(1);
        }
        state.row = state.row.min(last);
        let mut chosen = open.map(|open| (state.row, open));
        ui.add_space(6.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let height = 380.0;
            ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink(false).show(ui, |ui| {
                if state.hits.is_empty() && !state.query.trim().is_empty() && done {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new(t("ui.nothing_found")).color(p.weak)));
                }
                for (n, hit) in state.hits.iter().enumerate() {
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                    if n == state.row {
                        ui.painter().rect_filled(rect, 4, p.soft);
                        if up || down {
                            response.scroll_to_me(None);
                        }
                    } else if response.hovered() {
                        ui.painter().rect_filled(rect, 4, p.hover);
                    }
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let name = hit
                        .path
                        .file_name()
                        .map_or_else(|| hit.path.display().to_string(), |n| n.to_string_lossy().into());
                    let icon = if hit.is_dir {
                        self.icons.of_path(&hit.path)
                    } else {
                        Icon::of_kind(Kind::from_ext(&ext_of(&name)))
                    };
                    let at = pos2(rect.left() + 24.0, rect.center().y);
                    self.icons.paint(ui.painter(), Rect::from_center_size(at, Vec2::splat(26.0)), icon, 1.0);
                    let left = rect.left() + 48.0;
                    let width = rect.width() - 60.0;
                    let y = rect.center().y;
                    paint_text(ui, pos2(left, y - 8.5), Align2::LEFT_CENTER, &name, font(13.5), p.text, width);
                    let place = hit.path.parent().unwrap_or(&hit.path).display().to_string();
                    paint_text(ui, pos2(left, y + 9.0), Align2::LEFT_CENTER, &place, font(11.5), p.weak, width);
                    if response.clicked() {
                        chosen = Some((n, ui.input(|i| i.modifiers.command)));
                    }
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.style_mut().override_font_id = Some(font(12.0));
            ui.label(RichText::new(t("goto.help")).color(p.weak));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(tf("goto.known", len)).color(p.weak));
                if !done {
                    ui.add(Spinner::new().size(12.0));
                }
            });
        });
        match chosen.and_then(|(n, open)| Some((state.hits.get(n)?, open))) {
            Some((hit, _)) if hit.is_dir => Next::Do(Action::Go(super::tab::Page::Folder, hit.path.clone())),
            Some((hit, true)) => Next::Do(Action::Open(hit.path.clone(), false)),
            Some((hit, false)) => Next::Do(Action::Reveal(hit.path.clone())),
            None => Next::Stay,
        }
    }
}
